//! Recognising comments and literal inline arguments.

use crate::format::Pattern;
use std::ops::Range;

/// A line with the locations of its literal arguments and trailing comment.
pub(crate) struct Line<'a> {
    pub(crate) text: &'a str,
    pub(crate) literals: Vec<Range<usize>>,
    comment: Option<usize>,
    masked: Option<String>,
    pub(crate) incomplete: bool,
}

impl<'a> Line<'a> {
    pub(crate) fn plain(text: &'a str) -> Self {
        Self {
            text,
            literals: Vec::new(),
            comment: None,
            masked: None,
            incomplete: false,
        }
    }

    pub(crate) fn new(text: &'a str, pattern: &Pattern) -> Self {
        if !pattern.contains_verb {
            let mut line = Self::plain(text);
            if pattern.contains_comment {
                line.comment =
                    text.match_indices('%').find_map(|(index, _)| {
                        let escapes = text.as_bytes()[..index]
                            .iter()
                            .rev()
                            .take_while(|&&byte| byte == b'\\')
                            .count();
                        (escapes % 2 == 0).then_some(index)
                    });
            }
            return line;
        }
        let mut line =
            Self::scan(text, text.len(), pattern.contains_comment, false);
        line.mask_literals();
        line
    }

    fn mask_literals(&mut self) {
        if self.literals.is_empty() {
            return;
        }
        let mut masked = self.text.as_bytes().to_vec();
        for span in &self.literals {
            for byte in &mut masked[span.clone()] {
                if !matches!(byte, b'\r' | b'\n') {
                    // Keep a control-word boundary before the literal.
                    *byte = b'.';
                }
            }
        }
        self.masked = Some(
            String::from_utf8(masked).expect("Literal spans are UTF-8 aligned"),
        );
    }

    /// Read one physical line, extending it through any multiline literals.
    pub(crate) fn source(text: &'a str, allow_literals: bool) -> (Self, bool) {
        let first_end = text.find('\n').map_or(text.len(), |index| index + 1);
        let first_line = &text[..first_end];
        if !allow_literals || !may_contain_literal(first_line) {
            return (Self::plain(first_line), false);
        }
        let mut line = Self::scan(text, first_end, true, true);
        let protected = line.incomplete || line.text.len() > first_end;
        line.mask_literals();
        (line, protected)
    }

    fn scan(
        text: &'a str,
        mut line_end: usize,
        comments: bool,
        multiline: bool,
    ) -> Self {
        let mut line = Self::plain(text);
        let mut pos = 0;
        while pos < line_end {
            let Some(offset) = text[pos..line_end].find(['\\', '%']) else {
                break;
            };
            let start = pos + offset;
            let token = text.as_bytes()[start];
            pos = start + 1;
            if token == b'%' {
                if comments {
                    line.comment = Some(start);
                    break;
                }
                continue;
            }

            let rest = &text[pos..line_end];
            let name_len =
                rest.bytes().take_while(u8::is_ascii_alphabetic).count();
            if name_len == 0 {
                // A control symbol consumes the character after the backslash.
                pos += rest.chars().next().map_or(0, char::len_utf8);
                continue;
            }
            let name = &rest[..name_len];
            pos += name_len;
            if !matches!(
                name,
                "verb" | "Verb" | "lstinline" | "mintinline" | "mint"
            ) {
                continue;
            }
            let end = literal_end(name, &text[pos..line_end])
                .map(|suffix| line_end - suffix.len())
                .or_else(|| {
                    if multiline && name == "Verb" {
                        let limit = paragraph_end(text, line_end);
                        literal_end(name, &text[pos..limit])
                            .map(|suffix| limit - suffix.len())
                    } else {
                        None
                    }
                });
            let Some(end) = end else {
                line.incomplete = true;
                line.literals.push(start..line_end);
                break;
            };
            pos = end;
            line.literals.push(start..pos);
            if pos > line_end {
                line_end = text[pos..]
                    .find('\n')
                    .map_or(text.len(), |offset| pos + offset + 1);
            }
        }
        line.text = &text[..line_end];
        line
    }

