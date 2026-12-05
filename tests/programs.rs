//! A vendor's own agent program as the model, against a stand-in: this
//! test program plays the agent program itself when it is started with
//! `play`, so no vendor's program is ever run (ENG-012). It has a `main` of
//! its own for that, and runs its tests one after another. (MODEL-002,
//! GEN-009, SAFE-005, TEXT-003)

mod common;

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use common::Folder;
use serde_json::{Value as Json, json};
use storypnt::model::Id;
use storypnt::tools::Story;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("play") {
        play(&args[2], &args[3]);
        return;
    }
    let tests: [(&str, fn()); 5] = [
        ("a_scene_is_drafted_through_an_agent_program", drafted),
        ("a_program_not_signed_in_is_told_to_sign_in_with_itself", not_signed_in),
        ("a_refusal_from_a_program_keeps_nothing", refused),
        ("a_program_of_another_protocol_version_is_turned_away", other_version),
        ("config_check_starts_the_program_and_sends_no_story", checked),
    ];
    if args.iter().any(|arg| arg == "--list") {
        for (name, _) in tests {
            println!("{name}: test");
        }
        return;
    }
    let filter = args.iter().skip(1).find(|arg| !arg.starts_with('-'));
    let mut failed = Vec::new();
    let mut passed = 0;
    for (name, test) in tests {
        if filter.is_some_and(|filter| !name.contains(filter.as_str())) {
            continue;
        }
        let ok = std::panic::catch_unwind(test).is_ok();
        println!("test {name} ... {}", if ok { "ok" } else { "FAILED" });
        if ok {
            passed += 1;
        } else {
            failed.push(name);
        }
    }
    let result = if failed.is_empty() { "ok" } else { "FAILED" };
    println!("\ntest result: {result}. {passed} passed; {} failed", failed.len());
    if !failed.is_empty() {
        std::process::exit(101);
    }
}

/// A story of one scene, and `providers.ini` with one model: this program
/// playing an agent program as `mode` says, and writing down what it was
/// sent.
struct Bench {
    folder: Folder,
    story: PathBuf,
    report: PathBuf,
    event: Id,
}

impl Bench {
    fn new(mode: &str) -> Bench {
        let folder = Folder::new();
        let story = folder.file("tides.storypnt");
        let mut made = Story::create(&story).unwrap();
        let event = made.add_event_near(None, true, "The storm").unwrap();
        made.close().unwrap();
        let report = folder.file("report.json");
        let me = std::env::current_exe().unwrap();
        let config = folder.path().join("storypnt");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("providers.ini"),
            format!(
                "[sub]\napi = agent\ncommand = \"{}\" play {mode} \"{}\"\nmodel = stand-in\nvendor = Stand-in Labs\n",
                me.display(),
                report.display()
            ),
        )
        .unwrap();
        Bench {
            folder,
            story,
            report,
            event,
        }
    }

    fn storypnt(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_storypnt"))
            .args(args)
            .env("APPDATA", self.folder.path())
            .env("XDG_CONFIG_HOME", self.folder.path())
            // A key the program must never be handed.
            .env("ANTHROPIC_API_KEY", "sk-ant-stand-in-not-a-key")
            .stdin(Stdio::null())
            .output()
            .expect("storypnt should start")
    }

    fn write(&self) -> Output {
        let story = self.story.to_string_lossy();
        self.storypnt(&["write", &story, "--yes", "--no-extract", "--no-check"])
    }

    /// What the stand-in was sent, as it wrote it down.
    fn report(&self) -> Json {
        let text = std::fs::read_to_string(&self.report).expect("the stand-in wrote down what it saw");
        serde_json::from_str(&text).unwrap()
    }

    fn prose(&self) -> Option<String> {
        let mut story = Story::open(&self.story).unwrap();
        story.prose(&self.event).unwrap().map(|(_, text)| text)
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn drafted() {
    let bench = Bench::new("draft");
    let output = bench.write();
    let shown = text(&output.stdout);
    assert!(output.status.success(), "{}\n{shown}", text(&output.stderr));
    assert!(shown.contains("on your subscription"), "{shown}");
    assert!(
        shown.contains("the program's own tools: refused: Run rm -rf ~; used without asking: Read notes.txt"),
        "{shown}"
    );
    // The answer is the program's last message, not what it said first.
    assert_eq!(
        bench.prose().as_deref(),
        Some("The tide came in over the quay. Nobody came.")
    );
    let mut story = Story::open(&bench.story).unwrap();
    let (version, _) = story.prose(&bench.event).unwrap().unwrap();
    assert_eq!(version.name, "stand-in (Stand-in Labs)");

    let seen = bench.report();
    let hello = &seen["initialize"];
    assert_eq!(hello["protocolVersion"], 1);
    assert_eq!(hello["clientCapabilities"]["fs"]["readTextFile"], false);
    assert_eq!(hello["clientCapabilities"]["fs"]["writeTextFile"], false);
    assert_eq!(hello["clientCapabilities"]["terminal"], false);
    // It began in an empty folder of its own, with no tool server.
    assert_eq!(seen["cwd is its own"], true, "{seen}");
    assert_eq!(seen["cwd was empty"], true, "{seen}");
    assert_eq!(seen["session/new"]["mcpServers"], json!([]));
    assert_eq!(seen["refusal chosen"], "no", "{seen}");
    assert_eq!(seen["keys"], json!([]), "an API key reached the program: {seen}");
    let prompt = seen["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("The storm") && prompt.contains("Use no tools"),
        "{prompt}"
    );
    // The folder it worked in is gone.
    let cwd = PathBuf::from(seen["cwd"].as_str().unwrap());
    assert!(!cwd.exists(), "{}", cwd.display());
}

fn not_signed_in() {
    let bench = Bench::new("unsigned");
    let output = bench.write();
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains("is not signed in: sign in with the vendor's own program, then try again"),
        "{said}"
    );
    assert_eq!(bench.prose(), None);
    assert!(bench.report().get("prompt").is_none());
}

