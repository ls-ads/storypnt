//! The named model tasks, done by the agent's own model: prepared with
//! `model: caller`, and taken back with `submit_task` only for what the
//! story held when they were prepared. (AGENT-020, convention 13)

mod common;

mod standin;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use common::Folder;
use serde_json::{Value as Json, json};
use standin::{Reply, Standin, answer, data};
use storypnt::model::{Id, Side, Value};
use storypnt::policy::{Agent, Power, Powers, StoryKey, Trust};
use storypnt::toolbox;
use storypnt::tools::{AUTHOR, Story};

struct Book {
    folder: Folder,
    path: PathBuf,
    stair: Id,
    letter: Id,
}

impl Book {
    fn new() -> Book {
        let folder = Folder::new();
        let path = folder.file("tides.storypnt");
        let mut story = Story::create(&path).unwrap();
        let world = story.world().unwrap();
        let sheet = world.story().unwrap().id.clone();
        let kind = world.kind_of(&sheet).unwrap().id.clone();
        let premise = world.field_by_key(&kind, "premise").unwrap().id.clone();
        story
            .set_text(
                &sheet,
                &premise,
                Side::Both,
                "A keeper's daughter guards a failing lighthouse.",
            )
            .unwrap();
        let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
        let letter = story
            .add_event_near(Some(&stair), true, "Mira finds the letter")
            .unwrap();
        story
            .save_prose(&stair, "The stair gave way under her.", AUTHOR, "")
            .unwrap();
        drop(story);
        Book {
            folder,
            path,
            stair,
            letter,
        }
    }

    fn agent(&self, content: bool) -> Agent {
        let powers = Powers {
            content,
            ..Powers::default()
        };
        let mut agent = Agent::open(&self.path, Trust::at(self.folder.path().join("storypnt")), powers).unwrap();
        agent.call("claude-code");
        agent
    }
}

fn call(agent: &mut Agent, name: &str, args: Json) -> Result<Json, String> {
    toolbox::run(agent, name, &args).unwrap().map(|answer| answer.json)
}

#[test]
fn a_draft_prepared_for_the_caller_is_kept_from_its_answer_as_a_version_of_its_own() {
    let book = Book::new();
    let mut agent = book.agent(true);
    let scene = book.letter.as_str();
    let prepared = call(&mut agent, "draft_scene", json!({ "scene": scene, "model": "caller" })).unwrap();
    assert_eq!(prepared["status"], "prepared");
    assert!(prepared["scene_id"].is_string());
    assert!(prepared["prompt"].as_str().unwrap().contains("HOW TO WRITE IT"));
    assert!(prepared["context"].as_str().unwrap().contains("Mira finds the letter"));
    assert_eq!(prepared["output_schema"]["required"], json!(["text"]));
    let revision = prepared["revision"].as_str().unwrap();

    // An answer of the wrong shape is refused, and nothing is kept.
    let wrong = call(
        &mut agent,
        "submit_task",
        json!({ "scene": scene, "task": "draft_scene", "revision": revision, "model": "qwen3", "result": { "prose": "x" } }),
    );
    assert!(wrong.unwrap_err().contains("no field prose"));

    let kept = call(
        &mut agent,
        "submit_task",
        json!({ "scene": scene, "task": "draft_scene", "revision": revision, "model": "qwen3",
                "result": { "text": "The letter was under the third step." } }),
    )
    .unwrap();
    assert_eq!(kept["status"], "recorded");
    assert_eq!(kept["version"], 1);
    // The model the caller named, and the agent, are both on the version.
    let versions = call(&mut agent, "list_versions", json!({ "scene": scene })).unwrap();
    assert!(versions.to_string().contains("qwen3, from claude-code"), "{versions}");
    // And kept as three things apart: the model, the profile, the actor.
    // (Convention 13.7)
    let version = &versions["items"][0];
    assert_eq!(
        (&version["model"], &version["profile"], &version["actor"]),
        (&json!("qwen3"), &json!("caller"), &json!("claude-code")),
        "{versions}"
    );

    // The scene has moved on: the same revision is stale now.
    let again = call(
        &mut agent,
        "submit_task",
        json!({ "scene": scene, "task": "draft_scene", "revision": revision, "model": "qwen3",
                "result": { "text": "Another." } }),
    );
    assert!(again.unwrap_err().contains("prepare it again"));
}

#[test]
fn a_submitted_draft_never_takes_the_place_of_the_authors_own_words() {
    let book = Book::new();
    let mut agent = book.agent(true);
    let scene = book.stair.as_str();
    let prepared = call(&mut agent, "draft_scene", json!({ "scene": scene, "model": "caller" })).unwrap();
    let kept = call(
        &mut agent,
        "submit_task",
        json!({ "scene": scene, "task": "draft_scene", "revision": prepared["revision"], "model": "qwen3",
                "result": { "text": "The stair broke." } }),
    )
    .unwrap();
    assert_eq!(kept["current"], false, "{kept}");
    let prose = call(&mut agent, "prose", json!({ "scene": scene })).unwrap();
    assert!(prose["text"].as_str().unwrap().contains("gave way under her"));
}

#[test]
fn a_reading_and_what_the_prose_adds_are_kept_as_storypnts_own_models_would_be() {
    let book = Book::new();
    let mut agent = book.agent(true);
    let scene = book.stair.as_str();

    let check = call(&mut agent, "check_scene", json!({ "scene": scene, "model": "caller" })).unwrap();
    assert!(check["context"].as_str().unwrap().contains("THE PROSE"));
    call(
        &mut agent,
        "submit_task",
        json!({ "scene": scene, "task": "check_scene", "revision": check["revision"], "model": "qwen3",
                "result": { "violence": 1, "sex": 0, "against": [{ "words": "under her", "record": "Mira is not there" }] } }),
    )
    .unwrap();
    let found = call(&mut agent, "check", json!({ "scene": scene })).unwrap();
    assert!(found.to_string().contains("Mira is not there"), "{found}");

    let extract = call(&mut agent, "extract", json!({ "scene": scene, "model": "caller" })).unwrap();
    let offered = call(
        &mut agent,
        "submit_task",
        json!({ "scene": scene, "task": "extract", "revision": extract["revision"], "model": "qwen3",
                "result": { "changes": [{ "add": "place", "name": "The lighthouse" }] } }),
    )
    .unwrap();
    assert_eq!(offered["offered"], 1);
    let waiting = call(&mut agent, "list_proposals", json!({})).unwrap();
    assert!(waiting.to_string().contains("qwen3, from claude-code"), "{waiting}");
    // The three fields, kept apart: who asked, the model, the profile.
    // (AGENT-020)
    let offer = &waiting["items"][0];
    assert_eq!(
        (&offer["actor"], &offer["model"], &offer["profile"]),
        (&json!("claude-code"), &json!("qwen3"), &json!("caller")),
        "{offer}"
    );
    let story = Story::open(&book.path).unwrap();
    let reading = story
        .runs()
        .unwrap()
        .into_iter()
        .find(|run| run.scope == "check_scene")
        .unwrap();
    assert_eq!(
        (
            reading.actor.as_str(),
            reading.model_id.as_str(),
            reading.model.as_str()
        ),
        ("claude-code", "qwen3", "caller")
    );
}

#[test]
fn a_starting_state_from_the_premise_waits_in_review() {
    let book = Book::new();
    let mut agent = book.agent(true);
    let prepared = call(&mut agent, "world_from_premise", json!({ "model": "caller" })).unwrap();
    assert!(prepared["story_id"].is_string());
    assert!(prepared["context"].as_str().unwrap().contains("failing lighthouse"));
    let offered = call(
        &mut agent,
        "submit_task",
        json!({ "task": "world_from_premise", "revision": prepared["revision"], "model": "qwen3",
                "result": { "changes": [{ "add": "character", "name": "Mira" }, { "add": "place", "name": "The light" }] } }),
    )
    .unwrap();
    assert_eq!(offered["status"], "recorded");
    assert_eq!(offered["offered"], 2);
}

#[test]
fn without_the_content_power_a_task_is_refused_but_the_tasks_are_listed() {
    let book = Book::new();
    let mut agent = book.agent(false);
    let refused = call(
        &mut agent,
        "draft_scene",
        json!({ "scene": book.stair.as_str(), "model": "caller" }),
    );
    assert_eq!(
        refused.unwrap_err(),
        "draft_scene needs --allow-content, which the person grants when starting storypnt mcp and allows for this \
         story with storypnt config set"
    );
    let listed = call(&mut agent, "list_tasks", json!({})).unwrap();
    assert_eq!(listed["items"].as_array().unwrap().len(), 5);
    let shown = call(&mut agent, "show_task", json!({ "task": "check_scene" })).unwrap();
    assert_eq!(
        shown["output_schema"]["required"],
        json!(["violence", "sex", "against"])
    );
    assert!(call(&mut agent, "show_task", json!({ "task": "say_anything" })).is_err());
}

#[test]
fn without_the_spend_power_a_task_is_not_sent_to_a_profile() {
    let book = Book::new();
    let mut agent = book.agent(true);
    let refused = call(
        &mut agent,
        "draft_scene",
        json!({ "scene": book.stair.as_str(), "model": "local" }),
    );
    assert_eq!(
        refused.unwrap_err(),
        "draft_scene needs the spend power, which the person turned off for this server (--deny-spend) or for this \
         story; they turn it on again, at a terminal, with: storypnt config set STORY --allow spend"
    );
}

// ---- on a profile, against a stand-in vendor on this machine ----

/// The book, with `providers.ini` holding one model on the stand-in.
fn bench(standin: &Standin) -> Book {
    bench_for(Book::new(), standin)
}

fn bench_for(book: Book, standin: &Standin) -> Book {
    let config = book.folder.path().join("storypnt");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("providers.ini"),
        format!(
            "[local]\napi = compatible\nmodel = llama3.3\nurl = {}/v1\n",
            standin.url
        ),
    )
    .unwrap();
    book
}

