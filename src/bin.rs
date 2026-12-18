//! tex-fmt
//! An extremely fast LaTeX formatter written in Rust

#![warn(missing_docs)]
#![warn(clippy::nursery)]
#![warn(clippy::cargo)]
#![warn(clippy::missing_docs_in_private_items)]
#![warn(clippy::pedantic)]
#![allow(clippy::multiple_crate_versions)]

use std::process::ExitCode;
use tex_fmt::args::get_args;
use tex_fmt::format::run;
use tex_fmt::logging::{init_logger, print_logs, record_file_log, Log};

fn main() -> ExitCode {
    let mut logs = Vec::<Log>::new();
    let mut args = match get_args() {
        Ok(args) => args,
        Err((path, message)) => {
            init_logger(log::LevelFilter::Error);
            record_file_log(&mut logs, log::Level::Error, &path, &message);
            print_logs(&mut logs);
            return ExitCode::FAILURE;
        }
    };
    init_logger(args.verbosity);

    let mut exit_code = args.resolve(&mut logs);

    // Print arguments and exit
    if args.arguments {
        println!("{args}");
        return ExitCode::SUCCESS;
    }

    if exit_code == 0 {
        exit_code = run(&args, &mut logs);
    }

    print_logs(&mut logs);
    ExitCode::from(exit_code)
}
