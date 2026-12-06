use glyph_document::BlockId;
use glyph_formats::{LayoutChange, WordLayout, change_word_layout, inspect_word_layout};
use gpui::{Context, Div, Window, div, prelude::*, px, rgb};

use crate::{Workspace, controls::Menu, search::text_field, theme::Theme, ui::command};

#[derive(Clone, Copy)]
enum Target {
    Header,
    Footer,
    Cell(BlockId),
    Table,
}

#[derive(Default)]
pub(crate) struct LayoutPanel {
    layout: Option<WordLayout>,
    table: usize,
    target: Option<Target>,
}

impl Workspace {
    pub(crate) fn load_layout_panel(&mut self, window: &Window, cx: &mut Context<Self>) {
        let doc = self.editor.snapshot();
        let stamp = self.editor.book_revision();
        self.layout_panel = LayoutPanel::default();
        let task = cx
            .background_executor()
            .spawn(async move { inspect_word_layout(&doc) });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, _, cx| {
                if view.controls.open_menu() != Some(Menu::WordLayout) || !view.editor.is_at(&stamp)
                {
                    return;
                }
                match result {
                    Ok(layout) => view.layout_panel.layout = Some(layout),
                    Err(error) => view.file_error("Read document layout", error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn edit_layout_target(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = &self.layout_panel.layout else {
            return;
        };
        let value = match target {
            Target::Header => layout.header.as_deref(),
            Target::Footer => layout.footer.as_deref(),
            Target::Table => Some("2 × 2"),
            Target::Cell(id) => layout
                .tables
                .iter()
                .flatten()
                .flatten()
                .find(|cell| cell.paragraph == Some(id))
                .map(|cell| cell.text.as_str()),
        };
        let Some(value) = value else {
            return;
        };
        self.layout_panel.target = Some(target);
        self.controls.field.update(cx, |field, cx| {
            field.set_text(value, cx);
            field.select_all();
        });
        self.controls.field.read(cx).focus.focus(window);
        cx.notify();
    }

    pub(crate) fn submit_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(target) = self.layout_panel.target else {
            return;
        };
        let text = self.controls.field.read(cx).text().to_owned();
        let change = match target {
            Target::Header => LayoutChange::Header { text },
            Target::Footer => LayoutChange::Footer { text },
            Target::Cell(paragraph) => LayoutChange::Cell { paragraph, text },
            Target::Table => {
                let dimensions = text
                    .split_once(['×', 'x', 'X'])
                    .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
                let Some((rows, columns)) = dimensions else {
                    self.file_error("Insert table", "enter rows × columns, for example 2 × 3");
                    cx.notify();
                    return;
                };
                LayoutChange::Table { rows, columns }
            }
        };
        let doc = self.editor.snapshot();
        let stamp = self.editor.book_revision();
        self.busy = true;
        let task = cx
            .background_executor()
            .spawn(async move { change_word_layout(&doc, change) });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                if view.editor.is_at(&stamp) {
                    match result.and_then(|doc| view.editor.apply_layout(doc).map_err(Into::into)) {
                        Ok(()) => {
                            view.reset_tab_view();
                            view.close_controls(window, cx);
                            view.refresh_editor(cx);
                            view.schedule_recovery(window, cx);
                        }
                        Err(error) => view.file_error("Edit document layout", error),
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn layout_controls(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(layout) = &self.layout_panel.layout else {
            return div().child("Loading document layout…");
        };
        let mut content = div().flex().flex_col().gap(px(6.)).child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .child(
                    command("layout-table", theme, false, true)
                        .child("Add table…")
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.edit_layout_target(Target::Table, window, cx)
                        })),
                )
                .child(
                    command("layout-header", theme, false, layout.header.is_some())
                        .child("Header")
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.edit_layout_target(Target::Header, window, cx)
                        })),
                )
                .child(
                    command("layout-footer", theme, false, layout.footer.is_some())
                        .child("Footer")
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.edit_layout_target(Target::Footer, window, cx)
                        })),
                ),
        );
        if let Some(rows) = layout.tables.get(self.layout_panel.table) {
            let i = self.layout_panel.table;
            let count = layout.tables.len();
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        command("layout-prev", theme, false, i > 0)
                            .child("‹")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.layout_panel.table = v.layout_panel.table.saturating_sub(1);
                                cx.notify();
                            })),
                    )
                    .child(format!("Table {} / {count}", i + 1))
                    .child(
                        command("layout-next", theme, false, i + 1 < count)
                            .child("›")
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.layout_panel.table = (v.layout_panel.table + 1).min(count - 1);
                                cx.notify();
                            })),
                    ),
            );
            content = content.child(
                div()
                    .id("layout-cells")
                    .max_h(px(190.))
                    .overflow_scroll()
                    .children(rows.iter().enumerate().map(|(row, cells)| {
                        div()
                            .flex()
                            .gap(px(3.))
                            .children(cells.iter().enumerate().map(|(col, cell)| {
                                let label = if cell.text.is_empty() {
                                    format!("{}:{}", row + 1, col + 1)
                                } else {
                                    cell.text.clone()
                                };
                                let id = cell.paragraph;
                                command(
                                    ("layout-cell", row * 65536 + col),
                                    theme,
                                    false,
                                    id.is_some(),
                                )
                                .w(px(78. * cell.span as f32))
                                .flex_shrink_0()
                                .child(div().truncate().child(label))
                                .on_click(cx.listener(
                                    move |view, _, window, cx| {
                                        if let Some(id) = id {
                                            view.edit_layout_target(Target::Cell(id), window, cx);
                                        }
                                    },
                                ))
                            }))
                    })),
            );
        }
        if let Some(target) = self.layout_panel.target {
            let label = match target {
                Target::Header => "Default header",
                Target::Footer => "Default footer",
                Target::Cell(_) => "Cell text",
                Target::Table => "Rows × columns (up to 12 × 8)",
            };
            content = content
                .child(div().text_color(rgb(theme.muted)).child(label))
                .child(text_field(
                    self.controls.field.clone(),
                    "layout-text",
                    label,
                    theme,
                    window,
                    cx,
                ))
                .child(
                    command("layout-apply", theme, true, !self.busy)
                        .child("Apply")
                        .on_click(
                            cx.listener(|view, _, window, cx| view.submit_layout(window, cx)),
                        ),
                );
        }
        content
    }
}
