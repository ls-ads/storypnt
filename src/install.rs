//! `storypnt install TARGET [STORY]`: register `storypnt mcp` with an
//! agent harness, in the one form every datapnt tool has. (CLI-016;
//! AGENT-030; family convention A21)
//!
//! With no story, the server is registered once for the person (A19): its
//! launch line names no story, and each session's server works on the
//! story at or above the folder it starts in, with what the person allowed
//! for that story. A story on the line pins the server to it, registered
//! for this folder unless `--scope user` says otherwise. (AGENT-026)
//!
//! The launch flags are the server's own, passed through as written.
//! With no other flag install registers: it does the line and nothing
//! else. `--print` shows the line and changes nothing, so an agent may
//! call it. The content allowance is the person's to give, at a terminal,
//! so it is printed and never run. A registration already there is left
//! alone unless `--replace` says to replace it.
//!
//! Every tool answers in the same two shapes: plain, where each line to
//! paste stands alone and every other line is a `#` comment, and one JSON
//! object with the family's fields.

use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};

pub const TARGETS: &[&str] = &["mcp-claude-code", "mcp-opencode"];

/// The powers the older `--allow LIST` may name.
pub const POWERS: &[&str] = &["content", "direct", "spend"];

/// What a person asked install for.
pub struct Request<'a> {
    pub target: &'a str,
    pub story: Option<&'a Path>,
    /// The launch flags, as `storypnt mcp` takes them.
    pub flags: &'a [String],
    pub scope: Option<&'a str>,
    pub replace: bool,
}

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

/// `storypnt mcp [STORY] FLAGS`, the program named bare.
fn launch(story: Option<&Path>, flags: &[String]) -> Vec<String> {
    let mut words = vec!["storypnt".to_string(), "mcp".into()];
    words.extend(story.map(|story| story.display().to_string()));
    words.extend(flags.iter().cloned());
    words
}

/// Where a server is registered: for the person, or for a project's
/// folder in a file kept with it. Claude Code's own third, for one folder
/// in its record, is read, as it can win over either, but never written.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    User,
    Project,
    Local,
}

impl Scope {
    fn name(self) -> &'static str {
        match self {
            Scope::User => "user",
            Scope::Project => "project",
            Scope::Local => "local",
        }
    }

    fn words(self) -> &'static str {
        match self {
            Scope::User => "user scope",
            Scope::Project => "project scope, for this folder",
            Scope::Local => "local scope, for this folder",
        }
    }
}

/// The person's home, as the harnesses find it: Windows programs take the
/// user's profile, the others HOME.
fn home() -> Option<PathBuf> {
    let (first, second) = match cfg!(windows) {
        true => ("USERPROFILE", "HOME"),
        false => ("HOME", "USERPROFILE"),
    };
    crate::host::person_var(first)
        .or_else(|| crate::host::person_var(second))
        .map(PathBuf::from)
}

/// Claude Code's own record of the servers it knows, for the person and
/// for each folder: `.claude.json` in its configuration folder.
fn claude_record() -> Option<PathBuf> {
    match crate::host::person_var("CLAUDE_CONFIG_DIR") {
        Some(folder) => Some(PathBuf::from(folder).join(".claude.json")),
        None => Some(home()?.join(".claude.json")),
    }
}

/// Where opencode keeps the person's own configuration, for a server
/// registered for every project.
fn opencode_own_config() -> Option<PathBuf> {
    let base = crate::host::person_var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|home| home.join(".config")))?;
    Some(base.join("opencode").join("opencode.json"))
}

/// A JSON file, or nothing if it is not there or cannot be read as JSON:
/// install only reads these to say what is there already, and never
/// starts a server or the harness to find out.
fn read_json(file: &Path) -> Option<Json> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// Two folder names the same, however each writes its separators (and on
/// Windows, its letters' case).
fn same_folder(recorded: &str, folder: &Path) -> bool {
    let plain = |name: &str| {
        let name = name.replace('\\', "/");
        let name = name.trim_end_matches('/').to_string();
        if cfg!(windows) { name.to_lowercase() } else { name }
    };
    plain(recorded) == plain(&folder.display().to_string())
}

/// A server already registered under `name`: where, and its launch line.
struct Found {
    file: PathBuf,
    launch: Vec<String>,
}

/// A Claude Code entry's launch line: its command, then its arguments.
fn claude_launch(entry: &Json) -> Option<Vec<String>> {
    let mut words = vec![entry.get("command")?.as_str()?.to_string()];
    for arg in entry.get("args").and_then(Json::as_array).into_iter().flatten() {
        words.push(arg.as_str()?.to_string());
    }
    Some(words)
}

