use std::{collections::HashMap, io::Write, ops::Range, path::Path};

use glyph_document::{Alignment, Document, ImageType, Kind, List, Picture, Style};
use krilla::{
    Document as Output,
    action::LinkAction,
    annotation::{Annotation, LinkAnnotation, Target},
    color::rgb,
    geom::{PathBuilder, Point, Rect, Size, Transform},
    image::Image,
    num::NormalizedF32,
    page::PageSettings,
    paint::Fill,
    surface::Surface,
    text::{Font, GlyphId, KrillaGlyph},
};
use parley::{
    Alignment as TextAlign, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight,
    Layout, LayoutContext, Line, LineHeight, PositionedLayoutItem, StyleProperty,
};

use crate::{FormatError, Pdf, image_bytes, web_link, write_export};

const EXPORT_ERROR: FormatError = FormatError::Export("PDF");

pub fn export_pdf(path: &Path, document: &Document, replace: bool) -> Result<(), FormatError> {
    let bytes = encode(document, false)?;
    write_export(path, replace, |file| {
        file.write_all(&bytes)?;
        Ok(())
    })
}

pub fn layout_pdf(document: &Document) -> Result<Pdf, FormatError> {
    Pdf::open(encode(document, false)?)
}

pub fn document_preview(document: &Document) -> Result<crate::PdfPage, FormatError> {
    let pdf = Pdf::open(encode(document, true)?)?;
    pdf.thumbnail()
}

fn encode(document: &Document, first_page_only: bool) -> Result<Vec<u8>, FormatError> {
    document.validate()?;
    let projected;
    let document = if first_page_only {
        document
    } else {
        projected = document.for_export()?;
        projected.as_ref()
    };
    let mut pdf = Output::new();
    let mut fonts = FontContext::new();
    let mut shaper = LayoutContext::new();
    let mut font_cache = HashMap::new();
    let mut draws = Vec::new();
    let setup = document.page_setup().unwrap_or_default();
    let pt = |twips: u16| f32::from(twips) / 20.;
    let page_size = (pt(setup.width), pt(setup.height));
    let top = pt(setup.top);
    let right = page_size.0 - pt(setup.right);
    let bottom = page_size.1 - pt(setup.bottom);
    let mut y = top;
    let mut count = 0;
    let blocks = document.blocks();
    let blocks = if first_page_only {
        let end = document
            .tabs()
            .get(1)
            .and_then(|tab| blocks.iter().position(|block| block.id() == tab.start))
            .unwrap_or(blocks.len());
        &blocks[..end]
    } else {
        blocks
    };
    let start = if first_page_only {
        let first_content = blocks
            .iter()
            .position(|p| !p.text().trim().is_empty() || p.picture().is_some())
            .unwrap_or(0);
        blocks[..=first_content]
            .iter()
            .rposition(|p| p.format().page_break)
            .unwrap_or(0)
    } else {
        0
    };
    let blocks = &blocks[start..];
    'page: for (index, block) in blocks.iter().enumerate() {
        if first_page_only && y >= bottom {
            break;
        }
        let format = block.format();
        if format.page_break && index > 0 {
            if first_page_only {
                break 'page;
            }
            save_page(&mut pdf, &mut draws, page_size);
            y = top;
        } else if index > 0 {
            let after = blocks[index - 1].format().space_after;
            y += if after.is_some() || format.space_before.is_some() {
                pt(after.unwrap_or(0).max(format.space_before.unwrap_or(0)))
            } else if block.kind() == Kind::Body {
                7.
            } else {
                12.
            };
        }
        let size = f32::from(if format.size == 0 {
            block.kind().default_size()
        } else {
            format.size
        }) / 2.;
        let marker = match format.list {
            List::None => None,
            List::Bullet => Some("•".into()),
            List::Numbered => {
                count += 1;
                Some(format!("{count}."))
            }
            List::Checklist => Some("☐".into()),
            List::Checked => Some("☑".into()),
        };
        if format.list != List::Numbered {
            count = 0;
        }
        let left =
            pt(setup.left) + f32::from(format.indent) + if marker.is_some() { 20. } else { 0. };
        let width = (right - left).max(10.);
        let text = block.text().replace('\t', " ");
        let mut builder = shaper.ranged_builder(&mut fonts, &text, 1., false);
        builder.push_default(StyleProperty::FontFamily(FontFamily::from(
            "Georgia, serif",
        )));
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(StyleProperty::LineHeight(format.line_height.map_or_else(
            || LineHeight::FontSizeRelative(1.35 * f32::from(format.spacing) / 100.),
            |line| LineHeight::Absolute(pt(line)),
        )));
        if block.kind() != Kind::Body {
            builder.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
        }
        let mut styles = vec![Style::default()];
        let mut start = 0;
        for (piece, style) in block.runs() {
            let range = start..start + piece.len();
            start = range.end;
            if let Some(family) = &style.family {
                builder.push(
                    StyleProperty::FontFamily(FontFamily::from(family.as_ref())),
                    range.clone(),
                );
            }
            if style.bold {
                builder.push(StyleProperty::FontWeight(FontWeight::BOLD), range.clone());
            }
            if style.italic {
                builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
            }
            if let Some(size) = style.size {
                builder.push(StyleProperty::FontSize(f32::from(size) / 2.), range.clone());
            }
            builder.push(StyleProperty::Brush(styles.len()), range);
            styles.push(style);
        }
        let mut layout: Layout<usize> = builder.build(&text);
        layout.set_alignment(
            match format.alignment {
                Alignment::Left => TextAlign::Left,
                Alignment::Center => TextAlign::Center,
                Alignment::Right => TextAlign::Right,
                Alignment::Justify => TextAlign::Justify,
            },
            AlignmentOptions::default(),
        );
        layout.break_all_lines(Some(width));
        for (index, line) in layout.lines().enumerate() {
            let line_height = line.metrics().line_height.max(size);
            if y + line_height > bottom && y > top {
                if first_page_only {
                    break 'page;
                }
                save_page(&mut pdf, &mut draws, page_size);
                y = top;
            }
            if index == 0
                && let Some(marker) = &marker
            {
                let mut builder = shaper.ranged_builder(&mut fonts, marker, 1., false);
                builder.push_default(StyleProperty::FontSize(size.min(16.)));
                let mut marker_layout = builder.build(marker);
                marker_layout.break_all_lines(None);
                if let Some(marker_line) = marker_layout.lines().next() {
                    let baseline = y + line.metrics().baseline - line.metrics().block_min_coord;
                    let offset = baseline - marker_line.metrics().baseline;
                    paint_line(
                        marker_line,
                        marker,
                        &styles,
                        Point::from_xy(left - 20., offset),
                        &mut font_cache,
                        &mut draws,
                    )?;
                }
            }
            let origin = Point::from_xy(left, y - line.metrics().block_min_coord);
            paint_line(line, &text, &styles, origin, &mut font_cache, &mut draws)?;
            y += line_height;
        }
        if let Some(picture) = block.picture() {
            let (image, size) = picture_item(picture, right - pt(setup.left), bottom - top)?;
            if y + size.height() + 6. > bottom && y > top {
                if first_page_only {
                    break 'page;
                }
                save_page(&mut pdf, &mut draws, page_size);
                y = top;
            }
            let x = match format.alignment {
                Alignment::Center => (pt(setup.left) + right - size.width()) / 2.,
                Alignment::Right => right - size.width(),
                _ => pt(setup.left),
            };
            draws.push(Draw::Image(image, size, Point::from_xy(x, y + 6.)));
            y += size.height() + 6.;
        }
    }
    save_page(&mut pdf, &mut draws, page_size);
    pdf.finish().map_err(|_| EXPORT_ERROR)
}

