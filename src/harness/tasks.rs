//! The named tasks a model does for a story: each with its prompt and the
//! shape of the answer it must give, held here, so that the work is the
//! same whether storypnt's own model does it or the agent's model does it
//! and hands it back. There is no task that takes a prompt of the caller's
//! own. (AGENT-020, convention 13)
//!
//! With `caller` as the model, a task is prepared: what the model would
//! be sent, and a revision that names what it was made from. The result
//! comes back through `submit_task` and is kept only if what it was made
//! from has not moved since, and it has the shape asked for.

use serde_json::{Value as Json, json};

use std::path::Path;

use super::{Action, Plan, Report, Scope, inconsistencies, premise, reading};
use crate::compile::Brief;
use crate::config::Configured;
use crate::model::Id;
use crate::policy::Asked;
use crate::provider::{self, Stop};
use crate::tools::Story;
use crate::world::World;
pub use reading::{Reading, reported};

/// The reserved model name for the caller's own model.
pub const CALLER: &str = "caller";

/// A task a model can be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    WorldFromPremise,
    DraftScene,
    Extract,
    CheckScene,
    FindInconsistencies,
}

/// Every task, in the order `task list` gives them: as a book is made.
pub const TASKS: [Task; 5] = [
    Task::WorldFromPremise,
    Task::DraftScene,
    Task::Extract,
    Task::CheckScene,
    Task::FindInconsistencies,
];

impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Task::WorldFromPremise => "world_from_premise",
            Task::DraftScene => "draft_scene",
            Task::Extract => "extract",
            Task::CheckScene => "check_scene",
            Task::FindInconsistencies => "find_inconsistencies",
        }
    }

    pub fn named(name: &str) -> Option<Task> {
        TASKS.into_iter().find(|task| task.name() == name)
    }

    /// The refusal for a name that is no task.
    pub fn unknown(name: &str) -> String {
        format!("there is no task {name}; storypnt task list names them")
    }

    pub fn about(self) -> &'static str {
        match self {
            Task::WorldFromPremise => {
                "Propose a starting state from the story's premise: a cast, places, arcs, chapters and events, offered in Review as one proposal."
            }
            Task::DraftScene => {
                "Write one scene's prose from its brief, kept as a new version; it never replaces the author's own words unasked."
            }
            Task::Extract => {
                "Read one scene's current prose for what it establishes that the records do not hold yet, offered in Review as changes."
            }
            Task::CheckScene => {
                "Read one scene's current prose against the records: how much violence and sexual content it shows, and where it goes against them."
            }
            Task::FindInconsistencies => {
                "Read every written scene together for where the book contradicts itself: a scene against the records or against another scene."
            }
        }
    }

    /// The job whose model does it when none is named, as `providers.ini`
    /// says. (MODEL-006)
    pub fn job(self) -> crate::config::Job {
        use crate::config::Job;
        match self {
            Task::Extract => Job::Extract,
            Task::CheckScene | Task::FindInconsistencies => Job::Check,
            Task::WorldFromPremise | Task::DraftScene => Job::Draft,
        }
    }

    /// Whether the task is about one scene; the others are about the story.
    pub fn of_a_scene(self) -> bool {
        !matches!(self, Task::WorldFromPremise | Task::FindInconsistencies)
    }

    /// What the answer must be, as JSON Schema.
    pub fn output_schema(self) -> Json {
        let changes = json!({
            "type": "object", "required": ["changes"], "additionalProperties": false,
            "properties": { "changes": { "type": "array", "items": change(),
                "description": "#N names what change N adds, from #1." } },
        });
        match self {
            Task::WorldFromPremise | Task::Extract => changes,
            Task::DraftScene => json!({
                "type": "object", "required": ["text"], "additionalProperties": false,
                "properties": { "text": { "type": "string", "minLength": 1,
                    "description": "The whole scene as plain prose: a blank line between paragraphs, *emphasis*, --- for a scene break." } },
            }),
            Task::CheckScene => json!({
                "type": "object", "required": ["violence", "sex", "against"], "additionalProperties": false,
                "properties": {
                    "violence": { "type": "integer", "minimum": 0 },
                    "sex": { "type": "integer", "minimum": 0 },
                    "against": { "type": "array", "items": {
                        "type": "object", "required": ["words", "record"], "additionalProperties": false,
                        "properties": { "words": { "type": "string" }, "record": { "type": "string" } },
                    } },
                },
            }),
            Task::FindInconsistencies => json!({
                "type": "object", "required": ["inconsistencies"], "additionalProperties": false,
                "properties": { "inconsistencies": { "type": "array", "items": {
                    "type": "object", "required": ["scene", "words", "against"], "additionalProperties": false,
                    "properties": {
                        "scene": { "type": "string", "description": "The id of the scene the words are in." },
                        "words": { "type": "string" },
                        "against": { "type": "string" },
                    },
                } } },
            }),
        }
    }

    /// The part of the prompt that is the same for every story: what the
    /// model is asked to do. The rest is worked out from the story.
    pub fn instructions(self) -> String {
        match self {
            Task::WorldFromPremise => premise::OUTLINE_HOW.to_string(),
            Task::DraftScene => format!("# HOW TO WRITE IT\n{}\n", crate::compile::HOW_TO_WRITE.join("\n")),
            Task::Extract => reading::EXTRACT_HOW.to_string(),
            Task::CheckScene => reading::CHECK_HOW.to_string(),
            Task::FindInconsistencies => inconsistencies::FIND_HOW.to_string(),
        }
    }
}

