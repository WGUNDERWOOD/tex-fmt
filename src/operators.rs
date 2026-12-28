//! Add spaces around infix operators in math mode.

use crate::args::Args;
use crate::comments::Line;

/// Standard LaTeX and `amsmath` environments that enter math mode.
const MATH_ENVS: &[&str] = &[
    "math",
    "displaymath",
    "equation",
    "equation*",
    "align",
    "align*",
    "alignat",
    "alignat*",
    "aligned",
    "alignedat",
    "flalign",
    "flalign*",
    "gather",
    "gather*",
    "gathered",
    "multline",
    "multline*",
    "eqnarray",
    "eqnarray*",
    "split",
    "cases",
    "dcases",
    "rcases",
    "matrix",
    "pmatrix",
    "bmatrix",
    "Bmatrix",
    "vmatrix",
    "Vmatrix",
    "smallmatrix",
    "array",
    "subarray",
];

/// Commands that typeset their argument in text mode.
const TEXT_COMMANDS: &[&str] = &[
    "text",
    "textrm",
    "textsf",
    "texttt",
    "textnormal",
    "textup",
    "textit",
    "textsl",
    "textsc",
    "textbf",
    "emph",
    "mbox",
    "hbox",
    "vbox",
    "fbox",
    "framebox",
    "intertext",
    "shortintertext",
];

/// Commands that add horizontal space rather than an operand.
const SPACING_COMMANDS: &[&str] = &[
    "quad",
    "qquad",
    "enspace",
    "thinspace",
    "medspace",
    "thickspace",
    "negthinspace",
    "negmedspace",
    "negthickspace",
    "hspace",
    "vspace",
    "hfill",
    "vfill",
    "hphantom",
    "vphantom",
    "phantom",
];

/// Prefix operators and large operators, which are not operands.
const PREFIX_COMMANDS: &[&str] = &[
    "sin",
    "cos",
    "tan",
    "cot",
    "sec",
    "csc",
    "arcsin",
    "arccos",
    "arctan",
    "sinh",
    "cosh",
    "tanh",
    "coth",
    "log",
    "ln",
    "lg",
    "exp",
    "lim",
    "limsup",
    "liminf",
    "max",
    "min",
    "sup",
    "inf",
    "det",
    "dim",
    "gcd",
    "hom",
    "ker",
    "Pr",
    "arg",
    "deg",
    "sum",
    "prod",
    "coprod",
    "int",
    "oint",
    "iint",
    "iiint",
    "iiiint",
    "idotsint",
    "bigcup",
    "bigcap",
    "bigoplus",
    "bigotimes",
    "bigvee",
    "bigwedge",
    "biguplus",
    "bigsqcup",
    "bigodot",
    "not",
    "pmod",
];

/// Binary operator and relation commands.
const OPERATOR_COMMANDS: &[&str] = &[
    "pm",
    "mp",
    "times",
    "div",
    "cdot",
    "ast",
    "star",
    "bullet",
    "circ",
    "diamond",
    "triangleleft",
    "triangleright",
    "bigtriangleup",
    "bigtriangledown",
    "wr",
    "oplus",
    "ominus",
    "otimes",
    "oslash",
    "odot",
    "dagger",
    "ddagger",
    "amalg",
    "cap",
    "cup",
    "uplus",
    "sqcap",
    "sqcup",
    "vee",
    "wedge",
    "setminus",
    "le",
    "leq",
    "ge",
    "geq",
    "ne",
    "neq",
    "equiv",
    "approx",
    "sim",
    "simeq",
    "cong",
    "propto",
    "ll",
    "gg",
    "prec",
    "succ",
    "preceq",
    "succeq",
    "doteq",
    "asymp",
    "models",
    "mid",
    "parallel",
    "perp",
    "in",
    "ni",
    "notin",
    "subset",
    "supset",
    "subseteq",
    "supseteq",
    "sqsubset",
    "sqsupset",
    "sqsubseteq",
    "sqsupseteq",
    "vdash",
    "dashv",
    "bowtie",
    "smile",
    "frown",
    "to",
    "gets",
    "leftarrow",
    "rightarrow",
    "leftrightarrow",
    "Leftarrow",
    "Rightarrow",
    "Leftrightarrow",
    "longleftarrow",
    "longrightarrow",
    "longleftrightarrow",
    "Longleftarrow",
    "Longrightarrow",
    "Longleftrightarrow",
    "mapsto",
    "longmapsto",
    "hookleftarrow",
    "hookrightarrow",
    "iff",
    "implies",
    "impliedby",
    "land",
    "lor",
    "coloneqq",
    "eqqcolon",
    "triangleq",
    "doteqdot",
    "lesssim",
    "gtrsim",
    "lessapprox",
    "gtrapprox",
    "subsetneq",
    "supsetneq",
    "bmod",
    "mod",
];