/// The Claude Code entry for `name` at `scope`, run from `folder`.
fn claude_entry(scope: Scope, name: &str, folder: &Path) -> Option<Found> {
    let (file, entry) = match scope {
        Scope::User => {
            let file = claude_record()?;
            let entry = read_json(&file)?.get("mcpServers")?.get(name)?.clone();
            (file, entry)
        }
        Scope::Project => {
            let file = folder.join(".mcp.json");
            let entry = read_json(&file)?.get("mcpServers")?.get(name)?.clone();
            (file, entry)
        }
        Scope::Local => {
            let file = claude_record()?;
            let record = read_json(&file)?;
            let entry = record
                .get("projects")?
                .as_object()?
                .iter()
                .find(|(recorded, _)| same_folder(recorded, folder))?
                .1
                .get("mcpServers")?
                .get(name)?
                .clone();
            (file, entry)
        }
    };
    Some(Found {
        file,
        launch: claude_launch(&entry)?,
    })
}

/// The opencode entry for `name` in `file`.
fn opencode_entry(file: &Path, name: &str) -> Option<Found> {
    let entry = read_json(file)?.get("mcp")?.get(name)?.get("command")?.clone();
    let launch: Option<Vec<String>> = entry
        .as_array()?
        .iter()
        .map(|word| word.as_str().map(str::to_string))
        .collect();
    Some(Found {
        file: file.to_path_buf(),
        launch: launch?,
    })
}

/// `claude mcp add` for `name` at `scope`, launching `words`.
fn claude_add(scope: Scope, name: &str, words: &[String]) -> Vec<String> {
    let mut command = ["claude", "mcp", "add", "--scope", scope.name(), name, "--"]
        .map(str::to_string)
        .to_vec();
    command.extend(words.iter().cloned());
    command
}

fn claude_remove(scope: Scope, name: &str) -> Vec<String> {
    ["claude", "mcp", "remove", "--scope", scope.name(), name]
        .map(str::to_string)
        .to_vec()
}

/// A command's words as one shell line.
fn line(words: &[String]) -> String {
    words
        .iter()
        .map(|word| crate::cli::shell_word(Path::new(word)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What install does for `request`, run from `folder`, before it does
/// anything: the family's fields, with `status` "printed", and storypnt's
/// own beside them.
pub fn snippet(request: &Request, folder: &Path) -> Result<Json, String> {
    let target = request.target;
    if !TARGETS.contains(&target) {
        return Err(format!(
            "there is no install target `{target}`; the targets are {}",
            TARGETS.join(", ")
        ));
    }
    let scope = match request.scope {
        None if request.story.is_some() => Scope::Project,
        None | Some("user") => Scope::User,
        Some("project") => Scope::Project,
        Some(other) => return Err(format!("there is no scope `{other}`: say user or project")),
    };
    // The harness may start the server from another folder: a story is
    // named by its whole path.
    let story = match request.story {
        Some(story) => {
            Some(std::path::absolute(story).map_err(|error| format!("cannot tell where the story is: {error}"))?)
        }
        None => None,
    };
    let story = story.as_deref();
    let name = server_name(story);
    let words = launch(story, request.flags);
    let mut notes = Vec::new();
    if let (Scope::User, Some(story)) = (scope, story) {
        notes.push(format!(
            "Registered for the person, every session will serve {} alone, whatever folder it starts in.",
            story.display()
        ));
    }

    // What is there already at this scope, and what would win over it in
    // this folder.
    let mut out = match target {
        "mcp-claude-code" => {
            let command = claude_add(scope, &name, &words);
            let found = claude_entry(scope, &name, folder);
            let above: &[Scope] = match scope {
                Scope::User => &[Scope::Local, Scope::Project],
                _ => &[Scope::Local],
            };
            if let Some(over) = above.iter().find_map(|over| claude_entry(*over, &name, folder)) {
                notes.push(format!(
                    "{} has its own {name} entry, which wins in this folder; install does not change it.",
                    over.file.display()
                ));
            }
            let existing = found
                .as_ref()
                .map(|found| line(&claude_add(scope, &name, &found.launch)));
            let mut out = json!({
                "line": line(&command),
                "command": command,
                "existing": existing,
            });
            if request.replace {
                out["remove"] = json!(line(&claude_remove(scope, &name)));
                out["remove_command"] = json!(claude_remove(scope, &name));
            }
            out["same"] = json!(found.is_some_and(|found| found.launch == words));
            out
        }
        _ => {
            let file = match scope {
                Scope::User => opencode_own_config().ok_or("cannot tell where opencode's own configuration is")?,
                _ => folder.join("opencode.json"),
            };
            let found = opencode_entry(&file, &name);
            if scope == Scope::User
                && let Some(over) = opencode_entry(&folder.join("opencode.json"), &name)
            {
                notes.push(format!(
                    "{} has its own {name} entry, which wins in this folder; install does not change it.",
                    over.file.display()
                ));
            }
            let config =
                json!({ "mcp": { name.clone(): { "type": "local", "command": words.clone(), "enabled": true } } });
            let existing = found
                .as_ref()
                .map(|found| format!("{} in {}", line(&found.launch), found.file.display()));
            json!({
                "line": config.to_string(),
                "command": null,
                "existing": existing,
                "file": file.display().to_string(),
                "config": config,
                "same": found.is_some_and(|found| found.launch == words),
            })
        }
    };
    // `existing` is a registration found that is not this one.
    if out["same"] == true {
        out["existing"] = Json::Null;
    }
    out["target"] = json!(target);
    out["scope"] = json!(scope.name());
    out["scope_words"] = json!(scope.words());
    out["replace"] = json!(request.replace);
    out["status"] = json!("printed");
    out["said"] = Json::Null;
    out["name"] = json!(name);
    out["story"] = json!(story.map(|story| story.display().to_string()));
    out["launch"] = json!(words);
    out["notes"] = json!(notes);
    // Direct and spend are on with no flag; only content is granted, by
    // its flag and the person's allowance for each story. (Convention A20)
    out["allowance"] = Json::Null;
    if request.flags.iter().any(|flag| flag == "--allow-content") {
        let (how, named) = match story {
            Some(story) => ("once, at a terminal", story.display().to_string()),
            None => ("at a terminal, for each story an agent may read", "STORY".to_string()),
        };
        out["allowance"] = json!(line(
            &["storypnt", "config", "set", &named, "--allow", "content"].map(str::to_string)
        ));
        out["allowance_how"] = json!(how);
    }
    Ok(out)
}

/// The harness's name, as a sentence gives it.
fn harness(snippet: &Json) -> &'static str {
    match snippet["target"].as_str() {
        Some("mcp-opencode") => "opencode",
        _ => "Claude Code",
    }
}

fn text<'a>(snippet: &'a Json, field: &str) -> &'a str {
    snippet[field].as_str().unwrap_or_default()
}

