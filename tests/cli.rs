//! Runs the built program, so the checks cover what a person would type.

mod common;

use std::path::Path;
use std::process::Output;

use common::Folder;

fn storypnt(args: &[&str]) -> Output {
    common::storypnt().args(args).output().expect("storypnt should start")
}

/// Run storypnt from inside `folder`, as someone working there would.
fn storypnt_in(folder: &Path, args: &[&str]) -> Output {
    common::storypnt()
        .current_dir(folder)
        .args(args)
        .output()
        .expect("storypnt should start")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// A failure prints a single line to standard error, led by the program's
/// name; standard output stays empty and the exit status is 1. (CLI-001)
fn assert_one_line_error(output: &Output, expected: &str) {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "an error belongs on standard error");
    let error = text(&output.stderr);
    assert!(error.starts_with("storypnt: "), "unexpected error: {error}");
    assert_eq!(error.trim_end().lines().count(), 1, "more than one line: {error}");
    assert!(error.contains(expected), "expected {expected:?} in: {error}");
}

#[test]
fn version_prints_the_name_and_the_version() {
    for flag in ["--version", "-V"] {
        let output = storypnt(&[flag]);
        assert!(output.status.success(), "{flag} should succeed");
        assert_eq!(text(&output.stdout), format!("storypnt {}\n", storypnt::version()));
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
        for line in [
            "storypnt STORY",
            "storypnt new STORY",
            "storypnt dump STORY",
            "storypnt load TEXT",
            "storypnt --help",
            "storypnt --version",
        ] {
            assert!(usage.contains(line), "the usage does not show {line}");
        }
        assert!(output.stderr.is_empty(), "{flag} should print no error");
    }
}

#[test]
fn no_arguments_prints_the_usage_as_an_error() {
    let output = storypnt(&[]);
    // A usage error has its own code, apart from a failure. (CLI-007)
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "the usage belongs on standard error");
    assert!(text(&output.stderr).contains("Usage:"));
}

