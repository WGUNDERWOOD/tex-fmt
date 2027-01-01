//! Utilities for indenting source lines

use crate::args::Args;
use crate::comments::{is_escaped, Line};
use crate::environment::{count_commands, EnvironmentMatcher};
use crate::format::{section_command, Pattern, State};
use crate::logging::Log;
use crate::regexes::{ENV_BEGIN, ENV_END, ITEM};
use core::cmp::{max, min};
use log::Level;
use log::LevelFilter;
use std::borrow::Cow;
use std::path::Path;

/// Information on the indentation state of a line
#[derive(Debug, Clone)]
pub struct Indent {
    /// The indentation level of a line
    pub actual: i16,
    /// The visual indentation level of a line
    pub visual: i16,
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

/// Number of sectioning levels, from `\part` to `\subsubsection`
const SECTION_LEVELS: usize = 5;

/// Sectioning commands whose contents are currently being indented
#[derive(Debug, Clone, Copy)]
pub struct Sections {
    /// Number of open environments
    envs: i16,
    /// Number of open environments when each level was started, if open
    open: [Option<i16>; SECTION_LEVELS],
}

impl Sections {
    /// Construct a state with no open sections
    #[must_use]
    pub const fn new() -> Self {
        Self {
            envs: 0,
            open: [None; SECTION_LEVELS],
        }
    }

    /// Number of open sections
    fn depth(&self) -> i16 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let depth = self.open.iter().flatten().count() as i16;
        depth
    }

    /// Update the open sections for a line and return its extra indent.
    /// Sections close at the next command of the same or a higher level,
    /// or at the end of the environment they were started in.
    /// Commands inside braces, such as in macro definitions, are ignored.
    fn update(&mut self, code: &str, pattern: &Pattern, braces: i16) -> i16 {
        if pattern.contains_env_begin || pattern.contains_env_end {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_possible_wrap
            )]
            let change = count_commands(code, ENV_BEGIN) as i16
                - count_commands(code, ENV_END) as i16;
            self.envs = self.envs.saturating_add(change);
            let envs = self.envs;
            for open in &mut self.open {
                if open.is_some_and(|start| start > envs) {
                    *open = None;
                }
            }
        }
        let level = code
            .trim_start()
            .strip_prefix('\\')
            .filter(|_| pattern.contains_section && braces == 0)
            .and_then(|rest| section_command(rest.as_bytes()))
            .filter(|(_, after)| matches!(after.first(), Some(b'{' | b'[')))
            .map(|(level, _)| level);
        let Some(level) = level else {
            return self.depth();
        };
        self.open[level..].fill(None);
        let depth = self.depth();
        self.open[level] = Some(self.envs);
        depth
    }
}

