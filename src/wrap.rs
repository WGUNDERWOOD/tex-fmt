//! Utilities for wrapping long lines

use crate::args::Args;
use crate::comments::Line;
use crate::format::{Pattern, State};
use crate::logging::Log;
use crate::regexes::VERBS;
use log::Level;
use log::LevelFilter;
use std::path::Path;

/// String slice to start wrapped text lines
pub const TEXT_LINE_START: &str = "";
/// String slice to start wrapped comment lines
pub const COMMENT_LINE_START: &str = "% ";

/// Check if a line needs wrapping
#[must_use]
pub fn needs_wrap(
    line: &str,
    indent_length: usize,
    args: &Args,
    state: &State,
) -> bool {
    args.wrap
        && (line.chars().count() + indent_length > args.wraplen)
        && !(state.table.visual && args.format_tables)
}

/// Find the byte offset where the continuation should start.
fn find_wrap_point(
    line: &str,
    indent_length: usize,
    args: &Args,
    pattern: &Pattern,
) -> Option<usize> {
    // A break cannot shorten the line if indentation reaches the wrap column.
    if indent_length >= args.wrapmin {
        return None;
    }
    let wrap_boundary = args.wrapmin - indent_length;

    let verb_start = if pattern.contains_verb {
        VERBS.iter().filter_map(|&verb| line.find(verb)).min()
    } else {
        None
    };
    let verb_span = verb_start.and_then(|start| {
        let (end, _) = line[start..].match_indices(['|', '+']).nth(1)?;
        Some(start..=start + end)
    });
    let mut after_non_percent = verb_start == Some(0);
    let mut wrap_point = None;
    let mut prev_c = None;

    for (i_char, (i_byte, c)) in line.char_indices().enumerate() {
        if i_char >= wrap_boundary && wrap_point.is_some() {
            break;
        }
        let split_at = i_byte + c.len_utf8();
        let can_wrap = args.wrap_chars.contains(&c)
            && prev_c != Some('\\')
            && split_at < line.len()
            && verb_span
                .as_ref()
                .is_none_or(|span| !span.contains(&i_byte));
        if can_wrap {
            if after_non_percent {
                wrap_point = Some(split_at);
            }
        } else if c != '%' {
            after_non_percent = true;
        }
        prev_c = Some(c);
    }

    wrap_point
}

/// Wrap a long line into a short prefix and a suffix
pub fn apply_wrap<'a>(
    line: &'a str,
    indent_length: usize,
    state: &State,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
    pattern: &Pattern,
) -> Option<[&'a str; 3]> {
    let (split_at, prefix) = wrap_line(
        Line::new(line, pattern),
        indent_length,
        state,
        file,
        args,
        logs,
        pattern,
    )?;
    Some([&line[..split_at], prefix, &line[split_at..]])
}

/// Return the byte offset and generated prefix of the continuation.
pub(crate) fn wrap_line(
    line: Line<'_>,
    indent_length: usize,
    state: &State,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
    pattern: &Pattern,
) -> Option<(usize, &'static str)> {
    if args.verbosity == LevelFilter::Trace {
        state.log_line(
            logs,
            Level::Trace,
            file,
            line.text,
            "Wrapping long line.",
        );
    }
    let wrap_point = find_wrap_point(line.text, indent_length, args, pattern);

    // The warning compares the last byte before the break with the limit.
    if wrap_point.is_none_or(|split_at| split_at - 1 > args.wraplen) {
        state.log_line(
            logs,
            Level::Warn,
            file,
            line.text,
            "Line cannot be wrapped.",
        );
    }

    wrap_point.map(|split_at| {
        let prefix = if line
            .comment_index()
            .is_some_and(|index| split_at - 1 > index)
        {
            COMMENT_LINE_START
        } else {
            TEXT_LINE_START
        };
        (split_at, prefix)
    })
}
