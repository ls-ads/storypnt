//! One install command, the same in every datapnt tool: launch flags as
//! `storypnt mcp` spells them, a printed line that changes nothing, and
//! `--run` doing that line and no more. (AGENT-030; family convention A21)
//!
//! No test here registers anything on the person's machine: `claude` is a
//! stand-in script that writes down how it was called, in a home made for
//! the test, and PATH holds nothing else.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use common::Folder;
use serde_json::{Value as Json, json};

/// A home of the test's own, with a `bin` that holds what the test puts
/// there and nothing else.
struct Home {
    folder: Folder,
}

impl Home {
    fn new() -> Home {
        let home = Home { folder: Folder::new() };
        std::fs::create_dir_all(home.bin()).unwrap();
        std::fs::create_dir_all(home.work()).unwrap();
        home
    }

    fn path(&self) -> PathBuf {
        self.folder.file("home")
    }

    fn bin(&self) -> PathBuf {
        self.folder.file("bin")
    }

    /// The folder install is run from.
    fn work(&self) -> PathBuf {
        self.folder.file("work")
    }

    /// Put a stand-in `claude` on PATH, which writes each call's words,
    /// one call to a line, to `claude.log` in the home.
    fn with_claude(self) -> Home {
        std::fs::create_dir_all(self.path()).unwrap();
        #[cfg(windows)]
        std::fs::write(
            self.bin().join("claude.cmd"),
            "@echo off\r\n>>\"%USERPROFILE%\\claude.log\" echo %*\r\n",
        )
        .unwrap();
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let script = self.bin().join("claude");
            std::fs::write(&script, "#!/bin/sh\necho \"$*\" >> \"$HOME/claude.log\"\n").unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        self
    }

    /// What the stand-in `claude` was asked to do, one call to a line.
    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.path().join("claude.log"))
            .unwrap_or_default()
            .lines()
            .map(|line| line.trim().to_string())
            .collect()
    }

    /// Claude Code's own record of the servers registered for the person.
    fn registered_for_the_person(&self, servers: Json) {
        std::fs::create_dir_all(self.path()).unwrap();
        std::fs::write(
            self.path().join(".claude.json"),
            json!({ "numStartups": 3, "mcpServers": servers }).to_string(),
        )
        .unwrap();
    }

    fn install(&self, args: &[&str]) -> Output {
        std::fs::create_dir_all(self.path()).unwrap();
        common::storypnt()
            .arg("install")
            .args(args)
            .current_dir(self.work())
            .env("PATH", self.bin())
            .env("HOME", self.path())
            .env("USERPROFILE", self.path())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim_end().to_string()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).trim_end().to_string()
}

fn json_of(output: &Output) -> Json {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("not JSON: {}", out(output)))
}

/// The launch flags are written as `storypnt mcp` writes them and reach
/// the launch line as given; the older `--allow LIST` is still read.
#[test]
fn launch_flags_are_spelled_as_the_server_spells_them() {
    let home = Home::new();
    let line = |args: &[&str]| -> String {
        let output = home.install(args);
        assert!(output.status.success(), "{args:?}: {}", err(&output));
        out(&output).lines().next().unwrap_or_default().to_string()
    };
    assert_eq!(
        line(&["mcp-claude-code", "--allow-content", "--deny-spend"]),
        "claude mcp add --scope user storypnt -- storypnt mcp --allow-content --deny-spend"
    );
    assert_eq!(
        line(&["mcp-claude-code", "--deny-direct", "--budget", "5"]),
        "claude mcp add --scope user storypnt -- storypnt mcp --deny-direct --budget 5"
    );
    assert_eq!(
        line(&["mcp-claude-code", "--allow", "content"]),
        "claude mcp add --scope user storypnt -- storypnt mcp --allow-content"
    );
    // A launch the server would refuse is refused here.
    for refused in [
        &["mcp-claude-code", "--deny-spend", "--budget", "5"][..],
        &["mcp-claude-code", "--allow-everything"],
        &["mcp-claude-code", "--budget", "nothing"],
    ] {
        assert!(!home.install(refused).status.success(), "{refused:?}");
    }
    let help = out(&home.install(&["--help"]));
    for shown in [
        "--allow-content",
        "--deny-direct",
        "--deny-spend",
        "--budget",
        "--replace",
        "--run",
    ] {
        assert!(help.contains(shown), "{shown}: {help}");
    }
    assert!(!help.contains("--allow POWERS"), "{help}");
}

/// Without `--run` install prints the line, then, for content, the line
/// the person runs for each story, and changes nothing.
#[test]
fn without_run_it_prints_the_line_and_changes_nothing() {
    let home = Home::new().with_claude();
    let plain = home.install(&["mcp-claude-code"]);
    assert!(plain.status.success(), "{}", err(&plain));
    assert_eq!(out(&plain), "claude mcp add --scope user storypnt -- storypnt mcp");
    let content = home.install(&["mcp-claude-code", "--allow-content"]);
    let lines: Vec<String> = out(&content).lines().map(str::to_string).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[0],
        "claude mcp add --scope user storypnt -- storypnt mcp --allow-content"
    );
    assert!(
        lines[1].starts_with("storypnt config set STORY --allow content"),
        "{lines:?}"
    );
    assert_eq!(home.calls(), Vec::<String>::new());
    assert!(!common::sandbox().join("own").join("allow.ini").exists());
}

