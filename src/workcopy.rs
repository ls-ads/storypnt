//! The working copy: the manuscript on disk as plain Markdown files, one
//! for each scene, in a folder the author picks, for any editor to open.
//! (EDIT-003, EDIT-004, D-015)
//!
//! The text belongs to the story file; the files are a copy of
//! it, kept in step whenever storypnt looks. A file saved since storypnt
//! last wrote it is taken in as a new version of its scene, by the author;
//! a scene changed in the story is written out again. When both changed,
//! neither is lost: the file's text is kept as a version beside the
//! current one, for the author to pick, and the file shows the current.
//!
//! Every name storypnt gives a file is made from numbers and the scene's
//! title cleaned down to letters, digits and hyphens, inside the chosen
//! folder; nothing read from the story or the folder is used as a path in
//! any other way (SAFE-008). What storypnt last wrote is kept in a small
//! file in the folder, `.storypnt-copy`, so that a change made while
//! storypnt was closed is still noticed.
//!
//! storypnt deletes nothing here. A file whose scene has left the book is
//! left as it is, and a file storypnt did not make is never written over.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::compile::{Book, fingerprint};
use crate::model::Id;
use crate::plot::{self, Slot};
use crate::policy::StoryKey;
use crate::tools::{AUTHOR, Story};
use crate::world::World;

/// The file in the folder that records what storypnt last wrote there.
pub const MANIFEST: &str = ".storypnt-copy";

/// The first line of the record, naming its format.
const HEADER: &str = "storypnt working copy 1";

/// The longest a cleaned title runs in a file's name.
const LONGEST_TITLE: usize = 40;

/// When a file was last changed, and its length.
type Stat = (Option<SystemTime>, u64);

/// One scene's file, as storypnt last left it.
#[derive(Clone, Debug)]
struct Entry {
    /// The scene the file is for, once there is one.
    scene: Option<Id>,
    /// The first event its scene tells, if it tells any: how the file is
    /// found again when the scene is not there yet, or not any more.
    event: Option<Id>,
    file: String,
    /// The scene's current version when the file was last in step with
    /// it; `None` when it had no prose.
    version: Option<Id>,
    /// The fingerprint of the file's text when it was last in step.
    fingerprint: String,
    /// Whether its scene has left the book. The file stays storypnt's, so
    /// the scene finds it again if it comes back, as after an undo.
    gone: bool,
    /// The name the file had before storypnt last renamed it: an editor
    /// that still had it open saves it under that name.
    was: Option<String>,
    /// The file as storypnt last read or wrote it. While it looks the same,
    /// it is not read again. Not kept in the record.
    seen: Option<Stat>,
}

impl Entry {
    /// Write the file, and note it as in step with `version`.
    fn write(&mut self, folder: &Path, text: &str, version: Option<Id>) -> Result<(), String> {
        self.fingerprint = write_file(folder, &self.file, text)?;
        self.seen = stat(&folder.join(&self.file));
        self.version = version;
        Ok(())
    }
}

/// A manuscript on disk, for one story.
pub struct WorkingCopy {
    folder: PathBuf,
    story_id: String,
    entries: Vec<Entry>,
    /// The story as the last look found it.
    last: Option<Arc<World>>,
    /// The record as last written, so it is written only when it changes.
    record: String,
    /// What the author has been told already, so it is not said again at
    /// every look.
    told: HashSet<String>,
}

/// What one look did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looked {
    /// Files whose text was taken in as a new version of their scene.
    pub taken: Vec<String>,
    /// Files written because their scene changed in the story or is new.
    pub written: usize,
    /// Files renamed because their scene moved or was renamed.
    pub renamed: usize,
    /// Files changed on disk while their scene changed in the story too:
    /// each with the number of the version the file's text was kept as.
    pub both: Vec<(String, i64)>,
    /// Anything else to tell the author.
    pub notes: Vec<String>,
}

impl Looked {
    /// Whether the look took anything into the story.
    pub fn changed_the_story(&self) -> bool {
        !self.taken.is_empty() || !self.both.is_empty()
    }

