use std::{collections::HashMap, ops::Range, rc::Rc, sync::Arc};

use glyph_document::{Alignment, BlockId, Document, Kind, List, PageSetup, Paragraph, Position};
use gpui::{
    App, Bounds, Corners, ElementInputHandler, Entity, FontStyle, FontWeight, IntoElement, Pixels,
    Point, RenderImage, ShapedLine, StrikethroughStyle, Styled, TextAlign, TextRun, UnderlineStyle,
    Window, WrappedLine, canvas, fill, font, point, px, rgb, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{Workspace, theme::Theme};

#[derive(Default)]
pub(crate) struct Cache {
    key: Option<(u64, Pixels, PageStyle)>,
    shapes: HashMap<BlockId, Rc<Shape>>,
    images: HashMap<BlockId, ParagraphImage>,
    current: Option<Rc<Layout>>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) struct PageStyle {
    pub(crate) ink: u32,
    pub(crate) paper: u32,
    pub(crate) zoom: u16,
    pub(crate) setup: Option<PageSetup>,
}

pub(crate) struct Layout {
    width: Pixels,
    height: Pixels,
    rows: Vec<Row>,
    index: HashMap<BlockId, usize>,
    pub(crate) words: usize,
    paper: Option<Paper>,
    pages: usize,
}

#[derive(Clone, Copy)]
struct Paper {
    body: Pixels,
    stride: Pixels,
    gap: Pixels,
    left: Pixels,
    width: Pixels,
    top: Pixels,
}

impl Paper {
    fn new(p: PageSetup, zoom: u16) -> Self {
        let dim = |v: u16| px(f32::from(v) * f32::from(zoom) / 1500.);
        let gap = px(20. * f32::from(zoom) / 100.);
        Self {
            body: dim(p.height) - dim(p.top) - dim(p.bottom),
            stride: dim(p.height) + gap,
            gap,
            left: dim(p.left),
            width: dim(p.width),
            top: dim(p.top),
        }
    }
    fn fit(&self, y: &mut Pixels, height: Pixels, page: &mut usize) {
        let start = self.stride * *page;
        if *y > start && *y + height > start + self.body + px(0.5) {
            *page += 1;
            *y = self.stride * *page;
        }
    }
}

struct Row {
    shape: Rc<Shape>,
    top: Pixels,
    picture: Option<(Arc<RenderImage>, Pixels, Pixels)>,
    marker: Option<ShapedLine>,
    page_break: bool,
    // Each entry starts a new physical sheet within this wrapped paragraph.
    continuations: Vec<(usize, Pixels)>,
    picture_top: Pixels,
}

impl Row {
    fn bottom(&self) -> Pixels {
        self.picture.as_ref().map_or_else(
            || self.text_bottom(),
            |(_, _, height)| self.picture_top + *height + px(6.),
        )
    }

    fn text_bottom(&self) -> Pixels {
        self.line_top(self.shape.lines.len() - 1) + self.shape.line_height
    }
    fn line_top(&self, index: usize) -> Pixels {
        let (line, y) = self
            .continuations
            .iter()
            .rev()
            .find(|(n, _)| *n <= index)
            .copied()
            .unwrap_or((0, self.top));
        y + self.shape.line_height * (index - line)
    }
    fn hit_line(&self, y: Pixels) -> usize {
        let mut start = (0, self.top);
        for &(index, top) in &self.continuations {
            if y < top {
                return (start.0 + ((y - start.1) / self.shape.line_height).max(0.) as usize)
                    .min(index - 1);
            }
            start = (index, top);
        }
        (start.0 + ((y - start.1) / self.shape.line_height).max(0.) as usize)
            .min(self.shape.lines.len() - 1)
    }
}

struct ParagraphImage {
    data: Arc<str>,
    frame: Option<Arc<RenderImage>>,
}

struct Shape {
    block: Arc<Paragraph>,
    wrapped: Option<WrappedLine>,
    lines: Vec<VisualLine>,
    line_height: Pixels,
    words: usize,
    indent: Pixels,
    width: Pixels,
    align: TextAlign,
    font_size: Pixels,
}

struct VisualLine {
    bytes: Range<usize>,
    width: Pixels,
    parts: Vec<LinePart>,
}

struct LinePart {
    start: usize,
    left: Pixels,
    line: ShapedLine,
}

pub(crate) fn default_family() -> &'static str {
    if cfg!(target_os = "linux") {
        "DejaVu Serif"
    } else {
        "Georgia"
    }
}

