use std::ops::Range;

use glyph_document::{Direction, Document, Editor, Position, Selection};
use gpui::{
    App, Bounds, ClipboardItem, Context, ElementInputHandler, Entity, EntityInputHandler,
    FocusHandle, IntoElement, KeyDownEvent, MouseButton, Pixels, Point, ShapedLine, TextRun,
    UTF16Selection, Window, canvas, div, fill, font, point, prelude::*, px, rgb, size,
};

use crate::{
    input::{from_utf16, to_utf16, utf16_offset},
    theme::Theme,
    ui::{Icon, icon},
};

pub(crate) struct Search {
    pub(crate) focus: FocusHandle,
    query: Editor,
    marked: Option<Range<Position>>,
    painted: Option<(Bounds<Pixels>, Pixels, ShapedLine)>,
}

impl Search {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            query: Editor::new(Document::from_text("")).expect("a blank document is valid"),
            marked: None,
            painted: None,
        }
    }

    pub(crate) fn text(&self) -> &str {
        self.query.document().blocks()[0].text()
    }

    pub(crate) fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.marked = None;
        self.query = Editor::new(Document::from_text("")).expect("a blank document is valid");
        self.replace(text);
        self.painted = None;
        cx.notify();
    }

    pub(crate) fn select_all(&mut self) {
        let doc = self.query.document();
        self.select_range(doc.start()..doc.end());
    }

    fn replace(&mut self, text: &str) -> Range<Position> {
        let used = self.text().chars().count() - self.query.selected_text().chars().count();
        let filtered = text
            .chars()
            .filter(|c| !c.is_control())
            .take(256usize.saturating_sub(used))
            .collect::<String>();
        self.query.replace(&filtered)
    }

    fn select_range(&mut self, range: Range<Position>) {
        self.query.select(Selection {
            anchor: range.start,
            head: range.end,
        });
    }

    fn select_input(&mut self, range: Option<Range<usize>>) {
        if let Some(range) = range
            .map(|r| from_utf16(self.query.document(), r))
            .or_else(|| self.marked.clone())
        {
            self.select_range(range);
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            key.modifiers.platform
        } else {
            key.modifiers.control
        };
        if key.modifiers.alt || self.marked.is_some() {
            return;
        }
        let extend = key.modifiers.shift;
        match (primary, key.key.as_str()) {
            (true, "a") => {
                let doc = self.query.document();
                self.select_range(doc.start()..doc.end());
            }
            (true, "c" | "x") => {
                if !self.query.selection().is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.query.selected_text()));
                    if key.key == "x" {
                        self.query.replace("");
                    }
                }
            }
            (true, "v") => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace(&text);
                }
            }
            (true, "z") if extend => self.query.redo(),
            (true, "z") => self.query.undo(),
            (true, "y") => self.query.redo(),
            (false, "left") => self.query.move_horizontal(Direction::Backward, extend),
            (false, "right") => self.query.move_horizontal(Direction::Forward, extend),
            (false, "backspace") => self.query.delete(Direction::Backward),
            (false, "delete") => self.query.delete(Direction::Forward),
            (_, "home" | "end") => {
                let doc = self.query.document();
                let head = if key.key == "home" {
                    doc.start()
                } else {
                    doc.end()
                };
                let anchor = if extend {
                    self.query.selection().anchor
                } else {
                    head
                };
                self.query.select(Selection { anchor, head });
            }
            (false, "escape") if !self.text().is_empty() => {
                let doc = self.query.document();
                self.select_range(doc.start()..doc.end());
                self.query.replace("");
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn hit(&self, at: Point<Pixels>) -> Option<Position> {
        let (bounds, offset, line) = self.painted.as_ref()?;
        let block = &self.query.document().blocks()[0];
        let byte = line.closest_index_for_x(at.x - bounds.left() + *offset);
        Some(block.position(block.grapheme_floor(byte)))
    }
}

pub(crate) fn field(
    search: Entity<Search>,
    theme: Theme,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    text_field(
        search,
        "document-search",
        "Search documents…",
        theme,
        window,
        cx,
    )
}

