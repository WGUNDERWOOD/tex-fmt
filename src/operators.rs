//! Add spaces around infix operators in math mode.

use crate::args::Args;
use crate::comments::Line;
use crate::format::Pattern;
use crate::ignore::ignore_marker;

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

/// Commands whose argument contains text, identifiers, or dimensions.
const TEXT_COMMANDS: &[&str] = &[
    "label",
    "ref",
    "eqref",
    "pageref",
    "cite",
    "tag",
    "url",
    "operatorname",
    "hspace",
    "vspace",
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
#[derive(PartialEq, Eq, Debug)]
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
#[derive(Debug, Default)]
struct MathState {
    /// Currently open math delimiters and mode groups.
    contexts: Vec<Context>,
    /// Current brace depth, used to close text and math groups.
    brace_depth: usize,
    /// Kind of the last non-whitespace token.
    prev_kind: Option<Kind>,
    /// A command argument may begin on the following line.
    pending: Option<PendingGroup>,
}

impl MathState {
    fn in_math(&self) -> bool {
        self.contexts.last().is_some_and(Context::is_math)
    }

    fn close(&mut self, context: &Context) {
        if self.contexts.last() == Some(context) {
            self.contexts.pop();
        }
    }

    fn after_operand(&self) -> bool {
        matches!(
            self.prev_kind,
            Some(Kind::Operand | Kind::Close | Kind::Postfix)
        )
    }
}

/// The kind of a token, used to decide operator spacing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A complete operand, such as a letter, number, or symbol command.
    Operand,
    /// An opening delimiter.
    Open,
    /// A closing delimiter.
    Close,
    /// A prefix operator, such as `\sin` or `\sum`.
    Prefix,
    /// A subscript or superscript marker.
    Script,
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
    /// A command outside math mode.
    Text,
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
    /// Replace the preceding whitespace with one space.
    space_before: bool,
}

/// A group waiting for an opening brace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingGroup {
    /// A text-mode group.
    Text,
    /// A math-mode group from `\ensuremath`.
    Math,
}

/// Add spaces around infix operators in math mode.
///
/// Protected regions from [`crate::format`] are copied unchanged, and their
/// offsets are updated for the rewritten text.
pub(crate) fn space_operators(
    text: &str,
    protected: &mut [(usize, String)],
    args: &Args,
) -> String {
    let mut state = MathState::default();
    let mut output = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, mask) in protected {
        space_lines(&text[cursor..*start], &mut state, args, &mut output);
        cursor = *start + mask.len();
        let original = &text[*start..cursor];
        *start = output.len();
        output.push_str(original);
        // Multiline literals can have math delimiters on either side.
        // Ignore blocks and verbatim contents have no mask to scan.
        if mask != original {
            for line in mask.lines() {
                tokenize_line(line, &mut state, args);
            }
        }
    }
    space_lines(&text[cursor..], &mut state, args, &mut output);
    output
}

fn space_lines(
    text: &str,
    state: &mut MathState,
    args: &Args,
    output: &mut String,
) {
    for line in text.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        let source = Line::new(content, &Pattern::new(content));
        let scan = source.masked();
        let mut tokens = tokenize_line(scan, state, args);
        if scan.trim_end().ends_with("% tex-fmt: skip")
            || ignore_marker(scan).is_some()
        {
            output.push_str(line);
            continue;
        }
        mark_spaces(&mut tokens, scan);
        // Masked literals can contain multibyte characters. Only slice the
        // original source at edited gaps, never inside a literal.
        let mut cursor = 0;
        for pair in tokens.windows(2) {
            if pair[1].space_before {
                output.push_str(&line[cursor..pair[0].end]);
                output.push(' ');
                cursor = pair[1].start;
            }
        }
        output.push_str(&line[cursor..]);
    }
}

