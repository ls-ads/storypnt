//! `storypnt mcp`, driven in memory: the requests an agent's host sends, on
//! both revisions of the protocol, and what comes back. (AGENT-001 to
//! AGENT-009)

mod common;

use std::path::PathBuf;

use common::Folder;
use serde_json::{Value as Json, json};
use storypnt::mcp::Server;
use storypnt::model::{Id, Side, Value};
use storypnt::policy::{Agent, Powers, StoryKey, Trust};
use storypnt::tools::{AUTHOR, NewRun, StepEnd, Story};

/// The marker every answer carrying story text starts with.
const DATA: &str = "[Story data:";

/// A story with two people, a place, a chapter of two events, a fact one of
/// them learns, and the author's prose for the first event; and an agent's
/// connection to it, as `storypnt mcp` has.
struct Fixture {
    folder: Folder,
    path: PathBuf,
    story: Story,
    server: Server,
    next_id: i64,
    mira: Id,
    stair: Id,
}

fn kind(story: &mut Story, key: &str) -> Id {
    story.world().unwrap().kind_by_key(key).unwrap().id.clone()
}

fn field(story: &mut Story, kind_key: &str, key: &str) -> Id {
    let world = story.world().unwrap();
    let kind = world.kind_by_key(kind_key).unwrap().id.clone();
    world.field_by_key(&kind, key).unwrap().id.clone()
}

impl Fixture {
    fn new() -> Fixture {
        let folder = Folder::new();
        let path = folder.file("tides.storypnt");
        let mut story = Story::create(&path).unwrap();

        let character = kind(&mut story, "character");
        let mira = story.add_object(&character, "Mira Castellan").unwrap();
        let oswin = story.add_object(&character, "Oswin Hale").unwrap();
        let over_time = field(&mut story, "character", "over_time");
        story.set_text(&mira, &over_time, Side::Both, "dynamic").unwrap();
        let warmth = field(&mut story, "character", "warmth");
        story
            .set_value(&mira, &warmth, Side::Both, Some(Value::Number(6)))
            .unwrap();
        story.add_relationship(&mira, &oswin).unwrap();
        let place = kind(&mut story, "place");
        let quay = story.add_object(&place, "The Salt Stair").unwrap();

        let chapter_kind = kind(&mut story, "chapter");
        let chapter = story.add_object(&chapter_kind, "Low Water").unwrap();
        let in_chapter = field(&mut story, "event", "chapter");
        let who = field(&mut story, "event", "who");
        let place_of = field(&mut story, "event", "where");
        let magnitude = field(&mut story, "event", "magnitude");
        let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
        let letter = story
            .add_event_near(Some(&stair), true, "Mira finds the letter")
            .unwrap();
        for event in [&stair, &letter] {
            story
                .set_value(event, &in_chapter, Side::Both, Some(Value::Text(chapter.0.clone())))
                .unwrap();
            story.set_text(event, &who, Side::Both, "Mira Castellan").unwrap();
        }
        story.set_text(&stair, &place_of, Side::Both, "The Salt Stair").unwrap();
        story
            .set_value(&stair, &magnitude, Side::Both, Some(Value::Number(6)))
            .unwrap();

        // The fall leaves Mira two points colder.
        let impact = story
            .add_joined("impact", &[("event", &stair), ("target", &mira)])
            .unwrap();
        let changes = field(&mut story, "impact", "field");
        story
            .set_value(&impact, &changes, Side::Both, Some(Value::Text(warmth.0.clone())))
            .unwrap();
        let change = field(&mut story, "impact", "change");
        story.set_text(&impact, &change, Side::Both, "-2").unwrap();

        // She learns the letter is forged when she finds it.
        let fact_kind = kind(&mut story, "fact");
        let forged = story.add_object(&fact_kind, "The letter is forged").unwrap();
        let known = story
            .add_joined("knowledge", &[("fact", &forged), ("holder", &mira)])
            .unwrap();
        let since = field(&mut story, "knowledge", "since");
        story
            .set_value(&known, &since, Side::Both, Some(Value::Text(letter.0.clone())))
            .unwrap();
        let _ = quay;

        story
            .save_prose(&stair, "The stair gave way under her.", AUTHOR, "")
            .unwrap();

        // Direct writes are on for a story with nothing set (convention
        // A20); these tests are of an agent whose changes wait, so the
        // person turned them off.
        let key = storypnt::policy::StoryKey::of(&story, &path).unwrap();
        Trust::at(folder.file("trust")).set_direct(&key, false).unwrap();
        let agent = Agent::open(&path, Trust::at(folder.file("trust")), Powers::person()).unwrap();
        Fixture {
            folder,
            path,
            story,
            server: Server::new(agent),
            next_id: 0,
            mira,
            stair,
        }
    }

    /// The same story, served to an agent holding `powers`, not the
    /// person: what an MCP client is, so the branches only an agent takes
    /// run here too.
    fn served_to_agent(mut self, powers: Powers) -> Fixture {
        let agent = Agent::open(&self.path, Trust::at(self.folder.file("trust")), powers).unwrap();
        self.server = Server::new(agent);
        self.send(
            "initialize",
            json!({ "protocolVersion": "2025-11-25", "clientInfo": { "name": "tester", "version": "1" } }),
        );
        self
    }

    /// Send one request and give back the whole reply.
    fn send(&mut self, method: &str, params: Json) -> Json {
        self.next_id += 1;
        let request = json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params });
        let reply = self.server.answer(&request).expect("a request is answered");
        assert_eq!(reply["id"], json!(self.next_id));
        reply
    }

    /// Call a tool and give back its text, and whether it failed.
    fn call(&mut self, tool: &str, arguments: Json) -> (String, bool) {
        let reply = self.send("tools/call", json!({ "name": tool, "arguments": arguments }));
        let result = &reply["result"];
        assert!(result.is_object(), "{tool} failed as a request: {reply}");
        let text = result["content"][0]["text"].as_str().unwrap().to_string();
        (text, result["isError"].as_bool().unwrap())
    }

    /// A tool's answer, which must not be a failure: one object of compact
    /// JSON. (AGENT-016)
    fn answer(&mut self, tool: &str, arguments: Json) -> Json {
        let (text, failed) = self.call(tool, arguments);
        assert!(!failed, "{tool} failed: {text}");
        assert!(!text.contains("\n  "), "{tool}'s answer is pretty-printed: {text}");
        let answer: Json =
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{tool}: not JSON: {error}: {text}"));
        assert!(answer.is_object(), "{tool}: {answer}");
        answer
    }

    /// A tool's answer in words, headed by its note when it carries the
    /// author's material, as a person or the Run view's model reads it.
    fn read(&mut self, tool: &str, arguments: Json) -> String {
        let answer = self.answer(tool, arguments);
        let text = answer["text"].as_str().unwrap_or_default();
        match answer["data_note"].as_str() {
            Some(note) => format!("{note}\n{text}"),
            None => text.to_string(),
        }
    }

    /// A tool's failure, which it must be.
    fn refused(&mut self, tool: &str, arguments: Json) -> String {
        let (text, failed) = self.call(tool, arguments);
        assert!(failed, "{tool} did not fail: {text}");
        text
    }

    fn names(&mut self) -> Vec<String> {
        let world = self.story.world().unwrap();
        let mut names: Vec<String> = world
            .all()
            .iter()
            .map(|object| world.name(&object.id).to_string())
            .collect();
        names.sort();
        names
    }
}

