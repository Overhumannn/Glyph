use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            GetSystemMetrics, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_SHARED, LoadImageW, SM_CXICON,
            SM_CXSMICON, SM_CYICON, SM_CYSMICON, SendMessageW, WM_SETICON,
        },
    },
    core::PCWSTR,
};

// Wake the queued Windows paint as soon as a text transaction completes.
// InvalidateRect coalesces input bursts and never calls back into a borrowed GPUI view.
pub(crate) fn request_input_frame(window: &Window) {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(raw) = handle.as_raw()
    {
        unsafe {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                raw.hwnd.get() as _,
                std::ptr::null(),
                0,
            );
        }
    }
}

pub(crate) fn set_window_icon(window: &Window) {
    // Win32 interprets low-word pointer values as resource IDs.
    const GLYPH_ICON: PCWSTR = PCWSTR(std::ptr::without_provenance(1));

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(raw.hwnd.get() as *mut _);
    crate::windows_activation::register(hwnd.0);

    // The window handle remains valid for this call. Windows keeps LR_SHARED
    // resource icons alive until the process exits.
    unsafe {
        let Ok(module) = GetModuleHandleW(PCWSTR::null()) else {
            return;
        };
        for (kind, width, height) in [
            (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
            (ICON_BIG, SM_CXICON, SM_CYICON),
        ] {
            if let Ok(icon) = LoadImageW(
                Some(HINSTANCE(module.0)),
                GLYPH_ICON,
                IMAGE_ICON,
                GetSystemMetrics(width),
                GetSystemMetrics(height),
                LR_SHARED,
            ) {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
            }
        }
    }
}
