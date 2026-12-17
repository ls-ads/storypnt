//! The language server: `storypnt lsp STORY` on stdio, for any editor that
//! speaks the protocol, on the working copy's files. (EDIT-006)
//!
//! What it gives:
//!
//! - completion of the names in the story as they are typed;
//! - on hover over a name, its sheet, as the story bible sets it out;
//! - go to definition: an event's or scene's own file, or the first place
//!   anything else is named in each scene's file;
//! - the checks' findings on a scene's file as diagnostics, worked out from
//!   the text in the editor, saved or not;
//! - actions: plan a redraft of the scene in a storypnt already open on the
//!   story (through `storypnt send`, for the author's yes there: nothing is
//!   ever sent to a model from here), check it again, and record the words
//!   selected as a fact of the story.
//!
//! It is a face of the author's, like the terminal view: what it changes
//! (a fact recorded) is the author's change, which `u` takes back. It reads
//! which file holds which scene from the working copy's record and writes
//! no file of it; the terminal view keeps the files in step. One thread:
//! every answer is quick, as nothing here waits on the network.

mod rpc;
mod text;

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};

use crate::check::Finding;
use crate::model::Id;
use crate::policy::StoryKey;
use crate::send::{self, Asked};
use crate::tools::Story;
use crate::workcopy::{Places, WorkingCopy};
use crate::world::World;

/// The kinds whose names are not the story's to complete or go to.
const NOT_NAMES: [&str; 3] = ["story", "topic", "publishing"];

/// The most names offered at once while a word is typed.
const OFFERED: usize = 50;

const REDRAFT: &str = "storypnt.redraft";
const CHECK: &str = "storypnt.check";
const FACT: &str = "storypnt.fact";

/// Serve the story at `path` on standard input and output until the
/// editor says to exit.
pub fn run(path: &Path) -> Result<(), String> {
    let input = std::io::stdin().lock();
    let output = std::io::stdout().lock();
    serve(path, Places::here(), input, output)
}

/// Serve the story at `path`, finding its working copy through `places`,
/// reading the editor's messages from `input` and answering on `output`.
pub fn serve(path: &Path, places: Places, mut input: impl BufRead, output: impl Write) -> Result<(), String> {
    let mut story = Story::open(path)?;
    let copy = StoryKey::of(&story, path)
        .ok()
        .and_then(|key| places.folder(&key))
        .and_then(|folder| WorkingCopy::read(&mut story, &folder).ok());
    let mut server = Server {
        story,
        path: path.to_path_buf(),
        copy,
        documents: HashMap::new(),
        output,
    };
    while let Some(message) = rpc::read(&mut input)? {
        if message["method"] == "exit" {
            break;
        }
        server.on(&message)?;
    }
    server.story.close()
}

struct Server<W: Write> {
    story: Story,
    path: PathBuf,
    copy: Option<WorkingCopy>,
    /// The text of each document the editor has open, by its URI.
    documents: HashMap<String, String>,
    output: W,
}