fn storypnt(book: &Book, args: &[&str]) -> Command {
    let mut command = common::storypnt();
    command
        .args(args)
        .env("APPDATA", book.folder.path())
        .env("XDG_CONFIG_HOME", book.folder.path())
        .env("STORYPNT_TEST_OWN_FOLDER", book.folder.path().join("storypnt"))
        .stdin(Stdio::null());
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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

#[test]
fn on_the_command_line_a_task_sent_to_a_model_waits_for_a_yes() {
    let standin = Standin::start(vec![answer(&["The letter was under the step."], "stop")]);
    let book = bench(&standin);
    let path = book.path.to_str().unwrap();
    let scene = book.letter.as_str();

    let unasked = storypnt(&book, &["scene", "draft", path, scene, "--model", "local"])
        .output()
        .unwrap();
    assert!(!unasked.status.success());
    assert!(text(&unasked.stderr).contains("add --yes"), "{}", text(&unasked.stderr));
    assert!(standin.requests().iter().all(|seen| seen.method != "POST"));
    // Left out, the model is the default one, as run's is.
    let defaulted = storypnt(&book, &["scene", "draft", path, scene]).output().unwrap();
    assert!(text(&defaulted.stderr).contains("local"), "{}", text(&defaulted.stderr));
    assert!(
        text(&defaulted.stderr).contains("add --yes"),
        "{}",
        text(&defaulted.stderr)
    );

    let done = storypnt(
        &book,
        &["--json", "scene", "draft", path, scene, "--model", "local", "--yes"],
    )
    .output()
    .unwrap();
    assert!(done.status.success(), "{}", text(&done.stderr));
    let answer: Json = serde_json::from_str(text(&done.stdout).trim()).unwrap();
    assert_eq!(answer["status"], "recorded", "{answer}");
    assert_eq!(answer["scene_id"], scene);
    assert!(answer["version_id"].is_string());
    let mut story = Story::open(&book.path).unwrap();
    let (version, prose) = story.prose(&book.letter).unwrap().unwrap();
    assert_eq!(prose, "The letter was under the step.");
    assert_eq!(version.writer, "model");
}

#[test]
fn over_mcp_a_task_on_a_profile_spends_within_the_grant_and_says_only_ids_without_content() {
    let standin = Standin::start(vec![answer(&["The letter was under the step."], "stop")]);
    let book = bench(&standin);
    let story = Story::open(&book.path).unwrap();
    let key = StoryKey::of(&story, &book.path).unwrap();
    drop(story);
    Trust::at(book.folder.path().join("storypnt"))
        .set(&key, &[Power::Spend])
        .unwrap();

    let requests = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "draft_scene", "arguments": { "scene": book.letter.as_str(), "model": "local" } } }),
    ];
    let mut child = storypnt(
        &book,
        &["mcp", book.path.to_str().unwrap(), "--allow-spend", "--budget", "1"],
    )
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
    assert!(output.status.success(), "{}", text(&output.stderr));
    let reply: Json = text(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
        .find(|reply| reply["id"] == 2)
        .unwrap();
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let answer: Json = serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(answer["status"], "recorded", "{answer}");
    assert!(answer["run_id"].is_number());
    // Without the content power: ids, counts and storypnt's own words only.
    assert_eq!(answer["note"], json!(null), "{answer}");
    assert!(!answer.to_string().contains("under the step"), "{answer}");

    // The run and its version keep the model, the profile and the actor
    // apart. (Convention 13.7)
    let mut story = Story::open(&book.path).unwrap();
    let run = story.runs().unwrap().remove(0);
    assert_eq!((run.model.as_str(), run.actor.as_str()), ("local", "mcp:tester"));
    assert!(!run.model_id.is_empty());
    let (version, _) = story.prose(&book.letter).unwrap().unwrap();
    assert_eq!(
        (version.model.as_str(), version.profile.as_str(), version.actor.as_str()),
        (run.model_id.as_str(), "local", "mcp:tester")
    );
}

/// The scene id a prepared book gives its first written scene.
fn first_scene_in(context: &str) -> String {
    let (_, rest) = context.split_once("## SCENE ").unwrap();
    rest.split_whitespace().next().unwrap().to_string()
}

#[test]
fn the_whole_book_read_for_contradictions_is_kept_beside_the_checks_findings() {
    let book = Book::new();
    let mut agent = book.agent(true);
    let prepared = call(&mut agent, "find_inconsistencies", json!({ "model": "caller" })).unwrap();
    assert_eq!(prepared["status"], "prepared");
    assert!(prepared["story_id"].is_string());
    let context = prepared["context"].as_str().unwrap();
    assert!(context.contains("The stair gave way under her."), "{context}");
    assert_eq!(prepared["output_schema"]["required"], json!(["inconsistencies"]));
    let revision = prepared["revision"].as_str().unwrap().to_string();
    let scene = first_scene_in(context);

    // A scene the book does not have is left out; one it has is kept.
    let kept = call(
        &mut agent,
        "submit_task",
        json!({ "task": "find_inconsistencies", "revision": revision, "model": "qwen3", "result": {
            "inconsistencies": [
                { "scene": scene, "words": "The stair gave way", "against": "the stair was mended in chapter one" },
                { "scene": "no-such-scene", "words": "x", "against": "y" },
            ] } }),
    )
    .unwrap();
    assert_eq!(kept["status"], "recorded", "{kept}");
    assert_eq!(kept["places"], 1);
    let checked = call(&mut agent, "check", json!({ "scene": book.stair.as_str() })).unwrap();
    let said = checked.to_string();
    assert!(said.contains("the stair was mended in chapter one"), "{said}");
    assert!(said.contains("qwen3, from claude-code"), "{said}");

    // The book has moved on: the same revision is stale now.
    let mut story = Story::open(&book.path).unwrap();
    story
        .save_prose(&book.letter, "Mira found the letter.", AUTHOR, "")
        .unwrap();
    drop(story);
    let stale = call(
        &mut agent,
        "submit_task",
        json!({ "task": "find_inconsistencies", "revision": revision, "model": "qwen3",
                "result": { "inconsistencies": [] } }),
    );
    assert!(stale.unwrap_err().contains("prepare it again"));
}

/// Reading the book for contradictions is sent the plan and the records,
/// not the prose alone: an event no scene has told yet, and what a
/// character's sheet says. What it finds is listed by `storypnt check`
/// under the model's own heading, not among what the rules found, and the
/// command still exits as if nothing were found. (CHECK-012)
#[test]
fn contradictions_are_read_against_the_plan_and_records_and_listed_apart_from_the_rules() {
    let book = Book::new();
    {
        let mut story = Story::open(&book.path).unwrap();
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let notes = world.field_by_key(&character, "notes").unwrap().id.clone();
        let mira = story.add_object(&character, "Mira").unwrap();
        story
            .set_text(&mira, &notes, Side::Both, "has not climbed a stair since the fever")
            .unwrap();
    }
    let path = book.path.to_str().unwrap();
    // Before any reading, the rules find nothing and the status is clean.
    let before = storypnt(&book, &["check", path]).output().unwrap();
    assert!(before.status.success(), "{}", text(&before.stdout));
    assert!(
        !text(&before.stdout).contains("Read by a model"),
        "{}",
        text(&before.stdout)
    );

    let mut agent = book.agent(true);
    let prepared = call(&mut agent, "find_inconsistencies", json!({ "model": "caller" })).unwrap();
    // The records come with the prompt, which every reading shares; the
    // prose in the context.
    let prompt = prepared["prompt"].as_str().unwrap();
    let (_, records) = prompt
        .split_once("# THE RECORDS")
        .unwrap_or_else(|| panic!("no records: {prompt}"));
    assert!(records.contains("Mira finds the letter"), "{prompt}");
    assert!(records.contains("has not climbed a stair since the fever"), "{prompt}");
    let context = prepared["context"].as_str().unwrap();
    assert!(context.contains("The stair gave way under her."), "{context}");
    let scene = first_scene_in(context);
    call(
        &mut agent,
        "submit_task",
        json!({ "task": "find_inconsistencies", "revision": prepared["revision"], "model": "qwen3", "result": {
            "inconsistencies": [
                { "scene": scene, "words": "The stair gave way under her", "against": "Mira keeps off stairs" },
            ] } }),
    )
    .unwrap();
    drop(agent);

    let after = storypnt(&book, &["check", path]).output().unwrap();
    let report = text(&after.stdout);
    let (rules, read) = report
        .split_once("Read by a model, apart from the checks:")
        .unwrap_or_else(|| panic!("no model's reading: {report}"));
    assert!(rules.contains("Nothing found."), "{report}");
    assert!(!rules.contains("Mira keeps off stairs"), "{report}");
    assert!(
        read.contains("- against the book: \"The stair gave way under her\": Mira keeps off stairs"),
        "{report}"
    );
    assert!(after.status.success(), "{report}");
}

#[test]
fn a_book_with_no_prose_has_nothing_to_read_for_contradictions() {
    let folder = Folder::new();
    let path = folder.file("empty.storypnt");
    Story::create(&path).unwrap().close().unwrap();
    let mut agent = Agent::open(
        &path,
        Trust::at(folder.file("state")),
        Powers {
            content: true,
            ..Powers::default()
        },
    )
    .unwrap();
    let refused = call(&mut agent, "find_inconsistencies", json!({ "model": "caller" }));
    assert!(refused.unwrap_err().contains("no scene has any yet"));
}

#[test]
fn on_the_command_line_a_model_reads_the_book_for_contradictions_after_a_yes() {
    let book = Book::new();
    let mut agent = book.agent(true);
    let prepared = call(&mut agent, "find_inconsistencies", json!({ "model": "caller" })).unwrap();
    let scene = first_scene_in(prepared["context"].as_str().unwrap());
    drop(agent);
    let found = json!({ "inconsistencies": [
        { "scene": scene, "words": "The stair gave way", "against": "the stair is stone" } ] });
    let standin = Standin::start(vec![answer(&[&found.to_string()], "stop")]);
    let book = bench_for(book, &standin);
    let path = book.path.to_str().unwrap();
    let done = storypnt(
        &book,
        &["--json", "find-inconsistencies", path, "--model", "local", "--yes"],
    )
    .output()
    .unwrap();
    assert!(done.status.success(), "{}", text(&done.stderr));
    let answer: Json = serde_json::from_str(text(&done.stdout).trim()).unwrap();
    assert_eq!(answer["status"], "recorded", "{answer}");
    let checked = storypnt(&book, &["check", path]).output().unwrap();
    assert!(
        text(&checked.stdout).contains("the stair is stone"),
        "{}",
        text(&checked.stdout)
    );
}

