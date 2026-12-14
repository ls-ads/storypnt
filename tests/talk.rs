//! Talking the story over with a model (GEN-008), against a stand-in
//! vendor on this machine (ENG-012): the model reads and asks for changes
//! through the tools an agent has, under the same rules; each call is a
//! step of the talk's run; the talk only grows; and it is held to its
//! limits (SAFE-004) and stops when asked to (SAFE-005).

mod common;
mod standin;

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use common::Folder;
use serde_json::{Value as Json, json};
use standin::{Piece, Reply, Standin, answer, asks_for};
use storypnt::config::{self, Configured};
use storypnt::harness::talk::{self, Ended, Heard, Turn};
use storypnt::harness::{self, Scope};
use storypnt::policy::Trust;
use storypnt::provider::{Said, Stop};
use storypnt::tools::{Standing, Story};

/// How long one read waits.
const WAIT: Duration = Duration::from_secs(5);

/// A story with Bram in it, and the stand-in as the one model set up.
struct Setting {
    story: Story,
    path: PathBuf,
    model: Configured,
    // Kept so the story's folder lasts as long as the test.
    folder: Folder,
}

impl Setting {
    /// `more` is added to the model's lines in `providers.ini`.
    fn new(standin: &Standin, more: &str) -> Setting {
        let folder = Folder::new();
        let path = folder.file("tides.storypnt");
        let mut story = Story::create(&path).unwrap();
        let character = story.world().unwrap().kind_by_key("character").unwrap().id.clone();
        story.add_object(&character, "Bram").unwrap();
        let ini = format!(
            "[local]\napi = compatible\nmodel = llama3.3\nurl = {}/v1\n{more}",
            standin.url
        );
        let model = config::models(&config::parse(&ini)).unwrap().remove(0);
        // Direct writes are on for a story with nothing set (convention
        // A20); these talks are of a model whose changes wait, so the
        // person turned them off.
        let key = storypnt::policy::StoryKey::of(&story, &path).unwrap();
        Trust::at(folder.file("state")).set_direct(&key, false).unwrap();
        Setting {
            story,
            path,
            model,
            folder,
        }
    }

    /// Begin a talk held to `limit_cost`, or the usual limit.
    fn begin(&mut self, limit_cost: Option<u64>) -> i64 {
        let offer = talk::offer(&self.story, &self.model, limit_cost).unwrap();
        talk::begin(&mut self.story, &offer).unwrap()
    }

    /// The author says `words` in talk `run`.
    fn turn(&self, run: i64, words: &str) -> Turn {
        Turn {
            path: self.path.clone(),
            run,
            model: self.model.clone(),
            // Kept in the test's folder, so no test reads this machine's own.
            trust: Trust::at(self.folder.file("state")),
            words: words.to_string(),
            stop: Stop::new(),
        }
    }
}

/// What was heard in a turn: each tool used, in a line, and the words of
/// the answers run together.
fn told(heard: &[Heard]) -> (Vec<String>, String) {
    let mut used = Vec::new();
    let mut words = String::new();
    for heard in heard {
        match heard {
            Heard::Used(line) => used.push(line.clone()),
            Heard::Words(text) => words.push_str(text),
        }
    }
    (used, words)
}

