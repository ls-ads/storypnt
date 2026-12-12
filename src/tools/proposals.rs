//! What agents ask for: proposals, kept for the author's review, and applied
//! or rejected by the author. (D-017; AGENT-003, AGENT-005, AGENT-006,
//! WORLD-007, SAFE-002)
//!
//! An agent never calls this module itself: `policy` does, and decides
//! whether an agent's edits are kept as a proposal or, where the author has
//! let agents write directly, made at once. Either way they are made by the
//! same steps the author's own edits take, so an agent can do nothing the
//! author could not, and less: a locked object is left alone, and a scene's
//! current prose changes only when prose is saved.
//!
//! A proposal is tried before it is kept: its edits are made, checked and
//! then taken back, so a proposal that is kept is one that could be applied
//! as it stood. Applying it later makes the same edits again, checked
//! against the story as it is then.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value as Json;

use crate::history::Recorder;
use crate::model::{Field, Id, Kind, Shape, Side, Value};
use crate::store::{By, Edit, NewVersion, ProposalRow, ProposalState, Store, VersionRow, What};
use crate::values::{one_line, parsed};
use crate::world::World;

use super::edit::{add, built_in_field, create, delete, field_of, live_kind, set};
use super::versions::count_words;
use super::{Story, object_in};

/// One edit an agent asks for, in its own words: kinds and fields by key or
/// label, objects by id or name, values as a person would type them.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// A new object of a kind, called `name`; empty for the kinds named by
    /// what they join, such as a relationship or an impact.
    Add {
        kind: String,
        name: String,
    },
    /// One value; `way` says which, for a field held each way. Empty text
    /// clears it.
    Set {
        object: Target,
        field: String,
        way: Side,
        value: String,
    },
    Delete {
        object: Target,
    },
}

/// The object an edit is to.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// One in the story, or added earlier in the same proposal, by its id
    /// or its name.
    Named(String),
    /// One the same proposal adds, by its place among the proposal's adds:
    /// 0 for the first. For an object with no name yet, such as an impact.
    New(usize),
}

/// Changes as agents and models write them in JSON, read into the edits
/// a proposal is made of: `{add: kind, name}`, `{set: object, field,
/// value, way?}` or `{delete: object}`. `#N` names what change N adds,
/// which `Target::New` counts among the adds alone.
pub fn asked_from_json(changes: &[Json]) -> Result<Vec<Asked>, String> {
    // A key given as null is a key not given, here as everywhere else.
    let adds = |change: &Json| change.get("add").is_some_and(|add| !add.is_null());
    let adds_before = |n: usize| changes[..n].iter().filter(|change| adds(change)).count();
    let target = |text: &str, at: usize| -> Result<Target, String> {
        let Some(number) = text.trim().strip_prefix('#') else {
            return Ok(Target::Named(text.to_string()));
        };
        let n: usize = number
            .parse()
            .map_err(|_| format!("change {at}: #{number} is not a change's number"))?;
        match changes.get(n.wrapping_sub(1)) {
            Some(change) if n < at && adds(change) => Ok(Target::New(adds_before(n - 1))),
            _ => Err(format!("change {at}: #{n} names no earlier change that adds something")),
        }
    };
    let mut asked = Vec::new();
    for (n, change) in changes.iter().enumerate() {
        let at = n + 1;
        let text = |key: &str| -> Result<Option<&str>, String> {
            match change.get(key) {
                None | Some(Json::Null) => Ok(None),
                Some(Json::String(text)) => Ok(Some(text.as_str())),
                Some(_) => Err(format!("change {at}: {key} is text")),
            }
        };
        let value_text = match change.get("value") {
            None | Some(Json::Null) => None,
            Some(Json::String(text)) => Some(text.clone()),
            Some(Json::Number(number)) => Some(number.to_string()),
            Some(Json::Bool(yes)) => Some(if *yes { "yes" } else { "no" }.to_string()),
            Some(_) => return Err(format!("change {at}: value is text, a number, or yes or no")),
        };
        // A key the change's kind does not take is refused, as the tool's
        // schema says, not passed over. (AGENT-016)
        let takes: &[&str] = if adds(change) {
            &["add", "name"]
        } else if change.get("set").is_some_and(|set| !set.is_null()) {
            &["set", "field", "value", "way"]
        } else {
            &["delete"]
        };
        // A key given as null is not given; and a set with no value is
        // told below which keys it has, which names a misspelt one.
        let given = |key: &str| change.get(key).is_some_and(|value| !value.is_null());
        let one_kind = ["add", "set", "delete"].iter().filter(|key| given(key)).count() == 1;
        let lacks_value = takes[0] == "set" && !given("value");
        if let Some(other) = change
            .as_object()
            .and_then(|keys| {
                keys.iter()
                    .find(|(key, value)| !value.is_null() && !takes.contains(&key.as_str()))
            })
            .map(|(key, _)| key)
            && one_kind
            && !lacks_value
        {
            return Err(format!("change {at}: {} takes no {other}", takes[0]));
        }
        let one = match (text("add")?, text("set")?, text("delete")?) {
            (Some(kind), None, None) => Asked::Add {
                kind: kind.to_string(),
                name: text("name")?.unwrap_or("").to_string(),
            },
            (None, Some(object), None) => Asked::Set {
                object: target(object, at)?,
                field: text("field")?
                    .ok_or_else(|| format!("change {at}: say which field"))?
                    .to_string(),
                way: match text("way")? {
                    None | Some("") => Side::Both,
                    Some("ab") => Side::AB,
                    Some("ba") => Side::BA,
                    Some(other) => return Err(format!("change {at}: way is ab or ba, not {other}")),
                },
                // The keys it did have, so that one misnamed or left out
                // (`values`, `text`) is plain to whoever wrote it.
                value: value_text.ok_or_else(|| {
                    let keys: Vec<&str> = change
                        .as_object()
                        .map(|keys| keys.keys().map(String::as_str).collect())
                        .unwrap_or_default();
                    let null = if change.get("value").is_some() {
                        ", value is null"
                    } else {
                        ""
                    };
                    format!(
                        "change {at}: say the value (\"\" empties it); the change has {}{null}",
                        keys.join(", ")
                    )
                })?,
            },
            (None, None, Some(object)) => Asked::Delete {
                object: target(object, at)?,
            },
            _ => return Err(format!("change {at}: give one of add, set or delete")),
        };
        asked.push(one);
    }
    Ok(asked)
}

