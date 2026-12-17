//! Snapshot tests for reading arguments from the CLI and config files.
//!
//! Regenerate the snapshot with `UPDATE_SNAPSHOTS=1 cargo test args`.
//!
//! TODO: The snapshot is temporary, to check the argument refactor preserves
//! behaviour. Replace it with targeted assertions once the refactor is done.

use crate::args::{Args, OptionArgs};
use crate::cli::{get_cli_args, get_cli_command};
use crate::config::get_config_args;
use clap_complete::{generate, Shell};
use clap_mangen::Man;
use merge::Merge;
use std::fmt::Write;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

const SNAPSHOT: &str = "extra/args.snap";

const CLI_CASES: &[&[&str]] = &[
    &[],
    &["-c"],
    &["--check"],
    &["-p"],
    &["--print"],
    &["-f"],
    &["--fail-on-change"],
    &["-n"],
    &["--nowrap"],
    &["-l", "100"],
    &["--wraplen", "100"],
    &["-t", "4"],
    &["--tabsize", "4"],
    &["--usetabs"],
    &["-s"],
    &["--stdin"],
    &["--config", "path/to/config.toml"],
    &["--noconfig"],
    &["-v"],
    &["-q"],
    &["--trace"],
    &["-v", "-q"],
    &["-q", "--trace"],
    &["-v", "--trace"],
    &["--args"],
    &["-r"],
    &["--recursive"],
    &["--format-tables"],
    &["a.tex", "b.tex"],
    &["-c", "-n", "--usetabs", "-l", "60", "-t", "8", "file.tex"],
    &["-l", "-5"],
    &["-t", "300"],
    &["--bogus"],
];

const CONFIG_CASES: &[&str] = &[
    "",
    "check = true",
    "check = false",
    "print = true",
    "fail-on-change = true",
    "wrap = false",
    "wraplen = 100",
    "wrapmin = 90",
    "tabsize = 4",
    "tabchar = \"tab\"",
    "tabchar = \"space\"",
    "stdin = true",
    "lists = [\"myitemize\", \"mylist\"]",
    "verbatims = [\"myverbatim\"]",
    "no-indent-envs = [\"mydocument\"]",
    "wrap-chars = [\",\", \"。\"]",
    "verbosity = \"error\"",
    "verbosity = \"quiet\"",
    "verbosity = \"warn\"",
    "verbosity = \"info\"",
    "verbosity = \"verbose\"",
    "verbosity = \"trace\"",
    "format-tables = true",
    // Keys which cannot be set from a config file
    "recursive = true",
    "noconfig = true",
    "files = [\"a.tex\"]",
    "arguments = true",
    "config = \"other.toml\"",
    "unknown-key = 1",
    // Malformed values
    "lists = \"myitemize\"",
    "lists = [1, \"myitemize\"]",
    "verbosity = \"loud\"",
    "tabchar = \"x\"",
    "wrap-chars = [\"ab\"]",
    "wrap-chars = [\"\"]",
    "wraplen = -1",
    "tabsize = 300",
    "check = \"yes\"",
    "check = ",
];

const MERGE_CASES: &[(&[&str], &str)] = &[
    (&[], ""),
    (&["-p"], ""),
    (&["-l", "100"], "wraplen = 60"),
    (&[], "wraplen = 60"),
    (&["-l", "40"], ""),
    (&["-l", "100"], "wrapmin = 200"),
    (&[], "check = true"),
    (&["-n"], "wrap = true"),
    (&[], "wrap = false"),
    (&["--usetabs"], "tabchar = \"space\""),
    (&["-q"], "verbosity = \"trace\""),
    (&[], "lists = [\"mylist\"]\nverbatims = [\"myverb\"]"),
    (&[], "no-indent-envs = [\"mydocument\"]"),
    (&[], "wrap-chars = [\"x\"]"),
    (&["--format-tables"], "format-tables = false"),
];

fn cli(argv: &[&str]) -> Result<OptionArgs, String> {
    let argv = std::iter::once("tex-fmt").chain(argv.iter().copied());
    get_cli_command()
        .try_get_matches_from(argv)
        .map(|matches| get_cli_args(Some(matches)))
        .map_err(|e| format!("clap error: {:?}", e.kind()))
}

fn config(text: &str) -> Result<Option<OptionArgs>, String> {
    let path = PathBuf::from("tex-fmt.toml");
    let input = Some((path, "tex-fmt.toml".to_string(), text.to_string()));
    catch_unwind(AssertUnwindSafe(|| get_config_args(input))).map_err(|e| {
        let message = e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_string()))
            .unwrap_or_default();
        format!("panic: {message}")
    })
}

fn merged(argv: &[&str], text: &str) -> Result<Args, String> {
    let mut args = cli(argv)?;
    if let Some(config_args) = config(text)? {
        args.merge(config_args);
    }
    args.merge(OptionArgs::defaults());
    Ok(Args::from(args))
}

fn snapshot() -> String {
    colored::control::set_override(false);
    let mut out = String::new();
    for argv in CLI_CASES {
        writeln!(out, "=== cli {argv:?}\n{:#?}\n", cli(argv)).unwrap();
    }
    for text in CONFIG_CASES {
        writeln!(out, "=== config {text:?}\n{:#?}\n", config(text)).unwrap();
    }
    for (argv, text) in MERGE_CASES {
        let args = merged(argv, text);
        writeln!(out, "=== merge {argv:?} {text:?}\n{args:#?}\n").unwrap();
        if let Ok(args) = args {
            writeln!(out, "--- display\n{args}\n").unwrap();
        }
    }
    let help = get_cli_command().render_help().to_string();
    writeln!(out, "=== help\n{help}").unwrap();
    out
}

#[test]
fn args_snapshot() {
    let actual = snapshot();
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        fs::write(SNAPSHOT, &actual).unwrap();
        return;
    }
    let expected = fs::read_to_string(SNAPSHOT).unwrap();
    if actual != expected {
        let diff = similar::TextDiff::from_lines(&expected, &actual);
        panic!("{SNAPSHOT} is out of date:\n{}", diff.unified_diff());
    }
}

#[test]
fn generated_files_are_up_to_date() {
    let shells = [
        (Shell::Bash, "completion/tex-fmt.bash"),
        (Shell::Zsh, "completion/_tex-fmt"),
        (Shell::Fish, "completion/tex-fmt.fish"),
        (Shell::Elvish, "completion/tex-fmt.elv"),
        (Shell::PowerShell, "completion/_tex-fmt.ps1"),
    ];
    for (shell, path) in shells {
        let mut actual = Vec::new();
        generate(shell, &mut get_cli_command(), "tex-fmt", &mut actual);
        let expected = fs::read(path).unwrap();
        assert!(actual == expected, "{path} is out of date");
    }
    let mut actual = Vec::new();
    Man::new(get_cli_command()).render(&mut actual).unwrap();
    let expected = fs::read("man/tex-fmt.1").unwrap();
    assert!(actual == expected, "man/tex-fmt.1 is out of date");
}
