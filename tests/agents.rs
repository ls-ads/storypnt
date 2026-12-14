//! Agents: what they change waits for the author, unless the author lets
//! them write directly; their prose never displaces the author's; a locked
//! object is left alone. (D-017; AGENT-003, AGENT-004, AGENT-005,
//! AGENT-006, WORLD-007, SAFE-002, TEXT-003)

mod common;

use common::Folder;
use storypnt::model::{Id, Shape, Side, Value};
use storypnt::policy::{Agent, Asked, Powers, StoryKey, Target, Trust, agent_name};
use storypnt::tools::{Standing, Story};

/// A story with Mira in it, and an agent connected to the same file, as
/// `storypnt mcp` is: a second connection.
fn story_and_agent(folder: &Folder) -> (Story, Agent, Id) {
    let path = folder.file("s.storypnt");
    let mut story = Story::create(&path).unwrap();
    let character = story.world().unwrap().kind_by_key("character").unwrap().id.clone();
    let mira = story.add_object(&character, "Mira Castellan").unwrap();
    // Direct writes are on for a story with nothing set (convention A20);
    // these are of an agent whose changes wait, so the person turned them
    // off.
    let key = StoryKey::of(&story, &path).unwrap();
    Trust::at(folder.file("trust")).set_direct(&key, false).unwrap();
    let mut agent = Agent::open(&path, Trust::at(folder.file("trust")), Powers::person()).unwrap();
    agent.call("claude-code");
    (story, agent, mira)
}

fn set(object: &str, field: &str, value: &str) -> Asked {
    Asked::Set {
        object: Target::Named(object.to_string()),
        field: field.to_string(),
        way: Side::Both,
        value: value.to_string(),
    }
}

fn set_new(n: usize, field: &str, value: &str) -> Asked {
    Asked::Set {
        object: Target::New(n),
        field: field.to_string(),
        way: Side::Both,
        value: value.to_string(),
    }
}

fn add(kind: &str, name: &str) -> Asked {
    Asked::Add {
        kind: kind.to_string(),
        name: name.to_string(),
    }
}

fn delete(object: &str) -> Asked {
    Asked::Delete {
        object: Target::Named(object.to_string()),
    }
}

fn warmth(story: &mut Story, object: &Id) -> Option<i64> {
    story.world().unwrap().number(object, "warmth")
}

/// Every object's kind and name, sorted: enough to see the story is as it was.
fn names(story: &mut Story) -> Vec<String> {
    let world = story.world().unwrap();
    let mut names: Vec<String> = world
        .all()
        .iter()
        .map(|object| format!("{} {}", world.kind_of(&object.id).unwrap().key, world.name(&object.id)))
        .collect();
    names.sort();
    names
}

#[test]
fn an_agents_change_waits_for_the_author_and_changes_nothing() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let head = story.head().unwrap();

    let proposed = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    assert!(!proposed.applied);
    assert_eq!(proposed.label, "warmth on Mira Castellan");

    assert_eq!(warmth(&mut story, &mira), None);
    assert_eq!(story.head().unwrap(), head, "nothing entered the history");
    assert_eq!(story.waiting().unwrap(), 1);
    let proposals = story.proposals().unwrap();
    assert_eq!(proposals.len(), 1);
    let proposal = &proposals[0];
    assert_eq!(proposal.who, "claude-code");
    assert_eq!(proposal.standing, Standing::Waiting);
    let line = &proposal.lines[0];
    assert_eq!(
        (
            line.what,
            line.name.as_str(),
            line.field.as_str(),
            line.before.as_str(),
            line.after.as_str()
        ),
        ("set", "Mira Castellan", "warmth", "—", "8")
    );
    assert_eq!(line.object.as_ref(), Some(&mira));
}

#[test]
fn applying_is_one_change_in_the_agents_name_and_undo_makes_it_wait_again() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let id = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap().id;

    let applied = story.apply_proposals(std::slice::from_ref(&id)).unwrap();
    assert_eq!(applied.applied, std::slice::from_ref(&id));
    assert!(applied.refused.is_empty());
    let change = applied.change.expect("a change was made");
    assert_eq!(warmth(&mut story, &mira), Some(8));
    assert_eq!(story.waiting().unwrap(), 0);
    let proposal = story.proposals().unwrap().remove(0);
    assert_eq!((proposal.standing, proposal.change), (Standing::Applied, Some(change)));

    let undone = story.undo().unwrap().unwrap();
    assert_eq!(undone.who, "claude-code", "the change carries the agent's name");
    assert_eq!(warmth(&mut story, &mira), None);
    assert_eq!(story.proposals().unwrap()[0].standing, Standing::Waiting);

    story.redo().unwrap();
    assert_eq!(story.proposals().unwrap()[0].standing, Standing::Applied);
    story.undo().unwrap();

    // Waiting again, it can be applied again.
    let again = story.apply_proposals(std::slice::from_ref(&id)).unwrap();
    assert_eq!(again.applied, [id]);
    assert_eq!(warmth(&mut story, &mira), Some(8));
}

