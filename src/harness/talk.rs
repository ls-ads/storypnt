//! Talking the story over with a model, in the Run view: the author says
//! something, and the model answers, reading the story and asking for
//! changes through the tools an agent has over MCP, under the same policy.
//! What it asks to change waits in Review, and prose it keeps is a version
//! marked as its own, as an agent's is. (GEN-008, Q-003)
//!
//! A talk is a run of its own, so what it may cost is shown before
//! anything is sent (SAFE-003), what it spends is held to a limit like any
//! run's (SAFE-004), and Ctrl-c stops its call in flight (SAFE-005). Each
//! call is a step of it. One turn of the author's may take several calls:
//! the model asks for tools, they answer, and it carries on, until it has
//! said what it has to say, or `MOST_CALLS` calls have gone.
//!
//! What has been said is kept by the face between turns, not in the story,
//! so a talk lasts as long as storypnt is open. What came of it is in the
//! story like any agent's work: proposals in Review, versions of prose.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::Value as Json;

use super::estimate::{self, Cache, Ratios};
use super::hold;
use super::plan::Scope;
use super::words::counted;
use super::work::{TEXT_EVERY, used};
use crate::config::Configured;
use crate::policy::{Agent, Powers, Trust};
use crate::provider::{
    self, Ending, Prices, Said, Source, Stop, Talk, Tool, ToolCall, ToolResult, Usage, Wire, prices,
};
use crate::toolbox;
use crate::tools::{NewRun, StepEnd, Story};

/// The job each call of a talk is kept under, among a run's steps.
pub const JOB: &str = "talk";

/// The most calls one turn of the author's may take: room for the model to
/// read what it needs and act on it, and an end for one going in circles.
pub const MOST_CALLS: usize = 16;

/// What a talk may spend unless the author names another budget: in tokens,
/// and in millionths of a dollar. (SAFE-004)
pub const LIMIT_TOKENS: u64 = 1_000_000;
pub const LIMIT_COST: u64 = 2_000_000;

/// The most one answer may run to, in tokens. A talk's answers are short,
/// but a scene of prose kept with `save_prose` is written into one.
const MOST_OUT: u64 = 16_000;

/// About how many words an answer runs to, for the estimate.
const ANSWER_WORDS: u64 = 300;

/// About how long a message of the author's is, in characters, for the
/// estimate of the first call.
const MESSAGE_CHARS: usize = 300;

/// What the model is told about the talk, before the tools' own rules.
const HOW: &str = "\
You are talking with the author of a book, inside storypnt, the program the author plans it in. \
The author may ask about the story, ask for ideas, or ask for changes.
- Read what you need with the tools before you answer, and answer briefly: the author reads you \
in a terminal.
- When the author asks for ideas or ways to do something, give them in words and change nothing.
- When the author asks for a change, ask for it with propose, then say what you proposed. It \
waits in the author's Review until the author applies it.
- Write a scene's prose only when the author asks for it, and keep it with save_prose.";

/// What the model is told before anything is said: the same for every
/// call of every talk, which a vendor's cache and its checks on the
/// model's thinking both want. (provider/talk.rs)
pub fn system() -> String {
    format!("{HOW}\n\n{}", toolbox::instructions(&Powers::own_model()))
}

/// The tools an agent has over MCP, as a talk offers them to the model.
pub fn tools() -> Vec<Tool> {
    toolbox::manifest()
        .into_iter()
        .map(|tool| Tool {
            name: tool["name"].as_str().unwrap_or_default().to_string(),
            description: tool["description"].as_str().unwrap_or_default().to_string(),
            schema: tool["inputSchema"].clone(),
        })
        .collect()
}

/// What every call of a talk begins with, in characters: the instructions
/// and the tools.
fn stable_chars() -> usize {
    let tools: usize = tools()
        .iter()
        .map(|tool| tool.name.len() + tool.description.chars().count() + tool.schema.to_string().len())
        .sum();
    system().chars().count() + tools
}

