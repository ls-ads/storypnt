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
//! - `docs/file-format.md` (FILE-007) lists every table a new story file
//!   holds, and each table's columns in the file's order with their types,
//!   so whoever reads a story without storypnt can trust the page.

mod common;
#[path = "common/markdown.rs"]
mod markdown;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::Folder;
use markdown::{anchors, html_tags, is_external, is_table_separator, links_in, prose_blocks, prose_lines, resolve};
use rusqlite::{Connection, OpenFlags};
use storypnt::tools::Story;
use storypnt::{cli, config_cli};

/// The sources that parse the command line, where every flag storypnt
/// takes is spelt out in quotes, or in `config set`'s table without its
/// dashes.
const PARSERS: [&str; 4] = ["src/cli.rs", "src/config_cli.rs", "src/run_cli.rs", "src/tool_cli.rs"];

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A page as written, with line ends as `\n` whatever the checkout made
/// them: a Windows checkout may end lines with `\r\n`.
fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
        .replace("\r\n", "\n")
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
/// name, so that `--budget` is not found in `--budget-tokens`, nor `:draft`
/// in `:drafts`.
fn mentions(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let starts_a_name = word.starts_with(in_a_name);
        !(starts_a_name && before.is_some_and(in_a_name)) && !after.is_some_and(in_a_name)
    })
}

/// The flags named in `text`: words such as `--budget-tokens` and `-o`.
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
/// config set`: its lines that start with `prefix`, up to the first word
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
    assert!(named.contains("--budget-tokens") && named.contains("-f"), "{named:?}");
    for (name, page) in references() {
        let lacking = missing(&named, |flag| mentions(&page, flag));
        assert!(lacking.is_empty(), "{name} does not describe {lacking:?}");
    }
}