/// Where a proposal stands for the author.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Waiting for a decision. A proposal whose change has been undone
    /// waits again.
    Waiting,
    Applied,
    Rejected,
}

/// One edit of a proposal, in words.
#[derive(Clone, Debug, PartialEq)]
pub struct EditLine {
    /// `add`, `delete` or `set`.
    pub what: &'static str,
    /// The object, if it is in the story now: where `gd` goes.
    pub object: Option<Id>,
    /// What it is to: a name, or for an add the kind and the name.
    pub name: String,
    /// The field, with its direction for one held each way; empty for an
    /// add or a delete.
    pub field: String,
    pub before: String,
    pub after: String,
    /// The value now, when it is no longer what it was when proposed.
    pub now: Option<String>,
    /// It makes a version of a scene's prose current: one the author picks
    /// whole, not a value to retype.
    pub version: bool,
    /// Its field is one agents are kept from, so an agent is told neither
    /// `before` nor `now`. (OUT-005)
    pub kept_from_agents: bool,
}

/// A proposal as the author sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub id: Id,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub who: String,
    /// The same, kept apart. (AGENT-020)
    pub by: By,
    pub label: String,
    pub standing: Standing,
    /// The change that applied it, while that change stands.
    pub change: Option<i64>,
    pub lines: Vec<EditLine>,
}

/// What an agent's edits came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposed {
    pub id: Id,
    pub label: String,
    /// Made at once, the story letting agents write directly; otherwise
    /// waiting in Review.
    pub applied: bool,
    pub lines: Vec<EditLine>,
}

/// What applying came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Applied {
    /// The proposals applied, all in one change.
    pub applied: Vec<Id>,
    /// Those that could not be, each with the reason. They still wait.
    pub refused: Vec<(Id, String)>,
    /// The change that applied them, if they changed anything.
    pub change: Option<i64>,
}

/// What became of prose an agent saved. (AGENT-006)
#[derive(Clone, Debug, PartialEq)]
pub struct SavedProse {
    pub version: VersionRow,
    /// It is now the scene's current version.
    pub current: bool,
    /// It waits in Review to be made current, because the version current
    /// now is the author's own. (SAFE-002)
    pub proposal: Option<Id>,
}

/// A kind by its key, its name or the name of its group, in any case.
fn kind_named<'w>(world: &'w World, text: &str) -> Result<&'w Kind, String> {
    let text = text.trim();
    world
        .kinds()
        .iter()
        .find(|kind| {
            kind.id.as_str() == text
                || kind.key.eq_ignore_ascii_case(text)
                || kind.label.eq_ignore_ascii_case(text)
                || kind.plural.eq_ignore_ascii_case(text)
        })
        .ok_or_else(|| format!("this story has no kind called {text}"))
}

/// A field of `kind` by its key or its name, in any case.
fn field_named<'w>(world: &'w World, kind: &Kind, text: &str) -> Result<&'w Field, String> {
    let text = text.trim();
    world
        .fields(&kind.id)
        .iter()
        .find(|field| {
            field.id.as_str() == text || field.key.eq_ignore_ascii_case(text) || field.label.eq_ignore_ascii_case(text)
        })
        .ok_or_else(|| format!("a {} has no field called {text}", kind.label))
}

/// The object an edit is to, as the edits before it left the story.
fn target(world: &World, added: &[Id], target: &Target) -> Result<Id, String> {
    match target {
        Target::New(n) => added
            .get(*n)
            .cloned()
            .ok_or_else(|| format!("this proposal adds nothing numbered {n}")),
        Target::Named(text) => {
            let text = text.trim();
            let id = Id::new(text);
            if world.contains(&id) {
                return Ok(id);
            }
            match world.called_as(text).as_slice() {
                [one] => Ok(one.clone()),
                [] => Err(format!("nothing in the story is called {text}")),
                many => Err(format!(
                    "more than one thing is called {text}: give its id, or its kind as in kind:{text} ({})",
                    world.kinds_and_ids(many)
                )),
            }
        }
    }
}

