use glyph_document::{Direction, Document, Editor, Kind, Mark, Selection, Style};
use proptest::prelude::*;

#[test]
fn split_merge_and_undo_preserve_ids_and_runs() {
    let doc = Document::from_text("alpha\nbeta\ngamma");
    let mut editor = Editor::new(doc.clone()).unwrap();
    let blocks = doc.blocks();
    let selection = Selection {
        anchor: blocks[1].position(2),
        head: blocks[0].position(2),
    };
    assert!(editor.select(selection));
    assert_eq!(editor.selected_text(), "pha\nbe");
    editor.toggle_mark(Mark::Bold);
    assert_eq!(
        editor.document().blocks()[0].runs().collect::<Vec<_>>(),
        vec![
            ("al", Style::default()),
            (
                "pha",
                Style {
                    bold: true,
                    ..Style::default()
                }
            )
        ]
    );
    editor.replace("📝\r\nwords");

    assert_eq!(editor.document().plain_text(), "al📝\nwordsta\ngamma");
    assert_eq!(editor.document().blocks()[0].id(), blocks[0].id());
    assert_eq!(editor.document().blocks()[2].id(), blocks[2].id());
    let after = editor.document().clone();
    editor.undo();
    assert_eq!(editor.selection(), selection);
    editor.undo();
    assert_eq!(editor.document(), &doc);
    editor.redo();
    editor.redo();
    assert_eq!(editor.document(), &after);
}

#[test]
fn deletion_treats_a_grapheme_and_a_paragraph_break_as_units() {
    let doc = Document::from_text("👩🏽‍💻\ne\u{301}");
    let mut editor = Editor::new(doc.clone()).unwrap();
    editor.select(Selection::caret(doc.end()));
    editor.delete(Direction::Backward);
    assert_eq!(editor.document().plain_text(), "👩🏽‍💻\n");
    editor.delete(Direction::Backward);
    assert_eq!(editor.document().plain_text(), "👩🏽‍💻");
    editor.delete(Direction::Backward);
    assert_eq!(editor.document().plain_text(), "");
    editor.undo();
    editor.undo();
    editor.undo();
    assert_eq!(editor.document(), &doc);
    assert_eq!(editor.selection(), Selection::caret(doc.end()));
}

#[test]
fn inserting_before_a_combining_mark_leaves_a_grapheme_boundary() {
    let doc = Document::from_text("\u{301}x");
    let mut editor = Editor::new(doc).unwrap();
    let inserted = editor.replace("e");
    assert_eq!(inserted.end.byte, 1);
    assert_eq!(editor.selection().head.byte, "e\u{301}".len());
    editor.delete(Direction::Backward);
    assert_eq!(editor.document().plain_text(), "x");
}

#[test]
fn paragraph_format_stops_before_unselected_paragraph_and_redo_branches() {
    let doc = Document::from_text("one\ntwo");
    let mut editor = Editor::new(doc.clone()).unwrap();
    editor.select(Selection {
        anchor: doc.start(),
        head: doc.blocks()[1].position(0),
    });
    editor.set_kind(Kind::Heading1);
    assert_eq!(editor.document().blocks()[0].kind(), Kind::Heading1);
    assert_eq!(editor.document().blocks()[1].kind(), Kind::Body);
    editor.undo();
    editor.replace("three");
    assert!(!editor.can_redo());
    assert_ne!(editor.revision(), 1);
}

#[test]
fn composing_and_committing_forms_one_undo_step() {
    let doc = Document::from_text("draft");
    let mut editor = Editor::new(doc.clone()).unwrap();
    let selection = Selection {
        anchor: doc.start(),
        head: doc.end(),
    };
    editor.select(selection);
    editor.begin_group();
    let marked = editor.replace("に");
    editor.select(Selection {
        anchor: marked.start,
        head: marked.end,
    });
    let marked = editor.replace("日本");
    editor.select(Selection {
        anchor: marked.start,
        head: marked.end,
    });
    editor.replace("日本語");
    editor.end_group();
    editor.undo();
    assert_eq!(editor.document(), &doc);
    assert_eq!(editor.selection(), selection);
    assert!(!editor.can_undo());
    editor.redo();
    assert_eq!(editor.document().plain_text(), "日本語");
}

proptest! {
    #[test]
    fn replace_undo_redo_preserves_a_valid_document(
        original in "[a-zА-Яé📝\n]{1,100}",
        replacement in "[a-zА-Яé📝\r\n]{0,40}",
        a in any::<usize>(),
        b in any::<usize>(),
    ) {
        let document = Document::from_text(&original);
        let positions: Vec<_> = document.blocks().iter().flat_map(|block| {
            block.text().char_indices().map(|(byte, _)| block.position(byte))
                .chain([block.position(block.text().len())])
        }).collect();
        let selection = Selection { anchor: positions[a % positions.len()], head: positions[b % positions.len()] };
        let mut editor = Editor::new(document.clone()).unwrap();
        prop_assert!(editor.select(selection));
        editor.replace(&replacement);
        prop_assert!(editor.document().validate().is_ok());
        let modified = editor.document().clone();
        editor.undo();
        prop_assert_eq!(editor.document(), &document);
        prop_assert_eq!(editor.selection(), selection);
        editor.redo();
        prop_assert_eq!(editor.document(), &modified);
    }
}

#[test]
fn replacing_identical_text_undoes_the_selection_without_dirtying_the_document() {
    let doc = Document::from_text("é");
    let mut editor = Editor::new(doc.clone()).unwrap();
    let selected = Selection {
        anchor: doc.start(),
        head: doc.end(),
    };
    editor.select(selected);
    editor.replace("é");
    assert_eq!(editor.revision(), 0);
    assert_eq!(editor.selection(), Selection::caret(doc.end()));
    editor.begin_group();
    editor.replace("!");
    editor.end_group();
    editor.undo();
    assert_eq!(editor.selection(), Selection::caret(doc.end()));
    editor.undo();
    assert_eq!(editor.selection(), selected);
    assert_eq!(editor.revision(), 0);
    editor.redo();
    assert_eq!(editor.selection(), Selection::caret(doc.end()));
}
