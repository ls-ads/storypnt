//! Added once per machine: one registration of `storypnt mcp`, naming no
//! story, serves the story at or above the folder its process starts in,
//! with that story's own allowance under the launch flags. (AGENT-026;
//! family convention A19)

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use common::Folder;
use serde_json::{Value as Json, json};
use storypnt::policy::{Power, StoryKey, Trust};
use storypnt::tools::{AUTHOR, Story};

/// A story at `path` with one scene, whose prose is `prose`.
fn story_at(path: &Path, prose: &str) -> String {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut story = Story::create(path).unwrap();
    let scene = story.add_event_near(None, true, "The stair gives way").unwrap();
    story.save_prose(&scene, prose, AUTHOR, "").unwrap();
    story.close().unwrap();
    scene.as_str().to_string()
}

/// Allow `powers` for the story at `path` in the person's own folder `own`.
fn allow(own: &Path, path: &Path, powers: &[Power]) {
    let story = Story::open(path).unwrap();
    let key = StoryKey::of(&story, path).unwrap();
    drop(story);
    Trust::at(own.to_path_buf()).set(&key, powers).unwrap();
}

/// What `storypnt mcp` started in `folder` with `flags` answers to each
/// tool call, the person's own folder being `own`.
fn served(folder: &Path, own: &Path, flags: &[&str], calls: &[(&str, Json)]) -> Vec<Json> {
    let mut requests = vec![json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } } })];
    for (n, (tool, arguments)) in calls.iter().enumerate() {
        requests.push(json!({ "jsonrpc": "2.0", "id": n + 2, "method": "tools/call",
            "params": { "name": tool, "arguments": arguments } }));
    }
    let mut child = common::storypnt()
        .arg("mcp")
        .args(flags)
        .current_dir(folder)
        .env("STORYPNT_TEST_OWN_FOLDER", own)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        for request in &requests {
            writeln!(input, "{request}").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let replies: Vec<Json> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
        .collect();
    (0..calls.len())
        .map(|n| {
            replies
                .iter()
                .find(|reply| reply["id"] == n + 2)
                .unwrap_or_else(|| panic!("no answer to call {n}: {replies:?}"))
                .clone()
        })
        .collect()
}

