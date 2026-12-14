//! `storypnt install TARGET [STORY]`: how to register `storypnt mcp` with
//! an agent harness, as every datapnt tool does it. (CLI-016; convention 4)
//!
//! With no story, the server is registered once for the person (A19): its
//! launch line names no story, and each session's server works on the
//! story at or above the folder it starts in, with what the person allowed
//! for that story. With a story, or `--scope project`, it is the
//! per-project form, a story on the launch line pinning the server.
//! (AGENT-026)
//!
//! Direct and spend are on with no flag (convention A20). Content needs
//! two things, and both are printed: the flag, and the allowance on this
//! machine, which only the person gives by typing the story's name at a
//! terminal. The plain launch is printed beside them. Only `--run`
//! registers anything, and even then the allowance stays the person's to
//! give.

use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};

pub const TARGETS: &[&str] = &["mcp-claude-code", "mcp-opencode"];

/// The powers a launch can ask for, by name, in the order they are given.
pub const POWERS: &[&str] = &["content", "direct", "spend"];

/// The server's name in the harness: `storypnt` for the one registered for
/// every story, and one per story, from its file's name, for a pinned one.
fn server_name(story: Option<&Path>) -> String {
    let Some(story) = story else {
        return "storypnt".to_string();
    };
    let stem = story.file_stem().map(|stem| stem.to_string_lossy()).unwrap_or_default();
    let safe: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("storypnt-{safe}")
}

/// `storypnt mcp [STORY]` with the flags for `powers`.
fn launch(story: Option<&Path>, powers: &[String]) -> Vec<String> {
    let mut words = vec!["storypnt".to_string(), "mcp".into()];
    words.extend(story.map(|story| story.display().to_string()));
    words.extend(powers.iter().map(|name| format!("--allow-{name}")));
    words
}

/// Where opencode keeps the person's own configuration, for a server
/// registered for every project.
fn opencode_own_config() -> Option<PathBuf> {
    let base = crate::host::person_var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            crate::host::person_var("HOME")
                .or_else(|| crate::host::person_var("USERPROFILE"))
                .map(|home| PathBuf::from(home).join(".config"))
        })?;
    Some(base.join("opencode").join("opencode.json"))
}

/// How a server is registered: for the person, once, or for one project.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Person,
    Project,
}

fn registration(target: &str, story: Option<&Path>, powers: &[String], scope: Scope) -> Json {
    let name = server_name(story);
    match target {
        "mcp-claude-code" => {
            let mut command = vec!["claude".to_string(), "mcp".into(), "add".into()];
            // A pinned launch keeps the form it always had.
            match (scope, story) {
                (Scope::Person, _) => command.extend(["--scope".to_string(), "user".into()]),
                (Scope::Project, None) => command.extend(["--scope".to_string(), "project".into()]),
                (Scope::Project, Some(_)) => {}
            }
            command.extend([name, "--".into()]);
            command.extend(launch(story, powers));
            let how = match scope {
                Scope::Person => {
                    "run this once, from anywhere: each session's server serves the story in the folder it starts in"
                }
                Scope::Project => "run this in the project folder",
            };
            json!({ "how": how, "command": command })
        }
        _ => {
            let config =
                json!({ "mcp": { name: { "type": "local", "command": launch(story, powers), "enabled": true } } });
            match (scope, opencode_own_config()) {
                (Scope::Person, Some(file)) => json!({
                    "how": format!("merge into {}, opencode's own configuration, once", file.display()),
                    "file": file.display().to_string(),
                    "config": config,
                }),
                (Scope::Person, None) => json!({
                    "how": "merge into opencode's own configuration, once",
                    "config": config,
                }),
                (Scope::Project, _) => {
                    json!({ "how": "merge into opencode.json in the project folder", "config": config })
                }
            }
        }
    }
}

