use std::{collections::VecDeque, ops::Range, sync::Arc};

use unicode_segmentation::GraphemeCursor;
use uuid::Uuid;

use crate::{
    Document, DocumentError, Kind, List, Mark, Paragraph, ParagraphFormat, Picture, Position,
    Style, normalize_lines,
};

const MAX_HISTORY: usize = 128;
const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    pub anchor: Position,
    pub head: Position,
}

impl Selection {
    pub fn caret(position: Position) -> Self {
        Self {
            anchor: position,
            head: position,
        }
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Direction {
    Backward,
    Forward,
}

struct Splice {
    index: usize,
    before: Vec<Arc<Paragraph>>,
    after: Vec<Arc<Paragraph>>,
}

struct Transaction {
    changes: Vec<Splice>,
    before: Selection,
    after: Selection,
    before_revision: u64,
    after_revision: u64,
    bytes: usize,
}

/// Applies local transactions and keeps selection and history out of persisted data.
pub struct Editor {
    document: Document,
    selection: Selection,
    typing_style: Option<Style>,
    undo: VecDeque<Transaction>,
    redo: Vec<Transaction>,
    undo_bytes: usize,
    revision: u64,
    next_revision: u64,
    group_has_transaction: Option<bool>,
}

impl Editor {
    /// Opens a validated snapshot with the caret at the start.
    pub fn new(document: Document) -> Result<Self, DocumentError> {
        document.validate()?;
        let selection = Selection::caret(document.start());
        Ok(Self {
            document,
            selection,
            typing_style: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
            undo_bytes: 0,
            revision: 0,
            next_revision: 1,
            group_has_transaction: None,
        })
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// A local revision token. Undo restores the token of the restored state.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// Rejects missing identities or byte offsets inside Unicode scalars.
    pub fn select(&mut self, selection: Selection) -> bool {
        if self.document.index_of(selection.anchor).is_none()
            || self.document.index_of(selection.head).is_none()
        {
            return false;
        }
        self.selection = selection;
        self.typing_style = None;
        true
    }

    pub fn ordered_selection(&self) -> Range<Position> {
        let (start, end, _, _) = self.ordered_positions();
        start..end
    }

    pub fn selected_text(&self) -> String {
        let (start, end, first, last) = self.ordered_positions();
        let mut text = String::new();
        for (index, block) in self
            .document
            .blocks
            .iter()
            .enumerate()
            .take(last + 1)
            .skip(first)
        {
            if index != first {
                text.push('\n');
            }
            text.push_str(
                &block.text[local_range(index, block, start.byte, end.byte, first, last)],
            );
        }
        text
    }

    pub fn active_paragraph(&self) -> &Paragraph {
        &self.document.blocks[self.block_index(self.selection.head)]
    }

    pub fn active_style(&self) -> Style {
        if self.selection.is_empty() {
            return self
                .typing_style
                .clone()
                .unwrap_or_else(|| self.active_paragraph().style_at(self.selection.head.byte));
        }
        let (start, end, first, last) = self.ordered_positions();
        self.document.blocks[first..=last]
            .iter()
            .enumerate()
            .find_map(|(index, block)| {
                block
                    .slice(local_range(
                        first + index,
                        block,
                        start.byte,
                        end.byte,
                        first,
                        last,
                    ))
                    .next()
                    .map(|(_, style)| style.clone())
            })
            .unwrap_or_default()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Batches composition updates into a single undo step.
    pub fn begin_group(&mut self) {
        self.group_has_transaction.get_or_insert(false);
    }

    pub fn end_group(&mut self) {
        self.group_has_transaction = None;
        self.trim_history();
    }

    /// Moves by one grapheme. A paragraph boundary counts as one step.
    pub fn neighbor(&self, direction: Direction) -> Position {
        let pos = self.selection.head;
        let index = self.block_index(pos);
        let blocks = &self.document.blocks;
        let current = &blocks[index];
        match direction {
            Direction::Backward if pos.byte == 0 && index > 0 => {
                let previous = &blocks[index - 1];
                previous.position(previous.text.len())
            }
            Direction::Forward if pos.byte == current.text.len() && index + 1 < blocks.len() => {
                blocks[index + 1].position(0)
            }
            Direction::Backward => {
                let mut cursor = GraphemeCursor::new(pos.byte, current.text.len(), true);
                current.position(
                    cursor
                        .prev_boundary(&current.text, 0)
                        .ok()
                        .flatten()
                        .unwrap_or(0),
                )
            }
            Direction::Forward => {
                let mut cursor = GraphemeCursor::new(pos.byte, current.text.len(), true);
                current.position(
                    cursor
                        .next_boundary(&current.text, 0)
                        .ok()
                        .flatten()
                        .unwrap_or(current.text.len()),
                )
            }
        }
    }

    pub fn move_horizontal(&mut self, direction: Direction, extend: bool) {
        let position = if extend || self.selection.is_empty() {
            self.neighbor(direction)
        } else {
            let range = self.ordered_selection();
            match direction {
                Direction::Backward => range.start,
                Direction::Forward => range.end,
            }
        };
        self.select(Selection {
            anchor: if extend {
                self.selection.anchor
            } else {
                position
            },
            head: position,
        });
    }

    pub fn delete(&mut self, direction: Direction) {
        let before = self.selection;
        if self.selection.is_empty() {
            self.selection.head = self.neighbor(direction);
        }
        self.replace_with_history_selection("", before);
    }

    /// Replaces the selection with plain text using the active typing style.
    /// Returns the inserted range for platform composition and selection APIs.
    pub fn replace(&mut self, text: &str) -> Range<Position> {
        self.replace_with_history_selection(text, self.selection)
    }

    fn replace_with_history_selection(&mut self, text: &str, before: Selection) -> Range<Position> {
        let (start, end, first, last) = self.ordered_positions();
        if start == end && text.is_empty() {
            return start..start;
        }
        let left = &self.document.blocks[first];
        let right = &self.document.blocks[last];
        let style = self
            .typing_style
            .clone()
            .unwrap_or_else(|| left.style_at(start.byte));
        let text = normalize_lines(text);
        let mut parts = text.split('\n');
        let mut block = left.empty_copy();
        block.append_slice(left, 0..start.byte);
        block.append(parts.next().unwrap_or_default(), style.clone());
        let mut replacements = Vec::new();
        for part in parts {
            let previous = block.format;
            replacements.push(Arc::new(block));
            block = Paragraph::with_id(Uuid::new_v4(), Kind::Body);
            if previous.list != List::None {
                block.format = ParagraphFormat {
                    list: if previous.list == List::Checked {
                        List::Checklist
                    } else {
                        previous.list
                    },
                    page_break: false,
                    ..previous
                };
            }
            block.append(part, style.clone());
        }
        let inserted_end = block.position(block.text.len());
        block.append_slice(right, end.byte..right.text.len());
        if first != last && end.byte < right.text.len() {
            if block.picture.is_none() {
                block.picture.clone_from(&right.picture);
            }
            block.comments.extend(
                right
                    .comments
                    .iter()
                    .take(200 - block.comments.len())
                    .cloned(),
            );
        }
        let caret = block.position(block.grapheme_ceil(inserted_end.byte));
        replacements.push(Arc::new(block));
        self.commit(
            first..last + 1,
            replacements,
            before,
            Selection::caret(caret),
        );
        start..inserted_end
    }

    pub fn active_mark(&self, mark: Mark) -> bool {
        let (start, end, first, last) = self.ordered_positions();
        if start == end {
            return mark.is_set(&self.active_style());
        }
        let mut styles = self.document.blocks[first..=last]
            .iter()
            .enumerate()
            .flat_map(|(index, block)| {
                block.slice(local_range(
                    first + index,
                    block,
                    start.byte,
                    end.byte,
                    first,
                    last,
                ))
            });
        styles.next().is_some_and(|(_, style)| mark.is_set(style))
            && styles.all(|(_, style)| mark.is_set(style))
    }

    pub fn toggle_mark(&mut self, mark: Mark) {
        let value = !self.active_mark(mark);
        self.format_text(|style| *style = mark.set(style.clone(), value));
    }

    pub fn format_text(&mut self, update: impl Fn(&mut Style)) {
        let (start, end, first, last) = self.ordered_positions();
        if start == end {
            let mut style = self.active_style();
            update(&mut style);
            self.typing_style = Some(style);
            return;
        }
        let replacements = self.document.blocks[first..=last]
            .iter()
            .enumerate()
            .map(|(i, old)| {
                let range = local_range(first + i, old, start.byte, end.byte, first, last);
                if range.is_empty() {
                    return old.clone();
                }
                let mut block = old.empty_copy();
                block.append_slice(old, 0..range.start);
                for (text, style) in old.slice(range.clone()) {
                    let mut style = style.clone();
                    update(&mut style);
                    block.append(text, style);
                }
                block.append_slice(old, range.end..old.text.len());
                Arc::new(block)
            })
            .collect();
        self.commit(
            first..last + 1,
            replacements,
            self.selection,
            self.selection,
        );
    }

    pub fn set_kind(&mut self, kind: Kind) {
        self.edit_paragraphs(|block| {
            if block.kind != kind {
                block.kind = kind;
                block.format.size = 0;
            }
        });
    }

    pub fn format_paragraphs(&mut self, update: impl Fn(&mut ParagraphFormat)) {
        self.edit_paragraphs(|block| {
            update(&mut block.format);
            block.format.indent = block.format.indent.min(300);
            if block.format.size != 0 {
                block.format.size = block.format.size.clamp(12, 192);
            }
            block.format.spacing = block.format.spacing.clamp(60, 400);
        });
    }

    pub fn clear_formatting(&mut self) {
        self.begin_group();
        self.format_text(|style| *style = Style::default());
        self.edit_paragraphs(|block| {
            block.kind = Kind::Body;
            block.format = ParagraphFormat::default();
        });
        self.end_group();
    }

    pub fn set_picture(&mut self, picture: Option<Picture>) {
        self.edit_current(|block| block.picture = picture);
    }

    pub fn insert_picture(&mut self, picture: Picture) {
        if self.active_paragraph().picture().is_none() {
            self.set_picture(Some(picture));
            return;
        }
        let next = self.block_index(self.selection.head) + 1;
        let block = Paragraph::with_id(Uuid::new_v4(), Kind::Body).with_picture(picture);
        let caret = Selection::caret(block.position(0));
        self.commit(next..next, vec![Arc::new(block)], self.selection, caret);
    }

    pub fn add_comment(&mut self, comment: String) {
        self.edit_current(|block| {
            if block.comments.len() < 200 && !comment.trim().is_empty() && comment.len() <= 8192 {
                block.comments.push(comment);
            }
        });
    }

    pub fn remove_comment(&mut self, index: usize) {
        self.edit_current(|block| {
            if index < block.comments.len() {
                block.comments.remove(index);
            }
        });
    }

    fn edit_current(&mut self, update: impl FnOnce(&mut Paragraph)) {
        let index = self.block_index(self.selection.head);
        let mut block = (*self.document.blocks[index]).clone();
        update(&mut block);
        self.commit(
            index..index + 1,
            vec![Arc::new(block)],
            self.selection,
            self.selection,
        );
    }

    fn edit_paragraphs(&mut self, update: impl Fn(&mut Paragraph)) {
        let (_, end, first, last) = self.ordered_positions();
        let last = if last > first && end.byte == 0 {
            last - 1
        } else {
            last
        };
        let replacements = self.document.blocks[first..=last]
            .iter()
            .map(|old| {
                let mut block = (**old).clone();
                update(&mut block);
                if &block == old.as_ref() {
                    old.clone()
                } else {
                    Arc::new(block)
                }
            })
            .collect();
        self.commit(
            first..last + 1,
            replacements,
            self.selection,
            self.selection,
        );
    }

    pub fn undo(&mut self) {
        self.end_group();
        if let Some(transaction) = self.undo.pop_back() {
            for change in transaction.changes.iter().rev() {
                self.document.blocks.splice(
                    change.index..change.index + change.after.len(),
                    change.before.iter().cloned(),
                );
            }
            self.undo_bytes -= transaction.bytes;
            self.revision = transaction.before_revision;
            self.selection = transaction.before;
            self.redo.push(transaction);
            self.typing_style = None;
        }
    }

    pub fn redo(&mut self) {
        self.end_group();
        if let Some(transaction) = self.redo.pop() {
            for change in &transaction.changes {
                self.document.blocks.splice(
                    change.index..change.index + change.before.len(),
                    change.after.iter().cloned(),
                );
            }
            self.revision = transaction.after_revision;
            self.selection = transaction.after;
            self.undo_bytes += transaction.bytes;
            self.undo.push_back(transaction);
            self.trim_history();
            self.typing_style = None;
        }
    }

    fn ordered_positions(&self) -> (Position, Position, usize, usize) {
        let Selection { anchor, head } = self.selection;
        let a = self.block_index(anchor);
        let b = self.block_index(head);
        if (a, anchor.byte) <= (b, head.byte) {
            (anchor, head, a, b)
        } else {
            (head, anchor, b, a)
        }
    }

    fn block_index(&self, pos: Position) -> usize {
        self.document
            .block_index(pos.block)
            .expect("the editor selection must refer to a live block")
    }

    fn commit(
        &mut self,
        range: Range<usize>,
        after: Vec<Arc<Paragraph>>,
        before_selection: Selection,
        after_selection: Selection,
    ) {
        self.selection = after_selection;
        if self.document.blocks[range.clone()] == after {
            if before_selection != after_selection {
                self.record_change(None, 0, self.revision, before_selection, after_selection);
            }
            return;
        }
        let index = range.start;
        let before = self
            .document
            .blocks
            .splice(range, after.iter().cloned())
            .collect::<Vec<_>>();
        let bytes = before
            .iter()
            .chain(&after)
            .map(|block| {
                block.text.len()
                    + block.runs.len() * std::mem::size_of::<crate::Run>()
                    + block.comments.iter().map(String::len).sum::<usize>()
                    + block
                        .picture
                        .as_ref()
                        .map_or(0, |picture| picture.data.len())
                    + std::mem::size_of::<Paragraph>()
            })
            .sum::<usize>();
        let change = Splice {
            index,
            before,
            after,
        };
        let before_revision = self.revision;
        self.revision = self.next_revision;
        self.next_revision += 1;
        self.record_change(
            Some(change),
            bytes,
            before_revision,
            before_selection,
            after_selection,
        );
    }

    fn record_change(
        &mut self,
        change: Option<Splice>,
        bytes: usize,
        before_revision: u64,
        before_selection: Selection,
        after_selection: Selection,
    ) {
        self.redo.clear();
        self.undo_bytes += bytes;
        if self.group_has_transaction == Some(true)
            && let Some(last) = self.undo.back_mut()
        {
            last.changes.extend(change);
            last.bytes += bytes;
            last.after = after_selection;
            last.after_revision = self.revision;
        } else {
            self.undo.push_back(Transaction {
                changes: change.into_iter().collect(),
                before: before_selection,
                after: after_selection,
                before_revision,
                after_revision: self.revision,
                bytes,
            });
        }
        if let Some(has_transaction) = &mut self.group_has_transaction {
            *has_transaction = true;
        }
        self.trim_history();
    }

    fn trim_history(&mut self) {
        while self.undo.len() > MAX_HISTORY
            || (self.undo.len() > 1 && self.undo_bytes > MAX_HISTORY_BYTES)
        {
            if let Some(oldest) = self.undo.pop_front() {
                self.undo_bytes -= oldest.bytes;
            }
        }
    }
}

fn local_range(
    index: usize,
    block: &Paragraph,
    start: usize,
    end: usize,
    first: usize,
    last: usize,
) -> Range<usize> {
    let start = if index == first { start } else { 0 };
    let end = if index == last { end } else { block.text.len() };
    start..end
}