/// A value as typed for `field` of `object`. An impact's field is named by
/// the key or the name of one of its target's fields.
fn typed_value(world: &World, object: &Id, field: &Field, text: &str) -> Result<Option<Value>, String> {
    if !matches!(field.shape, Shape::Field) {
        return parsed(field, text, world);
    }
    if text.trim().is_empty() {
        return Ok(None);
    }
    let target = world
        .reference(object, "target")
        .ok_or("say what the impact is on first")?;
    let kind = live_kind(world, &target)?;
    Ok(Some(Value::Text(field_named(world, kind, text)?.id.0.clone())))
}

/// An agent's edit, in its words, as an edit with ids and stored values.
/// The fields storypnt keeps itself, and a scene's current prose, are not
/// an agent's to set.
fn resolve(store: &Store, world: &World, added: &[Id], asked: &Asked) -> Result<Edit, String> {
    match asked {
        Asked::Add { kind, name } => {
            let kind = kind_named(world, kind)?;
            if kind.single {
                return Err(format!(
                    "a story has one {} sheet only, made with it: set its fields",
                    kind.label
                ));
            }
            let name = one_line(name);
            Ok(Edit {
                what: What::Add,
                object: store.fresh_id()?,
                field: Some(kind.id.clone()),
                side: Side::Both,
                before: None,
                after: (!name.is_empty()).then_some(Value::Text(name)),
            })
        }
        Asked::Delete { object } => Ok(Edit {
            what: What::Delete,
            object: target(world, added, object)?,
            field: None,
            side: Side::Both,
            before: None,
            after: None,
        }),
        Asked::Set {
            object,
            field,
            way,
            value,
        } => {
            let object = target(world, added, object)?;
            let kind = live_kind(world, &object)?;
            let found = field_named(world, kind, field)?;
            if kind.built_in && kind.key == "scene" && found.key == "current" {
                return Err("a scene's current version changes when its prose is saved".to_string());
            }
            if found.hidden {
                return Err(format!("storypnt keeps {} itself", found.label));
            }
            field_of(world, &object, &found.id, *way)?;
            let after = typed_value(world, &object, found, value)?;
            Ok(Edit {
                what: What::Set,
                object: object.clone(),
                field: Some(found.id.clone()),
                side: *way,
                before: world.value(&object, &found.id, *way).cloned(),
                after,
            })
        }
    }
}

/// The fields by which a record belongs to other objects: an impact to its
/// event and to what it changes, a piece of knowledge to its fact and to
/// whoever holds it, a content note to what it is on. A lock on any of
/// them covers the record too.
const BELONGS_TO: [(&str, &[&str]); 3] = [
    ("impact", &["event", "target"]),
    ("knowledge", &["fact", "holder"]),
    ("content_note", &["on"]),
];

/// The objects a record belongs to, by `BELONGS_TO`.
fn owners(world: &World, record: &Id) -> Vec<Id> {
    let Some(kind) = world.kind_of(record) else {
        return Vec::new();
    };
    BELONGS_TO
        .iter()
        .filter(|(key, _)| *key == kind.key)
        .flat_map(|(_, fields)| fields.iter().filter_map(|field| world.reference(record, field)))
        .collect()
}

/// Whether `field` is one by which a record of this kind belongs to
/// another object.
fn joins_by(kind: &str, field: &str) -> bool {
    BELONGS_TO
        .iter()
        .any(|(key, fields)| *key == kind && fields.contains(&field))
}

/// Refuse to touch a locked object, or anything that is part of one: a
/// record that belongs to it, or an event whose impacts change it. A
/// delete takes an object's records with it, so a lock on any of them,
/// or on what they belong to, refuses the delete too. The author has
/// asked models and agents to leave it alone. (WORLD-007)
fn unlocked(world: &World, object: &Id, deleting: bool) -> Result<(), String> {
    let locked = |id: &Id| world.object(id).is_some_and(|found| found.locked);
    let refused = |id: &Id, why: &str| {
        Err(format!(
            "{} is locked: the author has asked models and agents to leave it alone{why}",
            world.name(id)
        ))
    };
    if locked(object) {
        return refused(object, "");
    }
    for owner in owners(world, object) {
        if locked(&owner) {
            return refused(&owner, ", and this belongs to it");
        }
    }
    for impact in world.pointing_at("impact", "event", object) {
        if let Some(on) = world.reference(&impact, "target").filter(|on| locked(on)) {
            return refused(&on, ", and that would change how they stand");
        }
    }
    if deleting {
        for (kind_key, field_key) in super::edit::TAKEN_WITH {
            for record in world.pointing_at(kind_key, field_key, object) {
                if locked(&record) {
                    return refused(&record, ", and the delete would take it too");
                }
                if let Some(owner) = owners(world, &record).into_iter().find(|owner| locked(owner)) {
                    return refused(&owner, ", and the delete would take what belongs to it");
                }
            }
        }
    }
    Ok(())
}

