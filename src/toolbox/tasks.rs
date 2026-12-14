//! The model tasks as tools: `list_tasks` and `show_task` say what each
//! task asks and what its answer must be; a task called with `model:
//! caller` is prepared for the agent's own model, and `submit_task` takes
//! its answer back. (AGENT-020, convention 13)

use serde_json::{Value as Json, json};

use super::{Answer, Page, optional, read, required};
use crate::harness::tasks::{self, CALLER, Prepared, Task};
use crate::model::Id;
use crate::policy::Agent;

/// The tools that start a task, by the task's name.
pub fn is_task(name: &str) -> bool {
    Task::named(name).is_some()
}

/// The tools of this module, as `tools/list` gives them.
pub fn manifest() -> Vec<Json> {
    let reading =
        json!({ "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false });
    let working =
        json!({ "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true });
    let scene = json!({ "type": "string" });
    let scene_or_batch = json!({ "type": "string" });
    let pending = json!({ "type": "boolean", "description": "Only scenes needing it." });
    let limit = json!({ "type": "integer", "minimum": 1, "description": "Default 10." });
    let cursor = json!({ "type": "string", "description": "Where the list, or one item's context, goes on." });
    let model = json!({ "type": "string" });
    let confirm = json!({ "type": "boolean" });
    let mut tools = vec![
        json!({
            "name": "list_tasks",
            "description": "The tasks a model does for a story, each with what it is for.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": reading,
        }),
        json!({
            "name": "show_task",
            "description": "One task's instructions, its prompt's fixed part, and the JSON Schema its answer must meet.",
            "inputSchema": { "type": "object", "required": ["task"], "properties": {
                "task": { "type": "string" },
            } },
            "annotations": reading,
        }),
    ];
    for task in tasks::TASKS {
        let mut properties = json!({ "model": model, "cursor": cursor, "confirm": confirm });
        let needed = vec!["model"];
        if task.of_a_scene() {
            properties["scene"] = scene_or_batch.clone();
            properties["pending"] = pending.clone();
            properties["limit"] = limit.clone();
        }
        tools.push(json!({
            "name": task.name(),
            "description": task.about(),
            "inputSchema": { "type": "object", "required": needed, "properties": properties },
            "annotations": working,
        }));
    }
    tools.push(json!({
        "name": "submit_task",
        "description": "Give back what your model made for a prepared task, kept only if the story still holds its revision; needs the content power.",
        "inputSchema": { "type": "object", "required": ["task", "revision", "model", "result"], "properties": {
            "scene": scene,
            "task": { "type": "string" },
            "revision": { "type": "string", "description": "As the prepared task gave it." },
            "model": { "type": "string", "description": "The model that made it." },
            "result": { "type": "object", "description": "In the task's output_schema." },
            "message": { "type": "string" },
        } },
        "annotations": json!({ "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }),
    }));
    tools
}

/// `list_tasks`: storypnt's own words, so given whatever the powers.
pub fn list() -> Answer {
    let items: Vec<Json> = tasks::TASKS
        .iter()
        .map(|task| json!({ "task": task.name(), "about": task.about() }))
        .collect();
    let text: Vec<String> = tasks::TASKS
        .iter()
        .map(|task| format!("{}: {}", task.name(), task.about()))
        .collect();
    Answer::plain(&text.join("\n"), json!({ "items": items }))
}

/// `show_task`.
pub fn show(args: &Json) -> Result<Answer, String> {
    let name = required(args, "task")?;
    let task = Task::named(name).ok_or_else(|| Task::unknown(name))?;
    let schema = task.output_schema();
    let text = format!(
        "{}\n\n{}\nThe answer is JSON of this shape:\n{}",
        task.about(),
        task.instructions().trim_end(),
        serde_json::to_string_pretty(&schema).unwrap_or_default()
    );
    Ok(Answer::plain(
        &text,
        json!({ "task": task.name(), "prompt": task.instructions(), "output_schema": schema }),
    ))
}

/// Whether a call of `name` with `args` hands the agent the story's text
/// or takes text back: a task prepared for the caller, and its answer.
/// A task sent to one of the author's profiles does neither. (13.4, 13.5)
pub fn needs_content(name: &str, args: &Json) -> bool {
    name == "submit_task" || (is_task(name) && args["model"] == CALLER)
}

/// A task called: sent to one of the author's profiles and recorded, or
/// prepared for the caller's model.
pub fn start(agent: &mut Agent, name: &str, args: &Json) -> Result<Answer, String> {
    let task = Task::named(name).ok_or_else(|| Task::unknown(name))?;
    let model = required(args, "model")?;
    if task.of_a_scene() && optional(args, "scene")?.is_none() {
        return batch(agent, task, args, model);
    }
    if model != CALLER {
        return on_a_profile(agent, task, args, model);
    }
    let world = agent.world()?;
    let (item, prepared) = if task.of_a_scene() {
        let scene = scene_of(agent, required(args, "scene")?)?;
        not_routed(agent, &scene)?;
        let brief = agent
            .brief(&scene)?
            .ok_or_else(|| format!("{} is not a scene in the book", world.name(&scene)))?;
        let current = agent.prose(&scene)?;
        let prose = current.as_ref().map(|(version, text)| (version.number, text.as_str()));
        let prepared = tasks::prepare_scene(task, &world, &brief, prose)?;
        (json!({ "scene_id": scene.as_str() }), prepared)
    } else {
        let story = world.story().ok_or("the story has no sheet of its own")?;
        let mut item = json!({ "story_id": story.id.as_str() });
        let prepared = match task {
            Task::FindInconsistencies => {
                let (written, left_out) = written_for_the_caller(agent)?;
                // Scenes that go only to the author's models are not in
                // the context: said by id, so the caller knows the book is
                // read without them.
                if !left_out.is_empty() {
                    item["left_out"] = json!(left_out.iter().map(Id::as_str).collect::<Vec<_>>());
                }
                tasks::prepare_book(&world, &written)?
            }
            _ => tasks::prepare_story(&world)?,
        };
        (item, prepared)
    };
    let Prepared {
        revision,
        prompt,
        context,
    } = prepared;
    // A long context comes a part at a time, each from the cursor the
    // last part gave, with the same revision. (13.13)
    let parts = context_parts(&context);
    let at = match optional(args, "cursor")? {
        None => 0,
        Some(cursor) => cursor
            .parse::<usize>()
            .ok()
            .filter(|at| *at > 0)
            .ok_or("that cursor is not one storypnt gave")?,
    };
    let Some(this) = parts.get(at) else {
        return Err(format!(
            "that starts past the end: the context comes in {} parts; start again without a cursor",
            parts.len()
        ));
    };
    let next = (at + 1 < parts.len()).then(|| (at + 1).to_string());
    let mut fields = item;
    fields["status"] = json!("prepared");
    fields["task"] = json!(task.name());
    fields["revision"] = json!(revision);
    fields["prompt"] = json!(prompt);
    fields["context"] = json!(this);
    if let Some(next) = &next {
        fields["next_cursor"] = json!(next);
    }
    fields["output_schema"] = task.output_schema();
    let more = match &next {
        None if at == 0 => String::new(),
        None => format!(" This is the last of the context's {} parts.", parts.len()),
        Some(next) => format!(
            " The context comes in {} parts; this is part {}: for the next, call again with cursor \"{next}\".",
            parts.len(),
            at + 1
        ),
    };
    let said = format!(
        "{name} prepared, revision {revision}. Send your model the prompt, then the context; give back its answer, \
         in the output_schema, with submit_task.{more}"
    );
    // The person reads it all as text; a program has the prompt and the
    // context once, in their own fields, and only this line as text.
    let mut answer = Answer::new(Some(read::BRIEF), &format!("{said}\n\n{prompt}\n{this}"), fields);
    answer.json["text"] = json!(said);
    Ok(answer)
}

/// Scenes in one batch at most: sent to one of the author's models, and
/// prepared for the caller's, which gets each one's context back; and
/// how many when no limit is given.
const MOST: usize = 50;
const MOST_PREPARED: usize = 10;
const BATCH: usize = 10;

/// The most of a context one answer gives, in characters: a longer one
/// comes in parts, each ending at a paragraph's end. (13.13)
const CONTEXT_PART: usize = 40_000;

/// `context` in parts of at most CONTEXT_PART characters, each ending at
/// a blank line where there is one, or else at a line's end.
fn context_parts(context: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = context;
    while rest.len() > CONTEXT_PART {
        let mut end = CONTEXT_PART;
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let head = &rest[..end];
        let cut = head
            .rfind("\n\n")
            .map(|at| at + 2)
            .or_else(|| head.rfind('\n').map(|at| at + 1))
            .filter(|at| *at > 0)
            .unwrap_or(end);
        parts.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    parts.push(rest);
    parts
}

/// A scene task over the book's scenes, a page at a time: each scene's
/// result inline with its own status. For the caller, what every scene
/// shares of the prompt comes once, at the top. (13.9)
fn batch(agent: &mut Agent, task: Task, args: &Json, model: &str) -> Result<Answer, String> {
    let name = task.name();
    let page = batch_size(args)?;
    let wanted = wanted(args, agent.task_items(task)?);
    let (from, to) = page.range(wanted.len())?;
    let scenes = &wanted[from..to];
    let mut fields = match model {
        CALLER => prepared_batch(agent, task, scenes)?,
        _ => {
            on_a_profile_gate(agent, name)?;
            recorded_batch(agent, task, scenes, model, args)?
        }
    };
    fields["task"] = json!(name);
    fields["count"] = json!(wanted.len());
    fields["next_cursor"] = json!(page.next(wanted.len()));
    let items = fields["items"].as_array().cloned().unwrap_or_default();
    let done = items
        .iter()
        .filter(|item| item["status"] == "prepared" || item["status"] == "recorded")
        .count();
    let mut text = match model {
        CALLER => format!(
            "{name} prepared for {done} of {} scenes here. Send your model the prompt, then each scene's context; \
             give back each answer with submit_task, its scene and revision.",
            items.len()
        ),
        _ => format!("{name} on {model}: {done} of {} scenes recorded.", items.len()),
    };
    text.push_str(&page.more(wanted.len(), "scenes"));
    match model {
        CALLER => {
            // As for one scene: the prompt and each context once, in their
            // fields; the whole as text for the person alone.
            let mut answer = Answer::new(
                Some(read::BRIEF),
                &format!(
                    "{text}\n\n{}",
                    serde_json::to_string_pretty(&fields).unwrap_or_default()
                ),
                fields,
            );
            answer.json["text"] = json!(text);
            Ok(answer)
        }
        _ => Ok(Answer::plain(&text, fields)),
    }
}

fn batch_size(args: &Json) -> Result<Page, String> {
    let page = Page::from(args, BATCH)?;
    if page.limit == 0 {
        return Err("limit is at least 1".to_string());
    }
    // A limit past the most is refused, saying the most: never cut down
    // without a word.
    let (most, for_whom) = match args["model"].as_str() {
        Some(CALLER) => (MOST_PREPARED, "prepared for caller"),
        _ => (MOST, "sent to a model"),
    };
    if page.limit > most {
        return Err(format!("limit is at most {most} for a batch {for_whom}"));
    }
    Ok(page)
}

/// The scenes a batch is over: every one, or with `pending` only those
/// that still need the task.
fn wanted(args: &Json, items: Vec<tasks::Item>) -> Vec<Id> {
    let pending = args["pending"].as_bool().unwrap_or(false);
    items
        .into_iter()
        .filter(|item| item.pending || !pending)
        .map(|item| item.scene)
        .collect()
}

/// The scenes of a batch's page, and how many it is a page of.
/// `args` are as the caller gave them to the tool called `name`.
pub fn batch_page(name: &str, args: &Json, items: Vec<tasks::Item>) -> Result<(Vec<Id>, usize), String> {
    let args = super::unsealed(name, args)?;
    let page = batch_size(&args)?;
    let wanted = wanted(&args, items);
    let (from, to) = page.range(wanted.len())?;
    Ok((wanted[from..to].to_vec(), wanted.len()))
}

/// Each scene prepared for the caller's model.
fn prepared_batch(agent: &mut Agent, task: Task, scenes: &[Id]) -> Result<Json, String> {
    let world = agent.world()?;
    let mut items = Vec::new();
    let mut prompts: Vec<String> = Vec::new();
    for scene in scenes {
        if let Err(why) = not_routed(agent, scene) {
            items.push(json!({ "scene_id": scene.as_str(), "status": "refused", "note": why }));
            continue;
        }
        let prepared = match agent.brief(scene)? {
            Some(brief) => {
                let current = agent.prose(scene)?;
                let prose = current.as_ref().map(|(version, text)| (version.number, text.as_str()));
                tasks::prepare_scene(task, &world, &brief, prose)
            }
            None => Err(format!("{} is not a scene in the book", world.name(scene))),
        };
        items.push(match prepared {
            // Too long to come whole beside others: the scene is prepared
            // alone, a part at a time. (13.13)
            Ok(Prepared { context, .. }) if context.len() > CONTEXT_PART => json!({
                "scene_id": scene.as_str(),
                "status": "refused",
                "note": "its context is longer than a batch holds: prepare this scene alone, a part at a time",
            }),
            Ok(Prepared {
                revision,
                prompt,
                context,
            }) => {
                prompts.push(prompt.clone());
                json!({ "scene_id": scene.as_str(), "status": "prepared", "revision": revision, "prompt": prompt, "context": context })
            }
            Err(why) => json!({ "scene_id": scene.as_str(), "status": "refused", "note": why }),
        });
    }
    let mut fields = json!({ "status": "prepared", "output_schema": task.output_schema() });
    // The prompt every scene shares comes once.
    if let Some(first) = prompts.first()
        && prompts.iter().all(|prompt| prompt == first)
    {
        fields["prompt"] = json!(first);
        for item in &mut items {
            if let Some(object) = item.as_object_mut() {
                object.remove("prompt");
            }
        }
    }
    fields["items"] = json!(items);
    Ok(fields)
}

/// The scenes sent to one of the author's profiles as one run.
fn recorded_batch(agent: &mut Agent, task: Task, scenes: &[Id], model: &str, args: &Json) -> Result<Json, String> {
    let mut models = agent.routing_models().map_err(|why| set_up(agent, why))?;
    crate::harness::ask_vendors(&mut models);
    let (plan, refused) = agent.plan_batch(task, scenes, &models, model)?;
    let mut ran = None;
    if let Some(mut plan) = plan {
        if !plan.problems.is_empty() {
            return Err(set_up(
                agent,
                format!("{} cannot start: {}", task.name(), plan.problems.join("; ")),
            ));
        }
        held_to_budget(task.name(), &mut plan, agent, args)?;
        ran = Some(agent.run_task(&plan, &models)?);
    }
    let content = agent.content();
    let mut items = Vec::new();
    for scene in scenes {
        if let Some((_, why)) = refused.iter().find(|(id, _)| id == scene) {
            items.push(json!({ "scene_id": scene.as_str(), "status": "refused", "note": if content { why.as_str() } else { "" } }));
            continue;
        }
        let step = ran
            .as_ref()
            .and_then(|(_, steps)| steps.iter().find(|step| step.scene == scene.as_str()));
        let status = match step.map(|step| step.state.as_str()) {
            Some("done") => "recorded",
            Some(other) => other,
            None => "skipped",
        };
        let mut item = json!({ "scene_id": scene.as_str(), "status": status, "version_id": step.and_then(|step| step.version.clone()) });
        if content {
            item["note"] = json!(
                step.map(|step| step_note(agent, Some(scene), &step.state, &step.note))
                    .unwrap_or_default()
            );
        }
        items.push(item);
    }
    let (run, tokens, cost) = ran
        .as_ref()
        .map_or((None, 0, 0), |(ran, _)| (Some(ran.run), ran.tokens, ran.cost));
    Ok(json!({ "status": "recorded", "run_id": run, "tokens": tokens, "cost": cost, "items": items }))
}

/// Refused to an agent, as for the caller's model: a scene sent to one of
/// the author's models only is read by no agent, by brief or by prose, any
/// more than it is prepared for one. The person reads it as ever.
/// (13.12, AGENT-021)
pub(super) fn not_routed_to_agents(agent: &mut Agent, scene: &Id) -> Result<(), String> {
    match agent.powers().person {
        true => Ok(()),
        false => not_routed(agent, scene),
    }
}

/// Scenes with their prose, in book order.
type Written = Vec<(Id, String)>;

/// The book's written scenes the caller's model may have: those no
/// setting sends to one of the author's models only, and the ids of those
/// left out. Preparing and submitting both take the book this way, so
/// their revisions agree. (13.12)
fn written_for_the_caller(agent: &mut Agent) -> Result<(Written, Vec<Id>), String> {
    let models = agent.routing_models().map_err(|why| set_up(agent, why))?;
    let mut kept = Vec::new();
    let mut left_out = Vec::new();
    for (scene, text) in agent.written()? {
        match agent.routed(&scene, &models)? {
            Some(_) => left_out.push(scene),
            None => kept.push((scene, text)),
        }
    }
    Ok((kept, left_out))
}

/// Refused for the caller's model: a scene its content level, or its own
/// setting, sends to one of the author's models only. (13.12, AGENT-021)
fn not_routed(agent: &mut Agent, scene: &Id) -> Result<(), String> {
    let models = agent.routing_models().map_err(|why| set_up(agent, why))?;
    match agent.routed(scene, &models)? {
        Some(model) => Err(format!(
            "this scene goes only to the author's model {model}, set up for it, so it is given to no agent or other model"
        )),
        None => Ok(()),
    }
}

/// What went wrong with the author's model set-up, for whoever asked: the
/// person sees it whole; an agent is not told the machine's set-up (a
/// key's variable, a path, an endpoint), only where the author can see
/// it. (SAFE-017, convention 5.2)
pub(super) fn set_up(agent: &Agent, why: String) -> String {
    match agent.powers().person {
        true => why,
        false => SET_UP.to_string(),
    }
}

/// What an agent is told when the author's model set-up cannot be used.
pub(super) const SET_UP: &str = "the author's model set-up cannot be used for this now; storypnt plan or \
                                 storypnt config check, on the author's terminal, says why";

/// How a step ended, for whoever asked: the person whole, an agent
/// without the machine's set-up. (SAFE-017)
fn step_note(agent: &Agent, scene: Option<&Id>, state: &str, note: &str) -> String {
    // What a model found in a scene kept from agents is made of its text.
    // (13.12)
    if let Some(why) = scene.and_then(|scene| agent.routed_away().of(scene)) {
        return format!("its note is kept from agents: {why}");
    }
    match (agent.powers().person, state) {
        (true, _) => note.to_string(),
        (false, _) => crate::policy::told_to_agents(state, note),
    }
}

/// Refused without the spend power, unless the person is at the command
/// line.
pub(super) fn on_a_profile_gate(agent: &Agent, name: &str) -> Result<(), String> {
    let powers = agent.powers();
    if !powers.person && !powers.has(crate::policy::Power::Spend) {
        return Err(crate::policy::needs(name, crate::policy::Power::Spend));
    }
    Ok(())
}

/// A planned run held to the spend power's budgets: refused when it is
/// estimated at more, and stopped at them whatever it was estimated at.
/// A model with no price costs nothing storypnt can count, so only the
/// budget in tokens holds it; priced work needs a budget in
/// dollars. The person at the command line has said yes to the plan.
/// (SAFE-015, convention 8.6)
/// A planned run held to what is left of the connection's budgets: refused
/// when it is estimated at more, and stopped at what is left whatever it
/// was estimated at. What one run spends is gone for the next. (SAFE-015)
pub(super) fn held_to_budget(
    name: &str,
    plan: &mut crate::harness::Plan,
    agent: &Agent,
    args: &Json,
) -> Result<(), String> {
    use crate::provider::prices::money;
    if agent.powers().person {
        return Ok(());
    }
    // Spending is on by default, so each spend is said yes to: a run
    // estimated to cost money starts only with confirm. (Convention A20,
    // 8.7) A model with no price spends nothing storypnt can count.
    let estimated: u64 = plan.steps.iter().filter_map(|step| step.cost).sum();
    if estimated > 0 && args.get("confirm") != Some(&Json::Bool(true)) {
        return Err(format!(
            "{name} is estimated at {} on the author's models; call it again with confirm: true to start it",
            money(estimated)
        ));
    }
    let left = agent.left();
    // With no budget set there is no ceiling: spending is on unless the
    // person turned it off, and a budget is theirs to set. (Convention A20)
    if left.cost.is_none() && left.tokens.is_none() {
        return Ok(());
    }
    let (spent_cost, spent_tokens) = agent.spent();
    // A step whose model has no price cannot be held to dollars: the plan
    // then needs a budget in tokens, and its priced steps are still held
    // to the dollars. (SAFE-015)
    let unpriced = plan.steps.iter().any(|step| step.cost.is_none());
    if unpriced && left.tokens.is_none() {
        return Err(format!(
            "{name} has a step on a model with no price, which a budget in dollars cannot hold: start storypnt \
             mcp with --budget-tokens"
        ));
    }
    let priced: u64 = plan.steps.iter().filter_map(|step| step.cost).sum();
    match (Some(priced), left.cost) {
        (Some(cost), None) if cost > 0 => {
            return Err(format!(
                "{name} is estimated at {}, and no budget in dollars was granted: start storypnt mcp with --budget",
                money(cost)
            ));
        }
        (Some(cost), Some(left)) if cost > left => {
            return Err(format!(
                "{name} is estimated at {}, more than the {} left of what --budget granted this connection ({} spent)",
                money(cost),
                money(left),
                money(spent_cost)
            ));
        }
        _ => {}
    }
    if let Some(left) = left.cost
        && (plan.limit_cost == 0 || plan.limit_cost > left)
    {
        plan.limit_cost = left;
    }
    if let Some(tokens) = left.tokens {
        if plan.tokens() > tokens {
            return Err(format!(
                "{name} is estimated at {} tokens, more than the {tokens} left of what --budget-tokens granted this \
                 connection ({spent_tokens} spent)",
                plan.tokens()
            ));
        }
        if plan.limit_tokens == 0 || plan.limit_tokens > tokens {
            plan.limit_tokens = tokens;
        }
    }
    Ok(())
}

/// A task sent to one of the author's profiles: planned as `storypnt run`
/// plans, held to the spend power's budget, worked through, and recorded.
/// The person at the command line has said yes already. (13.4, SAFE-015)
fn on_a_profile(agent: &mut Agent, task: Task, args: &Json, model: &str) -> Result<Answer, String> {
    let name = task.name();
    on_a_profile_gate(agent, name)?;
    let scene = match task.of_a_scene() {
        true => Some(scene_of(agent, required(args, "scene")?)?),
        false => None,
    };
    let mut models = agent.routing_models().map_err(|why| set_up(agent, why))?;
    crate::harness::ask_vendors(&mut models);
    // An error about a scene kept from agents may carry its words, as a
    // vendor's may quote what it was sent: the agent is told only that it
    // failed. (13.12)
    let kept = scene
        .as_ref()
        .is_some_and(|scene| agent.routed_away().of(scene).is_some());
    let withheld = |error: String| match kept {
        true => format!(
            "{name} failed on a scene that goes only to the author's model; what went wrong is told to the author"
        ),
        false => error,
    };
    let mut plan = agent
        .plan_task(task, scene.as_ref(), &models, model)
        .map_err(withheld)?;
    if !plan.problems.is_empty() {
        return Err(set_up(
            agent,
            format!("{name} cannot start: {}", plan.problems.join("; ")),
        ));
    }
    held_to_budget(name, &mut plan, agent, args)?;
    let (ran, steps) = agent.run_task(&plan, &models).map_err(withheld)?;
    let step = steps.first();
    let version = step.and_then(|step| step.version.clone());
    let recorded = match ran.state.as_str() {
        "done" => "recorded",
        other => other,
    };
    let mut fields = json!({
        "status": recorded,
        "task": name,
        "run_id": ran.run,
        "version_id": version,
        "tokens": ran.tokens,
        "cost": ran.cost,
    });
    match &scene {
        Some(scene) => fields["scene_id"] = json!(scene.as_str()),
        None => fields["story_id"] = json!(agent.world()?.story().map(|story| story.id.as_str().to_string())),
    }
    // What the step found is in the story's words: given with content only.
    let note = match agent.content() {
        true => step_note(agent, scene.as_ref(), &ran.state, &ran.note),
        false => String::new(),
    };
    fields["note"] = json!(note);
    let text = format!(
        "{name} on {model}: {recorded}, run {}, {} tokens, {}.{}",
        ran.run,
        ran.tokens,
        crate::provider::prices::money(ran.cost),
        match note.is_empty() {
            true => String::new(),
            false => format!("\n{note}"),
        }
    );
    Ok(Answer::plain(&text, fields))
}

/// `submit_task`: the caller's answer, kept if it is still for what the
/// story holds now and has the task's shape.
pub fn submit(agent: &mut Agent, args: &Json) -> Result<Answer, String> {
    let name = required(args, "task")?;
    let task = Task::named(name).ok_or_else(|| Task::unknown(name))?;
    let revision = required(args, "revision")?;
    let model = required(args, "model")?;
    let result = &args["result"];
    let world = agent.world()?;
    let stale = |now: &str| {
        format!(
            "{name} was prepared from what the story held at revision {revision}; it holds {now} now, so prepare it again"
        )
    };

    if !task.of_a_scene() {
        if optional(args, "scene")?.is_some() {
            return Err(format!("{name} is about the story, not a scene: give no scene"));
        }
        let now = match task {
            Task::FindInconsistencies => tasks::prepare_book(&world, &written_for_the_caller(agent)?.0)?.revision,
            _ => tasks::prepare_story(&world)?.revision,
        };
        if now != revision {
            return Err(stale(&now));
        }
        if task == Task::FindInconsistencies {
            let (found, note) = tasks::found(&world, result)?;
            let run = agent.keep_found(model, &found, &note)?;
            let places: usize = found.iter().map(|(_, note)| note.lines().count() - 1).sum();
            return Ok(Answer::plain(
                &format!("Kept beside the checks' own findings: {note}."),
                json!({ "status": "recorded", "run_id": run, "scenes": found.len(), "places": places }),
            ));
        }
        let asked = tasks::changes(task, result)?;
        let proposed = agent.offer(model, (Some("from the premise"), None), &asked)?;
        return Ok(Answer::plain(
            &format!("Offered in Review as one proposal of {} changes.", proposed.lines.len()),
            json!({ "status": "recorded", "proposal_id": proposed.id.as_str(), "offered": proposed.lines.len() }),
        ));
    }

    let scene = scene_of(
        agent,
        optional(args, "scene")?.ok_or_else(|| format!("{name} needs scene"))?,
    )?;
    not_routed(agent, &scene)?;
    let brief = agent
        .brief(&scene)?
        .ok_or_else(|| format!("{} is not a scene in the book", world.name(&scene)))?;
    let current = agent.prose(&scene)?;
    let now = tasks::scene_revision(&brief, current.as_ref().map(|(version, _)| version.number));
    if now != revision {
        return Err(stale(&now));
    }
    match task {
        Task::DraftScene => {
            let text = tasks::drafted(result)?;
            let Some(saved) = agent.save_submitted_prose(model, &scene, &text)? else {
                return Ok(Answer::plain(
                    "The current version already reads exactly so: nothing new was kept.",
                    json!({ "status": "recorded", "scene_id": scene.as_str(), "kept": false }),
                ));
            };
            let version = &saved.version;
            let waits = match saved.current {
                true => "It is the current version.",
                false => "The author's own version stays current; making this one current waits in Review.",
            };
            Ok(Answer::plain(
                &format!("Kept as version {}, {} words. {waits}", version.number, version.words),
                json!({
                    "status": "recorded",
                    "scene_id": scene.as_str(),
                    "version_id": version.id.as_str(),
                    "version": version.number,
                    "words": version.words,
                    "current": saved.current,
                }),
            ))
        }
        Task::Extract => {
            let asked = tasks::changes(task, result)?;
            let about = format!("in \"{}\"", world.name(&scene));
            let proposed = agent.offer(model, (Some(&about), Some(&scene)), &asked)?;
            Ok(Answer::plain(
                &format!("Offered in Review as one proposal of {} changes.", proposed.lines.len()),
                json!({
                    "status": "recorded",
                    "scene_id": scene.as_str(),
                    "proposal_id": proposed.id.as_str(),
                    "offered": proposed.lines.len(),
                }),
            ))
        }
        Task::CheckScene => {
            let read = tasks::read(result)?;
            let (version, _) = current.ok_or("check_scene reads a scene's prose, and this scene has none yet")?;
            let note = agent.keep_reading(model, &scene, &version.id, &read)?;
            Ok(Answer::plain(
                &format!("Kept beside the checks' own findings: {note}"),
                json!({
                    "status": "recorded",
                    "scene_id": scene.as_str(),
                    "version_id": version.id.as_str(),
                    "against": read.against.len(),
                }),
            ))
        }
        Task::WorldFromPremise | Task::FindInconsistencies => Err(format!("{name} is about the story, not a scene")),
    }
}

/// The scene a name or id stands for, or the scene that tells an event.
fn scene_of(agent: &mut Agent, given: &str) -> Result<Id, String> {
    let world = agent.world()?;
    read::find(&world, given)
}
