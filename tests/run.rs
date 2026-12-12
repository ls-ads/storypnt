//! `storypnt run`, run as a person or a script would run it, against a
//! stand-in vendor on this machine, never a vendor's own model (ENG-012).
//! (GEN-001, GEN-004, GEN-005, GEN-006, GEN-010, SAFE-002, SAFE-003,
//! SAFE-004, MODEL-006, MODEL-007, CHECK-008, TEXT-003, TEXT-008, WORLD-010)
//!
//! Most tests here are of the writing, and leave out the readings that
//! follow it; the readings have tests of their own at the end.

mod common;
mod standin;

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::Folder;
use standin::{Piece, Reply, Standin, answer, data};
use storypnt::model::{Id, Side, Value};
use storypnt::tools::Story;

/// A story of `events`, each told in a scene of its own, and a home for
/// `providers.ini` with one model on the stand-in.
struct Bench {
    folder: Folder,
    story: PathBuf,
    events: Vec<Id>,
}

impl Bench {
    fn new(events: &[&str], standin: &Standin, settings: &str) -> Bench {
        let folder = Folder::new();
        let story = folder.file("tides.storypnt");
        let mut made = Story::create(&story).unwrap();
        let events = events
            .iter()
            .map(|summary| made.add_event_near(None, true, summary).unwrap())
            .collect();
        made.close().unwrap();
        let config = folder.path().join("storypnt");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("providers.ini"),
            format!(
                "[local]\napi = compatible\nmodel = llama3.3\nurl = {}/v1\n{settings}",
                standin.url
            ),
        )
        .unwrap();
        Bench { folder, story, events }
    }

    fn command(&self, args: &[&str]) -> Command {
        self.command_as("run", args)
    }

    /// `storypnt run`, or `plan`, on the bench's story.
    fn command_as(&self, verb: &str, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_storypnt"));
        command
            .arg(verb)
            .arg(&self.story)
            .args(args)
            .env("APPDATA", self.folder.path())
            .env("XDG_CONFIG_HOME", self.folder.path())
            .stdin(Stdio::null());
        // The stand-in is on this machine: no proxy may stand between.
        for proxy in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ] {
            command.env_remove(proxy);
        }
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("storypnt should start")
    }

    fn plan(&self, args: &[&str]) -> Output {
        self.command_as("plan", args).output().expect("storypnt should start")
    }

    /// `run` for a run that only writes, with no readings after.
    fn draft(&self, args: &[&str]) -> Output {
        let mut args = args.to_vec();
        args.extend(ALONE);
        self.run(&args)
    }

    fn open(&self) -> Story {
        Story::open(&self.story).unwrap()
    }

    /// The text of the scene that tells event `n`, if it has any.
    fn prose(&self, n: usize) -> Option<String> {
        self.open().prose(&self.events[n]).unwrap().map(|(_, text)| text)
    }
}

/// The flags that leave a run's readings out.
const ALONE: [&str; 2] = ["--no-extract", "--no-check"];

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// All a run says: the plan and its progress on standard error, and then
/// how it ended on standard output. (CLI-007)
fn seen(output: &Output) -> String {
    text(&output.stderr) + &text(&output.stdout)
}

fn ok(output: &Output) -> String {
    assert!(
        output.status.success(),
        "failed: {}\n{}",
        text(&output.stderr),
        text(&output.stdout)
    );
    seen(output)
}

fn error(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1), "should fail: {}", text(&output.stdout));
    text(&output.stderr)
}

fn written(scene: &str) -> Reply {
    answer(&[&format!("The tide came in over {scene}. "), "Nobody came."], "stop")
}

/// Every request the stand-in was sent to write something.
fn asked(standin: &Standin) -> Vec<serde_json::Value> {
    standin
        .requests()
        .iter()
        .filter(|seen| seen.method == "POST")
        .map(|seen| seen.json())
        .collect()
}

#[test]
fn a_book_is_drafted_scene_by_scene_and_kept_with_who_wrote_it() {
    let standin = Standin::start(vec![written("the quay"), written("the bell"), written("the light")]);
    let bench = Bench::new(&["The storm", "The bell", "The light"], &standin, "");
    let shown = ok(&bench.draft(&["--yes"]));
    assert!(shown.starts_with("Draft the book.\n  local: llama3.3 ("), "{shown}");
    assert!(shown.contains("free: it runs on this machine"), "{shown}");
    assert!(shown.contains("which stay on this machine"), "{shown}");
    assert!(shown.contains("3 scenes: 3 to draft."), "{shown}");
    assert!(shown.contains("Run 1 started."), "{shown}");
    assert!(shown.contains("[2/3] drafting \"The bell\" with local"), "{shown}");
    assert!(
        shown.contains("Run 1 done: draft 1 made.\nSpent $0 and 4,500 tokens in all."),
        "{shown}"
    );

    // Each scene was sent its own brief, the scene before quoted in the next.
    let asked = asked(&standin);
    assert_eq!(asked.len(), 3);
    let sent = |n: usize| asked[n]["messages"].to_string();
    assert!(sent(0).contains("The storm") && !sent(0).contains("over the quay"));
    assert!(sent(1).contains("The tide came in over the quay"), "{}", sent(1));

    assert_eq!(
        bench.prose(1).as_deref(),
        Some("The tide came in over the bell. Nobody came.")
    );
    let mut story = bench.open();
    let (version, _) = story.prose(&bench.events[0]).unwrap().unwrap();
    assert_eq!(version.writer, "model");
    let host = standin.url.trim_start_matches("http://");
    assert_eq!(version.name, format!("llama3.3 ({host})"));
    assert_eq!((version.tokens_in, version.tokens_out), (1_200, 300));
    assert_eq!(
        story.drafts().unwrap().len(),
        1,
        "a run through the book is a draft of it"
    );
    let states = story.state_versions().unwrap();
    assert!(states.iter().any(|state| state.label == "before run 1"), "{states:?}");
    let runs = story.runs().unwrap();
    assert_eq!((runs[0].state.as_str(), runs[0].tokens_in), ("done", 3_600));
}

/// The draft a priced run through the book makes keeps what its scenes
/// cost to write: the sum of each scene version's cost, which is what the
/// run spent. (TEXT-008)
#[test]
fn a_draft_made_by_a_priced_run_keeps_what_its_scenes_cost() {
    let standin = Standin::start(vec![written("the quay"), written("the bell")]);
    let priced = "price_in = 3\nprice_out = 15\n";
    let bench = Bench::new(&["The storm", "The bell"], &standin, priced);
    ok(&bench.draft(&["--yes"]));
    let mut story = bench.open();
    let mut scenes = 0;
    for event in &bench.events {
        let (version, _) = story.prose(event).unwrap().unwrap();
        assert!(version.cost > 0, "{version:?}");
        scenes += version.cost;
    }
    // At $3 and $15 a million, 1,200 tokens in and 300 out for each.
    assert_eq!(scenes, 2 * (1_200 * 3 + 300 * 15));
    let drafts = story.drafts().unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].cost, scenes);
    assert_eq!(story.runs().unwrap()[0].cost, scenes);
}