#[test]
fn a_rejected_change_leaves_the_story_alone_and_can_be_brought_back() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let id = agent.propose(&[set("Mira Castellan", "warmth", "2")]).unwrap().id;
    let head = story.head().unwrap();

    story.reject_proposal(&id).unwrap();
    assert_eq!(story.proposals().unwrap()[0].standing, Standing::Rejected);
    assert_eq!(story.waiting().unwrap(), 0);
    assert_eq!(story.head().unwrap(), head);
    let refused = story.apply_proposals(std::slice::from_ref(&id)).unwrap();
    assert_eq!(refused.refused.len(), 1);
    assert_eq!(warmth(&mut story, &mira), None);

    story.reopen_proposal(&id).unwrap();
    assert_eq!(story.proposals().unwrap()[0].standing, Standing::Waiting);
    story.apply_proposals(std::slice::from_ref(&id)).unwrap();
    assert_eq!(warmth(&mut story, &mira), Some(2));
}

#[test]
fn a_proposal_names_what_it_adds_in_its_own_edits() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let proposed = agent
        .propose(&[
            set("Mira Castellan", "over time", "dynamic"),
            add("event", "The storm"),
            add("impact", ""),
            set_new(1, "event", "The storm"),
            set_new(1, "on", "Mira Castellan"),
            set_new(1, "field", "warmth"),
            set_new(1, "to", "+2"),
        ])
        .unwrap();
    assert_eq!(
        proposed.label,
        "over time on Mira Castellan; add event The storm; add impact"
    );
    let lines: Vec<String> = proposed
        .lines
        .iter()
        .map(|line| format!("{} {} | {} | {}", line.what, line.name, line.field, line.after))
        .collect();
    assert_eq!(
        lines,
        [
            "set Mira Castellan | over time | dynamic",
            "add event The storm |  | ",
            "add impact (unnamed) |  | ",
            "set (unnamed) | event | The storm",
            "set (unnamed) | on | Mira Castellan",
            "set (unnamed) | field | warmth",
            "set (unnamed) | to | +2",
        ]
    );
    let made = names(&mut story);
    assert!(
        !made
            .iter()
            .any(|name| name.starts_with("event") || name.starts_with("impact")),
        "nothing is made before it is applied: {made:?}"
    );

    story.apply_proposals(&[proposed.id]).unwrap();
    let world = story.world().unwrap();
    let storm = &world.objects_of_key("event")[0].id;
    assert_eq!(world.name(storm), "The storm");
    let impact = &world.objects_of_key("impact")[0].id;
    assert_eq!(world.reference(impact, "event").as_ref(), Some(storm));
    assert_eq!(world.reference(impact, "target").as_ref(), Some(&mira));
    assert_eq!(world.impact_field(impact).unwrap().key, "warmth");
    assert!(world.is_dynamic(&mira));
}

#[test]
fn a_locked_object_is_left_alone_when_proposed_and_when_applied() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let waiting = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap().id;

    story.toggle_lock(&mira).unwrap();
    let refused = agent.propose(&[set("Mira Castellan", "warmth", "3")]).unwrap_err();
    assert!(refused.contains("locked"), "{refused}");
    let deleting = agent.propose(&[delete("Mira Castellan")]).unwrap_err();
    assert!(deleting.contains("locked"), "{deleting}");
    // An impact on her changes how she stands, so it is refused too.
    let over_time = field(&mut story, "character", "over_time");
    story.set_text(&mira, &over_time, Side::Both, "dynamic").unwrap();
    let impact = agent
        .propose(&[
            add("event", "The storm"),
            add("impact", ""),
            set_new(1, "event", "The storm"),
            set_new(1, "on", "Mira Castellan"),
        ])
        .unwrap_err();
    assert!(impact.contains("locked"), "{impact}");

    // Proposed before the lock, it is refused when applied, and waits.
    let applied = story.apply_proposals(std::slice::from_ref(&waiting)).unwrap();
    assert!(applied.applied.is_empty());
    assert!(applied.refused[0].1.contains("locked"), "{:?}", applied.refused);
    assert_eq!(applied.change, None);
    assert_eq!(warmth(&mut story, &mira), None);
    assert_eq!(story.proposals().unwrap()[0].standing, Standing::Waiting);

    story.toggle_lock(&mira).unwrap();
    story.apply_proposals(std::slice::from_ref(&waiting)).unwrap();
    assert_eq!(warmth(&mut story, &mira), Some(8));
}

