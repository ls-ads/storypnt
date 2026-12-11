//! The story as it stands, read from the file in one go.
//!
//! Faces show a `World`, and the planning views (the order of events, the
//! fortune lines, who stands where after an event) are worked out from one,
//! with no further reading of the file. It is plain data: making one is the
//! only part that touches the story file, and that is done by `tools`.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use crate::model::{Entry, Field, Id, Kind, NOT_A_CHOICE, Shape, Sheet, SheetRow, Side, Value, ref_ids};

/// One object, with everything it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub id: Id,
    pub kind: Id,
    pub position: i64,
    pub locked: bool,
    /// What it holds, field by field: one value for most fields, one for
    /// each direction of a field held each way. Kept by the field alone so
    /// that looking one up borrows the field's id instead of copying it:
    /// the planning views look up thousands at every change.
    pub values: HashMap<Id, Vec<(Side, Value)>>,
    /// Fields held static on this object. (D-034)
    pub held: HashSet<Id>,
}

impl Object {
    /// What it holds for `field` on `side`.
    pub fn value(&self, field: &Id, side: Side) -> Option<&Value> {
        self.values
            .get(field)?
            .iter()
            .find(|(held, _)| *held == side)
            .map(|(_, value)| value)
    }

    /// Hold `value` for `field` on `side`, in place of what was there.
    pub fn set(&mut self, field: Id, side: Side, value: Value) {
        let sides = self.values.entry(field).or_default();
        match sides.iter_mut().find(|(held, _)| *held == side) {
            Some(slot) => slot.1 = value,
            None => sides.push((side, value)),
        }
    }

    /// Every value it holds, with its field and side.
    pub fn each_value(&self) -> impl Iterator<Item = (&Id, Side, &Value)> {
        self.values
            .iter()
            .flat_map(|(field, sides)| sides.iter().map(move |(side, value)| (field, *side, value)))
    }
}

/// Every kind, field and live object of a story, at one moment.
///
/// A world made from another by reading a few objects again shares with it
/// everything those objects did not change: the definitions, the other
/// objects, and, when the order and the names stayed as they were, those
/// too. Nothing is copied that is the same. (PERF-004)
#[derive(Clone, Debug, Default)]
pub struct World {
    kinds: Arc<Vec<Kind>>,
    fields: Arc<HashMap<Id, Vec<Field>>>,
    field_kind: Arc<HashMap<Id, Id>>,
    objects: Vec<Arc<Object>>,
    index: Arc<HashMap<Id, usize>>,
    by_kind: Arc<HashMap<Id, Vec<usize>>>,
    names: Arc<HashMap<Id, String>>,
    /// For each reference field and each object it points at, the objects
    /// pointing there, in world order. Worked out the first time it is
    /// asked for, as a brief asks for impacts and knowledge dozens of
    /// times; a world made after a change starts without it.
    pointing: OnceLock<HashMap<(Id, Id), Vec<Id>>>,
}

/// The fields, beyond its name field, that an object of each kind is named
/// from (see `work_out_names`). A change to any other field cannot change a
/// name. Kept in step with `work_out_names`; a test changes every field of
/// every kind and checks.
const NAMED_FROM: [(&str, &[&str]); 5] = [
    ("relationship", &["a", "b"]),
    ("scene", &["tells"]),
    ("impact", &["event", "target", "field", "change", "amount"]),
    ("knowledge", &["reader", "holder", "how", "fact"]),
    ("content_note", &["topic", "on"]),
];

/// Shown in a list for an object with no name of its own.
pub const UNNAMED: &str = "(unnamed)";

impl World {
    /// Put a world together from what the file holds. `fields` come kind by
    /// kind in sheet order; `objects` in any order.
    pub fn new(kinds: Vec<Kind>, fields: Vec<(Id, Field)>, objects: Vec<Object>) -> World {
        let mut by_field_kind: HashMap<Id, Vec<Field>> = HashMap::new();
        let mut field_kind = HashMap::new();
        for (kind, field) in fields {
            field_kind.insert(field.id.clone(), kind.clone());
            by_field_kind.entry(kind).or_default().push(field);
        }
        let mut world = World {
            kinds: Arc::new(kinds),
            fields: Arc::new(by_field_kind),
            field_kind: Arc::new(field_kind),
            ..World::default()
        };
        world.place(objects.into_iter().map(Arc::new).collect());
        world.names = Arc::new(world.work_out_names());
        world
    }

