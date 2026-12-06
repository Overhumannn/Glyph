use std::{path::PathBuf, sync::Arc};

use glyph_document::Editor;
use glyph_formats::{Pdf, PdfPage};
use gpui::{Context, FontWeight, RenderImage, Window, div, img, point, prelude::*, px, rgb};

use crate::{
    Workspace,
    theme::Theme,
    ui::{command, dot},
};

pub(crate) struct PdfView {
    file: Pdf,
    index: usize,
    page: Arc<RenderImage>,
    zoom: Option<u16>,
    has_copy: bool,
    text_offset: gpui::Point<gpui::Pixels>,
    page_offset: gpui::Point<gpui::Pixels>,
}

impl PdfView {
    pub(crate) fn new(file: Pdf, page: PdfPage) -> Self {
        Self {
            file,
            index: 0,
            page: render_image(page),
            zoom: None,
            has_copy: false,
            text_offset: Default::default(),
            page_offset: Default::default(),
        }
    }

    #[cfg(windows)]
    pub(crate) fn file(&self) -> &Pdf {
        &self.file
    }
}

fn render_image(page: PdfPage) -> Arc<RenderImage> {
    let bitmap = image::RgbaImage::from_raw(page.width, page.height, page.pixels)
        .expect("PDF bitmap dimensions must match its pixel data");
    Arc::new(RenderImage::new([image::Frame::new(bitmap)]))
}

impl Workspace {
    pub(crate) fn install_pdf(
        &mut self,
        path: PathBuf,
        pdf: PdfView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.library.record_pdf(&path);
        self.source_path = Some(path);
        self.path = None;
        self.saved_revision = Some(self.editor.book_revision());
        self.status = None;
        self.pdf = Some(pdf);
        self.original_pdf = None;
        self.reset_view();
        self.show_editor(window, cx);
    }

