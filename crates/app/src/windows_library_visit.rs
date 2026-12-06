use std::thread;

use gpui::{Context, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{SW_HIDE, SW_SHOW, SetForegroundWindow, ShowWindowAsync},
};

use crate::{
    Launch, Screen, Workspace,
    library::Section,
    windows_home::{self, Placement, Visit},
};

pub(super) fn hwnd(window: &Window) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    Some(handle.hwnd.get() as HWND)
}

impl Workspace {
    pub(super) fn visit_windows_library(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(editor) = hwnd(window) else {
            return false;
        };
        let file = self.path.as_ref().or(self.source_path.as_ref()).cloned();
        let visit = Visit {
            resume: self.editor_open,
            dirty: self.dirty(),
            file: file.clone(),
            section: Some(section),
            placement: Placement::capture(editor),
            status: self.status.as_ref().filter(|(_, error)| *error).cloned(),
        };
        let library = self.library.clone();
        let (sender, receiver) = futures_channel::oneshot::channel();
        // A dedicated STA can run file dialogs and its own message pump while GPUI
        // retains the live document, selection and undo history in the hidden window.
        if thread::Builder::new()
            .name("glyph-library-window".into())
            .spawn(move || {
                let _ = sender.send(windows_home::run(library, visit));
            })
            .is_err()
        {
            return false;
        }
        self.busy = true;
        self.controls.close();
        self.theme_open = false;
        self.entry_menu = None;
        unsafe {
            ShowWindowAsync(editor, SW_HIDE);
        }
        cx.spawn_in(window, async move |view, cx| {
            let result = receiver.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                let Ok((library, action, visit)) = result else {
                    if let Some(editor) = hwnd(window) {
                        unsafe {
                            ShowWindowAsync(editor, SW_SHOW);
                        }
                    }
                    view.file_error("Open library", "the library window closed unexpectedly");
                    cx.notify();
                    return;
                };
                view.library = library;
                if visit.file != file {
                    if view.path.is_some() {
                        view.path.clone_from(&visit.file);
                    }
                    if view.source_path.is_some() {
                        view.source_path.clone_from(&visit.file);
                    }
                    if visit.file.is_none() && !view.dirty() {
                        view.editor_open = false;
                        view.pdf = None;
                    }
                    if visit.file.is_none() {
                        view.original_pdf = None;
                    }
                }
                if matches!(action, Launch::Exit) && !view.dirty() {
                    window.remove_window();
                    return;
                }
                if let Some(editor) = hwnd(window) {
                    if let Some(p) = visit.placement {
                        p.show(editor);
                    }
                    unsafe {
                        ShowWindowAsync(editor, SW_SHOW);
                        SetForegroundWindow(editor);
                    }
                }
                match action {
                    Launch::Resume => view.show_editor(window, cx),
                    Launch::New => view.new_file(window, cx),
                    Launch::Example => view.open_example(window, cx),
                    Launch::File(path) => view.open_recent(path, window, cx),
                    Launch::Exit => {
                        view.request_close(window, cx);
                    }
                    Launch::Library => {
                        view.screen = Screen::Library(section);
                        view.file_error(
                            "Open library",
                            "could not create the Windows library window",
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
        true
    }
}
