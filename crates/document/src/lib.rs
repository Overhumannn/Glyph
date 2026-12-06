//! Structured document data and transactions, independent of the desktop UI.

mod editor;
mod query;
mod tabs;
pub use query::LiteralQuery;

use std::{collections::HashSet, ops::Range, sync::Arc};

pub use editor::{Direction, Editor, Selection};
use serde::{Deserialize, Serialize};
pub use tabs::{BookRevision, DocumentTab, ImportTabGuide, TabMatch, TabSection, TabbedEditor};
use thiserror::Error;
use unicode_segmentation::GraphemeCursor;
use uuid::Uuid;

/// Identity of a paragraph across local edits, history, and file round trips.
pub type BlockId = Uuid;

/// A UTF-8 byte boundary within a paragraph. Edits to that paragraph can move it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub block: BlockId,
    pub byte: usize,
}

/// Character formatting that can be mixed within a paragraph.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<Arc<str>>,
    /// Font size in half points, inherited from the paragraph when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<Arc<str>>,
}

fn is_false(value: &bool) -> bool {
    !value
}

/// A character formatting command.
#[derive(Clone, Copy, Debug)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
}

impl Mark {
    /// Whether the given style sets this mark.
    pub fn is_set(self, style: &Style) -> bool {
        match self {
            Self::Bold => style.bold,
            Self::Italic => style.italic,
            Self::Underline => style.underline,
            Self::Strike => style.strike,
        }
    }

    fn set(self, mut style: Style, value: bool) -> Style {
        match self {
            Self::Bold => style.bold = value,
            Self::Italic => style.italic = value,
            Self::Underline => style.underline = value,
            Self::Strike => style.strike = value,
        }
        style
    }
}

/// Paragraph styles supported by the editor.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Body,
    Heading1,
    Heading2,
    Heading3,
    Title,
}

