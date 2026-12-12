//! Versions of the state, of a scene's prose, and of the whole book.
//! (D-014, D-029; WORLD-010, TEXT-002, TEXT-008)

use std::collections::{HashMap, HashSet};

use crate::compile::{self, Brief, Change};
use crate::model::{Id, Side, Value};
use crate::plot;
use crate::store::{DraftRow, NewVersion, Picture, Slot, VersionRow, differences};
use crate::world::World;

use super::Story;
use super::edit::{built_in_field, create};

/// A numbered version of the state, as listed.
#[derive(Clone, Debug, PartialEq)]
pub struct StateVersion {
    pub number: i64,
    pub label: String,
    pub made: i64,
    pub who: String,
}

/// One difference between two states, in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub object: String,
    /// The field and, for one held each way, its direction; empty when
    /// the object itself came or went.
    pub field: String,
    pub before: String,
    pub after: String,
}

/// Kept here too, where the versions that record a count are made.
pub use crate::prose::count_words;

/// What a model's version of a scene was written from, and what it cost.
pub struct Written<'a> {
    /// The model and its vendor: `claude-opus-5-5 (Anthropic)`.
    pub signature: &'a str,
    /// The model its endpoint was asked for, the profile in providers.ini
    /// that names it, and who started the run. (Convention 13.7)
    pub model: &'a str,
    pub profile: &'a str,
    pub actor: &'a str,
    /// The brief it was sent, whole.
    pub brief: &'a str,
    pub fingerprint: &'a str,
    pub tokens_in: i64,
    pub tokens_out: i64,
    /// In millionths of a dollar.
    pub cost: i64,
}

impl Story {
    // ---- the state ----

    /// Make a numbered version of the state as it stands, with an optional
    /// label. Gives back its number, or `None` when the story still is as
    /// the newest version left it. (D-029)
    pub fn make_state_version(&mut self, label: &str) -> Result<Option<i64>, String> {
        let who = self.who.clone();
        self.make_state_version_by(&who, label)
    }

    /// `make_state_version`, saying who it was made for.
    pub(super) fn make_state_version_by(&mut self, who: &str, label: &str) -> Result<Option<i64>, String> {
        let label = crate::values::one_line(label);
        let world = self.world()?;
        self.store
            .transaction(|store| new_state_version(store, &world, who, &label))
    }

    pub fn state_versions(&self) -> Result<Vec<StateVersion>, String> {
        Ok(self
            .store
            .state_versions()?
            .into_iter()
            .map(|row| StateVersion {
                number: row.number,
                label: row.label,
                made: row.made,
                who: row.who,
            })
            .collect())
    }

    /// The state version to name on screen: the newest, with `+` when the
    /// story has changed since. `None` before the first.
    pub fn state_name(&self) -> Result<Option<String>, String> {
        let versions = self.store.state_versions()?;
        let Some(last) = versions.last() else { return Ok(None) };
        let head = self.store.head()?;
        let mark = if head == last.head { "" } else { "+" };
        Ok(Some(format!("state {}{mark}", last.number)))
    }

    /// What differs between state version `from` and version `to`, or now
    /// if `to` is `None`, listed for each object and each field.
    pub fn compare_states(&mut self, from: i64, to: Option<i64>) -> Result<Vec<Difference>, String> {
        self.state_exists(from)?;
        if let Some(to) = to {
            self.state_exists(to)?;
        }
        let before = self.store.state_picture(from)?;
        let after = match to {
            Some(number) => self.store.state_picture(number)?,
            None => self.store.picture()?,
        };
        let world = self.world()?;
        let book = prose_scenes(&world, &[&before, &after]);
        let (before, after) = (state_only(&world, &before, &book), state_only(&world, &after, &book));
        let mut found = Vec::new();
        for (slot, value) in differences(&before, &after) {
            found.push(describe(&world, self, &before, &slot, value.as_ref())?);
        }
        Ok(found)
    }

    /// A state version's pictures are built up from every version before
    /// it, so a number never made would still give one: refuse it first.
    fn state_exists(&self, number: i64) -> Result<(), String> {
        if self.store.state_versions()?.iter().any(|row| row.number == number) {
            Ok(())
        } else {
            Err(format!("there is no state {number}"))
        }
    }

