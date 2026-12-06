use super::*;

pub(super) fn pixel_format(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    }
}

pub(super) struct Frame {
    width: i32,
    height: i32,
    dpi: i32,
    dark: bool,
    bitmap: OwnedBitmap,
    targets: Vec<(Area, Target)>,
    scroll_max: i32,
}

struct OwnedBitmap(HBITMAP);
// SAFETY: A GDI bitmap is a process object. The worker flushes drawing and restores
// the previous DC selection before moving exclusive ownership to the window thread.
unsafe impl Send for OwnedBitmap {}
impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

impl Frame {
    pub(super) fn present(self, dc: HDC, width: i32, height: i32, home: &mut Home) -> bool {
        if (self.width, self.height, self.dpi, self.dark) != (width, height, home.dpi, home.dark)
            || home.section != Section::Home
            || !home.query.is_empty()
        {
            return false;
        }
        let copied = unsafe {
            let source = CreateCompatibleDC(dc);
            if source.is_null() {
                return false;
            }
            let previous = SelectObject(source, self.bitmap.0);
            let copied = BitBlt(dc, 0, 0, width, height, source, 0, 0, SRCCOPY);
            SelectObject(source, previous);
            DeleteDC(source);
            copied != 0
        };
        if !copied {
            return false;
        }
        home.targets = self.targets;
        home.scroll_max = self.scroll_max;
        true
    }
}

// Prepare the actual library and its hit targets while Windows creates the frame and
// child controls. The UI receives the finished bitmap and its matching hit targets.
pub(super) fn prepare(
    home: &Home,
    width: i32,
    height: i32,
) -> Option<std::thread::JoinHandle<Option<Frame>>> {
    let bytes = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)?;
    if bytes == 0 || bytes > 64 * 1024 * 1024 {
        return None;
    }
    let library = home.library.preview_snapshot();
    let visit = home.session.clone();
    let section = home.section;
    let status = (home.status.clone(), home.error);
    let (dpi, dark, icon) = (home.dpi, home.dark, home.icon as usize);
    std::thread::Builder::new()
        .name("glyph-first-frame".into())
        .spawn(move || unsafe {
            let mut scene = Home::new(library, dpi, icon as HICON, dark);
            scene.session = visit;
            scene.section = section;
            (scene.status, scene.error) = status;
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &pixel_format(width, height),
                DIB_RGB_COLORS,
                &mut bits,
                null_mut(),
                0,
            );
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            scene.paint(dc, scene.dp(width), scene.dp(height));
            GdiFlush();
            SelectObject(dc, previous);
            DeleteDC(dc);
            Some(Frame {
                width,
                height,
                dpi,
                dark,
                bitmap: OwnedBitmap(bitmap),
                targets: scene.targets,
                scroll_max: scene.scroll_max,
            })
        })
        .ok()
}
