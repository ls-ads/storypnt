//! Several storypnt processes with one story open at once: the author's
//! terminal view and the servers of agents, each writing whenever it
//! likes. (FILE-005)
//!
//! SQLite's locks keep the file whole. What is checked here is storypnt's
//! part: every change each process makes is in the story afterwards, once,
//! and the history holds them all on one line, none made from a reading
//! another process had already moved past.

mod common;

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::thread::JoinHandle;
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

/// A running `storypnt mcp`, the requests it has not been sent yet, and
/// what it writes, read as it comes so that it never waits on a full pipe.
struct Agent {
    child: Child,
    input: ChildStdin,
    rest: Vec<String>,
    replies: JoinHandle<String>,
    errors: JoinHandle<String>,
}

/// What an agent wrote before it stopped.
struct Finished {
    status: ExitStatus,
    replies: String,
    errors: String,
}

impl Agent {
    /// Send the requests held back and end its input, so it stops once it
    /// has answered them all.
    fn send_the_rest(&mut self) {
        let rest = std::mem::take(&mut self.rest);
        self.input.write_all(rest.concat().as_bytes()).unwrap();
    }

    fn finish(self) -> Finished {
        drop(self.input);
        let mut child = self.child;
        Finished {
            status: child.wait().unwrap(),
            replies: self.replies.join().unwrap(),
            errors: self.errors.join().unwrap(),
        }
    }
}

/// Read all of a child's output on a thread of its own.
fn read_all(mut from: impl Read + Send + 'static) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = Vec::new();
        from.read_to_end(&mut text).unwrap();
        String::from_utf8_lossy(&text).into_owned()
    })
}

/// `storypnt mcp` for agent `n`. It names itself, then makes `CHANGES`
/// calls, each adding a character and giving it a want. The first half of
/// its calls is written to it at once; `send_the_rest` writes the others.
fn agent(story: &Path, state: &Path, n: usize) -> Agent {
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
    let mut lines: Vec<String> = requests.iter().map(|request| format!("{request}\n")).collect();
    let rest = lines.split_off(2 + CHANGES / 2);
    let mut input = child.stdin.take().expect("its input is piped");
    input.write_all(lines.concat().as_bytes()).unwrap();
    let replies = read_all(child.stdout.take().expect("its output is piped"));
    let errors = read_all(child.stderr.take().expect("its errors are piped"));
    Agent {
        child,
        input,
        rest,
        replies,
        errors,
    }
}

/// Wait until the story's history holds `changes` changes.
fn wait_for(story: &mut Story, changes: usize, what: &str) {
    let waited = Instant::now();
    while story.head().unwrap() < changes as i64 {
        assert!(waited.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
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

    let mut agents: Vec<Agent> = (0..AGENTS).map(|n| agent(&path, &state, n)).collect();
    // The author works meanwhile, from the moment the first agent has
    // written: a change at a time, a few milliseconds apart, as at the
    // keyboard but faster. (A writer that never pauses keeps SQLite's lock
    // while the others wait their turn, which is no test of taking turns.)
    //
    // How the writes fall is left to the processes, except at the ends:
    // the agents get the second half of their calls only once the author
    // has written, and the author's last change waits for all of theirs.
    // So the writes overlap however fast one machine runs the agents.
    let place = author.world().unwrap().kind_by_key("place").unwrap().id.clone();
    wait_for(&mut author, 1, "no agent wrote");
    author.add_object(&place, "Place 0").unwrap();
    for agent in &mut agents {
        agent.send_the_rest();
    }
    for i in 1..CHANGES {
        if i == CHANGES - 1 {
            wait_for(&mut author, AGENTS * CHANGES + i, "the agents did not finish");
        }
        author.add_object(&place, &format!("Place {i}")).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }

    for (n, agent) in agents.into_iter().enumerate() {
        let output = agent.finish();
        let errors = &output.errors;
        assert!(output.status.success(), "agent {n}: {errors}");
        let replies: Vec<serde_json::Value> = output
            .replies
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(replies.len(), CHANGES + 1, "agent {n} answered every request");
        for reply in &replies[1..] {
            assert_eq!(reply["result"]["isError"], false, "agent {n}: {reply}");
            let said = reply["result"]["content"][0]["text"].as_str().unwrap_or("");
            let said: serde_json::Value = serde_json::from_str(said).unwrap();
            assert_eq!(said["changed"]["applied"], true, "agent {n} wrote directly: {said}");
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
