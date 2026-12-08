//! Utilities for performing text substitutions

use crate::args::Args;
use crate::comments::Line;
use crate::format::{Pattern, State};
use crate::logging::Log;
use crate::regexes;
use crate::LINE_END;
use log::Level;
use log::LevelFilter;
use std::ops::Range;
use std::path::Path;

/// Remove multiple line breaks
#[must_use]
pub fn remove_extra_newlines(text: &str) -> String {
    let double_line_end = format!("{LINE_END}{LINE_END}");
    regexes::RE_NEWLINES
        .replace_all(text, double_line_end)
        .into_owned()
}

/// Replace tabs with spaces
#[must_use]
pub fn remove_tabs(text: &str, args: &Args) -> String {
    let replace = " ".repeat(usize::from(args.tabsize));
    text.replace('\t', &replace)
}

pub(crate) fn remove_tabs_outside_literals(text: &str, args: &Args) -> String {
    if !text.contains('\t') {
        return text.to_owned();
    }
    let spaces = " ".repeat(usize::from(args.tabsize));
    let mut output = String::with_capacity(text.len());
    for text in text.split_inclusive('\n') {
        if !text.contains('\t') {
            output.push_str(text);
            continue;
        }
        let line = Line::new(text, &Pattern::new(text));
        let mut start = 0;
        for span in line.literals {
            output.push_str(&text[start..span.start].replace('\t', &spaces));
            output.push_str(&text[span.clone()]);
            start = span.end;
        }
        output.push_str(&text[start..].replace('\t', &spaces));
    }
    output
}

/// Remove trailing spaces from line endings
#[must_use]
pub fn remove_trailing_spaces(text: &str) -> String {
    regexes::RE_TRAIL.replace_all(text, LINE_END).into_owned()
}

/// Remove trailing blank lines from file
#[must_use]
pub fn remove_trailing_blank_lines(text: &str) -> String {
    let mut new_text = text.trim_end().to_string();
    new_text.push_str(LINE_END);
    new_text
}

/// Check if a command should be split onto a new line.
#[must_use]
pub fn needs_split(line: &str, pattern: &Pattern) -> bool {
    find_line_split(&Line::new(line, pattern), pattern).is_some()
}

pub(crate) fn find_line_split(
    line: &Line<'_>,
    pattern: &Pattern,
) -> Option<[Range<usize>; 2]> {
    if !pattern.contains_splitting || line.incomplete {
        return None;
    }

    let masked = line.masked();
    let captures =
        regexes::RE_SPLITTING_SHARED_LINE_CAPTURE.captures(masked)?;
    let before = captures.get(1)?.range();
    let after = captures.get(2)?.range();
    (after.start <= line.code_len()).then_some([before, after])
}

/// Ensure lines are split correctly.
///
/// Returns a tuple containing:
/// 1. a reference to the line that was given, shortened because of the split
/// 2. a reference to the part of the line that was split
///
/// # Panics
///
/// Panics if the line has no split point. Use [`needs_split`] to check first.
pub fn split_line<'a>(
    line: &'a str,
    state: &State,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
) -> (&'a str, &'a str) {
    let pattern = Pattern::new(line);
    let [before, after] = find_line_split(&Line::new(line, &pattern), &pattern)
        .expect("Line has a split point");
    log_split(&line[before.start..after.end], state, file, args, logs);
    (&line[before], &line[after])
}

pub(crate) fn log_split(
    line: &str,
    state: &State,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
) {
    if args.verbosity == LevelFilter::Trace {
        state.log_line(
            logs,
            Level::Trace,
            file,
            line,
            "Placing environment on new line.",
        );
    }
}
