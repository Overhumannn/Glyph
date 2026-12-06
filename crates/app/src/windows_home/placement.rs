use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Copy)]
pub(crate) struct Placement {
    rect: [i32; 4],
    maximized: bool,
}

impl Placement {
    pub(crate) const ENV: &'static str = "GLYPH_WINDOW_PLACEMENT";

    pub(crate) fn capture(hwnd: HWND) -> Option<Self> {
        let mut p = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(hwnd, &mut p) } == 0 {
            return None;
        }
        let r = p.rcNormalPosition;
        Some(Self {
            rect: [r.left, r.top, r.right, r.bottom],
            maximized: p.showCmd == SW_SHOWMAXIMIZED as u32,
        })
    }

    pub(crate) fn show(self, hwnd: HWND) {
        let [left, top, right, bottom] = self.rect;
        let p = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: if self.maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            } as u32,
            rcNormalPosition: RECT {
                left,
                top,
                right,
                bottom,
            },
            ..Default::default()
        };
        unsafe {
            SetWindowPlacement(hwnd, &p);
        }
    }

    pub(crate) fn inherited() -> Option<Self> {
        let values: Vec<i32> = std::env::var(Self::ENV)
            .ok()?
            .split(',')
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let [l, t, r, b, m] = *values.as_slice() else {
            return None;
        };
        (r > l && b > t).then_some(Self {
            rect: [l, t, r, b],
            maximized: m == 1,
        })
    }
}

impl std::fmt::Display for Placement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [l, t, r, b] = self.rect;
        write!(f, "{l},{t},{r},{b},{}", u8::from(self.maximized))
    }
}