/// Make one edit of a proposal through the recorder, with the checks the
/// author's own edits get, and the lock as well.
fn make(recorder: &mut Recorder<'_>, world: &World, edit: &Edit) -> Result<(), String> {
    match edit.what {
        What::Add => {
            let kind = edit
                .field
                .as_ref()
                .and_then(|kind| world.kind(kind))
                .ok_or("that kind is no longer in this story")?;
            match recorder.store().object(&edit.object)? {
                // Applied once and undone since: the same object comes back.
                Some(row) if row.deleted => recorder.restore(&edit.object),
                Some(_) => Ok(()),
                None => {
                    let name = edit.after.as_ref().and_then(Value::text).unwrap_or_default();
                    add(recorder, world, kind, name, Some(&edit.object)).map(|_| ())
                }
            }
        }
        What::Delete => {
            if !world.contains(&edit.object) {
                return Ok(());
            }
            unlocked(world, &edit.object, true)?;
            delete(recorder, world, &edit.object).map(|_| ())
        }
        What::Set => {
            unlocked(world, &edit.object, false)?;
            let field = edit.field.as_ref().ok_or("a change to a value must name its field")?;
            let found = field_of(world, &edit.object, field, edit.side)?;
            // Joining a record to a locked object would make it part of it.
            let kind = world.kind_of(&edit.object).map_or("", |kind| kind.key.as_str());
            if let (true, Some(Value::Text(owner))) = (joins_by(kind, &found.key), &edit.after) {
                unlocked(world, &Id::new(owner.as_str()), false)?;
            }
            set(recorder, world, &edit.object, found, edit.side, edit.after.clone()).map(|_| ())
        }
        other => Err(format!("a proposal cannot {}", other.as_str())),
    }
}

/// The world with what the edits since `mark` wrote read again.
fn refreshed(recorder: &Recorder<'_>, world: &World, mark: usize) -> Result<Arc<World>, String> {
    let touched = recorder.touched_since(mark);
    let fresh = touched
        .objects
        .iter()
        .map(|id| Ok((id.clone(), object_in(recorder.store(), id)?)))
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Arc::new(world.with_objects(fresh)))
}

/// The words a proposal is listed with: what it adds and deletes, and what
/// it sets on things already in the story, the first few of them.
fn label_of(parts: &[String]) -> String {
    match parts {
        [] => "no change".to_string(),
        [_, _, _, _, ..] => format!("{}; {} and {} more", parts[0], parts[1], parts.len() - 2),
        _ => parts.join("; "),
    }
}

/// One edit's part of a proposal's label, from the story before and after it.
fn headline(before: &World, after: &World, added: &[Id], edit: &Edit) -> Option<String> {
    match edit.what {
        What::Add => {
            // Only a name given: the kinds named by what they join have
            // nothing to be named by yet.
            let kind = edit.field.as_ref().and_then(|kind| after.kind(kind))?;
            let name = edit.after.as_ref().and_then(Value::text).unwrap_or_default();
            Some(format!("add {} {name}", kind.label).trim_end().to_string())
        }
        What::Delete => {
            let kind = before.kind_of(&edit.object)?;
            Some(format!("delete {} {}", kind.label, before.name(&edit.object)))
        }
        _ if added.contains(&edit.object) => None,
        _ => {
            let field = edit.field.as_ref().and_then(|field| before.field(field))?;
            let name = before.name(&edit.object);
            Some(match edit.side {
                Side::Both => format!("{} on {name}", field.label),
                side => format!("{} {} on {name}", field.label, before.direction(&edit.object, side)),
            })
        }
    }
}

/// Make an agent's edits one after another, each from the story as the
/// ones before it left it. Gives back the edits as they are kept, with ids
/// and stored values, and the proposal's label. Edits that would change
/// nothing are left out.
fn run_asked(recorder: &mut Recorder<'_>, world: Arc<World>, asked: &[Asked]) -> Result<(Vec<Edit>, String), String> {
    if asked.is_empty() {
        return Err("there is nothing to propose".to_string());
    }
    let mut world = world;
    let mut added = Vec::new();
    let mut edits = Vec::new();
    let mut parts = Vec::new();
    for (n, one) in asked.iter().enumerate() {
        let step = |error: String| format!("change {}: {error}", n + 1);
        let mut edit = resolve(recorder.store(), &world, &added, one).map_err(step)?;
        let mark = recorder.len();
        make(recorder, &world, &edit).map_err(step)?;
        if recorder.len() == mark {
            continue;
        }
        // A value is kept as the store keeps it: an option by its id, an
        // impact's change by what it names.
        if let (What::Set, Some(made)) = (edit.what, recorder.edits_since(mark).first()) {
            edit.after = made.after.clone();
        }
        let after = refreshed(recorder, &world, mark)?;
        parts.extend(headline(&world, &after, &added, &edit));
        if edit.what == What::Add {
            added.push(edit.object.clone());
        }
        world = after;
        edits.push(edit);
    }
    if edits.is_empty() {
        return Err("nothing would change: the story already holds all of that".to_string());
    }
    Ok((edits, label_of(&parts)))
}