#[test]
fn a_model_in_a_talk_reads_and_asks_for_changes_that_wait_in_review() {
    let standin = Standin::start(vec![
        asks_for("show", json!({"object": "Bram"})),
        asks_for(
            "add_proposal",
            json!({"changes": [{"add": "place", "name": "The Salt Stair"}]}),
        ),
        answer(&["I proposed ", "a place for him."], "stop"),
    ]);
    let mut setting = Setting::new(&standin, "");
    let run = setting.begin(None);
    assert_eq!(setting.story.run_row(run).unwrap().unwrap().note, "nothing said yet");

    let mut said = Vec::new();
    let mut heard = Vec::new();
    let turn = setting.turn(run, "Give Bram somewhere to live.");
    let ended = talk::take_turn(&turn, &mut said, WAIT, &mut |told| heard.push(told)).unwrap();
    assert_eq!(
        ended,
        Ended {
            state: "done",
            note: String::new()
        }
    );

    let (used, words) = told(&heard);
    assert_eq!(used.len(), 2, "{used:?}");
    assert_eq!(used[0], "show Bram");
    assert!(used[1].starts_with("add_proposal 1 change: "), "{}", used[1]);
    assert_eq!(words, "I proposed a place for him.");

    // Everything said, the author's words first, kept for the next turn.
    assert_eq!(said.len(), 6, "{said:#?}");
    assert_eq!(said[0], Said::Author("Give Bram somewhere to live.".to_string()));
    assert!(matches!(&said[2], Said::Results(results) if results[0].text.contains("Bram")));

    // The change waits in Review, asked for by the model in the talk, and
    // nothing in the story has changed.
    let proposals = setting.story.proposals().unwrap();
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].who, "local, in a talk");
    assert_eq!(proposals[0].standing, Standing::Waiting);
    assert!(setting.story.world().unwrap().called("The Salt Stair").is_empty());

    // Each call is a step of the talk's run, with what it did and spent.
    let steps = setting.story.run_steps(run).unwrap();
    let notes: Vec<&str> = steps.iter().map(|step| step.note.as_str()).collect();
    assert_eq!(notes, ["used show", "used add_proposal", "answered"]);
    assert!(steps.iter().all(|step| step.job == talk::JOB && step.state == "done"));
    assert!(
        steps
            .iter()
            .all(|step| step.tokens_in == 1_200 && step.tokens_out == 300)
    );
    let row = setting.story.run_row(run).unwrap().unwrap();
    assert_eq!((row.state.as_str(), row.tokens_in), ("done", 3_600));
}

#[test]
fn a_talk_only_grows_from_call_to_call_and_from_turn_to_turn() {
    let standin = Standin::start(vec![
        asks_for("show", json!({"object": "Bram"})),
        answer(&["He keeps the ferry."], "stop"),
        answer(&["Yes."], "stop"),
    ]);
    let mut setting = Setting::new(&standin, "");
    let run = setting.begin(None);
    let mut said = Vec::new();
    for words in ["Who is Bram?", "Is that all?"] {
        let ended = talk::take_turn(&setting.turn(run, words), &mut said, WAIT, &mut |_| {}).unwrap();
        assert_eq!(ended.state, "done", "{}", ended.note);
    }
    let bodies: Vec<Json> = standin.requests().iter().map(|seen| seen.json()).collect();
    assert_eq!(bodies.len(), 3);
    // Each call sends everything the one before it did, unchanged, and
    // more after it: the instructions and the tools never change.
    for pair in bodies.windows(2) {
        let before = pair[0]["messages"].as_array().unwrap();
        let after = pair[1]["messages"].as_array().unwrap();
        assert!(after.len() > before.len());
        assert_eq!(&after[..before.len()], &before[..], "a talk only grows");
        assert_eq!(pair[0]["tools"], pair[1]["tools"]);
    }
    let last = bodies[2]["messages"].as_array().unwrap();
    assert_eq!(
        last.last().unwrap(),
        &json!({"role": "user", "content": "Is that all?"})
    );
    // The tools a talk offers are an agent's over MCP.
    let tools: Vec<&str> = bodies[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect();
    assert!(
        tools.contains(&"add_proposal") && tools.contains(&"save_prose"),
        "{tools:?}"
    );
}

#[test]
fn a_call_that_would_pass_the_limit_is_not_sent() {
    let standin = Standin::start(vec![answer(&["Hello."], "stop")]);
    // $3 and $15 a million tokens, so the first call costs more than the
    // tenth of a cent the talk is held to.
    let mut setting = Setting::new(&standin, "price_in = 3\nprice_out = 15\n");
    let run = setting.begin(Some(1_000));
    let mut said = Vec::new();
    let ended = talk::take_turn(&setting.turn(run, "Hello?"), &mut said, WAIT, &mut |_| {}).unwrap();
    assert_eq!(ended.state, "stopped");
    assert!(
        ended.note.starts_with("the next call would go over the budget"),
        "{}",
        ended.note
    );
    assert!(standin.requests().is_empty(), "nothing was sent");
    assert!(setting.story.run_steps(run).unwrap().is_empty());
    assert_eq!(setting.story.run_row(run).unwrap().unwrap().state, "stopped");
}

#[test]
fn stopping_a_turn_ends_its_call_at_once_and_keeps_what_was_said() {
    let standin = Standin::start(vec![Reply::Stream(vec![Piece::Silent])]);
    let mut setting = Setting::new(&standin, "");
    let run = setting.begin(None);
    let turn = setting.turn(run, "Hello?");
    let stop = turn.stop.clone();
    let puller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        stop.pull();
        Instant::now()
    });
    let mut said = Vec::new();
    let ended = talk::take_turn(&turn, &mut said, WAIT, &mut |_| {}).unwrap();
    let pulled = puller.join().unwrap();
    assert!(
        pulled.elapsed() < Duration::from_secs(1),
        "the call ended within a second"
    );
    assert_eq!(
        ended,
        Ended {
            state: "stopped",
            note: "you stopped it".to_string()
        }
    );
    // The author's words stay said; the model's unfinished turn is not.
    assert_eq!(said, [Said::Author("Hello?".to_string())]);
    let steps = setting.story.run_steps(run).unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].state, "stopped");
}