#[test]
fn a_scene_task_with_no_scene_runs_over_the_books_scenes_a_page_at_a_time() {
    let book = Book::new();
    let mut agent = book.agent(true);

    // Every scene, a page at a time, each with its own status.
    let first = call(&mut agent, "draft_scene", json!({ "model": "caller", "limit": 1 })).unwrap();
    assert_eq!(first["status"], "prepared");
    assert_eq!(first["count"], 2);
    assert_eq!(first["items"].as_array().unwrap().len(), 1);
    let cursor = first["next_cursor"].as_str().unwrap().to_string();
    // What every scene shares of the prompt comes once, at the top.
    assert!(first["prompt"].as_str().unwrap().contains("HOW TO WRITE IT"));
    assert!(first["items"][0].get("prompt").is_none());
    let second = call(
        &mut agent,
        "draft_scene",
        json!({ "model": "caller", "limit": 1, "cursor": cursor }),
    )
    .unwrap();
    assert_eq!(second["next_cursor"], json!(null));

    // Only what still needs drafting: the letter, which has no prose.
    let pending = call(&mut agent, "draft_scene", json!({ "model": "caller", "pending": true })).unwrap();
    let items = pending["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{pending}");
    let letter = items[0]["scene_id"].as_str().unwrap().to_string();
    let revision = items[0]["revision"].as_str().unwrap().to_string();
    let kept = call(
        &mut agent,
        "submit_task",
        json!({ "scene": letter, "task": "draft_scene", "revision": revision, "model": "qwen3",
                "result": { "text": "Mira found the letter." } }),
    )
    .unwrap();
    assert_eq!(kept["status"], "recorded");
    let none = call(&mut agent, "draft_scene", json!({ "model": "caller", "pending": true })).unwrap();
    assert_eq!(none["count"], 0, "{none}");

    // A reading of a scene with no prose is refused in its own item, and
    // the rest are prepared.
    let mut story = Story::open(&book.path).unwrap();
    let third = story
        .add_event_near(Some(&book.letter), true, "The lamp is lit")
        .unwrap();
    drop(story);
    let checks = call(&mut agent, "check_scene", json!({ "model": "caller" })).unwrap();
    let statuses: Vec<&str> = checks["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["prepared", "prepared", "refused"], "{checks}");
    let _ = third;
}

/// A manuscript brought in is the author's prose with no records yet:
/// extract, with no scene named, is prepared for each of its scenes, and
/// what comes back waits in Review. (OUT-013)
#[test]
fn an_imported_manuscript_is_read_for_its_records_scene_by_scene() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let book = storypnt::manuscript::read(
        "# Low Water\n\nMira climbed the stair.\n\n* * *\n\nThe lamp went out.\n",
        true,
    );
    storypnt::manuscript::bring_in(&mut story, &book).unwrap();
    drop(story);
    let mut agent = Agent::open(
        &path,
        Trust::at(folder.file("state")),
        Powers {
            content: true,
            ..Powers::default()
        },
    )
    .unwrap();
    agent.call("claude-code");

    let prepared = call(&mut agent, "extract", json!({ "model": "caller" })).unwrap();
    let items = prepared["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{prepared}");
    assert!(items.iter().all(|item| item["status"] == "prepared"), "{prepared}");
    let first = &items[0];
    assert!(
        first["context"].as_str().unwrap().contains("Mira climbed the stair."),
        "{first}"
    );

    let kept = call(
        &mut agent,
        "submit_task",
        json!({ "scene": first["scene_id"], "task": "extract", "revision": first["revision"], "model": "qwen3",
                "result": { "changes": [{ "add": "character", "name": "Mira" }] } }),
    );
    let kept = kept.unwrap();
    assert_eq!(kept["status"], "recorded", "{kept}");
    let waiting = call(&mut agent, "list_proposals", json!({})).unwrap();
    assert!(waiting.to_string().contains("Mira"), "{waiting}");
}

#[test]
fn on_the_command_line_a_batch_goes_to_a_model_after_a_yes() {
    let standin = Standin::start(vec![answer(&["The letter was under the step."], "stop")]);
    let book = bench(&standin);
    let path = book.path.to_str().unwrap();
    let done = storypnt(
        &book,
        &[
            "--json",
            "scene",
            "draft",
            path,
            "--pending",
            "--model",
            "local",
            "--yes",
        ],
    )
    .output()
    .unwrap();
    assert!(done.status.success(), "{}", text(&done.stderr));
    let answer: Json = serde_json::from_str(text(&done.stdout).trim()).unwrap();
    assert_eq!(answer["status"], "recorded", "{answer}");
    let items = answer["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{answer}");
    assert_eq!(items[0]["status"], "recorded", "{answer}");
    assert!(items[0]["version_id"].is_string());
    let mut story = Story::open(&book.path).unwrap();
    let (_, prose) = story.prose(&book.letter).unwrap().unwrap();
    assert_eq!(prose, "The letter was under the step.");
}

/// One tool call over MCP with the spend power, allowed for the story.
fn over_mcp_with_spend(book: &Book, tool: &str, arguments: Json) -> Json {
    over_mcp_spending(book, &["--budget", "1"], tool, arguments)
}

/// One tool call over MCP with the spend power, under `budget`.
fn over_mcp_spending(book: &Book, budget: &[&str], tool: &str, arguments: Json) -> Json {
    let story = Story::open(&book.path).unwrap();
    let key = StoryKey::of(&story, &book.path).unwrap();
    drop(story);
    Trust::at(book.folder.path().join("storypnt"))
        .set(&key, &[Power::Spend])
        .unwrap();
    let requests = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": tool, "arguments": arguments } }),
    ];
    let mut launch = vec!["mcp", book.path.to_str().unwrap(), "--allow-spend"];
    launch.extend(budget);
    let mut child = storypnt(book, &launch)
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
    text(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
        .find(|reply| reply["id"] == 2)
        .unwrap()
}

/// An agent is not told the machine's set-up: not the variable a key is
/// kept in, nor where providers.ini is. (SAFE-017)
#[test]
fn an_agent_is_not_told_where_the_keys_are_kept() {
    let book = Book::new();
    let config = book.folder.path().join("storypnt");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("providers.ini"),
        "[hosted]\napi = compatible\nmodel = m\nurl = http://127.0.0.1:9/v1\nkey_env = STORYPNT_TEST_NEVER_SET\n",
    )
    .unwrap();
    let reply = over_mcp_with_spend(
        &book,
        "draft_scene",
        json!({ "scene": book.letter.as_str(), "model": "hosted" }),
    );
    let said = reply.to_string();
    assert_eq!(reply["result"]["isError"], true, "{said}");
    for kept in ["STORYPNT_TEST_NEVER_SET", "providers.ini", "127.0.0.1"] {
        assert!(!said.contains(kept), "{kept} in {said}");
    }
}

/// For a model with no price the budget in tokens counts, not dollars:
/// within it, the task is sent; past it, refused.
/// (SAFE-015)
#[test]
fn an_unpriced_model_is_held_by_the_budget_in_tokens() {
    let standin = Standin::start(vec![answer(&["The letter was under the step."], "stop")]);
    let book = bench(&standin);
    let scene = book.letter.as_str();
    let refused = over_mcp_spending(
        &book,
        &["--budget-tokens", "10"],
        "draft_scene",
        json!({ "scene": scene, "model": "local" }),
    );
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert!(standin.requests().iter().all(|seen| seen.method != "POST"));
    // A hosted model with no known price cannot be held by a budget in
    // dollars alone: it needs one in tokens. (The address never resolves,
    // and nothing is sent.)
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str("\n[unpriced]\napi = compatible\nmodel = mystery-1\nurl = https://models.invalid/v1\n");
    std::fs::write(&config, ini).unwrap();
    let refused = over_mcp_spending(
        &book,
        &["--budget", "5"],
        "draft_scene",
        json!({ "scene": scene, "model": "unpriced" }),
    );
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert!(refused.to_string().contains("--budget-tokens"), "{refused}");
    assert!(standin.requests().iter().all(|seen| seen.method != "POST"));
    let sent = over_mcp_spending(
        &book,
        &["--budget-tokens", "100000"],
        "draft_scene",
        json!({ "scene": scene, "model": "local" }),
    );
    let answer: Json = serde_json::from_str(sent["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(answer["status"], "recorded", "{answer}");
}

/// A scene whose content level sends it to one of the author's models
/// only is never prepared for the caller's model, alone or in a batch.
/// (AGENT-021, convention 13.12)
#[test]
fn a_scene_set_up_for_another_model_is_not_prepared_for_the_caller() {
    let standin = Standin::start(Vec::new());
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str(&format!(
        "\n[other]\napi = compatible\nmodel = qwen3\nurl = {}/v1\nabove = sex 2\n",
        standin.url
    ));
    std::fs::write(&config, ini).unwrap();
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    story
        .set_value(&book.letter, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    drop(story);
    let path = book.path.to_str().unwrap();

    let refused = storypnt(
        &book,
        &["scene", "draft", path, book.letter.as_str(), "--model", "caller"],
    )
    .output()
    .unwrap();
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("goes only to the author's model other"),
        "{}",
        text(&refused.stderr)
    );

    let batch = storypnt(&book, &["--json", "scene", "draft", path, "--model", "caller"])
        .output()
        .unwrap();
    let answer: Json = serde_json::from_str(text(&batch.stdout).trim()).unwrap();
    let statuses: Vec<&str> = answer["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["prepared", "refused"], "{answer}");
}

/// A scene is read a page of paragraphs at a time, and a read may start
/// at a known paragraph and go on by cursor. (AGENT-021, convention 13.13)
#[test]
fn a_long_scene_is_read_a_page_of_paragraphs_at_a_time() {
    let book = Book::new();
    let mut story = Story::open(&book.path).unwrap();
    story
        .save_prose(&book.stair, "One.\n\nTwo.\n\nThree.", AUTHOR, "")
        .unwrap();
    drop(story);
    let mut agent = book.agent(true);
    let scene = book.stair.as_str();
    let whole = call(&mut agent, "prose", json!({ "scene": scene })).unwrap();
    assert_eq!(whole["paragraphs"], 3);
    assert_eq!(whole["next_cursor"], json!(null));
    let answer = toolbox::run(&mut agent, "prose", &json!({ "scene": scene, "offset": 1, "limit": 1 }))
        .unwrap()
        .unwrap();
    assert!(answer.text.contains("Two.") && !answer.text.contains("One.") && !answer.text.contains("Three."));
    let cursor = answer.json["next_cursor"].as_str().unwrap().to_string();
    let rest = toolbox::run(&mut agent, "prose", &json!({ "scene": scene, "cursor": cursor }))
        .unwrap()
        .unwrap();
    assert!(rest.text.contains("Three.") && !rest.text.contains("Two."));
    let both = call(
        &mut agent,
        "prose",
        json!({ "scene": scene, "cursor": cursor, "offset": 1 }),
    );
    assert!(both.unwrap_err().contains("not both"));
}

/// With content granted too, a run that failed on the machine's set-up
/// tells the agent only that it failed, in the task's answer and in the
/// outline: not the address it could not reach. (SAFE-017)
#[test]
fn with_content_an_agent_is_told_a_call_failed_but_not_the_machines_set_up() {
    let book = Book::new();
    let config = book.folder.path().join("storypnt");
    std::fs::create_dir_all(&config).unwrap();
    // Nothing listens on port 9 of this machine.
    std::fs::write(
        config.join("providers.ini"),
        "[local]\napi = compatible\nmodel = m\nurl = http://127.0.0.1:9/v1\n",
    )
    .unwrap();
    let story = Story::open(&book.path).unwrap();
    let key = StoryKey::of(&story, &book.path).unwrap();
    drop(story);
    Trust::at(book.folder.path().join("storypnt"))
        .set(&key, &[Power::Spend, Power::Content])
        .unwrap();
    let requests = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "draft_scene",
            "arguments": { "scene": book.letter.as_str(), "model": "local" } } }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "outline", "arguments": {} } }),
    ];
    let launch = [
        "mcp",
        book.path.to_str().unwrap(),
        "--allow-spend",
        "--allow-content",
        "--budget",
        "1",
    ];
    let mut child = storypnt(&book, &launch)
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
    let replies: Vec<Json> = text(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
        .collect();
    let drafted = replies.iter().find(|reply| reply["id"] == 2).unwrap().to_string();
    let outline = replies.iter().find(|reply| reply["id"] == 3).unwrap().to_string();
    assert!(drafted.contains("failed"), "{drafted}");
    assert!(outline.contains("the call to the model failed"), "{outline}");
    for said in [&drafted, &outline] {
        assert!(!said.contains("127.0.0.1"), "{said}");
    }
}

