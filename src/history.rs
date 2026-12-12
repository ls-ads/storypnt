//! The history of a story: a tree of changes. (D-033)
//!
//! Each change names its parent, the change that was current when it was
//! made. Undo steps back along the branch it is on; redo steps forward
//! along the branch visited last; a change made while something is undone grows
//! a new branch and leaves the old one where it was, reachable. Walking the tree never makes a change and never
//! loses one. The tree lives in the story file, so all of this reaches
//! changes made in earlier sessions too.
//!
//! A change is made of edits. `Recorder` makes the edits and remembers each
//! one, and `commit` writes them as one change, so a move that touches ten
//! events is one undo.

use std::collections::{HashMap, HashSet};

use crate::model::{Id, Side, Value};
use crate::store::{Change, Edit, Store, What};

/// What an undo, redo or jump touched, so a face can say so and go there.
#[derive(Clone, Debug, PartialEq)]
pub struct Receipt {
    /// The object (or the kind or field) the change's first edit touched.
    pub object: Id,
    pub field: Option<Id>,
    pub side: Side,
    /// The change in a few words: `warmth on Mira`, `add character Mira`.
    pub text: String,
    /// Who made it: `author`, or an agent's or a run's name.
    pub who: String,
    /// Everything its edits wrote.
    pub touched: Touched,
}

/// What committing a change did to the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Committed {
    pub seq: i64,
    /// How many undone changes redo would have brought back, now left on
    /// the branch this change turned away from. 0: no branch was started.
    pub branched: usize,
    /// Everything its edits wrote.
    pub touched: Touched,
}

/// What a change wrote, or what undoing or redoing it wrote back: enough
/// to read again only that much of the story. Every write to the state
/// goes through an edit (undo replays nothing else), so the edits are a
/// full account of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touched {
    /// The objects whose values, holds, lock or presence were written.
    pub objects: HashSet<Id>,
    /// A kind, field or option was made, rewritten or taken away, which
    /// can change how every object reads.
    pub definitions: bool,
}

impl Touched {
    /// Add what these edits wrote.
    pub fn add(&mut self, edits: &[Edit]) {
        for edit in edits {
            match edit.what {
                What::Add | What::Delete | What::Set | What::Hold | What::Lock => {
                    self.objects.insert(edit.object.clone());
                }
                What::Kind | What::Field | What::Choice | What::Define => self.definitions = true,
            }
        }
    }

    fn of(edits: &[Edit]) -> Touched {
        let mut touched = Touched::default();
        touched.add(edits);
        touched
    }
}

/// Makes the edits of one change and keeps a record of each.
pub struct Recorder<'s> {
    store: &'s Store,
    edits: Vec<Edit>,
    /// Keep a value set even to what it was: for one who may not read the
    /// story, whose change must not tell them whether they guessed what
    /// it holds. (SAFE-013)
    blind: bool,
}

fn flag(value: &Option<Value>) -> bool {
    matches!(value, Some(Value::Number(n)) if *n != 0)
}

fn number(on: bool) -> Option<Value> {
    Some(Value::Number(i64::from(on)))
}

