//! Reopening the shortcut returns to the user's existing Glyph window.
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    UI::WindowsAndMessaging::*,
};
const PROPERTY: *const u16 = windows_sys::w!("Glyph.DocumentEditor.MainWindow.1");

pub(crate) fn register(hwnd: HWND) {
    unsafe {
        SetPropW(hwnd, PROPERTY, std::ptr::without_provenance_mut(1));
    }
}

pub(crate) fn activate_existing() -> bool {
    unsafe extern "system" fn find(hwnd: HWND, param: LPARAM) -> i32 {
        if unsafe { IsWindowVisible(hwnd) != 0 && !GetPropW(hwnd, PROPERTY).is_null() } {
            unsafe {
                *(param as *mut HWND) = hwnd;
            }
            return 0;
        }
        1
    }
    let mut target: HWND = std::ptr::null_mut();
    unsafe {
        // EnumThread/FindWindow on an unrelated desktop must never activate its windows.
        let desktop = windows_sys::Win32::System::StationsAndDesktops::GetThreadDesktop(
            windows_sys::Win32::System::Threading::GetCurrentThreadId(),
        );
        windows_sys::Win32::System::StationsAndDesktops::EnumDesktopWindows(
            desktop,
            Some(find),
            (&mut target as *mut HWND) as LPARAM,
        );
        if target.is_null() {
            return false;
        }
        if IsIconic(target) != 0 {
            ShowWindowAsync(target, SW_RESTORE);
        }
        let popup = GetLastActivePopup(target);
        let foreground = if !popup.is_null() && IsWindowVisible(popup) != 0 {
            popup
        } else {
            target
        };
        SetForegroundWindow(foreground);
        #[cfg(feature = "perf-probes")]
        crate::perf::mark("reactivate");
        true
    }
}