impl Shape {
    fn build(block: Arc<Paragraph>, width: Pixels, palette: PageStyle, window: &Window) -> Self {
        let format = block.format();
        let scale = f32::from(palette.zoom) / 100.;
        let font_size = if format.size == 0 {
            f32::from(block.kind().default_size()) * 2. / 3.
        } else {
            f32::from(format.size) * 2. / 3.
        };
        let base_size = px(font_size * scale);
        let marker = if format.list == List::None { 0. } else { 26. };
        let indent = px((f32::from(format.indent) * 4. / 3. + marker) * scale).min(width * 0.62);
        let width = width - indent;
        let align = match format.alignment {
            Alignment::Center => TextAlign::Center,
            Alignment::Right => TextAlign::Right,
            _ => TextAlign::Left,
        };
        let mut byte = 0;
        let mut sizes: Vec<(Range<usize>, Pixels)> = Vec::new();
        let runs = block
            .runs()
            .map(|(text, style)| {
                let size = style
                    .size
                    .map_or(base_size, |size| px(f32::from(size) * 2. / 3. * scale));
                let end = byte + text.len();
                match sizes.last_mut() {
                    Some((range, previous)) if *previous == size => range.end = end,
                    _ => sizes.push((byte..end, size)),
                }
                byte = end;
                let mut face = font(
                    style
                        .family
                        .as_deref()
                        .unwrap_or_else(|| default_family())
                        .to_owned(),
                );
                if block.kind() != Kind::Body || style.bold {
                    face.weight = FontWeight::BOLD;
                }
                if style.italic {
                    face.style = FontStyle::Italic;
                }
                let background = style.highlight.unwrap_or(palette.paper);
                let color = style
                    .color
                    .or_else(|| style.link.as_ref().map(|_| 0x6850dc));
                let foreground = if color.is_some() || style.highlight.is_some() {
                    legible_ink(color.unwrap_or(palette.ink), background)
                } else {
                    palette.ink
                };
                TextRun {
                    len: text.len(),
                    font: face,
                    color: rgb(foreground).into(),
                    background_color: style.highlight.map(|color| rgb(color).into()),
                    underline: (style.underline || style.link.is_some()).then(|| UnderlineStyle {
                        thickness: px(1.),
                        color: Some(rgb(foreground).into()),
                        wavy: false,
                    }),
                    strikethrough: style.strike.then(|| StrikethroughStyle {
                        thickness: px(1.),
                        color: Some(rgb(foreground).into()),
                    }),
                }
            })
            .collect::<Vec<_>>();
        let font_size = sizes
            .iter()
            .map(|(_, size)| *size)
            .reduce(Pixels::max)
            .unwrap_or(base_size);
        let line_height = format.line_height.map_or_else(
            || font_size * 1.35 * (f32::from(format.spacing) / 100.),
            |twips| px(f32::from(twips) / 15. * scale),
        );
        let mixed_sizes = sizes.len() > 1;
        let wrapped = if block.text().is_empty() || mixed_sizes {
            None
        } else {
            match window.text_system().shape_text(
                block.text().to_owned().into(),
                font_size,
                &runs,
                Some(width),
                None,
            ) {
                Ok(mut lines) => lines.pop(),
                Err(error) => {
                    eprintln!("Could not shape paragraph: {error:#}");
                    None
                }
            }
        };
        let lines = if mixed_sizes {
            mixed_size_lines(block.text(), &runs, &sizes, width, format.alignment, window)
        } else {
            wrapped_lines(
                &block,
                wrapped.as_ref(),
                &runs,
                font_size,
                line_height,
                width,
                window,
            )
        };
        let words = block.text().unicode_words().count();
        Self {
            block,
            wrapped,
            lines,
            line_height,
            words,
            indent,
            width,
            align,
            font_size,
        }
    }
}

fn wrapped_lines(
    block: &Paragraph,
    wrapped: Option<&WrappedLine>,
    runs: &[TextRun],
    font_size: Pixels,
    line_height: Pixels,
    width: Pixels,
    window: &Window,
) -> Vec<VisualLine> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut start_x = px(0.);
    if let Some(wrapped) = wrapped {
        for boundary in wrapped.wrap_boundaries() {
            let glyph = &wrapped.runs()[boundary.run_ix].glyphs[boundary.glyph_ix];
            lines.push(VisualLine {
                bytes: start..glyph.index,
                width: glyph.position.x - start_x,
                parts: Vec::new(),
            });
            start = glyph.index;
            start_x = glyph.position.x;
        }
    }
    let tail_width = wrapped
        .and_then(|line| line.position_for_index(block.text().len(), line_height))
        .map_or(px(0.), |end| end.x);
    lines.push(VisualLine {
        bytes: start..block.text().len(),
        width: tail_width,
        parts: Vec::new(),
    });
    if block.format().alignment == Alignment::Justify {
        let count = lines.len().saturating_sub(1);
        for line in &mut lines[..count] {
            line.justify(block.text(), runs, font_size, width, window);
        }
    }
    lines
}

