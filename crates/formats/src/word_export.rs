use std::{
    fmt::Write as _,
    io::{Seek, Write},
    path::Path,
};

use glyph_document::{Alignment, Document, ImageType, Kind, List, Paragraph, Picture, Style};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{FormatError, image_bytes, web_link, write_export};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

pub fn export_docx(path: &Path, document: &Document, replace: bool) -> Result<(), FormatError> {
    write_export(path, replace, |file| write_docx(file, document))
}

pub fn write_docx(writer: impl Write + Seek, document: &Document) -> Result<(), FormatError> {
    document.validate()?;
    if let Some(source) = document.word_source() {
        return super::word_preserve::write(writer, document, source);
    }
    write_flat(writer, document.for_export()?.as_ref())
}

pub(super) fn write_flat(
    writer: impl Write + Seek,
    document: &Document,
) -> Result<(), FormatError> {
    let mut archive = ZipWriter::new(writer);
    let mut parts = Parts::new();
    let mut body = format!(
        r#"{XML}<w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:wp="{WP}" xmlns:a="{A}" xmlns:pic="{PIC}"><w:body>"#
    );
    for block in document.blocks() {
        parts.paragraph(&mut body, block, &mut archive)?;
    }
    let page = document.page_setup().unwrap_or_default();
    write!(body,r#"<w:sectPr><w:pgSz w:w="{}" w:h="{}"/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#,page.width,page.height,page.top,page.right,page.bottom,page.left).unwrap();
    parts.relationships.push_str("</Relationships>");
    parts.comments.push_str("</w:comments>");
    parts.numbering.push_str("</w:numbering>");
    part(&mut archive, "word/document.xml", body.as_bytes())?;
    part(
        &mut archive,
        "word/_rels/document.xml.rels",
        parts.relationships.as_bytes(),
    )?;
    part(&mut archive, "word/styles.xml", style_part().as_bytes())?;
    part(
        &mut archive,
        "word/numbering.xml",
        parts.numbering.as_bytes(),
    )?;
    if parts.notes > 0 {
        part(&mut archive, "word/comments.xml", parts.comments.as_bytes())?;
    }
    part(&mut archive, "_rels/.rels", format!(r#"{XML}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/></Relationships>"#).as_bytes())?;
    part(
        &mut archive,
        "[Content_Types].xml",
        content_types(parts.notes > 0).as_bytes(),
    )?;
    archive.finish()?;
    Ok(())
}

struct Parts {
    rels: usize,
    relationships: String,
    comments: String,
    notes: usize,
    numbering: String,
    next_list: usize,
    current_list: Option<usize>,
}

impl Parts {
    fn new() -> Self {
        let mut this = Self {
            rels: 3,
            relationships: format!(
                r#"{XML}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{R}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{R}/numbering" Target="numbering.xml"/>"#
            ),
            comments: format!("{XML}<w:comments xmlns:w=\"{W}\">"),
            notes: 0,
            numbering: numbering_part(),
            next_list: 5,
            current_list: None,
        };
        for (id, definition) in [(1, 1), (3, 3), (4, 4)] {
            this.add_list(id, definition);
        }
        this
    }

    fn add_list(&mut self, number: usize, definition: usize) {
        write!(
            self.numbering,
            r#"<w:num w:numId="{number}"><w:abstractNumId w:val="{definition}"/></w:num>"#
        )
        .unwrap();
    }

    fn relationship(&mut self, kind: &str, target: &str, external: bool) -> usize {
        let id = self.rels;
        self.rels += 1;
        let mode = if external {
            r#" TargetMode="External""#
        } else {
            ""
        };
        write!(
            self.relationships,
            r#"<Relationship Id="rId{id}" Type="{R}/{kind}" Target="{}"{mode}/>"#,
            escape(target)
        )
        .unwrap();
        id
    }

    fn paragraph(
        &mut self,
        xml: &mut String,
        block: &Paragraph,
        archive: &mut ZipWriter<impl Write + Seek>,
    ) -> Result<(), FormatError> {
        let format = block.format();
        let size = if format.size == 0 {
            block.kind().default_size()
        } else {
            format.size
        };
        xml.push_str("<w:p><w:pPr>");
        if let Some(style) = style_id(block.kind()) {
            write!(xml, r#"<w:pStyle w:val="{style}"/>"#).unwrap();
        }
        if format.page_break {
            xml.push_str("<w:pageBreakBefore/>");
        }
        if format.list != List::Numbered {
            self.current_list = None;
        }
        let number = match format.list {
            List::None => 0,
            List::Bullet => 1,
            List::Checklist => 3,
            List::Checked => 4,
            List::Numbered => {
                if let Some(number) = self.current_list {
                    number
                } else {
                    let number = self.next_list;
                    self.next_list += 1;
                    self.add_list(number, 2);
                    self.current_list = Some(number);
                    number
                }
            }
        };
        if number > 0 {
            write!(
                xml,
                r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{number}"/></w:numPr>"#
            )
            .unwrap();
        }
        let (line, rule) = format
            .line_height
            .map_or((u32::from(format.spacing) * 240 / 100, "auto"), |line| {
                (u32::from(line), "exact")
            });
        let before = format.space_before.unwrap_or(0);
        let after = format.space_after.unwrap_or(120);
        let alignment = match format.alignment {
            Alignment::Left => "left",
            Alignment::Center => "center",
            Alignment::Right => "right",
            Alignment::Justify => "both",
        };
        let hanging = if number == 0 { 0 } else { 440 };
        let left = u32::from(format.indent) * 20 + hanging;
        write!(xml, r#"<w:spacing w:before="{before}" w:after="{after}" w:line="{line}" w:lineRule="{rule}"/><w:ind w:left="{left}" w:hanging="{hanging}"/><w:jc w:val="{alignment}"/><w:rPr><w:sz w:val="{size}"/></w:rPr></w:pPr>"#).unwrap();

        let first_note = self.notes;
        for comment in block.comments() {
            if self.notes == 0 {
                self.relationship("comments", "comments.xml", false);
            }
            let id = self.notes;
            self.notes += 1;
            write!(
                self.comments,
                r#"<w:comment w:id="{id}" w:author="Glyph"><w:p><w:r>"#
            )
            .unwrap();
            write_text(&mut self.comments, comment);
            self.comments.push_str("</w:r></w:p></w:comment>");
            write!(xml, r#"<w:commentRangeStart w:id="{id}"/>"#).unwrap();
        }

        for (text, style) in block.runs() {
            let link = style.link.as_deref().filter(|link| web_link(link));
            if let Some(target) = link {
                let id = self.relationship("hyperlink", target, true);
                write!(xml, r#"<w:hyperlink r:id="rId{id}">"#).unwrap();
            }
            xml.push_str("<w:r><w:rPr>");
            write_run_style(
                xml,
                &style,
                style.size.unwrap_or(size),
                block.kind() != Kind::Body,
            );
            xml.push_str("</w:rPr>");
            write_text(xml, text);
            xml.push_str("</w:r>");
            if link.is_some() {
                xml.push_str("</w:hyperlink>");
            }
        }
        if let Some(picture) = block.picture() {
            self.image(xml, picture, archive)?;
        }
        for id in (first_note..self.notes).rev() {
            write!(xml, r#"<w:commentRangeEnd w:id="{id}"/>"#).unwrap();
        }
        for id in first_note..self.notes {
            write!(xml, r#"<w:r><w:commentReference w:id="{id}"/></w:r>"#).unwrap();
        }
        xml.push_str("</w:p>");
        Ok(())
    }

    fn image(
        &mut self,
        xml: &mut String,
        picture: &Picture,
        archive: &mut ZipWriter<impl Write + Seek>,
    ) -> Result<(), FormatError> {
        let extension = match picture.format {
            ImageType::Png => "png",
            ImageType::Jpeg => "jpg",
        };
        let name = format!("media/image{}.{}", self.rels, extension);
        let id = self.relationship("image", &name, false);
        let bytes = image_bytes(picture)?;
        part(archive, &format!("word/{name}"), &bytes)?;
        let max_width = picture
            .display_width
            .map_or(560., |points| f64::from(points) * 4. / 3.);
        let scale = (max_width / f64::from(picture.width)).min(640. / f64::from(picture.height));
        let scale = if picture.display_width.is_none() {
            scale.min(1.)
        } else {
            scale
        };
        let width = (f64::from(picture.width) * scale * 9525.) as u32;
        let height = (f64::from(picture.height) * scale * 9525.) as u32;
        let alt = escape(&picture.alt);
        write!(xml, r#"<w:r><w:drawing><wp:inline><wp:extent cx="{width}" cy="{height}"/><wp:docPr id="{id}" name="Picture {id}" descr="{alt}"/><a:graphic><a:graphicData uri="{PIC}"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="Picture {id}" descr="{alt}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId{id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#).unwrap();
        Ok(())
    }
}

pub(super) fn write_run_style(xml: &mut String, style: &Style, size: u16, heading: bool) {
    let family = escape(style.family.as_deref().unwrap_or("Georgia"));
    write!(
        xml,
        r#"<w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:cs="{family}"/>"#
    )
    .unwrap();
    if style.bold || heading {
        xml.push_str("<w:b/>");
    }
    if style.italic {
        xml.push_str("<w:i/>");
    }
    if style.strike {
        xml.push_str("<w:strike/>");
    }
    if let Some(color) = style.color.or(style.link.as_ref().map(|_| 0x4333ba)) {
        write!(xml, r#"<w:color w:val="{color:06X}"/>"#).unwrap();
    }
    write!(xml, r#"<w:sz w:val="{size}"/><w:szCs w:val="{size}"/>"#).unwrap();
    if style.underline || style.link.is_some() {
        xml.push_str(r#"<w:u w:val="single"/>"#);
    }
    if let Some(color) = style.highlight {
        write!(
            xml,
            r#"<w:shd w:val="clear" w:color="auto" w:fill="{color:06X}"/>"#
        )
        .unwrap();
    }
}

pub(super) fn write_text(xml: &mut String, text: &str) {
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            xml.push_str("<w:br/>");
        }
        for (index, piece) in line.split('\t').enumerate() {
            if index > 0 {
                xml.push_str("<w:tab/>");
            }
            write!(xml, r#"<w:t xml:space="preserve">{}</w:t>"#, escape(piece)).unwrap();
        }
    }
}

pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' | '\n' | '\t' => out.push(character),
            c if !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}') => out.push(c),
            _ => {}
        }
    }
    out
}

fn style_id(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Body => None,
        Kind::Title => Some("Title"),
        Kind::Heading1 => Some("Heading1"),
        Kind::Heading2 => Some("Heading2"),
        Kind::Heading3 => Some("Heading3"),
    }
}

fn style_part() -> String {
    let mut styles = format!(
        r#"{XML}<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#
    );
    for (level, kind) in [Kind::Heading1, Kind::Heading2, Kind::Heading3, Kind::Title]
        .into_iter()
        .enumerate()
    {
        let name = style_id(kind).unwrap();
        let size = kind.default_size();
        let outline = if kind == Kind::Title { 9 } else { level };
        write!(styles, r#"<w:style w:type="paragraph" w:styleId="{name}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:outlineLvl w:val="{outline}"/></w:pPr><w:rPr><w:b/><w:sz w:val="{size}"/></w:rPr></w:style>"#).unwrap();
    }
    styles.push_str("</w:styles>");
    styles
}

fn numbering_part() -> String {
    let mut output = format!(r#"{XML}<w:numbering xmlns:w="{W}">"#);
    for (id, format, marker) in [
        (1, "bullet", "•"),
        (2, "decimal", "%1."),
        (3, "bullet", "☐"),
        (4, "bullet", "☑"),
    ] {
        write!(output, r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="singleLevel"/><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{marker}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="440" w:hanging="440"/></w:pPr></w:lvl></w:abstractNum>"#).unwrap();
    }
    output
}

fn content_types(comments: bool) -> String {
    let mut types = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#
    );
    if comments {
        types.push_str(r#"<Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>"#);
    }
    types.push_str("</Types>");
    types
}

fn part(
    archive: &mut ZipWriter<impl Write + Seek>,
    name: &str,
    bytes: &[u8],
) -> Result<(), FormatError> {
    archive.start_file(
        name,
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
    )?;
    archive.write_all(bytes)?;
    Ok(())
}
