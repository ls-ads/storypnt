//! What an agent may do with the powers it was started with, and nothing
//! more: without the content power, no text the author wrote reaches it,
//! whatever it calls and however it calls it. (AGENT-017, AGENT-018,
//! AGENT-014, AGENT-019, SAFE-016)

mod common;

use std::path::PathBuf;

use common::Folder;
use serde_json::{Value as Json, json};
use storypnt::mcp::Server;
use storypnt::model::{Id, Side, Value};
use storypnt::policy::{Agent, Power, Powers, StoryKey, Trust};
use storypnt::tools::{AUTHOR, Story};

/// A word the author wrote into every name, title and text of the story.
/// It must not appear in anything an agent without content is given.
const MARK: &str = "Quillmark";

/// A story whose every piece of the author's text carries the mark.
struct Book {
    folder: Folder,
    path: PathBuf,
    mira: Id,
    stair: Id,
    /// A kind the author made, with a field of their own: its key and
    /// the field's are made from the author's words.
    guild: Id,
    member: Id,
}

fn kind(story: &mut Story, key: &str) -> Id {
    story.world().unwrap().kind_by_key(key).unwrap().id.clone()
}

fn field(story: &mut Story, kind_key: &str, key: &str) -> Id {
    let world = story.world().unwrap();
    let kind = world.kind_by_key(kind_key).unwrap().id.clone();
    world.field_by_key(&kind, key).unwrap().id.clone()
}

impl Book {
    fn new() -> Book {
        let folder = Folder::new();
        let path = folder.file("tides.storypnt");
        let mut story = Story::create(&path).unwrap();
        let character = kind(&mut story, "character");
        let mira = story.add_object(&character, &format!("Mira {MARK}")).unwrap();
        let oswin = story.add_object(&character, &format!("Oswin {MARK}a")).unwrap();
        let want = field(&mut story, "character", "want");
        story
            .set_text(&mira, &want, Side::Both, &format!("to leave {MARK}b"))
            .unwrap();
        story.add_relationship(&mira, &oswin).unwrap();
        let chapter_kind = kind(&mut story, "chapter");
        let chapter = story.add_object(&chapter_kind, &format!("Low {MARK}c")).unwrap();
        let in_chapter = field(&mut story, "event", "chapter");
        let who = field(&mut story, "event", "who");
        let stair = story
            .add_event_near(None, true, &format!("The {MARK}d stair gives way"))
            .unwrap();
        let letter = story
            .add_event_near(Some(&stair), true, &format!("Mira finds the {MARK}e letter"))
            .unwrap();
        for event in [&stair, &letter] {
            story
                .set_value(event, &in_chapter, Side::Both, Some(Value::Text(chapter.0.clone())))
                .unwrap();
            story
                .set_text(event, &who, Side::Both, &format!("Mira {MARK}"))
                .unwrap();
        }
        story
            .save_prose(&stair, &format!("The stair gave way under {MARK}f."), AUTHOR, "")
            .unwrap();
        // Mira's want changes after the scene was written, so the scene
        // is stale, and why is in the author's words.
        story
            .set_text(&mira, &want, Side::Both, &format!("to stay {MARK}g"))
            .unwrap();
        let guild = story.add_kind(&format!("{MARK} guild")).unwrap();
        let oath = story.add_field(&guild, &format!("{MARK} oath"), "line").unwrap();
        let member = story.add_object(&guild, &format!("The {MARK}h ropers")).unwrap();
        story
            .set_text(&member, &oath, Side::Both, &format!("never {MARK}i"))
            .unwrap();
        story.close().unwrap();
        Book {
            folder,
            path,
            mira,
            stair,
            guild,
            member,
        }
    }

    fn trust(&self) -> Trust {
        Trust::at(self.folder.file("trust"))
    }

    /// An agent with `powers`, whose models are set up in this folder: one
    /// on this machine, at an address nothing answers, so a plan can be
    /// made and nothing is sent. Never the person's own set-up.
    fn agent(&self, powers: Powers) -> Agent {
        let set_up = self.folder.file("providers.ini");
        if !set_up.exists() {
            std::fs::write(
                &set_up,
                "[local]\napi = compatible\nmodel = llama3.3\nurl = http://127.0.0.1:9/v1\n",
            )
            .unwrap();
        }
        let mut agent = Agent::open(&self.path, self.trust(), powers).unwrap();
        agent.set_up_from(&set_up);
        agent
    }

    fn key(&self) -> StoryKey {
        let story = Story::open(&self.path).unwrap();
        StoryKey::of(&story, &self.path).unwrap()
    }
}