    /// What the author needs to hear, in one line; empty when nothing.
    pub fn summary(&self) -> String {
        let mut said = Vec::new();
        match self.taken.as_slice() {
            [] => {}
            [one] => said.push(format!("took in {one} as a new version")),
            many => said.push(format!("took in {} files as new versions", many.len())),
        }
        for (file, number) in &self.both {
            said.push(format!(
                "{file} and the story both changed: the file's text is version {number}, kept beside \
                 the current one (v to choose)"
            ));
        }
        said.extend(self.notes.iter().cloned());
        said.join(" · ")
    }
}

impl WorkingCopy {
    /// Put the manuscript in `folder`, made if it is not there, or take up
    /// the working copy of this story already in it. A folder holding
    /// another story's working copy is refused.
    pub fn make(story: &mut Story, folder: &Path) -> Result<(WorkingCopy, Looked), String> {
        std::fs::create_dir_all(folder).map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
        if folder.join(MANIFEST).exists() {
            return WorkingCopy::open(story, folder);
        }
        let mut copy = WorkingCopy::new(folder, story.story_id()?, Vec::new());
        let looked = copy.look(story)?;
        Ok((copy, looked))
    }

    /// Take up the working copy in `folder`, and bring it into step.
    pub fn open(story: &mut Story, folder: &Path) -> Result<(WorkingCopy, Looked), String> {
        let path = folder.join(MANIFEST);
        let text =
            std::fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(format!("{} is not a working copy storypnt can read", folder.display()));
        }
        let story_id = lines
            .next()
            .and_then(|line| line.strip_prefix("story "))
            .ok_or_else(|| format!("{} does not say which story it belongs to", path.display()))?
            .to_string();
        if story_id != story.story_id()? {
            return Err(format!("{} holds the working copy of another story", folder.display()));
        }
        let entries = lines.filter_map(entry_of).collect();
        let mut copy = WorkingCopy::new(folder, story_id, entries);
        copy.record = text;
        let looked = copy.look(story)?;
        Ok((copy, looked))
    }

    fn new(folder: &Path, story_id: String, entries: Vec<Entry>) -> WorkingCopy {
        WorkingCopy {
            folder: folder.to_path_buf(),
            story_id,
            entries,
            last: None,
            record: String::new(),
            told: HashSet::new(),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Bring the files and the story into step: what was saved in a file
    /// is taken in, what changed in the story is written out, a file whose
    /// scene moved gets its new name, and a new scene gets a file. Quick
    /// when neither the story nor any file has changed.
    pub fn look(&mut self, story: &mut Story) -> Result<Looked, String> {
        let world = story.world()?;
        let story_moved = !self.last.as_ref().is_some_and(|last| Arc::ptr_eq(last, &world));
        if !story_moved && !self.files_moved() {
            return Ok(Looked::default());
        }
        let mut looked = Looked::default();
        let mut notes = Vec::new();
        self.bring_back(&mut notes);
        let book = Book::new(&world);
        let slots = book.scenes();
        let names = file_names(&world, slots);
        let owners = self.match_files(slots, &mut notes);
        for (at, slot) in slots.iter().enumerate() {
            if let Some(n) = owners[at] {
                self.step(story, n, slot, current_of(&world, slot), &mut looked, &mut notes)?;
            }
        }
        self.rename(&owners, &names, &mut looked, &mut notes);
        // New files come last, so a name a rename gave up is free for them.
        for (at, slot) in slots.iter().enumerate() {
            if owners[at].is_none() {
                self.add(
                    story,
                    slot,
                    &names[at],
                    current_of(&world, slot),
                    &mut looked,
                    &mut notes,
                )?;
            }
        }
        let record = self.record();
        if record != self.record {
            write_file(&self.folder, MANIFEST, &record)?;
            self.record = record;
        }
        looked.notes = notes
            .into_iter()
            .filter(|note| self.told.insert(note.clone()))
            .collect();
        self.last = Some(story.world()?);
        Ok(looked)
    }

    /// Whether any file has changed since storypnt last read or wrote it,
    /// or reappeared under the name it was renamed from.
    fn files_moved(&self) -> bool {
        self.entries.iter().filter(|entry| !entry.gone).any(|entry| {
            stat(&self.folder.join(&entry.file)) != entry.seen
                || entry.was.as_ref().is_some_and(|was| self.folder.join(was).exists())
        })
    }

    /// A file saved under the name storypnt last renamed it from, by an
    /// editor that still had it open, is moved back into its place, so the
    /// save is taken in rather than lost to the rename. If the file in its
    /// place has changed as well, both are left as they are.
    fn bring_back(&mut self, notes: &mut Vec<String>) {
        let held: HashSet<String> = self.entries.iter().map(|entry| entry.file.clone()).collect();
        for entry in self.entries.iter_mut().filter(|entry| !entry.gone) {
            let Some(was) = entry.was.clone() else { continue };
            if held.contains(&was) {
                // Another scene's file has the name now.
                entry.was = None;
                continue;
            }
            let old = self.folder.join(&was);
            if !old.exists() {
                continue;
            }
            let place = self.folder.join(&entry.file);
            let untouched = match read_file(&place) {
                Ok(Some(text)) => fingerprint(&text) == entry.fingerprint,
                Ok(None) => true,
                Err(_) => false,
            };
            if untouched && std::fs::rename(&old, &place).is_ok() {
                continue;
            }
            notes.push(format!(
                "{was} was saved after storypnt renamed it {}, so both files are left as they are",
                entry.file
            ));
            entry.was = None;
        }
    }

    /// Which file each scene has: found by the scene, or else by the event
    /// it tells, as for a file made before its scene was, or one whose
    /// scene was taken back by an undo. A file whose scene has left the book
    /// is marked so and kept.
    fn match_files(&mut self, slots: &[Slot], notes: &mut Vec<String>) -> Vec<Option<usize>> {
        let mut matched = vec![false; self.entries.len()];
        let owners = slots
            .iter()
            .map(|slot| {
                let free = |n: &usize| !matched[*n];
                let n = (0..self.entries.len())
                    .filter(free)
                    .find(|&n| slot.scene.is_some() && slot.scene == self.entries[n].scene)
                    .or_else(|| {
                        (0..self.entries.len()).filter(free).find(|&n| {
                            self.entries[n]
                                .event
                                .as_ref()
                                .is_some_and(|event| slot.events.contains(event))
                        })
                    })?;
                matched[n] = true;
                Some(n)
            })
            .collect();
        for (entry, matched) in self.entries.iter_mut().zip(matched) {
            if !matched && !entry.gone {
                notes.push(format!(
                    "{}: its scene has left the book, so the file is left as it is",
                    entry.file
                ));
            }
            entry.gone = !matched;
        }
        owners
    }

    /// One scene's file brought into step with the story.
    fn step(
        &mut self,
        story: &mut Story,
        n: usize,
        slot: &Slot,
        current: Option<Id>,
        looked: &mut Looked,
        notes: &mut Vec<String>,
    ) -> Result<(), String> {
        let Some(id) = slot.id() else { return Ok(()) };
        let folder = &self.folder;
        let entry = &mut self.entries[n];
        entry.scene = slot.scene.clone();
        if let Some(event) = slot.events.first() {
            entry.event = Some(event.clone());
        }
        let path = folder.join(&entry.file);
        let now = stat(&path);
        let changed_in_story = current != entry.version;
        if !changed_in_story && now.is_some() && now == entry.seen {
            return Ok(());
        }
        let on_disk = match read_file(&path) {
            Ok(text) => text,
            Err(note) => {
                notes.push(format!("{}: {note}", entry.file));
                return Ok(());
            }
        };
        entry.seen = now;
        let saved_on_disk = on_disk
            .as_ref()
            .is_some_and(|text| fingerprint(text) != entry.fingerprint);
        match on_disk {
            Some(text) if saved_on_disk && changed_in_story => {
                // Both: the file's text is kept beside the current version,
                // and the file shows the current one. (EDIT-004)
                if let Some(row) = story.keep_prose_aside(id, &text, AUTHOR, "")? {
                    looked.both.push((entry.file.clone(), row.number));
                }
                entry.write(folder, &text_of(story, current.as_ref())?, current)?;
                looked.written += 1;
            }
            Some(text) if saved_on_disk => {
                // Saved in the editor: the author's next version, as `e`
                // makes. The file keeps the author's bytes as they are.
                if story.save_prose(id, &text, AUTHOR, "")?.is_some() {
                    looked.taken.push(entry.file.clone());
                }
                let world = story.world()?;
                entry.scene = scene_of(&world, id);
                entry.version = entry
                    .scene
                    .as_ref()
                    .and_then(|scene| world.text(scene, "current"))
                    .map(Id::new);
                entry.fingerprint = fingerprint(&text);
            }
            // Missing, so made again; or changed in the story only.
            on_disk if on_disk.is_none() || changed_in_story => {
                entry.write(folder, &text_of(story, current.as_ref())?, current)?;
                looked.written += 1;
            }
            _ => {}
        }
        Ok(())
    }

    /// Give each file whose scene moved its new name. A name another file
    /// has waits for that file to move first. A name that never comes free
    /// (a file storypnt did not make has it, or two scenes of one title
    /// traded places) is given up, and the file keeps its old name.
    fn rename(&mut self, owners: &[Option<usize>], names: &[String], looked: &mut Looked, notes: &mut Vec<String>) {
        let mut waiting: Vec<(usize, &String)> = owners
            .iter()
            .zip(names)
            .filter_map(|(owner, name)| owner.map(|n| (n, name)))
            .filter(|(n, name)| self.entries[*n].file != **name)
            .collect();
        loop {
            let before = waiting.len();
            waiting.retain(|&(n, name)| {
                let to = self.folder.join(name);
                if to.exists() {
                    return true;
                }
                let entry = &mut self.entries[n];
                match std::fs::rename(self.folder.join(&entry.file), &to) {
                    Ok(()) => {
                        looked.renamed += 1;
                        entry.was = Some(std::mem::replace(&mut entry.file, name.clone()));
                    }
                    Err(error) => notes.push(format!("cannot rename {}: {error}", entry.file)),
                }
                false
            });
            if waiting.len() == before {
                break;
            }
        }
        for (n, name) in waiting {
            notes.push(format!(
                "{name} is in the way, so {} keeps its name",
                self.entries[n].file
            ));
        }
    }

    /// A file for a scene new to the working copy, if its name is free.
    fn add(
        &mut self,
        story: &Story,
        slot: &Slot,
        name: &str,
        current: Option<Id>,
        looked: &mut Looked,
        notes: &mut Vec<String>,
    ) -> Result<(), String> {
        if self.folder.join(name).exists() {
            notes.push(format!(
                "{name} is in the way of a scene's file, so that scene has none"
            ));
            return Ok(());
        }
        let mut entry = Entry {
            scene: slot.scene.clone(),
            event: slot.events.first().cloned(),
            file: name.to_string(),
            version: None,
            fingerprint: String::new(),
            gone: false,
            was: None,
            seen: None,
        };
        entry.write(&self.folder, &text_of(story, current.as_ref())?, current)?;
        self.entries.push(entry);
        looked.written += 1;
        Ok(())
    }

    /// The record of what is in the folder, as it is written there.
    fn record(&self) -> String {
        let mut text = format!("{HEADER}\nstory {}\n", self.story_id);
        let or_none = |id: &Option<Id>| id.as_ref().map_or("-", |id| id.0.as_str()).to_string();
        for entry in &self.entries {
            let state = if entry.gone { "gone" } else { "in" };
            let was = entry.was.as_deref().unwrap_or("-");
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\t{state}\t{was}\t{}\n",
                or_none(&entry.scene),
                or_none(&entry.event),
                or_none(&entry.version),
                entry.fingerprint,
                entry.file
            ));
        }
        text
    }
}

