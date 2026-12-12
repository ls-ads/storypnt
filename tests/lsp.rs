//! `storypnt lsp`: the language server on a story's working copy, driven
//! as an editor drives it. (EDIT-006)

mod common;

use std::path::PathBuf;

use common::Folder;
use serde_json::{Value as Json, json};
use storypnt::model::Side;
use storypnt::policy::StoryKey;
use storypnt::tools::{AUTHOR, Story};
use storypnt::workcopy::{Places, WorkingCopy};

const PROSE: &str = "The letter was in the drawer, and the house was quiet when she came down \
the stair in the early morning, before the lamp was out.";

/// A story with Mira and one scene, its working copy made, and the file of
/// that scene.
struct Desk {
    folder: Folder,
    path: PathBuf,
    places: PathBuf,
    file: PathBuf,
}

impl Desk {
    fn new() -> Desk {
        let folder = Folder::new();
        let path = folder.file("tides.storypnt");
        let mut story = Story::create(&path).unwrap();
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let event = world.kind_by_key("event").unwrap().id.clone();
        let who = world.field_by_key(&event, "who").unwrap().id.clone();
        story.add_object(&character, "Mira Castellan").unwrap();
        let finds = story.add_event_near(None, true, "Mira finds the letter").unwrap();
        story.set_text(&finds, &who, Side::Both, "Mira Castellan").unwrap();
        story.save_prose(&finds, PROSE, AUTHOR, "").unwrap();
        let copy = folder.file("copy");
        std::fs::create_dir_all(&copy).unwrap();
        WorkingCopy::make(&mut story, &copy).unwrap();
        let places = folder.file("places");
        let key = StoryKey::of(&story, &path).unwrap();
        Places::at(places.clone()).set(&key, Some(&copy)).unwrap();
        story.close().unwrap();
        let file = std::fs::read_dir(&copy)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.extension().is_some_and(|ending| ending == "md"))
            .unwrap();
        Desk {
            folder,
            path,
            places,
            file,
        }
    }

    fn uri(&self) -> String {
        let whole = std::fs::canonicalize(&self.file).unwrap();
        let shown = whole.to_string_lossy().replace('\\', "/");
        let shown = shown.strip_prefix("//?/").unwrap_or(&shown).replace(' ', "%20");
        match shown.starts_with('/') {
            true => format!("file://{shown}"),
            false => format!("file:///{shown}"),
        }
    }

    /// Send `messages` to a server on this story, and read all it said.
    fn serve(&self, messages: &[Json]) -> Vec<Json> {
        let mut input = Vec::new();
        for message in messages {
            let body = message.to_string();
            input.extend(format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes());
        }
        let mut output = Vec::new();
        storypnt::lsp::serve(
            &self.path,
            Places::at(self.places.clone()),
            input.as_slice(),
            &mut output,
        )
        .unwrap();
        let mut said = Vec::new();
        let mut rest = output.as_slice();
        while let Some(at) = find(rest, b"\r\n\r\n") {
            let header = String::from_utf8_lossy(&rest[..at]).to_string();
            let length: usize = header.trim_start_matches("Content-Length: ").parse().unwrap();
            let body = &rest[at + 4..at + 4 + length];
            said.push(serde_json::from_slice(body).unwrap());
            rest = &rest[at + 4 + length..];
        }
        said
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn request(id: i64, method: &str, params: Json) -> Json {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn notification(method: &str, params: Json) -> Json {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

fn answer(said: &[Json], id: i64) -> Json {
    said.iter().find(|message| message["id"] == id).unwrap()["result"].clone()
}

fn published(said: &[Json]) -> Vec<Vec<String>> {
    said.iter()
        .filter(|message| message["method"] == "textDocument/publishDiagnostics")
        .map(|message| {
            message["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|diagnostic| diagnostic["message"].as_str().unwrap().to_string())
                .collect()
        })
        .collect()
}

#[test]
fn the_checks_read_the_text_in_the_editor_saved_or_not() {
    let desk = Desk::new();
    let uri = desk.uri();
    let stranger = format!("{PROSE} She saw that Oswin waited by the door.");
    let said = desk.serve(&[
        request(1, "initialize", json!({ "capabilities": {} })),
        notification("initialized", json!({})),
        notification(
            "textDocument/didOpen",
            json!({ "textDocument": {
            "uri": uri, "languageId": "markdown", "version": 1, "text": PROSE } }),
        ),
        notification(
            "textDocument/didChange",
            json!({ "textDocument": { "uri": uri, "version": 2 },
            "contentChanges": [{ "text": stranger }] }),
        ),
        request(2, "shutdown", json!(null)),
        notification("exit", json!(null)),
    ]);
    let capabilities = &answer(&said, 1)["capabilities"];
    assert_eq!(capabilities["hoverProvider"], true);
    let published = published(&said);
    assert_eq!(published.len(), 2, "{said:?}");
    assert!(
        !published[0].iter().any(|message| message.contains("Oswin")),
        "{published:?}"
    );
    assert!(
        published[1]
            .iter()
            .any(|message| message.contains("\"Oswin\" is not a name the story has")),
        "{published:?}"
    );
    // Set on the words it was found in, not at the top of the file.
    let last = said
        .iter()
        .rfind(|message| message["method"] == "textDocument/publishDiagnostics")
        .unwrap();
    let oswin = last["params"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|diagnostic| diagnostic["message"].as_str().unwrap().contains("Oswin"))
        .unwrap();
    let start = oswin["range"]["start"]["character"].as_u64().unwrap() as usize;
    assert!(start > PROSE.len(), "{oswin}");
    // The file on disk is as it was: the server writes none.
    assert_eq!(std::fs::read_to_string(&desk.file).unwrap().trim_end(), PROSE);
    let _ = &desk.folder;
}

#[test]
fn names_complete_show_their_sheet_and_lead_to_where_they_are_named() {
    let desk = Desk::new();
    let uri = desk.uri();
    let text = "Mira Castellan smiled.\nMi";
    let said = desk.serve(&[
        request(1, "initialize", json!({ "capabilities": {} })),
        notification(
            "textDocument/didOpen",
            json!({ "textDocument": {
            "uri": uri, "languageId": "markdown", "version": 1, "text": text } }),
        ),
        request(
            2,
            "textDocument/completion",
            json!({ "textDocument": { "uri": uri },
            "position": { "line": 1, "character": 2 } }),
        ),
        request(
            3,
            "textDocument/hover",
            json!({ "textDocument": { "uri": uri },
            "position": { "line": 0, "character": 7 } }),
        ),
        request(
            4,
            "textDocument/definition",
            json!({ "textDocument": { "uri": uri },
            "position": { "line": 0, "character": 2 } }),
        ),
        request(
            5,
            "textDocument/hover",
            json!({ "textDocument": { "uri": uri },
            "position": { "line": 0, "character": 17 } }),
        ),
        notification("exit", json!(null)),
    ]);
    let items = answer(&said, 2)["items"].clone();
    let labels: Vec<&str> = items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["label"].as_str().unwrap())
        .collect();
    assert!(labels.contains(&"Mira Castellan"), "{labels:?}");
    assert!(labels.contains(&"Mira finds the letter"), "{labels:?}");

    let hover = answer(&said, 3);
    let shown = hover["contents"]["value"].as_str().unwrap();
    assert!(shown.starts_with("### Mira Castellan (character)"), "{shown}");
    assert_eq!(hover["range"]["start"]["character"], 0);
    assert_eq!(hover["range"]["end"]["character"], 14);

    // Named in the open file, which is where it leads.
    let places = answer(&said, 4);
    assert_eq!(places[0]["uri"], json!(uri), "{places}");
    // Over a word that names nothing, nothing is shown.
    assert_eq!(answer(&said, 5), json!(null));
}

#[test]
fn a_selection_can_be_recorded_as_a_fact_and_the_scene_offered_for_a_redraft() {
    let desk = Desk::new();
    let uri = desk.uri();
    let said = desk.serve(&[
        request(1, "initialize", json!({ "capabilities": {} })),
        notification(
            "textDocument/didOpen",
            json!({ "textDocument": {
            "uri": uri, "languageId": "markdown", "version": 1, "text": PROSE } }),
        ),
        request(
            2,
            "textDocument/codeAction",
            json!({ "textDocument": { "uri": uri },
            "range": { "start": { "line": 0, "character": 4 }, "end": { "line": 0, "character": 28 } },
            "context": { "diagnostics": [] } }),
        ),
        request(
            3,
            "workspace/executeCommand",
            json!({ "command": "storypnt.fact",
            "arguments": [uri, "letter was in the drawer"] }),
        ),
        request(4, "textDocument/rename", json!({})),
        notification("exit", json!(null)),
    ]);
    let actions = answer(&said, 2);
    let titles: Vec<&str> = actions
        .as_array()
        .unwrap()
        .iter()
        .map(|action| action["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        titles,
        [
            "Redraft this scene: plan it in storypnt",
            "Check this scene again",
            "Record as a fact of the story"
        ]
    );
    assert_eq!(actions[2]["arguments"][1], "letter was in the drawer");
    let told = said
        .iter()
        .find(|message| message["method"] == "window/showMessage")
        .unwrap();
    assert!(
        told["params"]["message"]
            .as_str()
            .unwrap()
            .starts_with("recorded as a fact"),
        "{told}"
    );
    let mut story = Story::open(&desk.path).unwrap();
    let world = story.world().unwrap();
    let fact = world.kind_by_key("fact").unwrap().id.clone();
    let facts: Vec<String> = world
        .objects_of(&fact)
        .map(|object| world.name(&object.id).to_string())
        .collect();
    assert_eq!(facts, ["letter was in the drawer"]);
    // What it does not answer, it says so.
    let refused = said.iter().find(|message| message["id"] == 4).unwrap();
    assert_eq!(refused["error"]["code"], -32601);
}

#[test]
fn storypnt_lsp_answers_on_standard_input_and_output() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let desk = Desk::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .args(["lsp", desk.path.to_str().unwrap()])
        .env("STORYPNT_HOME", desk.folder.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        for message in [
            request(1, "initialize", json!({ "capabilities": {} })),
            request(2, "shutdown", json!(null)),
            notification("exit", json!(null)),
        ] {
            let body = message.to_string();
            write!(input, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(said.contains("\"serverInfo\":{\"name\":\"storypnt\""), "{said}");
}
