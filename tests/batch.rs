//! Runs that send steps in a vendor's batch, against a stand-in for it: what
//! goes in the batch, at what rate, how its answers are kept, how a run
//! left waiting on one carries on from it, and how one left for a new run
//! is cancelled. No test reaches a vendor. (MODEL-011, ENG-012)

mod common;
mod standin;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::Folder;
use serde_json::json;
use standin::{Reply, Standin, event};
use storypnt::config::{self, Configured};
use storypnt::harness::{self, Asked, Batches, Report};
use storypnt::model::Id;
use storypnt::provider::batch;
use storypnt::provider::{KeySource, Stop, WAIT};
use storypnt::tools::Story;

/// A story of three scenes, one to each event.
fn story(folder: &Folder) -> (PathBuf, Vec<Id>) {
    let path = folder.file("tides.storypnt");
    let mut story = Story::create(&path).unwrap();
    let events = ["The storm", "The ferry", "The harbour"]
        .iter()
        .map(|summary| story.add_event_near(None, true, summary).unwrap())
        .collect();
    story.close().unwrap();
    (path, events)
}

/// `[claude]`, an Anthropic model at the stand-in, needing no key there.
fn claude(standin: &Standin) -> Vec<Configured> {
    let ini = format!(
        "[claude]\napi = anthropic\nmodel = claude-opus-5-5\nurl = {}\n",
        standin.url
    );
    let mut models = config::models(&config::parse(&ini)).unwrap();
    models[0].model.key = KeySource::None;
    models
}

