use glyph_document::{Editor, Selection, TabbedEditor};
use glyph_formats::{import_docx, write_docx};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
};
use tempfile::tempdir;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const FIXTURE: &[u8] = include_bytes!("fixtures/structured-word.docx");
fn parts(data: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = ZipArchive::new(Cursor::new(data)).unwrap();
    let mut parts = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        parts.insert(name, bytes);
    }
    parts
}
fn loose_pack(parts: BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        z.start_file(name, SimpleFileOptions::default()).unwrap();
        z.write_all(&bytes).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn save(doc: &glyph_document::Document) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    write_docx(&mut out, doc).unwrap();
    out.into_inner()
}
#[test]
fn untouched_word_is_identical_even_after_a_glyph_save_and_reopen() {
    let (doc, _) = import_docx(FIXTURE).unwrap();
    let dir = tempdir().unwrap();
    let path = dir.path().join("copy.glyph");
    glyph_storage::save(&path, &doc, false).unwrap();
    let stored = glyph_storage::open(&path).unwrap();
    let book = TabbedEditor::new(Editor::new(stored).unwrap());
    assert_eq!(save(&book.snapshot()), FIXTURE);
}
#[test]
fn editing_a_merged_table_cell_preserves_layout_and_every_other_part() {
    let mut before = parts(FIXTURE);
    let input = String::from_utf8(before["word/document.xml"].clone()).unwrap();
    let at = input.find("Merged header").unwrap();
    let special = r#"<w:bookmarkStart w:id="9" w:name="CellAnchor"/>"#;
    let pos = input[..at].rfind("<w:r>").unwrap();
    before.insert(
        "word/document.xml".into(),
        [&input[..pos], special, &input[pos..]]
            .concat()
            .into_bytes(),
    );
    before.insert(
        "customXml/item1.xml".into(),
        b"<metadata>roundtrip</metadata>".to_vec(),
    );
    let file = loose_pack(before.clone());
    let (doc, _) = import_docx(&file).unwrap();
    let cell = doc
        .blocks()
        .iter()
        .find(|p| p.text() == "Merged header")
        .unwrap();
    let mut editor = Editor::new(doc.clone()).unwrap();
    editor.select(Selection::caret(cell.position(cell.text().len())));
    editor.replace(" ✓");
    let archive = save(editor.document());
    let mut after = parts(&archive);
    let main = String::from_utf8(after.remove("word/document.xml").unwrap()).unwrap();
    let old = String::from_utf8(before.remove("word/document.xml").unwrap()).unwrap();
    assert_eq!(before, after);
    for item in [
        "<w:tbl>",
        "<w:gridSpan",
        "<w:sectPr",
        "<w:headerReference",
        "<w:footerReference",
        special,
    ] {
        assert!(main.contains(item));
        assert_eq!(main.matches(item).count(), old.matches(item).count());
    }
    assert!(
        import_docx(&archive)
            .unwrap()
            .0
            .plain_text()
            .contains("Merged header ✓")
    );
}
#[test]
fn style_changes_round_trip_without_replacing_the_table_or_headers() {
    let (doc, _) = import_docx(FIXTURE).unwrap();
    let p = doc
        .blocks()
        .iter()
        .find(|p| p.text() == "Merged header")
        .unwrap();
    let mut editor = Editor::new(doc.clone()).unwrap();
    editor.select(Selection {
        anchor: p.position(0),
        head: p.position(6),
    });
    editor.format_text(|s| s.italic = true);
    let out = save(editor.document());
    let copy = import_docx(&out).unwrap().0;
    assert!(
        copy.blocks()
            .iter()
            .find(|p| p.text() == "Merged header")
            .unwrap()
            .runs()
            .next()
            .unwrap()
            .1
            .italic
    );
    assert_eq!(
        parts(&out)["word/header1.xml"],
        parts(FIXTURE)["word/header1.xml"]
    );
}
#[test]
fn incompatible_changes_leave_existing_destination_untouched() {
    let (doc, _) = import_docx(FIXTURE).unwrap();
    let mut editor = Editor::new(doc.clone()).unwrap();
    editor.select(Selection {
        anchor: doc.start(),
        head: doc.end(),
    });
    editor.replace("rewrite");
    let dir = tempdir().unwrap();
    let dest = dir.path().join("existing.docx");
    fs::write(&dest, FIXTURE).unwrap();
    assert!(glyph_formats::export_docx(&dest, editor.document(), true).is_err());
    assert_eq!(fs::read(dest).unwrap(), FIXTURE);
}