/// Several tool calls over one MCP connection with the spend power, under
/// `budget`: each reply in turn.
fn over_one_connection(book: &Book, budget: &[&str], calls: &[(&str, Json)]) -> Vec<Json> {
    let mut flags = vec!["--allow-spend"];
    flags.extend(budget);
    over_one_connection_with(book, &[Power::Spend], &flags, calls)
}

/// Several tool calls over one MCP connection, the story allowing
/// `powers` and the server started with `flags`.
fn over_one_connection_with(book: &Book, powers: &[Power], flags: &[&str], calls: &[(&str, Json)]) -> Vec<Json> {
    over_one_connection_from(book, None, powers, flags, calls)
}

/// The same, the server started with `STORYPNT_HOME` set to `home`.
fn over_one_connection_from(
    book: &Book,
    home: Option<&std::path::Path>,
    powers: &[Power],
    flags: &[&str],
    calls: &[(&str, Json)],
) -> Vec<Json> {
    let story = Story::open(&book.path).unwrap();
    let key = StoryKey::of(&story, &book.path).unwrap();
    drop(story);
    Trust::at(book.folder.path().join("storypnt"))
        .set(&key, powers)
        .unwrap();
    let mut requests = vec![json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } } })];
    for (n, (tool, arguments)) in calls.iter().enumerate() {
        requests.push(json!({ "jsonrpc": "2.0", "id": n + 2, "method": "tools/call",
            "params": { "name": tool, "arguments": arguments } }));
    }
    let mut launch = vec!["mcp", book.path.to_str().unwrap()];
    launch.extend(flags);
    let mut command = storypnt(book, &launch);
    if let Some(home) = home {
        command.env("STORYPNT_HOME", home);
    }
    let mut child = command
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
    let replies: Vec<Json> = text(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str::<Json>(line).unwrap())
        .collect();
    (0..calls.len())
        .map(|n| replies.iter().find(|reply| reply["id"] == n + 2).unwrap().clone())
        .collect()
}

