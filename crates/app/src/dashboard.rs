use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, Pixels, Window, div, prelude::*, px, rgb,
};

use crate::{
    Workspace,
    library::{Entry, Preview, Section},
    search,
    theme::Theme,
    ui::{Icon, brand, command, dot, icon},
};

const RAIL: f32 = 184.;
const CONTENT_GUTTER: f32 = 31.;
const CARD_GAP: f32 = 13.;

impl Workspace {
    pub(crate) fn dashboard(
        &mut self,
        section: Section,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total = window.viewport_size().width;
        let rail_width = if total < px(815.) { px(58.) } else { px(RAIL) };
        let content = (total - rail_width - px(CONTENT_GUTTER * 2.))
            .max(px(250.))
            .min(px(1090.));
        let query = self.search.read(cx).text().to_owned();
        let searching = !query.trim().is_empty();
        let entries = self
            .library
            .data
            .entries(section, &query)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        if !self.library.data.list_view {
            self.request_previews(&entries, cx);
        }
        let label = if searching {
            "Search results"
        } else {
            section.list_label()
        };
        let header = div()
            .flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(self.display_buttons(theme, cx));
        let cards = if entries.is_empty() {
            self.empty_library(section, searching, theme, cx)
                .into_any_element()
        } else if self.library.data.list_view {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(
                    entries
                        .iter()
                        .enumerate()
                        .map(|(i, entry)| self.entry_card(i, entry, None, theme, cx)),
                )
                .into_any_element()
        } else {
            let columns = if section == Section::Home
                && !searching
                && entries.len() == 1
                && content >= px(680.)
            {
                1
            } else if content >= px(680.) {
                3
            } else {
                2
            };
            let card_width = (content - px(CARD_GAP * (columns - 1) as f32)) / columns as f32;
            div()
                .flex()
                .flex_col()
                .gap(px(CARD_GAP))
                .children(entries.chunks(columns).enumerate().map(|(row, chunk)| {
                    div()
                        .flex()
                        .gap(px(CARD_GAP))
                        .w_full()
                        .children(chunk.iter().enumerate().map(|(col, entry)| {
                            self.entry_card(row * columns + col, entry, Some(card_width), theme, cx)
                        }))
                }))
                .into_any_element()
        };
        let page = div()
            .w(content)
            .min_w_0()
            .flex()
            .flex_col()
            .pt(px(30.))
            .pb(px(35.))
            .gap(px(22.))
            .child(
                div()
                    .text_size(px(31.))
                    .font_weight(FontWeight::BOLD)
                    .child(section.title()),
            )
            .when(section == Section::Home && !searching, |page| {
                page.child(self.quick_actions(theme, cx))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(header)
                    .child(cards),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.library_header(theme, window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.navigation(section, rail_width, theme, cx))
                    .child(crate::scrollbar::beside(
                        div()
                            .id(("library-scroll", section as usize))
                            .track_scroll(&self.library_scroll)
                            .flex()
                            .justify_center()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_y_scroll()
                            .bg(rgb(theme.chrome))
                            .child(page),
                        &self.library_scroll,
                        "library-scrollbar",
                        theme,
                        cx,
                    )),
            )
            .child(self.library_footer(theme))
    }

    fn library_header(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .w_full()
            .h(px(60.))
            .flex_shrink_0()
            .px(px(22.))
            .flex()
            .items_center()
            .gap(px(16.))
            .border_b_1()
            .border_color(rgb(theme.line))
            .child(brand())
            .child(div().flex_1())
            .when(self.editor_open, |row| {
                row.child(
                    command("resume-document", theme, false, !self.busy)
                        .h(px(34.))
                        .px(px(10.))
                        .gap(px(7.))
                        .child(icon(Icon::Document, theme.muted))
                        .child("Back to editor")
                        .when(self.dirty(), |button| button.child(dot(theme.accent)))
                        .on_click(cx.listener(|view, _, window, cx| view.show_editor(window, cx))),
                )
            })
            .child(search::field(self.search.clone(), theme, window, cx))
            .child(self.theme_button(theme, cx))
    }

    fn navigation(
        &self,
        current: Section,
        width: Pixels,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let sections = [
            (Section::Home, Icon::Home),
            (Section::Recent, Icon::Clock),
            (Section::Documents, Icon::Document),
            (Section::Favorites, Icon::Star),
        ];
        let compact = width < px(100.);
        div()
            .w(width)
            .flex_shrink_0()
            .bg(rgb(theme.rail))
            .border_r_1()
            .border_color(rgb(theme.line))
            .px(px(10.))
            .pt(px(21.))
            .flex()
            .flex_col()
            .gap(px(5.))
            .children(sections.into_iter().map(|(section, glyph)| {
                let selected = current == section;
                command(("library-nav", section as usize), theme, selected, true)
                    .h(px(38.))
                    .w_full()
                    .gap(px(9.))
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .child(icon(
                        glyph,
                        if selected { theme.accent } else { theme.muted },
                    ))
                    .when(compact, |button| button.justify_center())
                    .when(!compact, |button| button.px(px(12.)).child(section.label()))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.show_library(section, window, cx)
                    }))
            }))
    }

    fn quick_actions(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let new = action(
            "quick-new",
            "New document",
            "Start with a blank page",
            Icon::Plus,
            theme,
            true,
            !self.busy,
        )
        .on_click(cx.listener(|view, _, window, cx| view.new_file(window, cx)));
        let open = action(
            "quick-open",
            "Open or import",
            "Word, PDF, Glyph or text",
            Icon::Upload,
            theme,
            false,
            !self.busy,
        )
        .on_click(cx.listener(|view, _, window, cx| view.open_file(window, cx)));
        div()
            .flex()
            .w_full()
            .gap(px(CARD_GAP))
            .child(new)
            .child(open)
    }

    fn display_buttons(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(7.))
            .border_1()
            .border_color(rgb(theme.line))
            .bg(rgb(theme.panel))
            .children(
                [(false, Icon::Grid), (true, Icon::List)]
                    .into_iter()
                    .map(|(list, glyph)| {
                        let selected = self.library.data.list_view == list;
                        command(("library-view", u64::from(list)), theme, selected, true)
                            .w(px(29.))
                            .h(px(27.))
                            .px_0()
                            .justify_center()
                            .child(icon(
                                glyph,
                                if selected { theme.accent } else { theme.muted },
                            ))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.library.data.list_view = list;
                                view.library.persist();
                                cx.notify();
                            }))
                    }),
            )
    }

    fn empty_library(
        &self,
        section: Section,
        searching: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let (heading, detail) = if searching {
            ("No matching documents", "Try a different name.")
        } else if section == Section::Favorites {
            ("No favorites yet", "Star a document to find it here.")
        } else {
            (
                "No documents here yet",
                "Open or save a Glyph document to add it to your library.",
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(13.))
            .p(px(21.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(theme.line))
            .bg(rgb(theme.panel))
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .items_center()
                    .child(theme_icon(Icon::Document, theme))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(heading))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(theme.muted))
                                    .child(detail),
                            ),
                    ),
            )
            .when(!searching && section == Section::Home, |panel| {
                panel.child(
                    command("example-document", theme, false, !self.busy)
                        .h(px(31.))
                        .w(px(155.))
                        .justify_center()
                        .text_color(rgb(theme.accent))
                        .border_1()
                        .border_color(rgb(theme.line))
                        .child("Open sample document")
                        .on_click(cx.listener(|view, _, window, cx| view.open_example(window, cx))),
                )
            })
    }

    fn entry_card(
        &self,
        i: usize,
        entry: &Entry,
        width: Option<Pixels>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = entry.title();
        let path = entry.path.clone();
        let preview = self.library.previews.get(&path).and_then(Option::as_ref);
        let favorite_color = if entry.starred {
            theme.accent
        } else {
            theme.muted
        };
        let star = command(("star-document", i), theme, entry.starred, true)
            .w(px(29.))
            .h(px(29.))
            .px_0()
            .justify_center()
            .child(icon(Icon::Star, favorite_color))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.library.star(&path);
                cx.notify();
            }));

        let featured = width.is_some_and(|w| w >= px(680.));
        let opened = if featured {
            format!("{}  ·  {}", entry.format_label(), entry.opened_label())
        } else {
            entry.opened_label()
        };
        let path = entry.path.clone();
        let name = command(("open-entry", i), theme, false, !self.busy)
            .h(if featured { px(184.) } else { px(42.) })
            .flex_1()
            .min_w_0()
            .px(px(7.))
            .gap(px(10.))
            .when(width.is_none(), |row| {
                row.child(theme_icon(Icon::Document, theme))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .flex_1()
                    .gap(px(2.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .min_w_0()
                            .truncate()
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(theme.muted))
                            .child(opened),
                    )
                    .when(featured, |info| {
                        info.gap(px(9.))
                            .children(preview.and_then(Preview::excerpt_line).map(|line| {
                                div()
                                    .min_w_0()
                                    .text_color(rgb(theme.muted))
                                    .truncate()
                                    .child(line.to_owned())
                            }))
                            .child(
                                div()
                                    .text_color(rgb(theme.accent))
                                    .child("Open document  →"),
                            )
                    }),
            )
            .on_click(
                cx.listener(move |view, _, window, cx| view.open_recent(path.clone(), window, cx)),
            );
        let menu_path = entry.path.clone();
        let more = command(("document-actions", i), theme, false, !self.busy)
            .size(px(29.))
            .px_0()
            .flex_shrink_0()
            .justify_center()
            .child("⋯")
            .on_click(
                cx.listener(move |view, event: &gpui::ClickEvent, window, cx| {
                    view.show_entry_menu(menu_path.clone(), event.position(), window, cx);
                    cx.stop_propagation();
                }),
            );
        let row = div()
            .flex()
            .items_center()
            .min_w_0()
            .w_full()
            .gap(px(5.))
            .child(name)
            .child(star)
            .child(more);
        let menu_path = entry.path.clone();
        let card = div()
            .id(("library-entry", i))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, event: &gpui::MouseDownEvent, window, cx| {
                    view.show_entry_menu(menu_path.clone(), event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .flex()
            .flex_col()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(9.))
            .border_1()
            .border_color(rgb(theme.line))
            .bg(rgb(theme.panel));
        if let Some(width) = width {
            let path = entry.path.clone();
            let thumbnail = div()
                .id(("open-thumbnail", i))
                .when(featured, |tile| tile.w(width / 3.).flex_shrink_0())
                .when(!featured, |tile| tile.w_full())
                .h(px(204.))
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(theme.cover))
                .cursor_pointer()
                .hover(move |style| style.bg(rgb(theme.hover)))
                .child(page_preview(preview, title, width, theme))
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.open_recent(path.clone(), window, cx)
                }));
            card.w(width)
                .when(featured, |card| card.flex_row().items_center())
                .child(thumbnail)
                .child(
                    div()
                        .min_w_0()
                        .when(featured, |details| details.flex_1().px(px(18.)))
                        .when(!featured, |details| details.px(px(5.)))
                        .py(px(4.))
                        .child(row),
                )
                .into_any_element()
        } else {
            card.w_full()
                .child(div().px(px(7.)).py(px(4.)).child(row))
                .into_any_element()
        }
    }

    fn library_footer(&self, theme: Theme) -> impl IntoElement {
        let (message, color) = match &self.status {
            Some((message, true)) => (message.clone(), theme.alert),
            Some((message, false)) => (
                message.clone(),
                if self.busy {
                    theme.accent
                } else {
                    theme.positive
                },
            ),
            _ if self.dirty() => ("Unsaved changes in the editor".into(), theme.accent),
            _ => match self.library.error() {
                Some(error) => (error, theme.alert),
                None => ("Stored on this device".into(), theme.positive),
            },
        };
        div()
            .h(px(30.))
            .flex_shrink_0()
            .w_full()
            .flex()
            .items_center()
            .gap(px(7.))
            .px(px(19.))
            .border_t_1()
            .border_color(rgb(theme.line))
            .text_color(rgb(theme.muted))
            .text_size(px(11.))
            .child(dot(color))
            .child(div().min_w_0().truncate().child(message))
    }

    fn request_previews(&mut self, entries: &[Entry], cx: &mut Context<Self>) {
        let paths = entries
            .iter()
            .filter(|entry| !self.library.previews.contains_key(&entry.path))
            .map(|entry| entry.path.clone())
            .collect::<Vec<PathBuf>>();
        if paths.is_empty() {
            return;
        }
        for path in &paths {
            self.library.previews.insert(path.clone(), None);
        }
        let task = cx.background_executor().spawn(async move {
            paths
                .into_iter()
                .filter_map(|path| {
                    let preview = Preview::read_path(&path)?;
                    Some((path, preview))
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |view, cx| {
            let previews = task.await;
            let _ = view.update(cx, |view, cx| {
                for (path, preview) in previews {
                    if let Some(slot) = view.library.previews.get_mut(&path)
                        && slot.is_none()
                    {
                        *slot = Some(preview);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn action(
    id: &'static str,
    title: &'static str,
    detail: &'static str,
    glyph: Icon,
    theme: Theme,
    primary: bool,
    enabled: bool,
) -> gpui::Stateful<Div> {
    let background = if primary { theme.tint } else { theme.panel };
    let border = if primary { theme.cover } else { theme.line };
    command(id, theme, false, enabled)
        .flex_1()
        .min_w_0()
        .h(px(107.))
        .rounded(px(9.))
        .px(px(15.))
        .gap(px(12.))
        .bg(rgb(background))
        .border_1()
        .border_color(rgb(border))
        .child(theme_icon(glyph, theme))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .min_w_0()
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(theme.muted))
                        .child(detail),
                ),
        )
}

fn theme_icon(glyph: Icon, theme: Theme) -> Div {
    div()
        .size(px(32.))
        .flex_shrink_0()
        .rounded(px(7.))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(theme.tint))
        .child(icon(glyph, theme.accent))
}

fn page_preview(preview: Option<&Preview>, filename: String, width: Pixels, theme: Theme) -> Div {
    let page = div()
        .w((width - px(28.)).min(px(152.)))
        .h(px(177.))
        .rounded(px(3.))
        .p(px(15.))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(5.))
        .border_1()
        .border_color(rgb(0xe4deeb))
        .bg(rgb(0xfffdfa))
        .text_color(rgb(0x292334))
        .shadow_md();
    if let Some(preview) = preview {
        let title = if preview.title.is_empty() {
            filename
        } else {
            preview.title.clone()
        };
        page.child(
            div()
                .text_size(px(9.))
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .children(preview.paragraphs.iter().map(|text| {
            div()
                .text_size(px(6.7))
                .line_height(px(10.))
                .child(text.clone())
        }))
    } else {
        page.justify_center()
            .items_center()
            .child(icon(Icon::Document, theme.accent_fill))
            .child(div().text_size(px(9.)).min_w_0().truncate().child(filename))
    }
}
