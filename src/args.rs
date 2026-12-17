//! Main arguments

use crate::cli::get_cli_args;
use crate::config::{get_config, get_config_args};
use crate::logging::{record_file_log, Log};
use crate::search::find_files;
use clap::{Parser, ValueEnum};
use clap_complete::Shell;
use colored::Colorize;
use log::Level;
use log::LevelFilter;
use merge::Merge;
use serde::{Deserialize, Deserializer};
use std::fmt;
use std::path::PathBuf;

const DISPLAY_HEADER_WIDTH: usize = 24;

/// Arguments passed to tex-fmt
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)]
pub struct Args {
    /// Check formatting, do not modify files
    pub check: bool,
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
    pub config: Option<PathBuf>,
    /// Extra list environments
    pub lists: Vec<String>,
    /// Extra verbatim environments
    pub verbatims: Vec<String>,
    /// Environments which are not indented
    pub no_indent_envs: Vec<String>,
    /// Characters after which lines can be wrapped
    pub wrap_chars: Vec<char>,
    /// Verbosity level for log messages
    pub verbosity: LevelFilter,
    /// Print arguments and exit
    pub arguments: bool,
    /// List of files to be formatted
    pub files: Vec<PathBuf>,
    /// Recursive search for files
    pub recursive: bool,
    /// Enable table formatting
    pub format_tables: bool,
    /// Indent the contents of sectioning commands
    pub indent_sections: bool,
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
#[derive(Clone, Debug, Merge, Deserialize, Parser)]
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
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Check formatting, do not modify files"
    )]
    pub check: Option<bool>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Print to stdout, do not modify files"
    )]
    pub print: Option<bool>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Format files and return non-zero exit code if files are modified"
    )]
    pub fail_on_change: Option<bool>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        id = "nowrap",
        short = 'n',
        long = "nowrap",
        num_args = 0,
        default_missing_value = "false",
        help = "Do not wrap long lines"
    )]
    pub wrap: Option<bool>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        short = 'l',
        long,
        value_name = "N",
        help = "Line length for wrapping [default: 80]"
    )]
    pub wraplen: Option<usize>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(skip)]
    pub wrapmin: Option<usize>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        short,
        long,
        value_name = "N",
        help = "Number of characters to use as tab size [default: 2]"
    )]
    pub tabsize: Option<u8>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        id = "usetabs",
        long = "usetabs",
        num_args = 0,
        default_missing_value = "tab",
        value_enum,
        help = "Use tabs instead of spaces for indentation"
    )]
    pub tabchar: Option<TabChar>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Process stdin as a single file, output to stdout"
    )]
    pub stdin: Option<bool>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[serde(skip)]
    #[arg(long, value_name = "PATH", help = "Path to config file")]
    pub config: Option<PathBuf>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[serde(skip)]
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Do not read any config file"
    )]
    pub noconfig: Option<bool>,
    #[merge(strategy = merge::vec::append)]
    #[serde(default)]
    #[arg(skip)]
    pub lists: Vec<String>,
    #[merge(strategy = merge::vec::append)]
    #[serde(default)]
    #[arg(skip)]
    pub verbatims: Vec<String>,
    #[merge(strategy = merge::vec::append)]
    #[serde(default)]
    #[arg(skip)]
    pub no_indent_envs: Vec<String>,
    #[merge(strategy = merge_wrap_chars)]
    #[serde(default)]
    #[arg(skip)]
    pub wrap_chars: Vec<char>,
    #[merge(skip)]
    #[serde(skip)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Show info messages"
    )]
    pub verbose: Option<bool>,
    #[merge(skip)]
    #[serde(skip)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Hide warning messages"
    )]
    pub quiet: Option<bool>,
    #[merge(skip)]
    #[serde(skip)]
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Show trace messages"
    )]
    pub trace: Option<bool>,
    #[merge(skip)]
    #[serde(skip)]
    #[arg(
        long,
        value_name = "SHELL",
        help = "Generate shell completion script"
    )]
    pub completion: Option<Shell>,
    #[merge(skip)]
    #[serde(skip)]
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Generate man page"
    )]
    pub man: Option<bool>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[serde(default, deserialize_with = "deserialize_verbosity")]
    #[arg(skip)]
    pub verbosity: Option<LevelFilter>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[serde(skip)]
    #[arg(
        id = "args",
        long = "args",
        num_args = 0,
        default_missing_value = "true",
        help = "Print arguments passed to tex-fmt and exit"
    )]
    pub arguments: Option<bool>,
    #[merge(strategy = merge::vec::append)]
    #[serde(skip)]
    #[arg(value_name = "files", help = "List of files to be formatted")]
    pub files: Vec<PathBuf>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[serde(skip)]
    #[arg(
        short,
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Recursively search for files to format"
    )]
    pub recursive: Option<bool>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Format tables"
    )]
    pub format_tables: Option<bool>,
    #[merge(strategy = merge::option::overwrite_none)]
    #[arg(
        long,
        num_args = 0,
        default_missing_value = "true",
        help = "Indent the contents of sections"
    )]
    pub indent_sections: Option<bool>,
}

