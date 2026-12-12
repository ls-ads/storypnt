//! Everything that can be done to a story, in one place.
//!
//! Every face of the program (the terminal view, the command line, and
//! agents later) reads and changes a story through `Story`, and nothing else
//! touches the file. A change and its record in the history are committed
//! together or not at all, so there is never a change without a record, and
//! never one that undo cannot reach. (SAFE-001, WORLD-006)
//!
//! - `edit`: objects and their values.
//! - `define`: kinds and fields of the author's own, and their definitions.
//! - `order`: moving events, chapters and parts.
//! - `versions`: state versions, prose versions and drafts.
//! - `proposals`: what agents ask for, kept for the author to apply or
//!   reject. Agents reach it only through `policy`.
//! - `runs`: model runs and their steps, as the story keeps them.
//! - `authorship`: who wrote the book, from the versions kept.

mod authorship;
mod check;
mod compare;
mod define;
mod edit;
mod export;
mod find;
mod glance;
mod order;
mod proposals;
mod runs;
mod timeline;
pub mod typeset;
mod versions;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::history::{self, Recorder};
use crate::model::Id;
use crate::store::{ObjectRow, Store};
use crate::world::{Object, World};

pub use crate::history::{Branch, Receipt, Touched};
pub use crate::store::{DraftRow, FORMAT, ModelUse, NewRun, RunBegan, RunRow, StepEnd, StepRow, VersionRow};
pub use check::Checked;
pub use compare::{DraftsCompared, SceneCompared};
pub use define::DefinitionTarget;
pub use export::{Exported, Files, Piece, export_place, ready_to_write, write_export, write_whole};
pub use glance::Glance;
pub use order::Order;
pub use proposals::{Applied, Asked, EditLine, Proposal, Proposed, SavedProse, Standing, Target, asked_from_json};
pub use timeline::{Entry, Timeline, Way, actor_class};
pub use versions::{
    Difference, PROGRAM_TOOLS, SceneLine, StateVersion, Unwritten, Written, count_words, told_to_agents,
};

/// An open story.
pub struct Story {
    store: Store,
    /// Who changes made through this `Story` are recorded as.
    who: String,
    /// The world as last read, and the file's data version then. Changes
    /// made here bring it up to date (or clear it); changes made by another
    /// process change the data version, which `world` notices.
    cache: Option<Read>,
    /// Set when a change started a new branch of the history: how many
    /// undone changes it left on the old one.
    branched: Option<usize>,
    /// Why, in the words of whoever makes the next change, kept with it in
    /// the history and in Review. (AGENT-016)
    message: Option<String>,
    /// Who decides what is done here, where that is not `who`: the author,
    /// working through the command line under its own name. (SAFE-002)
    decider: Option<String>,
    /// Changes are made for one who may not read the story: a value set to
    /// what it holds is kept like any other, so that nothing made tells
    /// them what it held. (SAFE-016)
    blind: bool,
    /// Set for an agent: why a change, the world before and after it, may
    /// not stand. Asked inside the change's transaction, so a change it
    /// refuses is never saved. (SAFE-016)
    guard: Option<Guard>,
}

/// Why a change from the first world to the second may not stand, if so.
pub type Guard = Arc<dyn Fn(&World, &World) -> Option<String> + Send + Sync>;

/// Who made a change, when the author made it. Never a person's or a
/// machine's name: the file must carry nothing that says whose computer it
/// was written on. (FILE-004)
pub const AUTHOR: &str = "author";

/// Who acts from the command line with a terminal on its standard input:
/// the person, typing. (Convention A16)
pub const AT_TERMINAL: &str = "cli:terminal";

/// Who acts from the command line otherwise: a script, or whatever runs
/// it. It is guarded as an agent is wherever a tool keeps what the person
/// wrote or decided, as it may be one. (Convention A16)
pub const SCRIPTED: &str = "cli:script";

/// Who acts in the viewer: the person. (Convention A16)
pub const IN_VIEWER: &str = "tui";

/// The profile recorded for work an agent's own model did: the agent
/// called no profile of the author's. (Convention 13.7)
pub const CALLER_PROFILE: &str = "caller";

