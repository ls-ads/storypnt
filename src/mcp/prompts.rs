//! Prompts: the common jobs, set out so an agent goes about them the way
//! storypnt is made for, reading before writing and asking in small steps.
//! (AGENT-008) Every prompt is listed whatever the agent holds; one that
//! works from briefs or prose says it needs the content power, and is
//! given only where it is granted. (AGENT-015)

use serde_json::{Value as Json, json};

/// The prompts, as `prompts/list` gives them.
pub fn manifest() -> Vec<Json> {
    vec![
        json!({
            "name": "build_world",
            "description": "Build the story's world and plan from a premise, in small proposals the author reviews.",
            "arguments": [{ "name": "premise", "description": "What the story is about.", "required": true }],
        }),
        json!({
            "name": "draft_scene",
            "description": "Draft a scene from its brief and keep it as a version. Needs --allow-content.",
            "arguments": [{ "name": "scene", "description": "Which scene; the first not written or stale if none is given.", "required": false }],
        }),
        json!({
            "name": "find_inconsistencies",
            "description": "Read the plan and the prose for contradictions, report them, and propose fixes to the plan. Needs --allow-content.",
            "arguments": [],
        }),
    ]
}

/// The prompts that work from the story's text.
const NEED_CONTENT: [&str; 2] = ["draft_scene", "find_inconsistencies"];

/// The prompt called `name`, filled in with `arguments`, for an agent that
/// holds the content power or not.
pub fn get(name: &str, arguments: &Json, content: bool) -> Result<Json, String> {
    if !content && NEED_CONTENT.contains(&name) {
        return Err(format!(
            "{name} works from briefs and prose, which need the content power: the author grants it by \
             starting this server with --allow-content"
        ));
    }
    let given = |key: &str| {
        arguments
            .get(key)
            .and_then(Json::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let (description, text) = match name {
        "build_world" => {
            let premise = given("premise").ok_or("build_world needs the premise")?;
            (
                "Build the world from a premise",
                format!(
                    "Build this story's world and plan from the premise below, with the storypnt tools.\n\
                     1. Call outline and kinds, to see what is there and what each kind holds. Keep what the \
                     author has made; build around it.\n\
                     2. Propose in small steps, one concern to a proposal, so the author can take some and not \
                     others: the main characters with what they want and need; the places; then the events in \
                     the order the book tells them, each with who is in it, where, its magnitude, and what it \
                     changes (impacts); then chapters, and which chapter tells each event.\n\
                     3. Name what a change adds with #N in the same proposal, rather than waiting for it.\n\
                     4. Say in a line what you proposed and why. Do not write prose yet.\n\n\
                     The premise, from the author: {premise}"
                ),
            )
        }
        "draft_scene" => {
            let which = match given("scene") {
                Some(scene) => format!("the scene {scene}"),
                None => "the first scene in outline that is not written, or else the first that is stale".to_string(),
            };
            (
                "Draft a scene from its brief",
                format!(
                    "Draft {which}, with the storypnt tools.\n\
                     1. Call brief for it. The brief is the plan for this scene: its people as they stand at \
                     that point, who knows what, the targets for length, sentences and paragraphs, and the \
                     limits on content. Keep to all of it. Where the brief is silent, invent no fact that \
                     would bind a later scene.\n\
                     2. Read the end of the scene before (prose) so the join is smooth.\n\
                     3. Write the whole scene as plain prose: blank lines between paragraphs, *emphasis*, \
                     --- for a scene break. No headings, no notes to the author inside the prose.\n\
                     4. Keep it with save_prose. If the plan needs to change for the scene to work, propose \
                     that separately and say why."
                ),
            )
        }
        "find_inconsistencies" => (
            "Find inconsistencies",
            "Look for contradictions in this story, with the storypnt tools.\n\
             1. Call outline, then events in story time, then read the characters, facts and events that \
             matter.\n\
             2. Look for: someone acting on a fact before they could know it; a value changed by an event \
             but described otherwise later; events in an order that cannot happen; prose that says other \
             than the plan.\n\
             3. Report each one: where, what the plan says, what contradicts it.\n\
             4. For a contradiction in the plan, propose the fix. Leave the prose to the author, or redraft \
             the scene only if asked."
                .to_string(),
        ),
        _ => return Err(format!("storypnt has no prompt called {name}")),
    };
    Ok(json!({
        "description": description,
        "messages": [{ "role": "user", "content": { "type": "text", "text": text } }],
    }))
}