    /// Go back to state version `number`: one new change that puts every
    /// value as that version had it. The versions after it stay, and the
    /// change can be undone. (D-029) Gives back how many things changed, as
    /// an author counts them: an object that comes or goes is one, not one
    /// and each of its values.
    pub fn go_to_state(&mut self, number: i64) -> Result<usize, String> {
        self.state_exists(number)?;
        let target = self.store.state_picture(number)?;
        self.change(|recorder, world| {
            let now = recorder.store().picture()?;
            let book = prose_scenes(world, &[&now, &target]);
            let found = differences(&state_only(world, &now, &book), &state_only(world, &target, &book));
            let coming_or_going: HashSet<&Id> = found
                .iter()
                .filter_map(|(slot, _)| match slot {
                    Slot::Object(object) => Some(object),
                    _ => None,
                })
                .collect();
            let count = found
                .iter()
                .filter(|(slot, _)| match slot {
                    Slot::Object(_) => true,
                    Slot::Value(object, ..) | Slot::Held(object, _) => !coming_or_going.contains(object),
                })
                .count();
            for (slot, value) in found {
                match slot {
                    Slot::Object(object) => {
                        if value.is_some() {
                            recorder.restore(&object)?;
                        } else {
                            recorder.delete(&object)?;
                        }
                    }
                    Slot::Value(object, field, side) => {
                        recorder.set(&object, &field, side, value)?;
                    }
                    Slot::Held(object, field) => {
                        recorder.hold(&object, &field, value.is_some())?;
                    }
                }
            }
            Ok((count, format!("go back to state {number}")))
        })
    }

    // ---- prose ----

    /// The scene that tells `target`: `target` itself if it is a scene; for
    /// an event, the scene that tells it, made now if it has none.
    pub(crate) fn scene_for(&mut self, target: &Id) -> Result<Id, String> {
        let world = self.world()?;
        if world.is_kind(target, "scene") {
            return Ok(target.clone());
        }
        if !world.is_kind(target, "event") {
            return Err("prose belongs to a scene, or to the event a scene tells".to_string());
        }
        if let Some(scene) = world
            .objects_of_key("scene")
            .into_iter()
            .find(|scene| world.references(&scene.id, "tells").contains(target))
        {
            return Ok(scene.id.clone());
        }
        self.change(|recorder, world| {
            let kind = world.kind_by_key("scene").ok_or("this story has no scene kind")?;
            let tells = built_in_field(world, "scene", "tells")?;
            let given = vec![(tells.id.clone(), Side::Both, Value::Text(target.0.clone()))];
            let scene = create(recorder, world, kind, None, given)?;
            Ok((scene, format!("add scene for {}", world.name(target))))
        })
    }

    /// Keep new prose for a scene (or the event it tells) and make it the
    /// current version. Gives back the version. Nothing is kept if the text
    /// is the current version's, word for word. (TEXT-002)
    pub fn save_prose(
        &mut self,
        target: &Id,
        text: &str,
        writer: &str,
        name: &str,
    ) -> Result<Option<VersionRow>, String> {
        self.keep_prose(target, text, writer, name, true, None)
    }

    /// Keep what a model wrote for a scene as its current version, with
    /// the brief exactly as it was sent, and what it cost.
    /// The brief is the one sent, not the one the story would give now,
    /// which may have changed while the model wrote. (TEXT-003, D-014)
    pub fn save_model_prose(
        &mut self,
        target: &Id,
        text: &str,
        written: &Written<'_>,
    ) -> Result<Option<VersionRow>, String> {
        self.keep_prose(target, text, "model", written.signature, true, Some(written))
    }

    /// Keep what a model wrote beside the scene's current version, which
    /// stays current: for a scene the author changed while the model was
    /// writing it, so the author's text is not replaced unasked. (SAFE-002)
    pub fn save_model_prose_aside(
        &mut self,
        target: &Id,
        text: &str,
        written: &Written<'_>,
    ) -> Result<Option<VersionRow>, String> {
        self.keep_prose(target, text, "model", written.signature, false, Some(written))
    }

