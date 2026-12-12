//! `storypnt install TARGET STORY`: how to register `storypnt mcp` for one
//! story with an agent harness, as every datapnt tool does it. (CLI-016;
//! convention 4)
//!
//! A launch that asks for powers needs two things, and both are printed:
//! the flags, and the allowance on this machine, which only the person
//! gives by typing the story's name at a terminal. The plain launch is
//! printed beside them. Only `--run` registers anything, and even
//! then the allowance stays the person's to give.

use std::path::Path;
use std::process::Command;

use serde_json::{Value as Json, json};

pub const TARGETS: &[&str] = &["mcp-claude-code", "mcp-opencode"];

/// The powers a launch can ask for, by name, in the order they are given.
pub const POWERS: &[&str] = &["content", "direct", "spend"];

/// The server's name in the harness: one per story, from its file's name.
fn server_name(story: &Path) -> String {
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

/// `storypnt mcp STORY` with the flags for `powers`.
fn launch(story: &str, powers: &[String]) -> Vec<String> {
    let mut words = vec!["storypnt".to_string(), "mcp".into(), story.into()];
    words.extend(powers.iter().map(|name| format!("--allow-{name}")));
    words
}

fn registration(target: &str, story: &Path, powers: &[String]) -> Json {
    let name = server_name(story);
    let story = story.display().to_string();
    match target {
        "mcp-claude-code" => {
            let mut command = vec!["claude".to_string(), "mcp".into(), "add".into(), name, "--".into()];
            command.extend(launch(&story, powers));
            json!({ "how": "run this in the project folder", "command": command })
        }
        _ => json!({
            "how": "merge into opencode.json in the project folder",
            "config": { "mcp": { name: { "type": "local", "command": launch(&story, powers), "enabled": true } } },
        }),
    }
}

/// What to run or add for `target`: the registration with the powers
/// asked for, the allowance those need, and the registration without any.
pub fn snippet(target: &str, story: &Path, powers: &[String]) -> Result<Json, String> {
    if !TARGETS.contains(&target) {
        return Err(format!(
            "there is no install target `{target}`; the targets are {}",
            TARGETS.join(", ")
        ));
    }
    if let Some(unknown) = powers.iter().find(|name| !POWERS.contains(&name.as_str())) {
        return Err(format!("there is no power `{unknown}`: say {}", POWERS.join(", ")));
    }
    // The harness may start the server from another folder: the story is
    // named by its whole path.
    let story = std::path::absolute(story).map_err(|error| format!("cannot tell where the story is: {error}"))?;
    let mut out = json!({
        "target": target,
        "story": story.display().to_string(),
        "register": registration(target, &story, powers),
    });
    if powers.is_empty() {
        out["with_powers"] = json!(
            "install again with --allow content,direct,spend (or fewer) for the flags and the allowance they need"
        );
    } else {
        out["allowance"] = json!({
            "how": "once, at a terminal: it asks you to type the story's name, and --allow is the whole list",
            "command": ["storypnt", "config", "set", story.display().to_string(), "--allow", powers.join(",")],
        });
        out["without_powers"] = registration(target, &story, &[]);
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
            "# 1. Allow the powers ({}):\n{}\n# 2. Register the server ({}):\n",
            how(allowance),
            command(&allowance["command"]),
            how(&snippet["register"])
        )),
        None => text.push_str(&format!("# Register the server ({}):\n", how(&snippet["register"]))),
    }
    text.push_str(&register(&snippet["register"]));
    text.push('\n');
    if let Some(plain) = snippet.get("without_powers") {
        text.push_str("# Without powers the agent sees ids and counts only:\n");
        for line in register(plain).lines() {
            text.push_str(&format!("#   {line}\n"));
        }
    }
    if let Some(hint) = snippet.get("with_powers").and_then(Json::as_str) {
        text.push_str(&format!("# To grant powers, {hint}.\n"));
    }
    text
}

/// Register for real (`--run`): run `claude mcp add`, or merge the server
/// into `opencode.json` in `folder`. The allowance is never given here.
pub fn run(snippet: &Json, folder: &Path) -> Result<Json, String> {
    let register = &snippet["register"];
    if let Some(words) = register["command"].as_array() {
        let words: Vec<&str> = words.iter().filter_map(Json::as_str).collect();
        let status = Command::new(words[0])
            .args(&words[1..])
            .current_dir(folder)
            .status()
            .map_err(|error| format!("cannot run {}: {error}; is it installed and on PATH?", words[0]))?;
        if !status.success() {
            return Err(format!("{} exited with {status}", words[0]));
        }
    } else {
        let file = folder.join("opencode.json");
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
    let mut done = json!({ "registered": snippet["story"], "target": snippet["target"] });
    if let Some(allowance) = snippet.get("allowance") {
        done["allowance"] = allowance.clone();
    }
    Ok(done)
}
