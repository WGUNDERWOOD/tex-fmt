//! Tests, grouped by the behavior they cover.
//!
//! Each directory in `tests/` is a fixture, listed in one of the groups below.

mod args;
mod fixtures;

/// Define a test for each named fixture directory in `tests/`.
macro_rules! fixtures {
    ($($name:ident),* $(,)?) => {
        pub(super) const FIXTURES: &[&str] = &[$(stringify!($name)),*];

        $(
            #[test]
            fn $name() {
                crate::tests::fixtures::run_fixture(stringify!($name));
            }
        )*
    };
}

/// Complete documents.
mod documents {
    fixtures![
        cv,
        higher_categories_thesis,
        linear_map_chinese,
        masters_dissertation,
        phd_dissertation,
        readme,
        short_document,
    ];
}

/// Indentation and line breaks around environments, brackets and commands.
mod structure {
    fixtures![
        brackets,
        custom_math,
        custom_tables,
        deep_indent,
        environments,
        line_break_commands,
        lists,
        math,
        no_indent_envs,
        sections,
        space_operators,
        space_operators_compact,
        space_operators_cozy,
        space_operators_custom,
        space_operators_roomy,
        table_comments,
        tables,
        tabsize,
    ];
}

/// Line wrapping and handling of characters and line endings.
mod text {
    fixtures![empty, line_endings, unicode, wrap, wrap_chars];
}

/// Comments, and text which should not be formatted.
mod literals {
    use crate::args::{Args, OptionArgs};
    use crate::format::{Pattern, State};
    use crate::subs::{needs_split, split_line};
    use std::path::Path;

    fixtures![
        bib_percent,
        comments,
        ignore,
        inline_literals,
        mintinline_percent,
        url_percent,
        verb,
        verbatim,
    ];

    #[test]
    fn split_line_ignores_literals() {
        let line = r"\verb|fake \section{Inside}| \section{Outside}";
        assert!(needs_split(line, &Pattern::new(line)));
        assert_eq!(
            split_line(
                line,
                &State::new(),
                Path::new("inline.tex"),
                &Args::from(OptionArgs::defaults()),
                &mut Vec::new(),
            ),
            (r"\verb|fake \section{Inside}| ", r"\section{Outside}")
        );
    }
}

/// Every fixture directory should be listed in exactly one group.
#[test]
fn all_fixtures_listed() {
    let mut listed = [
        documents::FIXTURES,
        structure::FIXTURES,
        text::FIXTURES,
        literals::FIXTURES,
    ]
    .concat();
    listed.sort_unstable();
    let mut dirs: Vec<String> = std::fs::read_dir("tests")
        .unwrap()
        .map(|dir| dir.unwrap().file_name().into_string().unwrap())
        .collect();
    dirs.sort();
    assert_eq!(listed, dirs, "List each fixture once in src/tests.rs");
}