    /// Mark a scene's current text as built from the story as it stands
    /// now, at no cost: a new version with the same words and the same
    /// writer, holding the brief it would be given now. For a stale scene
    /// whose text the author judges still fits. (D-031) `None` when the
    /// scene has no prose, or is not stale.
    pub fn keep_as_built(&mut self, target: &Id) -> Result<Option<VersionRow>, String> {
        let scene = self.scene_for(target)?;
        let Some((row, text)) = self.prose(&scene)? else {
            return Ok(None);
        };
        let (brief, fingerprint) = self.brief_kept(&scene)?;
        if fingerprint == row.fingerprint {
            return Ok(None);
        }
        let state_version = self.store.state_versions()?.last().map_or(0, |row| row.number);
        self.change(|recorder, world| {
            let current = built_in_field(world, "scene", "current")?;
            let kept = recorder.store().insert_version(&NewVersion {
                scene: &scene,
                text: &text,
                writer: &row.writer,
                name: &row.name,
                model: &row.model,
                profile: &row.profile,
                actor: &row.actor,
                state_version,
                brief: &brief,
                fingerprint: &fingerprint,
                based_on: Some(&row.id),
                words: row.words,
                tokens_in: 0,
                tokens_out: 0,
                cost: 0,
            })?;
            recorder.set(&scene, &current.id, Side::Both, Some(Value::Text(kept.id.0.clone())))?;
            let label = format!(
                "keep {} as it is, built from the story as it stands",
                world.name(&scene)
            );
            Ok((Some(kept), label))
        })
    }

    /// Keep prose as a new version of a scene beside its current one, which
    /// stays current: for text that came back from the working copy while
    /// the scene changed in the story too, so that neither is lost and the
    /// author picks. Nothing is kept if it is the current version, word for
    /// word. (EDIT-004)
    pub fn keep_prose_aside(
        &mut self,
        target: &Id,
        text: &str,
        writer: &str,
        name: &str,
    ) -> Result<Option<VersionRow>, String> {
        self.keep_prose(target, text, writer, name, false, None)
    }

    fn keep_prose(
        &mut self,
        target: &Id,
        text: &str,
        writer: &str,
        name: &str,
        make_current: bool,
        written: Option<&Written<'_>>,
    ) -> Result<Option<VersionRow>, String> {
        let text = crate::values::long_text(text);
        let scene = self.scene_for(target)?;
        if let Some((_, current)) = self.prose(&scene)?
            && current == text
        {
            return Ok(None);
        }
        let state_version = self.store.state_versions()?.last().map_or(0, |row| row.number);
        let (brief, fingerprint) = match written {
            Some(written) => (written.brief.to_string(), written.fingerprint.to_string()),
            None => self.brief_kept(&scene)?,
        };
        let (tokens_in, tokens_out, cost) = written.map_or((0, 0, 0), |written| {
            (written.tokens_in, written.tokens_out, written.cost)
        });
        // Prose a person keeps has no model and no profile: only who acted.
        let who = self.who.clone();
        let (model, profile, actor) = written.map_or(("", "", who.as_str()), |written| {
            (written.model, written.profile, written.actor)
        });
        self.change(|recorder, world| {
            let current = built_in_field(world, "scene", "current")?;
            let row = recorder.store().insert_version(&NewVersion {
                scene: &scene,
                text: &text,
                writer,
                name,
                model,
                profile,
                actor,
                state_version,
                brief: &brief,
                fingerprint: &fingerprint,
                based_on: world.text(&scene, "current").map(Id::new).as_ref(),
                words: count_words(&text),
                tokens_in,
                tokens_out,
                cost,
            })?;
            let label = if make_current {
                recorder.set(&scene, &current.id, Side::Both, Some(Value::Text(row.id.0.clone())))?;
                format!("version {} of {}", row.number, world.name(&scene))
            } else {
                format!(
                    "version {} of {}, kept beside the current one",
                    row.number,
                    world.name(&scene)
                )
            };
            Ok((Some(row), label))
        })
    }