/// An object as stored, with nothing in it yet.
fn object_from(row: ObjectRow) -> Object {
    Object {
        id: row.id,
        kind: row.kind,
        position: row.position,
        locked: row.locked,
        values: Default::default(),
        held: Default::default(),
    }
}

impl Story {
    /// Make a new story file. Never replaces an existing file.
    pub fn create(path: &Path) -> Result<Story, String> {
        Store::create(path).map(Story::with)
    }

    pub fn open(path: &Path) -> Result<Story, String> {
        Store::open(path).map(Story::with)
    }

    /// The story's format, if it is older than this storypnt's and so
    /// waits to be upgraded; read without writing anything.
    pub fn older_format(path: &Path) -> Result<Option<i32>, String> {
        Store::older_format(path)
    }

    /// The id of the story at `path`, read without opening it for use: an
    /// older story is not upgraded by it. None where it cannot be read.
    pub fn id_unopened(path: &Path) -> Option<String> {
        Store::id_unopened(path)
    }

    /// Make a new story file at `path` from text that `dump` wrote: the
    /// same story, with the same ids, and no history yet. (FILE-009)
    pub fn load(text: &str, path: &Path) -> Result<Story, String> {
        Store::load(path, text).map(Story::with)
    }

    /// The whole story as plain text: its state and the current prose of
    /// each scene, which `load` reads back with nothing lost. The format is
    /// described in `crate::dump`, and what goes in it in `store::dump`.
    /// (FILE-009)
    pub fn dump(&self) -> Result<String, String> {
        self.store.dump()
    }

    fn with(store: Store) -> Story {
        Story {
            store,
            who: AUTHOR.to_string(),
            cache: None,
            branched: None,
            message: None,
            decider: None,
            blind: false,
            guard: None,
        }
    }

    /// Hold every change made here from now on to `guard`.
    pub fn guard_changes(&mut self, guard: Guard) {
        self.guard = Some(guard);
    }

    /// Record changes made from here on as made by `who` (an agent's name).
    /// Record the changes made from here on as decided by the author,
    /// whatever name they are made under. (SAFE-002)
    pub fn decide_as_author(&mut self) {
        self.decider = Some(AUTHOR.to_string());
    }

    /// Mark each write from now on in `saving`, for a view to say it is
    /// saving when one is slow. (PERF-002)
    pub fn watch_saving(&mut self, saving: std::sync::Arc<crate::saving::Saving>) {
        self.store.watch_saving(saving);
    }

    pub fn act_as(&mut self, who: &str) {
        self.who = who.to_string();
    }

    /// Act as the person reached through a face: `AT_TERMINAL` and
    /// `IN_VIEWER` decide as the author, and anything else, `SCRIPTED`
    /// among them, decides as itself. (Convention A16)
    pub fn act_for_the_person(&mut self, actor: &str) {
        self.act_as(actor);
        self.decider = match actor {
            AT_TERMINAL | IN_VIEWER => Some(AUTHOR.to_string()),
            _ => None,
        };
    }

    /// Close the story, leaving one file behind. (FILE-006)
    pub fn close(self) -> Result<(), String> {
        self.store.close()
    }

    /// What there is to say about opening the story (an upgrade), once.
    pub fn take_notice(&mut self) -> Option<String> {
        self.store.take_notice()
    }

    /// Set when the last change started a new branch of the history: how
    /// many undone changes are kept on the branch it left. Said once.
    pub fn take_branch_notice(&mut self) -> Option<usize> {
        self.branched.take()
    }

    /// Make every change from here on for one who may not read the story.
    pub fn make_blind(&mut self) {
        self.blind = true;
    }

    /// Say why the next change is made; `None` says nothing.
    pub fn set_message(&mut self, message: Option<&str>) {
        self.message = message
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map(str::to_string);
    }

    /// A change's label with the message given for it, if any, after it.
    pub(crate) fn with_message(&mut self, label: String) -> String {
        match self.message.take() {
            Some(message) => format!("{label} — {message}"),
            None => label,
        }
    }

    // ---- reading ----