/// The model a talk is had with: the one named, or else the one marked as
/// the default, or else the first set up that storypnt can give tools to.
pub fn chosen<'a>(models: &'a [Configured], named: Option<&str>) -> Result<&'a Configured, String> {
    if let Some(name) = named {
        return models
            .iter()
            .find(|model| model.model.name == name)
            .ok_or_else(|| format!("providers.ini sets up no model called {name}"));
    }
    let talkers = || models.iter().filter(|model| model.model.wire != Wire::Agent);
    talkers()
        .find(|model| model.default)
        .or_else(|| talkers().next())
        .ok_or_else(|| match models.is_empty() {
            true => "no model is set up: storypnt config set sets one up".to_string(),
            false => "agent programs are not talked with here: they work through storypnt mcp".to_string(),
        })
}

/// What a talk will send and to whom, and what it may cost, for the author
/// to see before anything is sent. (SAFE-003)
#[derive(Clone, Debug)]
pub struct Offer {
    pub model: Configured,
    /// What the first call is expected to take: the instructions, the
    /// tools and a message of the author's, and a short answer.
    pub first: Usage,
    /// What that costs, where the price is known, and where the price
    /// comes from.
    pub first_cost: Option<(u64, Source)>,
    /// What the whole talk is held to. A limit of 0 holds nothing: a talk
    /// with a model whose price nobody knows, or that costs nothing, is
    /// held in tokens alone.
    pub limit_tokens: u64,
    pub limit_cost: u64,
}

/// Offer a talk with `model`, held to `limit_cost` in millionths of a
/// dollar, or to the usual limit.
pub fn offer(story: &Story, model: &Configured, limit_cost: Option<u64>) -> Result<Offer, String> {
    if model.model.wire == Wire::Agent {
        return Err(format!(
            "{} is an agent program: it works on the story through storypnt mcp",
            model.model.name
        ));
    }
    // A talk asks for changes through tools: a model said to be unable to
    // use them would only answer in words. (MODEL-004)
    if let Some((false, source)) = model.model.tools() {
        let who = match source {
            Source::Author => "providers.ini says",
            _ => "its vendor says",
        };
        return Err(format!(
            "{who} {} cannot use tools, and a talk works through them: choose another model",
            model.model.name
        ));
    }
    let ratios = estimate::ratios(&model.model, &story.model_use()?);
    let stable = stable_chars();
    let first = estimate::usage(ratios, stable + MESSAGE_CHARS, stable, Cache::Writes, ANSWER_WORDS);
    let price = model.model.price();
    Ok(Offer {
        model: model.clone(),
        first,
        first_cost: price.map(|(prices, source)| (first.cost(&prices), source)),
        limit_tokens: LIMIT_TOKENS,
        // A model whose price nobody knows, or that costs nothing, is held
        // in tokens alone, as a run is.
        limit_cost: match price {
            Some((prices, _)) if prices != Prices::FREE => limit_cost.unwrap_or(LIMIT_COST),
            _ => 0,
        },
    })
}

impl Offer {
    /// The offer in lines, as the faces show it.
    pub fn lines(&self) -> Vec<String> {
        let model = &self.model.model;
        let mut lines = vec![format!("With {}: {}.", model.name, model.signature())];
        if model.is_local() {
            lines.push("It runs on this machine: nothing you say leaves it.".to_string());
        } else {
            lines.push(format!(
                "What you say goes to {}, with what the model reads of the story through its tools.",
                model.vendor
            ));
        }
        let first = counted(self.first.input + self.first.output);
        lines.push(match &self.first_cost {
            Some((_, Source::Local)) => {
                format!("The first call is expected to take {first} tokens, and costs nothing: it runs here.")
            }
            Some((cost, source)) => format!(
                "The first call is expected to take {first} tokens, {}: {}.",
                prices::money(*cost),
                source.described()
            ),
            None => format!("The first call is expected to take {first} tokens, at a price nobody has said."),
        });
        lines.push("Each call sends the whole talk again, so calls grow as the talk does.".to_string());
        lines.push(match self.limit_cost {
            0 => format!("The talk stops at {} tokens.", counted(self.limit_tokens)),
            cost => format!(
                "The talk stops at {} tokens or {}, whichever comes first.",
                counted(self.limit_tokens),
                prices::money(cost)
            ),
        });
        lines.push("What the model asks to change waits in Review.".to_string());
        lines
    }
}