#[test]
fn every_flag_the_man_page_and_cli_md_name_is_one_storypnt_takes() {
    let parsers: String = PARSERS.iter().map(|path| read(&repo().join(path))).collect();
    // The tools' commands take their flags from the tools' table.
    let tool_flags: Vec<String> = storypnt::toolbox::manifest()
        .iter()
        .flat_map(|tool| {
            let names = tool["inputSchema"]["properties"]
                .as_object()
                .cloned()
                .unwrap_or_default();
            names
                .keys()
                .map(|name| format!("--{}", name.replace('_', "-")))
                .collect::<Vec<_>>()
        })
        .collect();
    let taken = |flag: &str| {
        tool_flags.iter().any(|known| known == flag)
            || parsers.contains(&format!("\"{flag}\""))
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
    assert!(mentions("a run stops at --budget dollars", "--budget"));
    assert!(!mentions("only --budget-tokens here", "--budget"));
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

// ---- the file format page ----

/// A table's columns, each with its declared type, in order.
type Columns = Vec<(String, String)>;

/// The tables `docs/file-format.md` describes. Each is brought in by a
/// line that starts with its name in backticks and a colon, and its columns
/// follow as rows of the form | `name` | TYPE | what it holds |. Rows whose
/// second cell is not a type in capitals, such as those of the table of
/// values, are not columns.
fn tables_on_the_page(page: &str) -> BTreeMap<String, Columns> {
    let mut tables: BTreeMap<String, Columns> = BTreeMap::new();
    let mut table: Option<String> = None;
    for line in page.lines() {
        if line.starts_with("## ") {
            table = None;
        } else if let Some((name, _)) = line.strip_prefix('`').and_then(|rest| rest.split_once("`: ")) {
            let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            table = plain.then(|| name.to_string());
        } else if let (Some(table), Some(row)) = (&table, line.strip_prefix("| `")) {
            let cells: Vec<&str> = row.split('|').map(str::trim).collect();
            let column = cells[0].strip_suffix('`');
            let kind = cells
                .get(1)
                .filter(|kind| !kind.is_empty() && kind.chars().all(|c| c.is_ascii_uppercase()));
            if let (Some(column), Some(kind)) = (column, kind) {
                let columns = tables.entry(table.clone()).or_default();
                columns.push((column.to_string(), kind.to_string()));
            }
        }
    }
    tables
}

/// Columns as a message lists them: `id TEXT, kind_id TEXT`.
fn listing(columns: &Columns) -> String {
    let each: Vec<String> = columns.iter().map(|(name, kind)| format!("{name} {kind}")).collect();
    each.join(", ")
}

#[test]
fn the_file_format_page_lists_every_table_and_column_of_a_story() {
    let folder = Folder::new();
    let path = folder.file("s.storypnt");
    drop(Story::create(&path).unwrap());
    let file = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let names: Vec<String> = file
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(names.len() >= 19, "a story's tables were not all found: {names:?}");

    let mut on_the_page = tables_on_the_page(&read(&repo().join("docs/file-format.md")));
    let mut problems = Vec::new();
    for name in &names {
        let columns: Columns = file
            .prepare("SELECT name, type FROM pragma_table_info(?1) ORDER BY cid")
            .unwrap()
            .query_map([name], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        match on_the_page.remove(name) {
            None => problems.push(format!("`{name}` is not on the page")),
            Some(listed) if listed != columns => problems.push(format!(
                "`{name}` has {}, and the page lists {}",
                listing(&columns),
                listing(&listed)
            )),
            Some(_) => {}
        }
    }
    for name in on_the_page.keys() {
        problems.push(format!("the page lists `{name}`, which a story does not have"));
    }
    assert!(
        problems.is_empty(),
        "docs/file-format.md must list every table of a story, with its columns in order and their types:\n  {}\n",
        problems.join("\n  ")
    );
}

#[test]
fn the_page_reader_finds_tables_and_passes_over_other_rows() {
    let page = "\
## Values

| `line` | One line of text | Text |

## Tables

`kind`: a kind of thing.

| Column | Type | Meaning |
|---|---|---|
| `id` | TEXT | Its id. |
| `start` | ANY | What a new one starts with. |

`storypnt dump`: not a table.

| `nothing` | TEXT | Belongs to no table. |
";
    let tables = tables_on_the_page(page);
    let kind = vec![
        ("id".to_string(), "TEXT".to_string()),
        ("start".to_string(), "ANY".to_string()),
    ];
    assert_eq!(tables, BTreeMap::from([("kind".to_string(), kind)]));
}

/// What a person meets first is there: the README links the page that
/// shows the program, and links install steps with a section for each platform, the contributing
/// guide, the security policy and the changelog; the security policy says
/// how to report a problem; and the version has the form MAJOR.MINOR.PATCH, perhaps
/// with a pre-release such as `-alpha`, with the
/// changelog keeping to semantic versioning. (ENG-007)
#[test]
fn the_public_basics_are_in_place() {
    let readme = read(&repo().join("README.md"));
    let links: Vec<String> = links_in(&readme).into_iter().map(|link| link.target).collect();
    // The README keeps to the family's short layout; the picture is on
    // the page it links for the whole tour.
    assert!(
        links.iter().any(|link| link == "docs/overview.md"),
        "the README does not link the overview"
    );
    let overview = read(&repo().join("docs/overview.md"));
    let image = links_in(&overview)
        .into_iter()
        .map(|link| link.target)
        .find(|link| link.starts_with("images/") && link.ends_with(".svg"))
        .expect("the overview shows a picture of storypnt");
    assert!(repo().join("docs").join(&image).is_file(), "{image}");
    for page in ["docs/install.md", "CONTRIBUTING.md", "SECURITY.md", "CHANGELOG.md"] {
        assert!(links.iter().any(|link| link == page), "the README does not link {page}");
        assert!(read(&repo().join(page)).len() > 200, "{page} is all but empty");
    }
    let install = read(&repo().join("docs/install.md"));
    for platform in ["## Linux", "## macOS", "## Windows"] {
        assert!(
            install.lines().any(|line| line == platform),
            "install.md has no {platform}"
        );
    }
    let security = read(&repo().join("SECURITY.md"));
    assert!(
        security.contains("## Reporting a vulnerability"),
        "SECURITY.md says not how to report"
    );
    let changelog = read(&repo().join("CHANGELOG.md"));
    assert!(changelog.contains("[Semantic Versioning](https://semver.org/)"));
    // MAJOR.MINOR.PATCH, with a pre-release after a hyphen: 0.1.0-alpha.
    let version = env!("CARGO_PKG_VERSION");
    let (version, pre) = version.split_once('-').unwrap_or((version, ""));
    assert!(pre.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'), "{pre}");
    let parts: Vec<&str> = version.split('.').collect();
    assert_eq!(parts.len(), 3, "{version}");
    assert!(parts.iter().all(|part| part.parse::<u64>().is_ok()), "{version}");
}

/// The page's own SQL, run against a story as another program would run
/// it with any SQLite library: every example runs, and what each gives is
/// what the page says it gives. The ids the page writes are put in place
/// of the story's own. (FILE-007)
#[test]
fn the_format_pages_queries_read_a_story() {
    let page = read(&repo().join("docs/file-format.md"));
    let queries: Vec<String> = page
        .split("```sql\n")
        .skip(1)
        .map(|block| block.split("```").next().unwrap().to_string())
        .collect();
    assert_eq!(
        queries.len(),
        5,
        "the page's examples changed: say here what each gives"
    );

    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let world = story.world().unwrap();
    let character = world.kind_by_key("character").unwrap().id.clone();
    let ada = story.add_object(&character, "Ada Vex").unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story
        .save_prose(&event, "The stair gave way under her.", storypnt::tools::AUTHOR, "")
        .unwrap();
    story.close().unwrap();

    let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let scene: String = db
        .query_row("SELECT scene_id FROM version", [], |row| row.get(0))
        .unwrap();
    let rows = |query: &str| -> Vec<Vec<String>> {
        let query = query
            .replace("d03854cc6ea5c0dd", ada.as_str())
            .replace("7ce603cd31de5076", &scene);
        let mut statement = db.prepare(&query).unwrap_or_else(|error| panic!("{error}:\n{query}"));
        let width = statement.column_count();
        statement
            .query_map([], |row| {
                (0..width)
                    .map(|at| {
                        row.get_ref(at).map(|value| match value {
                            rusqlite::types::ValueRef::Null => String::new(),
                            rusqlite::types::ValueRef::Integer(n) => n.to_string(),
                            rusqlite::types::ValueRef::Real(n) => n.to_string(),
                            rusqlite::types::ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned(),
                            rusqlite::types::ValueRef::Blob(_) => "(blob)".to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };

    // The characters, by name.
    assert_eq!(
        rows(&queries[0]),
        vec![vec![ada.as_str().to_string(), "Ada Vex".to_string()]]
    );
    // One object's values, by field.
    let values = rows(&queries[1]);
    assert!(
        values.iter().any(|row| row[0] == "name" && row[2] == "Ada Vex"),
        "{values:?}"
    );
    // The scenes, with their current versions.
    let scenes = rows(&queries[2]);
    assert_eq!(scenes.len(), 1, "{scenes:?}");
    assert_eq!(scenes[0][0], scene);
    assert_eq!(scenes[0][1], "The stair gives way");
    assert_eq!(scenes[0][2], "1");
    assert_eq!(scenes[0][5], "6");
    // A scene's text.
    assert_eq!(
        rows(&queries[3]),
        vec![vec!["The stair gave way under her.".to_string()]]
    );
    // A scene's versions, with when each was made.
    let versions = rows(&queries[4]);
    assert_eq!(versions.len(), 1, "{versions:?}");
    assert!(versions[0][3].starts_with("20"), "{versions:?}");
}

/// The trust model is published with both its halves: the promises, and
/// the limits, which take in vendors keeping or training on a brief,
/// their rules on content, and whose a model's draft is in law. The
/// README points to it. Each
/// promise and each limit is a paragraph of its own, so an emptied one
/// fails here. (SAFE-010)
#[test]
fn the_trust_model_says_what_is_promised_and_what_cannot_be() {
    let page = read(&repo().join("docs/trust.md"));
    let section = |heading: &str| -> String {
        let start = page
            .find(&format!("\n## {heading}\n"))
            .unwrap_or_else(|| panic!("docs/trust.md has no section \"{heading}\""));
        let rest = &page[start + heading.len() + 5..];
        rest[..rest.find("\n## ").unwrap_or(rest.len())].to_string()
    };
    let promises = section("The promises");
    for promise in [
        "Your work is not lost.",
        "Your words stay yours.",
        "Nothing is sent without your say.",
    ] {
        let at = promises
            .find(promise)
            .unwrap_or_else(|| panic!("no promise \"{promise}\""));
        let paragraph = promises[at..].split("\n\n").next().unwrap();
        assert!(
            paragraph.split_whitespace().count() > 20,
            "\"{promise}\" says almost nothing"
        );
    }
    let cannot = section("What storypnt cannot promise");
    for limit in [
        "What a vendor does with your text.",
        "What a vendor will write.",
        "That a model's draft is original, or yours in law.",
    ] {
        let at = cannot.find(limit).unwrap_or_else(|| panic!("no limit \"{limit}\""));
        let item = cannot[at..].split("\n- ").next().unwrap();
        assert!(item.split_whitespace().count() > 25, "\"{limit}\" says almost nothing");
    }
    assert!(
        cannot.contains("trains on it"),
        "the page no longer says a vendor may train on text"
    );
    assert!(cannot.contains("copyright"), "the page no longer speaks of copyright");
    let readme = read(&repo().join("README.md"));
    assert!(
        readme.contains("](docs/trust.md)"),
        "the README does not point to the trust model"
    );
}