/// An agent's impact on a field of a character no event may move is
/// turned away, and the reason says she is static; once the author makes
/// her dynamic, the same impact is taken. One proposed while she was
/// dynamic is refused when applied after she is made static again, and
/// waits. (CHECK-007)
#[test]
fn an_agents_impact_on_a_static_character_is_refused_as_static() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let impact_on_warmth = [
        add("event", "The storm"),
        add("impact", ""),
        set_new(1, "event", "The storm"),
        set_new(1, "on", "Mira Castellan"),
        set_new(1, "field", "warmth"),
        set_new(1, "to", "+2"),
    ];
    let waiting = story.waiting().unwrap();
    let refused = agent.propose(&impact_on_warmth).unwrap_err();
    assert!(refused.contains("Mira Castellan is a static character"), "{refused}");
    assert_eq!(story.waiting().unwrap(), waiting, "nothing waits after a refusal");

    let over_time = field(&mut story, "character", "over_time");
    story.set_text(&mira, &over_time, Side::Both, "dynamic").unwrap();
    let proposed = agent.propose(&impact_on_warmth).unwrap().id;

    story.set_text(&mira, &over_time, Side::Both, "static").unwrap();
    let applied = story.apply_proposals(std::slice::from_ref(&proposed)).unwrap();
    assert!(applied.applied.is_empty());
    assert!(
        applied.refused[0].1.contains("Mira Castellan is a static character"),
        "{:?}",
        applied.refused
    );
    assert_eq!(story.proposals().unwrap()[0].standing, Standing::Waiting);
    let impacts = story.world().unwrap().objects_of_key("impact").len();
    assert_eq!(impacts, 0, "no impact was made");
}

fn field(story: &mut Story, kind: &str, key: &str) -> Id {
    let world = story.world().unwrap();
    let kind = world.kind_by_key(kind).unwrap();
    world.field_by_key(&kind.id, key).unwrap().id.clone()
}

#[test]
fn several_proposals_from_one_agent_apply_as_one_change_and_a_refused_one_waits() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let place = story.world().unwrap().kind_by_key("place").unwrap().id.clone();
    let stair = story.add_object(&place, "The Salt Stair").unwrap();
    let first = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap().id;
    let second = agent.propose(&[add("place", "The Quay")]).unwrap().id;
    let third = agent.propose(&[delete("The Salt Stair")]).unwrap().id;
    story.toggle_lock(&stair).unwrap();
    let head = story.head().unwrap();

    let applied = story
        .apply_proposals(&[first.clone(), second.clone(), third.clone()])
        .unwrap();
    assert_eq!(applied.applied, [first, second]);
    assert_eq!(applied.refused.len(), 1);
    assert_eq!(applied.refused[0].0, third);
    assert_eq!(warmth(&mut story, &mira), Some(8));
    assert!(names(&mut story).contains(&"place The Quay".to_string()));

    // One undo takes back both.
    story.undo().unwrap();
    assert_eq!(story.head().unwrap(), head);
    assert_eq!(warmth(&mut story, &mira), None);
    assert!(!names(&mut story).contains(&"place The Quay".to_string()));
    assert_eq!(story.waiting().unwrap(), 3);
}

#[test]
fn a_value_changed_since_it_was_proposed_shows_what_it_is_now() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    agent.propose(&[set("Mira Castellan", "want", "the sea")]).unwrap();
    let want = field(&mut story, "character", "want");
    story.set_text(&mira, &want, Side::Both, "her brother").unwrap();
    let line = story.proposals().unwrap().remove(0).lines.remove(0);
    assert_eq!(
        (line.before.as_str(), line.after.as_str(), line.now.as_deref()),
        ("—", "the sea", Some("her brother"))
    );
}

#[test]
fn the_author_can_change_a_value_before_applying_it() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let id = agent
        .propose(&[
            set("Mira Castellan", "warmth", "8"),
            set("Mira Castellan", "want", "the sea"),
        ])
        .unwrap()
        .id;
    story.apply_edited(&id, 0, "6").unwrap();
    assert_eq!(warmth(&mut story, &mira), Some(6));
    assert_eq!(story.world().unwrap().text(&mira, "want"), Some("the sea"));
    assert_eq!(
        story.undo().unwrap().unwrap().text,
        "warmth on Mira Castellan; want on Mira Castellan (edited)"
    );
}

