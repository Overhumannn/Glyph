use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use glyph_document::{Alignment, Document, Kind, PageSetup, Paragraph, ParagraphFormat, Style};
use hayro_cmap::BfString;
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, Paint, SoftMask, TransformExt,
    font::{Glyph, GlyphRun, OutlineFontData},
    interpret_page,
    kurbo::{BezPath, Point, Rect},
};
use hayro_syntax::{Pdf, object::Dict};

use crate::{FormatError, TEXT_LIMIT};

pub fn import_pdf_text(bytes: &[u8]) -> Result<Document, FormatError> {
    if bytes.len() as u64 > crate::FILE_LIMIT {
        return Err(FormatError::TooLarge);
    }
    let pdf = Pdf::new(bytes.to_vec()).map_err(|_| FormatError::Invalid("PDF text layer"))?;
    from_pdf(&pdf)
}

pub(super) fn from_pdf(pdf: &Pdf) -> Result<Document, FormatError> {
    from_pages(pdf, usize::MAX)
}

pub(super) fn from_pages(pdf: &Pdf, limit: usize) -> Result<Document, FormatError> {
    catch_unwind(AssertUnwindSafe(|| extract(pdf, limit)))
        .map_err(|_| FormatError::Invalid("PDF text layer"))?
}

fn extract(pdf: &Pdf, limit: usize) -> Result<Document, FormatError> {
    let cache = InterpreterCache::new();
    let mut blocks = Vec::new();
    let mut remaining = TEXT_LIMIT as usize;
    let mut setup = None;
    let mut any_text = false;
    for page in pdf.pages().iter().take(limit) {
        let (w, h) = page.render_dimensions();
        let mut context = Context::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0., 0., w.into(), h.into()),
            &cache,
            pdf.xref(),
            InterpreterSettings::default(),
        );
        let mut reader = TextLayer {
            budget: remaining,
            ..Default::default()
        };
        interpret_page(page, &mut context, &mut reader);
        if reader.overflow {
            return Err(FormatError::TooLarge);
        }
        remaining = reader.budget;
        let old_len = blocks.len();
        let first_x = reader
            .lines
            .iter()
            .filter(|l| !l.runs.is_empty())
            .map(|l| l.first.x)
            .reduce(f64::min);
        reader.append_page(f64::from(w), &mut blocks)?;
        if blocks.len() == old_len {
            blocks.push(
                Paragraph::new(Kind::Body, &[])?.with_format(ParagraphFormat {
                    page_break: old_len > 0,
                    ..Default::default()
                }),
            );
        } else {
            any_text = true;
            if setup.is_none() {
                let inset = first_x
                    .unwrap_or(54.)
                    .max(0.)
                    .min(f64::from(w.min(h)) * 0.22);
                let twips = |n: f64| (n * 20.).round().clamp(0., 65535.) as u16;
                setup = Some(PageSetup {
                    width: twips(w.into()),
                    height: twips(h.into()),
                    left: twips(inset),
                    right: twips(inset),
                    top: twips(inset),
                    bottom: twips(inset),
                });
            }
        }
    }
    if !any_text {
        return Err(FormatError::NoPdfText);
    }
    Ok(Document::new(blocks)?.with_page_setup(setup.unwrap_or_default()))
}

#[derive(Clone, Copy, PartialEq)]
struct Group {
    id: usize,
    kind: Kind,
}

#[derive(Clone, Copy)]
struct Position {
    x: f64,
    y: f64,
    end: f64,
    angle: f64,
    size: f64,
}

struct Line {
    group: Option<Group>,
    first: Position,
    last: Position,
    runs: Vec<(String, Style)>,
}

fn append(runs: &mut Vec<(String, Style)>, text: &str, style: &Style) {
    if let Some((part, current)) = runs.last_mut()
        && current == style
    {
        part.push_str(text);
    } else {
        runs.push((text.to_owned(), style.clone()));
    }
}

#[derive(Default)]
struct TextLayer {
    lines: Vec<Line>,
    fonts: HashMap<u128, Style>,
    scopes: Vec<Option<Group>>,
    group: Option<Group>,
    next_group: usize,
    budget: usize,
    overflow: bool,
    last_paint: Option<(f64, f64, u32, usize)>,
}

