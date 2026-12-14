//! The tools for the book as a whole: `status`, `plan`, `run` and
//! `export`, each built on what its command does, with the same names,
//! defaults and answer. (CLI-013)
//!
//! A run started here has its yes already: the person gave it when they
//! allowed spending, with a budget. It is held to what is left of
//! that budget, as a task sent to a model is. (SAFE-015)

use serde_json::{Value as Json, json};

use super::tasks::{held_to_budget, on_a_profile_gate, set_up};
use super::{Answer, optional};
use crate::harness::{self, Asked, Plan};
use crate::model::Id;
use crate::policy::Agent;

/// Their entries in the tools' table.
pub fn manifest() -> Vec<Json> {
    let reading =
        json!({ "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false });
    let run_arguments = json!({
        "what": { "type": "string", "enum": ["book", "stale", "premise", "inconsistencies", "chapter", "part", "scene", "compare"], "description": "Default book." },
        "object": { "type": "string", "description": "An id, for chapter, part, scene or compare." },
        "model": { "type": "string" },
        "budget": { "type": "string", "description": "Dollars, such as 2.50." },
        "budget_tokens": { "type": "integer", "minimum": 1 },
        "new": { "type": "boolean", "description": "Leave a stopped run, not carry it on." },
        "no_extract": { "type": "boolean" },
        "no_check": { "type": "boolean" },
        "batch": { "type": "boolean", "description": "Through the vendor's batch service, at about half the price, within a day." },
    });
    vec![
        json!({
            "name": "status",
            "description": "Counts of scenes, words, stale scenes, waiting proposals and runs.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": reading,
        }),
        json!({
            "name": "plan",
            "description": "What run would do, on which models and at what cost, starting nothing.",
            "inputSchema": { "type": "object", "properties": run_arguments.clone() },
            "annotations": reading,
        }),
        json!({
            "name": "run",
            "description": "Work through what plan gives, taking the same arguments; needs the spend power.",
            "inputSchema": { "type": "object", "properties": with_confirm(bare(&run_arguments)) },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true },
        }),
        json!({
            "name": "export",
            "description": "Write the book beside the story and give its path; needs the direct power.",
            "inputSchema": { "type": "object", "properties": {
                "format": { "type": "string", "enum": crate::export::format_names(), "description": "Default markdown. pdf needs typst installed; pdf:6x9 names the trim." },
                "chapter": { "type": "string", "description": "An id, for it alone." },
                "part": { "type": "string", "description": "An id, for it alone." },
            } },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false },
        }),
    ]
}

/// `schema`'s properties without their descriptions: `run` takes what
/// `plan` takes, and says so once.
/// `run`'s arguments, with the yes a run that costs money needs.
/// (Convention A20, 8.7)
fn with_confirm(mut schema: Json) -> Json {
    schema["confirm"] = json!({ "type": "boolean" });
    schema
}

fn bare(schema: &Json) -> Json {
    let mut bare = schema.clone();
    if let Some(properties) = bare.as_object_mut() {
        for property in properties.values_mut() {
            if let Some(property) = property.as_object_mut() {
                property.remove("description");
            }
        }
    }
    bare
}

/// Whether `name` is one of these tools.
pub fn is_book_tool(name: &str) -> bool {
    matches!(name, "status" | "plan" | "run" | "export")
}

pub fn answer(agent: &mut Agent, name: &str, args: &Json) -> Result<Answer, String> {
    match name {
        "status" => status(agent),
        "plan" => plan(agent, args),
        "run" => run(agent, args),
        "export" => export(agent, args),
        _ => Err(format!("storypnt has no tool called {name}")),
    }
}

fn status(agent: &mut Agent) -> Result<Answer, String> {
    let (text, fields) = agent.at_a_glance()?;
    Ok(match agent.content() {
        true => Answer::data(&text, fields),
        false => Answer::plain(&text, fields),
    })
}

/// The run asked for by the tools' arguments.
fn asked(agent: &mut Agent, args: &Json) -> Result<Asked, String> {
    let what = optional(args, "what")?.unwrap_or("book");
    let object = optional(args, "object")?.map(Id::new);
    Ok(Asked {
        what: Vec::new(),
        scope: Some(agent.scope_of(what, object.as_ref())?),
        models: optional(args, "model")?.map(str::to_string).into_iter().collect(),
        budget: optional(args, "budget")?.map(str::to_string),
        budget_tokens: args["budget_tokens"].as_u64().map(|tokens| tokens.to_string()),
        new: args["new"].as_bool().unwrap_or(false),
        no_extract: args["no_extract"].as_bool().unwrap_or(false),
        no_check: args["no_check"].as_bool().unwrap_or(false),
        batch: args["batch"].as_bool().unwrap_or(false),
    })
}