    /// The brief as it stands as prose is kept, whoever wrote it, and its
    /// fingerprint: what the scene's staleness is measured from. (D-014,
    /// TEXT-004) Both empty for a scene not in the book.
    pub(super) fn brief_kept(&mut self, scene: &Id) -> Result<(String, String), String> {
        Ok(match self.brief(scene)? {
            Some(brief) => (brief.text(), brief.fingerprint()),
            None => (String::new(), String::new()),
        })
    }

    /// The brief a writer would be given for a scene now: `target` is the
    /// scene or an event it tells. `None` when it is not in the book.
    /// (GEN-002)
    pub fn brief(&mut self, target: &Id) -> Result<Option<Brief>, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        let Some(at) = book.position(target) else {
            return Ok(None);
        };
        let before = match at.checked_sub(1).and_then(|before| book.scenes().get(before)) {
            Some(slot) => self.current_text(&world, slot)?,
            None => None,
        };
        Ok(book.brief(at, before.as_deref()))
    }

    /// The scene's brief with nothing of the scene before it, for an agent
    /// that scene may not go to. (13.12)
    pub fn brief_after_withheld(&mut self, target: &Id) -> Result<Option<Brief>, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        Ok(book.position(target).and_then(|at| book.brief_after_withheld(at)))
    }

    /// The text of a scene's current version, found from its slot.
    pub(super) fn current_text(&self, world: &World, slot: &plot::Slot) -> Result<Option<String>, String> {
        match slot.scene.as_ref().and_then(|scene| world.text(scene, "current")) {
            Some(current) => self.store.version_text(&Id::new(current)),
            None => Ok(None),
        }
    }

    /// The current version of a scene's prose and its text, if it has one.
    /// `target` may be the scene or an event it tells.
    pub fn prose(&mut self, target: &Id) -> Result<Option<(VersionRow, String)>, String> {
        let world = self.world()?;
        let scene = if world.is_kind(target, "scene") {
            Some(target.clone())
        } else {
            world
                .objects_of_key("scene")
                .into_iter()
                .find(|scene| world.references(&scene.id, "tells").contains(target))
                .map(|scene| scene.id.clone())
        };
        let Some(current) = scene.and_then(|scene| world.text(&scene, "current").map(Id::new)) else {
            return Ok(None);
        };
        let Some(row) = self.store.version(&current)? else {
            return Ok(None);
        };
        let text = self.store.version_text(&current)?.unwrap_or_default();
        Ok(Some((row, text)))
    }

    /// Every version of every scene, without their text.
    pub fn versions(&self) -> Result<Vec<VersionRow>, String> {
        self.store.versions()
    }

    pub fn version_text(&self, version: &Id) -> Result<Option<String>, String> {
        self.store.version_text(version)
    }

    /// The brief a version was written from, word for word, where it kept
    /// one. (D-014)
    pub fn version_brief(&self, version: &Id) -> Result<Option<String>, String> {
        self.store.version_brief(version)
    }

    /// Make an earlier version of a scene current again. (TEXT-002)
    pub fn make_current(&mut self, scene: &Id, version: &Id) -> Result<bool, String> {
        let row = self.store.version(version)?.ok_or("there is no such version")?;
        if row.scene != *scene {
            return Err("that version belongs to another scene".to_string());
        }
        self.change(|recorder, world| {
            let current = built_in_field(world, "scene", "current")?;
            let changed = recorder.set(scene, &current.id, Side::Both, Some(Value::Text(version.0.clone())))?;
            Ok((
                changed,
                format!("make version {} of {} current", row.number, world.name(scene)),
            ))
        })
    }

    // ---- the book ----

    /// Make a numbered version of the whole book: the current version of
    /// every scene that has one. (D-029, TEXT-008)
    pub fn make_draft(&mut self, label: &str) -> Result<i64, String> {
        self.draft(label, false).map(|(number, _)| number)
    }

    /// The draft an export is of: the newest, if it holds the book as it
    /// stands (the same version of every scene, from the same state
    /// version), so exporting twice makes one draft; otherwise one made now.
    /// Gives back its number, and whether it was made. (TEXT-008)
    pub fn draft_for_export(&mut self, label: &str) -> Result<(i64, bool), String> {
        self.draft(label, true)
    }

    /// A draft records the state version it was made from, so when the
    /// story has changed since the newest one, or none was ever made, a
    /// state version is made first, labelled with the draft. Two drafts
    /// either side of a change then never claim the same state. (D-029)
    fn draft(&mut self, label: &str, reuse: bool) -> Result<(i64, bool), String> {
        let label = crate::values::one_line(label);
        let cached = self.cache.clone();
        let who = self.who.clone();
        let (made, read) = self.store.transaction(|store| {
            // Read with the write lock held, so the draft is the book as the
            // file has it, whatever another process wrote a moment ago.
            let (world, read) = super::world_under_lock(store, cached)?;
            let next = store.drafts()?.last().map_or(1, |draft| draft.number + 1);
            new_state_version(store, &world, &who, &format!("draft {next}"))?;
            let state_version = store.state_versions()?.last().map_or(0, |row| row.number);
            let versions: HashMap<Id, VersionRow> =
                store.versions()?.into_iter().map(|row| (row.id.clone(), row)).collect();
            let mut scenes = Vec::new();
            let mut words = 0i64;
            let mut cost = 0i64;
            // In the book's order, then any scene the book does not place:
            // a scene made to tell a different event moves in the book, and the
            // state version does not see it, as a written scene is the
            // book's (D-029). The order tells the two books apart.
            let book = crate::compile::Book::new(&world);
            let placed: Vec<Id> = book.scenes().iter().filter_map(|slot| slot.scene.clone()).collect();
            let mut seen = HashSet::new();
            let ordered: Vec<Id> = placed
                .into_iter()
                .chain(world.objects_of_key("scene").into_iter().map(|scene| scene.id.clone()))
                .filter(|scene| seen.insert(scene.clone()))
                .collect();
            for scene in ordered {
                if let Some(current) = world.text(&scene, "current").map(Id::new)
                    && let Some(row) = versions.get(&current)
                {
                    words = words.saturating_add(row.words);
                    cost = cost.saturating_add(row.cost);
                    scenes.push((scene, current));
                }
            }
            if reuse && let Some(newest) = store.drafts()?.last() {
                let held = store.draft_scenes(newest.number)?;
                if newest.state_version == state_version && held == scenes {
                    return Ok(((newest.number, false), read));
                }
            }
            let number = store.insert_draft(&label, state_version, words, cost, &scenes)?;
            Ok(((number, true), read))
        })?;
        if let Some(read) = read {
            self.cache = Some(read);
        }
        Ok(made)
    }

    pub fn drafts(&self) -> Result<Vec<DraftRow>, String> {
        self.store.drafts()
    }

    /// Take back the draft an export made, when the book could not be
    /// written: a draft is a book that was exported, and this one was not.
    /// One the export reused stays. (TEXT-008)
    pub fn take_back_draft(&mut self, exported: &super::Exported) -> Result<(), String> {
        if !exported.new_draft {
            return Ok(());
        }
        self.store.transaction(|store| store.delete_draft(exported.draft))
    }

    /// Make a draft's version of every scene current again, as one change:
    /// a scene the draft had no prose for has none current. No prose is
    /// lost: the versions it replaces stay.
    pub fn restore_draft(&mut self, number: i64) -> Result<usize, String> {
        let scenes = self.store.draft_scenes(number)?;
        if !self.store.drafts()?.iter().any(|draft| draft.number == number) {
            return Err(format!("there is no draft {number}"));
        }
        let held: HashMap<Id, Id> = scenes.into_iter().collect();
        self.change(|recorder, world| {
            let current = built_in_field(world, "scene", "current")?;
            let mut changed = 0;
            for (scene, version) in &held {
                if recorder.set(scene, &current.id, Side::Both, Some(Value::Text(version.0.clone())))? {
                    changed += 1;
                }
            }
            for scene in world.objects_of_key("scene") {
                if !held.contains_key(&scene.id) && recorder.set(&scene.id, &current.id, Side::Both, None)? {
                    changed += 1;
                }
            }
            Ok((changed, format!("go back to draft {number}")))
        })
    }

    /// The book's scenes in reading order, each with its current version
    /// and, if the brief it would get now differs from the one it was
    /// written from, how. (TEXT-004)
    pub fn scene_lines(&mut self) -> Result<Vec<SceneLine>, String> {
        self.lines_of_scenes(true)
    }

    /// The book's scenes as `scene_lines` gives them, but none measured
    /// against its brief, so none marked stale. Working out every brief is
    /// the slow part, which the terminal view leaves to a thread of its
    /// own. (PERF-002)
    pub fn scene_lines_unmeasured(&mut self) -> Result<Vec<SceneLine>, String> {
        self.lines_of_scenes(false)
    }

    fn lines_of_scenes(&mut self, measured: bool) -> Result<Vec<SceneLine>, String> {
        let world = self.world()?;
        let mut versions: HashMap<Id, VersionRow> = self
            .store
            .versions()?
            .into_iter()
            .map(|row| (row.id.clone(), row))
            .collect();
        let book = compile::Book::new(&world);
        let unfinished = self.store.unfinished_writing()?;
        let started: HashMap<i64, i64> = self
            .store
            .runs()?
            .into_iter()
            .map(|run| (run.seq, run.started))
            .collect();
        let mut lines: Vec<SceneLine> = Vec::new();
        for (at, slot) in book.scenes().iter().enumerate() {
            let version = slot
                .scene
                .as_ref()
                .and_then(|scene| world.text(scene, "current"))
                .and_then(|current| versions.remove(&Id::new(current)));
            // The newest writing of it that did not finish, unless it has
            // had a version since that run began.
            let unwritten = unfinished
                .iter()
                .find(|step| {
                    let target = Id::new(&step.scene);
                    slot.scene.as_ref() == Some(&target) || slot.events.contains(&target)
                })
                .filter(|step| {
                    let began = started.get(&step.run).copied().unwrap_or(0);
                    version.as_ref().is_none_or(|version| version.made < began)
                })
                .map(|step| Unwritten {
                    run: step.run,
                    state: step.state.clone(),
                    note: step.note.clone(),
                });
            let mut stale = Vec::new();
            // A version kept before storypnt kept briefs has nothing to be
            // measured against, so it is never called stale.
            if let Some(version) = version
                .as_ref()
                .filter(|version| measured && !version.fingerprint.is_empty())
            {
                let before = match lines.last().and_then(|line| line.version.as_ref()) {
                    Some(previous) => self.store.version_text(&previous.id)?,
                    None => None,
                };
                if let Some(brief) = book.brief(at, before.as_deref())
                    && brief.fingerprint() != version.fingerprint
                {
                    let kept = self.store.version_brief(&version.id)?.unwrap_or_default();
                    stale = brief.changes_since(&kept);
                }
            }
            lines.push(SceneLine {
                slot: slot.clone(),
                version,
                stale,
                unwritten,
            });
        }
        Ok(lines)
    }

    /// Every version of one scene, oldest first.
    pub fn scene_versions(&self, scene: &Id) -> Result<Vec<VersionRow>, String> {
        Ok(self
            .store
            .versions()?
            .into_iter()
            .filter(|row| row.scene == *scene)
            .collect())
    }
}

