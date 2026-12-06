use std::path::PathBuf;

#[cfg(windows)]
pub(crate) fn initialize_windows_loader() {
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
    };
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
}
pub(crate) enum Launch {
    Library,
    File(PathBuf),
    #[cfg(windows)]
    New,
    #[cfg(windows)]
    Example,
    #[cfg(windows)]
    Resume,
    #[cfg(windows)]
    Exit,
}

impl Launch {
    pub(crate) fn requested() -> Self {
        let Some(value) = std::env::args_os().nth(1) else {
            return Self::Library;
        };
        #[cfg(windows)]
        {
            if value == "--new" {
                return Self::New;
            }
            if value == "--sample" {
                return Self::Example;
            }
        }
        Self::File(PathBuf::from(value))
    }
}
