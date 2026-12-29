//! Formatting tables

use crate::comments::is_escaped;
use crate::format::{Pattern, State};
use crate::regexes::{ENV_BEGIN, ENV_END, RE_DOUBLE_SPACES};
use crate::LINE_END;
use std::ops::Range;

// Remove all double spaces from the table
fn remove_double_spaces(text: &str, masked: &str) -> (String, String) {
    let mut output = String::with_capacity(text.len());
    let mut mask = String::with_capacity(masked.len());
    let mut start = 0;
    for m in RE_DOUBLE_SPACES.find_iter(masked) {
        let end = m.start() + m.as_str().trim_end_matches(' ').len() + 1;
        output.push_str(&text[start..end]);
        mask.push_str(&masked[start..end]);
        start = m.end();
    }
    output.push_str(&text[start..]);
    mask.push_str(&masked[start..]);
    (output, mask)
}

// Add line breaks after "\\"
fn add_line_breaks(text: &str, masked: &str) -> (String, String) {
    let mut new_text = String::new();
    let mut new_mask = String::new();
    for (line, mask) in text.lines().zip(masked.lines()) {
        let indent = mask.len() - mask.trim_start().len();
        let mut start = 0;
        // Each split moves the start forward, so this always finishes
        while let Some(offset) = mask[start..].find(r"\\ ") {
            let split = start + offset + 2;
            let next_row = mask[split..].trim_start();
            if next_row.is_empty() {
                break;
            }
            for (input, output) in
                [(line, &mut new_text), (mask, &mut new_mask)]
            {
                output.push_str(&input[start..split]);
                output.push_str(LINE_END);
                output.push_str(&input[..indent]);
            }
            start = mask.len() - next_row.len();
        }
        for (input, output) in [(line, &mut new_text), (mask, &mut new_mask)] {
            output.push_str(&input[start..]);
            output.push_str(LINE_END);
        }
    }
    (new_text, new_mask)
}

struct Row<'a> {
    text: &'a str,
    separators: Vec<usize>,
}

impl<'a> Row<'a> {
    fn new(text: &'a str, masked: &str) -> Self {
        let bytes = masked.as_bytes();
        let separators = masked
            .match_indices('&')
            .map(|(index, _)| index)
            .filter(|&index| index == 0 || bytes[index - 1] != b'\\')
            .collect();
        Self { text, separators }
    }

    /// Yield the cells that end in an alignment separator.
    fn cells(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.separators.iter().scan(0, move |start, &end| {
            let cell = &self.text[*start..end];
            *start = end + 1;
            Some(cell)
        })
    }
}

fn align_rows(text: &str, masked: &str, tables: &[String]) -> String {
    let rows: Vec<_> = text
        .lines()
        .zip(masked.lines())
        .map(|(line, mask)| Row::new(line, mask))
        .collect();

    // Each nested table is aligned independently of its parent
    let groups = nesting_groups(masked, tables);
    let mut widths: Vec<Vec<usize>> = vec![vec![]; groups.len()];
    for (row, &group) in rows.iter().zip(&groups) {
        let widths = &mut widths[group];
        for (column, cell) in row.cells().enumerate() {
            if column == widths.len() {
                widths.push(0);
            }
            widths[column] = widths[column].max(cell.chars().count());
        }
    }

    let mut output = String::with_capacity(text.len());
    for (row, &group) in rows.iter().zip(&groups) {
        for (cell, width) in row.cells().zip(&widths[group]) {
            output.push_str(cell);
            output
                .extend(std::iter::repeat_n(' ', width - cell.chars().count()));
            output.push('&');
        }

        let tail = row.separators.last().map_or(0, |index| index + 1);
        output.push_str(&row.text[tail..]);
        output.push_str(LINE_END);
    }
    output
}

/// Assign each line of a table to the (possibly nested) table it belongs to.
///
/// The outermost table is group 0 and each nested table gets a new group.
/// Lines opening or closing a nested table belong to the enclosing table.
fn nesting_groups(masked: &str, tables: &[String]) -> Vec<usize> {
    let mut stack: Vec<usize> = vec![];
    let mut count = 0;
    masked
        .lines()
        .map(|line| {
            let (opens, closes) = count_table_delims(line, tables);
            for _ in 0..closes.saturating_sub(opens) {
                stack.pop();
            }
            let group = stack.last().copied().unwrap_or(0);
            for _ in 0..opens.saturating_sub(closes) {
                if !stack.is_empty() {
                    count += 1;
                }
                stack.push(count);
            }
            group
        })
        .collect()
}

