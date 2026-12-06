//! Exercise ENOSPC on a small disposable volume created by tools/test_low_space_linux.sh.
use glyph_document::Document;
use glyph_storage::{
    open,
    recovery::{Session, recover_next},
    save,
};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::PathBuf,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let volume = PathBuf::from(std::env::args_os().nth(1).ok_or("missing test volume")?);
    let dir = tempfile::tempdir_in(volume)?;
    let root = dir.path().join("recovery");
    let file = dir.path().join("old.glyph");
    let initial = Document::from_text("First committed version");
    let edited = Document::from_text(&"updated text ".repeat(4096));
    save(&file, &initial, false)?;
    let mut session = Session::create(&root)?;
    session.checkpoint(&initial)?;
    let ballast = dir.path().join("ballast");
    let mut filler = File::create(&ballast)?;
    let mut full = false;
    // Bound the experiment even when the caller passes an ordinary filesystem.
    for _ in 0..2048 {
        if let Err(e) = filler.write_all(&[0; 4096]) {
            if e.kind() != io::ErrorKind::StorageFull {
                return Err(e.into());
            }
            full = true;
            break;
        }
    }
    drop(filler);
    if !full {
        return Err("expected a disposable tmpfs of 4 MiB".into());
    }
    assert!(session.checkpoint(&edited).is_err());
    assert!(save(&file, &edited, true).is_err());
    assert_eq!(open(&file)?.plain_text(), initial.plain_text());
    drop(session);
    fs::remove_file(ballast)?;
    let (mut recovered, doc) = recover_next(&root)?.ok_or("missing previous snapshot")?;
    assert_eq!(doc.plain_text(), initial.plain_text());
    recovered.checkpoint(&edited)?;
    drop(recovered);
    assert_eq!(
        recover_next(&root)?.unwrap().1.plain_text(),
        edited.plain_text()
    );
    println!(
        "ENOSPC: manual save and checkpoint both failed safely, previous data reopened, retry succeeded"
    );
    Ok(())
}