/// An answer streamed as Anthropic streams one, for the steps asked one
/// by one.
fn streamed(text: &str) -> Reply {
    let delta = json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}});
    Reply::Stream(vec![
        event(
            "message_start",
            r#"{"type":"message_start","message":{"id":"msg_1","type":"message","role":"assistant","content":[],"stop_reason":null,"usage":{"input_tokens":900,"output_tokens":1}}}"#,
        ),
        event(
            "content_block_start",
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        ),
        event("content_block_delta", &delta.to_string()),
        event("content_block_stop", r#"{"type":"content_block_stop","index":0}"#),
        event(
            "message_delta",
            r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":400}}"#,
        ),
        event("message_stop", r#"{"type":"message_stop"}"#),
    ])
}

/// One line of a batch's results: the ask's id and what it wrote.
fn succeeded(id: &str, text: &str) -> serde_json::Value {
    json!({ "custom_id": id, "result": { "type": "succeeded", "message": {
        "content": [{ "type": "text", "text": text }], "stop_reason": "end_turn",
        "usage": { "input_tokens": 900, "output_tokens": 400 } } } })
}

fn whole(json: serde_json::Value) -> Reply {
    Reply::Whole(200, json.to_string())
}

/// The batch service with batch `msgbatch_1` still at work.
fn at_work() -> Vec<(&'static str, Reply)> {
    vec![
        (
            "POST /v1/messages/batches/msgbatch_1/cancel",
            whole(json!({ "id": "msgbatch_1" })),
        ),
        (
            "POST /v1/messages/batches",
            whole(json!({ "id": "msgbatch_1", "processing_status": "in_progress" })),
        ),
        (
            "GET /v1/messages/batches/msgbatch_1",
            whole(json!({ "id": "msgbatch_1", "processing_status": "in_progress",
                "request_counts": { "processing": 1, "succeeded": 0, "errored": 0, "canceled": 0, "expired": 0 } })),
        ),
        ("POST /v1/messages", streamed("The tide turned. Nobody came.")),
    ]
}

/// The batch service with batch `msgbatch_1` ended, its results `lines`.
fn ended(lines: &[serde_json::Value]) -> Vec<(&'static str, Reply)> {
    let jsonl: String = lines.iter().map(|line| format!("{line}\n")).collect();
    vec![
        (
            "POST /v1/messages/batches",
            whole(json!({ "id": "msgbatch_1", "processing_status": "in_progress" })),
        ),
        (
            "GET /v1/messages/batches/msgbatch_1",
            whole(json!({ "id": "msgbatch_1", "processing_status": "ended",
                "request_counts": { "processing": 0, "succeeded": 1, "errored": 0, "canceled": 0, "expired": 0 },
                "results_url": "{url}/results/msgbatch_1" })),
        ),
        ("GET /results/msgbatch_1", Reply::Whole(200, jsonl)),
        ("POST /v1/messages", streamed("The tide turned. Nobody came.")),
    ]
}

fn asked_to_batch(new: bool) -> Asked {
    Asked {
        no_extract: true,
        no_check: true,
        batch: true,
        new,
        ..Asked::default()
    }
}

/// Plan, start and work a run as asked, gathering what the worker says.
fn run(path: &Path, asked: &Asked, models: &[Configured], batches: Batches) -> Vec<Report> {
    let mut story = Story::open(path).unwrap();
    let plan = harness::plan_asked(&mut story, path, asked, models).unwrap();
    let run = harness::start(&mut story, &plan).unwrap();
    story.close().unwrap();
    let mut reports = Vec::new();
    harness::work_with(path, run, models, (&Stop::new(), WAIT, batches), &mut |report| {
        reports.push(report)
    })
    .unwrap();
    reports
}

fn done(reports: &[Report]) -> (String, String) {
    match reports.last() {
        Some(Report::Done { state, note, .. }) => (state.clone(), note.clone()),
        other => panic!("the run did not end: {other:?}"),
    }
}

fn posted_batches(standin: &Standin) -> Vec<serde_json::Value> {
    standin
        .requests()
        .iter()
        .filter(|seen| seen.method == "POST" && seen.path == "/v1/messages/batches")
        .map(|seen| seen.json())
        .collect()
}

#[test]
fn what_needs_no_other_steps_writing_goes_in_a_batch_at_half_the_price() {
    let folder = Folder::new();
    let (path, _) = story(&folder);
    let (standin, _routes) = Standin::routed(at_work());
    let models = claude(&standin);
    let mut story = Story::open(&path).unwrap();

    let one_by_one = harness::plan_asked(&mut story, &path, &asked_to_batch(false).not_batched(), &models).unwrap();
    let batched = harness::plan_asked(&mut story, &path, &asked_to_batch(false), &models).unwrap();
    // The first scene needs nothing the run writes; each after it needs
    // the scene before it as the run will have written it.
    let flags: Vec<bool> = batched.steps.iter().map(|step| step.batched).collect();
    assert_eq!(flags, [true, false, false]);
    assert_eq!(
        batched.in_order,
        ["2 steps need what others write, so they run after the batch"]
    );
    let full = one_by_one.steps[0].cost.unwrap();
    assert!(full > 0);
    assert_eq!(batched.steps[0].cost, Some(batch::at_rate(full)));
    assert_eq!(batched.steps[1].cost, one_by_one.steps[1].cost);

    let words = harness::summary(&batched, &models).join("\n");
    assert!(
        words.contains("In a batch: 1 step, at the batch rate of half the price, answered within a day."),
        "{words}"
    );
    assert!(harness::step_line(1, &batched.steps[0]).contains("with claude, in a batch:"));
    let told = harness::plan_json(&batched, false);
    assert_eq!(
        (told["batched"].clone(), told["steps"][0]["batched"].clone()),
        (json!(1), json!(true))
    );
}

#[test]
fn a_model_with_no_batch_service_runs_its_steps_one_by_one_and_the_plan_says_so() {
    let folder = Folder::new();
    let (path, _) = story(&folder);
    let standin = Standin::start(vec![]);
    let ini = format!(
        "[local]\napi = compatible\nmodel = llama3.3\nurl = {}/v1\n",
        standin.url
    );
    let models = config::models(&config::parse(&ini)).unwrap();
    let mut story = Story::open(&path).unwrap();
    let plan = harness::plan_asked(&mut story, &path, &asked_to_batch(false), &models).unwrap();
    assert_eq!(plan.batched(), 0);
    assert_eq!(
        plan.in_order,
        ["local has no batch service storypnt can use, so its steps run one by one"]
    );
}

#[test]
fn a_batchs_answers_are_kept_as_the_steps_own_and_the_rest_run_after() {
    let folder = Folder::new();
    let (path, events) = story(&folder);
    let (standin, _routes) = Standin::routed(ended(&[succeeded("step-1", "The storm broke at dawn.")]));
    let models = claude(&standin);
    let reports = run(&path, &asked_to_batch(false), &models, Batches::Wait);
    assert_eq!(done(&reports).0, "done");
    assert!(
        reports
            .iter()
            .any(|report| matches!(report, Report::Batch { id, done: 0, of: 1, .. } if id == "msgbatch_1"))
    );

    // One batch, of the one step, sent as a call is but whole.
    let sent = posted_batches(&standin);
    assert_eq!(sent.len(), 1);
    let requests = sent[0]["requests"].as_array().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["custom_id"], "step-1");
    assert_eq!(requests[0]["params"]["model"], "claude-opus-5-5");
    assert!(requests[0]["params"].get("stream").is_none());

    let mut story = Story::open(&path).unwrap();
    let (_, text) = story.prose(&events[0]).unwrap().unwrap();
    assert_eq!(text.trim(), "The storm broke at dawn.");
    let (_, after) = story.prose(&events[1]).unwrap().unwrap();
    assert!(after.contains("The tide turned."));
    let run = story.runs().unwrap()[0].seq;
    let steps = story.run_steps(run).unwrap();
    let batches: Vec<Option<&str>> = steps.iter().map(|step| step.batch.as_deref()).collect();
    assert_eq!(batches, [Some("msgbatch_1"), None, None]);
    assert!(steps.iter().all(|step| step.state == "done"));
    // At the batch rate: half what the same tokens cost one by one.
    let model = &models[0].model;
    let (prices, _) = model.price().unwrap();
    let usage = storypnt::provider::Usage {
        input: 900,
        output: 400,
        ..Default::default()
    };
    assert_eq!(steps[0].cost as u64, batch::at_rate(usage.cost(&prices)));
    assert_eq!(steps[1].cost as u64, usage.cost(&prices));
}

