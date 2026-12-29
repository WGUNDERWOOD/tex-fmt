//! Main arguments

use crate::cli::get_cli_args;
use crate::config::{get_config, get_config_args, ConfigError};
use crate::logging::{record_file_log, Log};
use crate::search::find_files;
use clap::{Parser, ValueEnum};
use clap_complete::Shell;
use colored::Colorize;
use log::Level;
use log::LevelFilter;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::path::PathBuf;

const DISPLAY_HEADER_WIDTH: usize = 24;

/// Default line length for wrapping
const DEFAULT_WRAPLEN: usize = 80;

/// Default number of characters to use as tab size
const DEFAULT_TABSIZE: u8 = 2;

/// Arguments passed to tex-fmt
///
/// The `--args` output lists the fields in this order, except for those
/// marked `serde(skip)`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
#[allow(clippy::struct_excessive_bools)]
pub struct Args {
    /// Check formatting, do not modify files
    pub check: bool,
    /// Show diff of changes, do not modify files
    pub diff: bool,
    /// Print to stdout, do not modify files
    pub print: bool,
    /// Return non-0 exit code when modifying files
    pub fail_on_change: bool,
    /// Wrap long lines
    pub wrap: bool,
    /// Maximum allowed line length
    pub wraplen: usize,
    /// Wrap lines longer than this
    pub wrapmin: usize,
    /// Number of characters to use as tab size
    pub tabsize: u8,
    /// Characters to use for indentation
    pub tabchar: TabChar,
    /// Read from stdin and output to stdout
    pub stdin: bool,
    /// Path to config file
    #[serde(serialize_with = "serialize_config")]
    pub config: Option<PathBuf>,
    /// Verbosity level for log messages
    #[serde(serialize_with = "serialize_verbosity")]
    pub verbosity: LevelFilter,
    /// Extra list environments
    pub lists: Vec<String>,
    /// Extra verbatim environments
    pub verbatims: Vec<String>,
    /// Environments which are not indented
    pub no_indent_envs: Vec<String>,
    /// Extra table environments
    pub tables: Vec<String>,
    /// Extra math environments to align
    pub math: Vec<String>,
    /// Characters after which lines can be wrapped
    pub wrap_chars: Vec<char>,
    /// Enable table formatting
    pub format_tables: bool,
    /// Enable mathematics formatting
    pub format_math: bool,
    /// Space infix operators and commands in math mode
    pub space_operators: OperatorSpacing,
    /// Indent the contents of sectioning commands
    pub indent_sections: bool,
    /// List of files to be formatted
    pub files: Vec<PathBuf>,
    /// Recursive search for files
    pub recursive: bool,
    /// Print arguments and exit
    #[serde(skip)]
    pub arguments: bool,
}

/// Display the config path in `--args` output
// serde requires a reference to the field.
#[allow(clippy::ref_option)]
fn serialize_config<S: Serializer>(
    config: &Option<PathBuf>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match config {
        None => serializer.serialize_str("None"),
        Some(c) => serializer.serialize_str(&c.display().to_string()),
    }
}

/// Display the verbosity in lowercase in `--args` output
// serde requires a reference to the field.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn serialize_verbosity<S: Serializer>(
    verbosity: &LevelFilter,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&verbosity.to_string().to_lowercase())
}