#[test]
fn a_model_that_only_asks_for_tools_is_stopped_after_sixteen_calls() {
    let standin = Standin::start(vec![asks_for("outline", json!({}))]);
    let mut setting = Setting::new(&standin, "");
    let run = setting.begin(None);
    let mut said = Vec::new();
    let ended = talk::take_turn(&setting.turn(run, "Tell me."), &mut said, WAIT, &mut |_| {}).unwrap();
    assert_eq!(ended.state, "stopped");
    assert!(ended.note.contains("16 times"), "{}", ended.note);
    assert_eq!(standin.requests().len(), talk::MOST_CALLS);
    assert_eq!(setting.story.run_steps(run).unwrap().len(), talk::MOST_CALLS);
}

#[test]
fn a_tool_asked_for_wrongly_is_answered_with_why_and_the_talk_goes_on() {
    let standin = Standin::start(vec![
        asks_for("show", json!({"object": "Brma"})),
        asks_for("unheard_of", json!({})),
        answer(&["Sorry."], "stop"),
    ]);
    let mut setting = Setting::new(&standin, "");
    let run = setting.begin(None);
    let mut said = Vec::new();
    let mut heard = Vec::new();
    let turn = setting.turn(run, "Who is Brma?");
    let ended = talk::take_turn(&turn, &mut said, WAIT, &mut |told| heard.push(told)).unwrap();
    assert_eq!(ended.state, "done");
    let (used, _) = told(&heard);
    assert!(used[0].starts_with("show Brma: failed: "), "{}", used[0]);
    assert_eq!(used[1], "unheard_of: failed: storypnt has no tool called unheard_of");
    let bodies: Vec<Json> = standin.requests().iter().map(|seen| seen.json()).collect();
    let answered = &bodies[2]["messages"].as_array().unwrap()[5];
    assert_eq!(answered["role"], "tool");
    assert_eq!(answered["content"], "storypnt has no tool called unheard_of");
}