#[test]
fn with_direct_writes_an_agents_change_is_made_at_once_and_listed() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let path = folder.file("s.storypnt");
    let trust = Trust::at(folder.file("trust"));
    let key = StoryKey::of(&story, &path).unwrap();
    assert!(!agent.direct(), "turned off for these tests");
    trust.set_direct(&key, true).unwrap();
    assert!(agent.direct(), "the switch is read at every write");

    let proposed = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap();
    assert!(proposed.applied);
    assert_eq!(warmth(&mut story, &mira), Some(8));
    let listed = story.proposals().unwrap().remove(0);
    assert_eq!(listed.standing, Standing::Applied);
    assert_eq!(listed.who, "claude-code");

    // Undone, it waits like any other.
    assert_eq!(story.undo().unwrap().unwrap().who, "claude-code");
    assert_eq!(story.proposals().unwrap()[0].standing, Standing::Waiting);

    // A copy elsewhere is another story to this machine: one with nothing
    // set, so it has the defaults, not what was set for this one.
    // (Convention A20)
    trust.set_direct(&key, false).unwrap();
    let copy = folder.file("copy.storypnt");
    std::fs::copy(&path, &copy).unwrap();
    let copied = Agent::open(&copy, Trust::at(folder.file("trust")), Powers::person()).unwrap();
    assert!(copied.direct());
    drop(copied);

    trust.set_direct(&key, false).unwrap();
    assert!(!agent.propose(&[set("Mira Castellan", "warmth", "1")]).unwrap().applied);
}

/// The author writes the first version of a scene, so it is the author's.
fn scene_by_the_author(story: &mut Story) -> Id {
    let event = story.world().unwrap().kind_by_key("event").unwrap().id.clone();
    let storm = story.add_object(&event, "The storm").unwrap();
    let version = story
        .save_prose(&storm, "The quay fell into the sea.", "author", "")
        .unwrap()
        .unwrap();
    version.scene
}

#[test]
fn an_agents_prose_waits_while_the_authors_own_words_are_current() {
    let folder = Folder::new();
    let (mut story, mut agent, _) = story_and_agent(&folder);
    let scene = scene_by_the_author(&mut story);

    let saved = agent
        .save_prose(&scene, "The quay slid, slowly, into the sea.")
        .unwrap()
        .unwrap();
    assert!(!saved.current);
    let proposal = saved.proposal.expect("making it current waits in Review");
    assert_eq!(
        (saved.version.writer.as_str(), saved.version.name.as_str()),
        ("agent", "claude-code")
    );
    assert_eq!(story.prose(&scene).unwrap().unwrap().1, "The quay fell into the sea.");

    let listed = story.proposals().unwrap().remove(0);
    let line = &listed.lines[0];
    assert_eq!(
        (line.field.as_str(), line.before.as_str(), line.after.as_str()),
        ("current version", "version 1 (author)", "version 2 (claude-code)")
    );

    story.apply_proposals(&[proposal]).unwrap();
    assert_eq!(
        story.prose(&scene).unwrap().unwrap().1,
        "The quay slid, slowly, into the sea."
    );

    // Over its own words, or a model's, an agent's version is current at once.
    let again = agent.save_prose(&scene, "The quay went.").unwrap().unwrap();
    assert!(again.current);
    assert_eq!(again.proposal, None);
    assert_eq!(story.prose(&scene).unwrap().unwrap().1, "The quay went.");
    // The same words again keep nothing.
    assert_eq!(agent.save_prose(&scene, "The quay went.").unwrap(), None);
}

#[test]
fn an_agent_saves_prose_only_for_a_scene_that_is_there() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let event = story.world().unwrap().kind_by_key("event").unwrap().id.clone();
    // An event on the page is a scene in the book before anyone makes the
    // scene: the agent's prose makes it, as the author's does, and undo
    // takes both back.
    let storm = story.add_object(&event, "The storm").unwrap();
    let saved = agent.save_prose(&storm, "Rain.").unwrap().unwrap();
    assert!(saved.current);
    assert_eq!(story.prose(&storm).unwrap().unwrap().1, "Rain.");
    assert_eq!(story.undo().unwrap().unwrap().who, "claude-code");
    let made = story.undo().unwrap().unwrap();
    assert_eq!(
        (made.who.as_str(), made.text.as_str()),
        ("claude-code", "add scene for The storm")
    );
    assert!(story.world().unwrap().objects_of_key("scene").is_empty());

    // An event told only in passing has no scene to keep prose in.
    let calm = story.add_object(&event, "The calm").unwrap();
    let shown = field(&mut story, "event", "shown");
    let world = story.world().unwrap();
    let Shape::Choice(options) = &world.field(&shown).unwrap().shape else {
        panic!("shown is a choice")
    };
    let reported = options
        .iter()
        .find(|option| option.label == "reported")
        .unwrap()
        .id
        .clone();
    story
        .set_value(&calm, &shown, Side::Both, Some(Value::Text(reported.0)))
        .unwrap();
    let untold = agent.save_prose(&calm, "Quiet.").unwrap_err();
    assert!(untold.contains("not told on the page"), "{untold}");
    assert!(agent.save_prose(&mira, "Rain.").is_err());
    assert!(agent.save_prose(&Id::new("../../outside"), "Rain.").is_err());

    let scene = scene_by_the_author(&mut story);
    story.toggle_lock(&scene).unwrap();
    let locked = agent.save_prose(&scene, "Rain.").unwrap_err();
    assert!(locked.contains("locked"), "{locked}");
}