#[test]
fn renamed_docx_tabs_survive_word_export_and_a_second_text_edit() {
    let (doc, _) = import_docx(FIXTURE).unwrap();
    let mut book = TabbedEditor::new(Editor::new(doc).unwrap());
    assert!(book.rename_active("Project & notes"));
    let out = save(&book.snapshot());
    let before = parts(FIXTURE);
    let after = parts(&out);
    assert_eq!(before["word/document.xml"], after["word/document.xml"]);
    let (restored, _) = import_docx(&out).unwrap();
    assert_eq!(restored.tabs()[0].name, "Project & notes");
    let mut book = TabbedEditor::new(Editor::new(restored).unwrap());
    let start = book.document().start();
    book.select(Selection::caret(start));
    book.replace("Verified ");
    let (again, _) = import_docx(&save(&book.snapshot())).unwrap();
    assert_eq!(again.tabs()[0].name, "Project & notes");
    assert!(again.plain_text().contains("Verified "));
}

#[test]
fn inserted_plain_body_paragraph_reopens_with_inherited_word_style() {
    let mut package = parts(FIXTURE);
    let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Before after</w:t></w:r></w:p></w:body></w:document>"#;
    package.insert("word/document.xml".into(), xml.as_bytes().to_vec());
    let (doc, _) = import_docx(&loose_pack(package)).unwrap();
    let mut editor = Editor::new(doc.clone()).unwrap();
    editor.select(Selection::caret(doc.blocks()[0].position(6)));
    editor.replace("\n");
    let exported = save(editor.document());
    let check = import_docx(&exported).unwrap().0;
    assert_eq!(check.blocks().len(), 2);
    assert_eq!(check.plain_text(), "Before\n after");
}

#[test]
fn editing_a_body_run_preserves_numbering_hyperlinks_notes_media_and_properties() {
    let mut package = parts(FIXTURE);
    let original = String::from_utf8(package["word/document.xml"].clone()).unwrap();
    let xml=original.replace("<w:body>",r#"<w:body><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="7"/></w:numPr></w:pPr><w:hyperlink w:anchor="Section"><w:r><w:t>Reference</w:t></w:r></w:hyperlink><w:r><w:footnoteReference w:id="3"/></w:r></w:p>"#);
    package.insert("word/document.xml".into(), xml.into_bytes());
    for (name,bytes) in [
        ("word/numbering.xml",r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:num w:numId="7"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#.as_bytes()),
        ("word/footnotes.xml",b"<notes>Protected note</notes>"),
        ("docProps/custom.xml",b"<properties>Private to this file</properties>"),
        ("word/media/image2.png",include_bytes!("../../../assets/branding/glyph-mark.png").as_slice()),
    ] { package.insert(name.into(),bytes.to_vec()); }
    let (doc, _) = import_docx(&loose_pack(package.clone())).unwrap();
    let cell = doc
        .blocks()
        .iter()
        .find(|p| p.text() == "Merged header")
        .unwrap();
    let mut editor = Editor::new(doc.clone()).unwrap();
    editor.select(Selection::caret(cell.position(0)));
    editor.replace("Edited ");
    let mut changed = parts(&save(editor.document()));
    let edited = String::from_utf8(changed.remove("word/document.xml").unwrap()).unwrap();
    let previous = String::from_utf8(package.remove("word/document.xml").unwrap()).unwrap();
    assert_eq!(changed, package);
    for tag in [
        "w:numPr",
        "w:hyperlink",
        "w:footnoteReference",
        "w:sectPr",
        "w:tbl",
    ] {
        assert!(edited.contains(tag));
        assert_eq!(edited.matches(tag).count(), previous.matches(tag).count());
    }
}