pub(crate) fn text_field(
    search: Entity<Search>,
    id: &'static str,
    placeholder: &'static str,
    theme: Theme,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let focused = search.read(cx).focus.is_focused(window);
    let mouse = search.clone();
    let key = search.clone();
    let paint = search.clone();
    div()
        .id(id)
        .track_focus(&search.read(cx).focus)
        .h(px(34.))
        .when(id == "tab-filter", |field| field.w_full().min_w_0())
        .when(id != "tab-filter", |field| {
            field.w(px(258.)).min_w(px(170.))
        })
        .px(px(10.))
        .gap(px(7.))
        .flex()
        .items_center()
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(if focused { theme.accent } else { theme.line }))
        .bg(rgb(theme.panel))
        .cursor_text()
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            mouse.update(cx, |search, cx| {
                search.focus.focus(window);
                if let Some(pos) = search.hit(event.position) {
                    let anchor = if event.modifiers.shift {
                        search.query.selection().anchor
                    } else {
                        pos
                    };
                    search.query.select(Selection { anchor, head: pos });
                }
                cx.notify();
            });
        })
        .on_key_down(move |event, _, cx| {
            if id == "document-search" || event.keystroke.key != "escape" {
                key.update(cx, |search, cx| search.key_down(event, cx));
            }
        })
        .child(icon(Icon::Search, theme.muted))
        .child(
            canvas(
                move |bounds, window, cx| {
                    let text = search.read(cx).text();
                    let content = if text.is_empty() && !focused {
                        placeholder
                    } else {
                        text
                    };
                    let color = if content == text {
                        theme.ink
                    } else {
                        theme.muted
                    };
                    let runs = [TextRun {
                        len: content.len(),
                        font: font(".SystemUIFont"),
                        color: rgb(color).into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }];
                    let line = window.text_system().shape_line(
                        content.to_owned().into(),
                        px(12.),
                        &runs,
                        None,
                    );
                    let caret = line.x_for_index(search.read(cx).query.selection().head.byte);
                    let offset = (caret - bounds.size.width + px(4.)).max(px(0.));
                    let hit_line = if text == content {
                        line.clone()
                    } else {
                        window
                            .text_system()
                            .shape_line("".into(), px(12.), &[], None)
                    };
                    search.update(cx, |search, _| {
                        search.painted = Some((bounds, offset, hit_line))
                    });
                    (line, offset)
                },
                move |bounds, (line, offset), window, cx| {
                    let query = paint.read(cx);
                    let selection = query.query.ordered_selection();
                    let start = line.x_for_index(selection.start.byte);
                    let end = line.x_for_index(selection.end.byte);
                    let origin = point(bounds.left() - offset, bounds.top());
                    if focused {
                        window.handle_input(
                            &query.focus,
                            ElementInputHandler::new(bounds, paint.clone()),
                            cx,
                        );
                        let caret_only = selection.start == selection.end;
                        let (x, width) = if caret_only {
                            (start, px(1.))
                        } else {
                            (start.min(end), (end - start).abs())
                        };
                        window.paint_quad(fill(
                            Bounds::new(
                                point(origin.x + x, origin.y + px(4.)),
                                size(width, px(16.)),
                            ),
                            rgb(if caret_only {
                                theme.accent
                            } else {
                                theme.selection
                            }),
                        ));
                    }
                    let _ = line.paint(origin, px(24.), window, cx);
                },
            )
            .flex_1()
            .min_w_0()
            .h(px(24.))
            .overflow_hidden(),
        )
}

impl EntityInputHandler for Search {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = from_utf16(self.query.document(), range);
        *actual = Some(to_utf16(self.query.document(), range.clone()));
        Some(self.text()[range.start.byte..range.end.byte].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.query.ordered_selection();
        let reversed = self.query.selection().head != selection.end;
        Some(UTF16Selection {
            range: to_utf16(self.query.document(), selection),
            reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked
            .clone()
            .map(|range| to_utf16(self.query.document(), range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        self.query.end_group();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_input(range);
        self.replace(text);
        self.marked = None;
        self.query.end_group();
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_input(range);
        self.query.begin_group();
        let inserted = self.replace(text);
        self.marked = (inserted.start != inserted.end).then_some(inserted.clone());
        if let Some(selected) = selected {
            let base = to_utf16(self.query.document(), inserted);
            let range = (base.start + selected.start.min(base.len()))
                ..(base.start + selected.end.min(base.len()));
            self.select_range(from_utf16(self.query.document(), range));
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (bounds, offset, line) = self.painted.as_ref()?;
        let range = from_utf16(self.query.document(), range);
        let start = line.x_for_index(range.start.byte);
        let end = line.x_for_index(range.end.byte);
        Some(Bounds::new(
            point(bounds.left() + start.min(end) - *offset, bounds.top()),
            size((end - start).abs().max(px(1.)), bounds.size.height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf16_offset(self.query.document(), self.hit(point)?))
    }
}