impl Kind {
    pub fn default_size(self) -> u16 {
        match self {
            Self::Body => 26,
            Self::Heading1 => 54,
            Self::Heading2 => 39,
            Self::Heading3 => 32,
            Self::Title => 64,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum List {
    #[default]
    None,
    Bullet,
    Numbered,
    Checklist,
    Checked,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ParagraphFormat {
    pub alignment: Alignment,
    pub list: List,
    /// Indentation measured in typographic points.
    pub indent: u16,
    /// Font size in half points. Zero uses the paragraph style's default.
    pub size: u16,
    /// Line spacing as a percentage of the default line height.
    pub spacing: u16,
    /// Explicit paragraph spacing in twentieths of a point (Word twips).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after: Option<u16>,
    /// Fixed baseline distance in twips when supplied by an imported document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<u16>,
    pub page_break: bool,
}

impl Default for ParagraphFormat {
    fn default() -> Self {
        Self {
            alignment: Alignment::Left,
            list: List::None,
            indent: 0,
            size: 0,
            spacing: 100,
            space_before: None,
            space_after: None,
            line_height: None,
            page_break: false,
        }
    }
}

impl ParagraphFormat {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageType {
    Png,
    Jpeg,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    pub format: ImageType,
    /// Base64-encoded image file.
    pub data: Arc<str>,
    pub width: u32,
    pub height: u32,
    pub alt: String,
    /// Display width in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_width: Option<u16>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Run {
    end: usize,
    style: Style,
}

/// Text and contiguous style runs. Newlines are represented by block boundaries.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Paragraph {
    id: BlockId,
    kind: Kind,
    text: String,
    runs: Vec<Run>,
    #[serde(default, skip_serializing_if = "ParagraphFormat::is_default")]
    format: ParagraphFormat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    picture: Option<Picture>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    comments: Vec<String>,
}

impl Paragraph {
    /// Creates a paragraph from pieces that contain no line breaks.
    pub fn new(kind: Kind, pieces: &[(&str, Style)]) -> Result<Self, DocumentError> {
        let mut paragraph = Self::with_id(Uuid::new_v4(), kind);
        for (text, style) in pieces {
            if text.contains(['\r', '\n']) {
                return Err(DocumentError::LineBreak);
            }
            paragraph.append(text, style.clone());
        }
        Ok(paragraph)
    }

    fn with_id(id: BlockId, kind: Kind) -> Self {
        Self {
            id,
            kind,
            text: String::new(),
            runs: Vec::new(),
            format: ParagraphFormat::default(),
            picture: None,
            comments: Vec::new(),
        }
    }

    pub fn with_format(mut self, format: ParagraphFormat) -> Self {
        self.format = format;
        self
    }

    pub fn with_picture(mut self, picture: Picture) -> Self {
        self.picture = Some(picture);
        self
    }

    pub fn with_comments(mut self, comments: Vec<String>) -> Self {
        self.comments = comments;
        self
    }

    pub fn id(&self) -> BlockId {
        self.id
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn format(&self) -> ParagraphFormat {
        self.format
    }

    pub fn picture(&self) -> Option<&Picture> {
        self.picture.as_ref()
    }

    pub fn comments(&self) -> &[String] {
        &self.comments
    }

    pub fn link_at(&self, byte: usize) -> Option<&str> {
        let index = self.runs.partition_point(|run| run.end <= byte);
        self.runs.get(index)?.style.link.as_deref()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Iterates over consecutive, nonempty UTF-8 slices and their styles.
    pub fn runs(&self) -> impl Iterator<Item = (&str, Style)> {
        self.run_ranges()
            .map(|(range, style)| (&self.text[range], style.clone()))
    }

    fn empty_copy(&self) -> Self {
        Self {
            id: self.id,
            kind: self.kind,
            text: String::new(),
            runs: Vec::new(),
            format: self.format,
            picture: self.picture.clone(),
            comments: self.comments.clone(),
        }
    }

    pub fn position(&self, byte: usize) -> Position {
        Position {
            block: self.id,
            byte,
        }
    }

    /// Rounds a hit-test position down to a grapheme boundary.
    pub fn grapheme_floor(&self, byte: usize) -> usize {
        let byte = self.text.floor_char_boundary(byte);
        let mut cursor = GraphemeCursor::new(byte, self.text.len(), true);
        if cursor.is_boundary(&self.text, 0) == Ok(true) {
            byte
        } else {
            cursor
                .prev_boundary(&self.text, 0)
                .ok()
                .flatten()
                .unwrap_or(0)
        }
    }

    fn grapheme_ceil(&self, byte: usize) -> usize {
        let mut cursor = GraphemeCursor::new(byte, self.text.len(), true);
        if cursor.is_boundary(&self.text, 0) == Ok(true) {
            byte
        } else {
            cursor
                .next_boundary(&self.text, 0)
                .ok()
                .flatten()
                .unwrap_or(self.text.len())
        }
    }

    fn run_ranges(&self) -> impl Iterator<Item = (Range<usize>, &Style)> + '_ {
        self.runs.iter().scan(0, |start, run| {
            let range = *start..run.end;
            *start = run.end;
            Some((range, &run.style))
        })
    }

    fn style_at(&self, byte: usize) -> Style {
        let index = self.runs.partition_point(|run| run.end < byte);
        self.runs
            .get(index)
            .map_or_else(Style::default, |run| run.style.clone())
    }

    fn append(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        self.text.push_str(text);
        if let Some(run) = self.runs.last_mut().filter(|run| run.style == style) {
            run.end = self.text.len();
        } else {
            self.runs.push(Run {
                end: self.text.len(),
                style,
            });
        }
    }

    fn slice(&self, range: Range<usize>) -> impl Iterator<Item = (&str, &Style)> {
        self.run_ranges().filter_map(move |(run, style)| {
            let start = run.start.max(range.start);
            let end = run.end.min(range.end);
            (start < end).then(|| (&self.text[start..end], style))
        })
    }

    fn append_slice(&mut self, other: &Self, range: Range<usize>) {
        for (text, style) in other.slice(range) {
            self.append(text, style.clone());
        }
    }

    fn validate(&self) -> Result<(), DocumentError> {
        if self.text.contains(['\r', '\n']) {
            return Err(DocumentError::LineBreak);
        }
        if self.format.indent > 300
            || (self.format.size != 0 && !(12..=192).contains(&self.format.size))
            || !(60..=400).contains(&self.format.spacing)
            || self
                .format
                .line_height
                .is_some_and(|v| !(20..=14400).contains(&v))
            || self.format.space_before.is_some_and(|v| v > 14400)
            || self.format.space_after.is_some_and(|v| v > 14400)
            || self.picture.as_ref().is_some_and(|picture| {
                picture.width == 0
                    || picture.height == 0
                    || picture.width as u64 * picture.height as u64 > 20_000_000
                    || picture.data.len() > 12 * 1024 * 1024
                    || picture
                        .display_width
                        .is_some_and(|width| !(12..=540).contains(&width))
            })
            || self.comments.len() > 200
            || self.comments.iter().any(|comment| comment.len() > 8192)
        {
            return Err(DocumentError::InvalidFormatting);
        }
        let mut start = 0;
        let mut last_style = None;
        for run in &self.runs {
            if run.end <= start
                || !self.text.is_char_boundary(run.end)
                || last_style == Some(&run.style)
            {
                return Err(DocumentError::InvalidRuns);
            }
            if run
                .style
                .size
                .is_some_and(|size| !(12..=192).contains(&size))
                || run.style.color.is_some_and(|color| color > 0xffffff)
                || run.style.highlight.is_some_and(|color| color > 0xffffff)
            {
                return Err(DocumentError::InvalidFormatting);
            }
            start = run.end;
            last_style = Some(&run.style);
        }
        if start != self.text.len() {
            return Err(DocumentError::InvalidRuns);
        }
        Ok(())
    }
}

/// Physical paper and margins in twentieths of a point.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PageSetup {
    pub width: u16,
    pub height: u16,
    pub left: u16,
    pub right: u16,
    pub top: u16,
    pub bottom: u16,
}
impl Default for PageSetup {
    fn default() -> Self {
        Self {
            width: 11906,
            height: 16838,
            left: 1080,
            right: 1080,
            top: 1080,
            bottom: 1080,
        }
    }
}
impl PageSetup {
    pub fn valid(self) -> bool {
        u32::from(self.left) + u32::from(self.right) + 240 < u32::from(self.width)
            && u32::from(self.top) + u32::from(self.bottom) + 240 < u32::from(self.height)
    }
}

/// A local document. Paragraphs are shared by immutable save and layout snapshots.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentLayout {
    page: Option<PageSetup>,
    tabs: Vec<DocumentTab>,
    active_tab: Option<Uuid>,
}

/// The original Word package and the identities assigned to its editable projection.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WordSource {
    pub package: Arc<str>,
    pub paragraphs: Vec<BlockId>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "DecodedDocument")]
pub struct Document {
    #[serde(skip_serializing_if = "Option::is_none")]
    word_source: Option<Arc<WordSource>>,
    blocks: Vec<Arc<Paragraph>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page: Option<PageSetup>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tabs: Vec<DocumentTab>,
    #[serde(skip_serializing_if = "Option::is_none")]
    active_tab: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecodedDocument {
    #[serde(default)]
    word_source: Option<Arc<WordSource>>,
    blocks: Vec<Arc<Paragraph>>,
    #[serde(default)]
    page: Option<PageSetup>,
    #[serde(default)]
    tabs: Vec<DocumentTab>,
    #[serde(default)]
    active_tab: Option<Uuid>,
}

impl TryFrom<DecodedDocument> for Document {
    type Error = DocumentError;

