use crate::library::Preview;
use std::{
    io::{self, BufRead, BufReader},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
};

pub(crate) fn load(paths: Vec<PathBuf>, mut emit: impl FnMut(PathBuf, Option<Preview>) -> bool) {
    let mut complex = Vec::new();
    for path in paths {
        let suffix = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let preview = if suffix.eq_ignore_ascii_case("txt") {
            Preview::text_file(&path)
        } else {
            complex.push(path);
            continue;
        };
        if !emit(path, preview) {
            return;
        }
    }
    if complex.is_empty() {
        return;
    }
    let Ok(mut child) = start() else {
        return;
    };
    let result = (|| -> io::Result<()> {
        let input = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("missing preview input pipe"))?;
        serde_json::to_writer(input, &complex)?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("missing preview output pipe"))?;
        let mut replies = BufReader::new(output).lines();
        for path in complex {
            let Some(line) = replies.next() else {
                break;
            };
            if !emit(path, serde_json::from_str(&line?)?) {
                break;
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
}
fn start() -> io::Result<Child> {
    let engine = std::env::current_exe()?.with_file_name("Glyph.exe");
    Command::new(engine)
        .arg("--library-previews")
        .env_remove("GLYPH_PERF_FILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
        .spawn()
}
