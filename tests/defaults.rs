//! Powers on by default (family convention A20): an MCP agent may change a
//! story at once and start runs with no flag and no allowance; the story's
//! text stays the person's to grant. Each spend that costs money is said
//! yes to, a budget the person set is a ceiling, and the person turns any
//! power off by name. (AGENT-027, AGENT-028, AGENT-029)

mod common;
mod standin;

use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use common::Folder;
use serde_json::{Value as Json, json};
use standin::{Standin, answer};
use storypnt::policy::{Power, StoryKey, Trust};
use storypnt::tools::{AUTHOR, Story};

/// A story at `folder/tides.storypnt` with one written scene, and the
/// scene's id.
fn story_in(folder: &Path) -> (std::path::PathBuf, String) {
    std::fs::create_dir_all(folder).unwrap();
    let path = folder.join("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story.save_prose(&event, "The stair gave way.", AUTHOR, "").unwrap();
    story.close().unwrap();
    (path, event.as_str().to_string())
}

fn key_of(path: &Path) -> StoryKey {
    let story = Story::open(path).unwrap();
    let key = StoryKey::of(&story, path).unwrap();
    drop(story);
    key
}

fn storypnt(own: &Path) -> std::process::Command {
    let mut command = common::storypnt();
    command.env("STORYPNT_TEST_OWN_FOLDER", own);
    for proxy in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        command.env_remove(proxy);
    }
    command
}

/// The `initialize` result and the replies to each call, from
/// `storypnt mcp` started in `folder` with `flags`.
fn served(folder: &Path, own: &Path, flags: &[&str], calls: &[(&str, Json)]) -> (Json, Vec<Json>) {
    let mut requests = vec![json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } } })];
    for (n, (tool, arguments)) in calls.iter().enumerate() {
        requests.push(json!({ "jsonrpc": "2.0", "id": n + 2, "method": "tools/call",
            "params": { "name": tool, "arguments": arguments } }));
    }
    let mut child = storypnt(own)
        .arg("mcp")
        .args(flags)
        .current_dir(folder)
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
    let find = |id: usize| {
        replies
            .iter()
            .find(|reply| reply["id"] == id)
            .unwrap_or_else(|| panic!("no answer {id}: {replies:?}"))
            .clone()
    };
    let started = find(1)["result"].clone();
    (started, (0..calls.len()).map(|n| find(n + 2)).collect())
}

fn instructions(started: &Json) -> String {
    started["instructions"].as_str().unwrap_or_default().to_string()
}

fn renamed(scene: &str) -> Json {
    json!({ "changes": [{ "set": scene, "field": "name", "value": "The stair breaks" }] })
}

