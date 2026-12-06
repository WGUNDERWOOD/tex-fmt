//! Utilities for finding, extracting and removing LaTeX comments

use crate::format::Pattern;
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

static MINTINLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\\mintinline[ \t]*(?:\[[^\]%\r\n]*\][ \t]*)?",
        r"\{[^{}%\r\n]*\}[ \t]*(?:\|[^|\r\n]*\||\+[^+\r\n]*\+)",
    ))
    .unwrap()
});

/// A line with the boundary between its code and its comment.
#[derive(Clone, Copy)]
pub(crate) struct Line<'a> {
    pub(crate) text: &'a str,
    code_len: usize,
}

impl<'a> Line<'a> {
    pub(crate) fn new(text: &'a str, pattern: &Pattern) -> Self {
        Self {
            text,
            code_len: find_comment_index(text, pattern).unwrap_or(text.len()),
        }
    }

    pub(crate) fn code(self) -> &'a str {
        &self.text[..self.code_len]
    }

    pub(crate) fn comment_index(self) -> Option<usize> {
        (self.code_len < self.text.len()).then_some(self.code_len)
    }

    pub(crate) fn slice(self, range: Range<usize>) -> Self {
        let code_end = if range.contains(&self.code_len) {
            self.code_len
        } else {
            range.end
        };
        let code_len = code_end - range.start;
        Self {
            text: &self.text[range],
            code_len,
        }
    }
}

/// Find the location where a comment begins in a line
#[must_use]
pub fn find_comment_index(line: &str, pattern: &Pattern) -> Option<usize> {
    // Often there is no '%' so check this first
    if !pattern.contains_comment {
        return None;
    }

    let bytes = line.as_bytes();
    let mut comments = line
        .match_indices('%')
        .map(|(index, _)| index)
        .filter(|&index| index == 0 || bytes[index - 1] != b'\\');
    let mut index = comments.next()?;
    if !pattern.contains_verb || !line[..index].contains("\\mintinline") {
        return Some(index);
    }

    for literal in MINTINLINE.find_iter(line) {
        if index < literal.start() {
            break;
        }
        if index < literal.end() {
            let backslashes = bytes[..literal.start()]
                .iter()
                .rev()
                .take_while(|&&byte| byte == b'\\')
                .count();
            if backslashes % 2 == 0 {
                index = comments.find(|&index| index >= literal.end())?;
            }
        }
    }
    Some(index)
}

/// Remove a comment from the end of a line
#[must_use]
pub fn remove_comment(line: &str, comment: Option<usize>) -> &str {
    comment.map_or_else(|| line, |c| &line[0..c])
}
