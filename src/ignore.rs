//! Utilities for ignoring/skipping source lines

use crate::format::State;
use crate::logging::Log;
use log::Level::Warn;
use std::path::Path;

/// Information on the ignored state of a line
#[derive(Clone, Debug)]
pub struct Ignore {
    /// Whether the line is in an ignore block
    pub actual: bool,
    /// Whether the line should be ignored/skipped
    pub visual: bool,
}

impl Ignore {
    /// Construct a new ignore state
    #[must_use]
    pub const fn new() -> Self {
        Self {
            actual: false,
            visual: false,
        }
    }
}

impl Default for Ignore {
    fn default() -> Self {
        Self::new()
    }
}

/// Prefix shared by the markers which begin and end an ignore block
pub(crate) const IGNORE_MARKER: &str = "% tex-fmt: o";

/// Check if a line begins or ends an ignore block, returning the new state
pub(crate) fn ignore_marker(line: &str) -> Option<bool> {
    let line = line.trim_end();
    if line.ends_with("% tex-fmt: off") {
        Some(true)
    } else if line.ends_with("% tex-fmt: on") {
        Some(false)
    } else {
        None
    }
}

/// Determine whether a line should be ignored
pub fn get_ignore(
    line: &str,
    state: &State,
    logs: &mut Vec<Log>,
    file: &Path,
    warn: bool,
) -> Ignore {
    let ignored = state.ignore.actual;
    let (actual, warning) = if line.ends_with("% tex-fmt: skip") {
        (ignored, None)
    } else if line.ends_with("% tex-fmt: off") {
        (true, ignored.then_some("Cannot begin ignore block:"))
    } else if line.ends_with("% tex-fmt: on") {
        (false, (!ignored).then_some("No ignore block to end."))
    } else {
        return Ignore {
            actual: ignored,
            visual: ignored,
        };
    };

    if let Some(message) = warning.filter(|_| warn) {
        state.log_line(logs, Warn, file, line, message);
    }
    Ignore {
        actual,
        visual: true,
    }
}