/// Keep a talk as a run with no steps yet, and give back its number.
pub fn begin(story: &mut Story, offer: &Offer) -> Result<i64, String> {
    let run = story.start_run(&NewRun {
        model: &offer.model.model.name,
        model_id: &offer.model.model.id,
        actor: "",
        scope: &Scope::Talk.key(),
        limit_tokens: offer.limit_tokens as i64,
        limit_cost: offer.limit_cost as i64,
        estimate: offer.first_cost.as_ref().map_or(0, |(cost, _)| *cost as i64),
        steps: &[],
    })?;
    // A talk is a run, and may change the world and save prose, so the
    // story as it stood is kept first, to go back to. (WORLD-010)
    story.make_state_version(&format!("before run {}", run.seq))?;
    // Nothing is at work until the author says something.
    story.set_run_state(run.seq, "done", "nothing said yet")?;
    Ok(run.seq)
}

/// The answer to a tool the talk did not run, as the author stopped it.
fn not_run(call: &ToolCall) -> ToolResult {
    ToolResult {
        id: call.id.clone(),
        name: call.name.clone(),
        text: "not run: the author stopped the talk".to_string(),
        failed: true,
    }
}

/// What a turn tells the face as it goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// Words of the model's answer, as they arrive.
    Words(String),
    /// A tool the model used, in a line: which, on what, and what came of
    /// it where that matters.
    Used(String),
}

/// How a turn ended: the state the talk's run is left in, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Ended {
    /// `done`, `stopped` or `failed`.
    pub state: &'static str,
    pub note: String,
}

impl Ended {
    fn with(state: &'static str, note: impl Into<String>) -> Ended {
        Ended {
            state,
            note: note.into(),
        }
    }
}

/// One turn of the author's in a talk: what they say, and in which talk.
pub struct Turn {
    /// The story file, which the turn opens for itself.
    pub path: PathBuf,
    /// The talk's run.
    pub run: i64,
    pub model: Configured,
    /// Where this machine keeps whether agents may write to the story
    /// directly: the model is held to that as an agent is.
    pub trust: Trust,
    /// What the author says.
    pub words: String,
    /// Pulled to stop the turn. (SAFE-005)
    pub stop: Stop,
}

/// Take one turn of the author's: their words, said in the talk whose
/// turns so far `said` holds, and the model's answer, in as many calls as
/// it takes. `said` grows by everything said in the turn, however the turn
/// ends, so the next turn carries on from it. An `Err` only when the story
/// could not be read or written.
pub fn take_turn(
    turn: &Turn,
    said: &mut Vec<Said>,
    wait: Duration,
    heard: &mut dyn FnMut(Heard),
) -> Result<Ended, String> {
    let (run, model) = (turn.run, &turn.model);
    // Held until the turn ends, however it ends.
    let _held = hold::hold(&turn.path, run)?;
    let story = Story::open(&turn.path)?;
    let row = story.run_row(run)?.ok_or_else(|| format!("there is no run {run}"))?;
    if Scope::from_key(&row.scope) != Some(Scope::Talk) {
        return Err(format!("run {run} is not a talk"));
    }
    let ratios = estimate::ratios(&model.model, &story.model_use()?);
    // The model works on the story as an agent does, under the same rules.
    let mut agent = Agent::open(&turn.path, turn.trust.clone(), Powers::own_model())?;
    agent.call(&format!("{}, in a talk", model.model.name));
    story.set_run_state(run, "running", "")?;
    said.push(Said::Author(turn.words.clone()));
    let mut talker = Talker {
        story,
        agent,
        model,
        run,
        ratios,
        limit_tokens: row.limit_tokens.max(0) as u64,
        limit_cost: row.limit_cost.max(0) as u64,
        spent_tokens: (row.tokens_in + row.tokens_out).max(0) as u64,
        spent_cost: row.cost.max(0) as u64,
        cached: row.tokens_in > 0,
    };
    let ended = talker.go(said, &turn.stop, wait, heard)?;
    talker.story.set_run_state(run, ended.state, &ended.note)?;
    talker.agent.close()?;
    Ok(ended)
}

/// One turn at work.
struct Talker<'a> {
    story: Story,
    agent: Agent,
    model: &'a Configured,
    run: i64,
    ratios: Ratios,
    limit_tokens: u64,
    limit_cost: u64,
    /// What the whole talk has spent, this turn included.
    spent_tokens: u64,
    spent_cost: u64,
    /// Whether an earlier call has put the instructions and the tools in
    /// the vendor's cache.
    cached: bool,
}