    /// This world with some objects as they now are: each of `fresh` read
    /// again from the file, or `None` for one no longer in the story. The
    /// kinds and fields are this world's.
    pub fn with_objects(&self, fresh: Vec<(Id, Option<Object>)>) -> World {
        // Whether every object read again is one this world has, of the
        // same kind and with the same values for whatever it is named from:
        // then no name anywhere can have changed.
        let kept = |id: &Id, object: &Option<Object>| match (self.object(id), object) {
            (Some(old), Some(new)) => old.kind == new.kind && self.named_alike(old, new),
            _ => false,
        };
        let names_kept = fresh.iter().all(|(id, object)| kept(id, object));
        let order_kept = names_kept
            && fresh
                .iter()
                .all(|(id, object)| object.as_ref().map(|new| new.position) == self.object(id).map(|old| old.position));
        let mut world = World {
            kinds: self.kinds.clone(),
            fields: self.fields.clone(),
            field_kind: self.field_kind.clone(),
            ..World::default()
        };
        if order_kept {
            // The common case, a value changed: each object read again takes
            // the place of what it was, and the rest is shared.
            world.objects = self.objects.clone();
            for (id, object) in fresh {
                if let (Some(at), Some(object)) = (self.index.get(&id), object) {
                    world.objects[*at] = Arc::new(object);
                }
            }
            world.index = self.index.clone();
            world.by_kind = self.by_kind.clone();
        } else {
            let replaced: HashSet<&Id> = fresh.iter().map(|(id, _)| id).collect();
            let mut objects: Vec<Arc<Object>> = self
                .objects
                .iter()
                .filter(|object| !replaced.contains(&object.id))
                .cloned()
                .collect();
            objects.extend(fresh.into_iter().filter_map(|(_, object)| object.map(Arc::new)));
            world.place(objects);
        }
        world.names = if names_kept {
            self.names.clone()
        } else {
            Arc::new(world.work_out_names())
        };
        world
    }

    /// Put the objects in order, kind by kind and each kind in its own
    /// order, and index them.
    fn place(&mut self, objects: Vec<Arc<Object>>) {
        // Each object's kind is looked up once, not at every comparison.
        let kind_rank: HashMap<&Id, usize> = self
            .kinds
            .iter()
            .enumerate()
            .map(|(rank, kind)| (&kind.id, rank))
            .collect();
        let mut ranked: Vec<(usize, Arc<Object>)> = objects
            .into_iter()
            .filter_map(|object| kind_rank.get(&object.kind).map(|rank| (*rank, object)))
            .collect();
        ranked.sort_by(|(a_rank, a), (b_rank, b)| (a_rank, a.position, &a.id).cmp(&(b_rank, b.position, &b.id)));
        let objects: Vec<Arc<Object>> = ranked.into_iter().map(|(_, object)| object).collect();
        let mut index = HashMap::with_capacity(objects.len());
        let mut by_kind: HashMap<Id, Vec<usize>> = HashMap::new();
        for (at, object) in objects.iter().enumerate() {
            index.insert(object.id.clone(), at);
            by_kind.entry(object.kind.clone()).or_default().push(at);
        }
        self.objects = objects;
        self.index = Arc::new(index);
        self.by_kind = Arc::new(by_kind);
    }

    /// Whether two states of one object hold the same for every field its
    /// name, or any name made from it, comes from.
    fn named_alike(&self, old: &Object, new: &Object) -> bool {
        let kind = self.kind(&old.kind).map_or("", |kind| kind.key.as_str());
        let keys = NAMED_FROM
            .iter()
            .find(|(named, _)| *named == kind)
            .map_or(&[][..], |(_, keys)| keys);
        self.fields(&old.kind)
            .iter()
            .filter(|field| field.is_name || keys.contains(&field.key.as_str()))
            .all(|field| old.values.get(&field.id) == new.values.get(&field.id))
    }

    // ---- kinds and fields ----

    pub fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    pub fn kind(&self, id: &Id) -> Option<&Kind> {
        self.kinds.iter().find(|kind| kind.id == *id)
    }

    pub fn kind_by_key(&self, key: &str) -> Option<&Kind> {
        self.kinds.iter().find(|kind| kind.key == key)
    }

    /// A kind's fields in sheet order, hidden ones included.
    pub fn fields(&self, kind: &Id) -> &[Field] {
        self.fields.get(kind).map_or(&[], Vec::as_slice)
    }

    pub fn field(&self, id: &Id) -> Option<&Field> {
        let kind = self.field_kind.get(id)?;
        self.fields(kind).iter().find(|field| field.id == *id)
    }