#[test]
fn an_ask_the_batch_did_not_do_fails_by_itself_and_the_run_goes_on() {
    let folder = Folder::new();
    let (path, _) = story(&folder);
    let failed = json!({ "custom_id": "step-1", "result": { "type": "errored", "error": { "type": "error",
        "error": { "type": "invalid_request_error", "message": "prompt is too long" } } } });
    let (standin, _routes) = Standin::routed(ended(&[failed]));
    let models = claude(&standin);
    let reports = run(&path, &asked_to_batch(false), &models, Batches::Wait);
    assert_eq!(
        done(&reports),
        ("done".to_string(), "1 step did not finish; draft 1 made".to_string())
    );
    let story = Story::open(&path).unwrap();
    let steps = story.run_steps(story.runs().unwrap()[0].seq).unwrap();
    assert_eq!(steps[0].state, "failed");
    assert_eq!(steps[0].batch.as_deref(), Some("msgbatch_1"));
    assert!(steps[0].note.contains("in batch msgbatch_1"), "{}", steps[0].note);
    assert!(steps[0].note.contains("prompt is too long"), "{}", steps[0].note);
    assert_eq!(steps[0].cost, 0);
    assert!(steps[1..].iter().all(|step| step.state == "done"));
}

#[test]
fn a_run_left_while_its_batch_is_at_work_carries_on_from_the_batch() {
    let folder = Folder::new();
    let (path, events) = story(&folder);
    let (standin, routes) = Standin::routed(at_work());
    let models = claude(&standin);
    let reports = run(&path, &asked_to_batch(false), &models, Batches::Leave);
    let (state, note) = done(&reports);
    assert_eq!(state, "stopped");
    assert!(note.contains("batch msgbatch_1 is at work at Anthropic"), "{note}");

    // status says what waits at the vendor.
    let mut story = Story::open(&path).unwrap();
    let glance = story.at_a_glance().unwrap();
    assert_eq!(glance.batches, [(1, "msgbatch_1".to_string(), "claude".to_string(), 1)]);
    let (text, told) = glance.told(false);
    assert!(
        text.contains("Batch msgbatch_1 at claude holds 1 step of run 1."),
        "{text}"
    );
    assert_eq!(told["batches"][0]["batch"], "msgbatch_1");
    story.close().unwrap();

    // Carried on once the batch has ended: nothing is sent again.
    standin.reroute(&routes, ended(&[succeeded("step-1", "The storm broke at dawn.")]));
    let reports = run(&path, &Asked::default(), &models, Batches::Wait);
    assert_eq!(done(&reports).0, "done");
    assert_eq!(posted_batches(&standin).len(), 1);
    let mut story = Story::open(&path).unwrap();
    let (_, text) = story.prose(&events[0]).unwrap().unwrap();
    assert_eq!(text.trim(), "The storm broke at dawn.");
    assert_eq!(story.runs().unwrap().len(), 1);
}

