//! Recognising comments and literal inline arguments.

use crate::format::Pattern;
use crate::ignore::IGNORE_MARKER;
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
                        (!is_escaped(text.as_bytes(), index)).then_some(index)
                    });
            }
            return line;
        }
        let mut line =
            Self::scan(text, text.len(), pattern.contains_comment, None);
        line.mask_literals();
        line
    }

    /// Read a line of a `.bib` file, where a percent sign inside a field value
    /// is plain text and does not start a comment.
    pub(crate) fn new_bib(
        text: &'a str,
        pattern: &Pattern,
        brace_depth: i16,
        in_quotes: bool,
    ) -> Self {
        if !pattern.contains_comment {
            return Self::new(text, pattern);
        }
        let pattern = Pattern {
            contains_comment: false,
            ..pattern.clone()
        };
        let mut line = Self::new(text, &pattern);
        line.comment = scan_bib(line.masked(), brace_depth, in_quotes).0;
        line
    }

    /// Whether a quoted field value is open after this line of a `.bib` file.
    pub(crate) fn leaves_quotes_open(
        &self,
        brace_depth: i16,
        in_quotes: bool,
    ) -> bool {
        (in_quotes || self.text.contains('"'))
            && scan_bib(self.masked(), brace_depth, in_quotes).1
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

    fn scan(
        text: &'a str,
        mut line_end: usize,
        comments: bool,
        mut paragraph: Option<&mut Paragraph>,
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
                "verb"
                    | "Verb"
                    | "lstinline"
                    | "mintinline"
                    | "mint"
                    | "url"
                    | "nolinkurl"
                    | "href"
            ) {
                continue;
            }
            let is_url = matches!(name, "url" | "nolinkurl" | "href");
            let suffix = literal_end(name, &text[pos..line_end]);
            if is_url && suffix.is_none() {
                // Without a complete URL argument, format as usual.
                continue;
            }
            let end =
                suffix.map(|suffix| line_end - suffix.len()).or_else(|| {
                    if name != "Verb" {
                        return None;
                    }
                    paragraph.as_deref_mut()?.verb_end(text, pos, line_end)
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

    pub(crate) fn literal_spans(text: &'a str) -> Vec<Range<usize>> {
        if !may_contain_literal(text) {
            return Vec::new();
        }
        Self::scan(text, text.len(), true, None).literals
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

/// Read source lines, caching the paragraph boundary for multiline literals.
pub(crate) struct Source<'a> {
    rest: &'a str,
    paragraph: Paragraph,
}

impl<'a> Source<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            rest: text,
            paragraph: Paragraph::default(),
        }
    }

    /// Skip lines that cannot contain literals or change the verbatim or
    /// ignore state.
    pub(crate) fn next_relevant(
        &mut self,
        allow_literals: bool,
    ) -> Option<(Line<'a>, bool)> {
        let bytes = self.rest.as_bytes();
        let command =
            memchr::memchr2_iter(b'\\', b'%', bytes).find(|&index| {
                let rest = &bytes[index..];
                rest.starts_with(IGNORE_MARKER.as_bytes())
                    || rest.starts_with(b"\\begin{")
                    || rest.starts_with(b"\\end{")
                    || rest[0] == b'\\' && is_literal_command(&rest[1..])
            })?;
        let start = self.rest[..command]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        self.rest = &self.rest[start..];
        self.paragraph.advance(start);
        self.next(allow_literals)
    }

    pub(crate) fn next(
        &mut self,
        allow_literals: bool,
    ) -> Option<(Line<'a>, bool)> {
        if self.rest.is_empty() {
            return None;
        }
        let first_end = self
            .rest
            .find('\n')
            .map_or(self.rest.len(), |index| index + 1);
        let first_line = &self.rest[..first_end];
        let line = if allow_literals && may_contain_literal(first_line) {
            let mut line = Line::scan(
                self.rest,
                first_end,
                true,
                Some(&mut self.paragraph),
            );
            line.mask_literals();
            line
        } else {
            Line::plain(first_line)
        };
        let len = line.text.len();
        self.rest = &self.rest[len..];
        self.paragraph.advance(len);
        let protected = line.incomplete || len > first_end;
        Some((line, protected))
    }
}

#[derive(Default)]
struct Paragraph {
    end: usize,
    last_brace: Option<usize>,
    last_bracket: Option<usize>,
}

impl Paragraph {
    fn advance(&mut self, len: usize) {
        if self.end == 0 {
            return;
        }
        self.end = self.end.saturating_sub(len);
        for offset in [&mut self.last_brace, &mut self.last_bracket]
            .into_iter()
            .flatten()
        {
            *offset = offset.saturating_sub(len);
        }
    }