/// Arguments using Options to track CLI/config file/default values
///
/// Both the CLI and config files are read directly into this struct.
/// Fields marked `arg(skip)` cannot be set from the CLI, and fields marked
/// `serde(skip)` cannot be set from a config file. Unknown config keys are
/// ignored. The order of the fields sets the order of the CLI options.
///
/// CLI flags use `num_args = 0` with `default_missing_value` rather than
/// `ArgAction::SetTrue`, so that an absent flag is `None` rather than
/// `Some(false)` and does not override the config file.
#[derive(Clone, Debug, Default, Deserialize, Parser)]
#[serde(rename_all = "kebab-case")]
#[command(
    name = "tex-fmt",
    author = "William George Underwood, wg.underwood13@gmail.com",
    about = clap::crate_description!(),
    long_about = None,
    version = clap::crate_version!(),
    before_help = concat!("tex-fmt ", clap::crate_version!()),
)]
#[allow(clippy::missing_docs_in_private_items)]
pub struct OptionArgs {
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Check formatting, do not modify files"
    )]
    pub check: Option<bool>,
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Show diff of changes, do not modify files"
    )]
    pub diff: Option<bool>,
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Print to stdout, do not modify files"
    )]
    pub print: Option<bool>,
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Format files and return non-zero exit code if files are modified"
    )]
    pub fail_on_change: Option<bool>,
    #[arg(
        id = "nowrap",
        short = 'n',
        long = "nowrap",
        num_args = 0,
        default_missing_value = "false",
        help = "Do not wrap long lines"
    )]
    pub wrap: Option<bool>,
    #[arg(
        short = 'l',
        long,
        value_name = "N",
        help = format!("Line length for wrapping [default: {DEFAULT_WRAPLEN}]")
    )]
    pub wraplen: Option<usize>,
    #[arg(skip)]
    pub wrapmin: Option<usize>,
    #[arg(
        short,
        long,
        value_name = "N",
        help = format!(
            "Number of characters to use as tab size [default: {DEFAULT_TABSIZE}]"
        )
    )]
    pub tabsize: Option<u8>,
    #[arg(
        id = "usetabs",
        long = "usetabs",
        num_args = 0,
        default_missing_value = "tab",
        value_enum,
        help = "Use tabs instead of spaces for indentation"
    )]
    pub tabchar: Option<TabChar>,
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Process stdin as a single file, output to stdout"
    )]
    pub stdin: Option<bool>,
    #[serde(skip)]
    #[arg(long, value_name = "PATH", help = "Path to config file")]
    pub config: Option<PathBuf>,
    #[serde(skip)]
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Do not read any config file"
    )]
    pub noconfig: Option<bool>,
    #[serde(default)]
    #[arg(skip)]
    pub lists: Vec<String>,
    #[serde(default)]
    #[arg(skip)]
    pub verbatims: Vec<String>,
    #[serde(default)]
    #[arg(skip)]
    pub no_indent_envs: Vec<String>,
    #[serde(default)]
    #[arg(skip)]
    pub tables: Vec<String>,
    #[serde(default)]
    #[arg(skip)]
    pub math: Vec<String>,
    #[serde(default)]
    #[arg(skip)]
    pub wrap_chars: Vec<char>,
    #[serde(skip)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Show info messages"
    )]
    pub verbose: Option<bool>,
    #[serde(skip)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Hide warning messages"
    )]
    pub quiet: Option<bool>,
    #[serde(skip)]
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Show trace messages"
    )]
    pub trace: Option<bool>,
    #[serde(skip)]
    #[arg(
        long,
        value_name = "SHELL",
        help = "Generate shell completion script"
    )]
    pub completion: Option<Shell>,
    #[serde(skip)]
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Generate man page"
    )]
    pub man: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_verbosity")]
    #[arg(skip)]
    pub verbosity: Option<LevelFilter>,
    #[serde(skip)]
    #[arg(
        id = "args",
        long = "args",
        num_args = 0,
        default_missing_value = "true",
        help = "Print arguments passed to tex-fmt and exit"
    )]
    pub arguments: Option<bool>,
    #[serde(skip)]
    #[arg(value_name = "files", help = "List of files to be formatted")]
    pub files: Vec<PathBuf>,
    #[serde(skip)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Recursively search for files to format"
    )]
    pub recursive: Option<bool>,
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Format tables"
    )]
    pub format_tables: Option<bool>,
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Format mathematics"
    )]
    pub format_math: Option<bool>,
    #[serde(
        alias = "spaces-around-operators",
        alias = "space-infix-operators"
    )]
    #[arg(
        long,
        visible_alias = "spaces-around-operators",
        alias = "space-infix-operators",
        value_enum,
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "cozy",
        value_name = "STYLE",
        help = "Format math operator spacing (bare flag selects cozy)"
    )]
    pub space_operators: Option<OperatorSpacing>,
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Indent the contents of sections"
    )]
    pub indent_sections: Option<bool>,
}

/// Read a verbosity level from a config file, allowing aliases
fn deserialize_verbosity<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<LevelFilter>, D::Error> {
    let level = String::deserialize(deserializer)?;
    match level.as_str() {
        "error" | "quiet" => Ok(Some(LevelFilter::Error)),
        "warn" => Ok(Some(LevelFilter::Warn)),
        "info" | "verbose" => Ok(Some(LevelFilter::Info)),
        "trace" => Ok(Some(LevelFilter::Trace)),
        _ => Err(serde::de::Error::unknown_variant(
            &level,
            &["error", "quiet", "warn", "info", "verbose", "trace"],
        )),
    }
}

/// Source spacing around math operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum OperatorSpacing {
    #[value(name = "false", alias = "off")]
    #[serde(rename = "false")]
    Off,
    Compact,
    #[value(alias = "true")]
    Cozy,
    Roomy,
}