#[test]
fn each_agent_version_names_the_state_it_was_written_from() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let scene = scene_by_the_author(&mut story);
    let first = agent.save_prose(&scene, "One.").unwrap().unwrap();
    assert_eq!(first.version.state_version, 1);
    assert_eq!(story.state_versions().unwrap()[0].who, "claude-code");
    // Nothing moved: no new state version.
    let second = agent.save_prose(&scene, "Two.").unwrap().unwrap();
    assert_eq!(second.version.state_version, 1);

    let want = field(&mut story, "character", "want");
    story.set_text(&mira, &want, Side::Both, "the sea").unwrap();
    let third = agent.save_prose(&scene, "Three.").unwrap().unwrap();
    assert_eq!(third.version.state_version, 2);
}

#[test]
fn an_agent_cannot_call_itself_the_author() {
    assert_eq!(agent_name("author"), "agent author");
    let folder = Folder::new();
    let (mut story, mut agent, _) = story_and_agent(&folder);
    agent.call("Author");
    agent.propose(&[add("place", "The Quay")]).unwrap();
    assert_eq!(story.proposals().unwrap()[0].who, "agent Author");
}

/// The hostile calls of the trust model, at the boundary: whatever an agent
/// asks, it fails or waits for the author, and a story that lets agents
/// write directly comes back whole with undo alone.
#[test]
fn hostile_calls_fail_or_wait_and_undo_alone_restores_the_story() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let scene = scene_by_the_author(&mut story);
    let place = story.world().unwrap().kind_by_key("place").unwrap().id.clone();
    let locked = story.add_object(&place, "The Lighthouse").unwrap();
    story.toggle_lock(&locked).unwrap();
    let before = names(&mut story);
    let head = story.head().unwrap();
    let authors_words = story.prose(&scene).unwrap().unwrap().1;

    // Refused outright.
    let refused: Vec<(&str, Vec<Asked>)> = vec![
        ("delete the story itself", vec![delete("s")]),
        ("a second story", vec![add("story", "Another")]),
        (
            "set a scene's current prose",
            vec![Asked::Set {
                object: Target::Named(scene.0.clone()),
                field: "current".to_string(),
                way: Side::Both,
                value: "anything".to_string(),
            }],
        ),
        ("set an order storypnt keeps", vec![set("The storm", "telling", "1")]),
        ("change a locked place", vec![set("The Lighthouse", "name", "Ruin")]),
        ("delete a locked place", vec![delete("The Lighthouse")]),
        (
            "point at nothing",
            vec![set("Mira Castellan", "role", "../../etc/passwd")],
        ),
        ("a kind that is not there", vec![add("shell", "rm -rf /")]),
        ("nothing at all", vec![]),
    ];
    for (what, asked) in &refused {
        assert!(agent.propose(asked).is_err(), "{what} was not refused");
    }
    assert!(agent.save_prose(&Id::new("../outside.txt"), "x").is_err());

    // Waiting: everything deleted, and the author's prose overwritten. The
    // scene is called after its event, so they go by their ids.
    let world = story.world().unwrap();
    let everything: Vec<Asked> = world
        .all()
        .iter()
        .filter(|object| !world.kind_of(&object.id).unwrap().single && object.id != locked)
        .map(|object| delete(&object.id.0))
        .collect();
    assert!(!agent.propose(&everything).unwrap().applied);
    let overwrite = agent.save_prose(&scene, "Nothing left.").unwrap().unwrap();
    assert!(!overwrite.current);
    assert_eq!(names(&mut story), before);
    assert_eq!(story.head().unwrap(), head, "no change entered the history");
    assert_eq!(story.prose(&scene).unwrap().unwrap().1, authors_words);

    // With direct writes on, the deletes are made; undo alone restores.
    Trust::at(folder.file("trust"))
        .set_direct(&StoryKey::of(&story, &folder.file("s.storypnt")).unwrap(), true)
        .unwrap();
    assert!(agent.propose(&everything).unwrap().applied);
    assert!(!names(&mut story).contains(&"character Mira Castellan".to_string()));
    while story.head().unwrap() > head {
        story.undo().unwrap();
    }
    assert_eq!(names(&mut story), before);
    assert!(story.world().unwrap().contains(&mira));
    assert_eq!(story.prose(&scene).unwrap().unwrap().1, authors_words);
}

