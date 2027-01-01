//! Matching configured environments against begin and end commands.

use crate::comments::is_escaped;
use crate::regexes::{ENV_BEGIN, ENV_END};

pub(crate) struct EnvironmentMatcher<T> {
    begin: T,
    end: T,
}

impl EnvironmentMatcher<Vec<String>> {
    pub(crate) fn new(names: &[String]) -> Self {
        let markers = |command| {
            names
                .iter()
                .map(|name| format!("{command}{name}}}"))
                .collect()
        };
        Self {
            begin: markers(ENV_BEGIN),
            end: markers(ENV_END),
        }
    }
}

impl<T: AsRef<[String]>> EnvironmentMatcher<T> {
    pub(crate) fn from_markers(begin: T, end: T) -> Self {
        Self { begin, end }
    }

    pub(crate) fn begins_on(&self, line: &str) -> bool {
        contains_any(line, self.begin.as_ref())
    }

    /// Check if the text starts with a begin marker.
    pub(crate) fn begins_at(&self, text: &str) -> bool {
        self.begin
            .as_ref()
            .iter()
            .any(|marker| text.starts_with(marker.as_str()))
    }

    /// Check if the text starts with an end marker.
    pub(crate) fn ends_at(&self, text: &str) -> bool {
        self.end
            .as_ref()
            .iter()
            .any(|marker| text.starts_with(marker.as_str()))
    }

    pub(crate) fn ends_on(&self, line: &str) -> bool {
        contains_any(line, self.end.as_ref())
    }
}

/// Count uses of a command, excluding text after a line break like `\\item`.
pub(crate) fn count_commands(line: &str, command: &str) -> usize {
    line.match_indices(command)
        .filter(|(index, _)| !is_escaped(line.as_bytes(), *index))
        .count()
}

/// Check if the line contains any of the markers.
///
/// Markers normally start with a backslash, so rather than searching the
/// line for each marker, compare the markers at each backslash.
fn contains_any(line: &str, markers: &[String]) -> bool {
    let unusual = markers.iter().any(|marker| {
        !marker.starts_with('\\') && line.contains(marker.as_str())
    });
    unusual
        || memchr::memchr_iter(b'\\', line.as_bytes()).any(|index| {
            markers
                .iter()
                .any(|marker| line[index..].starts_with(marker.as_str()))
        })
}
