//! Format spacing around infix operators in math mode.

use crate::args::{Args, OperatorSpacing};
use crate::comments::Line;
use crate::format::Pattern;
use crate::ignore::ignore_marker;
use std::borrow::Cow;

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

/// Number of non-math arguments before returning to the enclosing mode.
/// For example, \textcolor takes a color followed by content in the
/// current mode, whereas \colorbox puts its content in a text box.
fn protected_args(name: &str) -> Option<(u8, ArgumentMode)> {
    use ArgumentMode::{Hyperref, Metadata, Normal, Tikz};
    match name {
        "label" | "tag" => Some((1, Metadata)),
        "tikz" => Some((1, Tikz)),
        "ref" | "eqref" | "pageref" | "cite" | "url" | "nolinkurl" | "path"
        | "operatorname" | "hspace" | "vspace" | "includegraphics"
        | "color" | "textcolor" | "num" | "numlist" | "numproduct" | "unit"
        | "si" | "ang" | "autoref" | "nameref" | "cref" | "Cref" | "citep"
        | "citet" | "input" | "include" | "framebox" | "makebox" => {
            Some((1, Normal))
        }
        "rule" | "href" | "colorbox" | "raisebox" | "qty" | "SI"
        | "qtylist" | "qtyproduct" | "SIlist" | "numrange" | "hyperlink"
        | "hypertarget" | "rotatebox" | "adjustbox" => Some((2, Normal)),
        "hyperref" => Some((4, Hyperref)),
        "fcolorbox" | "qtyrange" | "SIrange" | "resizebox" => Some((3, Normal)),
        _ => None,
    }
}

/// Text groups may themselves contain explicitly delimited math.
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
    "not",
    "pmod",
    "lim",
    "limsup",
    "liminf",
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
];

