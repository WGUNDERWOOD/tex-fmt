//! Formatting tables

use crate::format::{Pattern, State};
use crate::regexes::{TABLES_BEGIN, TABLES_END};
use crate::LINE_END;
use itertools::Itertools;
use regex::Regex;

// Remove all double spaces from the table
fn remove_double_spaces(text: &str) -> String {
    let re = Regex::new(r"(\S) {2,}").unwrap();
    re.replace_all(text, "$1 ").to_string()
}

// Add line breaks after "\\"
fn add_line_breaks(text: &str) -> (String, bool) {
    let re_break = Regex::new(r"\\\\ .*\S").unwrap();
    let re_indent = Regex::new(r"^\s*\S").unwrap();
    let re_first_non_white = Regex::new(r"\S.*").unwrap();
    let re_to_break = Regex::new(r"^.*?\\\\").unwrap();
    let mut new_text = String::new();
    let mut finished: bool = true;
    for line in text.lines() {
        if re_break.is_match(line) {
            finished = false;
            let indent = re_indent.find(line).map_or("", |m| {
                let s = m.as_str();
                &s[..s.len() - 1]
            });
            let next_line_long = re_break.find(line).map_or("", |m| {
                let s = m.as_str();
                &s[2..]
            });
            let next_line = re_first_non_white
                .find(next_line_long)
                .map_or("", |m| m.as_str());
            let this_line = re_to_break.find(line).map_or("", |m| m.as_str());
            new_text.push_str(this_line);
            new_text.push_str(LINE_END);
            new_text.push_str(indent);
            new_text.push_str(next_line);
            new_text.push_str(LINE_END);
        } else {
            new_text.push_str(line);
            new_text.push_str(LINE_END);
        }
    }
    (new_text, finished)
}

struct Row<'a> {
    text: &'a str,
    separators: Vec<usize>,
}

impl<'a> Row<'a> {
    fn new(text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let separators = text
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

fn align_rows(text: &str) -> String {
    let rows: Vec<_> = text.lines().map(Row::new).collect();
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
fn format_table(text: &str) -> String {
    let mut clean_text = remove_double_spaces(text);

    // add line breaks
    let mut finished: bool;
    (clean_text, finished) = add_line_breaks(&clean_text);
    let max_line_break_attempts = 10;
    for _attempt in 0..max_line_break_attempts {
        if finished {
            break;
        }
        (clean_text, finished) = add_line_breaks(&clean_text);
    }

    align_rows(&clean_text)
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

// Format all the tables in the text
#[must_use]
pub fn format_tables(text: &str) -> String {
    let table_positions = find_table_positions(text);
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
        let new_table_text = format_table(&table_text);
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
