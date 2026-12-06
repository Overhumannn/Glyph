use std::ops::Range;

use glyph_document::{Direction, Document, Kind, Mark, Position, Selection};
use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, KeyDownEvent, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, UTF16Selection, Window, point, px,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    Screen, Workspace,
    controls::{Action, Menu},
};

impl Workspace {
    pub(crate) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let shift = key.modifiers.shift;
        let primary = if cfg!(target_os = "macos") {
            key.modifiers.platform
        } else {
            key.modifiers.control
        };
        if key.modifiers.alt {
            return;
        }
        if self.busy {
            cx.stop_propagation();
            return;
        }
        if self.entry_menu.is_some() {
            self.entry_menu_key(key.key.as_str(), window, cx);
            return;
        }
        if key.key == "escape" && self.theme_open {
            self.theme_open = false;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if let Some(menu) = self.controls.open_menu() {
            match key.key.as_str() {
                "escape" => self.close_controls(window, cx),
                "enter" if !primary && shift && menu == Menu::Find => {
                    self.step_match(true, window, cx)
                }
                "enter" if !primary => self.submit_field(menu, window, cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if let Screen::Library(section) = self.screen {
            match (primary, key.key.as_str()) {
                (true, "n") => self.new_file(window, cx),
                (true, "o") => self.open_file(window, cx),
                (true, "f") => self.search.read(cx).focus.focus(window),
                (false, "enter") if self.search.read(cx).focus.is_focused(window) => {
                    let first = self
                        .library
                        .data
                        .entries(section, self.search.read(cx).text())
                        .first()
                        .map(|entry| entry.path.clone());
                    if let Some(path) = first {
                        self.open_recent(path, window, cx);
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if matches!(self.screen, Screen::Pdf) {
            match (primary, key.key.as_str()) {
                (true, "n") => self.new_file(window, cx),
                (true, "o") => self.open_file(window, cx),
                (true, "p") => self.print(window, cx),
                (false, "left" | "pageup") => self.turn_pdf_page(-1, window, cx),
                (false, "right" | "pagedown") => self.turn_pdf_page(1, window, cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if self.tab_filter.read(cx).focus.is_focused(window) {
            match (primary, key.key.as_str()) {
                (false, "escape") => {
                    self.tab_filter
                        .update(cx, |field, cx| field.set_text("", cx));
                    self.focus.focus(window);
                }
                (false, "enter") => {
                    let query = self.tab_filter.read(cx).text().trim().to_lowercase();
                    if let Some(index) = (0..self.editor.tab_count())
                        .find(|&i| self.editor.tab_name(i).to_lowercase().contains(&query))
                    {
                        self.switch_tab(index, window, cx);
                    }
                }
                (true, "f") => self.show_controls(Menu::Find, point(px(18.), px(80.)), window, cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if primary {
            match key.key.as_str() {
                "n" if shift => self.create_tab(window, cx),
                "pageup" | "pagedown" => {
                    let n = self.editor.tab_count();
                    let offset = if key.key == "pageup" { n - 1 } else { 1 };
                    self.switch_tab((self.editor.active_index() + offset) % n, window, cx);
                }
                "n" => self.new_file(window, cx),
                "o" => self.open_file(window, cx),
                "s" => self.save(shift, window, cx),
                "p" if shift => {
                    self.show_controls(Menu::Search, point(px(18.), px(80.)), window, cx)
                }
                "p" => self.print(window, cx),
                "k" => self.show_controls(Menu::Link, point(px(18.), px(80.)), window, cx),
                "f" | "h" => self.show_controls(Menu::Find, point(px(18.), px(80.)), window, cx),
                "\\" => self.run_control(Action::Clear, point(px(18.), px(80.)), window, cx),
                "a" => {
                    self.finish_composition();
                    let document = self.editor.document();
                    self.editor.select(Selection {
                        anchor: document.start(),
                        head: document.end(),
                    });
                    self.refresh_editor(cx);
                }
                "c" => {
                    self.copy(cx);
                }
                "x" => {
                    self.finish_composition();
                    if self.copy(cx) {
                        self.editor.replace("");
                        self.refresh_editor(cx);
                    }
                }
                "v" => {
                    self.finish_composition();
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.editor.replace(&text);
                        self.refresh_editor(cx);
                    }
                }
                "z" => self.history(shift, window, cx),
                "y" => self.history(true, window, cx),
                "b" => self.toggle_mark(Mark::Bold, window, cx),
                "i" => self.toggle_mark(Mark::Italic, window, cx),
                "u" => self.toggle_mark(Mark::Underline, window, cx),
                "home" | "end" => {
                    let document = self.editor.document();
                    let next = if key.key == "home" {
                        document.start()
                    } else {
                        document.end()
                    };
                    self.move_caret(next, shift);
                    self.refresh_editor(cx);
                }
                _ => return,
            };
        } else {
            if self.marked.is_some() {
                return;
            }
            let head = self.editor.selection().head;
            if !matches!(key.key.as_str(), "up" | "down") {
                self.vertical_x = None;
            }
            match key.key.as_str() {
                "backspace" => self.editor.delete(Direction::Backward),
                "delete" => self.editor.delete(Direction::Forward),
                "left" => self.editor.move_horizontal(Direction::Backward, shift),
                "right" => self.editor.move_horizontal(Direction::Forward, shift),
                "enter" => self.insert_paragraph(),
                "home" | "end" => {
                    if let Some(next) = self
                        .frame
                        .as_ref()
                        .and_then(|frame| frame.edge(head, key.key == "end"))
                    {
                        self.move_caret(next, shift);
                    }
                }
                "up" | "down" => {
                    if let Some(frame) = &self.frame
                        && let Some(caret) = frame.caret(head)
                    {
                        let x = *self.vertical_x.get_or_insert(caret.left());
                        if let Some(next) = frame.vertically(head, key.key == "down", x) {
                            self.move_caret(next, shift);
                        }
                    }
                }
                _ => return,
            }
            self.refresh_editor(cx);
        }
        cx.stop_propagation();
    }

    fn insert_paragraph(&mut self) {
        use glyph_document::List;
        let block = self.editor.active_paragraph();
        if self.editor.selection().is_empty()
            && block.text().is_empty()
            && block.format().list != List::None
        {
            self.editor
                .format_paragraphs(|format| format.list = List::None);
        } else {
            self.editor.replace("\n");
        }
    }

    pub(crate) fn history(&mut self, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.busy {
            self.finish_composition();
            if redo {
                self.editor.redo();
            } else {
                self.editor.undo();
            }
            self.vertical_x = None;
            self.focus.focus(window);
            self.refresh_editor(cx);
        }
    }

    pub(crate) fn toggle_mark(&mut self, mark: Mark, window: &mut Window, cx: &mut Context<Self>) {
        if !self.busy {
            self.finish_composition();
            self.editor.toggle_mark(mark);
            self.focus.focus(window);
            self.refresh_editor(cx);
        }
    }

    pub(crate) fn set_kind(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        if !self.busy {
            self.finish_composition();
            self.editor.set_kind(kind);
            self.focus.focus(window);
            self.refresh_editor(cx);
        }
    }

    pub(crate) fn jump_to(&mut self, pos: Position, window: &mut Window, cx: &mut Context<Self>) {
        if !self.busy {
            self.finish_composition();
            self.vertical_x = None;
            self.move_caret(pos, false);
            self.focus.focus(window);
            self.refresh_editor(cx);
        }
    }

    pub(crate) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.finish_composition();
        let Some(frame) = &self.frame else { return };
        if let Some((position, list)) = frame.checkbox_at(event.position) {
            self.editor.select(Selection::caret(position));
            self.editor.format_paragraphs(|format| format.list = list);
            self.focus.focus(window);
            self.refresh_editor(cx);
            return;
        }
        let pos = frame.hit(event.position);
        if (event.modifiers.control || event.modifiers.platform)
            && let Some(index) = self.editor.document().block_index(pos.block)
            && let Some(url) = self.editor.document().blocks()[index].link_at(pos.byte)
            && glyph_formats::web_link(url)
        {
            cx.open_url(url);
            return;
        }
        self.focus.focus(window);
        self.vertical_x = None;
        self.dragging = true;
        if event.click_count == 2
            && !event.modifiers.shift
            && let Some(index) = self.editor.document().block_index(pos.block)
        {
            let block = &self.editor.document().blocks()[index];
            if let Some((start, word)) = block
                .text()
                .split_word_bound_indices()
                .find(|(start, word)| *start <= pos.byte && pos.byte < *start + word.len())
            {
                self.editor.select(Selection {
                    anchor: block.position(start),
                    head: block.position(start + word.len()),
                });
                self.refresh_editor(cx);
                return;
            }
        }
        self.move_caret(pos, event.modifiers.shift);
        self.refresh_editor(cx);
    }

    pub(crate) fn mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(drag) = &self.scroll_drag {
            if event.dragging() {
                drag.move_to(event.position.y, window);
            } else {
                self.scroll_drag = None;
            }
            return;
        }
        if self.dragging
            && !self.busy
            && let Some(frame) = &self.frame
        {
            self.move_caret(frame.hit(event.position), true);
            self.refresh_editor(cx);
        }
    }

    fn move_caret(&mut self, head: Position, extend: bool) {
        self.editor.select(Selection {
            anchor: if extend {
                self.editor.selection().anchor
            } else {
                head
            },
            head,
        });
    }

    pub(crate) fn copy(&self, cx: &mut Context<Self>) -> bool {
        if self.editor.selection().is_empty() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.editor.selected_text()));
        true
    }

    pub(crate) fn finish_composition(&mut self) {
        self.marked = None;
        self.editor.end_group();
    }

    fn select_input_target(&mut self, range: Option<Range<usize>>) {
        let target = range
            .map(|range| from_utf16(self.editor.document(), range))
            .or_else(|| self.marked.clone());
        if let Some(target) = target
            && target != self.editor.ordered_selection()
        {
            self.editor.select(Selection {
                anchor: target.start,
                head: target.end,
            });
        }
    }
}

impl EntityInputHandler for Workspace {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let doc = self.editor.document();
        let range = from_utf16(doc, range);
        *actual = Some(to_utf16(doc, range.clone()));
        let first = doc.block_index(range.start.block)?;
        let last = doc.block_index(range.end.block)?;
        let mut text = String::new();
        for (i, block) in doc.blocks().iter().enumerate().take(last + 1).skip(first) {
            let start = if i == first { range.start.byte } else { 0 };
            let end = if i == last {
                range.end.byte
            } else {
                block.text().len()
            };
            if i > first {
                text.push('\n');
            }
            text.push_str(&block.text()[start..end]);
        }
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if self.busy && !ignore_disabled_input {
            return None;
        }
        let ordered = self.editor.ordered_selection();
        let reversed = self.editor.selection().head != ordered.end;
        Some(UTF16Selection {
            range: to_utf16(self.editor.document(), ordered),
            reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked
            .clone()
            .map(|range| to_utf16(self.editor.document(), range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.finish_composition();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.busy {
            self.select_input_target(range);
            self.editor.replace(text);
            self.finish_composition();
            self.vertical_x = None;
            self.refresh_editor(cx);
            #[cfg(windows)]
            crate::windows_icon::request_input_frame(_window);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.select_input_target(range);
        #[cfg(windows)]
        crate::windows_icon::request_input_frame(_window);
        self.editor.begin_group();
        let inserted = self.editor.replace(text);
        self.marked = (!text.is_empty()).then_some(inserted.clone());
        if let Some(selected) = selected {
            let doc = self.editor.document();
            let base = to_utf16(doc, inserted);
            let start = base.start + selected.start.min(base.len());
            let end = base.start + selected.end.min(base.len());
            let selection = from_utf16(doc, start..end);
            self.editor.select(Selection {
                anchor: selection.start,
                head: selection.end,
            });
        }
        self.vertical_x = None;
        self.refresh_editor(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let frame = self.frame.as_ref()?;
        let range = from_utf16(self.editor.document(), range);
        let start = frame.caret(range.start)?;
        let end = frame.caret(range.end)?;
        Some(Bounds::from_corners(
            gpui::point(start.left().min(end.left()), start.top()),
            gpui::point(start.right().max(end.right()), end.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let frame = self.frame.as_ref()?;
        if !frame.contains(at) {
            return None;
        }
        Some(utf16_offset(self.editor.document(), frame.hit(at)))
    }
}

pub(crate) fn to_utf16(doc: &Document, range: Range<Position>) -> Range<usize> {
    utf16_offset(doc, range.start)..utf16_offset(doc, range.end)
}

pub(crate) fn utf16_offset(doc: &Document, position: Position) -> usize {
    let mut offset = 0;
    for block in doc.blocks() {
        if block.id() == position.block {
            return offset + block.text()[..position.byte].encode_utf16().count();
        }
        offset += block.text().encode_utf16().count() + 1;
    }
    offset.saturating_sub(1)
}

pub(crate) fn from_utf16(doc: &Document, range: Range<usize>) -> Range<Position> {
    let start = position_for_offset(doc, range.start, false);
    let end = if range.start < range.end {
        position_for_offset(doc, range.end, true)
    } else {
        start
    };
    start..end
}

fn position_for_offset(doc: &Document, mut offset: usize, round_up: bool) -> Position {
    for block in doc.blocks() {
        for (byte, ch) in block.text().char_indices() {
            if offset < ch.len_utf16() {
                let remainder = if offset > 0 && round_up {
                    ch.len_utf8()
                } else {
                    0
                };
                return block.position(byte + remainder);
            }
            offset -= ch.len_utf16();
        }
        if offset == 0 {
            return block.position(block.text().len());
        }
        offset -= 1;
    }
    doc.end()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_offsets_cross_paragraphs_and_surrogates() {
        let doc = Document::from_text("A📝\nБ");
        let range = from_utf16(&doc, 2..5);
        assert_eq!(range.start, doc.blocks()[0].position(1));
        assert_eq!(range.end, doc.end());
        assert_eq!(to_utf16(&doc, range), 1..5);
        assert_eq!(
            from_utf16(&doc, 2..2),
            doc.blocks()[0].position(1)..doc.blocks()[0].position(1)
        );
        assert_eq!(from_utf16(&doc, 4..4).start, doc.blocks()[1].position(0));
    }
}