/// Commands with two argument groups that should be followed by a space.
const TWO_ARGUMENT_COMMANDS: &[&str] = &[
    "frac", "dfrac", "tfrac", "cfrac", "binom", "dbinom", "tbinom", "overset",
    "underset", "stackrel",
];

/// Commands with one argument group that should be followed by a space.
const ONE_ARGUMENT_COMMANDS: &[&str] = &[
    "sqrt",
    "overline",
    "underline",
    "hat",
    "widehat",
    "bar",
    "vec",
    "dot",
    "ddot",
    "tilde",
    "widetilde",
    "boxed",
];

/// A delimiter or grouping construct being tracked across lines.
#[derive(Clone, Debug)]
enum Context {
    /// Inline math opened by `$`.
    Dollar,
    /// Display math opened by `$$`.
    DisplayDollar,
    /// Inline math opened by `\(`.
    Paren,
    /// Display math opened by `\[`.
    Bracket,
    /// A math environment, paired with its name.
    Env(String),
    /// A text-mode group at the given brace depth.
    TextGroup(usize),
    /// A math-mode group opened by `\ensuremath` at the given brace depth.
    MathGroup(usize),
}

impl Context {
    const fn is_math(&self) -> bool {
        !matches!(self, Self::TextGroup(_))
    }
}

/// Math context and the previous significant token, carried across lines.
#[derive(Clone, Debug, Default)]
struct MathState {
    /// Currently open math delimiters and mode groups.
    contexts: Vec<Context>,
    /// Current brace depth, used to close text and math groups.
    brace_depth: usize,
    /// Kind of the last non-whitespace token.
    prev_kind: Option<Kind>,
}

impl MathState {
    fn in_math(&self) -> bool {
        self.contexts.last().is_some_and(Context::is_math)
    }

    fn push_context(&mut self, context: Context) {
        self.contexts.push(context);
    }

    fn push_or_close(&mut self, context: Context, opening: bool) {
        if opening {
            self.contexts.push(context);
        } else if self.contexts.last().is_some_and(|top| {
            std::mem::discriminant(top) == std::mem::discriminant(&context)
        }) {
            self.contexts.pop();
        }
    }

    fn toggle_context(&mut self, context: Context) {
        if self.contexts.last().is_some_and(|top| {
            std::mem::discriminant(top) == std::mem::discriminant(&context)
        }) {
            self.contexts.pop();
        } else {
            self.contexts.push(context);
        }
    }
}

/// The kind of a token, used to decide operator spacing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Whitespace.
    Space,
    /// A complete operand, such as a letter, number, or symbol command.
    Operand,
    /// An opening delimiter.
    Open,
    /// A closing delimiter.
    Close,
    /// A prefix operator, such as `\sin` or `\sum`.
    Prefix,
    /// Punctuation or spacing that separates expressions.
    Separator,
    /// An operator or relation.
    Operator,
    /// An alignment tab `&`.
    Amp,
    /// A row break `\\`.
    RowBreak,
    /// A math delimiter such as `$` or `\(`.
    Delim,
    /// A postfix operator such as `!` or `'`.
    Postfix,
    /// A comment running to the end of the line.
    Comment,
}

/// A token in a line of LaTeX source.
#[derive(Clone, Copy, Debug)]
struct Token {
    /// Start byte offset in the line.
    start: usize,
    /// End byte offset in the line.
    end: usize,
    /// Token kind.
    kind: Kind,
    /// Whether the token is an infix operator.
    infix: bool,
}

/// A group waiting for an opening brace.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingGroup {
    /// A text-mode group.
    Text,
    /// A math-mode group from `\ensuremath`.
    Math,
}

