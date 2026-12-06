use glyph_formats::{import_docx, write_docx};
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[test]
fn generated_word_packages_round_trip_across_unicode_and_compression() {
    let mut state = 0x7a96_c521_u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let fragments = [
        "Latin",
        "МОСТ",
        "あお",
        "العلم",
        "δ",
        "📝",
        "e\u{301}",
        "&lt;",
        "&amp;",
    ];
    for case in 0..384 {
        let mut xml = String::from(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
        );
        let paragraphs = 1 + next() % 11;
        for _ in 0..paragraphs {
            xml.push_str("<w:p>");
            for _ in 0..1 + next() % 8 {
                let properties = if next() & 1 == 0 {
                    "<w:rPr><w:i/></w:rPr>"
                } else {
                    ""
                };
                let content = fragments[next() as usize % fragments.len()];
                xml.push_str(&format!("<w:r>{properties}<w:t>{content}</w:t></w:r>"));
            }
            xml.push_str("</w:p>");
        }
        xml.push_str("</w:body></w:document>");
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let method = if next() & 1 == 0 {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        zip.start_file(
            "word/document.xml",
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        let input = zip.finish().unwrap().into_inner();
        let (doc, _) = import_docx(&input).unwrap();
        assert_eq!(doc.blocks().len(), paragraphs as usize, "case {case}");
        let mut glyph = Cursor::new(Vec::new());
        glyph_storage::encode(&mut glyph, &doc).unwrap();
        let reopened = glyph_storage::decode(glyph.get_ref()).unwrap();
        assert_eq!(reopened.plain_text(), doc.plain_text(), "case {case}");
        let mut out = Cursor::new(Vec::new());
        write_docx(&mut out, &reopened).unwrap();
        assert_eq!(out.get_ref(), &input, "case {case}");
        let cut = (next() as usize) % (input.len() - 22);
        assert!(import_docx(&input[..cut]).is_err(), "unfinished ZIP {case}");
    }
}
