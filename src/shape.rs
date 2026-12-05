//! A story's kinds and fields in words: what each field takes, put so
//! that whoever reads it can write a value to it. An agent is told this
//! by `storypnt mcp`, and a model by the harness when it is asked for
//! changes to the story. Pure.

use crate::model::{Field, Id, Kind, Shape};
use crate::world::World;

/// Every kind with its fields by key: enough to choose one to read in full.
pub fn kinds_in_short(world: &World) -> String {
    let mut text = String::from("The kinds in this story and their fields (kinds with a kind gives one in full):\n");
    for kind in world.kinds() {
        let count = world.objects_of(&kind.id).count();
        let fields: Vec<&str> = shown_fields(world, kind).map(|field| field.key.as_str()).collect();
        let note = if kind.single {
            one_of(kind).to_string()
        } else {
            format!("{}, {count}", kind.plural)
        };
        text.push_str(&format!("- {} ({note}): {}\n", kind.key, fields.join(", ")));
    }
    text
}

/// What the one object of a kind the story holds one of is.
fn one_of(kind: &Kind) -> &'static str {
    if kind.key == "story" {
        "the story itself"
    } else {
        "one only, made with the story"
    }
}

/// One kind in full: each field, what it takes and what it is for.
pub fn kind_in_full(world: &World, kind: &Kind) -> String {
    let count = world.objects_of(&kind.id).count();
    let mut text = if kind.single {
        format!("{}: {}. Its fields:\n", kind.key, one_of(kind))
    } else {
        format!("{} ({}): {count} in the story. Their fields:\n", kind.key, kind.plural)
    };
    if !world.fields(&kind.id).iter().any(|field| field.is_name) {
        text.push_str("(One is named by what it joins: add it with no name, then set what it joins.)\n");
    }
    for field in shown_fields(world, kind) {
        let each_way = if field.each_way {
            " Held each way: set it with way ab (first to second) or ba."
        } else {
            ""
        };
        text.push_str(&format!(
            "- {} ({}): {}.{each_way}\n",
            field.key,
            field_type(world, field),
            field.hint
        ));
    }
    text
}

fn shown_fields<'w>(world: &'w World, kind: &Kind) -> impl Iterator<Item = &'w Field> {
    world.fields(&kind.id).iter().filter(|field| !field.hidden)
}

/// What a field takes, in words an agent can type to.
fn field_type(world: &World, field: &Field) -> String {
    let kind_named = |kind: &Option<Id>, plural: bool| {
        kind.as_ref()
            .and_then(|kind| world.kind(kind))
            .map_or("object", |kind| if plural { &kind.plural } else { &kind.label })
            .to_string()
    };
    match &field.shape {
        Shape::Line => "a line".to_string(),
        Shape::Prose => "long text".to_string(),
        Shape::Dial(dial) => {
            let bands: Vec<String> = dial
                .bands
                .iter()
                .map(|band| format!("{}–{} {}", band.low, band.high, band.words))
                .collect();
            format!("dial {} to {}: {}", dial.low, dial.high, bands.join(", "))
        }
        Shape::Number => "a whole number".to_string(),
        Shape::Choice(options) => {
            let labels: Vec<&str> = options.iter().map(|option| option.label.as_str()).collect();
            format!("one of: {}", labels.join(", "))
        }
        Shape::Tags => "labels, comma separated".to_string(),
        Shape::Ref(kind) => format!("one {}, by name", kind_named(kind, false)),
        Shape::Refs(kind) => format!("{}, by name, comma separated", kind_named(kind, true)),
        Shape::Flag => "yes or no".to_string(),
        Shape::When => "a moment in story time, in words".to_string(),
        Shape::Field => "a field of what it changes, by name".to_string(),
        Shape::Order => "kept by storypnt".to_string(),
    }
}