impl Talker<'_> {
    fn go(
        &mut self,
        said: &mut Vec<Said>,
        stop: &Stop,
        wait: Duration,
        heard: &mut dyn FnMut(Heard),
    ) -> Result<Ended, String> {
        let (system, tools) = (system(), tools());
        for _ in 0..MOST_CALLS {
            let mut talk = Talk {
                system: system.clone(),
                said: said.clone(),
                tools: tools.clone(),
                max_output: 0,
            };
            // The limits, before anything is sent. (SAFE-004)
            let cache = if self.cached { Cache::Reads } else { Cache::Writes };
            let planned = estimate::usage(self.ratios, chars_of(&talk), stable_chars(), cache, ANSWER_WORDS);
            if let Some(over) = self.would_pass(&planned) {
                return Ok(Ended::with("stopped", over));
            }
            talk.max_output = self.room(&planned);
            let n = self.story.add_step(self.run, JOB, "", &self.model.model.name)?;
            // The key is borrowed for this call only. (SAFE-006)
            let key = match self.model.model.key.borrow() {
                Ok(key) => key,
                Err(message) => {
                    self.end(n, "failed", &message, Usage::default(), 0)?;
                    return Ok(Ended::with("failed", message));
                }
            };
            let (answer, usage, cost, limit_reached) = self.call(&talk, key.as_ref(), planned, stop, wait, heard);
            self.cached = true;
            let ended = match answer.ending {
                Ending::Finished => None,
                Ending::CutOff => Some(("failed", "cut off at the most it was allowed to write".to_string())),
                Ending::Refused(why) => Some(("failed", format!("refused: {why}"))),
                Ending::Stopped => Some(("stopped", limit_reached.unwrap_or_else(|| "you stopped it".to_string()))),
                Ending::Failed(failure) => Some(("failed", failure.message)),
            };
            if let Some((state, note)) = ended {
                self.end(n, state, &note, usage, cost)?;
                return Ok(Ended::with(state, note));
            }
            said.push(Said::Model(answer.turn));
            if answer.calls.is_empty() {
                self.end(n, "done", "answered", usage, cost)?;
                return Ok(Ended::with("done", ""));
            }
            // Every tool asked for is answered, whatever else happens, so
            // that what is said goes on making sense to the vendor. Once the
            // author stops the talk, no more of them run: the rest are
            // answered as not run. (SAFE-005)
            let results: Vec<ToolResult> = answer
                .calls
                .iter()
                .map(|call| {
                    if stop.pulled() {
                        not_run(call)
                    } else {
                        self.use_tool(call, heard)
                    }
                })
                .collect();
            let names: Vec<&str> = answer.calls.iter().map(|call| call.name.as_str()).collect();
            said.push(Said::Results(results));
            self.end(n, "done", &format!("used {}", names.join(", ")), usage, cost)?;
            self.story.set_run_state(self.run, "running", "")?;
            if stop.pulled() {
                return Ok(Ended::with("stopped", "you stopped it"));
            }
        }
        Ok(Ended::with(
            "stopped",
            format!("the model asked for tools {MOST_CALLS} times without answering: say how to go on"),
        ))
    }

    /// Why the next call, expected to take `planned`, would pass the
    /// talk's limits, if it would.
    fn would_pass(&self, planned: &Usage) -> Option<String> {
        let tokens = planned.input + planned.output;
        if self.limit_tokens > 0 && self.spent_tokens + tokens > self.limit_tokens {
            return Some(format!(
                "the next call would go over the budget: it is expected to take {} tokens, and {} of the {} are left",
                counted(tokens),
                counted(self.limit_tokens.saturating_sub(self.spent_tokens)),
                counted(self.limit_tokens)
            ));
        }
        let prices = self.model.model.price().map(|(prices, _)| prices)?;
        let cost = planned.cost(&prices);
        if self.limit_cost > 0 && self.spent_cost + cost > self.limit_cost {
            return Some(format!(
                "the next call would go over the budget: it is expected to cost {}, and {} of the {} is left",
                prices::money(cost),
                prices::money(self.limit_cost.saturating_sub(self.spent_cost)),
                prices::money(self.limit_cost)
            ));
        }
        None
    }

    /// The most the next call may write: never more than the limits leave
    /// room for, so a vendor that counts only at the end cannot write past
    /// them. (SAFE-004)
    fn room(&self, planned: &Usage) -> u64 {
        let most = self.model.model.most_output().unwrap_or(MOST_OUT).min(MOST_OUT);
        let room = match self.limit_tokens {
            0 => u64::MAX,
            limit => limit.saturating_sub(self.spent_tokens + planned.input),
        };
        let paid_room = match self.model.model.price() {
            Some((prices, _)) if self.limit_cost > 0 && prices.output > 0 => {
                let sending = Usage { output: 0, ..*planned }.cost(&prices);
                let left = self.limit_cost.saturating_sub(self.spent_cost + sending);
                // A token written costs a millionth of the output price.
                u64::try_from(u128::from(left) * 1_000_000 / u128::from(prices.output)).unwrap_or(u64::MAX)
            }
            _ => u64::MAX,
        };
        most.min(room).min(paid_room).max(1)
    }

    /// Send one call, handing its words to `heard` as they come and
    /// holding it to the talk's limits as it runs. Gives back the answer,
    /// what it used and cost, and the limit it reached, if it did.
    fn call(
        &mut self,
        talk: &Talk,
        key: Option<&provider::Key>,
        planned: Usage,
        stop: &Stop,
        wait: Duration,
        heard: &mut dyn FnMut(Heard),
    ) -> (provider::Answer, Usage, u64, Option<String>) {
        let prices = self.model.model.price().map(|(prices, _)| prices);
        let (ratios, limit_tokens, limit_cost) = (self.ratios, self.limit_tokens, self.limit_cost);
        let (spent_tokens, spent_cost) = (self.spent_tokens, self.spent_cost);
        let mut pending = String::new();
        let mut passed_on = Instant::now();
        let mut chars_written = 0usize;
        let mut limit_reached: Option<String> = None;
        let answer = provider::converse(&self.model.model, key, talk, stop, wait, &mut |text, usage| {
            pending.push_str(text);
            chars_written += text.chars().count();
            if passed_on.elapsed() >= TEXT_EVERY {
                heard(Heard::Words(std::mem::take(&mut pending)));
                passed_on = Instant::now();
            }
            // The limits again as the answer runs, from what the vendor has
            // counted so far or from the words that have come. (SAFE-004)
            let running = Usage {
                input: usage.input.max(planned.input),
                output: usage.output.max(estimate::counted(ratios, chars_written as u64 / 6)),
                cache_read: usage.cache_read,
                cache_write: usage.cache_write,
            };
            let over_tokens = limit_tokens > 0 && spent_tokens + running.input + running.output > limit_tokens;
            let over_cost =
                limit_cost > 0 && prices.is_some_and(|prices| spent_cost + running.cost(&prices) > limit_cost);
            if limit_reached.is_none() && (over_tokens || over_cost) {
                limit_reached = Some(match over_tokens {
                    true => format!("reached the budget of {} tokens", counted(limit_tokens)),
                    false => format!("reached the budget of {}", prices::money(limit_cost)),
                });
                stop.pull();
            }
        });
        if !pending.is_empty() {
            heard(Heard::Words(pending));
        }
        let usage = used(&answer, &planned, estimate::counted(ratios, chars_written as u64 / 6));
        let cost = prices.map_or(0, |prices| usage.cost(&prices));
        (answer, usage, cost, limit_reached)
    }

    /// Run the tool `call` asks for, through the agent's rules, and tell
    /// the face what it did.
    fn use_tool(&mut self, call: &ToolCall, heard: &mut dyn FnMut(Heard)) -> ToolResult {
        let outcome = match &call.arguments {
            Json::Object(_) => toolbox::call(&mut self.agent, &call.name, &call.arguments)
                .unwrap_or_else(|| Err(format!("storypnt has no tool called {}", call.name))),
            _ => Err("what was asked of the tool was not a JSON object".to_string()),
        };
        heard(Heard::Used(used_line(call, &outcome)));
        let (text, failed) = match outcome {
            Ok(text) => (text, false),
            Err(error) => (error, true),
        };
        ToolResult {
            id: call.id.clone(),
            name: call.name.clone(),
            text,
            failed,
        }
    }

    /// Record how step `n` ended, and count what it spent.
    fn end(&mut self, n: i64, state: &str, note: &str, usage: Usage, cost: u64) -> Result<(), String> {
        self.spent_tokens += usage.input + usage.output;
        self.spent_cost += cost;
        self.story.end_step(
            self.run,
            n,
            &StepEnd {
                state,
                tokens_in: usage.input as i64,
                tokens_out: usage.output as i64,
                cost: cost as i64,
                version: None,
                note,
            },
        )
    }
}