/// What to run or add for `target`: the registration with the powers
/// asked for, the allowance those need, and the registration without any.
/// With no `story`, one registration for every story, unless `scope` is
/// `project`.
pub fn snippet(target: &str, story: Option<&Path>, powers: &[String], scope: Option<&str>) -> Result<Json, String> {
    if !TARGETS.contains(&target) {
        return Err(format!(
            "there is no install target `{target}`; the targets are {}",
            TARGETS.join(", ")
        ));
    }
    if let Some(unknown) = powers.iter().find(|name| !POWERS.contains(&name.as_str())) {
        return Err(format!("there is no power `{unknown}`: say {}", POWERS.join(", ")));
    }
    let scope = match (scope, story) {
        (None, None) | (Some("user"), None) => Scope::Person,
        (None, Some(_)) | (Some("project"), _) => Scope::Project,
        (Some("user"), Some(_)) => {
            return Err(
                "a story on the launch line pins the server to that story, which is the per-project form: leave out --scope user, or the story"
                    .to_string(),
            );
        }
        (Some(other), _) => return Err(format!("there is no scope `{other}`: say user or project")),
    };
    // The harness may start the server from another folder: a story is
    // named by its whole path.
    let story = match story {
        Some(story) => {
            Some(std::path::absolute(story).map_err(|error| format!("cannot tell where the story is: {error}"))?)
        }
        None => None,
    };
    let story = story.as_deref();
    let mut out = json!({
        "target": target,
        "story": story.map(|story| story.display().to_string()),
        "scope": if scope == Scope::Person { "user" } else { "project" },
        "register": registration(target, story, powers, scope),
    });
    // Direct and spend are on with no flag; only content is granted, by
    // its flag and the person's allowance for each story. (Convention A20)
    if !powers.iter().any(|name| name == "content") {
        out["with_content"] = json!(
            "agents may change a story and start runs with no flag; install again with --allow content to let them read its text"
        );
    } else {
        let (how, named) = match story {
            Some(story) => (
                "once, at a terminal: it asks you to type the story's name",
                story.display().to_string(),
            ),
            None => (
                "for each story an agent may read, at a terminal: the flag is only the most any story gets, and a story you have not allowed it for keeps its text from agents",
                "STORY".to_string(),
            ),
        };
        out["allowance"] = json!({
            "how": how,
            "command": ["storypnt", "config", "set", named, "--allow", "content"],
        });
        out["without_powers"] = registration(target, story, &[], scope);
    }
    Ok(out)
}

/// The snippet as a person reads it: shell lines and comments.
pub fn as_text(snippet: &Json) -> String {
    let command = |value: &Json| -> String {
        value
            .as_array()
            .map(|words| {
                words
                    .iter()
                    .filter_map(Json::as_str)
                    .map(|word| crate::cli::shell_word(Path::new(word)))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    };
    let register = |value: &Json| -> String {
        match value.get("command") {
            Some(words) => command(words),
            None => serde_json::to_string_pretty(&value["config"]).unwrap_or_default(),
        }
    };
    let how = |value: &Json| value["how"].as_str().unwrap_or_default().to_string();
    let mut text = String::new();
    match snippet.get("allowance") {
        Some(allowance) => text.push_str(&format!(
            "# 1. Allow content ({}):\n{}\n# 2. Register the server ({}):\n",
            how(allowance),
            command(&allowance["command"]),
            how(&snippet["register"])
        )),
        None => text.push_str(&format!("# Register the server ({}):\n", how(&snippet["register"]))),
    }
    text.push_str(&register(&snippet["register"]));
    text.push('\n');
    if let Some(plain) = snippet.get("without_powers") {
        text.push_str("# Without content the agent sees ids and counts, not the text:\n");
        for line in register(plain).lines() {
            text.push_str(&format!("#   {line}\n"));
        }
    }
    if let Some(hint) = snippet.get("with_content").and_then(Json::as_str) {
        text.push_str(&format!("# {hint}.\n"));
    }
    text
}

/// Register for real (`--run`): run `claude mcp add`, or merge the server
/// into `opencode.json` in `folder`. The allowance is never given here.
pub fn run(snippet: &Json, folder: &Path) -> Result<Json, String> {
    let register = &snippet["register"];
    if let Some(words) = register["command"].as_array() {
        let words: Vec<&str> = words.iter().filter_map(Json::as_str).collect();
        let status = crate::host::command(words[0])
            .args(&words[1..])
            .current_dir(folder)
            .status()
            .map_err(|error| format!("cannot run {}: {error}; is it installed and on PATH?", words[0]))?;
        if !status.success() {
            return Err(format!("{} exited with {status}", words[0]));
        }
    } else {
        let file = match register["file"].as_str() {
            Some(file) => PathBuf::from(file),
            None => folder.join("opencode.json"),
        };
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|error| format!("cannot make {}: {error}", parent.display()))?;
        }
        let mut config: Json = match std::fs::read_to_string(&file) {
            Ok(text) => {
                serde_json::from_str(&text).map_err(|error| format!("{} is not JSON: {error}", file.display()))?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
            Err(error) => return Err(format!("cannot read {}: {error}", file.display())),
        };
        let Some(fields) = config.as_object_mut() else {
            return Err(format!("{} does not hold a JSON object", file.display()));
        };
        let servers = fields.entry("mcp").or_insert_with(|| json!({}));
        let Some(servers) = servers.as_object_mut() else {
            return Err(format!("`mcp` in {} is not an object", file.display()));
        };
        for (name, server) in register["config"]["mcp"].as_object().into_iter().flatten() {
            servers.insert(name.clone(), server.clone());
        }
        let text = serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?;
        std::fs::write(&file, text + "\n").map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    }
    let registered = match snippet["story"].as_str() {
        Some(story) => json!(story),
        None => json!("storypnt, for every story"),
    };
    let mut done = json!({ "registered": registered, "target": snippet["target"] });
    if let Some(allowance) = snippet.get("allowance") {
        done["allowance"] = allowance.clone();
    }
    Ok(done)
}
