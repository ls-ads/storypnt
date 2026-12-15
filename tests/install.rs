//! One install command, the same in every datapnt tool: launch flags as
//! `storypnt mcp` spells them; with no other flag it registers, doing the
//! line and no more; `--print` shows the line and changes nothing; and
//! the same plain and JSON shapes in every tool. (AGENT-030; family
//! convention A21)
//!
//! No test here registers anything on the person's machine: `claude` is a
//! stand-in script that writes down how it was called, in a home made for
//! the test, and PATH holds nothing else.

mod common;

use std::path::PathBuf;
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

/// The lines a person pastes: every plain line that is not a comment.
fn pasted(output: &Output) -> Vec<String> {
    out(output)
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

const PLAIN: &str = "claude mcp add --scope user storypnt -- storypnt mcp";

/// The launch flags are written as `storypnt mcp` writes them and reach
/// the launch line as given; the older `--allow LIST` is still read.
#[test]
fn launch_flags_are_spelled_as_the_server_spells_them() {
    let home = Home::new();
    let line = |args: &[&str]| -> String {
        let mut args = args.to_vec();
        args.extend(["--print", "--json"]);
        let output = home.install(&args);
        assert!(output.status.success(), "{args:?}: {}", err(&output));
        json_of(&output)["line"].as_str().unwrap_or_default().to_string()
    };
    assert_eq!(
        line(&["mcp-claude-code", "--allow-content", "--deny-spend"]),
        format!("{PLAIN} --allow-content --deny-spend")
    );
    assert_eq!(
        line(&["mcp-claude-code", "--deny-direct", "--budget", "5"]),
        format!("{PLAIN} --deny-direct --budget 5")
    );
    assert_eq!(
        line(&["mcp-claude-code", "--allow", "content"]),
        format!("{PLAIN} --allow-content")
    );
    // A launch the server would refuse is refused here.
    for refused in [
        &["mcp-claude-code", "--deny-spend", "--budget", "5", "--print"][..],
        &["mcp-claude-code", "--allow-everything", "--print"],
        &["mcp-claude-code", "--budget", "nothing", "--print"],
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
        "--print",
    ] {
        assert!(help.contains(shown), "{shown}: {help}");
    }
    assert!(!help.contains("--run"), "{help}");
    assert!(!help.contains("--allow POWERS"), "{help}");
}

/// `--print` shows the line, then for content the line the person runs
/// for each story, each standing alone, and changes nothing.
#[test]
fn print_shows_the_lines_and_changes_nothing() {
    let home = Home::new().with_claude();
    let plain = home.install(&["mcp-claude-code", "--print"]);
    assert!(plain.status.success(), "{}", err(&plain));
    assert_eq!(pasted(&plain), [PLAIN]);
    let content = home.install(&["mcp-claude-code", "--allow-content", "--print"]);
    assert_eq!(
        pasted(&content),
        [
            format!("{PLAIN} --allow-content"),
            "storypnt config set STORY --allow content".to_string()
        ]
    );
    let json = json_of(&home.install(&["mcp-claude-code", "--allow-content", "--print", "--json"]));
    assert_eq!(json["target"], "mcp-claude-code", "{json}");
    assert_eq!(json["scope"], "user", "{json}");
    assert_eq!(json["status"], "printed", "{json}");
    assert_eq!(json["line"], format!("{PLAIN} --allow-content"), "{json}");
    assert_eq!(
        json["command"],
        json!([
            "claude",
            "mcp",
            "add",
            "--scope",
            "user",
            "storypnt",
            "--",
            "storypnt",
            "mcp",
            "--allow-content"
        ]),
        "{json}"
    );
    assert_eq!(json["allowance"], "storypnt config set STORY --allow content", "{json}");
    assert_eq!(json["existing"], Json::Null, "{json}");
    assert_eq!(json["said"], Json::Null, "{json}");
    assert_eq!(home.calls(), Vec::<String>::new());
    assert!(!common::sandbox().join("own").join("allow.ini").exists());
}

/// With no other flag install registers: it does the line, says in one
/// sentence what it registered and where, and gives no allowance.
#[test]
fn install_registers_and_says_what_it_registered() {
    let home = Home::new().with_claude();
    let done = home.install(&["mcp-claude-code", "--allow-content"]);
    assert!(done.status.success(), "{}", err(&done));
    assert_eq!(home.calls(), [format!("{} --allow-content", &PLAIN["claude ".len()..])]);
    assert_eq!(
        pasted(&done),
        [
            format!("{PLAIN} --allow-content"),
            "storypnt config set STORY --allow content".to_string()
        ]
    );
    let said = out(&done);
    assert!(
        said.lines()
            .any(|line| line.starts_with('#') && line.contains("user scope")),
        "{said}"
    );
    let again = Home::new().with_claude();
    let json = json_of(&again.install(&["mcp-claude-code", "--json"]));
    assert_eq!(json["status"], "registered", "{json}");
    assert_eq!(json["scope"], "user", "{json}");
    assert_eq!(json["line"], PLAIN, "{json}");
    assert_eq!(json["allowance"], Json::Null, "{json}");
    assert!(
        json["said"].as_str().unwrap_or_default().contains("user scope"),
        "{json}"
    );
    assert_eq!(again.calls(), [&PLAIN["claude ".len()..]]);
}

/// With no `claude` on PATH, install says so, prints the line, and fails.
#[test]
fn without_claude_it_says_so_and_fails() {
    let home = Home::new();
    let output = home.install(&["mcp-claude-code"]);
    assert!(!output.status.success());
    assert_eq!(pasted(&output), [PLAIN]);
    assert!(err(&output).contains("claude"), "{}", err(&output));
}

/// The same registration already there: nothing is done. A different
/// one: both are shown and install refuses, unless `--replace`; with
/// `--print` it is only noted.
#[test]
fn an_existing_registration_is_kept_unless_replaced() {
    let home = Home::new().with_claude();
    home.registered_for_the_person(json!({
        "storypnt": { "type": "stdio", "command": "storypnt", "args": ["mcp"], "env": {} }
    }));
    let same = home.install(&["mcp-claude-code", "--json"]);
    assert!(same.status.success(), "{}", err(&same));
    assert_eq!(json_of(&same)["status"], "unchanged");
    assert_eq!(home.calls(), Vec::<String>::new());

    let different = home.install(&["mcp-claude-code", "--allow-content", "--json"]);
    assert!(!different.status.success());
    let json = json_of(&different);
    assert_eq!(json["status"], "refused", "{json}");
    assert_eq!(json["existing"], PLAIN, "{json}");
    assert_eq!(json["line"], format!("{PLAIN} --allow-content"), "{json}");
    assert!(
        json["said"].as_str().unwrap_or_default().contains("--replace"),
        "{json}"
    );
    let plain = home.install(&["mcp-claude-code", "--allow-content"]);
    assert!(!plain.status.success());
    assert!(out(&plain).contains(&format!("# {PLAIN}\n")), "{}", out(&plain));
    assert_eq!(home.calls(), Vec::<String>::new());

    let looked = home.install(&["mcp-claude-code", "--allow-content", "--print", "--json"]);
    assert!(looked.status.success(), "{}", err(&looked));
    assert_eq!(json_of(&looked)["existing"], PLAIN);

    let replaced = home.install(&["mcp-claude-code", "--allow-content", "--replace", "--json"]);
    assert!(replaced.status.success(), "{}", err(&replaced));
    assert_eq!(json_of(&replaced)["status"], "replaced");
    assert_eq!(
        home.calls(),
        [
            "mcp remove --scope user storypnt".to_string(),
            format!("{} --allow-content", &PLAIN["claude ".len()..])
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
    let done = home.install(&["mcp-claude-code"]);
    assert!(done.status.success(), "{}", err(&done));
    assert!(
        out(&done)
            .lines()
            .any(|line| line.starts_with('#') && line.contains(".mcp.json")),
        "{}",
        out(&done)
    );
    assert_eq!(std::fs::read_to_string(&project).unwrap(), held);
    assert_eq!(home.calls(), [&PLAIN["claude ".len()..]]);
}

/// A story without `--scope` registers for this folder and pins the
/// server to it; with `--scope user` every session serves that story.
#[test]
fn a_story_registers_for_this_folder_unless_told_otherwise() {
    let home = Home::new().with_claude();
    let project = json_of(&home.install(&[
        "mcp-claude-code",
        "--scope",
        "project",
        "--deny-spend",
        "--print",
        "--json",
    ]));
    assert_eq!(
        project["line"],
        "claude mcp add --scope project storypnt -- storypnt mcp --deny-spend"
    );
    let story = home.work().join("tides.storypnt");
    let pinned = json_of(&home.install(&["mcp-claude-code", "tides.storypnt", "--print", "--json"]));
    assert_eq!(pinned["scope"], "project", "{pinned}");
    let line = pinned["line"].as_str().unwrap_or_default();
    assert!(
        line.starts_with("claude mcp add --scope project storypnt-tides -- storypnt mcp "),
        "{line}"
    );
    assert!(
        line.contains(&story.display().to_string()) || line.contains("tides.storypnt"),
        "{line}"
    );
    let everywhere = home.install(&["mcp-claude-code", "tides.storypnt", "--scope", "user", "--print"]);
    assert!(everywhere.status.success(), "{}", err(&everywhere));
    assert!(
        pasted(&everywhere)[0].starts_with("claude mcp add --scope user storypnt-tides -- storypnt mcp "),
        "{}",
        out(&everywhere)
    );
    assert!(
        out(&everywhere)
            .lines()
            .any(|line| line.starts_with('#') && line.contains("every session")),
        "{}",
        out(&everywhere)
    );
}

/// `--run` is gone: refused as any flag install does not know is, with
/// the usage, and nothing registered. (Convention A21)
#[test]
fn run_is_refused_as_an_unknown_flag() {
    let home = Home::new().with_claude();
    for args in [
        &["mcp-claude-code", "--run"][..],
        &["mcp-opencode", "--run"],
        &["mcp-claude-code", "--print", "--run"],
    ] {
        let output = home.install(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {}", out(&output));
        assert!(err(&output).contains("Usage:"), "{args:?}: {}", err(&output));
        assert_eq!(out(&output), "", "{args:?}");
    }
    assert_eq!(home.calls(), Vec::<String>::new());
}
