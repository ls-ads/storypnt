//! The man page against the program (CLI-004). Every command and flag
//! that `storypnt --help` and `storypnt config --help` name must be in
//! the page, every flag the page names must be one the parser takes, and
//! every command of the terminal view's `:` line must be described. A
//! command or a flag added without a word in the page fails here.

use std::collections::BTreeSet;
use std::fs;

use storypnt::{cli, config_cli};

/// The sources that parse the command line, where every flag storypnt
/// takes is spelt out in quotes, or in `config add`'s table without its
/// dashes.
const PARSERS: [&str; 3] = ["src/cli.rs", "src/config_cli.rs", "src/write_cli.rs"];

/// The man page as a reader sees its words: troff's escaped hyphens made
/// plain and its changes of font taken out.
fn man_page() -> String {
    let page = fs::read_to_string("man/storypnt.1").expect("man/storypnt.1 is readable");
    ["\\fB", "\\fI", "\\fR", "\\fP"]
        .iter()
        .fold(page.replace("\\-", "-"), |page, font| page.replace(font, ""))
}

/// A character that can be part of a name, a flag or a command.
fn in_a_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// Whether `text` names `word` on its own and not as part of a longer
/// name, so that `--limit` is not found in `--limit-tokens`, nor `:draft`
/// in `:drafts`.
fn mentions(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let starts_a_name = word.starts_with(in_a_name);
        !(starts_a_name && before.is_some_and(in_a_name)) && !after.is_some_and(in_a_name)
    })
}

/// The flags named in `text`: words such as `--limit-tokens` and `-o`.
fn flags(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !in_a_name(c))
        .filter(|word| {
            let long = word
                .strip_prefix("--")
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()));
            let short = word.len() == 2
                && word
                    .strip_prefix('-')
                    .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic()));
            long || short
        })
        .map(str::to_string)
        .collect()
}

/// The commands a usage text lists, as `storypnt new` or `storypnt
/// config add`: its lines that start with `prefix`, up to the first word
/// that is not a command (a name in capitals, or an argument).
fn commands(usage: &str, prefix: &str) -> Vec<String> {
    usage
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix(prefix))
        .filter(|rest| !rest.starts_with(char::is_whitespace))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|word| word.starts_with("--") || word.chars().all(|c| c.is_ascii_lowercase()))
        .map(|word| format!("{prefix}{word}"))
        .collect()
}

/// The commands the `:` line takes, as the terminal view lists them when
/// one is not known. The list is private to the view, so it is read from
/// its source.
fn colon_commands() -> Vec<String> {
    let source = fs::read_to_string("src/tui/app/command.rs").expect("the : line's source is readable");
    let start = source
        .find("const COMMANDS: &str = \"")
        .expect("COMMANDS is in the : line's source");
    let list = &source[start..];
    let list = &list[list.find('"').unwrap() + 1..];
    let list = &list[..list.find('"').unwrap()];
    list.split_whitespace()
        .filter(|word| word.starts_with(':'))
        .map(str::to_string)
        .collect()
}

/// What `want` lacks of `names`, for a message that lists them all.
fn missing<'a>(names: impl IntoIterator<Item = &'a String>, want: impl Fn(&str) -> bool) -> Vec<&'a String> {
    names.into_iter().filter(|name| !want(name)).collect()
}

#[test]
fn every_command_in_the_help_is_in_the_man_page() {
    let page = man_page();
    let mut listed = commands(cli::USAGE, "storypnt ");
    listed.extend(commands(config_cli::USAGE, "storypnt config "));
    assert!(listed.len() >= 18, "the help's commands were not all found: {listed:?}");
    let lacking = missing(&listed, |command| mentions(&page, command));
    assert!(lacking.is_empty(), "the man page does not describe {lacking:?}");
}

#[test]
fn every_flag_in_the_help_is_in_the_man_page() {
    let page = man_page();
    let mut named = flags(cli::USAGE);
    named.extend(flags(config_cli::USAGE));
    assert!(named.contains("--limit-tokens") && named.contains("-f"), "{named:?}");
    let lacking = missing(&named, |flag| mentions(&page, flag));
    assert!(lacking.is_empty(), "the man page does not describe {lacking:?}");
}

#[test]
fn every_flag_in_the_man_page_is_one_storypnt_takes() {
    let parsers: String = PARSERS
        .iter()
        .map(|path| fs::read_to_string(path).expect("the parser's source is readable"))
        .collect();
    let named = flags(&man_page());
    assert!(named.contains("--key-command") && named.contains("-V"), "{named:?}");
    let taken = |flag: &str| {
        parsers.contains(&format!("\"{flag}\""))
            || flag
                .strip_prefix("--")
                .is_some_and(|bare| parsers.contains(&format!("(\"{bare}\", ")))
    };
    let unknown = missing(&named, taken);
    assert!(
        unknown.is_empty(),
        "the man page names flags storypnt does not take: {unknown:?}"
    );
}

#[test]
fn every_command_of_the_colon_line_is_in_the_man_page() {
    let page = man_page();
    let listed = colon_commands();
    assert!(
        listed.len() >= 20,
        "the : line's commands were not all found: {listed:?}"
    );
    let lacking = missing(&listed, |command| mentions(&page, command));
    assert!(lacking.is_empty(), "the man page does not describe {lacking:?}");
}

#[test]
fn a_name_is_found_alone_and_not_inside_a_longer_one() {
    assert!(mentions("a run stops at --limit dollars", "--limit"));
    assert!(!mentions("only --limit-tokens here", "--limit"));
    assert!(!mentions("see :drafts", ":draft"));
    assert!(mentions(".B :draft\n", ":draft"));
    assert_eq!(
        flags("use -f, --format=epub or --out place; not Ctrl-c, -wal or ---"),
        ["--format", "--out", "-f"].map(str::to_string).into()
    );
}
