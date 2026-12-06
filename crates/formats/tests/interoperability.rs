use std::{
    fs,
    io::{Cursor, Write},
    sync::Arc,
};

use glyph_document::{
    Alignment, Document, Editor, Kind, List, Paragraph, ParagraphFormat, Selection, Style,
};
use glyph_formats::{FormatError, Opened, export_docx, export_pdf, import_image, open};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[test]
fn positioned_pdf_words_preserve_paragraphs_paper_and_blank_pages() {
    let doc =
        glyph_formats::import_pdf_text(include_bytes!("fixtures/positioned-words.pdf")).unwrap();
    let text = doc.blocks().iter().map(|p| p.text()).collect::<Vec<_>>();
    assert_eq!(
        text,
        [
            "",
            "First heading",
            "Separate words form the same sentence when they wrap onto a second line.",
            "Another paragraph.",
            "Page three"
        ]
    );
    assert_eq!(doc.blocks()[1].kind(), Kind::Heading1);
    assert!(doc.blocks()[1].runs().all(|(_, style)| style.bold));
    assert!(doc.blocks()[1].format().page_break);
    assert!(doc.blocks()[4].format().page_break);
    assert_eq!(doc.blocks()[2].format().line_height, Some(340));
    assert_eq!(doc.blocks()[2].format().size, 26);
    let page = doc.page_setup().unwrap();
    assert_eq!(page.left, 1080);
    assert_eq!(page.height, 16838);
    let dir = tempdir().unwrap();
    let word = dir.path().join("layout.docx");
    export_docx(&word, &doc, false).unwrap();
    let (word_copy, _) = glyph_formats::import_docx(&fs::read(word).unwrap()).unwrap();
    assert_eq!(word_copy.page_setup(), doc.page_setup());
    assert_eq!(word_copy.blocks()[2].format(), doc.blocks()[2].format());
    assert_eq!(word_copy.plain_text(), doc.plain_text());
    let pdf = glyph_formats::layout_pdf(&doc).unwrap();
    assert_eq!(pdf.page_count(), 3);
}

#[test]
fn opens_deflated_word_documents_with_styles_and_tables() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("Книга.DOCX");
    let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
    zip.start_file(
        "word/document.xml",
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
    )
    .unwrap();
    zip.write_all(r#"
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading2"/><w:jc w:val="center"/></w:pPr>
              <w:r><w:t>Проверка</w:t></w:r>
              <w:r><w:rPr><w:b/><w:i/><w:color w:val="6849C5"/></w:rPr><w:t xml:space="preserve"> Word</w:t></w:r>
            </w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>ячейка</w:t><w:footnoteReference w:id="1"/></w:r></w:p></w:tc></w:tr></w:tbl>
            <w:sectPr><w:headerReference w:type="default"/></w:sectPr>
          </w:body>
        </w:document>
    "#.as_bytes()).unwrap();
    zip.finish().unwrap();
    let Opened::Imported(document, notice) = open(&path).unwrap() else {
        panic!("expected Word document")
    };
    assert!(notice.contains("Tables retained"));
    assert!(notice.contains("Headers and footers retained"));
    assert!(notice.contains("Footnotes and endnotes retained"));
    assert!(!notice.contains("Revision history"));
    assert_eq!(document.plain_text(), "Проверка Word\nячейка");
    let block = &document.blocks()[0];
    assert_eq!(block.kind(), Kind::Heading2);
    assert_eq!(block.format().alignment, Alignment::Center);
    let style = block.runs().nth(1).unwrap().1;
    assert!(style.bold && style.italic);
    assert_eq!(style.color, Some(0x6849c5));
}