struct Text {
    font: Font,
    size: f32,
    point: Point,
    glyphs: Vec<KrillaGlyph>,
    characters: String,
    style: Style,
    width: f32,
}

enum Draw {
    Text(Text),
    Image(Image, Size, Point),
}

fn paint_line(
    line: Line<'_, usize>,
    text: &str,
    styles: &[Style],
    origin: Point,
    cache: &mut HashMap<(u64, u32), Font>,
    draws: &mut Vec<Draw>,
) -> Result<(), FormatError> {
    let mut previous = None;
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut cursor = 0;
    for item in line.items() {
        let PositionedLayoutItem::GlyphRun(item) = item else {
            continue;
        };
        let run = item.run();
        if previous != Some(run.index()) {
            previous = Some(run.index());
            cursor = 0;
            ranges.clear();
            for cluster in run.visual_clusters() {
                let range = cluster.text_range();
                let count = cluster.glyphs().count();
                if count == 0 {
                    if let Some(previous) = ranges.last_mut()
                        && previous.end == range.start
                    {
                        previous.end = range.end;
                    }
                } else {
                    ranges.extend(std::iter::repeat_n(range, count));
                }
            }
        }
        let data = run.font();
        let key = (data.data.id(), data.index);
        let font = if let Some(font) = cache.get(&key) {
            font.clone()
        } else {
            let font =
                Font::new(data.data.data().to_vec().into(), data.index).ok_or(EXPORT_ERROR)?;
            cache.insert(key, font.clone());
            font
        };
        let size = run.font_size();
        let glyphs = item.glyphs().collect::<Vec<_>>();
        let section = ranges.get(cursor..cursor + glyphs.len());
        cursor += glyphs.len();
        let range = section
            .and_then(|section| {
                Some(
                    section.iter().map(|range| range.start).min()?
                        ..section.iter().map(|range| range.end).max()?,
                )
            })
            .unwrap_or_else(|| run.text_range());
        let characters = text.get(range.clone()).ok_or(EXPORT_ERROR)?.to_owned();
        let glyphs = glyphs
            .into_iter()
            .enumerate()
            .map(|(index, glyph)| {
                let source = section
                    .and_then(|section| section.get(index))
                    .map_or(0..characters.len(), |source| {
                        (source.start - range.start)..(source.end - range.start)
                    });
                KrillaGlyph::new(
                    GlyphId::new(glyph.id),
                    glyph.advance / size,
                    glyph.x / size,
                    -glyph.y / size,
                    0.,
                    source,
                    None,
                )
            })
            .collect();
        draws.push(Draw::Text(Text {
            font,
            size,
            glyphs,
            characters,
            style: styles[item.style().brush].clone(),
            point: Point::from_xy(origin.x + item.offset(), origin.y + item.baseline()),
            width: item.advance(),
        }));
    }
    Ok(())
}

