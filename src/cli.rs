//! The command line: what the arguments ask for.
//!
//! The arguments are read by hand, with no argument-parsing crate. The
//! commands are few, and a plain `match` is easy to read and to test.

use std::path::PathBuf;

/// Printed by `--help`, and as the error for arguments storypnt cannot read.
pub const USAGE: &str = "\
storypnt — a story-writing harness for the terminal

Usage:
  storypnt STORY          open a story
  storypnt new STORY      make a new, empty story file
  storypnt --help         show this help
  storypnt --version      show the version

A story is one file, by custom ending in .storypnt. storypnt writes each
change to it at once, so there is nothing to save and nothing to lose by
quitting. Inside, press ? for the keys.

A story file whose name is a command word or starts with a dash is opened
with its folder in front: storypnt ./new";

/// The ending a story file gets when `new` is given a name without one.
pub const EXTENSION: &str = "storypnt";

/// What one run of storypnt was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `--help` or `-h`: print the usage and succeed.
    Help,
    /// `--version` or `-V`: print the name and the version.
    Version,
    /// `new STORY`: start an empty story at this path.
    New(PathBuf),
    /// `STORY`: open the story file at this path.
    Open(PathBuf),
    /// Anything else, or nothing at all: print the usage as an error.
    Usage,
}

/// Read the arguments that follow the program's name.
pub fn parse(args: &[String]) -> Command {
    match args {
        [flag] if flag == "--help" || flag == "-h" => Command::Help,
        [flag] if flag == "--version" || flag == "-V" => Command::Version,
        [word, target] if word == "new" && !target.starts_with('-') => Command::New(new_story_path(target)),
        [target] if target != "new" && !target.starts_with('-') => Command::Open(PathBuf::from(target)),
        _ => Command::Usage,
    }
}

/// The path `new` makes: the name as given, with `.storypnt` added when it
/// has no ending of its own, so `storypnt new mybook` makes `mybook.storypnt`.
fn new_story_path(target: &str) -> PathBuf {
    let path = PathBuf::from(target);
    if path.extension().is_none() {
        path.with_extension(EXTENSION)
    } else {
        path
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
    fn a_bare_name_opens_that_story() {
        assert_eq!(
            parsed(&["mybook.storypnt"]),
            Command::Open(PathBuf::from("mybook.storypnt"))
        );
        // Opening never guesses an ending: the path is used exactly as given.
        assert_eq!(parsed(&["mybook"]), Command::Open(PathBuf::from("mybook")));
        assert_eq!(parsed(&["./new"]), Command::Open(PathBuf::from("./new")));
    }

    #[test]
    fn new_makes_a_story_and_adds_the_ending_when_there_is_none() {
        assert_eq!(
            parsed(&["new", "mybook"]),
            Command::New(PathBuf::from("mybook.storypnt"))
        );
        assert_eq!(
            parsed(&["new", "mybook.storypnt"]),
            Command::New(PathBuf::from("mybook.storypnt"))
        );
        assert_eq!(
            parsed(&["new", "drafts/mybook.db"]),
            Command::New(PathBuf::from("drafts/mybook.db"))
        );
    }

    #[test]
    fn nothing_and_anything_else_ask_for_the_usage() {
        assert_eq!(parsed(&[]), Command::Usage);
        assert_eq!(parsed(&["--nope"]), Command::Usage);
        // A lower-case `-v` is not the version: only `-V` is, as in cargo and rustc.
        assert_eq!(parsed(&["-v"]), Command::Usage);
        assert_eq!(parsed(&["--help", "extra"]), Command::Usage);
        assert_eq!(parsed(&["new"]), Command::Usage);
        assert_eq!(parsed(&["new", "--force"]), Command::Usage);
        assert_eq!(parsed(&["new", "one", "two"]), Command::Usage);
        assert_eq!(parsed(&["one", "two"]), Command::Usage);
    }
}