    pub(crate) fn turn_pdf_page(&mut self, step: isize, window: &Window, cx: &mut Context<Self>) {
        let Some(pdf) = &self.pdf else { return };
        if self.busy {
            return;
        }
        let Some(index) = pdf
            .index
            .checked_add_signed(step)
            .filter(|index| *index < pdf.file.page_count())
        else {
            return;
        };
        let file = pdf.file.clone();
        self.busy = true;
        self.status = Some(("Rendering page…".into(), false));
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { file.render(index).map(render_image) });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, _, cx| {
                view.busy = false;
                match result {
                    Ok(page) => {
                        if let Some(pdf) = &mut view.pdf {
                            pdf.index = index;
                            pdf.page = page;
                        }
                        view.status = None;
                        view.scroll.set_offset(point(px(0.), px(0.)));
                    }
                    Err(error) => view.file_error("Render page", error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn show_original_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut pdf) = self.original_pdf.take() {
            pdf.text_offset = self.scroll.offset();
            self.scroll.set_offset(pdf.page_offset);
            self.pdf = Some(pdf);
            self.show_editor(window, cx);
        }
    }

    fn edit_pdf_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.pdf.as_ref().is_some_and(|pdf| pdf.has_copy) {
            let mut pdf = self.pdf.take().unwrap();
            pdf.page_offset = self.scroll.offset();
            self.scroll.set_offset(pdf.text_offset);
            self.original_pdf = Some(pdf);
            self.show_editor(window, cx);
            return;
        }
        let Some((pdf, source)) = self.pdf.as_ref().zip(self.source_path.clone()) else {
            return;
        };
        let file = pdf.file.clone();
        self.busy = true;
        self.status = Some(("Extracting PDF text…".into(), false));
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            file.import_text()
                .map(|doc| crate::files::restore_tabs(doc, true))
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok(document) => match Editor::new(document) {
                        Ok(mut editor) => {
                            let displayed = view.pdf.as_ref().map_or(0, |p| p.index);
                            let mut n = 0;
                            if (displayed > 0 || editor.document().tabs().is_empty())
                                && let Some(block) = editor.document().blocks().iter().find(|b| {
                                    n += usize::from(b.format().page_break);
                                    n >= displayed && !b.text().trim().is_empty()
                                })
                            {
                                let p = block.position(0);
                                editor.select(glyph_document::Selection::caret(p));
                            }
                            let original = view.pdf.take().map(|mut pdf| {
                                pdf.has_copy = true;
                                pdf.page_offset = view.scroll.offset();
                                pdf
                            });
                            view.install_document(
                                Ok(editor),
                                None,
                                Some((source, "Editing a text copy of the PDF".into())),
                                window,
                                cx,
                            );
                            view.original_pdf = original;
                            view.reveal_caret = true;
                            view.align_opening_caret = true;
                        }
                        Err(error) => view.file_error("Extract text", error),
                    },
                    Err(error) => view.file_error("Extract text", error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn zoom_pdf(&mut self, amount: Option<i16>, cx: &mut Context<Self>) {
        if let Some(pdf) = &mut self.pdf {
            pdf.zoom = amount
                .map(|change| (pdf.zoom.unwrap_or(100) as i16 + change).clamp(40, 220) as u16);
            cx.notify();
        }
    }

    pub(crate) fn pdf_screen(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pdf = self.pdf.as_ref().expect("PDF screen has its open file");
        let page_size = pdf.page.size(0);
        let ratio = page_size.height.0 as f32 / page_size.width.0 as f32;
        let fit = (window.viewport_size().width - px(76.)).clamp(px(260.), px(870.));
        let page_width = fit * (f32::from(pdf.zoom.unwrap_or(100)) / 100.);
        let count = pdf.file.page_count();
        let status = self
            .status
            .as_ref()
            .map_or(("PDF viewer", false), |(message, error)| {
                (message.as_str(), *error)
            });
        let title = format!("Page {} of {}", pdf.index + 1, count);
        let enabled = !self.busy;
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(theme, cx))
            .child(
                div()
                    .h(px(46.))
                    .flex_shrink_0()
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .border_b_1()
                    .border_color(rgb(theme.line))
                    .child(
                        command("pdf-prev", theme, false, enabled && pdf.index > 0)
                            .child("‹ Previous")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.turn_pdf_page(-1, window, cx)
                            })),
                    )
                    .child(div().px(px(7.)).text_color(rgb(theme.muted)).child(title))
                    .child(
                        command("pdf-next", theme, false, enabled && pdf.index + 1 < count)
                            .child("Next ›")
                            .on_click(
                                cx.listener(|view, _, window, cx| {
                                    view.turn_pdf_page(1, window, cx)
                                }),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        command("pdf-zoom-out", theme, false, true)
                            .child("−")
                            .on_click(cx.listener(|view, _, _, cx| view.zoom_pdf(Some(-20), cx))),
                    )
                    .child(
                        command("pdf-fit", theme, pdf.zoom.is_none(), true)
                            .child(pdf.zoom.map_or_else(
                                || "Fit width".into(),
                                |percent| format!("{percent}%"),
                            ))
                            .on_click(cx.listener(|view, _, _, cx| view.zoom_pdf(None, cx))),
                    )
                    .child(
                        command("pdf-zoom-in", theme, false, true)
                            .child("+")
                            .on_click(cx.listener(|view, _, _, cx| view.zoom_pdf(Some(20), cx))),
                    )
                    .child(
                        command("pdf-print", theme, false, enabled)
                            .child(crate::ui::icon(crate::ui::Icon::Print, theme.muted))
                            .child("Print")
                            .on_click(cx.listener(|view, _, window, cx| view.print(window, cx))),
                    )
                    .child(
                        command("pdf-edit-text", theme, false, enabled)
                            .ml(px(9.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme.accent))
                            .child(if pdf.has_copy {
                                "Back to text copy"
                            } else {
                                "Edit text copy"
                            })
                            .on_click(
                                cx.listener(|view, _, window, cx| view.edit_pdf_text(window, cx)),
                            ),
                    ),
            )
            .child(crate::scrollbar::beside(
                div()
                    .id("pdf-scroll")
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_scroll()
                    .track_scroll(&self.scroll)
                    .bg(rgb(theme.canvas))
                    .child(
                        div()
                            .min_w_full()
                            .w(page_width + px(64.))
                            .py(px(30.))
                            .flex()
                            .justify_center()
                            .child(
                                img(pdf.page.clone())
                                    .w(page_width)
                                    .h(page_width * ratio)
                                    .shadow_md()
                                    .flex_shrink_0()
                                    .bg(rgb(0xffffff)),
                            ),
                    ),
                &self.scroll,
                "pdf-scrollbar",
                theme,
                cx,
            ))
            .child(
                div()
                    .h(px(29.))
                    .flex_shrink_0()
                    .px(px(17.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .border_t_1()
                    .border_color(rgb(theme.line))
                    .text_size(px(11.))
                    .text_color(rgb(theme.muted))
                    .child(dot(if status.1 {
                        theme.alert
                    } else {
                        theme.positive
                    }))
                    .child(status.0.to_owned()),
            )
    }
}