fn merge_wrap_chars(left: &mut Vec<char>, right: Vec<char>) {
    if !left.is_empty() {
        return;
    }
    *left = right;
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

/// Character to use for indentation
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum TabChar {
    Tab,
    Space,
}

impl fmt::Display for TabChar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Tab => write!(f, "tab"),
            Self::Space => write!(f, "space"),
        }
    }
}

impl Default for OptionArgs {
    fn default() -> Self {
        let lists = vec![
            "itemize",
            "enumerate",
            "description",
            "inlineroman",
            "inventory",
        ]
        .into_iter()
        .map(std::borrow::ToOwned::to_owned)
        .collect();
        let verbatims =
            vec!["verbatim", "Verbatim", "lstlisting", "minted", "comment"]
                .into_iter()
                .map(std::borrow::ToOwned::to_owned)
                .collect();
        let no_indent_envs = vec!["document"]
            .into_iter()
            .map(std::borrow::ToOwned::to_owned)
            .collect();
        let wrap_chars = vec![' '];
        Self {
            check: Some(false),
            print: Some(false),
            fail_on_change: Some(false),
            wrap: Some(true),
            wraplen: Some(80),
            wrapmin: None,
            tabsize: Some(2),
            tabchar: Some(TabChar::Space),
            stdin: Some(false),
            config: None,
            noconfig: Some(false),
            lists,
            verbatims,
            no_indent_envs,
            wrap_chars,
            verbose: None,
            quiet: None,
            trace: None,
            completion: None,
            man: None,
            verbosity: Some(LevelFilter::Warn),
            arguments: Some(false),
            files: vec![],
            recursive: Some(false),
            format_tables: Some(false),
            indent_sections: Some(false),
        }
    }
}

impl OptionArgs {
    #[must_use]
    pub fn new() -> Self {
        Self {
            check: None,
            print: None,
            fail_on_change: None,
            wrap: None,
            wraplen: None,
            wrapmin: None,
            tabsize: None,
            tabchar: None,
            stdin: None,
            config: None,
            noconfig: None,
            lists: vec![],
            verbatims: vec![],
            no_indent_envs: vec![],
            wrap_chars: vec![],
            verbose: None,
            quiet: None,
            trace: None,
            completion: None,
            man: None,
            verbosity: None,
            arguments: None,
            files: vec![],
            recursive: None,
            format_tables: None,
            indent_sections: None,
        }
    }
}

/// Get all arguments from CLI, config file, and defaults, and merge them
#[must_use]
pub fn get_args() -> Args {
    // get args from CLI
    let mut args: OptionArgs = get_cli_args(None);

    let config = get_config(&args);
    let config_args: Option<OptionArgs> = get_config_args(config);

    // merge config_args into args
    if let Some(c) = config_args {
        args.merge(c);
    }

    // merge default args into args
    args.merge(OptionArgs::default());
    Args::from(args)
}