impl Device<'_> for TextLayer {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn pop_clip(&mut self) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}
    fn pop_transparency_group(&mut self) {}

    fn begin_marked_content(&mut self, tag: &[u8], _: Option<&Dict<'_>>) {
        self.scopes.push(self.group);
        let kind = match tag {
            b"H1" | b"H" => Kind::Heading1,
            b"H2" => Kind::Heading2,
            b"H3" | b"H4" | b"H5" | b"H6" => Kind::Heading3,
            b"P" | b"LI" | b"TD" | b"TH" | b"Caption" => Kind::Body,
            _ => return,
        };
        self.next_group += 1;
        self.group = Some(Group {
            id: self.next_group,
            kind,
        });
    }

    fn end_marked_content(&mut self) {
        self.group = self.scopes.pop().flatten();
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, mode: &DrawMode) {
        let Some(first) = run.glyphs().first() else {
            return;
        };
        let origin = (props.transform * first.transform()) * Point::ZERO;
        let key = (origin.x, origin.y, first.char_code(), run.glyphs().len());
        // Fill-and-stroke paints the very same run twice.
        if matches!(mode, DrawMode::Stroke(_)) && self.last_paint == Some(key) {
            return;
        }
        self.last_paint = Some(key);
        let color = match props.paint {
            Paint::Color(color) => {
                let [r, g, b, _] = color.to_rgba().to_rgba8();
                Some(u32::from_be_bytes([0, r, g, b]))
            }
            _ => None,
        };
        for glyph in run.glyphs() {
            if self.overflow {
                return;
            }
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => "�".into(),
            };
            let Some(budget) = self.budget.checked_sub(text.len()) else {
                self.overflow = true;
                return;
            };
            self.budget = budget;
            if text.is_empty() || text.chars().any(|c| c.is_control() && !c.is_whitespace()) {
                continue;
            }
            let [a, b, c, d, tx, ty] = (props.transform * glyph.transform()).as_coeffs();
            let units = a.hypot(b);
            let size = c.hypot(d) * 1000.;
            if !size.is_finite()
                || !tx.is_finite()
                || !ty.is_finite()
                || units <= 0.
                || !units.is_finite()
            {
                continue;
            }
            let (advance, mut style) = match &**glyph {
                Glyph::Outline(g) => (
                    g.advance_width(),
                    g.font_data()
                        .map(|font| {
                            self.fonts
                                .entry(font.cache_key)
                                .or_insert_with(|| font_style(&font))
                                .clone()
                        })
                        .unwrap_or_default(),
                ),
                Glyph::Type3(g) => (g.advance_width(), Style::default()),
            };
            let (ux, uy) = (a / units, b / units);
            let x = tx * ux + ty * uy;
            let pos = Position {
                x,
                y: ty * ux - tx * uy,
                end: x + f64::from(advance.unwrap_or(500.)) * units,
                angle: b.atan2(a),
                size,
            };
            style.size = Some((size * 2.).round().clamp(12., 192.) as u16);
            style.color = color.filter(|v| *v != 0);
            self.add_glyph(pos, &text, style);
        }
    }
}

fn font_style(font: &OutlineFontData) -> Style {
    let name = font.postscript_name.as_deref().unwrap_or("");
    let name = name.rsplit('+').next().unwrap_or(name);
    let family = name
        .split('-')
        .next()
        .unwrap_or("")
        .trim_end_matches("PSMT")
        .trim_end_matches("MT")
        .trim_end_matches("PS");
    let family = match family {
        "TimesNewRoman" => "Times New Roman",
        "CourierNew" => "Courier New",
        name => name,
    };
    let lower = name.to_ascii_lowercase();
    Style {
        family: (!family.is_empty() && family.len() <= 100).then(|| Arc::from(family)),
        bold: font.weight.is_some_and(|w| w >= 600) || lower.contains("bold"),
        italic: font.is_italic || lower.contains("italic") || lower.contains("oblique"),
        ..Default::default()
    }
}

