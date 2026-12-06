//! Apply edits to the Word main part while retaining the original package.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use glyph_document::{Document, Paragraph, Style, WordSource};
use roxmltree::{Document as Xml, Node};
use std::{
    collections::HashMap,
    io::{Cursor, Read, Seek, Write},
    ops::Range,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::{FormatError, word, word_export::escape};
const MAIN: &str = "word/document.xml";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(super) type Patch = (Range<usize>, String);
type Element<'a> = Node<'a, 'a>;

fn conflict(reason: &'static str) -> FormatError {
    FormatError::WordConflict(reason)
}

fn named(node: Element<'_>, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

pub(super) fn same(a: &Paragraph, b: &Paragraph) -> bool {
    a.kind() == b.kind()
        && a.format() == b.format()
        && a.picture() == b.picture()
        && a.comments() == b.comments()
        && a.text() == b.text()
        && a.runs().eq(b.runs())
}

pub(super) fn apply(xml: &str, mut patches: Vec<Patch>) -> Result<String, FormatError> {
    patches.sort_by_key(|(range, _)| (range.start, range.end));
    let mut result = String::with_capacity(xml.len());
    let mut end = 0;
    for (range, value) in patches {
        if range.start < end {
            return Err(conflict("overlapping Word edits"));
        }
        result.push_str(&xml[end..range.start]);
        result.push_str(&value);
        end = range.end;
    }
    result.push_str(&xml[end..]);
    Ok(result)
}

fn shared_edges(a: &str, b: &str) -> (usize, usize) {
    let prefix = a
        .chars()
        .zip(b.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    let suffix = a[prefix..]
        .chars()
        .rev()
        .zip(b[prefix..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    (prefix, suffix)
}

fn runs(p: &Paragraph) -> Vec<(Range<usize>, Style)> {
    let mut offset = 0;
    p.runs()
        .map(|(text, style)| {
            let start = offset;
            offset += text.len();
            (start..offset, style)
        })
        .collect()
}

// Keep original run properties, including properties unknown to Glyph. Override only changed properties.
fn styled_runs(
    xml: &str,
    run: Element<'_>,
    old: &Style,
    pieces: &[(&str, &Style)],
) -> Result<String, FormatError> {
    if run
        .children()
        .filter(Node::is_element)
        .any(|n| !named(n, "rPr") && !named(n, "t"))
        || run.children().filter(|n| named(*n, "t")).count() != 1
    {
        return Err(conflict(
            "formatting part of a field, drawing or compound run",
        ));
    }
    let props = run.children().find(|n| named(*n, "rPr"));
    let mut result = String::new();
    for (text, new) in pieces {
        if old.link != new.link {
            return Err(conflict("changing a hyperlink relationship"));
        }
        let mut changes: Vec<(&str, String)> = Vec::new();
        for (key, a, b) in [
            ("b", old.bold, new.bold),
            ("i", old.italic, new.italic),
            ("strike", old.strike, new.strike),
        ] {
            if a != b {
                changes.push((key, format!("<w:{key} w:val=\"{}\"/>", u8::from(b))));
            }
        }
        if old.underline != new.underline {
            changes.push((
                "u",
                format!(
                    "<w:u w:val=\"{}\"/>",
                    if new.underline { "single" } else { "none" }
                ),
            ));
        }
        if old.size != new.size {
            let value = new
                .size
                .map(|n| format!("<w:sz w:val=\"{n}\"/>"))
                .unwrap_or_default();
            changes.push(("sz", value));
        }
        if old.family != new.family {
            changes.push((
                "rFonts",
                new.family
                    .as_ref()
                    .map(|s| {
                        let s = escape(s);
                        format!("<w:rFonts w:ascii=\"{s}\" w:hAnsi=\"{s}\"/>")
                    })
                    .unwrap_or_default(),
            ));
        }
        if old.color != new.color {
            changes.push((
                "color",
                new.color
                    .map(|n| format!("<w:color w:val=\"{n:06X}\"/>"))
                    .unwrap_or_default(),
            ));
        }
        if old.highlight != new.highlight {
            changes.push(("highlight", String::new()));
            changes.push((
                "shd",
                new.highlight
                    .map(|n| format!("<w:shd w:val=\"clear\" w:fill=\"{n:06X}\"/>"))
                    .unwrap_or_default(),
            ));
        }
        let mut preserved = String::new();
        if let Some(pr) = props {
            for child in pr.children().filter(Node::is_element) {
                if !changes.iter().any(|(name, _)| named(child, name)) {
                    preserved.push_str(&xml[child.range()]);
                }
            }
        }
        let ns = run.tag_name().namespace().unwrap_or(W);
        // Keep run attributes (including revision IDs) and prefix declarations on the source element.
        let raw = &xml[run.range()];
        let start = raw.find('>').ok_or(conflict("malformed Word run"))?;
        result.push_str(&raw[..=start]);
        result.push_str(&format!("<w:rPr xmlns:w=\"{ns}\">"));
        result.push_str(&preserved);
        for (_, tag) in changes {
            result.push_str(&tag);
        }
        result.push_str("</w:rPr>");
        result.push_str(&format!(
            "<w:t xmlns:w=\"{ns}\" xml:space=\"preserve\">{}</w:t>",
            escape(text)
        ));
        result.push_str(&raw[raw.rfind("</").ok_or(conflict("missing run ending"))?..]);
    }
    Ok(result)
}

fn edit_paragraph(
    xml: &str,
    node: Element<'_>,
    old: &Paragraph,
    new: &Paragraph,
    patches: &mut Vec<Patch>,
) -> Result<(), FormatError> {
    if old.kind() != new.kind()
        || old.format() != new.format()
        || old.picture() != new.picture()
        || old.comments() != new.comments()
    {
        return Err(conflict(
            "changing paragraph layout, attachments or annotations",
        ));
    }
    let nodes: Vec<_> = node
        .descendants()
        .filter(|n| {
            named(*n, "t")
                && n.parent().is_some_and(|p| named(p, "r"))
                && n.ancestors()
                    .skip(1)
                    .take_while(|p| *p != node)
                    .all(|p| !["p", "del", "moveFrom", "pPr"].iter().any(|s| named(p, s)))
        })
        .collect();
    let concatenated: String = nodes.iter().filter_map(Node::text).collect();
    if concatenated != old.text() {
        return Err(conflict(
            "editing text combined with a field, tab or line break",
        ));
    }
    if nodes.is_empty() {
        if !old.text().is_empty() || new.runs().any(|(_, s)| s != Style::default()) {
            return Err(conflict("editing a compound empty paragraph"));
        }
        let text = format!(
            "<w:r xmlns:w=\"{}\"><w:t xml:space=\"preserve\">{}</w:t></w:r>",
            node.tag_name().namespace().unwrap_or(W),
            escape(new.text())
        );
        let raw = &xml[node.range()];
        if let Some(i) = raw.rfind("</") {
            let pos = node.range().start + i;
            patches.push((pos..pos, text));
        } else if let Some(tag) = raw.strip_suffix("/>") {
            let name = tag
                .trim_start_matches('<')
                .split_ascii_whitespace()
                .next()
                .unwrap_or("w:p");
            patches.push((node.range(), format!("{tag}>{text}</{name}>")));
        } else {
            return Err(conflict("empty paragraph markup"));
        }
        return Ok(());
    }
    let (prefix, suffix) = shared_edges(old.text(), new.text());
    let before = runs(old);
    let after = runs(new);
    let mut old_start = 0;
    let mut new_start = 0;
    for (index, t) in nodes.iter().enumerate() {
        let old_end = old_start + t.text().unwrap_or("").len();
        let new_end = if index + 1 == nodes.len() {
            new.text().len()
        } else if old_end <= prefix {
            old_end
        } else if old_end >= old.text().len() - suffix {
            new.text().len() - (old.text().len() - old_end)
        } else {
            new.text().len() - suffix
        };
        let new_text = &new.text()[new_start..new_end];
        let old_style = before
            .iter()
            .find(|(r, _)| r.contains(&old_start))
            .map(|(_, s)| s)
            .cloned()
            .unwrap_or_default();
        let pieces: Vec<_> = after
            .iter()
            .filter_map(|(r, s)| {
                let a = r.start.max(new_start);
                let b = r.end.min(new_end);
                (a < b).then(|| (&new.text()[a..b], s))
            })
            .collect();
        if pieces.iter().any(|(_, s)| **s != old_style) {
            let parent = t.parent().ok_or(conflict("missing run"))?;
            patches.push((
                parent.range(),
                styled_runs(xml, parent, &old_style, &pieces)?,
            ));
        } else if t.text().unwrap_or("") != new_text {
            let ns = t.tag_name().namespace().unwrap_or(W);
            patches.push((
                t.range(),
                format!(
                    "<w:t xmlns:w=\"{ns}\" xml:space=\"preserve\">{}</w:t>",
                    escape(new_text)
                ),
            ));
        }
        old_start = old_end;
        new_start = new_end;
    }
    Ok(())
}

pub(super) fn editable_nodes<'a>(doc: &'a Xml<'a>) -> Result<Vec<Element<'a>>, FormatError> {
    let body = doc
        .root_element()
        .children()
        .find(|n| named(*n, "body"))
        .ok_or(conflict("missing Word body"))?;
    Ok(body
        .descendants()
        .filter(|n| {
            named(*n, "p")
                && n.ancestors()
                    .skip(1)
                    .all(|p| !named(p, "p") && !named(p, "del"))
        })
        .collect())
}

fn simple(node: Element<'_>) -> bool {
    node.descendants().filter(Node::is_element).all(|n| {
        matches!(
            n.tag_name().name(),
            "p" | "pPr"
                | "pStyle"
                | "spacing"
                | "jc"
                | "ind"
                | "r"
                | "rPr"
                | "rStyle"
                | "rFonts"
                | "b"
                | "i"
                | "u"
                | "strike"
                | "color"
                | "sz"
                | "szCs"
                | "t"
                | "lang"
        )
    })
}

fn inserted(p: &Paragraph, template: Element<'_>, xml: &str) -> Result<String, FormatError> {
    if p.picture().is_some() || !p.comments().is_empty() || p.runs().any(|(_, s)| s.link.is_some())
    {
        return Err(conflict("new paragraph with package relationships"));
    }
    let ns = template.tag_name().namespace().unwrap_or(W);
    let mut out = format!("<w:p xmlns:w=\"{ns}\">");
    if let Some(pr) = template.children().find(|n| named(*n, "pPr")) {
        if pr.descendants().any(|n| named(n, "sectPr")) {
            return Err(conflict("inserting at a section boundary"));
        }
        out.push_str(&xml[pr.range()]);
    }
    for (text, style) in p.runs() {
        out.push_str("<w:r>");
        if style != Style::default() {
            out.push_str("<w:rPr>");
            super::word_export::write_run_style(
                &mut out,
                &style,
                style.size.unwrap_or(p.format().size),
                false,
            );
            out.push_str("</w:rPr>");
        }
        super::word_export::write_text(&mut out, text);
        out.push_str("</w:r>");
    }
    out.push_str("</w:p>");
    Ok(out)
}

pub(super) fn write(
    mut writer: impl Write + Seek,
    doc: &Document,
    source: &WordSource,
) -> Result<(), FormatError> {
    let data = STANDARD
        .decode(source.package.as_bytes())
        .map_err(|_| conflict("invalid source package"))?;
    let mut groups = Vec::new();
    let (baseline, _) = word::projection(&data, &mut groups)?;
    if baseline.page_setup() != doc.page_setup()
        || baseline.blocks().len() != source.paragraphs.len()
    {
        return Err(conflict("incompatible source map or changed page setup"));
    }
    let mut archive = ZipArchive::new(Cursor::new(data.as_slice()))?;
    let mut extra = super::word_tabs::changes(&mut archive, &baseline, doc)?;
    let xml = word::xml_part(&mut archive, MAIN)?.ok_or(conflict("missing Word document"))?;
    let parsed = Xml::parse(&xml).map_err(|_| conflict("invalid Word XML"))?;
    let nodes = editable_nodes(&parsed)?;
    if groups.iter().sum::<usize>() != source.paragraphs.len() {
        if extra.is_empty()
            && nodes.is_empty()
            && doc.blocks().len() == 1
            && same(&baseline.blocks()[0], &doc.blocks()[0])
        {
            writer.write_all(&data)?;
            return Ok(());
        }
        return Err(conflict("no editable source paragraph for this change"));
    }
    let ids: HashMap<_, _> = source
        .paragraphs
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, i))
        .collect();
    if ids.len() != source.paragraphs.len() || nodes.len() != groups.len() {
        return Err(conflict("ambiguous original paragraphs"));
    }
    let current: HashMap<_, _> = doc.blocks().iter().map(|p| (p.id(), p.as_ref())).collect();
    let mut patches = Vec::new();
    let mut node_for = Vec::new();
    let mut start = 0;
    for (node, count) in nodes.iter().zip(groups) {
        node_for.extend(std::iter::repeat_n(*node, count));
        for i in start..start + count {
            let old = &baseline.blocks()[i];
            if let Some(new) = current.get(&source.paragraphs[i]) {
                if !same(old, new) {
                    if count != 1 {
                        return Err(conflict(
                            "editing a paragraph split into multiple projected blocks",
                        ));
                    }
                    edit_paragraph(&xml, *node, old, new, &mut patches)?;
                }
            } else {
                if count != 1 || !simple(*node) || !node.parent().is_some_and(|p| named(p, "body"))
                {
                    return Err(conflict(
                        "deleting a table, section or structured paragraph",
                    ));
                }
                patches.push((node.range(), String::new()));
            }
        }
        start += count;
    }
    let mut last: Option<usize> = None;
    let mut pending = Vec::new();
    for p in doc.blocks() {
        if let Some(&i) = ids.get(&p.id()) {
            if last.is_some_and(|prev| i <= prev) {
                return Err(conflict("reordering source paragraphs"));
            }
            if !pending.is_empty() {
                let anchor = if let Some(prev) = last {
                    node_for[prev]
                } else {
                    node_for[i]
                };
                let pos = if last.is_some() {
                    anchor.range().end
                } else {
                    anchor.range().start
                };
                for p in pending.drain(..) {
                    patches.push((pos..pos, inserted(p, anchor, &xml)?));
                }
            }
            last = Some(i);
        } else {
            pending.push(p.as_ref());
        }
    }
    if !pending.is_empty() {
        let node = last
            .and_then(|i| node_for.get(i))
            .ok_or(conflict("no remaining insertion anchor"))?;
        let pos = node.range().end;
        for p in pending {
            patches.push((pos..pos, inserted(p, *node, &xml)?));
        }
    }
    if patches.is_empty() && extra.is_empty() {
        writer.write_all(&data)?;
        return Ok(());
    }
    for name in archive.file_names() {
        if name?.to_ascii_lowercase().starts_with("_xmlsignatures/") {
            return Err(conflict("editing a digitally signed Word package"));
        }
    }
    let edited = apply(&xml, patches)?;
    let mut raw = Vec::new();
    archive.by_name(MAIN)?.read_to_end(&mut raw)?;
    let main: Vec<u8> = if raw.starts_with(&[0xff, 0xfe]) {
        [
            vec![0xff, 0xfe],
            edited.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        ]
        .concat()
    } else if raw.starts_with(&[0xfe, 0xff]) {
        [
            vec![0xfe, 0xff],
            edited.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        ]
        .concat()
    } else {
        edited.into_bytes()
    };
    let mut new_archive = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if entry.name()? == MAIN {
            new_archive.start_file(
                MAIN,
                SimpleFileOptions::default().compression_method(entry.compression()),
            )?;
            new_archive.write_all(&main)?;
        } else if let Some(text) = extra.remove(entry.name()?.as_ref()) {
            let mut entry = entry;
            let name = entry.name()?.into_owned();
            let method = entry.compression();
            let mut magic = [0u8; 2];
            if entry.read_exact(&mut magic).is_ok() && matches!(magic, [0xfe, 0xff] | [0xff, 0xfe])
            {
                return Err(conflict("editing UTF-16 package relationship metadata"));
            }
            new_archive.start_file(
                name,
                SimpleFileOptions::default().compression_method(method),
            )?;
            new_archive.write_all(text.as_bytes())?;
        } else {
            new_archive.raw_copy_file(entry)?;
        }
    }
    for (name, data) in extra {
        new_archive.start_file(name, SimpleFileOptions::default())?;
        new_archive.write_all(data.as_bytes())?;
    }
    let output = new_archive.finish()?.into_inner();
    let (check, _) = word::projection(&output, &mut Vec::new())?;
    if super::word_tabs::layout(&check) != super::word_tabs::layout(doc)
        || check.blocks().len() != doc.blocks().len()
        || !check
            .blocks()
            .iter()
            .zip(doc.blocks())
            .all(|(a, b)| same(a, b))
    {
        return Err(conflict(
            "the exported text or formatting does not match the edited document",
        ));
    }
    writer.write_all(&output)?;
    Ok(())
}