/// Make a state version of the story as `store` holds it, unless the
/// newest one already holds that state: its number, or `None`.
fn new_state_version(
    store: &crate::store::Store,
    world: &World,
    who: &str,
    label: &str,
) -> Result<Option<i64>, String> {
    let picture = store.picture()?;
    let versions = store.state_versions()?;
    let before = match versions.last() {
        Some(last) => store.state_picture(last.number)?,
        None => Picture::new(),
    };
    // Prose written since is the book's, not the state's.
    let book = prose_scenes(world, &[&before, &picture]);
    if !versions.is_empty()
        && differences(&state_only(world, &before, &book), &state_only(world, &picture, &book)).is_empty()
    {
        return Ok(None);
    }
    let head = store.head()?;
    store
        .insert_state_version(label, who, head, &before, &picture)
        .map(Some)
}

/// A picture of the state without the book in it: which version of each
/// scene is current and whether it is final, and the scenes that hold
/// prose now, belong to the drafts (D-029). Going back to a state leaves
/// them as they are, and comparing two leaves them out.
fn state_only(world: &World, picture: &Picture, holding_prose: &HashSet<Id>) -> Picture {
    let scene_kind = world.kind_by_key("scene").map(|kind| kind.id.clone());
    let book_fields: HashSet<Id> = scene_kind
        .iter()
        .flat_map(|kind| world.fields(kind))
        .filter(|field| field.key == "current" || field.key == "final")
        .map(|field| field.id.clone())
        .collect();
    picture
        .iter()
        .filter(|(slot, _)| match slot {
            Slot::Object(object) | Slot::Held(object, _) => !holding_prose.contains(object),
            Slot::Value(object, field, _) => !holding_prose.contains(object) && !book_fields.contains(field),
        })
        .map(|(slot, value)| (slot.clone(), value.clone()))
        .collect()
}