/// Make a kept proposal's edits, checked against the story as it is now.
/// `retyped` puts what the author typed in place of one edit's value.
fn run_kept(
    recorder: &mut Recorder<'_>,
    world: &mut Arc<World>,
    edits: &[Edit],
    retyped: Option<(usize, &str)>,
) -> Result<(), String> {
    for (n, edit) in edits.iter().enumerate() {
        let mut edit = edit.clone();
        if let Some((at, text)) = retyped
            && at == n
        {
            let field = edit
                .field
                .as_ref()
                .and_then(|field| world.field(field))
                .filter(|_| edit.what == What::Set)
                .ok_or("only a value can be edited")?;
            edit.after = typed_value(world, &edit.object, field, text)?;
        }
        let mark = recorder.len();
        make(recorder, world, &edit)?;
        *world = refreshed(recorder, world, mark)?;
    }
    Ok(())
}

/// Where a kept proposal stands. The change that applied it decides while
/// it stands, whatever was decided since: a proposal rejected while its
/// change was undone is applied again when redo brings the change back.
/// Once that change is undone, an applied proposal waits again.
fn standing(store: &Store, row: &ProposalRow) -> Result<Standing, String> {
    let stands = match row.change_seq {
        Some(seq) => store.change(seq)?.is_some_and(|change| change.applied),
        None => false,
    };
    Ok(match row.state {
        _ if stands => Standing::Applied,
        ProposalState::Rejected => Standing::Rejected,
        ProposalState::Waiting => Standing::Waiting,
        ProposalState::Applied if row.change_seq.is_some() => Standing::Waiting,
        ProposalState::Applied => Standing::Applied,
    })
}

impl Story {
    // ---- for agents, through `policy` ----

    /// Try an agent's edits on the story as the file holds it, take them
    /// back, and keep them as a proposal for the author. Nothing in the
    /// story changes. (AGENT-003)
    pub(crate) fn propose(&mut self, who: &str, asked: &[Asked]) -> Result<Proposed, String> {
        self.propose_about((who, &By::actor(who)), None, asked)
    }

    /// The same, with what the edits came from heading the proposal's
    /// label: the scene a model read them in. (GEN-006)
    pub(crate) fn propose_about(
        &mut self,
        (who, by): (&str, &By),
        about: Option<&str>,
        asked: &[Asked],
    ) -> Result<Proposed, String> {
        let cached = self.cache.clone();
        let message = self.with_message(String::new());
        let blind = self.blind;
        let (kept, read) = self.store.transaction(|store| {
            let (world, read) = super::world_under_lock(store, cached)?;
            let (edits, label) = store.trial(|store| run_asked(&mut Recorder::blind(store, blind), world, asked))?;
            let label = match about {
                Some(about) => format!("{about}: {label}{message}"),
                None => format!("{label}{message}"),
            };
            let id = store.insert_proposal((who, by), &label, ProposalState::Waiting, None, &edits)?;
            Ok(((id, label, edits), read))
        })?;
        if let Some(read) = read {
            self.cache = Some(read);
        }
        let (id, label, edits) = kept;
        let lines = self.describe(&edits)?;
        Ok(Proposed {
            id,
            label,
            applied: false,
            lines,
        })
    }

    /// Make an agent's edits at once, as one change by `who`, and list them
    /// in Review as applied: for a story whose author lets agents write
    /// directly. (D-017)
    pub(crate) fn write_directly(&mut self, who: &str, asked: &[Asked]) -> Result<Proposed, String> {
        let (edits, label, id) = self.change_as(
            who,
            |recorder, world| {
                let (edits, label) = run_asked(recorder, world, asked)?;
                Ok(((edits, label.clone(), Id::default()), label))
            },
            |store, seq, (edits, label, id)| {
                *id = store.insert_proposal((who, &By::actor(who)), label, ProposalState::Applied, seq, edits)?;
                Ok(())
            },
        )?;
        let lines = self.describe(&edits)?;
        Ok(Proposed {
            id,
            label,
            applied: true,
            lines,
        })
    }

