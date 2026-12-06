//! Opt-in release measurement. Record only timestamps and revision numbers.
use crate::perf_clock::log;
pub(crate) use crate::perf_clock::mark;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{WM_CHAR, WM_PAINT},
    },
};

thread_local! {static REVISION: Cell<Option<u64>> = const { Cell::new(None) };}
pub(crate) fn document_painted(revision: u64) {
    REVISION.set(Some(revision));
}
pub(crate) fn scene(screen: crate::Screen, revision: u64, menu: bool) {
    log(
        if menu {
            "menu"
        } else {
            match screen {
                crate::Screen::Opening => "opening",
                crate::Screen::Library(_) => "library",
                crate::Screen::Editor => "editor",
                crate::Screen::Pdf => "pdf",
            }
        },
        revision,
    );
    REVISION.set(Some(revision));
}
pub(crate) fn attach(window: &gpui::Window) {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(w) = handle.as_raw()
    {
        unsafe {
            SetWindowSubclass(w.hwnd.get() as HWND, Some(subclass), 1, 0);
        }
    }
}
unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_CHAR {
        log("char", w as u64);
    }
    let result = unsafe { DefSubclassProc(hwnd, msg, w, l) };
    if msg == WM_PAINT
        && let Some(revision) = REVISION.take()
    {
        log("frame", revision);
    }
    result
}
