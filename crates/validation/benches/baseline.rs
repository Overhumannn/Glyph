use std::{hint::black_box, time::Duration};

use criterion::{Criterion, criterion_group, criterion_main};
use glyph_document::{Document, Editor, Kind, Paragraph, Selection, Style};
use glyph_storage::{open, save};
use glyph_validation::shape;
use parley::{FontContext, LayoutContext};

const BLOCKS: usize = 1_000;
const TEXT: &str = "A local-first editor keeps the document on the device. Each paragraph has its own style runs and identity. The fixture includes Cyrillic текст, العربية, and emoji 📝 to exercise font fallback and bidirectional shaping.";

fn fixture() -> Document {
    let plain = Style::default();
    let bold = Style {
        bold: true,
        ..plain.clone()
    };
    let blocks = (0..BLOCKS)
        .map(|_| {
            Paragraph::new(
                Kind::Body,
                &[("Sample paragraph. ", bold.clone()), (TEXT, plain.clone())],
            )
            .unwrap()
        })
        .collect();
    Document::new(blocks).unwrap()
}

fn baseline(criterion: &mut Criterion) {
    let document = fixture();
    let mut group = criterion.benchmark_group("baseline");
    group
        .sample_size(30)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3));

    let mut editor = Editor::new(document.clone()).unwrap();
    editor.select(Selection::caret(document.blocks()[BLOCKS / 2].position(26)));
    group.bench_function("insert_and_undo_in_1000_paragraphs", |b| {
        b.iter(|| {
            black_box(editor.replace(black_box("x")));
            editor.undo();
        })
    });

    let mut fonts = FontContext::new();
    let mut scratch = LayoutContext::new();
    let block = &document.blocks()[0];
    black_box(shape(&mut fonts, &mut scratch, block, 606.));
    group.bench_function("parley_shape_one_styled_paragraph", |b| {
        b.iter(|| black_box(shape(&mut fonts, &mut scratch, black_box(block), 606.)))
    });

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("fixture.glyph");
    save(&path, &document, false).unwrap();
    group.bench_function("read_and_validate_1000_paragraphs_warm", |b| {
        b.iter(|| black_box(open(black_box(&path)).unwrap()))
    });
    group.finish();
}

criterion_group!(benches, baseline);
criterion_main!(benches);
