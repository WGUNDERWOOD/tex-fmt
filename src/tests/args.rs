//! Tests for reading arguments from the CLI and config files.

use crate::args::{Args, OperatorSpacing, OptionArgs, TabChar};
use crate::cli::{get_cli_args, get_cli_command};
use crate::config::get_config_args;
use clap_complete::{generate, Shell};
use clap_mangen::Man;
use log::LevelFilter;
use std::fs;
use std::path::PathBuf;

fn cli(argv: &[&str]) -> OptionArgs {
    let argv = std::iter::once("tex-fmt").chain(argv.iter().copied());
    get_cli_args(Some(get_cli_command().try_get_matches_from(argv).unwrap()))
}

fn config(text: &str) -> OptionArgs {
    let path = PathBuf::from("tex-fmt.toml");
    get_config_args(Some((path, text.to_string())))
        .unwrap()
        .unwrap()
}

fn merged(argv: &[&str], text: &str) -> Args {
    let mut option_args = cli(argv);
    option_args.merge(config(text));
    option_args.merge(OptionArgs::defaults());
    Args::from(option_args)
}

#[test]
fn merging() {
    // Absent flags do not override the config file
    let args = merged(&[], "check = true\nwrap = false\ntabchar = \"tab\"");
    assert!(args.check);
    assert!(!args.wrap);
    assert_eq!(args.tabchar, TabChar::Tab);

    // The CLI overrides the config file
    let args = merged(
        &["-l", "100", "-n", "--usetabs"],
        "wraplen = 60\nwrap = true\ntabchar = \"space\"",
    );
    assert_eq!(args.wraplen, 100);
    assert!(!args.wrap);
    assert_eq!(args.tabchar, TabChar::Tab);

    // Defaults fill anything not set
    let args = merged(&[], "");
    assert!(args.wrap);
    assert_eq!(args.wraplen, 80);
    assert_eq!(args.wrapmin, 70);
    assert_eq!(args.tabsize, 2);
    assert_eq!(args.tabchar, TabChar::Space);
    assert_eq!(args.verbosity, LevelFilter::Warn);
    assert_eq!(args.wrap_chars, vec![' ']);
    assert_eq!(args.space_operators, OperatorSpacing::Off);

    for args in [
        merged(&["--space-operators", "file.tex"], ""),
        merged(&["--spaces-around-operators"], ""),
        merged(&["--space-operators=true"], ""),
        merged(&[], "space-operators = true"),
        merged(&[], "spaces-around-operators = true"),
    ] {
        assert_eq!(args.space_operators, OperatorSpacing::Cozy);
    }
    for args in [
        merged(&[], "space-operators = false"),
        merged(&["--space-operators=false"], "space-operators = true"),
        merged(&["--space-operators=off"], "space-operators = true"),
    ] {
        assert_eq!(args.space_operators, OperatorSpacing::Off);
    }
    assert_eq!(
        merged(&["--space-operators=compact"], "space-operators = true")
            .space_operators,
        OperatorSpacing::Compact
    );

    // Config lists add to the defaults, except wrap-chars which replaces them
    let args = merged(&[], "lists = [\"mylist\"]\nwrap-chars = [\"。\"]");
    assert_eq!(args.lists[0], "mylist");
    assert!(args.lists.contains(&"itemize".to_string()));
    assert_eq!(args.wrap_chars, vec!['。']);

    // Diff implies check, from the CLI or a config file
    for mut args in [merged(&["--diff"], ""), merged(&[], "diff = true")] {
        args.resolve(&mut Vec::new());
        assert!(args.diff && args.check);
    }
}

#[test]
fn parsing() {
    // Verbosity flags and config aliases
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

    // Config-only and CLI-only keys, and the config path
    let args = config("recursive = true\nfiles = [\"a.tex\"]\nwrapmin = 50");
    assert_eq!(args.recursive, None);
    assert_eq!(args.files, Vec::<PathBuf>::new());
    assert_eq!(args.wrapmin, Some(50));
    assert_eq!(args.config, Some(PathBuf::from("tex-fmt.toml")));
    assert!(get_cli_command()
        .try_get_matches_from(["tex-fmt", "--wrapmin", "50"])
        .is_err());

    // Malformed config values are errors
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
fn display() {
    // The --args output lists options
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
fn completions_up_to_date() {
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
}

#[test]
fn man_page_up_to_date() {
    let mut actual = Vec::new();
    Man::new(get_cli_command()).render(&mut actual).unwrap();
    let expected = fs::read("man/tex-fmt.1").unwrap();
    assert!(
        actual == expected,
        "man/tex-fmt.1 is out of date; run just generate"
    );
}
