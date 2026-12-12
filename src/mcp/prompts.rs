//! Prompts: each starts one of the named model tasks, set out so an agent
//! goes about it the way storypnt is made for. A prompt holds no model
//! instructions of its own: those are the task's, from `show_task`. Every
//! prompt is listed whatever the agent holds; a task works from the
//! story's text, so its prompt says it needs the content power and is
//! given only where it is granted. (AGENT-008, AGENT-019, convention 13)

use serde_json::{Value as Json, json};

use crate::harness::tasks::{TASKS, Task};

/// The prompts, as `prompts/list` gives them: one to each task.
pub fn manifest() -> Vec<Json> {
    TASKS
        .iter()
        .map(|task| {
            let arguments = match task.of_a_scene() {
                true => json!([{ "name": "scene", "description": "Left out, every scene that needs it.", "required": false }]),
                false => json!([]),
            };
            json!({
                "name": task.name(),
                // What the task does is in list_tasks; this only says how
                // to start it, to keep what is loaded at connection small.
                "description": format!("Do {} with your own model. Needs --allow-content.", task.name()),
                "arguments": arguments,
            })
        })
        .collect()
}

/// The prompt called `name`, filled in with `arguments`, for an agent that
/// holds the content power or not.
pub fn get(name: &str, arguments: &Json, content: bool) -> Result<Json, String> {
    let task = Task::named(name).ok_or_else(|| format!("storypnt has no prompt called {name}"))?;
    if !content {
        return Err(crate::policy::needs(name, crate::policy::Power::Content));
    }
    let scene = arguments
        .get("scene")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let call = match (task.of_a_scene(), scene) {
        (true, Some(scene)) => format!("{name} with scene \"{scene}\" and model caller"),
        (true, None) => format!("{name} with model caller and pending true, a page at a time"),
        (false, _) => format!("{name} with model caller"),
    };
    let text = format!(
        "{about}\n\
         1. Call {call}. It answers with a prompt, the context, an output_schema and a revision; storypnt \
         calls no model.\n\
         2. Do what the prompt asks, with the context, as your model: answer in JSON that meets the \
         output_schema and nothing else. Follow the prompt's own rules; add nothing it does not ask for.\n\
         3. Give the answer back with submit_task: the task, the revision, the model you are, and the \
         answer as result{scene_too}. If it is refused as stale, call {name} again and start over.\n\
         4. Say in a line what was kept: a version, changes waiting in Review, or a reading beside the \
         checks.\n\
         If the author has granted the spend power, model may instead name one of the author's own \
         models, and storypnt sends the task itself.",
        about = task.about(),
        scene_too = match task.of_a_scene() {
            true => ", with its scene",
            false => "",
        },
    );
    Ok(json!({
        "description": task.about(),
        "messages": [{ "role": "user", "content": { "type": "text", "text": text } }],
    }))
}