fn mark_spaces(tokens: &mut [Token], text: &str) {
    for index in 0..tokens.len() {
        let token = tokens[index];
        if token.infix {
            if index > 0 {
                let previous = tokens[index - 1];
                if previous.kind == Kind::Amp
                    && index >= 2
                    && tokens[index - 2].end == previous.start
                {
                    tokens[index - 1].space_before = true;
                } else if allows_space_before(previous.kind) {
                    tokens[index].space_before = true;
                }
            }
            if let Some(next) = tokens.get_mut(index + 1) {
                next.space_before = allows_space_after(next.kind);
            }
        } else if matches!(token.kind, Kind::Operand | Kind::Prefix) {
            let Some(name) = text[token.start..token.end].strip_prefix('\\')
            else {
                continue;
            };
            let end = command_end(tokens, index, text, name);
            if end > index + 1
                && end < tokens.len()
                && tokens[end - 1].end == tokens[end].start
                && allows_space_after(tokens[end].kind)
                && !text[tokens[end].start..].starts_with('.')
            {
                tokens[end].space_before = true;
            }
        }
    }
}

/// Find the index after a command and its scripts or arguments.
fn command_end(
    tokens: &[Token],
    start: usize,
    text: &str,
    name: &str,
) -> usize {
    if tokens[start].kind == Kind::Prefix {
        return skip_scripts(tokens, start + 1, text);
    }
    let count = if TWO_ARGUMENT_COMMANDS.contains(&name) {
        2
    } else if ONE_ARGUMENT_COMMANDS.contains(&name) {
        1
    } else {
        return start + 1;
    };
    let mut index = start + 1;
    if matches!(name, "sqrt" | "cfrac")
        && tokens
            .get(index)
            .is_some_and(|t| &text[t.start..t.end] == "[")
    {
        index = skip_argument(tokens, index, text);
    }
    for _ in 0..count {
        index = skip_argument(tokens, index, text);
    }
    skip_scripts(tokens, index, text)
}

fn skip_scripts(tokens: &[Token], mut index: usize, text: &str) -> usize {
    while tokens.get(index).is_some_and(|t| t.kind == Kind::Script) {
        index = skip_argument(tokens, index + 1, text);
    }
    index
}

