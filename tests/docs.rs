//! Keeps the documentation in step with the program.
//!
//! - The man page (CLI-004) and `docs/cli.md`, its twin in Markdown, name
//!   every command and flag that `storypnt --help` and `storypnt config
//!   --help` list, and every command of the terminal view's `:` line; and
//!   every flag either names is one the parser takes. A command or a flag
//!   added without a word in both fails here.
//! - Every relative link and heading anchor in `README.md` and `docs/`
//!   resolves.
//! - Pages in `docs/` keep to what the website's build accepts (ENG-010):
//!   tables without alignment markers, no HTML, and images only from
//!   inside `docs/`.

#[path = "common/markdown.rs"]
mod markdown;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use markdown::{anchors, html_tags, is_external, is_table_separator, links_in, prose_blocks, prose_lines, resolve};
use storypnt::{cli, config_cli};

/// The sources that parse the command line, where every flag storypnt
/// takes is spelt out in quotes, or in `config add`'s table without its
/// dashes.
const PARSERS: [&str; 3] = ["src/cli.rs", "src/config_cli.rs", "src/write_cli.rs"];

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// A path as the messages show it: from the repository, with `/`.
fn shown(path: &Path) -> String {
    let path = path.strip_prefix(repo()).unwrap_or(path);
    path.to_string_lossy().replace('\\', "/")
}

/// The man page as a reader sees its words: troff's escaped hyphens made
/// plain and its changes of font taken out.
fn man_page() -> String {
    let page = read(&repo().join("man/storypnt.1"));
    ["\\fB", "\\fI", "\\fR", "\\fP"]
        .iter()
        .fold(page.replace("\\-", "-"), |page, font| page.replace(font, ""))
}

