//! Formatting tables

use crate::comments::{may_contain_literal, Line};
use crate::format::{Pattern, State};
use crate::regexes::{TABLES_BEGIN, TABLES_END};
use crate::LINE_END;
use itertools::Itertools;
use regex::Regex;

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
    let columns = rows
        .iter()
        .map(|row| row.separators.len())
        .max()
        .unwrap_or(0);
    let mut widths = vec![0; columns];
    for row in &rows {
        for (cell, width) in row.cells().zip(&mut widths) {
            *width = (*width).max(cell.len());
        }
    }

    let mut output = String::with_capacity(text.len());
    for row in rows {
        for (cell, width) in row.cells().zip(&widths) {
            output.push_str(cell);
            output.extend(std::iter::repeat_n(' ', width - cell.len()));
            output.push('&');
        }

        let tail = row.separators.last().map_or(0, |index| index + 1);
        output.push_str(&row.text[tail..]);
        output.push_str(LINE_END);
    }
    output
}

// Format a single table
fn format_table(text: &str, masked: &str) -> String {
    let (text, masked) = remove_double_spaces(text, masked);
    let (text, masked) = add_line_breaks(&text, &masked);
    align_rows(&text, &masked)
}

fn contains_table_begin(line: &str) -> bool {
    TABLES_BEGIN.iter().any(|r| line.contains(r))
}

fn contains_table_end(line: &str) -> bool {
    TABLES_END.iter().any(|r| line.contains(r))
}

// Locate all the tables in the text
fn find_table_positions(text: &str) -> Vec<(usize, usize)> {
    let mut table_positions = vec![];
    let mut begin: usize = 0;
    let mut end: usize;
    for (linum, line) in text.lines().enumerate() {
        if contains_table_begin(line) {
            begin = linum;
        } else if contains_table_end(line) {
            end = linum;
            table_positions.push((begin, end));
        }
    }
    table_positions
}

fn mask_table_literals(mut text: &str) -> String {
    let mut masked = String::with_capacity(text.len());
    while !text.is_empty() {
        let (line, _) = Line::source(text, true);
        masked.push_str(line.masked());
        text = &text[line.text.len()..];
    }
    masked
}

// Format all the tables in the text
#[must_use]
pub fn format_tables(text: &str) -> String {
    let mask = may_contain_literal(text).then(|| mask_table_literals(text));
    let mask = mask.as_deref().unwrap_or(text);
    let table_positions = find_table_positions(mask);
    if table_positions.is_empty() {
        return text.to_string();
    }

    let first_table_begin = table_positions[0].0;
    let mut new_text: String =
        text.lines().take(first_table_begin).join(LINE_END);
    new_text.push_str(LINE_END);

    for (t, table_position) in table_positions.iter().enumerate() {
        // format each table
        let begin = table_position.0;
        let end = table_position.1;
        let table_text: String = text
            .lines()
            .skip(begin)
            .take(end - begin + 1)
            .join(LINE_END);
        let table_mask = mask
            .lines()
            .skip(begin)
            .take(end - begin + 1)
            .join(LINE_END);
        let new_table_text = format_table(&table_text, &table_mask);
        new_text.push_str(&new_table_text);

        // format text following each table
        let next_table_begin = if t + 1 < table_positions.len() {
            table_positions[t + 1].0
        } else {
            text.lines().count()
        };
        let next_text: String = text
            .lines()
            .skip(end + 1)
            .take(next_table_begin - end - 1)
            .join(LINE_END);
        new_text.push_str(&next_text);
        new_text.push_str(LINE_END);
    }

    new_text
}

/// Information on the table state of a line
#[derive(Clone, Debug)]
pub struct Table {
    /// Whether the line is in a table
    pub actual: bool,
    /// Whether the line appears to be in a table
    pub visual: bool,
}

impl Table {
    /// Construct a new table state
    #[must_use]
    pub const fn new() -> Self {
        Self {
            actual: false,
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
    let begin = pattern.contains_env_begin && contains_table_begin(line);
    let end = pattern.contains_env_end && contains_table_end(line);
    let actual: bool;
    let visual: bool;
    if begin {
        actual = true;
        visual = true;
    } else if end {
        actual = false;
        visual = true;
    } else {
        actual = state.table.actual;
        visual = state.table.actual;
    }

    Table { actual, visual }
}