/// How much a talk sends, in characters: everything said, the model's
/// turns as their vendors keep them, and what every call begins with.
fn chars_of(talk: &Talk) -> usize {
    let said: usize = talk
        .said
        .iter()
        .map(|said| match said {
            Said::Author(text) => text.chars().count(),
            Said::Model(turn) => turn.to_string().chars().count(),
            Said::Results(results) => results.iter().map(|result| result.text.chars().count()).sum(),
        })
        .sum();
    stable_chars() + said
}

/// A tool the model used, in a line for the author: its name and what it
/// was asked about, and, where it failed or changed the story, what came
/// of it.
pub fn used_line(call: &ToolCall, outcome: &Result<String, String>) -> String {
    // What a tool is about comes first, then where in the story; the rest
    // as it falls.
    const FIRST: [&str; 4] = ["object", "scene", "kind", "at"];
    let mut fields: Vec<(&String, &Json)> = call.arguments.as_object().into_iter().flatten().collect();
    fields.sort_by_key(|(field, _)| FIRST.iter().position(|first| first == field).unwrap_or(FIRST.len()));
    let mut about: Vec<String> = Vec::new();
    for (field, value) in fields {
        match (field.as_str(), value) {
            // The prose itself, and paging, say nothing worth a line.
            ("text" | "cursor" | "limit", _) => {}
            ("changes", Json::Array(changes)) => about.push(match changes.len() {
                1 => "1 change".to_string(),
                n => format!("{n} changes"),
            }),
            (_, Json::String(text)) => about.push(text.clone()),
            (_, Json::Number(number)) => about.push(number.to_string()),
            _ => {}
        }
    }
    let mut line = match about.is_empty() {
        true => call.name.clone(),
        false => format!("{} {}", call.name, about.join(", ")),
    };
    line = crate::values::one_line(&line).chars().take(80).collect();
    let first = |text: &str| text.lines().next().unwrap_or_default().to_string();
    match outcome {
        Err(error) => line.push_str(&format!(": failed: {}", first(error))),
        Ok(text) if matches!(call.name.as_str(), "add_proposal" | "save_prose") => {
            line.push_str(&format!(": {}", first(text)));
        }
        Ok(_) => {}
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asked(name: &str, arguments: Json) -> ToolCall {
        ToolCall {
            id: "1".to_string(),
            name: name.to_string(),
            arguments,
        }
    }

    #[test]
    fn a_tool_used_is_told_in_a_line_with_what_came_of_a_change() {
        let read = asked("show", json!({"object": "Bram", "at": "The storm"}));
        assert_eq!(used_line(&read, &Ok("…".to_string())), "show Bram, The storm");
        let proposed = asked("add_proposal", json!({"changes": [{"add": "place"}, {"set": "#1"}]}));
        assert_eq!(
            used_line(
                &proposed,
                &Ok("Waiting in the author's Review: add a place.\n- …".to_string())
            ),
            "add_proposal 2 changes: Waiting in the author's Review: add a place."
        );
        let saved = asked("save_prose", json!({"scene": "Low Water", "text": "The tide…"}));
        assert_eq!(
            used_line(&saved, &Err("there is no scene called Low Water".to_string())),
            "save_prose Low Water: failed: there is no scene called Low Water"
        );
        assert_eq!(
            used_line(&asked("outline", json!({"limit": 80})), &Ok(String::new())),
            "outline"
        );
    }

    #[test]
    fn every_call_of_a_talk_begins_the_same() {
        assert_eq!(system(), system());
        assert_eq!(tools(), tools());
        let names: Vec<String> = tools().into_iter().map(|tool| tool.name).collect();
        assert!(names.contains(&"add_proposal".to_string()) && names.contains(&"show".to_string()));
    }
}