    /// Keep prose an agent wrote as a new version of a scene, or of the
    /// scene that tells an event. It becomes current unless the author's
    /// own words are current: then making it current waits in Review.
    /// Nothing is kept if it is the current version, word for word.
    /// (AGENT-006, SAFE-002, TEXT-003)
    ///
    /// An event on the page that no scene tells yet has a scene in the book
    /// all the same; the scene that holds its prose is made first, as it is
    /// for the author's prose, as a change in the agent's name.
    /// `model` is the model the caller reports, for prose its own model
    /// drafted for a task, with `caller` as its profile; empty for prose
    /// the agent wrote. `actor` is the agent. (Convention 13.7)
    pub(crate) fn save_agent_prose(
        &mut self,
        who: &str,
        origin: (&str, &str, &str),
        target: &Id,
        text: &str,
    ) -> Result<Option<SavedProse>, String> {
        let (model, profile, actor) = origin;
        let by = By {
            actor: actor.to_string(),
            model: model.to_string(),
            profile: profile.to_string(),
            scene: String::new(),
        };
        let text = crate::values::long_text(text);
        let world = self.world()?;
        let scene = if world.is_kind(target, "scene") {
            target.clone()
        } else if world.is_kind(target, "event") {
            let told = world
                .objects_of_key("scene")
                .into_iter()
                .find(|scene| world.references(&scene.id, "tells").contains(target))
                .map(|scene| scene.id.clone());
            match told {
                Some(scene) => scene,
                None => self.scene_for_event(who, &world, target)?,
            }
        } else {
            return Err("prose belongs to a scene, or to the event a scene tells".to_string());
        };
        unlocked(&world, &scene, false)?;
        // Nothing is kept for prose that is current word for word, but
        // for one who may not read the story: told so, they would learn
        // what the prose says by guessing it. (SAFE-016)
        if !self.blind
            && let Some((_, current)) = self.prose(&scene)?
            && current == text
        {
            return Ok(None);
        }
        // The state it was written from gets a number, if it has moved
        // since the last one. (TEXT-003, D-029)
        self.make_state_version_by(who, &format!("written from by {who}"))?;
        let state_version = self.store.state_versions()?.last().map_or(0, |row| row.number);
        let (brief, fingerprint) = self.brief_kept(&scene)?;
        let saved = self.change_as(
            who,
            |recorder, world| {
                unlocked(&world, &scene, false)?;
                let current_field = built_in_field(&world, "scene", "current")?;
                let current = world.text(&scene, "current").map(Id::new);
                let store = recorder.store();
                let row = store.insert_version(&NewVersion {
                    scene: &scene,
                    text: &text,
                    writer: "agent",
                    name: who,
                    model,
                    profile,
                    actor,
                    state_version,
                    brief: &brief,
                    fingerprint: &fingerprint,
                    based_on: current.as_ref(),
                    words: count_words(&text),
                    tokens_in: 0,
                    tokens_out: 0,
                    cost: 0,
                })?;
                let authors = match &current {
                    Some(current) => store.version(current)?.is_some_and(|row| row.writer == "author"),
                    None => false,
                };
                let label = format!("make version {} of {} current", row.number, world.name(&scene));
                let wait = authors.then(|| Edit {
                    what: What::Set,
                    object: scene.clone(),
                    field: Some(current_field.id.clone()),
                    side: Side::Both,
                    before: current.as_ref().map(|id| Value::Text(id.0.clone())),
                    after: Some(Value::Text(row.id.0.clone())),
                });
                if !authors {
                    recorder.set(
                        &scene,
                        &current_field.id,
                        Side::Both,
                        Some(Value::Text(row.id.0.clone())),
                    )?;
                }
                let saved = SavedProse {
                    version: row,
                    current: !authors,
                    proposal: None,
                };
                Ok(((saved, wait, label.clone()), label))
            },
            |store, _, (saved, wait, label)| {
                if let Some(edit) = wait {
                    saved.proposal = Some(store.insert_proposal(
                        (who, &by),
                        label,
                        ProposalState::Waiting,
                        None,
                        std::slice::from_ref(edit),
                    )?);
                }
                Ok(())
            },
        )?;
        Ok(Some(saved.0))
    }

    /// Make the scene that tells `event`. The book already treats the
    /// event as a scene; making it gives the agent's prose a place to be
    /// kept. An event not told on the page has no scene to make.
    fn scene_for_event(&mut self, who: &str, world: &World, event: &Id) -> Result<Id, String> {
        if crate::compile::Book::new(world).position(event).is_none() {
            return Err(
                "that event is not told on the page, so it has no scene: propose a scene that tells it".to_string(),
            );
        }
        if world.object(event).is_some_and(|found| found.locked) {
            return Err(format!(
                "{} is locked: the author has asked models and agents to leave it alone",
                world.name(event)
            ));
        }
        self.change_as(
            who,
            |recorder, world| {
                let kind = world.kind_by_key("scene").ok_or("this story has no scene kind")?;
                let tells = built_in_field(&world, "scene", "tells")?;
                let given = vec![(tells.id.clone(), Side::Both, Value::Text(event.0.clone()))];
                let scene = create(recorder, &world, kind, None, given)?;
                Ok((scene, format!("add scene for {}", world.name(event))))
            },
            |_, _, _| Ok(()),
        )
    }

    // ---- for the author ----

    /// Every proposal, oldest first, with where it stands and its edits in
    /// words.
    pub fn proposals(&mut self) -> Result<Vec<Proposal>, String> {
        let rows = self.store.proposals()?;
        let mut proposals = Vec::with_capacity(rows.len());
        for row in rows {
            let standing = standing(&self.store, &row)?;
            proposals.push(Proposal {
                lines: self.describe(&row.edits)?,
                id: row.id,
                at: row.at,
                who: row.who,
                by: row.by,
                label: row.label,
                standing,
                change: row.change_seq.filter(|_| standing == Standing::Applied),
            });
        }
        Ok(proposals)
    }

    /// How many proposals wait for the author, those whose change has been
    /// undone among them: the badge.
    pub fn waiting(&self) -> Result<i64, String> {
        self.store.waiting_proposals()
    }

    /// Apply proposals, all from one proposer, as one change made in their
    /// name. A proposal that can no longer be applied whole (what it changes
    /// has gone, or has been locked) is left waiting, with the reason.
    pub fn apply_proposals(&mut self, ids: &[Id]) -> Result<Applied, String> {
        self.apply(ids, None)
    }

    /// Apply one proposal with one of its values as the author typed it
    /// instead: edit `n` of its edits, counting from 0.
    pub fn apply_edited(&mut self, id: &Id, n: usize, typed: &str) -> Result<Applied, String> {
        self.apply(std::slice::from_ref(id), Some((n, typed)))
    }