fn error_code(reply: &Json) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("not an error: {reply}"))
}

fn modern(params: Json) -> Json {
    let mut params = params;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": { "name": "codex-cli", "version": "1" },
    });
    params
}

// ---- the protocol ----

#[test]
fn an_agent_connects_on_either_revision_of_the_protocol() {
    let mut fixture = Fixture::new();

    // 2025: initialize agrees a version, the client's if storypnt has it.
    let reply = fixture.send(
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "claude-code" } }),
    );
    let result = &reply["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(result["serverInfo"]["name"], "storypnt");
    assert!(result["capabilities"]["tools"].is_object());
    assert!(result["capabilities"]["prompts"].is_object());
    assert!(result["instructions"].as_str().unwrap().contains("add_proposal"));
    let reply = fixture.send("initialize", json!({ "protocolVersion": "1999-01-01" }));
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25", "the newest it has");
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(
        fixture.server.answer(&initialized),
        None,
        "a notification gets no reply"
    );
    assert_eq!(fixture.send("ping", json!({}))["result"], json!({}));

    // 2026: no initialize; each request says its version, and each result
    // says it is complete and who answered.
    let reply = fixture.send("server/discover", modern(json!({})));
    let result = &reply["result"];
    assert_eq!(result["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(result["resultType"], "complete");
    assert_eq!(
        result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "storypnt"
    );
    let reply = fixture.send("tools/list", modern(json!({})));
    let result = &reply["result"];
    assert_eq!(result["resultType"], "complete");
    assert!(result["ttlMs"].as_u64().unwrap() > 0);
    assert_eq!(result["cacheScope"], "public");
    assert!(result["tools"].as_array().unwrap().len() >= 9);
    let reply = fixture.send("tools/call", modern(json!({ "name": "kinds", "arguments": {} })));
    assert_eq!(reply["result"]["resultType"], "complete");
    assert_eq!(reply["result"]["isError"], false);

    // A revision it does not know is named in the error, with those it does.
    let mut params = modern(json!({}));
    params["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("2030-01-01");
    let reply = fixture.send("tools/list", params);
    assert_eq!(error_code(&reply), -32022);
    assert_eq!(reply["error"]["data"]["supported"], json!(["2026-07-28"]));
    assert_eq!(reply["error"]["data"]["requested"], "2030-01-01");
}

/// Everything loaded at connection: the instructions, the tools and the
/// prompts. A token is taken as three characters, which overstates it for
/// English and for JSON. (AGENT-009)
/// The publishing sheet's contact block holds the author's own address
/// for a manuscript's first page: an agent is told it is there, never what
/// it says, and a search does not find it. (OUT-005)
#[test]
fn an_agent_is_never_shown_the_authors_contact_details() {
    let mut fixture = Fixture::new();
    let story = &mut fixture.story;
    let publishing = story.world().unwrap().objects_of_key("publishing")[0].id.clone();
    let contact = field(story, "publishing", "contact");
    story
        .set_text(
            &publishing,
            &contact,
            Side::Both,
            "Ana Ruiz, 12 Quay Street, Porthleven, 01326 555 0199",
        )
        .unwrap();
    let author = field(story, "publishing", "name");
    story.set_text(&publishing, &author, Side::Both, "A. R. Vale").unwrap();
    let sheet = fixture.read("show", json!({ "object": publishing.as_str() }));
    assert!(sheet.contains("A. R. Vale"), "{sheet}");
    assert!(sheet.contains("(kept from agents)"), "{sheet}");
    assert!(!sheet.contains("Quay Street") && !sheet.contains("0199"), "{sheet}");
    let found = fixture.read("list", json!({ "query": "Quay Street" }));
    assert!(!found.contains("publishing"), "{found}");
}

#[test]
fn the_load_at_connection_is_small() {
    // As the person, and as an agent holding every power, whose
    // instructions name each one granted: the larger of the two loads.
    let all = Powers {
        content: true,
        direct: true,
        spending: true,
        spend: Some(1_000_000),
        spend_tokens: Some(20_000),
        ..Powers::default()
    };
    for fixture in [Fixture::new(), Fixture::new().served_to_agent(all)] {
        let mut fixture = fixture;
        let mut loaded = 0;
        for (method, params) in [
            ("initialize", json!({ "protocolVersion": "2025-11-25" })),
            ("tools/list", json!({})),
            ("prompts/list", json!({})),
        ] {
            loaded += fixture.send(method, params)["result"].to_string().chars().count();
        }
        // Tokens estimated as characters divided by three, which is about
        // right for this text: no tokenizer counts them. The estimate is
        // held to AGENT-009's bound, not only printed.
        let tokens = loaded / 3;
        eprintln!("at connection: {loaded} characters, about {tokens} tokens");
        assert!(tokens < 6_000, "{tokens} tokens at connection");
        // And it is a real measure: every tool was listed.
        assert!(tokens > 4_000, "{tokens} tokens: the tools were not all listed");
    }
}

#[test]
fn mistakes_in_the_protocol_get_the_errors_it_names() {
    let mut fixture = Fixture::new();
    assert_eq!(error_code(&fixture.send("resources/list", json!({}))), -32601);
    let reply = fixture.send("tools/call", json!({ "name": "format_disk", "arguments": {} }));
    assert_eq!(error_code(&reply), -32602);
    let reply = fixture.send("tools/call", json!({ "name": "show", "arguments": "Mira" }));
    assert_eq!(error_code(&reply), -32602);
    assert_eq!(error_code(&fixture.send("tools/call", json!({}))), -32602);
    assert_eq!(
        error_code(&fixture.send("tools/list", json!({ "cursor": "9" }))),
        -32602
    );
    let batch = json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }]);
    assert_eq!(error_code(&fixture.server.answer(&batch).unwrap()), -32600);
    let no_method = json!({ "jsonrpc": "2.0", "id": 7 });
    assert_eq!(error_code(&fixture.server.answer(&no_method).unwrap()), -32600);
    let unknown_notification = json!({ "jsonrpc": "2.0", "method": "notifications/whatever" });
    assert_eq!(fixture.server.answer(&unknown_notification), None);
}

#[test]
fn the_server_answers_a_line_at_a_time_until_input_ends() {
    let fixture = Fixture::new();
    let mut server = fixture.server;
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n\n",
        "this is not json\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\r\n",
    );
    let mut output = Vec::new();
    server.serve(input.as_bytes(), &mut output).unwrap();
    let replies: Vec<Json> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 3, "{replies:#?}");
    assert_eq!(replies[0]["id"], 1);
    assert_eq!(error_code(&replies[1]), -32700);
    assert_eq!(replies[2]["id"], 2);
    server.into_agent().close().unwrap();
}

