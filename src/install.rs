//! `storypnt install TARGET [STORY]`: how to register `storypnt mcp` with
//! an agent harness, in the one form every datapnt tool has. (CLI-016;
//! AGENT-030; family convention A21)
//!
//! With no story, the server is registered once for the person (A19): its
//! launch line names no story, and each session's server works on the
//! story at or above the folder it starts in, with what the person allowed
//! for that story. With a story, or `--scope project`, it is the
//! per-project form, a story on the launch line pinning the server.
//! (AGENT-026)
//!
//! The launch flags are the server's own, passed through as written.
//! Without `--run` install prints the line and changes nothing, so an
//! agent may call it. With `--run` it does that line and nothing else: the
//! content allowance is the person's to give, at a terminal, so it is
//! printed and never run. A registration already there is left alone
//! unless `--replace` says to replace it.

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

/// `storypnt mcp [STORY] FLAGS`.
fn launch(story: Option<&Path>, flags: &[String]) -> Vec<String> {
    let mut words = vec!["storypnt".to_string(), "mcp".into()];
    words.extend(story.map(|story| story.display().to_string()));
    words.extend(flags.iter().cloned());
    words
}

/// Where a server is registered: for the person, for a project's folder
/// in a file kept with it, or (a pinned story, as it always was) for this
/// folder alone in Claude Code's own record.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    User,
    Project,
    Local,
}

