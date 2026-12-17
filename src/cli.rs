//! Functionality to parse CLI arguments

use crate::args::OptionArgs;
use clap::{ArgMatches, Command, CommandFactory, FromArgMatches};
use clap_complete::generate;
use clap_mangen::Man;
use log::LevelFilter;
use std::io;

/// Construct the CLI command
#[must_use]
pub fn get_cli_command() -> Command {
    OptionArgs::command()
}

/// Parse CLI arguments into `OptionArgs` struct
///
/// # Panics
///
/// This function panics if the man page cannot be written.
#[must_use]
pub fn get_cli_args(matches: Option<ArgMatches>) -> OptionArgs {
    let mut command = get_cli_command();
    let arg_matches = match matches {
        Some(m) => m,
        None => command.clone().get_matches(),
    };
    let mut args =
        OptionArgs::from_arg_matches(&arg_matches).unwrap_or_else(|e| e.exit());

    // Generate completions and exit
    if let Some(shell) = args.completion {
        generate(shell, &mut command, "tex-fmt", &mut io::stdout());
        std::process::exit(0);
    }

    // Generate man page and exit
    if args.man == Some(true) {
        let man = Man::new(command);
        man.render(&mut io::stdout()).unwrap();
        std::process::exit(0);
    }

    // Combine the verbosity flags
    let (trace, verbose, quiet) =
        (args.trace.take(), args.verbose.take(), args.quiet.take());
    args.verbosity = if trace == Some(true) {
        Some(LevelFilter::Trace)
    } else if verbose == Some(true) {
        Some(LevelFilter::Info)
    } else if quiet == Some(true) {
        Some(LevelFilter::Error)
    } else {
        None
    };
    args
}