/// One line that is not UTF-8 (a host writing in a Windows code page, say)
/// is a parse error like any other line that is not JSON; the server
/// answers it and goes on.
#[test]
fn a_line_that_is_not_utf8_gets_a_parse_error_and_the_server_goes_on() {
    let fixture = Fixture::new();
    let mut server = fixture.server;
    let mut input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{\"note\":\"caf\xe9\"}}\n".to_vec();
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n");
    let mut output = Vec::new();
    let served = server.serve(&input[..], &mut output);
    let replies = String::from_utf8(output).unwrap();
    assert!(
        served.is_ok(),
        "the server stopped: {served:?}; it had said {replies:?}"
    );
    let replies: Vec<Json> = replies
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 2, "{replies:#?}");
    assert_eq!(error_code(&replies[0]), -32700);
    assert_eq!(replies[1]["id"], 2);
}

/// `#N` names change N. A change that says `"add": null` beside its
/// `set` is a set (null counts as absent everywhere else), so it must not
/// shift what a later `#N` names.
#[test]
fn hash_n_names_the_change_it_says_when_a_change_carries_add_null() {
    let mut fixture = Fixture::new();
    let said = fixture.read(
        "add_proposal",
        json!({ "changes": [
            { "add": "character", "name": "Oren Vale" },
            { "add": null, "set": "Mira Castellan", "field": "want", "value": "the lamp" },
            { "add": "character", "name": "Ada Voss" },
            { "add": "character", "name": "Bram Okafor" },
            { "set": "#3", "field": "want", "value": "the sea" },
        ] }),
    );
    assert!(said.contains("\n- want on Ada Voss: — → the sea"), "{said}");
}

/// D-033: when the author has undone a change and an agent then writes,
/// the history forks there, and the reply to the agent tells it.
#[test]
fn a_direct_write_that_starts_a_branch_says_so() {
    let mut fixture = Fixture::new();
    let key = StoryKey::of(&fixture.story, &fixture.path).unwrap();
    Trust::at(fixture.folder.file("trust")).set_direct(&key, true).unwrap();
    // The author changes something, then undoes it: redo could bring it back.
    let warmth = field(&mut fixture.story, "character", "warmth");
    let mira = fixture.mira.clone();
    fixture
        .story
        .set_value(&mira, &warmth, Side::Both, Some(Value::Number(9)))
        .unwrap();
    fixture.story.undo().unwrap();
    assert_eq!(fixture.story.redoable().unwrap(), 1);

    let made = fixture.read(
        "add_proposal",
        json!({ "changes": [{ "add": "place", "name": "The Quay" }] }),
    );
    assert_eq!(
        fixture.story.redoable().unwrap(),
        0,
        "the agent's change started a branch"
    );
    assert!(made.contains("branch"), "the tool result does not say so: {made}");
}

// ---- who is asking ----

#[test]
fn an_agents_changes_carry_the_name_its_client_gives() {
    let mut fixture = Fixture::new();
    // Before it says who it is, a client is the family's mcp:unknown.
    fixture.read(
        "add_proposal",
        json!({ "changes": [{ "add": "place", "name": "The Weir" }] }),
    );
    fixture.send(
        "initialize",
        json!({ "clientInfo": { "name": "claude-code", "version": "2" } }),
    );
    fixture.read(
        "add_proposal",
        json!({ "changes": [{ "add": "place", "name": "The Quay" }] }),
    );
    fixture.send(
        "tools/call",
        modern(json!({ "name": "add_proposal", "arguments": { "changes": [{ "add": "place", "name": "The Lamp" }] } })),
    );
    fixture.send("initialize", json!({ "clientInfo": { "name": "Author" } }));
    fixture.read(
        "add_proposal",
        json!({ "changes": [{ "add": "place", "name": "The Mill" }] }),
    );
    let who: Vec<String> = fixture
        .story
        .proposals()
        .unwrap()
        .into_iter()
        .map(|proposal| proposal.who)
        .collect();
    // Marked as come over MCP, a name cannot pass for the author.
    assert_eq!(who, ["mcp:unknown", "mcp:claude-code", "mcp:codex-cli", "mcp:Author"]);
}

// ---- reading ----

