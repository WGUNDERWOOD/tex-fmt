//! Main library

#![doc(
    html_logo_url = "https://raw.githubusercontent.com/WGUNDERWOOD/tex-fmt/main/extra/logo.svg"
)]
#![warn(clippy::pedantic)]

pub mod args;
pub mod cli;
pub mod comments;
pub mod config;
mod environment;
pub mod format;
pub mod ignore;
pub mod indent;
pub mod logging;
pub mod operators;
pub mod read;
pub mod regexes;
pub mod search;
pub mod subs;
pub mod table;
pub mod verbatim;
pub mod wrap;
pub mod write;

#[cfg(feature = "wasm")]
pub mod wasm;

#[cfg(test)]
pub mod tests;
#[cfg(test)]
mod tests_args;

/// Line ending used internally during formatting.
///
/// Input with CRLF line endings is converted to LF before formatting and
/// converted back afterwards, see [`format::format_file`].
const LINE_END: &str = "\n";