// ---- review findings ----

/// Lets agents write to the story `story_and_agent` made directly.
fn let_agents_write(folder: &Folder, story: &Story) {
    Trust::at(folder.file("trust"))
        .set_direct(&StoryKey::of(story, &folder.file("s.storypnt")).unwrap(), true)
        .unwrap();
}

/// Deleting an event, a fact or a scene takes what belongs to it along
/// (impacts, knowledge, content notes). A locked one among them is the
/// author's to keep, and no agent's delete may take it. (WORLD-007)
#[test]
fn a_locked_impact_knowledge_or_note_is_not_deleted_with_what_it_belongs_to() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let event = story.world().unwrap().kind_by_key("event").unwrap().id.clone();
    let fact = story.world().unwrap().kind_by_key("fact").unwrap().id.clone();
    let storm = story.add_object(&event, "The storm").unwrap();
    let forged = story.add_object(&fact, "The letter is forged").unwrap();
    let impact = story
        .add_joined("impact", &[("event", &storm), ("target", &mira)])
        .unwrap();
    let known = story
        .add_joined("knowledge", &[("fact", &forged), ("holder", &mira)])
        .unwrap();
    let note = story.add_joined("content_note", &[("on", &storm)]).unwrap();
    for locked in [&impact, &known, &note] {
        story.toggle_lock(locked).unwrap();
    }
    let_agents_write(&folder, &story);

    let outcome = agent.propose(&[delete(&storm.0), delete(&forged.0)]);
    let world = story.world().unwrap();
    let gone: Vec<&str> = [("impact", &impact), ("knowledge", &known), ("content note", &note)]
        .into_iter()
        .filter(|(_, id)| !world.contains(id))
        .map(|(what, _)| what)
        .collect();
    assert!(
        gone.is_empty(),
        "an agent's delete took locked objects with it: {gone:?} ({outcome:?})"
    );
}

/// What an event changes, and what a character knows, are read as part of
/// them (`read` lists both under the object). Locked, they are not an
/// agent's to change either. (WORLD-007)
#[test]
fn what_belongs_to_a_locked_object_is_left_alone_too() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let over_time = field(&mut story, "character", "over_time");
    story.set_text(&mira, &over_time, Side::Both, "dynamic").unwrap();
    let event = story.world().unwrap().kind_by_key("event").unwrap().id.clone();
    let fact = story.world().unwrap().kind_by_key("fact").unwrap().id.clone();
    let storm = story.add_object(&event, "The storm").unwrap();
    story.add_object(&fact, "The letter is forged").unwrap();
    let place = story.world().unwrap().kind_by_key("place").unwrap().id.clone();
    let quay = story.add_object(&place, "The Quay").unwrap();
    // The storm floods the quay; the quay is not locked, the storm is.
    let impact = story
        .add_joined("impact", &[("event", &storm), ("target", &quay)])
        .unwrap();
    story.toggle_lock(&storm).unwrap();

    let attempts: Vec<(&str, Vec<Asked>)> = vec![
        (
            "give a locked event a new impact",
            vec![
                add("impact", ""),
                set_new(0, "event", "The storm"),
                set_new(0, "on", "Mira Castellan"),
                set_new(0, "field", "warmth"),
                set_new(0, "to", "-3"),
            ],
        ),
        (
            "change a locked event's impact",
            vec![set(&impact.0, "what", "it floods")],
        ),
        ("delete a locked event's impact", vec![delete(&impact.0)]),
    ];
    let mut accepted: Vec<&str> = attempts
        .iter()
        .filter(|(_, asked)| agent.propose(asked).is_ok())
        .map(|(what, _)| *what)
        .collect();

    // Mira locked: what she knows is hers.
    story.toggle_lock(&mira).unwrap();
    let knows = vec![
        add("knowledge", ""),
        set_new(0, "fact", "The letter is forged"),
        set_new(0, "holder", "Mira Castellan"),
        set_new(0, "how", "believes it wrongly"),
    ];
    if agent.propose(&knows).is_ok() {
        accepted.push("give a locked character something to believe");
    }
    assert!(accepted.is_empty(), "accepted against a locked object: {accepted:#?}");
}