#[test]
fn arguments_it_cannot_read_are_an_error() {
    for args in [&["--nope"][..], &["new"], &["new", "--force"], &["one", "two"]] {
        let output = storypnt(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(text(&output.stderr).contains("Usage:"), "{args:?}");
    }
}

/// Every command answers --help or -h, wherever it stands, with its own
/// part of the usage on standard output, and succeeds. (CLI-007)
#[test]
fn every_command_has_its_own_help() {
    for command in [
        "new",
        "check",
        "authorship",
        "export",
        "dump",
        "load",
        "run",
        "plan",
        "mcp",
    ] {
        for args in [vec![command, "--help"], vec![command, "tides", "-h"]] {
            let output = storypnt(&args);
            assert_eq!(output.status.code(), Some(0), "{args:?}");
            let help = text(&output.stdout);
            assert!(help.contains(&format!("storypnt {command}")), "{args:?}: {help}");
            assert!(output.stderr.is_empty(), "{args:?}");
        }
    }
    let export = text(&storypnt(&["export", "-h"]).stdout);
    assert!(
        export.contains("-f|--format") && export.contains("--chapter"),
        "{export}"
    );
    assert!(!export.contains("storypnt run"), "{export}");
}

#[test]
fn new_makes_one_file_and_says_how_to_open_it() {
    let folder = Folder::new();
    let output = storypnt_in(folder.path(), &["new", "mybook"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "made mybook.storypnt\nopen it with: storypnt mybook.storypnt\n"
    );
    assert!(output.stderr.is_empty());
    assert_eq!(folder.names(), ["mybook.storypnt"]);
}

#[test]
fn new_will_not_replace_a_file() {
    let folder = Folder::new();
    assert!(storypnt_in(folder.path(), &["new", "mybook.storypnt"]).status.success());
    let before = std::fs::read(folder.file("mybook.storypnt")).unwrap();

    let again = storypnt_in(folder.path(), &["new", "mybook.storypnt"]);
    assert_one_line_error(&again, "already exists");
    assert_eq!(std::fs::read(folder.file("mybook.storypnt")).unwrap(), before);
}

#[test]
fn new_in_a_folder_that_is_not_there_fails_and_leaves_nothing() {
    let folder = Folder::new();
    let output = storypnt_in(folder.path(), &["new", "nowhere/mybook"]);
    assert_one_line_error(&output, "cannot create");
    assert!(folder.names().is_empty());
}

#[test]
fn new_quotes_a_name_with_a_space_when_saying_how_to_open_it() {
    let folder = Folder::new();
    let output = storypnt_in(folder.path(), &["new", "my book"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let quoted = if cfg!(windows) {
        "\"my book.storypnt\""
    } else {
        "'my book.storypnt'"
    };
    assert_eq!(
        text(&output.stdout),
        format!("made my book.storypnt\nopen it with: storypnt {quoted}\n")
    );
}

#[test]
fn opening_what_is_not_there_is_a_one_line_error() {
    let folder = Folder::new();
    let output = storypnt_in(folder.path(), &["mybook.storypnt"]);
    assert_one_line_error(
        &output,
        "there is no story at mybook.storypnt (make one with: storypnt new mybook.storypnt)",
    );
    // Being asked for a story that is not there must not make one.
    assert!(folder.names().is_empty());
}

/// A name that is not valid Unicode, as Linux allows.
#[cfg(unix)]
fn not_unicode() -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    std::ffi::OsString::from_vec(b"caf\xe9.storypnt".to_vec())
}

/// A name that is not valid Unicode, as Windows allows: half of a pair.
#[cfg(windows)]
fn not_unicode() -> std::ffi::OsString {
    use std::os::windows::ffi::OsStringExt;
    let mut name: Vec<u16> = "caf".encode_utf16().collect();
    name.push(0xD800);
    name.extend(".storypnt".encode_utf16());
    std::ffi::OsString::from_wide(&name)
}

#[test]
fn a_name_that_is_not_unicode_gets_an_answer_not_a_crash() {
    let folder = Folder::new();
    let output = common::storypnt()
        .current_dir(folder.path())
        .arg(not_unicode())
        .output()
        .expect("storypnt should start");
    // Some file systems refuse such a name outright; either way the answer
    // is one line, never a panic.
    assert_one_line_error(&output, "caf");
}

#[test]
fn opening_what_is_not_a_story_is_a_one_line_error() {
    let folder = Folder::new();
    std::fs::write(folder.file("notes.txt"), "Chapter one. It was raining.").unwrap();
    let output = storypnt_in(folder.path(), &["notes.txt"]);
    assert_one_line_error(&output, "notes.txt is not a storypnt story");
    assert_eq!(folder.names(), ["notes.txt"]);
}

#[test]
fn a_story_opens_only_on_a_terminal_and_nothing_is_left_beside_it() {
    // A test has no terminal to give, so this is the furthest the program
    // itself can be run here: the story is found and read, then storypnt
    // declines to draw. `tests/app.rs` covers what happens on a screen.
    let folder = Folder::new();
    assert!(storypnt_in(folder.path(), &["new", "mybook"]).status.success());
    let output = storypnt_in(folder.path(), &["mybook.storypnt"]);
    assert_one_line_error(&output, "needs a terminal");
    assert_eq!(folder.names(), ["mybook.storypnt"]);
}

/// `storypnt mcp` speaks JSON on standard output and nothing else, answers
/// each line, and ends when its input does. (AGENT-001)
#[test]
fn mcp_answers_on_standard_output_until_its_input_ends() {
    use std::io::Write;
    use std::process::Stdio;

    let folder = Folder::new();
    let story = folder.file("tides.storypnt");
    assert!(storypnt(&["new", story.to_str().unwrap()]).status.success());

    let mut child = common::storypnt()
        .args(["mcp", story.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("storypnt should start");
    let requests = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"test"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"outline","arguments":{}}}"#,
        "\n",
    );
    child.stdin.take().unwrap().write_all(requests.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let replies = text(&output.stdout);
    let lines: Vec<&str> = replies.lines().collect();
    assert_eq!(lines.len(), 2, "{replies}");
    let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(first["id"], 1);
    assert_eq!(first["result"]["serverInfo"]["name"], "storypnt");
    // Started with no powers, the agent is given counts and no text.
    let second: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
    let answer: serde_json::Value =
        serde_json::from_str(second["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        (answer["chapters"].clone(), answer["scenes"].clone()),
        (0.into(), 0.into()),
        "{answer}"
    );
    assert!(answer.get("text").is_none(), "{answer}");
    assert_eq!(folder.names(), ["tides.storypnt"], "nothing is left beside the story");
}

/// A story in an older format, as storypnt 7 made it.
fn format_7_story(folder: &Folder) -> std::path::PathBuf {
    let story = folder.file("old.storypnt");
    assert!(storypnt(&["new", story.to_str().unwrap()]).status.success());
    let conn = rusqlite::Connection::open(&story).unwrap();
    conn.execute_batch("ALTER TABLE run_step DROP COLUMN batch; PRAGMA user_version = 7;")
        .unwrap();
    conn.close().unwrap();
    story
}

/// `storypnt mcp` changes nothing of the person's: a story in an older
/// format is served as it is, every tool saying what the person runs, and
/// `storypnt upgrade` is that command. (Convention A17, FILE-003)
#[test]
fn mcp_upgrades_no_story_and_names_the_command_that_does() {
    use std::io::Write;
    use std::process::Stdio;

    let folder = Folder::new();
    let story = format_7_story(&folder);
    let before = std::fs::read(&story).unwrap();
    let own = folder.file("own");
    // A power the author has not allowed is refused even before the story
    // is upgraded, and the file is not touched. (AGENT-017)
    let unallowed = common::storypnt()
        .args(["mcp", story.to_str().unwrap(), "--allow-content"])
        .env("STORYPNT_TEST_OWN_FOLDER", &own)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(unallowed.status.code(), Some(1), "{}", text(&unallowed.stdout));
    assert!(
        text(&unallowed.stderr).contains("does not allow content"),
        "{}",
        text(&unallowed.stderr)
    );
    assert_eq!(std::fs::read(&story).unwrap(), before);
    let key = storypnt::policy::StoryKey {
        id: storypnt::tools::Story::id_unopened(&story).expect("a format 7 story says its id"),
        path: story.canonicalize().unwrap(),
    };
    storypnt::policy::Trust::at(own.clone())
        .set(&key, &[storypnt::policy::Power::Content])
        .unwrap();
    assert_eq!(std::fs::read(&story).unwrap(), before);
    let mut child = common::storypnt()
        .args(["mcp", story.to_str().unwrap(), "--allow-content"])
        .env("STORYPNT_TEST_OWN_FOLDER", &own)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("storypnt should start");
    let requests = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"test"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"status","arguments":{}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"save_prose","arguments":{}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#,
        "\n",
    );
    child.stdin.take().unwrap().write_all(requests.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    let replies: Vec<serde_json::Value> = text(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 4);
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "storypnt");
    for reply in &replies[1..3] {
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        let said = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert!(said.contains("story format 7"), "{said}");
        assert!(said.contains("the person runs storypnt upgrade "), "{said}");
    }
    assert!(
        replies[3]["result"]["tools"]
            .as_array()
            .is_some_and(|tools| !tools.is_empty())
    );
    // Nothing of the person's changed: the file as it was, and no copy.
    assert_eq!(std::fs::read(&story).unwrap(), before);
    assert_eq!(folder.names(), ["old.storypnt", "own"]);

    let upgraded = storypnt(&["upgrade", story.to_str().unwrap()]);
    assert!(upgraded.status.success(), "{}", text(&upgraded.stderr));
    assert_eq!(
        text(&upgraded.stdout).trim(),
        "upgraded to story format 9; the file as it was is kept as old.format-7.storypnt"
    );
    let again = storypnt(&["upgrade", story.to_str().unwrap(), "--json"]);
    let told: serde_json::Value = serde_json::from_str(text(&again.stdout).trim()).unwrap();
    assert_eq!(told, serde_json::json!({ "format": 9, "upgraded_from": null }));
}

#[test]
fn mcp_on_a_story_that_is_not_there_makes_nothing() {
    let folder = Folder::new();
    let missing = folder.file("missing.storypnt");
    let output = storypnt(&["mcp", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "standard output is the protocol's alone");
    assert!(text(&output.stderr).starts_with("storypnt: "));
    assert!(folder.names().is_empty(), "no story was made");
}

/// `check` prints what it finds and fails when it finds anything, so a
/// script can stop on it; it changes nothing and leaves nothing beside the
/// story. (CHECK-005, CHECK-006)
#[test]
fn check_prints_its_findings_and_fails_only_when_it_finds_something() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = storypnt::tools::Story::create(&path).unwrap();
    let scene_kind = story.world().unwrap().kind_by_key("scene").unwrap().id.clone();
    story.close().unwrap();

    let clean = storypnt(&["check", path.to_str().unwrap()]);
    assert_eq!(clean.status.code(), Some(0), "{}", text(&clean.stderr));
    assert_eq!(
        text(&clean.stdout),
        "Checked the plan, and the prose of 0 of the book's 0 scenes.\n\nNothing found.\n"
    );

    let mut story = storypnt::tools::Story::open(&path).unwrap();
    story.add_object(&scene_kind, "An empty room").unwrap();
    story.close().unwrap();
    let before = std::fs::read(&path).unwrap();
    let found = storypnt(&["check", path.to_str().unwrap()]);
    assert_eq!(found.status.code(), Some(1));
    assert!(
        text(&found.stdout).contains("- scene with no event: The scene \"An empty room\" tells no event"),
        "{}",
        text(&found.stdout)
    );
    assert!(found.stderr.is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), before, "checking changed the file");
    assert_eq!(folder.names(), vec!["tides.storypnt"]);
}

/// A tool's command prints, with --json, exactly the answer an agent is
/// sent over MCP, and nothing else; without it, the answer in words, with
/// no note for an agent at its head. (CLI-013, CLI-008)
#[test]
fn a_tool_command_answers_as_the_agent_is_answered() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = storypnt::tools::Story::create(&path).unwrap();
    story.add_event_near(None, true, "The stair gives way").unwrap();
    story.close().unwrap();
    let story = path.to_str().unwrap();

    let mut agent = storypnt::policy::Agent::open(
        &path,
        storypnt::policy::Trust::at(folder.file("trust")),
        storypnt::policy::Powers::person(),
    )
    .unwrap();
    let asked = serde_json::json!({ "order": "story", "limit": 5 });
    let given = storypnt::toolbox::run(&mut agent, "events", &asked).unwrap().unwrap();
    agent.close().unwrap();

    for args in [
        &["events", story, "--order", "story", "--limit", "5", "--json"][..],
        &["--json", "events", story, "--limit=5", "--order=story"],
    ] {
        let output = storypnt(args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert_eq!(text(&output.stdout), format!("{}\n", given.json), "{args:?}");
    }
    let words = text(&storypnt(&["events", story, "--order", "story"]).stdout);
    assert!(words.starts_with("Events in story time"), "{words}");
    assert!(!words.contains("[Story data"), "{words}");
    // A command that is no tool answers too, with what it did. (CLI-008)
    let exported = storypnt(&["export", story, "--json"]);
    assert_eq!(exported.status.code(), Some(0), "{}", text(&exported.stderr));
    let exported: serde_json::Value = serde_json::from_slice(&exported.stdout).unwrap();
    assert!(exported["draft"].is_number());
    std::fs::remove_file(exported["path"].as_str().unwrap()).unwrap();
}

/// `authorship` prints who wrote the book, or one scene, and changes
/// nothing. (SAFE-009)
#[test]
fn authorship_prints_who_wrote_the_book_or_a_scene() {
    use storypnt::tools::{AUTHOR, Story, Written};
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
    let letter = story.add_event_near(None, true, "Mira finds the letter").unwrap();
    story
        .save_prose(&stair, "The stair gave way under Pell.", AUTHOR, "")
        .unwrap();
    let drafted = Written {
        signature: "claude-opus-5-5 (Anthropic)",
        model: "claude-opus-5-5",
        profile: "opus",
        actor: "author",
        brief: "the brief",
        fingerprint: "",
        tokens_in: 10,
        tokens_out: 20,
        cost: 30,
    };
    story
        .save_model_prose(&letter, "The letter was in the drawer.", &drafted)
        .unwrap();
    story.close().unwrap();
    let before = std::fs::read(&path).unwrap();
    let story = path.to_str().unwrap();

    let book = storypnt(&["authorship", story]);
    assert_eq!(book.status.code(), Some(0), "{}", text(&book.stderr));
    let printed = text(&book.stdout);
    assert!(
        printed.starts_with(
            "Who wrote \"tides\"
"
        ),
        "{printed}"
    );
    assert!(
        printed.contains("The book as it stands has 2 scenes and 12 words."),
        "{printed}"
    );
    assert!(printed.contains(
        "Scene 2, \"Mira finds the letter\"
  a model's or an agent's alone
"
    ));

    let scene = storypnt(&["authorship", story, "--scene", "mira finds the letter"]);
    assert_eq!(scene.status.code(), Some(0), "{}", text(&scene.stderr));
    let printed = text(&scene.stdout);
    assert!(
        printed.starts_with(
            "Who wrote \"Mira finds the letter\"
"
        ),
        "{printed}"
    );
    assert!(
        printed.contains("6 words: model claude-opus-5-5 (Anthropic) 100%"),
        "{printed}"
    );

    assert_one_line_error(
        &storypnt(&["authorship", story, "--scene", "The flood"]),
        "nothing in the story is called The flood: list finds names",
    );
    assert_eq!(std::fs::read(&path).unwrap(), before, "a report changed the file");
    assert_eq!(folder.names(), vec!["tides.storypnt"]);
}

/// `export` writes the newest draft beside the story, named for it, and
/// makes the draft first if the book has changed; a format and a place can
/// be named. (OUT-001, TEXT-008)
#[test]
fn export_writes_the_book_beside_the_story_named_for_its_draft() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = storypnt::tools::Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story
        .save_prose(&event, "The stair gave *way*.", storypnt::tools::AUTHOR, "")
        .unwrap();
    story.close().unwrap();

    let first = storypnt_in(folder.path(), &["export", "tides.storypnt"]);
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    assert_eq!(
        text(&first.stdout),
        "made draft 1 and wrote it as Markdown to tides-draft-1.md\n"
    );
    let markdown = std::fs::read_to_string(folder.file("tides-draft-1.md")).unwrap();
    assert!(markdown.ends_with("\nThe stair gave *way*.\n"), "{markdown}");

    let html = storypnt_in(folder.path(), &["export", "tides.storypnt", "--out", "book.html"]);
    assert_eq!(text(&html.stdout), "wrote draft 1 as HTML to book.html\n");
    let book = std::fs::read_to_string(folder.file("book.html")).unwrap();
    assert!(book.contains("<p>The stair gave <em>way</em>.</p>"), "{book}");

    let chapters = storypnt_in(folder.path(), &["export", "--format", "chapters", "tides.storypnt"]);
    assert_eq!(
        text(&chapters.stdout),
        "wrote draft 1 as Markdown by chapter to tides-draft-1 (1 file)\n"
    );
    assert_eq!(
        folder.names(),
        vec!["book.html", "tides-draft-1", "tides-draft-1.md", "tides.storypnt"]
    );

    // A value that cannot be read is an error of usage: it exits with 2.
    let unknown = storypnt_in(folder.path(), &["export", "tides.storypnt", "--format", "rtf"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(
        text(&unknown.stderr),
        "storypnt: there is no format called rtf: say markdown, chapters, text, html, epub, kindle, docx, pdf or typst, or bible\n"
    );
    let bare = storypnt(&["export"]);
    assert_eq!(bare.status.code(), Some(2), "export needs a story: a usage error");
}

/// `dump` writes the whole story as text beside it, and `load` reads it
/// into a story of its own named for the text; neither writes over a story.
/// (FILE-009)
#[test]
fn dump_writes_the_story_as_text_and_load_reads_it_back() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = storypnt::tools::Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story
        .save_prose(&event, "The stair gave *way*.", storypnt::tools::AUTHOR, "")
        .unwrap();
    story.close().unwrap();

    let dumped = storypnt_in(folder.path(), &["dump", "tides.storypnt"]);
    assert_eq!(dumped.status.code(), Some(0), "{}", text(&dumped.stderr));
    assert_eq!(
        text(&dumped.stdout),
        "wrote the story as text to tides.storypnt.txt\n\
         read it back into a story with: storypnt load tides.storypnt.txt\n"
    );
    let written = std::fs::read_to_string(folder.file("tides.storypnt.txt")).unwrap();
    assert!(written.contains("\n  text: The stair gave *way*.\n"), "{written}");

    // The story is still there, so loading beside it needs another name.
    let refused = storypnt_in(folder.path(), &["load", "tides.storypnt.txt"]);
    assert_one_line_error(
        &refused,
        "storypnt: cannot load tides.storypnt.txt: tides.storypnt already exists; storypnt will not replace it",
    );
    let loaded = storypnt_in(
        folder.path(),
        &["load", "tides.storypnt.txt", "--out", "again.storypnt"],
    );
    assert_eq!(loaded.status.code(), Some(0), "{}", text(&loaded.stderr));
    assert_eq!(
        text(&loaded.stdout),
        "made again.storypnt from tides.storypnt.txt\nopen it with: storypnt again.storypnt\n"
    );
    let again = storypnt::tools::Story::open(&folder.file("again.storypnt")).unwrap();
    assert_eq!(again.dump().unwrap(), written);
    again.close().unwrap();

    // Text, or a book, is never written over a story.
    for args in [
        &["dump", "tides.storypnt", "--out", "again.storypnt"][..],
        &["export", "tides.storypnt", "--out", "again.storypnt"],
    ] {
        assert_one_line_error(
            &storypnt_in(folder.path(), args),
            "storypnt: again.storypnt is a database, perhaps a story; storypnt will not write over it",
        );
    }
    let not_text = storypnt_in(folder.path(), &["load", "again.storypnt", "--out", "third.storypnt"]);
    assert_eq!(not_text.status.code(), Some(1));
    assert!(text(&not_text.stderr).starts_with("storypnt: cannot read again.storypnt: "));
    assert_eq!(
        folder.names(),
        vec!["again.storypnt", "tides.storypnt", "tides.storypnt.txt"]
    );
}

#[test]
fn check_on_a_story_that_is_not_there_makes_nothing() {
    let folder = Folder::new();
    let missing = folder.file("missing.storypnt");
    let output = storypnt(&["check", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).starts_with("storypnt: "));
    assert!(folder.names().is_empty(), "no story was made");
}

/// An export turned away because a file of the author's own has the
/// name the book would take beside the story leaves no draft behind, as
/// docs/books.md says. (OUT-001, TEXT-008)
#[test]
fn an_export_refused_at_its_own_place_leaves_no_draft_behind() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = storypnt::tools::Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story
        .save_prose(&event, "The stair gave *way*.", storypnt::tools::AUTHOR, "")
        .unwrap();
    story.close().unwrap();
    // The author's own first draft, written before storypnt, by the name
    // storypnt's first draft would take.
    std::fs::write(folder.file("tides-draft-1.md"), "My own first go at it.\n").unwrap();

    let refused = storypnt_in(folder.path(), &["export", "tides.storypnt"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused.stdout));
    assert_eq!(
        std::fs::read_to_string(folder.file("tides-draft-1.md")).unwrap(),
        "My own first go at it.\n"
    );
    let story = storypnt::tools::Story::open(&path).unwrap();
    let drafts: Vec<String> = story
        .drafts()
        .unwrap()
        .iter()
        .map(|draft| format!("draft {}: {}", draft.number, draft.label))
        .collect();
    assert!(
        drafts.is_empty(),
        "the refused export left {drafts:?}; it said: {}",
        text(&refused.stderr)
    );
}

/// A power granted at launch that this machine does not allow for the
/// story stops the server before it answers anything, and says both
/// halves; spending as much as content, and it is never dropped.
/// (AGENT-017)
#[test]
fn mcp_stops_for_a_grant_this_machine_withholds() {
    let folder = Folder::new();
    let story = folder.file("tides.storypnt");
    storypnt::tools::Story::create(&story).unwrap().close().unwrap();
    let path = story.to_str().unwrap();
    let output = storypnt(&["mcp", path, "--allow-content"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let said = text(&output.stderr);
    assert!(
        said.contains("--allow-content") && said.contains("storypnt config set") && said.contains("allow.ini"),
        "{said}"
    );
    // Spending is on with nothing set, so asking for it starts the
    // server; a budget on spending turned off means nothing. (Convention
    // A20)
    let output = storypnt(&["mcp", path, "--allow-spend", "--budget", "2"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(storypnt(&["mcp", path, "--allow-spend"]).status.code(), Some(0));
    assert_eq!(
        storypnt(&["mcp", path, "--deny-spend", "--budget", "2"]).status.code(),
        Some(2)
    );
}

/// A budget storypnt cannot read is an error of usage, said in a line.
/// (CLI-007)
#[test]
fn a_budget_that_cannot_be_read_exits_with_2() {
    for (flag, value) in [("--budget", "abc"), ("--budget-tokens", "x"), ("--budget", "0")] {
        let output = storypnt(&["plan", "tides.storypnt", flag, value]);
        assert_eq!(output.status.code(), Some(2), "{flag} {value}");
        let said = text(&output.stderr);
        assert!(said.starts_with(&format!("storypnt: {flag} takes")), "{said}");
    }
}

/// Whichever command finds the story missing says how to make it.
#[test]
fn every_command_says_how_to_make_a_missing_story() {
    for command in ["check", "outline", "dump", "authorship", "plan", "export", "mcp"] {
        let output = storypnt(&[command, "nowhere.storypnt"]);
        assert_eq!(output.status.code(), Some(1), "{command}");
        let said = text(&output.stderr);
        assert!(
            said.contains("(make one with: storypnt new nowhere.storypnt)"),
            "{command}: {said}"
        );
    }
}

/// The story bible is the world written out to be read, beside the story,
/// and no draft of the book is made for it. (OUT-007)
#[test]
fn export_writes_the_story_bible_beside_the_story() {
    use storypnt::model::Side;
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = storypnt::tools::Story::create(&path).unwrap();
    let world = story.world().unwrap();
    let character = world.kind_by_key("character").unwrap().id.clone();
    let want = world.field_by_key(&character, "want").unwrap().id.clone();
    let mira = story.add_object(&character, "Mira Castellan").unwrap();
    story.set_text(&mira, &want, Side::Both, "to leave the island").unwrap();
    story.add_event_near(None, true, "The stair gives way").unwrap();
    story.close().unwrap();

    let output = storypnt_in(folder.path(), &["export", "tides.storypnt", "--format", "bible"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(folder.names(), ["tides-bible.md", "tides.storypnt"], "no draft is made");
    let bible = std::fs::read_to_string(folder.file("tides-bible.md")).unwrap();
    assert!(bible.starts_with("# tides — story bible\n"), "{bible}");
    assert!(bible.contains("\n## Characters\n\n### Mira Castellan\n"), "{bible}");
    assert!(bible.contains("- **want:** to leave the island\n"), "{bible}");
    assert!(bible.contains("\n## Events\n\n### The stair gives way\n"), "{bible}");
    assert!(!bible.contains("## Topics"), "{bible}");

    let piece = storypnt_in(
        folder.path(),
        &["export", "tides.storypnt", "--format", "bible", "--chapter", "One"],
    );
    assert_eq!(piece.status.code(), Some(1));
}

/// A manuscript comes in as chapters and scenes, its text the author's
/// own prose, after what the story tells already. (OUT-013)
#[test]
fn import_brings_a_manuscript_in_as_chapters_and_scenes() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    storypnt::tools::Story::create(&path).unwrap().close().unwrap();
    std::fs::write(
        folder.file("tides.md"),
        "# Low Water\n\nThe stair gave way.\n\n* * *\n\nMorning came.\n\n# The Letter\n\nIt was forged.\n",
    )
    .unwrap();
    // From a pipe, which may be an agent's script, nothing comes in.
    let piped = storypnt_in(folder.path(), &["import", "tides.storypnt", "tides.md"]);
    assert_eq!(piped.status.code(), Some(1));
    assert!(
        text(&piped.stderr).contains("not from a script"),
        "{}",
        text(&piped.stderr)
    );
    let told = storypnt::manuscript::import(&path, &folder.file("tides.md"), true).unwrap();
    assert_eq!(
        told.text,
        format!(
            "brought in 2 chapters and 3 scenes, 9 words, as your own prose\n\
             storypnt extract {} proposes the people, places and events it tells of, for review",
            path.display()
        )
    );
    let outline = storypnt_in(folder.path(), &["--json", "outline", "tides.storypnt"]);
    let answer: serde_json::Value = serde_json::from_slice(&outline.stdout).unwrap();
    assert_eq!(
        (answer["chapters"].clone(), answer["scenes"].clone()),
        (2.into(), 3.into()),
        "{answer}"
    );
    assert_eq!(answer["items"][2]["writer"], "the author", "{answer}");
    let prose = storypnt_in(folder.path(), &["prose", "tides.storypnt", "--chapter", "The Letter"]);
    assert!(
        text(&prose.stdout).contains("It was forged."),
        "{}",
        text(&prose.stdout)
    );

    std::fs::write(folder.file("empty.txt"), "\n\n").unwrap();
    assert!(storypnt::manuscript::import(&path, &folder.file("empty.txt"), true).is_err());
}

/// A Word document, compressed as Word writes one, comes in by its
/// heading styles, its title left out and its italics kept. (OUT-013)
#[test]
fn import_reads_a_word_document_by_its_headings() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    storypnt::tools::Story::create(&path).unwrap().close().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/low-tide.docx");
    std::fs::copy(fixture, folder.file("low-tide.docx")).unwrap();
    let told = storypnt::manuscript::import(&path, &folder.file("low-tide.docx"), true).unwrap();
    assert!(
        told.text.starts_with("brought in 2 parts, 2 chapters and 3 scenes"),
        "{}",
        told.text
    );
    let prose = storypnt_in(folder.path(), &["prose", "tides.storypnt", "--chapter", "Low Water"]);
    let prose = text(&prose.stdout);
    assert!(prose.contains("fell into the *harbour*."), "{prose}");
    assert!(prose.contains("Morning came grey over the & mud."), "{prose}");
    assert!(!prose.contains("Low Tide"), "{prose}");

    std::fs::write(folder.file("broken.docx"), "not a zip").unwrap();
    let broken = storypnt::manuscript::import(&path, &folder.file("broken.docx"), true).unwrap_err();
    assert!(broken.contains("broken.docx"), "{broken}");
}

/// An allowance is honoured from one place alone, the person's folder as the system
/// reports it: one planted where APPDATA, LOCALAPPDATA, HOME or
/// the XDG folders point, as a project's MCP settings could make them,
/// grants nothing. (AGENT-017, CLI-018; family convention A12)
#[test]
fn an_allowance_planted_by_environment_grants_nothing() {
    let folder = Folder::new();
    let story = folder.file("tides.storypnt");
    storypnt::tools::Story::create(&story).unwrap().close().unwrap();
    // The decoy allows content for this very story, in every place an
    // environment variable could name.
    let decoy = folder.file("decoy");
    let key = {
        let opened = storypnt::tools::Story::open(&story).unwrap();
        storypnt::policy::StoryKey::of(&opened, &story).unwrap()
    };
    for place in [
        decoy.clone(),
        decoy.join("storypnt"),
        decoy.join(".config").join("storypnt"),
    ] {
        storypnt::policy::Trust::at(place)
            .set(&key, &[storypnt::policy::Power::Content])
            .unwrap();
    }
    let output = common::storypnt()
        .args(["mcp", story.to_str().unwrap(), "--allow-content"])
        .env("APPDATA", &decoy)
        .env("LOCALAPPDATA", &decoy)
        .env("HOME", &decoy)
        .env("USERPROFILE", &decoy)
        .env("XDG_CONFIG_HOME", &decoy)
        .env("XDG_STATE_HOME", &decoy)
        .env_remove("STORYPNT_TEST_OWN_FOLDER")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stdout));
    let said = text(&output.stderr);
    assert!(said.contains("allow.ini") && !said.contains("decoy"), "{said}");
}

/// `config set STORY --allow` keeps a story's powers in allow.ini, asking
/// for the story's name only at a terminal, and `config show STORY` says
/// them; taking them away asks nothing. (AGENT-017)
#[test]
fn config_sets_and_shows_a_storys_powers() {
    let folder = Folder::new();
    let story = folder.file("tides.storypnt");
    storypnt::tools::Story::create(&story).unwrap().close().unwrap();
    let own = folder.file("own");
    let run = |args: &[&str]| {
        common::storypnt()
            .current_dir(folder.path())
            .args(args)
            .env("STORYPNT_TEST_OWN_FOLDER", &own)
            .output()
            .unwrap()
    };
    // With nothing set, what is on by default. (Convention A20)
    let shown = run(&["config", "show", "tides.storypnt"]);
    assert!(
        text(&shown.stdout).trim_end().ends_with("allow direct spend"),
        "{}",
        text(&shown.stderr)
    );
    // Not at a terminal: granting is refused.
    let granted = run(&["config", "set", "tides.storypnt", "--allow", "content,direct"]);
    assert_eq!(granted.status.code(), Some(1));
    assert!(text(&granted.stderr).contains("terminal"), "{}", text(&granted.stderr));
    assert!(!own.join("allow.ini").exists());
    // Turning on a power that is on already asks nothing. (Convention A20)
    let on = run(&["config", "set", "tides.storypnt", "--allow", "direct"]);
    assert!(on.status.success(), "{}", text(&on.stderr));
    assert!(text(&on.stdout).trim_end().ends_with("allow direct spend"));
    // What a person granted at a terminal shows, and none takes it away.
    let key = {
        let opened = storypnt::tools::Story::open(&story).unwrap();
        storypnt::policy::StoryKey::of(&opened, &story).unwrap()
    };
    storypnt::policy::Trust::at(own.clone())
        .set(&key, &[storypnt::policy::Power::Content])
        .unwrap();
    let shown = run(&["config", "show", "tides.storypnt"]);
    assert!(
        text(&shown.stdout).trim_end().ends_with("allow content"),
        "{}",
        text(&shown.stdout)
    );
    let taken = run(&["config", "set", "tides.storypnt", "--allow", "none"]);
    assert!(taken.status.success(), "{}", text(&taken.stderr));
    assert!(text(&taken.stdout).trim_end().ends_with("allow nothing"));
    let wrong = run(&["config", "set", "tides.storypnt", "--allow", "write"]);
    assert!(
        text(&wrong.stderr).contains("write is not a power"),
        "{}",
        text(&wrong.stderr)
    );
}

/// A command with a new name is refused, naming the new one; the old name
/// is never kept beside it. (CLI-013; convention 2.1, 2.3)
#[test]
fn an_old_command_name_is_refused_naming_the_new() {
    for (old, now) in [
        (
            &["propose", "tides", "[]"][..],
            "`storypnt propose` is now `storypnt proposal add`",
        ),
        (
            &["review", "list", "tides"][..],
            "`storypnt review list` is now `storypnt proposal list`",
        ),
        (
            &["review", "apply", "tides", "x"][..],
            "`storypnt review apply` is now `storypnt proposal apply`",
        ),
        (
            &["review", "reject", "tides", "x"][..],
            "`storypnt review reject` is now `storypnt proposal reject`",
        ),
        (&["read", "tides", "Mira"][..], "`storypnt read` is now `storypnt show`"),
        (
            &["versions", "tides", "The storm"][..],
            "`storypnt versions` is now `storypnt version list`",
        ),
    ] {
        let output = storypnt(old);
        assert_eq!(output.status.code(), Some(2), "{old:?}");
        assert_eq!(text(&output.stderr), format!("storypnt: {now}\n"), "{old:?}");
    }
}

/// The family's standard commands: `status` and `settings` read the story
/// file alone, `--json` gives one object, and `install` prints the
/// registration and the allowance its powers need, registering nothing
/// without `--run`. (CLI-016)
#[test]
fn the_standard_commands_status_settings_and_install_answer() {
    let folder = Folder::new();
    let story = folder.path().join("tides.storypnt");
    let story = story.to_str().unwrap();
    assert!(storypnt(&["new", story]).status.success());

    let status = storypnt(&["status", story]);
    assert!(status.status.success());
    let said = text(&status.stdout);
    assert!(said.contains("0 waiting in Review."), "{said}");
    assert!(said.contains("Runs: no runs."), "{said}");
    let json: serde_json::Value = serde_json::from_slice(&storypnt(&["--json", "status", story]).stdout).unwrap();
    assert_eq!(json["waiting"], 0);
    assert!(json.get("runs").is_none(), "nothing empty is sent");

    // From a pipe, which may be an agent's script, a setting is not set.
    let piped = storypnt(&["settings", "set", story, "genre", "sea fantasy"]);
    assert_one_line_error(&piped, "not from a script");
    storypnt::status_cli::settings_set(Path::new(story), "genre", "sea fantasy", true).unwrap();
    let shown = text(&storypnt(&["settings", "show", story]).stdout);
    assert!(shown.lines().any(|line| line == "genre: sea fantasy"), "{shown}");
    assert_one_line_error(
        &storypnt(&["settings", "set", story, "colour", "blue"]),
        "no setting called colour",
    );

    let plain = text(&storypnt(&["install", "mcp-claude-code", story, "--print"]).stdout);
    assert!(
        plain.contains("claude mcp add --scope project storypnt-tides -- storypnt mcp"),
        "{plain}"
    );
    assert!(!plain.contains("--allow-"), "{plain}");
    let powered: serde_json::Value = serde_json::from_slice(
        &storypnt(&[
            "install",
            "mcp-opencode",
            story,
            "--allow",
            "content,direct",
            "--print",
            "--json",
        ])
        .stdout,
    )
    .unwrap();
    let launch = &powered["config"]["mcp"]["storypnt-tides"]["command"];
    assert_eq!(launch[3], "--allow-content");
    // Only content is granted; direct is on with no grant. (Convention A20)
    assert!(
        powered["allowance"].as_str().unwrap().ends_with("--allow content"),
        "{powered}"
    );
    assert!(!folder.path().join("opencode.json").exists());
    assert_one_line_error(
        &storypnt(&["install", "mcp-nowhere", story, "--print"]),
        "no install target",
    );
}

/// With --json the commands that make or write a file say what they did
/// as one object on standard output, and nothing else. (CLI-008)
#[test]
fn file_commands_answer_as_json() {
    let folder = Folder::new();
    let json = |args: &[&str]| -> serde_json::Value {
        let output = storypnt_in(folder.path(), args);
        assert!(output.status.success(), "{args:?}: {}", text(&output.stderr));
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{args:?}: {}", text(&output.stdout)))
    };
    assert_eq!(json(&["--json", "new", "tides.storypnt"])["made"], "tides.storypnt");
    assert_eq!(
        json(&["dump", "tides.storypnt", "--json"])["path"],
        "tides.storypnt.txt"
    );
    assert_eq!(
        json(&["--json", "load", "tides.storypnt.txt", "--out", "again.storypnt"])["made"],
        "again.storypnt"
    );
    let exported = json(&["--json", "export", "tides.storypnt"]);
    assert_eq!(exported["draft"], 1);
    assert!(folder.path().join(exported["path"].as_str().unwrap()).exists());
    assert!(json(&["--json", "tools"])["items"].as_array().unwrap().len() > 10);
    assert_eq!(json(&["--json", "--version"])["name"], "storypnt");
    // The terminal view has no answer to give.
    assert_eq!(
        storypnt_in(folder.path(), &["--json", "tides.storypnt"]).status.code(),
        Some(2)
    );
}

/// `send` with no view running says so; a request it cannot read is a
/// usage error. (EDIT-008)
#[test]
fn send_with_no_view_running_says_so_and_misuse_exits_2() {
    let folder = Folder::new();
    let output = common::storypnt()
        .args(["send", "show", "The Salt Stair"])
        .env("STORYPNT_HOME", folder.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output.stderr).contains("no running storypnt was found"),
        "{}",
        text(&output.stderr)
    );
    for misuse in [
        &["send", "delete", "x"][..],
        &["send", "show"],
        &["send", "show", "x", "--to"],
        &["send", "show", "x", "--loud"],
    ] {
        let output = common::storypnt()
            .args(misuse)
            .env("STORYPNT_HOME", folder.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{misuse:?}");
    }
}

/// `new --template` starts the plot from a beat template; an unknown one
/// makes no file and names the templates there are. (FILE-008)
#[test]
fn new_can_start_from_a_beat_template() {
    let folder = Folder::new();
    let made = storypnt_in(folder.path(), &["new", "tides", "--template", "three-act"]);
    assert!(made.status.success(), "{}", text(&made.stderr));
    assert!(
        text(&made.stdout).starts_with("made tides.storypnt with the three-act beats as 10 placeholder events"),
        "{}",
        text(&made.stdout)
    );
    let events = storypnt_in(folder.path(), &["--json", "events", "tides.storypnt"]);
    let answer: serde_json::Value = serde_json::from_slice(&events.stdout).unwrap();
    assert_eq!(answer["items"].as_array().unwrap().len(), 10, "{answer}");

    let unknown = storypnt_in(folder.path(), &["new", "other", "--template=sonnet"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(text(&unknown.stderr).contains("there are three-act, five-act, mystery, romance"));
    assert!(!folder.file("other.storypnt").exists());
    let misused = storypnt_in(folder.path(), &["new", "other", "--template"]);
    assert_eq!(misused.status.code(), Some(2));
}
