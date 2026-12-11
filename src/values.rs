//! What a field can hold, and turning what a person typed into it.
//!
//! The same rules apply whoever asks (a key in the terminal, an agent, an
//! impact worked out along the plot), so no face can store what another
//! could not read back.

use crate::model::{Field, Id, Shape, Value, join_ids, ref_ids, tidy_tags};
use crate::world::World;

/// One line means one line: breaks and other control characters become
/// spaces, so nothing typed or pasted can split a row.
pub fn one_line(text: &str) -> String {
    let tidy: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    tidy.trim().to_string()
}

/// Long text keeps its line breaks, written the one way (`\n`), and loses
/// other control characters and the blank space at its end. A byte order
/// mark at its start, which some editors put there, belongs to the file
/// and not the text, and is dropped too.
pub fn long_text(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let kept: String = text
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect();
    kept.trim_end().to_string()
}

/// Make sure `value` is something `field` can hold, tidying it on the way.
/// `None` means not set; an empty text is not set either.
pub fn checked(field: &Field, value: Option<Value>, world: &World) -> Result<Option<Value>, String> {
    let label = &field.label;
    let Some(value) = value else { return Ok(None) };
    let wrong = |wanted: &str| Err(format!("{label} takes {wanted}"));
    let value = match (&field.shape, value) {
        (Shape::Line | Shape::When, Value::Text(text)) => Some(one_line(&text)),
        (Shape::Prose, Value::Text(text)) => Some(long_text(&text)),
        (Shape::Tags, Value::Text(text)) => Some(tidy_tags(&text)),
        (Shape::Dial(dial), Value::Number(n)) => {
            if n < dial.low || n > dial.high {
                return Err(format!("{label} goes from {} to {}", dial.low, dial.high));
            }
            return Ok(Some(Value::Number(n)));
        }
        (Shape::Number | Shape::Order, Value::Number(n)) => return Ok(Some(Value::Number(n))),
        (Shape::Flag, Value::Number(n)) => return Ok(Some(Value::Number(i64::from(n != 0)))),
        (Shape::Choice(options), Value::Text(id)) => {
            if !options.iter().any(|option| option.id.as_str() == id) {
                return Err(format!("that is not one of the choices for {label}"));
            }
            Some(id)
        }
        (Shape::Ref(target), Value::Text(id)) => {
            let id = id.trim().to_string();
            if id.is_empty() {
                None
            } else {
                fits(world, field, target.as_ref(), &Id::new(id.as_str()))?;
                Some(id)
            }
        }
        (Shape::Refs(target), Value::Text(ids)) => {
            let mut kept: Vec<Id> = Vec::new();
            for id in ref_ids(&ids) {
                fits(world, field, target.as_ref(), &id)?;
                if !kept.contains(&id) {
                    kept.push(id);
                }
            }
            Some(join_ids(&kept))
        }
        (Shape::Field, Value::Text(id)) => {
            if world.field(&Id::new(id.as_str())).is_none() {
                return Err("that field is not in this story".to_string());
            }
            Some(id)
        }
        (Shape::Line | Shape::When | Shape::Prose | Shape::Tags, Value::Number(_)) => return wrong("text"),
        (Shape::Dial(_) | Shape::Number | Shape::Order, Value::Text(_)) => return wrong("a number"),
        (Shape::Flag, Value::Text(_)) => return wrong("yes or no"),
        (Shape::Choice(_), Value::Number(_)) => return wrong("one of its choices"),
        (Shape::Ref(_) | Shape::Refs(_), Value::Number(_)) => return wrong("a reference to another object"),
        (Shape::Field, Value::Number(_)) => return wrong("one of a kind's fields"),
    };
    Ok(value.filter(|text| !text.is_empty()).map(Value::Text))
}

/// A reference must name an object that is in the story, of the kind the
/// field points at.
fn fits(world: &World, field: &Field, target: Option<&Id>, id: &Id) -> Result<(), String> {
    let Some(kind) = world.kind_of(id) else {
        return Err(format!("{} points at something that is not in the story", field.label));
    };
    match target {
        Some(target) if *target != kind.id => {
            let wanted = world.kind(target).map_or("another kind", |kind| kind.label.as_str());
            Err(format!("{} takes a {wanted}, not a {}", field.label, kind.label))
        }
        _ => Ok(()),
    }
}

/// A whole number as a person might type it: `2400`, `2,400`, `+3`, `−2`.
pub fn whole_number(text: &str) -> Option<i64> {
    let cleaned: String = text
        .trim()
        .replace('−', "-")
        .chars()
        .filter(|c| *c != ',' && *c != '_' && !c.is_whitespace())
        .collect();
    let cleaned = cleaned.strip_prefix('+').unwrap_or(&cleaned);
    cleaned.parse().ok()
}