/// Named delimiters and commands that size the following delimiter.
const OPEN_COMMANDS: &[&str] = &[
    "langle", "lvert", "lVert", "lbrace", "lceil", "lfloor", "lgroup", "left",
    "bigl", "Bigl", "biggl", "Biggl",
];
const CLOSE_COMMANDS: &[&str] = &[
    "rangle", "rvert", "rVert", "rbrace", "rceil", "rfloor", "rgroup", "right",
    "bigr", "Bigr", "biggr", "Biggr",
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

/// Scan opaque arguments without interpreting their contents as TeX math.
/// Keep state across lines and comments, including between arguments.
#[derive(Debug, Default)]
struct ProtectedArgs {
    remaining: u8,
    braces: usize,
    optional: bool,
    // Some commands need special handling beyond counting braces.
    mode: ArgumentMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ArgumentMode {
    #[default]
    Normal,
    Metadata,
    Hyperref,
    Tikz,
    TikzPath,
    Environment(&'static str),
}

impl ProtectedArgs {
    fn scan(&mut self, text: &str, pos: &mut usize) -> Option<Kind> {
        use ArgumentMode::{Environment, Hyperref, Metadata, Tikz, TikzPath};
        let bytes = text.as_bytes();
        // Braced arguments and optional arguments end at their closing
        // delimiter. Bare TikZ paths and environments have their own terminators.
        let mut grouped = !matches!(self.mode, TikzPath | Environment(_));
        if grouped && self.braces == 0 && !self.optional {
            match bytes[*pos] {
                b'[' => {
                    self.optional = true;
                    // hyperref supports both [label]{text} and four groups.
                    if self.mode == Hyperref {
                        self.remaining = 1;
                    }
                    *pos += 1;
                }
                b'{' => {
                    self.braces = 1;
                    *pos += 1;
                }
                _ if self.mode == Tikz => {
                    self.mode = TikzPath;
                    grouped = false;
                }
                _ => {
                    self.remaining = 0;
                    return None;
                }
            }
        }
        while *pos < bytes.len() {
            let byte = bytes[*pos];
            if byte == b'%' {
                break;
            }
            *pos += 1;
            match byte {
                b'\\' => {
                    if let Environment(end) = self.mode {
                        if text[*pos..].starts_with(end) {
                            *pos += end.len();
                            self.remaining = 0;
                            return Some(Kind::Close);
                        }
                    }
                    if let Some(c) = text[*pos..].chars().next() {
                        *pos += c.len_utf8();
                    }
                }
                b'{' => self.braces += 1,
                b'}' if self.braces > 0 => {
                    self.braces -= 1;
                    if grouped && self.braces == 0 && !self.optional {
                        self.remaining -= 1;
                        return Some(if self.mode == Metadata {
                            Kind::Separator
                        } else {
                            Kind::Close
                        });
                    }
                }
                b';' if self.mode == TikzPath && self.braces == 0 => {
                    self.remaining = 0;
                    return Some(Kind::Close);
                }
                b']' if self.optional && self.braces == 0 => {
                    self.optional = false;
                    return Some(Kind::Close);
                }
                _ => {}
            }
        }
        Some(Kind::Text)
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
    protected: ProtectedArgs,
}

impl MathState {
    fn in_math(&self) -> bool {
        !matches!(self.contexts.last(), None | Some(Context::TextGroup(_)))
    }

    fn close(&mut self, context: &Context) {
        if self.contexts.last() == Some(context) {
            self.contexts.pop();
        }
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
    /// A vertical bar to resolve after recognizing scripted operators.
    Bar,
    /// A relation separating two independently formatted expressions.
    Condition,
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

impl Kind {
    const fn ends_operand(self) -> bool {
        matches!(self, Self::Operand | Self::Close | Self::Postfix)
    }
}

/// A token in a block of LaTeX source.
#[derive(Clone, Copy, Debug)]
struct Token {
    /// Start byte offset in the block.
    start: usize,
    /// End byte offset in the block.
    end: usize,
    /// Token kind.
    kind: Kind,
    /// Whether the token is an infix operator.
    infix: bool,
    /// Desired gap before this token, or None to preserve it.
    space_before: Option<bool>,
}

/// A group waiting for an opening brace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingGroup {
    /// A text-mode group.
    Text,
    /// A math-mode group from `\ensuremath`.
    Math,
}

/// Format spacing around infix operators in math mode.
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
    // Retain tokens until the enclosing math ends. Offsets refer to the
    // original block, even across line breaks and masked literals.
    let mut tokens = Vec::new();
    let mut scan = String::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        let source = Line::new(content, &Pattern::new(content));
        // The literal mask can hide \href and its URL when the line
        // contains a percent sign. Keep the command and a dummy first
        // argument visible so its link text is protected too.
        let mut mask = Cow::Borrowed(source.masked());
        for span in &source.literals {
            if content[span.clone()].starts_with("\\href") {
                let masked = mask.to_mut();
                masked.replace_range(span.start..span.start + 6, "\\href{");
                masked.replace_range(span.end - 1..span.end, "}");
            }
        }
        let line_tokens = tokenize_line(&mask, state, args);
        let skip = mask.trim_end().ends_with("% tex-fmt: skip")
            || ignore_marker(&mask).is_some();
        if !skip {
            for mut token in line_tokens {
                token.start += scan.len();
                token.end += scan.len();
                tokens.push(token);
            }
            scan.push_str(&mask);
            if line.ends_with('\n') {
                scan.push('\n');
            }
        }
        if skip || state.contexts.is_empty() {
            let end = offset + scan.len();
            write_block(&text[offset..end], &scan, &mut tokens, args, output);
            tokens.clear();
            scan.clear();
            offset = end;
            if skip {
                output.push_str(line);
                offset += line.len();
            }
        }
    }
    write_block(&text[offset..], &scan, &mut tokens, args, output);
}

fn write_block(
    original: &str,
    scan: &str,
    tokens: &mut [Token],
    args: &Args,
    output: &mut String,
) {
    mark_spaces(tokens, scan, args.space_operators);
    let mut cursor = 0;
    for pair in tokens.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        let Some(space) = right.space_before else {
            continue;
        };
        // Never replace a line break or trailing comment with a space.
        if scan[left.end..right.start].contains('\n') {
            continue;
        }
        output.push_str(&original[cursor..left.end]);
        let word = &scan[left.start..left.end];
        if space
            || (word.starts_with('\\')
                && word.as_bytes().last().is_some_and(u8::is_ascii_alphabetic)
                && scan.as_bytes()[right.start].is_ascii_alphabetic())
        {
            output.push(' ');
        }
        cursor = right.start;
    }
    output.push_str(&original[cursor..]);
}

/// A single symbol or number, optionally signed.
fn simple_operand(tokens: &[Token]) -> bool {
    match tokens {
        [one] => one.kind == Kind::Operand,
        [sign, one] => {
            sign.kind == Kind::Operator
                && !sign.infix
                && one.kind == Kind::Operand
        }
        _ => false,
    }
}

/// Cozy tightens only simple scripts and parenthesized or bracketed
/// expressions. A nested group makes its parent complex, so only the
/// innermost opening delimiter can still be a candidate.
fn mark_simple(tokens: &mut [Token], text: &str) {
    let mut start = None;
    for i in 0..tokens.len() {
        let token = tokens[i];
        if token.kind == Kind::Open {
            let prev = tokens[..i].last();
            let eligible = match &text[token.start..token.end] {
                "(" => true,
                "[" => !prev.is_some_and(|t| {
                    matches!(&text[t.start..t.end], "\\sqrt" | "\\cfrac")
                }),
                "{" => prev.is_some_and(|t| t.kind == Kind::Script),
                _ => false,
            };
            start = eligible.then_some(i + 1);
        } else if token.kind == Kind::Close {
            let Some(begin) = start.take() else { continue };
            // Assess arguments and conditional probabilities independently.
            for run in tokens[begin..i].split_mut(|t| {
                t.kind == Kind::Condition || &text[t.start..t.end] == ","
            }) {
                let Some(op) = run.iter().position(|t| t.infix) else {
                    continue;
                };
                if simple_operand(&run[..op]) && simple_operand(&run[op + 1..])
                {
                    run[op].space_before = Some(false);
                }
            }
        } else if matches!(token.kind, Kind::Delim | Kind::Amp | Kind::RowBreak)
        {
            start = None;
        }
    }
}

/// The first token after a scripted function or limit starts its argument.
/// In particular, the minus in `\sum_i -x_i` is unary.
fn mark_prefixes(tokens: &mut [Token], text: &str) {
    for index in 0..tokens.len() {
        let token = tokens[index];
        let mut start = index + 1;
        if token.kind == Kind::Operand
            && matches!(
                &text[token.start..token.end],
                "\\operatorname" | "\\operatorname*"
            )
        {
            // The protected name is one token, plus any continued lines.
            while tokens.get(start).is_some_and(|t| t.kind == Kind::Text) {
                start += 1;
            }
            if !tokens.get(start).is_some_and(|t| t.kind == Kind::Close) {
                continue;
            }
            start += 1;
        } else if token.kind != Kind::Prefix {
            continue;
        }
        if tokens.get(start).is_some_and(|t| {
            matches!(
                &text[t.start..t.end],
                "\\limits" | "\\nolimits" | "\\displaylimits"
            )
        }) {
            start += 1;
        }
        let mut end = start;
        while tokens.get(end).is_some_and(|t| t.kind == Kind::Script) {
            end = skip_argument(tokens, end + 1, text);
        }
        if end == start {
            continue;
        }
        let Some(next) = tokens.get_mut(end) else {
            continue;
        };
        let value = &text[next.start..next.end];
        if is_sign(value) {
            next.infix = false;
        }
        if allows_space_after(next.kind) && !next.infix && value != "." {
            next.space_before = Some(true);
        }
    }
}

fn is_sign(value: &str) -> bool {
    matches!(value, "+" | "-" | "\\pm" | "\\mp")
}

/// A bar at the start of an operand opens an absolute value or norm.
/// Between operands, with no matching opener, it separates conditions.
fn mark_bars(tokens: &mut [Token], text: &str) {
    let mut open = Vec::new();
    for i in 0..tokens.len() {
        let token = tokens[i];
        if matches!(token.kind, Kind::Delim | Kind::Amp | Kind::RowBreak) {
            open.clear();
        }
        if token.kind != Kind::Bar {
            continue;
        }
        let prev = tokens[..i].last();
        let value = &text[token.start..token.end];
        let begins = token.space_before == Some(true)
            || !prev.is_some_and(|p| p.kind.ends_operand());
        let kind = if begins {
            open.push(value);
            Kind::Open
        } else if open.last() == Some(&value) {
            open.pop();
            Kind::Close
        } else if value == "|"
            && tokens
                .get(i + 1)
                .is_some_and(|t| allows_space_after(t.kind) && !t.infix)
            && prev.is_none_or(|p| &text[p.start..p.end] != "\\right")
        {
            Kind::Condition
        } else {
            Kind::Close
        };
        tokens[i].kind = kind;
        tokens[i].infix = kind == Kind::Condition;
        if let Some(next) = tokens.get_mut(i + 1) {
            if is_sign(&text[next.start..next.end]) {
                next.infix = kind == Kind::Close;
            }
        }
    }
}

fn mark_spaces(tokens: &mut [Token], text: &str, style: OperatorSpacing) {
    mark_prefixes(tokens, text);
    mark_bars(tokens, text);
    let spaced = style != OperatorSpacing::Compact;
    if style == OperatorSpacing::Cozy {
        mark_simple(tokens, text);
    }
    for index in 0..tokens.len() {
        let token = tokens[index];
        let space = if token.infix {
            let space = token.space_before.unwrap_or(spaced);
            if index > 0 {
                let previous = tokens[index - 1];
                if previous.kind == Kind::Amp {
                    tokens[index].space_before = Some(false);
                    if index >= 2 && allows_space_before(tokens[index - 2].kind)
                    {
                        tokens[index - 1].space_before = Some(spaced);
                    }
                } else if allows_space_before(previous.kind) {
                    tokens[index].space_before = Some(space);
                }
            }
            space
        } else if token.kind == Kind::Operator
            && index > 0
            && !matches!(
                tokens[index - 1].kind,
                Kind::Separator | Kind::Amp | Kind::RowBreak
            )
        {
            // Unary signs stay attached to the operand.
            false
        } else {
            continue;
        };
        if let Some(next) = tokens
            .get_mut(index + 1)
            .filter(|t| allows_space_after(t.kind))
        {
            next.space_before = Some(space);
        }
    }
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
    kind.ends_operand() || matches!(kind, Kind::Operator)
}

/// Whether whitespace may be inserted after this token kind.
const fn allows_space_after(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Operand | Kind::Open | Kind::Prefix | Kind::Operator | Kind::Bar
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
        if matches!(byte, b' ' | b'\t') {
            pos += 1;
            continue;
        }
        if byte == b'%' {
            break;
        }
        let kind = next_kind(text, &mut pos, state, args);
        let sign = is_sign(&text[start..pos]);
        let infix = kind == Kind::Condition
            || (kind == Kind::Operator
                && (!sign || state.prev_kind.is_some_and(Kind::ends_operand)));
        tokens.push(Token {
            start,
            end: pos,
            kind,
            infix,
            space_before: None,
        });
        state.prev_kind = Some(kind);
    }
    tokens
}

/// Read a token, treating protected arguments as indivisible groups.
fn next_kind(
    text: &str,
    pos: &mut usize,
    state: &mut MathState,
    args: &Args,
) -> Kind {
    if state.protected.remaining > 0 {
        if let Some(kind) = state.protected.scan(text, pos) {
            return kind;
        }
    }
    let start = *pos;
    let bytes = text.as_bytes();
    let byte = bytes[start];
    *pos += 1;
    let pending = state.pending.take();
    let math = state.in_math();
    match byte {
        b'\\' => lex_command(text, pos, state, args),
        b'{' => {
            state.brace_depth += 1;
            if let Some(group) = pending {
                state.contexts.push(match group {
                    PendingGroup::Text => Context::TextGroup(state.brace_depth),
                    PendingGroup::Math => Context::MathGroup(state.brace_depth),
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
            } else if bytes.get(*pos) == Some(&b'$') {
                *pos += 1;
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
        // An unbraced script takes exactly one TeX token.
        _ if math
            && state.prev_kind != Some(Kind::Script)
            && (byte.is_ascii_digit()
                || (byte == b'.'
                    && bytes.get(*pos).is_some_and(u8::is_ascii_digit))) =>
        {
            *pos = number_end(bytes, start);
            Kind::Operand
        }
        _ if math && is_two_char_operator(bytes, start) => {
            *pos += 1;
            Kind::Operator
        }
        _ if math && is_operator_byte(byte) => Kind::Operator,
        b'(' | b'[' => Kind::Open,
        b')' | b']' => Kind::Close,
        b'&' => Kind::Amp,
        b',' | b';' | b':' => Kind::Separator,
        b'_' | b'^' => Kind::Script,
        b'!' | b'\'' => Kind::Postfix,
        b'|' if math => Kind::Bar,
        _ => {
            *pos = start + text[start..].chars().next().unwrap().len_utf8();
            Kind::Operand
        }
    }
}

/// Consume a decimal and an optional exponent. Only absorb the sign
/// when an exponent digit follows, so 2e-x remains subtraction.
fn number_end(bytes: &[u8], start: usize) -> usize {
    let digits_end = |mut pos: usize| {
        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        pos
    };
    let mut pos = digits_end(start);
    if bytes.get(pos) == Some(&b'.') {
        pos = digits_end(pos + 1);
    }
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        let mut exponent = pos + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        if bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
            return digits_end(exponent);
        }
    }
    pos
}

/// Check for a two-character operator such as `:=` or `<=`.
fn is_two_char_operator(bytes: &[u8], pos: usize) -> bool {
    let pair = (bytes[pos], bytes.get(pos + 1).copied());
    matches!(
        pair,
        (
            b'<' | b'>' | b'=' | b'+' | b'-' | b'*' | b'/' | b':',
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
            '|' if state.in_math() => return Kind::Bar,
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
                let end = match env {
                    "tikzpicture" => Some("end{tikzpicture}"),
                    "adjustbox" => Some("end{adjustbox}"),
                    _ => None,
                };
                if let Some(end) = end {
                    state.protected.remaining = 1;
                    state.protected.mode = ArgumentMode::Environment(end);
                } else if MATH_ENVS.contains(&env)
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
    } else if !state.in_math() && name != "tikz" {
        return Kind::Text;
    } else if let Some((count, mode)) = protected_args(name) {
        if bytes.get(*pos) == Some(&b'*') {
            *pos += 1;
        }
        state.protected.remaining = count;
        state.protected.mode = mode;
        if mode == ArgumentMode::Metadata {
            return Kind::Separator;
        }
    } else if TEXT_COMMANDS.contains(&name) {
        if bytes.get(*pos) == Some(&b'*') {
            *pos += 1;
        }
        state.pending = Some(PendingGroup::Text);
    } else if SPACING_COMMANDS.contains(&name)
        || matches!(name, "notag" | "nonumber")
    {
        return Kind::Separator;
    } else if PREFIX_COMMANDS.contains(&name) {
        return Kind::Prefix;
    } else if name == "mid" {
        return Kind::Condition;
    } else if OPERATOR_COMMANDS.contains(&name) {
        return Kind::Operator;
    } else if OPEN_COMMANDS.contains(&name) {
        return Kind::Open;
    } else if CLOSE_COMMANDS.contains(&name) {
        return Kind::Close;
    }
    Kind::Operand
}
