//! Store explicit Glyph navigation as an OPC custom XML part, independent of Word layout.
use crate::{FormatError, word, word_export::escape};
use glyph_document::{Document, TabSection};
use roxmltree::Document as Xml;
use std::{
    collections::{BTreeMap, HashMap},
    io::{Read, Seek},
};
use zip::ZipArchive;

const PART: &str = "customXml/itemGlyphTabs.xml";
const NS: &str = "urn:glyph:document-tabs:v1";
const RELS: &str = "word/_rels/document.xml.rels";
const TYPES: &str = "[Content_Types].xml";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const KIND: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml";
const TARGET: &str = "../customXml/itemGlyphTabs.xml";

pub(super) fn read<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    doc: &mut Document,
) -> Result<(), FormatError> {
    let Some(text) = word::xml_part(archive, PART)? else {
        return Ok(());
    };
    let Ok(xml) = Xml::parse(&text) else {
        return Ok(());
    };
    let root = xml.root_element();
    if root.tag_name().namespace() != Some(NS)
        || root.attribute("fingerprint") != Some(doc.paragraph_text_fingerprint().as_str())
    {
        return Ok(());
    }
    let sections: Option<Vec<_>> = root
        .children()
        .filter(|n| n.is_element())
        .map(|node| {
            Some(TabSection {
                start: node.attribute("start")?.parse().ok()?,
                depth: node.attribute("depth")?.parse().ok()?,
                name: node.text()?.to_owned(),
            })
        })
        .collect();
    if let Some(sections) = sections.filter(|s| !s.is_empty()) {
        doc.set_sections(&sections)?;
    }
    Ok(())
}

pub(super) fn layout(doc: &Document) -> Vec<(usize, u8, &str)> {
    if doc.tabs().is_empty() {
        return Vec::new();
    }
    let positions: HashMap<_, _> = doc
        .blocks()
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id(), i))
        .collect();
    doc.tabs()
        .iter()
        .map(|t| (positions[&t.start], t.depth, t.name.as_str()))
        .collect()
}

pub(super) fn append(text: &str, tag: &str) -> Result<String, FormatError> {
    let xml =
        Xml::parse(text).map_err(|_| FormatError::WordConflict("invalid package metadata"))?;
    let root = xml.root_element().range();
    let raw = &text[root.clone()];
    if let Some(base) = raw.strip_suffix("/>") {
        let name = base
            .trim_start_matches('<')
            .split_whitespace()
            .next()
            .unwrap_or("");
        return Ok(format!(
            "{}{}>{}</{}>{}",
            &text[..root.start],
            base,
            tag,
            name,
            &text[root.end..]
        ));
    }
    let at = root.start
        + raw
            .rfind("</")
            .ok_or(FormatError::WordConflict("invalid package metadata"))?;
    Ok(format!("{}{}{}", &text[..at], tag, &text[at..]))
}

pub(super) fn changes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    baseline: &Document,
    doc: &Document,
) -> Result<BTreeMap<String, String>, FormatError> {
    let mut changes = BTreeMap::new();
    let tabs = layout(doc);
    let existing = word::xml_part(archive, PART)?;
    if tabs == layout(baseline)
        && (existing.is_none()
            || tabs.is_empty()
            || baseline.paragraph_text_fingerprint() == doc.paragraph_text_fingerprint())
    {
        return Ok(changes);
    }
    if let Some(text) = existing.as_deref() {
        let owned =
            Xml::parse(text).is_ok_and(|x| x.root_element().tag_name().namespace() == Some(NS));
        if !owned {
            return Err(FormatError::WordConflict(
                "custom XML part name already in use",
            ));
        }
    }
    if tabs.is_empty() {
        return Err(FormatError::WordConflict(
            "removing all navigation from a source with explicit tabs",
        ));
    }
    let mut content = format!(
        r#"<tabs xmlns="{NS}" fingerprint="{}">"#,
        doc.paragraph_text_fingerprint()
    );
    for (start, depth, name) in tabs {
        content.push_str(&format!(
            r#"<tab start="{start}" depth="{depth}">{}</tab>"#,
            escape(name)
        ));
    }
    content.push_str("</tabs>");
    changes.insert(PART.into(), content);
    let rels = word::xml_part(archive, RELS)?
        .unwrap_or_else(|| format!(r#"<Relationships xmlns="{REL_NS}"/>"#));
    let tree = Xml::parse(&rels)
        .map_err(|_| FormatError::WordConflict("invalid package relationships"))?;
    if !tree
        .root_element()
        .children()
        .any(|n| n.attribute("Target") == Some(TARGET) && n.attribute("Type") == Some(KIND))
    {
        let ids: std::collections::HashSet<_> = tree
            .root_element()
            .children()
            .filter_map(|n| n.attribute("Id"))
            .collect();
        let id = (1..)
            .map(|i| format!("rIdGlyphTabs{i}"))
            .find(|s| !ids.contains(s.as_str()))
            .unwrap();
        changes.insert(
            RELS.into(),
            append(
                &rels,
                &format!(
                    r#"<Relationship xmlns="{REL_NS}" Id="{id}" Target="{TARGET}" Type="{KIND}"/>"#
                ),
            )?,
        );
    }
    let types = word::xml_part(archive, TYPES)?
        .ok_or(FormatError::WordConflict("missing package content types"))?;
    let tree = Xml::parse(&types)
        .map_err(|_| FormatError::WordConflict("invalid package content types"))?;
    if !tree.root_element().children().any(|n| {
        n.attribute("Extension") == Some("xml")
            && n.attribute("ContentType") == Some("application/xml")
            || n.attribute("PartName") == Some("/customXml/itemGlyphTabs.xml")
    }) {
        changes.insert(TYPES.into(),append(&types,r#"<Override xmlns="http://schemas.openxmlformats.org/package/2006/content-types" PartName="/customXml/itemGlyphTabs.xml" ContentType="application/xml"/>"#)?);
    }
    Ok(changes)
}