#[test]
fn nothing_is_sent_without_a_yes() {
    let standin = Standin::start(vec![written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let refused = error(&bench.run(&[]));
    assert!(refused.contains("a run waits for your yes: add --yes"), "{refused}");
    assert!(standin.requests().is_empty());
    assert!(bench.open().runs().unwrap().is_empty());
}

/// plan shows what run would, word for word, and starts nothing: no run
/// is recorded and no model is asked. (CLI-006)
#[test]
fn a_plan_is_the_run_shown_and_not_started() {
    let standin = Standin::start(vec![written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let plan = ok(&bench.plan(&["--budget", "3"]));
    // run shows the same plan on standard error, before saying it waits.
    let asked = text(&bench.run(&["--budget", "3"]).stderr);
    let (shown, refused) = asked.split_once("storypnt: ").unwrap();
    assert_eq!(plan, shown);
    assert!(refused.starts_with("a run waits for your yes"), "{refused}");
    assert!(plan.contains("The storm") && plan.contains("Stops at $3"), "{plan}");
    assert!(standin.requests().is_empty());
    assert!(bench.open().runs().unwrap().is_empty());
}

#[test]
fn a_run_stops_cleanly_at_its_limit_and_says_so() {
    let standin = Standin::start(vec![written("the quay"), written("the bell")]);
    let priced = "price_in = 3\nprice_out = 15\n";
    let bench = Bench::new(&["The storm", "The bell"], &standin, priced);
    let shown = seen(&bench.draft(&["--yes", "--budget", "0.0001"]));
    assert!(shown.contains("Estimate: $0."), "{shown}");
    assert!(shown.contains("Stops at $0.0001 or"), "{shown}");
    assert!(
        shown.contains("Run 1 stopped: \"The storm\" would go over the budget"),
        "{shown}"
    );
    assert!(
        !shown.contains("[1/2]"),
        "a step stopped before it began is not shown as begun: {shown}"
    );
    assert!(standin.requests().is_empty(), "nothing is sent past the limit");

    // A token limit with room for one scene but not two.
    let bench = Bench::new(&["The storm", "The bell"], &standin, "");
    let plan = seen(&bench.draft(&["--budget-tokens", "1"]));
    let per_scene = planned_tokens(&plan, "The storm");
    // The stand-in counts 1,500 tokens for each answer: room for the first
    // scene's estimate, and not for the second's after the first.
    let room = (per_scene + 1_000).to_string();
    let output = bench.draft(&["--yes", "--budget-tokens", &room]);
    let failed = error(&output);
    assert!(failed.contains("run 1 stopped"), "{failed}");
    assert_eq!(asked(&standin).len(), 1);
    assert!(bench.prose(0).is_some() && bench.prose(1).is_none());
}

/// The tokens the plan expects the step for `title` to take, from its line.
fn planned_tokens(plan: &str, title: &str) -> u64 {
    plan.lines()
        .find(|line| line.contains(&format!("\"{title}\"")))
        .and_then(|line| line.rsplit('(').next())
        .and_then(|cost| cost.split_whitespace().next())
        .map(|tokens| tokens.replace(',', "").parse().unwrap())
        .unwrap()
}

#[test]
fn a_limit_reached_while_the_answer_arrives_stops_it_and_keeps_none_of_it() {
    // An answer far longer than the scene asked for, so the limit is
    // reached while it is still arriving.
    let long: Vec<String> = (0..200).map(|_| "The tide came in again. ".repeat(20)).collect();
    let pieces: Vec<&str> = long.iter().map(String::as_str).collect();
    let standin = Standin::start(vec![answer(&pieces, "stop"), written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let plan = seen(&bench.draft(&["--budget-tokens", "1"]));
    let room = (planned_tokens(&plan, "The storm") + 100).to_string();
    let failed = error(&bench.draft(&["--yes", "--budget-tokens", &room]));
    assert!(failed.contains("run 1 stopped: reached the budget of"), "{failed}");
    assert!(
        bench.prose(0).is_none(),
        "nothing of an answer stopped part way is kept"
    );
    let story = bench.open();
    let steps = story.run_steps(1).unwrap();
    assert_eq!(steps[0].state, "stopped");
    assert!(steps[0].note.starts_with("reached the budget of"), "{}", steps[0].note);
    // The vendor worked on it before the stop, though it sent no count.
    assert!(steps[0].tokens_in > 0 && steps[0].tokens_out > 0, "{:?}", steps[0]);
    story.close().unwrap();

    // Carried on with the default limit, it finishes.
    let shown = ok(&bench.run(&["--yes"]));
    assert!(shown.contains("Carry on run 1"), "{shown}");
    assert!(shown.contains("Run 1 done"), "{shown}");
    assert_eq!(
        bench.prose(0).as_deref(),
        Some("The tide came in over the quay. Nobody came.")
    );
}

#[test]
fn a_refusal_is_told_apart_and_nothing_of_it_is_kept() {
    let standin = Standin::start(vec![
        answer(&["I would rather not."], "content_filter"),
        answer(&["The tide came in", " and kept coming."], "length"),
        written("the light"),
    ]);
    let bench = Bench::new(&["The storm", "The bell", "The light"], &standin, "");
    let shown = ok(&bench.draft(&["--yes"]));
    assert!(
        shown.contains("failed: refused: the vendor's content filter stopped it"),
        "{shown}"
    );
    assert!(shown.contains("failed: cut off at"), "{shown}");
    assert!(
        shown.contains("Run 1 done: 2 steps did not finish; draft 1 made."),
        "{shown}"
    );
    assert_eq!((bench.prose(0), bench.prose(1)), (None, None));
    assert!(bench.prose(2).is_some());
    let mut story = bench.open();
    let steps = story.run_steps(1).unwrap();
    assert_eq!(steps[0].state, "failed");
    assert!(steps[0].note.starts_with("refused"), "{}", steps[0].note);

    // Each is shown against its scene, told apart, until the scene has a
    // version after all. (MODEL-007)
    let shown_against = |story: &mut Story| -> Vec<Option<String>> {
        let lines = story.scene_lines().unwrap();
        let word = |at: usize| {
            lines[at]
                .unwritten
                .as_ref()
                .map(|unwritten| unwritten.word().to_string())
        };
        (0..3).map(word).collect()
    };
    let words = shown_against(&mut story);
    assert_eq!(words, [Some("refused".to_string()), Some("cut off".to_string()), None]);
    let lines = story.scene_lines().unwrap();
    let described = lines[0].unwritten.as_ref().unwrap().described();
    assert!(described.starts_with("run 1: failed: refused: "), "{described}");
    story
        .save_prose(&bench.events[0], "Ada wrote it herself.", "author", "")
        .unwrap();
    assert_eq!(shown_against(&mut story)[0], None);
}

#[test]
fn the_authors_own_scene_is_left_alone_by_a_run_through_the_book() {
    let standin = Standin::start(vec![written("the bell")]);
    let bench = Bench::new(&["The storm", "The bell"], &standin, "");
    let mut story = bench.open();
    story
        .save_prose(&bench.events[0], "Ada wrote this herself.", "author", "")
        .unwrap();
    story.close().unwrap();
    let shown = ok(&bench.draft(&["--yes"]));
    assert!(shown.contains("      left     \"The storm\": yours"), "{shown}");
    assert_eq!(asked(&standin).len(), 1);
    assert_eq!(bench.prose(0).as_deref(), Some("Ada wrote this herself."));
}

#[test]
fn an_agents_scene_is_left_alone_and_named_as_the_agents() {
    let standin = Standin::start(vec![written("the bell")]);
    let bench = Bench::new(&["The storm", "The bell"], &standin, "");
    let mut story = bench.open();
    story
        .save_prose(&bench.events[0], "The scribe wrote this.", "agent", "scribe")
        .unwrap();
    story.close().unwrap();
    let shown = ok(&bench.draft(&["--yes"]));
    assert!(shown.contains("      left     \"The storm\": scribe's"), "{shown}");
    assert!(!shown.contains("yours"), "{shown}");
    assert_eq!(asked(&standin).len(), 1);
    assert_eq!(bench.prose(0).as_deref(), Some("The scribe wrote this."));
}

#[test]
fn a_scene_can_say_which_model_writes_it() {
    let standin = Standin::start(vec![written("the quay"), written("the bell")]);
    let other = format!(
        "
[other]
api = compatible
model = qwen3
url = {}/v1
",
        standin.url
    );
    let bench = Bench::new(&["The storm", "The bell"], &standin, &other);
    // The first event is told by a scene made for it, which names its model.
    let name_the_model = |name: &str| {
        let mut story = bench.open();
        let world = story.world().unwrap();
        let scenes = world.kind_by_key("scene").unwrap().id.clone();
        let field = |key: &str| world.field_by_key(&scenes, key).unwrap().id.clone();
        let scene = match world.entries(&scenes).first() {
            Some(scene) => scene.id.clone(),
            None => {
                let scene = story.add_object(&scenes, "The storm").unwrap();
                let tells = Some(Value::Text(bench.events[0].0.clone()));
                story.set_value(&scene, &field("tells"), Side::Both, tells).unwrap();
                scene
            }
        };
        story.set_text(&scene, &field("model"), Side::Both, name).unwrap();
        story.close().unwrap();
    };

    name_the_model("nowhere");
    let failed = error(&bench.draft(&["--yes"]));
    assert!(
        failed.contains("the scene \"The storm\" names the model \"nowhere\", which providers.ini has not got"),
        "{failed}"
    );
    assert!(standin.requests().is_empty());

    name_the_model("other");
    let shown = ok(&bench.draft(&["--yes"]));
    assert!(shown.contains("\"The storm\" with other"), "{shown}");
    assert!(shown.contains("\"The bell\" with local"), "{shown}");
    let models: Vec<String> = asked(&standin)
        .iter()
        .map(|request| request["model"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(models, ["qwen3", "llama3.3"]);
}

#[test]
fn a_scene_above_a_content_level_goes_to_the_model_set_up_for_it() {
    let standin = Standin::start(vec![written("the quay"), written("the bell")]);
    let other = format!(
        "
[other]
api = compatible
model = qwen3
url = {}/v1
above = sex 2
",
        standin.url
    );
    let bench = Bench::new(&["The storm", "The bell"], &standin, &other);
    // The second event goes past closed doors; nothing else is set, so
    // the first stays with the run's model.
    set_level(&bench, 1, "sex", 3);

    let shown = ok(&bench.draft(&["--yes"]));
    assert!(shown.contains("\"The storm\" with local"), "{shown}");
    assert!(shown.contains("\"The bell\" with other"), "{shown}");
    assert_eq!(models_asked(&standin), ["llama3.3", "qwen3"]);
}

/// Set event `n`'s content level `key`.
fn set_level(bench: &Bench, n: usize, key: &str, level: i64) {
    let mut story = bench.open();
    let world = story.world().unwrap();
    let events = world.kind_by_key("event").unwrap().id.clone();
    let field = world.field_by_key(&events, key).unwrap().id.clone();
    story
        .set_value(&bench.events[n], &field, Side::Both, Some(Value::Number(level)))
        .unwrap();
    story.close().unwrap();
}

/// The vendor's id of the model each request went to, in order.
fn models_asked(standin: &Standin) -> Vec<String> {
    asked(standin)
        .iter()
        .map(|request| request["model"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_plan_says_what_the_vendors_cache_saves() {
    let standin = Standin::start(Vec::new());
    let prices = "price_in = 3\nprice_out = 15\nprice_cache = 0.30\n";
    let bench = Bench::new(&["The storm", "The bell"], &standin, prices);
    // The second scene's readings send what the first's sent before them.
    let plan = seen(&bench.run(&[]));
    assert!(plan.contains("at the price in providers.ini"), "{plan}");
    assert!(plan.contains("; the vendor's cache saves about $"), "{plan}");
    // A run of one scene sends nothing twice, and saves nothing.
    let plan = seen(&bench.run(&["scene", "The storm"]));
    assert!(plan.contains("Estimate: $"), "{plan}");
    assert!(!plan.contains("saves"), "{plan}");
    assert!(standin.requests().is_empty());
}

#[test]
fn a_runs_readings_go_to_its_model_unless_one_is_set_up_for_them() {
    let replies = || {
        vec![
            written("the quay"),
            read_as(r#"{"changes": []}"#),
            read_as(r#"{"violence": 0, "sex": 0, "against": []}"#),
        ]
    };
    let other = |standin: &Standin, also: &str| {
        format!(
            "\n[other]\napi = compatible\nmodel = qwen3\nurl = {0}/v1\n{also}\n[reader]\napi = compatible\nmodel = mistral\nurl = {0}/v1\nfor = extract\n",
            standin.url
        )
    };

    // The author chose another model for the run than the first set up:
    // it writes, and checks, and only the model set up for extracting
    // reads for what is new.
    let standin = Standin::start(replies());
    let bench = Bench::new(&["The storm"], &standin, &other(&standin, ""));
    let shown = ok(&bench.run(&["--model", "other", "--yes"]));
    assert_eq!(models_asked(&standin), ["qwen3", "mistral", "qwen3"], "{shown}");

    // A scene above a content level another model is set up for is read
    // by that model alone, whatever is set up for the readings.
    let standin = Standin::start(replies());
    let bench = Bench::new(&["The storm"], &standin, &other(&standin, "above = sex 2\n"));
    set_level(&bench, 0, "sex", 3);
    ok(&bench.run(&["--yes"]));
    assert_eq!(models_asked(&standin), ["qwen3", "qwen3", "qwen3"]);
}

#[test]
fn a_scene_named_is_drafted_and_nothing_else() {
    let standin = Standin::start(vec![written("the bell")]);
    let bench = Bench::new(&["The storm", "The bell"], &standin, "");
    let shown = ok(&bench.draft(&["scene", "the bell", "--yes"]));
    assert!(shown.starts_with("Draft the scene \"The bell\"."), "{shown}");
    assert_eq!((bench.prose(0).is_some(), bench.prose(1).is_some()), (false, true));
    let missing = error(&bench.run(&["chapter", "Nowhere"]));
    assert!(missing.contains("there is no chapter called \"Nowhere\""), "{missing}");
}

/// A chapter named drafts its scenes and no others; so does a part.
/// (GEN-004)
#[test]
fn a_chapter_or_a_part_named_is_drafted_and_nothing_else() {
    let standin = Standin::start(vec![written("the storm"), written("the bell"), written("the light")]);
    let bench = Bench::new(&["The storm", "The bell", "The light", "The quay"], &standin, "");
    {
        let mut story = bench.open();
        let world = story.world().unwrap();
        let kind = |key: &str| world.kind_by_key(key).unwrap().id.clone();
        let (part, chapter, event) = (kind("part"), kind("chapter"), kind("event"));
        let field = |kind: &Id, key: &str| world.field_by_key(kind, key).unwrap().id.clone();
        let (in_part, in_chapter) = (field(&chapter, "part"), field(&event, "chapter"));
        for name in ["One", "Two"] {
            story.add_object(&part, name).unwrap();
        }
        for (name, held_in) in [("Night", "One"), ("Morning", "One"), ("Noon", "Two")] {
            let made = story.add_object(&chapter, name).unwrap();
            story.set_text(&made, &in_part, Side::Both, held_in).unwrap();
        }
        // The storm in Night, the bell in Morning, the light in Noon; the
        // quay in no chapter at all.
        for (at, name) in [(0, "Night"), (1, "Morning"), (2, "Noon")] {
            story
                .set_text(&bench.events[at], &in_chapter, Side::Both, name)
                .unwrap();
        }
        story.close().unwrap();
    }
    let drafted = |bench: &Bench| (0..4).map(|n| bench.prose(n).is_some()).collect::<Vec<_>>();

    let shown = ok(&bench.draft(&["chapter", "Morning", "--yes"]));
    assert!(shown.contains("Morning"), "{shown}");
    assert_eq!(drafted(&bench), [false, true, false, false]);

    // Part One holds Night and Morning: only the storm is left to draft.
    ok(&bench.draft(&["part", "One", "--yes"]));
    assert_eq!(drafted(&bench), [true, true, false, false]);

    ok(&bench.draft(&["part", "Two", "--yes"]));
    assert_eq!(drafted(&bench), [true, true, true, false]);
    assert_eq!(asked(&standin).len(), 3);
}

#[test]
fn a_killed_run_carries_on_where_it_was() {
    let hanging = Reply::Stream(vec![
        data(r#"{"id":"c1","choices":[{"index":0,"delta":{"content":"The tide"},"finish_reason":null}]}"#),
        Piece::Silent,
    ]);
    let standin = Standin::start(vec![
        written("the quay"),
        hanging,
        written("the bell"),
        written("the light"),
    ]);
    let bench = Bench::new(&["The storm", "The bell", "The light"], &standin, "");
    let mut running = bench
        .command(&["--yes", ALONE[0], ALONE[1]])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let began = Instant::now();
    while asked(&standin).len() < 2 {
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "the second scene was never asked for"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    running.kill().unwrap();
    running.wait().unwrap();
    assert!(bench.prose(0).is_some() && bench.prose(1).is_none());

    let started_again = error(&bench.run(&["book", "--yes"]));
    assert!(
        started_again.contains("run 1 (the book) has not finished"),
        "{started_again}"
    );
    let shown = ok(&bench.run(&["--yes"]));
    assert!(shown.starts_with("Carry on run 1: the book."), "{shown}");
    assert!(shown.contains("2 scenes: 2 to draft."), "{shown}");
    assert_eq!(asked(&standin).len(), 4, "the first scene was not written twice");
    assert_eq!(
        bench.prose(1).as_deref(),
        Some("The tide came in over the bell. Nobody came.")
    );
    let story = bench.open();
    assert_eq!(story.runs().unwrap().len(), 1);
    assert_eq!(story.runs().unwrap()[0].state, "done");
    assert_eq!(story.scene_versions(&scene_of(&bench, 0)).unwrap().len(), 1);
}

/// The scene that tells event `n`.
fn scene_of(bench: &Bench, n: usize) -> Id {
    bench.open().prose(&bench.events[n]).unwrap().unwrap().0.scene
}

#[test]
fn a_rebuild_seams_and_revises_only_the_passages_that_change() {
    let seam = "<<<<<<< FIND\nThe tide came in over the bell.\n=======\nAfter the quarrel, the tide came in over the bell.\n>>>>>>> END\n";
    let revise = "<<<<<<< FIND\nNobody came.\n=======\nNobody came, and the fog stayed.\n>>>>>>> END\n";
    let standin = Standin::start(vec![
        written("the quay"),
        written("the bell"),
        written("the light"),
        answer(&[seam], "stop"),
        answer(&[revise], "stop"),
    ]);
    let bench = Bench::new(&["The storm", "The bell", "The light"], &standin, "");
    ok(&bench.draft(&["--yes"]));

    // The author changes how the first scene ends, and the weather of the
    // third: the second is stale only for the scene before it, the third
    // for its own fields.
    let third = scene_of(&bench, 2);
    let mut story = bench.open();
    story
        .save_prose(
            &bench.events[0],
            "The tide came in over the quay. Ada and Bram quarrelled.",
            "author",
            "",
        )
        .unwrap();
    let world = story.world().unwrap();
    let weather = world
        .field_by_key(&world.kind_by_key("scene").unwrap().id, "weather")
        .unwrap()
        .id
        .clone();
    story
        .set_text(&third, &weather, storypnt::model::Side::Both, "fog")
        .unwrap();
    story.close().unwrap();

    let shown = ok(&bench.draft(&["stale", "--yes"]));
    assert!(shown.starts_with("Draft the stale scenes."), "{shown}");
    assert!(shown.contains("2 scenes: 1 to seam, 1 to revise."), "{shown}");
    let asked = asked(&standin);
    assert_eq!(asked.len(), 5);
    assert!(
        asked[3]["messages"]
            .to_string()
            .contains("THE SCENE'S OPENING AS IT STANDS")
    );
    assert!(
        asked[4]["messages"]
            .to_string()
            .contains("WHAT HAS CHANGED IN THE BRIEF SINCE IT WAS WRITTEN")
    );
    assert_eq!(
        bench.prose(1).as_deref(),
        Some("After the quarrel, the tide came in over the bell. Nobody came.")
    );
    assert_eq!(
        bench.prose(2).as_deref(),
        Some("The tide came in over the light. Nobody came, and the fog stayed.")
    );
    let mut story = bench.open();
    let stale: Vec<usize> = story
        .scene_lines()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.stale.is_empty())
        .map(|(at, _)| at)
        .collect();
    assert!(
        stale.is_empty(),
        "every scene is built from the story as it stands: {stale:?}"
    );
}

// ---- the readings ----

/// A reading's answer: `json`, as a model sends it.
fn read_as(json: &str) -> Reply {
    answer(&[json], "stop")
}

/// What `storypnt check` prints for the bench's story.
fn checked(bench: &Bench) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .arg("check")
        .arg(&bench.story)
        .output()
        .expect("storypnt should start");
    text(&output.stdout)
}

#[test]
fn each_scene_written_is_read_for_what_it_established_and_against_its_limits() {
    let standin = Standin::start(vec![
        written("the quay"),
        read_as(
            r##"{"changes": [{"add": "character", "name": "Bram"}, {"set": "#1", "field": "notes", "value": "keeps the harbour light"}]}"##,
        ),
        read_as(r#"{"violence": 0, "sex": 0, "against": [{"words": "Nobody came.", "record": "Ada is there"}]}"#),
    ]);
    let bench = Bench::new(&["The storm"], &standin, "");

    // The plan names each reading, and either kind can be left out.
    let plan = seen(&bench.run(&[]));
    assert!(plan.contains("1 scene: 1 to draft."), "{plan}");
    assert!(
        plan.contains("Then read: 1 for what is new, 1 against limits and records."),
        "{plan}"
    );
    assert!(plan.contains("extract  \"The storm\" with local"), "{plan}");
    let plan = seen(&bench.run(&["--no-extract"]));
    assert!(plan.contains("Then read: 1 against limits and records."), "{plan}");
    assert!(!plan.contains("extract  "), "{plan}");
    assert!(standin.requests().is_empty());

    let shown = ok(&bench.run(&["--yes"]));
    assert!(
        shown.contains("[2/3] reading \"The storm\" with local for what it established"),
        "{shown}"
    );
    assert!(shown.contains("done: 2 changes offered in Review"), "{shown}");
    assert!(
        shown.contains("[3/3] checking \"The storm\" with local against its limits and the records"),
        "{shown}"
    );
    assert!(
        shown.contains(
            "done: shows violence 0, sex 0: within the scene's limits; 1 place against the records (1,500 tokens, $0)
          - against the records: \"Nobody came.\": Ada is there"
        ),
        "{shown}"
    );

    // Each reading was sent the prose as it was written.
    let asked = asked(&standin);
    assert_eq!(asked.len(), 3);
    for reading in &asked[1..] {
        let sent = reading["messages"].to_string();
        assert!(sent.contains("THE PROSE") && sent.contains("over the quay"), "{sent}");
    }

    // What the prose adds waits in Review, and the story holds
    // none of it yet.
    let mut story = bench.open();
    let proposals = story.proposals().unwrap();
    assert_eq!(proposals.len(), 1, "{proposals:?}");
    assert_eq!(proposals[0].who, "local, from the drafts");
    assert!(
        proposals[0].label.starts_with("in \"The storm\": "),
        "{}",
        proposals[0].label
    );
    assert!(story.world().unwrap().called("Bram").is_empty());

    // The check reading is kept against the version read, and shown apart
    // from the checks' findings.
    let steps = story.run_steps(1).unwrap();
    let (version, _) = story.prose(&bench.events[0]).unwrap().unwrap();
    assert_eq!(steps[2].version.as_deref(), Some(version.id.as_str()));
    assert!(
        steps[2]
            .note
            .contains("\n- against the records: \"Nobody came.\": Ada is there")
    );
    story.close().unwrap();
    let report = checked(&bench);
    assert!(report.contains("Read by a model, apart from the checks:"), "{report}");
    assert!(
        report.contains("Scene 1, \"The storm\", by local in run 1: shows violence 0, sex 0"),
        "{report}"
    );

    // Once the scene has a newer version, that reading no longer holds.
    let mut story = bench.open();
    story
        .save_prose(&bench.events[0], "The tide came in. Ada watched.", "author", "")
        .unwrap();
    story.close().unwrap();
    assert!(!checked(&bench).contains("Read by a model"));
}

#[test]
fn a_change_the_story_will_not_take_is_left_out_and_the_rest_offered() {
    let standin = Standin::start(vec![
        written("the quay"),
        read_as(
            r#"Here it is: {"changes": [{"set": "Nobody", "field": "notes", "value": "x"}, {"add": "place", "name": "The quay"}]}"#,
        ),
        read_as(r#"{"violence": 5, "sex": 0, "against": []}"#),
    ]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let shown = ok(&bench.run(&["--yes"]));
    assert!(
        shown.contains("done: 1 change offered in Review; 1 left out"),
        "{shown}"
    );
    let mut story = bench.open();
    let steps = story.run_steps(1).unwrap();
    assert!(steps[1].note.contains("\n- left out: "), "{}", steps[1].note);
    assert_eq!(story.proposals().unwrap().len(), 1);
}

/// A model reading the prose cannot change a locked object: what it aims
/// at one is left out, and the rest is offered; taking all it offered
/// leaves the locked object as it was. (WORLD-007)
#[test]
fn a_models_change_to_a_locked_object_is_left_out() {
    let standin = Standin::start(vec![
        written("the quay"),
        read_as(
            r#"{"changes": [{"set": "Ada", "field": "notes", "value": "drowned"}, {"delete": "Ada"}, {"add": "place", "name": "The bell tower"}]}"#,
        ),
    ]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let ada = {
        let mut story = bench.open();
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let ada = story.add_object(&character, "Ada").unwrap();
        story.toggle_lock(&ada).unwrap();
        story.close().unwrap();
        ada
    };
    let shown = ok(&bench.run(&["--yes", "--no-check"]));
    assert!(shown.contains("1 change offered in Review; 2 left out"), "{shown}");
    let mut story = bench.open();
    let steps = story.run_steps(1).unwrap();
    assert_eq!(steps[1].note.matches("locked").count(), 2, "{}", steps[1].note);
    let waiting: Vec<_> = story
        .proposals()
        .unwrap()
        .into_iter()
        .map(|proposal| proposal.id)
        .collect();
    assert_eq!(waiting.len(), 1);
    let applied = story.apply_proposals(&waiting).unwrap();
    assert!(applied.refused.is_empty(), "{:?}", applied.refused);
    let world = story.world().unwrap();
    assert_eq!(world.called("Ada"), vec![ada]);
    assert_eq!(world.called("The bell tower").len(), 1);
    assert_eq!(world.text(&world.called("Ada")[0], "notes"), None);
}

/// A model reading the prose cannot have an event move a field of a
/// character the author keeps static: that one change is left out, with a
/// note saying why, and what else it found is offered. (CHECK-007)
#[test]
fn a_models_impact_on_a_static_character_is_dropped_while_its_other_finds_stay() {
    let standin = Standin::start(vec![
        written("the quay"),
        read_as(
            r##"{"changes": [
                {"add": "impact", "name": ""},
                {"set": "#1", "field": "event", "value": "The storm"},
                {"set": "#1", "field": "on", "value": "Ada"},
                {"set": "#1", "field": "field", "value": "warmth"},
                {"add": "place", "name": "The bell tower"}
            ]}"##,
        ),
    ]);
    let bench = Bench::new(&["The storm"], &standin, "");
    {
        let mut story = bench.open();
        let world = story.world().unwrap();
        let character = world.kind_by_key("character").unwrap().id.clone();
        let ada = story.add_object(&character, "Ada").unwrap();
        assert!(!story.world().unwrap().is_dynamic(&ada), "Ada starts static");
        story.close().unwrap();
    }
    let shown = ok(&bench.run(&["--yes", "--no-check"]));
    assert!(shown.contains("; 1 left out"), "{shown}");
    let mut story = bench.open();
    let steps = story.run_steps(1).unwrap();
    assert!(
        steps[1].note.contains("\n- left out: Ada is a static character"),
        "{}",
        steps[1].note
    );
    let waiting: Vec<_> = story
        .proposals()
        .unwrap()
        .into_iter()
        .map(|proposal| proposal.id)
        .collect();
    assert_eq!(waiting.len(), 1);
    let applied = story.apply_proposals(&waiting).unwrap();
    assert!(applied.refused.is_empty(), "{:?}", applied.refused);
    let world = story.world().unwrap();
    assert_eq!(world.called("The bell tower").len(), 1);
    // Whatever impact was taken, none moves a field of Ada's.
    let fields: Vec<_> = world
        .objects_of_key("impact")
        .iter()
        .filter_map(|impact| world.impact_field(&impact.id))
        .map(|field| field.key.clone())
        .collect();
    assert!(fields.is_empty(), "{fields:?}");
}

/// A check reading that finds more violence than the scene allows is
/// worked out against the scene's limit by storypnt, not by the model:
/// the run's note and `storypnt check` both say the level is over, what
/// the limit is and where it is set. Being a model's judgement, it leaves
/// the exit status of `check` alone. (CHECK-008)
#[test]
fn a_reading_above_the_scenes_violence_limit_is_reported_with_where_the_limit_is_set() {
    let standin = Standin::start(vec![
        written("the quay"),
        read_as(r#"{"violence": 4, "sex": 0, "against": []}"#),
    ]);
    let bench = Bench::new(&["The storm"], &standin, "");
    set_level(&bench, 0, "violence", 1);
    let shown = ok(&bench.run(&["--yes", "--no-extract"]));
    let over = "- violence above the limit: the prose shows 4, and the limit is 1 (off the page), from the event \"The storm\"";
    assert!(
        shown.contains("shows violence 4, sex 0: violence above the scene's limit; nothing against the records"),
        "{shown}"
    );
    assert!(shown.contains(over), "{shown}");

    let output = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .arg("check")
        .arg(&bench.story)
        .output()
        .expect("storypnt should start");
    let report = text(&output.stdout);
    let (rules, read) = report
        .split_once("Read by a model, apart from the checks:")
        .unwrap_or_else(|| panic!("no model's reading: {report}"));
    assert!(rules.contains("Nothing found."), "{report}");
    assert!(!rules.contains("violence"), "{report}");
    assert!(read.contains(over), "{report}");
    assert!(output.status.success(), "{report}");
}

/// How each step of run 1 stands.
fn states(bench: &Bench) -> Vec<String> {
    let story = bench.open();
    story.run_steps(1).unwrap().into_iter().map(|step| step.state).collect()
}

#[test]
fn the_readings_of_a_scene_whose_writing_failed_fail_with_it() {
    let standin = Standin::start(vec![answer(&["I would rather not."], "content_filter")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let shown = ok(&bench.run(&["--yes"]));
    assert!(
        shown.contains("failed: its writing in this run did not finish"),
        "{shown}"
    );
    assert!(shown.contains("Run 1 done: 3 steps did not finish"), "{shown}");
    assert_eq!(asked(&standin).len(), 1, "nothing is sent to be read");
    assert_eq!(states(&bench), ["failed", "failed", "failed"]);
}

#[test]
fn a_run_carried_on_reads_what_it_writes_the_second_time() {
    let overloaded = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
    let standin = Standin::start(vec![
        answer(&["I would rather not."], "content_filter"),
        Reply::Whole(529, overloaded.to_string()),
        written("the quay"),
        read_as(r#"{"changes": []}"#),
        read_as(r#"{"violence": 0, "sex": 0, "against": []}"#),
        written("the bell"),
        read_as(r#"{"changes": []}"#),
        read_as(r#"{"violence": 0, "sex": 0, "against": []}"#),
    ]);
    let bench = Bench::new(&["The storm", "The bell"], &standin, "");
    let failed = error(&bench.run(&["--yes"]));
    assert!(failed.contains("run 1 failed"), "{failed}");
    assert_eq!(
        states(&bench),
        ["failed", "failed", "failed", "failed", "waiting", "waiting"]
    );

    // Carried on, each scene is written and then read, and the plan says
    // so before anything is sent.
    let shown = ok(&bench.run(&["--yes"]));
    assert!(shown.starts_with("Carry on run 1: the book."), "{shown}");
    assert!(shown.contains("2 scenes: 2 to draft."), "{shown}");
    assert!(
        shown.contains("Then read: 2 for what is new, 2 against limits and records."),
        "{shown}"
    );
    assert!(shown.contains("done: nothing new to offer"), "{shown}");
    assert_eq!(states(&bench), ["done"; 6]);
    assert_eq!(asked(&standin).len(), 8);
}

// ---- a start from the premise ----

#[test]
fn a_starting_state_is_offered_in_review_from_the_premise() {
    let standin = Standin::start(vec![read_as(
        r##"{"changes": [
            {"add": "character", "name": "Ada"},
            {"set": "#1", "field": "notes", "value": "keeps the light"},
            {"add": "place", "name": "The lighthouse"},
            {"add": "event", "name": "The letter comes"},
            {"set": "#4", "field": "where", "value": "The lighthouse"},
            {"set": "Nobody", "field": "notes", "value": "x"}
        ]}"##,
    )]);
    let bench = Bench::new(&["The storm"], &standin, "");

    // With no premise there is nothing to start from, and nothing is sent.
    let refused = error(&bench.run(&["premise", "--yes"]));
    assert!(refused.contains("the story has no premise yet"), "{refused}");
    assert!(standin.requests().is_empty());

    let mut story = bench.open();
    let world = story.world().unwrap();
    let sheet = world.story().unwrap().id.clone();
    let kind = world.kind_of(&sheet).unwrap().id.clone();
    let premise = world.field_by_key(&kind, "premise").unwrap().id.clone();
    story
        .set_text(&sheet, &premise, Side::Both, "A keeper's daughter finds a letter.")
        .unwrap();
    story.close().unwrap();

    let shown = ok(&bench.run(&["premise", "--yes"]));
    assert!(shown.starts_with("Draft a starting state from the premise."), "{shown}");
    assert!(
        shown.contains("A cast, places, arcs and events, to review before any of it is made."),
        "{shown}"
    );
    assert!(shown.contains("   1  outline  \""), "{shown}");
    assert!(shown.contains("from its premise with local"), "{shown}");
    assert!(
        shown.contains("done: 5 changes offered in Review; 1 left out"),
        "{shown}"
    );

    // The model was sent the premise and what the story holds already.
    let sent = asked(&standin)[0]["messages"].to_string();
    assert!(sent.contains("A keeper's daughter finds a letter."), "{sent}");
    assert!(sent.contains("event: The storm"), "{sent}");

    // It waits in Review as one proposal; nothing is made until applied.
    let mut story = bench.open();
    let proposals = story.proposals().unwrap();
    assert_eq!(proposals.len(), 1, "{proposals:?}");
    assert_eq!(proposals[0].who, "local, from the premise");
    assert!(
        proposals[0].label.starts_with("from the premise: "),
        "{}",
        proposals[0].label
    );
    assert!(story.world().unwrap().called("Ada").is_empty());
}

// ---- review: reaching models ----

/// A model on this machine is reached directly: HTTPS_PROXY is for https
/// addresses, and the plan has just told the author that the text stays
/// on this machine. (SAFE-003, SAFE-007, DIST-005)
#[test]
fn a_model_on_this_machine_is_not_reached_through_the_https_proxy() {
    let standin = Standin::start(vec![written("the quay")]);
    let proxy = Standin::start(vec![written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let mut command = bench.command(&["--yes", ALONE[0], ALONE[1]]);
    command
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env("HTTPS_PROXY", &proxy.url);
    let shown = ok(&command.output().unwrap());
    assert!(shown.contains("which stay on this machine"), "{shown}");
    let through: Vec<String> = proxy
        .requests()
        .iter()
        .map(|seen| format!("{} {} ({} bytes)", seen.method, seen.path, seen.body.len()))
        .collect();
    assert!(through.is_empty(), "sent through the proxy: {through:?}");
}

/// An answer that breaks off after its words have come was worked on, and
/// is charged for, as one stopped part way is: its step counts at least
/// what came. (SAFE-004)
#[test]
fn an_answer_that_breaks_off_still_counts_what_it_used() {
    // About 400 words: well within the run's limit.
    let long: Vec<String> = (0..5).map(|_| "The tide came in again. ".repeat(20)).collect();
    let pieces: Vec<Piece> = long
        .iter()
        .map(|text| {
            let chunk = serde_json::json!({"id": "c1", "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": null}]});
            data(&chunk.to_string())
        })
        .collect();
    // Then the connection closes, with no word on how the answer ended.
    let standin = Standin::start(vec![Reply::Stream(pieces)]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let failed = error(&bench.draft(&["--yes"]));
    assert!(
        failed.contains("the connection closed before the answer ended"),
        "{failed}"
    );
    let steps = bench.open().run_steps(1).unwrap();
    assert!(steps[0].tokens_in > 0 && steps[0].tokens_out > 0, "{:?}", steps[0]);
}

/// Gemini sends an answer's last words with how it ended and what it used.
/// A limit those pass is said to be the limit, not the author's stop.
/// (SAFE-004)
#[test]
fn a_limit_passed_by_an_answers_last_words_is_said_to_be_the_limit() {
    let gemini = |thoughts: u64| {
        let last = serde_json::json!({
            "candidates": [{"content": {"parts": [{"text": "Nobody came."}], "role": "model"}, "finishReason": "STOP"}],
            "usageMetadata": {"promptTokenCount": 1200, "candidatesTokenCount": 300, "thoughtsTokenCount": thoughts},
        });
        Reply::Stream(vec![
            data(r#"{"candidates":[{"content":{"parts":[{"text":"The tide came in. "}],"role":"model"}}]}"#),
            data(&last.to_string()),
        ])
    };
    let standin = Standin::start(vec![gemini(60_000), gemini(0)]);
    let bench = Bench::new(
        &["The storm", "The bell"],
        &standin,
        "api = gemini\nkey_env = STORYPNT_TEST_KEY\n",
    );
    let run = |args: &[&str]| {
        let mut command = bench.command(args);
        command.env("STORYPNT_TEST_KEY", "not-a-real-key").output().unwrap()
    };
    let plan = seen(&run(&["--budget-tokens", "1", ALONE[0], ALONE[1]]));
    // Room for both scenes as planned; the first then thinks far longer.
    let room = planned_tokens(&plan, "The storm") + planned_tokens(&plan, "The bell") + 1_000;
    let failed = error(&run(&[
        "--yes",
        "--budget-tokens",
        &room.to_string(),
        ALONE[0],
        ALONE[1],
    ]));
    assert!(!failed.contains("you stopped it"), "{failed}");
}

/// A server behind basic auth is named with its password in the address,
/// which ureq sends as the login. The password stays out of the story:
/// each version records who sold it, and a story travels. (FILE-004,
/// SAFE-006, TEXT-003)
#[test]
fn a_password_in_a_models_address_is_not_written_into_the_story() {
    let standin = Standin::start(vec![written("the quay")]);
    let port = standin.url.rsplit(':').next().unwrap();
    let address = format!("url = http://writer:hunter2-not-real@127.0.0.1:{port}/v1\n");
    let bench = Bench::new(&["The storm"], &standin, &address);
    let shown = ok(&bench.draft(&["--yes"]));
    let (version, _) = bench.open().prose(&bench.events[0]).unwrap().unwrap();
    let mut kept = Vec::new();
    if version.name.contains("hunter2-not-real") {
        kept.push(format!("in the story, as who wrote it: {}", version.name));
    }
    if let Some(line) = shown.lines().find(|line| line.contains("hunter2-not-real")) {
        kept.push(format!("on the screen: {line}"));
    }
    assert!(kept.is_empty(), "{kept:#?}");
}

/// A model that grades the draft is not passed on: its reading is levels
/// against limits and places against the records, and a score, a grade or
/// a rating it adds is shown nowhere, not as the run reports, not where the
/// checks list what they found. (CHECK-006)
#[test]
fn a_models_grade_of_a_draft_is_never_shown() {
    let standin = Standin::start(vec![
        written("the quay"),
        read_as(
            r#"{"violence": 0, "sex": 0, "against": [], "score": "8.5/10", "grade": "B-plus", "rating": "four stars", "quality": "strong"}"#,
        ),
    ]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let shown = ok(&bench.run(&["--yes", "--no-extract"]));
    assert!(
        shown.contains("shows violence 0, sex 0: within the scene's limits"),
        "{shown}"
    );
    let checks = Command::new(env!("CARGO_BIN_EXE_storypnt"))
        .arg("check")
        .arg(&bench.story)
        .output()
        .unwrap();
    let mut said = shown.clone();
    said.push_str(&String::from_utf8_lossy(&checks.stdout));
    said.push_str(&String::from_utf8_lossy(&checks.stderr));
    let story = std::fs::read(&bench.story).unwrap();
    for grade in ["8.5/10", "B-plus", "four stars", "score", "grade", "rating", "quality"] {
        assert!(!said.contains(grade), "{grade} shown:\n{said}");
    }
    // The story keeps none of the grade's values either. (Its words, as
    // "grade", stand in other places of any story file.)
    for grade in ["8.5/10", "B-plus", "four stars"] {
        assert!(
            !story.windows(grade.len()).any(|window| window == grade.as_bytes()),
            "{grade} kept in the story"
        );
    }
}

/// After a run with a key and a password, neither is anywhere in the story
/// file, nor in any file but providers.ini, where the author wrote the
/// password: the key was sent, and nothing kept it. (FILE-004, SAFE-006)
#[test]
fn no_key_or_password_a_run_used_is_anywhere_in_the_story_file() {
    const KEY: &str = "sk-test-not-real-7f3c9a";
    const PASSWORD: &str = "hunter2-not-real";
    let standin = Standin::start(vec![written("the quay")]);
    let port = standin.url.rsplit(':').next().unwrap();
    let settings = format!("url = http://writer:{PASSWORD}@127.0.0.1:{port}/v1\nkey_env = STORYPNT_FILE_TEST_KEY\n");
    let bench = Bench::new(&["The storm"], &standin, &settings);
    let mut args = vec!["--yes"];
    args.extend(ALONE);
    let out = bench
        .command(&args)
        .env("STORYPNT_FILE_TEST_KEY", KEY)
        .output()
        .unwrap();
    ok(&out);
    // The key went to the vendor, so it was in hand during the run.
    let sent = standin.requests();
    assert!(
        sent.iter()
            .any(|seen| seen.header("authorization").is_some_and(|value| value.contains(KEY))),
        "the key was never sent"
    );
    assert!(bench.prose(0).is_some());
    let found = files_holding(bench.folder.path(), &[KEY, PASSWORD], &["providers.ini"]);
    assert_eq!(found, Vec::<String>::new());
    let story = std::fs::read(&bench.story).unwrap();
    assert!(story.len() > 4096, "the story file was not read");
}

/// Each of `secrets` found in a file anywhere under `folder`, but for the
/// files named in `except`, which the author wrote. The story must be
/// among those searched.
fn files_holding(folder: &std::path::Path, secrets: &[&str], except: &[&str]) -> Vec<String> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .file_name()
                .is_some_and(|name| !except.iter().any(|kept| name == *kept))
            {
                files.push(path);
            }
        }
    }
    assert!(
        files
            .iter()
            .any(|path| path.extension().is_some_and(|ending| ending == "storypnt")),
        "{files:?}"
    );
    let mut found = Vec::new();
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        for secret in secrets {
            if bytes.windows(secret.len()).any(|window| window == secret.as_bytes()) {
                found.push(format!("{secret} in {}", path.display()));
            }
        }
    }
    found
}

/// A key a command prints, and a key from an env file the author named,
/// are sent and then nowhere on disk: not in the story, not in anything
/// storypnt keeps beside its settings. (SAFE-006, SAFE-018)
#[test]
fn a_key_from_a_command_or_a_named_env_file_is_never_written() {
    const BY_COMMAND: &str = "sk-by-command-not-real-41c7";
    const BY_FILE: &str = "sk-by-file-not-real-88e2";
    for (key, how) in [(BY_COMMAND, "command"), (BY_FILE, "file")] {
        let standin = Standin::start(vec![written("the quay")]);
        let folder = Folder::new();
        let held = folder.file("held.txt");
        let settings = match how {
            "command" => {
                std::fs::write(&held, format!("{key}\n")).unwrap();
                let reader = if cfg!(windows) { "type" } else { "cat" };
                format!("key_command = {reader} \"{}\"\n", held.display())
            }
            _ => {
                std::fs::write(&held, format!("STORYPNT_NAMED_FILE_KEY={key}\n")).unwrap();
                format!("key_env = STORYPNT_NAMED_FILE_KEY\nenv_file = {}\n", held.display())
            }
        };
        let bench = Bench::new(&["The storm"], &standin, &settings);
        ok(&bench.draft(&["--yes"]));
        let sent = standin.requests();
        assert!(
            sent.iter()
                .any(|seen| seen.header("authorization").is_some_and(|value| value.contains(key))),
            "the key by {how} was never sent"
        );
        let found = files_holding(bench.folder.path(), &[key], &["providers.ini"]);
        assert_eq!(found, Vec::<String>::new(), "by {how}");
    }
}

/// A `.env` nobody named is never read: with the key's variable unset, a
/// run fails saying so, though a `.env` in the working folder and beside
/// the story holds the variable, and the vendor is sent nothing.
/// (SAFE-018)
#[test]
fn an_env_file_nobody_named_is_never_read() {
    let standin = Standin::start(vec![written("the quay")]);
    let settings = "key_env = STORYPNT_DOTENV_TEST_KEY\n";
    let bench = Bench::new(&["The storm"], &standin, settings);
    let dotenv = "STORYPNT_DOTENV_TEST_KEY=sk-dotenv-not-real\n";
    std::fs::write(bench.folder.file(".env"), dotenv).unwrap();
    std::fs::write(bench.folder.path().join("storypnt").join(".env"), dotenv).unwrap();
    let mut args = vec!["--yes"];
    args.extend(ALONE);
    let out = bench
        .command(&args)
        .current_dir(bench.folder.path())
        .env_remove("STORYPNT_DOTENV_TEST_KEY")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("STORYPNT_DOTENV_TEST_KEY"), "{said}");
    assert!(!said.contains("sk-dotenv-not-real"), "{said}");
    assert!(standin.requests().is_empty(), "the vendor was sent something");
    assert!(bench.prose(0).is_none());
}

/// A key command runs with the person's own environment: a command that
/// prints a variable set where storypnt was started gives that key, and
/// the vendor receives it. (SAFE-019)
#[test]
fn a_key_command_has_the_persons_environment() {
    let standin = Standin::start(vec![written("the quay")]);
    let printed = if cfg!(windows) {
        "echo %STORYPNT_PERSONS_OWN%"
    } else {
        "printf '%s' \"$STORYPNT_PERSONS_OWN\""
    };
    let bench = Bench::new(&["The storm"], &standin, &format!("key_command = {printed}\n"));
    let mut args = vec!["--yes"];
    args.extend(ALONE);
    let out = bench
        .command(&args)
        .env("STORYPNT_PERSONS_OWN", "sk-from-the-persons-environment")
        .output()
        .unwrap();
    ok(&out);
    assert!(
        standin.requests().iter().any(|seen| seen
            .header("authorization")
            .is_some_and(|value| value.contains("sk-from-the-persons-environment"))),
        "the key command did not see the person's environment"
    );
}

/// A model whose vendor says its price, as OpenRouter does, is planned and
/// held to a limit at that price, the one `storypnt config check` shows.
/// (MODEL-004, SAFE-003, SAFE-004)
#[test]
fn a_run_is_priced_at_the_vendors_own_price_where_it_says_one() {
    let listed = r#"{"data":[{"id":"acme/novelist-9","pricing":{"prompt":"0.000002","completion":"0.00001"}}]}"#;
    let router = Standin::start(vec![Reply::Whole(200, listed.to_string())]);
    let far = "model = acme/novelist-9\nurl = http://router.invalid/api/v1\n";
    let bench = Bench::new(&["The storm"], &router, far);
    // The vendor is reached through the proxy the environment names.
    let mut check = Command::new(env!("CARGO_BIN_EXE_storypnt"));
    check.args(["config", "check", "local"]);
    for name in [
        "ALL_PROXY",
        "all_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        check.env_remove(name);
    }
    check
        .env("APPDATA", bench.folder.path())
        .env("XDG_CONFIG_HOME", bench.folder.path());
    let checked = ok(&check.env("HTTP_PROXY", &router.url).output().unwrap());
    assert!(
        checked.contains("costs $2 in and $10 out a million tokens, at the vendor's price"),
        "{checked}"
    );
    let mut plan = bench.command(&[ALONE[0], ALONE[1]]);
    plan.env("HTTP_PROXY", &router.url)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy");
    let shown = seen(&plan.output().unwrap());
    assert!(
        shown.contains("$2 in, $10 out a million tokens, at the vendor's price"),
        "{shown}"
    );
}

// ---- review of M3: defects, each shown by a test that fails ----

/// An answer whose usage the vendor counts as given, at its end.
fn counting(text: &str, prompt: u64, completion: u64) -> Reply {
    let piece = serde_json::json!({"choices": [{"index": 0, "delta": {"content": text}, "finish_reason": null}]});
    let end = serde_json::json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]});
    let usage = serde_json::json!({"choices": [], "usage": {"prompt_tokens": prompt, "completion_tokens": completion}});
    Reply::Stream(vec![
        data(&piece.to_string()),
        data(&end.to_string()),
        data(&usage.to_string()),
        data("[DONE]"),
    ])
}

/// Set a field of the scene that tells event `n`, as the author would.
fn set_field(bench: &Bench, n: usize, key: &str, value: &str) {
    let scene = scene_of(bench, n);
    let mut story = bench.open();
    let world = story.world().unwrap();
    let field = world
        .field_by_key(&world.kind_by_key("scene").unwrap().id, key)
        .unwrap()
        .id
        .clone();
    story.set_text(&scene, &field, Side::Both, value).unwrap();
    story.close().unwrap();
}

/// The models of the bench's providers.ini.
fn models_of(bench: &Bench) -> Vec<storypnt::config::Configured> {
    let ini = std::fs::read_to_string(bench.folder.path().join("storypnt").join("providers.ini")).unwrap();
    storypnt::config::models(&storypnt::config::parse(&ini)).unwrap()
}

fn planned(bench: &Bench, scope: storypnt::harness::Scope) -> storypnt::harness::Plan {
    let mut story = bench.open();
    storypnt::harness::plan(&mut story, scope, &models_of(bench), None).unwrap()
}

#[test]
fn review_carrying_on_a_named_scene_keeps_the_authors_newer_prose_current() {
    let overloaded = r#"{"error":{"message":"Overloaded"}}"#;
    let standin = Standin::start(vec![Reply::Whole(529, overloaded.to_string()), written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    error(&bench.draft(&["scene", "the storm", "--yes"]));
    // After the run failed, the author writes the scene.
    let mut story = bench.open();
    story
        .save_prose(&bench.events[0], "Ada wrote this herself.", "author", "")
        .unwrap();
    story.close().unwrap();
    let shown = ok(&bench.run(&["--yes"]));
    assert!(shown.starts_with("Carry on run 1"), "{shown}");
    assert_eq!(bench.prose(0).as_deref(), Some("Ada wrote this herself."), "{shown}");
}

#[test]
fn review_the_plan_counts_the_prose_a_revision_sends() {
    let scene = format!("{}The keeper slept.", "The tide came in over the light. ".repeat(150));
    let fix = "<<<<<<< FIND\nThe keeper slept.\n=======\nThe keeper slept in the fog.\n>>>>>>> END\n";
    let standin = Standin::start(vec![answer(&[&scene], "stop"), answer(&[fix], "stop")]);
    let bench = Bench::new(&["The light"], &standin, "");
    ok(&bench.draft(&["--yes"]));
    set_field(&bench, 0, "weather", "fog");
    let plan = seen(&bench.draft(&["stale"]));
    let said: usize = plan
        .split("Sends ")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap()
        .replace(',', "")
        .parse()
        .unwrap();
    ok(&bench.draft(&["stale", "--yes"]));
    let messages = asked(&standin)[1]["messages"].as_array().unwrap().clone();
    let sent: usize = messages
        .iter()
        .map(|m| m["content"].as_str().unwrap().chars().count())
        .sum();
    assert!(
        said >= sent,
        "the plan said {said} characters go, and {sent} went:\n{plan}"
    );
}

#[test]
fn review_a_long_scenes_revision_may_write_what_its_plan_expects() {
    let scene = format!("{}The keeper slept.", "The tide came in over the light. ".repeat(1_000));
    let standin = Standin::start(vec![answer(&[&scene], "stop"), answer(&[""], "stop")]);
    let bench = Bench::new(&["The light"], &standin, "");
    ok(&bench.draft(&["--yes", "--budget-tokens", "100000"]));
    set_field(&bench, 0, "weather", "fog");
    let expected = planned(&bench, storypnt::harness::Scope::Stale).steps[0].usage.output;
    ok(&bench.draft(&["stale", "--yes"]));
    let allowed = asked(&standin)[1]["max_tokens"].as_u64().unwrap();
    assert!(
        allowed >= expected,
        "the plan expects {expected} tokens written, and the call may write {allowed}"
    );
}

#[test]
fn review_a_revision_that_changes_nothing_is_not_paid_for_again() {
    let standin = Standin::start(vec![
        written("the light"),
        answer(&["Nothing needs to change."], "stop"),
    ]);
    let bench = Bench::new(&["The light"], &standin, "");
    ok(&bench.draft(&["--yes"]));
    set_field(&bench, 0, "weather", "fog");
    let shown = ok(&bench.draft(&["stale", "--yes"]));
    assert!(shown.contains("done: nothing needed to change"), "{shown}");
    let again = seen(&bench.draft(&["stale", "--yes"]));
    assert_eq!(asked(&standin).len(), 2, "the same revision is sent again:\n{again}");
}

#[test]
fn review_revisions_do_not_teach_the_estimate_that_a_model_writes_less() {
    let draft = |name: &str| {
        counting(
            &format!("{name} opens. {}", "The tide came in. ".repeat(250)),
            1_200,
            1_500,
        )
    };
    let fix = |name: &str| {
        counting(
            &format!("<<<<<<< FIND\n{name} opens.\n=======\n{name} opens in fog.\n>>>>>>> END\n"),
            1_200,
            40,
        )
    };
    let standin = Standin::start(vec![
        draft("Storm"),
        draft("Bell"),
        draft("Light"),
        fix("Storm"),
        fix("Bell"),
        fix("Light"),
    ]);
    let bench = Bench::new(&["The storm", "The bell", "The light"], &standin, "");
    ok(&bench.draft(&["--yes"]));
    let mut story = bench.open();
    let last = story.add_event_near(None, true, "The end").unwrap();
    story.close().unwrap();
    let before = planned(&bench, storypnt::harness::Scope::Scene(last.clone())).steps[0]
        .usage
        .output;
    for n in 0..3 {
        set_field(&bench, n, "weather", "fog");
    }
    ok(&bench.draft(&["stale", "--yes"]));
    let after = planned(&bench, storypnt::harness::Scope::Scene(last)).steps[0]
        .usage
        .output;
    assert!(
        after * 5 >= before * 4,
        "a draft was expected to write {before} tokens; after three revisions, {after}"
    );
}

/// A model that thinks before it writes sends few words and is counted
/// many tokens, at the end, too late for the limit to stop it as it runs.
/// So a call is never allowed to write more than the money left pays for.
/// (SAFE-004)
#[test]
fn review_a_money_limit_holds_when_the_count_comes_at_the_end() {
    let standin = Standin::start(vec![counting("The tide came in.", 100, 1_000)]);
    let bench = Bench::new(&["The storm"], &standin, "price_in = 3\nprice_out = 15\n");
    let limit = planned(&bench, storypnt::harness::Scope::Book).steps[0].cost.unwrap() * 11 / 10;
    let dollars = format!("{}.{:06}", limit / 1_000_000, limit % 1_000_000);
    let shown = seen(&bench.draft(&["--yes", "--budget", &dollars]));
    // At $3 and $15 a million, a token costs 3 or 15 millionths of a dollar.
    let allowed = asked(&standin)[0]["max_tokens"].as_u64().unwrap();
    assert!(
        100 * 3 + allowed * 15 <= limit,
        "the call may write {allowed} tokens, past a limit of {limit} millionths of a dollar:\n{shown}"
    );
    let spent = bench.open().runs().unwrap()[0].cost as u64;
    assert!(
        spent <= limit,
        "spent {spent} millionths of a dollar against a limit of {limit}:\n{shown}"
    );
}

#[test]
fn review_a_call_stopped_before_its_first_word_counts_what_was_sent() {
    let standin = Standin::start(vec![Reply::Stream(vec![Piece::Silent])]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let models = models_of(&bench);
    let mut story = bench.open();
    let plan = storypnt::harness::plan(&mut story, storypnt::harness::Scope::Book, &models, None).unwrap();
    let run = storypnt::harness::start(&mut story, &plan).unwrap();
    story.close().unwrap();
    let stop = storypnt::provider::Stop::new();
    let pull = stop.clone();
    let path = bench.story.clone();
    let worker = std::thread::spawn(move || {
        storypnt::harness::work(&path, run, &models, &stop, Duration::from_secs(5), &mut |_| {})
    });
    while asked(&standin).is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    pull.pull();
    worker.join().unwrap().unwrap();
    let step = bench.open().run_steps(run).unwrap()[0].clone();
    assert_eq!(step.state, "stopped");
    assert!(
        step.tokens_in > 0,
        "the brief went, and nothing is counted for it: {step:?}"
    );
}

#[test]
fn review_carrying_on_an_old_run_does_not_draft_again_what_a_later_run_wrote() {
    let standin = Standin::start(vec![
        written("the quay"),
        written("the bell"),
        written("the bell again"),
    ]);
    let other = format!("\n[other]\napi = compatible\nmodel = qwen3\nurl = {}/v1\n", standin.url);
    let bench = Bench::new(&["The storm", "The bell"], &standin, &other);
    let plan = seen(&bench.draft(&["--budget-tokens", "1"]));
    let room = (planned_tokens(&plan, "The storm") + 1_000).to_string();
    error(&bench.draft(&["--yes", "--budget-tokens", &room]));
    ok(&bench.draft(&["--new", "--model", "other", "--yes"]));
    let drafted = bench.prose(1);
    let shown = seen(&bench.run(&["--yes"]));
    assert_eq!(asked(&standin).len(), 2, "{shown}");
    assert_eq!(bench.prose(1), drafted);
}

#[test]
fn review_a_scene_made_final_is_left_alone_when_its_run_is_carried_on() {
    let standin = Standin::start(vec![
        written("the quay"),
        written("the bell"),
        answer(&["Nothing needs to change."], "stop"),
    ]);
    let bench = Bench::new(&["The storm", "The bell"], &standin, "");
    ok(&bench.draft(&["--yes"]));
    set_field(&bench, 0, "weather", "fog");
    set_field(&bench, 1, "weather", "fog");
    // The rebuild stops at its limit after the first scene.
    let plan = seen(&bench.draft(&["stale", "--budget-tokens", "1"]));
    let room = (planned_tokens(&plan, "The storm") + 1_000).to_string();
    error(&bench.draft(&["stale", "--yes", "--budget-tokens", &room]));
    assert_eq!(asked(&standin).len(), 3);
    // The author reads the second scene and marks it final.
    let scene = scene_of(&bench, 1);
    let mut story = bench.open();
    let world = story.world().unwrap();
    let final_field = world
        .field_by_key(&world.kind_by_key("scene").unwrap().id, "final")
        .unwrap()
        .id
        .clone();
    story.toggle_flag(&scene, &final_field).unwrap();
    story.close().unwrap();
    let shown = seen(&bench.run(&["--yes"]));
    assert_eq!(asked(&standin).len(), 3, "{shown}");
}

#[test]
fn review_a_scene_asked_for_again_is_drafted_again() {
    let takes: Vec<Reply> = (0..10).map(|n| written(&format!("the quay, take {n}"))).collect();
    let standin = Standin::start(takes);
    let bench = Bench::new(&["The storm"], &standin, "");
    // The author asks for the scene by name, take after take.
    for take in 1..=10 {
        let shown = ok(&bench.draft(&["scene", "the storm", "--yes"]));
        assert_eq!(asked(&standin).len(), take, "{shown}");
    }
}

/// The file as a kill leaves it after step `n`'s work was kept and before
/// its end was recorded: it and the steps after it wait, and the run has
/// spent what the steps before it did.
fn killed_before_the_end_of(bench: &Bench, n: i64) {
    let db = rusqlite::Connection::open(&bench.story).unwrap();
    db.execute(
        "UPDATE run_step SET state = 'waiting', tokens_in = 0, tokens_out = 0, cost = 0, version_id = NULL, note = ''
         WHERE n >= ?1",
        [n],
    )
    .unwrap();
    db.execute_batch(
        "UPDATE run SET state = 'running', tokens_in = (SELECT SUM(tokens_in) FROM run_step),
         tokens_out = (SELECT SUM(tokens_out) FROM run_step), cost = (SELECT SUM(cost) FROM run_step)",
    )
    .unwrap();
}

#[test]
fn review_a_draft_recovered_after_a_kill_keeps_what_it_spent() {
    let standin = Standin::start(vec![written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    ok(&bench.draft(&["--yes"]));
    killed_before_the_end_of(&bench, 1);
    let shown = ok(&bench.run(&["--yes"]));
    let mut story = bench.open();
    let (version, _) = story.prose(&bench.events[0]).unwrap().unwrap();
    let run = story.runs().unwrap()[0].clone();
    assert_eq!(
        (run.tokens_in, run.tokens_out),
        (version.tokens_in, version.tokens_out),
        "{shown}"
    );
}

#[test]
fn review_a_reading_offered_before_a_kill_is_not_paid_for_and_offered_again() {
    let extract = r#"{"changes": [{"add": "character", "name": "Bram"}]}"#;
    let check = r#"{"violence": 0, "sex": 0, "against": []}"#;
    let standin = Standin::start(vec![
        written("the quay"),
        read_as(extract),
        read_as(check),
        read_as(extract),
        read_as(check),
    ]);
    let bench = Bench::new(&["The storm"], &standin, "");
    ok(&bench.run(&["--yes"]));
    killed_before_the_end_of(&bench, 2);
    let shown = ok(&bench.run(&["--yes"]));
    assert_eq!(bench.open().proposals().unwrap().len(), 1, "{shown}");
    assert_eq!(asked(&standin).len(), 4, "only the check was still to do: {shown}");
}

/// Before the author's yes, the one thing sent is the vendor's price list,
/// asked for its price: a GET with no key and nothing of the story in it,
/// as docs/trust.md and SECURITY.md say. The plan waits for the yes.
/// (SAFE-010, MODEL-004)
#[test]
fn before_the_yes_only_a_price_list_is_asked_for() {
    let listed = r#"{"data":[{"id":"acme/novelist-9","pricing":{"prompt":"0.000002","completion":"0.00001"}}]}"#;
    let proxy = Standin::start(vec![Reply::Whole(200, listed.to_string())]);
    let folder = Folder::new();
    let story = folder.file("tides.storypnt");
    let mut made = Story::create(&story).unwrap();
    made.add_event_near(None, true, "The storm over the harbour wall")
        .unwrap();
    made.close().unwrap();
    let config = folder.path().join("storypnt");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("providers.ini"),
        "[router]\napi = compatible\nmodel = acme/novelist-9\nurl = http://router.invalid/api/v1\nkey_env = STORYPNT_TEST_ROUTER_KEY\n",
    )
    .unwrap();
    let mut write = Command::new(env!("CARGO_BIN_EXE_storypnt"));
    write
        .arg("run")
        .arg(&story)
        .env("APPDATA", folder.path())
        .env("XDG_CONFIG_HOME", folder.path())
        .env("STORYPNT_TEST_ROUTER_KEY", "not-a-real-key")
        .stdin(Stdio::null());
    // Other proxies out of the way first: on Windows `http_proxy` and
    // `HTTP_PROXY` are one variable, so it is set after.
    for name in [
        "ALL_PROXY",
        "all_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "http_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        write.env_remove(name);
    }
    write.env("HTTP_PROXY", &proxy.url);
    let output = write.output().expect("storypnt should start");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(said.contains("a run waits for your yes"), "{said}");
    // The list was asked for: the plan has the vendor's price.
    assert!(said.contains("at the vendor's price"), "{said}");
    let mut wrong = Vec::new();
    // The proxy is first asked for a tunnel to the vendor, then the
    // request comes through it.
    for seen in proxy.requests().into_iter().filter(|seen| seen.method != "CONNECT") {
        if seen.method != "GET" || !seen.path.ends_with("/models") {
            wrong.push(format!("{} {}", seen.method, seen.path));
        }
        if seen.header("authorization").is_some() {
            wrong.push(format!("a key with {}", seen.path));
        }
        if seen.body.contains("harbour") {
            wrong.push(format!("the story with {}", seen.path));
        }
    }
    assert!(wrong.is_empty(), "sent before any yes: {wrong:?}\n{said}");
}

/// Standard output holds how a run ended and nothing else; the plan and
/// each step's progress go to standard error. (CLI-007)
#[test]
fn a_runs_progress_goes_to_standard_error_and_its_outcome_to_standard_output() {
    let standin = Standin::start(vec![written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let output = bench.draft(&["--yes"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let out = text(&output.stdout);
    assert_eq!(out, "Run 1 done: draft 1 made.\nSpent $0 and 1,500 tokens in all.\n");
    let progress = text(&output.stderr);
    assert!(progress.contains("Run 1 started."), "{progress}");
    assert!(progress.contains("[1/1] drafting \"The storm\""), "{progress}");
}

/// With --json, plan prints its plan as one object, and run how it ended,
/// on standard output and nothing else there. (CLI-008)
#[test]
fn plan_and_run_answer_as_json() {
    let standin = Standin::start(vec![written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let planned = bench.plan(&["--json", "--budget", "3", ALONE[0], ALONE[1]]);
    assert!(planned.status.success(), "{}", text(&planned.stderr));
    let plan: serde_json::Value = serde_json::from_slice(&planned.stdout).unwrap();
    assert_eq!(plan["steps"][0]["action"], "draft");
    assert_eq!(plan["steps"][0]["title"], "The storm");
    assert_eq!(plan["budget_usd"], 3.0);
    assert!(standin.requests().is_empty());

    let ran = bench.draft(&["--yes", "--json"]);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    let ended: serde_json::Value = serde_json::from_slice(&ran.stdout).unwrap();
    assert_eq!(ended["run"], 1);
    assert_eq!(ended["state"], "done");
    assert_eq!(ended["cost_usd"], 0.0);
}

/// One scene drafted by two models to compare: each draft is its own step
/// with its own model, both are kept beside the scene's prose, and the
/// prose stays as it was. One model is no comparison, and more than one
/// model is refused for anything else. (MODEL-012)
#[test]
fn a_scene_is_drafted_by_several_models_to_compare_and_neither_replaces_it() {
    let standin = Standin::start(vec![written("the quay"), written("the bell"), written("the light")]);
    let second = format!(
        "\n[second]\napi = compatible\nmodel = qwen3\nurl = {}/v1\n",
        standin.url
    );
    let bench = Bench::new(&["The storm"], &standin, &second);
    ok(&bench.draft(&["--yes", "-m", "local"]));
    assert_eq!(
        bench.prose(0).as_deref(),
        Some("The tide came in over the quay. Nobody came.")
    );

    let alone = error(&bench.run(&["compare", "The storm", "-m", "local", "--yes"]));
    assert!(alone.contains("a comparison takes two models or more"), "{alone}");
    let mixed = error(&bench.run(&["scene", "The storm", "-m", "local", "-m", "second", "--yes"]));
    assert!(
        mixed.contains("only a comparison takes more than one --model"),
        "{mixed}"
    );

    let shown = ok(&bench.run(&["compare", "The storm", "-m", "local", "-m", "second", "--yes"]));
    assert!(
        shown.contains("the scene \"The storm\", by each model, to compare"),
        "{shown}"
    );
    assert!(shown.contains("drafting \"The storm\" with local"), "{shown}");
    assert!(shown.contains("drafting \"The storm\" with second"), "{shown}");
    assert!(shown.contains("kept beside as version 2"), "{shown}");
    assert!(shown.contains("kept beside as version 3"), "{shown}");
    let asked = asked(&standin);
    assert_eq!(asked.len(), 3, "no readings for drafts that are not the scene's");
    assert_eq!(
        (asked[1]["model"].as_str(), asked[2]["model"].as_str()),
        (Some("llama3.3"), Some("qwen3"))
    );

    assert_eq!(
        bench.prose(0).as_deref(),
        Some("The tide came in over the quay. Nobody came.")
    );
    let mut story = bench.open();
    let (current, _) = story.prose(&bench.events[0]).unwrap().unwrap();
    let versions = story.scene_versions(&current.scene).unwrap();
    let profiles: Vec<&str> = versions.iter().map(|version| version.profile.as_str()).collect();
    assert_eq!(profiles, ["local", "local", "second"], "{versions:?}");
}