    /// The kind a field belongs to.
    pub fn field_owner(&self, field: &Id) -> Option<&Id> {
        self.field_kind.get(field)
    }

    pub fn field_by_key(&self, kind: &Id, key: &str) -> Option<&Field> {
        self.fields(kind).iter().find(|field| field.key == key)
    }

    // ---- objects ----

    pub fn object(&self, id: &Id) -> Option<&Object> {
        self.index.get(id).map(|at| self.objects[*at].as_ref())
    }

    pub fn contains(&self, id: &Id) -> bool {
        self.index.contains_key(id)
    }

    /// The objects of one kind, in the order they were added.
    pub fn objects_of(&self, kind: &Id) -> impl Iterator<Item = &Object> {
        self.by_kind
            .get(kind)
            .into_iter()
            .flatten()
            .map(|at| self.objects[*at].as_ref())
    }

    /// The objects of the built-in kind with this key.
    pub fn objects_of_key(&self, key: &str) -> Vec<&Object> {
        match self.kind_by_key(key) {
            Some(kind) => self.objects_of(&kind.id).collect(),
            None => Vec::new(),
        }
    }

    /// The kind an object belongs to.
    pub fn kind_of(&self, object: &Id) -> Option<&Kind> {
        self.object(object).and_then(|found| self.kind(&found.kind))
    }

    pub fn is_kind(&self, object: &Id, key: &str) -> bool {
        self.kind_of(object).is_some_and(|kind| kind.key == key)
    }

    /// The objects of one kind as a list shows them.
    pub fn entries(&self, kind: &Id) -> Vec<Entry> {
        self.objects_of(kind)
            .map(|object| Entry {
                id: object.id.clone(),
                name: self.name(&object.id).to_string(),
            })
            .collect()
    }

    /// The story's own object, which every story has one of.
    pub fn story(&self) -> Option<&Object> {
        self.objects_of_key("story").into_iter().next()
    }

    // ---- values ----

    pub fn value(&self, object: &Id, field: &Id, side: Side) -> Option<&Value> {
        self.object(object)?.value(field, side)
    }

    /// What an object holds for the field with this key.
    pub fn get(&self, object: &Id, key: &str) -> Option<&Value> {
        let found = self.object(object)?;
        let field = self.field_by_key(&found.kind, key)?;
        found.value(&field.id, Side::Both)
    }

    pub fn text(&self, object: &Id, key: &str) -> Option<&str> {
        self.get(object, key).and_then(Value::text)
    }

    pub fn number(&self, object: &Id, key: &str) -> Option<i64> {
        self.get(object, key).and_then(Value::number)
    }

    pub fn flag(&self, object: &Id, key: &str) -> bool {
        self.number(object, key).is_some_and(|n| n != 0)
    }

    /// The object a ref field points at, if it is still in the story.
    pub fn reference(&self, object: &Id, key: &str) -> Option<Id> {
        let id = Id::new(self.text(object, key)?);
        self.contains(&id).then_some(id)
    }

    /// The objects a refs field points at that are still in the story.
    pub fn references(&self, object: &Id, key: &str) -> Vec<Id> {
        self.text(object, key)
            .map(ref_ids)
            .unwrap_or_default()
            .into_iter()
            .filter(|id| self.contains(id))
            .collect()
    }

    /// The label of the option a choice field holds, by key.
    pub fn choice(&self, object: &Id, key: &str) -> Option<&str> {
        let found = self.object(object)?;
        let field = self.field_by_key(&found.kind, key)?;
        let Shape::Choice(options) = &field.shape else {
            return None;
        };
        let held = found.value(&field.id, Side::Both)?.text()?;
        options
            .iter()
            .find(|option| option.id.as_str() == held)
            .map(|option| option.label.as_str())
    }

    /// Whether events may change an object: a character or relationship
    /// that is not dynamic may not. Other kinds always may. (D-030, D-034)
    pub fn is_dynamic(&self, object: &Id) -> bool {
        match self.kind_of(object).map(|kind| kind.key.as_str()) {
            Some("character" | "relationship") => self.choice(object, "over_time") == Some("dynamic"),
            _ => true,
        }
    }

    // ---- names ----

    /// What a list calls an object.
    pub fn name(&self, object: &Id) -> &str {
        self.names.get(object).map_or(UNNAMED, String::as_str)
    }