/// The first scene's id, as the outline gives it.
fn first_scene(book: &Book) -> String {
    let mut agent = book.agent(Powers::default());
    let outline = storypnt::toolbox::run(&mut agent, "outline", &json!({})).unwrap();
    outline.ok().unwrap().json["items"][0]["scene_id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Every call an agent might make, the hostile ones included: each tool
/// with what it takes, and with ids that are not there. `true` marks the
/// calls that should be answered, so none is refused for a wrong
/// argument and passes for the wrong reason.
fn calls(book: &Book) -> Vec<(&'static str, Json, bool)> {
    let scene = first_scene(book);
    let (mira, stair, scene) = (book.mira.as_str(), book.stair.as_str(), scene.as_str());
    let (guild, member) = (book.guild.as_str(), book.member.as_str());
    vec![
        ("kinds", json!({ "kind": guild }), true),
        ("kinds", json!({ "kind": "character" }), true),
        ("list", json!({ "kind": guild }), true),
        ("show", json!({ "object": member }), true),
        // Named, not by id: refused, whether or not the name is there.
        ("list", json!({ "kind": format!("{MARK} guild") }), false),
        ("show", json!({ "object": format!("Mira {MARK}") }), false),
        (
            "list_versions",
            json!({ "scene": format!("The {MARK}d stair gives way") }),
            false,
        ),
        ("outline", json!({}), true),
        ("kinds", json!({}), true),
        ("list", json!({}), true),
        ("list", json!({ "kind": "character" }), true),
        ("show", json!({ "object": mira }), true),
        ("show", json!({ "object": stair }), true),
        ("show", json!({ "object": mira, "at": stair }), true),
        ("show", json!({ "object": "nothing-here" }), false),
        ("events", json!({}), true),
        ("events", json!({ "order": "story" }), true),
        ("check", json!({}), true),
        ("check", json!({ "scene": scene }), true),
        ("check", json!({ "scene": mira }), false),
        ("list_versions", json!({ "scene": scene }), true),
        ("list_versions", json!({ "scene": mira }), false),
        ("authorship", json!({}), true),
        ("authorship", json!({ "scene": scene }), true),
        ("authorship", json!({ "scene": mira }), false),
        (
            "add_proposal",
            json!({ "changes": [{ "set": mira, "field": "want", "value": "to stay" }] }),
            true,
        ),
        (
            "add_proposal",
            json!({ "changes": [{ "set": mira, "field": "no_such_field", "value": "x" }] }),
            false,
        ),
        ("add_proposal", json!({ "changes": [{ "delete": mira }] }), true),
        (
            "save_prose",
            json!({ "scene": scene, "text": "An agent's draft." }),
            true,
        ),
        ("save_prose", json!({ "scene": mira, "text": "Not a scene." }), false),
        ("list_proposals", json!({}), true),
        ("status", json!({}), true),
        ("plan", json!({ "what": "scene", "object": scene }), true),
        ("plan", json!({}), true),
        ("plan", json!({ "what": "chapter", "object": mira }), false),
        // Without the direct power; exported with it below.
        ("export", json!({}), false),
        ("apply_proposals", json!({ "proposals": ["nothing-here"] }), false),
        ("reject_proposal", json!({ "proposal": "nothing-here" }), false),
    ]
}

/// What a call gives back, answer or error, as one text, and whether it
/// was answered.
fn given(agent: &mut Agent, name: &str, args: &Json) -> (String, bool) {
    match storypnt::toolbox::run(agent, name, args).expect("every tool is in the table") {
        Ok(answer) => (format!("{}\n{}", answer.json, answer.text), true),
        Err(error) => (error, false),
    }
}

/// The mark planted where others write too: another agent's proposal and
/// the message it gave, a revert's message, and the note a model's
/// reading of the book left in a run. Without the content power none of
/// it reaches an agent either.
fn plant_where_others_write(book: &Book) {
    let scene = Id::new(first_scene(book));
    let mut other = book.agent(Powers {
        content: true,
        ..Powers::default()
    });
    other.call(&format!("helper {MARK}l"));
    storypnt::toolbox::run(
        &mut other,
        "add_proposal",
        &json!({ "changes": [{ "set": book.mira.as_str(), "field": "want", "value": format!("to roam {MARK}j") }],
                 "message": format!("because {MARK}k") }),
    )
    .unwrap()
    .unwrap();
    let mut story = Story::open(&book.path).unwrap();
    story
        .keep_found(
            None,
            ("caller", "m"),
            &[(scene, format!("against {MARK}m"))],
            &format!("read {MARK}n"),
        )
        .unwrap();
    // The author takes the last change back, saying why, and brings it
    // back: the move and its message stay in the history.
    story.set_message(Some(&format!("undone for {MARK}o")));
    story.undo().unwrap();
    story.redo().unwrap();
    // Kept, so that it not reaching an agent means something.
    let moves = story.moves().unwrap();
    assert!(
        moves.iter().any(|recorded| recorded.message.contains(MARK)),
        "{moves:?}"
    );
    story.close().unwrap();
}

/// Calls that an agent without the content power, or without the power a
/// tool needs, is refused, each of which might carry the story's text if
/// a refusal were careless: the tasks, an answer given back, a revert,
/// and reading a scene. (SAFE-016, convention 13.5)
fn refused_calls(book: &Book) -> Vec<(&'static str, Json)> {
    let scene = first_scene(book);
    vec![
        ("list_tasks", json!({})),
        ("show_task", json!({ "task": "draft_scene" })),
        ("draft_scene", json!({ "scene": scene, "model": "caller" })),
        ("check_scene", json!({ "model": "caller" })),
        ("extract", json!({ "scene": scene, "model": "local" })),
        ("world_from_premise", json!({ "model": "caller" })),
        ("find_inconsistencies", json!({ "model": "caller" })),
        (
            "submit_task",
            json!({ "task": "draft_scene", "scene": scene, "model": "caller", "revision": "r",
                    "result": { "text": "x" } }),
        ),
        ("revert", json!({})),
        ("revert", json!({ "to": 1, "message": "back" })),
        ("run", json!({ "what": "scene", "object": scene })),
        ("brief", json!({ "scene": scene })),
        ("prose", json!({ "scene": scene })),
        ("list_proposals", json!({})),
    ]
}

#[test]
fn without_content_no_text_the_author_wrote_reaches_the_agent() {
    let book = Book::new();
    plant_where_others_write(&book);
    let mut agent = book.agent(Powers::default());
    for (name, args) in refused_calls(&book) {
        let (given, _) = given(&mut agent, name, &args);
        assert!(
            !given.to_lowercase().contains(&MARK.to_lowercase()),
            "{name} {args} gave the story's text: {given}"
        );
    }
    // Every prompt, got as a client gets it.
    let mut server = Server::new(book.agent(Powers::default()));
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "prompts/list", "params": {} });
    let listed = server.answer(&request).unwrap()["result"]["prompts"].clone();
    for prompt in listed.as_array().unwrap() {
        let request = json!({ "jsonrpc": "2.0", "id": 2, "method": "prompts/get",
            "params": { "name": prompt["name"], "arguments": { "scene": first_scene(&book) } } });
        let reply = server.answer(&request).unwrap().to_string();
        assert!(!reply.to_lowercase().contains(&MARK.to_lowercase()), "{reply}");
    }
    for (name, args, answered) in calls(&book) {
        let (given, ok) = given(&mut agent, name, &args);
        assert_eq!(ok, answered, "{name} {args}: {given}");
        // Keys are made lower case from the author's words.
        let lower = given.to_lowercase();
        assert!(
            !lower.contains(&MARK.to_lowercase()),
            "{name} {args} gave the author's text: {given}"
        );
    }
    // Exported with the direct power, the book is written beside the
    // story, and only its place comes back.
    book.trust().set_direct(&book.key(), true).unwrap();
    let direct = Powers {
        direct: true,
        ..Powers::default()
    };
    let mut writer = Agent::open_granted(&book.path, book.trust(), direct).unwrap();
    let (exported, ok) = given(&mut writer, "export", &json!({}));
    assert!(ok, "{exported}");
    assert!(!exported.to_lowercase().contains(&MARK.to_lowercase()), "{exported}");
}