/// Find the end of the last table opener on a line, including its arguments
fn last_opener_end(mask: &str, tables: &[String]) -> Option<usize> {
    let bytes = mask.as_bytes();
    let mut last = None;
    for index in memchr::memchr_iter(b'\\', bytes) {
        let Some(name) = mask[index + 1..].strip_prefix("begin{") else {
            continue;
        };
        let Some(table) = tables.iter().find(|table| {
            name.strip_prefix(table.as_str())
                .is_some_and(|r| r.starts_with('}'))
        }) else {
            continue;
        };
        // Skip any arguments directly after the opener
        let mut end = index + "\\begin{".len() + table.len() + 1;
        while let Some(&open) = bytes.get(end) {
            let close = match open {
                b'{' => b'}',
                b'[' => b']',
                _ => break,
            };
            let mut depth = 0;
            let Some(offset) = bytes[end..].iter().position(|&b| {
                if b == open {
                    depth += 1;
                } else if b == close {
                    depth -= 1;
                }
                depth == 0
            }) else {
                break;
            };
            end += offset + 1;
        }
        last = Some(end);
    }
    last
}

// Move cells following a table opener onto their own line, so that they are
// aligned with the rest of that table
fn split_after_openers(
    text: &str,
    masked: &str,
    tables: &[String],
    indent: &str,
) -> (String, String) {
    let mut new_text = String::with_capacity(text.len());
    let mut new_mask = String::with_capacity(masked.len());
    for (line, mask) in text.lines().zip(masked.lines()) {
        let split = last_opener_end(mask, tables).filter(|&end| {
            let rest = mask[end..].trim_start();
            !rest.starts_with('%')
                && !Row::new(&line[end..], &mask[end..]).separators.is_empty()
        });
        // Take the offsets from the mask so that both stay aligned
        let offsets = split.map(|end| {
            let leading = mask.len() - mask.trim_start().len();
            let before = mask[..end].trim_end().len();
            let after = mask.len() - mask[end..].trim_start().len();
            (leading, before, after)
        });
        for (input, output) in [(line, &mut new_text), (mask, &mut new_mask)] {
            if let Some((leading, before, after)) = offsets {
                output.push_str(&input[..before]);
                output.push_str(LINE_END);
                output.push_str(&input[..leading]);
                output.push_str(indent);
                output.push_str(&input[after..]);
            } else {
                output.push_str(input);
            }
            output.push_str(LINE_END);
        }
    }
    (new_text, new_mask)
}

// Format a single table
fn format_table(
    text: &str,
    masked: &str,
    tables: &[String],
    indent: &str,
) -> String {
    let (text, masked) = remove_double_spaces(text, masked);
    let (text, masked) = split_after_openers(&text, &masked, tables, indent);
    let (text, masked) = add_line_breaks(&text, &masked);
    align_rows(&text, &masked, tables)
}

// Count the table environments opened and closed on a line
fn count_table_delims(line: &str, tables: &[String]) -> (usize, usize) {
    let mut opens = 0;
    let mut closes = 0;
    for index in memchr::memchr_iter(b'\\', line.as_bytes()) {
        let rest = &line[index + 1..];
        let (name, count) = if let Some(name) = rest.strip_prefix("begin{") {
            (name, &mut opens)
        } else if let Some(name) = rest.strip_prefix("end{") {
            (name, &mut closes)
        } else {
            continue;
        };
        if tables.iter().any(|table| {
            name.strip_prefix(table).is_some_and(|r| r.starts_with('}'))
        }) {
            *count += 1;
        }
    }
    (opens, closes)
}

// Locate the byte ranges of the lines of all the outermost tables in the
// text, excluding the final line break
fn find_table_positions(text: &str, tables: &[String]) -> Vec<Range<usize>> {
    // Only lines with an environment delimiter can change the depth, so jump
    // between the next begin and end commands.
    let bytes = text.as_bytes();
    let begins = memchr::memmem::Finder::new(ENV_BEGIN);
    let ends = memchr::memmem::Finder::new(ENV_END);
    let next = |finder: &memchr::memmem::Finder<'_>, from: usize| {
        finder.find(&bytes[from..]).map_or(text.len(), |i| from + i)
    };
    let mut table_positions = vec![];
    let mut begin: usize = 0;
    let mut depth: usize = 0;
    let mut next_begin = next(&begins, 0);
    let mut next_end = next(&ends, 0);
    loop {
        let index = next_begin.min(next_end);
        if index == text.len() {
            break;
        }
        let before = &bytes[..index];
        let start = memchr::memrchr(b'\n', before).map_or(0, |i| i + 1);
        let end = memchr::memchr(b'\n', &bytes[index..])
            .map_or(text.len(), |i| index + i);
        let (opens, closes) = count_table_delims(&text[start..end], tables);
        if depth == 0 && opens > closes {
            begin = start;
        }
        let previous_depth = depth;
        depth = (depth + opens).saturating_sub(closes);
        if previous_depth > 0 && depth == 0 {
            let end = start + text[start..end].trim_end_matches('\r').len();
            table_positions.push(begin..end);
        }
        if next_begin < end {
            next_begin = next(&begins, end);
        }
        if next_end < end {
            next_end = next(&ends, end);
        }
    }
    table_positions
}