/// One line of the record. A line storypnt would not have written, or a
/// name it would not have made, is passed over. (SAFE-008)
fn entry_of(line: &str) -> Option<Entry> {
    let parts: Vec<&str> = line.split('\t').collect();
    let &[scene, event, version, fingerprint, state, was, file] = parts.as_slice() else {
        return None;
    };
    let id = |text: &str| (text != "-").then(|| Id::new(text));
    is_ours(file).then(|| Entry {
        scene: id(scene),
        event: id(event),
        file: file.to_string(),
        version: id(version),
        fingerprint: fingerprint.to_string(),
        gone: state == "gone",
        was: is_ours(was).then(|| was.to_string()),
        seen: None,
    })
}

/// The scene a slot's prose belongs to: the slot's scene, or the scene made
/// for its event.
fn scene_of(world: &World, id: &Id) -> Option<Id> {
    if world.is_kind(id, "scene") {
        return Some(id.clone());
    }
    world
        .objects_of_key("scene")
        .into_iter()
        .find(|scene| world.references(&scene.id, "tells").contains(id))
        .map(|scene| scene.id.clone())
}

/// The current version of a slot's scene, if it has prose.
fn current_of(world: &World, slot: &Slot) -> Option<Id> {
    slot.scene
        .as_ref()
        .and_then(|scene| world.text(scene, "current"))
        .map(Id::new)
}

