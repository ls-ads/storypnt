//! Objects and their values: adding, deleting, setting, holding, locking.

use crate::history::Recorder;
use crate::model::{Field, Id, Kind, Shape, Side, Value};
use crate::plot::{self, GAP};
use crate::values::{checked, parsed};
use crate::world::World;

use super::Story;

/// Kinds whose objects are named by what they join, so a name is optional.
pub(super) fn named_by_what_they_join(kind: &Kind) -> bool {
    matches!(
        kind.key.as_str(),
        "relationship" | "scene" | "impact" | "knowledge" | "content_note"
    ) && kind.built_in
}

/// The kind of an object that is in the story.
pub(super) fn live_kind<'w>(world: &'w World, object: &Id) -> Result<&'w Kind, String> {
    world
        .kind_of(object)
        .ok_or_else(|| "that is no longer in the story".to_string())
}

/// The field `field` of `object`, having checked the object has it and
/// that `side` is one the field holds.
pub(super) fn field_of<'w>(world: &'w World, object: &Id, field: &Id, side: Side) -> Result<&'w Field, String> {
    let kind = live_kind(world, object)?;
    let found = match world.field(field) {
        Some(found) if world.field_owner(field) == Some(&kind.id) => found,
        _ => return Err(format!("a {} has no such field", kind.label)),
    };
    if found.each_way != (side != Side::Both) {
        return Err(if found.each_way {
            format!("{} is held each way: say which way", found.label)
        } else {
            format!("{} is not held each way", found.label)
        });
    }
    Ok(found)
}

/// The words a change to one value is reported with.
fn set_label(world: &World, object: &Id, field: &Field, side: Side) -> String {
    let name = world.name(object);
    match side {
        Side::Both => format!("{} on {name}", field.label),
        _ => format!("{} {} on {name}", field.label, world.direction(object, side)),
    }
}

/// Check a value against its field and against the rules that join
/// objects together, then set it. The caller holds the transaction.
pub(super) fn set(
    recorder: &mut Recorder<'_>,
    world: &World,
    object: &Id,
    field: &Field,
    side: Side,
    value: Option<Value>,
) -> Result<bool, String> {
    let value = checked(field, value, world)?;
    let kind = live_kind(world, object)?;
    if field.is_name && value.is_none() && !named_by_what_they_join(kind) {
        return Err(format!("the {} cannot be empty", field.label));
    }
    joined_rules(world, kind, object, field, value.as_ref())?;
    let value = kept_as_named(world, kind, object, field, value)?;
    recorder.set(object, &field.id, side, value)
}

/// An impact's change to a choice or a reference is kept as the option or
/// objects it names, not the words typed, so that a rename later does not
/// lose it. Anything else is kept as it is.
fn kept_as_named(
    world: &World,
    kind: &Kind,
    object: &Id,
    field: &Field,
    value: Option<Value>,
) -> Result<Option<Value>, String> {
    if !(kind.built_in && kind.key == "impact" && field.key == "change") {
        return Ok(value);
    }
    let (Some(target), Some(Value::Text(text))) = (world.impact_field(object), &value) else {
        return Ok(value);
    };
    if !matches!(target.shape, Shape::Choice(_) | Shape::Ref(_) | Shape::Refs(_)) {
        return Ok(value);
    }
    match crate::values::change_value(target, text, world)? {
        Some(Value::Text(named)) => Ok(Some(Value::Text(named))),
        _ => Ok(value),
    }
}