/// A model its vendor says cannot use tools is offered no talk; one the
/// vendor says nothing of is offered one. (MODEL-004)
#[test]
fn a_model_its_vendor_says_has_no_tools_is_offered_no_talk() {
    let standin = Standin::start(Vec::new());
    let setting = Setting::new(&standin, "");
    let mut model = setting.model.clone();
    model.model.said.tools = Some(false);
    let refused = talk::offer(&setting.story, &model, None).unwrap_err();
    assert!(refused.contains("cannot use tools"), "{refused}");
    model.model.said.tools = None;
    assert!(talk::offer(&setting.story, &model, None).is_ok());

    // The author's own word comes before the vendor's.
    model.model.said.tools = Some(true);
    model.model.tools = Some(false);
    let refused = talk::offer(&setting.story, &model, None).unwrap_err();
    assert!(refused.starts_with("providers.ini says"), "{refused}");
    // `tools = no` in providers.ini is read so.
    let ini = "[plain]\napi = compatible\nmodel = m\nurl = http://localhost:1/v1\ntools = No\n";
    let read = config::models(&config::parse(ini)).unwrap().remove(0);
    assert_eq!(read.model.tools, Some(false));
    let wrong = config::models(&config::parse(&ini.replace("No", "maybe"))).unwrap_err();
    assert!(wrong.contains("tools is yes or no"), "{wrong}");
}

/// Where neither the author nor the vendor says, storypnt's table does,
/// for the models it lists. (MODEL-004)
#[test]
fn a_listed_model_can_use_tools_by_storypnts_table() {
    let ini = "[opus]\napi = anthropic\nmodel = claude-opus-5-5\n";
    let opus = config::models(&config::parse(ini)).unwrap().remove(0);
    let (can, source) = opus.model.tools().unwrap();
    assert!(can);
    assert_eq!(source, storypnt::provider::prices::Source::Table);
    let unknown = config::models(&config::parse(&ini.replace("claude-opus-5-5", "someone-else"))).unwrap();
    assert_eq!(unknown[0].model.tools(), None);
}

#[test]
fn an_agent_program_is_offered_no_talk_and_a_talk_is_not_carried_on() {
    let standin = Standin::start(Vec::new());
    let mut setting = Setting::new(&standin, "");
    let ini = "[sub]\napi = agent\ncommand = claude-agent-acp\n";
    let program = config::models(&config::parse(ini)).unwrap().remove(0);
    let refused = talk::offer(&setting.story, &program, None).unwrap_err();
    assert!(refused.contains("storypnt mcp"), "{refused}");
    // Nor is one chosen when none is named.
    let chosen = talk::chosen(std::slice::from_ref(&program), None).unwrap_err();
    assert!(chosen.contains("storypnt mcp"), "{chosen}");

    let run = setting.begin(None);
    let row = setting.story.run_row(run).unwrap().unwrap();
    assert_eq!(Scope::from_key(&row.scope), Some(Scope::Talk));
    let models = vec![setting.model.clone()];
    let refused = harness::plan_resume(&mut setting.story, &row, &models).unwrap_err();
    assert!(refused.contains("is a talk"), "{refused}");
}

/// A talk keeps the story as it stood before it, as every run does, to go
/// back to: a talk is a run of its own. (WORLD-010)
#[test]
fn a_talk_first_keeps_a_state_version_as_every_run_does() {
    // docs/models.md: "Every run first makes a state version of the story,
    // named `before run 3`", and a talk "is a run of its own". (WORLD-010)
    let standin = Standin::start(vec![
        asks_for(
            "add_proposal",
            json!({"changes": [{"add": "place", "name": "The Salt Stair"}]}),
        ),
        answer(&["Proposed."], "stop"),
    ]);
    let mut setting = Setting::new(&standin, "");
    let run = setting.begin(None);
    let mut said = Vec::new();
    let ended = talk::take_turn(&setting.turn(run, "Give Bram a home."), &mut said, WAIT, &mut |_| {}).unwrap();
    assert_eq!(ended.state, "done", "{}", ended.note);
    let states = setting.story.state_versions().unwrap();
    assert!(
        states.iter().any(|state| state.label == format!("before run {run}")),
        "no state version was kept before the talk: {:?}",
        states.iter().map(|state| &state.label).collect::<Vec<_>>()
    );
}

