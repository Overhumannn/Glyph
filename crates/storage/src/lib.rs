//! Versioned local file storage for the Glyph editor.

#[cfg(not(target_family = "wasm"))]
pub mod recovery;

use std::{
    fs::File,
    io::{self, Cursor, Read, Seek, Write},
    path::Path,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use glyph_document::{BlockId, Document, DocumentError, WordSource};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;
use thiserror::Error;
use zip::{CompressionMethod, ZipArchive, ZipWriter, result::ZipError, write::SimpleFileOptions};

const FORMAT: &str = "glyph-document";
const VERSION: u32 = 6;
const WORD_LIMIT: u64 = 128 << 20;
const WORD: &str = "source/word.docx";
const MAP: &str = "source/paragraphs.json";
const MANIFEST: &str = "manifest.json";
const CONTENT: &str = "document.json";
const MANIFEST_LIMIT: u64 = 4 * 1024;
const CONTENT_LIMIT: u64 = 24 * 1024 * 1024;
const ARCHIVE_LIMIT: u64 = CONTENT_LIMIT * 2 + WORD_LIMIT + 256 * 1024;

#[derive(Deserialize, Serialize)]
struct Manifest {
    format: String,
    version: u32,
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("choose a filename ending in .glyph")]
    Extension,
    #[error("this file does not match the Glyph container format")]
    InvalidContainer,
    #[error("Glyph file version {0} is unsupported")]
    UnsupportedVersion(u32),
    #[error("the document exceeds the prototype's 24 MiB limit")]
    TooLarge,
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("invalid ZIP data: {0}")]
    Zip(#[from] ZipError),
    #[error("invalid document JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid document structure: {0}")]
    Document(#[from] DocumentError),
    #[error("plain-text import requires UTF-8")]
    Utf8(#[from] std::string::FromUtf8Error),
}

/// Reads a .glyph archive through bounded buffers. Entries are never extracted.
pub fn open(path: &Path) -> Result<Document, StorageError> {
    let bytes = read_limited(File::open(path)?, ARCHIVE_LIMIT)?;
    decode(&bytes)
}

pub fn decode(bytes: &[u8]) -> Result<Document, StorageError> {
    if bytes.len() as u64 > ARCHIVE_LIMIT {
        return Err(StorageError::TooLarge);
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let manifest: Manifest =
        serde_json::from_slice(&read_entry(&mut archive, MANIFEST, MANIFEST_LIMIT)?)?;
    if manifest.format != FORMAT {
        return Err(StorageError::InvalidContainer);
    }
    if !(1..=VERSION).contains(&manifest.version) {
        return Err(StorageError::UnsupportedVersion(manifest.version));
    }
    if archive.len() != if manifest.version == 6 { 4 } else { 2 } {
        return Err(StorageError::InvalidContainer);
    }
    let mut document: Document =
        serde_json::from_slice(&read_entry(&mut archive, CONTENT, CONTENT_LIMIT)?)?;
    if document.word_source().is_some() {
        return Err(StorageError::InvalidContainer);
    }
    if manifest.version == 6 {
        let bytes = read_entry(&mut archive, WORD, WORD_LIMIT)?;
        let paragraphs: Vec<BlockId> =
            serde_json::from_slice(&read_entry(&mut archive, MAP, CONTENT_LIMIT)?)?;
        document.set_word_source(Some(std::sync::Arc::new(WordSource {
            package: STANDARD.encode(bytes).into(),
            paragraphs,
        })));
    }
    document.validate()?;
    Ok(document)
}

/// Reads a UTF-8 text file without taking ownership of the source path.
pub fn import_text(path: &Path) -> Result<Document, StorageError> {
    let text = String::from_utf8(read_limited(File::open(path)?, CONTENT_LIMIT)?)?;
    Ok(Document::from_text(text.trim_start_matches('\u{feff}')))
}

/// Writes and synchronizes a temporary file on the destination filesystem, then
/// renames it into place. A failure before the rename leaves an old file intact.
/// Use `replace_existing = false` if the final name was inferred by the caller.
pub fn save(path: &Path, document: &Document, replace_existing: bool) -> Result<(), StorageError> {
    if !path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("glyph"))
    {
        return Err(StorageError::Extension);
    }
    let mut temporary = temporary_for(path)?;
    encode(temporary.as_file_mut(), document)?;
    persist(temporary, path, replace_existing)?;
    Ok(())
}

pub fn encode(writer: impl Write + Seek, document: &Document) -> Result<(), StorageError> {
    document.validate()?;
    let manifest = serde_json::to_vec(&Manifest {
        format: FORMAT.into(),
        version: if document.word_source().is_some() {
            VERSION
        } else if document.tabs().iter().any(|t| t.depth > 0) {
            5
        } else if !document.tabs().is_empty() {
            4
        } else if document.page_setup().is_some()
            || document.blocks().iter().any(|b| {
                let format = b.format();
                format.line_height.is_some()
                    || format.space_before.is_some()
                    || format.space_after.is_some()
            })
        {
            3
        } else {
            2
        },
    })?;
    let mut model = document.clone();
    model.set_word_source(None);
    let content = serde_json::to_vec(&model)?;
    if content.len() as u64 > CONTENT_LIMIT {
        return Err(StorageError::TooLarge);
    }

    let mut archive = ZipWriter::new(writer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    archive.start_file(MANIFEST, options)?;
    archive.write_all(&manifest)?;
    archive.start_file(CONTENT, options)?;
    archive.write_all(&content)?;
    if let Some(source) = document.word_source() {
        let original = STANDARD
            .decode(source.package.as_bytes())
            .map_err(|_| StorageError::InvalidContainer)?;
        let map = serde_json::to_vec(&source.paragraphs)?;
        if original.len() as u64 > WORD_LIMIT || map.len() as u64 > CONTENT_LIMIT {
            return Err(StorageError::TooLarge);
        }
        archive.start_file(WORD, options)?;
        archive.write_all(&original)?;
        archive.start_file(MAP, options)?;
        archive.write_all(&map)?;
    }
    archive.finish()?;
    Ok(())
}

/// Replaces application metadata using the same atomic writer as documents.
pub fn save_metadata(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temporary = temporary_for(path)?;
    temporary.write_all(bytes)?;
    persist(temporary, path, true)
}

fn temporary_for(path: &Path) -> io::Result<NamedTempFile> {
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    NamedTempFile::new_in(directory)
}

fn persist(temporary: NamedTempFile, path: &Path, replace_existing: bool) -> io::Result<()> {
    temporary.as_file().sync_all()?;
    #[cfg(unix)]
    let parent = File::open(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    let _committed = if replace_existing {
        temporary.persist(path)
    } else {
        temporary.persist_noclobber(path)
    }
    .map_err(|error| error.error)?;
    #[cfg(unix)]
    parent.sync_all()?;
    Ok(())
}

fn read_limited(reader: impl Read, limit: u64) -> Result<Vec<u8>, StorageError> {
    let mut bytes = Vec::new();
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(StorageError::TooLarge);
    }
    Ok(bytes)
}

fn read_entry(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, StorageError> {
    let entry = archive.by_name(name)?;
    if !entry.is_file() || entry.is_symlink() || entry.compression() != CompressionMethod::Stored {
        return Err(StorageError::InvalidContainer);
    }
    if entry.size() > limit {
        return Err(StorageError::TooLarge);
    }
    read_limited(entry, limit)
}