/// The scenes that are the book's rather than the state's: those that hold
/// prose now, or did in any of `pictures`. Two pictures are filtered with
/// the same set, so a scene that has since been deleted, or has only now
/// been written, is left out of both alike.
fn prose_scenes(world: &World, pictures: &[&Picture]) -> HashSet<Id> {
    let mut found: HashSet<Id> = world
        .objects_of_key("scene")
        .into_iter()
        .filter(|scene| world.text(&scene.id, "current").is_some())
        .map(|scene| scene.id.clone())
        .collect();
    let current = world
        .kind_by_key("scene")
        .and_then(|kind| world.field_by_key(&kind.id, "current"))
        .map(|field| field.id.clone());
    if let Some(current) = current {
        for picture in pictures {
            for slot in picture.keys() {
                if let Slot::Value(object, field, _) = slot
                    && *field == current
                {
                    found.insert(object.clone());
                }
            }
        }
    }
    found
}

/// One scene of the book, as the Draft view lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneLine {
    pub slot: plot::Slot,
    /// Its current prose, if it has any yet.
    pub version: Option<VersionRow>,
    /// How the scene's brief has changed since its current version was
    /// written: empty unless the scene is stale.
    pub stale: Vec<Change>,
    /// The last time a run tried to write it and did not finish, if it has
    /// had no version since.
    pub unwritten: Option<Unwritten>,
}