    fn verb_end(
        &mut self,
        text: &str,
        start: usize,
        line_end: usize,
    ) -> Option<usize> {
        if self.end < line_end {
            *self = Self {
                end: paragraph_end(text, line_end),
                ..Self::default()
            };
        }
        let paragraph = &text[..self.end];
        let rest = &paragraph[start..];
        let argument = rest
            .strip_prefix('*')
            .unwrap_or(rest)
            .trim_start_matches([' ', '\t']);
        let closer = match argument.as_bytes().first() {
            Some(b'{') => Some(('}', &mut self.last_brace)),
            Some(b'[') => Some((']', &mut self.last_bracket)),
            _ => None,
        };
        if let Some((close, last_close)) = closer {
            let last_close = last_close.get_or_insert_with(|| {
                paragraph.rfind(close).map_or(0, |index| index + 1)
            });
            if *last_close <= start {
                return None;
            }
        }
        literal_end("Verb", rest).map(|suffix| self.end - suffix.len())
    }
}

/// Scan a line of a `.bib` file, given the number of open braces and whether
/// a quoted field value is open at its start. Return where a comment begins
/// and whether a quoted value is still open at the end of the line.
///
/// The braces of an entry are open around its fields, so at least two braces
/// are open inside a braced value. Quotes inside such a value are plain text.
fn scan_bib(
    line: &str,
    mut brace_depth: i16,
    mut in_quotes: bool,
) -> (Option<usize>, bool) {
    for (index, byte) in line.bytes().enumerate() {
        match byte {
            b'{' => brace_depth += 1,
            b'}' => {
                brace_depth = (brace_depth - 1).max(0);
                in_quotes &= brace_depth > 0;
            }
            b'"' if brace_depth == 1 => in_quotes = !in_quotes,
            b'%' if brace_depth <= 1 && !in_quotes => {
                return (Some(index), in_quotes);
            }
            _ => {}
        }
    }
    (None, in_quotes)
}

pub(crate) fn may_contain_literal(text: &str) -> bool {
    let bytes = text.as_bytes();
    memchr::memchr_iter(b'\\', bytes)
        .any(|index| is_literal_command(&bytes[index + 1..]))
}

/// Check if a command name (after the backslash) starts with `verb`,
/// `Verb`, `mint`, `lstinline`, `url`, `nolinkurl` or `href`.
///
/// URL arguments only need protecting from being read as comments,
/// so URL commands count only when a `%` follows them on the same line.
pub(crate) fn is_literal_command(rest: &[u8]) -> bool {
    match rest.first() {
        Some(b'v' | b'V') => rest[1..].starts_with(b"erb"),
        Some(b'm') => rest.starts_with(b"mint"),
        Some(b'l') => rest.starts_with(b"lstinline"),
        Some(b'u') => rest.starts_with(b"url") && percent_on_line(rest),
        Some(b'n') => rest.starts_with(b"nolinkurl") && percent_on_line(rest),
        Some(b'h') => rest.starts_with(b"href") && percent_on_line(rest),
        _ => false,
    }
}

/// Check if the character at an index follows an odd number of backslashes,
/// so belongs to a control symbol such as `\%` or `\\`.
pub(crate) fn is_escaped(bytes: &[u8], index: usize) -> bool {
    let escapes = bytes[..index]
        .iter()
        .rev()
        .take_while(|&&byte| byte == b'\\')
        .count();
    escapes % 2 == 1
}

fn percent_on_line(rest: &[u8]) -> bool {
    let line = memchr::memchr(b'\n', rest).map_or(rest, |end| &rest[..end]);
    memchr::memchr(b'%', line).is_some()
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
    if matches!(name, "url" | "nolinkurl" | "href") {
        return url_end(name, rest);
    }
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

/// Return the text after the URL argument of `\url`, `\nolinkurl` or `\href`.
/// Only the URL is literal; the link text of `\href` is formatted as usual.
fn url_end<'a>(name: &str, rest: &'a str) -> Option<&'a str> {
    let mut rest = rest.trim_start_matches([' ', '\t']);
    if name == "href" {
        if let Some(options) = rest.strip_prefix('[') {
            rest = after_group(options, '[', ']', false)?
                .trim_start_matches([' ', '\t']);
        }
    }
    let delimiter = rest.chars().next()?;
    let payload = &rest[delimiter.len_utf8()..];
    match delimiter {
        '{' => after_group(payload, '{', '}', true),
        // `\url` also accepts verb-style delimiters.
        _ if name != "href"
            && !delimiter.is_whitespace()
            && !delimiter.is_alphanumeric()
            && delimiter != '}' =>
        {
            let end = payload.find(delimiter)?;
            Some(&payload[end + delimiter.len_utf8()..])
        }
        _ => None,
    }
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
