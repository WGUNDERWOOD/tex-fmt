//! Utilities for writing formatted files

use crate::args::Args;
use crate::encoding::{encode, Encoding};
use crate::logging::{record_file_log, Log};
use log::Level::{Error, Info};
use similar::TextDiff;
use std::fs;
use std::io::{stdout, Write};
use std::path::Path;

/// Print text in the encoding of the input
///
/// # Panics
///
/// This function panics if writing to stdout fails, like [`print!`]
fn print_text(text: &str, encoding: Encoding) {
    stdout()
        .write_all(&encode(text, encoding))
        .expect("Could not write to stdout");
}

/// Handle the newly formatted file
pub fn process_output(
    args: &Args,
    file: &Path,
    text: &str,
    new_text: &str,
    encoding: Encoding,
    logs: &mut Vec<Log>,
) -> u8 {
    if args.print && !args.diff {
        print_text(new_text, encoding);
    } else if args.check && text != new_text {
        if args.diff {
            let path = file.to_string_lossy();
            let diff = TextDiff::from_lines(text, new_text);
            let diff = diff.unified_diff().header(&path, &path).to_string();
            print_text(&diff, encoding);
        } else {
            record_file_log(logs, Error, file, "Incorrect formatting.");
        }
        return 1;
    } else if text != new_text {
        if let Err(e) = fs::write(file, encode(new_text, encoding)) {
            let msg = format!("Could not write file: {e}");
            record_file_log(logs, Error, file, &msg);
            return 1;
        }
        if args.fail_on_change {
            record_file_log(logs, Info, file, "Fixed incorrect formatting.");
            return 1;
        }
    }
    0
}
