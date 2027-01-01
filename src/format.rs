//! Core methodology for formatting a file

use crate::args::{Args, TabChar};
use crate::comments::{is_literal_command, Line, Source};
use crate::encoding::{display, Encoding};
use crate::environment::EnvironmentMatcher;
use crate::ignore::{get_ignore, ignore_marker, Ignore, IGNORE_MARKER};
use crate::indent::{
    calculate_line_indent, Indent, IndentEnvironments, OutputLine, Sections,
};
use crate::logging::{record_file_log, record_line_log, Log};
use crate::read::{read, read_stdin};
use crate::regexes::{ENV_BEGIN, ENV_END};
use crate::subs;
use crate::table::{format_tables, is_inside_table, LineMask, Table};
use crate::verbatim::{get_line_verbatim, Verbatim};
use crate::wrap::{needs_wrap, wrap_line};
use crate::write::process_output;
use crate::LINE_END;
use log::Level;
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
    protected: Option<&'a str>,
    /// Patterns found while splitting the source into lines
    pattern: Option<Pattern>,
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
            protected: None,
            pattern: None,
        }
    }
}

/// Central function to format a file
///
/// The output uses the line endings of the input, as determined by its first
/// line break: CRLF if that is preceded by a carriage return, LF otherwise.
///
/// # Panics
///
/// This function panics upon an unrecoverable formatting error
pub fn format_file(
    old_text: &str,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
) -> String {
    if uses_crlf(old_text) {
        let old_text = old_text.replace("\r\n", LINE_END);
        format_text(&old_text, file, args, logs).replace(LINE_END, "\r\n")
    } else {
        format_text(old_text, file, args, logs)
    }
}

/// Whether the first line break in the text is CRLF
fn uses_crlf(text: &str) -> bool {
    memchr::memchr(b'\n', text.as_bytes())
        .is_some_and(|i| i > 0 && text.as_bytes()[i - 1] == b'\r')
}

