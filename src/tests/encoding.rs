//! Tests for files which are not valid UTF-8.

use crate::args::{Args, OptionArgs};
use crate::encoding::{decode, display, encode, Encoding};
use crate::format::run;
use std::fs;
use unicode_width::UnicodeWidthChar;

#[test]
fn bytes_round_trip() {
    let bytes: Vec<u8> = (1..=255).collect();
    let (text, encoding) = decode(bytes.clone()).unwrap();
    assert_eq!(encoding, Encoding::Bytes);
    assert_eq!(text.chars().count(), bytes.len());
    assert_eq!(*encode(&text, encoding), bytes);
    for c in text.chars().filter(|c| !c.is_ascii()) {
        assert!(!c.is_whitespace());
        assert_eq!(c.width(), Some(1));
    }
}

#[test]
fn utf8_is_unchanged() {
    // Includes a character which is also used as a placeholder
    let source = "caf\u{e9} \u{f7e9}";
    let (text, encoding) = decode(source.into()).unwrap();
    assert_eq!((text.as_str(), encoding), (source, Encoding::Utf8));
    assert_eq!(*encode(&text, encoding), *source.as_bytes());

    // The same text in a file which is not valid UTF-8
    let bytes = [source.as_bytes(), b"\xe9"].concat();
    let (text, encoding) = decode(bytes.clone()).unwrap();
    assert_eq!(encoding, Encoding::Bytes);
    assert_eq!(*encode(&text, encoding), bytes);
}

#[test]
fn null_bytes_are_rejected() {
    assert!(decode(b"\xff\xfea\0".to_vec()).is_none());
}

#[test]
fn placeholders_are_not_displayed() {
    let (text, _) = decode(b"caf\xe9".to_vec()).unwrap();
    assert_eq!(display(&text), "caf\u{fffd}");
}

#[test]
fn file_keeps_its_bytes() {
    let name = format!("tex-fmt-encoding-{}.tex", std::process::id());
    let file = std::env::temp_dir().join(name);
    fs::write(&file, b"\\begin{a}\ncaf\xe9\xa0\n\\end{a}\n").unwrap();
    let mut args = Args::from(OptionArgs::defaults());
    args.files = vec![file.clone()];
    let exit_code = run(&args, &mut Vec::new());
    let output = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    assert_eq!(exit_code, 0);
    assert_eq!(output, b"\\begin{a}\n  caf\xe9\xa0\n\\end{a}\n");
}