#[test]
fn restarted_word_sections_after_an_empty_cover_are_sibling_tabs() {
    let section = r#"<w:sectPr><w:pgNumType w:start="1"/></w:sectPr>"#;
    let body = format!(
        r#"<w:p><w:pPr>{section}</w:pPr></w:p>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>One</w:t></w:r></w:p>
        <w:p><w:pPr>{section}</w:pPr><w:r><w:t>Content</w:t></w:r></w:p>
        <w:p><w:pPr><w:pStyle w:val="Heading3"/></w:pPr><w:r><w:t>Two</w:t></w:r></w:p>{section}"#
    );
    let read = |body: &str| {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("word/document.xml", SimpleFileOptions::default())
            .unwrap();
        write!(zip, r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#).unwrap();
        glyph_formats::import_docx(&zip.finish().unwrap().into_inner())
            .unwrap()
            .0
    };
    let book = read(&body);
    assert_eq!(
        book.tabs()
            .iter()
            .map(|t| (t.name.as_str(), t.depth, book.block_index(t.start).unwrap()))
            .collect::<Vec<_>>(),
        [("Вкладка 1", 0, 0), ("One", 1, 1), ("Two", 1, 3)]
    );
    assert!(
        read(&body.replace(r#"w:start="1""#, r#"w:start="2""#))
            .tabs()
            .is_empty()
    );
    assert!(
        read(&body.replace("<w:sectPr>", "<w:sectPr><w:type w:val=\"continuous\"/>"))
            .tabs()
            .is_empty()
    );
}

#[test]
fn opens_word_97_compound_file_with_ansi_and_unicode_pieces() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("legacy.doc");
    let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    let mut word = vec![0_u8; 1024];
    word[0..2].copy_from_slice(&0xa5ec_u16.to_le_bytes());
    word[2..4].copy_from_slice(&0x00c1_u16.to_le_bytes());
    word[10..12].copy_from_slice(&0x0200_u16.to_le_bytes());
    word[32..34].copy_from_slice(&14_u16.to_le_bytes());
    word[62..64].copy_from_slice(&22_u16.to_le_bytes());
    word[76..80].copy_from_slice(&14_u32.to_le_bytes());
    word[152..154].copy_from_slice(&34_u16.to_le_bytes());
    word[422..426].copy_from_slice(&33_u32.to_le_bytes());
    word[900..907].copy_from_slice(b"Legacy ");
    for (index, unit) in "привет\r".encode_utf16().enumerate() {
        word[924 + 2 * index..926 + 2 * index].copy_from_slice(&unit.to_le_bytes());
    }
    file.create_stream("/WordDocument")
        .unwrap()
        .write_all(&word)
        .unwrap();
    let mut table = vec![2];
    for value in [28_u32, 0, 7, 14] {
        table.extend(value.to_le_bytes());
    }
    for offset in [0x4000_0000_u32 | 1800, 924] {
        table.extend([0, 0]);
        table.extend(offset.to_le_bytes());
        table.extend([0, 0]);
    }
    file.create_stream("/1Table")
        .unwrap()
        .write_all(&table)
        .unwrap();
    file.flush().unwrap();
    fs::write(&path, file.into_inner().into_inner()).unwrap();
    let Opened::Imported(document, _) = open(&path).unwrap() else {
        panic!("expected Word document")
    };
    assert_eq!(document.plain_text(), "Legacy привет");
}

#[test]
fn exports_word_with_editable_text_links_images_and_comments() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sample.docx");
    let image = dir.path().join("image.png");
    image::RgbImage::from_pixel(16, 20, image::Rgb([80, 46, 210]))
        .save(&image)
        .unwrap();
    let mut picture = import_image(&image).unwrap();
    picture.display_width = Some(36);
    let paragraph = Paragraph::new(
        Kind::Title,
        &[(
            "Мой документ",
            Style {
                color: Some(0x6231c4),
                link: Some(Arc::from("https://example.com")),
                ..Style::default()
            },
        )],
    )
    .unwrap()
    .with_format(ParagraphFormat {
        alignment: Alignment::Center,
        list: List::Checklist,
        indent: 36,
        ..ParagraphFormat::default()
    })
    .with_picture(picture)
    .with_comments(vec!["Первая заметка".into()]);
    let document = Document::new(vec![paragraph]).unwrap();
    export_docx(&path, &document, false).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(export_docx(&path, &document, false).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let Opened::Imported(copy, _) = open(&path).unwrap() else {
        panic!("expected Word document")
    };
    assert_eq!(copy.plain_text(), document.plain_text());
    let block = &copy.blocks()[0];
    assert_eq!(block.kind(), Kind::Title);
    assert_eq!(block.format().list, List::Checklist);
    assert_eq!(block.format().indent, 36);
    assert_eq!(block.format().alignment, Alignment::Center);
    assert_eq!(block.picture().unwrap().display_width, Some(36));
    assert_eq!(&block.comments()[0], "Первая заметка");
    assert_eq!(block.link_at(0), Some("https://example.com"));
}

#[test]
fn editing_a_word_keeps_mixed_sizes_through_undo_and_both_file_formats() {
    let dir = tempdir().unwrap();
    let source = Document::from_text("Мелко крупно");
    let mut editor = Editor::new(source.clone()).unwrap();
    editor.select(Selection {
        anchor: source.blocks()[0].position("Мелко ".len()),
        head: source.end(),
    });
    editor.format_text(|style| style.size = Some(52));
    let edited = editor.document().clone();
    editor.undo();
    assert_eq!(editor.document(), &source);
    editor.redo();
    assert_eq!(editor.document(), &edited);

    let native = dir.path().join("sizes.glyph");
    glyph_storage::save(&native, editor.document(), false).unwrap();
    let Opened::Glyph(saved) = open(&native).unwrap() else {
        panic!("expected Glyph document")
    };
    assert_eq!(saved, edited);
    let word = dir.path().join("sizes.docx");
    export_docx(&word, &saved, false).unwrap();
    let Opened::Imported(copy, _) = open(&word).unwrap() else {
        panic!("expected Word document")
    };
    let block = &copy.blocks()[0];
    let sizes: Vec<_> = block
        .runs()
        .map(|(text, style)| (text, style.size.unwrap_or(block.format().size)))
        .collect();
    assert_eq!(
        sizes,
        vec![("Мелко ", Kind::Body.default_size()), ("крупно", 52)]
    );
}

#[test]
fn opens_renders_and_extracts_text_from_a_multipage_pdf() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("new.PDF");
    let blocks = vec![
        Paragraph::new(Kind::Heading1, &[("First page", Style::default())])
            .unwrap()
            .with_format(ParagraphFormat {
                alignment: Alignment::Center,
                ..ParagraphFormat::default()
            }),
        Paragraph::new(Kind::Body, &[("Вторая страница", Style::default())])
            .unwrap()
            .with_format(ParagraphFormat {
                page_break: true,
                ..ParagraphFormat::default()
            }),
    ];
    export_pdf(&path, &Document::new(blocks).unwrap(), false).unwrap();
    let Opened::Pdf(pdf, first) = open(&path).unwrap() else {
        panic!("expected PDF")
    };
    assert_eq!(pdf.page_count(), 2);
    assert_eq!(
        first.pixels.len(),
        (first.width * first.height * 4) as usize
    );
    let dark_x = first
        .pixels
        .chunks_exact(4)
        .enumerate()
        .find(|(_, pixel)| pixel[0] < 150)
        .unwrap()
        .0
        % first.width as usize;
    assert!(
        dark_x > (first.width / 3) as usize,
        "centered text started at {dark_x}"
    );
    assert_ne!(pdf.render(1).unwrap().pixels, first.pixels);
    assert!(pdf.render(2).is_err());
    let imported = pdf.import_text().unwrap().plain_text();
    assert!(imported.contains("First page"), "{imported:?}");
    assert!(imported.contains("Вторая страница"), "{imported:?}");
}

#[test]
fn renders_image_only_pdf_and_reports_missing_text_layer() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("scan.pdf");
    let image = dir.path().join("scan.png");
    image::RgbImage::from_pixel(64, 80, image::Rgb([160, 80, 210]))
        .save(&image)
        .unwrap();
    let block = Paragraph::new(Kind::Body, &[])
        .unwrap()
        .with_picture(import_image(&image).unwrap());
    export_pdf(&path, &Document::new(vec![block]).unwrap(), false).unwrap();
    let Opened::Pdf(pdf, page) = open(&path).unwrap() else {
        panic!("expected PDF")
    };
    assert!(
        page.pixels
            .chunks_exact(4)
            .any(|p| p[0] >= 200 && p[1] <= 95 && p[2] >= 150)
    );
    assert!(matches!(pdf.import_text(), Err(FormatError::NoPdfText)));
}