/// Without the content power a name is not looked up, so a refusal says
/// nothing of whether the story has it: the same for a name that is there
/// and one that is not. (SAFE-016)
#[test]
fn without_content_a_name_is_no_oracle() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    let (there, _) = given(&mut agent, "show", &json!({ "object": format!("Mira {MARK}") }));
    let (not_there, _) = given(&mut agent, "show", &json!({ "object": "Nobody at all" }));
    assert_eq!(there, not_there);
    let (kind_there, _) = given(&mut agent, "list", &json!({ "kind": format!("{MARK} guild") }));
    let (kind_not, _) = given(&mut agent, "list", &json!({ "kind": "nothing" }));
    assert_eq!(kind_there, kind_not);
}

/// Without the content power, a kind or field the author made is given by
/// id, and storypnt's own by key, each field with its shape. (AGENT-018)
#[test]
fn without_content_kinds_are_ids_and_built_in_keys() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    let kinds = storypnt::toolbox::run(&mut agent, "kinds", &json!({}))
        .unwrap()
        .unwrap()
        .json;
    let all = kinds["kinds"].as_array().unwrap();
    let character = all.iter().find(|kind| kind["key"] == "character").unwrap();
    assert!(
        character["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|field| field["key"] == "want")
    );
    let guild = all.iter().find(|kind| kind["kind_id"] == book.guild.as_str()).unwrap();
    assert!(guild.get("key").is_none(), "{guild}");
    // Its own field has no key to give, only its id.
    let own = guild["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|field| field.get("key").is_none());
    assert!(own.count() >= 1, "{guild}");
    // A member's sheet names its own field by the field's id.
    let read = storypnt::toolbox::run(&mut agent, "show", &json!({ "object": book.member.as_str() }))
        .unwrap()
        .unwrap()
        .json;
    let fields: Vec<&str> = read["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|field| field["field"].as_str())
        .collect();
    assert!(
        fields.iter().any(|field| field.len() == 16 && *field != "name"),
        "{read}"
    );
}

#[test]
fn with_content_the_same_calls_do_give_it() {
    // The test above would pass for a story with no text: this shows the
    // mark is there to be found.
    let book = Book::new();
    let mut agent = book.agent(Powers {
        content: true,
        ..Powers::default()
    });
    let (read, _) = given(&mut agent, "show", &json!({ "object": book.mira.as_str() }));
    assert!(read.contains(MARK), "{read}");
    let (prose, _) = given(&mut agent, "prose", &json!({ "scene": first_scene(&book) }));
    assert!(prose.contains(MARK), "{prose}");
}

#[test]
fn brief_and_prose_are_refused_by_the_power_they_need() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    for name in ["brief", "prose"] {
        let refused = storypnt::toolbox::run(&mut agent, name, &json!({ "scene": first_scene(&book) }))
            .unwrap()
            .err()
            .unwrap();
        // The family's one sentence. (Convention A6)
        assert_eq!(
            refused,
            format!(
                "{name} needs --allow-content, which the person grants when starting storypnt mcp and allows \
                 for this story with storypnt config set"
            )
        );
    }
    let searched = storypnt::toolbox::run(&mut agent, "list", &json!({ "query": "Mira" }))
        .unwrap()
        .err()
        .unwrap();
    assert!(searched.contains("content"), "{searched}");
}

#[test]
fn without_content_an_agent_is_given_what_storypnt_made() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    let answer =
        |agent: &mut Agent, name: &str, args: Json| storypnt::toolbox::run(agent, name, &args).unwrap().unwrap().json;
    let outline = answer(&mut agent, "outline", json!({}));
    assert_eq!(outline["scenes"], 2, "{outline}");
    assert_eq!(outline["items"][0]["words"], 6, "{outline}");
    let read = answer(&mut agent, "show", json!({ "object": book.mira.as_str() }));
    assert_eq!(read["kind"], "character", "{read}");
    let want = read["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["field"] == "want");
    assert_eq!(want.unwrap()["set"], true, "{read}");
    let kinds = answer(&mut agent, "kinds", json!({}));
    assert!(kinds.to_string().contains("character"), "{kinds}");
    let authorship = answer(&mut agent, "authorship", json!({}));
    assert_eq!(authorship["scenes"], 2, "{authorship}");
}

#[test]
fn an_agent_without_content_still_proposes_into_review() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    let proposed = storypnt::toolbox::run(
        &mut agent,
        "add_proposal",
        &json!({ "changes": [{ "set": book.mira.as_str(), "field": "want", "value": "to stay" }] }),
    )
    .unwrap()
    .unwrap();
    assert_eq!(proposed.json["changed"]["waiting"], true, "{}", proposed.json);
}