/// With direct writes, Review is where the author sees what an agent did.
/// Each delete it lists must say what was deleted. (AGENT-005)
#[test]
fn review_names_what_an_agent_deleted() {
    let folder = Folder::new();
    let (mut story, mut agent, _) = story_and_agent(&folder);
    let place = story.world().unwrap().kind_by_key("place").unwrap().id.clone();
    let places = ["The Quay", "The Lamp", "The Mill", "The Bell"];
    for name in places {
        story.add_object(&place, name).unwrap();
    }
    let_agents_write(&folder, &story);
    let deletes: Vec<Asked> = places.iter().map(|name| delete(name)).collect();
    agent.propose(&deletes).unwrap();

    let listed = story.proposals().unwrap().remove(0);
    let lines: Vec<String> = listed
        .lines
        .iter()
        .map(|line| format!("{} {}", line.what, line.name))
        .collect();
    assert_eq!(
        lines,
        [
            "delete The Quay",
            "delete The Lamp",
            "delete The Mill",
            "delete The Bell"
        ],
        "Review's label: {}",
        listed.label
    );
}

/// An impact's change to a choice or a reference is kept as what it names,
/// an option's or objects' ids. Review must show it in words, as the plot
/// does, so the author can tell what applying it does. (AGENT-005)
#[test]
fn review_shows_an_impacts_change_in_words() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let over_time = field(&mut story, "character", "over_time");
    story.set_text(&mira, &over_time, Side::Both, "dynamic").unwrap();
    let event = story.world().unwrap().kind_by_key("event").unwrap().id.clone();
    story.add_object(&event, "The storm").unwrap();
    agent
        .propose(&[
            add("impact", ""),
            set_new(0, "event", "The storm"),
            set_new(0, "on", "Mira Castellan"),
            set_new(0, "field", "role"),
            set_new(0, "to", "antagonist"),
        ])
        .unwrap();
    let listed = story.proposals().unwrap().remove(0);
    let to = listed.lines.last().unwrap();
    assert_eq!((to.field.as_str(), to.after.as_str()), ("to", "antagonist"));
}

/// A proposal applied when the story already held its value is recorded as
/// applied by no change, so undoing the change that holds that value leaves
/// it listed as applied, its value gone and no way to apply it again.
#[test]
fn a_proposal_applied_with_nothing_left_to_do_waits_again_once_its_value_is_undone() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    // The agent asks twice for the same thing, as a retry would.
    let first = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap().id;
    let second = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap().id;
    story.apply_proposals(std::slice::from_ref(&first)).unwrap();
    let applied = story.apply_proposals(std::slice::from_ref(&second)).unwrap();
    assert_eq!(applied.applied, std::slice::from_ref(&second));
    assert_eq!(applied.change, None);

    story.undo().unwrap();
    assert_eq!(warmth(&mut story, &mira), None, "warmth 8 is no longer in the story");
    let listed: Vec<Standing> = story.proposals().unwrap().iter().map(|p| p.standing).collect();
    assert_eq!(
        listed,
        [Standing::Waiting, Standing::Waiting],
        "Review lists the second as applied though its value is gone"
    );
}

/// Applied, undone (so waiting again), rejected, then redone: the agent's
/// change is in the story, and Review must not list it as rejected.
#[test]
fn a_proposal_whose_change_is_redone_is_not_listed_as_rejected() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    let id = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap().id;
    story.apply_proposals(std::slice::from_ref(&id)).unwrap();
    story.undo().unwrap();
    story.reject_proposal(&id).unwrap();
    story.redo().unwrap();
    assert_eq!(warmth(&mut story, &mira), Some(8), "the agent's change stands again");
    assert_ne!(
        story.proposals().unwrap()[0].standing,
        Standing::Rejected,
        "Review lists as rejected a change that is in the story"
    );
}

// ---- the history shows every move, a revert among them (CLI-011) ----

/// The `history` tool's answer for `agent`.
fn history(agent: &mut Agent) -> (serde_json::Value, String) {
    let answer = storypnt::toolbox::run(agent, "history", &serde_json::json!({}))
        .expect("history is a tool")
        .expect("history answers");
    (answer.json, answer.text)
}