    fn try_from(value: DecodedDocument) -> Result<Self, Self::Error> {
        let document = Self {
            word_source: value.word_source,
            blocks: value.blocks,
            page: value.page,
            tabs: value.tabs,
            active_tab: value.active_tab,
        };
        document.validate()?;
        Ok(document)
    }
}

#[derive(Debug, Error)]
pub enum DocumentError {
    #[error("a document needs at least one paragraph")]
    Empty,
    #[error("paragraphs must have unique, nonzero IDs")]
    DuplicateId,
    #[error("a paragraph contains a line break")]
    LineBreak,
    #[error("paragraph has invalid style boundaries")]
    InvalidRuns,
    #[error("paragraph has invalid formatting or an oversized attachment")]
    InvalidFormatting,
    #[error("invalid document tab name, identity or paragraph boundary")]
    InvalidTabs,
}

impl Document {
    /// Builds a document from valid paragraphs.
    pub fn new(blocks: Vec<Paragraph>) -> Result<Self, DocumentError> {
        let document = Self {
            word_source: None,
            blocks: blocks.into_iter().map(Arc::new).collect(),
            page: None,
            tabs: Vec::new(),
            active_tab: None,
        };
        document.validate()?;
        Ok(document)
    }

    /// Imports plain text, normalizing CRLF and CR and preserving empty paragraphs.
    pub fn from_text(text: &str) -> Self {
        let blocks = normalize_lines(text)
            .split('\n')
            .map(|line| {
                let mut paragraph = Paragraph::with_id(Uuid::new_v4(), Kind::Body);
                paragraph.append(line, Style::default());
                Arc::new(paragraph)
            })
            .collect();
        Self {
            word_source: None,
            blocks,
            page: None,
            tabs: Vec::new(),
            active_tab: None,
        }
    }