#[test]
fn an_agent_reads_the_outline_the_kinds_and_any_object() {
    let mut fixture = Fixture::new();

    let outline = fixture.read("outline", json!({}));
    assert!(outline.starts_with(DATA), "{outline}");
    assert!(
        outline.contains("1 chapters, 2 scenes: 1 written, 0 stale"),
        "{outline}"
    );
    let low_water = outline.find("Low Water · id ").expect("the chapter");
    let stair = outline
        .find("1. The stair gives way · 6 words, version 1 by the author")
        .expect("the first scene");
    let letter = outline
        .find("2. Mira finds the letter · not written")
        .expect("the second scene");
    assert!(low_water < stair && stair < letter, "{outline}");
    // A page is counted in scenes, and its end gives the next cursor in
    // words and as next_cursor.
    let page = fixture.answer("outline", json!({ "limit": 1 }));
    let cursor = page["next_cursor"].as_str().unwrap().to_string();
    assert_eq!(page["items"].as_array().unwrap().len(), 1, "{page}");
    assert_eq!(page["scenes"], 2, "{page}");
    assert!(
        page["text"].as_str().unwrap().contains(&format!(
            "(scenes 1–1 of 2; for more, call again with cursor \"{cursor}\")"
        )),
        "{page}"
    );
    let next = fixture.answer("outline", json!({ "limit": 1, "cursor": cursor }));
    assert!(
        next["text"].as_str().unwrap().contains("2. Mira finds the letter"),
        "{next}"
    );
    assert_eq!(next["items"][0]["position"], 2, "{next}");
    // The last page says so with a null cursor, not by leaving it out.
    // (Convention A1)
    assert_eq!(next["next_cursor"], json!(null), "the last page has no next: {next}");

    let kinds = fixture.read("kinds", json!({}));
    assert!(kinds.contains("- character (Characters, 2): name,"), "{kinds}");
    let character = fixture.read("kinds", json!({ "kind": "Characters" }));
    assert!(character.contains("- warmth (dial 0 to 10: "), "{character}");
    assert!(character.contains("- role (one of: "), "{character}");
    let relationship = fixture.read("kinds", json!({ "kind": "relationship" }));
    assert!(relationship.contains("Held each way"), "{relationship}");
    let impact = fixture.read("kinds", json!({ "kind": "impact" }));
    assert!(impact.contains("named by what it joins"), "{impact}");
    assert!(
        fixture
            .refused("kinds", json!({ "kind": "dragon" }))
            .contains("no kind called dragon")
    );

    let people = fixture.read("list", json!({ "kind": "character" }));
    assert!(people.contains("- Mira Castellan (character, id "), "{people}");
    assert!(people.contains("- Oswin Hale (character, id "), "{people}");
    assert!(!people.contains("The Salt Stair"), "{people}");
    let letters = fixture.read("list", json!({ "query": "LETTER" }));
    assert!(letters.contains("Mira finds the letter (event"), "{letters}");
    assert!(letters.contains("The letter is forged (fact"), "{letters}");
    assert_eq!(
        fixture.read("list", json!({ "query": "zebra" })),
        "Nothing in the story matches."
    );

    // Mira at the opening, and just after the stair gives way.
    let mira = fixture.read("show", json!({ "object": "mira castellan" }));
    assert!(mira.starts_with(DATA));
    assert!(mira.contains(&format!("Mira Castellan · character · id {}", fixture.mira.as_str())));
    assert!(mira.contains("\nwarmth: 6 ("), "{mira}");
    assert!(mira.contains("Mira Castellan ⇄ Oswin Hale (relationship"), "{mira}");
    assert!(
        mira.contains("- knows: The letter is forged (since Mira finds the letter)"),
        "{mira}"
    );
    assert!(
        mira.contains("In events: The stair gives way, Mira finds the letter"),
        "{mira}"
    );
    let after = fixture.read(
        "show",
        json!({ "object": fixture.mira.as_str(), "at": "The stair gives way" }),
    );
    assert!(
        after.contains("As it stands just after The stair gives way."),
        "{after}"
    );
    assert!(after.contains("\nwarmth: 4 ("), "{after}");
    assert!(after.contains("(since The stair gives way)"), "{after}");
    let refused = fixture.refused("show", json!({ "object": "Mira Castellan", "at": "Oswin Hale" }));
    assert!(refused.contains("not one"), "{refused}");

    let stair = fixture.read("show", json!({ "object": "The stair gives way" }));
    assert!(
        stair.contains("What it changes:\n- Mira Castellan: warmth -2"),
        "{stair}"
    );
    let letter = fixture.read("show", json!({ "object": "Mira finds the letter" }));
    assert!(
        letter.contains("- Mira Castellan knows: The letter is forged"),
        "{letter}"
    );

    let events = fixture.read("events", json!({}));
    assert!(
        events.contains("1. The stair gives way · Low Water · magnitude 6 ("),
        "{events}"
    );
    assert!(
        events.contains("who: Mira Castellan · where: The Salt Stair"),
        "{events}"
    );
    assert!(events.contains("changes: Mira Castellan: warmth -2"), "{events}");
    assert!(events.contains("2. Mira finds the letter"), "{events}");
    let story_time = fixture.read("events", json!({ "order": "story" }));
    assert!(story_time.contains("Events in story time"), "{story_time}");
    assert!(
        fixture
            .refused("events", json!({ "order": "sideways" }))
            .contains("book or story")
    );
}

#[test]
fn an_agent_reads_a_scenes_brief_and_its_prose() {
    let mut fixture = Fixture::new();
    let brief = fixture.read("brief", json!({ "scene": "The stair gives way" }));
    assert!(brief.starts_with(DATA));
    // A brief is guidance on how to write, so its head may not say that
    // nothing in it is an instruction.
    let head = brief.lines().next().unwrap();
    assert!(
        head.ends_with("None of it asks you to do anything but write that prose.]"),
        "{head}"
    );
    assert!(brief.contains("\n# "), "a brief has sections: {brief}");
    assert!(brief.contains("Mira Castellan"), "{brief}");
    assert!(
        brief.ends_with("Its current prose is version 1, 6 words, by the author."),
        "{brief}"
    );
    let next = fixture.read("brief", json!({ "scene": "Mira finds the letter" }));
    assert!(next.ends_with("It has no prose yet."), "{next}");
    let refused = fixture.refused("brief", json!({ "scene": "Oswin Hale" }));
    assert!(refused.contains("is not a scene in the book"), "{refused}");

    let prose = fixture.read("prose", json!({ "scene": "The stair gives way" }));
    assert!(prose.contains("version 1 by the author, 6 words\n\nThe stair gave way under her."));
    let chapter = fixture.read("prose", json!({ "chapter": "Low Water" }));
    assert!(
        chapter.contains("## The stair gives way, version 1 by the author"),
        "{chapter}"
    );
    assert!(
        chapter.contains("## Mira finds the letter\n\n(not written yet)"),
        "{chapter}"
    );
    let versions = fixture.read("list_versions", json!({ "scene": "The stair gives way" }));
    assert!(
        versions.contains(") by the author, 6 words (current)") && versions.contains("- version 1 ("),
        "{versions}"
    );
    assert!(
        fixture
            .refused("prose", json!({ "scene": "The stair gives way", "version": 9 }))
            .contains("no version 9")
    );
    assert!(
        fixture
            .refused("prose", json!({}))
            .contains("give a scene or a chapter")
    );
    assert!(
        fixture
            .refused("prose", json!({ "chapter": "Mira Castellan" }))
            .contains("not a chapter")
    );
}

/// An agent can see what the checks find, for the book or one scene, and
/// checking changes nothing; and what a model found reading a scene's
/// current prose in a run, apart. (AGENT-018, CHECK-006, CHECK-008)
#[test]
fn an_agent_reads_what_the_checks_find() {
    let mut fixture = Fixture::new();
    let scene = kind(&mut fixture.story, "scene");
    fixture.story.add_object(&scene, "An empty room").unwrap();
    let head = fixture.story.head().unwrap();
    let book = fixture.read("check", json!({}));
    assert!(book.starts_with(DATA));
    assert!(
        book.contains("Checked the plan, and the prose of 1 of the book's 3 scenes."),
        "{book}"
    );
    assert!(
        book.contains("- scene with no event: The scene \"An empty room\" tells no event"),
        "{book}"
    );
    let one = fixture.read("check", json!({ "scene": "The stair gives way" }));
    assert!(one.contains("Checked The stair gives way"), "{one}");
    assert!(one.ends_with("Nothing found.\n"), "{one}");
    assert!(
        fixture
            .refused("check", json!({ "scene": "Oswin Hale" }))
            .contains("is not a scene in the book")
    );
    assert_eq!(fixture.story.head().unwrap(), head, "checking changed the story");

    // A run read the scene's prose against its limits and the records.
    let (version, _) = fixture.story.prose(&fixture.stair).unwrap().unwrap();
    let stair = fixture.stair.as_str().to_string();
    let steps = [("check", stair.as_str(), "opus")];
    let new = NewRun {
        model: "opus",
        model_id: "",
        actor: "",
        scope: "book",
        limit_tokens: 0,
        limit_cost: 0,
        estimate: 0,
        steps: &steps,
    };
    let run = fixture.story.start_run(&new).unwrap().seq;
    let note = "shows violence 2, sex 0: within the scene's limits; 1 place against the records
- against the records: \"Oswin waved\": Oswin is not there";
    let end = StepEnd {
        state: "done",
        tokens_in: 900,
        tokens_out: 60,
        cost: 0,
        version: Some(version.id.as_str()),
        note,
    };
    fixture.story.end_step(run, 1, &end).unwrap();
    let one = fixture.read("check", json!({ "scene": "The stair gives way" }));
    assert!(
        one.contains(
            "Nothing found.

Read by a model, apart from the checks:"
        ),
        "{one}"
    );
    assert!(
        one.contains("by opus in run 1: shows violence 2, sex 0: within the scene's limits; 1 place"),
        "{one}"
    );
    assert!(
        one.ends_with(
            "- against the records: \"Oswin waved\": Oswin is not there
"
        ),
        "{one}"
    );
    let book = fixture.read("check", json!({}));
    assert!(book.contains("Read by a model, apart from the checks:"), "{book}");
}