/// A run's writing of a scene that did not finish: refused, cut off,
/// failed or stopped, told apart by its note. (MODEL-007)
#[derive(Clone, Debug, PartialEq)]
pub struct Unwritten {
    pub run: i64,
    /// `failed` or `stopped`.
    pub state: String,
    pub note: String,
}

/// What joins a step's note to what an agent program's own tools did, as
/// the run's view shows it.
pub const PROGRAM_TOOLS: &str = "; the program's own tools: ";

/// What an agent is told of how a step ended. A refusal, a cut-off and an
/// answer not kept are about what the model wrote, and are told whole;
/// any other reason comes from the machine (a key, a file, an address, the
/// network) and is told only as its kind, with where the author sees it.
/// Telling only what is known to be safe keeps any new reason out too.
/// (SAFE-017, convention 5.2)
pub fn told_to_agents(state: &str, note: &str) -> String {
    // What an agent program's own tools did names its machine: its files
    // and commands. It is the person's to read. (SAFE-017)
    let note = note.split_once(PROGRAM_TOOLS).map_or(note, |(note, _)| note);
    let about_the_answer = note.starts_with("refused") || note.starts_with("cut off") || note.ends_with(": not kept");
    if note.is_empty() || state == "stopped" && !about_the_answer {
        state.to_string()
    } else if state == "done" {
        note.to_string()
    } else if about_the_answer {
        format!("{state}: {note}")
    } else {
        format!("{state}: the call to the model failed; the author's Run view, or storypnt config check, says why")
    }
}