/// A freshly registered server, with nothing set for the story: changes
/// are made at once, and the text is still withheld, the instructions
/// saying which is which. (AGENT-027)
#[test]
fn with_nothing_set_an_agent_changes_the_story_at_once_but_is_not_given_its_text() {
    let folder = Folder::new();
    let own = folder.file("own");
    let (_, event) = story_in(&folder.file("book"));
    let (started, replies) = served(
        &folder.file("book"),
        &own,
        &[],
        &[("add_proposal", renamed(&event)), ("prose", json!({ "scene": event }))],
    );
    let said = instructions(&started);
    assert!(said.contains("On here: direct, spend."), "{said}");
    assert!(
        said.contains("Withheld: content (the person grants it with --allow-content"),
        "{said}"
    );
    assert!(
        replies[0].to_string().contains(r#"\"waiting\":false"#),
        "{}",
        replies[0]
    );
    assert_eq!(replies[1]["result"]["isError"], true, "{}", replies[1]);
    assert!(!replies[1].to_string().contains("gave way"), "{}", replies[1]);
    assert!(
        replies[1].to_string().contains("needs --allow-content"),
        "{}",
        replies[1]
    );
}

/// What the person turns off, at launch or for the story, is withheld,
/// and the instructions and the refusal name it. (AGENT-028)
#[test]
fn a_power_turned_off_is_withheld_and_named() {
    let folder = Folder::new();
    let own = folder.file("own");
    let (path, event) = story_in(&folder.file("book"));
    let (started, replies) = served(
        &folder.file("book"),
        &own,
        &["--deny-direct"],
        &[("add_proposal", renamed(&event))],
    );
    assert!(replies[0].to_string().contains(r#"\"waiting\":true"#), "{}", replies[0]);
    let said = instructions(&started);
    assert!(said.contains("On here: spend."), "{said}");
    assert!(said.contains("direct (turned off by --deny-direct"), "{said}");

    // For the story, from a script: narrowing asks nothing.
    let output = storypnt(&own)
        .args(["config", "set", path.to_str().unwrap(), "--deny", "direct,spend"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("allow nothing"),
        "{output:?}"
    );
    let (started, replies) = served(
        &folder.file("book"),
        &own,
        &["--allow-direct"],
        &[
            ("add_proposal", renamed(&event)),
            ("draft_scene", json!({ "scene": event, "model": "far" })),
        ],
    );
    assert!(replies[0].to_string().contains(r#"\"waiting\":true"#), "{}", replies[0]);
    assert!(
        instructions(&started).contains("On here: none."),
        "{}",
        instructions(&started)
    );
    let refused = replies[1].to_string();
    assert!(refused.contains("needs the spend power"), "{refused}");
    assert!(refused.contains("storypnt config set STORY --allow spend"), "{refused}");

    // A pinned server starts too, withholding what the story turned off.
    let (started, _) = served(&folder.file("book"), &own, &[path.to_str().unwrap()], &[]);
    assert!(
        instructions(&started).contains("On here: none."),
        "{}",
        instructions(&started)
    );
}

/// `config set --allow` turns powers on and leaves the rest as they are;
/// `--allow none` turns every one off. (AGENT-028)
#[test]
fn allowing_content_keeps_what_is_on_by_default() {
    use storypnt::allow_cli::{Change, allow};
    let folder = Folder::new();
    let (path, _) = story_in(&folder.file("book"));
    let trust = Trust::at(folder.file("own"));
    let key = key_of(&path);
    assert_eq!(trust.allowed(&key), vec![Power::Direct, Power::Spend]);
    let (mut out, mut asked) = (Vec::new(), Vec::new());
    let mut typed = std::io::Cursor::new("tides\n");
    allow(
        &path,
        Some(Change::Allow(vec![Power::Content])),
        &trust,
        Some(&mut typed),
        &mut out,
        &mut asked,
    )
    .unwrap();
    assert_eq!(trust.allowed(&key), vec![Power::Content, Power::Direct, Power::Spend]);
    allow(&path, Some(Change::Nothing), &trust, None, &mut out, &mut asked).unwrap();
    assert_eq!(trust.allowed(&key), Vec::<Power>::new());
}

/// A model with a price, on a stand-in: no real model is called.
fn priced(own: &Path, standin: &Standin) {
    std::fs::create_dir_all(own).unwrap();
    std::fs::write(
        own.join("providers.ini"),
        format!(
            "[far]\napi = compatible\nmodel = qwen3\nurl = {}/v1\nprice_in = 3\nprice_out = 15\n",
            standin.url
        ),
    )
    .unwrap();
}

/// Spending needs no flag and no allowance, but each run that costs money
/// waits for `confirm: true`, and a budget the person set is a ceiling.
/// (AGENT-029)
#[test]
fn a_run_that_costs_money_needs_no_grant_but_is_said_yes_to() {
    let standin = Standin::start(vec![answer(&["The stair held."], "stop")]);
    let folder = Folder::new();
    let own = folder.file("own");
    priced(&own, &standin);
    let (_, event) = story_in(&folder.file("book"));
    let draft = json!({ "scene": event, "model": "far" });
    let mut confirmed = draft.clone();
    confirmed["confirm"] = json!(true);

    let (_, replies) = served(
        &folder.file("book"),
        &own,
        &["--budget", "0.000001"],
        &[("draft_scene", confirmed.clone())],
    );
    let refused = replies[0].to_string();
    assert_eq!(replies[0]["result"]["isError"], true, "{refused}");
    assert!(refused.contains("left of what --budget granted"), "{refused}");

    let (_, replies) = served(&folder.file("book"), &own, &[], &[("draft_scene", draft)]);
    let refused = replies[0].to_string();
    assert_eq!(replies[0]["result"]["isError"], true, "{refused}");
    assert!(refused.contains("call it again with confirm: true"), "{refused}");
    assert!(standin.requests().is_empty(), "a model was called before the yes");

    let (_, replies) = served(&folder.file("book"), &own, &[], &[("draft_scene", confirmed)]);
    assert_eq!(replies[0]["result"]["isError"], false, "{}", replies[0]);
    assert_eq!(standin.requests().len(), 1);
}
