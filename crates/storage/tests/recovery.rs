use glyph_document::{Document, Editor};
use glyph_storage::recovery::{Session, recover_next};
use std::fs;

#[test]
fn checkpoint_is_incremental_locked_and_survives_interruption() {
    let root = tempfile::tempdir().unwrap();
    let original = Document::from_text("one\ntwo");
    let mut writer = Session::create(root.path()).unwrap();
    writer.checkpoint(&original).unwrap();
    assert!(recover_next(root.path()).unwrap().is_none());
    let mut editor = Editor::new(original.clone()).unwrap();
    editor.replace("Edited ");
    writer.checkpoint(editor.document()).unwrap();
    let dir = root
        .path()
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(dir.join("objects").read_dir().unwrap().count(), 3);
    drop(writer); // OS releases this lock on process exit.
    let (writer, restored) = recover_next(root.path()).unwrap().unwrap();
    assert_eq!(&restored, editor.document());
    drop(writer);
    fs::write(dir.join("a.json"), b"incomplete").unwrap();
    let (mut writer, older) = recover_next(root.path()).unwrap().unwrap();
    assert_eq!(older, original);
    writer.retire().unwrap();
    assert!(recover_next(root.path()).unwrap().is_none());
}

#[test]
fn write_failure_and_corrupt_objects_do_not_destroy_the_previous_generation() {
    let root = tempfile::tempdir().unwrap();
    let mut session = Session::create(root.path()).unwrap();
    let doc = Document::from_text("first");
    session.checkpoint(&doc).unwrap();
    let dir = root
        .path()
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::create_dir(dir.join("a.json")).unwrap(); // installing the next manifest must fail
    assert!(session.checkpoint(&Document::from_text("second")).is_err());
    drop(session);
    let (session, restored) = recover_next(root.path()).unwrap().unwrap();
    assert_eq!(restored, doc);
    drop(session);
    for o in dir.join("objects").read_dir().unwrap() {
        fs::write(o.unwrap().path(), b"broken").unwrap();
    }
    assert!(recover_next(root.path()).is_err());
    assert!(dir.join("b.json").exists());
}

#[test]
fn a_failed_retirement_preserves_the_lock_and_accepts_later_checkpoints() {
    let root = tempfile::tempdir().unwrap();
    let mut session = glyph_storage::recovery::Session::create(root.path()).unwrap();
    session
        .checkpoint(&glyph_document::Document::from_text("first"))
        .unwrap();
    let dir = std::fs::read_dir(root.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::create_dir(dir.join("closed")).unwrap();
    assert!(session.retire().is_err());
    assert!(!session.is_closed());
    session
        .checkpoint(&glyph_document::Document::from_text(
            "after retirement write failure",
        ))
        .unwrap();
    assert!(
        glyph_storage::recovery::recover_next(root.path())
            .unwrap()
            .is_none()
    );
    std::fs::remove_dir(dir.join("closed")).unwrap();
    drop(session);
    let (_, doc) = glyph_storage::recovery::recover_next(root.path())
        .unwrap()
        .unwrap();
    assert_eq!(doc.plain_text(), "after retirement write failure");
}