fn text_of(reply: &Json) -> String {
    reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn install(folder: &Path, args: &[&str]) -> Json {
    let output = common::storypnt()
        .arg("install")
        .args(args)
        .arg("--json")
        .current_dir(folder)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

/// With no story, install registers one server for the person, whose
/// launch line names no story; with a story, or `--scope project`, it
/// gives the per-project form, a story pinning the server.
#[test]
fn one_registration_for_the_person_names_no_story() {
    let folder = Folder::new();
    let once = install(folder.path(), &["mcp-claude-code", "--allow", "content"]);
    assert_eq!(
        once["register"]["command"],
        json!([
            "claude",
            "mcp",
            "add",
            "--scope",
            "user",
            "storypnt",
            "--",
            "storypnt",
            "mcp",
            "--allow-content"
        ]),
        "{once}"
    );
    let opencode = install(folder.path(), &["mcp-opencode"]);
    assert_eq!(
        opencode["register"]["config"]["mcp"]["storypnt"]["command"],
        json!(["storypnt", "mcp"]),
        "{opencode}"
    );
    let story = folder.file("tides.storypnt");
    story_at(&story, "The stair gave way.");
    let pinned = install(folder.path(), &["mcp-claude-code", story.to_str().unwrap()]);
    let command: Vec<String> = serde_json::from_value(pinned["register"]["command"].clone()).unwrap();
    assert!(
        !command.contains(&"--scope".to_string()) || command.contains(&"project".to_string()),
        "{pinned}"
    );
    assert!(command.iter().any(|word| word.ends_with("tides.storypnt")), "{pinned}");
    let project = install(folder.path(), &["mcp-claude-code", "--scope", "project"]);
    assert_eq!(
        project["register"]["command"],
        json!([
            "claude", "mcp", "add", "--scope", "project", "storypnt", "--", "storypnt", "mcp"
        ]),
        "{project}"
    );
}

/// Unpinned, the server works on the story in the nearest folder at or
/// above its own that holds one; a copy an upgrade keeps is not a story.
#[test]
fn the_story_is_the_one_at_or_above_the_servers_folder() {
    let folder = Folder::new();
    let own = folder.file("own");
    let story = folder.file("book").join("tides.storypnt");
    story_at(&story, "The stair gave way.");
    std::fs::copy(&story, folder.file("book").join("tides.format-8.storypnt")).unwrap();
    let below = folder.file("book").join("notes").join("chapter one");
    std::fs::create_dir_all(&below).unwrap();
    for at in [folder.file("book"), below] {
        let replies = served(&at, &own, &[], &[("outline", json!({}))]);
        assert_eq!(replies[0]["result"]["isError"], false, "{}", replies[0]);
        // "The stair gave way.": its four words, from the story found.
        assert!(text_of(&replies[0]).contains("\"words\":4"), "{}", replies[0]);
    }
}

/// Launch flags are a ceiling: on each story the agent holds what the
/// person allowed for that story and the flags give. A story with nothing
/// set gets the defaults, which never include its prose. (Convention A20)
#[test]
fn powers_are_each_storys_own_within_the_launch_flags() {
    let folder = Folder::new();
    let own = folder.file("own");
    let allowed = folder.file("allowed").join("tides.storypnt");
    let other = folder.file("other").join("harbour.storypnt");
    let allowed_scene = story_at(&allowed, "The stair gave way.");
    let other_scene = story_at(&other, "The harbour froze over.");
    allow(&own, &allowed, &[Power::Content, Power::Direct]);

    // Content is allowed and flagged; direct is allowed but denied at
    // launch.
    let flags = ["--allow-content", "--deny-direct"];
    let change = json!({ "changes": [{ "set": allowed_scene, "field": "name", "value": "The stair breaks" }] });
    let replies = served(
        &folder.file("allowed"),
        &own,
        &flags,
        &[("prose", json!({ "scene": allowed_scene })), ("add_proposal", change)],
    );
    assert!(text_of(&replies[0]).contains("The stair gave way."), "{}", replies[0]);
    assert!(
        text_of(&replies[1]).contains("Nothing has changed yet"),
        "{}",
        replies[1]
    );

    let replies = served(
        &folder.file("other"),
        &own,
        &flags,
        &[("prose", json!({ "scene": other_scene }))],
    );
    assert_eq!(replies[0]["result"]["isError"], true, "{}", replies[0]);
    assert!(!replies[0].to_string().contains("froze"), "{}", replies[0]);
    assert!(text_of(&replies[0]).contains("needs --allow-content"), "{}", replies[0]);

    // Allowed for content, but launched without the flag: nothing more.
    let replies = served(
        &folder.file("allowed"),
        &own,
        &[],
        &[("prose", json!({ "scene": allowed_scene }))],
    );
    assert_eq!(replies[0]["result"]["isError"], true, "{}", replies[0]);
    assert!(!replies[0].to_string().contains("gave way"), "{}", replies[0]);
}

/// With no story at or above its folder, or several in the nearest one,
/// the server starts, and every tool says what the person would run.
#[test]
fn with_no_story_to_serve_every_tool_says_what_to_run() {
    let folder = Folder::new();
    let own = folder.file("own");
    let empty = folder.file("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let replies = served(
        &empty,
        &own,
        &["--allow-content"],
        &[("outline", json!({})), ("kinds", json!({}))],
    );
    for reply in &replies {
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        let said = text_of(reply);
        assert!(said.contains("storypnt new"), "{said}");
        assert_eq!(said.matches(". ").count(), 0, "one sentence: {said}");
    }
    let two = folder.file("two");
    story_at(&two.join("a.storypnt"), "One.");
    story_at(&two.join("b.storypnt"), "Two.");
    let replies = served(&two, &own, &[], &[("outline", json!({}))]);
    assert_eq!(replies[0]["result"]["isError"], true, "{}", replies[0]);
    assert!(text_of(&replies[0]).contains("storypnt mcp"), "{}", replies[0]);
}

/// The folder is the one the operating system reports for the process:
/// a folder named in the environment is not looked at.
#[test]
fn the_folder_is_never_taken_from_the_environment() {
    let folder = Folder::new();
    let own = folder.file("own");
    let story = folder.file("book").join("tides.storypnt");
    story_at(&story, "The stair gave way.");
    let empty = folder.file("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let book: PathBuf = folder.file("book");
    let mut requests = Vec::new();
    for name in ["PWD", "INIT_CWD", "STORYPNT_STORY", "CLAUDE_PROJECT_DIR"] {
        requests.push(name);
    }
    let mut command = common::storypnt();
    command
        .arg("mcp")
        .current_dir(&empty)
        .env("STORYPNT_TEST_OWN_FOLDER", &own)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in requests {
        command.env(name, &book);
    }
    let mut child = command.spawn().unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        writeln!(
            input,
            "{}",
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } })
        )
        .unwrap();
        writeln!(
            input,
            "{}",
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "outline", "arguments": {} } })
        )
        .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&output.stdout);
    let reply: Json = out
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
        .find(|reply| reply["id"] == 2)
        .unwrap();
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    assert!(text_of(&reply).contains("storypnt new"), "{reply}");
}

/// No call names a story to work on: one that tries is refused in the
/// same words whether the story it names is allowed, is there unallowed,
/// or is nowhere.
#[test]
fn a_call_naming_another_story_is_refused_the_same_way_whatever_it_names() {
    let folder = Folder::new();
    let own = folder.file("own");
    let here = folder.file("here").join("tides.storypnt");
    let allowed = folder.file("allowed").join("harbour.storypnt");
    let unallowed = folder.file("unallowed").join("bell.storypnt");
    story_at(&here, "The stair gave way.");
    story_at(&allowed, "The harbour froze over.");
    story_at(&unallowed, "The bell rang.");
    allow(&own, &here, &[Power::Content]);
    allow(&own, &allowed, &[Power::Content]);
    let nowhere = folder.file("nowhere").join("lost.storypnt");
    let calls: Vec<(&str, Json)> = [&allowed, &unallowed, &nowhere]
        .iter()
        .map(|path| ("outline", json!({ "story": path.display().to_string() })))
        .collect();
    let replies = served(&folder.file("here"), &own, &["--allow-content"], &calls);
    let said: Vec<String> = replies.iter().map(text_of).collect();
    assert!(
        replies.iter().all(|reply| reply["result"]["isError"] == true),
        "{replies:?}"
    );
    assert_eq!(said[0], said[1], "{said:?}");
    assert_eq!(said[1], said[2], "{said:?}");
    assert!(!said[0].contains("harbour") && !said[0].contains("bell"), "{said:?}");
}
