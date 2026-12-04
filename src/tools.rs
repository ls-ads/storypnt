//! Everything that can be done to a story, in one place.
//!
//! Every face of the program (the terminal view now; agents and the command
//! line later) reads and changes a story through `Story`, and nothing else
//! touches the file. A change and its entry in the change log are committed
//! together or not at all, so there is never a change without a record, and
//! never one that undo cannot reach. (SAFE-001, WORLD-006)

use std::path::Path;

use crate::history::{self, Receipt};
use crate::model::{Entry, Field, Id, Kind, Shape, Sheet, SheetRow, Value};
use crate::store::{Store, What};

/// An open story.
pub struct Story {
    store: Store,
}

/// Who made a change. Never a person's or a machine's name: the file must
/// carry nothing that says whose computer it was written on. (FILE-004)
const AUTHOR: &str = "author";

impl Story {
    /// Make a new story file. Never replaces an existing file.
    pub fn create(path: &Path) -> Result<Story, String> {
        Store::create(path).map(|store| Story { store })
    }

    pub fn open(path: &Path) -> Result<Story, String> {
        Store::open(path).map(|store| Story { store })
    }

    /// Close the story, leaving one file behind. (FILE-006)
    pub fn close(self) -> Result<(), String> {
        self.store.close()
    }

    // ---- reading ----

    pub fn kinds(&self) -> Result<Vec<Kind>, String> {
        self.store.kinds()
    }

    /// The objects of one kind, in the order they were added.
    pub fn entries(&self, kind: &Id) -> Result<Vec<Entry>, String> {
        self.store.entries(kind)
    }

    /// Every field of one object with what it holds, or `None` if there is no
    /// such object (it may have been deleted).
    pub fn sheet(&self, object: &Id) -> Result<Option<Sheet>, String> {
        let Some((kind, deleted)) = self.store.kind_of(object)? else {
            return Ok(None);
        };
        if deleted {
            return Ok(None);
        }
        let mut values = self.store.values(object)?;
        let rows: Vec<SheetRow> = self
            .store
            .fields(&kind.id)?
            .into_iter()
            .map(|field| {
                let held = values.iter().position(|(id, _)| *id == field.id);
                let value = held.map(|index| values.swap_remove(index).1);
                SheetRow { field, value }
            })
            .collect();
        let name = rows
            .iter()
            .find(|row| row.field.is_name)
            .map_or(String::new(), SheetRow::text);
        Ok(Some(Sheet {
            object: object.clone(),
            kind,
            name,
            rows,
        }))
    }

    // ---- changing: every call commits once and logs once ----

    /// Add an object of `kind` called `name`, and give back its id.
    pub fn add_object(&mut self, kind: &Id, name: &str) -> Result<Id, String> {
        self.store.transaction(|store| {
            let found = store.kind(kind)?.ok_or("that kind is not in this story")?;
            let fields = store.fields(kind)?;
            let name_field = fields
                .iter()
                .find(|field| field.is_name)
                .ok_or_else(|| format!("a {} has no name field", found.label))?;
            let name = checked(name_field, Some(Value::Text(name.to_string())))?;
            let object = store.insert_object(kind)?;
            store.put_value(&object, &name_field.id, name.as_ref())?;
            store.log(AUTHOR, What::Add, &object, Some(&name_field.id), None, name.as_ref())?;
            Ok(object)
        })
    }

    /// Delete an object. It is hidden, not destroyed, so undo brings it back
    /// with everything it held.
    pub fn delete_object(&mut self, object: &Id) -> Result<(), String> {
        self.store.transaction(|store| {
            live_kind(store, object)?;
            store.set_deleted(object, true)?;
            store.log(AUTHOR, What::Delete, object, None, None, None)
        })
    }

    /// Set what `object` holds for `field`; `None` clears it. Gives back
    /// whether anything changed: setting a value to itself writes nothing.
    pub fn set_value(&mut self, object: &Id, field: &Id, value: Option<Value>) -> Result<bool, String> {
        self.store.transaction(|store| {
            let field = field_of(store, object, field)?;
            set(store, object, &field, value)
        })
    }

    /// Set a field from what a person typed: a line as it is, a dial as a
    /// number, a choice by its label. Empty text clears the field.
    pub fn set_text(&mut self, object: &Id, field: &Id, text: &str) -> Result<bool, String> {
        self.store.transaction(|store| {
            let field = field_of(store, object, field)?;
            let value = parsed(&field, text)?;
            set(store, object, &field, value)
        })
    }