impl<'s> Recorder<'s> {
    pub fn new(store: &'s Store) -> Recorder<'s> {
        Recorder {
            store,
            edits: Vec::new(),
            blind: false,
        }
    }

    /// The same, keeping every value set, changed or not, as `blind` says.
    pub fn blind(store: &'s Store, blind: bool) -> Recorder<'s> {
        Recorder {
            store,
            edits: Vec::new(),
            blind,
        }
    }

    pub fn store(&self) -> &'s Store {
        self.store
    }

    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    /// How many edits have been made: a mark to come back to.
    pub fn len(&self) -> usize {
        self.edits.len()
    }

    /// Forget the edits made since `mark`, whose writes have been taken
    /// back: a proposal that could not be applied whole.
    pub fn forget_since(&mut self, mark: usize) {
        self.edits.truncate(mark);
    }

    /// The edits made since `mark`.
    pub fn edits_since(&self, mark: usize) -> &[Edit] {
        self.edits.get(mark..).unwrap_or_default()
    }

    /// What the edits made since `mark` wrote.
    pub fn touched_since(&self, mark: usize) -> Touched {
        Touched::of(self.edits.get(mark..).unwrap_or_default())
    }

    /// Set one value. Gives back whether it changed: a value set to itself
    /// writes nothing, unless the recorder is blind, when it is kept as
    /// an edit all the same.
    pub fn set(&mut self, object: &Id, field: &Id, side: Side, after: Option<Value>) -> Result<bool, String> {
        let before = self.store.value(object, field, side)?;
        if before == after && !self.blind {
            return Ok(false);
        }
        self.store.put_value(object, field, side, after.as_ref())?;
        self.edits.push(Edit {
            what: What::Set,
            object: object.clone(),
            field: Some(field.clone()),
            side,
            before,
            after,
        });
        Ok(true)
    }

    /// Record that `object`, just made, was added. Its first values are
    /// part of making it; undo hides it with them, and redo shows it again.
    pub fn added(&mut self, object: &Id, name_field: Option<&Id>, name: Option<Value>) {
        self.edits.push(Edit {
            what: What::Add,
            object: object.clone(),
            field: name_field.cloned(),
            side: Side::Both,
            before: None,
            after: name,
        });
    }

    /// Hide an object. It keeps every value, so undo brings it back whole.
    /// One already hidden is left as it is.
    pub fn delete(&mut self, object: &Id) -> Result<(), String> {
        match self.store.object(object)? {
            Some(row) if !row.deleted => {}
            _ => return Ok(()),
        }
        self.store.set_deleted(object, true)?;
        self.edits.push(Edit {
            what: What::Delete,
            object: object.clone(),
            field: None,
            side: Side::Both,
            before: None,
            after: None,
        });
        Ok(())
    }

    /// Show a hidden object again (a return to a state version that had
    /// it, or an event `dd` took out being put back). One showing is left be.
    pub fn restore(&mut self, object: &Id) -> Result<(), String> {
        match self.store.object(object)? {
            Some(row) if row.deleted => {}
            _ => return Ok(()),
        }
        self.store.set_deleted(object, false)?;
        self.edits.push(Edit {
            what: What::Add,
            object: object.clone(),
            field: None,
            side: Side::Both,
            before: None,
            after: None,
        });
        Ok(())
    }

    pub fn hold(&mut self, object: &Id, field: &Id, held: bool) -> Result<bool, String> {
        if self.store.is_held(object, field)? == held {
            return Ok(false);
        }
        self.store.set_held(object, field, held)?;
        self.edits.push(Edit {
            what: What::Hold,
            object: object.clone(),
            field: Some(field.clone()),
            side: Side::Both,
            before: number(!held),
            after: number(held),
        });
        Ok(true)
    }

    /// Lock an object or unlock it. What it was is read from the file, so
    /// that undo puts back what was there. Gives back whether it changed.
    pub fn lock(&mut self, object: &Id, locked: bool) -> Result<bool, String> {
        let was = self.store.object(object)?.is_some_and(|row| row.locked);
        if was == locked {
            return Ok(false);
        }
        self.store.set_locked(object, locked)?;
        self.edits.push(Edit {
            what: What::Lock,
            object: object.clone(),
            field: None,
            side: Side::Both,
            before: number(!locked),
            after: number(locked),
        });
        Ok(true)
    }

    /// Record a kind, field or option shown (just made, or brought back)
    /// or taken away.
    pub fn shown(&mut self, what: What, id: &Id, shown: bool) -> Result<(), String> {
        match what {
            What::Kind => self.store.set_kind_deleted(id, !shown)?,
            What::Field => self.store.set_field_deleted(id, !shown)?,
            What::Choice => self.store.set_choice_deleted(id, !shown)?,
            _ => return Err("only a kind, a field or an option can be shown or taken away".to_string()),
        }
        self.edits.push(Edit {
            what,
            object: id.clone(),
            field: None,
            side: Side::Both,
            before: number(!shown),
            after: number(shown),
        });
        Ok(())
    }

    /// Rewrite a field's definition (`store::define` form).
    pub fn define_field(&mut self, kind: &Id, field: &Id, after: &str) -> Result<bool, String> {
        let before = self.store.field_definition(field)?;
        if before == after {
            return Ok(false);
        }
        self.store.apply_field_definition(field, after)?;
        self.edits.push(Edit {
            what: What::Define,
            object: kind.clone(),
            field: Some(field.clone()),
            side: Side::Both,
            before: Some(Value::Text(before)),
            after: Some(Value::Text(after.to_string())),
        });
        Ok(true)
    }

    /// Rewrite a kind's definition: its two names.
    pub fn define_kind(&mut self, kind: &Id, after: &str) -> Result<bool, String> {
        let before = self.store.kind_definition(kind)?;
        if before == after {
            return Ok(false);
        }
        self.store.apply_kind_definition(kind, after)?;
        self.edits.push(Edit {
            what: What::Define,
            object: kind.clone(),
            field: None,
            side: Side::Both,
            before: Some(Value::Text(before)),
            after: Some(Value::Text(after.to_string())),
        });
        Ok(true)
    }

    /// Write the edits as one change made on the current one, and make it
    /// current. Nothing is written if nothing was edited.
    /// Keep the edits as one change asked for by `who` and decided by
    /// `decided`: the same, but for a proposal another applied.
    pub fn commit(self, (who, decided): (&str, &str), label: &str) -> Result<Option<Committed>, String> {
        if self.edits.is_empty() {
            return Ok(None);
        }
        let head = self.store.head()?;
        let branched = redo_path(self.store, head)?.len();
        let seq = self.store.insert_change(head, (who, decided), label, &self.edits)?;
        self.store.set_head(seq)?;
        Ok(Some(Committed {
            seq,
            branched,
            touched: Touched::of(&self.edits),
        }))
    }
}

/// Undo or redo one edit.
fn replay(store: &Store, edit: &Edit, forwards: bool) -> Result<(), String> {
    let value = if forwards { &edit.after } else { &edit.before };
    let field = || {
        edit.field
            .as_ref()
            .ok_or("a change in the story's history does not say which field it changed")
    };
    match edit.what {
        // An object's values are never removed, so making an object and
        // deleting one both come down to the one flag.
        What::Add => store.set_deleted(&edit.object, !forwards),
        What::Delete => store.set_deleted(&edit.object, forwards),
        What::Set => store.put_value(&edit.object, field()?, edit.side, value.as_ref()),
        What::Hold => store.set_held(&edit.object, field()?, flag(value)),
        What::Lock => store.set_locked(&edit.object, flag(value)),
        What::Kind => store.set_kind_deleted(&edit.object, !flag(value)),
        What::Field => store.set_field_deleted(&edit.object, !flag(value)),
        What::Choice => store.set_choice_deleted(&edit.object, !flag(value)),
        What::Define => {
            let Some(Value::Text(text)) = value else {
                return Err("a definition in the story's history is empty".to_string());
            };
            match &edit.field {
                Some(field) => store.apply_field_definition(field, text),
                None => store.apply_kind_definition(&edit.object, text),
            }
        }
    }
}

fn receipt(change: &Change, edits: &[Edit]) -> Receipt {
    let first = edits.first();
    Receipt {
        object: first.map_or_else(Id::default, |edit| edit.object.clone()),
        field: first.and_then(|edit| edit.field.clone()),
        side: first.map_or(Side::Both, |edit| edit.side),
        text: change.label.clone(),
        who: change.who.clone(),
        touched: Touched::of(edits),
    }
}

/// Take back the current change: the story goes to its parent.
pub fn undo(store: &Store) -> Result<Option<Receipt>, String> {
    let head = store.head()?;
    if head == 0 {
        return Ok(None);
    }
    let change = store
        .change(head)?
        .ok_or("the story's history names a current change that is not in the file")?;
    let edits = store.edits(head)?;
    for edit in edits.iter().rev() {
        replay(store, edit, false)?;
    }
    store.mark(head, false)?;
    store.set_head(change.parent)?;
    Ok(Some(receipt(&change, &edits)))
}

/// Go forward along the branch visited last.
pub fn redo(store: &Store) -> Result<Option<Receipt>, String> {
    let head = store.head()?;
    let Some(next) = store.children(head)?.into_iter().max_by_key(|child| child.visited) else {
        return Ok(None);
    };
    forward(store, &next).map(Some)
}

fn forward(store: &Store, change: &Change) -> Result<Receipt, String> {
    let edits = store.edits(change.seq)?;
    for edit in &edits {
        replay(store, edit, true)?;
    }
    store.mark(change.seq, true)?;
    store.visit(change.seq)?;
    store.set_head(change.seq)?;
    Ok(receipt(change, &edits))
}

/// The changes redo would bring back from `head`, in order. Asked after
/// every change, so it walks the path one look-up at a time rather than
/// reading the whole tree, which grows with every change ever made.
pub fn redo_path(store: &Store, head: i64) -> Result<Vec<i64>, String> {
    let mut path = Vec::new();
    let mut at = head;
    while let Some(next) = store.redo_from(at)? {
        path.push(next);
        at = next;
    }
    Ok(path)
}

/// Go to the state just after change `target` (0: the story as it was
/// made), wherever it is in the tree: back to the change both branches
/// share, then forward along the target's branch. Gives back one receipt
/// for each step, in the order taken.
pub fn goto(store: &Store, target: i64) -> Result<Vec<Receipt>, String> {
    let tree = store.tree()?;
    let parents: HashMap<i64, i64> = tree.iter().map(|(seq, parent, _)| (*seq, *parent)).collect();
    if target != 0 && !parents.contains_key(&target) {
        return Err(format!("there is no change {target} in this story's history"));
    }
    let ancestors = |mut seq: i64| {
        let mut line = vec![seq];
        while seq != 0 {
            seq = parents.get(&seq).copied().unwrap_or(0);
            line.push(seq);
        }
        line
    };
    let target_line = ancestors(target);
    let on_target_line: HashSet<i64> = target_line.iter().copied().collect();
    let mut receipts = Vec::new();
    while !on_target_line.contains(&store.head()?) {
        match undo(store)? {
            Some(receipt) => receipts.push(receipt),
            None => break,
        }
    }
    let shared = store.head()?;
    let below: Vec<i64> = target_line.iter().copied().take_while(|seq| *seq != shared).collect();
    for seq in below.into_iter().rev() {
        let change = store
            .change(seq)?
            .ok_or("the story's history names a change that is not in the file")?;
        receipts.push(forward(store, &change)?);
    }
    Ok(receipts)
}

/// One branch of the history: where it ends, for `:branches`.
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    /// The last change on it.
    pub end: Change,
    /// How many changes it has that the current branch does not.
    pub own: usize,
    /// The story is on this branch now.
    pub current: bool,
}

/// Every branch of the tree, oldest end first.
pub fn branches(store: &Store) -> Result<Vec<Branch>, String> {
    let tree = store.tree()?;
    let parents: HashMap<i64, i64> = tree.iter().map(|(seq, parent, _)| (*seq, *parent)).collect();
    let head = store.head()?;
    let mut current_line = HashSet::new();
    let mut at = head;
    loop {
        current_line.insert(at);
        if at == 0 {
            break;
        }
        at = parents.get(&at).copied().unwrap_or(0);
    }
    let redo = redo_path(store, head)?;
    let mut found = Vec::new();
    for end in store.leaves()? {
        let mut own = 0;
        let mut at = end.seq;
        while !current_line.contains(&at) {
            own += 1;
            at = parents.get(&at).copied().unwrap_or(0);
        }
        let current = end.seq == head || redo.last() == Some(&end.seq);
        found.push(Branch { end, own, current });
    }
    Ok(found)
}
