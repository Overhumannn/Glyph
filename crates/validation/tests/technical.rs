use glyph_document::{Document, Kind, Paragraph, Style};
use glyph_validation::shape;
use parley::{Affinity, Cursor, FontContext, LayoutContext, PositionedLayoutItem};
use yrs::{
    Any, Assoc, Doc, GetString, IndexedSequence, Map, OffsetKind, Options, ReadTxn, Text,
    TextPrelim, TextRef, Transact, Update,
    types::{Attrs, text::YChange},
    undo::UndoManager,
    updates::decoder::Decode,
};

#[test]
fn parley_exposes_wrapped_styled_bidi_glyphs_and_caret_geometry() {
    let block = Paragraph::new(
        Kind::Body,
        &[
            ("Alpha βeta. ", Style::default()),
            (
                "العربية",
                Style {
                    bold: true,
                    underline: true,
                    ..Style::default()
                },
            ),
            (
                " and a longer clause with text that must wrap.",
                Style::default(),
            ),
        ],
    )
    .unwrap();
    let mut fonts = FontContext::new();
    let mut scratch = LayoutContext::new();
    let layout = shape(&mut fonts, &mut scratch, &block, 163.);
    assert!(layout.len() >= 2);
    assert!(
        layout
            .lines()
            .flat_map(|line| line.runs())
            .any(|run| run.is_rtl())
    );
    assert!(layout.lines().flat_map(|line| line.items()).any(|item| {
        matches!(item, PositionedLayoutItem::GlyphRun(run)
            if run.style().underline.is_some() && run.positioned_glyphs().next().is_some())
    }));
    let caret = Cursor::from_byte_index(&layout, 3, Affinity::Downstream);
    let bounds = caret.geometry(&layout, 1.);
    let hit = Cursor::from_point(
        &layout,
        ((bounds.x0 + bounds.x1) / 2.) as f32,
        ((bounds.y0 + bounds.y1) / 2.) as f32,
    );
    assert_eq!(hit.index(), caret.index());
}

#[test]
fn yrs_merges_decorated_offline_edits_and_keeps_remote_edits_on_local_undo() {
    let model = Document::from_text("A📝B");
    let block = &model.blocks()[0];
    let key = block.id().to_string();
    let a = Doc::with_options(Options {
        offset_kind: OffsetKind::Utf16,
        ..Options::default()
    });
    let b = Doc::with_options(Options {
        offset_kind: OffsetKind::Utf16,
        ..Options::default()
    });
    let a_blocks = a.get_or_insert_map("paragraphs");
    let a_text = a_blocks.insert(
        &mut a.transact_mut(),
        key.as_str(),
        TextPrelim::new(block.text()),
    );
    let b_blocks = b.get_or_insert_map("paragraphs");
    transfer(&a, &b);
    let b_text = b_blocks
        .get(&b.transact(), &key)
        .unwrap()
        .cast::<TextRef>()
        .unwrap();
    let anchor = a_text.sticky_index(&a.transact(), 3, Assoc::After).unwrap();
    let mut undo = UndoManager::<()>::new();
    undo.expand_scope(&a, &a_text);
    undo.include_origin("local");

    let bold = Attrs::from([("bold".into(), Any::Bool(true))]);
    let italic = Attrs::from([("italic".into(), Any::Bool(true))]);
    a_text.insert_with_attributes(&mut a.transact_mut_with("local"), 1, "x", bold);
    b_text.insert_with_attributes(&mut b.transact_mut_with("local"), 0, "y", italic);
    transfer(&a, &b);
    transfer(&b, &a);
    assert_eq!(a_text.get_string(&a.transact()), "yAx📝B");
    assert_eq!(
        a_text.get_string(&a.transact()),
        b_text.get_string(&b.transact())
    );
    let a_runs = a_text.diff(&a.transact(), YChange::identity);
    assert_eq!(a_runs, b_text.diff(&b.transact(), YChange::identity));
    assert!(a_runs.iter().any(|run| {
        run.attributes
            .as_ref()
            .is_some_and(|a| a.contains_key("bold"))
    }));
    assert!(a_runs.iter().any(|run| {
        run.attributes
            .as_ref()
            .is_some_and(|a| a.contains_key("italic"))
    }));
    assert_eq!(anchor.get_offset(&a.transact()).unwrap().index, 5);

    assert!(undo.undo_blocking());
    transfer(&a, &b);
    assert_eq!(a_text.get_string(&a.transact()), "yA📝B");
    assert_eq!(b_text.get_string(&b.transact()), "yA📝B");
    assert_eq!(anchor.get_offset(&a.transact()).unwrap().index, 4);
}

fn transfer(source: &Doc, destination: &Doc) {
    let vector = destination.transact().state_vector();
    let update = source.transact().encode_state_as_update_v1(&vector);
    destination
        .transact_mut_with("remote")
        .apply_update(Update::decode_v1(&update).unwrap())
        .unwrap();
}
