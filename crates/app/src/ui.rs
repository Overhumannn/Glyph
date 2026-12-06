use glyph_document::Kind;
use gpui::{
    Context, Div, ElementId, FontWeight, MouseButton, PathBuilder, Pixels, Resource, SharedString,
    Stateful, Window, canvas, div, img, point, prelude::*, px, rgb,
};

use crate::{
    LOGO, Screen, Workspace,
    library::Section,
    page,
    theme::{Appearance, Theme},
};

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(crate) enum Branch {
    Tab(glyph_document::BlockId),
    Heading(glyph_document::BlockId),
}

fn heading_level(kind: Kind) -> Option<u8> {
    match kind {
        Kind::Title => Some(0),
        Kind::Heading1 => Some(1),
        Kind::Heading2 => Some(2),
        Kind::Heading3 => Some(3),
        Kind::Body => None,
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.schedule_recovery(window, cx);
        #[cfg(all(windows, feature = "perf-probes"))]
        crate::perf::scene(
            self.screen,
            self.editor.revision(),
            self.entry_menu.is_some(),
        );
        let theme = self.library.data.appearance.colors(matches!(
            window.appearance(),
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
        ));
        let content = match self.screen {
            Screen::Opening => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(theme.muted))
                .child("Opening document…")
                .into_any_element(),
            Screen::Library(section) => self
                .dashboard(section, theme, window, cx)
                .into_any_element(),
            Screen::Editor => self.editor_screen(theme, window, cx).into_any_element(),
            Screen::Pdf => self.pdf_screen(theme, window, cx).into_any_element(),
        };
        div()
            .id("glyph")
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, _, cx| {
                    view.scroll_drag = None;
                    if std::mem::take(&mut view.dragging) {
                        view.apply_paint(cx);
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, _, _| {
                    view.dragging = false;
                    view.scroll_drag = None;
                }),
            )
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(theme.chrome))
            .text_color(rgb(theme.ink))
            .font_family(".SystemUIFont")
            .text_size(px(13.))
            .child(content)
            .children(self.entry_overlay(theme, window, cx))
            .when(matches!(self.screen, Screen::Editor), |root| {
                root.children(self.control_overlay(theme, window, cx))
            })
            .when(self.theme_open, |root| {
                root.child(self.theme_picker(theme, cx))
            })
    }
}

impl Workspace {
    fn editor_screen(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let width = window.viewport_size().width;
        let rail_width = if self.outline_visible {
            (width * 0.21).clamp(px(180.), px(242.))
        } else {
            px(0.)
        };
        let base_width = (width - rail_width - px(74.)).min(px(754.));
        let scale = f32::from(self.zoom) / 100.;
        let setup = self.editor.document().page_setup();
        let dim = |twips: u16| px(f32::from(twips) / 15. * scale);
        let paper_width = setup.map_or(base_width * scale, |p| dim(p.width));
        let fallback_gutter = if base_width > px(665.) {
            px(73.)
        } else {
            px(49.)
        } * scale;
        let gutter = setup.map_or(fallback_gutter, |p| dim(p.left));
        let right = setup.map_or(gutter, |p| dim(p.right));
        let text_width = (paper_width - gutter - right - px(2.)).max(px(12.));
        let layout = self.cache.prepare(
            self.editor.document(),
            self.editor.revision(),
            text_width,
            page::PageStyle {
                ink: theme.ink,
                paper: theme.paper,
                zoom: self.zoom,
                setup,
            },
            window,
        );
        let words = layout.words;
        let page = div()
            .id("paper")
            .w(paper_width)
            .flex_shrink_0()
            .min_h(setup.map_or(px(882. * scale), |p| dim(p.height)))
            .pt(setup.map_or(px(64. * scale), |p| dim(p.top)))
            .pb(setup.map_or(px(74. * scale), |p| dim(p.bottom)))
            .pl(gutter)
            .pr(right)
            .bg(rgb(theme.paper))
            .border_1()
            .border_color(rgb(theme.line))
            .rounded(px(7.))
            .shadow_md()
            .cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .child(page::surface(cx.entity(), layout, theme));

        let writing_area = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(self.ruler_visible, |area| {
                area.child(self.ruler(theme, width - rail_width, paper_width, gutter, cx))
            })
            .child(crate::scrollbar::beside(
                div()
                    .id("writing-area")
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .bg(rgb(theme.canvas))
                    .overflow_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .flex()
                            .min_w_full()
                            .w(paper_width + px(42.))
                            .justify_center()
                            .pt(px(38.))
                            .pb(px(46.))
                            .child(page),
                    ),
                &self.scroll,
                "page-scrollbar",
                theme,
                cx,
            ));

        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.header(theme, cx))
            .child(self.editor_controls(theme, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .when(rail_width > px(0.), |area| {
                        area.child(self.outline(theme, rail_width, window, cx))
                    })
                    .child(writing_area),
            )
            .child(self.footer(theme, words))
    }
}