/// A TeX argument is one token or a braced group. Only match the relevant
/// delimiters so an unpaired parenthesis inside a group cannot end it.
fn skip_argument(tokens: &[Token], start: usize, text: &str) -> usize {
    let Some(first) = tokens.get(start) else {
        return tokens.len();
    };
    let open = &text[first.start..first.end];
    let close = match open {
        "{" => "}",
        "[" => "]",
        _ => return start + 1,
    };
    let mut depth = 1;
    for (index, token) in tokens.iter().enumerate().skip(start + 1) {
        let value = &text[token.start..token.end];
        if value == open {
            depth += 1;
        } else if value == close {
            depth -= 1;
            if depth == 0 {
                return index + 1;
            }
        }
    }
    tokens.len()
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
fn tokenize_line(text: &str, state: &mut MathState, args: &Args) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let start = pos;
        let byte = bytes[pos];
        pos += 1;
        if matches!(byte, b' ' | b'\t') {
            continue;
        }
        if byte == b'%' {
            break;
        }
        let pending = state.pending.take();
        let math = state.in_math();
        let kind = match byte {
            b'\\' => lex_command(text, &mut pos, state, args),
            b'{' => {
                state.brace_depth += 1;
                if let Some(group) = pending {
                    state.contexts.push(match group {
                        PendingGroup::Text => {
                            Context::TextGroup(state.brace_depth)
                        }
                        PendingGroup::Math => {
                            Context::MathGroup(state.brace_depth)
                        }
                    });
                }
                Kind::Open
            }
            b'}' => {
                if matches!(state.contexts.last(),
                    Some(Context::TextGroup(depth) | Context::MathGroup(depth))
                    if *depth == state.brace_depth)
                {
                    state.contexts.pop();
                }
                state.brace_depth = state.brace_depth.saturating_sub(1);
                Kind::Close
            }
            b'$' => {
                // In $a$$b$ the middle dollars close and reopen inline math.
                if state.contexts.last() == Some(&Context::Dollar) {
                    state.contexts.pop();
                } else if bytes.get(pos) == Some(&b'$') {
                    pos += 1;
                    if state.contexts.last() == Some(&Context::DisplayDollar) {
                        state.contexts.pop();
                    } else {
                        state.contexts.push(Context::DisplayDollar);
                    }
                } else {
                    state.contexts.push(Context::Dollar);
                }
                Kind::Delim
            }
            _ if math
                && state.prev_kind == Some(Kind::Script)
                && is_operator_byte(byte) =>
            {
                Kind::Operand
            }
            _ if math && is_two_char_operator(bytes, start) => {
                pos += 1;
                Kind::Operator
            }
            _ if math && is_operator_byte(byte) => Kind::Operator,
            b'(' | b'[' => Kind::Open,
            b')' | b']' => Kind::Close,
            b'&' => Kind::Amp,
            b',' | b';' | b':' => Kind::Separator,
            b'_' | b'^' => Kind::Script,
            b'!' | b'\'' => Kind::Postfix,
            b'|' if math && state.after_operand() => Kind::Close,
            b'|' if math => Kind::Open,
            _ => {
                pos = start + text[start..].chars().next().unwrap().len_utf8();
                Kind::Operand
            }
        };
        let sign = matches!(&text[start..pos], "+" | "-" | "\\pm" | "\\mp");
        let infix = kind == Kind::Operator && (!sign || state.after_operand());
        tokens.push(Token {
            start,
            end: pos,
            kind,
            infix,
            space_before: false,
        });
        state.prev_kind = Some(kind);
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

/// Read a control word or symbol after its opening backslash.
fn lex_command(
    text: &str,
    pos: &mut usize,
    state: &mut MathState,
    args: &Args,
) -> Kind {
    let start = *pos;
    let bytes = text.as_bytes();
    while bytes.get(*pos).is_some_and(u8::is_ascii_alphabetic) {
        *pos += 1;
    }
    let name = &text[start..*pos];
    if name.is_empty() {
        let Some(symbol) = text[start..].chars().next() else {
            return Kind::Operand;
        };
        *pos += symbol.len_utf8();
        match symbol {
            '(' => state.contexts.push(Context::Paren),
            ')' => state.close(&Context::Paren),
            '[' => state.contexts.push(Context::Bracket),
            ']' => state.close(&Context::Bracket),
            '\\' => return Kind::RowBreak,
            '{' => return Kind::Open,
            '}' => return Kind::Close,
            ',' | ':' | ';' | '!' | ' ' => return Kind::Separator,
            _ => return Kind::Operand,
        }
        return Kind::Delim;
    }
    if matches!(name, "begin" | "end") && bytes.get(*pos) == Some(&b'{') {
        if let Some(offset) = text[*pos..].find('}') {
            let env = &text[*pos + 1..*pos + offset];
            *pos += offset + 1;
            if name == "begin" {
                if MATH_ENVS.contains(&env)
                    || args.math.iter().any(|item| item == env)
                {
                    state.contexts.push(Context::Env(env.to_owned()));
                }
                return Kind::Open;
            }
            if matches!(state.contexts.last(), Some(Context::Env(open)) if open == env)
            {
                state.contexts.pop();
            }
            return Kind::Close;
        }
    }
    if name == "ensuremath" {
        state.pending = Some(PendingGroup::Math);
    } else if !state.in_math() {
        return Kind::Text;
    } else if TEXT_COMMANDS.contains(&name) {
        if bytes.get(*pos) == Some(&b'*') {
            *pos += 1;
        }
        state.pending = Some(PendingGroup::Text);
    } else if SPACING_COMMANDS.contains(&name) {
        return Kind::Separator;
    } else if PREFIX_COMMANDS.contains(&name) {
        return Kind::Prefix;
    } else if OPERATOR_COMMANDS.contains(&name) {
        return Kind::Operator;
    } else if name == "left" {
        return Kind::Open;
    } else if name == "right" {
        return Kind::Close;
    }
    Kind::Operand
}