impl Scope {
    fn words(self) -> &'static str {
        match self {
            Scope::User => "user scope",
            Scope::Project => "project scope",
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
/// install only reads these to say what is there already.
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
#[derive(Clone)]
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
    let mut command = vec!["claude".to_string(), "mcp".into(), "add".into()];
    // A pinned launch keeps the form it always had: Claude Code's own
    // default, this folder alone.
    match scope {
        Scope::User => command.extend(["--scope".to_string(), "user".into()]),
        Scope::Project => command.extend(["--scope".to_string(), "project".into()]),
        Scope::Local => {}
    }
    command.extend([name.to_string(), "--".into()]);
    command.extend(words.iter().cloned());
    command
}

fn claude_remove(scope: Scope, name: &str) -> Vec<String> {
    let scope = match scope {
        Scope::User => "user",
        Scope::Project => "project",
        Scope::Local => "local",
    };
    ["claude", "mcp", "remove", "--scope", scope, name]
        .map(str::to_string)
        .to_vec()
}

/// What install would do for `request`, run from `folder`: the line to
/// run or the configuration to merge, the allowance the person gives, and
/// any registration of the same name already there.
pub fn snippet(request: &Request, folder: &Path) -> Result<Json, String> {
    let target = request.target;
    if !TARGETS.contains(&target) {
        return Err(format!(
            "there is no install target `{target}`; the targets are {}",
            TARGETS.join(", ")
        ));
    }
    let scope = match (request.scope, request.story) {
        (None, None) | (Some("user"), None) => Scope::User,
        (Some("project"), None) => Scope::Project,
        (None, Some(_)) | (Some("project"), Some(_)) => Scope::Local,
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
    let story = match request.story {
        Some(story) => {
            Some(std::path::absolute(story).map_err(|error| format!("cannot tell where the story is: {error}"))?)
        }
        None => None,
    };
    let story = story.as_deref();
    let name = server_name(story);
    let words = launch(story, request.flags);

    // What is there already at this scope, and what would win over it in
    // this folder.
    let (register, found, outranked) = match target {
        "mcp-claude-code" => {
            let found = claude_entry(scope, &name, folder);
            let above: &[Scope] = match scope {
                Scope::User => &[Scope::Local, Scope::Project],
                Scope::Project => &[Scope::Local],
                Scope::Local => &[],
            };
            let outranked = above.iter().find_map(|over| claude_entry(*over, &name, folder));
            let register = json!({ "command": claude_add(scope, &name, &words) });
            (register, found, outranked)
        }
        _ => {
            let file = match scope {
                Scope::User => opencode_own_config().ok_or("cannot tell where opencode's own configuration is")?,
                _ => folder.join("opencode.json"),
            };
            let found = opencode_entry(&file, &name);
            let outranked = match scope {
                Scope::User => opencode_entry(&folder.join("opencode.json"), &name),
                _ => None,
            };
            let config =
                json!({ "mcp": { name.clone(): { "type": "local", "command": words.clone(), "enabled": true } } });
            let register = json!({ "file": file.display().to_string(), "config": config });
            (register, found, outranked)
        }
    };
    let state = match &found {
        None => "new",
        Some(found) if found.launch == words => "same",
        Some(_) => "different",
    };
    let mut out = json!({
        "target": target,
        "story": story.map(|story| story.display().to_string()),
        "name": name,
        "scope": if scope == Scope::User { "user" } else { "project" },
        "scope_words": scope.words(),
        "launch": words,
        "register": register,
        "state": state,
    });
    if let Some(found) = &found {
        out["registered"] = json!({ "file": found.file.display().to_string(), "launch": found.launch });
        if state == "different" && target == "mcp-claude-code" {
            let existing = claude_add(scope, &name, &found.launch);
            out["registered"]["command"] = json!(existing);
            if request.replace {
                out["remove"] = json!(claude_remove(scope, &name));
            }
        }
    }
    out["replace"] = json!(request.replace);
    if let Some(over) = &outranked {
        out["outranked_by"] = json!({ "file": over.file.display().to_string(), "launch": over.launch });
    }
    // Direct and spend are on with no flag; only content is granted, by
    // its flag and the person's allowance for each story. (Convention A20)
    if request.flags.iter().any(|flag| flag == "--allow-content") {
        let (how, named) = match story {
            Some(story) => ("once, at a terminal", story.display().to_string()),
            None => ("at a terminal, for each story an agent may read", "STORY".to_string()),
        };
        out["allowance"] = json!({
            "how": how,
            "command": ["storypnt", "config", "set", named, "--allow", "content"],
        });
    } else {
        out["with_content"] = json!(
            "agents may change a story and start runs with no flag; add --allow-content to let them read its text"
        );
    }
    Ok(out)
}

/// A command's words as one shell line.
fn line(value: &Json) -> String {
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
}

/// The registration as a person reads it: the line, or for opencode where
/// to merge what.
fn register_text(snippet: &Json) -> String {
    let register = &snippet["register"];
    match register.get("command") {
        Some(words) => line(words),
        None => format!(
            "# merge into {}:\n{}",
            register["file"].as_str().unwrap_or_default(),
            serde_json::to_string_pretty(&register["config"]).unwrap_or_default()
        ),
    }
}

/// The line the person runs for content, with when, as a comment.
fn allowance_text(snippet: &Json) -> Option<String> {
    let allowance = snippet.get("allowance")?;
    Some(format!(
        "{}   # {}",
        line(&allowance["command"]),
        allowance["how"].as_str().unwrap_or_default()
    ))
}

/// The sentence naming a same-named entry that wins in this folder.
fn outranked_text(snippet: &Json) -> Option<String> {
    let over = snippet.get("outranked_by")?;
    Some(format!(
        "{} has its own {} entry, which wins in this folder; install does not change it.",
        over["file"].as_str().unwrap_or_default(),
        snippet["name"].as_str().unwrap_or_default()
    ))
}

/// What is registered already, as a person reads it.
fn registered_text(snippet: &Json) -> String {
    let registered = &snippet["registered"];
    match registered.get("command") {
        Some(words) => line(words),
        None => format!(
            "{} in {}",
            line(&registered["launch"]),
            registered["file"].as_str().unwrap_or_default()
        ),
    }
}

/// The printed answer, without `--run`: the line, then the allowance line
/// for content. Anything else is a comment.
pub fn as_text(snippet: &Json) -> String {
    let mut lines = Vec::new();
    let name = snippet["name"].as_str().unwrap_or_default();
    let scope = snippet["scope_words"].as_str().unwrap_or_default();
    if let Some(remove) = snippet.get("remove") {
        lines.push(line(remove));
    }
    lines.push(register_text(snippet));
    if let Some(allowance) = allowance_text(snippet) {
        lines.push(allowance);
    }
    match snippet["state"].as_str() {
        Some("same") => lines.push(format!(
            "# {name} is registered so already, at {scope}: --run changes nothing"
        )),
        Some("different") if snippet.get("remove").is_none() => lines.push(format!(
            "# {name} is registered differently already, at {scope}: {}; --replace replaces it",
            registered_text(snippet)
        )),
        _ => {}
    }
    if let Some(over) = outranked_text(snippet) {
        lines.push(format!("# {over}"));
    }
    lines.join("\n")
}

/// The harness's name, as a sentence gives it.
fn harness(snippet: &Json) -> &'static str {
    match snippet["target"].as_str() {
        Some("mcp-opencode") => "opencode",
        _ => "Claude Code",
    }
}

/// Register for real (`--run`): do the printed line, or merge the server
/// into opencode's configuration, and nothing else. The allowance is never
/// given here. Gives what to say and what `--json` says.
pub fn run(snippet: &Json, folder: &Path) -> Result<(String, Json), String> {
    let name = snippet["name"].as_str().unwrap_or_default().to_string();
    let scope = snippet["scope_words"].as_str().unwrap_or_default().to_string();
    let with = harness(snippet);
    let mut done = json!({
        "registered": name,
        "target": snippet["target"],
        "scope": snippet["scope"],
        "story": snippet["story"],
    });
    let mut said = Vec::new();
    match (snippet["state"].as_str(), snippet["replace"].as_bool()) {
        (Some("same"), _) => {
            said.push(format!(
                "{name} is already registered with {with} at {scope}, as asked; nothing changed."
            ));
            done["changed"] = json!(false);
        }
        (Some("different"), Some(false)) => {
            return Err(format!(
                "{name} is already registered with {with} at {scope}, differently:\n  {}\nnot as asked:\n  {}\ninstall with --replace to replace it",
                registered_text(snippet),
                register_text(snippet).replace('\n', "\n  ")
            ));
        }
        _ => {
            match snippet["register"].get("command") {
                Some(_) => {
                    let mut ran = Vec::new();
                    for command in snippet
                        .get("remove")
                        .into_iter()
                        .chain([&snippet["register"]["command"]])
                    {
                        run_command(command, folder, &register_text(snippet))?;
                        ran.push(command.clone());
                    }
                    done["ran"] = json!(ran);
                }
                None => merge_opencode(snippet)?,
            }
            let verb = if snippet["state"] == "different" {
                "Replaced"
            } else {
                "Registered"
            };
            said.push(format!("{verb} {name} with {with} at {scope}."));
            done["changed"] = json!(true);
        }
    }
    if let Some(allowance) = snippet.get("allowance") {
        said.push(format!(
            "To let agents read a story's text, run this yourself ({}):\n  {}",
            allowance["how"].as_str().unwrap_or_default(),
            line(&allowance["command"])
        ));
        done["allowance"] = allowance.clone();
    }
    if let Some(over) = outranked_text(snippet) {
        said.push(over);
        done["outranked_by"] = snippet["outranked_by"].clone();
    }
    Ok((said.join("\n"), done))
}

/// Run one `claude` command from `folder`, its own output kept out of
/// storypnt's. `printed` is what to print if there is no `claude`.
fn run_command(command: &Json, folder: &Path, printed: &str) -> Result<(), String> {
    let words: Vec<&str> = command
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .collect();
    let Some(program) = crate::host::find_program(words[0]) else {
        return Err(format!(
            "{} is not on PATH, so nothing was registered; run this where it is:\n  {printed}",
            words[0]
        ));
    };
    let output = crate::host::command(program)
        .args(&words[1..])
        .current_dir(folder)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("cannot run {}: {error}", words[0]))?;
    if !output.status.success() {
        let told = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`{}` failed: {}", line(command), told.trim()));
    }
    Ok(())
}

/// Put the server into opencode's configuration, keeping all else there.
fn merge_opencode(snippet: &Json) -> Result<(), String> {
    let register = &snippet["register"];
    let file = PathBuf::from(register["file"].as_str().unwrap_or("opencode.json"));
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
    for (name, server) in register["config"]["mcp"].as_object().into_iter().flatten() {
        servers.insert(name.clone(), server.clone());
    }
    let text = serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?;
    std::fs::write(&file, text + "\n").map_err(|error| format!("cannot write {}: {error}", file.display()))
}
