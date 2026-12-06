//! Utilities for ignoring verbatim environments

use crate::environment::EnvironmentMatcher;
use crate::format::{Pattern, State};
use crate::logging::{record_line_log, Log};
use log::Level::Warn;
use std::path::Path;

/// Information on the verbatim state of a line
#[derive(Clone, Debug)]
pub struct Verbatim {
    /// The verbatim depth of a line
    pub actual: i8,
    /// Whether the line is in a verbatim environment
    pub visual: bool,
}

impl Verbatim {
    /// Construct a new verbatim state
    #[must_use]
    pub const fn new() -> Self {
        Self {
            actual: 0,
            visual: false,
        }
    }
}

impl Default for Verbatim {
    fn default() -> Self {
        Self::new()
    }
}

/// Determine whether a line is in a verbatim environment
#[allow(clippy::too_many_arguments)]
pub fn get_verbatim(
    line: &str,
    state: &State,
    logs: &mut Vec<Log>,
    file: &Path,
    warn: bool,
    pattern: &Pattern,
    verbatims_begin: &[String],
    verbatims_end: &[String],
) -> Verbatim {
    get_line_verbatim(
        line,
        state,
        logs,
        file,
        warn,
        pattern,
        &EnvironmentMatcher::from_markers(verbatims_begin, verbatims_end),
    )
}

pub(crate) fn get_line_verbatim(
    line: &str,
    state: &State,
    logs: &mut Vec<Log>,
    file: &Path,
    warn: bool,
    pattern: &Pattern,
    environments: &EnvironmentMatcher<impl AsRef<[String]>>,
) -> Verbatim {
    let diff = if pattern.contains_env_begin && environments.begins_on(line) {
        1
    } else if pattern.contains_env_end && environments.ends_on(line) {
        -1
    } else {
        0
    };
    let actual = state.verbatim.actual + diff;
    let visual = actual > 0 || state.verbatim.actual > 0;

    if warn && (actual < 0) {
        record_line_log(
            logs,
            Warn,
            file,
            state.linum_new,
            state.linum_old,
            line,
            "Verbatim count is negative.",
        );
    }

    Verbatim { actual, visual }
}
