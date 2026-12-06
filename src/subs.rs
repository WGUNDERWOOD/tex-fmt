//! Utilities for performing text substitutions

use crate::args::Args;
use crate::comments::Line;
use crate::format::{Pattern, State};
use crate::logging::{record_line_log, Log};
use crate::regexes;
use crate::LINE_END;
use log::Level;
use log::LevelFilter;
use regex::Captures;
use std::ops::Range;
use std::path::Path;

/// Remove multiple line breaks
#[must_use]
pub fn remove_extra_newlines(text: &str) -> String {
    let double_line_end = format!("{LINE_END}{LINE_END}");
    regexes::RE_NEWLINES
        .replace_all(text, double_line_end)
        .to_string()
}

/// Replace tabs with spaces
#[must_use]
pub fn remove_tabs(text: &str, args: &Args) -> String {
    let replace = (0..args.tabsize).map(|_| " ").collect::<String>();
    text.replace('\t', &replace)
}

/// Remove trailing spaces from line endings
#[must_use]
pub fn remove_trailing_spaces(text: &str) -> String {
    regexes::RE_TRAIL.replace_all(text, LINE_END).to_string()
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
    find_line_split(Line::new(line, pattern), pattern).is_some()
}

pub(crate) fn find_line_split<'a>(
    line: Line<'a>,
    pattern: &Pattern,
) -> Option<Captures<'a>> {
    // Don't split anything if the line contains a \verb|...|
    if !pattern.contains_splitting
        || (pattern.contains_verb
            && regexes::VERBS.iter().any(|x| line.text.contains(x)))
    {
        return None;
    }

    let captures =
        regexes::RE_SPLITTING_SHARED_LINE_CAPTURE.captures(line.text)?;
    let command = captures.get(2)?;
    (command.start() <= line.code().len()).then_some(captures)
}

/// Ensure lines are split correctly.
///
/// Returns a tuple containing:
/// 1. a reference to the line that was given, shortened because of the split
/// 2. a reference to the part of the line that was split
///
/// # Panics
///
/// This function should not panic as all regexes are validated.
pub fn split_line<'a>(
    line: &'a str,
    state: &State,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
) -> (&'a str, &'a str) {
    let captures = regexes::RE_SPLITTING_SHARED_LINE_CAPTURE
        .captures(line)
        .unwrap();

    let [before, after] = split_ranges(&captures, state, file, args, logs);
    (&line[before], &line[after])
}

pub(crate) fn split_ranges(
    captures: &Captures<'_>,
    state: &State,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
) -> [Range<usize>; 2] {
    if args.verbosity == LevelFilter::Trace {
        record_line_log(
            logs,
            Level::Trace,
            file,
            state.linum_new,
            state.linum_old,
            &captures[0],
            "Placing environment on new line.",
        );
    }
    [
        captures.get(1).unwrap().range(),
        captures.get(2).unwrap().range(),
    ]
}