/// An answer with no words and no tools is not said back to a Chat
/// Completions vendor, which takes such a message as wrong and would
/// refuse every later call of the talk. (GEN-008)
#[test]
fn an_empty_answer_is_not_said_back_as_an_assistant_message_with_nothing_in_it() {
    // Chat Completions takes an assistant message's content as required
    // unless it asks for tools: a message with neither is refused, and a
    // talk only grows, so every later call of the talk would be refused.
    let standin = Standin::start(vec![answer(&[], "stop"), answer(&["Yes."], "stop")]);
    let mut setting = Setting::new(&standin, "");
    let run = setting.begin(None);
    let mut said = Vec::new();
    for words in ["Anything to add?", "And now?"] {
        let ended = talk::take_turn(&setting.turn(run, words), &mut said, WAIT, &mut |_| {}).unwrap();
        assert_eq!(ended.state, "done", "{}", ended.note);
    }
    let bodies: Vec<Json> = standin.requests().iter().map(|seen| seen.json()).collect();
    assert_eq!(bodies.len(), 2);
    for message in bodies[1]["messages"].as_array().unwrap() {
        if message["role"] == "assistant" {
            assert!(
                message["content"].is_string() || message.get("tool_calls").is_some(),
                "an assistant message with no content and no tool calls was sent: {message}"
            );
        }
    }
}

/// An answer in the Chat Completions format that asks for two tools at
/// once.
fn asks_for_two(first: (&str, Json), second: (&str, Json)) -> Reply {
    let chunk = |delta: Json, finish: Option<&str>| {
        standin::data(
            &json!({"id": "c1", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]}).to_string(),
        )
    };
    let call = |index: usize, (tool, arguments): (&str, Json)| {
        json!({"index": index, "id": format!("call_{tool}"), "type": "function",
            "function": {"name": tool, "arguments": arguments.to_string()}})
    };
    Reply::Stream(vec![
        chunk(json!({"role": "assistant", "content": ""}), None),
        chunk(json!({"tool_calls": [call(0, first)]}), None),
        chunk(json!({"tool_calls": [call(1, second)]}), None),
        chunk(json!({}), Some("tool_calls")),
        standin::data(r#"{"id":"c1","choices":[],"usage":{"prompt_tokens":1200,"completion_tokens":300}}"#),
        standin::data("[DONE]"),
    ])
}

/// Ctrl-c while the tools of an answer run carries out no more of them:
/// the change asked for after the first tool is not made. (SAFE-005)
#[test]
fn ctrl_c_while_the_tools_run_carries_out_no_more_of_them() {
    // keys.md: Ctrl-c stops "the model answering in a talk ... nothing of
    // the answer it was writing is kept". The author presses it as the
    // first tool's line shows; the change asked for next must not be made.
    let standin = Standin::start(vec![
        asks_for_two(
            ("show", json!({"object": "Bram"})),
            (
                "add_proposal",
                json!({"changes": [{"add": "place", "name": "The Salt Stair"}]}),
            ),
        ),
        answer(&["Done."], "stop"),
    ]);
    let mut setting = Setting::new(&standin, "");
    let run = setting.begin(None);
    let turn = setting.turn(run, "Give Bram a home.");
    let stop = turn.stop.clone();
    let mut said = Vec::new();
    let ended = talk::take_turn(&turn, &mut said, WAIT, &mut |heard| {
        if matches!(heard, Heard::Used(_)) {
            stop.pull();
        }
    })
    .unwrap();
    assert_eq!(ended.state, "stopped", "{}", ended.note);
    let proposals = setting.story.proposals().unwrap();
    assert!(
        proposals.is_empty(),
        "a change was asked for in the author's Review after Ctrl-c: {:?}",
        proposals.iter().map(|proposal| &proposal.label).collect::<Vec<_>>()
    );
}