    pub fn layout(&self) -> DocumentLayout {
        DocumentLayout {
            page: self.page,
            tabs: self.tabs.clone(),
            active_tab: self.active_tab,
        }
    }

    pub fn from_parts(
        blocks: Vec<Arc<Paragraph>>,
        layout: DocumentLayout,
        word_source: Option<Arc<WordSource>>,
    ) -> Result<Self, DocumentError> {
        let document = Self {
            blocks,
            page: layout.page,
            tabs: layout.tabs,
            active_tab: layout.active_tab,
            word_source,
        };
        document.validate()?;
        Ok(document)
    }

    pub fn shared_word_source(&self) -> Option<&Arc<WordSource>> {
        self.word_source.as_ref()
    }

    pub fn word_source(&self) -> Option<&WordSource> {
        self.word_source.as_deref()
    }

    pub fn set_word_source(&mut self, source: Option<Arc<WordSource>>) {
        self.word_source = source;
    }

    pub fn page_setup(&self) -> Option<PageSetup> {
        self.page
    }

    pub fn with_page_setup(mut self, page: PageSetup) -> Self {
        if page.valid() {
            self.page = Some(page);
        }
        self
    }

    pub fn blocks(&self) -> &[Arc<Paragraph>] {
        &self.blocks
    }

    pub fn block_index(&self, id: BlockId) -> Option<usize> {
        self.blocks.iter().position(|block| block.id == id)
    }

    pub fn start(&self) -> Position {
        self.blocks[0].position(0)
    }

    pub fn end(&self) -> Position {
        let last = &self.blocks[self.blocks.len() - 1];
        last.position(last.text.len())
    }

    /// Checks the persisted schema invariants before using a decoded document.
    pub fn validate(&self) -> Result<(), DocumentError> {
        if self.page.is_some_and(|p| !p.valid()) {
            return Err(DocumentError::InvalidFormatting);
        }
        if self.blocks.is_empty() {
            return Err(DocumentError::Empty);
        }
        let mut ids = HashSet::with_capacity(self.blocks.len());
        for block in &self.blocks {
            if block.id.is_nil() || !ids.insert(block.id) {
                return Err(DocumentError::DuplicateId);
            }
            block.validate()?;
        }
        if let Some(source) = self.word_source()
            && (source.package.is_empty()
                || source.package.len() > (128_usize << 20).div_ceil(3) * 4
                || source.paragraphs.is_empty()
                || source.paragraphs.len() > 1_000_000)
        {
            return Err(DocumentError::InvalidFormatting);
        }
        self.validate_tabs()
    }

    pub fn plain_text(&self) -> String {
        self.blocks
            .iter()
            .map(|p| p.text())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn index_of(&self, pos: Position) -> Option<usize> {
        let index = self.block_index(pos.block)?;
        self.blocks[index]
            .text
            .is_char_boundary(pos.byte)
            .then_some(index)
    }
}

fn normalize_lines(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n").into()
    } else {
        text.into()
    }
}