/// A task made ready for the caller's model: what to send it, and the
/// revision its answer is bound to.
pub struct Prepared {
    pub revision: String,
    pub prompt: String,
    pub context: String,
}

/// A scene task's revision: the brief it is made from, and the version of
/// the prose it reads or would follow. (13.6)
pub fn scene_revision(brief: &Brief, version: Option<i64>) -> String {
    format!("{}.{}", brief.fingerprint(), version.unwrap_or(0))
}

/// Prepare a scene task from the scene's brief and current prose.
pub fn prepare_scene(task: Task, world: &World, brief: &Brief, prose: Option<(i64, &str)>) -> Result<Prepared, String> {
    let revision = scene_revision(brief, prose.map(|(version, _)| version));
    let (prompt, context) = match task {
        Task::DraftScene => brief.parts(),
        Task::Extract | Task::CheckScene => {
            let Some((_, prose)) = prose else {
                return Err(format!(
                    "{} reads a scene's prose, and this scene has none yet",
                    task.name()
                ));
            };
            let ask = match task {
                Task::Extract => reading::extract_ask(world, brief, prose),
                _ => reading::check_ask(world, brief, prose),
            };
            (ask.stable, ask.varying)
        }
        Task::WorldFromPremise | Task::FindInconsistencies => {
            return Err(format!("{} is about the story, not a scene", task.name()));
        }
    };
    Ok(Prepared {
        revision,
        prompt,
        context,
    })
}

/// Prepare world_from_premise from the story as it stands.
pub fn prepare_story(world: &World) -> Result<Prepared, String> {
    let ask = premise::ask(world).ok_or("world_from_premise starts from the story's premise, and it has none yet")?;
    let revision = crate::compile::fingerprint(&format!("{}{}", ask.stable, ask.varying));
    Ok(Prepared {
        revision,
        prompt: ask.stable,
        context: ask.varying,
    })
}

/// Prepare find_inconsistencies from every scene's current prose: its
/// revision is what it would send, so any change to the book or the
/// records moves it.
pub fn prepare_book(world: &World, written: &[(Id, String)]) -> Result<Prepared, String> {
    let title = world
        .story()
        .map(|story| world.name(&story.id).to_string())
        .unwrap_or_default();
    let ask = inconsistencies::ask(world, &title, written)?
        .ok_or("find_inconsistencies reads the book's prose, and no scene has any yet")?;
    let revision = crate::compile::fingerprint(&format!("{}{}", ask.stable, ask.varying));
    Ok(Prepared {
        revision,
        prompt: ask.stable,
        context: ask.varying,
    })
}

/// What a find_inconsistencies result finds, scene by scene, as notes kept
/// beside the checks' findings; and the note that sums it up.
pub fn found(world: &World, result: &Json) -> Result<(Vec<(Id, String)>, String), String> {
    let found = inconsistencies::found(world, shaped(Task::FindInconsistencies, result)?)?;
    let note = inconsistencies::summed(&found);
    Ok((found, note))
}