impl Workspace {
    pub(crate) fn header(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = !self.busy;
        let file = self.path.as_ref().or(self.source_path.as_ref());
        let starred = file.is_some_and(|path| self.library.is_starred(path));
        let new = command("new-file", theme, false, enabled)
            .child(icon(Icon::Plus, theme.muted))
            .child("New")
            .on_click(cx.listener(|view, _, window, cx| view.new_file(window, cx)));
        let open = command("open-file", theme, false, enabled)
            .child(icon(Icon::Folder, theme.muted))
            .child("Open")
            .on_click(cx.listener(|view, _, window, cx| view.open_file(window, cx)));
        let save = command("save-file", theme, false, enabled)
            .px(px(12.))
            .bg(rgb(theme.accent_fill))
            .text_color(rgb(0xffffff))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(move |style| style.bg(rgb(theme.accent_hover)))
            .child(icon(Icon::Save, 0xffffff))
            .child("Save")
            .on_click(cx.listener(|view, _, window, cx| view.save(false, window, cx)));
        div()
            .h(px(58.))
            .flex_shrink_0()
            .w_full()
            .px(px(19.))
            .flex()
            .items_center()
            .gap(px(23.))
            .border_b_1()
            .border_color(rgb(theme.line))
            .child(
                command("back-to-library", theme, false, enabled)
                    .h(px(38.))
                    .child(icon(Icon::Back, theme.muted))
                    .child(brand())
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.show_library(Section::Home, window, cx)
                    })),
            )
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .min_w_0()
                            .gap(px(7.))
                            .px(px(10.))
                            .h(px(29.))
                            .rounded(px(6.))
                            .bg(rgb(theme.rail))
                            .text_color(rgb(theme.muted))
                            .child(icon(Icon::Document, theme.muted))
                            .child(div().min_w_0().truncate().child(self.title()))
                            .when(self.dirty(), |tab| tab.child(dot(theme.accent))),
                    )
                    .when(file.is_some(), |tab| {
                        tab.child(
                            command("favorite-document", theme, starred, enabled)
                                .size(px(28.))
                                .px_0()
                                .justify_center()
                                .child(icon(
                                    Icon::Star,
                                    if starred { theme.accent } else { theme.muted },
                                ))
                                .tooltip(move |_, cx| {
                                    cx.new(|_| Tip {
                                        text: if starred {
                                            "Remove from Favorites"
                                        } else {
                                            "Add to Favorites"
                                        }
                                        .into(),
                                        theme,
                                    })
                                    .into()
                                })
                                .on_click(cx.listener(
                                    |view, event: &gpui::ClickEvent, window, cx| {
                                        view.run_control(
                                            crate::controls::Action::Star,
                                            event.position(),
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .flex_shrink_0()
                    .when(self.original_pdf.is_some(), |actions| {
                        actions.child(
                            command("original-pdf", theme, false, enabled)
                                .child("Original PDF")
                                .on_click(cx.listener(|view, _, window, cx| {
                                    view.show_original_pdf(window, cx)
                                })),
                        )
                    })
                    .child(new)
                    .child(open)
                    .when(!matches!(self.screen, Screen::Pdf), |actions| {
                        actions.child(save)
                    })
                    .child(div().w(px(5.)))
                    .child(self.theme_button(theme, cx)),
            )
    }

    pub(crate) fn theme_button(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let glyph = Icon::Palette;
        command("appearance", theme, self.theme_open, true)
            .size(px(34.))
            .justify_center()
            .px_0()
            .border_1()
            .border_color(rgb(theme.line))
            .child(icon(glyph, theme.muted))
            .tooltip(move |_, cx| {
                cx.new(|_| Tip {
                    text: "Appearance".into(),
                    theme,
                })
                .into()
            })
            .on_click(cx.listener(|view, _, _, cx| {
                view.controls.close();
                view.theme_open = !view.theme_open;
                cx.notify();
            }))
    }

    fn theme_picker(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let theme_cards = Appearance::OPTIONS.into_iter().map(|appearance| {
            let (icon_bg, icon_ink) = if appearance == Appearance::System {
                (theme.panel, theme.muted)
            } else {
                let palette = appearance.colors(false);
                (palette.tint, palette.accent)
            };
            let selected = self.library.data.appearance == appearance;
            command(("theme-option", appearance as usize), theme, selected, true)
                .h(px(32.))
                .w_full()
                .px(px(9.))
                .child(
                    div()
                        .size(px(23.))
                        .flex_shrink_0()
                        .rounded(px(5.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(icon_bg))
                        .child(icon(appearance_icon(appearance), icon_ink)),
                )
                .child(div().flex_1().child(appearance.label()))
                .when(selected, |option| {
                    option.child(icon(Icon::Check, theme.accent))
                })
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.library.data.appearance = appearance;
                    view.library.persist();
                    view.theme_open = false;
                    view.focus.focus(window);
                    cx.notify();
                }))
        });
        div()
            .occlude()
            .absolute()
            .top(px(55.))
            .right(px(24.))
            .w(px(185.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .p(px(7.))
            .bg(rgb(theme.chrome))
            .border_1()
            .border_color(rgb(theme.line))
            .rounded(px(9.))
            .shadow_lg()
            .child(
                div()
                    .px(px(9.))
                    .py(px(5.))
                    .text_size(px(11.))
                    .text_color(rgb(theme.muted))
                    .child("Appearance"),
            )
            .children(theme_cards)
    }

    fn fold_button(
        &self,
        branch: Branch,
        id: impl Into<ElementId>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let closed = self.folded.contains(&branch);
        command(id, theme, false, true)
            .w(px(23.))
            .h(px(26.))
            .flex_shrink_0()
            .px_0()
            .justify_center()
            .child(icon(
                if closed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                theme.muted,
            ))
            .tooltip(move |_, cx| {
                cx.new(|_| Tip {
                    text: if closed {
                        "Развернуть раздел"
                    } else {
                        "Свернуть раздел"
                    }
                    .into(),
                    theme,
                })
                .into()
            })
            .on_click(cx.listener(move |view, _, _, cx| {
                if !view.folded.remove(&branch) {
                    view.folded.insert(branch);
                }
                cx.notify();
            }))
    }

    fn outline(
        &self,
        theme: Theme,
        width: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let doc = self.editor.document();
        let blocks = doc.blocks();
        let head = self.editor.selection().head;
        let active = doc
            .block_index(head.block)
            .and_then(|i| blocks[..=i].iter().rev().find(|p| p.kind() != Kind::Body))
            .map(|p| p.id());
        let tab_branch = Branch::Tab(self.editor.tab_id(self.editor.active_index()));
        let mut headings = blocks
            .iter()
            .enumerate()
            .filter_map(|(index, block)| {
                heading_level(block.kind()).map(|level| (index, block, level))
            })
            .peekable();
        let has_headings = headings.peek().is_some();
        let mut items = Vec::new();
        if !self.folded.contains(&tab_branch) {
            let mut hidden_below = None;
            while let Some((index, block, level)) = headings.next() {
                if hidden_below.is_some_and(|parent| level > parent) {
                    continue;
                }
                let has_children = headings.peek().is_some_and(|(_, _, next)| *next > level);
                let branch = Branch::Heading(block.id());
                hidden_below = (has_children && self.folded.contains(&branch)).then_some(level);
                let label: SharedString = if block.text().trim().is_empty() {
                    "Untitled heading".into()
                } else {
                    block.text().chars().take(100).collect::<String>().into()
                };
                let pos = block.position(0);
                let selected = active == Some(block.id());
                let mut row = div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .w_full()
                    .pl(px(f32::from(level.saturating_sub(1)) * 10.));
                if has_children {
                    row = row.child(self.fold_button(branch, ("fold-heading", index), theme, cx));
                } else {
                    row = row.child(
                        div()
                            .w(px(23.))
                            .flex_shrink_0()
                            .flex()
                            .justify_center()
                            .child(icon(Icon::Branch, theme.muted)),
                    );
                }
                items.push(
                    row.child(
                        command(("outline", index), theme, selected, !self.busy)
                            .flex_1()
                            .min_w_0()
                            .px(px(4.))
                            .text_size(px(12.))
                            .child(div().min_w_0().truncate().child(label))
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.jump_to(pos, window, cx)
                            })),
                    ),
                );
            }
        }
        let query = self.tab_filter.read(cx).text().trim().to_lowercase();
        let mut rows = div()
            .id("outline-items")
            .track_scroll(&self.outline_scroll)
            .min_w_0()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(3.));
        let mut headings = Some(items);
        let mut any = false;
        let mut hidden_below = None;
        for index in 0..self.editor.tab_count() {
            let depth = self.editor.tab_depth(index);
            if query.is_empty() && hidden_below.is_some_and(|d| depth > d) {
                continue;
            }
            let branch = Branch::Tab(self.editor.tab_id(index));
            let children =
                index + 1 < self.editor.tab_count() && self.editor.tab_depth(index + 1) > depth;
            hidden_below = (children && self.folded.contains(&branch)).then_some(depth);
            let name = self.editor.tab_name(index);
            if !name.to_lowercase().contains(&query) {
                continue;
            }
            any = true;
            let selected = index == self.editor.active_index();
            let label = SharedString::from(name.to_owned());
            let row = div()
                .w_full()
                .pl(px(f32::from(depth.min(8)) * 13.))
                .flex()
                .items_center()
                .rounded(px(8.))
                .flex_shrink_0()
                .when(selected, |r| r.bg(rgb(theme.tint)))
                .when(children || (selected && has_headings), |r| {
                    r.child(self.fold_button(branch, ("fold-tab", index), theme, cx))
                })
                .when(depth > 0 && !children && !(selected && has_headings), |r| {
                    r.child(div().w(px(23.)).flex_shrink_0())
                })
                .child(
                    command(("document-tab", index), theme, selected, !self.busy)
                        .flex_1()
                        .min_w_0()
                        .justify_start()
                        .child(icon(
                            Icon::Document,
                            if selected { theme.accent } else { theme.muted },
                        ))
                        .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                        .tooltip(move |_, cx| {
                            cx.new(|_| Tip {
                                text: label.clone(),
                                theme,
                            })
                            .into()
                        })
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.switch_tab(index, window, cx)
                        })),
                )
                .when(selected, |r| {
                    r.child(
                        command("add-child-tab", theme, false, !self.busy)
                            .w(px(22.))
                            .px_0()
                            .justify_center()
                            .child(icon(Icon::Plus, theme.muted))
                            .tooltip(move |_, cx| {
                                cx.new(|_| Tip {
                                    text: "Добавить подвкладку".into(),
                                    theme,
                                })
                                .into()
                            })
                            .on_click(cx.listener(|v, _, w, cx| v.create_subtab(w, cx))),
                    )
                    .child(
                        command("rename-tab", theme, true, !self.busy)
                            .w(px(29.))
                            .px_0()
                            .justify_center()
                            .child(icon(Icon::Highlight, theme.accent))
                            .tooltip(move |_, cx| {
                                cx.new(|_| Tip {
                                    text: "Переименовать вкладку".into(),
                                    theme,
                                })
                                .into()
                            })
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.show_controls(
                                    crate::controls::Menu::RenameTab,
                                    point(px(24.), px(130.)),
                                    window,
                                    cx,
                                )
                            })),
                    )
                });
            rows = rows.child(row);
            if selected && !self.folded.contains(&tab_branch) {
                rows = rows.child(
                    div()
                        .pl(px(5. + f32::from(depth.min(8)) * 13.))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .children(headings.take().unwrap_or_default()),
                );
            }
        }
        if !any {
            rows = rows.child(
                div()
                    .p(px(8.))
                    .text_sm()
                    .text_color(rgb(theme.muted))
                    .child("Вкладок не найдено"),
            );
        }
        div()
            .id("outline-rail")
            .w(width)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(rgb(theme.rail))
            .border_r_1()
            .border_color(rgb(theme.line))
            .pt(px(14.))
            .pb(px(8.))
            .px(px(11.))
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl(px(4.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Вкладки в документе"),
                    )
                    .child(
                        command("add-document-tab", theme, false, !self.busy)
                            .size(px(29.))
                            .px_0()
                            .justify_center()
                            .child(icon(Icon::Plus, theme.accent))
                            .tooltip(move |_, cx| {
                                cx.new(|_| Tip {
                                    text: "Создать вкладку".into(),
                                    theme,
                                })
                                .into()
                            })
                            .on_click(
                                cx.listener(|view, _, window, cx| view.create_tab(window, cx)),
                            ),
                    ),
            )
            .child(crate::search::text_field(
                self.tab_filter.clone(),
                "tab-filter",
                "Поиск вкладок",
                theme,
                window,
                cx,
            ))
            .child(crate::scrollbar::beside(
                rows,
                &self.outline_scroll,
                "outline-scrollbar",
                theme,
                cx,
            ))
            .child(
                command("find-in-document", theme, false, !self.busy)
                    .w_full()
                    .justify_start()
                    .child(icon(Icon::Search, theme.muted))
                    .child("Поиск по документу")
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.show_controls(
                            crate::controls::Menu::Find,
                            point(px(24.), px(114.)),
                            window,
                            cx,
                        )
                    })),
            )
    }

    fn footer(&self, theme: Theme, words: usize) -> impl IntoElement {
        let (status, color) = match &self.status {
            Some((message, true)) => (message.as_str(), theme.alert),
            Some((message, false)) => (message.as_str(), theme.positive),
            None if self.dirty() => ("Unsaved changes", theme.accent),
            None if self.path.is_some() => ("Saved locally", theme.positive),
            None => ("Local document", theme.positive),
        };
        let blocks = self.editor.document().blocks().len();
        div()
            .flex_shrink_0()
            .h(px(29.))
            .px(px(17.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(14.))
            .border_t_1()
            .border_color(rgb(theme.line))
            .text_size(px(11.))
            .text_color(rgb(theme.muted))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(7.))
                    .child(dot(color))
                    .child(div().min_w_0().truncate().child(status.to_owned())),
            )
            .child(div().flex_shrink_0().child(format!(
                "{words} {}",
                if words == 1 { "word" } else { "words" }
            )))
            .child(div().flex_shrink_0().child(format!(
                "{blocks} {}",
                if blocks == 1 {
                    "paragraph"
                } else {
                    "paragraphs"
                }
            )))
    }
}

