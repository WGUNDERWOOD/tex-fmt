//! Tests for reading arguments from the CLI and config files.

use crate::args::{Args, OptionArgs, TabChar};
use crate::cli::{get_cli_args, get_cli_command};
use crate::config::get_config_args;
use clap_complete::{generate, Shell};
use clap_mangen::Man;
use log::LevelFilter;
use merge::Merge;
use std::fs;
use std::path::PathBuf;

fn cli(argv: &[&str]) -> OptionArgs {
    let argv = std::iter::once("tex-fmt").chain(argv.iter().copied());
    get_cli_args(Some(get_cli_command().try_get_matches_from(argv).unwrap()))
}

fn config(text: &str) -> OptionArgs {
    let path = PathBuf::from("tex-fmt.toml");
    let config = (path, "tex-fmt.toml".to_string(), text.to_string());
    get_config_args(Some(config)).unwrap()
}

fn merged(argv: &[&str], text: &str) -> Args {
    let mut option_args = cli(argv);
    option_args.merge(config(text));
    option_args.merge(OptionArgs::defaults());
    Args::from(option_args)
}

#[test]
fn absent_flags_do_not_override_config() {
    let args = merged(&[], "check = true\nwrap = false\ntabchar = \"tab\"");
    assert!(args.check);
    assert!(!args.wrap);
    assert_eq!(args.tabchar, TabChar::Tab);
}

#[test]
fn cli_overrides_config() {
    let args = merged(
        &["-l", "100", "-n", "--usetabs"],
        "wraplen = 60\nwrap = true\ntabchar = \"space\"",
    );
    assert_eq!(args.wraplen, 100);
    assert!(!args.wrap);
    assert_eq!(args.tabchar, TabChar::Tab);
}

#[test]
fn defaults() {
    let args = merged(&[], "");
    assert!(args.wrap);
    assert_eq!(args.wraplen, 80);
    assert_eq!(args.wrapmin, 70);
    assert_eq!(args.tabsize, 2);
    assert_eq!(args.tabchar, TabChar::Space);
    assert_eq!(args.verbosity, LevelFilter::Warn);
    assert_eq!(args.wrap_chars, vec![' ']);
}

#[test]
fn verbosity_flags() {
    let verbosity = |argv: &[&str]| cli(argv).verbosity;
    assert_eq!(verbosity(&[]), None);
    assert_eq!(verbosity(&["-q"]), Some(LevelFilter::Error));
    assert_eq!(verbosity(&["-v", "-q"]), Some(LevelFilter::Info));
    assert_eq!(verbosity(&["-v", "--trace"]), Some(LevelFilter::Trace));
    let verbosity = |text: &str| config(text).verbosity;
    assert_eq!(verbosity("verbosity = \"quiet\""), Some(LevelFilter::Error));
    assert_eq!(
        verbosity("verbosity = \"verbose\""),
        Some(LevelFilter::Info)
    );
}

#[test]
fn config_lists_merge_with_defaults() {
    let args = merged(&[], "lists = [\"mylist\"]\nwrap-chars = [\"。\"]");
    assert_eq!(args.lists[0], "mylist");
    assert!(args.lists.contains(&"itemize".to_string()));
    assert_eq!(args.wrap_chars, vec!['。']);
}

#[test]
fn config_only_and_cli_only_keys() {
    let args = config("recursive = true\nfiles = [\"a.tex\"]\nwrapmin = 50");
    assert_eq!(args.recursive, None);
    assert_eq!(args.files, Vec::<PathBuf>::new());
    assert_eq!(args.wrapmin, Some(50));
    assert!(get_cli_command()
        .try_get_matches_from(["tex-fmt", "--wrapmin", "50"])
        .is_err());
}

#[test]
fn config_path_is_recorded() {
    assert_eq!(config("").config, Some(PathBuf::from("tex-fmt.toml")));
}

#[test]
fn malformed_config_values_are_errors() {
    for text in [
        "lists = \"myitemize\"",
        "lists = [1, \"myitemize\"]",
        "verbosity = \"loud\"",
        "tabchar = \"x\"",
        "wrap-chars = [\"ab\"]",
        "wraplen = -1",
        "check = \"yes\"",
        "check = ",
    ] {
        let result = std::panic::catch_unwind(|| config(text));
        assert!(result.is_err(), "{text} should be an error");
    }
}

#[test]
fn args_output_lists_options() {
    colored::control::set_override(false);
    let output = merged(&["-p", "a.tex"], "").to_string();
    assert!(output.contains("print:                   true"));
    assert!(output.contains("fail-on-change:          false"));
    assert!(output.contains("config:                  tex-fmt.toml"));
    assert!(output.contains("verbosity:               warn"));
    assert!(output.contains("recursive:               false"));
    assert!(output.contains("files:                   a.tex"));
    assert!(!output.contains("arguments"));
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
        assert!(
            actual == expected,
            "{path} is out of date; run just generate"
        );
    }
    let mut actual = Vec::new();
    Man::new(get_cli_command()).render(&mut actual).unwrap();
    let expected = fs::read("man/tex-fmt.1").unwrap();
    assert!(
        actual == expected,
        "man/tex-fmt.1 is out of date; run just generate"
    );
}
