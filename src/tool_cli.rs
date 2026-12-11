//! The agent's tools as commands: `storypnt read STORY OBJECT`, and one
//! command for every other tool an agent is given over MCP. (CLI-005)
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
}

/// Tools in a group, named `GROUP_WHAT`, are the command `GROUP WHAT`:
/// `review_list` is `storypnt review list`. (CLI-011)
pub const GROUPS: [&str; 1] = ["review"];

/// The command for a tool: its name with `-` for `_`, or a space after
/// its group.
pub fn command_of(tool: &str) -> String {
    match tool.split_once('_') {
        Some((group, what)) if GROUPS.contains(&group) => format!("{group} {}", what.replace('_', "-")),
        _ => tool.replace('_', "-"),
    }
}

/// The tool a command names, if it names one.
fn tool_of(command: &str) -> Option<Json> {
    if command.contains('_') {
        return None;
    }
    let name = match command.split_once(' ') {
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
        .filter_map(|tool| tool["name"].as_str().map(command_of))
        .collect()
}

/// The arguments a tool takes: its required ones in order, then the rest.
fn arguments(tool: &Json) -> (Vec<String>, Map<String, Json>) {
    let schema = &tool["inputSchema"];
    let required = schema["required"]
        .as_array()
        .map(|names| names.iter().filter_map(Json::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let properties = schema["properties"].as_object().cloned().unwrap_or_default();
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
    let mut line = format!("storypnt {command} STORY");
    for name in &required {
        line.push(' ');
        line.push_str(&name.to_uppercase());
        if is_list(&properties[name]) {
            line.push_str("...");
        }
    }
    for (name, property) in &properties {
        if required.contains(name) {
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
        help.push_str("\n\nGive TEXT as - to read it from standard input.");
    }
    if command == "propose" {
        help.push_str("\n\nCHANGES is the list as JSON, such as '[{\"add\": \"character\", \"name\": \"Oren\"}]'.");
    }
    Some(help)
}

/// Read a tool's command line: `None` when it cannot be read, which is a
/// usage error.
pub fn parse(command: &str, args: &[OsString]) -> Option<Call> {
    let tool = tool_of(command)?;
    let (required, properties) = arguments(&tool);
    let mut story: Option<PathBuf> = None;
    let mut given = Map::new();
    let mut positional = required.iter();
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
    if required.iter().any(|name| !given.contains_key(name)) {
        return None;
    }
    Some(Call {
        tool: tool["name"].as_str()?.to_string(),
        story: story?,
        args: Json::Object(given),
        json: false,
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
    if args["text"] == "-" {
        let mut text = String::new();
        input
            .read_to_string(&mut text)
            .map_err(|error| format!("cannot read standard input: {error}"))?;
        args["text"] = Json::String(text);
    }
    let mut agent = Agent::open(&call.story, Trust::here(), Powers::person())?;
    agent.call("storypnt cli");
    let outcome =
        toolbox::run(&mut agent, &call.tool, &args).ok_or_else(|| format!("there is no tool {}", call.tool))?;
    agent.close()?;
    let answer = outcome?;
    let shown = if call.json {
        answer.json.to_string()
    } else {
        toolbox::for_people(&answer.text).trim_end().to_string()
    };
    writeln!(out, "{shown}").map_err(|error| format!("cannot write to the terminal: {error}"))?;
    Ok(answer.found)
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
        let call = parsed("read", &["tides", "Mira", "--at", "The storm"]).unwrap();
        assert_eq!(call.tool, "read");
        assert_eq!(call.story, PathBuf::from("tides"));
        assert_eq!(call.args, json!({ "object": "Mira", "at": "The storm" }));
        let call = parsed("events", &["tides", "--order=story", "--limit", "5"]).unwrap();
        assert_eq!(call.args, json!({ "order": "story", "limit": 5 }));
        let call = parsed("save-prose", &["tides", "The storm", "-"]).unwrap();
        assert_eq!(call.tool, "save_prose");
        assert_eq!(call.args, json!({ "scene": "The storm", "text": "-" }));
        let call = parsed("propose", &["tides", r#"[{"add":"place","name":"Quay"}]"#]).unwrap();
        assert_eq!(call.args["changes"][0]["add"], "place");
    }

    #[test]
    fn what_the_table_does_not_allow_is_a_usage_error() {
        for (command, args) in [
            ("read", &["tides"][..]),
            ("read", &["tides", "Mira", "Oren"]),
            ("read", &["tides", "Mira", "--when", "now"]),
            ("events", &["tides", "--order", "sideways"]),
            ("events", &["tides", "--limit", "many"]),
            ("outline", &["tides", "--limit", "5", "--limit", "6"]),
            ("propose", &["tides", "{}"]),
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
            assert!(is_tool(&command), "{command}");
            let line = usage_line(&command).unwrap();
            assert!(line.starts_with(&format!("storypnt {command} STORY")), "{line}");
            assert!(help(&command).unwrap().contains(&line));
        }
        assert_eq!(usage_line("read").unwrap(), "storypnt read STORY OBJECT [--at AT]");
    }
}