pub(crate) fn brand() -> Div {
    let logo = img(gpui::ImageSource::Resource(Resource::Embedded(LOGO.into())))
        .absolute()
        .size(px(31.));
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .flex_shrink_0()
        .child(
            div()
                .relative()
                .size(px(31.))
                .rounded(px(8.))
                .bg(rgb(0xf6f6f6))
                .overflow_hidden()
                .child(logo),
        )
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::BOLD)
                .child("Glyph"),
        )
}

pub(crate) fn dot(color: u32) -> Div {
    div()
        .size(px(6.))
        .flex_shrink_0()
        .rounded_full()
        .bg(rgb(color))
}

pub(crate) fn separator(theme: Theme) -> Div {
    div().w(px(1.)).h(px(16.)).bg(rgb(theme.line))
}

pub(crate) fn command(
    id: impl Into<ElementId>,
    theme: Theme,
    selected: bool,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(8.))
        .rounded(px(6.))
        .when(selected, |button| {
            button.bg(rgb(theme.tint)).text_color(rgb(theme.accent))
        })
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(rgb(if selected { theme.tint } else { theme.hover })))
        })
        .when(!enabled, |button| button.opacity(0.46))
}

pub(crate) struct Tip {
    pub(crate) text: SharedString,
    pub(crate) theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(5.))
            .shadow_md()
            .bg(rgb(self.theme.chrome))
            .border_1()
            .border_color(rgb(self.theme.line))
            .text_color(rgb(self.theme.ink))
            .text_size(px(11.))
            .child(self.text.clone())
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Plus,
    Folder,
    Save,
    Document,
    Undo,
    Redo,
    Monitor,
    Palette,
    Sun,
    Moon,
    Book,
    Bolt,
    Branch,
    Back,
    Check,
    Clock,
    Grid,
    Home,
    List,
    Search,
    Star,
    Upload,
    Print,
    Spell,
    Paint,
    Highlight,
    Link,
    Image,
    Comment,
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignJustify,
    Spacing,
    IndentOut,
    IndentIn,
    Clear,
    ChevronUp,
    ChevronDown,
    ChevronRight,
}

