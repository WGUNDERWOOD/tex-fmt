//! Utilities for reading files

use crate::encoding::{decode, Encoding};
use crate::logging::{record_file_log, Log};
use crate::regexes::EXTENSIONS;
use log::Level::{Error, Trace};
use std::fs;
use std::io::Read;
use std::path::PathBuf;

/// Add a missing extension and read the file
pub fn read(file: &PathBuf, logs: &mut Vec<Log>) -> Option<(String, Encoding)> {
    // Check if file has an accepted extension
    let has_ext = file
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.contains(&ext));

    if let Ok(bytes) = fs::read(file) {
        // Only accept other encodings for files known to be LaTeX
        let decoded = decode(bytes)
            .filter(|(_, encoding)| has_ext || *encoding == Encoding::Utf8);
        if decoded.is_none() {
            record_file_log(logs, Error, file, "File is not valid UTF-8.");
        }
        return decoded;
    }
    if has_ext {
        record_file_log(logs, Error, file, "Could not open file.");
    } else {
        record_file_log(logs, Error, file, "File type invalid.");
    }
    None
}

/// Attempt to read from stdin, return filename `<stdin>` and text
pub fn read_stdin(logs: &mut Vec<Log>) -> Option<(String, Encoding)> {
    let mut bytes = Vec::new();
    let stdin_path = PathBuf::from("<stdin>");
    match std::io::stdin().read_to_end(&mut bytes) {
        Ok(length) => {
            record_file_log(
                logs,
                Trace,
                &stdin_path,
                &format!("Read {length} bytes."),
            );
            let decoded = decode(bytes);
            if decoded.is_none() {
                record_file_log(
                    logs,
                    Error,
                    &stdin_path,
                    "Input is not valid UTF-8.",
                );
            }
            decoded
        }
        Err(e) => {
            record_file_log(
                logs,
                Error,
                &stdin_path,
                &format!("Could not read from stdin: {e}"),
            );
            None
        }
    }
}
