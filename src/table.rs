//! Formatting tables

use crate::comments::{may_contain_literal, Source};
use crate::format::{Pattern, State};
use crate::regexes::TABLES;
use crate::LINE_END;
use regex::Regex;
use std::ops::Range;

// Remove all double spaces from the table
fn remove_double_spaces(text: &str, masked: &str) -> (String, String) {
    let re = Regex::new(r"(\S) {2,}").unwrap();
    let mut output = String::with_capacity(text.len());
    let mut mask = String::with_capacity(masked.len());
    let mut start = 0;
    for m in re.find_iter(masked) {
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
    let re_break = Regex::new(r"\\\\ .*\S").unwrap();
    let mut new_text = String::new();
    let mut new_mask = String::new();
    for (line, mask) in text.lines().zip(masked.lines()) {
        let indent = mask.len() - mask.trim_start().len();
        let mut start = 0;
        let mut end = mask.len();
        for _ in 0..11 {
            let Some(row_end) = re_break.find(&mask[start..end]) else {
                break;
            };
            let split = start + row_end.start() + 2;
            for (input, output) in
                [(line, &mut new_text), (mask, &mut new_mask)]
            {
                output.push_str(&input[start..split]);
                output.push_str(LINE_END);
                output.push_str(&input[..indent]);
            }
            end = start + row_end.end();
            start = end - mask[split..end].trim_start().len();
        }
        for (input, output) in [(line, &mut new_text), (mask, &mut new_mask)] {
            output.push_str(&input[start..end]);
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

fn align_rows(text: &str, masked: &str) -> String {
    let rows: Vec<_> = text
        .lines()
        .zip(masked.lines())
        .map(|(line, mask)| Row::new(line, mask))
        .collect();

    // Each nested table is aligned independently of its parent
    let groups = nesting_groups(masked);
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
fn nesting_groups(masked: &str) -> Vec<usize> {
    let mut stack: Vec<usize> = vec![];
    let mut count = 0;
    masked
        .lines()
        .map(|line| {
            let (opens, closes) = count_table_delims(line);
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

// Format a single table
fn format_table(text: &str, masked: &str) -> String {
    let (text, masked) = remove_double_spaces(text, masked);
    let (text, masked) = add_line_breaks(&text, &masked);
    align_rows(&text, &masked)
}

// Count the table environments opened and closed on a line
fn count_table_delims(line: &str) -> (usize, usize) {
    let mut opens = 0;
    let mut closes = 0;
    for (index, _) in line.match_indices('{') {
        let name = &line[index + 1..];
        let is_table = TABLES.iter().any(|table| {
            name.strip_prefix(table).is_some_and(|r| r.starts_with('}'))
        });
        if is_table {
            let command = &line[..index];
            if command.ends_with("\\begin") {
                opens += 1;
            } else if command.ends_with("\\end") {
                closes += 1;
            }
        }
    }
    (opens, closes)
}

// Locate the line ranges of all the outermost tables in the text
fn find_table_positions(text: &str) -> Vec<(usize, usize)> {
    let mut table_positions = vec![];
    let mut begin: usize = 0;
    let mut depth: usize = 0;
    for (linum, line) in text.lines().enumerate() {
        let (opens, closes) = count_table_delims(line);
        if depth == 0 && opens > closes {
            begin = linum;
        }
        let previous_depth = depth;
        depth = (depth + opens).saturating_sub(closes);
        if previous_depth > 0 && depth == 0 {
            table_positions.push((begin, linum));
        }
    }
    table_positions
}

fn mask_table_literals(text: &str) -> String {
    let mut masked = String::with_capacity(text.len());
    let mut source = Source::new(text);
    while let Some((line, _)) = source.next(true) {
        masked.push_str(line.masked());
    }
    masked
}

// Format all the tables in the text
#[must_use]
pub fn format_tables(text: &str) -> String {
    format_tables_with_protected(text, &[])
}

/// Format tables without treating protected lines as table syntax.
pub(crate) fn format_tables_with_protected(
    text: &str,
    protected: &[Range<usize>],
) -> String {
    // The mask must retain byte and line offsets into the original text.
    let protected_mask = (!protected.is_empty()).then(|| {
        let mut mask = text.to_owned();
        for range in protected {
            let blank: String = text[range.clone()]
                .bytes()
                .map(|byte| if byte == b'\n' { '\n' } else { ' ' })
                .collect();
            mask.replace_range(range.clone(), &blank);
        }
        mask
    });
    let syntax = protected_mask.as_deref().unwrap_or(text);
    let literal_mask =
        may_contain_literal(syntax).then(|| mask_table_literals(syntax));
    let mask = literal_mask.as_deref().unwrap_or(syntax);
    let table_positions = find_table_positions(mask);
    if table_positions.is_empty() {
        return text.to_string();
    }

    let lines: Vec<&str> = text.lines().collect();
    let masks: Vec<&str> = mask.lines().collect();
    let mut new_text = String::with_capacity(text.len());
    let push_lines = |new_text: &mut String, lines: &[&str]| {
        for line in lines {
            new_text.push_str(line);
            new_text.push_str(LINE_END);
        }
    };

    let mut next = 0;
    for (begin, end) in table_positions {
        push_lines(&mut new_text, &lines[next..begin]);
        let table_text = lines[begin..=end].join(LINE_END);
        let table_mask = masks[begin..=end].join(LINE_END);
        new_text.push_str(&format_table(&table_text, &table_mask));
        next = end + 1;
    }
    push_lines(&mut new_text, &lines[next..]);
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
pub fn is_inside_table(line: &str, state: &State, pattern: &Pattern) -> Table {
    let (opens, closes) =
        if pattern.contains_env_begin || pattern.contains_env_end {
            count_table_delims(line)
        } else {
            (0, 0)
        };
    let depth = (state.table.depth + opens).saturating_sub(closes);
    let visual = opens > 0 || state.table.depth > 0;
    Table { depth, visual }
}
