//! Utilities for wrapping long lines

use crate::args::Args;
use crate::comments::Line;
use crate::format::{Pattern, State};
use crate::logging::Log;
use log::Level;
use log::LevelFilter;
use std::path::Path;
use unicode_width::UnicodeWidthChar;

/// String slice to start wrapped text lines
pub const TEXT_LINE_START: &str = "";
/// String slice to start wrapped comment lines
pub const COMMENT_LINE_START: &str = "% ";

/// Display width of a character, counting ASCII as one column
fn char_width(c: char) -> usize {
    if c.is_ascii() {
        1
    } else {
        c.width().unwrap_or(0)
    }
}

/// Display width of a string, counting ASCII as one column per byte
fn line_width(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.chars().map(char_width).sum()
    }
}

/// Check if a line needs wrapping
#[must_use]
pub fn needs_wrap(
    line: &str,
    indent_length: usize,
    args: &Args,
    state: &State,
) -> bool {
    args.wrap
        && (line.len() + indent_length > args.wraplen)
        && (line.is_ascii() || line_width(line) + indent_length > args.wraplen)
        && !(state.table.visual && args.format_tables)
}

/// Find the byte offset where the continuation should start.
fn find_wrap_point(
    line: &Line<'_>,
    trim_start: usize,
    indent_length: usize,
    args: &Args,
) -> Option<usize> {
    // A break cannot shorten the line if indentation reaches the wrap column.
    if indent_length >= args.wrapmin || line.incomplete {
        return None;
    }
    let wrap_boundary = args.wrapmin - indent_length;
    let text = &line.text[trim_start..];

    if line.literals.is_empty() && args.wrap_chars == [' '] && text.is_ascii() {
        // Leading comment markers and spaces are too short to wrap on their own.
        let content = text.find(|c| c != ' ' && c != '%')?;
        let limit = text.len() - 1;
        let boundary = wrap_boundary.min(limit).max(content + 1);
        let can_wrap = |index| text.as_bytes()[index - 1] != b'\\';
        return text[content + 1..boundary]
            .rmatch_indices(' ')
            .map(|(index, _)| content + 1 + index)
            .find(|&index| can_wrap(index))
            .or_else(|| {
                text[boundary.min(limit)..limit]
                    .match_indices(' ')
                    .map(|(index, _)| boundary.min(limit) + index)
                    .find(|&index| can_wrap(index))
            })
            .map(|index| index + 1);
    }

    let mut literals = line.literals.iter().peekable();
    let mut after_non_percent =
        literals.peek().is_some_and(|span| span.start == trim_start);
    let mut wrap_point = None;
    let mut prev_c = None;
    let mut column = 0;

    for (i_byte, c) in text.char_indices() {
        if column >= wrap_boundary && wrap_point.is_some() {
            break;
        }
        column += char_width(c);
        let split_at = i_byte + c.len_utf8();
        let source_byte = trim_start + i_byte;
        while literals.peek().is_some_and(|span| span.end <= source_byte) {
            literals.next();
        }
        let can_wrap = args.wrap_chars.contains(&c)
            && prev_c != Some('\\')
            && split_at < text.len()
            && literals
                .peek()
                .is_none_or(|span| !span.contains(&source_byte));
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
        &Line::new(line, pattern),
        0,
        indent_length,
        state,
        file,
        args,
        logs,
    )?;
    Some([&line[..split_at], prefix, &line[split_at..]])
}

/// Return the byte offset and generated prefix of the continuation.
pub(crate) fn wrap_line(
    line: &Line<'_>,
    trim_start: usize,
    indent_length: usize,
    state: &State,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
) -> Option<(usize, &'static str)> {
    let text = &line.text[trim_start..];
    if args.verbosity == LevelFilter::Trace {
        state.log_line(logs, Level::Trace, file, text, "Wrapping long line.");
    }
    let wrap_point = find_wrap_point(line, trim_start, indent_length, args);

    // The warning compares the width before the break character with the limit.
    if wrap_point.is_none_or(|split_at| {
        let prefix = &text[..split_at];
        let last = prefix.chars().next_back().map_or(0, char_width);
        line_width(prefix) - last > args.wraplen
    }) {
        state.log_line(
            logs,
            Level::Warn,
            file,
            text,
            "Line cannot be wrapped.",
        );
    }

    wrap_point.map(|split_at| {
        let prefix = if line
            .comment_index()
            .is_some_and(|index| trim_start + split_at - 1 > index)
        {
            COMMENT_LINE_START
        } else {
            TEXT_LINE_START
        };
        (split_at, prefix)
    })
}