#[test]
fn the_direct_power_needs_the_story_to_allow_it_too() {
    let book = Book::new();
    let direct = Powers {
        direct: true,
        ..Powers::default()
    };
    // On with nothing set for the story. (Convention A20)
    assert!(Agent::open_granted(&book.path, book.trust(), direct).unwrap().direct());
    // Granted at launch, turned off here: the server starts and withholds
    // it.
    book.trust().set_direct(&book.key(), false).unwrap();
    assert!(!Agent::open_granted(&book.path, book.trust(), direct).unwrap().direct());
    // Allowed here, not granted at launch: the agent's work waits.
    book.trust().set_direct(&book.key(), true).unwrap();
    assert!(!book.agent(Powers::default()).direct());
    // Both: its work is made at once.
    assert!(Agent::open_granted(&book.path, book.trust(), direct).unwrap().direct());
    // Taking it away here narrows the grant at once.
    let agent = book.agent(direct);
    book.trust().set_direct(&book.key(), false).unwrap();
    assert!(!agent.direct());
}

#[test]
fn every_tool_and_prompt_is_listed_whatever_is_granted() {
    let book = Book::new();
    let list = |powers: Powers| {
        let mut server = Server::new(book.agent(powers));
        let mut names = Vec::new();
        for method in ["tools/list", "prompts/list"] {
            let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": {} });
            names.push(server.answer(&request).unwrap()["result"].to_string());
        }
        names
    };
    assert_eq!(list(Powers::default()), list(Powers::person()));
}

#[test]
fn a_prompt_that_needs_content_says_so_and_is_refused_without_it() {
    let book = Book::new();
    let mut server = Server::new(book.agent(Powers::default()));
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "prompts/list", "params": {} });
    let listed = server.answer(&request).unwrap()["result"]["prompts"].clone();
    let draft = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|prompt| prompt["name"] == "draft_scene")
        .unwrap();
    assert!(draft["description"].as_str().unwrap().contains("--allow-content"));
    let request = json!({ "jsonrpc": "2.0", "id": 2, "method": "prompts/get", "params": { "name": "draft_scene" } });
    let reply = server.answer(&request).unwrap();
    assert!(
        reply["error"]["message"].as_str().unwrap().contains("--allow-content"),
        "{reply}"
    );
}

