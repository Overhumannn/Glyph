use super::*;
use crate::{
    entry_files::{ACTIONS, Action},
    theme::Appearance,
};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use windows_sys::Win32::UI::{
    Controls::{Dialogs::*, EM_SETSEL},
    Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
};

fn popup<S: AsRef<str>>(
    hwnd: HWND,
    point: POINT,
    items: impl Iterator<Item = (S, bool)>,
) -> Option<usize> {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (index, (label, checked)) in items.enumerate() {
            AppendMenuW(
                menu,
                MF_STRING | if checked { MF_CHECKED } else { 0 },
                index + 1,
                wide(label.as_ref()).as_ptr(),
            );
        }
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        (choice as usize).checked_sub(1)
    }
}
fn client_point(hwnd: HWND, x: i32, y: i32) -> POINT {
    let mut p = POINT { x, y };
    unsafe {
        ClientToScreen(hwnd, &mut p);
    }
    p
}
fn pick_file(hwnd: HWND) -> Option<PathBuf> {
    let mut file = vec![0u16; 32768];
    let filter =
        wide("Documents\0*.glyph;*.docx;*.doc;*.pdf;*.txt;*.md;*.markdown\0All files\0*.*\0");
    let mut picker = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut picker) } == 0 {
        return None;
    }
    let n = file.iter().position(|c| *c == 0)?;
    Some(std::ffi::OsString::from_wide(&file[..n]).into())
}
impl Home {
    pub(super) fn click(&mut self, hwnd: HWND, target: Target, x: i32, y: i32) {
        if self.busy {
            return;
        }
        match target {
            Target::New => self.launch = Some(Launch::New),
            Target::Resume => self.launch = Some(Launch::Resume),
            Target::Open => {
                if let Some(path) = pick_file(hwnd) {
                    self.launch = Some(Launch::File(path));
                }
            }
            Target::Sample => self.launch = Some(Launch::Example),
            Target::Document(path) => self.launch = Some(Launch::File(path)),
            Target::Star(path) => self.library.star(&path),
            Target::More(path) => self.document_menu(hwnd, path, client_point(hwnd, x, y)),
            Target::AcceptName => self.finish_rename(hwnd, true),
            Target::List => {
                self.library.data.list_view = !self.library.data.list_view;
                self.library.persist();
                self.scroll = 0;
                self.preview_jobs(hwnd);
            }
            Target::Section(section) => {
                self.section = section;
                self.scroll = 0;
                self.selected = None;
                self.preview_jobs(hwnd);
            }
            Target::Theme => {
                self.theme_choice = if self.theme_choice.is_some() {
                    None
                } else {
                    Appearance::OPTIONS
                        .iter()
                        .position(|a| *a == self.library.data.appearance)
                };
                unsafe {
                    SetFocus(hwnd);
                }
            }
            Target::SetTheme(choice) => {
                self.theme_choice = None;
                self.library.data.appearance = choice;
                self.library.persist();
                self.appearance(hwnd);
            }
        }
        self.refresh(hwnd);
    }
    pub(super) fn context(&mut self, hwnd: HWND, l: LPARAM) {
        if self.theme_choice.take().is_some() {
            self.refresh(hwnd);
            return;
        }
        if self.busy || self.renaming.is_some() {
            return;
        }
        if l == -1 {
            if let Some(path) = self.current() {
                let area = self
                    .targets
                    .iter()
                    .find_map(|(a, t)| matches!(t,Target::Document(p) if p==&path).then_some(*a))
                    .unwrap_or_default();
                self.document_menu(
                    hwnd,
                    path,
                    client_point(hwnd, self.physical(area.x + 12), self.physical(area.y + 24)),
                );
            }
        } else {
            let (x, y) = coord(l);
            let screen = POINT { x, y };
            let mut p = screen;
            unsafe {
                ScreenToClient(hwnd, &mut p);
            }
            if let Some(Target::Document(path) | Target::Star(path) | Target::More(path)) =
                self.hit(self.dp(p.x), self.dp(p.y))
            {
                self.document_menu(hwnd, path, screen);
            }
        }
    }
    fn current(&self) -> Option<PathBuf> {
        let entries = self.library.data.entries(self.section, &self.query);
        entries
            .iter()
            .find(|e| Some(&e.path) == self.selected.as_ref())
            .or_else(|| entries.first())
            .map(|e| e.path.clone())
    }
    fn document_menu(&mut self, hwnd: HWND, path: PathBuf, point: POINT) {
        if !self
            .library
            .data
            .entries(self.section, &self.query)
            .iter()
            .any(|entry| entry.path == path)
        {
            self.refresh(hwnd);
            return;
        }
        let starred = self.library.is_starred(&path);
        self.selected = Some(path.clone());
        self.refresh(hwnd);
        if let Some(i) = popup(
            hwnd,
            point,
            ACTIONS
                .iter()
                .zip(['o', 's', 'c', 'r', 'a', 'f', 'd', 't'])
                .map(|(action, key)| {
                    let mut label = action.label(starred).to_string();
                    if let Some(position) = label.to_ascii_lowercase().find(key) {
                        label.insert(position, '&');
                    }
                    (label, false)
                }),
        ) {
            self.invoke(hwnd, path, ACTIONS[i]);
        }
    }
    fn invoke(&mut self, hwnd: HWND, path: PathBuf, action: Action) {
        match action {
            Action::Open => self.launch = Some(Launch::File(path)),
            Action::Share => self.share(hwnd, path),
            Action::Duplicate => self.change(hwnd, path, FileChange::Duplicate),
            Action::Favorite => self.library.star(&path),
            Action::Forget => {
                self.library.forget(&path);
                self.selected = None;
                self.report(hwnd, Ok("Removed from recent documents".into()));
            }
            Action::Rename => {
                unsafe {
                    SetWindowTextW(
                        self.rename,
                        wide(&path.file_stem().unwrap_or_default().to_string_lossy()).as_ptr(),
                    );
                    ShowWindow(self.rename, SW_SHOW);
                    SetFocus(self.rename);
                    SendMessageW(self.rename, EM_SETSEL, 0, -1);
                }
                self.renaming = Some(path);
            }
            Action::Reveal => {
                if let Err(e) = self.initialize_ole() {
                    self.report(hwnd, Err(e));
                    return;
                }
                let name: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
                unsafe {
                    let item = ILCreateFromPathW(name.as_ptr());
                    if item.is_null() {
                        self.report(hwnd, Err("Could not locate this file".into()));
                    } else {
                        let result = SHOpenFolderAndSelectItems(item, 0, null(), 0);
                        ILFree(item);
                        if result < 0 {
                            self.report(
                                hwnd,
                                Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                                    result,
                                ))
                                .to_string()),
                            );
                        }
                    }
                }
            }
            Action::Trash => {
                let question = format!("Move this file to the Recycle Bin?\n\n{}", path.display());
                let answer = unsafe {
                    MessageBoxW(
                        hwnd,
                        wide(&question).as_ptr(),
                        windows_sys::w!("Glyph"),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    )
                };
                if answer == IDYES {
                    self.change(hwnd, path, FileChange::Trash);
                }
            }
        }
        self.refresh(hwnd);
    }
    fn finish_rename(&mut self, hwnd: HWND, accept: bool) {
        let Some(path) = self.renaming.take() else {
            return;
        };
        let name = edit_value(self.rename);
        unsafe {
            ShowWindow(self.rename, SW_HIDE);
            SetFocus(hwnd);
        }
        if accept {
            self.change(hwnd, path, FileChange::Rename(name));
        }
        self.refresh(hwnd);
    }
    fn change(&mut self, hwnd: HWND, path: PathBuf, action: FileChange) {
        self.busy = true;
        let tx = self.tx.clone();
        let hwnd_id = hwnd as usize;
        std::thread::spawn(move || {
            let result = action.apply(&path);
            if tx.send(JobResult::File(path, action, result)).is_ok() {
                unsafe {
                    PostMessageW(hwnd_id as HWND, RESULTS, 0, 0);
                }
            }
        });
    }
    fn initialize_ole(&mut self) -> Result<(), String> {
        if !self.ole {
            unsafe { windows::Win32::System::Ole::OleInitialize(None) }
                .map_err(|e| e.to_string())?;
            self.ole = true;
        }
        Ok(())
    }
    fn share(&mut self, hwnd: HWND, path: PathBuf) {
        if let Err(e) = self.initialize_ole() {
            self.report(hwnd, Err(e));
            return;
        }
        self.file_share.take();
        self.busy = true;
        let tx = self.tx.clone();
        let hwnd_id = hwnd as usize;
        std::thread::spawn(move || {
            use windows::{
                Storage::StorageFile,
                Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
                core::HSTRING,
            };
            let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
                .ok()
                .and_then(|()| {
                    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
                        .and_then(|operation| operation.get())
                        .and_then(crate::shell_actions::share_reference);
                    unsafe {
                        CoUninitialize();
                    }
                    file
                })
                .map_err(|e| e.to_string());
            if tx.send(JobResult::Share(result)).is_ok() {
                unsafe {
                    PostMessageW(hwnd_id as HWND, RESULTS, 0, 0);
                }
            }
        });
    }
    pub(super) fn key(&mut self, hwnd: HWND, key: u16) -> bool {
        if self.busy {
            return false;
        }
        if let Some(i) = self.theme_choice {
            let n = Appearance::OPTIONS.len();
            match key {
                VK_UP => self.theme_choice = Some((i + n - 1) % n),
                VK_DOWN => self.theme_choice = Some((i + 1) % n),
                VK_RETURN | VK_SPACE => {
                    self.click(hwnd, Target::SetTheme(Appearance::OPTIONS[i]), 0, 0)
                }
                VK_ESCAPE | VK_TAB => self.theme_choice = None,
                _ => return false,
            }
            self.refresh(hwnd);
            return true;
        }
        if self.renaming.is_some() {
            return match key {
                VK_RETURN | VK_ESCAPE => {
                    self.finish_rename(hwnd, key == VK_RETURN);
                    true
                }
                _ => false,
            };
        }
        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
        let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
        let search = unsafe { GetFocus() } == self.search;
        match key {
            0x46 if ctrl => unsafe {
                SetFocus(self.search);
                SendMessageW(self.search, EM_SETSEL, 0, -1);
            },
            0x4e if ctrl => self.launch = Some(Launch::New),
            0x4f if ctrl => self.click(hwnd, Target::Open, 0, 0),
            VK_APPS => self.context(hwnd, -1),
            VK_F10 if shift => self.context(hwnd, -1),
            VK_ESCAPE if search => {
                unsafe {
                    SetWindowTextW(self.search, windows_sys::w!(""));
                    SetFocus(hwnd);
                }
                self.query.clear();
                self.scroll = 0;
                self.preview_jobs(hwnd);
            }
            VK_ESCAPE if self.session.resume => self.launch = Some(Launch::Resume),
            VK_TAB => unsafe {
                SetFocus(if search { hwnd } else { self.search });
            },
            VK_F2 | VK_DELETE if !search => {
                if let Some(p) = self.current() {
                    self.invoke(
                        hwnd,
                        p,
                        if key == VK_F2 {
                            Action::Rename
                        } else {
                            Action::Trash
                        },
                    );
                }
            }
            VK_RETURN => {
                if let Some(path) = self.current() {
                    self.launch = Some(Launch::File(path));
                }
            }
            VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT if !search => {
                let entries = self.library.data.entries(self.section, &self.query);
                if entries.is_empty() {
                    return true;
                }
                let index = entries
                    .iter()
                    .position(|e| Some(&e.path) == self.selected.as_ref());
                let step = if key == VK_LEFT || key == VK_UP {
                    -1
                } else {
                    1
                };
                let next = index.map_or(0, |i| {
                    (i as i32 + step).clamp(0, entries.len() as i32 - 1) as usize
                });
                self.selected = Some(entries[next].path.clone());
                let (width, height) = self.client(hwnd);
                let rail = if width < 815 { 62 } else { 184 };
                let cols = if self.library.data.list_view {
                    1
                } else if width - rail - 58 < 680 {
                    2
                } else {
                    3
                };
                let size = if self.library.data.list_view { 56 } else { 268 };
                let top = if self.section == Section::Home && self.query.is_empty() {
                    319
                } else {
                    193
                };
                let y = top + next as i32 / cols * size;
                self.scroll = self
                    .scroll
                    .clamp((y + size - height + 30).max(0), (y - 61).max(0))
                    .min(self.scroll_max);
            }
            _ => return false,
        }
        self.refresh(hwnd);
        true
    }
}
