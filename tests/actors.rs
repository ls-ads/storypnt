//! Who acts on the command line: the person typing at a terminal, or a
//! script. The person is the author; a script holds the same powers but
//! is kept, as an agent is, from what the author wrote or decided.
//! (Convention A16)

mod common;

use std::ffi::OsString;
use std::path::Path;

use common::Folder;
use storypnt::tool_cli::{self, Call};
use storypnt::tools::{AT_TERMINAL, AUTHOR, SCRIPTED, Story};

/// A story of one scene, whose prose the author wrote in the viewer.
fn story_with_the_authors_prose(folder: &Folder) -> std::path::PathBuf {
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let stair = story.add_event_near(None, true, "The stair gives way").unwrap();
    story
        .save_prose(&stair, "The stair gave way under Pell.", AUTHOR, "")
        .unwrap();
    story.close().unwrap();
    path
}

/// The command, read as `storypnt` reads it, and run with standard input
/// a terminal or not.
fn run(command: &str, args: &[&str], at_terminal: bool) -> Result<String, String> {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let call = Call {
        at_terminal,
        ..tool_cli::parse(command, &args).expect("the command reads")
    };
    let mut out = Vec::new();
    tool_cli::run(&call, &mut std::io::empty(), &mut out)?;
    Ok(String::from_utf8(out).unwrap())
}

fn last_change_by(path: &Path) -> (String, String) {
    let story = Story::open(path).unwrap();
    let head = story.head().unwrap();
    let change = story.history_change(head).unwrap().unwrap();
    (change.who, change.decided)
}

#[test]
fn the_terminal_is_recorded_as_the_person_and_anything_else_as_a_script() {
    let folder = Folder::new();
    let path = story_with_the_authors_prose(&folder);
    let story = path.to_str().unwrap();
    run("save-prose", &[story, "The stair gives way", "It gave."], true).unwrap();
    assert_eq!(last_change_by(&path), (AT_TERMINAL.to_string(), AUTHOR.to_string()));
    run("save-prose", &[story, "The stair gives way", "It held."], false).unwrap();
    let mut opened = Story::open(&path).unwrap();
    let actors: Vec<String> = opened
        .versions()
        .unwrap()
        .into_iter()
        .map(|version| version.actor)
        .collect();
    assert_eq!(actors, [AUTHOR, AT_TERMINAL, SCRIPTED]);
    // The script's waits in Review, asked for in its own name.
    let waiting = opened.proposals().unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].who, SCRIPTED);
}

#[test]
fn a_script_cannot_take_back_what_the_person_did_and_the_person_can() {
    let folder = Folder::new();
    let path = story_with_the_authors_prose(&folder);
    let story = path.to_str().unwrap();
    let refused = run("revert", &[story], false).unwrap_err();
    assert!(refused.contains("only the author can"), "{refused}");
    let taken_back = run("revert", &[story], true).unwrap();
    assert!(taken_back.contains("1 change"), "{taken_back}");
}

#[test]
fn prose_typed_at_a_terminal_is_the_authors_and_a_scripts_waits_behind_it() {
    let folder = Folder::new();
    let path = story_with_the_authors_prose(&folder);
    let story = path.to_str().unwrap();
    let scripted = run("save-prose", &[story, "The stair gives way", "It held."], false).unwrap();
    assert!(scripted.contains("waits in Review"), "{scripted}");
    let typed = run("save-prose", &[story, "The stair gives way", "It gave."], true).unwrap();
    assert!(typed.contains("It is the current version."), "{typed}");
    // An agent's version, kept in the script's name, and the author's.
    let versions = Story::open(&path).unwrap().versions().unwrap();
    let writers: Vec<(&str, &str)> = versions
        .iter()
        .map(|version| (version.writer.as_str(), version.name.as_str()))
        .collect();
    assert_eq!(writers[1], ("agent", SCRIPTED));
    assert_eq!(writers[2].0, AUTHOR);
}

/// What a command takes on standard input it takes from a file too, so
/// the person need not pipe it, and stays the person.
#[test]
fn text_read_from_a_file_needs_no_pipe() {
    let folder = Folder::new();
    let path = story_with_the_authors_prose(&folder);
    let story = path.to_str().unwrap();
    let file = folder.file("scene.md");
    std::fs::write(&file, "The stair gave way at dawn.").unwrap();
    let file = file.to_str().unwrap();
    let typed = run("save-prose", &[story, "The stair gives way", "--from", file], true).unwrap();
    assert!(typed.contains("It is the current version."), "{typed}");
    let versions = Story::open(&path).unwrap().versions().unwrap();
    let kept = versions.last().unwrap();
    let text = Story::open(&path).unwrap().version_text(&kept.id).unwrap();
    assert_eq!(text.as_deref(), Some("The stair gave way at dawn."));
    // Both ways at once is a usage error.
    let args: Vec<OsString> = [story, "The stair gives way", "It held.", "--from", file]
        .iter()
        .map(OsString::from)
        .collect();
    assert!(tool_cli::parse("save-prose", &args).is_none());
}

/// The real program, not a call made as one: with its standard input a
/// pipe, it records the command as a script, whose prose waits in Review
/// behind the author's. (SAFE-020)
#[test]
fn the_program_itself_takes_a_pipe_for_a_script() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let folder = Folder::new();
    let path = story_with_the_authors_prose(&folder);
    let mut child = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .args(["save-prose", path.to_str().unwrap(), "The stair gives way", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"It held, and Pell climbed on.")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("waits in Review"), "{said}");
    let mut story = Story::open(&path).unwrap();
    let versions = story.versions().unwrap();
    assert_eq!(versions.last().unwrap().actor, SCRIPTED);
    assert_eq!(story.proposals().unwrap()[0].who, SCRIPTED);
}

/// A task's result, like prose, comes from a named file as well as from
/// standard input, so the person at a terminal needs no pipe and stays
/// the author. (SAFE-020)
#[test]
fn a_tasks_result_comes_from_a_named_file_too() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut made = Story::create(&path).unwrap();
    made.add_event_near(None, true, "The stair gives way").unwrap();
    made.close().unwrap();
    let story = path.to_str().unwrap();
    let args: Vec<OsString> = [story, "The stair gives way", "--model", "caller"]
        .iter()
        .map(OsString::from)
        .collect();
    let call = Call {
        at_terminal: true,
        json: true,
        ..tool_cli::parse("scene draft", &args).expect("the command reads")
    };
    let mut out = Vec::new();
    tool_cli::run(&call, &mut std::io::empty(), &mut out).unwrap();
    let prepared: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(prepared["status"], "prepared", "{prepared}");
    let revision = prepared["revision"].as_str().unwrap();
    let scene = prepared["scene_id"].as_str().unwrap();
    let file = folder.file("result.json");
    std::fs::write(&file, r#"{"text": "The stair gave way at dawn."}"#).unwrap();
    let kept = run(
        "task submit",
        &[
            story,
            "draft_scene",
            revision,
            "--model",
            "qwen3",
            "--scene",
            scene,
            "--from",
            file.to_str().unwrap(),
        ],
        true,
    )
    .unwrap();
    assert!(kept.contains("recorded") || kept.contains("version"), "{kept}");
    let opened = Story::open(&path).unwrap();
    let version = opened.versions().unwrap().pop().unwrap();
    assert_eq!(version.actor, AT_TERMINAL);
    let text = opened.version_text(&version.id).unwrap();
    assert_eq!(text.as_deref(), Some("The stair gave way at dawn."));
}