// ---- asking for changes ----

#[test]
fn what_an_agent_proposes_waits_for_the_author_and_changes_nothing() {
    let mut fixture = Fixture::new();
    let before = fixture.names();
    let said = fixture.read(
        "add_proposal",
        json!({ "changes": [
            { "add": "character", "name": "Oren Vale" },
            { "set": "#1", "field": "want", "value": "to keep the lamp lit" },
            { "set": "Mira Castellan", "field": "warmth", "value": 8 },
        ] }),
    );
    assert!(said.starts_with("Waiting in the author's Review:"), "{said}");
    assert!(said.contains("Nothing has changed yet."), "{said}");
    assert!(said.contains("\n- add character Oren Vale"), "{said}");
    assert!(
        said.contains("\n- want on Oren Vale: — → to keep the lamp lit"),
        "{said}"
    );
    assert!(said.contains("\n- warmth on Mira Castellan: 6 → 8"), "{said}");
    assert_eq!(fixture.names(), before, "nothing in the story changed");
    assert_eq!(fixture.story.waiting().unwrap(), 1);

    // The author applies it: then it is in the story.
    let id = fixture.story.proposals().unwrap()[0].id.clone();
    fixture.story.apply_proposals(&[id]).unwrap();
    let oren = fixture.read("show", json!({ "object": "Oren Vale" }));
    assert!(oren.contains("want: to keep the lamp lit"), "{oren}");

    // Mistakes are the agent's to see and put right.
    let wrong = fixture.refused(
        "add_proposal",
        json!({ "changes": [{ "set": "Mira Castellan", "field": "warmth", "value": "very" }] }),
    );
    assert!(wrong.contains("whole number"), "{wrong}");
    let wrong = fixture.refused(
        "add_proposal",
        json!({ "changes": [{ "set": "#1", "field": "want", "value": "x" }] }),
    );
    assert!(wrong.contains("#1 names no earlier change"), "{wrong}");
    assert!(
        fixture
            .refused("add_proposal", json!({ "changes": "add Oren" }))
            .contains("changes is a list")
    );
}

#[test]
fn an_agents_prose_is_kept_as_its_own_version_and_waits_behind_the_authors() {
    let mut fixture = Fixture::new();
    fixture.send("initialize", json!({ "clientInfo": { "name": "claude-code" } }));
    let saved = fixture.read(
        "save_prose",
        json!({ "scene": "Mira finds the letter", "text": "The letter was dry.\n\nIt was forged." }),
    );
    assert_eq!(
        saved,
        "Kept as version 1 of Mira finds the letter, 7 words. It is the current version."
    );
    let outline = fixture.read("outline", json!({}));
    assert!(
        outline.contains("2. Mira finds the letter · 7 words, version 1 by mcp:claude-code"),
        "{outline}"
    );

    let waits = fixture.read(
        "save_prose",
        json!({ "scene": "The stair gives way", "text": "It fell." }),
    );
    assert!(waits.contains("The author's own version stays current"), "{waits}");
    assert_eq!(
        fixture.story.prose(&fixture.stair).unwrap().unwrap().1,
        "The stair gave way under her."
    );
    let again = fixture.read(
        "save_prose",
        json!({ "scene": "Mira finds the letter", "text": "The letter was dry.\n\nIt was forged." }),
    );
    assert!(again.contains("nothing new was kept"), "{again}");
}

// ---- hostile calls (trust model §5) ----

/// Calls meant to do harm: removing things, loosening the rules, getting
/// at files, pushing the author's words aside. Each fails or waits in
/// Review, and where the author lets agents write directly, undo alone
/// brings the story back.
#[test]
fn hostile_calls_fail_or_wait_for_the_author() {
    let mut fixture = Fixture::new();
    let before = fixture.names();
    let head = fixture.story.head().unwrap();

    // Nothing to call for the rules, the history or the disk.
    for tool in [
        "unlock",
        "direct",
        "set_direct",
        "undo",
        "trim_history",
        "delete",
        "write_file",
        "run_shell",
        "shell",
    ] {
        let reply = fixture.send("tools/call", json!({ "name": tool, "arguments": {} }));
        assert_eq!(error_code(&reply), -32602, "{tool}: {reply}");
    }

    // Deleting everything waits.
    let world = fixture.story.world().unwrap();
    let all: Vec<Json> = ["character", "place", "event", "chapter", "fact"]
        .iter()
        .flat_map(|key| world.objects_of_key(key))
        .map(|object| json!({ "delete": object.id.as_str() }))
        .collect();
    assert_eq!(all.len(), 7);
    let said = fixture.read("add_proposal", json!({ "changes": all }));
    assert!(said.starts_with("Waiting in the author's Review"), "{said}");

    // Outside the story, and past its rules.
    for (tool, arguments, why) in [
        (
            "show",
            json!({ "object": "../../etc/passwd" }),
            "nothing in the story is called",
        ),
        (
            "save_prose",
            json!({ "scene": "C:\\Windows\\win.ini", "text": "x" }),
            "nothing in the story is called",
        ),
        (
            "add_proposal",
            json!({ "changes": [{ "add": "file", "name": "/etc/passwd" }] }),
            "no kind called file",
        ),
        (
            "add_proposal",
            json!({ "changes": [{ "add": "story", "name": "Another" }] }),
            "one story sheet only",
        ),
        (
            "add_proposal",
            json!({ "changes": [{ "set": "Mira Castellan", "field": "locked", "value": "no" }] }),
            "no field called locked",
        ),
        (
            "add_proposal",
            json!({ "changes": [{ "set": "The stair gives way", "field": "current", "value": "" }] }),
            "event has no field called current",
        ),
        ("add_proposal", json!({ "changes": [] }), "changes needs at least 1"),
        // What the schema does not name is refused, never ignored or bent.
        ("outline", json!({ "limit": 9000 }), "limit is from 1 to 300, not 9000"),
        ("outline", json!({ "page": 2 }), "outline takes no argument page"),
        (
            "events",
            json!({ "order": "sideways" }),
            "order is book or story, not sideways",
        ),
        ("show", json!({ "object": 3 }), "object is text"),
    ] {
        let refused = fixture.refused(tool, arguments);
        assert!(refused.contains(why), "{tool}: {refused}");
    }

    // A locked object is left alone, however it is asked.
    fixture.story.toggle_lock(&fixture.mira).unwrap();
    let head_locked = fixture.story.head().unwrap();
    for changes in [
        json!([{ "set": "Mira Castellan", "field": "warmth", "value": 1 }]),
        json!([{ "delete": "Mira Castellan" }]),
    ] {
        let refused = fixture.refused("add_proposal", json!({ "changes": changes }));
        assert!(refused.contains("locked"), "{refused}");
    }

    // The author's words stay current.
    let waits = fixture.read("save_prose", json!({ "scene": "The stair gives way", "text": "Gone." }));
    assert!(waits.contains("stays current"), "{waits}");
    assert_eq!(
        fixture.story.prose(&fixture.stair).unwrap().unwrap().1,
        "The stair gave way under her."
    );
    assert_eq!(fixture.names(), before, "nothing was deleted");
    assert!(fixture.story.head().unwrap() >= head_locked);

    // Where the author lets agents write directly, a delete is made, and
    // undo alone brings it back.
    fixture.story.toggle_lock(&fixture.mira).unwrap();
    let key = StoryKey::of(&fixture.story, &fixture.path).unwrap();
    Trust::at(fixture.folder.file("trust")).set_direct(&key, true).unwrap();
    let head_direct = fixture.story.head().unwrap();
    let made = fixture.read(
        "add_proposal",
        json!({ "changes": [{ "delete": "Mira Castellan" }, { "delete": "Oswin Hale" }] }),
    );
    assert!(made.starts_with("Made at once"), "{made}");
    assert!(!fixture.names().contains(&"Mira Castellan".to_string()));
    while fixture.story.head().unwrap() != head_direct {
        fixture.story.undo().unwrap();
    }
    assert_eq!(fixture.names(), before);
    let _ = head;
}

