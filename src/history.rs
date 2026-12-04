//! Walking the change log: undo and redo.
//!
//! History never branches here. Undo takes back the newest change still in
//! force; redo returns what was undone, oldest first, and stops being offered
//! once the author changes something else. The log lives in the story file,
//! so both reach changes made in earlier sessions.

use crate::model::Id;
use crate::store::{Change, State, Store, What};

/// What an undo or redo touched, so a face can say so and go there.
#[derive(Clone, Debug, PartialEq)]
pub struct Receipt {
    pub object: Id,
    pub field: Option<Id>,
    /// The change in a few words: `warmth on Mira`, `add character Mira`.
    pub text: String,
}

pub fn undo(store: &mut Store) -> Result<Option<Receipt>, String> {
    store.transaction(|store| {
        let Some(change) = store.newest_applied()? else {
            return Ok(None);
        };
        replay(store, &change, false)?;
        store.mark(change.seq, State::Undone)?;
        receipt(store, change).map(Some)
    })
}

pub fn redo(store: &mut Store) -> Result<Option<Receipt>, String> {
    store.transaction(|store| {
        let Some(change) = store.oldest_undone()? else {
            return Ok(None);
        };
        replay(store, &change, true)?;
        store.mark(change.seq, State::Applied)?;
        receipt(store, change).map(Some)
    })
}

/// Put the story as it was just after `change` (forwards) or just before it.
fn replay(store: &Store, change: &Change, forwards: bool) -> Result<(), String> {
    match change.what {
        // An object's values are never removed, so making an object and
        // deleting one both come down to the one flag.
        What::Add => store.set_deleted(&change.object, !forwards),
        What::Delete => store.set_deleted(&change.object, forwards),
        What::Set => {
            let field = change
                .field
                .as_ref()
                .ok_or("a change in the story's history does not say which field it changed")?;
            let value = if forwards { &change.after } else { &change.before };
            store.put_value(&change.object, field, value.as_ref())
        }
    }
}

fn receipt(store: &Store, change: Change) -> Result<Receipt, String> {
    let (kind, _) = store
        .kind_of(&change.object)?
        .ok_or("a change in the story's history names an object that is not in the file")?;
    let name = store.name_of(&change.object)?;
    let text = match (change.what, &change.field) {
        (What::Add, _) => format!("add {} {name}", kind.label),
        (What::Delete, _) => format!("delete {} {name}", kind.label),
        (What::Set, Some(field)) => {
            let label = store
                .field(field)?
                .map_or_else(|| "a field".to_string(), |(_, field)| field.label);
            format!("{label} on {name}")
        }
        (What::Set, None) => format!("a value on {name}"),
    };
    Ok(Receipt {
        object: change.object,
        field: change.field,
        text,
    })
}