/// The rules for the built-in kinds that join others: a relationship is
/// between two different people, once; an impact changes a field only of
/// its own target, and only if events may change it. (D-030, D-034)
fn joined_rules(world: &World, kind: &Kind, object: &Id, field: &Field, value: Option<&Value>) -> Result<(), String> {
    if !kind.built_in {
        return Ok(());
    }
    let id = |value: Option<&Value>| value.and_then(Value::text).map(Id::new);
    match (kind.key.as_str(), field.key.as_str()) {
        ("relationship", "a" | "b") => {
            let other_key = if field.key == "a" { "b" } else { "a" };
            let Some(this) = id(value) else { return Ok(()) };
            let other = world.reference(object, other_key);
            if other.as_ref() == Some(&this) {
                return Err("a relationship is between two different characters".to_string());
            }
            if let Some(other) = other {
                for existing in world.relationships_of(&this) {
                    if existing != *object
                        && (world.reference(&existing, "a").as_ref() == Some(&other)
                            || world.reference(&existing, "b").as_ref() == Some(&other))
                    {
                        return Err(format!(
                            "{} already has a relationship with {}: give that one more kinds",
                            world.name(&this),
                            world.name(&other)
                        ));
                    }
                }
            }
        }
        ("impact", "field") => {
            let Some(target) = world.reference(object, "target") else {
                return Err("say what the impact is on first".to_string());
            };
            if let Some(chosen) = id(value) {
                let target_kind = live_kind(world, &target)?;
                if world.field_owner(&chosen) != Some(&target_kind.id) {
                    return Err(format!("a {} has no such field", target_kind.label));
                }
                refuse_static(world, &target)?;
            }
        }
        ("impact", "target") => {
            if let (Some(target), Some(_)) = (id(value), world.impact_field(object)) {
                refuse_static(world, &target)?;
            }
        }
        ("impact", "change") => {
            if let (Some(field), Some(Value::Text(text))) = (world.impact_field(object), value) {
                let relative = matches!(field.shape, Shape::Dial(_)) && text.trim_start().starts_with(['+', '-', '−']);
                if !relative {
                    parsed(field, text, world)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// A static character or relationship takes no change to its fields from
/// an event, whoever asks. (D-030)
fn refuse_static(world: &World, target: &Id) -> Result<(), String> {
    if world.is_dynamic(target) {
        return Ok(());
    }
    let kind = world.kind_of(target).map_or("object", |kind| kind.label.as_str());
    Err(format!(
        "{} is a static {kind}: no event changes their fields. Make them dynamic (their \"over time\" field) first",
        world.name(target)
    ))
}

/// Make an object of `kind` with the values it starts with and those given.
/// They are part of making it: undo hides it whole. Gives back its id.
pub(super) fn create(
    recorder: &mut Recorder<'_>,
    world: &World,
    kind: &Kind,
    name: Option<Value>,
    given: Vec<(Id, Side, Value)>,
) -> Result<Id, String> {
    create_as(recorder, world, kind, name, given, None)
}

/// `create`, giving the object the id `chosen` if there is one: the id a
/// proposal named it by.
fn create_as(
    recorder: &mut Recorder<'_>,
    world: &World,
    kind: &Kind,
    name: Option<Value>,
    given: Vec<(Id, Side, Value)>,
    chosen: Option<&Id>,
) -> Result<Id, String> {
    if kind.single && world.objects_of(&kind.id).next().is_some() {
        return Err(format!("a story has one {} sheet only, made with it", kind.label));
    }
    let name_field = world.fields(&kind.id).iter().find(|field| field.is_name);
    let name = match name_field {
        Some(field) => checked(field, name, world)?,
        None => None,
    };
    if name.is_none() && name_field.is_some() && !named_by_what_they_join(kind) {
        return Err(format!("a new {} needs a name", kind.label));
    }
    let store = recorder.store();
    let object = match chosen {
        Some(id) => {
            store.insert_object_as(&kind.id, id)?;
            id.clone()
        }
        None => store.insert_object(&kind.id)?,
    };
    if let (Some(field), Some(name)) = (name_field, name.as_ref()) {
        store.put_value(&object, &field.id, Side::Both, Some(name))?;
    }
    store.start_values(&object, &kind.id)?;
    for (field, side, value) in given {
        store.put_value(&object, &field, side, Some(&value))?;
    }
    recorder.added(&object, name_field.map(|field| &field.id), name);
    Ok(object)
}

/// The next place at the end of an order kept for the objects of a kind.
pub(super) fn next_place(world: &World, kind_key: &str, order_key: &str) -> i64 {
    world
        .objects_of_key(kind_key)
        .iter()
        .map(|object| plot::place(world, &object.id, order_key))
        .max()
        .map_or(GAP, |last| last.saturating_add(GAP))
}

/// The field with this key of the built-in kind with that key.
pub(super) fn built_in_field<'w>(world: &'w World, kind: &str, key: &str) -> Result<&'w Field, String> {
    let kind = world
        .kind_by_key(kind)
        .ok_or_else(|| format!("this story has no {kind} kind"))?;
    world
        .field_by_key(&kind.id, key)
        .ok_or_else(|| format!("a {} has no {key} field", kind.label))
}

/// Add an object of `kind` called `name`, with the id `chosen` if one was
/// picked beforehand. Events, parts and chapters keep an order, and a new
/// one goes last in it. Gives back its id and the words for the change.
pub(super) fn add(
    recorder: &mut Recorder<'_>,
    world: &World,
    kind: &Kind,
    name: &str,
    chosen: Option<&Id>,
) -> Result<(Id, String), String> {
    let mut given = Vec::new();
    let order = match kind.key.as_str() {
        "event" if kind.built_in => Some("telling"),
        "part" | "chapter" if kind.built_in => Some("order"),
        _ => None,
    };
    if let Some(order) = order {
        let field = built_in_field(world, &kind.key, order)?;
        given.push((
            field.id.clone(),
            Side::Both,
            Value::Number(next_place(world, &kind.key, order)),
        ));
    }
    let shown = crate::values::one_line(name);
    let name = (!name.trim().is_empty()).then(|| Value::Text(name.to_string()));
    let object = create_as(recorder, world, kind, name, given, chosen)?;
    Ok((object, format!("add {} {shown}", kind.label).trim_end().to_string()))
}

/// What deleting an object takes with it: the records of each kind that
/// point at it by that field.
pub(super) const TAKEN_WITH: [(&str, &str); 3] = [("impact", "event"), ("content_note", "on"), ("knowledge", "fact")];

/// Delete one object, and what belongs to it: an event's impacts, an event's
/// or a scene's content notes, a fact's knowledge. Gives back its kind's
/// label.
pub(super) fn delete(recorder: &mut Recorder<'_>, world: &World, object: &Id) -> Result<String, String> {
    let kind = live_kind(world, object)?;
    if kind.single {
        return Err(format!(
            "the {} sheet cannot be deleted: a story always has one",
            kind.label
        ));
    }
    recorder.delete(object)?;
    for (kind_key, field_key) in TAKEN_WITH {
        for owned in world.pointing_at(kind_key, field_key, object) {
            recorder.delete(&owned)?;
        }
    }
    Ok(kind.label.clone())
}

impl Story {
    /// Add an object of `kind` called `name`, and give back its id. The
    /// kinds named by what they join (a relationship, an impact) can be
    /// added with no name, and filled in on their sheet.
    pub fn add_object(&mut self, kind: &Id, name: &str) -> Result<Id, String> {
        self.change(|recorder, world| {
            let found = world.kind(kind).ok_or("that kind is not in this story")?;
            add(recorder, world, found, name, None)
        })
    }

    /// Delete an object. It is hidden, not destroyed, so undo brings it back
    /// with everything it held. An event takes its impacts with it, and an
    /// event or scene its content notes.
    pub fn delete_object(&mut self, object: &Id) -> Result<(), String> {
        self.delete_objects(std::slice::from_ref(object))
    }

    /// Delete several objects as one change, so one undo brings them all
    /// back: the events `dd` takes out of the plot together.
    pub fn delete_objects(&mut self, objects: &[Id]) -> Result<(), String> {
        if objects.is_empty() {
            return Ok(());
        }
        self.change(|recorder, world| {
            let mut kinds = Vec::new();
            for object in objects {
                kinds.push(delete(recorder, world, object)?);
            }
            let label = match objects {
                [one] => format!("delete {} {}", kinds[0], world.name(one)),
                _ if kinds.iter().all(|kind| *kind == kinds[0]) => format!("delete {} {}s", objects.len(), kinds[0]),
                _ => format!("delete {} things", objects.len()),
            };
            Ok(((), label))
        })
    }

    /// Set what `object` holds for `field` (on one side of a field held each
    /// way); `None` clears it. Gives back whether anything changed: setting
    /// a value to itself writes nothing.
    pub fn set_value(&mut self, object: &Id, field: &Id, side: Side, value: Option<Value>) -> Result<bool, String> {
        self.change(|recorder, world| {
            let found = field_of(world, object, field, side)?;
            let changed = set(recorder, world, object, found, side, value)?;
            Ok((changed, set_label(world, object, found, side)))
        })
    }

    /// Set a field from what a person typed: a line as it is, a dial as a
    /// number, a choice by its label, a reference by a name. Empty text
    /// clears the field.
    pub fn set_text(&mut self, object: &Id, field: &Id, side: Side, text: &str) -> Result<bool, String> {
        self.change(|recorder, world| {
            let found = field_of(world, object, field, side)?;
            let value = parsed(found, text, world)?;
            let changed = set(recorder, world, object, found, side, value)?;
            Ok((changed, set_label(world, object, found, side)))
        })
    }

    /// Move a dial `steps` steps up, or down if negative, stopping at the
    /// ends of its range. One call is one change, however many steps.
    pub fn step_dial(&mut self, object: &Id, field: &Id, side: Side, steps: i64) -> Result<bool, String> {
        self.change(|recorder, world| {
            let found = field_of(world, object, field, side)?;
            let Shape::Dial(dial) = &found.shape else {
                return Err(format!("{} is not a dial", found.label));
            };
            let current = world.value(object, field, side).and_then(Value::number);
            let next = dial.stepped(current, steps);
            let changed = set(recorder, world, object, found, side, Some(Value::Number(next)))?;
            Ok((changed, set_label(world, object, found, side)))
        })
    }

    /// Turn a yes-or-no field over.
    pub fn toggle_flag(&mut self, object: &Id, field: &Id) -> Result<bool, String> {
        self.change(|recorder, world| {
            let found = field_of(world, object, field, Side::Both)?;
            if !matches!(found.shape, Shape::Flag) {
                return Err(format!("{} is not yes or no", found.label));
            }
            let on = world
                .value(object, field, Side::Both)
                .and_then(Value::number)
                .is_some_and(|n| n != 0);
            let changed = set(
                recorder,
                world,
                object,
                found,
                Side::Both,
                Some(Value::Number(i64::from(!on))),
            )?;
            Ok((changed, set_label(world, object, found, Side::Both)))
        })
    }

    /// Keep one field of a dynamic character or relationship from
    /// changing with events, or let it change again. Gives back whether it is now held. (D-034)
    pub fn toggle_hold(&mut self, object: &Id, field: &Id) -> Result<bool, String> {
        self.change(|recorder, world| {
            let kind = live_kind(world, object)?;
            let found = world
                .field(field)
                .filter(|_| world.field_owner(field) == Some(&kind.id))
                .ok_or_else(|| format!("a {} has no such field", kind.label))?;
            if !matches!(kind.key.as_str(), "character" | "relationship") || !kind.built_in {
                return Err("only a character's or a relationship's fields can be held static".to_string());
            }
            if !world.is_dynamic(object) {
                return Err(format!(
                    "{} is static, so every field already is; make them dynamic first",
                    world.name(object)
                ));
            }
            let held = !world.object(object).is_some_and(|found| found.held.contains(field));
            recorder.hold(object, field, held)?;
            let name = world.name(object);
            let label = if held {
                format!("hold {} on {name} static", found.label)
            } else {
                format!("let {} on {name} change", found.label)
            };
            Ok((held, label))
        })
    }

    /// Lock an object, or unlock it. Models and agents leave a locked one
    /// alone. Gives back whether it is now locked. (WORLD-007)
    pub fn toggle_lock(&mut self, object: &Id) -> Result<bool, String> {
        self.change(|recorder, world| {
            live_kind(world, object)?;
            let locked = !world.object(object).is_some_and(|found| found.locked);
            recorder.lock(object, locked)?;
            // The world here was read with the write lock held, so it is
            // what the file holds.
            let verb = if locked { "lock" } else { "unlock" };
            Ok((locked, format!("{verb} {}", world.name(object))))
        })
    }

    /// Make a relationship between two characters, or give back the one
    /// they have. (D-034)
    pub fn add_relationship(&mut self, a: &Id, b: &Id) -> Result<Id, String> {
        let world = self.world()?;
        if a == b {
            return Err("a relationship is between two different characters".to_string());
        }
        for existing in world.relationships_of(a) {
            if world.reference(&existing, "a").as_ref() == Some(b)
                || world.reference(&existing, "b").as_ref() == Some(b)
            {
                return Ok(existing);
            }
        }
        self.change(|recorder, world| {
            let kind = world
                .kind_by_key("relationship")
                .ok_or("this story has no relationship kind")?;
            for person in [a, b] {
                if !world.is_kind(person, "character") {
                    return Err("a relationship is between two characters".to_string());
                }
            }
            let given = vec![
                (
                    built_in_field(world, "relationship", "a")?.id.clone(),
                    Side::Both,
                    Value::Text(a.0.clone()),
                ),
                (
                    built_in_field(world, "relationship", "b")?.id.clone(),
                    Side::Both,
                    Value::Text(b.0.clone()),
                ),
            ];
            let object = create(recorder, world, kind, None, given)?;
            let label = format!("add relationship {} ⇄ {}", world.name(a), world.name(b));
            Ok((object, label))
        })
    }

    /// Add one of the built-in kinds that join others, with the references
    /// it starts with: an impact of an event on a target, who knows a fact,
    /// a content note on an event or scene.
    pub fn add_joined(&mut self, kind_key: &str, refs: &[(&str, &Id)]) -> Result<Id, String> {
        self.change(|recorder, world| {
            let kind = world
                .kind_by_key(kind_key)
                .ok_or_else(|| format!("this story has no {kind_key} kind"))?;
            let mut given = Vec::new();
            for (key, id) in refs {
                let field = built_in_field(world, kind_key, key)?;
                let value = checked(field, Some(Value::Text(id.0.clone())), world)?.ok_or("an empty reference")?;
                given.push((field.id.clone(), Side::Both, value));
            }
            let object = create(recorder, world, kind, None, given)?;
            let named: Vec<String> = refs.iter().map(|(_, id)| world.name(id).to_string()).collect();
            Ok((object, format!("add {} for {}", kind.label, named.join(", "))))
        })
    }
}