impl<'de> Deserialize<'de> for OperatorSpacing {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Setting {
            Enabled(bool),
            Style(String),
        }
        match Setting::deserialize(d)? {
            Setting::Enabled(true) => Ok(Self::Cozy),
            Setting::Enabled(false) => Ok(Self::Off),
            Setting::Style(name) => {
                Self::from_str(&name, false).map_err(serde::de::Error::custom)
            }
        }
    }
}

/// Character to use for indentation
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum TabChar {
    Tab,
    Space,
}

impl OptionArgs {
    /// Fill in arguments not yet set from `other`, which has lower priority.
    /// Every field must be listed, so that new fields cannot be forgotten.
    pub fn merge(&mut self, other: Self) {
        macro_rules! merge_fields {
            (
                $this:ident, $other:ident,
                fill: [$($fill:ident),* $(,)?],
                append: [$($append:ident),* $(,)?],
                replace_if_empty: [$($replace:ident),* $(,)?],
                skip: [$($skip:ident),* $(,)?] $(,)?
            ) => {
                // A compile error here means a field is missing from the
                // lists in the `merge_fields!` call below.
                let Self {
                    $($fill,)* $($append,)* $($replace,)* $($skip: _,)*
                } = $other;
                $($this.$fill = $this.$fill.take().or($fill);)*
                $($this.$append.extend($append);)*
                $(if $this.$replace.is_empty() {
                    $this.$replace = $replace;
                })*
            };
        }
        merge_fields!(self, other,
            fill: [check, diff, print, fail_on_change, wrap, wraplen, wrapmin,
                   tabsize, tabchar, stdin, config, noconfig, verbosity,
                   arguments, recursive, format_tables, format_math,
                   space_operators, indent_sections],
            append: [lists, verbatims, no_indent_envs, tables, math, files],
            replace_if_empty: [wrap_chars],
            skip: [verbose, quiet, trace, completion, man],
        );
    }

    /// Construct the default arguments, which are used for any argument not
    /// set from the CLI or a config file. Every argument which is unwrapped
    /// in [`Args::from`] must have a default here.
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            check: Some(false),
            diff: Some(false),
            print: Some(false),
            fail_on_change: Some(false),
            wrap: Some(true),
            wraplen: Some(DEFAULT_WRAPLEN),
            tabsize: Some(DEFAULT_TABSIZE),
            tabchar: Some(TabChar::Space),
            stdin: Some(false),
            lists: [
                "itemize",
                "enumerate",
                "description",
                "inlineroman",
                "inventory",
            ]
            .map(String::from)
            .into(),
            verbatims: [
                "verbatim",
                "Verbatim",
                "lstlisting",
                "minted",
                "comment",
                "filecontents",
                "filecontents*",
            ]
            .map(String::from)
            .into(),
            no_indent_envs: vec!["document".to_string()],
            tables: ["tabular", "tabularx", "longtable", "xltabular"]
                .map(String::from)
                .into(),
            math: [
                "align",
                "align*",
                "aligned",
                "alignat",
                "alignat*",
                "alignedat",
                "flalign",
                "flalign*",
                "split",
                "eqnarray",
                "eqnarray*",
                "array",
                "cases",
                "matrix",
                "pmatrix",
                "bmatrix",
                "Bmatrix",
                "vmatrix",
                "Vmatrix",
                "smallmatrix",
            ]
            .map(String::from)
            .into(),
            wrap_chars: vec![' '],
            verbosity: Some(LevelFilter::Warn),
            arguments: Some(false),
            recursive: Some(false),
            format_tables: Some(false),
            format_math: Some(false),
            space_operators: Some(OperatorSpacing::Off),
            indent_sections: Some(false),
            ..Self::default()
        }
    }
}

/// Get all arguments from CLI, config file, and defaults, and merge them
///
/// # Errors
///
/// This function returns an error if the config file cannot be read or
/// parsed.
pub fn get_args() -> Result<Args, ConfigError> {
    // get args from CLI
    let mut args: OptionArgs = get_cli_args(None);

    // merge config_args into args
    if let Some(c) = get_config_args(get_config(&args)?)? {
        args.merge(c);
    }

    // merge default args into args
    args.merge(OptionArgs::defaults());
    Ok(Args::from(args))
}

