//! Utilities for handling files which are not valid UTF-8
//!
//! LaTeX syntax is ASCII, so there is no need to know the encoding of a file.
//! If it is not valid UTF-8, each non-ASCII byte is represented by a
//! placeholder character while formatting, and restored in the output.

use std::borrow::Cow;

/// Added to a non-ASCII byte to give its placeholder
///
/// Placeholders are in the Unicode private use area, so they are never
/// whitespace and have a display width of one column. Decoding as Latin-1
/// instead would turn the bytes `0x85` and `0xA0` into whitespace, which could
/// then be trimmed.
const PLACEHOLDER_OFFSET: u32 = 0xF700;

/// How the bytes of a file are represented as text
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// Valid UTF-8, represented as it is
    Utf8,
    /// Any other encoding, with placeholders for the non-ASCII bytes
    Bytes,
}

/// Get the placeholder for a byte, leaving ASCII unchanged
fn byte_to_char(byte: u8) -> char {
    if byte.is_ascii() {
        char::from(byte)
    } else {
        char::from_u32(PLACEHOLDER_OFFSET + u32::from(byte))
            .expect("Placeholders are valid characters")
    }
}

/// Get the byte represented by a placeholder
fn placeholder_to_byte(c: char) -> Option<u8> {
    let byte = u32::from(c).checked_sub(PLACEHOLDER_OFFSET)?;
    u8::try_from(byte).ok().filter(|byte| !byte.is_ascii())
}

/// Represent the bytes of a file as text
///
/// Returns `None` for files which are not valid UTF-8 and contain a null byte,
/// as these are binary files or use an encoding such as UTF-16.
#[must_use]
pub fn decode(bytes: Vec<u8>) -> Option<(String, Encoding)> {
    match String::from_utf8(bytes) {
        Ok(text) => Some((text, Encoding::Utf8)),
        Err(e) if e.as_bytes().contains(&0) => None,
        Err(e) => {
            let text = e.as_bytes().iter().map(|&b| byte_to_char(b)).collect();
            Some((text, Encoding::Bytes))
        }
    }
}

/// Recover the bytes of a file from text
#[must_use]
pub fn encode(text: &str, encoding: Encoding) -> Cow<'_, [u8]> {
    match encoding {
        Encoding::Utf8 => Cow::Borrowed(text.as_bytes()),
        Encoding::Bytes => {
            let mut bytes = Vec::with_capacity(text.len());
            for c in text.chars() {
                if let Some(byte) = placeholder_to_byte(c) {
                    bytes.push(byte);
                } else {
                    // This is ASCII, except for file names in diffs
                    let mut buffer = [0; 4];
                    bytes.extend(c.encode_utf8(&mut buffer).as_bytes());
                }
            }
            Cow::Owned(bytes)
        }
    }
}

/// Replace placeholders so that text can be displayed
#[must_use]
pub fn display(text: &str) -> String {
    text.replace(
        |c| placeholder_to_byte(c).is_some(),
        &char::REPLACEMENT_CHARACTER.to_string(),
    )
}