/// The run a task on one of the author's profiles is: the run `storypnt
/// run` would plan for the scene, or for the premise, with only the
/// task's own steps left in. A scene whose content level sends it to
/// another profile is refused, naming that profile. (13.4, 13.12)
pub fn plan_task(
    story: &mut Story,
    task: Task,
    target: Option<&Id>,
    models: &[Configured],
    model: &str,
) -> Result<Plan, String> {
    let scope = match (task, target) {
        (Task::WorldFromPremise, _) => Scope::Premise,
        (Task::FindInconsistencies, _) => Scope::Inconsistencies,
        (_, Some(target)) => Scope::Scene(target.clone()),
        (_, None) => return Err(format!("{} needs a scene", task.name())),
    };
    let mut plan = super::plan(story, scope, models, Some(model))?;
    let wanted = |action: Action| match task {
        Task::WorldFromPremise => action == Action::Outline,
        Task::DraftScene => action != Action::Outline && !Action::READINGS.contains(&action),
        Task::Extract => action == Action::Extract,
        Task::CheckScene => action == Action::Check,
        Task::FindInconsistencies => action == Action::Inconsistencies,
    };
    plan.steps.retain(|step| wanted(step.action));
    let Some(first) = plan.steps.first() else {
        return Err(format!("{} has nothing to do here as the story stands", task.name()));
    };
    if first.model != model {
        return Err(format!(
            "{} goes to the profile {} for its content level, and {model} may not take it",
            first.title, first.model
        ));
    }
    plan.estimate_again(story, models)?;
    Ok(plan)
}

/// One scene a batch may take, and whether it still needs the task: a
/// draft where it has no prose or its prose is stale, a reading where its
/// current prose has not been read so. (13.9)
pub struct Item {
    pub scene: Id,
    pub pending: bool,
}

/// Every scene of the book a scene task may take, in the order the book
/// tells them.
pub fn items(story: &mut Story, task: Task) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for line in story.scene_lines()? {
        // The scene, or the event a scene with no object of its own tells.
        let Some(scene) = line.slot.id().cloned() else {
            continue;
        };
        let pending = match (task, &line.version) {
            (Task::DraftScene, None) => true,
            (Task::DraftScene, Some(_)) => !line.stale.is_empty(),
            (_, None) => false,
            (Task::Extract, Some(version)) => !story.read_already("extract", version.id.as_str())?,
            (_, Some(version)) => !story.read_already("check", version.id.as_str())?,
        };
        items.push(Item { scene, pending });
    }
    Ok(items)
}

/// A batch's one run, if any scene could be planned, and the scenes
/// that could not, with why.
pub type Batch = (Option<Plan>, Vec<(Id, String)>);

/// One run for a task over several scenes: each scene planned as
/// `plan_task` plans it alone, then the steps put together and estimated
/// again as one run. A scene that cannot be planned is given back with
/// why, and the rest go on. (13.9)
pub fn plan_batch(
    story: &mut Story,
    task: Task,
    targets: &[Id],
    models: &[Configured],
    model: &str,
) -> Result<Batch, String> {
    let mut merged: Option<Plan> = None;
    let mut refused = Vec::new();
    for target in targets {
        match plan_task(story, task, Some(target), models, model) {
            Ok(plan) => match &mut merged {
                Some(all) => all.steps.extend(plan.steps),
                None => merged = Some(plan),
            },
            Err(why) => refused.push((target.clone(), why)),
        }
    }
    if let Some(plan) = &mut merged {
        plan.estimate_again(story, models)?;
    }
    Ok((merged, refused))
}

/// How a task's run ended: its own step's state and note, and what the
/// run spent in tokens and millionths of a dollar.
#[derive(Debug, Default)]
pub struct Ran {
    pub run: i64,
    pub state: String,
    pub note: String,
    pub tokens: u64,
    pub cost: u64,
}

/// Work a task's run through to its end, here and now.
pub fn work_task(path: &Path, run: i64, models: &[Configured]) -> Result<Ran, String> {
    let mut ran = Ran { run, ..Ran::default() };
    super::work(
        path,
        run,
        models,
        &Stop::new(),
        provider::WAIT,
        &mut |report| match report {
            Report::Ended { state, note, .. } => {
                ran.state = state;
                ran.note = note;
            }
            Report::Done {
                state, tokens, cost, ..
            } => {
                if ran.state.is_empty() {
                    ran.state = state;
                }
                ran.tokens = tokens;
                ran.cost = cost;
            }
            _ => {}
        },
    )?;
    Ok(ran)
}

/// The text of a draft_scene result.
pub fn drafted(result: &Json) -> Result<String, String> {
    let text = shaped(Task::DraftScene, result)?["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if text.trim().is_empty() {
        return Err("draft_scene's result has no text".to_string());
    }
    Ok(text)
}

/// The changes a world_from_premise or extract result asks for.
pub fn changes(task: Task, result: &Json) -> Result<Vec<Asked>, String> {
    reading::changes(&shaped(task, result)?.to_string())
}

/// A check_scene result as a reading, kept as a run's own would be.
pub fn read(result: &Json) -> Result<reading::Reading, String> {
    reading::reading(&shaped(Task::CheckScene, result)?.to_string())
}

