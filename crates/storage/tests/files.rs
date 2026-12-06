use std::{fs::File, io::Write};

use glyph_document::{Document, Kind, Paragraph, Style};
use glyph_storage::{StorageError, import_text, open, save};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[test]
fn tabbed_file_keeps_pages_styles_selection_and_search_boundaries() {
    use glyph_document::{Editor, PageSetup, Selection, TabbedEditor};
    let room = tempdir().unwrap();
    let path = room.path().join("Книга.glyph");
    let strong = Style {
        bold: true,
        ..Default::default()
    };
    let p = Paragraph::new(
        Kind::Heading1,
        &[("📝 Пр", strong), ("имер!", Style::default())],
    )
    .unwrap();
    let original = Document::new(vec![p])
        .unwrap()
        .with_page_setup(PageSetup::default());
    let mut book = TabbedEditor::new(Editor::new(original.clone()).unwrap());
    assert_eq!(original, book.snapshot());
    assert!(book.rename_active("Исходники"));
    let first = book.selection();
    book.add_tab();
    assert!(book.rename_active("Заметки"));
    book.replace("пример!\nещё Пример!");
    let second = book.selection();
    let hits = book.search_tabs("ПРИМЕР!", None);
    assert_eq!(hits.iter().map(|h| h.tab).collect::<Vec<_>>(), [0, 1, 1]);
    assert_eq!(book.search_tabs("пример!", Some(1)), hits[1..]);
    book.activate(0);
    assert_eq!(book.selection(), first);
    book.select(hits[0].selection);
    assert_eq!(book.selected_text(), "Пример!");
    book.activate(1);
    assert_eq!(book.selection(), second);
    let stamp = book.book_revision();
    book.replace_matches(&hits, "X");
    assert!(!book.is_at(&stamp));
    book.undo();
    assert_eq!(book.document().plain_text(), "пример!\nещё Пример!");
    book.activate(0);
    assert_eq!(book.document().plain_text(), "📝 X");
    book.undo();
    assert!(book.is_at(&stamp));
    book.activate(1);
    let full = book.snapshot();
    save(&path, &full, false).unwrap();
    let loaded = open(&path).unwrap();
    assert_eq!(full, loaded);
    let mut reopened = TabbedEditor::new(Editor::new(loaded).unwrap());
    assert_eq!(
        (reopened.active_index(), reopened.tab_name(1)),
        (1, "Заметки")
    );
    reopened.activate(0);
    assert_eq!(reopened.document(), &original);
    let pos = reopened.document().end();
    reopened.select(Selection::caret(pos));
    assert!(
        full.for_export()
            .unwrap()
            .plain_text()
            .starts_with("Исходники\n📝 Пример!\nЗаметки\n")
    );
}

#[test]
fn nested_tabs_keep_order_and_contents_after_inserting_into_an_earlier_parent() {
    use glyph_document::{Editor, TabbedEditor};
    let mut book = TabbedEditor::new(Editor::new(Document::from_text("Cover")).unwrap());
    book.add_tab();
    book.replace("Other root");
    book.activate(0);
    assert!(book.add_subtab());
    book.replace("First child");
    assert!(book.add_subtab());
    book.replace("Grandchild");
    book.activate(0);
    assert!(book.add_subtab());
    book.replace("Second child");
    let doc = book.snapshot();
    let temp = tempdir().unwrap();
    let path = temp.path().join("nested.glyph");
    save(&path, &doc, false).unwrap();
    let read = open(&path).unwrap();
    assert_eq!(doc, read);
    let book = TabbedEditor::new(Editor::new(read).unwrap());
    assert_eq!(book.active_index(), 3);
    let order = (0..book.tab_count())
        .map(|i| (book.tab_depth(i), book.editor_at(i).document().plain_text()))
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            (0, "Cover"),
            (1, "First child"),
            (2, "Grandchild"),
            (1, "Second child"),
            (0, "Other root")
        ]
        .map(|(d, s)| (d, s.into()))
    );
}

