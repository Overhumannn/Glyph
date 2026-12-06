use std::path::{Path, PathBuf};

use glyph_document::{Document, Editor};
use glyph_formats::Opened;
use gpui::{Context, PathPromptOptions, PromptButton, PromptLevel, Window};

use crate::{Screen, Workspace, pdf_view::PdfView, welcome_document};

type ReadResult = Result<(PathBuf, Opened), glyph_formats::FormatError>;
pub(crate) type Reader = futures_channel::oneshot::Receiver<ReadResult>;

fn read_document(path: PathBuf) -> ReadResult {
    let path = std::path::absolute(&path).unwrap_or(path);
    glyph_formats::open(&path).map(|opened| {
        let opened = match opened {
            Opened::Glyph(doc) => Opened::Glyph(restore_tabs(doc, false)),
            Opened::Imported(doc, notice) => Opened::Imported(restore_tabs(doc, true), notice),
            other => other,
        };
        (path, opened)
    })
}

pub(crate) fn prefetch(path: PathBuf) -> Option<Reader> {
    let (send, receive) = futures_channel::oneshot::channel();
    std::thread::Builder::new()
        .name("glyph-open-document".into())
        .spawn(move || {
            let _ = send.send(read_document(path));
        })
        .ok()?;
    Some(receive)
}

#[derive(Clone, Copy)]
pub(crate) enum Export {
    Word,
    Pdf,
    Text,
}

impl Export {
    fn extension(self) -> &'static str {
        match self {
            Self::Word => "docx",
            Self::Pdf => "pdf",
            Self::Text => "txt",
        }
    }
}

enum Destination {
    New,
    Open,
    Path(PathBuf),
    Example,
    Close,
}

fn local_tab_guides() -> Option<Vec<glyph_document::ImportTabGuide>> {
    let path = dirs::data_local_dir()?
        .join("Glyph")
        .join("import-tabs.json");
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_reader(file).ok()
}

pub(crate) fn restore_tabs(mut document: Document, imported: bool) -> Document {
    if imported || document.tabs().is_empty() {
        static GUIDES: std::sync::OnceLock<Vec<glyph_document::ImportTabGuide>> =
            std::sync::OnceLock::new();
        document.restore_source_tabs(GUIDES.get_or_init(|| local_tab_guides().unwrap_or_default()));
    }
    document
}