/// Register (`print` false) or only look (`print` true): the snippet with
/// its `status` and `said` filled in, and `failed` set when install must
/// exit with a failure after saying so.
pub fn run(mut snippet: Json, folder: &Path, print: bool) -> Result<Json, String> {
    let name = text(&snippet, "name").to_string();
    let scope = text(&snippet, "scope_words").to_string();
    let with = harness(&snippet);
    let different = !snippet["existing"].is_null();
    let said = |snippet: &mut Json, status: &str, said: String| {
        snippet["status"] = json!(status);
        snippet["said"] = json!(said);
    };
    if print {
        return Ok(snippet);
    }
    if snippet["same"] == true {
        said(
            &mut snippet,
            "unchanged",
            format!("{name} is already registered with {with} at {scope}, the same way; nothing changed."),
        );
        return Ok(snippet);
    }
    if different && !is_replacing(&snippet) {
        said(
            &mut snippet,
            "refused",
            format!(
                "{name} is already registered with {with} at {scope}, differently; install with --replace to replace it"
            ),
        );
        snippet["failed"] = json!(true);
        return Ok(snippet);
    }
    match snippet["command"].as_array() {
        Some(_) => {
            let mut commands = Vec::new();
            if different {
                commands.push(snippet["remove_command"].clone());
            }
            commands.push(snippet["command"].clone());
            for command in &commands {
                let words: Vec<String> = serde_json::from_value(command.clone()).unwrap_or_default();
                match run_command(&words, folder)? {
                    true => {}
                    false => {
                        said(
                            &mut snippet,
                            "printed",
                            format!(
                                "{} is not on PATH, so nothing was registered; run the line yourself where it is",
                                words[0]
                            ),
                        );
                        snippet["failed"] = json!(true);
                        return Ok(snippet);
                    }
                }
            }
        }
        None => merge_opencode(&snippet)?,
    }
    let (status, verb) = if different {
        ("replaced", "Replaced")
    } else {
        ("registered", "Registered")
    };
    said(&mut snippet, status, format!("{verb} {name} with {with} at {scope}."));
    Ok(snippet)
}

/// Whether `--replace` was given.
fn is_replacing(snippet: &Json) -> bool {
    snippet["replace"] == true
}