impl Args {
    /// Construct concrete arguments from optional arguments
    ///
    /// # Panics
    ///
    /// This function panics when called on `OptionArgs` with `None` fields.
    /// However this should never happen as merging in `OptionArgs::default()`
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
            print: args.print.unwrap(),
            fail_on_change: args.fail_on_change.unwrap(),
            wrap: args.wrap.unwrap(),
            wraplen: args.wraplen.unwrap(),
            wrapmin,
            tabsize: args.tabsize.unwrap(),
            tabchar: args.tabchar.unwrap(),
            stdin: args.stdin.unwrap(),
            config: args.config,
            lists: args.lists,
            verbatims: args.verbatims,
            no_indent_envs: args.no_indent_envs,
            wrap_chars: args.wrap_chars,
            verbosity: args.verbosity.unwrap(),
            arguments: args.arguments.unwrap(),
            files: args.files,
            recursive: args.recursive.unwrap(),
            format_tables: args.format_tables.unwrap(),
            indent_sections: args.indent_sections.unwrap(),
        }
    }

    /// Resolve conflicting arguments
    pub fn resolve(&mut self, logs: &mut Vec<Log>) -> u8 {
        let mut exit_code = 0;
        let empty_path = PathBuf::from("");

        // stdin implies print
        self.print |= self.stdin;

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
        self.wrap_chars.dedup();
        self.files.dedup();

        // Print arguments and exit
        if self.arguments {
            println!("{self}");
            std::process::exit(0);
        }
        exit_code
    }
}

impl Default for Args {
    fn default() -> Self {
        Self::from(OptionArgs::default())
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
                "".bold().to_string(),
                x,
                width = DISPLAY_HEADER_WIDTH
            )?;
        }
    }
    Ok(())
}

impl fmt::Display for Args {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let wrap_chars: Vec<String> = self
            .wrap_chars
            .iter()
            .map(std::string::ToString::to_string)
            .collect();
        write!(f, "{}", "tex-fmt".magenta().bold())?;
        display_arg_line(f, "check", &self.check.to_string())?;
        display_arg_line(f, "print", &self.print.to_string())?;
        display_arg_line(f, "fail-on-change", &self.print.to_string())?;
        display_arg_line(f, "wrap", &self.wrap.to_string())?;
        display_arg_line(f, "wraplen", &self.wraplen.to_string())?;
        display_arg_line(f, "wrapmin", &self.wrapmin.to_string())?;
        display_arg_line(f, "tabsize", &self.tabsize.to_string())?;
        display_arg_line(f, "tabchar", &self.tabchar.to_string())?;
        display_arg_line(f, "stdin", &self.stdin.to_string())?;
        match &self.config {
            None => display_arg_line(f, "config", "None")?,
            Some(c) => display_arg_line(f, "config", &c.display().to_string())?,
        }
        display_arg_line(
            f,
            "verbosity",
            &self.verbosity.to_string().to_lowercase(),
        )?;
        display_args_list(&self.lists, "lists", f)?;
        display_args_list(&self.verbatims, "verbatims", f)?;
        display_args_list(&self.no_indent_envs, "no-indent-envs", f)?;
        display_args_list(&wrap_chars, "wrap-chars", f)?;
        display_arg_line(f, "format-tables", &self.format_tables.to_string())?;
        display_arg_line(
            f,
            "indent-sections",
            &self.indent_sections.to_string(),
        )?;
        display_args_list(
            &self
                .files
                .clone()
                .into_iter()
                .map(|e| e.into_os_string().into_string().unwrap())
                .collect::<Vec<String>>(),
            "files",
            f,
        )?;

        // Do not print `arguments` or `noconfig` fields
        Ok(())
    }
}