    fn apply(&mut self, ids: &[Id], retyped: Option<(usize, &str)>) -> Result<Applied, String> {
        let rows = self.store.proposals()?;
        let mut who = None;
        for id in ids {
            let row = rows
                .iter()
                .find(|row| row.id == *id)
                .ok_or("there is no such proposal")?;
            match &who {
                None => who = Some(row.who.clone()),
                Some(first) if *first != row.who => return Err("apply one proposer's changes at a time".to_string()),
                Some(_) => {}
            }
        }
        let Some(who) = who else {
            return Ok(Applied::default());
        };
        let label = match ids {
            [one] => {
                let label = rows
                    .iter()
                    .find(|row| row.id == *one)
                    .map_or_else(String::new, |row| row.label.clone());
                if retyped.is_some() {
                    format!("{label} (edited)")
                } else {
                    label
                }
            }
            many => format!("{} changes from {who}", many.len()),
        };
        self.change_as(
            &who,
            |recorder, world| {
                let store = recorder.store();
                // Read again with the lock held: another program may have
                // decided one since.
                let rows = store.proposals()?;
                let mut world = world;
                let mut outcome = Applied::default();
                for id in ids {
                    let Some(row) = rows.iter().find(|row| row.id == *id) else {
                        continue;
                    };
                    if standing(store, row)? != Standing::Waiting {
                        outcome
                            .refused
                            .push((id.clone(), "it is no longer waiting".to_string()));
                        continue;
                    }
                    let mark = recorder.len();
                    let before = world.clone();
                    match store.attempt(|_| run_kept(recorder, &mut world, &row.edits, retyped)) {
                        Ok(()) => outcome.applied.push(id.clone()),
                        Err(error) => {
                            recorder.forget_since(mark);
                            world = before;
                            outcome.refused.push((id.clone(), error));
                        }
                    }
                }
                Ok((outcome, label))
            },
            |store, seq, outcome| {
                // A proposal whose values the story held already changes
                // nothing, so no change of its own applies it: it is tied
                // to the change the story stands at, and waits again if
                // that is undone, as its values may go with it.
                let tied = match seq {
                    Some(seq) => Some(seq),
                    None => Some(store.head()?).filter(|head| *head > 0),
                };
                for id in &outcome.applied {
                    store.decide_proposal(id, ProposalState::Applied, tied)?;
                }
                outcome.change = seq;
                Ok(())
            },
        )
    }

    /// Turn a proposal down. Nothing in the story changes; it can be
    /// brought back with `reopen_proposal`.
    pub fn reject_proposal(&mut self, id: &Id) -> Result<(), String> {
        self.store.transaction(|store| {
            let row = store
                .proposals()?
                .into_iter()
                .find(|row| row.id == *id)
                .ok_or("there is no such proposal")?;
            if standing(store, &row)? != Standing::Waiting {
                return Err("only a waiting change can be rejected".to_string());
            }
            // The undone change that applied it is kept: redo brings it
            // back, and with it the proposal's standing as applied.
            store.decide_proposal(id, ProposalState::Rejected, row.change_seq)
        })
    }

    /// Bring a rejected proposal back to wait again.
    pub fn reopen_proposal(&mut self, id: &Id) -> Result<(), String> {
        self.store.transaction(|store| {
            let row = store
                .proposals()?
                .into_iter()
                .find(|row| row.id == *id)
                .ok_or("there is no such proposal")?;
            if row.state != ProposalState::Rejected {
                return Err("only a rejected change can be brought back".to_string());
            }
            store.decide_proposal(id, ProposalState::Waiting, row.change_seq)
        })
    }