    pub(crate) fn code_len(&self) -> usize {
        self.comment.unwrap_or(self.text.len())
    }

    pub(crate) fn comment_index(&self) -> Option<usize> {
        self.comment
    }

    /// Preserve byte positions while hiding literal syntax from formatting rules.
    pub(crate) fn masked(&self) -> &str {
        self.masked.as_deref().unwrap_or(self.text)
    }

    pub(crate) fn slice(mut self, range: Range<usize>) -> Self {
        self.comment = self
            .comment
            .filter(|index| range.contains(index))
            .map(|index| index - range.start);
        self.literals.retain_mut(|span| {
            if span.start < range.start || span.end > range.end {
                return false;
            }
            span.start -= range.start;
            span.end -= range.start;
            true
        });
        if let Some(masked) = &mut self.masked {
            masked.truncate(range.end);
            masked.drain(..range.start);
        }
        self.text = &self.text[range];
        self
    }
}

pub(crate) fn may_contain_literal(text: &str) -> bool {
    ["\\verb", "\\Verb", "\\mint", "\\lstinline"]
        .iter()
        .any(|name| text.contains(name))
}

fn paragraph_end(text: &str, first_end: usize) -> usize {
    let mut end = first_end;
    for line in text[first_end..].split_inclusive('\n') {
        if line.trim().is_empty() {
            break;
        }
        end += line.len();
    }
    end
}

fn literal_end<'a>(name: &str, rest: &'a str) -> Option<&'a str> {
    let mut rest = rest
        .strip_prefix('*')
        .filter(|_| matches!(name, "verb" | "Verb"))
        .unwrap_or(rest);
    if name != "verb" {
        rest = rest.trim_start_matches([' ', '\t']);
        if let Some(options) = rest.strip_prefix('[') {
            rest = after_group(options, '[', ']', false)?
                .trim_start_matches([' ', '\t']);
        }
    }
    if matches!(name, "mint" | "mintinline") {
        if let Some(language) = rest.strip_prefix('{') {
            rest = after_group(language, '{', '}', false)?
                .trim_start_matches([' ', '\t']);
        } else if name != "mintinline" || !rest.starts_with(['|', '+']) {
            return None;
        }
    }
    let delimiter = rest.chars().next()?;
    if delimiter.is_whitespace() {
        return None;
    }
    let payload = &rest[delimiter.len_utf8()..];
    if delimiter == '{' && name != "verb" {
        return after_group(payload, '{', '}', true);
    }
    let end = payload.find(delimiter)?;
    Some(&payload[end + delimiter.len_utf8()..])
}

/// Return the text after a balanced group whose opener has been consumed.
fn after_group(
    text: &str,
    open: char,
    close: char,
    literal: bool,
) -> Option<&str> {
    let mut depth = 1;
    let mut braces = 0;
    let mut escaped = false;
    for (offset, c) in text.char_indices() {
        if !literal {
            if escaped {
                escaped = false;
                continue;
            }
            if c == '\\' {
                escaped = true;
                continue;
            }
            if c == '%' {
                return None;
            }
        }
        if open == '[' {
            if c == '{' {
                braces += 1;
            } else if c == '}' && braces > 0 {
                braces -= 1;
            }
            if braces > 0 {
                continue;
            }
        }
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(&text[offset + c.len_utf8()..]);
            }
        }
    }
    None
}

/// Find the location where a comment begins in a line.
#[must_use]
pub fn find_comment_index(line: &str, pattern: &Pattern) -> Option<usize> {
    Line::new(line, pattern).comment_index()
}

/// Remove a comment from the end of a line.
#[must_use]
pub fn remove_comment(line: &str, comment: Option<usize>) -> &str {
    comment.map_or_else(|| line, |c| &line[..c])
}