/// Extra math environments configured by the user.
struct MathEnvs<'a> {
    /// Custom environment names from the `math` option.
    extra: &'a [String],
}

impl MathEnvs<'_> {
    fn is_math(&self, name: &str) -> bool {
        MATH_ENVS.contains(&name) || self.extra.iter().any(|env| env == name)
    }
}

/// Add spaces around infix operators in math mode.
///
/// Protected regions from [`crate::format`] are copied unchanged, and their
/// offsets are updated for the rewritten text.
pub(crate) fn space_operators(
    text: &str,
    protected: &[(usize, String)],
    args: &Args,
) -> (String, Vec<(usize, String)>) {
    let envs = MathEnvs { extra: &args.math };
    let mut state = MathState::default();
    let mut output = String::with_capacity(text.len());
    let mut new_protected = Vec::with_capacity(protected.len());
    let mut next_protected = 0usize;
    // New start, old end, mask and current mask offset of a protected span.
    let mut active: Option<(usize, usize, String, usize)> = None;
    let mut old_pos = 0usize;
    while old_pos < text.len() {
        let line_end = memchr::memchr(b'\n', &text.as_bytes()[old_pos..])
            .map_or(text.len(), |offset| old_pos + offset + 1);
        let line = &text[old_pos..line_end];
        if active.is_none() && next_protected < protected.len() {
            let (start, mask) = &protected[next_protected];
            if *start <= old_pos && old_pos < *start + mask.len() {
                active = Some((
                    output.len(),
                    *start + mask.len(),
                    mask.clone(),
                    old_pos - *start,
                ));
            }
        }
        if let Some((new_start, old_end, mask, mask_offset)) = &mut active {
            let has_newline = line.ends_with('\n');
            let content = if has_newline {
                &line[..line.len() - 1]
            } else {
                line
            };
            let mask_end = (*mask_offset + content.len()).min(mask.len());
            if *mask_offset < mask.len() {
                let masked = &mask[*mask_offset..mask_end];
                if masked != content {
                    let _ = tokenize_line(masked, &mut state, &envs);
                }
                *mask_offset += line.len();
            }
            output.push_str(line);
            if line_end >= *old_end {
                new_protected.push((*new_start, mask.clone()));
                active = None;
                next_protected += 1;
            }
        } else {
            let has_newline = line.ends_with('\n');
            let content = if has_newline {
                &line[..line.len() - 1]
            } else {
                line
            };
            output.push_str(&spaced_line(content, &mut state, &envs));
            if has_newline {
                output.push('\n');
            }
        }
        old_pos = line_end;
    }
    if let Some((new_start, _, mask, _)) = active {
        new_protected.push((new_start, mask));
    }
    (output, new_protected)
}

/// Rewrite one line, updating the math state.
fn spaced_line(
    text: &str,
    state: &mut MathState,
    envs: &MathEnvs<'_>,
) -> String {
    let masked = mask_literals(text);
    let scan = masked.as_deref().unwrap_or(text);
    let tokens = tokenize_line(scan, state, envs);
    let mut significant = Vec::new();
    let mut gaps = Vec::new();
    let mut gap_start = 0usize;
    for token in tokens {
        if token.kind == Kind::Space {
            continue;
        }
        gaps.push(text[gap_start..token.start].to_string());
        significant.push(token);
        gap_start = token.end;
    }
    if significant.is_empty() {
        return text.to_string();
    }
    let trailing = &text[gap_start..];
    let count = significant.len();
    for index in 0..count {
        let token = significant[index];
        if token.kind != Kind::Operator || !token.infix {
            continue;
        }
        let previous = index.checked_sub(1).map(|i| significant[i]);
        let next = (index + 1 < count).then(|| significant[index + 1]);
        if previous.is_some_and(|token| token.kind == Kind::Amp) {
            if index >= 2 && gaps[index - 1].is_empty() {
                gaps[index - 1] = " ".to_string();
            }
            if next.is_some_and(|token| allows_space_after(token.kind)) {
                gaps[index + 1] = " ".to_string();
            }
            continue;
        }
        if previous.is_some_and(|token| allows_space_before(token.kind)) {
            gaps[index] = " ".to_string();
        }
        if next.is_some_and(|token| allows_space_after(token.kind)) {
            gaps[index + 1] = " ".to_string();
        }
    }
    space_after_commands(&significant, &mut gaps, text);
    let mut output = String::with_capacity(text.len() + 8);
    output.push_str(&gaps[0]);
    for (index, token) in significant.iter().enumerate() {
        output.push_str(&text[token.start..token.end]);
        if index + 1 < count {
            output.push_str(&gaps[index + 1]);
        }
    }
    output.push_str(trailing);
    output
}

