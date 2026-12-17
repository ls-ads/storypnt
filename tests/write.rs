//! `storypnt write`, run as a person or a script would run it, against a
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
        let mut command = Command::new(env!("CARGO_BIN_EXE_storypnt"));
        command
            .arg("write")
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

    fn write(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("storypnt should start")
    }

    /// `write` for a run that only writes, with no readings after.
    fn draft(&self, args: &[&str]) -> Output {
        let mut args = args.to_vec();
        args.extend(ALONE);
        self.write(&args)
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

fn ok(output: &Output) -> String {
    assert!(
        output.status.success(),
        "failed: {}\n{}",
        text(&output.stderr),
        text(&output.stdout)
    );
    text(&output.stdout)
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

#[test]
fn nothing_is_sent_without_a_yes() {
    let standin = Standin::start(vec![written("the quay")]);
    let bench = Bench::new(&["The storm"], &standin, "");
    let refused = error(&bench.write(&[]));
    assert!(refused.contains("a run waits for your yes: add --yes"), "{refused}");
    assert!(standin.requests().is_empty());
    assert!(bench.open().runs().unwrap().is_empty());
}

#[test]
fn a_run_stops_cleanly_at_its_limit_and_says_so() {
    let standin = Standin::start(vec![written("the quay"), written("the bell")]);
    let priced = "price_in = 3\nprice_out = 15\n";
    let bench = Bench::new(&["The storm", "The bell"], &standin, priced);
    let shown = text(&bench.draft(&["--yes", "--limit", "0.0001"]).stdout);
    assert!(shown.contains("Estimate: $0."), "{shown}");
    assert!(shown.contains("Stops at $0.0001 or"), "{shown}");
    assert!(
        shown.contains("Run 1 stopped: \"The storm\" would pass the limit"),
        "{shown}"
    );
    assert!(
        !shown.contains("[1/2]"),
        "a step stopped before it began is not shown as begun: {shown}"
    );
    assert!(standin.requests().is_empty(), "nothing is sent past the limit");

    // A token limit with room for one scene but not two.
    let bench = Bench::new(&["The storm", "The bell"], &standin, "");
    let plan = text(&bench.draft(&["--limit-tokens", "1"]).stdout);
    let per_scene = planned_tokens(&plan, "The storm");
    // The stand-in counts 1,500 tokens for each answer: room for the first
    // scene's estimate, and not for the second's after the first.
    let room = (per_scene + 1_000).to_string();
    let output = bench.draft(&["--yes", "--limit-tokens", &room]);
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
    let plan = text(&bench.draft(&["--limit-tokens", "1"]).stdout);
    let room = (planned_tokens(&plan, "The storm") + 100).to_string();
    let failed = error(&bench.draft(&["--yes", "--limit-tokens", &room]));
    assert!(failed.contains("run 1 stopped: reached the limit of"), "{failed}");
    assert!(
        bench.prose(0).is_none(),
        "nothing of an answer stopped part way is kept"
    );
    let story = bench.open();
    let steps = story.run_steps(1).unwrap();
    assert_eq!(steps[0].state, "stopped");
    assert!(steps[0].note.starts_with("reached the limit of"), "{}", steps[0].note);
    // The vendor worked on it before the stop, though it sent no count.
    assert!(steps[0].tokens_in > 0 && steps[0].tokens_out > 0, "{:?}", steps[0]);
    story.close().unwrap();

    // Carried on with the default limit, it finishes.
    let shown = ok(&bench.write(&["--yes"]));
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
fn a_scene_named_is_drafted_and_nothing_else() {
    let standin = Standin::start(vec![written("the bell")]);
    let bench = Bench::new(&["The storm", "The bell"], &standin, "");
    let shown = ok(&bench.draft(&["scene", "the bell", "--yes"]));
    assert!(shown.starts_with("Draft the scene \"The bell\"."), "{shown}");
    assert_eq!((bench.prose(0).is_some(), bench.prose(1).is_some()), (false, true));
    let missing = error(&bench.write(&["chapter", "Nowhere"]));
    assert!(missing.contains("there is no chapter called \"Nowhere\""), "{missing}");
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

    let started_again = error(&bench.write(&["book", "--yes"]));
    assert!(
        started_again.contains("run 1 (the book) has not finished"),
        "{started_again}"
    );
    let shown = ok(&bench.write(&["--yes"]));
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
    let plan = text(&bench.write(&[]).stdout);
    assert!(plan.contains("1 scene: 1 to draft."), "{plan}");
    assert!(
        plan.contains("Then read: 1 for what is new, 1 against limits and records."),
        "{plan}"
    );
    assert!(plan.contains("extract  \"The storm\" with local"), "{plan}");
    let plan = text(&bench.write(&["--no-extract"]).stdout);
    assert!(plan.contains("Then read: 1 against limits and records."), "{plan}");
    assert!(!plan.contains("extract  "), "{plan}");
    assert!(standin.requests().is_empty());

    let shown = ok(&bench.write(&["--yes"]));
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
    let shown = ok(&bench.write(&["--yes"]));
    assert!(
        shown.contains("done: 1 change offered in Review; 1 left out"),
        "{shown}"
    );
    let mut story = bench.open();
    let steps = story.run_steps(1).unwrap();
    assert!(steps[1].note.contains("\n- left out: "), "{}", steps[1].note);
    assert_eq!(story.proposals().unwrap().len(), 1);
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
    let shown = ok(&bench.write(&["--yes"]));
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
    let failed = error(&bench.write(&["--yes"]));
    assert!(failed.contains("run 1 failed"), "{failed}");
    assert_eq!(
        states(&bench),
        ["failed", "failed", "failed", "failed", "waiting", "waiting"]
    );

    // Carried on, each scene is written and then read, and the plan says
    // so before anything is sent.
    let shown = ok(&bench.write(&["--yes"]));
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
    let refused = error(&bench.write(&["premise", "--yes"]));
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

    let shown = ok(&bench.write(&["premise", "--yes"]));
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
    let plan = text(&run(&["--limit-tokens", "1", ALONE[0], ALONE[1]]).stdout);
    // Room for both scenes as planned; the first then thinks far longer.
    let room = planned_tokens(&plan, "The storm") + planned_tokens(&plan, "The bell") + 1_000;
    let failed = error(&run(&[
        "--yes",
        "--limit-tokens",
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
    let shown = text(&plan.output().unwrap().stdout);
    assert!(
        shown.contains("$2 in, $10 out a million tokens, at the vendor's price"),
        "{shown}"
    );
}