impl Default for Sections {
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
///
/// A line can contain several commands, if splitting them onto new lines
/// would add a space inside braces.
#[inline]
fn environment_indent(
    line: &str,
    pattern: &Pattern,
    previous: i16,
    environments: &IndentEnvironments<impl AsRef<[String]>>,
) -> (i16, i16) {
    if !(pattern.contains_env_begin
        || pattern.contains_env_end
        || pattern.contains_item)
    {
        return (0, 0);
    }
    let IndentEnvironments { lists, no_indent } = environments;
    let size = |no_indent: bool, list: bool| {
        if no_indent {
            0
        } else {
            1 + i16::from(list)
        }
    };
    let mut change = 0;
    let mut lowest = 0;
    for index in memchr::memchr_iter(b'\\', line.as_bytes()) {
        let text = &line[index..];
        if is_escaped(line.as_bytes(), index) {
            continue;
        }
        if text.starts_with(ENV_BEGIN) {
            change += size(no_indent.begins_at(text), lists.begins_at(text));
        } else if text.starts_with(ENV_END) {
            change -= size(no_indent.ends_at(text), lists.ends_at(text));
            lowest = min(lowest, change);
        } else if pattern.contains_item && text.starts_with(ITEM) {
            lowest = min(lowest, change - 1);
        }
    }
    (change, if previous == 0 { 0 } else { -lowest })
}

/// Change in depth for each byte, so counting needs no branches
const fn delim_change(open: &[u8], close: &[u8]) -> [i16; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < open.len() {
        table[open[i] as usize] = 1;
        table[close[i] as usize] = -1;
        i += 1;
    }
    table
}

const BRACE_CHANGE: [i16; 256] = delim_change(b"{", b"}");
const BRACKET_CHANGE: [i16; 256] = delim_change(b"([", b")]");

// For speed, the counts are packed into 16-bit lanes of a u64 so one
// addition updates all of them: the total depth in the top lane, so the
// minimum of the packed value gives the minimum total, then the brace and
// bracket depths. Each lane is offset by `LANE_BIAS`, so it never borrows
// from its neighbour and its bit 14 is cleared exactly when it goes negative.
const LANE_BIAS: u64 = 1 << 14;
const TOTAL: u32 = 48;
const BRACE: u32 = 32;
const BRACKET: u32 = 16;
const NOT_NEGATIVE: u64 = LANE_BIAS << BRACE | LANE_BIAS << BRACKET;

/// Change in the packed depths for each byte
const PACKED_CHANGE: [u64; 256] = {
    let brace: u64 = (1 << TOTAL) + (1 << BRACE);
    let bracket: u64 = (1 << TOTAL) + (1 << BRACKET);
    let mut table = [0; 256];
    table[b'{' as usize] = brace;
    table[b'}' as usize] = brace.wrapping_neg();
    table[b'(' as usize] = bracket;
    table[b'[' as usize] = bracket;
    table[b')' as usize] = bracket.wrapping_neg();
    table[b']' as usize] = bracket.wrapping_neg();
    table
};

/// Read the depth in a lane of packed depths
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
const fn lane(packed: u64, shift: u32) -> i16 {
    ((packed >> shift & 0xFFFF) as i64 - LANE_BIAS as i64) as i16
}

/// Rewrite `\left` and `\right` as an opening and a closing parenthesis,
/// whatever delimiter follows them, so that `\left\{ ... \right.` balances.
fn mask_left_right(bytes: &[u8]) -> Cow<'_, [u8]> {
    let mut masked: Option<Vec<u8>> = None;
    for index in memchr::memchr_iter(b'\\', bytes) {
        let rest = &bytes[index + 1..];
        let (bracket, len) = if rest.starts_with(b"left") {
            (b'(', 4)
        } else if rest.starts_with(b"right") {
            (b')', 5)
        } else {
            continue;
        };
        // Skip longer commands like `\leftarrow`, and escaped backslashes
        // like `\\left`, but not `\\\left`.
        let end = index + 1 + len;
        if bytes.get(end).is_some_and(u8::is_ascii_alphabetic)
            || is_escaped(bytes, index)
        {
            continue;
        }
        let masked = masked.get_or_insert_with(|| bytes.to_vec());
        masked[index + 1] = bracket;
        // Hide the delimiter itself, which may be escaped or follow spaces.
        let mut delim = end;
        while bytes.get(delim) == Some(&b' ') {
            delim += 1;
        }
        if bytes.get(delim) == Some(&b'\\') {
            delim += 1;
        }
        if bytes.get(delim).is_some_and(|b| b"()[]{}".contains(b)) {
            masked[delim] = b' ';
        }
    }
    masked.map_or(Cow::Borrowed(bytes), Cow::Owned)
}

