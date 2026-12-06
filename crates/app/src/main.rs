#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod controls;
mod dashboard;
mod entry_files;
mod files;
mod input;
mod launch;
mod layout_ui;
mod library;
mod library_actions;
#[cfg(windows)]
mod library_previews;
mod recovery;
mod recovery_paths;
use launch::Launch;
mod page;
mod pdf_view;
#[cfg(all(windows, feature = "perf-probes"))]
mod perf;
#[cfg(all(windows, feature = "perf-probes"))]
mod perf_clock;
mod printing;
mod scrollbar;
mod search;
#[cfg(windows)]
mod shell_actions;
mod spell;
mod theme;
mod ui;
#[cfg(windows)]
mod windows_activation;
#[cfg(windows)]
mod windows_home;
#[cfg(target_os = "windows")]
mod windows_icon;
#[cfg(windows)]
mod windows_library_visit;

use std::{borrow::Cow, path::PathBuf};

use glyph_document::{
    BookRevision, Document, DocumentError, Editor, Kind, Paragraph, Style, TabbedEditor,
};
use gpui::{
    App, AppContext, Application, AssetSource, Bounds, Context, Entity, FocusHandle, Focusable,
    Pixels, ScrollHandle, SharedString, TitlebarOptions, Window, WindowBounds, WindowOptions,
    point, px, size,
};

const LOGO: &str = "glyph-mark.png";
const DARK_LOGO: &str = "glyph-mark-dark.png";

struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let bytes = match path {
            LOGO => include_bytes!("../../../assets/branding/glyph-mark.png").as_slice(),
            DARK_LOGO => include_bytes!("../../../assets/branding/glyph-mark-dark.png").as_slice(),
            _ => return Ok(None),
        };
        Ok(Some(Cow::Borrowed(bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(if path.is_empty() {
            vec![LOGO.into(), DARK_LOGO.into()]
        } else {
            Vec::new()
        })
    }
}

#[derive(Clone, Copy)]
enum Screen {
    Opening,
    Library(library::Section),
    Editor,
    Pdf,
}

struct Workspace {
    layout_panel: layout_ui::LayoutPanel,
    recovery: recovery::Recovery,
    editor: TabbedEditor,
    path: Option<PathBuf>,
    source_path: Option<PathBuf>,
    pdf: Option<pdf_view::PdfView>,
    original_pdf: Option<pdf_view::PdfView>,
    saved_revision: Option<BookRevision>,
    status: Option<(String, bool)>,
    busy: bool,
    screen: Screen,
    editor_open: bool,
    library: library::Library,
    search: Entity<search::Search>,
    tab_filter: Entity<search::Search>,
    tab_scroll: std::collections::HashMap<glyph_document::BlockId, gpui::Point<Pixels>>,
    folded: std::collections::HashSet<ui::Branch>,
    outline_scroll: ScrollHandle,
    library_scroll: ScrollHandle,
    scroll_drag: Option<scrollbar::Drag>,
    theme_open: bool,
    zoom: u16,
    ruler_visible: bool,
    toolbar_visible: bool,
    outline_visible: bool,
    controls: controls::Controls,
    entry_menu: Option<library_actions::EntryMenu>,
    #[cfg(windows)]
    file_share: Option<shell_actions::FileShare>,
    cache: page::Cache,
    frame: Option<page::Frame>,
    scroll: ScrollHandle,
    reveal_caret: bool,
    align_opening_caret: bool,
    dragging: bool,
    vertical_x: Option<Pixels>,
    marked: Option<std::ops::Range<glyph_document::Position>>,
    focus: FocusHandle,
}

impl Workspace {
    fn new(
        editor: Editor,
        library: library::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(search::Search::new);
        let tab_filter = cx.new(search::Search::new);
        cx.observe(&tab_filter, |_, _, cx| cx.notify()).detach();
        let editor = TabbedEditor::new(editor);
        let saved_revision = Some(editor.book_revision());
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        Self {
            recovery: recovery::Recovery::default(),
            layout_panel: layout_ui::LayoutPanel::default(),
            editor,
            path: None,
            source_path: None,
            pdf: None,
            original_pdf: None,
            saved_revision,
            status: None,
            busy: false,
            screen: Screen::Library(library::Section::Home),
            editor_open: false,
            library,
            search,
            tab_filter,
            tab_scroll: Default::default(),
            folded: Default::default(),
            outline_scroll: ScrollHandle::new(),
            library_scroll: ScrollHandle::new(),
            scroll_drag: None,
            theme_open: false,
            zoom: 100,
            ruler_visible: true,
            toolbar_visible: true,
            outline_visible: true,
            controls: controls::Controls::new(cx),
            entry_menu: None,
            #[cfg(windows)]
            file_share: None,
            cache: page::Cache::default(),
            frame: None,
            scroll: ScrollHandle::new(),
            reveal_caret: false,
            align_opening_caret: false,
            dragging: false,
            vertical_x: None,
            marked: None,
            focus: cx.focus_handle(),
        }
    }

    fn show_library(
        &mut self,
        section: library::Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.finish_composition();
        #[cfg(windows)]
        if self.visit_windows_library(section, window, cx) {
            return;
        }
        self.library_scroll.set_offset(point(px(0.), px(0.)));
        self.screen = Screen::Library(section);
        self.entry_menu = None;
        self.theme_open = false;
        self.controls.close();
        self.focus.focus(window);
        window.set_window_title("Glyph");
        cx.notify();
    }

    fn show_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.entry_menu = None;
        self.screen = if self.pdf.is_some() {
            Screen::Pdf
        } else {
            Screen::Editor
        };
        self.editor_open = true;
        self.theme_open = false;
        self.controls.close();
        self.focus.focus(window);
        window.set_window_title(&format!("{} — Glyph", self.title()));
        cx.notify();
    }

    fn dirty(&self) -> bool {
        !self
            .saved_revision
            .as_ref()
            .is_some_and(|stamp| self.editor.is_at(stamp))
    }

    fn title(&self) -> String {
        self.path
            .as_deref()
            .or(self.source_path.as_deref())
            .and_then(std::path::Path::file_stem)
            .map_or_else(
                || "Untitled".into(),
                |name| name.to_string_lossy().into_owned(),
            )
    }

    fn refresh_editor(&mut self, cx: &mut Context<Self>) {
        self.reveal_caret = true;
        self.status = None;
        cx.notify();
    }

    fn reset_view(&mut self) {
        self.folded.clear();
        self.outline_scroll.set_offset(point(px(0.), px(0.)));
        self.tab_scroll.clear();
        self.controls.reset();
        self.reset_tab_view();
    }

    fn reset_tab_view(&mut self) {
        self.scroll_drag = None;
        self.marked = None;
        self.frame = None;
        self.cache = page::Cache::default();
        self.dragging = false;
        self.vertical_x = None;
        self.reveal_caret = false;
        self.align_opening_caret = false;
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    fn switch_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.editor.tab_count() {
            return;
        }
        self.finish_composition();
        let mut depth = self.editor.tab_depth(index);
        for i in (0..index).rev() {
            if depth == 0 {
                break;
            }
            if self.editor.tab_depth(i) < depth {
                self.folded.remove(&ui::Branch::Tab(self.editor.tab_id(i)));
                depth = self.editor.tab_depth(i);
            }
        }
        if index != self.editor.active_index() {
            self.tab_scroll.insert(
                self.editor.tab_id(self.editor.active_index()),
                self.scroll.offset(),
            );
            self.editor.activate(index);
            self.reset_tab_view();
            self.scroll.set_offset(
                self.tab_scroll
                    .get(&self.editor.tab_id(index))
                    .copied()
                    .unwrap_or_default(),
            );
            self.controls.spelling.clear();
        }
        self.focus.focus(window);
        cx.notify();
    }

    fn create_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.insert_tab(false, window, cx);
    }
    fn create_subtab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.insert_tab(true, window, cx);
    }
    fn insert_tab(&mut self, child: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_composition();
        let old = self.editor.active_index();
        if child {
            if !self.editor.add_subtab() {
                return;
            }
        } else {
            self.editor.add_tab();
        }
        let new = self.editor.active_index();
        self.editor.activate(old);
        self.tab_filter
            .update(cx, |field, cx| field.set_text("", cx));
        self.switch_tab(new, window, cx);
        self.refresh_editor(cx);
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn welcome_document() -> Result<Document, DocumentError> {
    let plain = Style::default();
    let bold = Style {
        bold: true,
        ..plain.clone()
    };
    let italic = Style {
        italic: true,
        ..plain.clone()
    };
    Document::new(vec![
        Paragraph::new(Kind::Heading1, &[("Welcome to Glyph", plain.clone())])?,
        Paragraph::new(
            Kind::Body,
            &[("Documents at native speed.", italic.clone())],
        )?,
        Paragraph::new(
            Kind::Body,
            &[
                (
                    "Glyph is a native workspace for writing. Start with a blank page or make this one your own. ",
                    plain.clone(),
                ),
                ("Everything you write stays on your device.", bold.clone()),
            ],
        )?,
        Paragraph::new(Kind::Heading2, &[("Make it yours", plain.clone())])?,
        Paragraph::new(
            Kind::Body,
            &[
                ("Select a few words and try ", plain.clone()),
                ("bold", bold),
                (" or ", plain.clone()),
                ("italic", italic),
                (
                    ". Use paragraph styles to organize longer drafts and jump between headings from the outline.",
                    plain.clone(),
                ),
            ],
        )?,
        Paragraph::new(Kind::Heading2, &[("Keep a local copy", plain.clone())])?,
        Paragraph::new(
            Kind::Body,
            &[(
                "Save your draft as a Glyph document to keep its text, headings, and formatting together. Open it again whenever you want to pick up where you left off.",
                plain,
            )],
        )?,
    ])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    launch::initialize_windows_loader();
    #[cfg(windows)]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--library-previews")) {
        library_previews::write_batch()?;
        return Ok(());
    }
    #[cfg(all(windows, feature = "perf-probes"))]
    perf::mark("main");
    let launch = Launch::requested();
    let recovering = matches!(launch, Launch::Library) && recovery_paths::pending();
    #[cfg(windows)]
    if !recovering && matches!(launch, Launch::Library) && windows_activation::activate_existing() {
        return Ok(());
    }
    let (library, _library_writer) = library::Library::open();
    #[cfg(windows)]
    let (library, launch, visit) = if !recovering && matches!(launch, Launch::Library) {
        windows_home::run(library, windows_home::Visit::default())
    } else {
        (
            library,
            launch,
            windows_home::Visit {
                placement: windows_home::Placement::inherited(),
                ..Default::default()
            },
        )
    };
    #[cfg(windows)]
    if matches!(launch, Launch::Exit) {
        return Ok(());
    }
    let prefetched = if let Launch::File(path) = &launch {
        files::prefetch(path.clone())
    } else {
        None
    };
    let editor = Editor::new(Document::from_text(""))?;
    let application = Application::new();
    #[cfg(all(windows, feature = "perf-probes"))]
    perf::mark("graphics");
    application.with_assets(Assets).run(move |app: &mut App| {
        let bounds = Bounds::centered(None, size(px(1216.), px(850.)), app);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Glyph".into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(700.), px(530.))),
            app_id: Some("app.glyph.editor".into()),
            ..Default::default()
        };
        let result = app.open_window(options, move |window, app| {
            #[cfg(all(windows, feature = "perf-probes"))]
            perf::attach(window);
            #[cfg(target_os = "windows")]
            windows_icon::set_window_icon(window);
            #[cfg(windows)]
            if let Some(p) = visit.placement
                && let Some(hwnd) = windows_library_visit::hwnd(window)
            {
                p.show(hwnd);
            }
            let view = app.new(|cx| Workspace::new(editor, library, window, cx));
            let weak = view.downgrade();
            window.on_window_should_close(app, move |window, app| {
                weak.update(app, |view, cx| view.request_close(window, cx))
                    .unwrap_or(true)
            });
            view.update(app, |view, cx| {
                view.focus.focus(window);
                match launch {
                    Launch::Library if recovering => view.restore_draft(window, cx),
                    Launch::File(path) => {
                        view.screen = Screen::Opening;
                        view.finish_open(path, prefetched, window, cx);
                    }
                    #[cfg(windows)]
                    Launch::New => view.show_editor(window, cx),
                    #[cfg(windows)]
                    Launch::Example => view.open_example(window, cx),
                    _ => {}
                }
            });
            view
        });
        if let Err(error) = result {
            eprintln!("Could not open Glyph: {error:#}");
            app.quit();
            return;
        }
        app.on_window_closed(|app| {
            if app.windows().is_empty() {
                app.quit();
            }
        })
        .detach();
        app.activate(true);
    });
    Ok(())
}
