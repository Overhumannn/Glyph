//! In-memory file conversion for the standalone browser editor.
use std::{cell::RefCell, error::Error, io::Cursor};

use glyph_document::Document;

thread_local! {
    static TAB_GUIDES: RefCell<Vec<glyph_document::ImportTabGuide>> = const { RefCell::new(Vec::new()) };
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn prepare_input(length: usize) -> *mut u8 {
    if length > 128 * 1024 * 1024 {
        return std::ptr::null_mut();
    }
    BUFFER.with_borrow_mut(|buffer| {
        buffer.resize(length, 0);
        buffer.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn output_ptr() -> *const u8 {
    BUFFER.with_borrow(|buffer| buffer.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn output_len() -> usize {
    BUFFER.with_borrow(Vec::len)
}

#[unsafe(no_mangle)]
pub extern "C" fn convert(operation: u32) -> bool {
    BUFFER.with_borrow_mut(|buffer| match convert_file(operation, buffer) {
        Ok(output) => {
            *buffer = output;
            true
        }
        Err(error) => {
            *buffer = error.to_string().into_bytes();
            false
        }
    })
}

fn convert_file(operation: u32, input: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut word_warnings = None;
    let mut doc = match operation {
        1 => glyph_storage::decode(input)?,
        2 | 10 => {
            let (doc, warnings) = glyph_formats::import_docx_with_warnings(input)?;
            if operation == 10 {
                word_warnings = Some(warnings);
            }
            doc
        }
        3 => glyph_formats::import_legacy_word(input)?,
        4 => glyph_formats::import_pdf_text(input)?,
        5 => Document::from_text(std::str::from_utf8(input)?.trim_start_matches('\u{feff}')),
        6 | 7 => {
            let doc: Document = serde_json::from_slice(input)?;
            let mut writer = Cursor::new(Vec::new());
            if operation == 6 {
                glyph_storage::encode(&mut writer, &doc)?;
            } else {
                glyph_formats::write_docx(&mut writer, &doc)?;
            }
            return Ok(writer.into_inner());
        }
        8 => {
            if input.len() > 1024 * 1024 {
                return Err("Tab guide is too large".into());
            }
            let guides = serde_json::from_slice(input)?;
            TAB_GUIDES.with_borrow_mut(|current| *current = guides);
            return Ok(Vec::new());
        }
        9 => serde_json::from_slice(input)?,
        _ => return Err("Unknown document format".into()),
    };
    if matches!(operation, 2..=5 | 10) || doc.tabs().is_empty() {
        TAB_GUIDES.with_borrow(|guides| doc.restore_source_tabs(guides));
    }
    if let Some(warnings) = word_warnings {
        return Ok(serde_json::to_vec(&(doc, warnings))?);
    }
    Ok(serde_json::to_vec(&doc)?)
}