/// Format text with LF line endings
#[allow(clippy::too_many_lines)]
fn format_text(
    old_text: &str,
    file: &Path,
    args: &Args,
    logs: &mut Vec<Log>,
) -> String {
    record_file_log(logs, Info, file, "Formatting started.");

    let verbatim_envs = EnvironmentMatcher::new(&args.verbatims);
    let aligned_envs = aligned_envs(args);
    let (old_text, protected) = clean_source(old_text, args, &verbatim_envs);
    let mut protected = protected.iter().peekable();
    let mut old_lines = zip(1.., lines_with_patterns(&old_text)).map(
        |(linum_old, (line, pattern))| {
            let mask = (|| {
                protected.peek()?;
                let offset = line.as_ptr().addr() - old_text.as_ptr().addr();
                while protected.peek().is_some_and(|(start, masked)| {
                    start + masked.len() <= offset
                }) {
                    protected.next();
                }
                let (start, masked) = protected.peek()?;
                let start = offset.checked_sub(*start)?;
                Some(&masked[start..start + line.len()])
            })();
            PendingLine {
                linum_old,
                source: line,
                prefix: "",
                protected: mask,
                pattern: Some(pattern),
            }
        },
    );

    // Initialise
    let mut state = State::new();
    let mut queue: Vec<PendingLine<'_>> = vec![];
    let mut new_text = String::with_capacity(2 * old_text.len());
    let mut protected_output = Vec::new();
    // Masks for the output lines that are verbatim, ignored or contain
    // literals, so that table formatting need not find them again
    let mut masks: Vec<(usize, LineMask)> = Vec::new();

    // Select the character used for indentation.
    let indent_char = match args.tabchar {
        TabChar::Tab => '\t',
        TabChar::Space => ' ',
    };
    let indent_unit: String =
        std::iter::repeat_n(indent_char, args.tabsize.into()).collect();

    let indent_envs =
        IndentEnvironments::new(&args.lists, &args.no_indent_envs);
    let is_bib = file.extension().is_some_and(|extension| extension == "bib");

    while let Some(pending) = queue.pop().or_else(|| old_lines.next()) {
        let text = pending.text();
        let text = text.as_ref();
        let syntax = pending.protected.unwrap_or(text);
        let pattern = match &pending.pattern {
            Some(pattern) if pending.protected.is_none() => pattern.clone(),
            _ => Pattern::new(syntax),
        };
        let mut line = if state.verbatim.actual > 0 {
            Line::plain(text)
        } else if is_bib {
            Line::new_bib(syntax, &pattern, state.brace_depth, state.in_quotes)
        } else {
            Line::new(syntax, &pattern)
        };

        let mut temp_state = state.clone();
        temp_state.linum_old = pending.linum_old;

        let ignored = set_ignore_and_report(
            line.masked(),
            &mut temp_state,
            logs,
            file,
            &pattern,
            &verbatim_envs,
            &aligned_envs,
        );
        let output = if ignored || line.incomplete {
            OutputLine::unchanged(text)
        } else if pending.protected.is_some() {
            calculate_line_indent(
                &line,
                &mut temp_state,
                logs,
                file,
                args,
                &pattern,
                &indent_envs,
            );
            OutputLine::unchanged(text)
        } else {
            // Keep the end offset relative to the queued line after splitting.
            let mut line_end = text.len();

            if let Some([before, after]) =
                subs::find_line_split(&line, &pattern)
            {
                subs::log_split(
                    &text[before.start..after.end],
                    &temp_state,
                    file,
                    args,
                    logs,
                );
                queue.push(pending.slice(after));
                line_end = before.end;
                line = line.slice(before);
            }

            if is_bib {
                temp_state.in_quotes =
                    line.leaves_quotes_open(state.brace_depth, state.in_quotes);
            }

            let indent = calculate_line_indent(
                &line,
                &mut temp_state,
                logs,
                file,
                args,
                &pattern,
                &indent_envs,
            );

            let indent_length = usize::try_from(indent.visual)
                .expect("Visual indent is non-negative.")
                * usize::from(args.tabsize);

            // Wrap the line before applying the indent, and loop back
            // if the line needed wrapping.
            let trimmed = line.text.trim_start();
            if needs_wrap(trimmed, indent_length, args, &temp_state) {
                let trim_start = line.text.len() - trimmed.len();
                if let Some((offset, prefix)) = wrap_line(
                    &line,
                    trim_start,
                    indent_length,
                    &temp_state,
                    file,
                    args,
                    logs,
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

        let start = new_text.len();
        output.write_to(&mut new_text, indent_char);
        new_text.push_str(LINE_END);
        if pending.protected.is_some() {
            protected_output.push(start..new_text.len());
        }
        if !aligned_envs.is_empty() {
            let mask = if ignored {
                Some(LineMask::Raw)
            } else if let Some(protected) = pending.protected {
                Some(LineMask::Text(protected.into()))
            } else if line.literals.is_empty() {
                None
            } else {
                // The written line ends with the trimmed text, after any new
                // indentation.
                let written = &new_text[start..new_text.len() - LINE_END.len()];
                let content = line.text.trim_start().len();
                let indent = &written[..written.len() - content];
                let masked = &line.masked()[line.text.len() - content..];
                Some(LineMask::Text(indent.to_owned() + masked))
            };
            if let Some(mask) = mask {
                masks.push((state.linum_new - 1, mask));
            }
        }
        state = temp_state;
        state.linum_new += 1;
    }

    if state.indent.actual != 0 {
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

    if protected_output.is_empty() {
        if !aligned_envs.is_empty() {
            new_text =
                format_tables(&new_text, &aligned_envs, &indent_unit, &masks);
        }
        if let Cow::Owned(trimmed) = subs::strip_trailing_spaces(&new_text) {
            new_text = trimmed;
        }
        new_text.truncate(new_text.trim_end().len());
        new_text.push_str(LINE_END);
    } else {
        new_text = clean_output(&new_text, &protected_output);
        if !aligned_envs.is_empty() {
            new_text = subs::remove_trailing_blank_lines(&format_tables(
                &new_text,
                &aligned_envs,
                &indent_unit,
                &masks,
            ));
        }
    }
    record_file_log(logs, Info, file, "Formatting complete.");
    new_text
}

/// The table and math environments whose ampersands should be aligned
fn aligned_envs(args: &Args) -> Vec<String> {
    let mut envs = vec![];
    if args.format_tables {
        envs.extend_from_slice(&args.tables);
    }
    if args.format_math {
        envs.extend_from_slice(&args.math);
    }
    envs
}

/// Sets the `ignore`, `verbatim` and `table` flags in the given [State] based
/// on `line` and returns whether `line` should be ignored by formatting.
fn set_ignore_and_report(
    line: &str,
    temp_state: &mut State,
    logs: &mut Vec<Log>,
    file: &Path,
    pattern: &Pattern,
    verbatim_envs: &EnvironmentMatcher<Vec<String>>,
    tables: &[String],
) -> bool {
    temp_state.ignore = get_ignore(line, temp_state, logs, file, true);
    temp_state.verbatim = get_line_verbatim(
        line,
        temp_state,
        logs,
        file,
        true,
        pattern,
        verbatim_envs,
    );
    temp_state.table = is_inside_table(line, temp_state, pattern, tables);

    temp_state.verbatim.visual || temp_state.ignore.visual
}

/// Cleans the given text by removing extra line breaks and trailing spaces,
/// and also tabs if they shouldn't be used.
fn clean_text<'a>(text: &'a str, args: &Args) -> Cow<'a, str> {
    let mut text = subs::collapse_newlines(text);

    if args.tabchar != TabChar::Tab && text.contains('\t') {
        text = Cow::Owned(subs::remove_tabs_outside_literals(&text, args));
    }

    if let Cow::Owned(trimmed) = subs::strip_trailing_spaces(&text) {
        return Cow::Owned(trimmed);
    }
    text
}

/// Keep physical lines occupied by a multiline or unfinished inline literal,
/// or by the contents of a verbatim environment or ignore block.
fn clean_source<'a>(
    text: &'a str,
    args: &Args,
    verbatims: &EnvironmentMatcher<Vec<String>>,
) -> (Cow<'a, str>, Vec<(usize, String)>) {
    let bytes = text.as_bytes();
    let relevant = memchr::memchr_iter(b'\\', bytes).any(|index| {
        let rest = &bytes[index + 1..];
        is_literal_command(rest)
            || rest.starts_with(b"begin{")
                && verbatims.begins_at(&text[index..])
    });
    if !relevant && !text.contains(IGNORE_MARKER) {
        return (clean_text(text, args), Vec::new());
    }
    // Ranges of the source to keep unchanged, with any literal masks
    let mut kept: Vec<(Range<usize>, Option<String>)> = Vec::new();
    let mut source = Source::new(text);
    let mut verbatim_depth = 0usize;
    let mut ignore = false;
    let mut raw_start = 0;
    while let Some((line, protect)) =
        source.next_relevant(verbatim_depth == 0 && !ignore)
    {
        let start = line.text.as_ptr().addr() - text.as_ptr().addr();
        let end = start + line.text.len();
        let raw_before = verbatim_depth > 0 || ignore;
        for markers in line.masked().lines() {
            ignore = ignore_marker(markers).unwrap_or(ignore);
            if markers.contains(ENV_BEGIN) && verbatims.begins_on(markers) {
                verbatim_depth += 1;
            } else if verbatim_depth > 0
                && markers.contains(ENV_END)
                && verbatims.ends_on(markers)
            {
                verbatim_depth -= 1;
            }
        }
        let raw_after = verbatim_depth > 0 || ignore;
        if !raw_before && raw_after {
            raw_start = end;
        } else if raw_before && !raw_after {
            kept.push((raw_start..start, None));
        }
        if protect {
            kept.push((start..end, Some(line.masked().to_owned())));
        }
    }
    if verbatim_depth > 0 || ignore {
        // Keep an unfinished block up to its last nonblank line.
        let end = text.trim_end().len();
        let end = text[end..].find('\n').map_or(text.len(), |i| end + i + 1);
        kept.push((raw_start..end, None));
    }
    kept.retain(|(range, _)| !range.is_empty());
    if kept.is_empty() {
        return (clean_text(text, args), Vec::new());
    }
    let mut protected = Vec::with_capacity(kept.len());
    let mut output = String::with_capacity(text.len());
    let mut plain_start = 0;
    for (range, mask) in kept {
        output.push_str(&clean_text(&text[plain_start..range.start], args));
        let contents = &text[range.clone()];
        protected.push((output.len(), mask.unwrap_or_else(|| contents.into())));
        output.push_str(contents);
        plain_start = range.end;
    }
    output.push_str(&clean_text(&text[plain_start..], args));
    (Cow::Owned(output), protected)
}

fn clean_output(text: &str, protected: &[Range<usize>]) -> String {
    let mut output = String::with_capacity(text.len());
    let mut start = 0;
    for span in protected {
        output.push_str(&subs::strip_trailing_spaces(&text[start..span.start]));
        output.push_str(&text[span.clone()]);
        start = span.end;
    }
    let tail = &text[start..];
    if !tail.trim_end().is_empty() {
        output.push_str(&subs::remove_trailing_blank_lines(
            &subs::strip_trailing_spaces(tail),
        ));
    }
    output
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
    /// Number of open braces
    pub brace_depth: i16,
    /// Number of open brackets and parentheses
    pub bracket_depth: i16,
    /// Whether a quoted field value is open in a `.bib` file
    pub in_quotes: bool,
    /// Open sectioning commands
    pub sections: Sections,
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
            brace_depth: 0,
            bracket_depth: 0,
            in_quotes: false,
            sections: Sections::new(),
        }
    }

    pub(crate) fn log_line(
        &self,
        logs: &mut Vec<Log>,
        level: Level,
        file: &Path,
        line: &str,
        message: &str,
    ) {
        record_line_log(
            logs,
            level,
            file,
            self.linum_new,
            self.linum_old,
            line,
            message,
        );
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

/// Record whether a line contains certain patterns to avoid recomputing
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone)]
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
    /// Whether a `\left` or `\right` delimiter command may be present
    pub contains_left_right: bool,
    /// Whether a sectioning command may be present
    pub contains_section: bool,
}

