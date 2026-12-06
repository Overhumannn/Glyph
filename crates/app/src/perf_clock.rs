use std::{
    fs::File,
    io::Write,
    sync::{Mutex, OnceLock},
};
use windows_sys::Win32::System::Performance::QueryPerformanceCounter;
pub(crate) fn log(event: &str, number: u64) {
    static OUTPUT: OnceLock<Option<Mutex<File>>> = OnceLock::new();
    let output = OUTPUT.get_or_init(|| {
        std::env::var_os("GLYPH_PERF_FILE")
            .and_then(|p| File::options().create(true).append(true).open(p).ok())
            .map(Mutex::new)
    });
    if let Some(file) = output {
        let mut tick = 0;
        unsafe {
            QueryPerformanceCounter(&mut tick);
        }
        if let Ok(mut log) = file.lock() {
            let line = format!("{event} {tick} {number}\n");
            let _ = log.write_all(line.as_bytes());
        }
    }
}
pub(crate) fn mark(event: &str) {
    log(event, 0);
}