/// Add spaces after completed math commands before an adjacent term.
fn space_after_commands(tokens: &[Token], gaps: &mut [String], text: &str) {
    for (index, token) in tokens.iter().enumerate() {
        let Some(name) = command_name(text, *token) else {
            continue;
        };
        let end = command_end(tokens, index, text, name);
        if end > index + 1
            && end < tokens.len()
            && gaps[end].is_empty()
            && allows_space_after(tokens[end].kind)
        {
            gaps[end] = " ".to_string();
        }
    }
}

/// Get the name of a control word token.
fn command_name(text: &str, token: Token) -> Option<&str> {
    if token.kind != Kind::Operand && token.kind != Kind::Prefix {
        return None;
    }
    let rest = text[token.start..token.end].strip_prefix('\\')?;
    rest.bytes()
        .all(|byte| byte.is_ascii_alphabetic())
        .then_some(rest)
}

/// Find the index after a command and its scripts or arguments.
fn command_end(
    tokens: &[Token],
    start: usize,
    text: &str,
    name: &str,
) -> usize {
    if PREFIX_COMMANDS.contains(&name) {
        return skip_scripts(tokens, start + 1, text);
    }
    let mut index = start + 1;
    if name == "sqrt" {
        if let Some(token) = tokens.get(index) {
            if &text[token.start..token.end] == "[" {
                index = skip_group(tokens, index);
            }
        }
    }
    let argument_count = if TWO_ARGUMENT_COMMANDS.contains(&name) {
        2
    } else if ONE_ARGUMENT_COMMANDS.contains(&name) {
        1
    } else {
        return index;
    };
    for _ in 0..argument_count {
        let Some(token) = tokens.get(index) else {
            break;
        };
        index = if token.kind == Kind::Open {
            skip_group(tokens, index)
        } else {
            index + 1
        };
    }
    skip_scripts(tokens, index, text)
}

/// Skip subscript and superscript arguments attached to a command.
fn skip_scripts(tokens: &[Token], mut index: usize, text: &str) -> usize {
    while let Some(token) = tokens.get(index) {
        let marker = &text[token.start..token.end];
        if !matches!(marker, "_" | "^") {
            break;
        }
        index += 1;
        if let Some(argument) = tokens.get(index) {
            index = if argument.kind == Kind::Open {
                skip_group(tokens, index)
            } else {
                index + 1
            };
        }
    }
    index
}