fn appearance_icon(appearance: Appearance) -> Icon {
    match appearance {
        Appearance::System => Icon::Monitor,
        Appearance::Light => Icon::Sun,
        Appearance::Dark => Icon::Moon,
        Appearance::Sepia => Icon::Book,
        Appearance::Cyberpunk => Icon::Bolt,
    }
}

pub(crate) fn icon(kind: Icon, color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let shapes: &[&[(f32, f32)]] = match kind {
                Icon::ChevronUp => &[&[(3., 10.), (8., 5.), (13., 10.)]],
                Icon::ChevronRight => &[&[(5., 3.), (10., 8.), (5., 13.)]],
                Icon::ChevronDown => &[&[(3., 6.), (8., 11.), (13., 6.)]],
                Icon::Print => &[
                    &[(4., 5.5), (4., 2.), (12., 2.), (12., 5.5)],
                    &[
                        (4., 11.),
                        (2., 11.),
                        (2., 6.),
                        (14., 6.),
                        (14., 11.),
                        (12., 11.),
                    ],
                    &[(4., 9.5), (12., 9.5), (12., 14.), (4., 14.), (4., 9.5)],
                ],
                Icon::Spell => &[
                    &[(2., 11.), (5.5, 2.), (9., 11.)],
                    &[(3.5, 7.5), (7.5, 7.5)],
                    &[(8.8, 11.5), (10.8, 13.5), (14.4, 8.3)],
                ],
                Icon::Paint => &[
                    &[(2., 3.), (11., 3.), (11., 7.), (2., 7.), (2., 3.)],
                    &[(11., 5.), (14., 5.), (14., 8.5), (8., 8.5), (8., 13.5)],
                ],
                Icon::Highlight => &[
                    &[
                        (4., 11.),
                        (4.9, 7.8),
                        (11., 1.7),
                        (14., 4.7),
                        (7.9, 10.8),
                        (4., 11.),
                    ],
                    &[(5.2, 7.7), (8.1, 10.6)],
                ],
                Icon::Link => &[
                    &[
                        (7., 5.2),
                        (9.6, 2.6),
                        (12.1, 2.6),
                        (13.4, 3.9),
                        (13.4, 6.4),
                        (10.8, 9.),
                    ],
                    &[
                        (9., 10.8),
                        (6.4, 13.4),
                        (3.9, 13.4),
                        (2.6, 12.1),
                        (2.6, 9.6),
                        (5.2, 7.),
                    ],
                    &[(5.4, 10.6), (10.6, 5.4)],
                ],
                Icon::Image => &[
                    &[(2., 3.), (14., 3.), (14., 13.), (2., 13.), (2., 3.)],
                    &[(2., 11.), (6., 7.), (9., 10.), (11., 8.), (14., 11.)],
                    &[(10., 5.5), (11., 5.5)],
                ],
                Icon::Comment => &[
                    &[
                        (2., 3.),
                        (14., 3.),
                        (14., 11.),
                        (7., 11.),
                        (4., 14.),
                        (4., 11.),
                        (2., 11.),
                        (2., 3.),
                    ],
                    &[(5., 6.), (11., 6.)],
                    &[(5., 8.5), (9., 8.5)],
                ],
                Icon::AlignLeft => &[
                    &[(2., 3.), (14., 3.)],
                    &[(2., 6.3), (10., 6.3)],
                    &[(2., 9.6), (14., 9.6)],
                    &[(2., 13.), (10., 13.)],
                ],
                Icon::AlignCenter => &[
                    &[(2., 3.), (14., 3.)],
                    &[(4., 6.3), (12., 6.3)],
                    &[(2., 9.6), (14., 9.6)],
                    &[(4., 13.), (12., 13.)],
                ],
                Icon::AlignRight => &[
                    &[(2., 3.), (14., 3.)],
                    &[(6., 6.3), (14., 6.3)],
                    &[(2., 9.6), (14., 9.6)],
                    &[(6., 13.), (14., 13.)],
                ],
                Icon::AlignJustify => &[
                    &[(2., 3.), (14., 3.)],
                    &[(2., 6.3), (14., 6.3)],
                    &[(2., 9.6), (14., 9.6)],
                    &[(2., 13.), (14., 13.)],
                ],
                Icon::Spacing => &[
                    &[(4.1, 2.5), (4.1, 13.5)],
                    &[(1.7, 4.9), (4.1, 2.5), (6.5, 4.9)],
                    &[(1.7, 11.1), (4.1, 13.5), (6.5, 11.1)],
                    &[(9., 4.), (14., 4.)],
                    &[(9., 8.), (14., 8.)],
                    &[(9., 12.), (14., 12.)],
                ],
                Icon::IndentOut => &[
                    &[(2., 3.), (14., 3.)],
                    &[(8., 6.3), (14., 6.3)],
                    &[(8., 9.6), (14., 9.6)],
                    &[(2., 13.), (14., 13.)],
                    &[(5., 5.6), (2.5, 8.), (5., 10.4)],
                ],
                Icon::IndentIn => &[
                    &[(2., 3.), (14., 3.)],
                    &[(8., 6.3), (14., 6.3)],
                    &[(8., 9.6), (14., 9.6)],
                    &[(2., 13.), (14., 13.)],
                    &[(2.5, 5.6), (5., 8.), (2.5, 10.4)],
                ],
                Icon::Clear => &[
                    &[(3., 3.5), (12., 3.5)],
                    &[(7.5, 3.5), (7.5, 9.5)],
                    &[(11., 9.), (15., 13.)],
                    &[(11., 13.), (15., 9.)],
                ],
                Icon::Plus => &[&[(8., 3.), (8., 13.)], &[(3., 8.), (13., 8.)]],
                Icon::Folder => &[&[
                    (2., 12.8),
                    (2., 3.8),
                    (6.5, 3.8),
                    (8.1, 5.4),
                    (14., 5.4),
                    (14., 12.8),
                    (2., 12.8),
                ]],
                Icon::Save => &[
                    &[
                        (3., 2.7),
                        (11., 2.7),
                        (13.5, 5.3),
                        (13.5, 13.4),
                        (3., 13.4),
                        (3., 2.7),
                    ],
                    &[(5.4, 2.8), (5.4, 6.), (10., 6.), (10., 2.8)],
                    &[(5.3, 13.3), (5.3, 9.7), (11.3, 9.7), (11.3, 13.3)],
                ],
                Icon::Document => &[
                    &[
                        (4., 2.),
                        (9.5, 2.),
                        (12.6, 5.4),
                        (12.6, 14.),
                        (4., 14.),
                        (4., 2.),
                    ],
                    &[(9.3, 2.), (9.3, 5.5), (12.6, 5.5)],
                    &[(6.3, 8.5), (10.2, 8.5)],
                    &[(6.3, 11.), (10.2, 11.)],
                ],
                Icon::Undo | Icon::Redo => &[
                    &[(5.5, 3.5), (2.6, 6.5), (5.5, 9.5)],
                    &[
                        (3., 6.5),
                        (9.5, 6.5),
                        (11.4, 7.2),
                        (12.5, 9.),
                        (12.4, 10.7),
                        (11.5, 12.4),
                    ],
                ],
                Icon::Palette => crate::theme::PALETTE_PATHS,
                Icon::Monitor => &[
                    &[(2., 3.), (14., 3.), (14., 11.), (2., 11.), (2., 3.)],
                    &[(8., 11.), (8., 13.7)],
                    &[(5.3, 13.7), (10.7, 13.7)],
                ],
                Icon::Moon => &[&[
                    (8.6, 2.),
                    (5.6, 2.9),
                    (3.3, 5.4),
                    (2.8, 8.7),
                    (4.4, 11.8),
                    (7.7, 13.4),
                    (10.8, 12.8),
                    (13.4, 10.5),
                    (10.2, 10.1),
                    (7.7, 8.2),
                    (7.1, 5.3),
                    (8.6, 2.),
                ]],
                Icon::Sun => &[
                    &[
                        (8., 4.7),
                        (10.4, 5.6),
                        (11.3, 8.),
                        (10.4, 10.4),
                        (8., 11.3),
                        (5.6, 10.4),
                        (4.7, 8.),
                        (5.6, 5.6),
                        (8., 4.7),
                    ],
                    &[(8., 1.), (8., 2.5)],
                    &[(8., 13.5), (8., 15.)],
                    &[(1., 8.), (2.5, 8.)],
                    &[(13.5, 8.), (15., 8.)],
                ],
                Icon::Book => &[&[
                    (8., 5.1),
                    (5.5, 3.5),
                    (2., 3.5),
                    (2., 11.6),
                    (5.5, 11.6),
                    (8., 13.1),
                    (10.5, 11.6),
                    (14., 11.6),
                    (14., 3.5),
                    (10.5, 3.5),
                    (8., 5.1),
                    (8., 13.1),
                ]],
                Icon::Bolt => &[&[
                    (8.9, 1.9),
                    (3.6, 8.6),
                    (7.2, 8.6),
                    (6.8, 14.1),
                    (12.4, 6.8),
                    (8.8, 6.8),
                    (8.9, 1.9),
                ]],
                Icon::Branch => &[&[(4., 4.), (4., 10.), (10., 10.)]],
                Icon::Back => &[&[(7.5, 4.), (3.5, 8.), (7.5, 12.)], &[(4., 8.), (13., 8.)]],
                Icon::Check => &[&[(3.3, 8.2), (6.6, 11.2), (12.9, 4.8)]],
                Icon::Clock => &[
                    &[
                        (8., 2.3),
                        (12., 3.8),
                        (13.7, 8.),
                        (12., 12.1),
                        (8., 13.7),
                        (4., 12.1),
                        (2.3, 8.),
                        (4., 3.8),
                        (8., 2.3),
                    ],
                    &[(8., 4.8), (8., 8.), (10.2, 9.2)],
                ],
                Icon::Grid => &[
                    &[(3., 3.), (6.5, 3.), (6.5, 6.5), (3., 6.5), (3., 3.)],
                    &[(9.5, 3.), (13., 3.), (13., 6.5), (9.5, 6.5), (9.5, 3.)],
                    &[(3., 9.5), (6.5, 9.5), (6.5, 13.), (3., 13.), (3., 9.5)],
                    &[(9.5, 9.5), (13., 9.5), (13., 13.), (9.5, 13.), (9.5, 9.5)],
                ],
                Icon::Home => &[
                    &[(2., 7.), (8., 2.), (14., 7.)],
                    &[
                        (3.5, 6.),
                        (3.5, 13.2),
                        (6.4, 13.2),
                        (6.4, 9.4),
                        (9.6, 9.4),
                        (9.6, 13.2),
                        (12.5, 13.2),
                        (12.5, 6.),
                    ],
                ],
                Icon::List => &[
                    &[(3., 4.), (13., 4.)],
                    &[(3., 8.), (13., 8.)],
                    &[(3., 12.), (13., 12.)],
                ],
                Icon::Search => &[
                    &[
                        (6.9, 2.7),
                        (9.9, 3.7),
                        (11., 6.7),
                        (9.9, 9.7),
                        (6.9, 10.8),
                        (3.8, 9.7),
                        (2.7, 6.7),
                        (3.8, 3.7),
                        (6.9, 2.7),
                    ],
                    &[(10., 9.8), (13.3, 13.3)],
                ],
                Icon::Star => &[&[
                    (8., 2.),
                    (9.9, 5.8),
                    (14., 6.4),
                    (11., 9.3),
                    (11.7, 13.4),
                    (8., 11.5),
                    (4.3, 13.4),
                    (5., 9.3),
                    (2., 6.4),
                    (6.1, 5.8),
                    (8., 2.),
                ]],
                Icon::Upload => &[
                    &[(4.7, 6.2), (8., 2.5), (11.3, 6.2)],
                    &[(8., 3.), (8., 10.)],
                    &[(3., 9.8), (3., 13.), (13., 13.), (13., 9.8)],
                ],
            };
            let mut stroke = PathBuilder::stroke(px(1.25));
            let at = |(x, y)| {
                let x = if matches!(kind, Icon::Redo) {
                    16. - x
                } else {
                    x
                };
                bounds.origin + point(px(x), px(y))
            };
            for shape in shapes {
                if let Some((origin, rest)) = shape.split_first() {
                    stroke.move_to(at(*origin));
                    for point in rest {
                        stroke.line_to(at(*point));
                    }
                }
            }
            if let Ok(path) = stroke.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .size(px(16.))
    .flex_shrink_0()
}
