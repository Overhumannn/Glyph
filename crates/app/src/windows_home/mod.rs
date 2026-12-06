//! The Windows library is usable before the document editor initializes Direct3D.
//! Its message loop sleeps between input, file results and ordinary paint requests.
mod actions;
mod first_frame;
mod paint;
mod placement;
pub(crate) use placement::Placement;

use crate::{
    Launch,
    entry_files::FileChange,
    library::{Library, Preview, Section},
    theme::Theme,
};
use paint::{Area, Fonts};
use std::{
    cell::RefCell,
    ffi::c_void,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, Sender},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{LibraryLoader::GetModuleHandleW, Registry::*},
    UI::{Controls::EM_SETCUEBANNER, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const RESULTS: u32 = WM_APP + 33;
const SEARCH_ID: usize = 101;
const RENAME_ID: usize = 102;
pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
fn coord(param: isize) -> (i32, i32) {
    (param as i16 as i32, (param >> 16) as i16 as i32)
}

#[derive(Clone)]
enum Target {
    Section(Section),
    New,
    Open,
    Sample,
    Theme,
    SetTheme(crate::theme::Appearance),
    Resume,
    List,
    Document(PathBuf),
    Star(PathBuf),
    More(PathBuf),
    AcceptName,
}
enum JobResult {
    Preview(PathBuf, Option<Preview>),
    File(PathBuf, FileChange, Result<Option<PathBuf>, String>),
    Share(Result<crate::shell_actions::ShareItem, String>),
}

struct Home {
    first_frame: Option<std::thread::JoinHandle<Option<first_frame::Frame>>>,
    library: Library,
    section: Section,
    session: Visit,
    theme_choice: Option<usize>,
    query: String,
    targets: Vec<(Area, Target)>,
    selected: Option<PathBuf>,
    launch: Option<Launch>,
    renaming: Option<PathBuf>,
    status: String,
    error: bool,
    busy: bool,
    scroll: i32,
    scroll_max: i32,
    scroll_grab: Option<i32>,
    dpi: i32,
    dark: bool,
    fonts: Fonts,
    icon: HICON,
    dark_icon: HICON,
    search: HWND,
    rename: HWND,
    edit_brush: HBRUSH,
    ui_font: HFONT,
    rx: Receiver<JobResult>,
    tx: Sender<JobResult>,
    file_share: Option<crate::shell_actions::FileShare>,
    ole: bool,
}
impl Home {
    fn new(library: Library, dpi: i32, icon: HICON, dark: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let status = library.error();
        let dark_icon =
            unsafe { LoadIconW(GetModuleHandleW(null()), std::ptr::without_provenance(2)) };
        Self {
            first_frame: None,
            library,
            section: Section::Home,
            session: Visit::default(),
            theme_choice: None,
            query: String::new(),
            targets: Vec::new(),
            selected: None,
            launch: None,
            renaming: None,
            status: status
                .clone()
                .unwrap_or_else(|| "Stored on this device".into()),
            error: status.is_some(),
            busy: false,
            scroll: 0,
            scroll_max: 0,
            scroll_grab: None,
            dpi,
            dark,
            fonts: Fonts::new(),
            icon,
            dark_icon: if dark_icon.is_null() { icon } else { dark_icon },
            search: null_mut(),
            rename: null_mut(),
            edit_brush: null_mut(),
            ui_font: null_mut(),
            rx,
            tx,
            file_share: None,
            ole: false,
        }
    }
    fn theme(&self) -> Theme {
        self.library.data.appearance.colors(self.dark)
    }
    fn search_area(width: i32) -> Area {
        let w = if width < 815 { 190 } else { 254 };
        Area::new(width - 70 - w, 14, w, 34)
    }
    fn rename_area(width: i32, height: i32) -> Area {
        Area::new((width - 330) / 2, (height - 130) / 2, 330, 130)
    }
    fn dp(&self, px: i32) -> i32 {
        px * 96 / self.dpi
    }
    fn physical(&self, dp: i32) -> i32 {
        (dp * self.dpi + 48) / 96
    }
    fn client(&self, hwnd: HWND) -> (i32, i32) {
        let mut r = RECT::default();
        unsafe {
            GetClientRect(hwnd, &mut r);
        }
        (self.dp(r.right), self.dp(r.bottom))
    }
    fn refresh(&self, hwnd: HWND) {
        unsafe {
            InvalidateRect(hwnd, null(), 0);
        }
    }
    fn layout_edits(&self, hwnd: HWND) {
        let (w, h) = self.client(hwnd);
        let a = Self::search_area(w);
        let b = Self::rename_area(w, h);
        unsafe {
            MoveWindow(
                self.search,
                self.physical(a.x + 9),
                self.physical(a.y + 7),
                self.physical(a.w - 18),
                self.physical(23),
                1,
            );
            MoveWindow(
                self.rename,
                self.physical(b.x + 15),
                self.physical(b.y + 43),
                self.physical(b.w - 30),
                self.physical(26),
                1,
            );
        }
    }
    fn appearance(&mut self, hwnd: HWND) {
        let t = self.theme();
        unsafe {
            if !self.edit_brush.is_null() {
                DeleteObject(self.edit_brush);
            }
            self.edit_brush = CreateSolidBrush(paint::color(t.rail));
            let dark = i32::from((t.chrome >> 16) < 100);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                4,
            );
            InvalidateRect(self.search, null(), 1);
        }
        self.refresh(hwnd);
    }
    fn create_edits(&mut self, hwnd: HWND, instance: HINSTANCE) {
        unsafe {
            self.search = CreateWindowExW(
                0,
                windows_sys::w!("EDIT"),
                null(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                SEARCH_ID as HMENU,
                instance,
                null(),
            );
            self.rename = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                windows_sys::w!("EDIT"),
                null(),
                WS_CHILD | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                RENAME_ID as HMENU,
                instance,
                null(),
            );
            SendMessageW(
                self.search,
                EM_SETCUEBANNER,
                0,
                windows_sys::w!("Search documents…") as isize,
            );
            self.set_ui_font();
            self.layout_edits(hwnd);
            self.appearance(hwnd);
        }
    }
    fn set_ui_font(&mut self) {
        unsafe {
            let next = CreateFontW(
                -self.physical(14),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                windows_sys::w!("Segoe UI"),
            );
            SendMessageW(self.search, WM_SETFONT, next as usize, 1);
            SendMessageW(self.rename, WM_SETFONT, next as usize, 1);
            if !self.ui_font.is_null() {
                DeleteObject(self.ui_font);
            }
            self.ui_font = next;
        }
    }
    fn report(&mut self, hwnd: HWND, r: Result<String, String>) {
        match r {
            Ok(s) => {
                self.status = s;
                self.error = false;
            }
            Err(e) => {
                self.status = e;
                self.error = true;
            }
        }
        self.refresh(hwnd);
    }
    fn preview_jobs(&mut self, hwnd: HWND) {
        if self.library.data.list_view {
            return;
        }
        let paths: Vec<_> = self
            .library
            .data
            .entries(self.section, &self.query)
            .into_iter()
            .filter(|entry| !self.library.previews.contains_key(&entry.path))
            .map(|entry| entry.path.clone())
            .collect();
        if paths.is_empty() {
            return;
        }
        for p in &paths {
            self.library.previews.insert(p.clone(), None);
        }
        let tx = self.tx.clone();
        let target = hwnd as usize;
        std::thread::spawn(move || {
            crate::library_previews::load(paths, |path, preview| {
                if tx.send(JobResult::Preview(path, preview)).is_err() {
                    return false;
                }
                unsafe {
                    PostMessageW(target as HWND, RESULTS, 0, 0);
                }
                true
            });
        });
    }
    fn receive(&mut self, hwnd: HWND) {
        while let Ok(result) = self.rx.try_recv() {
            match result {
                JobResult::Preview(p, preview) => {
                    if let Some(slot) = self.library.previews.get_mut(&p)
                        && slot.is_none()
                    {
                        *slot = preview;
                    }
                }
                JobResult::File(path, change, result) => {
                    #[cfg(feature = "perf-probes")]
                    crate::perf::mark(if result.is_ok() {
                        "file-ok"
                    } else {
                        "file-error"
                    });
                    self.busy = false;
                    match result {
                        Ok(Some(new)) => {
                            if new != path {
                                if matches!(change, FileChange::Rename(_)) {
                                    if self.session.file.as_ref() == Some(&path) {
                                        self.session.file = Some(new.clone());
                                    }
                                    for (_, target) in &mut self.targets {
                                        if let Target::Document(p)
                                        | Target::More(p)
                                        | Target::Star(p) = target
                                            && *p == path
                                        {
                                            p.clone_from(&new);
                                        }
                                    }
                                }
                                self.library.file_changed(
                                    &path,
                                    &new,
                                    matches!(change, FileChange::Rename(_)),
                                );
                            }
                            self.selected = Some(new);
                            self.report(hwnd, Ok("Library updated".into()));
                        }
                        Ok(None) => {
                            if self.session.file.as_ref() == Some(&path) {
                                self.session.file = None;
                                self.session.resume = self.session.dirty;
                            }
                            self.targets.retain(|(_,target)|!matches!(target,Target::Document(p)|Target::Star(p)|Target::More(p) if p==&path));
                            self.library.forget(&path);
                            self.selected = None;
                            self.report(hwnd, Ok("File moved to Trash".into()));
                        }
                        Err(e) => self.report(hwnd, Err(e)),
                    }
                }
                JobResult::Share(result) => {
                    self.busy = false;
                    match result.and_then(|item| {
                        crate::shell_actions::FileShare::for_hwnd(
                            windows::Win32::Foundation::HWND(hwnd),
                            item,
                        )
                    }) {
                        Ok(session) => self.file_share = Some(session),
                        Err(e) => self.report(hwnd, Err(e)),
                    }
                }
            }
        }
        self.refresh(hwnd);
    }
    fn hit(&self, x: i32, y: i32) -> Option<Target> {
        self.targets
            .iter()
            .rev()
            .find(|(a, target)| {
                a.contains(x, y)
                    && (self.renaming.is_none() || matches!(target, Target::AcceptName))
                    && (y >= 61
                        || matches!(target, Target::Theme | Target::Resume | Target::SetTheme(_)))
            })
            .map(|(_, t)| t.clone())
    }
    fn scrollbar(height: i32, scroll: i32, max_scroll: i32) -> Option<(i32, i32, i32)> {
        if max_scroll <= 0 {
            return None;
        }
        let track = (height - 98).max(20);
        let thumb = ((i64::from(track) * i64::from(track) / i64::from(track + max_scroll)) as i32)
            .clamp(18, track - 1);
        let travel = track - thumb;
        let top = 64 + (i64::from(travel) * i64::from(scroll) / i64::from(max_scroll)) as i32;
        Some((top, thumb, travel))
    }
    fn drag_scroll(&mut self, hwnd: HWND, y: i32, height: i32) {
        if let (Some(grab), Some((_, _, travel))) = (
            self.scroll_grab,
            Self::scrollbar(height, self.scroll, self.scroll_max),
        ) {
            let position = (y - 64 - grab).clamp(0, travel);
            let target =
                (i64::from(position) * i64::from(self.scroll_max) / i64::from(travel)) as i32;
            if target != self.scroll {
                self.scroll = target;
                self.refresh(hwnd);
            }
        }
    }
    fn wheel(&mut self, hwnd: HWND, delta: i32) {
        self.scroll = (self.scroll + delta).clamp(0, self.scroll_max);
        self.refresh(hwnd);
    }
}

