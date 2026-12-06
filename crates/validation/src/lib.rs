//! Experiments for choosing a layout and collaboration pipeline for Glyph.

use glyph_document::{Kind, Paragraph};
use parley::{FontContext, FontStyle, FontWeight, Layout, LayoutContext, StyleProperty};

/// Builds a Parley layout directly from Glyph's UTF-8 style runs.
/// The desktop prototype shapes and paints its own interactive layout with GPUI.
pub fn shape(
    fonts: &mut FontContext,
    scratch: &mut LayoutContext<()>,
    block: &Paragraph,
    width: f32,
) -> Layout<()> {
    let size = match block.kind() {
        Kind::Body => 17.0,
        Kind::Heading1 => 43.0,
        Kind::Heading2 => 25.0,
        Kind::Heading3 => 21.0,
        Kind::Title => 43.0,
    };
    let mut builder = scratch.ranged_builder(fonts, block.text(), 1.0, true);
    builder.push_default(StyleProperty::FontSize(size));
    if block.kind() != Kind::Body {
        builder.push_default(StyleProperty::FontWeight(FontWeight::BOLD));
    }
    let mut start = 0;
    for (text, style) in block.runs() {
        let end = start + text.len();
        if style.bold {
            builder.push(StyleProperty::FontWeight(FontWeight::BOLD), start..end);
        }
        if style.italic {
            builder.push(StyleProperty::FontStyle(FontStyle::Italic), start..end);
        }
        if style.underline {
            builder.push(StyleProperty::Underline(true), start..end);
        }
        start = end;
    }
    let mut layout = builder.build(block.text());
    layout.break_all_lines(Some(width));
    layout
}