    /// A proposal's edits in words, read against the story as it is now.
    /// Objects the proposal adds are named from the proposal, and objects
    /// deleted since from what the file keeps of them.
    fn describe(&mut self, edits: &[Edit]) -> Result<Vec<EditLine>, String> {
        let world = self.world()?;
        let adds: HashMap<&Id, String> = edits
            .iter()
            .filter(|edit| edit.what == What::Add)
            .map(|edit| {
                let name = edit.after.as_ref().and_then(Value::text).unwrap_or("(unnamed)");
                (&edit.object, name.to_string())
            })
            .collect();
        let mut gone: HashMap<Id, String> = HashMap::new();
        for edit in edits {
            if !world.contains(&edit.object)
                && !adds.contains_key(&edit.object)
                && let Some(name) = self.deleted_name(&world, &edit.object)?
            {
                gone.insert(edit.object.clone(), name);
            }
        }
        let name = |id: &Id| -> String {
            match adds.get(id) {
                Some(name) => name.clone(),
                None if world.contains(id) => world.name(id).to_string(),
                None => gone.get(id).cloned().unwrap_or_else(|| "(deleted)".to_string()),
            }
        };
        // The field an impact changes, from the story or from this
        // proposal, which may be what makes the impact.
        let impact_field = |impact: &Id| -> Option<&Field> {
            world.impact_field(impact).or_else(|| {
                edits
                    .iter()
                    .filter(|edit| edit.object == *impact && edit.what == What::Set)
                    .find(|edit| {
                        edit.field
                            .as_ref()
                            .and_then(|field| world.field(field))
                            .is_some_and(|field| field.key == "field")
                    })
                    .and_then(|edit| edit.after.as_ref()?.text())
                    .and_then(|id| world.field(&Id::new(id)))
            })
        };
        let is_impact = |object: &Id| {
            world.is_kind(object, "impact")
                || edits.iter().any(|edit| {
                    edit.what == What::Add
                        && edit.object == *object
                        && edit
                            .field
                            .as_ref()
                            .and_then(|kind| world.kind(kind))
                            .is_some_and(|kind| kind.key == "impact")
                })
        };
        let mut lines = Vec::with_capacity(edits.len());
        for edit in edits {
            let object = world.contains(&edit.object).then(|| edit.object.clone());
            let line = match edit.what {
                What::Add => {
                    let kind = edit
                        .field
                        .as_ref()
                        .and_then(|kind| world.kind(kind))
                        .map_or("object", |kind| kind.label.as_str());
                    EditLine {
                        what: "add",
                        object,
                        name: format!("{kind} {}", name(&edit.object)),
                        field: String::new(),
                        before: String::new(),
                        after: String::new(),
                        now: None,
                        version: false,
                        kept_from_agents: false,
                    }
                }
                What::Delete => EditLine {
                    what: "delete",
                    object,
                    name: name(&edit.object),
                    field: String::new(),
                    before: String::new(),
                    after: String::new(),
                    now: None,
                    version: false,
                    kept_from_agents: false,
                },
                _ => {
                    let field = edit.field.as_ref().and_then(|field| world.field(field));
                    let mut label = field.map_or_else(|| "a field taken away".to_string(), |field| field.label.clone());
                    if edit.side != Side::Both {
                        let way = if world.contains(&edit.object) {
                            world.direction(&edit.object, edit.side)
                        } else {
                            edit.side.as_str().to_string()
                        };
                        label = format!("{label} {way}");
                    }
                    let version = field.is_some_and(|field| field.key == "current")
                        && world
                            .kind_of(&edit.object)
                            .is_some_and(|kind| kind.built_in && kind.key == "scene");
                    let show = |value: Option<&Value>| -> Result<String, String> {
                        let (Some(field), Some(value)) = (field, value) else {
                            return Ok("—".to_string());
                        };
                        if version {
                            return self.version_words(value);
                        }
                        // An impact's change is kept as typed for the field
                        // it changes. An option or a reference is read in
                        // that field's words, as the plot reads it; a
                        // number keeps its sign, which says it moves.
                        if field.key == "change"
                            && is_impact(&edit.object)
                            && let (Some(changed), Value::Text(text)) = (impact_field(&edit.object), value)
                            && matches!(changed.shape, Shape::Choice(_) | Shape::Ref(_) | Shape::Refs(_))
                            && let Ok(Some(meant)) = crate::values::change_value(changed, text, &world)
                        {
                            return Ok(world.shown(changed, &meant));
                        }
                        Ok(match (&field.shape, value) {
                            (Shape::Ref(_), Value::Text(id)) => name(&Id::new(id.as_str())),
                            (Shape::Refs(_), Value::Text(ids)) => crate::model::ref_ids(ids)
                                .iter()
                                .map(&name)
                                .collect::<Vec<_>>()
                                .join(", "),
                            _ => world.shown(field, value),
                        })
                    };
                    let now = match &edit.field {
                        Some(field) if world.contains(&edit.object) => {
                            let now = world.value(&edit.object, field, edit.side);
                            if now != edit.before.as_ref() {
                                Some(show(now)?)
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    EditLine {
                        what: "set",
                        object,
                        name: name(&edit.object),
                        field: label,
                        before: show(edit.before.as_ref())?,
                        after: show(edit.after.as_ref())?,
                        now,
                        version,
                        kept_from_agents: field.is_some_and(|field| {
                            world
                                .kind_of(&edit.object)
                                .is_some_and(|kind| crate::model::kept_from_agents(&kind.key, &field.key))
                        }),
                    }
                }
            };
            lines.push(line);
        }
        Ok(lines)
    }

    /// A prose version in words: `version 3 (author)`.
    /// What a deleted object was called. Deleting hides an object and keeps
    /// its values, so its name can still be read: a record named by what it
    /// joins goes by its kind. `None` for an object the file never held.
    fn deleted_name(&self, world: &World, object: &Id) -> Result<Option<String>, String> {
        let Some(row) = self.store.object(object)? else {
            return Ok(None);
        };
        let Some(kind) = world.kind(&row.kind) else {
            return Ok(None);
        };
        let Some(name_field) = world.fields(&kind.id).iter().find(|field| field.is_name) else {
            return Ok(Some(kind.label.clone()));
        };
        let name = self
            .store
            .values_of(object)?
            .into_iter()
            .find(|value| value.field == name_field.id)
            .and_then(|value| value.value.text().map(str::to_string));
        Ok(Some(name.unwrap_or_else(|| kind.label.clone())))
    }

    fn version_words(&self, value: &Value) -> Result<String, String> {
        let Some(id) = value.text() else {
            return Ok("—".to_string());
        };
        Ok(match self.store.version(&Id::new(id))? {
            Some(row) if row.writer == "author" => format!("version {} (author)", row.number),
            Some(row) => format!("version {} ({})", row.number, row.name),
            None => "(a version not in the file)".to_string(),
        })
    }
}