impl Shape {
    fn line_index(&self, byte: usize) -> usize {
        self.lines
            .partition_point(|line| line.bytes.end < byte)
            .min(self.lines.len() - 1)
    }

    fn x(&self, line: &VisualLine, byte: usize) -> Pixels {
        let x = if !line.parts.is_empty() {
            let i = line
                .parts
                .partition_point(|part| part.start <= byte)
                .saturating_sub(1);
            let part = &line.parts[i];
            part.left
                + part
                    .line
                    .x_for_index((byte - part.start).min(part.line.len()))
        } else if byte == line.bytes.start {
            px(0.)
        } else if byte == line.bytes.end {
            line.width
        } else {
            self.wrapped
                .as_ref()
                .and_then(|wrapped| wrapped.position_for_index(byte, self.line_height))
                .map_or(px(0.), |position| position.x)
        };
        self.indent + self.alignment_offset(line) + x
    }

    fn alignment_offset(&self, line: &VisualLine) -> Pixels {
        match self.align {
            TextAlign::Left => px(0.),
            TextAlign::Center => (self.width - line.width) / 2.,
            TextAlign::Right => self.width - line.width,
        }
    }

    fn hit(&self, line: usize, x: Pixels) -> Position {
        let visual = &self.lines[line];
        let x = x - self.indent - self.alignment_offset(visual);
        if !visual.parts.is_empty() {
            let i = visual
                .parts
                .partition_point(|part| part.left <= x)
                .saturating_sub(1);
            let part = &visual.parts[i];
            let byte = part.start + part.line.closest_index_for_x(x - part.left);
            return self.block.position(self.block.grapheme_floor(byte));
        }
        let p = point(x, self.line_height * line + self.line_height / 2.);
        let byte = self.wrapped.as_ref().map_or(0, |wrapped| {
            match wrapped.closest_index_for_position(p, self.line_height) {
                Ok(byte) | Err(byte) => byte,
            }
        });
        self.block.position(self.block.grapheme_floor(byte))
    }

    fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let origin = point(origin.x + self.indent, origin.y);
        if self.lines.iter().any(|line| !line.parts.is_empty()) {
            for (index, visual) in self.lines.iter().enumerate() {
                let y = origin.y + self.line_height * index;
                let x = origin.x + self.alignment_offset(visual);
                let ascent = visual
                    .parts
                    .iter()
                    .fold(px(0.), |height, part| height.max(part.line.ascent));
                let descent = visual
                    .parts
                    .iter()
                    .fold(px(0.), |height, part| height.max(part.line.descent));
                for part in &visual.parts {
                    let shift = (ascent - descent - part.line.ascent + part.line.descent) / 2.;
                    let p = point(x + part.left, y + shift);
                    let _ = part.line.paint_background(p, self.line_height, window, cx);
                    let _ = part.line.paint(p, self.line_height, window, cx);
                }
            }
            self.paint_unjustified_lines(origin, window, cx);
        } else if let Some(text) = &self.wrapped {
            let _ = text.paint_background(origin, self.line_height, self.align, None, window, cx);
            let _ = text.paint(origin, self.line_height, self.align, None, window, cx);
        }
    }

    fn paint_unjustified_lines(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let Some(text) = &self.wrapped else { return };
        for (index, _) in self
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.parts.is_empty())
        {
            let top = origin.y + self.line_height * index;
            let bounds = Bounds::new(point(origin.x, top), size(self.width, self.line_height));
            let mask = gpui::ContentMask { bounds };
            window.with_content_mask(Some(mask), |window| {
                let _ =
                    text.paint_background(origin, self.line_height, self.align, None, window, cx);
                let _ = text.paint(origin, self.line_height, self.align, None, window, cx);
            });
        }
    }
}

struct MeasuredText {
    start: usize,
    end: usize,
    line: ShapedLine,
}