/// The answer as a person reads it: each line to paste alone on its line,
/// the program named bare, and every other line a `#` comment.
pub fn as_text(snippet: &Json) -> String {
    let mut lines: Vec<String> = Vec::new();
    let name = text(snippet, "name");
    let scope = text(snippet, "scope_words");
    let with = harness(snippet);
    let failed = snippet["failed"] == true;
    let register = |lines: &mut Vec<String>| match snippet["command"].is_null() {
        false => lines.push(text(snippet, "line").to_string()),
        true => lines.extend(
            serde_json::to_string_pretty(&snippet["config"])
                .unwrap_or_default()
                .lines()
                .map(str::to_string),
        ),
    };
    let existing = || format!("# {}", text(snippet, "existing"));
    match text(snippet, "status") {
        "printed" if failed => {
            lines.push(format!("# Register {name} with {with}, at {scope}:"));
            register(&mut lines);
        }
        "printed" => {
            if snippet["same"] == true {
                lines.push(format!(
                    "# {name} is registered so already, at {scope}: installing changes nothing."
                ));
            } else if !snippet["existing"].is_null() {
                lines.push(format!("# {name} is registered differently already, at {scope}:"));
                lines.push(existing());
                if is_replacing(snippet) {
                    lines.push("# Installing with --replace removes it, then registers this:".to_string());
                    if !snippet["remove"].is_null() {
                        lines.push(text(snippet, "remove").to_string());
                    }
                } else {
                    lines.push("# Installing refuses; with --replace it would register this instead:".to_string());
                }
            } else {
                match snippet["command"].is_null() {
                    false => lines.push(format!("# Register {name} with {with}, at {scope}:")),
                    true => lines.push(format!("# Merge this into {}:", text(snippet, "file"))),
                }
            }
            register(&mut lines);
        }
        "registered" => {
            lines.push(format!("# {}", text(snippet, "said")));
            register(&mut lines);
        }
        "replaced" => {
            lines.push(format!("# {}", text(snippet, "said")));
            if !snippet["remove"].is_null() {
                lines.push(text(snippet, "remove").to_string());
            }
            register(&mut lines);
        }
        "unchanged" => lines.push(format!("# {}", text(snippet, "said"))),
        _ => {
            // Refused: both registrations, neither to paste.
            lines.push(format!(
                "# {name} is registered with {with} at {scope} already, differently:"
            ));
            lines.push(existing());
            lines.push("# Not as this install would register it:".to_string());
            lines.push(format!("# {}", text(snippet, "line")));
        }
    }
    if let Some(allowance) = snippet["allowance"].as_str()
        && text(snippet, "status") != "refused"
    {
        lines.push(format!(
            "# Then allow content yourself, {}:",
            text(snippet, "allowance_how")
        ));
        lines.push(allowance.to_string());
    }
    for note in snippet["notes"].as_array().into_iter().flatten() {
        lines.push(format!("# {}", note.as_str().unwrap_or_default()));
    }
    lines.join("\n")
}

/// The answer as one object: the family's fields, and storypnt's own.
pub fn as_json(snippet: &Json) -> Json {
    let mut out = snippet.clone();
    if let Some(fields) = out.as_object_mut() {
        for inner in [
            "same",
            "scope_words",
            "remove_command",
            "allowance_how",
            "failed",
            "replace",
        ] {
            fields.remove(inner);
        }
    }
    out
}

/// Run one `claude` command from `folder`, its own output kept out of
/// storypnt's. False when there is no such program on PATH.
fn run_command(words: &[String], folder: &Path) -> Result<bool, String> {
    let Some(program) = crate::host::find_program(&words[0]) else {
        return Ok(false);
    };
    let output = crate::host::command(program)
        .args(&words[1..])
        .current_dir(folder)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("cannot run {}: {error}", words[0]))?;
    if !output.status.success() {
        let told = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`{}` failed: {}", line(words), told.trim()));
    }
    Ok(true)
}

/// Put the server into opencode's configuration, keeping all else there.
fn merge_opencode(snippet: &Json) -> Result<(), String> {
    let file = PathBuf::from(text(snippet, "file"));
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("cannot make {}: {error}", parent.display()))?;
    }
    let mut config: Json = match std::fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| format!("{} is not JSON: {error}", file.display()))?,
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
    for (name, server) in snippet["config"]["mcp"].as_object().into_iter().flatten() {
        servers.insert(name.clone(), server.clone());
    }
    let text = serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?;
    std::fs::write(&file, text + "\n").map_err(|error| format!("cannot write {}: {error}", file.display()))
}