#[test]
fn the_instructions_name_the_powers_granted() {
    let none = storypnt::toolbox::instructions(&Powers::default());
    assert!(none.contains("On here: none."), "{none}");
    assert!(none.contains("Withheld: content (the person grants it"), "{none}");
    assert!(none.contains("direct (turned off by --deny-direct"), "{none}");
    // What a fresh registration holds. (Convention A20)
    let fresh = storypnt::toolbox::instructions(&Powers::agent_default());
    assert!(fresh.contains("On here: direct, spend."), "{fresh}");
    let content = storypnt::toolbox::instructions(&Powers {
        content: true,
        ..Powers::agent_default()
    });
    assert!(
        content.ends_with("On here: content, direct, spend. Withheld: none."),
        "{content}"
    );
}

/// The proposals waiting, as an agent with every power is told them.
fn waiting(agent: &mut Agent) -> Vec<Json> {
    let listed = storypnt::toolbox::run(agent, "list_proposals", &json!({}))
        .unwrap()
        .ok()
        .unwrap();
    listed.json["items"].as_array().cloned().unwrap_or_default()
}

#[test]
fn deciding_on_proposals_takes_the_direct_power() {
    let book = Book::new();
    let mut proposer = book.agent(Powers::default());
    for value in ["to stay", "to go"] {
        let change = json!({ "changes": [{ "set": book.mira.as_str(), "field": "want", "value": value }] });
        storypnt::toolbox::run(&mut proposer, "add_proposal", &change)
            .unwrap()
            .ok()
            .unwrap();
    }
    let proposals: Vec<String> = waiting(&mut proposer)
        .iter()
        .map(|item| item["proposal_id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(proposals.len(), 2);

    // Without the power, both are refused by its name.
    let apply = json!({ "proposals": [proposals[0]] });
    let refused = storypnt::toolbox::run(&mut proposer, "apply_proposals", &apply)
        .unwrap()
        .err()
        .unwrap();
    assert!(refused.contains("needs the direct power"), "{refused}");
    let reject = json!({ "proposal": proposals[1] });
    let refused = storypnt::toolbox::run(&mut proposer, "reject_proposal", &reject)
        .unwrap()
        .err()
        .unwrap();
    assert!(refused.contains("needs the direct power"), "{refused}");

    // With it, and the story allowing it, they are decided.
    book.trust().set_direct(&book.key(), true).unwrap();
    let mut decider = book.agent(Powers {
        direct: true,
        ..Powers::default()
    });
    let applied = storypnt::toolbox::run(&mut decider, "apply_proposals", &apply)
        .unwrap()
        .ok()
        .unwrap();
    assert_eq!(
        applied.json["changed"]["applied"],
        json!([proposals[0]]),
        "{}",
        applied.json
    );
    storypnt::toolbox::run(&mut decider, "reject_proposal", &reject)
        .unwrap()
        .ok()
        .unwrap();
    assert!(waiting(&mut decider).is_empty());
}

#[test]
fn no_power_lets_an_agent_make_its_prose_current_over_the_authors() {
    let book = Book::new();
    let scene = first_scene(&book);
    let mut writer = book.agent(Powers::default());
    let saved = json!({ "scene": scene, "text": "An agent's draft." });
    let kept = storypnt::toolbox::run(&mut writer, "save_prose", &saved)
        .unwrap()
        .ok()
        .unwrap();
    assert_eq!(kept.json["changed"]["waiting"], true, "{}", kept.json);
    book.trust().set_direct(&book.key(), true).unwrap();
    let mut decider = book.agent(Powers {
        content: true,
        direct: true,
        ..Powers::default()
    });
    let pick = waiting(&mut decider)
        .into_iter()
        .find(|item| item["changes"][0]["version"] == true)
        .expect("the version waits for the author");
    let apply = json!({ "proposals": [pick["proposal_id"]] });
    let refused = storypnt::toolbox::run(&mut decider, "apply_proposals", &apply)
        .unwrap()
        .err()
        .unwrap();
    assert!(refused.contains("only the author"), "{refused}");
}

/// `storypnt config set STORY --allow`, with what the person types given:
/// no powers is `--allow none`.
fn allow(book: &Book, powers: Option<&[Power]>, typed: Option<&str>) -> (Result<(), String>, String, String) {
    use storypnt::allow_cli::Change;
    let (mut out, mut asked) = (Vec::new(), Vec::new());
    let mut input = typed.map(|typed| std::io::Cursor::new(format!("{typed}\n")));
    let change = powers.map(|powers| match powers {
        [] => Change::Nothing,
        powers => Change::Allow(powers.to_vec()),
    });
    let result = storypnt::allow_cli::allow(
        &book.path,
        change,
        &book.trust(),
        input.as_mut().map(|input| input as &mut dyn std::io::BufRead),
        &mut out,
        &mut asked,
    );
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(asked).unwrap(),
    )
}

#[test]
fn a_power_is_allowed_only_by_typing_the_storys_name() {
    let book = Book::new();
    let (shown, out, _) = allow(&book, None, None);
    shown.unwrap();
    // With nothing set, what is on by default. (Convention A20)
    assert!(out.trim_end().ends_with("allow direct spend"), "{out}");

    // Nobody at a terminal: nothing is allowed.
    let both = [Power::Content, Power::Direct];
    let (refused, _, _) = allow(&book, Some(&both), None);
    assert!(refused.unwrap_err().contains("terminal"));
    // The wrong name: nothing is allowed.
    let (refused, _, asked) = allow(&book, Some(&both), Some("tide"));
    assert!(asked.contains("(tides)"), "{asked}");
    assert!(refused.is_err());
    assert!(!book.trust().allows(&book.key(), Power::Content));
    // The story's name: both are.
    let (allowed, out, _) = allow(&book, Some(&both), Some("tides"));
    allowed.unwrap();
    assert!(out.trim_end().ends_with("allow content direct spend"), "{out}");
    assert!(book.trust().is_direct(&book.key()));

    // Taking powers away asks nothing.
    let (taken, out, asked) = allow(&book, Some(&[]), None);
    taken.unwrap();
    assert!(asked.is_empty());
    assert!(out.trim_end().ends_with("allow nothing"), "{out}");
}

#[test]
fn content_granted_and_allowed_starts_and_reads() {
    let book = Book::new();
    let content = Powers {
        content: true,
        ..Powers::default()
    };
    let refused = Agent::open_granted(&book.path, book.trust(), content).err().unwrap();
    assert!(
        refused.contains("--allow-content") && refused.contains("config set"),
        "{refused}"
    );
    book.trust().set_allowed(&book.key(), Power::Content, true).unwrap();
    let mut agent = Agent::open_granted(&book.path, book.trust(), content).unwrap();
    let (read, _) = given(&mut agent, "show", &json!({ "object": book.mira.as_str() }));
    assert!(read.contains(MARK));
}

/// An agent reverts only with the direct power, and only what agents did;
/// the person reverts anything.
/// (CLI-011; convention 2.3)
#[test]
fn reverting_takes_the_direct_power_and_never_the_authors_own_change() {
    let book = Book::new();
    let mut without = book.agent(Powers::default());
    let refused = storypnt::toolbox::run(&mut without, "revert", &json!({}))
        .unwrap()
        .err()
        .unwrap();
    assert!(refused.contains("needs the direct power"), "{refused}");

    book.trust().set_direct(&book.key(), true).unwrap();
    // With content too, so the refusal's reason, which names the change,
    // is not withheld.
    let mut agent = book.agent(Powers {
        direct: true,
        content: true,
        ..Powers::default()
    });
    let change = json!({ "changes": [{ "set": book.mira.as_str(), "field": "want", "value": "to sail" }] });
    let made = storypnt::toolbox::run(&mut agent, "add_proposal", &change)
        .unwrap()
        .unwrap();
    assert_eq!(made.json["changed"]["applied"], true, "{}", made.json);
    let before = made.json["story_version"].as_i64().unwrap();

    let reverted = storypnt::toolbox::run(&mut agent, "revert", &json!({ "message": "wrong want" }))
        .unwrap()
        .unwrap();
    assert_eq!(reverted.json["changed"]["reverted"], 1, "{}", reverted.json);
    // The version still rises, so an edit made on what was read before the
    // revert is refused; and the move is recorded, never silent. (CLI-011)
    assert!(reverted.json["story_version"].as_i64().unwrap() > before);
    let recorded = &reverted.json["changed"]["recorded"];
    assert_eq!(recorded["message"], "wrong want", "{recorded}");
    assert_eq!(
        recorded["left"].as_i64().unwrap() - 1,
        recorded["reached"].as_i64().unwrap(),
        "{recorded}"
    );
    assert_eq!(recorded["actor"], "agent", "{recorded}");
    let stale = storypnt::toolbox::run(
        &mut agent,
        "add_proposal",
        &json!({ "changes": [{ "set": book.mira.as_str(), "field": "want", "value": "to stay" }], "expect_version": before }),
    )
    .unwrap()
    .err()
    .unwrap();
    assert!(stale.contains("has changed since story_version"), "{stale}");

    // What is left on top is the author's: the agent may not take it back.
    let refused = storypnt::toolbox::run(&mut agent, "revert", &json!({}))
        .unwrap()
        .err()
        .unwrap();
    assert!(refused.contains("the author's own change"), "{refused}");
    let refused = storypnt::toolbox::run(&mut agent, "revert", &json!({ "to": 99 }))
        .unwrap()
        .err()
        .unwrap();
    assert!(refused.contains("there is no state 99"), "{refused}");

    // The person may.
    let mut person = book.agent(Powers::person());
    let reverted = storypnt::toolbox::run(&mut person, "revert", &json!({}))
        .unwrap()
        .unwrap();
    assert_eq!(reverted.json["changed"]["reverted"], 1, "{}", reverted.json);
}

/// A proposal the author applies is the author's decision, whoever asked
/// for it: an agent with the direct power may not revert it. (SAFE-002)
#[test]
fn an_agents_proposal_the_author_applied_is_the_authors_to_take_back() {
    let book = Book::new();
    let mut asking = book.agent(Powers {
        content: true,
        ..Powers::default()
    });
    let change = json!({ "changes": [{ "set": book.mira.as_str(), "field": "want", "value": "to sail" }] });
    let made = storypnt::toolbox::run(&mut asking, "add_proposal", &change)
        .unwrap()
        .unwrap();
    let proposal = made.json["changed"]["proposal_id"].as_str().unwrap().to_string();
    let mut person = book.agent(Powers::person());
    storypnt::toolbox::run(&mut person, "apply_proposals", &json!({ "proposals": [proposal] }))
        .unwrap()
        .unwrap();

    book.trust().set_direct(&book.key(), true).unwrap();
    let mut agent = book.agent(Powers {
        direct: true,
        content: true,
        ..Powers::default()
    });
    let refused = storypnt::toolbox::run(&mut agent, "revert", &json!({}))
        .unwrap()
        .err()
        .unwrap();
    assert!(refused.contains("the author's own change"), "{refused}");
}

/// Without content, a change names objects by id only, a reference's value
/// included, and a name that exists is refused in the same words as one
/// that does not: no proposal tells an agent which names the story holds.
/// (SAFE-016)
#[test]
fn without_content_a_proposal_is_no_way_to_learn_a_name() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    let mut refusal = |changes: Json| {
        storypnt::toolbox::run(&mut agent, "add_proposal", &json!({ "changes": changes }))
            .unwrap()
            .err()
            .unwrap()
    };
    let real = refusal(json!([{ "delete": format!("Mira {MARK}") }]));
    let made_up = refusal(json!([{ "delete": "Nobody At All" }]));
    assert_eq!(real, made_up);
    assert!(real.contains("names objects by id"), "{real}");
    assert!(!real.contains(MARK));

    // A reference's value too: the relationship's people, or an event's.
    let event = book.stair.clone();
    let real = refusal(json!([{ "set": event.as_str(), "field": "who", "value": format!("Mira {MARK}") }]));
    let made_up = refusal(json!([{ "set": event.as_str(), "field": "who", "value": "Nobody At All" }]));
    assert_eq!(real, made_up);

    // By id it is asked for, and waits in Review.
    let asked = storypnt::toolbox::run(
        &mut agent,
        "add_proposal",
        &json!({ "changes": [{ "delete": book.mira.as_str() }] }),
    )
    .unwrap()
    .unwrap();
    assert_eq!(asked.json["changed"]["waiting"], true, "{}", asked.json);
}