impl Pattern {
    /// Check if a string contains patterns
    #[must_use]
    pub fn new(s: &str) -> Self {
        let bytes = s.as_bytes();
        let mut pattern = Self::empty();
        // Find backslashes and percent signs in a single pass.
        for index in memchr::memchr2_iter(b'\\', b'%', bytes) {
            if bytes[index] == b'%' {
                pattern.contains_comment = true;
            } else {
                pattern.add_command(&bytes[index + 1..]);
            }
        }
        pattern.finish();
        pattern
    }

    /// A pattern for a line containing nothing of interest
    const fn empty() -> Self {
        Self {
            contains_env_begin: false,
            contains_env_end: false,
            contains_item: false,
            contains_splitting: false,
            contains_comment: false,
            contains_verb: false,
            contains_left_right: false,
            contains_section: false,
        }
    }

    /// Record the command following a backslash. The text may continue
    /// past the end of the line, as no command check spans a line break.
    fn add_command(&mut self, rest: &[u8]) {
        match rest.first() {
            // URL commands only count if a percent sign follows them.
            Some(b'v' | b'V' | b'm' | b'l' | b'u' | b'n' | b'h')
                if is_literal_command(rest) =>
            {
                self.contains_verb = true;
            }
            Some(b'i') if rest.starts_with(b"item") => {
                self.contains_item = true;
                self.contains_splitting |=
                    rest.get(4).is_none_or(|byte| !byte.is_ascii_alphabetic());
            }
            Some(b'b') if rest.starts_with(b"begin{") => {
                self.contains_splitting = true;
                self.contains_env_begin = true;
            }
            Some(b'e') if rest.starts_with(b"end{") => {
                self.contains_splitting = true;
                self.contains_env_end = true;
            }
            Some(b'c' | b'p' | b's') => {
                if let Some((_, after)) = section_command(rest) {
                    match after.first() {
                        Some(b'{') => {
                            self.contains_splitting = true;
                            self.contains_section = true;
                        }
                        Some(b'[') => self.contains_section = true,
                        _ => {}
                    }
                }
            }
            Some(b'l') if rest.starts_with(b"left") => {
                self.contains_left_right = true;
            }
            Some(b'r') if rest.starts_with(b"right") => {
                self.contains_left_right = true;
            }
            _ => {}
        }
    }