/// Calculate delimiter-based indent and dedent together for performance,
/// updating the numbers of open braces and open brackets or parentheses.
///
/// Closing delimiters with no open delimiter of their kind are ignored, so
/// stray delimiters such as in `1)` do not dedent the rest of the document.
/// Brackets and parentheses share a count, so `[0, 1)` is still balanced.
/// Also returns whether an unmatched closing brace was ignored.
#[inline]
fn get_diff_back_delim(
    line: &[u8],
    braces: &mut i16,
    brackets: &mut i16,
) -> (i16, i16, bool) {
    // Count assuming every closing delimiter is matched, which is fast.
    #[allow(clippy::cast_sign_loss)]
    let start = LANE_BIAS << TOTAL
        | (LANE_BIAS + *braces as u64) << BRACE
        | (LANE_BIAS + *brackets as u64) << BRACKET;
    let (mut depth, mut lowest, mut all) = (start, start, start);
    for &byte in line {
        depth = depth.wrapping_add(PACKED_CHANGE[usize::from(byte)]);
        lowest = min(lowest, depth);
        all &= depth;
    }
    if all & NOT_NEGATIVE == NOT_NEGATIVE {
        *braces = lane(depth, BRACE);
        *brackets = lane(depth, BRACKET);
        return (lane(depth, TOTAL), -lane(lowest, TOTAL), false);
    }

    // Otherwise recount, ignoring closing delimiters when none are open.
    let (mut open_braces, mut open_brackets) = (*braces, *brackets);
    let start = open_braces + open_brackets;
    let mut lowest = start;
    let mut unmatched_brace = false;
    for &byte in line {
        let brace = open_braces + BRACE_CHANGE[usize::from(byte)];
        let bracket = open_brackets + BRACKET_CHANGE[usize::from(byte)];
        unmatched_brace |= brace < 0;
        // Ignore closing delimiters when none are open.
        open_braces = max(brace, 0);
        open_brackets = max(bracket, 0);
        lowest = min(lowest, open_braces + open_brackets);
    }
    *braces = open_braces;
    *brackets = open_brackets;
    (
        open_braces + open_brackets - start,
        start - lowest,
        unmatched_brace,
    )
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
        &Line::new(line, pattern),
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
    line: &Line<'_>,
    state: &mut State,
    logs: &mut Vec<Log>,
    file: &Path,
    args: &Args,
    pattern: &Pattern,
    environments: &IndentEnvironments<impl AsRef<[String]>>,
) -> Indent {
    let masked = line.masked();
    let code = &masked[..line.code_len()];
    let section_indent = if args.indent_sections {
        state.sections.update(code, pattern, state.brace_depth)
    } else {
        0
    };
    let previous = state.indent.actual;
    let (change, dedent) =
        environment_indent(code, pattern, previous, environments);
    let (delimiter_change, delimiter_dedent, unmatched_brace) =
        get_diff_back_delim(
            &if pattern.contains_left_right {
                mask_left_right(code.as_bytes())
            } else {
                Cow::Borrowed(code.as_bytes())
            },
            &mut state.brace_depth,
            &mut state.bracket_depth,
        );
    if unmatched_brace {
        state.log_line(
            logs,
            Level::Warn,
            file,
            line.text,
            "Unmatched closing brace.",
        );
    }
    let mut indent = Indent {
        actual: previous + (change + delimiter_change),
        visual: previous - (dedent + delimiter_dedent),
    };

    // Record the indent to the logs.
    if args.verbosity == LevelFilter::Trace {
        state.log_line(
            logs,
            Level::Trace,
            file,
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
        state.log_line(
            logs,
            Level::Warn,
            file,
            line.text,
            "Indent is negative.",
        );
        indent.actual = indent.actual.max(0);
        indent.visual = indent.visual.max(0);

        state
            .linum_first_negative_indent
            .get_or_insert(state.linum_new);
    }

    // Sections only change the indent of this line, not the saved state.
    indent.visual = indent.visual.saturating_add(section_indent);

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
    let indent_chars = indent.visual as usize * usize::from(args.tabsize);
    let line = OutputLine::indented(line, line.trim_start(), indent_chars);

    let mut new_line =
        String::with_capacity(line.text.len() + line.indent_chars);
    for idx in 0..line.indent_chars {
        new_line.insert_str(idx, indent_char);
    }
    new_line.insert_str(line.indent_chars, line.text);
    new_line
}
