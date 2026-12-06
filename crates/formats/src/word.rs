use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    sync::Arc,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use glyph_document::{
    Alignment, Document, Kind, List, PageSetup, Paragraph, ParagraphFormat, Style,
};
use roxmltree::{Document as Xml, Node};
use zip::ZipArchive;

use crate::{FormatError, IMAGE_LIMIT, TEXT_LIMIT, picture, read_limited};

const INVALID: FormatError = FormatError::Invalid("DOCX");

type Element<'a> = Node<'a, 'a>;

/// Source structures that an editable Glyph copy flattens or leaves out.
#[derive(Default, serde::Serialize)]
pub struct WordWarnings {
    pub tables: bool,
    pub headers_footers: bool,
    pub notes: bool,
    pub revisions: bool,
}

impl WordWarnings {
    pub fn description(&self) -> String {
        let parts = [
            (self.tables, "Tables retained in Word source"),
            (self.headers_footers, "Headers and footers retained"),
            (self.notes, "Footnotes and endnotes retained"),
            (self.revisions, "Revision history retained"),
        ];
        parts
            .into_iter()
            .filter_map(|(present, text)| present.then_some(text))
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

pub fn import(data: &[u8]) -> Result<(Document, bool), FormatError> {
    let (doc, warnings) = import_with_warnings(data)?;
    Ok((doc, warnings.tables))
}

pub fn import_with_warnings(data: &[u8]) -> Result<(Document, WordWarnings), FormatError> {
    let (mut document, warnings) = projection(data, &mut Vec::new())?;
    let paragraphs = document.blocks().iter().map(|p| p.id()).collect();
    document.set_word_source(Some(Arc::new(glyph_document::WordSource {
        package: STANDARD.encode(data).into(),
        paragraphs,
    })));
    Ok((document, warnings))
}

pub(super) fn projection(
    data: &[u8],
    groups: &mut Vec<usize>,
) -> Result<(Document, WordWarnings), FormatError> {
    if data.len() as u64 > crate::FILE_LIMIT {
        return Err(FormatError::Invalid("Word package too large"));
    }
    if data.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Err(FormatError::Encrypted);
    }
    let mut archive = ZipArchive::new(Cursor::new(data))?;
    let main = xml_part(&mut archive, "word/document.xml")?.ok_or(INVALID)?;
    let styles = xml_part(&mut archive, "word/styles.xml")?;
    let numbering = xml_part(&mut archive, "word/numbering.xml")?;
    let relationships = xml_part(&mut archive, "word/_rels/document.xml.rels")?;
    let comments = xml_part(&mut archive, "word/comments.xml")?;
    let xml = Xml::parse(&main).map_err(|_| INVALID)?;
    let styles = styles.as_deref().and_then(|text| Xml::parse(text).ok());
    let numbering = numbering.as_deref().and_then(|text| Xml::parse(text).ok());
    let relationships = relationships
        .as_deref()
        .and_then(|text| Xml::parse(text).ok());
    let comments = comments.as_deref().and_then(|text| Xml::parse(text).ok());

    let body = child(xml.root_element(), "body").ok_or(INVALID)?;
    let style_map: HashMap<_, _> = elements(styles.as_ref(), "style")
        .filter_map(|node| Some((attr(node, "styleId")?, node)))
        .collect();
    let abstract_lists: HashMap<_, _> = elements(numbering.as_ref(), "abstractNum")
        .filter_map(|node| Some((attr(node, "abstractNumId")?, node)))
        .collect();
    let lists: HashMap<_, _> = elements(numbering.as_ref(), "num")
        .filter_map(|node| {
            Some((
                attr(node, "numId")?,
                *abstract_lists.get(value(node, "abstractNumId")?)?,
            ))
        })
        .collect();
    let links: HashMap<_, _> = elements(relationships.as_ref(), "Relationship")
        .filter_map(|node| {
            Some((
                attr(node, "Id")?,
                (
                    attr(node, "Target")?,
                    attr(node, "TargetMode") == Some("External"),
                ),
            ))
        })
        .collect();
    let notes: HashMap<_, String> = elements(comments.as_ref(), "comment")
        .filter_map(|node| {
            let content = node
                .descendants()
                .filter(|node| is(*node, "t"))
                .filter_map(|node| node.text())
                .collect::<Vec<_>>()
                .join(" ");
            let size = content.floor_char_boundary(8192);
            Some((attr(node, "id")?, content[..size].into()))
        })
        .collect();
    let defaults = styles
        .as_ref()
        .and_then(|styles| child(styles.root_element(), "docDefaults"));
    let default_run = defaults
        .and_then(|node| child(node, "rPrDefault"))
        .and_then(|node| child(node, "rPr"));
    let default_paragraph = defaults
        .and_then(|n| child(n, "pPrDefault"))
        .and_then(|n| child(n, "pPr"));

    let mut blocks = Vec::new();
    let mut pending_page = false;
    let mut sections = vec![0];
    // An empty cover followed by separately numbered sections is used by all-tabs exports.
    let restarts_page_numbers = |section| {
        child(section, "pgNumType").and_then(|n| attr(n, "start")) == Some("1")
            && matches!(value(section, "type"), None | Some("nextPage"))
    };
    let mut tab_sections = child(body, "sectPr").is_some_and(restarts_page_numbers);
    let mut warnings = WordWarnings::default();
    let mut image_budget = 14 * 1024 * 1024;
    for node in body.descendants().filter(|node| node.is_element()) {
        match node.tag_name().name() {
            "tbl" => warnings.tables = true,
            "headerReference" | "footerReference" => warnings.headers_footers = true,
            "footnoteReference" | "endnoteReference" => warnings.notes = true,
            "ins" | "del" | "moveFrom" | "moveTo" | "pPrChange" | "rPrChange" => {
                warnings.revisions = true
            }
            _ => {}
        }
        if !is(node, "p") {
            continue;
        }
        if node
            .ancestors()
            .skip(1)
            .any(|parent| is(parent, "p") || is(parent, "del"))
        {
            continue;
        }
        let first_block = blocks.len();
        let properties = child(node, "pPr");
        let style_id = properties
            .and_then(|pr| value(pr, "pStyle"))
            .unwrap_or("Normal");
        let mut chain = Vec::new();
        let mut inherited = style_map.get(style_id).copied();
        while let Some(style) = inherited {
            if chain.len() == 20 || chain.contains(&style) {
                break;
            }
            chain.push(style);
            inherited = value(style, "basedOn").and_then(|id| style_map.get(id).copied());
        }
        let kind = paragraph_kind(style_id, &chain, properties);
        let mut format = ParagraphFormat::default();
        read_paragraph_format(&mut format, default_paragraph, &lists);
        let mut base = Style::default();
        run_style(&mut base, default_run);
        let mut normal_size = default_run
            .and_then(|pr| value(pr, "sz"))
            .and_then(half_points);
        for style in chain.into_iter().rev() {
            read_paragraph_format(&mut format, child(style, "pPr"), &lists);
            let run = child(style, "rPr");
            run_style(&mut base, run);
            normal_size = run
                .and_then(|pr| value(pr, "sz"))
                .and_then(half_points)
                .or(normal_size);
        }
        read_paragraph_format(&mut format, properties, &lists);
        format.size = properties
            .and_then(|p| child(p, "rPr"))
            .and_then(|p| value(p, "sz"))
            .and_then(half_points)
            .or(normal_size)
            .unwrap_or_default();
        let mut pieces = Vec::new();
        let mut run_sizes = HashSet::new();
        let mut pictures = Vec::new();
        for run in node.descendants().filter(|run| is(*run, "r")) {
            if run
                .ancestors()
                .skip(1)
                .take_while(|parent| *parent != node)
                .any(|parent| {
                    is(parent, "p")
                        || is(parent, "del")
                        || is(parent, "moveFrom")
                        || is(parent, "pPr")
                })
            {
                continue;
            }
            let mut style = base.clone();
            let direct = child(run, "rPr");
            let named_style = direct
                .and_then(|pr| value(pr, "rStyle"))
                .and_then(|id| style_map.get(id).copied())
                .and_then(|style| child(style, "rPr"));
            run_style(&mut style, named_style);
            run_style(&mut style, direct);
            if let Some(target) = run
                .ancestors()
                .find(|node| is(*node, "hyperlink"))
                .and_then(|node| attr(node, "id"))
                .and_then(|id| links.get(id))
                .filter(|(target, external)| *external && web_link(target))
            {
                style.link = Some(Arc::from(target.0));
            }
            let run_size = direct
                .and_then(|pr| value(pr, "sz"))
                .or_else(|| named_style.and_then(|pr| value(pr, "sz")))
                .and_then(half_points);
            style.size = run_size.filter(|size| *size != format.size);
            for item in run.children().filter(Node::is_element) {
                match item.tag_name().name() {
                    "t" => {
                        if let Some(text) = item.text() {
                            pieces.push((text, style.clone()));
                            run_sizes.insert(run_size.unwrap_or(format.size));
                        }
                    }
                    "tab" => pieces.push(("\t", style.clone())),
                    "br" if attr(item, "type") == Some("page") => {
                        pieces.push(("\u{c}", style.clone()))
                    }
                    "br" | "cr" => pieces.push(("\n", style.clone())),
                    "noBreakHyphen" => pieces.push(("\u{2011}", style.clone())),
                    "softHyphen" => pieces.push(("\u{ad}", style.clone())),
                    "drawing" | "pict" => {
                        let alt = item
                            .descendants()
                            .find(|node| is(*node, "docPr"))
                            .and_then(|node| attr(node, "descr"))
                            .unwrap_or("Embedded Word image");
                        let emu = item
                            .descendants()
                            .find(|node| is(*node, "extent"))
                            .and_then(|node| attr(node, "cx"))
                            .and_then(|value| value.parse::<u32>().ok());
                        for drawing in item
                            .descendants()
                            .filter(|node| is(*node, "blip") || is(*node, "imagedata"))
                        {
                            let Some((target, false)) = attr(drawing, "embed")
                                .or_else(|| attr(drawing, "id"))
                                .and_then(|id| links.get(id))
                            else {
                                continue;
                            };
                            let name = if let Some(path) = target.strip_prefix('/') {
                                path.to_owned()
                            } else {
                                format!("word/{target}")
                            };
                            if name.contains('\\')
                                || name.split('/').any(|part| part == "..")
                                || image_budget == 0
                            {
                                continue;
                            }
                            if let Ok(entry) = archive.by_name(&name)
                                && let Ok(data) = read_limited(entry, IMAGE_LIMIT.min(image_budget))
                                && let Ok(mut image) = picture(&data, alt)
                            {
                                image_budget -= data.len() as u64;
                                image.display_width =
                                    emu.map(|value| (value / 12700).clamp(12, 540) as u16);
                                pictures.push(image);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if run_sizes.len() == 1 {
            format.size = *run_sizes.iter().next().unwrap();
            for (_, style) in &mut pieces {
                style.size = None;
            }
        }
        let mut comment_ids = HashSet::new();
        let comments = node
            .descendants()
            .filter(|node| is(*node, "commentReference") || is(*node, "commentRangeStart"))
            .filter_map(|node| attr(node, "id"))
            .filter(|id| comment_ids.insert(*id))
            .filter_map(|id| notes.get(id).cloned())
            .take(200)
            .collect();
        let mut lines = vec![(
            Vec::new(),
            std::mem::take(&mut pending_page) || format.page_break,
        )];
        for (text, style) in pieces {
            if text == "\u{c}" {
                lines.push((Vec::new(), true));
                continue;
            }
            for (index, piece) in text.split(['\r', '\n']).enumerate() {
                if index > 0 {
                    lines.push((Vec::new(), false));
                }
                lines.last_mut().unwrap().0.push((piece, style.clone()));
            }
        }
        if lines.len() > 1
            && lines
                .last()
                .is_some_and(|(pieces, page)| *page && pieces.is_empty())
        {
            lines.pop();
            pending_page = true;
        }
        let last_line = lines.len() - 1;
        let mut images = pictures.into_iter();
        for (index, (pieces, page_break)) in lines.into_iter().enumerate() {
            let mut block = Paragraph::new(kind, &pieces)?.with_format(ParagraphFormat {
                page_break,
                space_before: if index == 0 {
                    format.space_before
                } else {
                    Some(0)
                },
                space_after: if index == last_line {
                    format.space_after
                } else {
                    Some(0)
                },
                ..format
            });
            if index == 0
                && let Some(image) = images.next()
            {
                block = block.with_picture(image);
            }
            blocks.push(block);
        }
        if let Some(block) = blocks.pop() {
            blocks.push(block.with_comments(comments));
        }
        for image in images {
            blocks.push(Paragraph::new(Kind::Body, &[])?.with_picture(image));
        }
        groups.push(blocks.len() - first_block);
        if let Some(section) = properties.and_then(|p| child(p, "sectPr")) {
            tab_sections &= node.parent() == Some(body) && restarts_page_numbers(section);
            sections.push(blocks.len());
            if !matches!(value(section, "type"), Some("continuous" | "nextColumn")) {
                pending_page = true;
            }
        }
    }

    if blocks.is_empty() {
        blocks.push(Paragraph::new(Kind::Body, &[])?);
    }
    let mut doc = Document::new(blocks)?;
    if let Some(section) = body.descendants().find(|n| is(*n, "sectPr")) {
        let read = |node: Option<Element<'_>>, name: &str, default: u16| {
            node.and_then(|n| attr(n, name))
                .and_then(|s| s.parse().ok())
                .unwrap_or(default)
        };
        let page = child(section, "pgSz");
        let margin = child(section, "pgMar");
        let default = PageSetup::default();
        doc = doc.with_page_setup(PageSetup {
            width: read(page, "w", default.width),
            height: read(page, "h", default.height),
            left: read(margin, "left", default.left),
            right: read(margin, "right", default.right),
            top: read(margin, "top", default.top),
            bottom: read(margin, "bottom", default.bottom),
        });
    }
    sections.retain(|&start| start < doc.blocks().len());
    if tab_sections
        && sections.len() > 1
        && doc.blocks()[..sections[1]]
            .iter()
            .all(|p| p.text().trim().is_empty() && p.picture().is_none())
    {
        let tabs = sections
            .iter()
            .enumerate()
            .map(|(index, &start)| {
                let end = sections
                    .get(index + 1)
                    .copied()
                    .unwrap_or(doc.blocks().len());
                let title = doc.blocks()[start..end]
                    .iter()
                    .map(|p| p.text().trim())
                    .find(|s| !s.is_empty());
                let name = if index == 0 {
                    "Вкладка 1".into()
                } else {
                    title
                        .filter(|s| s.chars().count() <= 120 && !s.chars().any(char::is_control))
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("Раздел {index}"))
                };
                glyph_document::TabSection {
                    start,
                    name,
                    depth: u8::from(index != 0),
                }
            })
            .collect::<Vec<_>>();
        doc.set_sections(&tabs)?;
    }
    super::word_tabs::read(&mut archive, &mut doc)?;
    Ok((doc, warnings))
}

pub(super) fn xml_part(
    archive: &mut ZipArchive<impl std::io::Read + std::io::Seek>,
    name: &str,
) -> Result<Option<String>, FormatError> {
    match archive.by_name(name) {
        Ok(entry) => {
            let data = read_limited(entry, TEXT_LIMIT)?;
            if data.starts_with(&[0xff, 0xfe]) || data.starts_with(&[0xfe, 0xff]) {
                let encoding = if data[0] == 0xff {
                    encoding_rs::UTF_16LE
                } else {
                    encoding_rs::UTF_16BE
                };
                let (text, _, invalid) = encoding.decode(&data);
                return if invalid {
                    Err(INVALID)
                } else {
                    Ok(Some(text.into_owned()))
                };
            }
            String::from_utf8(data)
                .map(|text| Some(text.trim_start_matches('\u{feff}').to_owned()))
                .map_err(|_| INVALID)
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn elements<'a>(
    document: Option<&'a Xml<'a>>,
    name: &'static str,
) -> impl Iterator<Item = Element<'a>> {
    document
        .into_iter()
        .flat_map(|xml| xml.root_element().children())
        .filter(move |node| is(*node, name))
}

fn is(node: Element<'_>, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

fn child<'a>(node: Element<'a>, name: &str) -> Option<Element<'a>> {
    node.children().find(|child| is(*child, name))
}

fn attr<'a>(node: Element<'a>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|attribute| attribute.name() == name)
        .map(|attribute| attribute.value())
}

fn value<'a>(node: Element<'a>, name: &str) -> Option<&'a str> {
    attr(child(node, name)?, "val")
}

fn on(node: Element<'_>) -> bool {
    !matches!(attr(node, "val"), Some("0" | "false" | "off" | "none"))
}

fn half_points(value: &str) -> Option<u16> {
    value.parse::<u16>().ok().map(|value| value.clamp(12, 192))
}

pub fn web_link(target: &str) -> bool {
    target.len() <= 4096
        && !target.chars().any(char::is_whitespace)
        && (target
            .strip_prefix("https://")
            .is_some_and(|host| !host.is_empty())
            || target
                .strip_prefix("http://")
                .is_some_and(|host| !host.is_empty())
            || target
                .strip_prefix("mailto:")
                .is_some_and(|address| address.contains('@')))
}

fn paragraph_kind(style_id: &str, chain: &[Element<'_>], properties: Option<Element<'_>>) -> Kind {
    let names =
        std::iter::once(style_id).chain(chain.iter().filter_map(|style| value(*style, "name")));
    for name in names {
        match name.to_ascii_lowercase().replace(' ', "").as_str() {
            "title" => return Kind::Title,
            "heading1" => return Kind::Heading1,
            "heading2" => return Kind::Heading2,
            "heading3" | "heading4" | "heading5" | "heading6" => return Kind::Heading3,
            _ => {}
        }
    }
    match properties.and_then(|p| value(p, "outlineLvl")) {
        Some("0") => Kind::Heading1,
        Some("1") => Kind::Heading2,
        Some("2" | "3" | "4" | "5") => Kind::Heading3,
        _ => Kind::Body,
    }
}

fn read_paragraph_format<'a>(
    format: &mut ParagraphFormat,
    node: Option<Element<'a>>,
    lists: &HashMap<&str, Element<'a>>,
) {
    let Some(node) = node else { return };
    if let Some(value) = value(node, "jc") {
        format.alignment = match value {
            "center" => Alignment::Center,
            "right" | "end" => Alignment::Right,
            "both" | "distribute" => Alignment::Justify,
            _ => Alignment::Left,
        };
    }
    if let Some(spacing) = child(node, "spacing") {
        let twips = |name| {
            attr(spacing, name)
                .and_then(|v| v.parse::<u32>().ok())
                .map(|v| v.min(14400) as u16)
        };
        format.space_before = twips("before").or(format.space_before);
        format.space_after = twips("after").or(format.space_after);
        if let Some(line) = twips("line") {
            match attr(spacing, "lineRule") {
                Some("exact") => format.line_height = Some(line.max(20)),
                Some("auto") | None => {
                    format.line_height = None;
                    format.spacing = (u32::from(line) * 100 / 240).clamp(60, 400) as u16;
                }
                _ => {}
            }
        }
    }
    if let Some(page_break) = child(node, "pageBreakBefore") {
        format.page_break = on(page_break);
    }
    let mut minimum_indent = 0;
    if let Some(numbering) = child(node, "numPr") {
        let id = value(numbering, "numId").unwrap_or("0");
        let level = value(numbering, "ilvl").unwrap_or("0");
        let definition = lists.get(id).and_then(|list| {
            list.children()
                .find(|node| is(*node, "lvl") && attr(*node, "ilvl") == Some(level))
        });
        format.list = match (id, definition.and_then(|level| value(level, "numFmt"))) {
            ("0", _) | (_, Some("none")) => List::None,
            (_, Some("bullet")) => match definition.and_then(|level| value(level, "lvlText")) {
                Some("☐") => List::Checklist,
                Some("☑") => List::Checked,
                _ => List::Bullet,
            },
            _ => List::Numbered,
        };
        minimum_indent = level.parse::<u16>().unwrap_or(0).min(9) * 16;
    }
    if let Some(ind) = child(node, "ind")
        && let Some(left) = attr(ind, "left")
            .or_else(|| attr(ind, "start"))
            .and_then(|value| value.parse::<i32>().ok())
    {
        let hanging = if format.list != List::None {
            attr(ind, "hanging")
                .and_then(|value| value.parse::<i32>().ok())
                .unwrap_or(0)
        } else {
            0
        };
        format.indent = (left.saturating_sub(hanging) / 20).clamp(0, 300) as u16;
    }
    format.indent = format.indent.max(minimum_indent);
}

fn run_style(style: &mut Style, node: Option<Element<'_>>) {
    let Some(node) = node else { return };
    if let Some(mark) = child(node, "b") {
        style.bold = on(mark);
    }
    if let Some(mark) = child(node, "i") {
        style.italic = on(mark);
    }
    if let Some(mark) = child(node, "u") {
        style.underline = on(mark);
    }
    if let Some(mark) = child(node, "strike").or_else(|| child(node, "dstrike")) {
        style.strike = on(mark);
    }
    if let Some(color) = value(node, "color") {
        style.color = hex_color(color);
    }
    if let Some(color) = child(node, "shd").and_then(|node| attr(node, "fill")) {
        style.highlight = hex_color(color);
    }
    if let Some(color) = value(node, "highlight") {
        style.highlight = match color {
            "yellow" => Some(0xffff00),
            "green" => Some(0x00ff00),
            "cyan" => Some(0x00ffff),
            "magenta" => Some(0xff00ff),
            "blue" => Some(0x0000ff),
            "red" => Some(0xff0000),
            "darkYellow" => Some(0x808000),
            "darkGreen" => Some(0x008000),
            "darkCyan" => Some(0x008080),
            "darkMagenta" => Some(0x800080),
            "darkBlue" => Some(0x000080),
            "darkRed" => Some(0x800000),
            "lightGray" => Some(0xc0c0c0),
            "darkGray" => Some(0x808080),
            "black" => Some(0x000000),
            "white" => Some(0xffffff),
            _ => None,
        };
    }
    if let Some(family) = child(node, "rFonts")
        .and_then(|fonts| attr(fonts, "ascii").or_else(|| attr(fonts, "hAnsi")))
        .filter(|family| !family.is_empty() && family.len() < 128)
    {
        style.family = Some(Arc::from(family));
    }
}

fn hex_color(value: &str) -> Option<u32> {
    (value.len() == 6)
        .then(|| u32::from_str_radix(value, 16).ok())
        .flatten()
}
