//! The named model tasks, done by the agent's own model: prepared with
//! `model: caller`, and taken back with `submit_task` only for what the
//! story held when they were prepared. (AGENT-020, convention 13)

mod common;

use std::path::PathBuf;

use common::Folder;
use serde_json::{Value as Json, json};
use storypnt::model::{Id, Side};
use storypnt::policy::{Agent, Powers, Trust};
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
        let mut agent = Agent::open(&self.path, Trust::at(self.folder.file("state")), powers).unwrap();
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
    let versions = call(&mut agent, "versions", json!({ "scene": scene })).unwrap();
    assert!(versions.to_string().contains("qwen3, from claude-code"), "{versions}");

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
    assert_eq!(offered["changes"], 1);
    let waiting = call(&mut agent, "review_list", json!({})).unwrap();
    assert!(waiting.to_string().contains("qwen3, from claude-code"), "{waiting}");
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
    assert_eq!(offered["changes"], 2);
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
    assert_eq!(listed["items"].as_array().unwrap().len(), 4);
    let shown = call(&mut agent, "show_task", json!({ "task": "check_scene" })).unwrap();
    assert_eq!(
        shown["output_schema"]["required"],
        json!(["violence", "sex", "against"])
    );
    assert!(call(&mut agent, "show_task", json!({ "task": "say_anything" })).is_err());
}

#[test]
fn a_profile_is_not_yet_sent_a_task() {
    let book = Book::new();
    let mut agent = book.agent(true);
    let refused = call(
        &mut agent,
        "draft_scene",
        json!({ "scene": book.stair.as_str(), "model": "local" }),
    );
    assert!(refused.unwrap_err().contains("model caller"));
}