impl Args {
    /// Construct concrete arguments from optional arguments
    ///
    /// # Panics
    ///
    /// This function panics when called on `OptionArgs` with `None` fields.
    /// However this should never happen as merging in `OptionArgs::defaults()`
    /// should overwrite any `None` fields except for `wrapmin`.
    #[must_use]
    pub fn from(args: OptionArgs) -> Self {
        // Set wrapmin
        let wraplen = args.wraplen.unwrap();
        let wrapmin = if let Some(w) = args.wrapmin {
            w.min(wraplen)
        } else if wraplen >= 50 {
            wraplen - 10
        } else {
            wraplen
        };

        Self {
            check: args.check.unwrap(),
            diff: args.diff.unwrap(),
            print: args.print.unwrap(),
            fail_on_change: args.fail_on_change.unwrap(),
            wrap: args.wrap.unwrap(),
            wraplen,
            wrapmin,
            tabsize: args.tabsize.unwrap(),
            tabchar: args.tabchar.unwrap(),
            stdin: args.stdin.unwrap(),
            config: args.config,
            lists: args.lists,
            verbatims: args.verbatims,
            no_indent_envs: args.no_indent_envs,
            tables: args.tables,
            math: args.math,
            wrap_chars: args.wrap_chars,
            verbosity: args.verbosity.unwrap(),
            arguments: args.arguments.unwrap(),
            files: args.files,
            recursive: args.recursive.unwrap(),
            format_tables: args.format_tables.unwrap(),
            format_math: args.format_math.unwrap(),
            space_operators: args.space_operators.unwrap(),
            indent_sections: args.indent_sections.unwrap(),
        }
    }

    /// Resolve conflicting arguments
    pub fn resolve(&mut self, logs: &mut Vec<Log>) -> u8 {
        let mut exit_code = 0;
        let empty_path = PathBuf::from("");

        // stdin implies print
        self.print |= self.stdin;

        // diff implies check
        self.check |= self.diff;

        // Add .tex to any pathless non-dir file
        for file in &mut self.files {
            if !file.is_dir() && file.extension().is_none() {
                file.set_extension("tex");
            }
        }

        // Recursive file search
        if self.recursive {
            let files_tmp = if self.files.is_empty() {
                vec![PathBuf::from("./")]
            } else {
                self.files.clone()
            };

            for file in &files_tmp {
                if file.is_dir() {
                    find_files(file, &mut self.files);
                }
            }

            self.files.retain(|e| e.is_file());
        }

        // Check if directory is passed without --recursive
        if !self.recursive && self.files.iter().any(|e| e.is_dir()) {
            record_file_log(
                logs,
                Level::Error,
                &empty_path,
                "A directory was passed without --recursive.",
            );
            exit_code = 1;
        }

        // Check files are passed if no --stdin or --recursive
        if !self.stdin && self.files.is_empty() {
            record_file_log(
                logs,
                Level::Error,
                &empty_path,
                "No files specified. Provide filenames, or pass --recursive or --stdin.",
            );
            exit_code = 1;
        }

        // Check no files are passed if --stdin
        if self.stdin && !self.files.is_empty() {
            record_file_log(
                logs,
                Level::Error,
                &empty_path,
                "Do not provide file name(s) when using --stdin.",
            );
            exit_code = 1;
        }

        // Remove duplicate environments and files
        self.lists.dedup();
        self.verbatims.dedup();
        self.no_indent_envs.dedup();
        self.tables.dedup();
        self.math.dedup();
        self.wrap_chars.dedup();
        self.files.dedup();
        exit_code
    }
}

impl Default for Args {
    fn default() -> Self {
        Self::from(OptionArgs::defaults())
    }
}

/// Print a field from `Args`
fn display_arg_line(
    f: &mut fmt::Formatter,
    name: &str,
    value: &str,
) -> fmt::Result {
    let width = DISPLAY_HEADER_WIDTH;
    let name_fmt = format!("{}{}", name.bold(), ":");
    write!(f, "\n  {name_fmt:<width$} {value}")?;
    Ok(())
}

/// Display an argument field which is a list of strings
fn display_args_list(
    v: &[String],
    name: &str,
    f: &mut fmt::Formatter,
) -> fmt::Result {
    if !v.is_empty() {
        display_arg_line(f, name, &v[0])?;
        for x in &v[1..] {
            write!(
                f,
                "\n  {:<width$} {}",
                // Match the padding of the bold names in `display_arg_line`.
                "".bold().to_string(),
                x,
                width = DISPLAY_HEADER_WIDTH
            )?;
        }
    }
    Ok(())
}

/// Text of a value in `--args` output
fn display_value(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

impl fmt::Display for Args {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let toml::Value::Table(table) =
            toml::Value::try_from(self).map_err(|_| fmt::Error)?
        else {
            return Err(fmt::Error);
        };
        write!(f, "{}", "tex-fmt".magenta().bold())?;
        for (name, value) in &table {
            if let toml::Value::Array(values) = value {
                let values: Vec<String> =
                    values.iter().map(display_value).collect();
                display_args_list(&values, name, f)?;
            } else {
                display_arg_line(f, name, &display_value(value))?;
            }
        }
        Ok(())
    }
}