/// Skip a balanced group starting at an opening delimiter token.
fn skip_group(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0i16;
    for (offset, token) in tokens[start..].iter().enumerate() {
        match token.kind {
            Kind::Open => depth += 1,
            Kind::Close => {
                depth -= 1;
                if depth == 0 {
                    return start + offset + 1;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

/// Replace inline literal arguments with dots, keeping byte offsets.
fn mask_literals(text: &str) -> Option<String> {
    let spans = Line::literal_spans(text);
    if spans.is_empty() {
        return None;
    }
    let mut bytes = text.as_bytes().to_vec();
    for span in spans {
        bytes[span].fill(b'.');
    }
    Some(String::from_utf8(bytes).expect("Literal spans are UTF-8 aligned"))
}

/// Whether whitespace may be inserted before this token kind.
const fn allows_space_before(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Operand | Kind::Close | Kind::Postfix | Kind::Operator
    )
}

/// Whether whitespace may be inserted after this token kind.
const fn allows_space_after(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Operand | Kind::Open | Kind::Prefix | Kind::Operator
    )
}

/// Split a line into tokens and update the math state.
#[allow(clippy::too_many_lines)]
fn tokenize_line(
    text: &str,
    state: &mut MathState,
    envs: &MathEnvs<'_>,
) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    let mut pending = None;
    while pos < bytes.len() {
        let byte = bytes[pos];
        let start = pos;
        if matches!(byte, b' ' | b'\t') {
            while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
                pos += 1;
            }
            tokens.push(Token {
                start,
                end: pos,
                kind: Kind::Space,
                infix: false,
            });
            continue;
        }
        if byte == b'%' {
            tokens.push(Token {
                start,
                end: text.len(),
                kind: Kind::Comment,
                infix: false,
            });
            break;
        }
        if pending.is_some() && byte != b'{' {
            pending = None;
        }
        let math = state.in_math();
        let token = if byte == b'\\' {
            let (token, next_pending) =
                lex_command(text, pos, math, state, envs, pending);
            pending = next_pending;
            pos = token.end;
            token
        } else if byte == b'{' {
            state.brace_depth += 1;
            match pending.take() {
                Some(PendingGroup::Text) => {
                    state.push_context(Context::TextGroup(state.brace_depth));
                }
                Some(PendingGroup::Math) => {
                    state.push_context(Context::MathGroup(state.brace_depth));
                }
                None => {}
            }
            pos += 1;
            Token {
                start,
                end: pos,
                kind: Kind::Open,
                infix: false,
            }
        } else if byte == b'}' {
            if matches!(
                state.contexts.last(),
                Some(
                    Context::TextGroup(depth)
                        | Context::MathGroup(depth)
                ) if *depth == state.brace_depth
            ) {
                state.contexts.pop();
            }
            state.brace_depth = state.brace_depth.saturating_sub(1);
            pos += 1;
            Token {
                start,
                end: pos,
                kind: Kind::Close,
                infix: false,
            }
        } else if byte == b'$' {
            if bytes.get(pos + 1) == Some(&b'$') {
                state.toggle_context(Context::DisplayDollar);
                pos += 2;
            } else {
                state.toggle_context(Context::Dollar);
                pos += 1;
            }
            Token {
                start,
                end: pos,
                kind: Kind::Delim,
                infix: false,
            }
        } else if math && is_two_char_operator(bytes, pos) {
            pos += 2;
            Token {
                start,
                end: pos,
                kind: Kind::Operator,
                infix: true,
            }
        } else if is_operator_byte(byte) {
            pos += 1;
            let kind = if math { Kind::Operator } else { Kind::Operand };
            let sign = matches!(byte, b'+' | b'-');
            let infix = if math {
                if sign {
                    matches!(
                        state.prev_kind,
                        Some(Kind::Operand | Kind::Close | Kind::Postfix)
                    )
                } else {
                    true
                }
            } else {
                false
            };
            Token {
                start,
                end: pos,
                kind,
                infix,
            }
        } else if matches!(byte, b'(' | b'[') {
            pos += 1;
            Token {
                start,
                end: pos,
                kind: Kind::Open,
                infix: false,
            }
        } else if matches!(byte, b')' | b']') {
            pos += 1;
            Token {
                start,
                end: pos,
                kind: Kind::Close,
                infix: false,
            }
        } else if byte == b'&' {
            pos += 1;
            Token {
                start,
                end: pos,
                kind: Kind::Amp,
                infix: false,
            }
        } else if matches!(byte, b',' | b';' | b':') {
            pos += 1;
            Token {
                start,
                end: pos,
                kind: Kind::Separator,
                infix: false,
            }
        } else if matches!(byte, b'_' | b'^') {
            pos += 1;
            Token {
                start,
                end: pos,
                kind: Kind::Prefix,
                infix: false,
            }
        } else if matches!(byte, b'!' | b'\'') {
            pos += 1;
            Token {
                start,
                end: pos,
                kind: Kind::Postfix,
                infix: false,
            }
        } else if byte == b'|' && math {
            let closing = matches!(
                state.prev_kind,
                Some(Kind::Operand | Kind::Close | Kind::Postfix)
            );
            pos += 1;
            Token {
                start,
                end: pos,
                kind: if closing { Kind::Close } else { Kind::Open },
                infix: false,
            }
        } else {
            let len = text[pos..].chars().next().map_or(1, char::len_utf8);
            pos += len;
            Token {
                start,
                end: pos,
                kind: Kind::Operand,
                infix: false,
            }
        };
        if token.kind != Kind::Space && token.kind != Kind::Comment {
            state.prev_kind = Some(token.kind);
        }
        tokens.push(token);
    }
    tokens
}

/// Check for a two-character operator such as `:=` or `<=`.
fn is_two_char_operator(bytes: &[u8], pos: usize) -> bool {
    let pair = (bytes[pos], bytes.get(pos + 1).copied());
    matches!(
        pair,
        (
            b'<' | b'>' | b'!' | b'=' | b'+' | b'-' | b'*' | b'/' | b':',
            Some(b'=')
        ) | (b'<' | b'>', Some(b'>' | b'<'))
    )
}

/// Whether a byte can begin an operator.
const fn is_operator_byte(byte: u8) -> bool {
    matches!(byte, b'+' | b'-' | b'*' | b'/' | b'=' | b'<' | b'>')
}

/// Lex a command or control symbol beginning at `pos`.
#[allow(clippy::too_many_lines)]
fn lex_command(
    text: &str,
    pos: usize,
    math: bool,
    state: &mut MathState,
    envs: &MathEnvs<'_>,
    pending: Option<PendingGroup>,
) -> (Token, Option<PendingGroup>) {
    let bytes = text.as_bytes();
    let start = pos;
    let mut pos = pos + 1;
    if pos >= bytes.len() {
        return (
            Token {
                start,
                end: pos,
                kind: Kind::Operand,
                infix: false,
            },
            pending,
        );
    }
    if bytes[pos].is_ascii_alphabetic() {
        let name_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_alphabetic() {
            pos += 1;
        }
        let name = &text[name_start..pos];
        if matches!(name, "begin" | "end") && bytes.get(pos) == Some(&b'{') {
            if let Some(offset) = text[pos..].find('}') {
                let env = &text[pos + 1..pos + offset];
                let end = pos + offset + 1;
                if name == "begin" {
                    if envs.is_math(env) {
                        state.push_context(Context::Env(env.to_string()));
                    }
                    return (
                        Token {
                            start,
                            end,
                            kind: Kind::Open,
                            infix: false,
                        },
                        None,
                    );
                }
                if matches!(
                    state.contexts.last(),
                    Some(Context::Env(open)) if open == env
                ) {
                    state.contexts.pop();
                }
                return (
                    Token {
                        start,
                        end,
                        kind: Kind::Close,
                        infix: false,
                    },
                    None,
                );
            }
        }
        if TEXT_COMMANDS.contains(&name) {
            if bytes.get(pos) == Some(&b'*') {
                pos += 1;
            }
            return (
                Token {
                    start,
                    end: pos,
                    kind: Kind::Operand,
                    infix: false,
                },
                Some(PendingGroup::Text),
            );
        }
        if name == "ensuremath" {
            return (
                Token {
                    start,
                    end: pos,
                    kind: Kind::Operand,
                    infix: false,
                },
                Some(PendingGroup::Math),
            );
        }
        let kind = if SPACING_COMMANDS.contains(&name) {
            Kind::Separator
        } else if PREFIX_COMMANDS.contains(&name) {
            Kind::Prefix
        } else if OPERATOR_COMMANDS.contains(&name) {
            Kind::Operator
        } else if name == "left" {
            Kind::Open
        } else if name == "right" {
            Kind::Close
        } else {
            Kind::Operand
        };
        let infix = kind == Kind::Operator && math;
        return (
            Token {
                start,
                end: pos,
                kind,
                infix,
            },
            None,
        );
    }
    let symbol = text[pos..].chars().next().unwrap_or('\\');
    pos += symbol.len_utf8();
    let (kind, context) = match symbol {
        '\\' => (Kind::RowBreak, None),
        '(' => (Kind::Delim, Some((Context::Paren, true))),
        ')' => (Kind::Delim, Some((Context::Paren, false))),
        '[' => (Kind::Delim, Some((Context::Bracket, true))),
        ']' => (Kind::Delim, Some((Context::Bracket, false))),
        '{' => (Kind::Open, None),
        '}' => (Kind::Close, None),
        ',' | ':' | ';' | '!' | ' ' => (Kind::Separator, None),
        _ => (Kind::Operand, None),
    };
    if let Some((context, opening)) = context {
        state.push_or_close(context, opening);
    }
    (
        Token {
            start,
            end: pos,
            kind,
            infix: false,
        },
        None,
    )
}
