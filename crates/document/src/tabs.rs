use std::collections::HashSet;
use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{BlockId, Document, DocumentError, Editor, LiteralQuery, Selection};

/// The first paragraph of each tab anchors its range in a portable document.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentTab {
    pub id: Uuid,
    pub name: String,
    pub start: BlockId,
    #[serde(default, skip_serializing_if = "is_root")]
    pub depth: u8,
}

fn is_root(depth: &u8) -> bool {
    *depth == 0
}

/// Tab boundaries in reading order. Offsets refer to paragraphs in the decoded document.
#[derive(Clone, Deserialize)]
pub struct TabSection {
    pub start: usize,
    pub name: String,
    #[serde(default)]
    pub depth: u8,
}

#[derive(Deserialize)]
pub struct ImportTabGuide {
    pub blocks: usize,
    pub sha256: String,
    pub tabs: Vec<TabSection>,
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 120 && !name.chars().any(char::is_control)
}

impl Document {
    pub fn set_sections(&mut self, sections: &[TabSection]) -> Result<(), DocumentError> {
        if sections.is_empty()
            || sections[0].start != 0
            || sections[0].depth != 0
            || sections
                .windows(2)
                .any(|p| p[1].start <= p[0].start || p[1].depth > p[0].depth.saturating_add(1))
            || sections
                .iter()
                .any(|s| s.start >= self.blocks.len() || !valid_name(&s.name))
        {
            return Err(DocumentError::InvalidTabs);
        }
        self.tabs = sections
            .iter()
            .map(|s| DocumentTab {
                id: Uuid::new_v4(),
                name: s.name.clone(),
                depth: s.depth,
                start: self.blocks[s.start].id(),
            })
            .collect();
        self.active_tab = Some(self.tabs[0].id);
        Ok(())
    }