/// The text of a version, or nothing for none.
fn text_of(story: &Story, version: Option<&Id>) -> Result<String, String> {
    match version {
        Some(version) => Ok(story.version_text(version)?.unwrap_or_default()),
        None => Ok(String::new()),
    }
}

/// When a file was last changed, and its length; `None` if it is not there.
/// A save that kept the length within the clock's grain is missed until
/// the next one, which is the limit of looking rather than being told.
fn stat(path: &Path) -> Option<Stat> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.len()))
}

/// A file's text, `None` if it is not there. A file that is not text is
/// left alone, with a note saying so.
fn read_file(path: &Path) -> Result<Option<String>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot be read: {error}")),
    };
    let text = String::from_utf8(bytes).map_err(|_| "is not UTF-8 text, so it is left alone".to_string())?;
    Ok(Some(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text)))
}

/// Write a file in the folder whole: beside its place first, then moved
/// in, so an editor never reads half of it. Gives back the fingerprint of
/// what was written.
fn write_file(folder: &Path, name: &str, text: &str) -> Result<String, String> {
    let body = if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    };
    let fresh = folder.join(format!(".{name}.new"));
    let path = folder.join(name);
    std::fs::write(&fresh, &body).map_err(|error| format!("cannot write {}: {error}", fresh.display()))?;
    std::fs::rename(&fresh, &path).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(fingerprint(&body))
}

