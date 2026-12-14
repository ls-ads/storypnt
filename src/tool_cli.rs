//! The agent's tools as commands: `storypnt read STORY OBJECT`, and one
//! command for every other tool an agent is given over MCP. (CLI-013)
//!
//! The commands are read from the same table the MCP server lists, so the
//! two faces cannot drift apart: a tool's required arguments follow the
//! story in the order the table gives them, and the rest are flags named
//! as the arguments are, with `-` for `_` (`save_prose` is `save-prose`).
//! Each runs through the same `Agent` as an agent's call, so it is held to
//! the same rules and gives the same answer.

use std::ffi::OsString;
use std::path::PathBuf;

use serde_json::{Map, Value as Json};

use crate::policy::{Agent, Powers, Trust};
use crate::toolbox;

/// A tool asked for on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The tool's name, as the MCP table has it.
    pub tool: String,
    pub story: PathBuf,
    /// The arguments, as an agent would send them.
    pub args: Json,
    /// Print the answer as an agent is sent it, with `--json`.
    pub json: bool,
    /// A task sent to a model starts without asking, with `--yes`.
    pub yes: bool,
    /// `--from FILE`: what `-` stands for, read from the file rather
    /// than standard input, so that a person at a terminal need not pipe
    /// it, and stays the person. (Convention A16)
    pub from: Option<PathBuf>,
    /// Whether a terminal is on standard input: the person typing, who is
    /// the author, rather than a script. Set as the command starts.
    /// (Convention A16)
    pub at_terminal: bool,
}

/// The nouns of the tools `NAMED` gives: each is the first word of a
/// command of two.
pub const GROUPS: [&str; 4] = ["proposal", "version", "task", "scene"];

/// Tools named VERB_NOUN, whose command is NOUN VERB. (Convention 2.1,
/// A8, A13; CLI-011, CLI-013)
const NAMED: [(&str, &str); 10] = [
    ("add_proposal", "proposal add"),
    ("list_proposals", "proposal list"),
    ("apply_proposals", "proposal apply"),
    ("reject_proposal", "proposal reject"),
    ("list_versions", "version list"),
    ("list_tasks", "task list"),
    ("show_task", "task show"),
    ("submit_task", "task submit"),
    ("draft_scene", "scene draft"),
    ("check_scene", "scene check"),
];

/// Tools whose command was there first, read by hand because it takes
/// more than the tool does: a scene by name, a person's yes, `--out`, the
/// bible. Each runs the same operation and its `--json` gives the tool's
/// answer; tests/cli.rs holds the two together. (CLI-013)
pub const BY_HAND: [&str; 4] = ["status", "plan", "run", "export"];

/// Tools that read no story: what they say is storypnt's own.
const STORYLESS: [&str; 2] = ["list_tasks", "show_task"];

/// Arguments given as a flag even where they are required: `--model`, as
/// every tool of the family takes it. (Convention 13.2)
const FLAGGED: [&str; 1] = ["model"];

fn storyless(tool: &Json) -> bool {
    STORYLESS.iter().any(|name| tool["name"] == *name)
}

/// The command for a tool: its name with `-` for `_`, or a space after
/// its group.
pub fn command_of(tool: &str) -> String {
    if let Some((_, command)) = NAMED.iter().find(|(name, _)| *name == tool) {
        return command.to_string();
    }
    match tool.split_once('_') {
        Some((group, what)) if GROUPS.contains(&group) => format!("{group} {}", what.replace('_', "-")),
        _ => tool.replace('_', "-"),
    }
}

/// The commands that have new names, and the new: an old name is
/// refused, naming the new one, never kept beside it. (CLI-013)
const RENAMED: [(&str, &str); 6] = [
    ("propose", "proposal add"),
    ("review list", "proposal list"),
    ("review apply", "proposal apply"),
    ("review reject", "proposal reject"),
    ("read", "show"),
    ("versions", "version list"),
];

/// The new name of a command that has one.
pub fn renamed(old: &str) -> Option<&'static str> {
    RENAMED.iter().find(|(was, _)| *was == old).map(|(_, now)| *now)
}

/// The tool a command names, if it names one.
fn tool_of(command: &str) -> Option<Json> {
    if command.contains('_') || BY_HAND.contains(&command) {
        return None;
    }
    let named = NAMED.iter().find(|(_, named)| *named == command);
    let name = match command.split_once(' ') {
        _ if named.is_some() => named?.0.to_string(),
        Some((group, what)) if GROUPS.contains(&group) => format!("{group}_{}", what.replace('-', "_")),
        Some(_) => return None,
        None => command.replace('-', "_"),
    };
    toolbox::manifest()
        .into_iter()
        .find(|tool| tool["name"] == name.as_str())
}

