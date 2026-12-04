//! Runs the built program, so the checks cover what a person would type.

use std::process::{Command, Output};

fn storypnt(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .args(args)
        .output()
        .expect("storypnt should start")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

#[test]
fn version_prints_the_name_and_the_version() {
    for flag in ["--version", "-V"] {
        let output = storypnt(&[flag]);
        assert!(output.status.success(), "{flag} should succeed");
        assert_eq!(
            text(&output.stdout),
            format!("storypnt {}\n", env!("CARGO_PKG_VERSION"))
        );
        assert!(output.stderr.is_empty(), "{flag} should print no error");
    }
}

#[test]
fn help_prints_the_usage_and_succeeds() {
    for flag in ["--help", "-h"] {
        let output = storypnt(&[flag]);
        assert!(output.status.success(), "{flag} should succeed");
        let usage = text(&output.stdout);
        assert!(usage.starts_with("storypnt — "), "unexpected usage: {usage}");
        assert!(usage.contains("storypnt --version"));
        assert!(output.stderr.is_empty(), "{flag} should print no error");
    }
}

#[test]
fn no_arguments_prints_the_usage_as_an_error() {
    let output = storypnt(&[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "the usage belongs on standard error");
    assert!(text(&output.stderr).contains("Usage:"));
}

#[test]
fn arguments_it_cannot_read_are_an_error() {
    let output = storypnt(&["--nope"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("Usage:"));
}