/// How to hide a line of text from table formatting
pub enum LineMask {
    /// Hide the whole line, which is verbatim or ignored
    Raw,
    /// Hide the literals in the line, as given by this masked copy of it
    Text(String),
}

// Apply the masks to the given lines and hide comments, keeping byte
// positions, so that table formatting neither detects nor changes them
fn mask_lines(text: &str, masks: &[(usize, LineMask)]) -> String {
    let mut masked = text.as_bytes().to_vec();
    let ends = memchr::memchr_iter(b'\n', text.as_bytes())
        .chain(std::iter::once(text.len()));
    let mut masks = masks.iter().peekable();
    let mut start = 0;
    for (index, end) in ends.enumerate() {
        let Some((next, mask)) = masks.peek() else {
            break;
        };
        if *next == index {
            masks.next();
            // Trailing spaces may have been removed since masking.
            let len = text[start..end].trim_end_matches('\r').len();
            let line = &mut masked[start..start + len];
            match mask {
                LineMask::Raw => line.fill(b'.'),
                LineMask::Text(mask) => {
                    let len = len.min(mask.len());
                    line[..len].copy_from_slice(&mask.as_bytes()[..len]);
                }
            }
        }
        start = end + 1;
    }
    mask_comments(&mut masked);
    String::from_utf8(masked).expect("Masks only replace text with dots")
}

// Hide the text of each comment, keeping its percent sign. Percent signs in
// literals should already be masked.
fn mask_comments(masked: &mut [u8]) {
    let mut start = 0;
    while let Some(offset) = memchr::memchr(b'%', &masked[start..]) {
        let index = start + offset;
        start = index + 1;
        if is_escaped(masked, index) {
            continue;
        }
        let end = memchr::memchr(b'\n', &masked[start..])
            .map_or(masked.len(), |i| start + i);
        masked[start..end].fill(b'.');
        start = end;
    }
}

/// Format all the tables in the text, leaving masked text and comments
/// unchanged.
#[must_use]
pub fn format_tables(
    text: &str,
    tables: &[String],
    indent: &str,
    masks: &[(usize, LineMask)],
) -> String {
    // Mask first, as a table opener in a literal would hide later tables.
    let mask = &mask_lines(text, masks);
    let table_positions = find_table_positions(mask, tables);
    if table_positions.is_empty() {
        return text.to_string();
    }

    let mut new_text = String::with_capacity(text.len());
    let mut next = 0;
    for range in table_positions {
        new_text.push_str(&text[next..range.start]);
        new_text.push_str(&format_table(
            &text[range.clone()],
            &mask[range.clone()],
            tables,
            indent,
        ));
        // Each formatted row already ends with a line break.
        next = text[range.end..]
            .find('\n')
            .map_or(text.len(), |index| range.end + index + 1);
    }
    new_text.push_str(&text[next..]);
    if !new_text.ends_with('\n') {
        new_text.push_str(LINE_END);
    }
    new_text
}

/// Information on the table state of a line
#[derive(Clone, Debug)]
pub struct Table {
    /// The number of tables enclosing the end of the line
    pub depth: usize,
    /// Whether the line appears to be in a table
    pub visual: bool,
}

impl Table {
    /// Construct a new table state
    #[must_use]
    pub const fn new() -> Self {
        Self {
            depth: 0,
            visual: false,
        }
    }
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

// Check if a line is inside a table
#[must_use]
pub fn is_inside_table(
    line: &str,
    state: &State,
    pattern: &Pattern,
    tables: &[String],
) -> Table {
    let (opens, closes) =
        if pattern.contains_env_begin || pattern.contains_env_end {
            count_table_delims(line, tables)
        } else {
            (0, 0)
        };
    let depth = (state.table.depth + opens).saturating_sub(closes);
    let visual = opens > 0 || state.table.depth > 0;
    Table { depth, visual }
}