/// With `--run` it does the printed line, says in one sentence what it
/// registered and where, and gives no allowance.
#[test]
fn run_does_the_line_and_says_what_it_registered() {
    let home = Home::new().with_claude();
    let done = home.install(&["mcp-claude-code", "--allow-content", "--run"]);
    assert!(done.status.success(), "{}", err(&done));
    assert_eq!(
        home.calls(),
        ["mcp add --scope user storypnt -- storypnt mcp --allow-content"]
    );
    let said = out(&done);
    let first = said.lines().next().unwrap_or_default();
    assert!(first.contains("storypnt") && first.contains("user scope"), "{said}");
    // The allowance is printed for the person, never given.
    assert!(said.contains("storypnt config set STORY --allow content"), "{said}");
    let json = json_of(
        &Home::new()
            .with_claude()
            .install(&["mcp-claude-code", "--run", "--json"]),
    );
    assert_eq!(json["registered"], "storypnt", "{json}");
    assert_eq!(json["scope"], "user", "{json}");
}

/// With no `claude` on PATH, `--run` says so, prints the line, and fails.
#[test]
fn run_without_claude_says_so_and_fails() {
    let home = Home::new();
    let output = home.install(&["mcp-claude-code", "--run"]);
    assert!(!output.status.success());
    let said = format!("{}\n{}", out(&output), err(&output));
    assert!(said.contains("claude"), "{said}");
    assert!(
        said.contains("claude mcp add --scope user storypnt -- storypnt mcp"),
        "{said}"
    );
}

/// The same registration already there: nothing is done. A different
/// one: both are shown and install refuses, unless `--replace`.
#[test]
fn an_existing_registration_is_kept_unless_replaced() {
    let home = Home::new().with_claude();
    home.registered_for_the_person(json!({
        "storypnt": { "type": "stdio", "command": "storypnt", "args": ["mcp"], "env": {} }
    }));
    let same = home.install(&["mcp-claude-code", "--run"]);
    assert!(same.status.success(), "{}", err(&same));
    assert!(out(&same).contains("already"), "{}", out(&same));
    assert_eq!(home.calls(), Vec::<String>::new());

    let different = home.install(&["mcp-claude-code", "--allow-content", "--run"]);
    assert!(!different.status.success());
    let said = err(&different);
    assert!(
        said.contains("storypnt -- storypnt mcp\n") || said.contains("storypnt -- storypnt mcp`"),
        "{said}"
    );
    assert!(said.contains("storypnt mcp --allow-content"), "{said}");
    assert!(said.contains("--replace"), "{said}");
    assert_eq!(home.calls(), Vec::<String>::new());

    let replaced = home.install(&["mcp-claude-code", "--allow-content", "--replace", "--run"]);
    assert!(replaced.status.success(), "{}", err(&replaced));
    assert_eq!(
        home.calls(),
        [
            "mcp remove --scope user storypnt",
            "mcp add --scope user storypnt -- storypnt mcp --allow-content"
        ]
    );
}

/// A same-named entry in the folder's `.mcp.json`, which would win there,
/// is named in a sentence and left as it is.
#[test]
fn a_project_entry_that_would_win_is_named_and_left_alone() {
    let home = Home::new().with_claude();
    let project = home.work().join(".mcp.json");
    let held = json!({ "mcpServers": { "storypnt": { "command": "storypnt", "args": ["mcp", "--deny-direct"] } } })
        .to_string();
    std::fs::write(&project, &held).unwrap();
    let done = home.install(&["mcp-claude-code", "--run"]);
    assert!(done.status.success(), "{}", err(&done));
    assert!(out(&done).contains(".mcp.json"), "{}", out(&done));
    assert_eq!(std::fs::read_to_string(&project).unwrap(), held);
    assert_eq!(home.calls(), ["mcp add --scope user storypnt -- storypnt mcp"]);
}

/// `--scope project` gives the per-project form; a story still pins.
#[test]
fn project_scope_and_a_pinned_story_keep_their_forms() {
    let home = Home::new().with_claude();
    let project = home.install(&["mcp-claude-code", "--scope", "project", "--deny-spend"]);
    assert_eq!(
        out(&project),
        "claude mcp add --scope project storypnt -- storypnt mcp --deny-spend"
    );
    let story: &Path = Path::new("tides.storypnt");
    let pinned = out(&home.install(&["mcp-claude-code", story.to_str().unwrap()]));
    assert!(
        pinned.starts_with("claude mcp add storypnt-tides -- storypnt mcp "),
        "{pinned}"
    );
    assert!(pinned.contains("tides.storypnt"), "{pinned}");
}