fn save_page(pdf: &mut Output, draws: &mut Vec<Draw>, size: (f32, f32)) {
    let mut page = pdf.start_page_with(PageSettings::from_wh(size.0, size.1).unwrap());
    let mut surface = page.surface();
    let mut links = Vec::new();
    for draw in draws.drain(..) {
        match draw {
            Draw::Image(image, size, point) => {
                surface.push_transform(&Transform::from_translate(point.x, point.y));
                surface.draw_image(image, size);
                surface.pop();
            }
            Draw::Text(text) => {
                let x = text.point.x;
                let base = text.point.y;
                let color = text.style.color.unwrap_or(if text.style.link.is_some() {
                    0x4333ba
                } else {
                    0x171422
                });
                if let Some(highlight) = text.style.highlight {
                    rectangle(
                        &mut surface,
                        x,
                        base - text.size,
                        text.width,
                        text.size * 1.2,
                        highlight,
                    );
                }
                set_fill(&mut surface, color);
                surface.draw_glyphs(
                    text.point,
                    &text.glyphs,
                    text.font,
                    &text.characters,
                    text.size,
                    false,
                );
                if text.style.underline || text.style.link.is_some() {
                    rectangle(&mut surface, x, base + 1., text.width, 0.7, color);
                }
                if text.style.strike {
                    rectangle(
                        &mut surface,
                        x,
                        base - text.size * 0.3,
                        text.width,
                        0.7,
                        color,
                    );
                }
                if let Some(link) = text.style.link.filter(|link| web_link(link))
                    && let Some(bounds) =
                        Rect::from_xywh(x, base - text.size, text.width, text.size * 1.2)
                {
                    let target = Target::Action(LinkAction::new(link.to_string()).into());
                    links.push(Annotation::new_link(
                        LinkAnnotation::new(bounds, target),
                        None,
                    ));
                }
            }
        }
    }
    surface.finish();
    for link in links {
        page.add_annotation(link);
    }
    page.finish();
}

fn set_fill(surface: &mut Surface<'_>, color: u32) {
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new((color >> 16) as u8, (color >> 8) as u8, color as u8).into(),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    }));
}

fn rectangle(surface: &mut Surface<'_>, x: f32, y: f32, width: f32, height: f32, color: u32) {
    if let Some(rect) = Rect::from_xywh(x, y, width, height) {
        let mut path = PathBuilder::new();
        path.push_rect(rect);
        if let Some(path) = path.finish() {
            set_fill(surface, color);
            surface.draw_path(&path);
        }
    }
}

fn picture_item(
    picture: &Picture,
    available_width: f32,
    available_height: f32,
) -> Result<(Image, Size), FormatError> {
    let bytes = image_bytes(picture)?.into();
    let image = match picture.format {
        ImageType::Png => Image::from_png(bytes, true),
        ImageType::Jpeg => Image::from_jpeg(bytes, true),
    }
    .map_err(|_| EXPORT_ERROR)?;
    let width = picture.width as f32;
    let height = picture.height as f32;
    let scale = picture
        .display_width
        .map_or(0.75, |points| f32::from(points) / width)
        .min(available_width / width)
        .min((available_height - 6.) / height);
    let size = Size::from_wh(width * scale, height * scale).ok_or(EXPORT_ERROR)?;
    Ok((image, size))
}