    /// The objects called `name`, in any case. A scene with no name of its
    /// own goes by the event it tells: where a name is shared by one object
    /// named in its own right and others named after it, it means that one.
    pub fn called(&self, name: &str) -> Vec<Id> {
        let name = name.trim();
        let found: Vec<Id> = self
            .all()
            .iter()
            .filter(|object| self.name(&object.id).eq_ignore_ascii_case(name))
            .map(|object| object.id.clone())
            .collect();
        if found.len() > 1 {
            let own: Vec<Id> = found.iter().filter(|id| self.names_itself(id)).cloned().collect();
            if own.len() == 1 {
                return own;
            }
        }
        found
    }

    /// A name that starts with a kind and a colon, as `place:Ironhold`, split
    /// into the kind and the rest, so two things of one name and different
    /// kinds can be told apart where a name is written. `None` when the part
    /// before the colon is no kind's key or label: a name may hold a colon.
    pub fn kind_named_in<'t>(&self, text: &'t str) -> Option<(&Kind, &'t str)> {
        let (kind, rest) = text.trim().split_once(':')?;
        let kind = kind.trim();
        let found = self
            .kinds
            .iter()
            .find(|found| found.key.eq_ignore_ascii_case(kind) || found.label.eq_ignore_ascii_case(kind))?;
        Some((found, rest.trim()))
    }

    /// The objects a name as written means: `called`, but a `kind:` in front
    /// keeps to that kind. A name holding a colon that matches as a whole
    /// still finds its object.
    pub fn called_as(&self, text: &str) -> Vec<Id> {
        if let Some((kind, name)) = self.kind_named_in(text) {
            let of_kind: Vec<Id> = self
                .called(name)
                .into_iter()
                .filter(|id| self.object(id).is_some_and(|object| object.kind == kind.id))
                .collect();
            if !of_kind.is_empty() {
                return of_kind;
            }
        }
        self.called(text)
    }

    /// Each of `ids` as its kind and id, for an error that asks which:
    /// "place 3f2a, group 9c1d".
    pub fn kinds_and_ids(&self, ids: &[Id]) -> String {
        ids.iter()
            .map(|id| {
                let kind = self.kind_of(id).map_or("thing", |kind| kind.label.as_str());
                format!("{kind} {}", id.as_str())
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Whether an object's name is in its own name field, rather than made
    /// from what it joins or tells.
    fn names_itself(&self, id: &Id) -> bool {
        let Some(object) = self.object(id) else { return false };
        self.fields(&object.kind)
            .iter()
            .find(|field| field.is_name)
            .and_then(|field| object.value(&field.id, Side::Both))
            .is_some_and(|value| match value {
                Value::Text(text) => !text.trim().is_empty(),
                Value::Number(_) => true,
            })
    }

    /// A name for each object: its name field, or, for the kinds named by
    /// what they join (a relationship by its two people, an impact by its
    /// event and target), words made from those.
    fn work_out_names(&self) -> HashMap<Id, String> {
        let mut names: HashMap<Id, String> = HashMap::new();
        for object in &self.objects {
            if let Some(name) = self
                .fields(&object.kind)
                .iter()
                .find(|field| field.is_name)
                .and_then(|field| object.value(&field.id, Side::Both))
            {
                let name = match name {
                    Value::Text(text) => text.clone(),
                    Value::Number(number) => number.to_string(),
                };
                if !name.trim().is_empty() {
                    names.insert(object.id.clone(), name);
                }
            }
        }
        // Relationships and scenes are named from objects named above;
        // impacts and the rest may be named from relationships and scenes.
        for round in ["relationship", "scene"].iter().map(|key| vec![*key]).chain([vec![]]) {
            let mut found = Vec::new();
            for object in &self.objects {
                if names.contains_key(&object.id) {
                    continue;
                }
                let key = self.kind(&object.kind).map_or("", |kind| kind.key.as_str());
                if !round.is_empty() && !round.contains(&key) {
                    continue;
                }
                let called = |id: Option<Id>| match id {
                    Some(id) => names.get(&id).cloned().unwrap_or_else(|| UNNAMED.to_string()),
                    None => "?".to_string(),
                };
                let name = match key {
                    "relationship" => format!(
                        "{} ⇄ {}",
                        called(self.reference(&object.id, "a")),
                        called(self.reference(&object.id, "b"))
                    ),
                    "scene" => match self.references(&object.id, "tells").first() {
                        Some(event) => called(Some(event.clone())),
                        None => "(a scene telling no event)".to_string(),
                    },
                    "impact" => {
                        let event = called(self.reference(&object.id, "event"));
                        let target = called(self.reference(&object.id, "target"));
                        match self.impact_field(&object.id) {
                            Some(field) => {
                                let change = self.change_words(&object.id).unwrap_or_else(|| "?".to_string());
                                format!("{event}: {} of {target} {change}", field.label)
                            }
                            None => {
                                let amount = self.number(&object.id, "amount").unwrap_or(0);
                                format!("{event}: {target} {}", signed(amount))
                            }
                        }
                    }
                    "knowledge" => {
                        let who = if self.flag(&object.id, "reader") {
                            "the reader".to_string()
                        } else {
                            called(self.reference(&object.id, "holder"))
                        };
                        let verb = if self.choice(&object.id, "how") == Some("believes it wrongly") {
                            "believes"
                        } else {
                            "knows"
                        };
                        format!("{who} {verb}: {}", called(self.reference(&object.id, "fact")))
                    }
                    "content_note" => format!(
                        "{} · {}",
                        called(self.reference(&object.id, "topic")),
                        called(self.reference(&object.id, "on"))
                    ),
                    _ => continue,
                };
                found.push((object.id.clone(), name));
            }
            names.extend(found);
        }
        names
    }

    /// The field of its target an impact changes, if it names one.
    pub fn impact_field(&self, impact: &Id) -> Option<&Field> {
        let id = Id::new(self.text(impact, "field")?);
        self.field(&id)
    }

    /// An impact's change as words: an option by its label and objects by
    /// their names, as they are called now; anything else as typed.
    pub fn change_words(&self, impact: &Id) -> Option<String> {
        let text = self.text(impact, "change")?;
        let Some(field) = self.impact_field(impact) else {
            return Some(text.to_string());
        };
        if !matches!(field.shape, Shape::Choice(_) | Shape::Ref(_) | Shape::Refs(_)) {
            return Some(text.to_string());
        }
        match crate::values::change_value(field, text, self) {
            Ok(Some(value)) => Some(self.shown(field, &value)),
            _ => Some(text.to_string()),
        }
    }

    // ---- showing values ----

    /// A value as words for a reader: an option's label, a reference's name.
    pub fn shown(&self, field: &Field, value: &Value) -> String {
        match (&field.shape, value) {
            (Shape::Choice(options), Value::Text(id)) => options
                .iter()
                .find(|option| option.id.as_str() == id)
                .map_or_else(|| NOT_A_CHOICE.to_string(), |option| option.label.clone()),
            (Shape::Ref(_), Value::Text(id)) => self.reference_name(&Id::new(id.as_str())),
            (Shape::Refs(_), Value::Text(ids)) => ref_ids(ids)
                .iter()
                .map(|id| self.reference_name(id))
                .collect::<Vec<_>>()
                .join(", "),
            (Shape::Flag, Value::Number(n)) => if *n != 0 { "yes" } else { "no" }.to_string(),
            (Shape::Number, Value::Number(n)) => thousands(*n),
            (Shape::Field, Value::Text(id)) => self
                .field(&Id::new(id.as_str()))
                .map_or_else(|| "(a field taken away)".to_string(), |field| field.label.clone()),
            (_, Value::Text(text)) => text.clone(),
            (_, Value::Number(n)) => n.to_string(),
        }
    }

    fn reference_name(&self, id: &Id) -> String {
        if self.contains(id) {
            self.name(id).to_string()
        } else {
            "(deleted)".to_string()
        }
    }

    /// Every field of one object with what it holds, in sheet order, or
    /// `None` if there is no such object. Hidden fields are left out; a
    /// field held each way gives a row for each direction.
    pub fn sheet(&self, object: &Id) -> Option<Sheet> {
        let found = self.object(object)?;
        let kind = self.kind(&found.kind)?.clone();
        let mut rows = Vec::new();
        for field in self.fields(&found.kind).iter().filter(|field| !field.hidden) {
            let sides: &[Side] = if field.each_way {
                &[Side::AB, Side::BA]
            } else {
                &[Side::Both]
            };
            for side in sides {
                let value = found.value(&field.id, *side).cloned();
                let shown = value
                    .as_ref()
                    .map_or_else(String::new, |value| self.shown(field, value));
                rows.push(SheetRow {
                    field: field.clone(),
                    side: *side,
                    value,
                    shown,
                    held: found.held.contains(&field.id),
                    moved_by: None,
                });
            }
        }
        Some(Sheet {
            object: object.clone(),
            kind,
            name: self.name(object).to_string(),
            rows,
            locked: found.locked,
        })
    }

    /// How a relationship's two directions read: `Ada → Bram`.
    pub fn direction(&self, relationship: &Id, side: Side) -> String {
        let a = self
            .reference(relationship, "a")
            .map_or_else(|| "?".to_string(), |id| first_name(self.name(&id)));
        let b = self
            .reference(relationship, "b")
            .map_or_else(|| "?".to_string(), |id| first_name(self.name(&id)));
        match side {
            Side::AB => format!("{a} → {b}"),
            Side::BA => format!("{b} → {a}"),
            Side::Both => format!("{a} ⇄ {b}"),
        }
    }

    /// The relationships a character is in.
    pub fn relationships_of(&self, character: &Id) -> Vec<Id> {
        self.objects_of_key("relationship")
            .into_iter()
            .filter(|relationship| {
                self.reference(&relationship.id, "a").as_ref() == Some(character)
                    || self.reference(&relationship.id, "b").as_ref() == Some(character)
            })
            .map(|relationship| relationship.id.clone())
            .collect()
    }

    /// The objects that point at `object` through a field with this key:
    /// the impacts of an event, the knowledge of a fact.
    pub fn pointing_at(&self, kind_key: &str, field_key: &str, object: &Id) -> Vec<Id> {
        let Some(kind) = self.kind_by_key(kind_key) else {
            return Vec::new();
        };
        let Some(field) = self.field_by_key(&kind.id, field_key) else {
            return Vec::new();
        };
        if !self.contains(object) {
            return Vec::new();
        }
        if !matches!(field.shape, Shape::Ref(_)) {
            // A field of any other shape is read object by object, as it
            // always was; only references are indexed.
            return self
                .objects_of(&kind.id)
                .filter(|other| self.reference(&other.id, field_key).as_ref() == Some(object))
                .map(|other| other.id.clone())
                .collect();
        }
        let pointing = self.pointing.get_or_init(|| self.work_out_pointing());
        pointing
            .get(&(field.id.clone(), object.clone()))
            .cloned()
            .unwrap_or_default()
    }

    /// Every object a reference field points at, with what points there.
    fn work_out_pointing(&self) -> HashMap<(Id, Id), Vec<Id>> {
        let mut pointing: HashMap<(Id, Id), Vec<Id>> = HashMap::new();
        for object in &self.objects {
            for field in self.fields(&object.kind) {
                if !matches!(field.shape, Shape::Ref(_)) {
                    continue;
                }
                if let Some(target) = object.value(&field.id, Side::Both).and_then(Value::text)
                    && !target.is_empty()
                {
                    pointing
                        .entry((field.id.clone(), Id::new(target)))
                        .or_default()
                        .push(object.id.clone());
                }
            }
        }
        pointing
    }

    /// Every live object, in kind order.
    pub fn all(&self) -> &[Arc<Object>] {
        &self.objects
    }
}

/// The first word of a name, for tight spaces: `Ada Voss` → `Ada`. A
/// leading article is passed over, or `The Meridian` and `The inspection`
/// would both be `The`.
pub fn first_name(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = words.next().unwrap_or(name);
    let article = ["the", "a", "an"]
        .iter()
        .any(|article| first.eq_ignore_ascii_case(article));
    match words.next() {
        Some(second) if article => second.to_string(),
        _ => first.to_string(),
    }
}

/// A whole number with a sign always shown: `+2`, `−1`, `0`.
pub fn signed(n: i64) -> String {
    match n {
        0 => "0".to_string(),
        n if n > 0 => format!("+{n}"),
        n => format!("−{}", n.unsigned_abs()),
    }
}

/// A whole number with its thousands marked: `21,480`.
pub fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    if n < 0 { format!("−{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_shown_with_their_thousands_and_signs() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(21480), "21,480");
        assert_eq!(thousands(-1234567), "−1,234,567");
        assert_eq!(signed(2), "+2");
        assert_eq!(signed(-1), "−1");
        assert_eq!(signed(0), "0");
    }

    #[test]
    fn a_first_name_is_the_first_word_after_any_article() {
        assert_eq!(first_name("Ada Voss"), "Ada");
        assert_eq!(first_name("Bram"), "Bram");
        assert_eq!(first_name("The Meridian"), "Meridian");
        assert_eq!(first_name("an inspection"), "inspection");
        assert_eq!(first_name("The"), "The");
    }
}
