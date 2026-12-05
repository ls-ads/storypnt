//! Several storypnt processes with one story open at once: the author's
//! terminal view and the servers of agents, each writing whenever it
//! likes. (FILE-005)
//!
//! SQLite's locks keep the file whole. What is checked here is storypnt's
//! part: every change each process makes is in the story afterwards, once,
//! and the history holds them all on one line, none made from a reading
//! another process had already moved past.

mod common;

use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::Folder;
use rusqlite::Connection;
use storypnt::policy::{StoryKey, Trust};
use storypnt::tools::{AUTHOR, Story};

const AGENTS: usize = 3;
const CHANGES: usize = 40;

/// The variable that moves storypnt's state folder, where the stories that
/// let agents write directly are listed.
const STATE: &str = if cfg!(windows) {
    "LOCALAPPDATA"
} else {
    "XDG_STATE_HOME"
};

/// `storypnt mcp` for agent `n`, with every request it will get written to
/// it at once: it names itself, then makes `CHANGES` calls, each adding a
/// character and giving it a want. Its input ends there, so it stops once
/// it has answered them all.
fn agent(story: &Path, state: &Path, n: usize) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .arg("mcp")
        .arg(story)
        .env(STATE, state)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("storypnt should start");
    let mut requests = vec![
        serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-11-25", "clientInfo": { "name": format!("agent-{n}") } },
        }),
        serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    ];
    for i in 0..CHANGES {
        requests.push(serde_json::json!({
            "jsonrpc": "2.0", "id": i + 2, "method": "tools/call",
            "params": { "name": "propose", "arguments": { "changes": [
                { "add": "character", "name": format!("Agent {n} person {i}") },
                { "set": "#1", "field": "want", "value": format!("to be number {i}") },
            ] } },
        }));
    }
    let lines: Vec<String> = requests.iter().map(|request| format!("{request}\n")).collect();
    let mut input = child.stdin.take().expect("its input is piped");
    input.write_all(lines.concat().as_bytes()).unwrap();
    child
}

#[test]
fn an_author_and_three_agents_writing_one_story_at_once_lose_nothing() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let state = folder.file("state");
    let mut author = Story::create(&path).unwrap();
    // Agents write to this story directly, so each call of theirs changes
    // the story itself rather than waiting in Review.
    let key = StoryKey::of(&author, &path).unwrap();
    Trust::at(state.join("storypnt").join("direct"))
        .set_direct(&key, true)
        .unwrap();

    let agents: Vec<Child> = (0..AGENTS).map(|n| agent(&path, &state, n)).collect();
    // The author works meanwhile, from the moment the first agent has
    // written: a change at a time, a few milliseconds apart, as at the
    // keyboard but faster. (A writer that never pauses keeps SQLite's lock
    // while the others wait their turn, which is no test of taking turns.)
    let place = author.world().unwrap().kind_by_key("place").unwrap().id.clone();
    let waited = Instant::now();
    while author.head().unwrap() == 0 {
        assert!(waited.elapsed() < Duration::from_secs(30), "no agent wrote");
        std::thread::sleep(Duration::from_millis(1));
    }
    for i in 0..CHANGES {
        author.add_object(&place, &format!("Place {i}")).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }

    for (n, child) in agents.into_iter().enumerate() {
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "agent {n}: {errors}");
        let replies: Vec<serde_json::Value> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(replies.len(), CHANGES + 1, "agent {n} answered every request");
        for reply in &replies[1..] {
            assert_eq!(reply["result"]["isError"], false, "agent {n}: {reply}");
            let said = reply["result"]["content"][0]["text"].as_str().unwrap_or("");
            assert!(said.starts_with("Made at once"), "agent {n} wrote directly: {said}");
        }
    }

    // Every change of every process is in the story, once.
    author.close().unwrap();
    let mut story = Story::open(&path).unwrap();
    let world = story.world().unwrap();
    let mut people: Vec<(String, String)> = world
        .objects_of_key("character")
        .iter()
        .map(|person| {
            let want = world.text(&person.id, "want").unwrap_or("").to_string();
            (world.name(&person.id).to_string(), want)
        })
        .collect();
    people.sort();
    let mut expected: Vec<(String, String)> = (0..AGENTS)
        .flat_map(|n| (0..CHANGES).map(move |i| (format!("Agent {n} person {i}"), format!("to be number {i}"))))
        .collect();
    expected.sort();
    assert_eq!(people, expected);
    assert_eq!(world.objects_of_key("place").len(), CHANGES);

    // One line of history, a change for each call, every one undoable.
    let made = (AGENTS + 1) * CHANGES;
    assert_eq!(story.head().unwrap(), made as i64);
    assert_eq!(story.branches().unwrap().len(), 1);
    for _ in 0..made {
        assert!(story.undo().unwrap().is_some());
    }
    let world = story.world().unwrap();
    assert!(world.objects_of_key("character").is_empty());
    assert!(world.objects_of_key("place").is_empty());
    story.close().unwrap();

    let file = Connection::open(&path).unwrap();
    let whole: String = file.query_row("PRAGMA integrity_check", [], |row| row.get(0)).unwrap();
    assert_eq!(whole, "ok");
    // The writes did overlap: agents' changes fall between the author's
    // first and last.
    let mut order = file.prepare("SELECT who FROM change ORDER BY seq").unwrap();
    let writers: Vec<String> = order
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let first = writers.iter().position(|who| who == AUTHOR).unwrap();
    let last = writers.iter().rposition(|who| who == AUTHOR).unwrap();
    let between = writers[first..last].iter().filter(|who| *who != AUTHOR).count();
    assert!(between > 0, "the author wrote alone: {writers:?}");
}