    /// Finish recording patterns, as items only matter when they split.
    const fn finish(&mut self) {
        self.contains_item &= self.contains_splitting;
    }
}

/// Split text into lines like [`str::lines`], finding the [Pattern] of each
/// line in the same pass to avoid scanning it twice.
fn lines_with_patterns(text: &str) -> impl Iterator<Item = (&str, Pattern)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let bytes = rest.as_bytes();
        let mut pattern = Pattern::empty();
        let (mut end, mut next) = (rest.len(), rest.len());
        for index in memchr::memchr3_iter(b'\\', b'%', b'\n', bytes) {
            match bytes[index] {
                b'\n' => {
                    (end, next) = (index, index + 1);
                    break;
                }
                b'%' => pattern.contains_comment = true,
                _ => pattern.add_command(&bytes[index + 1..]),
            }
        }
        pattern.finish();
        let line = &rest[..end];
        rest = &rest[next..];
        Some((line.strip_suffix('\r').unwrap_or(line), pattern))
    })
}

/// Find the level of a sectioning command, from 0 for `\part` to 4 for
/// `\subsubsection`, and the text after its name and any star.
pub(crate) fn section_command(rest: &[u8]) -> Option<(usize, &[u8])> {
    let (level, after) = if let Some(after) = rest.strip_prefix(b"part") {
        (0, after)
    } else if let Some(after) = rest.strip_prefix(b"chapter") {
        (1, after)
    } else {
        let mut level = 2;
        let mut name = rest;
        for _ in 0..2 {
            if let Some(rest) = name.strip_prefix(b"sub") {
                level += 1;
                name = rest;
            }
        }
        (level, name.strip_prefix(b"section")?)
    };
    Some((level, after.strip_prefix(b"*").unwrap_or(after)))
}

/// Format the text of one file and handle the output
fn run_file(
    file: &Path,
    text: &str,
    encoding: Encoding,
    args: &Args,
    logs: &mut Vec<Log>,
) -> u8 {
    let old_logs = logs.len();
    let new_text = format_file(text, file, args, logs);
    if encoding == Encoding::Bytes {
        for line in logs[old_logs..].iter_mut().filter_map(|l| l.line.as_mut())
        {
            *line = display(line);
        }
    }
    process_output(args, file, text, &new_text, encoding, logs)
}

/// Run tex-fmt with the provided arguments
pub fn run(args: &Args, logs: &mut Vec<Log>) -> u8 {
    let mut exit_code = 0;
    if args.stdin {
        let stdin_path = PathBuf::from("<stdin>");
        if let Some((text, encoding)) = read_stdin(logs) {
            exit_code = run_file(&stdin_path, &text, encoding, args, logs);
        } else {
            exit_code = 1;
        }
    } else {
        for file in &args.files {
            if let Some((text, encoding)) = read(file, logs) {
                exit_code |= run_file(file, &text, encoding, args, logs);
            } else {
                exit_code = 1;
            }
        }
    }
    exit_code
}