/// Whether `command` is one of the tools' commands.
pub fn is_tool(command: &str) -> bool {
    tool_of(command).is_some()
}

/// The commands, in the order the table gives the tools.
pub fn commands() -> Vec<String> {
    toolbox::manifest()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .filter(|name| !BY_HAND.contains(name))
        .map(command_of)
        .collect()
}

/// The arguments a tool takes: its required ones in order, then the rest.
fn arguments(tool: &Json) -> (Vec<String>, Map<String, Json>) {
    let schema = &tool["inputSchema"];
    let required = schema["required"]
        .as_array()
        .map(|names| names.iter().filter_map(Json::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let mut properties = schema["properties"].as_object().cloned().unwrap_or_default();
    // A spend's yes is the command line's own --yes, or the plan it asks
    // the person to confirm. (Convention 8.7)
    properties.remove("confirm");
    (required, properties)
}

/// What stands for an argument's value in the usage: `N` for a number,
/// the choices for a list of them, and the argument's own name otherwise.
fn placeholder(name: &str, property: &Json) -> String {
    if let Some(choices) = property["enum"].as_array() {
        let words: Vec<&str> = choices.iter().filter_map(Json::as_str).collect();
        return words.join("|");
    }
    match property["type"].as_str() {
        Some("integer") => "N".to_string(),
        _ => name.to_uppercase(),
    }
}

/// A tool's line in the usage, as `storypnt read STORY OBJECT [--at AT]`.
pub fn usage_line(command: &str) -> Option<String> {
    let tool = tool_of(command)?;
    let (required, properties) = arguments(&tool);
    let mut line = match storyless(&tool) {
        true => format!("storypnt {command}"),
        false => format!("storypnt {command} STORY"),
    };
    let task = toolbox::is_task(tool["name"].as_str().unwrap_or_default());
    // A scene task's scene comes after the story, and left out makes it a
    // batch over the book's scenes.
    let batch = task && properties.contains_key("scene");
    if batch {
        line.push_str(" [SCENE]");
    }
    for name in &required {
        line.push(' ');
        // A task's model may be left to the default one here.
        if task && name == "model" {
            line.push_str("[--model MODEL]");
            continue;
        }
        if FLAGGED.contains(&name.as_str()) {
            line.push_str(&format!("--{name} "));
        }
        line.push_str(&name.to_uppercase());
        if is_list(&properties[name]) {
            line.push_str("...");
        }
    }
    for (name, property) in &properties {
        if required.contains(name) || (batch && name == "scene") {
            continue;
        }
        let flag = format!("--{}", name.replace('_', "-"));
        if property["type"] == "boolean" {
            line.push_str(&format!(" [{flag}]"));
        } else {
            line.push_str(&format!(" [{flag} {}]", placeholder(name, property)));
        }
    }
    Some(line)
}

/// A tool's own help: its usage line and what it does, in the table's
/// words, which are an agent's words too.
pub fn help(command: &str) -> Option<String> {
    let tool = tool_of(command)?;
    let line = usage_line(command)?;
    let what = tool["description"].as_str().unwrap_or_default();
    let mut help = format!("Usage:\n  {line}\n\n{what}");
    if command == "save-prose" {
        help.push_str("\n\nGive TEXT as - to read it from standard input, or --from FILE to read it from FILE.");
    }
    if toolbox::is_task(tool["name"].as_str().unwrap_or_default()) {
        help.push_str(
            "\n\nWith MODEL a model of yours from storypnt config, it shows what it would send, to which \
             model and at what cost, and waits for your yes, as run does; --yes starts it without asking.",
        );
    }
    if command == "task submit" {
        help.push_str(
            "\n\nRESULT is the answer as a JSON object, - to read it from standard input, or left out with \
             --from FILE to read it from FILE.",
        );
    }
    if command == "proposal add" {
        help.push_str("\n\nCHANGES is the list as JSON, such as '[{\"add\": \"character\", \"name\": \"Oren\"}]'.");
    }
    Some(help)
}

/// Read a tool's command line: `None` when it cannot be read, which is a
/// usage error.
pub fn parse(command: &str, args: &[OsString]) -> Option<Call> {
    let tool = tool_of(command)?;
    let (required, properties) = arguments(&tool);
    let mut story: Option<PathBuf> = storyless(&tool).then(PathBuf::new);
    // A task sent to a model spends, so it asks first, unless told not to.
    let task = tool["name"].as_str().is_some_and(toolbox::is_task);
    let yes = task && args.iter().any(|arg| arg == "--yes" || arg == "-y");
    let args: Vec<&OsString> = args
        .iter()
        .filter(|arg| !(task && (*arg == "--yes" || *arg == "-y")))
        .collect();
    // What would come on standard input may come from a file instead.
    let reads = properties.contains_key("text") || properties.contains_key("result");
    let mut from: Option<PathBuf> = None;
    let mut kept: Vec<&OsString> = Vec::new();
    let mut each = args.into_iter();
    while let Some(arg) = each.next() {
        let text = arg.to_string_lossy();
        match (reads, text.as_ref()) {
            (true, "--from") => from = Some(PathBuf::from(each.next()?)),
            (true, flag) if flag.starts_with("--from=") => from = Some(PathBuf::from(&flag["--from=".len()..])),
            _ => kept.push(arg),
        }
    }
    let args = kept;
    let mut given = Map::new();
    // A scene task's scene is positional, though it may be left out.
    let scene = [String::from("scene")];
    let optional_scene = task && properties.contains_key("scene") && !required.contains(&scene[0]);
    let mut positional = required
        .iter()
        .filter(|name| !FLAGGED.contains(&name.as_str()))
        .chain(scene.iter().filter(|_| optional_scene));
    // A list of words takes every word after it.
    let mut list: Option<String> = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if story.is_none() && !arg.to_string_lossy().starts_with('-') {
            // The story's path is taken as the system gives it.
            story = Some(PathBuf::from(arg));
            continue;
        }
        let text = arg.to_str()?;
        let (name, value) = match text.strip_prefix("--") {
            Some(flag) => {
                let (flag, attached) = match flag.split_once('=') {
                    Some((flag, value)) => (flag, Some(value.to_string())),
                    None => (flag, None),
                };
                if flag.contains('_') {
                    return None;
                }
                let name = flag.replace('-', "_");
                let property = properties.get(&name)?;
                let value = if property["type"] == "boolean" {
                    match attached {
                        None => "true".to_string(),
                        Some(_) => return None,
                    }
                } else {
                    match attached {
                        Some(value) => value,
                        None => rest.next()?.to_str()?.to_string(),
                    }
                };
                (name, value)
            }
            // "-" is a value (standard input), never a flag.
            None if text.starts_with('-') && text != "-" => return None,
            None => {
                if let Some(name) = &list {
                    given[name].as_array_mut()?.push(Json::String(text.to_string()));
                    continue;
                }
                let name = positional.next()?.clone();
                if is_list(&properties[&name]) {
                    given.insert(name.clone(), Json::Array(vec![Json::String(text.to_string())]));
                    list = Some(name);
                    continue;
                }
                (name, text.to_string())
            }
        };
        let typed = typed(&value, &properties[&name])?;
        if given.insert(name, typed).is_some() {
            return None;
        }
    }
    // On the command line a task's model may be left to the default one,
    // as `storypnt run`'s is. (AGENT-020)
    // With --from, the text or result is the file's.
    if from.is_some() {
        for key in ["text", "result"] {
            if properties.contains_key(key) {
                match given.get(key) {
                    None => {
                        given.insert(key.to_string(), Json::String("-".to_string()));
                    }
                    Some(value) if value != "-" => return None,
                    Some(_) => {}
                }
            }
        }
    }
    if required
        .iter()
        .any(|name| !given.contains_key(name) && !(task && name == "model"))
    {
        return None;
    }
    Some(Call {
        tool: tool["name"].as_str()?.to_string(),
        story: story?,
        args: Json::Object(given),
        json: false,
        yes,
        from,
        at_terminal: false,
    })
}

/// Whether an argument is a list of words, given as the rest of the
/// command line rather than as JSON.
fn is_list(property: &Json) -> bool {
    property["type"] == "array" && property["items"]["type"] == "string"
}

/// A value as typed, made what the tool's table says it is.
fn typed(value: &str, property: &Json) -> Option<Json> {
    match property["type"].as_str() {
        Some("integer") => value.parse::<u64>().ok().map(Json::from),
        Some("boolean") => value.parse::<bool>().ok().map(Json::Bool),
        Some("array") => serde_json::from_str::<Json>(value).ok().filter(Json::is_array),
        // "-" is read from standard input when the command runs.
        Some("object") if value == "-" => Some(Json::String(value.to_string())),
        Some("object") => serde_json::from_str::<Json>(value).ok().filter(Json::is_object),
        _ => {
            if let Some(choices) = property["enum"].as_array()
                && !choices.iter().any(|choice| choice == value)
            {
                return None;
            }
            Some(Json::String(value.to_string()))
        }
    }
}

/// Run a tool for the command line. The text goes to `out`, for a person:
/// the note an agent is given, that the story is data, is left off. Says
/// whether `check` found anything, so the command can exit as a script
/// expects.
///
/// With `--json`, it prints the answer exactly as an agent is sent it
/// over MCP, and nothing else. (CLI-008)
pub fn run(call: &Call, input: &mut dyn std::io::Read, out: &mut dyn std::io::Write) -> Result<bool, String> {
    let mut args = call.args.clone();
    for key in ["text", "result"] {
        if args[key] != "-" {
            continue;
        }
        let text = match &call.from {
            Some(file) => std::fs::read_to_string(file)
                .map_err(|error| format!("cannot read {}: {error}", crate::cli::shell_word(file)))?,
            None => {
                let mut text = String::new();
                input
                    .read_to_string(&mut text)
                    .map_err(|error| format!("cannot read standard input: {error}"))?;
                text
            }
        };
        args[key] = match key {
            "result" => serde_json::from_str::<Json>(&text)
                .ok()
                .filter(Json::is_object)
                .ok_or("the result on standard input is not a JSON object")?,
            _ => Json::String(text),
        };
    }
    if let Some(task) = crate::harness::tasks::Task::named(&call.tool)
        && args["model"].is_null()
    {
        let models = crate::config::load()?;
        let chosen = crate::config::chosen(&models, task.job())
            .ok_or("no model is set up: storypnt config set NAME, or give --model caller")?;
        args["model"] = Json::String(chosen.model.name.clone());
    }
    if toolbox::is_task(&call.tool) && args["model"] != "caller" && !call.yes {
        confirm(
            &Call {
                args: args.clone(),
                ..call.clone()
            },
            input,
        )?;
    }
    let answer = match toolbox::without_story(&call.tool, &args) {
        Some(answer) => answer?,
        None => {
            // The person typing is the author; a script holds the same
            // powers, but is guarded as an agent is. (Convention A16)
            let (actor, powers) = match call.at_terminal {
                true => (crate::tools::AT_TERMINAL, Powers::person()),
                false => (crate::tools::SCRIPTED, Powers::scripted()),
            };
            let mut agent = Agent::open(&call.story, Trust::here(), powers)?;
            agent.call(actor);
            let outcome =
                toolbox::run(&mut agent, &call.tool, &args).ok_or_else(|| format!("there is no tool {}", call.tool))?;
            agent.close()?;
            outcome?
        }
    };
    let shown = if call.json {
        answer.json.to_string()
    } else {
        toolbox::for_people(&answer.text).trim_end().to_string()
    };
    writeln!(out, "{shown}").map_err(|error| format!("cannot write to the terminal: {error}"))?;
    Ok(answer.found)
}

/// Show what a task sent to a model would send, and to which, at what
/// cost, and wait for the person's yes, as `storypnt run` does. Without a
/// person at a terminal it needs `--yes`. (SAFE-015)
fn confirm(call: &Call, input: &mut dyn std::io::Read) -> Result<(), String> {
    use std::io::{IsTerminal, Write};
    let task = crate::harness::tasks::Task::named(&call.tool).ok_or("no such task")?;
    let model = call.args["model"].as_str().unwrap_or_default();
    let mut models = crate::config::load()?;
    crate::harness::ask_vendors(&mut models);
    let mut story = crate::tools::Story::open(&call.story)?;
    let plan = match call.args["scene"].as_str() {
        Some(scene) => {
            let target = crate::toolbox::find(&*story.world()?, scene)?;
            crate::harness::tasks::plan_task(&mut story, task, Some(&target), &models, model)?
        }
        None if task.of_a_scene() => {
            let items = crate::harness::tasks::items(&mut story, task)?;
            let (scenes, _) = crate::toolbox::batch_page(&call.tool, &call.args, items)?;
            let (plan, _) = crate::harness::tasks::plan_batch(&mut story, task, &scenes, &models, model)?;
            plan.ok_or_else(|| format!("{} has no scene to take here as the story stands", task.name()))?
        }
        None => crate::harness::tasks::plan_task(&mut story, task, None, &models, model)?,
    };
    story.close()?;
    let mut ask = std::io::stderr();
    crate::run_cli::show(&plan, &models, &mut ask)?;
    if !plan.problems.is_empty() {
        return Err(format!("cannot start: {}", plan.problems.join("; ")));
    }
    if !std::io::stdin().is_terminal() {
        return Err("a task sent to a model waits for your yes: add --yes to start it without being asked".to_string());
    }
    write!(ask, "Start? [y/N] ").map_err(|error| error.to_string())?;
    ask.flush().map_err(|error| error.to_string())?;
    let mut answer = String::new();
    let mut byte = [0u8; 1];
    while input.read(&mut byte).map_err(|error| error.to_string())? == 1 && byte[0] != b'\n' {
        answer.push(byte[0] as char);
    }
    match matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
        true => Ok(()),
        false => Err("not started".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parsed(command: &str, args: &[&str]) -> Option<Call> {
        let owned: Vec<OsString> = args.iter().map(OsString::from).collect();
        parse(command, &owned)
    }

    #[test]
    fn required_arguments_follow_the_story_and_the_rest_are_flags() {
        let call = parsed("show", &["tides", "Mira", "--at", "The storm"]).unwrap();
        assert_eq!(call.tool, "show");
        assert_eq!(call.story, PathBuf::from("tides"));
        assert_eq!(call.args, json!({ "object": "Mira", "at": "The storm" }));
        let call = parsed("events", &["tides", "--order=story", "--limit", "5"]).unwrap();
        assert_eq!(call.args, json!({ "order": "story", "limit": 5 }));
        let call = parsed("save-prose", &["tides", "The storm", "-"]).unwrap();
        assert_eq!(call.tool, "save_prose");
        assert_eq!(call.args, json!({ "scene": "The storm", "text": "-" }));
        let call = parsed("proposal add", &["tides", r#"[{"add":"place","name":"Quay"}]"#]).unwrap();
        assert_eq!(call.args["changes"][0]["add"], "place");
    }

    #[test]
    fn what_the_table_does_not_allow_is_a_usage_error() {
        for (command, args) in [
            ("show", &["tides"][..]),
            ("show", &["tides", "Mira", "Oren"]),
            ("show", &["tides", "Mira", "--when", "now"]),
            ("events", &["tides", "--order", "sideways"]),
            ("events", &["tides", "--limit", "many"]),
            ("outline", &["tides", "--limit", "5", "--limit", "6"]),
            ("proposal add", &["tides", "{}"]),
            ("save_prose", &["tides", "x", "y"]),
            ("outline", &[]),
        ] {
            assert_eq!(parsed(command, args), None, "{command} {args:?}");
        }
    }

    #[test]
    fn every_tool_has_a_command_with_a_usage_line_and_help() {
        for tool in toolbox::manifest() {
            let command = command_of(tool["name"].as_str().unwrap());
            if BY_HAND.contains(&command.as_str()) {
                continue;
            }
            assert!(is_tool(&command), "{command}");
            let line = usage_line(&command).unwrap();
            let story = match storyless(&tool) {
                true => "",
                false => " STORY",
            };
            assert!(line.starts_with(&format!("storypnt {command}{story}")), "{line}");
            assert!(help(&command).unwrap().contains(&line));
        }
        assert_eq!(usage_line("show").unwrap(), "storypnt show STORY OBJECT [--at AT]");
    }

    /// A command read by hand takes every argument its tool does: as a
    /// flag of the same name, or, for what a run covers, the words after
    /// the story. (CLI-013)
    #[test]
    fn a_command_read_by_hand_takes_what_its_tool_takes() {
        let usage = crate::cli::USAGE;
        for name in BY_HAND {
            let tool = toolbox::manifest()
                .into_iter()
                .find(|tool| tool["name"] == name)
                .unwrap_or_else(|| panic!("{name} is no tool"));
            let line = usage
                .split("\n  storypnt ")
                .find(|entry| entry.starts_with(&format!("{name} STORY")))
                .unwrap_or_else(|| panic!("{name} has no usage"));
            let (_, properties) = arguments(&tool);
            for argument in properties.keys() {
                if matches!(argument.as_str(), "what" | "object") {
                    assert!(line.contains("[WHAT]"), "{name}: {line}");
                    continue;
                }
                let flag = format!("--{}", argument.replace('_', "-"));
                assert!(line.contains(&flag), "{name} takes no {flag}: {line}");
            }
            assert!(!is_tool(name));
        }
    }
}