/// The plan for what was asked, with the author's model set-up, which an
/// agent is not shown if it cannot be used. (SAFE-017)
fn planned(agent: &mut Agent, args: &Json) -> Result<(Plan, Vec<crate::config::Configured>), String> {
    let asked = asked(agent, args)?;
    let mut models = agent.routing_models().map_err(|why| set_up(agent, why))?;
    harness::ask_vendors(&mut models);
    let mut plan = agent.plan_asked(&asked, &models)?;
    if !agent.powers().person && !plan.problems.is_empty() {
        plan.problems = vec![set_up(agent, plan.problems.join("; "))];
    }
    Ok((plan, models))
}

fn plan(agent: &mut Agent, args: &Json) -> Result<Answer, String> {
    let (plan, _) = planned(agent, args)?;
    let content = agent.content();
    let fields = harness::plan_json(&plan, content);
    let text = format!(
        "{} step{}, {} tokens{}.{}",
        plan.steps.len(),
        if plan.steps.len() == 1 { "" } else { "s" },
        plan.tokens(),
        plan.cost()
            .map(|cost| format!(", {}", crate::provider::prices::money(cost)))
            .unwrap_or_default(),
        match plan.problems.is_empty() {
            true => String::new(),
            false => format!(" Cannot start: {}.", plan.problems.join("; ")),
        }
    );
    Ok(match content {
        true => Answer::data(&text, fields),
        false => Answer::plain(&text, fields),
    })
}

fn run(agent: &mut Agent, args: &Json) -> Result<Answer, String> {
    on_a_profile_gate(agent, "run")?;
    let (mut plan, models) = planned(agent, args)?;
    if !plan.problems.is_empty() {
        return Err(format!("run cannot start: {}", plan.problems.join("; ")));
    }
    if plan.steps.is_empty() {
        return Ok(Answer::plain("Nothing to do.", json!({ "status": "nothing to do" })));
    }
    held_to_budget("run", &mut plan, agent, args)?;
    let ended = agent.run_plan(&plan, &models)?;
    // No note is none on either face, not the state said again.
    let note = match (agent.powers().person, ended.note.is_empty()) {
        (true, _) | (false, true) => ended.note.clone(),
        (false, false) => crate::policy::told_to_agents(&ended.state, &ended.note),
    };
    let fields = json!({
        "run": ended.run,
        "state": ended.state,
        "note": note,
        "tokens": ended.tokens,
        "cost_usd": harness::dollars(ended.cost),
    });
    let text = match note.is_empty() {
        true => format!("Run {} {}.", ended.run, ended.state),
        false => format!("Run {} {}: {note}.", ended.run, ended.state),
    };
    Ok(Answer::plain(&text, fields))
}

fn export(agent: &mut Agent, args: &Json) -> Result<Answer, String> {
    let format = optional(args, "format")?.unwrap_or("markdown");
    let format = crate::export::Format::named(format).ok_or_else(|| crate::export::unknown_format(format))?;
    let piece = match (optional(args, "chapter")?, optional(args, "part")?) {
        (Some(_), Some(_)) => return Err("export takes a chapter or a part, not both".to_string()),
        (Some(id), None) => Some(crate::policy::Piece::Chapter(of_kind(agent, id, "chapter")?)),
        (None, Some(id)) => Some(crate::policy::Piece::Part(of_kind(agent, id, "part")?)),
        (None, None) => None,
    };
    let (place, exported) = agent.export(format, piece.as_ref())?;
    let fields = json!({
        "path": place.display().to_string(),
        "format": exported.format.name(),
        "draft": exported.draft,
        "new_draft": exported.new_draft,
        "scenes": exported.scenes,
        "unwritten": exported.unwritten,
        "kept": exported.kept,
    });
    let text = match exported.kept {
        0 => format!("Written to {}.", place.display()),
        1 => format!(
            "Written to {}. 1 scene that goes only to the author's model is left out.",
            place.display()
        ),
        many => format!(
            "Written to {}. {many} scenes that go only to the author's model are left out.",
            place.display()
        ),
    };
    Ok(Answer::plain(&text, fields))
}

/// A chapter or part by id: never by name, so a refusal names nothing of
/// the story's.
fn of_kind(agent: &mut Agent, id: &str, kind: &str) -> Result<String, String> {
    let world = agent.world()?;
    match world.is_kind(&Id::new(id), kind) {
        true => Ok(id.to_string()),
        false => Err(format!("{id} is not the id of a {kind}")),
    }
}
