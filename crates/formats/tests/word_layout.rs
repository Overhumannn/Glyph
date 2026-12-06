use glyph_document::{Document, TabSection};
use glyph_formats::{
    LayoutChange, change_word_layout, import_docx, inspect_word_layout, write_docx,
};
use std::io::{Cursor, Read};
use zip::ZipArchive;

const WORD: &[u8] = include_bytes!("fixtures/structured-word.docx");

fn export(doc: &Document) -> Vec<u8> {
    let mut data = Cursor::new(Vec::new());
    write_docx(&mut data, doc).unwrap();
    data.into_inner()
}

fn xml(data: &[u8], part: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(data)).unwrap();
    let mut xml = String::new();
    archive
        .by_name(part)
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

#[test]
fn a_new_table_and_page_text_survive_glyph_and_word_saves() {
    let mut doc = Document::from_text("First page\nNotes");
    doc.set_sections(&[
        TabSection {
            start: 0,
            name: "Plan".into(),
            depth: 0,
        },
        TabSection {
            start: 1,
            name: "Notes".into(),
            depth: 1,
        },
    ])
    .unwrap();
    doc.set_active_tab_index(1);
    let tab = doc.tabs()[1].id;
    let doc = change_word_layout(
        &doc,
        LayoutChange::Table {
            rows: 2,
            columns: 3,
        },
    )
    .unwrap();
    let layout = inspect_word_layout(&doc).unwrap();
    assert_eq!(layout.tables[0].len(), 2);
    assert_eq!(layout.tables[0][1].len(), 3);
    assert_eq!(doc.active_tab_index(), 1);
    assert_eq!(doc.tabs()[1].id, tab);
    let paragraph = layout.tables[0][1][2].paragraph.unwrap();
    let doc = change_word_layout(
        &doc,
        LayoutChange::Cell {
            paragraph,
            text: "Résumé & 東京".into(),
        },
    )
    .unwrap();
    let doc = change_word_layout(
        &doc,
        LayoutChange::Header {
            text: "Field notebook".into(),
        },
    )
    .unwrap();
    let doc = change_word_layout(
        &doc,
        LayoutChange::Footer {
            text: "December".into(),
        },
    )
    .unwrap();
    let mut bytes = Cursor::new(Vec::new());
    glyph_storage::encode(&mut bytes, &doc).unwrap();
    let stored = glyph_storage::decode(bytes.get_ref()).unwrap();
    let (reopened, _) = import_docx(&export(&stored)).unwrap();
    let layout = inspect_word_layout(&reopened).unwrap();
    assert_eq!(layout.header.as_deref(), Some("Field notebook"));
    assert_eq!(layout.footer.as_deref(), Some("December"));
    assert_eq!(layout.tables[0][1][2].text, "Résumé & 東京");
    assert_eq!(reopened.tabs()[1].depth, 1);
}

#[test]
fn updating_imported_page_text_keeps_the_table_merge_and_other_parts() {
    let (doc, _) = import_docx(WORD).unwrap();
    let header = inspect_word_layout(&doc).unwrap().header.unwrap();
    let doc = change_word_layout(
        &doc,
        LayoutChange::Header {
            text: format!("{header} ✓"),
        },
    )
    .unwrap();
    let bytes = export(&doc);
    assert_eq!(
        xml(&bytes, "word/document.xml"),
        xml(WORD, "word/document.xml")
    );
    assert_eq!(
        xml(&bytes, "word/footer1.xml"),
        xml(WORD, "word/footer1.xml")
    );
    let (reopened, _) = import_docx(&bytes).unwrap();
    let layout = inspect_word_layout(&reopened).unwrap();
    assert!(layout.header.unwrap().ends_with(" ✓"));
    assert_eq!(layout.tables[0][0][0].span, 2);
}

#[test]
fn multiline_cell_input_and_oversized_tables_are_rejected() {
    let (doc, _) = import_docx(WORD).unwrap();
    let p = inspect_word_layout(&doc).unwrap().tables[0][0][0]
        .paragraph
        .unwrap();
    assert!(
        change_word_layout(
            &doc,
            LayoutChange::Cell {
                paragraph: p,
                text: "a\nb".into()
            }
        )
        .is_err()
    );
    assert!(
        change_word_layout(
            &doc,
            LayoutChange::Table {
                rows: 0,
                columns: 255
            }
        )
        .is_err()
    );
}
