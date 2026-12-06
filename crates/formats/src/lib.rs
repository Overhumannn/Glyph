//! Local Word and PDF format adapters for Glyph.

mod legacy;
#[cfg(not(target_family = "wasm"))]
mod pdf;
#[cfg(not(target_family = "wasm"))]
mod pdf_export;
mod pdf_text;
mod word;
mod word_export;
mod word_layout;
mod word_preserve;
mod word_tabs;

use std::{
    fs::File,
    io::{self, Cursor, Read, Write},
    path::Path,
    sync::Arc,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use glyph_document::{Document, DocumentError, ImageType, Picture};
use image::{ImageFormat, ImageReader, Limits};
use thiserror::Error;

pub use legacy::import as import_legacy_word;
#[cfg(not(target_family = "wasm"))]
pub use pdf::{Pdf, PdfPage};
#[cfg(not(target_family = "wasm"))]
pub use pdf_export::{export_pdf, layout_pdf};
pub use pdf_text::import_pdf_text;
pub use word::{
    WordWarnings, import as import_docx, import_with_warnings as import_docx_with_warnings,
    web_link,
};
pub use word_export::{export_docx, write_docx};
pub use word_layout::{LayoutChange, WordLayout, change_word_layout, inspect_word_layout};

const IMAGE_LIMIT: u64 = 8 * 1024 * 1024;
const TEXT_LIMIT: u64 = 24 * 1024 * 1024;
const FILE_LIMIT: u64 = 128 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("choose a .glyph, .docx, .doc, .pdf, or UTF-8 .txt file")]
    Extension,
    #[error("this file is larger than Glyph can open")]
    TooLarge,
    #[error("this file is password-protected")]
    Encrypted,
    #[error("the file is damaged or its {0} format is unsupported")]
    Invalid(&'static str),
    #[error("this PDF has no extractable text. Scanned pages can still be viewed")]
    NoPdfText,
    #[error("choose a PNG or JPEG image up to 8 MiB and 20 megapixels")]
    Image,
    #[error("could not render this PDF page")]
    Render,
    #[error(
        "Word export stopped to protect the source structure ({0}). Save your changes as .glyph."
    )]
    WordConflict(&'static str),
    #[error("could not prepare {0} for export")]
    Export(&'static str),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Storage(#[from] glyph_storage::StorageError),
    #[error("{0}")]
    Document(#[from] DocumentError),
    #[error("invalid Word ZIP package: {0}")]
    Zip(#[from] zip::result::ZipError),
}

#[cfg(not(target_family = "wasm"))]
pub enum Opened {
    Glyph(Document),
    Imported(Document, String),
    Pdf(Pdf, PdfPage),
}

#[cfg(not(target_family = "wasm"))]
pub fn open(path: &Path) -> Result<Opened, FormatError> {
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
    {
        let pdf = Pdf::open(read_path(path, FILE_LIMIT)?)?;
        let first = pdf.render(0)?;
        return Ok(Opened::Pdf(pdf, first));
    }
    let (document, notice) = open_editable(path)?;
    Ok(match notice {
        Some(message) => Opened::Imported(document, message),
        None => Opened::Glyph(document),
    })
}

/// Read the editable formats without initializing a PDF renderer for library previews.
#[cfg(not(target_family = "wasm"))]
pub fn open_editable(path: &Path) -> Result<(Document, Option<String>), FormatError> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    match extension.to_ascii_lowercase().as_str() {
        "glyph" => Ok((glyph_storage::open(path)?, None)),
        "txt" => Ok((
            glyph_storage::import_text(path)?,
            Some("Text imported".into()),
        )),
        "docx" => {
            let (document, warnings) = word::import_with_warnings(&read_path(path, FILE_LIMIT)?)?;
            let details = warnings.description();
            let notice = if details.is_empty() {
                "Word opened · Editing a local copy".into()
            } else {
                format!("Word copy · {details}")
            };
            Ok((document, Some(notice)))
        }
        "doc" => Ok((
            legacy::import(&read_path(path, FILE_LIMIT)?)?,
            Some("Word 97–2003 opened · Text imported".into()),
        )),
        _ => Err(FormatError::Extension),
    }
}

pub fn import_image(path: &Path) -> Result<Picture, FormatError> {
    let bytes = read_path(path, IMAGE_LIMIT)?;
    picture(
        &bytes,
        path.file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Image"),
    )
}

pub fn export_text(path: &Path, document: &Document, replace: bool) -> Result<(), FormatError> {
    write_export(path, replace, |file| {
        file.write_all(document.for_export()?.plain_text().as_bytes())?;
        Ok(())
    })
}

fn picture(data: &[u8], alt: &str) -> Result<Picture, FormatError> {
    if data.len() as u64 > IMAGE_LIMIT {
        return Err(FormatError::Image);
    }
    let format = match image::guess_format(data) {
        Ok(ImageFormat::Png) => ImageType::Png,
        Ok(ImageFormat::Jpeg) => ImageType::Jpeg,
        _ => return Err(FormatError::Image),
    };
    let decoded = decoded_image(data, format)?;
    Ok(Picture {
        format,
        data: Arc::from(STANDARD.encode(data)),
        width: decoded.width(),
        height: decoded.height(),
        alt: alt.chars().take(250).collect(),
        display_width: None,
    })
}

pub fn decode_image(picture: &Picture) -> Result<image::DynamicImage, FormatError> {
    let bytes = image_bytes(picture)?;
    decoded_image(&bytes, picture.format)
}

fn image_bytes(picture: &Picture) -> Result<Vec<u8>, FormatError> {
    if picture.data.len() > (IMAGE_LIMIT as usize).div_ceil(3) * 4 {
        return Err(FormatError::Image);
    }
    STANDARD
        .decode(&*picture.data)
        .map_err(|_| FormatError::Image)
}

fn decoded_image(data: &[u8], format: ImageType) -> Result<image::DynamicImage, FormatError> {
    let format = match format {
        ImageType::Png => ImageFormat::Png,
        ImageType::Jpeg => ImageFormat::Jpeg,
    };
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| FormatError::Image)?;
    if u64::from(image.width()) * u64::from(image.height()) > 20_000_000 {
        return Err(FormatError::Image);
    }
    Ok(image)
}

fn read_path(path: &Path, limit: u64) -> Result<Vec<u8>, FormatError> {
    read_limited(File::open(path)?, limit)
}

fn read_limited(reader: impl Read, limit: u64) -> Result<Vec<u8>, FormatError> {
    let mut data = Vec::new();
    reader.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err(FormatError::TooLarge);
    }
    Ok(data)
}

fn write_export(
    path: &Path,
    replace: bool,
    encode: impl FnOnce(&mut File) -> Result<(), FormatError>,
) -> Result<(), FormatError> {
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    encode(temporary.as_file_mut())?;
    temporary.flush()?;
    temporary.as_file().sync_all()?;
    if replace {
        temporary.persist(path).map_err(|error| error.error)?;
    } else {
        temporary
            .persist_noclobber(path)
            .map_err(|error| error.error)?;
    }
    Ok(())
}
