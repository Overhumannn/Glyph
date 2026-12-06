//! Basic layout operations on the original Word package. The editable body remains a Glyph document.
use std::{collections::BTreeMap, fmt::Write as _, io::Cursor};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use glyph_document::{BlockId, Document, Editor, Selection, TabbedEditor};
use roxmltree::{Document as Xml, Node};
use serde::{Deserialize, Serialize};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::{
    FormatError, word, word_export,
    word_preserve::{Patch, apply, editable_nodes, same},
    word_tabs,
};

const MAIN: &str = "word/document.xml";
const RELS: &str = "word/_rels/document.xml.rels";
const TYPES: &str = "[Content_Types].xml";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PR: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const MAX_CELL: usize = 256;

type Package<'a> = ZipArchive<Cursor<&'a [u8]>>;
type Element<'a> = Node<'a, 'a>;

#[derive(Default, Serialize)]
pub struct WordLayout {
    pub tables: Vec<Vec<Vec<WordCell>>>,
    pub header: Option<String>,
    pub footer: Option<String>,
}

#[derive(Serialize)]
pub struct WordCell {
    pub paragraph: Option<BlockId>,
    pub text: String,
    pub span: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum LayoutChange {
    Cell { paragraph: BlockId, text: String },
    Table { rows: u8, columns: u8 },
    Header { text: String },
    Footer { text: String },
}

fn conflict(reason: &'static str) -> FormatError {
    FormatError::WordConflict(reason)
}

fn package(doc: &Document) -> Result<Option<Vec<u8>>, FormatError> {
    doc.word_source()
        .map(|source| {
            STANDARD
                .decode(source.package.as_bytes())
                .map_err(|_| conflict("invalid Word source"))
        })
        .transpose()
}

fn named(node: Element<'_>, name: &str) -> bool {
    node.has_tag_name((W, name))
}

fn children<'a>(node: Element<'a>, name: &'a str) -> impl Iterator<Item = Element<'a>> {
    node.children().filter(move |node| named(*node, name))
}

fn body<'a>(xml: &'a Xml<'a>) -> Result<Element<'a>, FormatError> {
    children(xml.root_element(), "body")
        .next()
        .ok_or(conflict("unsupported Word document namespace"))
}

fn required(archive: &mut Package<'_>, name: &str) -> Result<String, FormatError> {
    word::xml_part(archive, name)?.ok_or(conflict("missing Word package part"))
}

fn parse(text: &str) -> Result<Xml<'_>, FormatError> {
    Xml::parse(text).map_err(|_| conflict("invalid Word package XML"))
}

/// Page text editing is available for a single section and a plain default header or footer.
struct Furniture<'a> {
    section: Option<Element<'a>>,
    part: Option<String>,
    xml: Option<String>,
}

fn furniture<'a>(
    archive: &mut Package<'_>,
    body: Element<'a>,
    name: &str,
) -> Result<Furniture<'a>, FormatError> {
    let mut sections = body.descendants().filter(|n| named(*n, "sectPr"));
    let section = sections.next();
    if sections.next().is_some() || section.is_some_and(|n| n.parent() != Some(body)) {
        return Err(conflict(
            "default page text editing requires a single section",
        ));
    }
    let reference = format!("{name}Reference");
    let Some(reference) = section.and_then(|node| {
        node.children()
            .find(|n| named(*n, &reference) && n.attribute((W, "type")) == Some("default"))
    }) else {
        return Ok(Furniture {
            section,
            part: None,
            xml: None,
        });
    };
    let id = reference
        .attribute((R, "id"))
        .ok_or(conflict("invalid page text relationship"))?;
    let rels = required(archive, RELS)?;
    let relationships = parse(&rels)?;
    let kind = format!("{R}/{name}");
    let target = relationships
        .root_element()
        .children()
        .find(|n| {
            n.has_tag_name((PR, "Relationship"))
                && n.attribute("Id") == Some(id)
                && n.attribute("Type") == Some(kind.as_str())
                && n.attribute("TargetMode") != Some("External")
        })
        .and_then(|n| n.attribute("Target"))
        .ok_or(conflict("unsupported page text relationship"))?;
    let part = if let Some(absolute) = target.strip_prefix('/') {
        absolute.to_owned()
    } else {
        format!("word/{target}")
    };
    if !part.starts_with("word/")
        || part
            .split('/')
            .any(|x| x.is_empty() || x == "." || x == "..")
        || part.contains(['\\', '%', ':'])
    {
        return Err(conflict("unsupported page text part name"));
    }
    let xml = required(archive, &part)?;
    Ok(Furniture {
        section,
        part: Some(part),
        xml: Some(xml),
    })
}