fn mixed_size_lines(
    text: &str,
    runs: &[TextRun],
    sizes: &[(Range<usize>, Pixels)],
    width: Pixels,
    alignment: Alignment,
    window: &Window,
) -> Vec<VisualLine> {
    let mut offset = 0;
    let runs = runs
        .iter()
        .map(|run| {
            let range = offset..offset + run.len;
            offset = range.end;
            (range, run)
        })
        .collect::<Vec<_>>();
    let shape = |range: Range<usize>, size| {
        let first = runs.partition_point(|(run, _)| run.end <= range.start);
        let styles = runs[first..]
            .iter()
            .take_while(|(run, _)| run.start < range.end)
            .map(|(run, style)| TextRun {
                len: run.end.min(range.end) - run.start.max(range.start),
                ..(*style).clone()
            })
            .collect::<Vec<_>>();
        window
            .text_system()
            .shape_line(text[range].to_owned().into(), size, &styles, None)
    };
    let measured: Vec<_> = sizes
        .iter()
        .map(|(range, size)| MeasuredText {
            start: range.start,
            end: range.end,
            line: shape(range.clone(), *size),
        })
        .collect();
    let ranges = wrap_mixed_text(text, &measured, width);
    let last = ranges.len().saturating_sub(1);
    ranges
        .into_iter()
        .enumerate()
        .map(|(index, range)| {
            let justify = index != last && alignment == Alignment::Justify;
            let mut parts = Vec::new();
            let mut left = px(0.);
            let first = sizes.partition_point(|(size_span, _)| size_span.end <= range.start);
            for (span, size) in sizes[first..]
                .iter()
                .take_while(|(span, _)| span.start < range.end)
            {
                let start = span.start.max(range.start);
                let end = span.end.min(range.end);
                let mut section = start;
                for split in text[start..end]
                    .match_indices(' ')
                    .filter(|_| justify)
                    .map(|(i, _)| start + i + 1)
                    .chain(std::iter::once(end))
                {
                    if section == split {
                        continue;
                    }
                    let line = shape(section..split, *size);
                    let advance = line.width;
                    parts.push(LinePart {
                        start: section,
                        left,
                        line,
                    });
                    left += advance;
                    section = split;
                }
            }
            if justify {
                let gaps = parts
                    .iter()
                    .skip(1)
                    .filter(|part| text.as_bytes()[part.start - 1] == b' ')
                    .count();
                if gaps > 0 && width > left {
                    let stretch = (width - left) / gaps as f32;
                    let mut extra = px(0.);
                    for part in parts.iter_mut().skip(1) {
                        if text.as_bytes()[part.start - 1] == b' ' {
                            extra += stretch;
                        }
                        part.left += extra;
                    }
                    left = width;
                }
            }
            VisualLine {
                bytes: range,
                width: left,
                parts,
            }
        })
        .collect()
}

fn wrap_mixed_text(text: &str, measured: &[MeasuredText], limit: Pixels) -> Vec<Range<usize>> {
    let width = |start: usize, end: usize| {
        let first = measured.partition_point(|part| part.end <= start);
        measured[first..]
            .iter()
            .take_while(|part| part.start < end)
            .fold(px(0.), |width, part| {
                let a = start.max(part.start) - part.start;
                let b = end.min(part.end) - part.start;
                width + (part.line.x_for_index(b) - part.line.x_for_index(a)).abs()
            })
    };
    let mut ranges = Vec::new();
    let mut line_start = 0;
    let mut unit_start = 0;
    let mut used = px(0.);
    for (end, _) in unicode_linebreak::linebreaks(text) {
        let measure = width(unit_start, end);
        if used + measure > limit && unit_start > line_start {
            ranges.push(line_start..unit_start);
            line_start = unit_start;
            used = px(0.);
        }
        if measure > limit {
            for (offset, grapheme) in text[unit_start..end].grapheme_indices(true) {
                let start = unit_start + offset;
                let measure = width(start, start + grapheme.len());
                if used + measure > limit && start > line_start {
                    ranges.push(line_start..start);
                    line_start = start;
                    used = px(0.);
                }
                used += measure;
            }
        } else {
            used += measure;
        }
        unit_start = end;
    }
    ranges.push(line_start..text.len());
    ranges
}

