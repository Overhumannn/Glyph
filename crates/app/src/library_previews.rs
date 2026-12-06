use crate::library::Preview;
use std::{
    io::{self, Read, Write},
    path::PathBuf,
};

pub(crate) fn load(paths: Vec<PathBuf>, mut emit: impl FnMut(PathBuf, Option<Preview>) -> bool) {
    for path in paths {
        let preview = Preview::read_path(&path);
        if !emit(path, preview) {
            break;
        }
    }
}

// The shortcut process requests a batch of Word/Glyph previews over anonymous pipes.
// Limit the request to the size of a library index and stream one bounded result per file.
pub(crate) fn write_batch() -> io::Result<()> {
    let input = io::stdin();
    let paths: Vec<PathBuf> = serde_json::from_reader(input.lock().take(512 * 1024))?;
    if paths.len() > 60 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many previews",
        ));
    }
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for path in paths {
        serde_json::to_writer(&mut out, &Preview::read_path(&path))?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}