    /// The story as it stands. Cheap when the story is as the last call
    /// left it; read afresh when anything has, here or elsewhere.
    pub fn world(&mut self) -> Result<Arc<World>, String> {
        // The version is read first: a change committed after it then
        // makes the next call read again, rather than go unseen.
        let version = self.store.data_version()?;
        if let Some((world, seen)) = &self.cache
            && *seen == version
        {
            return Ok(world.clone());
        }
        let world = Arc::new(self.store.read(read_world)?);
        self.cache = Some((world.clone(), version));
        Ok(world)
    }

    /// Whether another process has changed the story since it was last read.
    pub fn changed_elsewhere(&self) -> Result<bool, String> {
        let version = self.store.data_version()?;
        Ok(self.cache.as_ref().is_some_and(|(_, seen)| *seen != version))
    }

    /// The id every copy of this story file shares.
    pub fn story_id(&self) -> Result<String, String> {
        self.store
            .meta("story_id")?
            .ok_or_else(|| "the story file has lost its id".to_string())
    }

    /// Bring the world kept from the last read up to date after a change
    /// made here, an undo or a redo, by reading again only the objects it
    /// touched. On a big story that is many times quicker than reading
    /// everything, which a single keystroke cannot wait for. (PERF-004)
    /// Where that cannot be done, the next read reads everything.
    fn after_writing(&mut self, touched: &Touched) {
        if touched.objects.is_empty() && !touched.definitions {
            return;
        }
        let Some((world, seen)) = self.cache.take() else {
            return;
        };
        if touched.definitions {
            return;
        }
        let fresh: Result<Vec<(Id, Option<Object>)>, String> = touched
            .objects
            .iter()
            .map(|id| Ok((id.clone(), object_in(&self.store, id)?)))
            .collect();
        if let Ok(fresh) = fresh {
            // `seen` stays as it was: a change from another process since
            // then still makes the next read read everything.
            self.cache = Some((Arc::new(world.with_objects(fresh)), seen));
        }
    }

