use std::io::Cursor;

use encoding_rs::WINDOWS_1252;
use glyph_document::Document;

use crate::{FormatError, TEXT_LIMIT, read_limited};

const INVALID: FormatError = FormatError::Invalid("Word 97–2003");

pub fn import(data: &[u8]) -> Result<Document, FormatError> {
    // The FIB describes the WordDocument stream and the piece table in 0Table or 1Table.
    let mut file = cfb::CompoundFile::open(Cursor::new(data)).map_err(|_| INVALID)?;
    if file.is_stream("/EncryptedPackage") {
        return Err(FormatError::Encrypted);
    }
    let word = read_limited(
        file.open_stream("/WordDocument").map_err(|_| INVALID)?,
        crate::FILE_LIMIT,
    )?;
    let (Some(0xa5ec), Some(version), Some(flags)) =
        (u16_at(&word, 0), u16_at(&word, 2), u16_at(&word, 10))
    else {
        return Err(INVALID);
    };
    if flags & 0x8100 != 0 {
        return Err(FormatError::Encrypted);
    }
    if version < 0x00c1 {
        return Err(INVALID);
    }
    let table_name = if flags & 0x0200 == 0 {
        "/0Table"
    } else {
        "/1Table"
    };
    let table = read_limited(
        file.open_stream(table_name).map_err(|_| INVALID)?,
        crate::FILE_LIMIT,
    )?;
    let (main_length, pieces) = piece_table(&word, &table).ok_or(INVALID)?;
    if u64::from(main_length) > TEXT_LIMIT {
        return Err(FormatError::TooLarge);
    }
    let text = read_pieces(&word, pieces, main_length)?;
    Ok(Document::from_text(&visible_text(&text)))
}

fn piece_table<'a>(word: &[u8], table: &'a [u8]) -> Option<(u32, &'a [u8])> {
    let count = usize::from(u16_at(word, 32)?);
    let long_header = 34 + count * 2;
    let longs = usize::from(u16_at(word, long_header)?);
    if longs < 4 {
        return None;
    }
    let main_length = u32_at(word, long_header + 2 + 12)?;
    let pair_header = long_header + 2 + longs * 4;
    if u16_at(word, pair_header)? <= 33 {
        return None;
    }
    let clx_pair = pair_header + 2 + 33 * 8;
    let offset = u32_at(word, clx_pair)? as usize;
    let length = u32_at(word, clx_pair + 4)? as usize;
    let mut clx = table.get(offset..offset.checked_add(length)?)?;
    while clx.first() == Some(&1) {
        clx = clx.get(3 + usize::from(u16_at(clx, 1)?)..)?;
    }
    if clx.first() != Some(&2) {
        return None;
    }
    let n = u32_at(clx, 1)? as usize;
    if n < 4 || !(n - 4).is_multiple_of(12) {
        return None;
    }
    Some((main_length, clx.get(5..5usize.checked_add(n)?)?))
}

fn read_pieces(word: &[u8], table: &[u8], main_length: u32) -> Result<String, FormatError> {
    let pieces = (table.len() - 4) / 12;
    if u32_at(table, 0) != Some(0) || u32_at(table, pieces * 4).ok_or(INVALID)? < main_length {
        return Err(INVALID);
    }
    let mut text = String::new();
    for piece in 0..pieces {
        let first = u32_at(table, piece * 4).ok_or(INVALID)?;
        let end = u32_at(table, (piece + 1) * 4)
            .ok_or(INVALID)?
            .min(main_length);
        if first >= main_length {
            break;
        }
        let length = end.checked_sub(first).ok_or(INVALID)? as usize;
        let fc = u32_at(table, (pieces + 1) * 4 + piece * 8 + 2).ok_or(INVALID)?;
        let compressed = fc & 0x4000_0000 != 0;
        let offset = (fc & 0x3fff_ffff) as usize;
        if compressed {
            let start = offset / 2;
            let bytes = word
                .get(start..start.checked_add(length).ok_or(INVALID)?)
                .ok_or(INVALID)?;
            text.push_str(&WINDOWS_1252.decode_without_bom_handling(bytes).0);
        } else {
            let bytes = word
                .get(offset..offset.checked_add(length * 2).ok_or(INVALID)?)
                .ok_or(INVALID)?;
            let utf16 = bytes
                .chunks_exact(2)
                .map(|unit| u16::from_le_bytes([unit[0], unit[1]]));
            text.extend(char::decode_utf16(utf16).map(|character| character.unwrap_or('\u{fffd}')));
        }
        if text.len() as u64 > TEXT_LIMIT {
            return Err(FormatError::TooLarge);
        }
    }
    Ok(text)
}

fn visible_text(text: &str) -> String {
    let mut fields = Vec::new();
    let mut hidden = 0;
    let mut output = String::new();
    for character in text.chars() {
        match character {
            '\u{13}' => {
                fields.push(false);
                hidden += 1;
            }
            '\u{14}' => {
                if let Some(false) = fields.last() {
                    *fields.last_mut().unwrap() = true;
                    hidden -= 1;
                }
            }
            '\u{15}' => {
                if fields.pop() == Some(false) {
                    hidden -= 1;
                }
            }
            _ if hidden > 0 => {}
            '\r' | '\u{7}' | '\u{b}' | '\u{c}' => output.push('\n'),
            '\t' => output.push('\t'),
            _ if !character.is_control() => output.push(character),
            _ => {}
        }
    }
    if output.ends_with('\n') {
        output.pop();
    }
    output
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}