    /// Move a dial `steps` steps up, or down if negative, stopping at the
    /// ends of its range. One call is one change, however many steps.
    pub fn step_dial(&mut self, object: &Id, field: &Id, steps: i64) -> Result<bool, String> {
        self.store.transaction(|store| {
            let field = field_of(store, object, field)?;
            let Shape::Dial(dial) = &field.shape else {
                return Err(format!("{} is not a dial", field.label));
            };
            let current = match store.value(object, &field.id)? {
                Some(Value::Number(number)) => Some(number),
                _ => None,
            };
            let next = dial.stepped(current, steps);
            set(store, object, &field, Some(Value::Number(next)))
        })
    }

    /// Take back the newest change still in force. `None` when there is
    /// nothing left to undo. Works on changes from earlier sessions too.
    pub fn undo(&mut self) -> Result<Option<Receipt>, String> {
        history::undo(&mut self.store)
    }

    /// Bring back the change most recently undone, if history has not moved
    /// on since.
    pub fn redo(&mut self) -> Result<Option<Receipt>, String> {
        history::redo(&mut self.store)
    }
}

/// The kind of an object that exists and has not been deleted.
fn live_kind(store: &Store, object: &Id) -> Result<Kind, String> {
    match store.kind_of(object)? {
        None => Err("that object is not in this story".to_string()),
        Some((kind, true)) => Err(format!("that {} has been deleted", kind.label)),
        Some((kind, false)) => Ok(kind),
    }
}

/// The field `field` of `object`, having checked the object has such a field.
fn field_of(store: &Store, object: &Id, field: &Id) -> Result<Field, String> {
    let kind = live_kind(store, object)?;
    match store.field(field)? {
        Some((owner, field)) if owner == kind.id => Ok(field),
        _ => Err(format!("a {} has no such field", kind.label)),
    }
}

/// Write one value and its log entry. The caller holds the transaction.
fn set(store: &Store, object: &Id, field: &Field, value: Option<Value>) -> Result<bool, String> {
    let after = checked(field, value)?;
    let before = store.value(object, &field.id)?;
    if before == after {
        return Ok(false);
    }
    store.put_value(object, &field.id, after.as_ref())?;
    store.log(
        AUTHOR,
        What::Set,
        object,
        Some(&field.id),
        before.as_ref(),
        after.as_ref(),
    )?;
    Ok(true)
}

/// Make sure `value` is something `field` can hold, tidying it on the way.
/// The same rules apply whoever asks, so no face can store what another
/// could not read back.
fn checked(field: &Field, value: Option<Value>) -> Result<Option<Value>, String> {
    let label = &field.label;
    let value = match (&field.shape, value) {
        (_, None) => None,
        (Shape::Line, Some(Value::Text(text))) => {
            // One line means one line: breaks and other control characters
            // become spaces, so nothing typed or pasted can split a row.
            let tidy: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            let tidy = tidy.trim();
            (!tidy.is_empty()).then(|| Value::Text(tidy.to_string()))
        }
        (Shape::Dial(dial), Some(Value::Number(number))) => {
            if number < dial.low || number > dial.high {
                return Err(format!("{label} goes from {} to {}", dial.low, dial.high));
            }
            Some(Value::Number(number))
        }
        (Shape::Choice(options), Some(Value::Text(id))) => {
            if !options.iter().any(|option| option.id.as_str() == id) {
                return Err(format!("that is not one of the choices for {label}"));
            }
            Some(Value::Text(id))
        }
        (Shape::Line, Some(Value::Number(_))) => return Err(format!("{label} takes text")),
        (Shape::Dial(_), Some(Value::Text(_))) => return Err(format!("{label} takes a number")),
        (Shape::Choice(_), Some(Value::Number(_))) => return Err(format!("{label} takes one of its choices")),
    };
    if field.is_name && value.is_none() {
        return Err(format!("the {label} cannot be empty"));
    }
    Ok(value)
}

/// Turn what a person typed into a value for `field`.
fn parsed(field: &Field, text: &str) -> Result<Option<Value>, String> {
    let typed = text.trim();
    match &field.shape {
        Shape::Line => Ok(Some(Value::Text(text.to_string()))),
        _ if typed.is_empty() => Ok(None),
        Shape::Dial(dial) => typed.parse().map(|number| Some(Value::Number(number))).map_err(|_| {
            format!(
                "{} takes a whole number from {} to {}",
                field.label, dial.low, dial.high
            )
        }),
        Shape::Choice(options) => options
            .iter()
            .find(|option| option.label.eq_ignore_ascii_case(typed))
            .map(|option| Some(Value::Text(option.id.0.clone())))
            .ok_or_else(|| {
                let labels: Vec<&str> = options.iter().map(|option| option.label.as_str()).collect();
                format!("{} is one of: {}", field.label, labels.join(", "))
            }),
    }
}
