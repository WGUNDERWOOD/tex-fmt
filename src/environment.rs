//! Matching configured environments against begin and end commands.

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
        self.begin
            .as_ref()
            .iter()
            .any(|marker| line.contains(marker))
    }

    /// Check if the text starts with a begin marker.
    pub(crate) fn begins_at(&self, text: &str) -> bool {
        self.begin
            .as_ref()
            .iter()
            .any(|marker| text.starts_with(marker.as_str()))
    }

    pub(crate) fn ends_on(&self, line: &str) -> bool {
        self.end.as_ref().iter().any(|marker| line.contains(marker))
    }
}