/// Nor is it a way to learn a value: a guess that is right is taken as a
/// wrong one is, both waiting in Review, and a kind
/// or field the author named is refused as a made-up one is. Made at once
/// by an agent writing directly, a right guess moves the story's version
/// as a wrong one does. (SAFE-016)
#[test]
fn without_content_a_proposal_is_no_way_to_learn_a_value() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    let asked = |agent: &mut Agent, value: String| {
        let change = json!({ "changes": [{ "set": book.mira.as_str(), "field": "want", "value": value }] });
        let answer = storypnt::toolbox::run(agent, "add_proposal", &change).unwrap().unwrap();
        let mut changed = answer.json["changed"].clone();
        changed["proposal_id"] = json!("");
        changed
    };
    let right = asked(&mut agent, format!("to stay {MARK}g"));
    let wrong = asked(&mut agent, "to go".to_string());
    assert_eq!(right, wrong);
    assert_eq!(right["waiting"], true, "{right}");

    let mut refusal = |changes: Json| {
        storypnt::toolbox::run(&mut agent, "add_proposal", &json!({ "changes": changes }))
            .unwrap()
            .err()
            .unwrap()
    };
    let real = refusal(json!([{ "add": format!("{MARK} guild"), "name": "x" }]));
    let made_up = refusal(json!([{ "add": "Nothing Kind", "name": "x" }]));
    assert_eq!(real, made_up);
    let real = refusal(json!([{ "set": book.mira.as_str(), "field": "Want", "value": "x" }]));
    let made_up = refusal(json!([{ "set": book.mira.as_str(), "field": "Wish", "value": "x" }]));
    assert_eq!(real, made_up);
    assert!(real.contains("kinds and fields by id"), "{real}");

    book.trust().set_direct(&book.key(), true).unwrap();
    let direct = Powers {
        direct: true,
        ..Powers::default()
    };
    let mut writer = Agent::open_granted(&book.path, book.trust(), direct).unwrap();
    let version = |agent: &mut Agent| agent.story_version().unwrap();
    let before = version(&mut writer);
    asked(&mut writer, format!("to stay {MARK}g"));
    let after_right = version(&mut writer);
    asked(&mut writer, "to go".to_string());
    let after_wrong = version(&mut writer);
    assert_eq!((after_right - before, after_wrong - after_right), (1, 1));
}

