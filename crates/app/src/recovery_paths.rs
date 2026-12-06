use std::{
    fs::{self, File},
    path::PathBuf,
};

pub(crate) fn root() -> Option<PathBuf> {
    if let Some(index) = std::env::var_os("GLYPH_LIBRARY_PATH") {
        return PathBuf::from(index).parent().map(|p| p.join("recovery"));
    }
    dirs::data_local_dir().map(|p| p.join("Glyph").join("recovery"))
}

pub(crate) fn pending() -> bool {
    let Some(entries) = root().and_then(|p| fs::read_dir(p).ok()) else {
        return false;
    };
    entries.flatten().any(|e| {
        let p = e.path();
        e.file_name().to_string_lossy().starts_with("draft-")
            && !p.join("closed").is_file()
            && (p.join("a.json").exists() || p.join("b.json").exists())
            && File::options()
                .read(true)
                .write(true)
                .open(p.join("lock"))
                .is_ok_and(|f| f.try_lock().is_ok())
    })
}