    /// Apply a user-supplied navigation tree only to the exact ordered paragraph text it describes.
    pub fn restore_source_tabs(&mut self, guides: &[ImportTabGuide]) {
        let mut candidates = guides
            .iter()
            .filter(|g| g.blocks == self.blocks.len())
            .peekable();
        if candidates.peek().is_none() {
            return;
        }
        let key = self.paragraph_text_fingerprint();
        if let Some(guide) = candidates.find(|g| g.sha256 == key) {
            let _ = self.set_sections(&guide.tabs);
        }
    }
    pub fn paragraph_text_fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        for p in &self.blocks {
            hash.update(p.text().as_bytes());
            hash.update(b"\n");
        }
        format!("{:x}", hash.finalize())
    }

    pub fn tabs(&self) -> &[DocumentTab] {
        &self.tabs
    }

    pub fn active_tab_index(&self) -> usize {
        self.tabs
            .iter()
            .position(|tab| Some(tab.id) == self.active_tab)
            .unwrap_or(0)
    }

    pub fn set_active_tab_index(&mut self, index: usize) {
        self.active_tab = self.tabs.get(index).map(|tab| tab.id);
    }

    /// Restore the tab identities after a format operation that retains the order
    /// of body paragraphs. A newly appended table belongs to the last tab.
    pub fn reanchor_tabs_from(&mut self, previous: &Self) -> Result<(), DocumentError> {
        let positions: std::collections::HashMap<_, _> = previous
            .blocks
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id(), i))
            .collect();
        let tabs = previous
            .tabs
            .iter()
            .map(|tab| {
                let start = self
                    .blocks
                    .get(positions[&tab.start])
                    .ok_or(DocumentError::InvalidTabs)?
                    .id();
                Ok(DocumentTab {
                    start,
                    ..tab.clone()
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.tabs = tabs;
        self.active_tab = previous.active_tab;
        self.validate_tabs()
    }

    /// Continuous formats carry tab names as headings and start each tab on a new page.
    pub fn for_export(&self) -> Result<std::borrow::Cow<'_, Document>, DocumentError> {
        if self.tabs.is_empty() {
            return Ok(std::borrow::Cow::Borrowed(self));
        }
        let mut blocks = Vec::with_capacity(self.blocks.len() + self.tabs.len());
        let mut tabs = self.tabs.iter().peekable();
        for block in &self.blocks {
            if let Some(tab) = tabs.next_if(|tab| tab.start == block.id()) {
                let heading = crate::Paragraph::new(
                    crate::Kind::Heading1,
                    &[(&tab.name, crate::Style::default())],
                )?
                .with_format(crate::ParagraphFormat {
                    page_break: !blocks.is_empty(),
                    ..Default::default()
                });
                blocks.push(std::sync::Arc::new(heading));
                if block.format().page_break {
                    let first = block.as_ref().clone().with_format(crate::ParagraphFormat {
                        page_break: false,
                        ..block.format()
                    });
                    blocks.push(std::sync::Arc::new(first));
                    continue;
                }
            }
            blocks.push(block.clone());
        }
        Ok(std::borrow::Cow::Owned(Self {
            blocks,
            word_source: None,
            page: self.page,
            tabs: Vec::new(),
            active_tab: None,
        }))
    }

    pub(crate) fn validate_tabs(&self) -> Result<(), DocumentError> {
        if self.tabs.is_empty() {
            return if self.active_tab.is_none() {
                Ok(())
            } else {
                Err(DocumentError::InvalidTabs)
            };
        }
        let mut ids = HashSet::new();
        let mut blocks = self.blocks.iter();
        if self.tabs[0].start != self.blocks[0].id()
            || self.tabs[0].depth != 0
            || self
                .tabs
                .windows(2)
                .any(|pair| pair[1].depth > pair[0].depth.saturating_add(1))
        {
            return Err(DocumentError::InvalidTabs);
        }
        for tab in &self.tabs {
            if tab.id.is_nil()
                || !ids.insert(tab.id)
                || !valid_name(&tab.name)
                || !blocks.any(|block| block.id() == tab.start)
            {
                return Err(DocumentError::InvalidTabs);
            }
        }
        if self.active_tab.is_some_and(|id| !ids.contains(&id)) {
            return Err(DocumentError::InvalidTabs);
        }
        Ok(())
    }
}

struct EditingTab {
    id: Uuid,
    name: String,
    depth: u8,
    editor: Editor,
}

pub struct TabbedEditor {
    tabs: Vec<EditingTab>,
    active: usize,
    explicit: bool,
    structure_revision: u64,
    layout_history: Option<LayoutHistory>,
}

struct LayoutHistory {
    other: Box<TabbedEditor>,
    revision: BookRevision,
    redo: bool,
}

pub struct BookRevision {
    structure: u64,
    contents: Vec<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TabMatch {
    pub tab: usize,
    pub paragraph: usize,
    pub selection: Selection,
}

impl TabbedEditor {
    pub fn new(editor: Editor) -> Self {
        let doc = editor.document();
        if doc.tabs.is_empty() {
            let tab = EditingTab {
                id: Uuid::new_v4(),
                name: "Вкладка 1".into(),
                depth: 0,
                editor,
            };
            return Self {
                tabs: vec![tab],
                active: 0,
                explicit: false,
                structure_revision: 0,
                layout_history: None,
            };
        }
        let mut active = doc
            .tabs
            .iter()
            .position(|t| Some(t.id) == doc.active_tab)
            .unwrap_or(0);
        let selection = editor.selection();
        let mut blocks = doc.blocks.iter().peekable();
        let mut tabs = Vec::with_capacity(doc.tabs.len());
        for (index, tab) in doc.tabs.iter().enumerate() {
            let next = doc.tabs.get(index + 1).map(|t| t.start);
            let mut part = Vec::new();
            while blocks.peek().is_some_and(|b| Some(b.id()) != next) {
                part.push(blocks.next().unwrap().clone());
            }
            let document = Document {
                word_source: doc.word_source.clone(),
                blocks: part,
                page: doc.page,
                tabs: Vec::new(),
                active_tab: None,
            };
            let mut part_editor = Editor::new(document).expect("validated tab");
            if selection != Selection::caret(doc.start()) && part_editor.select(selection) {
                active = index;
            }
            tabs.push(EditingTab {
                id: tab.id,
                name: tab.name.clone(),
                depth: tab.depth,
                editor: part_editor,
            });
        }
        Self {
            tabs,
            active,
            explicit: true,
            structure_revision: 0,
            layout_history: None,
        }
    }

    pub fn active_index(&self) -> usize {
        self.active
    }
    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }
    pub fn tab_name(&self, index: usize) -> &str {
        &self.tabs[index].name
    }
    pub fn tab_depth(&self, index: usize) -> u8 {
        self.tabs[index].depth
    }
    pub fn tab_id(&self, index: usize) -> Uuid {
        self.tabs[index].id
    }
    pub fn editor_at(&self, index: usize) -> &Editor {
        &self.tabs[index].editor
    }

    /// A whole-document layout change is one undo step across tabs. Keep the preceding
    /// editor and its local undo history available until the next layout command.
    pub fn apply_layout(&mut self, document: Document) -> Result<(), DocumentError> {
        let mut next = Self::new(Editor::new(document)?);
        next.structure_revision = self.structure_revision + 1;
        let selection = self.selection();
        next.select(selection);
        let revision = next.book_revision();
        self.layout_history = None;
        let other = Box::new(std::mem::replace(self, next));
        self.layout_history = Some(LayoutHistory {
            other,
            revision,
            redo: false,
        });
        Ok(())
    }

    fn layout_available(&self, redo: bool) -> bool {
        self.layout_history
            .as_ref()
            .is_some_and(|h| h.redo == redo && self.is_at(&h.revision))
    }

    fn restore_layout(&mut self, redo: bool) {
        let entry = self
            .layout_history
            .take()
            .expect("available layout history");
        let mut old = std::mem::replace(self, *entry.other);
        old.layout_history = None;
        self.layout_history = Some(LayoutHistory {
            other: Box::new(old),
            revision: self.book_revision(),
            redo: !redo,
        });
    }

    pub fn can_undo(&self) -> bool {
        self.layout_available(false) || self.tabs[self.active].editor.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.layout_available(true) || self.tabs[self.active].editor.can_redo()
    }
    pub fn undo(&mut self) {
        if self.layout_available(false) {
            self.restore_layout(false);
        } else {
            self.tabs[self.active].editor.undo();
        }
    }
    pub fn redo(&mut self) {
        if self.layout_available(true) {
            self.restore_layout(true);
        } else {
            self.tabs[self.active].editor.redo();
        }
    }

    pub fn select(&mut self, selection: Selection) -> bool {
        self.tabs[self.active].editor.select(selection)
    }

    pub fn activate(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        }
    }

    pub fn add_tab(&mut self) {
        self.insert_tab(self.tabs.len(), 0);
    }

    pub fn add_subtab(&mut self) -> bool {
        let parent = self.tabs[self.active].depth;
        let Some(depth) = parent.checked_add(1) else {
            return false;
        };
        let end = (self.active + 1..self.tabs.len())
            .find(|&i| self.tabs[i].depth <= parent)
            .unwrap_or(self.tabs.len());
        self.insert_tab(end, depth);
        true
    }

    fn insert_tab(&mut self, index: usize, depth: u8) {
        let mut number = self.tabs.len() + 1;
        let name = loop {
            let name = format!("Вкладка {number}");
            if !self.tabs.iter().any(|tab| tab.name == name) {
                break name;
            }
            number += 1;
        };
        let mut doc = Document::from_text("");
        doc.page = self.document().page;
        doc.word_source = self.document().word_source.clone();
        self.tabs.insert(
            index,
            EditingTab {
                id: Uuid::new_v4(),
                name,
                depth,
                editor: Editor::new(doc).expect("empty paragraph"),
            },
        );
        self.active = index;
        self.structure_revision += 1;
        self.explicit = true;
    }

    pub fn rename_active(&mut self, name: &str) -> bool {
        let name = name.trim();
        if !valid_name(name) {
            return false;
        }
        if name != self.tabs[self.active].name {
            self.tabs[self.active].name = name.into();
            self.explicit = true;
            self.structure_revision += 1;
        }
        true
    }

    pub fn snapshot(&self) -> Document {
        if !self.explicit {
            return self.document().clone();
        }
        let mut blocks = Vec::new();
        let mut tabs = Vec::with_capacity(self.tabs.len());
        for tab in &self.tabs {
            let doc = tab.editor.document();
            tabs.push(DocumentTab {
                id: tab.id,
                name: tab.name.clone(),
                start: doc.start().block,
                depth: tab.depth,
            });
            blocks.extend_from_slice(doc.blocks());
        }
        Document {
            blocks,
            page: self.document().page,
            word_source: self.document().word_source.clone(),
            tabs,
            active_tab: Some(self.tabs[self.active].id),
        }
    }

    pub fn book_revision(&self) -> BookRevision {
        BookRevision {
            structure: self.structure_revision,
            contents: self.tabs.iter().map(|t| t.editor.revision()).collect(),
        }
    }

    pub fn is_at(&self, stamp: &BookRevision) -> bool {
        self.structure_revision == stamp.structure
            && self
                .tabs
                .iter()
                .map(|t| t.editor.revision())
                .eq(stamp.contents.iter().copied())
    }

    pub fn search_tabs(&self, query: &str, scope: Option<usize>) -> Vec<TabMatch> {
        let Some(pattern) = LiteralQuery::new(query) else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        for (tab, part) in self.tabs.iter().enumerate() {
            if scope.is_some_and(|i| i != tab) {
                continue;
            }
            for (paragraph, block) in part.editor.document().blocks().iter().enumerate() {
                hits.extend(pattern.find(block.text()).map(|hit| TabMatch {
                    tab,
                    paragraph,
                    selection: Selection {
                        anchor: block.position(hit.start),
                        head: block.position(hit.end),
                    },
                }));
            }
        }
        hits
    }

    pub fn replace_matches(&mut self, hits: &[TabMatch], replacement: &str) {
        for group in hits.chunk_by(|a, b| a.tab == b.tab) {
            let editor = &mut self.tabs[group[0].tab].editor;
            editor.begin_group();
            for hit in group.iter().rev() {
                if editor.select(hit.selection) {
                    editor.replace(replacement);
                }
            }
            editor.end_group();
        }
    }
}

impl Deref for TabbedEditor {
    type Target = Editor;
    fn deref(&self) -> &Editor {
        &self.tabs[self.active].editor
    }
}

impl DerefMut for TabbedEditor {
    fn deref_mut(&mut self) -> &mut Editor {
        &mut self.tabs[self.active].editor
    }
}