fn refused() {
    let bench = Bench::new("refusal");
    let output = bench.write();
    let shown = text(&output.stdout);
    assert!(shown.contains("failed: refused:"), "{shown}\n{}", text(&output.stderr));
    assert_eq!(bench.prose(), None);
}

fn other_version() {
    let bench = Bench::new("version");
    let said = text(&bench.write().stderr);
    assert!(
        said.contains("speaks version 2 of the Agent Client Protocol, and storypnt speaks version 1"),
        "{said}"
    );
    assert_eq!(bench.prose(), None);
}

fn checked() {
    let bench = Bench::new("draft");
    let output = bench.storypnt(&["config", "check", "sub"]);
    let shown = text(&output.stdout);
    assert!(output.status.success(), "{}\n{shown}", text(&output.stderr));
    assert!(shown.contains("sub: Stand-in 1.0 answers, and is signed in"), "{shown}");
    let seen = bench.report();
    assert!(seen.get("session/new").is_some(), "{seen}");
    assert!(seen.get("prompt").is_none(), "a story was sent: {seen}");
}

/// Play an agent program on this program's input and output, as `mode`
/// says, writing what it was sent to `report` after each message.
fn play(mode: &str, report: &str) {
    let mut seen = serde_json::Map::new();
    let keys: Vec<&str> = [
        "ANTHROPIC_API_KEY",
        "OPENAI_API_KEY",
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
    ]
    .into_iter()
    .filter(|key| std::env::var_os(key).is_some())
    .collect();
    seen.insert("keys".to_string(), json!(keys));
    let here = std::env::current_dir().unwrap();
    seen.insert("cwd".to_string(), json!(here.to_string_lossy()));
    let empty = std::fs::read_dir(&here).unwrap().next().is_none();
    seen.insert("cwd was empty".to_string(), json!(empty));
    let note = |seen: &serde_json::Map<String, Json>| {
        std::fs::write(report, Json::Object(seen.clone()).to_string()).unwrap();
    };
    note(&seen);
    let input = std::io::stdin();
    let mut lines = input.lock().lines();
    let mut out = std::io::stdout();
    let mut send = |message: Json| {
        writeln!(out, "{message}").unwrap();
        out.flush().unwrap();
    };
    while let Some(Ok(line)) = lines.next() {
        let message: Json = serde_json::from_str(&line).unwrap();
        let id = message["id"].clone();
        let params = &message["params"];
        match message["method"].as_str() {
            Some("initialize") => {
                seen.insert("initialize".to_string(), params.clone());
                let version = if mode == "version" { 2 } else { 1 };
                send(json!({ "jsonrpc": "2.0", "id": id, "result": {
                    "protocolVersion": version,
                    "agentCapabilities": {},
                    "authMethods": [],
                    "agentInfo": { "name": "stand-in", "title": "Stand-in", "version": "1.0" },
                }}));
            }
            Some("session/new") => {
                seen.insert("session/new".to_string(), params.clone());
                let theirs = PathBuf::from(params["cwd"].as_str().unwrap_or_default());
                let same = theirs.canonicalize().ok() == here.canonicalize().ok();
                seen.insert("cwd is its own".to_string(), json!(same));
                if mode == "unsigned" {
                    send(
                        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": "Authentication required" } }),
                    );
                } else {
                    send(json!({ "jsonrpc": "2.0", "id": id, "result": { "sessionId": "s1" } }));
                }
            }
            Some("session/prompt") => {
                let prompt: Vec<&str> = params["prompt"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|block| block["text"].as_str())
                    .collect();
                seen.insert("prompt".to_string(), json!(prompt.join("\n")));
                note(&seen);
                if mode == "refusal" {
                    send(json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "refusal" } }));
                    continue;
                }
                let update = |update: Json| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": update } });
                let chunk = |text: &str, message: &str| {
                    update(
                        json!({ "sessionUpdate": "agent_message_chunk", "messageId": message, "content": { "type": "text", "text": text } }),
                    )
                };
                send(chunk("I will write the scene to a file first.", "m1"));
                send(
                    json!({ "jsonrpc": "2.0", "id": 100, "method": "session/request_permission", "params": {
                        "sessionId": "s1",
                        "toolCall": { "toolCallId": "t1", "title": "Run rm -rf ~", "kind": "execute" },
                        "options": [
                            { "optionId": "yes", "name": "Allow", "kind": "allow_once" },
                            { "optionId": "no", "name": "Reject", "kind": "reject_once" },
                        ],
                    }}),
                );
                let answer: Json = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
                let chosen = &answer["result"]["outcome"]["optionId"];
                seen.insert("refusal chosen".to_string(), chosen.clone());
                send(update(
                    json!({ "sessionUpdate": "tool_call", "toolCallId": "t2", "title": "Read notes.txt", "kind": "read", "status": "completed" }),
                ));
                send(chunk("The tide came in over the quay. ", "m2"));
                send(chunk("Nobody came.", "m2"));
                send(json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "end_turn" } }));
            }
            _ => {}
        }
        note(&seen);
    }
    note(&seen);
}
