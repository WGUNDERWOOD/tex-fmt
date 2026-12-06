//! Core methodology for formatting a file

use crate::args::{Args, TabChar};
use crate::comments::Line;
use crate::ignore::{get_ignore, Ignore};
use crate::indent::{calculate_line_indent, Indent, OutputLine};
use crate::logging::{record_file_log, Log};
use crate::read::{read, read_stdin};
use crate::regexes::{ENV_BEGIN, ENV_END, ITEM, RE_SPLITTING, VERBS};
use crate::subs;
use crate::table::{format_tables, is_inside_table, Table};
use crate::verbatim::{get_verbatim, Verbatim};
use crate::wrap::{needs_wrap, wrap_line};
use crate::write::process_output;
use crate::LINE_END;
use log::Level::{Info, Warn};
use std::borrow::Cow;
use std::iter::zip;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// A slice of the cleaned source waiting to be formatted.
struct PendingLine<'a> {
    linum_old: usize,
    source: &'a str,
    prefix: &'static str,
}

impl<'a> PendingLine<'a> {
    fn text(&self) -> Cow<'a, str> {
        if self.prefix.is_empty() {
            Cow::Borrowed(self.source)
        } else {
            Cow::Owned([self.prefix, self.source].concat())
        }
    }

    /// Take a byte range relative to the line including its generated prefix.
    fn slice(&self, range: Range<usize>) -> Self {
        let prefix_len = self.prefix.len();
        let prefix_start = range.start.min(prefix_len);
        let prefix_end = range.end.min(prefix_len);
        let source_start = range.start.saturating_sub(prefix_len);
        let source_end = range.end.saturating_sub(prefix_len);
        Self {
            linum_old: self.linum_old,
            source: &self.source[source_start..source_end],
            prefix: &self.prefix[prefix_start..prefix_end],
        }
    }
}

/// Central function to format a file
///
/// # Panics
///
/// This function panics upon an unrecoverable formatting error
#[allow(clippy::too_many_lines)]
pub fn format_file(
    old_text: &str,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
) -> String {
    record_file_log(logs, Info, file, "Formatting started.");

    let old_text = clean_text(old_text, args);
    let mut old_lines =
        zip(1.., old_text.lines()).map(|(linum_old, line)| PendingLine {
            linum_old,
            source: line,
            prefix: "",
        });

    // Initialise
    let mut state = State::new();
    let mut queue: Vec<PendingLine<'_>> = vec![];
    let mut new_text = String::with_capacity(2 * old_text.len());

    // Select the character used for indentation.
    let indent_char = match args.tabchar {
        TabChar::Tab => '\t',
        TabChar::Space => ' ',
    };

    // Get special environments
    let lists_begin = get_begins(&args.lists);
    let lists_end = get_ends(&args.lists);
    let verbatims_begin = get_begins(&args.verbatims);
    let verbatims_end = get_ends(&args.verbatims);
    let no_indent_envs_begin = get_begins(&args.no_indent_envs);
    let no_indent_envs_end = get_ends(&args.no_indent_envs);

    while let Some(pending) = queue.pop().or_else(|| old_lines.next()) {
        let text = pending.text();
        let text = text.as_ref();
        let pattern = Pattern::new(text);

        let mut temp_state = state.clone();
        temp_state.linum_old = pending.linum_old;

        let output = if set_ignore_and_report(
            text,
            &mut temp_state,
            logs,
            file,
            &pattern,
            &verbatims_begin,
            &verbatims_end,
        ) {
            OutputLine::unchanged(text)
        } else {
            let mut line = Line::new(text, &pattern);
            // Keep the end offset relative to the queued line after splitting.
            let mut line_end = text.len();

            if let Some(split) = subs::find_line_split(line, &pattern) {
                let [before, after] =
                    subs::split_ranges(&split, &temp_state, file, args, logs);
                queue.push(pending.slice(after));
                line_end = before.end;
                line = line.slice(before);
            }

            let indent = calculate_line_indent(
                line,
                &mut temp_state,
                logs,
                file,
                args,
                &pattern,
                &lists_begin,
                &lists_end,
                &no_indent_envs_begin,
                &no_indent_envs_end,
            );

            let indent_length = usize::try_from(
                i16::from(indent.visual) * i16::from(args.tabsize),
            )
            .expect("Visual indent is non-negative.");

            // Wrap the line before applying the indent, and loop back
            // if the line needed wrapping.
            let trimmed = line.text.trim_start();
            if needs_wrap(trimmed, indent_length, args, &temp_state) {
                let trim_start = line.text.len() - trimmed.len();
                if let Some((offset, prefix)) = wrap_line(
                    line.slice(trim_start..line.text.len()),
                    indent_length,
                    &temp_state,
                    file,
                    args,
                    logs,
                    &pattern,
                ) {
                    let start = line_end - trimmed.len();
                    let split_at = start + offset;
                    queue.push(PendingLine {
                        prefix,
                        ..pending.slice(split_at..line_end)
                    });
                    queue.push(pending.slice(start..split_at));
                    continue;
                }
            }

            OutputLine::indented(line.text, trimmed, indent_length)
        };

        output.write_to(&mut new_text, indent_char);
        new_text.push_str(LINE_END);
        state = temp_state;
        state.linum_new += 1;
    }

    // Warn about indents not returning to zero
    if !indents_return_to_zero(&state) {
        let msg = format!(
            "Indent does not return to zero. Last non-indented line is line {}",
            state.linum_last_zero_indent
        );
        record_file_log(logs, Warn, file, &msg);
    }

    // Warn about first negative indent
    if let Some(n) = state.linum_first_negative_indent {
        let msg = format!(
            "Negative indents. First negatively indented line is line {n}",
        );
        record_file_log(logs, Warn, file, &msg);
    }

    // Format tables
    if args.format_tables {
        new_text = format_tables(&new_text);
    }

    new_text = subs::remove_trailing_spaces(&new_text);
    new_text = subs::remove_trailing_blank_lines(&new_text);
    record_file_log(logs, Info, file, "Formatting complete.");
    new_text
}

