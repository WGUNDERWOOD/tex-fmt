//! Regexes and matching utilities

use regex::{Regex, RegexSet};
use std::sync::LazyLock;

/// Match a LaTeX \item
pub const ITEM: &str = "\\item";

/// Match a LaTeX \begin{...}
pub const ENV_BEGIN: &str = "\\begin{";

/// Match a LaTeX \end{...}
pub const ENV_END: &str = "\\end{";

/// Acceptable LaTeX file extensions
pub const EXTENSIONS: [&str; 4] = ["tex", "bib", "sty", "cls"];

/// Match a LaTeX \verb|...|
pub const VERBS: [&str; 3] = ["\\verb|", "\\verb+", "\\mintinline"];

/// Regex matches for sectioning commands
const SPLITTING: [&str; 6] = [
    r"\\begin\{",
    r"\\end\{",
    r"\\item(?:$|[^a-zA-Z])",
    r"\\(?:sub){0,2}section\*?\{",
    r"\\chapter\*?\{",
    r"\\part\*?\{",
];

// A static `String` which is a regex to match any of [`SPLITTING_COMMANDS`].
static SPLITTING_STRING: LazyLock<String> =
    LazyLock::new(|| ["(", SPLITTING.join("|").as_str(), ")"].concat());

// Regex that matches splitting commands
pub static RE_SPLITTING: LazyLock<RegexSet> =
    LazyLock::new(|| RegexSet::new(SPLITTING).unwrap());

pub(crate) static RE_SPLITTING_COMMAND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&SPLITTING_STRING).unwrap());

// Matches splitting commands with non-whitespace characters before it.
pub static RE_SPLITTING_SHARED_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        [r"(:?\S.*?)", "(:?", SPLITTING_STRING.as_str(), ".*)"]
            .concat()
            .as_str(),
    )
    .unwrap()
});

// Matches any splitting command with non-whitespace
// characters before it, catches the previous text in a group called
// "prev" and captures the command itself and the remaining text
// in a group called "env".
pub static RE_SPLITTING_SHARED_LINE_CAPTURE: LazyLock<Regex> =
    LazyLock::new(|| {
        Regex::new(
            [
                r"(?P<prev>\S.*?)",
                "(?P<env>",
                SPLITTING_STRING.as_str(),
                ".*)",
            ]
            .concat()
            .as_str(),
        )
        .unwrap()
    });

/// Environments where a space before or after `\begin` or `\end` has no effect,
/// as they start a new line in the PDF or are only used in mathematics.
const SPACE_SAFE_ENVS: &str = r"(?x:
    (?: document | abstract | center | flushleft | flushright
      | quote | quotation | verse | verbatim | lstlisting
      | itemize | enumerate | description
      | theorem | lemma | proposition | corollary | definition | example
      | remark | proof
      | cases | array | [pbBvV]?matrix | smallmatrix
      | split | aligned | alignedat | gathered )
    | (?: equation | align | alignat | flalign | gather
      | multline | eqnarray | displaymath ) \*?
)";

/// Text which can have a space added after it without changing the PDF: a
/// command name, a line break, the start of a displayed equation, or the start
/// or end of an environment in [`SPACE_SAFE_ENVS`]
pub(crate) static RE_SPACE_SAFE_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?x) (?: ^ | [^\\] ) (?: \\\\ )* (?:
            \$\$
            | \\ (?: [a-zA-Z@]+ | \\ | \[ )
            | \\ (?: begin | end ) \{{ {SPACE_SAFE_ENVS} \}}
        ) $"
    ))
    .unwrap()
});

/// Commands which can have a space added before them without changing the PDF:
/// sections, items, the environments in [`SPACE_SAFE_ENVS`], and the end of
/// some others which ignore a space at the end of their contents
pub(crate) static RE_SPACE_SAFE_AFTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?x) ^ \\ (?:
            item | (?:sub)*section | chapter | part
            | (?: begin | end ) \{{ {SPACE_SAFE_ENVS} \}}
            | end \{{ (?:
                tabular[*x]? | longtable | minipage | (?: figure | table ) \*?
            ) \}}
        )"
    ))
    .unwrap()
});

/// Multiple spaces after a non-space character, to remove from tables
pub(crate) static RE_DOUBLE_SPACES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\S) {2,}").unwrap());