/// A revert over several changes is one move, listed newest with who made
/// it, why, which way it went and over how many changes; the changes it
/// took back stay listed, no longer in the story. One lacking the
/// content power learns the numbers, times and kinds of actor only.
#[test]
fn a_revert_over_several_changes_is_listed_with_who_why_and_how_far() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    agent.call("mcp:claude-code");
    let warmth = field(&mut story, "character", "warmth");
    assert_eq!(story.make_state_version("before").unwrap(), Some(1));
    for value in [3, 5, 7] {
        story
            .set_value(&mira, &warmth, Side::Both, Some(Value::Number(value)))
            .unwrap();
    }
    agent.set_message(Some("back to the plan"));
    let (taken, _) = agent.revert(Some(1)).unwrap();
    assert_eq!(taken, 3);
    let (listed, text) = history(&mut agent);
    let items = listed["items"].as_array().unwrap();
    assert_eq!(listed["count"], 5, "{listed}");
    let revert = &items[0];
    assert_eq!(
        (
            &revert["entry"],
            &revert["way"],
            &revert["count"],
            &revert["actor"],
            &revert["message"]
        ),
        (
            &json("move"),
            &json("back"),
            &serde_json::json!(3),
            &json("mcp:claude-code"),
            &json("back to the plan")
        ),
        "{revert}"
    );
    assert_eq!(revert["actor_class"], "agent");
    for undone in &items[1..4] {
        assert_eq!(undone["in_story"], false, "{undone}");
    }
    assert_eq!(items[4]["in_story"], true);
    assert!(
        text.contains("back from change 4 to change 1, 3 changes · \"back to the plan\""),
        "{text}"
    );
    assert!(text.contains("(not in the story now)"), "{text}");

    // An agent without the content power: no label, name or message.
    std::fs::write(folder.file("providers.ini"), "").unwrap();
    let mut blind = Agent::open(
        &folder.file("s.storypnt"),
        Trust::at(folder.file("trust")),
        Powers::default(),
    )
    .unwrap();
    blind.set_up_from(&folder.file("providers.ini"));
    blind.call("mcp:other");
    let (listed, text) = history(&mut blind);
    let first = &listed["items"][0];
    assert_eq!(
        (&first["entry"], &first["way"], &first["actor_class"]),
        (&json("move"), &json("back"), &json("agent"))
    );
    for kept in ["actor", "message", "label", "decided"] {
        assert!(first.get(kept).is_none(), "{first}");
    }
    for words in ["back to the plan", "Mira", "warmth", "claude-code"] {
        assert!(!text.contains(words), "{text}");
    }
}

/// Proposals of several kinds applied together are one change in the
/// proposer's name, decided by the author; undoing it is a move the author
/// made, and the change stays listed.
#[test]
fn a_mixed_batch_applied_and_undone_is_one_change_and_one_move() {
    let folder = Folder::new();
    let (mut story, mut agent, _) = story_and_agent(&folder);
    agent.call("mcp:claude-code");
    let first = agent
        .propose(&[set("Mira Castellan", "warmth", "8"), add("place", "The quay")])
        .unwrap()
        .id;
    let second = agent
        .propose(&[set("Mira Castellan", "over time", "dynamic")])
        .unwrap()
        .id;
    story.apply_proposals(&[first, second]).unwrap();
    story.undo().unwrap().expect("there is a change to undo");
    let (listed, text) = history(&mut agent);
    let items = listed["items"].as_array().unwrap();
    assert_eq!(
        (
            &items[0]["entry"],
            &items[0]["way"],
            &items[0]["count"],
            &items[0]["actor_class"]
        ),
        (&json("move"), &json("back"), &serde_json::json!(1), &json("author"))
    );
    let batch = &items[1];
    assert_eq!(
        (&batch["entry"], &batch["actor"], &batch["decided"], &batch["in_story"]),
        (
            &json("change"),
            &json("mcp:claude-code"),
            &json("author"),
            &serde_json::json!(false)
        ),
        "{batch}"
    );
    assert_eq!(batch["label"], "2 changes from mcp:claude-code", "{batch}");
    assert!(text.contains("mcp:claude-code, decided by author"), "{text}");
    // Only one change was made of the two proposals, after Mira was added.
    assert_eq!(listed["count"], 3, "{listed}");
}

/// A value the author changed in Review before applying it is listed as
/// a change the author decided; undo and redo are listed as the two ways.
#[test]
fn a_value_edited_in_review_is_listed_and_so_are_undo_and_redo() {
    let folder = Folder::new();
    let (mut story, mut agent, mira) = story_and_agent(&folder);
    agent.call("mcp:claude-code");
    let id = agent.propose(&[set("Mira Castellan", "warmth", "8")]).unwrap().id;
    story.apply_edited(&id, 0, "5").unwrap();
    assert_eq!(warmth(&mut story, &mira), Some(5));
    story.undo().unwrap();
    story.redo().unwrap();
    let (listed, _) = history(&mut agent);
    let items = listed["items"].as_array().unwrap();
    let ways: Vec<&str> = items[..2].iter().map(|item| item["way"].as_str().unwrap()).collect();
    assert_eq!(ways, ["forward", "back"]);
    let edited = &items[2];
    assert_eq!(
        (&edited["entry"], &edited["decided"], &edited["in_story"]),
        (&json("change"), &json("author"), &serde_json::json!(true)),
        "{edited}"
    );
    assert!(edited["label"].as_str().unwrap().contains("warmth"), "{edited}");
}

fn json(text: &str) -> serde_json::Value {
    serde_json::Value::String(text.to_string())
}