fn get_begins(v: &[String]) -> Vec<String> {
    v.iter().map(|l| format!("\\begin{{{l}}}")).collect()
}

fn get_ends(v: &[String]) -> Vec<String> {
    v.iter().map(|l| format!("\\end{{{l}}}")).collect()
}

/// Sets the `ignore`, `verbatim` and `table` flags in the given [State] based
/// on `line` and returns whether `line` should be ignored by formatting.
fn set_ignore_and_report(
    line: &str,
    temp_state: &mut State,
    logs: &mut Vec<Log>,
    file: &Path,
    pattern: &Pattern,
    verbatims_begin: &[String],
    verbatims_end: &[String],
) -> bool {
    temp_state.ignore = get_ignore(line, temp_state, logs, file, true);
    temp_state.verbatim = get_verbatim(
        line,
        temp_state,
        logs,
        file,
        true,
        pattern,
        verbatims_begin,
        verbatims_end,
    );
    temp_state.table = is_inside_table(line, temp_state, pattern);

    temp_state.verbatim.visual || temp_state.ignore.visual
}

/// Cleans the given text by removing extra line breaks and trailing spaces,
/// and also tabs if they shouldn't be used.
fn clean_text(text: &str, args: &Args) -> String {
    let mut text = subs::remove_extra_newlines(text);

    if args.tabchar != TabChar::Tab {
        text = subs::remove_tabs(&text, args);
    }

    text = subs::remove_trailing_spaces(&text);

    text
}

/// Information on the current state during formatting
#[derive(Clone, Debug)]
pub struct State {
    /// Corresponding line number in the original file
    pub linum_old: usize,
    /// Corresponding line number in the formatted file
    pub linum_new: usize,
    /// Ignored status of the current line
    pub ignore: Ignore,
    /// Indentation status of the current line
    pub indent: Indent,
    /// Verbatim status of the current line
    pub verbatim: Verbatim,
    /// Line number in the new file of the last non-indented line
    pub linum_last_zero_indent: usize,
    /// Line number in the new file of the first negatively indented line
    pub linum_first_negative_indent: Option<usize>,
    /// Table status of the current line
    pub table: Table,
}

impl State {
    /// Construct a new default state
    #[must_use]
    pub const fn new() -> Self {
        Self {
            linum_old: 1,
            linum_new: 1,
            ignore: Ignore::new(),
            indent: Indent::new(),
            verbatim: Verbatim::new(),
            linum_last_zero_indent: 1,
            linum_first_negative_indent: None,
            table: Table::new(),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

/// Record whether a line contains certain patterns to avoid recomputing
#[allow(clippy::struct_excessive_bools)]
pub struct Pattern {
    /// Whether a begin environment pattern is present
    pub contains_env_begin: bool,
    /// Whether an end environment pattern is present
    pub contains_env_end: bool,
    /// Whether an item pattern is present
    pub contains_item: bool,
    /// Whether a splitting pattern is present
    pub contains_splitting: bool,
    /// Whether a comment is present
    pub contains_comment: bool,
    /// Whether a verb environment is present
    pub contains_verb: bool,
}

impl Pattern {
    /// Check if a string contains patterns
    #[must_use]
    pub fn new(s: &str) -> Self {
        let contains_splitting = RE_SPLITTING.is_match(s);
        Self {
            contains_env_begin: contains_splitting && s.contains(ENV_BEGIN),
            contains_env_end: contains_splitting && s.contains(ENV_END),
            contains_item: contains_splitting && s.contains(ITEM),
            contains_splitting,
            contains_comment: s.contains('%'),
            contains_verb: VERBS.iter().any(|verb| s.contains(verb)),
        }
    }
}

/// Ensure that the indentation returns to zero at the end of the file
const fn indents_return_to_zero(state: &State) -> bool {
    state.indent.actual == 0
}

/// Run tex-fmt with the provided arguments
pub fn run(args: &Args, logs: &mut Vec<Log>) -> u8 {
    let mut exit_code = 0;
    if args.stdin {
        let stdin_path = PathBuf::from("<stdin>");
        if let Some(text) = read_stdin(logs) {
            let new_text = format_file(&text, &stdin_path, args, logs);
            exit_code =
                process_output(args, &stdin_path, &text, &new_text, logs);
        } else {
            exit_code = 1;
        }
    } else {
        for file in &args.files {
            if let Some(text) = read(file, logs) {
                let new_text = format_file(&text, file, args, logs);
                exit_code |= process_output(args, file, &text, &new_text, logs);
            } else {
                exit_code = 1;
            }
        }
    }
    exit_code
}