/// `result` if it has the task's shape: an object with what the schema
/// requires and nothing it does not name.
fn shaped(task: Task, result: &Json) -> Result<&Json, String> {
    fits(&task.output_schema(), result, "").map_err(|why| format!("{}'s result {why}", task.name()))?;
    Ok(result)
}

/// Whether `value` is what `schema` describes, saying where it is not:
/// for a tool's arguments, as for a task's answer.
pub fn fits_schema(schema: &Json, value: &Json, at: &str) -> Result<(), String> {
    fits(schema, value, at)
}

/// One change asked of the story, in each of its forms, as `add_proposal`
/// and a task's answer both take it. (13.6)
pub fn change() -> Json {
    json!({ "oneOf": [
        { "type": "object", "required": ["add"], "additionalProperties": false, "properties": {
            "add": { "type": "string", "minLength": 1, "description": "A kind." },
            "name": { "type": "string" },
        } },
        { "type": "object", "required": ["set", "field", "value"], "additionalProperties": false, "properties": {
            "set": { "type": "string", "minLength": 1, "description": "An object, or #N." },
            "field": { "type": "string", "minLength": 1 },
            "value": { "type": ["string", "number", "boolean"] },
            "way": { "type": "string", "enum": ["ab", "ba"] },
        } },
        { "type": "object", "required": ["delete"], "additionalProperties": false, "properties": {
            "delete": { "type": "string", "minLength": 1, "description": "An object, or #N." },
        } },
    ] })
}