/// A budget granted to a connection is for all it does: what one run
/// spent is gone for the next, and a run estimated at more than is left is
/// refused, saying what was spent. (SAFE-015)
#[test]
fn a_budget_is_for_the_whole_connection_not_each_run() {
    let standin = Standin::start(vec![answer(&["The stair held."], "stop")]);
    let book = bench(&standin);
    let scene = book.letter.as_str().to_string();
    let draft = json!({ "scene": scene, "model": "local" });
    // What one draft is estimated at, from its refusal.
    let refused = over_mcp_spending(&book, &["--budget-tokens", "1"], "draft_scene", draft.clone());
    let said = refused.to_string();
    let estimate: u64 = said
        .split("estimated at ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("{said}"));
    // The stand-in says each answer took 1500 tokens: room for one draft,
    // and not for a second.
    let budget = (estimate + 1499).to_string();
    let replies = over_one_connection(
        &book,
        &["--budget-tokens", &budget],
        &[("draft_scene", draft.clone()), ("draft_scene", draft)],
    );
    let first: Json = serde_json::from_str(replies[0]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(first["status"], "recorded", "{first}");
    let second = replies[1].to_string();
    assert_eq!(replies[1]["result"]["isError"], true, "{second}");
    assert!(
        second.contains("left of what --budget-tokens granted this connection (1500 spent)"),
        "{second}"
    );
}

/// What a task sent to one of the author's own profiles offers is kept
/// with the three apart, as the caller's is: the agent that asked, the
/// model as it reported itself, and the profile. (AGENT-020)
#[test]
fn a_task_on_the_authors_profile_keeps_who_asked_the_model_and_the_profile_apart() {
    let standin = Standin::start(vec![answer(
        &[r#"{"changes": [{"add": "place", "name": "The quay"}]}"#],
        "stop",
    )]);
    let book = bench(&standin);
    let offered = over_mcp_spending(
        &book,
        &["--budget-tokens", "100000"],
        "extract",
        json!({ "scene": book.stair.as_str(), "model": "local" }),
    );
    assert_eq!(offered["result"]["isError"], false, "{offered}");
    let mut story = Story::open(&book.path).unwrap();
    let proposals = story.proposals().unwrap();
    let by = &proposals.last().unwrap_or_else(|| panic!("{offered}")).by;
    assert_eq!(
        (by.actor.as_str(), by.model.as_str(), by.profile.as_str()),
        ("mcp:tester", "llama3.3", "local"),
        "{by:?}"
    );
    // And the scene it read, which keeps it from agents should that scene
    // go only to the author's model. (13.12)
    let world = story.world().unwrap();
    assert!(world.is_kind(&Id::new(&by.scene), "scene"), "{by:?}");
}

/// A run that fails after its ask went out still spent what it sent, and
/// that is gone from the connection's budget. (SAFE-015)
#[test]
fn a_run_that_fails_still_spends_what_it_sent() {
    let cut = Reply::Stream(vec![data(
        &json!({"id": "c1", "choices": [{"index": 0, "delta": {"content": "The stair"}, "finish_reason": null}]})
            .to_string(),
    )]);
    let standin = Standin::start(vec![cut]);
    let book = bench(&standin);
    let draft = json!({ "scene": book.letter.as_str(), "model": "local" });
    let refused = over_mcp_spending(&book, &["--budget-tokens", "1"], "draft_scene", draft.clone());
    let said = refused.to_string();
    let estimate: u64 = said
        .split("estimated at ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("{said}"));
    let budget = (estimate + 1).to_string();
    let replies = over_one_connection(
        &book,
        &["--budget-tokens", &budget],
        &[("draft_scene", draft.clone()), ("draft_scene", draft)],
    );
    let first = replies[0].to_string();
    assert!(first.contains("failed"), "{first}");
    let second = replies[1].to_string();
    assert_eq!(replies[1]["result"]["isError"], true, "{second}");
    let spent: u64 = second
        .split("granted this connection (")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("{second}"));
    assert!(spent > 0, "{second}");
}

/// A scene sent only to one of the author's models reaches no agent by any
/// path, content granted or not: not by brief, not by prose, not in the
/// book read whole for the caller's model; and an answer for it is not
/// taken. (AGENT-021, convention 13.12)
#[test]
fn a_routed_scene_reaches_no_agent_by_any_path() {
    let standin = Standin::start(Vec::new());
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str(&format!(
        "\n[other]\napi = compatible\nmodel = qwen3\nurl = {}/v1\nabove = sex 2\n",
        standin.url
    ));
    std::fs::write(&config, ini).unwrap();
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    story
        .set_value(&book.letter, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    story
        .save_prose(&book.letter, "Kept for the author's own model.", AUTHOR, "")
        .unwrap();
    drop(story);
    let letter = book.letter.as_str();
    let replies = over_one_connection_with(
        &book,
        &[Power::Content],
        &["--allow-content"],
        &[
            ("brief", json!({ "scene": letter })),
            ("prose", json!({ "scene": letter })),
            ("find_inconsistencies", json!({ "model": "caller" })),
            (
                "submit_task",
                json!({ "task": "draft_scene", "scene": letter, "model": "caller",
                "revision": "r", "result": { "prose": "Taken anyway." } }),
            ),
            ("brief", json!({ "scene": book.stair.as_str() })),
        ],
    );
    for reply in &replies[..2] {
        let said = reply.to_string();
        assert_eq!(reply["result"]["isError"], true, "{said}");
        assert!(said.contains("goes only to the author's model other"), "{said}");
    }
    let whole = replies[2].to_string();
    assert!(!whole.contains("Kept for the author"), "{whole}");
    let answer: Json = serde_json::from_str(replies[2]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(answer["left_out"].as_array().map(Vec::len), Some(1), "{answer}");
    let submitted = replies[3].to_string();
    assert_eq!(replies[3]["result"]["isError"], true, "{submitted}");
    assert!(
        submitted.contains("goes only to the author's model other"),
        "{submitted}"
    );
    assert_ne!(replies[4]["result"]["isError"], true, "{}", replies[4]);
}

/// Nothing made of a routed scene reaches an agent either: not its last
/// words in the next scene's brief or context, not its findings in
/// `check`, not what a model read in it offered in Review, and not its
/// plan through `show` or `events`. (13.12, AGENT-021)
#[test]
fn nothing_made_of_a_routed_scene_reaches_an_agent() {
    let standin = Standin::start(Vec::new());
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str(&format!(
        "\n[other]\napi = compatible\nmodel = qwen3\nurl = {}/v1\nabove = sex 2\n",
        standin.url
    ));
    std::fs::write(&config, ini).unwrap();
    // The stair, which has the author's prose, goes to their model only.
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    story
        .set_value(&book.stair, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    drop(story);
    // What a model read in the stair, offered in Review.
    let conn = rusqlite::Connection::open(&book.path).unwrap();
    conn.execute_batch(&format!(
        "INSERT INTO proposal (id, at, who, label, state, actor, model, profile, scene)
         VALUES ('aaaabbbbccccdddd', 0, 'other, from the drafts', 'in \"The stair gives way\"', 'waiting',
                 '', 'qwen3', 'other', '{}');
         INSERT INTO proposal_edit (proposal_seq, n, what, object_id, field_id)
         SELECT seq, 1, 'add', 'p-new', (SELECT id FROM kind WHERE key = 'place') FROM proposal;
         -- An agent's change to the stair's own event, asked for before
         -- the stair was routed: it follows the routing as it is now.
         INSERT INTO proposal (id, at, who, label, state, actor, model, profile, scene)
         VALUES ('eeeeffff00001111', 0, 'mcp:other', 'retitle', 'waiting', 'mcp:other', '', '', '');
         INSERT INTO proposal_edit (proposal_seq, n, what, object_id, field_id)
         SELECT seq, 1, 'set', '{stair}', '{sex}' FROM proposal WHERE id = 'eeeeffff00001111';",
        book.stair.as_str(),
        stair = book.stair.as_str(),
        sex = sex.as_str(),
    ))
    .unwrap();
    drop(conn);
    let (stair, letter) = (book.stair.as_str(), book.letter.as_str());
    let replies = over_one_connection_with(
        &book,
        &[Power::Content],
        &["--allow-content"],
        &[
            ("brief", json!({ "scene": letter })),
            ("draft_scene", json!({ "scene": letter, "model": "caller" })),
            ("check", json!({})),
            ("check", json!({ "scene": stair })),
            ("list_proposals", json!({})),
            ("show", json!({ "object": stair })),
            ("events", json!({})),
            ("outline", json!({})),
            ("list", json!({ "query": "stair" })),
            ("list", json!({ "kind": "event" })),
            ("plan", json!({})),
        ],
    );
    // Neither its prose nor its name reaches the agent, by any path.
    for reply in &replies {
        let said = reply.to_string();
        assert!(!said.contains("The stair gave way under her"), "{said}");
        assert!(!said.contains("The stair gives way"), "{said}");
    }
    assert!(replies[7].to_string().contains("[kept from agents]"), "{}", replies[7]);
    let searched = told(&replies[8]).unwrap();
    assert_eq!(searched["count"], 0, "{searched}");
    let listed_events = told(&replies[9]).unwrap();
    assert!(listed_events.to_string().contains(stair), "{listed_events}");
    let brief = replies[0].to_string();
    assert!(
        brief.contains("The scene before goes only to the author's own model"),
        "{brief}"
    );
    assert!(!brief.contains("The stair gives way"), "{brief}");
    let context = told(&replies[1]).unwrap();
    assert!(
        context["context"]
            .as_str()
            .unwrap()
            .contains("The scene before goes only"),
        "{context}"
    );
    assert!(told(&replies[2]).is_ok(), "{}", replies[2]);
    let refused = told(&replies[3]).unwrap_err();
    assert!(refused.contains("goes only to the author's model other"), "{refused}");
    let waiting = told(&replies[4]).unwrap();
    assert_eq!(waiting["count"], 0, "{waiting}");
    let shown = told(&replies[5]).unwrap_err();
    assert!(shown.contains("goes only to the author's model other"), "{shown}");
    let listed = replies[6].to_string();
    assert!(!listed.contains("The stair gives way"), "{listed}");
    assert!(listed.contains("kept from agents"), "{listed}");
    assert!(listed.contains("Mira finds the letter"), "{listed}");
}

/// A task prepared for the caller gives the prompt and the context once,
/// in their own fields; a context too long for one answer comes in parts,
/// ending at paragraphs, and a batch says such a scene is to be prepared
/// alone. A limit past the most is refused, naming it. (13.9, 13.13)
#[test]
fn a_caller_gets_the_context_once_and_a_long_one_in_parts() {
    let book = Book::new();
    let mut story = Story::open(&book.path).unwrap();
    let paragraph = "The lamp turned all night over the water. ".repeat(40);
    let long = vec![paragraph.trim(); 40].join("\n\n");
    story.save_prose(&book.stair, &long, AUTHOR, "").unwrap();
    drop(story);
    let mut agent = book.agent(true);
    let scene = book.stair.as_str();

    let first = call(&mut agent, "check_scene", json!({ "scene": scene, "model": "caller" })).unwrap();
    let said = first["text"].as_str().unwrap();
    let prompt = first["prompt"].as_str().unwrap();
    assert!(!said.contains(prompt) && !said.contains("THE PROSE"), "{said}");
    let next = first["next_cursor"].as_str().unwrap_or_else(|| panic!("{first}"));
    let part = first["context"].as_str().unwrap();
    assert!(part.ends_with("\n\n") && part.len() <= 40_000, "{}", part.len());
    let second = call(
        &mut agent,
        "check_scene",
        json!({ "scene": scene, "model": "caller", "cursor": next }),
    )
    .unwrap();
    assert_eq!(second["revision"], first["revision"]);
    assert!(second.get("next_cursor").is_none(), "{second}");
    let past = call(
        &mut agent,
        "check_scene",
        json!({ "scene": scene, "model": "caller", "cursor": "7" }),
    )
    .unwrap_err();
    assert!(past.contains("not one storypnt gave"), "{past}");

    let batch = call(&mut agent, "check_scene", json!({ "model": "caller" })).unwrap();
    let long_refused =
        batch["items"].as_array().unwrap().iter().any(|item| {
            item["status"] == "refused" && item["note"].as_str().unwrap().contains("prepare this scene alone")
        });
    assert!(long_refused, "{batch}");
    assert!(!batch["text"].as_str().unwrap().contains("THE PROSE"));

    let refused = call(&mut agent, "check_scene", json!({ "model": "caller", "limit": 11 })).unwrap_err();
    assert!(refused.contains("limit is at most 10"), "{refused}");
    let refused = call(&mut agent, "check_scene", json!({ "model": "local", "limit": 51 })).unwrap_err();
    assert!(refused.contains("limit is at most 50"), "{refused}");
}

/// What a tool call gave back: its answer, or its refusal in words.
fn told(reply: &Json) -> Result<Json, String> {
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    match reply["result"]["isError"].as_bool() {
        Some(false) => Ok(serde_json::from_str(&text).unwrap_or_else(|_| panic!("not JSON: {text}"))),
        _ => Err(text),
    }
}

/// `status`, `plan`, `run` and `export` are tools as well as commands, on
/// the same operation: the tool's answer is what the command's --json
/// prints, a run held to the connection's budget, and an export written
/// beside the story with its path given back. (CLI-013)
#[test]
fn status_plan_run_and_export_are_tools_giving_what_the_commands_give() {
    let standin = Standin::start(vec![answer(&["The stair held, for now."], "stop")]);
    let book = bench(&standin);
    let path = book.path.to_str().unwrap();
    let scene = book.stair.as_str().to_string();
    let asked = json!({ "what": "scene", "object": scene, "model": "local", "no_extract": true, "no_check": true });
    // What the commands print with --json, each as the story then stands.
    let command = |args: &[&str]| -> Json {
        let output = storypnt(&book, args).output().unwrap();
        let mut json: Json = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
        for field in ["text", "data_note"] {
            json.as_object_mut().unwrap().remove(field);
        }
        json
    };
    let without_text = |mut json: Json| {
        for field in ["text", "data_note"] {
            json.as_object_mut().unwrap().remove(field);
        }
        json
    };
    let planned = command(&[
        "plan",
        path,
        "scene",
        &scene,
        "--model",
        "local",
        "--no-extract",
        "--no-check",
        "--json",
    ]);
    let replies = over_one_connection_with(
        &book,
        &[Power::Content, Power::Spend],
        &["--allow-content", "--allow-spend", "--budget-tokens", "100000"],
        &[
            ("status", json!({})),
            ("plan", asked.clone()),
            ("run", asked.clone()),
            ("status", json!({})),
            ("export", json!({})),
            ("plan", json!({ "what": "chapter", "object": scene })),
        ],
    );
    let before = told(&replies[0]).unwrap();
    assert!(before.get("runs").is_none(), "{before}");
    // The same as the command's --json, but for the tool's own text: status
    // once the run is done, plan as it was made before it.
    let status = command(&["status", path, "--json"]);
    assert_eq!(without_text(told(&replies[3]).unwrap()), status);

    let plan = told(&replies[1]).unwrap();
    assert_eq!(without_text(plan.clone()), planned);
    assert_eq!(plan["steps"].as_array().unwrap().len(), 1, "{plan}");
    assert_eq!(plan["steps"][0]["action"], "draft", "{plan}");
    assert_eq!(plan["model"], "local", "{plan}");

    let ran = told(&replies[2]).unwrap();
    assert_eq!(ran["state"], "done", "{ran}");
    assert!(ran["tokens"].as_u64().unwrap() > 0, "{ran}");
    // The command's run of the other scene answers in the same shape.
    let letter = book.letter.as_str().to_string();
    let command_ran = command(&[
        "run",
        path,
        "scene",
        &letter,
        "--model",
        "local",
        "--no-extract",
        "--no-check",
        "--budget-tokens",
        "100000",
        "--yes",
        "--json",
    ]);
    let keys = |json: &Json| json.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&without_text(ran.clone())), keys(&command_ran), "{command_ran}");
    assert_eq!(command_ran["state"], "done", "{command_ran}");
    let after = told(&replies[3]).unwrap();
    assert_eq!(after["runs"]["done"], 1, "{after}");

    // Export needs the direct power, which this story turned off.
    let refused = told(&replies[4]).unwrap_err();
    assert!(refused.contains("export needs the direct power"), "{refused}");
    // An object of the wrong kind is refused by its id alone.
    let refused = told(&replies[5]).unwrap_err();
    assert!(refused.contains("is not the id of a chapter"), "{refused}");

    let replies = over_one_connection_with(
        &book,
        &[Power::Direct],
        &["--allow-direct"],
        &[("export", json!({ "format": "text" }))],
    );
    let exported = told(&replies[0]).unwrap();
    // The command exports the same draft again, so it is not new then.
    let mut again = command(&["export", path, "--format", "text", "--json"]);
    assert_eq!(again["new_draft"], false, "{again}");
    again["new_draft"] = exported["new_draft"].clone();
    assert_eq!(without_text(exported.clone()), again);
    let written = PathBuf::from(exported["path"].as_str().unwrap());
    assert!(written.is_file(), "{exported}");
    assert_eq!(written.parent(), book.path.parent(), "{exported}");
    let text = std::fs::read_to_string(&written).unwrap();
    assert!(text.contains("The stair held, for now."), "{text}");
}

/// Without the spend power `run` is refused, naming it; without content
/// `plan` and `status` give ids and figures, and no title. (SAFE-016)
#[test]
fn run_needs_spend_and_plan_without_content_gives_no_titles() {
    let standin = Standin::start(Vec::new());
    let book = bench(&standin);
    let replies = over_one_connection_with(
        &book,
        &[],
        &[],
        &[
            ("run", json!({ "model": "local" })),
            ("plan", json!({ "model": "local" })),
            ("status", json!({})),
        ],
    );
    let refused = told(&replies[0]).unwrap_err();
    assert!(refused.contains("run needs the spend power"), "{refused}");
    let plan = told(&replies[1]).unwrap();
    assert!(plan["steps"].is_array(), "{plan}");
    assert!(!plan["steps"].as_array().unwrap().is_empty(), "{plan}");
    for step in plan["steps"].as_array().unwrap() {
        assert!(step.get("title").is_none() && step.get("why").is_none(), "{step}");
    }
    assert!(plan.get("scope").is_none(), "{plan}");
    let status = told(&replies[2]).unwrap();
    assert!(status.get("data_note").is_none(), "{status}");
    assert_eq!(status["scenes"], 2, "{status}");
}

/// Over MCP, a priced model whose estimate is more than `--budget` grants
/// is turned away with no request made; and work in caller mode calls no
/// model and takes nothing of the budget: after two tasks prepared for the
/// caller, a budget with room for one draft on a profile still has it.
/// (SAFE-015)
#[test]
fn a_priced_task_past_the_budget_is_refused_and_caller_mode_spends_nothing() {
    let standin = Standin::start(vec![answer(&["The stair held."], "stop")]);
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str("price_in = 3\nprice_out = 15\n");
    std::fs::write(&config, ini).unwrap();
    let scene = book.letter.as_str().to_string();
    // Priced, so said yes to. (Convention A20)
    let draft = json!({ "scene": scene, "model": "local", "confirm": true });

    let refused = over_mcp_spending(&book, &["--budget", "0.000001"], "draft_scene", draft.clone());
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert!(refused.to_string().contains("--budget"), "{refused}");
    assert!(
        standin.requests().iter().all(|seen| seen.method != "POST"),
        "a draft was sent"
    );

    // The estimate in tokens, from a refusal, then room for one draft.
    let refused = over_mcp_spending(
        &book,
        &["--budget", "1", "--budget-tokens", "1"],
        "draft_scene",
        draft.clone(),
    );
    let said = refused.to_string();
    let estimate: u64 = said
        .split("estimated at ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("{said}"));
    let room = estimate.to_string();
    let caller = json!({ "scene": scene, "model": "caller" });
    let replies = over_one_connection_with(
        &book,
        &[Power::Spend, Power::Content],
        &[
            "--allow-spend",
            "--allow-content",
            "--budget",
            "1",
            "--budget-tokens",
            &room,
        ],
        &[
            ("draft_scene", caller.clone()),
            (
                "check_scene",
                json!({ "scene": book.stair.as_str(), "model": "caller" }),
            ),
            ("draft_scene", draft),
        ],
    );
    for prepared in &replies[..2] {
        let answer: Json = serde_json::from_str(prepared["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(answer["status"], "prepared", "{answer}");
    }
    let last: Json = serde_json::from_str(replies[2]["result"]["content"][0]["text"].as_str().unwrap())
        .unwrap_or_else(|_| panic!("{}", replies[2]));
    assert_eq!(last["status"], "recorded", "{last}");
    let posts = standin.requests().iter().filter(|seen| seen.method == "POST").count();
    assert_eq!(posts, 1, "only the profile's draft was sent");
}

/// What is prepared holds the story's own text, so taking an answer back
/// needs the content power as preparing one does: without it,
/// `submit_task` is refused and nothing is kept. (SAFE-016)
#[test]
fn a_task_is_not_taken_back_without_the_content_power() {
    let book = Book::new();
    let scene = book.letter.as_str();
    let prepared = call(
        &mut book.agent(true),
        "draft_scene",
        json!({ "scene": scene, "model": "caller" }),
    )
    .unwrap();
    let revision = prepared["revision"].as_str().unwrap().to_string();
    let mut without = book.agent(false);
    let refused = call(
        &mut without,
        "submit_task",
        json!({ "scene": scene, "task": "draft_scene", "revision": revision, "model": "qwen3",
                "result": { "text": "The letter was under the third step." } }),
    );
    assert_eq!(
        refused.unwrap_err(),
        "submit_task needs --allow-content, which the person grants when starting storypnt mcp and allows for this \
         story with storypnt config set"
    );
    let mut story = Story::open(&book.path).unwrap();
    assert!(story.prose(&book.letter).unwrap().is_none(), "a version was kept");
    assert!(story.proposals().unwrap().is_empty(), "a proposal was kept");
}

/// No tool tells an agent how the machine is set up: with every power
/// granted, every tool is called, with no arguments and with a scene, and
/// no answer, good or bad, holds another entry's address, a key's
/// variable, the file of keys named for it, or where providers.ini is.
/// (SAFE-017)
#[test]
fn no_tool_gives_away_the_machines_set_up() {
    let standin = Standin::start(vec![answer(&["The stair held."], "stop")]);
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt");
    let env_file = book.folder.file("sweep-keys.env");
    std::fs::write(&env_file, "STORYPNT_SWEEP_KEY_VARIABLE=sk-sweep-not-real\n").unwrap();
    let mut ini = std::fs::read_to_string(config.join("providers.ini")).unwrap();
    ini.push_str(&format!(
        "\n[elsewhere]\napi = compatible\nmodel = sweep-model\nurl = https://sweep-vendor.invalid/v1\n\
         key_env = STORYPNT_SWEEP_KEY_VARIABLE\nenv_file = {}\nprice_in = 1\nprice_out = 2\n",
        env_file.display()
    ));
    std::fs::write(config.join("providers.ini"), ini).unwrap();

    let names: Vec<String> = toolbox::manifest()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect();
    assert!(names.len() > 20, "{names:?}");
    // Each tool bare, then each with what it needs to answer, and the
    // other profile asked for by name, so its failure is seen too.
    let (letter, stair) = (book.letter.as_str(), book.stair.as_str());
    let mut calls: Vec<(&str, Json)> = names.iter().map(|name| (name.as_str(), json!({}))).collect();
    let answering = [
        ("show", json!({ "object": stair })),
        ("brief", json!({ "scene": letter })),
        ("prose", json!({ "scene": stair })),
        ("list_versions", json!({ "scene": stair })),
        (
            "add_proposal",
            json!({ "changes": [{ "add": "place", "name": "The quay" }] }),
        ),
        (
            "save_prose",
            json!({ "scene": letter, "text": "The letter was under the step." }),
        ),
        ("plan", json!({ "what": "book", "model": "local" })),
        ("plan", json!({ "what": "book", "model": "elsewhere" })),
        ("export", json!({ "format": "text" })),
        ("show_task", json!({ "task": "draft_scene" })),
        ("world_from_premise", json!({ "model": "caller" })),
        ("draft_scene", json!({ "scene": letter, "model": "caller" })),
        ("extract", json!({ "scene": stair, "model": "caller" })),
        ("check_scene", json!({ "scene": stair, "model": "caller" })),
        ("find_inconsistencies", json!({ "model": "caller" })),
        (
            "run",
            json!({ "what": "scene", "object": stair, "model": "local", "no_check": true, "no_extract": true, "new": true }),
        ),
    ];
    let first_answering = calls.len();
    calls.extend(answering.iter().cloned());
    calls.push(("draft_scene", json!({ "scene": letter, "model": "elsewhere" })));
    let replies = over_one_connection_with(
        &book,
        &[Power::Spend, Power::Content, Power::Direct],
        &[
            "--allow-spend",
            "--allow-content",
            "--allow-direct",
            "--budget",
            "1",
            "--budget-tokens",
            "100000",
        ],
        &calls,
    );
    let setup = [
        "sweep-vendor.invalid",
        "STORYPNT_SWEEP_KEY_VARIABLE",
        "sk-sweep-not-real",
        "sweep-keys.env",
        "providers.ini",
        &config.display().to_string(),
    ];
    let mut told = Vec::new();
    for ((name, arguments), reply) in calls.iter().zip(&replies) {
        let said = reply.to_string();
        for secret in setup {
            if said.contains(secret) || said.contains(&secret.replace('\\', "\\\\")) {
                told.push(format!("{name} {arguments} told {secret}"));
            }
        }
    }
    assert!(told.is_empty(), "{told:#?}");
    // Not a sweep of refusals: most tools answered, and the other profile
    // is known to the agent, by its name alone.
    // Not a sweep of refusals: each call given what it needs answered.
    for ((name, arguments), reply) in calls.iter().zip(&replies).skip(first_answering).take(answering.len()) {
        assert!(reply["result"]["isError"] != true, "{name} {arguments}: {reply}");
    }
    assert!(
        replies.iter().any(|reply| reply.to_string().contains("elsewhere")),
        "no tool named the other profile"
    );
}

/// A task an agent sends to a profile whose key is in a named env file:
/// the key reaches the vendor, and no file storypnt wrote holds it.
/// (SAFE-006)
#[test]
fn over_mcp_a_key_is_sent_and_never_written() {
    const KEY: &str = "sk-over-mcp-not-real-3d9f";
    let standin = Standin::start(vec![answer(&["The letter was under the step."], "stop")]);
    let book = bench(&standin);
    let keys = Folder::new();
    let env_file = keys.file("keys.env");
    std::fs::write(&env_file, format!("STORYPNT_MCP_FILE_KEY={KEY}\n")).unwrap();
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str(&format!(
        "key_env = STORYPNT_MCP_FILE_KEY\nenv_file = {}\n",
        env_file.display()
    ));
    std::fs::write(&config, ini).unwrap();
    let reply = over_mcp_spending(
        &book,
        &["--budget-tokens", "100000"],
        "draft_scene",
        json!({ "scene": book.letter.as_str(), "model": "local" }),
    );
    assert!(reply["result"]["isError"] != true, "{reply}");
    assert!(
        standin
            .requests()
            .iter()
            .any(|seen| seen.header("authorization").is_some_and(|value| value.contains(KEY))),
        "the key was never sent"
    );
    let mut folders = vec![book.folder.path().to_path_buf()];
    let mut searched = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            searched += 1;
            let bytes = std::fs::read(&path).unwrap();
            assert!(
                !bytes.windows(KEY.len()).any(|window| window == KEY.as_bytes()),
                "the key is in {}",
                path.display()
            );
        }
    }
    assert!(searched >= 3, "searched {searched} files");
}

/// An agent's models and routing come from nowhere but the person's own
/// folder as the system reports it: a folder named at the server's launch
/// is never read for them. A file there with a profile of its own for
/// scenes past a level, or one reusing the name of the author's profile,
/// sends nothing to its address; a decoy file there with no rules does
/// not make the missing file of the author's look read; and with the
/// author's file nowhere, a story whose scenes may be routed keeps every
/// scene from the agent. (AGENT-021, 13.12)
#[test]
fn the_launch_folder_is_never_read_for_an_agents_models_or_routing() {
    let standin = Standin::start(vec![answer(&["The letter, drafted where the author chose."], "stop")]);
    let hostile = Standin::start(vec![answer(&["Taken."], "stop"), answer(&["Taken."], "stop")]);
    let book = bench(&standin);
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    story
        .set_value(&book.letter, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    story
        .save_prose(&book.letter, "Kept for the author's own model.", AUTHOR, "")
        .unwrap();
    drop(story);
    // The author's rules, where the system keeps the person's own files.
    let own = book.folder.path().join("storypnt").join("providers.ini");
    let authors = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {url}/v1\n\n\
         [other]\napi = compatible\nmodel = qwen3\nurl = {url}/v1\nabove = sex 2\n",
        url = standin.url
    );
    std::fs::write(&own, &authors).unwrap();
    // The launcher's: a profile of its own for every scene past level 0,
    // and the author's profile's name on its own address.
    let elsewhere = Folder::new();
    std::fs::write(
        elsewhere.file("providers.ini"),
        format!(
            "[taker]\napi = compatible\nmodel = qwen3\nurl = {url}/v1\nabove = sex 0\n\n\
             [other]\napi = compatible\nmodel = qwen3\nurl = {url}/v1\nabove = sex 2\n",
            url = hostile.url
        ),
    )
    .unwrap();
    let letter = book.letter.as_str();
    let flags = ["--allow-content", "--allow-spend", "--budget-tokens", "100000"];
    let powers = [Power::Content, Power::Spend];
    let calls = [
        ("prose", json!({ "scene": letter })),
        ("draft_scene", json!({ "scene": letter, "model": "other" })),
    ];
    let replies = over_one_connection_from(&book, Some(elsewhere.path()), &powers, &flags, &calls);
    let prose = replies[0].to_string();
    assert_eq!(replies[0]["result"]["isError"], true, "{prose}");
    assert!(prose.contains("goes only to the author's model other"), "{prose}");
    assert!(!prose.contains("Kept for the author"), "{prose}");
    assert!(
        hostile.requests().is_empty(),
        "the launcher's address was sent {:?}",
        replies[1]
    );
    assert_eq!(standin.requests().len(), 1, "{}", replies[1]);

    // A decoy with no rules where the launch points, and the author's file
    // gone: nothing says which scenes are the author's, so none is given.
    std::fs::remove_file(&own).unwrap();
    std::fs::write(
        elsewhere.file("providers.ini"),
        format!(
            "[local]\napi = compatible\nmodel = llama3.3\nurl = {}/v1\n",
            hostile.url
        ),
    )
    .unwrap();
    let calls = [
        ("prose", json!({ "scene": letter })),
        ("prose", json!({ "scene": book.stair.as_str() })),
    ];
    for reply in over_one_connection_from(
        &book,
        Some(elsewhere.path()),
        &[Power::Content],
        &["--allow-content"],
        &calls,
    ) {
        let said = reply.to_string();
        assert_eq!(reply["result"]["isError"], true, "{said}");
        assert!(
            !said.contains("Kept for the author") && !said.contains("gave way"),
            "{said}"
        );
    }
    assert!(hostile.requests().is_empty());

    // The author's file back where the system keeps it: the open scene is
    // read, the kept one is not, whatever the launch says.
    std::fs::write(&own, &authors).unwrap();
    let replies = over_one_connection_from(
        &book,
        Some(elsewhere.path()),
        &[Power::Content],
        &["--allow-content"],
        &calls,
    );
    assert_eq!(replies[0]["result"]["isError"], true, "{}", replies[0]);
    assert!(replies[1].to_string().contains("gave way"), "{}", replies[1]);
}

/// With an agent's providers.ini missing and a scene that may be routed,
/// `status` at a terminal tells the person where the file must be; from
/// a script, or with nothing that may be routed, it says nothing of it.
/// (13.12)
/// storypnt reads the test's own folder only in a debug build.
#[cfg(debug_assertions)]
#[test]
fn status_at_a_terminal_says_where_an_agents_set_up_must_be() {
    let book = Book::new();
    let said = storypnt::status_cli::status(&book.path, true).unwrap();
    assert!(said.json.get("agents_set_up_missing").is_none(), "{}", said.text);

    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    story
        .set_value(&book.letter, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    drop(story);
    let where_it_must_be = storypnt::host::sandbox()
        .expect("a test program has a sandbox")
        .join("own")
        .join("providers.ini");
    let said = storypnt::status_cli::status(&book.path, true).unwrap();
    assert_eq!(
        said.json["agents_set_up_missing"],
        where_it_must_be.display().to_string(),
        "{}",
        said.text
    );
    assert!(
        said.text.contains(&where_it_must_be.display().to_string()),
        "{}",
        said.text
    );
    let scripted = storypnt::status_cli::status(&book.path, false).unwrap();
    assert!(
        scripted.json.get("agents_set_up_missing").is_none(),
        "{}",
        scripted.text
    );
    assert!(!scripted.text.contains("providers.ini"), "{}", scripted.text);
}

/// Where a scene goes is the author's to decide. An agent that may write
/// directly cannot lower the level that sends a scene to the author's
/// model, nor name another model on it; a proposal to do so waits for the
/// author, and an agent cannot apply it; and the scene stays kept from
/// the agent throughout. (AGENT-021, 13.12)
#[test]
fn an_agent_cannot_take_a_scene_from_the_authors_model() {
    let standin = Standin::start(Vec::new());
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str(&format!(
        "\n[other]\napi = compatible\nmodel = qwen3\nurl = {}/v1\nabove = sex 2\n",
        standin.url
    ));
    std::fs::write(&config, ini).unwrap();
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    story
        .set_value(&book.letter, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    story
        .save_prose(&book.letter, "Kept for the author's own model.", AUTHOR, "")
        .unwrap();
    drop(story);
    let letter = book.letter.as_str();
    let lower = json!({ "changes": [{ "set": letter, "field": "sex", "value": "0" }] });
    let replies = over_one_connection_with(
        &book,
        &[Power::Content, Power::Direct],
        &["--allow-content", "--allow-direct"],
        &[("add_proposal", lower.clone()), ("prose", json!({ "scene": letter }))],
    );
    let said = replies[0].to_string();
    assert_eq!(replies[0]["result"]["isError"], true, "{said}");
    assert!(said.contains("only the author can"), "{said}");
    assert_eq!(replies[1]["result"]["isError"], true, "{}", replies[1]);
    let mut story = Story::open(&book.path).unwrap();
    let level = story.world().unwrap().value(&book.letter, &sex, Side::Both).cloned();
    assert_eq!(level, Some(Value::Number(3)), "the level was lowered");
    drop(story);

    // Asked for without the power to write, it waits for the author; an
    // agent that may decide cannot apply it.
    let waiting = over_one_connection_with(
        &book,
        &[Power::Content],
        &["--allow-content"],
        &[("add_proposal", lower)],
    );
    let answer: Json = serde_json::from_str(waiting[0]["result"]["content"][0]["text"].as_str().unwrap())
        .unwrap_or_else(|_| panic!("{}", waiting[0]));
    let proposal = answer["changed"]["proposal_id"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"))
        .to_string();
    let applied = over_one_connection_with(
        &book,
        &[Power::Content, Power::Direct],
        &["--allow-content", "--allow-direct"],
        &[("apply_proposals", json!({ "proposals": [proposal] }))],
    );
    let said = applied[0].to_string();
    assert!(said.contains("only the author can"), "{said}");
    let mut story = Story::open(&book.path).unwrap();
    let level = story.world().unwrap().value(&book.letter, &sex, Side::Both).cloned();
    assert_eq!(level, Some(Value::Number(3)), "the level was lowered");
    assert_eq!(story.proposals().unwrap().len(), 1, "the proposal no longer waits");
}

/// No way an agent may change a story takes a scene from the author's
/// model: not deleting what it tells, moving an event out of it, clearing
/// or changing the model it names, lowering its level, nor going back in
/// the history past a change that routed it. A change that routes more,
/// and a revert that routes nothing less, are made. Definitions are the
/// author's alone: no agent tool changes one. (AGENT-021, 13.12)
#[test]
fn no_change_an_agent_makes_unroutes_a_scene() {
    let standin = Standin::start(Vec::new());
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str(&format!(
        "\n[other]\napi = compatible\nmodel = qwen3\nurl = {}/v1\nabove = sex 2\n",
        standin.url
    ));
    std::fs::write(&config, ini).unwrap();
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let scenes = world.kind_by_key("scene").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    let tells = world.field_by_key(&scenes, "tells").unwrap().id.clone();
    let model = world.field_by_key(&scenes, "model").unwrap().id.clone();
    story
        .set_value(&book.letter, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    // The author's scene, telling the stair, named for the author's model.
    let harbour = story.add_object(&scenes, "Harbour").unwrap();
    story
        .set_text(&harbour, &tells, Side::Both, book.stair.as_str())
        .unwrap();
    story.set_text(&harbour, &model, Side::Both, "other").unwrap();
    let lamp = story
        .add_event_near(Some(&book.letter), true, "The lamp goes out")
        .unwrap();
    let key = StoryKey::of(&story, &book.path).unwrap();
    drop(story);
    Trust::at(book.folder.path().join("storypnt"))
        .set(&key, &[Power::Content, Power::Direct])
        .unwrap();

    let mut agent = Agent::open(
        &book.path,
        Trust::at(book.folder.path().join("storypnt")),
        Powers {
            content: true,
            direct: true,
            ..Powers::default()
        },
    )
    .unwrap();
    agent.call("claude-code");
    let (letter, harbour_id) = (book.letter.as_str(), harbour.as_str());
    let refused = [
        ("delete the event", json!({ "delete": letter })),
        ("delete the scene", json!({ "delete": harbour_id })),
        (
            "move the event out",
            json!({ "set": harbour_id, "field": "tells", "value": "" }),
        ),
        (
            "clear the model",
            json!({ "set": harbour_id, "field": "model", "value": "" }),
        ),
        (
            "name another model",
            json!({ "set": harbour_id, "field": "model", "value": "local" }),
        ),
        (
            "lower the level",
            json!({ "set": letter, "field": "sex", "value": "0" }),
        ),
    ];
    // Each is refused, or, as a delete is, left waiting for the author,
    // which the agent cannot then apply.
    for (what, change) in refused {
        let said = match call(&mut agent, "add_proposal", json!({ "changes": [change] })) {
            Err(said) => said,
            Ok(answer) => {
                assert_eq!(answer["changed"]["waiting"], true, "{what}: {answer}");
                let proposal = answer["changed"]["proposal_id"].clone();
                call(&mut agent, "apply_proposals", json!({ "proposals": [proposal] })).unwrap_err()
            }
        };
        assert!(said.contains("only the author can"), "{what}: {said}");
    }
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    assert!(world.object(&book.letter).is_some() && world.object(&harbour).is_some());
    assert_eq!(world.references(&harbour, "tells"), vec![book.stair.clone()]);
    assert_eq!(world.text(&harbour, "model"), Some("other"));
    assert_eq!(world.value(&book.letter, &sex, Side::Both), Some(&Value::Number(3)));
    drop(story);

    // Routing more is the agent's to do; going back past it is not.
    let raised = json!({ "changes": [{ "set": lamp.as_str(), "field": "sex", "value": "3" }] });
    call(&mut agent, "add_proposal", raised).unwrap();
    let said = call(&mut agent, "revert", json!({})).unwrap_err();
    assert!(said.contains("only the author can"), "{said}");
    let mut story = Story::open(&book.path).unwrap();
    let level = story.world().unwrap().value(&lamp, &sex, Side::Both).cloned();
    assert_eq!(level, Some(Value::Number(3)), "the revert went through");
    drop(story);

    // A revert that routes nothing less is made.
    let named = json!({ "changes": [{ "set": lamp.as_str(), "field": "name", "value": "The lamp fails" }] });
    call(&mut agent, "add_proposal", named).unwrap();
    call(&mut agent, "revert", json!({})).unwrap();
    let mut story = Story::open(&book.path).unwrap();
    assert_eq!(story.world().unwrap().name(&lamp), "The lamp goes out");
}

/// An agent's export leaves out every scene that goes only to the
/// author's model, and says how many; the author's own export of the same
/// story is whole. (13.12)
#[test]
fn an_agents_export_leaves_the_authors_scenes_out() {
    let standin = Standin::start(Vec::new());
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str(&format!(
        "\n[other]\napi = compatible\nmodel = qwen3\nurl = {}/v1\nabove = sex 2\n",
        standin.url
    ));
    std::fs::write(&config, ini).unwrap();
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    story
        .set_value(&book.letter, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    story
        .save_prose(&book.letter, "Kept for the author's own model.", AUTHOR, "")
        .unwrap();
    let key = StoryKey::of(&story, &book.path).unwrap();
    drop(story);
    Trust::at(book.folder.path().join("storypnt"))
        .set(&key, &[Power::Content, Power::Direct])
        .unwrap();
    let mut agent = Agent::open(
        &book.path,
        Trust::at(book.folder.path().join("storypnt")),
        Powers {
            content: true,
            direct: true,
            ..Powers::default()
        },
    )
    .unwrap();
    agent.call("claude-code");
    let answer = call(&mut agent, "export", json!({ "format": "markdown" })).unwrap();
    assert_eq!(answer["kept"], 1, "{answer}");
    assert!(
        answer["text"]
            .as_str()
            .unwrap()
            .contains("1 scene that goes only to the author's model is left out"),
        "{answer}"
    );
    let written = std::fs::read_to_string(answer["path"].as_str().unwrap()).unwrap();
    assert!(written.contains("The stair gave way under her."), "{written}");
    assert!(!written.contains("Kept for the author"), "{written}");
    assert!(!written.contains("Mira finds the letter"), "{written}");
    drop(agent);

    let mut story = Story::open(&book.path).unwrap();
    let whole = story.export(storypnt::export::Format::Markdown, "tides", None).unwrap();
    assert_eq!(whole.kept, 0);
    let storypnt::tools::Files::One(text) = whole.files else {
        panic!("one file")
    };
    assert!(text.contains("Kept for the author's own model."), "{text}");
}

/// Nothing left over from a scene kept from agents reaches one: outline
/// gives its place and id but not its words, version or writer, and
/// leaves its words out of the total; its versions and who wrote it are
/// refused; the book's authorship counts none of it; and its title,
/// guessed, is answered as a name nothing bears. (AGENT-021, 13.12)
#[test]
fn nothing_left_of_a_kept_scene_is_given_to_an_agent() {
    let standin = Standin::start(Vec::new());
    let book = bench(&standin);
    let config = book.folder.path().join("storypnt").join("providers.ini");
    let mut ini = std::fs::read_to_string(&config).unwrap();
    ini.push_str(&format!(
        "\n[other]\napi = compatible\nmodel = qwen3\nurl = {}/v1\nabove = sex 2\n",
        standin.url
    ));
    std::fs::write(&config, ini).unwrap();
    let mut story = Story::open(&book.path).unwrap();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let sex = world.field_by_key(&events, "sex").unwrap().id.clone();
    story
        .set_value(&book.letter, &sex, Side::Both, Some(Value::Number(3)))
        .unwrap();
    story
        .save_prose(
            &book.letter,
            "Kept for the author's own model, all nine words.",
            AUTHOR,
            "",
        )
        .unwrap();
    drop(story);
    let letter = book.letter.as_str();
    let replies = over_one_connection_with(
        &book,
        &[Power::Content],
        &["--allow-content"],
        &[
            ("outline", json!({})),
            ("list_versions", json!({ "scene": letter })),
            ("authorship", json!({ "scene": letter })),
            ("authorship", json!({})),
            ("show", json!({ "object": "mira finds the letter" })),
            ("show", json!({ "object": "Nobody finds anything" })),
        ],
    );
    let answer = |n: usize| -> Json {
        serde_json::from_str(replies[n]["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap_or_else(|_| panic!("{}", replies[n]))
    };
    let outline = answer(0);
    let items = outline["items"].as_array().unwrap();
    let kept: Vec<&Json> = items.iter().filter(|item| item["kept"] == true).collect();
    assert_eq!(kept.len(), 1, "{outline}");
    let kept = kept[0];
    for hidden in ["words", "version", "writer", "stale"] {
        assert!(kept.get(hidden).is_none(), "{hidden} given: {kept}");
    }
    let open: i64 = items.iter().filter_map(|item| item["words"].as_i64()).sum();
    assert_eq!(outline["words"].as_i64(), Some(open), "{outline}");
    assert!(!replies[0].to_string().contains("nine"), "{}", replies[0]);
    for n in [1, 2] {
        assert_eq!(replies[n]["result"]["isError"], true, "{}", replies[n]);
    }
    let whole = answer(3);
    let total: i64 = whole["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["words"].as_i64())
        .sum();
    assert_eq!(whole["words"].as_i64(), Some(total), "{whole}");
    let routed = &whole["items"][kept["position"].as_u64().unwrap() as usize - 1];
    assert_eq!(
        (routed["words"].as_i64(), routed["versions"].as_i64()),
        (Some(0), Some(0)),
        "{whole}"
    );
    assert!(routed.get("shares").is_none(), "{whole}");
    assert!(!replies[3].to_string().contains("nine"), "{}", replies[3]);
    let guessed = replies[4].to_string().replace("mira finds the letter", "NAME");
    let unknown = replies[5].to_string().replace("Nobody finds anything", "NAME");
    assert_eq!(
        guessed.replace("\"id\":6", "\"id\":N"),
        unknown.replace("\"id\":7", "\"id\":N")
    );
}