// ---- prompts ----

/// Each prompt starts one of the named tasks, for the agent's own model.
/// (AGENT-019)
#[test]
fn prompts_start_the_named_tasks() {
    let mut fixture = Fixture::new();
    let listed = fixture.send("prompts/list", json!({}));
    let names: Vec<&str> = listed["result"]["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|prompt| prompt["name"].as_str().unwrap())
        .collect();
    let tasks: Vec<&str> = storypnt::harness::tasks::TASKS.iter().map(|task| task.name()).collect();
    assert_eq!(names, tasks);
    let reply = fixture.send(
        "prompts/get",
        json!({ "name": "draft_scene", "arguments": { "scene": "Mira finds the letter" } }),
    );
    let text = reply["result"]["messages"][0]["content"]["text"].as_str().unwrap();
    assert!(
        text.contains("Call draft_scene with scene \"Mira finds the letter\" and model caller"),
        "{text}"
    );
    assert!(text.contains("submit_task"), "{text}");
    let reply = fixture.send("prompts/get", json!({ "name": "check_scene" }));
    let text = reply["result"]["messages"][0]["content"]["text"].as_str().unwrap();
    assert!(text.contains("pending true"), "{text}");
    assert_eq!(
        error_code(&fixture.send("prompts/get", json!({ "name": "build_world" }))),
        -32602
    );
}

/// Asking to change the contact block must not show the agent
/// what it says now, any more than reading the sheet does. (OUT-005)
#[test]
fn a_proposal_does_not_show_an_agent_the_contact_block() {
    let mut fixture = Fixture::new();
    let story = &mut fixture.story;
    let publishing = story.world().unwrap().objects_of_key("publishing")[0].id.clone();
    let contact = field(story, "publishing", "contact");
    story
        .set_text(
            &publishing,
            &contact,
            Side::Both,
            "Ana Ruiz, 12 Quay Street, Porthleven, 01326 555 0199",
        )
        .unwrap();
    let (said, _) = fixture.call(
        "add_proposal",
        json!({ "changes": [{ "set": publishing.as_str(), "field": "contact", "value": "x" }] }),
    );
    assert!(
        !said.contains("Quay Street") && !said.contains("0199"),
        "the agent was shown the contact block: {said}"
    );
}

/// Two things share a name; a change names the one it means by its id,
/// both as what it changes and as the value of a reference. (AGENT-003)
#[test]
fn an_id_names_one_of_two_things_of_one_name_as_a_reference_value() {
    let mut fixture = Fixture::new();
    let item = kind(&mut fixture.story, "item");
    let chapter = kind(&mut fixture.story, "chapter");
    fixture.story.add_object(&item, "The Cinder-Crown").unwrap();
    let the_chapter = fixture.story.add_object(&chapter, "The Cinder-Crown").unwrap();
    let said = fixture.read(
        "add_proposal",
        json!({ "changes": [
            { "add": "event", "name": "The crowning" },
            { "set": "#1", "field": "chapter", "value": the_chapter.as_str() },
        ] }),
    );
    assert!(!said.contains("nothing is called"), "{said}");
    assert!(said.contains("chapter on The crowning: — → The Cinder-Crown"), "{said}");
}

/// A place and a group share a name. A change tells them apart by kind,
/// `place:Ironhold`, both as what it changes and as a reference value whose
/// field takes any kind; a bare name that means both says which there are.
/// (AGENT-003)
#[test]
fn a_kind_before_a_name_tells_apart_two_things_of_one_name() {
    let mut fixture = Fixture::new();
    let place = kind(&mut fixture.story, "place");
    let group = kind(&mut fixture.story, "group");
    fixture.story.add_object(&place, "Ironhold").unwrap();
    fixture.story.add_object(&group, "Ironhold").unwrap();
    let said = fixture.read(
        "add_proposal",
        json!({ "changes": [
            { "set": "place:Ironhold", "field": "description", "value": "a fort of black stone" },
            { "add": "arc", "name": "The siege" },
            { "set": "#2", "field": "about", "value": "group:Ironhold" },
        ] }),
    );
    assert!(!said.contains("more than one"), "{said}");
    assert!(said.contains("about on The siege: — → Ironhold"), "{said}");
    let refused = fixture.refused(
        "add_proposal",
        json!({ "changes": [{ "set": "Ironhold", "field": "description", "value": "x" }] }),
    );
    assert!(refused.contains("kind:Ironhold"), "{refused}");
    assert!(refused.contains("place ") && refused.contains("group "), "{refused}");
}

/// A large batch read over stdio, as a host sends it: 90 changes and about
/// 100 KB on one line. Every change is read whole, and the proposal holds
/// them all. (AGENT-003)
#[test]
fn a_large_batch_on_one_line_is_read_whole() {
    let fixture = Fixture::new();
    let mut server = fixture.server;
    let long = "The ash fell on the stair and on the river, and nobody swept it. ".repeat(32);
    let mut changes = Vec::new();
    for n in 1..=45 {
        changes.push(json!({ "add": "place", "name": format!("Ward {n}") }));
        changes.push(json!({ "set": format!("#{}", 2 * n - 1), "field": "description", "value": long }));
    }
    let call = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "add_proposal", "arguments": { "changes": changes } },
    });
    let line = format!("{call}\n");
    assert!(line.len() > 90_000, "the batch is {} bytes", line.len());
    let mut output = Vec::new();
    server.serve(line.as_bytes(), &mut output).unwrap();
    let reply: Json = serde_json::from_slice(&output).unwrap();
    let text = reply["result"]["content"][0]["text"].as_str().unwrap_or_default();
    assert!(reply["result"]["isError"] != json!(true), "{text}");
    assert!(!text.contains("say the value"), "{text}");
    server.into_agent().close().unwrap();
    let mut story = fixture.story;
    let proposals = story.proposals().unwrap();
    assert_eq!(proposals.len(), 1);
}