    /// Make one change: `work` edits through the recorder and gives back
    /// what to return and the words for the change. All of it is committed
    /// as one change, or none of it is.
    fn change<T>(
        &mut self,
        work: impl FnOnce(&mut Recorder<'_>, &World) -> Result<(T, String), String>,
    ) -> Result<T, String> {
        let who = self.who.clone();
        self.change_as(&who, |recorder, world| work(recorder, &world), |_, _, _| Ok(()))
    }

    /// `change`, recorded as made by `who`. `work` is given the story as
    /// the file holds it with the write lock taken. `then` runs in the same
    /// transaction once the change is written, given its number (`None`
    /// when the edits came to nothing), and may add to what is given back.
    fn change_as<T>(
        &mut self,
        who: &str,
        work: impl FnOnce(&mut Recorder<'_>, Arc<World>) -> Result<(T, String), String>,
        then: impl FnOnce(&Store, Option<i64>, &mut T) -> Result<(), String>,
    ) -> Result<T, String> {
        let cached = self.cache.clone();
        let message = self.message.take();
        // Whoever acts here decides: for a proposal applied, the one who
        // applied it, whoever asked for it. (SAFE-002)
        let decided = self.decider.clone().unwrap_or_else(|| self.who.clone());
        let blind = self.blind;
        let guard = self.guard.clone();
        let (value, committed, read) = self.store.transaction(|store| {
            let (world, read) = world_under_lock(store, cached)?;
            let before = world.clone();
            let mut recorder = Recorder::blind(store, blind);
            let (mut value, label) = work(&mut recorder, world)?;
            let label = match &message {
                Some(message) => format!("{label} — {message}"),
                None => label,
            };
            let committed = recorder.commit((who, &decided), &label)?;
            then(store, committed.as_ref().map(|committed| committed.seq), &mut value)?;
            if let Some(guard) = &guard
                && committed.is_some()
                && let Some(why) = guard(&before, &read_world(store)?)
            {
                return Err(why);
            }
            Ok((value, committed, read))
        })?;
        if let Some(read) = read {
            self.cache = Some(read);
        }
        if let Some(committed) = committed {
            self.after_writing(&committed.touched);
            if committed.branched > 0 {
                self.branched = Some(committed.branched);
            }
        }
        Ok(value)
    }

    // ---- the history (D-033) ----

    /// Take back the current change. `None` when there is nothing to undo.
    /// Works on changes from earlier sessions too.
    pub fn undo(&mut self) -> Result<Option<Receipt>, String> {
        let undone = self.moving(history::undo);
        self.after_moving(undone.as_ref().map(|receipt| receipt.iter().collect()));
        undone
    }

    /// Go forward along the branch visited last, if there is anywhere to go.
    pub fn redo(&mut self) -> Result<Option<Receipt>, String> {
        let redone = self.moving(history::redo);
        self.after_moving(redone.as_ref().map(|receipt| receipt.iter().collect()));
        redone
    }

    /// Move through the history by `step`, and record the move with who
    /// made it, why, and the change left and reached, in the same
    /// transaction: a revert is never silent. (CLI-011) A move is held to
    /// the guard as a change is: going back can take a scene from the
    /// author's model as surely as an edit can. (13.12)
    fn moving<T>(&mut self, step: impl FnOnce(&Store) -> Result<T, String>) -> Result<T, String> {
        let actor = self.who.clone();
        let message = self.message.take().unwrap_or_default();
        let guard = self.guard.clone();
        self.store.transaction(|store| {
            let left = store.head()?;
            let before = match &guard {
                Some(_) => Some(read_world(store)?),
                None => None,
            };
            let moved = step(store)?;
            let reached = store.head()?;
            if let (Some(guard), Some(before)) = (&guard, &before)
                && reached != left
                && let Some(why) = guard(before, &read_world(store)?)
            {
                return Err(why);
            }
            if reached != left {
                store.insert_move(&actor, &message, left, reached)?;
            }
            Ok(moved)
        })
    }

    /// Every move through the history, oldest first. (CLI-011)
    pub fn moves(&self) -> Result<Vec<crate::store::Move>, String> {
        self.store.moves()
    }

    /// The number every change and move raises. (AGENT-016)
    pub fn story_version(&self) -> Result<i64, String> {
        self.store.story_version()
    }

    /// After a move through the history: what the steps taken touched is
    /// read again. A move that failed was rolled back, but everything is
    /// read again then too, to be sure.
    fn after_moving(&mut self, steps: Result<Vec<&Receipt>, &String>) {
        match steps {
            Ok(steps) => {
                let mut touched = Touched::default();
                for step in steps {
                    touched.objects.extend(step.touched.objects.iter().cloned());
                    touched.definitions |= step.touched.definitions;
                }
                self.after_writing(&touched);
            }
            Err(_) => self.cache = None,
        }
    }

    /// How many changes redo would bring back from here: the `↶` badge.
    pub fn redoable(&self) -> Result<usize, String> {
        Ok(history::redo_path(&self.store, self.store.head()?)?.len())
    }

    /// The changes the story stands on after change `seq`, newest first;
    /// `None` when `seq` is not behind the story on its line of changes.
    pub fn changes_after(&self, seq: i64) -> Result<Option<Vec<crate::store::Change>>, String> {
        let parents: HashMap<i64, i64> = self
            .store
            .tree()?
            .into_iter()
            .map(|(seq, parent, _)| (seq, parent))
            .collect();
        let mut at = self.store.head()?;
        let mut line = Vec::new();
        while at != seq {
            if at == 0 {
                return Ok(None);
            }
            line.push(self.store.change(at)?.ok_or("a change in the history is missing")?);
            at = parents.get(&at).copied().unwrap_or(0);
        }
        Ok(Some(line))
    }

    /// The change that was current when numbered state `number` was made.
    pub fn state_head(&self, number: i64) -> Result<Option<i64>, String> {
        Ok(self
            .store
            .state_versions()?
            .into_iter()
            .find(|row| row.number == number)
            .map(|row| row.head))
    }

    /// One change in the history, by its number: who made it, what it
    /// was, and whether the story stands after it.
    pub fn history_change(&self, seq: i64) -> Result<Option<crate::store::Change>, String> {
        self.store.change(seq)
    }

    /// The change redo would bring back first, if there is one.
    pub fn next_redo(&self) -> Result<Option<i64>, String> {
        self.store.redo_from(self.store.head()?)
    }

    /// Whether undo or redo can still reach change `seq` from here: it is
    /// behind the current change, or ahead of it on the branch visited
    /// last. A change another program makes on top of an undone one
    /// leaves that one on a branch of its own, reached only by `g-`.
    /// (D-033)
    pub fn reaches(&self, seq: i64) -> Result<bool, String> {
        let head = self.store.head()?;
        if history::redo_path(&self.store, head)?.contains(&seq) {
            return Ok(true);
        }
        let parents: HashMap<i64, i64> = self
            .store
            .tree()?
            .into_iter()
            .map(|(seq, parent, _)| (seq, parent))
            .collect();
        let mut at = head;
        while at != 0 {
            if at == seq {
                return Ok(true);
            }
            at = parents.get(&at).copied().unwrap_or(0);
        }
        Ok(false)
    }

    /// Step to the state the story was in just before or after this one,
    /// by when it was in them, whatever branch they are on (`g-` and `g+`). Gives back
    /// what was undone and redone on the way; empty at either end.
    pub fn step_in_time(&mut self, forwards: bool) -> Result<Vec<Receipt>, String> {
        let head = self.store.head()?;
        let newest = self.store.newest_seq()?;
        let target = if forwards { head + 1 } else { head - 1 };
        if target < 0 || target > newest {
            return Ok(Vec::new());
        }
        self.go_to_change(target)
    }

    /// Go to the state just after change `seq`, wherever it is in the tree.
    pub fn go_to_change(&mut self, seq: i64) -> Result<Vec<Receipt>, String> {
        let steps = self.moving(|store| history::goto(store, seq));
        self.after_moving(steps.as_ref().map(|steps| steps.iter().collect()));
        steps
    }

    /// Where every branch of the history ends.
    pub fn branches(&self) -> Result<Vec<Branch>, String> {
        history::branches(&self.store)
    }

    /// The change the story stands at, 0 before the first.
    pub fn head(&self) -> Result<i64, String> {
        self.store.head()
    }
}

/// One object as the file holds it now, or `None` if it is not in the
/// story: deleted, or its making undone.
fn object_in(store: &Store, id: &Id) -> Result<Option<Object>, String> {
    let Some(row) = store.object(id)? else {
        return Ok(None);
    };
    if row.deleted {
        return Ok(None);
    }
    let mut object = object_from(row);
    for row in store.values_of(id)? {
        object.set(row.field, row.side, row.value);
    }
    object.held.extend(store.held_of(id)?);
    Ok(Some(object))
}

/// The whole story as the file holds it.
fn read_world(store: &Store) -> Result<World, String> {
    let kinds = store.kinds()?;
    let fields = store.fields()?;
    let mut objects: HashMap<Id, Object> = store
        .objects()?
        .into_iter()
        .map(|row| (row.id.clone(), object_from(row)))
        .collect();
    // Values and holds of deleted objects come too, and are left here.
    for row in store.values()? {
        if let Some(object) = objects.get_mut(&row.object) {
            object.set(row.field, row.side, row.value);
        }
    }
    for (object, field) in store.held()? {
        if let Some(object) = objects.get_mut(&object) {
            object.held.insert(field);
        }
    }
    Ok(World::new(kinds, fields, objects.into_values().collect()))
}

/// A reading of the whole story, with the data version of the file at
/// that moment.
type Read = (Arc<World>, i64);

/// The story to decide a change from, read with the write lock held, so
/// that what another process wrote before the lock was taken is in it: a
/// change made from an older picture would write over theirs. The world
/// kept from the last read serves when nothing has been written since;
/// otherwise it is read again, and given back to be kept.
pub(super) fn world_under_lock(store: &Store, cached: Option<Read>) -> Result<(Arc<World>, Option<Read>), String> {
    let version = store.data_version()?;
    match cached {
        Some((world, seen)) if seen == version => Ok((world, None)),
        _ => {
            let world = Arc::new(read_world(store)?);
            Ok((world.clone(), Some((world, version))))
        }
    }
}
