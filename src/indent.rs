//! Utilities for indenting source lines

use crate::args::Args;
use crate::comments::Line;
use crate::environment::EnvironmentMatcher;
use crate::format::{Pattern, State};
use crate::logging::{record_line_log, Log};
use crate::regexes::{ENV_BEGIN, ENV_END, ITEM, VERBS};
use core::cmp::max;
use log::Level;
use log::LevelFilter;
use std::path::Path;

/// Opening delimiters
const OPENS: [char; 3] = ['{', '(', '['];
/// Closing delimiters
const CLOSES: [char; 3] = ['}', ')', ']'];

/// Information on the indentation state of a line
#[derive(Debug, Clone)]
pub struct Indent {
    /// The indentation level of a line
    pub actual: i8,
    /// The visual indentation level of a line
    pub visual: i8,
}

impl Indent {
    /// Construct a new indentation state
    #[must_use]
    pub const fn new() -> Self {
        Self {
            actual: 0,
            visual: 0,
        }
    }
}

impl Default for Indent {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) struct IndentEnvironments<T> {
    lists: EnvironmentMatcher<T>,
    no_indent: EnvironmentMatcher<T>,
}

impl IndentEnvironments<Vec<String>> {
    pub(crate) fn new(lists: &[String], no_indent: &[String]) -> Self {
        Self {
            lists: EnvironmentMatcher::new(lists),
            no_indent: EnvironmentMatcher::new(no_indent),
        }
    }
}

/// Return the indentation change for the next line and the current line's dedent.
#[inline]
fn environment_indent(
    line: &str,
    pattern: &Pattern,
    previous: i8,
    environments: &IndentEnvironments<impl AsRef<[String]>>,
) -> (i8, i8) {
    if !(pattern.contains_env_begin
        || pattern.contains_env_end
        || pattern.contains_item)
    {
        return (0, 0);
    }
    if pattern.contains_verb && VERBS.iter().any(|x| line.contains(x)) {
        return (0, 0);
    }

    let begins = pattern.contains_env_begin && line.contains(ENV_BEGIN);
    let ends = pattern.contains_env_end && line.contains(ENV_END);
    let closing = if ends && !environments.no_indent.ends_on(line) {
        1 + i8::from(environments.lists.ends_on(line))
    } else {
        0
    };
    let change = if begins {
        if environments.no_indent.begins_on(line) {
            0
        } else {
            1 + i8::from(environments.lists.begins_on(line))
        }
    } else {
        -closing
    };
    let dedent = if previous == 0 {
        0
    } else if ends {
        closing
    } else {
        i8::from(pattern.contains_item && line.contains(ITEM))
    };
    (change, dedent)
}

/// Calculate delimiter-based indent and dedent together for performance
fn get_diff_back_delim(line: &str) -> (i8, i8) {
    let mut diff: i8 = 0;
    let mut back: i8 = 0;
    for c in line.chars() {
        diff -= i8::from(OPENS.contains(&c));
        diff += i8::from(CLOSES.contains(&c));
        back = max(diff, back);
    }
    (-diff, back)
}

/// Calculates the indent for `line` based on its contents.
/// This functions saves the calculated [Indent], which might be
/// negative, to the given [State], and then ensures that the returned
/// [Indent] is non-negative.
#[allow(clippy::too_many_arguments)]
pub fn calculate_indent(
    line: &str,
    state: &mut State,
    logs: &mut Vec<Log>,
    file: &Path,
    args: &Args,
    pattern: &Pattern,
    lists_begin: &[String],
    lists_end: &[String],
    no_indent_envs_begin: &[String],
    no_indent_envs_end: &[String],
) -> Indent {
    calculate_line_indent(
        Line::new(line, pattern),
        state,
        logs,
        file,
        args,
        pattern,
        &IndentEnvironments {
            lists: EnvironmentMatcher::from_markers(lists_begin, lists_end),
            no_indent: EnvironmentMatcher::from_markers(
                no_indent_envs_begin,
                no_indent_envs_end,
            ),
        },
    )
}

pub(crate) fn calculate_line_indent(
    line: Line<'_>,
    state: &mut State,
    logs: &mut Vec<Log>,
    file: &Path,
    args: &Args,
    pattern: &Pattern,
    environments: &IndentEnvironments<impl AsRef<[String]>>,
) -> Indent {
    let code = line.code();
    let previous = state.indent.actual;
    let (change, dedent) =
        environment_indent(code, pattern, previous, environments);
    let (delimiter_change, delimiter_dedent) = get_diff_back_delim(code);
    let mut indent = Indent {
        actual: previous + (change + delimiter_change),
        visual: previous - (dedent + delimiter_dedent),
    };

    // Record the indent to the logs.
    if args.verbosity == LevelFilter::Trace {
        record_line_log(
            logs,
            Level::Trace,
            file,
            state.linum_new,
            state.linum_old,
            line.text,
            &format!(
                "Indent: actual = {}, visual = {}:",
                indent.actual, indent.visual
            ),
        );
    }

    // Save the indent to the state. Note, this indent might be negative;
    // it is saved without correction so that this is
    // not forgotten for the next iterations.
    state.indent = indent.clone();

    // Update the last zero-indented line for use in error messages.
    if indent.visual == 0 && state.linum_new > state.linum_last_zero_indent {
        state.linum_last_zero_indent = state.linum_new;
    }

    // However, we can't negatively indent a line.
    // So we log the negative indent and reset the values to 0.
    if (indent.visual < 0) || (indent.actual < 0) {
        record_line_log(
            logs,
            Level::Warn,
            file,
            state.linum_new,
            state.linum_old,
            line.text,
            "Indent is negative.",
        );
        indent.actual = indent.actual.max(0);
        indent.visual = indent.visual.max(0);

        // If this is the first negatively indented line, record in the state
        if state.linum_first_negative_indent.is_none() {
            state.linum_first_negative_indent = Some(state.linum_new);
        }
    }

    indent
}

/// A finished line and the indentation to write before its text.
pub(crate) struct OutputLine<'a> {
    text: &'a str,
    indent_chars: usize,
}

impl<'a> OutputLine<'a> {
    pub(crate) const fn unchanged(text: &'a str) -> Self {
        Self {
            text,
            indent_chars: 0,
        }
    }

    /// Use `trimmed` from the width check to decide whether to replace the indent.
    pub(crate) fn indented(
        text: &'a str,
        trimmed: &'a str,
        indent_chars: usize,
    ) -> Self {
        if trimmed.is_empty() {
            return Self::unchanged(trimmed);
        }

        let leading = &text[..text.len() - trimmed.len()];
        if leading.chars().count() == indent_chars {
            Self::unchanged(text)
        } else {
            Self {
                text: trimmed,
                indent_chars,
            }
        }
    }

    pub(crate) fn write_to(self, output: &mut String, indent_char: char) {
        output.extend(std::iter::repeat_n(indent_char, self.indent_chars));
        output.push_str(self.text);
    }
}

/// Apply the given indentation to a line
#[must_use]
pub fn apply_indent(
    line: &str,
    indent: &Indent,
    args: &Args,
    indent_char: &str,
) -> String {
    #[allow(clippy::cast_sign_loss)]
    let indent_chars =
        (i16::from(indent.visual) * i16::from(args.tabsize)) as usize;
    let line = OutputLine::indented(line, line.trim_start(), indent_chars);

    let mut new_line =
        String::with_capacity(line.text.len() + line.indent_chars);
    for idx in 0..line.indent_chars {
        new_line.insert_str(idx, indent_char);
    }
    new_line.insert_str(line.indent_chars, line.text);
    new_line
}
