//! Utilities for writing formatted files

use crate::args::Args;
use crate::logging::{record_file_log, Log};
use log::Level::{Error, Info};
use similar::TextDiff;
use std::fs;
use std::path::Path;

/// Handle the newly formatted file
pub fn process_output(
    args: &Args,
    file: &Path,
    text: &str,
    new_text: &str,
    logs: &mut Vec<Log>,
) -> u8 {
    if args.print && !args.diff {
        print!("{new_text}");
    } else if args.check && text != new_text {
        if args.diff {
            let path = file.to_string_lossy();
            let diff = TextDiff::from_lines(text, new_text);
            print!("{}", diff.unified_diff().header(&path, &path));
        } else {
            record_file_log(logs, Error, file, "Incorrect formatting.");
        }
        return 1;
    } else if text != new_text {
        if let Err(e) = fs::write(file, new_text) {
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