/// Each scene's file name, in reading order: its chapter's number, its own
/// within the chapter, and its title cleaned for any system. Scenes in no
/// chapter come after the chapters, as the book has them.
fn file_names(world: &World, scenes: &[Slot]) -> Vec<String> {
    let chapters = plot::chapters(world);
    let rank: std::collections::HashMap<&Id, usize> = chapters.iter().enumerate().map(|(n, id)| (id, n + 1)).collect();
    let none = chapters.len() + 1;
    let mut counts: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let numbers: Vec<(usize, usize)> = scenes
        .iter()
        .map(|slot| {
            let chapter = slot
                .chapter
                .as_ref()
                .and_then(|chapter| rank.get(chapter).copied())
                .unwrap_or(none);
            let count = counts.entry(chapter).or_default();
            *count += 1;
            (chapter, *count)
        })
        .collect();
    let width = |most: usize| most.to_string().len().max(2);
    let chapter_width = width(none);
    let scene_width = width(counts.values().copied().max().unwrap_or(1));
    scenes
        .iter()
        .zip(numbers)
        .map(|(slot, (chapter, n))| {
            let title = slot.id().map_or("", |id| world.name(id));
            format!("{chapter:0chapter_width$}.{n:0scene_width$}-{}.md", clean(title))
        })
        .collect()
}

/// A title as part of a file name: lower-case letters and digits, with a
/// hyphen for each run of anything else, cut short. (SAFE-008)
fn clean(title: &str) -> String {
    let mut cleaned = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            cleaned.push(c.to_ascii_lowercase());
        } else if c != '\'' && c != '’' && !cleaned.is_empty() && !cleaned.ends_with('-') {
            cleaned.push('-');
        }
    }
    let cut: String = cleaned.chars().take(LONGEST_TITLE).collect();
    let cut = cut.trim_matches('-');
    if cut.is_empty() {
        "scene".to_string()
    } else {
        cut.to_string()
    }
}

