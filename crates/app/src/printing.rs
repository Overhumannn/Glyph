use gpui::{Context, Window};

use crate::Workspace;

#[cfg(windows)]
impl Workspace {
    pub(crate) fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.finish_composition();
        self.busy = true;
        self.status = Some(("Preparing print…".into(), false));
        let pdf = self.pdf.as_ref().map(|view| view.file().clone());
        let document = pdf.is_none().then(|| self.editor.snapshot());
        let task = cx.background_executor().spawn(async move {
            match (pdf, document) {
                (Some(pdf), _) => Ok(pdf),
                (_, Some(document)) => glyph_formats::layout_pdf(&document),
                _ => unreachable!(),
            }
        });
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let prepared = view.update_in(cx, |view, window, cx| match result {
                Ok(pdf) => match windows_print::choose(window, pdf.page_count()) {
                    Ok(Some(device)) => Some((device, pdf, view.title())),
                    Ok(None) => {
                        view.busy = false;
                        view.status = None;
                        view.focus.focus(window);
                        cx.notify();
                        None
                    }
                    Err(error) => {
                        view.busy = false;
                        view.file_error("Print", error);
                        cx.notify();
                        None
                    }
                },
                Err(error) => {
                    view.busy = false;
                    view.file_error("Print", error);
                    cx.notify();
                    None
                }
            });
            let Ok(Some((device, pdf, title))) = prepared else {
                return;
            };
            let task = cx
                .background_executor()
                .spawn(async move { device.print(&pdf, &title) });
            let result = task.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                view.focus.focus(window);
                match result {
                    Ok(()) => view.status = Some(("Sent to printer".into(), false)),
                    Err(error) => view.file_error("Print", error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(not(windows))]
impl Workspace {
    pub(crate) fn print(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.file_error("Print", "the native print dialog is available on Windows");
        cx.notify();
    }
}

#[cfg(windows)]
mod windows_print {
    use std::{mem::size_of, ops::Range, ptr};

    use glyph_formats::{Pdf, PdfPage};
    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::{
        Win32::{
            Foundation::{GlobalFree, HWND},
            Graphics::Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HDC,
                HORZRES, SRCCOPY, StretchDIBits, VERTRES,
            },
            Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage},
            UI::Controls::Dialogs::{
                CommDlgExtendedError, PD_NOSELECTION, PD_PAGENUMS, PD_RETURNDC,
                PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW, PrintDlgW,
            },
        },
        core::PCWSTR,
    };

    pub(super) struct Printer {
        // Moved once from the dialog thread to the print worker.
        handle: isize,
        pages: Range<usize>,
    }

    pub(super) fn choose(window: &Window, pages: usize) -> Result<Option<Printer>, String> {
        let handle = HasWindowHandle::window_handle(window).map_err(|error| error.to_string())?;
        let RawWindowHandle::Win32(raw) = handle.as_raw() else {
            return Err("could not find the Glyph window".into());
        };
        let count = pages.min(u16::MAX as usize) as u16;
        let mut dialog = PRINTDLGW {
            lStructSize: size_of::<PRINTDLGW>() as u32,
            hwndOwner: HWND(raw.hwnd.get() as *mut _),
            Flags: PD_RETURNDC | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE,
            nMinPage: 1,
            nMaxPage: count,
            nFromPage: 1,
            nToPage: count,
            nCopies: 1,
            ..Default::default()
        };
        // The dialog owns its handles until it returns, then transfers them to the caller.
        let (accepted, error) = unsafe {
            let accepted = PrintDlgW(&mut dialog).as_bool();
            let error = if accepted {
                0
            } else {
                CommDlgExtendedError().0
            };
            if !dialog.hDevMode.is_invalid() {
                let _ = GlobalFree(Some(dialog.hDevMode));
            }
            if !dialog.hDevNames.is_invalid() {
                let _ = GlobalFree(Some(dialog.hDevNames));
            }
            (accepted, error)
        };
        if !accepted || dialog.hDC.is_invalid() {
            return if error == 0 {
                Ok(None)
            } else {
                Err(format!("Windows print dialog error {error}"))
            };
        }
        let pages = if dialog.Flags.contains(PD_PAGENUMS) {
            let from = dialog.nFromPage.clamp(1, count);
            let to = dialog.nToPage.clamp(from, count);
            usize::from(from - 1)..usize::from(to)
        } else {
            0..pages
        };
        Ok(Some(Printer {
            handle: dialog.hDC.0 as isize,
            pages,
        }))
    }

    impl Printer {
        fn dc(&self) -> HDC {
            HDC(self.handle as *mut _)
        }

        pub(super) fn print(self, pdf: &Pdf, title: &str) -> Result<(), String> {
            let name = title.encode_utf16().chain([0]).collect::<Vec<_>>();
            let settings = DOCINFOW {
                cbSize: size_of::<DOCINFOW>() as i32,
                lpszDocName: PCWSTR(name.as_ptr()),
                ..Default::default()
            };
            let dc = self.dc();
            // This worker has exclusive use of the printer DC for the entire job.
            unsafe {
                if StartDocW(dc, &settings) <= 0 {
                    return Err("the printer did not accept the job".into());
                }
                for index in self.pages.clone() {
                    let result = pdf
                        .render(index)
                        .map_err(|error| error.to_string())
                        .and_then(|page| print_page(dc, &page));
                    if let Err(error) = result {
                        AbortDoc(dc);
                        return Err(error);
                    }
                }
                if EndDoc(dc) <= 0 {
                    return Err("the printer did not finish the job".into());
                }
            }
            Ok(())
        }
    }

    impl Drop for Printer {
        fn drop(&mut self) {
            // The selected printer DC belongs to this object.
            unsafe {
                let _ = DeleteDC(self.dc());
            }
        }
    }

    fn print_page(dc: HDC, page: &PdfPage) -> Result<(), String> {
        let width = page.width as i32;
        let height = page.height as i32;
        let bitmap = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // The bitmap and DC live until after the driver finishes reading the page.
        unsafe {
            let available_w = GetDeviceCaps(Some(dc), HORZRES);
            let available_h = GetDeviceCaps(Some(dc), VERTRES);
            let scale = (available_w as f32 / width as f32).min(available_h as f32 / height as f32);
            if scale <= 0. || StartPage(dc) <= 0 {
                return Err("the printer could not start a page".into());
            }
            let w = (width as f32 * scale) as i32;
            let h = (height as f32 * scale) as i32;
            let lines = StretchDIBits(
                dc,
                (available_w - w) / 2,
                (available_h - h) / 2,
                w,
                h,
                0,
                0,
                width,
                height,
                Some(ptr::from_ref::<u8>(&page.pixels[0]).cast()),
                &bitmap,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            if lines == 0 || lines == -1 || EndPage(dc) <= 0 {
                return Err("the printer could not render a page".into());
            }
        }
        Ok(())
    }
}