fn system_dark() -> bool {
    let mut light = 1u32;
    let mut bytes = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows_sys::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            windows_sys::w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut bytes,
        );
    }
    light == 0
}
fn edit_value(edit: HWND) -> String {
    unsafe {
        let mut s = vec![0u16; GetWindowTextLengthW(edit).max(0) as usize + 1];
        let n = GetWindowTextW(edit, s.as_mut_ptr(), s.len() as i32);
        String::from_utf16_lossy(&s[..n.max(0) as usize])
    }
}
fn redraw_window(s: &mut Home, hwnd: HWND, dc: HDC) {
    unsafe {
        if dc.is_null() {
            return;
        }
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        if r.right <= 0 || r.bottom <= 0 {
            return;
        }
        if let Some(job) = s.first_frame.take()
            && let Ok(Some(frame)) = job.join()
            && frame.present(dc, r.right, r.bottom, s)
        {
            return;
        }
        let surface = CreateCompatibleDC(dc);
        let format = first_frame::pixel_format(r.right, r.bottom);
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &format, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !surface.is_null() && !bmp.is_null() {
            let previous = SelectObject(surface, bmp);
            s.paint(surface, s.dp(r.right), s.dp(r.bottom));
            BitBlt(dc, 0, 0, r.right, r.bottom, surface, 0, 0, SRCCOPY);
            SelectObject(surface, previous);
        } else {
            s.paint(dc, s.dp(r.right), s.dp(r.bottom));
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !surface.is_null() {
            DeleteDC(surface);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // The RefCell belongs to run() until after DestroyWindow. Modal Windows APIs can reenter here.
    if msg == WM_NCCREATE {
        let cs = unsafe { &*(l as *const CREATESTRUCTW) };
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
    }
    let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<Home>;
    if !state.is_null()
        && let Ok(mut s) = unsafe { &*state }.try_borrow_mut()
    {
        match msg {
            WM_PAINT => {
                #[cfg(feature = "perf-probes")]
                crate::perf::mark("home-paint");
                unsafe {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(hwnd, &mut ps);
                    redraw_window(&mut s, hwnd, dc);
                    EndPaint(hwnd, &ps);
                }
                #[cfg(feature = "perf-probes")]
                crate::perf::mark("home-frame");
                return 0;
            }
            WM_PRINTCLIENT => {
                redraw_window(&mut s, hwnd, w as HDC);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_SIZE => {
                s.layout_edits(hwnd);
                s.refresh(hwnd);
                return 0;
            }
            WM_SETTEXT => {}
            WM_CTLCOLOREDIT => {
                let t = s.theme();
                unsafe {
                    SetTextColor(w as HDC, paint::color(t.ink));
                    SetBkColor(w as HDC, paint::color(t.rail));
                }
                return s.edit_brush as isize;
            }
            WM_COMMAND if w & 0xffff == SEARCH_ID && w >> 16 == EN_CHANGE as usize => {
                s.query = edit_value(s.search);
                s.scroll = 0;
                s.preview_jobs(hwnd);
                s.refresh(hwnd);
                return 0;
            }
            WM_LBUTTONDOWN if s.theme_choice.is_none() && s.renaming.is_none() => {
                let (width, height) = s.client(hwnd);
                let (x, y) = coord(l);
                let y = s.dp(y);
                if s.dp(x) >= width - 15
                    && (64..height - 34).contains(&y)
                    && let Some((top, thumb, _)) = Home::scrollbar(height, s.scroll, s.scroll_max)
                {
                    s.scroll_grab = Some(if (top..top + thumb).contains(&y) {
                        y - top
                    } else {
                        thumb / 2
                    });
                    unsafe {
                        SetCapture(hwnd);
                    }
                    s.drag_scroll(hwnd, y, height);
                    return 0;
                }
            }
            WM_MOUSEMOVE if s.scroll_grab.is_some() => {
                let y = s.dp(coord(l).1);
                let height = s.client(hwnd).1;
                s.drag_scroll(hwnd, y, height);
                return 0;
            }
            WM_LBUTTONUP if s.scroll_grab.take().is_some() => {
                unsafe {
                    ReleaseCapture();
                }
                return 0;
            }
            WM_CAPTURECHANGED => {
                s.scroll_grab = None;
            }
            WM_LBUTTONUP => {
                let (x, y) = coord(l);
                let target = s.hit(s.dp(x), s.dp(y));
                if s.theme_choice.is_some()
                    && !matches!(target, Some(Target::Theme | Target::SetTheme(_)))
                {
                    s.theme_choice = None;
                    s.refresh(hwnd);
                } else if let Some(target) = target {
                    s.click(hwnd, target, x, y);
                }
                return 0;
            }
            WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => {
                if s.theme_choice.take().is_some() {
                    s.refresh(hwnd);
                }
            }
            WM_CONTEXTMENU => {
                s.context(hwnd, l);
                return 0;
            }
            WM_MOUSEWHEEL => {
                let wheel = (w >> 16) as i16 as i32;
                s.wheel(hwnd, -wheel * 84 / 120);
                return 0;
            }
            WM_SETTINGCHANGE => {
                s.dark = system_dark();
                s.appearance(hwnd);
            }
            WM_DPICHANGED => {
                s.dpi = (w & 0xffff) as i32;
                s.set_ui_font();
                let r = unsafe { &*(l as *const RECT) };
                unsafe {
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                s.layout_edits(hwnd);
                s.refresh(hwnd);
                return 0;
            }
            WM_GETMINMAXINFO => {
                let mm = unsafe { &mut *(l as *mut MINMAXINFO) };
                mm.ptMinTrackSize = POINT {
                    x: s.physical(700),
                    y: s.physical(510),
                };
                return 0;
            }
            RESULTS => {
                s.receive(hwnd);
                return 0;
            }
            WM_CLOSE => {
                if !s.busy {
                    s.launch = Some(Launch::Exit);
                }
                return 0;
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

#[derive(Clone, Default)]
pub(crate) struct Visit {
    pub(crate) resume: bool,
    pub(crate) dirty: bool,
    pub(crate) file: Option<PathBuf>,
    pub(crate) section: Option<Section>,
    pub(crate) placement: Option<Placement>,
    pub(crate) status: Option<(String, bool)>,
}

pub(crate) fn run(library: Library, visit: Visit) -> (Library, Launch, Visit) {
    #[cfg(feature = "perf-probes")]
    crate::perf::mark("home-data");
    // This path owns real library commands. File arguments go straight to the editor.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let icon = LoadIconW(instance, std::ptr::without_provenance(1));
        let class = windows_sys::w!("GlyphDocumentLibrary");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class,
            ..Default::default()
        };
        let dpi = GetDpiForSystem().max(96) as i32;
        let state = Box::new(RefCell::new(Home::new(library, dpi, icon, system_dark())));
        {
            let mut home = state.borrow_mut();
            home.section = visit.section.unwrap_or(Section::Home);
            if let Some((message, error)) = &visit.status {
                home.status.clone_from(message);
                home.error = *error;
            }
            home.session = visit;
        }
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        let width = (1216 * dpi / 96).min((work.right - work.left).max(700));
        let height = (850 * dpi / 96).min((work.bottom - work.top).max(510));
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let mut margins = RECT::default();
        if AdjustWindowRectExForDpi(&mut margins, style, 0, 0, dpi as u32) != 0 {
            let mut home = state.borrow_mut();
            home.first_frame = first_frame::prepare(
                &home,
                width - (margins.right - margins.left),
                height - (margins.bottom - margins.top),
            );
        }
        RegisterClassW(&wc);
        #[cfg(feature = "perf-probes")]
        crate::perf::mark("home-class");
        let hwnd = CreateWindowExW(
            0,
            class,
            windows_sys::w!("Glyph"),
            style,
            work.left + (work.right - work.left - width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            (&*state as *const RefCell<Home>).cast::<c_void>(),
        );
        if hwnd.is_null() {
            let state = state.into_inner();
            return (state.library, Launch::Library, state.session);
        }
        #[cfg(feature = "perf-probes")]
        crate::perf::mark("home-window");
        state.borrow_mut().create_edits(hwnd, instance);
        crate::windows_activation::register(hwnd);
        #[cfg(feature = "perf-probes")]
        crate::perf::mark("home-controls");
        if let Some(placement) = state.borrow().session.placement {
            placement.show(hwnd);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        #[cfg(feature = "perf-probes")]
        crate::perf::mark("home-show");
        UpdateWindow(hwnd);
        state.borrow_mut().preview_jobs(hwnd);
        let mut msg = MSG::default();
        loop {
            if state.borrow().launch.is_some() {
                break;
            }
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                break;
            }
            if msg.message == WM_KEYDOWN && state.borrow_mut().key(hwnd, msg.wParam as u16) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        state.borrow_mut().session.placement = Placement::capture(hwnd);
        DestroyWindow(hwnd);
        let mut s = state.into_inner();
        s.file_share.take();
        if s.ole {
            windows::Win32::System::Ole::OleUninitialize();
        }
        if !s.edit_brush.is_null() {
            DeleteObject(s.edit_brush);
        }
        if !s.ui_font.is_null() {
            DeleteObject(s.ui_font);
        }
        (s.library, s.launch.unwrap_or(Launch::Exit), s.session)
    }
}