/// The two pages that must name every command and flag, by name and text.
fn references() -> [(&'static str, String); 2] {
    [
        ("man/storypnt.1", man_page()),
        ("docs/cli.md", read(&repo().join("docs/cli.md"))),
    ]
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
    let source = read(&repo().join("src/tui/app/command.rs"));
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
fn every_command_in_the_help_is_in_the_man_page_and_cli_md() {
    let mut listed = commands(cli::USAGE, "storypnt ");
    listed.extend(commands(config_cli::USAGE, "storypnt config "));
    assert!(listed.len() >= 18, "the help's commands were not all found: {listed:?}");
    for (name, page) in references() {
        let lacking = missing(&listed, |command| mentions(&page, command));
        assert!(lacking.is_empty(), "{name} does not describe {lacking:?}");
    }
}

#[test]
fn every_flag_in_the_help_is_in_the_man_page_and_cli_md() {
    let mut named = flags(cli::USAGE);
    named.extend(flags(config_cli::USAGE));
    assert!(named.contains("--limit-tokens") && named.contains("-f"), "{named:?}");
    for (name, page) in references() {
        let lacking = missing(&named, |flag| mentions(&page, flag));
        assert!(lacking.is_empty(), "{name} does not describe {lacking:?}");
    }
}

#[test]
fn every_flag_the_man_page_and_cli_md_name_is_one_storypnt_takes() {
    let parsers: String = PARSERS.iter().map(|path| read(&repo().join(path))).collect();
    let taken = |flag: &str| {
        parsers.contains(&format!("\"{flag}\""))
            || flag
                .strip_prefix("--")
                .is_some_and(|bare| parsers.contains(&format!("(\"{bare}\", ")))
    };
    for (name, page) in references() {
        let named = flags(&page);
        assert!(
            named.contains("--key-command") && named.contains("-V"),
            "{name}: {named:?}"
        );
        let unknown = missing(&named, taken);
        assert!(
            unknown.is_empty(),
            "{name} names flags storypnt does not take: {unknown:?}"
        );
    }
}

#[test]
fn every_command_of_the_colon_line_is_in_the_man_page_and_cli_md() {
    let listed = colon_commands();
    assert!(
        listed.len() >= 20,
        "the : line's commands were not all found: {listed:?}"
    );
    for (name, page) in references() {
        let lacking = missing(&listed, |command| mentions(&page, command));
        assert!(lacking.is_empty(), "{name} does not describe {lacking:?}");
    }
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

// ---- links, and the website's rules ----

/// `README.md` and every page in `docs/`.
fn markdown_files() -> Vec<PathBuf> {
    let mut files = vec![repo().join("README.md")];
    files.extend(docs_pages());
    files
}

/// Every Markdown page in `docs/`, in a stable order.
fn docs_pages() -> Vec<PathBuf> {
    let mut pages: Vec<PathBuf> = fs::read_dir(repo().join("docs"))
        .expect("docs/ is readable")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "md"))
        .collect();
    pages.sort();
    pages
}

#[test]
fn relative_links_and_anchors_resolve() {
    let mut problems = Vec::new();
    for file in markdown_files() {
        for link in links_in(&read(&file)) {
            if is_external(&link.target) {
                continue;
            }
            let at = format!("{}:{}", shown(&file), link.line);
            let (path, anchor) = match resolve(&repo(), &file, &link.target) {
                Ok(resolved) => resolved,
                Err(problem) => {
                    problems.push(format!("{at}: {problem}"));
                    continue;
                }
            };
            if !path.exists() {
                problems.push(format!("{at}: `{}` does not exist", link.target));
                continue;
            }
            let Some(anchor) = anchor else { continue };
            let is_page = path.extension().is_some_and(|ending| ending == "md");
            if !(is_page && anchors(&read(&path)).contains(&anchor)) {
                problems.push(format!("{at}: `{}` has no heading `#{anchor}`", shown(&path)));
            }
        }
    }
    assert!(problems.is_empty(), "broken links:\n  {}\n", problems.join("\n  "));
}

#[test]
fn the_docs_are_the_pages_the_index_lists() {
    let index = read(&repo().join("docs/index.md"));
    let listed: BTreeSet<String> = links_in(&index)
        .into_iter()
        .filter(|link| !is_external(&link.target))
        .map(|link| link.target)
        .collect();
    let lacking: Vec<String> = docs_pages()
        .iter()
        .map(|page| page.file_name().unwrap().to_string_lossy().into_owned())
        .filter(|page| page != "index.md" && !listed.contains(page))
        .collect();
    assert!(lacking.is_empty(), "docs/index.md does not link to {lacking:?}");
}

#[test]
fn docs_tables_have_no_alignment_markers() {
    let mut problems = Vec::new();
    for page in docs_pages() {
        for (number, line) in prose_lines(&read(&page)) {
            if is_table_separator(line) && line.contains(':') {
                problems.push(format!("{}:{number}: `{}`", shown(&page), line.trim()));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "the website rejects table alignment markers; use plain `|---|` separators:\n  {}\n",
        problems.join("\n  ")
    );
}

#[test]
fn docs_images_come_from_inside_docs() {
    let docs = repo().join("docs");
    let mut problems = Vec::new();
    for page in docs_pages() {
        for image in links_in(&read(&page)).into_iter().filter(|link| link.image) {
            let inside = !is_external(&image.target)
                && resolve(&repo(), &page, &image.target).is_ok_and(|(path, _)| path.starts_with(&docs));
            if !inside {
                let at = format!("{}:{}", shown(&page), image.line);
                problems.push(format!("{at}: `{}` is not a file inside docs/", image.target));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "images on docs pages must come from inside docs/:\n  {}\n",
        problems.join("\n  ")
    );
}

#[test]
fn docs_pages_have_no_html() {
    let mut problems = Vec::new();
    for page in docs_pages() {
        for (first_line, block) in prose_blocks(&read(&page)) {
            for (offset, tag) in html_tags(&block) {
                problems.push(format!("{}:{}: {tag}", shown(&page), first_line + offset));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "docs pages may not hold HTML (a placeholder such as <name> belongs in `code`):\n  {}\n",
        problems.join("\n  ")
    );
}