impl Workspace {
    pub(crate) fn choose_snippet_pack(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open a JSON snippet pack".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = async {
                let Some(path) = picker
                    .await
                    .map_err(|_| "file picker closed".to_owned())?
                    .map_err(|error| error.to_string())?
                    .and_then(|paths| paths.into_iter().next())
                else {
                    return Ok(None);
                };
                cx.background_executor()
                    .spawn(async move {
                        use std::io::Read;
                        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
                        let mut data = Vec::new();
                        file.take(131073)
                            .read_to_end(&mut data)
                            .map_err(|e| e.to_string())?;
                        if data.len() > 131072 {
                            return Err("choose a snippet pack up to 128 KiB".to_owned());
                        }
                        serde_json::from_slice::<Vec<crate::library::Snippet>>(&data)
                            .map(Some)
                            .map_err(|e| e.to_string())
                    })
                    .await
            }
            .await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                view.focus.focus(window);
                match result {
                    Ok(Some(items)) => match view.library.data.add_snippets(items) {
                        Ok(()) => {
                            view.library.persist();
                            view.status = Some(("Snippet pack imported".into(), false));
                        }
                        Err(error) => view.file_error("Import snippets", error),
                    },
                    Ok(None) => {}
                    Err(error) => view.file_error("Import snippets", error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn export_file(&mut self, kind: Export, window: &Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.finish_composition();
        self.busy = true;
        let directory = self
            .path
            .as_deref()
            .or(self.source_path.as_deref())
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(dirs::document_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let extension = kind.extension();
        let suffix = if self.source_path.is_some() {
            " copy"
        } else {
            ""
        };
        let suggested = format!("{}{suffix}.{extension}", self.title());
        let picker = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let result = picker.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                view.focus.focus(window);
                match result {
                    Ok(Ok(Some(path))) => {
                        let inferred = path.extension().is_none();
                        let path = if inferred {
                            path.with_extension(extension)
                        } else {
                            path
                        };
                        if path
                            .extension()
                            .and_then(|ext| ext.to_str())
                            .is_none_or(|ext| !ext.eq_ignore_ascii_case(extension))
                        {
                            view.file_error("Export", format!("use the .{extension} extension"));
                        } else if view
                            .source_path
                            .as_ref()
                            .is_some_and(|source| same_file(source, &path))
                        {
                            view.file_error("Export", "choose a different filename for the copy");
                        } else {
                            view.write_export(path, kind, !inferred, window, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => view.file_error("Export", error),
                    Err(_) => view.file_error("Export", "the file picker closed unexpectedly"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn write_export(
        &mut self,
        path: PathBuf,
        kind: Export,
        replace: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        self.status = Some(("Exporting…".into(), false));
        let document = self.editor.snapshot();
        let task = cx.background_executor().spawn(async move {
            match kind {
                Export::Word => glyph_formats::export_docx(&path, &document, replace),
                Export::Pdf => glyph_formats::export_pdf(&path, &document, replace),
                Export::Text => glyph_formats::export_text(&path, &document, replace),
            }
            .map(|()| path)
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, _, cx| {
                view.busy = false;
                match result {
                    Ok(path) => {
                        view.status = Some((
                            format!(
                                "Exported {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ),
                            false,
                        ))
                    }
                    Err(error) => view.file_error("Export", error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn choose_image(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Insert PNG or JPEG".into()),
        });
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let result = picker.await;
            if let Ok(Ok(Some(paths))) = &result
                && let Some(path) = paths.first().cloned()
            {
                let task = cx
                    .background_executor()
                    .spawn(async move { glyph_formats::import_image(&path) });
                let result = task.await;
                let _ = view.update_in(cx, |view, window, cx| {
                    view.busy = false;
                    view.focus.focus(window);
                    match result {
                        Ok(image) => {
                            view.editor.insert_picture(image);
                            view.refresh_editor(cx);
                        }
                        Err(error) => {
                            view.file_error("Insert image", error);
                            cx.notify();
                        }
                    }
                });
            } else {
                let _ = view.update_in(cx, |view, window, cx| {
                    view.busy = false;
                    view.focus.focus(window);
                    if let Ok(Err(error)) = result {
                        view.file_error("Insert image", error);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn new_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.transition(Destination::New, window, cx);
    }

    pub(crate) fn open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.transition(Destination::Open, window, cx);
    }

    pub(crate) fn open_recent(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.path.as_ref().or(self.source_path.as_ref()) == Some(&path) && !self.busy {
            if self.original_pdf.is_some() {
                self.show_original_pdf(window, cx);
            } else {
                self.show_editor(window, cx);
            }
        } else {
            self.transition(Destination::Path(path), window, cx);
        }
    }

    pub(crate) fn open_example(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.transition(Destination::Example, window, cx);
    }

    pub(crate) fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.dirty() && !self.busy {
            return true;
        }
        self.transition(Destination::Close, window, cx);
        false
    }

    fn transition(
        &mut self,
        destination: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.finish_composition();
        if !self.dirty() {
            self.continue_to(destination, window, cx);
            return;
        }
        self.busy = true;
        let choice = window.prompt(
            PromptLevel::Warning,
            "Save your changes?",
            Some("Unsaved changes in the current document will be lost if you discard them."),
            &[
                PromptButton::ok("Save"),
                PromptButton::new("Discard"),
                PromptButton::cancel("Cancel"),
            ],
            cx,
        );
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let answer = choice.await.ok();
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                match answer {
                    Some(0) => view.save_file(false, Some(destination), window, cx),
                    Some(1) => match view.recovery.retire() {
                        Ok(()) => view.continue_to(destination, window, cx),
                        Err(e) => view.file_error("Discard recovery draft", e),
                    },
                    _ => view.focus.focus(window),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn continue_to(
        &mut self,
        destination: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match destination {
            Destination::New => {
                self.install_document(Editor::new(Document::from_text("")), None, None, window, cx)
            }
            Destination::Open => self.choose_open(window, cx),
            Destination::Path(path) => self.load_path(path, window, cx),
            Destination::Example => match welcome_document() {
                Ok(document) => {
                    self.install_document(Editor::new(document), None, None, window, cx)
                }
                Err(error) => {
                    self.file_error("Open sample", error);
                    cx.notify();
                }
            },
            Destination::Close => window.remove_window(),
        }
    }

    fn choose_open(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.busy = true;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open Glyph, Word, PDF or text".into()),
        });
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let result = picker.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                view.focus.focus(window);
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            view.load_path(path, window, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => view.file_error("Open", error),
                    Err(_) => view.file_error("Open", "the file picker closed unexpectedly"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn load_path(&mut self, path: PathBuf, window: &Window, cx: &mut Context<Self>) {
        self.finish_open(path, None, window, cx);
    }

    pub(crate) fn finish_open(
        &mut self,
        path: PathBuf,
        early: Option<Reader>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        self.status = Some(("Opening…".into(), false));
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            match early {
                Some(receiver) => receiver.await.unwrap_or_else(|_| {
                    Err(glyph_formats::FormatError::Invalid("interrupted file read"))
                }),
                None => read_document(path),
            }
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok((path, Opened::Glyph(document))) => {
                        view.install_document(Editor::new(document), Some(path), None, window, cx)
                    }
                    Ok((path, Opened::Imported(document, notice))) => view.install_document(
                        Editor::new(document),
                        None,
                        Some((path, notice)),
                        window,
                        cx,
                    ),
                    Ok((path, Opened::Pdf(pdf, first))) => {
                        let pdf = PdfView::new(pdf, first);
                        view.install_pdf(path, pdf, window, cx);
                    }
                    Err(error) => {
                        view.file_error("Open", error);
                        if matches!(view.screen, Screen::Opening) {
                            view.show_library(crate::library::Section::Home, window, cx);
                        }
                    }
                }
                view.focus.focus(window);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn save(&mut self, save_as: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.screen, Screen::Pdf) {
            self.save_file(save_as, None, window, cx);
        }
    }

    fn save_file(
        &mut self,
        save_as: bool,
        then: Option<Destination>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.finish_composition();
        if !save_as && let Some(path) = self.path.clone() {
            self.write_path(path, true, then, window, cx);
            return;
        }
        self.busy = true;
        let directory = self
            .path
            .as_deref()
            .or(self.source_path.as_deref())
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(dirs::document_dir)
            .or_else(dirs::home_dir)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("{}.glyph", self.title());
        let picker = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let result = picker.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                view.focus.focus(window);
                match result {
                    Ok(Ok(Some(path))) if path.extension().is_none() => {
                        view.write_path(path.with_extension("glyph"), false, then, window, cx);
                    }
                    Ok(Ok(Some(path))) => view.write_path(path, true, then, window, cx),
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => view.file_error("Save", error),
                    Err(_) => view.file_error("Save", "the file picker closed unexpectedly"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn write_path(
        &mut self,
        path: PathBuf,
        replace: bool,
        then: Option<Destination>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        self.status = Some(("Saving…".into(), false));
        let document = self.editor.snapshot();
        let revision = self.editor.book_revision();
        let task = cx.background_executor().spawn(async move {
            let path = std::path::absolute(&path).unwrap_or(path);
            glyph_storage::save(&path, &document, replace).map(|()| path)
        });
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok(path) => {
                        view.library.remember(&path, &view.editor.snapshot());
                        view.path = Some(path);
                        view.source_path = None;
                        view.original_pdf = None;
                        view.saved_revision = Some(revision);
                        let current = !view.dirty();
                        view.status = Some((
                            if current {
                                "Saved locally"
                            } else {
                                "Earlier revision saved · new edits pending"
                            }
                            .into(),
                            false,
                        ));
                        if current && let Err(e) = view.recovery.retire() {
                            view.file_error("Clear recovery draft", e);
                        }
                        if matches!(view.screen, Screen::Editor) {
                            window.set_window_title(&format!("{} — Glyph", view.title()));
                        }
                        if let Some(destination) = then {
                            view.transition(destination, window, cx);
                        }
                    }
                    Err(error) => view.file_error("Save", error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn install_document(
        &mut self,
        editor: Result<Editor, glyph_document::DocumentError>,
        path: Option<PathBuf>,
        imported: Option<(PathBuf, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match editor {
            Ok(editor) => {
                if let Err(e) = self.recovery.retire() {
                    self.file_error("Close recovery draft", e);
                    cx.notify();
                    return;
                }
                if let Some(path) = path
                    .as_ref()
                    .or(imported.as_ref().map(|(source, _)| source))
                {
                    self.library.remember(path, editor.document());
                }
                self.editor = glyph_document::TabbedEditor::new(editor);
                self.saved_revision = Some(self.editor.book_revision());
                self.tab_filter
                    .update(cx, |field, cx| field.set_text("", cx));
                self.path = path;
                self.pdf = None;
                self.original_pdf = None;
                (self.source_path, self.status) = imported
                    .map(|(source, notice)| (source, (notice, false)))
                    .unzip();
                self.reset_view();
                if self.source_path.is_some()
                    && self.editor.document().blocks()[0].text().trim().is_empty()
                    && let Some(block) = self
                        .editor
                        .document()
                        .blocks()
                        .iter()
                        .find(|b| !b.text().trim().is_empty())
                {
                    if self.editor.selection().head == self.editor.document().start() {
                        self.editor
                            .select(glyph_document::Selection::caret(block.position(0)));
                    }
                    self.align_opening_caret = true;
                    self.reveal_caret = true;
                }
                self.show_editor(window, cx);
            }
            Err(error) => self.file_error("Open", error),
        }
        cx.notify();
    }

    pub(crate) fn file_error(&mut self, operation: &str, error: impl std::fmt::Display) {
        self.status = Some((format!("{operation} failed · {error}"), true));
    }
}

fn same_file(first: &Path, second: &Path) -> bool {
    let first = first.canonicalize().unwrap_or_else(|_| first.to_owned());
    let second = second.canonicalize().unwrap_or_else(|_| second.to_owned());
    if cfg!(windows) {
        first
            .to_string_lossy()
            .eq_ignore_ascii_case(&second.to_string_lossy())
    } else {
        first == second
    }
}