impl<W: Write> Server<W> {
    fn on(&mut self, message: &Json) -> Result<(), String> {
        let method = message["method"].as_str().unwrap_or_default();
        let params = &message["params"];
        let id = message.get("id").filter(|id| !id.is_null());
        let answer = match method {
            "initialize" => Ok(capabilities()),
            "shutdown" => Ok(Json::Null),
            "textDocument/didOpen" => {
                let document = &params["textDocument"];
                let uri = text_of(&document["uri"]);
                self.documents.insert(uri.clone(), text_of(&document["text"]));
                return self.publish(&uri);
            }
            "textDocument/didChange" => {
                let uri = text_of(&params["textDocument"]["uri"]);
                // The whole text each time, as the server asked for.
                if let Some(text) = params["contentChanges"].as_array().and_then(|changes| changes.last()) {
                    self.documents.insert(uri.clone(), text_of(&text["text"]));
                }
                return self.publish(&uri);
            }
            "textDocument/didSave" => return self.publish(&text_of(&params["textDocument"]["uri"])),
            "textDocument/didClose" => {
                let uri = text_of(&params["textDocument"]["uri"]);
                self.documents.remove(&uri);
                return self.notify(
                    "textDocument/publishDiagnostics",
                    json!({ "uri": uri, "diagnostics": [] }),
                );
            }
            "textDocument/completion" => self.complete(params),
            "textDocument/hover" => self.hover(params),
            "textDocument/definition" => self.definition(params),
            "textDocument/codeAction" => Ok(self.actions(params)),
            "workspace/executeCommand" => self.execute(params),
            _ if id.is_some() => {
                return self.send(json!({ "jsonrpc": "2.0", "id": id, "error": {
                    "code": -32601, "message": format!("storypnt does not answer {method}") } }));
            }
            // A notification storypnt has no use for.
            _ => return Ok(()),
        };
        let Some(id) = id else { return Ok(()) };
        match answer {
            Ok(result) => self.send(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
            Err(why) => self.send(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": why } })),
        }
    }

    fn send(&mut self, message: Json) -> Result<(), String> {
        rpc::write(&mut self.output, &message)
    }

    fn notify(&mut self, method: &str, params: Json) -> Result<(), String> {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    fn tell(&mut self, said: &str) -> Result<(), String> {
        self.notify("window/showMessage", json!({ "type": 3, "message": said }))
    }

    /// The document's text: as open in the editor, else as on disk.
    fn document(&self, uri: &str) -> Option<String> {
        self.documents
            .get(uri)
            .cloned()
            .or_else(|| text::path_of(uri).and_then(|path| std::fs::read_to_string(path).ok()))
    }

    /// The scene a document holds, if it is a file of the working copy.
    fn scene_of(&self, uri: &str) -> Option<Id> {
        let path = text::path_of(uri)?;
        self.copy.as_ref()?.scene_of(&path)
    }

    /// The document and the byte offset a request points at.
    fn at(&self, params: &Json) -> Option<(String, String, usize)> {
        let uri = text_of(&params["textDocument"]["uri"]);
        let text = self.document(&uri)?;
        let line = params["position"]["line"].as_u64()? as usize;
        let column = params["position"]["character"].as_u64()? as usize;
        let offset = text::offset(&text, line, column);
        Some((uri, text, offset))
    }

    /// The findings on a scene's file, as the editor has it now.
    fn publish(&mut self, uri: &str) -> Result<(), String> {
        let (Some(scene), Some(text)) = (self.scene_of(uri), self.document(uri)) else {
            return Ok(());
        };
        let findings = self.story.check_text(&scene, &text)?.unwrap_or_default();
        let diagnostics: Vec<Json> = findings.iter().map(|finding| diagnostic(&text, finding)).collect();
        self.notify(
            "textDocument/publishDiagnostics",
            json!({ "uri": uri, "diagnostics": diagnostics }),
        )
    }

    fn complete(&mut self, params: &Json) -> Result<Json, String> {
        let Some((_, text, offset)) = self.at(params) else {
            return Ok(json!([]));
        };
        let typed = text[text::word_start(&text, offset)..offset].to_lowercase();
        if typed.is_empty() {
            return Ok(json!([]));
        }
        let world = self.story.world()?;
        let mut items: Vec<Json> = names(&world)
            .into_iter()
            .filter(|(name, _)| name.to_lowercase().starts_with(&typed) && name.to_lowercase() != typed)
            .take(OFFERED)
            .map(|(name, id)| {
                let kind = world.kind_of(&id).map_or(String::new(), |kind| kind.label.clone());
                json!({ "label": name, "detail": kind, "kind": 18 })
            })
            .collect();
        items.sort_by(|a, b| a["label"].as_str().cmp(&b["label"].as_str()));
        Ok(json!({ "isIncomplete": false, "items": items }))
    }

    /// The thing named where the editor points, and where its name stands.
    fn named_at(&mut self, params: &Json) -> Result<Option<(Id, usize, usize, String)>, String> {
        let Some((_, text, offset)) = self.at(params) else {
            return Ok(None);
        };
        let world = self.story.world()?;
        let line_start = text[..offset].rfind('\n').map_or(0, |at| at + 1);
        let line_end = text[offset..].find('\n').map_or(text.len(), |at| offset + at);
        let line = &text[line_start..line_end];
        // The longest name that covers the place, so "Mira Castellan" wins
        // over "Mira".
        let found = names(&world)
            .into_iter()
            .flat_map(|(name, id)| {
                text::mentions(line, &name)
                    .into_iter()
                    .map(move |(from, to)| (id.clone(), line_start + from, line_start + to))
            })
            .filter(|(_, from, to)| *from <= offset && offset <= *to)
            .max_by_key(|(_, from, to)| to - from);
        Ok(found.map(|(id, from, to)| (id, from, to, text)))
    }

    fn hover(&mut self, params: &Json) -> Result<Json, String> {
        let Some((id, from, to, text)) = self.named_at(params)? else {
            return Ok(Json::Null);
        };
        let world = self.story.world()?;
        Ok(json!({
            "contents": { "kind": "markdown", "value": crate::bible::entry(&world, &id) },
            "range": range(&text, from, to),
        }))
    }

    fn definition(&mut self, params: &Json) -> Result<Json, String> {
        let Some((id, ..)) = self.named_at(params)? else {
            return Ok(Json::Null);
        };
        let Some(copy) = &self.copy else {
            return Ok(Json::Null);
        };
        let world = self.story.world()?;
        // An event or a scene is where its prose is.
        if (world.is_kind(&id, "event") || world.is_kind(&id, "scene"))
            && let Some(file) = copy.file_of(&id)
        {
            return Ok(json!([{ "uri": text::uri_of(&file), "range": range("", 0, 0) }]));
        }
        // Anything else: the first place each scene's file names it.
        let name = world.name(&id).to_string();
        let mut places = Vec::new();
        for file in copy.files() {
            let uri = text::uri_of(&file);
            let Some(text) = self.document(&uri) else { continue };
            if let Some(&(from, to)) = text::mentions(&text, &name).first() {
                places.push(json!({ "uri": uri, "range": range(&text, from, to) }));
            }
        }
        Ok(json!(places))
    }

    fn actions(&self, params: &Json) -> Json {
        let uri = text_of(&params["textDocument"]["uri"]);
        let mut actions = Vec::new();
        if self.scene_of(&uri).is_some() {
            actions.push(command(
                "Redraft this scene: plan it in storypnt",
                REDRAFT,
                json!([uri]),
            ));
            actions.push(command("Check this scene again", CHECK, json!([uri])));
        }
        let selected = self.document(&uri).and_then(|text| {
            let start = &params["range"]["start"];
            let end = &params["range"]["end"];
            let at = |place: &Json| {
                Some(text::offset(
                    &text,
                    place["line"].as_u64()? as usize,
                    place["character"].as_u64()? as usize,
                ))
            };
            let (from, to) = (at(start)?, at(end)?);
            let words = text.get(from..to)?.split_whitespace().collect::<Vec<_>>().join(" ");
            (!words.is_empty()).then_some(words)
        });
        if let Some(words) = selected {
            actions.push(command("Record as a fact of the story", FACT, json!([uri, words])));
        }
        json!(actions)
    }

    fn execute(&mut self, params: &Json) -> Result<Json, String> {
        let arguments = &params["arguments"];
        let uri = text_of(&arguments[0]);
        match params["command"].as_str().unwrap_or_default() {
            REDRAFT => {
                let scene = self.scene_of(&uri).ok_or("this file holds no scene of the story")?;
                // Planned in the open view, for the author's yes there.
                let to = self.path.display().to_string();
                let said = match send::send(&Asked::Draft(scene.0.clone()), Some(&to)) {
                    Ok(said) => said,
                    Err(why) => format!("the storypnt viewer of {to} plans redrafts: {why}"),
                };
                self.tell(&said)?;
            }
            CHECK => {
                self.publish(&uri)?;
            }
            FACT => {
                let words = text_of(&arguments[1]);
                let world = self.story.world()?;
                let kind = world.kind_by_key("fact").ok_or("this story has no facts")?.id.clone();
                self.story.add_object(&kind, &words)?;
                self.tell(&format!("recorded as a fact: {words}; u in storypnt takes it back"))?;
            }
            other => return Err(format!("storypnt has no command {other}")),
        }
        Ok(Json::Null)
    }
}

/// What the server can do, for the editor's `initialize`.
fn capabilities() -> Json {
    json!({
        "capabilities": {
            "textDocumentSync": { "openClose": true, "change": 1, "save": { "includeText": false } },
            "completionProvider": {},
            "hoverProvider": true,
            "definitionProvider": true,
            "codeActionProvider": true,
            "executeCommandProvider": { "commands": [REDRAFT, CHECK, FACT] },
        },
        "serverInfo": { "name": "storypnt", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// Every name in the story worth completing or going to, with what it
/// names: the longest first, so a full name is found before a part of it.
fn names(world: &World) -> Vec<(String, Id)> {
    let mut found = Vec::new();
    for kind in world
        .kinds()
        .iter()
        .filter(|kind| !NOT_NAMES.contains(&kind.key.as_str()))
    {
        for object in world.objects_of(&kind.id) {
            let name = world.name(&object.id).trim();
            if name.chars().count() >= 2 {
                found.push((name.to_string(), object.id.clone()));
            }
        }
    }
    found.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    found
}

fn diagnostic(text: &str, finding: &Finding) -> Json {
    let (from, to) = finding
        .place
        .as_deref()
        .and_then(|place| text::run_of_words(text, place))
        .unwrap_or((0, 0));
    json!({
        "range": range(text, from, to),
        "severity": 2,
        "source": "storypnt",
        "message": format!("{}: {}", finding.check.label(), finding.text),
    })
}

fn range(text: &str, from: usize, to: usize) -> Json {
    let (start_line, start_column) = text::position(text, from);
    let (end_line, end_column) = text::position(text, to);
    json!({
        "start": { "line": start_line, "character": start_column },
        "end": { "line": end_line, "character": end_column },
    })
}

fn command(title: &str, name: &str, arguments: Json) -> Json {
    json!({ "title": title, "command": name, "arguments": arguments })
}

fn text_of(value: &Json) -> String {
    value.as_str().unwrap_or_default().to_string()
}