#[test]
fn invalid_tab_boundaries_names_and_active_identity_are_rejected() {
    use glyph_document::{Editor, TabbedEditor};
    let mut book = TabbedEditor::new(Editor::new(Document::from_text("one")).unwrap());
    book.add_tab();
    let doc = serde_json::to_value(book.snapshot()).unwrap();
    for invalid in [
        "anchor",
        "name",
        "id",
        "active",
        "root depth",
        "skipped parent",
    ] {
        let mut value = doc.clone();
        match invalid {
            "anchor" => value["tabs"][1]["start"] = value["tabs"][0]["start"].clone(),
            "name" => value["tabs"][1]["name"] = "   ".into(),
            "id" => value["tabs"][1]["id"] = value["tabs"][0]["id"].clone(),
            "root depth" => value["tabs"][0]["depth"] = 1.into(),
            "skipped parent" => value["tabs"][1]["depth"] = 2.into(),
            _ => value["active_tab"] = value["blocks"][0]["id"].clone(),
        }
        assert!(
            serde_json::from_value::<Document>(value).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn round_trip_keeps_styles_and_ids_and_supports_replacement() {
    let room = tempdir().unwrap();
    let path = room.path().join("Создание.glyph");
    let paragraph = Paragraph::new(
        Kind::Heading1,
        &[
            ("Draft ", Style::default()),
            (
                "📝",
                Style {
                    italic: true,
                    underline: true,
                    ..Style::default()
                },
            ),
        ],
    )
    .unwrap();
    let document = Document::new(vec![paragraph]).unwrap();
    save(&path, &document, false).unwrap();
    assert_eq!(open(&path).unwrap(), document);
    let next = Document::from_text("updated\n第二行");
    assert!(save(&path, &next, false).is_err());
    assert_eq!(open(&path).unwrap(), document);
    save(&path, &next, true).unwrap();
    assert_eq!(open(&path).unwrap(), next);
}

#[test]
fn refuses_to_write_over_an_import_source() {
    let room = tempdir().unwrap();
    let path = room.path().join("draft.txt");
    std::fs::write(&path, "\u{feff}one\r\nтекст").unwrap();
    let document = import_text(&path).unwrap();
    assert_eq!(document.plain_text(), "one\nтекст");
    assert!(matches!(
        save(&path, &document, true),
        Err(StorageError::Extension)
    ));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "\u{feff}one\r\nтекст"
    );
}

#[test]
fn rejects_non_glyph_and_invalid_schema_data() {
    let room = tempdir().unwrap();
    let path = room.path().join("bad.glyph");
    std::fs::write(&path, b"not a zip").unwrap();
    assert!(open(&path).is_err());
    write_archive(&path, 1, "document.json", br#"{"blocks":[]}"#);
    assert!(open(&path).is_err());
    write_archive(&path, 99, "document.json", br#"{}"#);
    assert!(matches!(
        open(&path),
        Err(StorageError::UnsupportedVersion(99))
    ));
    write_archive(&path, 1, "../outside.json", br#"{}"#);
    assert!(open(&path).is_err());
    assert!(!room.path().join("outside.json").exists());
}

#[test]
fn reads_version_one_documents_and_preserves_their_formatting_on_save() {
    let room = tempdir().unwrap();
    let path = room.path().join("old.glyph");
    let body = br#"{"blocks":[{"id":"706e2d7f-4756-42a9-bdf4-f8dc141957a3","kind":"body","text":"Hello","runs":[{"end":5,"style":{"bold":true,"italic":false,"underline":false}}]}]}"#;
    write_archive(&path, 1, "document.json", body);
    let document = open(&path).unwrap();
    assert_eq!(document.plain_text(), "Hello");
    assert!(document.blocks()[0].runs().next().unwrap().1.bold);
    save(&path, &document, true).unwrap();
    assert_eq!(open(&path).unwrap(), document);
}

fn write_archive(path: &std::path::Path, version: u32, member: &str, bytes: &[u8]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("manifest.json", options).unwrap();
    write!(zip, r#"{{"format":"glyph-document","version":{version}}}"#).unwrap();
    zip.start_file(member, options).unwrap();
    zip.write_all(bytes).unwrap();
    zip.finish().unwrap();
}
