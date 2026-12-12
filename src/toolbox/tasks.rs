//! The model tasks as tools: `list_tasks` and `show_task` say what each
//! task asks and what its answer must be; a task called with `model:
//! caller` is prepared for the agent's own model, and `submit_task` takes
//! its answer back. (AGENT-020, convention 13)

use serde_json::{Value as Json, json};

use super::{Answer, optional, read, required};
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
    let scene = json!({ "type": "string", "description": "The scene, or the event it tells: name or id." });
    let model = json!({ "type": "string", "description": "One of the author's models, from storypnt config, or caller for your own." });
    let mut tools = vec![
        json!({
            "name": "list_tasks",
            "description": "The tasks a model does for a story, each with what it is for. show_task gives one's prompt and the shape of its answer.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": reading,
        }),
        json!({
            "name": "show_task",
            "description": "One task's instructions, the part of its prompt that is the same for every story, and the JSON Schema its answer must meet.",
            "inputSchema": { "type": "object", "required": ["task"], "properties": {
                "task": { "type": "string", "description": "A task's name, from list_tasks." },
            } },
            "annotations": reading,
        }),
    ];
    for task in tasks::TASKS {
        let mut properties = json!({ "model": model });
        let mut needed = vec!["model"];
        if task.of_a_scene() {
            properties["scene"] = scene.clone();
            needed.insert(0, "scene");
        }
        tools.push(json!({
            "name": task.name(),
            "description": format!(
                "{} An author's model is sent it, within the spend power's budget. With caller, storypnt answers with the prompt, context, output_schema and a revision, for submit_task; that needs the content power.",
                task.about()
            ),
            "inputSchema": { "type": "object", "required": needed, "properties": properties },
            "annotations": working,
        }));
    }
    tools.push(json!({
        "name": "submit_task",
        "description": "Give back what your model made for a prepared task. It is kept only while the story holds the revision it was made from, and only if it has the shape the task asks for; otherwise prepare it again. Prose is kept as a version that never replaces the author's own; changes wait in Review. Needs the content power.",
        "inputSchema": { "type": "object", "required": ["task", "revision", "model", "result"], "properties": {
            "scene": scene,
            "task": { "type": "string", "description": "The task prepared." },
            "revision": { "type": "string", "description": "As the prepared task gave it." },
            "model": { "type": "string", "description": "The model that made the result, as you know it." },
            "result": { "type": "object", "description": "The answer, in the task's output_schema." },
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
    if model != CALLER {
        return on_a_profile(agent, task, args, model);
    }
    let world = agent.world()?;
    let (item, prepared) = if task.of_a_scene() {
        let scene = scene_of(agent, required(args, "scene")?)?;
        let brief = agent
            .brief(&scene)?
            .ok_or_else(|| format!("{} is not a scene in the book", world.name(&scene)))?;
        let current = agent.prose(&scene)?;
        let prose = current.as_ref().map(|(version, text)| (version.number, text.as_str()));
        let prepared = tasks::prepare_scene(task, &world, &brief, prose)?;
        (json!({ "scene_id": scene.as_str() }), prepared)
    } else {
        let story = world.story().ok_or("the story has no sheet of its own")?;
        let prepared = match task {
            Task::FindInconsistencies => tasks::prepare_book(&world, &agent.written()?)?,
            _ => tasks::prepare_story(&world)?,
        };
        (json!({ "story_id": story.id.as_str() }), prepared)
    };
    let Prepared {
        revision,
        prompt,
        context,
    } = prepared;
    let mut fields = item;
    fields["status"] = json!("prepared");
    fields["task"] = json!(task.name());
    fields["revision"] = json!(revision);
    fields["prompt"] = json!(prompt);
    fields["context"] = json!(context);
    fields["output_schema"] = task.output_schema();
    let text = format!(
        "{name} prepared, revision {revision}. Send your model the prompt, then the context; give back its answer, \
         in the output_schema, with submit_task.\n\n{prompt}\n{context}"
    );
    Ok(Answer::new(Some(read::BRIEF), &text, fields))
}

/// A task sent to one of the author's profiles: planned as `storypnt run`
/// plans, held to the spend power's budget, worked through, and recorded.
/// The person at the command line has said yes already. (13.4, SAFE-015)
fn on_a_profile(agent: &mut Agent, task: Task, args: &Json, model: &str) -> Result<Answer, String> {
    let name = task.name();
    let powers = agent.powers();
    if !powers.person && powers.spend.is_none() {
        return Err(crate::policy::needs(name, crate::policy::Power::Spend));
    }
    let scene = match task.of_a_scene() {
        true => Some(scene_of(agent, required(args, "scene")?)?),
        false => None,
    };
    let mut models = crate::config::load()?;
    crate::harness::ask_vendors(&mut models);
    let mut plan = agent.plan_task(task, scene.as_ref(), &models, model)?;
    if !plan.problems.is_empty() {
        return Err(format!("{name} cannot start: {}", plan.problems.join("; ")));
    }
    if let Some(budget) = powers.spend {
        let budget = budget.max(0) as u64;
        if let Some(cost) = plan.cost()
            && cost > budget
        {
            return Err(format!(
                "{name} is estimated at {}, more than the {} granted with --budget",
                crate::provider::prices::money(cost),
                crate::provider::prices::money(budget)
            ));
        }
        // The run stops at the budget, whatever it was estimated at.
        if plan.limit_cost == 0 || plan.limit_cost > budget {
            plan.limit_cost = budget;
        }
    }
    let (ran, steps) = agent.run_task(&plan, &models)?;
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
        true => ran.note.clone(),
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
            Task::FindInconsistencies => tasks::prepare_book(&world, &agent.written()?)?.revision,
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
        let proposed = agent.offer(model, Some("from the premise"), &asked)?;
        return Ok(Answer::plain(
            &format!("Offered in Review as one proposal of {} changes.", proposed.lines.len()),
            json!({ "status": "recorded", "proposal_id": proposed.id.as_str(), "offered": proposed.lines.len() }),
        ));
    }

    let scene = scene_of(
        agent,
        optional(args, "scene")?.ok_or_else(|| format!("{name} needs scene"))?,
    )?;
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
            let proposed = agent.offer(model, Some(&about), &asked)?;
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