impl Unwritten {
    /// A word for it, as a list shows it: `refused`, `cut off`, `failed`
    /// or `stopped`.
    pub fn word(&self) -> &'static str {
        if self.state == "stopped" {
            "stopped"
        } else if self.note.starts_with("refused") {
            "refused"
        } else if self.note.starts_with("cut off") {
            "cut off"
        } else {
            "failed"
        }
    }

    /// It in a line for whoever is not at this machine: why it ended when
    /// that is about the model's answer, and else only that it failed or
    /// stopped, as the reason may name a key, a path or an address.
    /// (SAFE-017)
    pub fn described_for_agents(&self) -> String {
        format!("run {}: {}", self.run, told_to_agents(&self.state, &self.note))
    }

    /// It in a line: `run 3: refused: the vendor's content filter …`.
    pub fn described(&self) -> String {
        let note = self.note.lines().next().unwrap_or("");
        match note.is_empty() {
            true => format!("run {}: {}", self.run, self.state),
            false => format!("run {}: {}: {note}", self.run, self.state),
        }
    }
}

/// One difference between two pictures, in words.
fn describe(
    world: &World,
    story: &Story,
    before: &Picture,
    slot: &Slot,
    after: Option<&Value>,
) -> Result<Difference, String> {
    let object_name = |id: &Id| -> Result<String, String> {
        if world.contains(id) {
            return Ok(world.name(id).to_string());
        }
        // An object deleted since is named as the earlier state had it.
        let named = before.iter().find_map(|(slot, value)| match (slot, value) {
            (Slot::Value(object, field, _), Value::Text(name))
                if object == id && world.field(field).is_some_and(|field| field.is_name) =>
            {
                Some(name.clone())
            }
            _ => None,
        });
        if let Some(name) = named {
            return Ok(name);
        }
        Ok(story.store.object(id)?.map_or_else(
            || "(something no longer in the file)".to_string(),
            |_| "(deleted)".to_string(),
        ))
    };
    Ok(match slot {
        Slot::Object(id) => Difference {
            object: object_name(id)?,
            field: String::new(),
            before: if before.contains_key(slot) {
                "there"
            } else {
                "not there"
            }
            .to_string(),
            after: if after.is_some() { "there" } else { "not there" }.to_string(),
        },
        Slot::Held(id, field) => Difference {
            object: object_name(id)?,
            field: world
                .field(field)
                .map_or_else(|| "a field".to_string(), |field| field.label.clone()),
            before: if before.contains_key(slot) { "static" } else { "changes" }.to_string(),
            after: if after.is_some() { "static" } else { "changes" }.to_string(),
        },
        Slot::Value(id, field, side) => {
            let found = world.field(field);
            let show = |value: Option<&Value>| match (found, value) {
                (_, None) => "—".to_string(),
                (Some(field), Some(value)) => world.shown(field, value),
                (None, Some(Value::Text(text))) => text.clone(),
                (None, Some(Value::Number(n))) => n.to_string(),
            };
            let mut label = found.map_or_else(|| "a field".to_string(), |field| field.label.clone());
            if *side != Side::Both {
                label = format!("{label} {}", world.direction(id, *side));
            }
            Difference {
                object: object_name(id)?,
                field: label,
                before: show(before.get(slot)),
                after: show(after),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{PROGRAM_TOOLS, told_to_agents};

    /// What an agent program's own tools did is the person's alone: an
    /// agent is told how the step ended without it. (SAFE-017)
    #[test]
    fn an_agent_is_not_told_what_a_programs_tools_did() {
        let note = format!("draft 2 made{PROGRAM_TOOLS}used without asking: Read /home/jane/.ssh/id_ed25519");
        assert_eq!(told_to_agents("done", &note), "draft 2 made");
        let refused = format!("refused: no{PROGRAM_TOOLS}refused: Run rm -rf ~");
        assert_eq!(told_to_agents("failed", &refused), "failed: refused: no");
    }

    use super::count_words;

    #[test]
    fn words_are_counted_as_a_reader_would() {
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("The quay had not finished falling."), 6);
        assert_eq!(count_words("Ada's well-worn coat — torn."), 4);
        assert_eq!(count_words("*She* said: “No.”\n\n* * *\n\nHe left."), 5);
    }
}