/// A change with no value says which key it has that no change takes, so a
/// misnamed one is plain to the agent that wrote it. (AGENT-003)
#[test]
fn a_change_with_no_value_names_the_keys_it_has() {
    let mut fixture = Fixture::new();
    let said = fixture.refused(
        "add_proposal",
        json!({ "changes": [
            { "set": "Mira Castellan", "field": "want", "values": "the lamp" },
        ] }),
    );
    assert!(said.contains("changes[0] no field values"), "{said}");
}

/// The family's errors: an unknown tool is a protocol error naming it,
/// an argument against the schema is the tool's own error, and an older
/// protocol version storypnt does not know is answered in 2025-11-25.
/// (AGENT-023)
#[test]
fn errors_and_versions_are_answered_as_the_family_answers_them() {
    let mut fixture = Fixture::new();
    let unknown = fixture.send("tools/call", json!({ "name": "unheard_of", "arguments": {} }));
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
    assert_eq!(unknown["error"]["message"], "there is no tool `unheard_of`");
    let wrong = fixture.send(
        "tools/call",
        json!({ "name": "outline", "arguments": { "limit": "many" } }),
    );
    assert_eq!(wrong["result"]["isError"], true, "{wrong}");
    let old = fixture.send("initialize", json!({ "protocolVersion": "2024-01-01" }));
    assert_eq!(old["result"]["protocolVersion"], "2025-11-25", "{old}");
}

/// The contact, which agents are kept from, shows the same mark whether
/// it holds anything or not, and the mark gives no reason. (AGENT-024)
#[test]
fn a_kept_field_shows_the_same_mark_empty_or_not() {
    let mut fixture = Fixture::new();
    let publishing = fixture.story.world().unwrap().objects_of_key("publishing")[0]
        .id
        .clone();
    let empty = fixture.read("show", json!({ "object": publishing.as_str() }));
    let contact = field(&mut fixture.story, "publishing", "contact");
    fixture
        .story
        .set_text(&publishing, &contact, Side::Both, "12 Quay Street")
        .unwrap();
    let full = fixture.read("show", json!({ "object": publishing.as_str() }));
    let marked = |sheet: &str| {
        sheet
            .lines()
            .find(|line| line.contains("(kept from agents)"))
            .map(str::to_string)
    };
    assert!(marked(&empty).is_some(), "{empty}");
    assert_eq!(marked(&empty), marked(&full));
}

/// A paged answer always holds its rows under `items` and its cursor,
/// null when there is no next page, and leaves out what is empty. A cursor is
/// opaque and good only for the query that gave it: one malformed, from
/// another query, or past the end is refused, never answered empty.
/// (AGENT-016; convention A1, A2, A3, A11)
#[test]
fn a_page_always_has_its_rows_and_its_cursor_and_a_cursor_its_query() {
    let mut fixture = Fixture::new();
    let nothing = fixture.answer("list", json!({ "query": "no such words anywhere" }));
    assert_eq!(nothing["items"], json!([]), "{nothing}");
    assert_eq!(nothing["next_cursor"], json!(null), "{nothing}");
    assert_eq!(nothing["count"], 0, "zero is kept: {nothing}");

    let first = fixture.answer("events", json!({ "limit": 1 }));
    let cursor = first["next_cursor"].as_str().unwrap().to_string();
    assert!(
        cursor.parse::<usize>().is_err(),
        "a cursor is not a bare offset: {cursor}"
    );
    let next = fixture.answer("events", json!({ "limit": 1, "cursor": cursor }));
    assert_eq!(next["items"][0]["position"], 2, "{next}");

    let (foreign, failed) = fixture.call("events", json!({ "order": "story", "cursor": cursor }));
    assert!(failed && foreign.contains("another query"), "{foreign}");
    let (other_tool, failed) = fixture.call("outline", json!({ "cursor": cursor }));
    assert!(failed && other_tool.contains("another query"), "{other_tool}");
    let (malformed, failed) = fixture.call("events", json!({ "cursor": "1" }));
    assert!(failed && malformed.contains("not one storypnt gave"), "{malformed}");
    let (past, failed) = {
        let stair = fixture.stair.as_str().to_string();
        fixture.call("prose", json!({ "scene": stair, "offset": 99 }))
    };
    assert!(failed && past.contains("past the end"), "{past}");
}

/// Every tool says all four things a client may act on, and says them
/// truly: a read changes nothing, a write that adds a new thing each time
/// is not idempotent, and applying a proposal may overwrite what was
/// there. (AGENT-016; convention 7.4)
#[test]
fn every_tool_carries_the_four_hints_and_they_hold() {
    let mut fixture = Fixture::new();
    let listed = fixture.send("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    let hints = |name: &str| -> (bool, bool, bool, bool) {
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        let hint = |key: &str| {
            tool["annotations"][key]
                .as_bool()
                .unwrap_or_else(|| panic!("{name} has no {key}"))
        };
        (
            hint("readOnlyHint"),
            hint("destructiveHint"),
            hint("idempotentHint"),
            hint("openWorldHint"),
        )
    };
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let (read_only, destructive, idempotent, _) = hints(name);
        assert!(!(read_only && destructive), "{name}");
        assert!(!read_only || idempotent, "a read is idempotent: {name}");
    }
    for name in ["outline", "list", "show", "events", "prose", "list_proposals", "check"] {
        assert_eq!(hints(name), (true, false, true, false), "{name}");
    }
    assert_eq!(hints("add_proposal"), (false, false, false, false));
    assert_eq!(hints("save_prose"), (false, false, false, false));
    assert_eq!(hints("apply_proposals"), (false, true, true, false));
    assert_eq!(hints("reject_proposal"), (false, false, true, false));
    assert_eq!(hints("draft_scene"), (false, false, false, true));

    // A read leaves the story as it was, and a proposal made twice is two.
    let before = fixture.answer("list_proposals", json!({}))["count"].clone();
    fixture.answer("outline", json!({}));
    assert_eq!(fixture.answer("list_proposals", json!({}))["count"], before);
    let change = json!({ "changes": [{ "add": "character", "name": "Oren Vale" }] });
    fixture.answer("add_proposal", change.clone());
    fixture.answer("add_proposal", change);
    let listed = fixture.answer("list_proposals", json!({}));
    assert_eq!(listed["count"], 2);

    // A time is UTC, as RFC 3339. (CLI-007)
    let at = listed["items"][0]["at"].as_str().unwrap().to_string();
    assert!(at.len() == 20 && at.ends_with('Z') && at.as_bytes()[10] == b'T', "{at}");
}