/// Turn what a person typed into a value for `field`: text as it is, a dial
/// or a number as a number, a choice by its label, a reference by the name
/// of what it points at. Empty text clears the field.
pub fn parsed(field: &Field, text: &str, world: &World) -> Result<Option<Value>, String> {
    let typed = text.trim();
    let label = &field.label;
    match &field.shape {
        Shape::Line | Shape::When | Shape::Prose | Shape::Tags => Ok(Some(Value::Text(text.to_string()))),
        _ if typed.is_empty() => Ok(None),
        Shape::Dial(dial) => whole_number(typed)
            .map(|n| Some(Value::Number(n)))
            .ok_or_else(|| format!("{label} takes a whole number from {} to {}", dial.low, dial.high)),
        Shape::Number | Shape::Order => whole_number(typed)
            .map(|n| Some(Value::Number(n)))
            .ok_or_else(|| format!("{label} takes a whole number")),
        Shape::Flag => match typed.to_lowercase().as_str() {
            "yes" | "y" | "true" | "on" | "1" => Ok(Some(Value::Number(1))),
            "no" | "n" | "false" | "off" | "0" => Ok(Some(Value::Number(0))),
            _ => Err(format!("{label} takes yes or no")),
        },
        Shape::Choice(options) => options
            .iter()
            .find(|option| option.label.eq_ignore_ascii_case(typed))
            .map(|option| Some(Value::Text(option.id.0.clone())))
            .ok_or_else(|| {
                let labels: Vec<&str> = options.iter().map(|option| option.label.as_str()).collect();
                format!("{label} is one of: {}", labels.join(", "))
            }),
        Shape::Ref(target) => named(world, field, target.as_ref(), typed).map(|id| Some(Value::Text(id.0))),
        Shape::Refs(target) => {
            let mut ids = Vec::new();
            for name in typed.split(',').map(str::trim).filter(|name| !name.is_empty()) {
                ids.push(named(world, field, target.as_ref(), name)?);
            }
            Ok((!ids.is_empty()).then(|| Value::Text(join_ids(&ids))))
        }
        Shape::Field => Err(format!("{label} is picked from a list")),
    }
}

/// The value an impact's change gives its field. A change to a choice or
/// a reference is kept as what it names, an option's id or objects' ids,
/// so renaming the option or the object later loses nothing; one typed
/// before storypnt kept it so is read by its words.
pub fn change_value(field: &Field, text: &str, world: &World) -> Result<Option<Value>, String> {
    let kept = match &field.shape {
        Shape::Choice(options) => options.iter().any(|option| option.id.as_str() == text),
        Shape::Ref(_) | Shape::Refs(_) => {
            let ids = crate::model::ref_ids(text);
            !ids.is_empty() && ids.iter().all(|id| world.contains(id))
        }
        _ => false,
    };
    if kept {
        return Ok(Some(Value::Text(text.to_string())));
    }
    parsed(field, text, world)
}

/// The one object of the right kind called `name`, or whose id it is: an
/// id is how two things of one name are told apart, wherever a reference
/// is written, as it is when a change names what it changes.
fn named(world: &World, field: &Field, target: Option<&Id>, name: &str) -> Result<Id, String> {
    let by_id = Id::new(name.trim());
    if world
        .object(&by_id)
        .is_some_and(|object| target.is_none_or(|kind| object.kind == *kind))
    {
        return Ok(by_id);
    }
    let found: Vec<Id> = world
        .all()
        .iter()
        .filter(|object| target.is_none_or(|kind| object.kind == *kind))
        .filter(|object| world.name(&object.id).eq_ignore_ascii_case(name))
        .map(|object| object.id.clone())
        .collect();
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!("{}: nothing is called {name}", field.label)),
        many => {
            let ids: Vec<&str> = many.iter().map(Id::as_str).collect();
            Err(format!(
                "{}: more than one thing is called {name}; pick it from the list, or give its id: {}",
                field.label,
                ids.join(", ")
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_people_write_them() {
        assert_eq!(whole_number("2400"), Some(2400));
        assert_eq!(whole_number(" 2,400 "), Some(2400));
        assert_eq!(whole_number("+3"), Some(3));
        assert_eq!(whole_number("−2"), Some(-2));
        assert_eq!(whole_number("-2"), Some(-2));
        assert_eq!(whole_number("two"), None);
        assert_eq!(whole_number(""), None);
    }

    #[test]
    fn long_text_keeps_its_lines_and_loses_the_rest() {
        assert_eq!(long_text("one\r\ntwo\rthree\u{7}\n\n  "), "one\ntwo\nthree");
        assert_eq!(one_line(" a\nb\tc "), "a b c");
    }
}
