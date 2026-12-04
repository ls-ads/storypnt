//! The command line: what the arguments ask for.
//!
//! The arguments are read by hand, with no argument-parsing crate. The
//! commands are few, and a plain `match` is easy to read and to test.

/// Printed by `--help`, and as the error for arguments storypnt cannot read.
pub const USAGE: &str = "\
storypnt — a story-writing harness for the terminal

Usage:
  storypnt --help         show this help
  storypnt --version      show the version

storypnt is at the start of its build: there is no story to open yet.";

/// What one run of storypnt was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// `--help` or `-h`: print the usage and succeed.
    Help,
    /// `--version` or `-V`: print the name and the version.
    Version,
    /// Anything else, or nothing at all: print the usage as an error.
    Usage,
}

/// Read the arguments that follow the program's name.
pub fn parse(args: &[String]) -> Command {
    match args {
        [flag] if flag == "--help" || flag == "-h" => Command::Help,
        [flag] if flag == "--version" || flag == "-V" => Command::Version,
        _ => Command::Usage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Command {
        let owned: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        parse(&owned)
    }

    #[test]
    fn help_has_a_long_and_a_short_flag() {
        assert_eq!(parsed(&["--help"]), Command::Help);
        assert_eq!(parsed(&["-h"]), Command::Help);
    }

    #[test]
    fn version_has_a_long_and_a_short_flag() {
        assert_eq!(parsed(&["--version"]), Command::Version);
        assert_eq!(parsed(&["-V"]), Command::Version);
    }

    #[test]
    fn nothing_and_anything_else_ask_for_the_usage() {
        assert_eq!(parsed(&[]), Command::Usage);
        assert_eq!(parsed(&["--nope"]), Command::Usage);
        // A lower-case `-v` is not the version: only `-V` is, as in cargo and rustc.
        assert_eq!(parsed(&["-v"]), Command::Usage);
        assert_eq!(parsed(&["--help", "extra"]), Command::Usage);
    }
}