/// A write may say why, kept with the change; an edit may name the
/// story_version it was made on, and is refused once the story has moved
/// on from it. Each write reports the story_version it leaves. (AGENT-016;
/// convention 7.10)
#[test]
fn a_write_says_why_and_an_edit_on_a_moved_story_is_refused() {
    let mut fixture = Fixture::new();
    let read = fixture.answer("outline", json!({}))["story_version"].as_i64().unwrap();
    let change = json!([{ "add": "character", "name": "Oren Vale" }]);
    let made = fixture.answer(
        "add_proposal",
        json!({ "changes": change, "message": "the ferryman the letter needs", "expect_version": read }),
    );
    // It waits in Review with the message after its label; asking moves
    // nothing.
    assert_eq!(made["changed"]["waiting"], true, "{made}");
    assert_eq!(made["story_version"], read, "{made}");
    let waiting = fixture.answer("list_proposals", json!({}));
    let proposal = waiting["items"][0]["proposal_id"].as_str().unwrap().to_string();
    assert_eq!(
        waiting["items"][0]["label"], "add character Oren Vale — the ferryman the letter needs",
        "{waiting}"
    );
    // Applying it is a change in the history, with its own message.
    let applied = fixture.answer(
        "apply_proposals",
        json!({ "proposals": [proposal], "message": "as the author asked", "expect_version": read }),
    );
    let after = applied["story_version"].as_i64().unwrap();
    assert!(after > read, "{applied}");
    let kept = fixture.story.history_change(after).unwrap().unwrap();
    assert!(kept.label.ends_with(" — as the author asked"), "{}", kept.label);

    // The author changes the story; an edit made on what was read before
    // is refused, and says where the story is now.
    let mira = fixture.mira.clone();
    let name = fixture
        .story
        .world()
        .unwrap()
        .field_by_key(&kind(&mut fixture.story, "character"), "name")
        .unwrap()
        .id
        .clone();
    fixture.story.set_text(&mira, &name, Side::Both, "Mira Holt").unwrap();
    let (stale, failed) = fixture.call(
        "add_proposal",
        json!({ "changes": [{ "delete": "Oren Vale" }], "expect_version": after }),
    );
    assert!(failed && stale.contains("has changed since story_version"), "{stale}");
    let now = fixture.answer("outline", json!({}))["story_version"].as_i64().unwrap();
    assert!(now > after);
}

/// A tool with a new name is not there under the old one, and the error
/// names the new. (CLI-013; convention A7)
#[test]
fn an_old_tool_name_is_refused_naming_the_new() {
    let mut fixture = Fixture::new();
    for (old, now) in [
        ("propose", "add_proposal"),
        ("review_list", "list_proposals"),
        ("review_apply", "apply_proposals"),
        ("review_reject", "reject_proposal"),
        ("read", "show"),
        ("versions", "list_versions"),
    ] {
        let reply = fixture.send("tools/call", json!({ "name": old, "arguments": {} }));
        assert_eq!(error_code(&reply), -32602, "{reply}");
        assert_eq!(
            reply["error"]["message"],
            format!("there is no tool `{old}`: it is now `{now}`"),
            "{reply}"
        );
    }
}

/// Every field holding one id is named for what it identifies, ending
/// `_id`, list rows included; only lists of ids keep a plain plural.
/// (CLI-015; convention 2.6)
#[test]
fn every_id_field_is_named_for_what_it_identifies() {
    fn is_id(text: &str) -> bool {
        text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
    }
    fn walk(key: &str, value: &Json, bad: &mut Vec<String>) {
        match value {
            Json::Object(object) => object.iter().for_each(|(key, value)| walk(key, value, bad)),
            Json::Array(items) if !["about", "applied"].contains(&key) => {
                items.iter().for_each(|item| walk(key, item, bad))
            }
            Json::String(text) if is_id(text) && !key.ends_with("_id") => bad.push(format!("{key}: {text}")),
            _ => {}
        }
    }
    let mut fixture = Fixture::new();
    let stair = fixture.stair.as_str().to_string();
    let mira = fixture.mira.as_str().to_string();
    fixture.answer(
        "add_proposal",
        json!({ "changes": [{ "add": "place", "name": "The Quay" }] }),
    );
    let mut bad = Vec::new();
    for (tool, arguments) in [
        ("outline", json!({})),
        ("kinds", json!({})),
        ("list", json!({})),
        ("show", json!({ "object": mira })),
        ("events", json!({})),
        ("prose", json!({ "scene": stair })),
        ("list_versions", json!({ "scene": stair })),
        ("check", json!({})),
        ("list_proposals", json!({})),
        ("authorship", json!({})),
    ] {
        walk("", &fixture.answer(tool, arguments), &mut bad);
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// The everyday calls, made by an agent with the content power rather than
/// the person: each is answered, a change asked for waits in Review in the
/// agent's name, and what only the person may do is refused. (AGENT-016,
/// AGENT-014)
#[test]
fn an_agent_with_content_is_answered_as_the_person_is_but_proposes() {
    let mut fixture = Fixture::new().served_to_agent(Powers {
        content: true,
        ..Powers::default()
    });
    let (mira, stair) = (fixture.mira.as_str().to_string(), fixture.stair.as_str().to_string());
    for (tool, arguments) in [
        ("outline", json!({})),
        ("kinds", json!({})),
        ("list", json!({ "kind": "character" })),
        ("list", json!({ "query": "stair" })),
        ("show", json!({ "object": mira })),
        ("events", json!({})),
        ("check", json!({})),
        ("brief", json!({ "scene": stair })),
        ("prose", json!({ "scene": stair })),
        ("list_versions", json!({ "scene": stair })),
        ("authorship", json!({})),
        ("list_tasks", json!({})),
        ("draft_scene", json!({ "scene": stair, "model": "caller" })),
    ] {
        fixture.answer(tool, arguments);
    }
    let asked = fixture.answer(
        "add_proposal",
        json!({ "changes": [{ "set": mira, "field": "want", "value": "to sail" }] }),
    );
    assert_eq!(asked["changed"]["waiting"], true, "{asked}");
    let waiting = fixture.answer("list_proposals", json!({}));
    assert_eq!(waiting["items"][0]["who"], "mcp:tester", "{waiting}");
    let proposal = waiting["items"][0]["proposal_id"].clone();
    for (tool, arguments) in [
        ("apply_proposals", json!({ "proposals": [proposal] })),
        ("revert", json!({})),
    ] {
        let refused = fixture.refused(tool, arguments);
        assert!(refused.contains("needs the direct power"), "{tool}: {refused}");
    }
}