impl TextLayer {
    fn add_glyph(&mut self, p: Position, text: &str, style: Style) {
        let same_line = self.lines.last().is_some_and(|line| {
            let last = line.last;
            let em = p.size.max(last.size).max(1.);
            line.group == self.group
                && (last.y - p.y).abs() < em * 0.38
                && (last.angle - p.angle).abs() < 0.09
                && (p.x - last.end).abs() < em * 3.8
        });
        if !same_line {
            self.lines.push(Line {
                group: self.group,
                first: p,
                last: p,
                runs: Vec::new(),
            });
        }
        let line = self.lines.last_mut().unwrap();
        let previous = line.runs.last().and_then(|(s, _)| s.chars().last());
        if text.chars().all(char::is_whitespace) {
            if previous.is_some_and(|c| !c.is_whitespace()) {
                append(&mut line.runs, " ", &style);
            }
        } else {
            if same_line
                && p.x - line.last.end > p.size * 0.14
                && previous.is_some_and(|c| !c.is_whitespace())
            {
                append(&mut line.runs, " ", &style);
            }
            append(&mut line.runs, text, &style);
        }
        line.last = p;
    }

    fn append_page(mut self, width: f64, blocks: &mut Vec<Paragraph>) -> Result<(), FormatError> {
        self.lines.retain_mut(|line| {
            while let Some((s, _)) = line.runs.last_mut() {
                s.truncate(s.trim_end().len());
                if !s.is_empty() {
                    return true;
                }
                line.runs.pop();
            }
            false
        });
        let left = self
            .lines
            .iter()
            .map(|l| l.first.x)
            .reduce(f64::min)
            .unwrap_or(0.);
        let mut cursor = 0;
        while cursor < self.lines.len() {
            let mut end = cursor + 1;
            while end < self.lines.len() && continues(&self.lines[end - 1], &self.lines[end]) {
                end += 1;
            }
            let lines = &self.lines[cursor..end];
            let first = &lines[0];
            let mut runs: Vec<(String, Style)> = Vec::new();
            for line in lines {
                if let Some((s, _)) = runs.last_mut()
                    && !s.ends_with(['-', '‐', '‑'])
                {
                    s.push(' ');
                }
                for (s, style) in &line.runs {
                    append(&mut runs, s, style);
                }
            }
            let size = first.runs[0].1.size.unwrap_or(26);
            let kind = first.group.map_or(Kind::Body, |g| g.kind);
            let kind = if kind == Kind::Body
                && lines.len() == 1
                && runs.iter().all(|(_, s)| s.bold)
                && runs.iter().map(|(s, _)| s.len()).sum::<usize>() < 120
            {
                Kind::Heading2
            } else {
                kind
            };
            for (_, s) in &mut runs {
                if kind != Kind::Body && s.family.is_none() {
                    s.bold = true;
                }
                if s.size == Some(size) {
                    s.size = None;
                }
            }
            let pieces = runs
                .iter()
                .map(|(s, style)| (s.as_str(), style.clone()))
                .collect::<Vec<_>>();
            let em = f64::from(size) / 2.;
            let leading = if lines.len() > 1 {
                (lines[1].first.y - first.first.y)
                    .abs()
                    .clamp(em * 0.75, em * 3.)
            } else {
                em * 1.3
            };
            let inset = (first.first.x - left).max(0.);
            let center = (first.first.x + first.last.end) * 0.5;
            let centered = lines.len() == 1 && inset > em * 2. && (center - width * 0.5).abs() < em;
            let before = if cursor > 0 {
                ((first.first.y - self.lines[cursor - 1].first.y - leading) * 20.)
                    .round()
                    .clamp(0., 14400.) as u16
            } else {
                0
            };
            let format = ParagraphFormat {
                size,
                alignment: if centered {
                    Alignment::Center
                } else {
                    Alignment::Left
                },
                indent: if centered {
                    0
                } else {
                    inset.round().clamp(0., 300.) as u16
                },
                page_break: cursor == 0 && !blocks.is_empty(),
                space_before: Some(before),
                space_after: Some(0),
                line_height: Some((leading * 20.).round().clamp(20., 14400.) as u16),
                ..Default::default()
            };
            blocks.push(Paragraph::new(kind, &pieces)?.with_format(format));
            cursor = end;
        }
        Ok(())
    }
}

fn continues(previous: &Line, next: &Line) -> bool {
    let a = previous.first;
    let b = next.first;
    if (a.angle - b.angle).abs() > 0.09 || previous.group != next.group {
        return false;
    }
    let dy = b.y - a.y;
    let em = a.size.max(b.size).max(1.);
    if dy < em * 0.45 || dy > em * 2.6 {
        return false;
    }
    if previous.group.is_some() {
        return true;
    }
    (a.x - b.x).abs() < em * 1.3 && dy < em * 1.6 && (a.size - b.size).abs() < em * 0.15
}