fn legible_ink(color: u32, background: u32) -> u32 {
    let luminance = |color: u32| {
        let linear = |shift: u32| {
            let value = ((color >> shift) & 255) as f32 / 255.;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
    };
    let bg = luminance(background);
    let toward = if bg < 0.18 { 255 } else { 0 };
    for blend in 0..=16 {
        let channel =
            |shift: u32| ((((color >> shift) & 255) * (16 - blend) + toward * blend) / 16) << shift;
        let candidate = channel(16) | channel(8) | channel(0);
        let fg = luminance(candidate);
        if (bg.max(fg) + 0.05) / (bg.min(fg) + 0.05) >= 4.5 {
            return candidate;
        }
    }
    if toward == 255 { 0xffffff } else { 0 }
}

impl VisualLine {
    fn justify(
        &mut self,
        text: &str,
        runs: &[TextRun],
        size: Pixels,
        width: Pixels,
        window: &Window,
    ) {
        let line = &text[self.bytes.clone()];
        let mut parts = Vec::new();
        let mut start = 0;
        for (index, _) in line
            .char_indices()
            .filter(|(_, character)| *character == ' ')
        {
            if index > start {
                parts.push(start..index + 1);
                start = index + 1;
            }
        }
        if start < line.len() {
            parts.push(start..line.len());
        }
        if parts.len() < 2 || width <= self.width {
            return;
        }
        let mut measured = px(0.);
        let mut offset = 0;
        let mut runs = runs.iter();
        let mut run = runs.next();
        for local in parts {
            let start = self.bytes.start + local.start;
            let end = self.bytes.start + local.end;
            let mut styles = Vec::new();
            while let Some(style) = run {
                let limit = offset + style.len;
                if offset < end && limit > start {
                    styles.push(TextRun {
                        len: limit.min(end) - offset.max(start),
                        ..style.clone()
                    });
                }
                if limit > end {
                    break;
                }
                offset = limit;
                run = runs.next();
            }
            let line = window.text_system().shape_line(
                text[start..end].to_owned().into(),
                size,
                &styles,
                None,
            );
            self.parts.push(LinePart {
                start,
                left: measured,
                line,
            });
            measured += self.parts.last().unwrap().line.width;
        }
        let stretch = ((width - measured) / (self.parts.len() - 1) as f32).max(px(0.));
        for (index, part) in self.parts.iter_mut().enumerate() {
            part.left += stretch * index;
        }
    }
}

pub(crate) fn list_marker(list: List, number: usize) -> Option<String> {
    Some(match list {
        List::None => return None,
        List::Bullet => "•".into(),
        List::Numbered => format!("{number}."),
        List::Checklist => "☐".into(),
        List::Checked => "☑".into(),
    })
}

fn paragraph_image(picture: &glyph_document::Picture) -> ParagraphImage {
    let frame = glyph_formats::decode_image(picture).ok().map(|image| {
        let mut bitmap = image.thumbnail(1480, 1480).into_rgba8();
        for pixel in bitmap.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Arc::new(RenderImage::new([image::Frame::new(bitmap)]))
    });
    ParagraphImage {
        data: picture.data.clone(),
        frame,
    }
}

impl Cache {
    pub(crate) fn prepare(
        &mut self,
        document: &Document,
        revision: u64,
        width: Pixels,
        palette: PageStyle,
        window: &Window,
    ) -> Rc<Layout> {
        if self.key == Some((revision, width, palette))
            && let Some(layout) = &self.current
        {
            return layout.clone();
        }
        if self
            .key
            .is_some_and(|(_, old_width, old_palette)| old_width != width || old_palette != palette)
        {
            self.shapes.clear();
        }
        self.key = Some((revision, width, palette));
        let mut y = px(0.);
        let mut words = 0;
        let mut index = HashMap::with_capacity(document.blocks().len());
        let mut number = 0;
        let paper = palette.setup.map(|p| Paper::new(p, palette.zoom));
        let mut page = 0;
        let rows = document
            .blocks()
            .iter()
            .enumerate()
            .map(|(i, block)| {
                index.insert(block.id(), i);
                let shape = self.shapes.entry(block.id()).or_insert_with(|| {
                    Rc::new(Shape::build(block.clone(), width, palette, window))
                });
                if !Arc::ptr_eq(&shape.block, block) {
                    *shape = Rc::new(Shape::build(block.clone(), width, palette, window));
                }
                let format = block.format();
                let page_break = i > 0 && format.page_break;
                let scale = f32::from(palette.zoom) / 100.;
                if i > 0 {
                    let after = document.blocks()[i - 1].format().space_after;
                    y += if page_break {
                        if let Some(p) = paper {
                            page += 1;
                            p.stride * page - y
                        } else {
                            px(49.)
                        }
                    } else if after.is_some() || format.space_before.is_some() {
                        px(
                            f32::from(after.unwrap_or(0).max(format.space_before.unwrap_or(0)))
                                / 15.
                                * scale,
                        )
                    } else if block.kind() == Kind::Body {
                        px(10. * scale)
                    } else {
                        px(24. * scale)
                    };
                }
                number = if format.list == List::Numbered {
                    number + 1
                } else {
                    0
                };
                let marker = list_marker(format.list, number).map(|text| {
                    let run = TextRun {
                        len: text.len(),
                        font: font(".SystemUIFont"),
                        color: rgb(palette.ink).into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    window.text_system().shape_line(
                        text.into(),
                        shape.font_size.min(px(20.)),
                        &[run],
                        None,
                    )
                });
                let picture = block.picture().and_then(|picture| {
                    let cached = self
                        .images
                        .entry(block.id())
                        .or_insert_with(|| paragraph_image(picture));
                    if !Arc::ptr_eq(&cached.data, &picture.data) {
                        *cached = paragraph_image(picture);
                    }
                    let frame = cached.frame.clone()?;
                    let ratio = picture.height as f32 / picture.width as f32;
                    let pixels = picture
                        .display_width
                        .map_or((picture.width as f32).min(560.), |points| {
                            f32::from(points) * 4. / 3.
                        });
                    let width = px(pixels * f32::from(palette.zoom) / 100.)
                        .min(width)
                        .min(px(640.) / ratio);
                    Some((frame, width, width * ratio))
                });
                words += shape.words;
                let mut continuations = Vec::new();
                if let Some(p) = paper {
                    p.fit(&mut y, shape.line_height, &mut page);
                }
                let top = y;
                if let Some(p) = paper {
                    for line in 0..shape.lines.len() {
                        let previous = page;
                        p.fit(&mut y, shape.line_height, &mut page);
                        if previous != page {
                            continuations.push((line, y));
                        }
                        y += shape.line_height;
                    }
                } else {
                    y += shape.line_height * shape.lines.len();
                }
                let mut picture_top = y + px(8.);
                if let (Some(p), Some((_, _, height))) = (paper, &picture) {
                    p.fit(&mut picture_top, *height, &mut page);
                }
                let row = Row {
                    shape: shape.clone(),
                    top,
                    continuations,
                    picture_top,
                    picture,
                    marker,
                    page_break,
                };
                y = row.bottom();
                row
            })
            .collect();
        self.shapes.retain(|id, _| index.contains_key(id));
        self.images.retain(|id, _| {
            index
                .get(id)
                .is_some_and(|&i| document.blocks()[i].picture().is_some())
        });
        let layout = Rc::new(Layout {
            width,
            height: paper.map_or(y, |p| y.max(p.stride * page + p.body)),
            paper,
            pages: page + 1,
            rows,
            index,
            words,
        });
        self.current = Some(layout.clone());
        layout
    }
}

#[derive(Clone)]
pub(crate) struct Frame {
    layout: Rc<Layout>,
    bounds: Bounds<Pixels>,
    viewport: Bounds<Pixels>,
}

impl Frame {
    pub(crate) fn hit(&self, at: Point<Pixels>) -> Position {
        let y = at.y - self.bounds.top();
        let x = at.x - self.bounds.left();
        let idx = self.layout.rows.partition_point(|row| row.bottom() <= y);
        let row = &self.layout.rows[idx.min(self.layout.rows.len() - 1)];
        row.shape.hit(row.hit_line(y), x)
    }

    pub(crate) fn contains(&self, point: Point<Pixels>) -> bool {
        self.viewport.contains(&point) && self.bounds.contains(&point)
    }

    pub(crate) fn checkbox_at(&self, at: Point<Pixels>) -> Option<(Position, List)> {
        let y = at.y - self.bounds.top();
        let x = at.x - self.bounds.left();
        let index = self.layout.rows.partition_point(|row| row.bottom() <= y);
        let row = self.layout.rows.get(index)?;
        let format = row.shape.block.format();
        let marker = row.marker.as_ref()?;
        let left = row.shape.indent - marker.width - px(8.);
        if !matches!(format.list, List::Checklist | List::Checked)
            || y < row.top
            || y >= row.top + row.shape.line_height
            || x < left - px(4.)
            || x > row.shape.indent
        {
            return None;
        }
        let list = if format.list == List::Checked {
            List::Checklist
        } else {
            List::Checked
        };
        Some((row.shape.block.position(0), list))
    }

    pub(crate) fn caret(&self, pos: Position) -> Option<Bounds<Pixels>> {
        let row = &self.layout.rows[*self.layout.index.get(&pos.block)?];
        let ix = row.shape.line_index(pos.byte);
        let line = &row.shape.lines[ix];
        Some(Bounds::new(
            point(
                self.bounds.left() + row.shape.x(line, pos.byte),
                self.bounds.top() + row.line_top(ix),
            ),
            size(px(1.), row.shape.line_height),
        ))
    }

    pub(crate) fn edge(&self, pos: Position, end: bool) -> Option<Position> {
        let row = &self.layout.rows[*self.layout.index.get(&pos.block)?];
        let line = &row.shape.lines[row.shape.line_index(pos.byte)];
        let byte = if end {
            line.bytes.end
        } else {
            line.bytes.start
        };
        Some(
            row.shape
                .block
                .position(row.shape.block.grapheme_floor(byte)),
        )
    }

    pub(crate) fn vertically(&self, pos: Position, down: bool, x: Pixels) -> Option<Position> {
        let block = *self.layout.index.get(&pos.block)?;
        let row = &self.layout.rows[block];
        let line = row.shape.line_index(pos.byte);
        let x = x - self.bounds.left();
        if down && line + 1 < row.shape.lines.len() {
            return Some(row.shape.hit(line + 1, x));
        }
        if !down && line > 0 {
            return Some(row.shape.hit(line - 1, x));
        }
        let next = if down {
            block + 1
        } else {
            block.checked_sub(1)?
        };
        let target = &self.layout.rows.get(next)?.shape;
        Some(target.hit(if down { 0 } else { target.lines.len() - 1 }, x))
    }

    fn for_each_fragment(
        &self,
        row_index: usize,
        selection: &Range<Position>,
        mut paint: impl FnMut(Bounds<Pixels>),
    ) {
        if selection.start == selection.end {
            return;
        }
        let (Some(&first), Some(&last)) = (
            self.layout.index.get(&selection.start.block),
            self.layout.index.get(&selection.end.block),
        ) else {
            return;
        };
        if !(first..=last).contains(&row_index) {
            return;
        }
        let row = &self.layout.rows[row_index];
        let start = if row_index == first {
            selection.start.byte
        } else {
            0
        };
        let end = if row_index == last {
            selection.end.byte
        } else {
            row.shape.block.text().len()
        };
        for (i, line) in row.shape.lines.iter().enumerate() {
            let left = start.max(line.bytes.start);
            let right = end.min(line.bytes.end);
            let paragraph_break = row_index < last && i + 1 == row.shape.lines.len();
            if left < right || (paragraph_break && left == right) {
                let x1 = row.shape.x(line, left);
                let x2 = row.shape.x(line, right);
                let top = self.bounds.top() + row.line_top(i);
                let tail = if paragraph_break { px(5.) } else { px(0.) };
                paint(Bounds::new(
                    point(self.bounds.left() + x1.min(x2), top),
                    size((x1 - x2).abs() + tail, row.shape.line_height),
                ));
            }
        }
    }
}

pub(crate) fn surface(
    view: Entity<Workspace>,
    layout: Rc<Layout>,
    theme: Theme,
) -> impl IntoElement {
    let width = layout.width;
    let height = layout.height;
    let prepaint_view = view.clone();
    canvas(
        move |bounds, window, cx| {
            let frame = Frame {
                layout,
                bounds,
                viewport: window.content_mask().bounds,
            };
            prepaint_view.update(cx, |view, _| {
                if std::mem::take(&mut view.reveal_caret)
                    && let Some(caret) = frame.caret(view.editor.selection().head)
                {
                    let desired_top = frame.viewport.top() + px(20.);
                    let desired_bottom = frame.viewport.bottom() - px(20.);
                    let shift = if std::mem::take(&mut view.align_opening_caret)
                        || caret.top() < desired_top
                    {
                        desired_top - caret.top()
                    } else if caret.bottom() > desired_bottom {
                        desired_bottom - caret.bottom()
                    } else {
                        px(0.)
                    };
                    let old = view.scroll.offset();
                    let new_y = (old.y + shift)
                        .max(-view.scroll.max_offset().height)
                        .min(px(0.));
                    if new_y != old.y {
                        view.scroll.set_offset(point(old.x, new_y));
                        window.on_next_frame(|window, _| window.refresh());
                    }
                }
                view.frame = Some(frame.clone());
            });
            frame
        },
        move |bounds, frame, window, cx| {
            let workspace = view.read(cx);
            #[cfg(all(windows, feature = "perf-probes"))]
            crate::perf::document_painted(workspace.editor.revision());
            let head = workspace.editor.selection().head;
            let selection = workspace.editor.ordered_selection();
            let marked = workspace.marked.clone();
            let focused = workspace.focus.is_focused(window) && window.is_window_active();
            window.handle_input(
                &workspace.focus,
                ElementInputHandler::new(bounds, view.clone()),
                cx,
            );
            let top = frame.viewport.top() - bounds.top();
            let bottom = frame.viewport.bottom() - bounds.top();
            if let Some(p) = frame.layout.paper {
                let first = ((top + p.top) / p.stride).max(0.) as usize;
                let last = (((bottom + p.top) / p.stride).max(0.) as usize + 1)
                    .min(frame.layout.pages - 1);
                for page in first..last {
                    let y = bounds.top() + p.stride * (page + 1) - p.gap - p.top;
                    let x = bounds.left() - p.left - px(1.);
                    window.paint_quad(fill(
                        Bounds::new(point(x, y), size(p.width, p.gap)),
                        rgb(theme.canvas),
                    ));
                    for edge in [y, y + p.gap - px(1.)] {
                        window.paint_quad(fill(
                            Bounds::new(point(x, edge), size(p.width, px(1.))),
                            rgb(theme.line),
                        ));
                    }
                }
            }
            let first = frame.layout.rows.partition_point(|row| row.bottom() < top);
            let last = frame.layout.rows.partition_point(|row| row.top <= bottom);
            for index in first..last {
                let row = &frame.layout.rows[index];
                frame.for_each_fragment(index, &selection, |area| {
                    window.paint_quad(fill(area, rgb(theme.selection)));
                });
                let origin = point(bounds.left(), bounds.top() + row.top);
                if row.continuations.is_empty() {
                    row.shape.paint(origin, window, cx);
                } else {
                    let mut start = (0, row.top);
                    for &(end, next_y) in row
                        .continuations
                        .iter()
                        .chain(std::iter::once(&(row.shape.lines.len(), row.text_bottom())))
                    {
                        let height = row.shape.line_height * (end - start.0);
                        if start.1 + height >= top && start.1 <= bottom {
                            let y = bounds.top() + start.1;
                            let mask = gpui::ContentMask {
                                bounds: Bounds::new(point(origin.x, y), size(width, height)),
                            };
                            window.with_content_mask(Some(mask), |window| {
                                row.shape.paint(
                                    point(origin.x, y - row.shape.line_height * start.0),
                                    window,
                                    cx,
                                )
                            });
                        }
                        start = (end, next_y);
                    }
                }
                if let Some(marker) = &row.marker {
                    let x = origin.x + row.shape.indent - px(8.) - marker.width;
                    let _ = marker.paint(point(x, origin.y), row.shape.line_height, window, cx);
                }
                if row.page_break && frame.layout.paper.is_none() {
                    window.paint_quad(fill(
                        Bounds::new(point(origin.x, origin.y - px(24.)), size(width, px(1.))),
                        rgb(theme.line),
                    ));
                }
                if let Some((image, width, height)) = &row.picture {
                    let left = match row.shape.align {
                        TextAlign::Center => bounds.left() + (frame.layout.width - *width) / 2.,
                        TextAlign::Right => bounds.right() - *width,
                        TextAlign::Left => bounds.left(),
                    };
                    let image_bounds = Bounds::new(
                        point(left, bounds.top() + row.picture_top),
                        size(*width, *height),
                    );
                    let _ = window.paint_image(
                        image_bounds,
                        Corners::default(),
                        image.clone(),
                        0,
                        false,
                    );
                }
                if let Some(mark) = &marked {
                    frame.for_each_fragment(index, mark, |area| {
                        let underline = Bounds::new(
                            point(area.left(), area.bottom() - px(3.)),
                            size(area.size.width, px(1.)),
                        );
                        window.paint_quad(fill(underline, rgb(theme.accent)));
                    });
                }
            }
            if focused
                && selection.start == selection.end
                && let Some(caret) = frame.caret(head)
            {
                let inset = caret.size.height * 0.18;
                window.paint_quad(fill(
                    Bounds::new(
                        point(caret.left(), caret.top() + inset),
                        size(px(1.5), caret.size.height - inset * 2.),
                    ),
                    rgb(theme.accent),
                ));
            }
        },
    )
    .w(width)
    .h(height)
    .flex_shrink_0()
}