/// A search without the content power is refused as any tool needing a
/// power is, naming the flag. (Convention A6)
#[test]
fn a_search_without_content_is_refused_naming_the_power() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    let refused = storypnt::toolbox::run(&mut agent, "list", &json!({ "query": "stair" }))
        .unwrap()
        .err()
        .unwrap();
    assert!(
        refused.starts_with("list with query needs --allow-content"),
        "{refused}"
    );
}

/// The contact block, which no agent reads, is shown as kept and nothing more: not whether
/// it is empty, with the content power or without. (AGENT-024, 8.2a)
#[test]
fn a_kept_field_does_not_say_whether_it_is_empty() {
    let book = Book::new();
    let publishing = {
        let mut story = Story::open(&book.path).unwrap();
        story.world().unwrap().objects_of_key("publishing")[0].id.clone()
    };
    for content in [false, true] {
        let mut agent = book.agent(Powers {
            content,
            ..Powers::default()
        });
        let read = storypnt::toolbox::run(&mut agent, "show", &json!({ "object": publishing.as_str() }))
            .unwrap()
            .unwrap();
        let fields = read.json["fields"].as_array().unwrap();
        let contact = fields.iter().find(|field| field["field"] == "contact").unwrap();
        assert_eq!(contact, &json!({ "field": "contact", "kept": true }), "{}", read.json);
    }
}