fn plain_paragraph(node: Element<'_>) -> bool {
    node.children().filter(Node::is_element).all(|n| {
        named(n, "pPr")
            || (named(n, "r")
                && n.children()
                    .filter(Node::is_element)
                    .all(|child| named(child, "rPr") || named(child, "t")))
    })
}

fn plain_page_text<'a>(xml: &'a Xml<'a>, name: &str) -> Result<Element<'a>, FormatError> {
    let root = xml.root_element();
    if !named(root, if name == "header" { "hdr" } else { "ftr" })
        || root.children().filter(Node::is_element).count() != 1
    {
        return Err(conflict(
            "the default page text contains multiple paragraphs or other objects",
        ));
    }
    children(root, "p")
        .next()
        .filter(|n| plain_paragraph(*n))
        .ok_or(conflict(
            "the default page text contains fields or other objects",
        ))
}

fn text(node: Element<'_>) -> String {
    node.descendants()
        .filter(|n| named(*n, "t"))
        .filter_map(|n| n.text())
        .collect()
}

pub fn inspect_word_layout(doc: &Document) -> Result<WordLayout, FormatError> {
    let Some(bytes) = package(doc)? else {
        return Ok(WordLayout {
            header: Some(String::new()),
            footer: Some(String::new()),
            ..Default::default()
        });
    };
    let source = doc.word_source().unwrap();
    let mut groups = Vec::new();
    word::projection(&bytes, &mut groups)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice()))?;
    let main = required(&mut archive, MAIN)?;
    let xml = parse(&main)?;
    let body = body(&xml)?;
    let mut position = 0;
    let paragraphs: BTreeMap<_, _> = editable_nodes(&xml)?
        .into_iter()
        .zip(groups)
        .filter_map(|(node, count)| {
            let anchor = source.paragraphs.get(position).copied();
            position += count;
            (count == 1).then_some((node.range().start, anchor?))
        })
        .collect();
    let current: std::collections::HashMap<_, _> =
        doc.blocks().iter().map(|p| (p.id(), p.text())).collect();
    let tables = body
        .descendants()
        .filter(|n| named(*n, "tbl"))
        .map(|table| {
            children(table, "tr")
                .map(|row| {
                    children(row, "tc")
                        .map(|cell| {
                            let paragraph = children(cell, "p").next().filter(|n| {
                                plain_paragraph(*n)
                                    && cell
                                        .children()
                                        .filter(Node::is_element)
                                        .all(|x| x == *n || named(x, "tcPr"))
                                    && !cell.descendants().any(|x| {
                                        named(x, "vMerge")
                                            && x.attribute((W, "val")) != Some("restart")
                                    })
                            });
                            let id = paragraph
                                .and_then(|p| paragraphs.get(&p.range().start).copied())
                                .filter(|id| {
                                    current
                                        .get(id)
                                        .is_some_and(|text| check_input(text).is_ok())
                                });
                            let span = children(cell, "tcPr")
                                .next()
                                .and_then(|pr| children(pr, "gridSpan").next())
                                .and_then(|n| n.attribute((W, "val"))?.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 24);
                            WordCell {
                                paragraph: id,
                                text: id.map_or_else(|| text(cell), |id| current[&id].to_owned()),
                                span,
                            }
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    let mut field = |name| {
        furniture(&mut archive, body, name)
            .ok()
            .and_then(|data| match data.xml {
                Some(raw) => plain_page_text(&parse(&raw).ok()?, name)
                    .ok()
                    .map(text)
                    .filter(|value| check_input(value).is_ok()),
                None => Some(String::new()),
            })
    };
    Ok(WordLayout {
        tables,
        header: field("header"),
        footer: field("footer"),
    })
}

fn check_input(text: &str) -> Result<(), FormatError> {
    if text.chars().count() > MAX_CELL
        || text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
    {
        return Err(conflict("use one line of plain text, up to 256 characters"));
    }
    Ok(())
}

pub fn change_word_layout(doc: &Document, change: LayoutChange) -> Result<Document, FormatError> {
    if let LayoutChange::Cell { paragraph, text } = change {
        check_input(&text)?;
        if !inspect_word_layout(doc)?
            .tables
            .iter()
            .flatten()
            .flatten()
            .any(|cell| cell.paragraph == Some(paragraph))
        {
            return Err(conflict("select an editable table cell"));
        }
        let mut book = TabbedEditor::new(Editor::new(doc.clone())?);
        let active = book.active_index();
        let tab = (0..book.tab_count())
            .find(|&index| {
                book.editor_at(index)
                    .document()
                    .block_index(paragraph)
                    .is_some()
            })
            .ok_or(conflict("table cell no longer exists"))?;
        book.activate(tab);
        let cell = book
            .document()
            .blocks()
            .iter()
            .find(|p| p.id() == paragraph)
            .unwrap();
        book.select(Selection {
            anchor: cell.position(0),
            head: cell.position(cell.text().len()),
        });
        book.replace(&text);
        book.activate(active);
        return Ok(book.snapshot());
    }
    let mut input = Cursor::new(Vec::new());
    if doc.word_source().is_some() {
        word_export::write_docx(&mut input, doc)?;
    } else {
        word_export::write_flat(&mut input, doc)?;
    }
    let input = input.into_inner();
    let (previous, _) = word::projection(&input, &mut Vec::new())?;
    if previous.blocks().len() != doc.blocks().len() || previous.plain_text() != doc.plain_text() {
        return Err(conflict(
            "converting this document to Word would alter the body",
        ));
    }
    let mut archive = ZipArchive::new(Cursor::new(input.as_slice()))?;
    for name in archive.file_names() {
        if name?.to_ascii_lowercase().starts_with("_xmlsignatures/") {
            return Err(conflict("editing a digitally signed Word package"));
        }
    }
    let main = required(&mut archive, MAIN)?;
    let parsed = parse(&main)?;
    let body = body(&parsed)?;
    let mut parts = BTreeMap::new();
    let added = match change {
        LayoutChange::Table { rows, columns } => {
            if !(1..=12).contains(&rows) || !(1..=8).contains(&columns) {
                return Err(conflict("table size must be 1–12 rows by 1–8 columns"));
            }
            let mut table = format!(
                r#"<w:tbl xmlns:w="{W}"><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblBorders>"#
            );
            for edge in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                write!(
                    table,
                    r#"<w:{edge} w:val="single" w:sz="4" w:color="auto"/>"#
                )
                .unwrap();
            }
            table.push_str("</w:tblBorders></w:tblPr><w:tblGrid>");
            let width = doc.page_setup().unwrap_or_default();
            let cell_width = (width.width - width.left - width.right) / u16::from(columns);
            for _ in 0..columns {
                write!(table, r#"<w:gridCol w:w="{cell_width}"/>"#).unwrap();
            }
            table.push_str("</w:tblGrid>");
            for _ in 0..rows {
                table.push_str("<w:tr>");
                for _ in 0..columns {
                    table.push_str("<w:tc><w:p/></w:tc>");
                }
                table.push_str("</w:tr>");
            }
            table.push_str("</w:tbl>");
            let at = children(body, "sectPr")
                .next()
                .map(|n| n.range().start)
                .unwrap_or_else(|| closing(&main, body));
            if at == 0 {
                return Err(conflict("missing Word body end"));
            }
            parts.insert(MAIN.into(), apply(&main, vec![(at..at, table)])?);
            usize::from(rows) * usize::from(columns)
        }
        LayoutChange::Header { text } => {
            page_change(&mut archive, &main, body, "header", &text, &mut parts)?;
            0
        }
        LayoutChange::Footer { text } => {
            page_change(&mut archive, &main, body, "footer", &text, &mut parts)?;
            0
        }
        LayoutChange::Cell { .. } => unreachable!(),
    };
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if let Some(content) = parts.remove(entry.name()?.as_ref()) {
            let name = entry.name()?.into_owned();
            let mut probe = entry;
            use std::io::Read as _;
            let mut magic = [0u8; 2];
            if probe.read_exact(&mut magic).is_ok() && matches!(magic, [0xff, 0xfe] | [0xfe, 0xff])
            {
                return Err(conflict("editing UTF-16 layout XML"));
            }
            add_part(&mut writer, &name, &content)?;
        } else {
            writer.raw_copy_file(entry)?;
        }
    }
    for (name, content) in parts {
        add_part(&mut writer, &name, &content)?;
    }
    let out = writer.finish()?.into_inner();
    let (mut result, _) = word::import_with_warnings(&out)?;
    if result.blocks().len() != doc.blocks().len() + added
        || !result
            .blocks()
            .iter()
            .zip(previous.blocks())
            .all(|(a, b)| same(a, b))
    {
        return Err(conflict("the layout change did not round-trip safely"));
    }
    result.reanchor_tabs_from(doc)?;
    Ok(result)
}

fn closing(xml: &str, node: Element<'_>) -> usize {
    let range = node.range();
    xml[range.clone()]
        .rfind("</")
        .map_or(0, |at| range.start + at)
}

fn page_change(
    archive: &mut Package<'_>,
    main: &str,
    body: Element<'_>,
    name: &str,
    value: &str,
    parts: &mut BTreeMap<String, String>,
) -> Result<(), FormatError> {
    check_input(value)?;
    let Furniture { section, part, xml } = furniture(archive, body, name)?;
    if let (Some(part), Some(xml)) = (part, xml) {
        let parsed = parse(&xml)?;
        let paragraph = plain_page_text(&parsed, name)?;
        let mut content = String::new();
        if let Some(first) = paragraph.descendants().find(|n| named(*n, "t")) {
            let mut ranges: Vec<Patch> = vec![(
                first.range(),
                format!(
                    r#"<w:t xmlns:w="{W}" xml:space="preserve">{}</w:t>"#,
                    word_export::escape(value)
                ),
            )];
            ranges.extend(
                paragraph
                    .descendants()
                    .filter(|n| named(*n, "t") && *n != first)
                    .map(|n| (n.range(), String::new())),
            );
            content = apply(&xml, ranges)?;
        } else if !value.is_empty() {
            content = insert_run(&xml, paragraph, value)?;
        }
        if !content.is_empty() {
            parts.insert(part, content);
        }
        return Ok(());
    }
    if value.is_empty() {
        return Ok(());
    }
    let part = format!("word/{name}Glyph.xml");
    if archive.by_name(&part).is_ok() {
        return Err(conflict("the reserved page text part already exists"));
    }
    let rels = word::xml_part(archive, RELS)?
        .unwrap_or_else(|| format!(r#"<Relationships xmlns="{PR}"/>"#));
    let relationships = parse(&rels)?;
    let id = (1..)
        .map(|i| format!("rIdGlyphPage{i}"))
        .find(|id| {
            !relationships
                .root_element()
                .children()
                .any(|n| n.attribute("Id") == Some(id))
        })
        .unwrap();
    parts.insert(RELS.into(),word_tabs::append(&rels,&format!(r#"<Relationship xmlns="{PR}" Id="{id}" Type="{R}/{name}" Target="{name}Glyph.xml"/>"#))?);
    let types = required(archive, TYPES)?;
    parts.insert(TYPES.into(),word_tabs::append(&types,&format!(r#"<Override xmlns="{CT}" PartName="/{part}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{name}+xml"/>"#))?);
    let reference =
        format!(r#"<w:{name}Reference xmlns:w="{W}" xmlns:r="{R}" w:type="default" r:id="{id}"/>"#);
    let edit = if let Some(section) = section {
        insert_inside(
            main,
            section,
            &reference,
            section.first_element_child().map(|n| n.range().start),
        )?
    } else {
        insert_inside(
            main,
            body,
            &format!(r#"<w:sectPr xmlns:w="{W}">{reference}</w:sectPr>"#),
            None,
        )?
    };
    parts.insert(MAIN.into(), edit);
    let root = if name == "header" { "hdr" } else { "ftr" };
    parts.insert(
        part,
        format!(
            r#"<w:{root} xmlns:w="{W}"><w:p>{}</w:p></w:{root}>"#,
            run(value)
        ),
    );
    Ok(())
}

fn run(value: &str) -> String {
    format!(
        r#"<w:r xmlns:w="{W}"><w:t xml:space="preserve">{}</w:t></w:r>"#,
        word_export::escape(value)
    )
}

fn insert_run(xml: &str, paragraph: Element<'_>, value: &str) -> Result<String, FormatError> {
    insert_inside(xml, paragraph, &run(value), None)
}

fn insert_inside(
    xml: &str,
    node: Element<'_>,
    tag: &str,
    before: Option<usize>,
) -> Result<String, FormatError> {
    if let Some(at) = before.or_else(|| {
        let n = closing(xml, node);
        (n != 0).then_some(n)
    }) {
        return apply(xml, vec![(at..at, tag.to_owned())]);
    }
    let range = node.range();
    let raw = xml[range.clone()]
        .strip_suffix("/>")
        .ok_or(conflict("invalid Word part"))?;
    let qualified = raw
        .trim_start_matches('<')
        .split_whitespace()
        .next()
        .ok_or(conflict("invalid Word element"))?;
    apply(xml, vec![(range, format!("{raw}>{tag}</{qualified}>"))])
}

fn add_part(
    writer: &mut ZipWriter<Cursor<Vec<u8>>>,
    name: &str,
    data: &str,
) -> Result<(), FormatError> {
    use std::io::Write as _;
    writer.start_file(
        name,
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
    )?;
    writer.write_all(data.as_bytes())?;
    Ok(())
}