/// Whether `value` is what `schema` describes, all the way down: each
/// object's fields named, needed and of their type, each array's items,
/// each number within its bounds, each choice one of its own. `at` is
/// where in the result it is, for saying what does not fit. (13.6)
fn fits(schema: &Json, value: &Json, at: &str) -> Result<(), String> {
    let here = |what: &str| match at {
        "" => format!("is given {what}"),
        _ => format!("gives {at} {what}"),
    };
    // One of several forms: the one whose first needed field it gives
    // says what is wrong, if any does.
    if let Some(forms) = schema["oneOf"].as_array() {
        if forms.iter().any(|form| fits(form, value, at).is_ok()) {
            return Ok(());
        }
        let meant = forms.iter().find(|form| {
            form["required"][0]
                .as_str()
                .is_some_and(|key| value.get(key).is_some_and(|given| !given.is_null()))
        });
        return match meant {
            Some(form) => fits(form, value, at),
            None => Err(here("as none of the forms it may take")),
        };
    }
    // Any of a few plain types.
    if let Some(types) = schema["type"].as_array() {
        let plain = |kind: &Json| match kind.as_str() {
            Some("string") => value.is_string(),
            Some("number") => value.is_number(),
            Some("integer") => value.is_i64() || value.is_u64(),
            Some("boolean") => value.is_boolean(),
            _ => false,
        };
        return match types.iter().any(plain) {
            true => Ok(()),
            false => Err(here("as none of the types it may be")),
        };
    }
    if let Some(choices) = schema["enum"].as_array()
        && !choices.contains(value)
    {
        return Err(here("as none of its choices"));
    }
    let wanted = schema["type"].as_str().unwrap_or_default();
    match wanted {
        "object" => {
            let fields = value.as_object().ok_or_else(|| match at {
                "" => "is an object".to_string(),
                _ => here("as other than an object"),
            })?;
            let named = schema["properties"].as_object().cloned().unwrap_or_default();
            let path = |key: &str| match at {
                "" => key.to_string(),
                _ => format!("{at}.{key}"),
            };
            // Fields it does not name are refused where it says so; the
            // changes a model asks for are checked as any agent's are.
            // A field given as null is not given, as with a tool's own
            // arguments.
            let fields: serde_json::Map<String, Json> = fields
                .iter()
                .filter(|(_, value)| !value.is_null())
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            let closed = schema["additionalProperties"] == Json::Bool(false);
            for key in fields.keys() {
                if closed && !named.contains_key(key) {
                    return Err(match at {
                        "" => format!("has no field {key}"),
                        _ => format!("gives {at} no field {key}"),
                    });
                }
            }
            for key in schema["required"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Json::as_str)
            {
                if !fields.contains_key(key) {
                    return Err(format!("needs {}", path(key)));
                }
            }
            for (key, value) in &fields {
                if let Some(field) = named.get(key) {
                    fits(field, value, &path(key))?;
                }
            }
        }
        "array" => {
            let items = value.as_array().ok_or_else(|| here("as other than an array"))?;
            if let Some(least) = schema["minItems"].as_u64()
                && (items.len() as u64) < least
            {
                return Err(here(&format!("fewer than {least}")));
            }
            for (n, item) in items.iter().enumerate() {
                fits(&schema["items"], item, &format!("{at}[{n}]"))?;
            }
        }
        "string" => {
            let text = value.as_str().ok_or_else(|| here("as other than a string"))?;
            // Spaces alone are no text: a draft of blanks is an empty one.
            if let Some(least) = schema["minLength"].as_u64()
                && (text.trim().chars().count() as u64) < least
            {
                return Err(here("empty"));
            }
        }
        "boolean" if !value.is_boolean() => return Err(here("as other than true or false")),
        "integer" | "number" => {
            let number = match wanted {
                "integer" => value.as_i64().map(|n| n as f64),
                _ => value.as_f64(),
            }
            .ok_or_else(|| {
                here(&format!(
                    "as other than a{} {wanted}",
                    if wanted == "integer" { "n" } else { "" }
                ))
            })?;
            // A count or a band is never below nothing, named or not.
            let least = schema["minimum"].as_f64().unwrap_or(0.0);
            if number < least {
                return Err(here(&format!("below {least}")));
            }
            if let Some(most) = schema["maximum"].as_f64()
                && number > most
            {
                return Err(here(&format!("above {most}")));
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A task's answer is held to its schema all the way down: no empty
    /// text where some is needed, and each change in one of its forms.
    /// (13.6)
    #[test]
    fn an_answer_is_held_to_each_part_of_its_schema() {
        assert!(shaped(Task::DraftScene, &json!({ "text": "" })).is_err());
        assert!(shaped(Task::DraftScene, &json!({ "text": " \n\t " })).is_err());
        let listed = json!({ "type": "array", "minItems": 1, "items": { "type": "string" } });
        assert!(fits_schema(&listed, &json!([]), "proposals").is_err());
        assert!(fits_schema(&listed, &json!(["p1"]), "proposals").is_ok());
        assert!(shaped(Task::DraftScene, &json!({ "text": "She ran." })).is_ok());
        let changes = |change: Json| shaped(Task::Extract, &json!({ "changes": [change] })).map(|_| ());
        assert!(changes(json!({ "add": "place", "name": "The quay" })).is_ok());
        assert!(changes(json!({ "set": "#1", "field": "want", "value": 3 })).is_ok());
        assert!(changes(json!({ "set": "#1", "field": "want" })).is_err());
        assert!(changes(json!({ "set": "", "field": "want", "value": "x" })).is_err());
        assert!(changes(json!({ "set": "#1", "field": "want", "value": ["x"] })).is_err());
        assert!(changes(json!({ "move": "#1" })).is_err());
        assert!(changes(json!("add a place")).is_err());
    }

    #[test]
    fn every_task_is_found_by_its_name_and_its_schema_requires_something() {
        for task in TASKS {
            assert_eq!(Task::named(task.name()), Some(task));
            assert!(!task.output_schema()["required"].as_array().unwrap().is_empty());
            assert!(task.instructions().len() > 40);
        }
        assert_eq!(Task::named("write_anything"), None);
    }

    #[test]
    fn a_result_of_the_wrong_shape_is_refused_with_why() {
        assert!(drafted(&json!({ "text": "It rained." })).is_ok());
        assert!(drafted(&json!({ "text": "  " })).unwrap_err().contains("text empty"));
        assert!(
            drafted(&json!({ "prose": "x" }))
                .unwrap_err()
                .contains("no field prose")
        );
        assert!(drafted(&json!("x")).unwrap_err().contains("is an object"));
        assert!(
            read(&json!({ "violence": 1, "sex": 0 }))
                .unwrap_err()
                .contains("needs against")
        );
        assert!(read(&json!({ "violence": "a lot", "sex": 0, "against": [] })).is_err());
        // Every level of the schema, not the top alone.
        let deep = read(&json!({ "violence": 1, "sex": 0, "against": [{ "words": 3, "record": "r" }] }));
        assert!(deep.unwrap_err().contains("against[0].words as other than a string"));
        let extra = read(&json!({ "violence": 1, "sex": 0, "against": [{ "words": "w", "record": "r", "why": "x" }] }));
        assert!(extra.unwrap_err().contains("no field why"));
        assert!(read(&json!({ "violence": -1, "sex": 0, "against": [] })).is_err());
        let read = read(&json!({ "violence": 2, "sex": 0, "against": [] })).unwrap();
        assert_eq!(read.levels[0], ("violence".to_string(), 2));
    }
}