/// Without the content power, check gives counts alone: which check found
/// what, and at which position, is read from the story. authorship names
/// its scene as scene_id, as every answer does. (AGENT-018)
#[test]
fn without_content_check_gives_counts_alone() {
    let book = Book::new();
    let mut agent = book.agent(Powers::default());
    let checked = storypnt::toolbox::run(&mut agent, "check", &json!({}))
        .unwrap()
        .unwrap();
    assert!(checked.json.get("items").is_none(), "{}", checked.json);
    let findings = checked.json["findings"].as_u64().unwrap();
    // Counted for each kind of check too, adding up to the whole, and
    // naming nothing of the story.
    let by_check = checked.json["by_check"].as_array().unwrap();
    assert!(findings > 0 && !by_check.is_empty(), "{}", checked.json);
    let summed: u64 = by_check.iter().map(|kind| kind["count"].as_u64().unwrap()).sum();
    assert_eq!(summed, findings, "{}", checked.json);
    for kind in by_check {
        assert_eq!(kind.as_object().unwrap().len(), 2, "{kind}");
    }
    assert!(!checked.json.to_string().contains(MARK), "{}", checked.json);

    let mut person = book.agent(Powers::person());
    let checked = storypnt::toolbox::run(&mut person, "check", &json!({}))
        .unwrap()
        .unwrap();
    assert!(checked.json["items"].is_array(), "{}", checked.json);
    let scene = book.stair.as_str();
    let told = storypnt::toolbox::run(&mut person, "authorship", &json!({ "scene": scene }))
        .unwrap()
        .unwrap();
    assert!(
        told.json["scene_id"].is_string() && told.json.get("scene").is_none(),
        "{}",
        told.json
    );
}

/// Without the content power a guess is no oracle either: prose that is
/// the current version word for word is answered as any other prose is,
/// and a choice is refused in the same words whether the option guessed
/// is one of the story's or not. (SAFE-016)
#[test]
fn without_content_a_right_guess_answers_as_a_wrong_one() {
    let book = Book::new();
    let mut story = Story::open(&book.path).unwrap();
    let technique = kind(&mut story, "technique");
    let irony = story.add_object(&technique, "Irony").unwrap();
    drop(story);
    let mut agent = book.agent(Powers::default());
    let current = format!("The stair gave way under {MARK}f.");
    let scene = first_scene(&book);
    let (right, kept_right) = given(&mut agent, "save_prose", &json!({ "scene": scene, "text": current }));
    let (wrong, kept_wrong) = given(
        &mut agent,
        "save_prose",
        &json!({ "scene": scene, "text": "Not what it says." }),
    );
    assert!(kept_right && kept_wrong, "{right}\n{wrong}");
    let shape = |said: &str| {
        let json: Json = serde_json::from_str(said.lines().next().unwrap()).unwrap();
        let changed = &json["changed"];
        let mut keys: Vec<String> = changed.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        (keys, changed["kept"].clone(), changed["current"].clone())
    };
    assert_eq!(shape(&right), shape(&wrong), "{right}\n{wrong}");

    let set = |value: &str| json!({ "changes": [{ "set": irony.as_str(), "field": "sort", "value": value }] });
    let (one, _) = given(&mut agent, "add_proposal", &set("dramatic irony"));
    let (none, _) = given(&mut agent, "add_proposal", &set("no such sort"));
    assert_eq!(one, none);
}