/// Whether `name` is one storypnt could have made for a scene's file.
fn is_ours(name: &str) -> bool {
    name.ends_with(".md")
        && !name.starts_with('.')
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// Where this machine keeps each story's working copy: one line for each,
/// the story's id and path and the folder, in a file of storypnt's own.
/// The story file never names the folder. (FILE-004)
#[derive(Clone, Debug)]
pub struct Places {
    file: Option<PathBuf>,
}

impl Places {
    /// The file in storypnt's state folder.
    pub fn here() -> Places {
        Places {
            file: crate::folders::state_dir().map(|dir| dir.join("copies")),
        }
    }

    /// A file of the caller's choosing: for tests.
    pub fn at(file: PathBuf) -> Places {
        Places { file: Some(file) }
    }

    /// The folder of this story's working copy, if it has one here.
    pub fn folder(&self, story: &StoryKey) -> Option<PathBuf> {
        let key = story.line()?;
        let file = self.file.as_ref()?;
        crate::folders::read_lines(file).into_iter().find_map(|line| {
            let (owner, folder) = line.rsplit_once('\t')?;
            (owner == key).then(|| PathBuf::from(folder))
        })
    }

    /// Remember the folder of this story's working copy, or forget it.
    pub fn set(&self, story: &StoryKey, folder: Option<&Path>) -> Result<(), String> {
        let file = self
            .file
            .as_ref()
            .ok_or("storypnt has nowhere on this machine to keep that: set HOME or LOCALAPPDATA")?;
        let key = story
            .line()
            .ok_or("that story's path has characters storypnt cannot keep")?;
        let mut lines: Vec<String> = crate::folders::read_lines(file)
            .into_iter()
            .filter(|line| line.rsplit_once('\t').is_none_or(|(owner, _)| owner != key))
            .collect();
        if let Some(folder) = folder {
            let shown = folder
                .to_str()
                .filter(|shown| !shown.contains(['\t', '\n', '\r']))
                .ok_or("that folder's name has characters storypnt cannot keep")?;
            lines.push(format!("{key}\t{shown}"));
        }
        crate::folders::write_lines(file, &lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_cleaned_to_letters_digits_and_hyphens() {
        assert_eq!(clean("Ada's Letter"), "adas-letter");
        assert_eq!(clean("../../etc/passwd"), "etc-passwd");
        assert_eq!(clean("C:\\Windows\\System32"), "c-windows-system32");
        assert_eq!(clean("Café — au lait!"), "caf-au-lait");
        assert_eq!(clean("…"), "scene");
        assert_eq!(clean(&"long ".repeat(20)).len(), 39);
    }

    #[test]
    fn only_names_storypnt_makes_are_its_own() {
        assert!(is_ours("03.02-the-seal.md"));
        assert!(!is_ours("../03.02-the-seal.md"));
        assert!(!is_ours("notes/03.02.md"));
        assert!(!is_ours(".storypnt-copy"));
        assert!(!is_ours("03.02-the-seal.txt"));
        assert!(!is_ours("a..md"));
    }

    #[test]
    fn a_record_line_reads_back_as_it_was_written() {
        let line = "s1\t-\tv2\tabc\tgone\t01.02-old.md\t02.01-new.md";
        let entry = entry_of(line).unwrap();
        assert_eq!(entry.scene, Some(Id::new("s1")));
        assert_eq!(entry.event, None);
        assert_eq!(entry.version, Some(Id::new("v2")));
        assert!(entry.gone);
        assert_eq!(entry.was.as_deref(), Some("01.02-old.md"));
        assert_eq!(entry.file, "02.01-new.md");
        // A name storypnt would not make is not taken from the record.
        assert!(entry_of("s1\t-\t-\tabc\tin\t-\t../escape.md").is_none());
        assert_eq!(entry_of("s1\t-\t-\tabc\tin\t../x.md\t01.01-a.md").unwrap().was, None);
    }
}