#[test]
fn a_run_left_for_a_new_one_has_its_batch_cancelled_at_the_vendor() {
    let folder = Folder::new();
    let (path, _) = story(&folder);
    let (standin, _routes) = Standin::routed(at_work());
    let models = claude(&standin);
    run(&path, &asked_to_batch(false), &models, Batches::Leave);
    run(&path, &asked_to_batch(true), &models, Batches::Leave);
    let cancelled: Vec<String> = standin
        .requests()
        .iter()
        .filter(|seen| seen.path.ends_with("/cancel"))
        .map(|seen| format!("{} {}", seen.method, seen.path))
        .collect();
    assert_eq!(cancelled, ["POST /v1/messages/batches/msgbatch_1/cancel"]);
    let story = Story::open(&path).unwrap();
    let left = story.run_steps(1).unwrap();
    assert_eq!(left[0].batch, None, "the left run's step no longer waits on the batch");
}

#[test]
fn openai_takes_its_batch_as_an_uploaded_file_and_answers_in_another() {
    let output = json!({ "custom_id": "step-1", "response": { "status_code": 200, "body": {
        "status": "completed", "output": [{ "type": "message", "content": [{ "type": "output_text", "text": "Held." }] }],
        "usage": { "input_tokens": 50, "output_tokens": 5 } } } });
    let (standin, _routes) = Standin::routed(vec![
        ("POST /v1/files", whole(json!({ "id": "file-in" }))),
        (
            "POST /v1/batches",
            whole(json!({ "id": "batch_1", "status": "validating" })),
        ),
        (
            "GET /v1/batches/batch_1",
            whole(json!({ "id": "batch_1", "status": "completed", "output_file_id": "file-out" })),
        ),
        (
            "GET /v1/files/file-out/content",
            Reply::Whole(200, format!("{output}\n")),
        ),
    ]);
    let ini = format!("[gpt]\napi = openai\nmodel = gpt-5\nurl = {}/v1\n", standin.url);
    let mut models = config::models(&config::parse(&ini)).unwrap();
    models[0].model.key = KeySource::None;
    let model = &models[0].model;
    let items = [batch::Item {
        id: "step-1".to_string(),
        ask: storypnt::provider::Ask {
            stable: "Write the scene.".to_string(),
            varying: "The ferry.".to_string(),
            max_output: 4_000,
        },
    }];
    let id = batch::submit(model, None, &items, WAIT).unwrap();
    assert_eq!(id, "batch_1");
    let requests = standin.requests();
    let upload = &requests[0];
    assert!(
        upload
            .header("content-type")
            .unwrap()
            .starts_with("multipart/form-data; boundary=")
    );
    assert!(
        upload.body.contains("name=\"purpose\"\r\n\r\nbatch\r\n"),
        "{}",
        upload.body
    );
    let line = upload.body.lines().find(|line| line.starts_with('{')).unwrap();
    let line: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(
        (line["custom_id"].clone(), line["url"].clone()),
        (json!("step-1"), json!("/v1/responses"))
    );
    assert!(line["body"].get("stream").is_none());
    assert_eq!(requests[1].json()["input_file_id"], "file-in");

    match batch::poll(model, None, &id, WAIT).unwrap() {
        batch::Polled::Ended(answers) => {
            assert_eq!(answers.len(), 1);
            assert_eq!((answers[0].0.as_str(), answers[0].1.text.as_str()), ("step-1", "Held."));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn plan_with_batch_on_the_command_line_says_what_goes_in_the_batch() {
    let folder = Folder::new();
    let (path, _) = story(&folder);
    let (standin, _routes) = Standin::routed(at_work());
    let config = folder.path().join("storypnt");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("providers.ini"),
        format!(
            "[claude]\napi = anthropic\nmodel = claude-opus-5-5\nurl = {}\nkey_env = STORYPNT_BATCH_TEST_KEY\n",
            standin.url
        ),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .args(["plan"])
        .arg(&path)
        .args(["--batch", "--no-extract", "--no-check"])
        .env("APPDATA", folder.path())
        .env("XDG_CONFIG_HOME", folder.path())
        .env("STORYPNT_BATCH_TEST_KEY", "not-a-real-key")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr).to_string() + &String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("In a batch: 1 step"), "{said}");
    assert!(
        said.contains("2 steps need what others write, so they run after the batch."),
        "{said}"
    );
    assert!(said.contains("\"The storm\" with claude, in a batch:"), "{said}");
    // Planning asks nothing of the vendor.
    assert!(standin.requests().is_empty());
}

trait NotBatched {
    fn not_batched(self) -> Asked;
}

impl NotBatched for Asked {
    fn not_batched(self) -> Asked {
        Asked { batch: false, ..self }
    }
}

/// What a run spends counts against an agent's budget even while its
/// batch is still out and unbilled: a run stopped on one is charged what
/// its plan expected, so starting run after run cannot spend past the
/// budget; carried on to its end, the charge settles at what was spent.
/// (SAFE-015, MODEL-011)
#[test]
fn a_batch_still_out_is_charged_its_estimate_until_it_ends() {
    use storypnt::policy::{Agent, Power, Powers, StoryKey, Trust};
    let folder = Folder::new();
    let (path, _) = story(&folder);
    let (standin, routes) = Standin::routed(at_work());
    let models = claude(&standin);
    let story = Story::open(&path).unwrap();
    let key = StoryKey::of(&story, &path).unwrap();
    drop(story);
    let own = folder.file("own");
    Trust::at(own.clone()).set(&key, &[Power::Spend]).unwrap();
    let powers = Powers {
        spend: Some(50_000_000),
        spend_tokens: Some(10_000_000),
        ..Powers::default()
    };
    let mut agent = Agent::open(&path, Trust::at(own), powers).unwrap();

    let plan = agent.plan_asked(&asked_to_batch(false), &models).unwrap();
    let expected = (plan.cost().unwrap(), plan.tokens());
    assert!(expected.0 > 0 && expected.1 > 0, "{expected:?}");
    let stopped = agent.run_plan(&plan, &models).unwrap();
    assert_eq!(stopped.state, "stopped", "{}", stopped.note);
    let (cost, tokens) = agent.spent();
    assert!(cost >= expected.0, "charged {cost}, expected {}", expected.0);
    assert!(tokens >= expected.1, "charged {tokens} tokens, expected {}", expected.1);

    // Carried on once the batch has ended, it is charged what it spent.
    standin.reroute(&routes, ended(&[succeeded("step-1", "The storm broke at dawn.")]));
    let plan = agent.plan_asked(&Asked::default(), &models).unwrap();
    let finished = agent.run_plan(&plan, &models).unwrap();
    assert_eq!(finished.state, "done", "{}", finished.note);
    let story = Story::open(&path).unwrap();
    let row = story.runs().unwrap().pop().unwrap();
    let recorded = (row.cost as u64, (row.tokens_in + row.tokens_out) as u64);
    drop(story);
    assert_eq!(agent.spent(), recorded);
}
