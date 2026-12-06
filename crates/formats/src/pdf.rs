use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use glyph_document::Document;
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::{LoadPdfError, Pdf as SyntaxPdf},
    vello_cpu::color::palette::css::WHITE,
};

use crate::FormatError;

#[derive(Clone)]
pub struct Pdf(Arc<SyntaxPdf>);

pub struct PdfPage {
    pub width: u32,
    pub height: u32,
    /// BGRA pixels, opaque white behind the page.
    pub pixels: Vec<u8>,
}

impl Pdf {
    pub fn open_path(path: &std::path::Path) -> Result<Self, FormatError> {
        Self::open(crate::read_path(path, crate::FILE_LIMIT)?)
    }

    pub fn thumbnail(&self) -> Result<PdfPage, FormatError> {
        self.render_scaled(0, 420.)
    }
    pub(crate) fn open(bytes: Vec<u8>) -> Result<Self, FormatError> {
        let pdf = catch_unwind(AssertUnwindSafe(|| SyntaxPdf::new(bytes)))
            .map_err(|_| FormatError::Invalid("PDF"))?
            .map_err(|error| match error {
                LoadPdfError::Decryption(_) => FormatError::Encrypted,
                LoadPdfError::Invalid => FormatError::Invalid("PDF"),
            })?;
        if pdf.pages().is_empty() {
            return Err(FormatError::Invalid("PDF"));
        }
        Ok(Self(Arc::new(pdf)))
    }

    pub fn page_count(&self) -> usize {
        self.0.pages().len()
    }

    pub fn render(&self, page: usize) -> Result<PdfPage, FormatError> {
        self.render_scaled(page, 1800.)
    }

    fn render_scaled(&self, page: usize, limit: f32) -> Result<PdfPage, FormatError> {
        let page = self.0.pages().get(page).ok_or(FormatError::Render)?;
        let (width, height) = page.render_dimensions();
        if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
            return Err(FormatError::Render);
        }
        let scale = (limit / width.max(height)).min(3.);
        if width * scale < 1. || height * scale < 1. {
            return Err(FormatError::Render);
        }
        catch_unwind(AssertUnwindSafe(|| {
            let bitmap = hayro::render(
                page,
                &RenderCache::new(),
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &PixmapSettings {
                    x_scale: scale,
                    y_scale: scale,
                    bg_color: WHITE,
                },
            );
            let width = u32::from(bitmap.width());
            let height = u32::from(bitmap.height());
            let mut pixels =
                bitmap.take_rgba8(hayro::vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied);
            for pixel in pixels.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            PdfPage {
                width,
                height,
                pixels,
            }
        }))
        .map_err(|_| FormatError::Render)
    }

    pub fn import_text(&self) -> Result<Document, FormatError> {
        crate::pdf_text::from_pdf(&self.0)
    }
}

pub fn pdf_preview_png(bytes: Vec<u8>) -> Result<Vec<u8>, FormatError> {
    use image::ImageEncoder as _;
    let PdfPage {
        width,
        height,
        mut pixels,
    } = Pdf::open(bytes)?.thumbnail()?;
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&pixels, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|_| FormatError::Render)?;
    Ok(png)
}
