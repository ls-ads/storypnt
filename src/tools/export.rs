//! Exporting the book (OUT-001). Every export is of a draft, so a book
//! file can always be traced to one (TEXT-008): the newest draft if it
//! holds the book as it stands, or one made for the export. The draft's
//! prose is set out by `export`, and the files are written where the
//! author says.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::Story;
use crate::compile;
use crate::export::{self, Format, Manuscript};
use crate::model::Id;

/// What an export made, before it is written anywhere.
#[derive(Clone, Debug)]
pub struct Exported {
    pub format: Format,
    /// The draft it is of.
    pub draft: i64,
    /// Whether that draft was made for this export.
    pub new_draft: bool,
    /// One file's text, or for a book by chapter each file's name and text.
    pub files: Files,
    /// The scenes set out, and those left out because they have no prose.
    pub scenes: usize,
    pub unwritten: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Files {
    One(String),
    Folder(Vec<(String, String)>),
}

impl Story {
    /// The book in `format`, from the newest draft if it holds the book as
    /// it stands and from a new one if not. `title` is used when the story
    /// has no title of its own. Writes nothing to disk.
    pub fn export(&mut self, format: Format, title: &str) -> Result<Exported, String> {
        let (draft, new_draft) = self.draft_for_export(&format!("exported as {}", format.name()))?;
        let row = self
            .drafts()?
            .into_iter()
            .find(|row| row.number == draft)
            .ok_or("the draft for the export has gone")?;
        let held: HashMap<Id, Id> = self.store.draft_scenes(draft)?.into_iter().collect();
        let world = self.world()?;
        let mut prose = Vec::new();
        for slot in compile::Book::new(&world).scenes() {
            let text = match slot.scene.as_ref().and_then(|scene| held.get(scene)) {
                Some(version) => self.version_text(version)?,
                None => None,
            };
            prose.push(text);
        }
        let own = world
            .story()
            .and_then(|story| world.text(&story.id, "name"))
            .filter(|own| !own.trim().is_empty());
        let stamp = match row.state_version {
            0 => format!("draft {draft}"),
            state => format!("draft {draft} · state {state}"),
        };
        let book = Manuscript::new(&world, own.unwrap_or(title), &stamp, &prose);
        let files = match format {
            Format::Markdown => Files::One(export::markdown(&book)),
            Format::Chapters => Files::Folder(export::markdown_chapters(&book)),
            Format::Text => Files::One(export::text(&book)),
            Format::Html => Files::One(export::html(&book)),
        };
        Ok(Exported {
            format,
            draft,
            new_draft,
            files,
            scenes: book.scenes(),
            unwritten: book.unwritten,
        })
    }
}

impl Exported {
    /// What the export did, in a line or two, once written at `place`.
    pub fn told(&self, place: &Path) -> Vec<String> {
        let made = if self.new_draft {
            format!("made draft {} and wrote it", self.draft)
        } else {
            format!("wrote draft {}", self.draft)
        };
        let mut said = format!("{made} as {} to {}", self.format.name(), place.display());
        if let Files::Folder(files) = &self.files {
            let s = if files.len() == 1 { "" } else { "s" };
            said.push_str(&format!(" ({} file{s})", files.len()));
        }
        let mut lines = vec![said];
        match (self.scenes, self.unwritten) {
            (0, _) => lines.push("no scene has prose yet, so it holds only the title".to_string()),
            (_, 0) => {}
            (_, 1) => lines.push("1 scene with no prose yet is left out".to_string()),
            (_, many) => lines.push(format!("{many} scenes with no prose yet are left out")),
        }
        lines
    }
}

/// Where an export goes: the place the author named, or inside it when it
/// is a folder and the export is one file. With none named, beside the
/// story, named for it and the draft (`tides-draft-3.md`), so that each
/// draft's file stands beside the last one's rather than over it.
pub fn export_place(story: &Path, named: Option<&Path>, exported: &Exported) -> PathBuf {
    let stem = story.file_stem().map_or("story".into(), |stem| stem.to_string_lossy());
    let name = match exported.format.ending() {
        Some(ending) => format!("{stem}-draft-{}.{ending}", exported.draft),
        None => format!("{stem}-draft-{}", exported.draft),
    };
    match named {
        Some(folder) if folder.is_dir() && exported.format != Format::Chapters => folder.join(name),
        Some(place) => place.to_path_buf(),
        None => story.with_file_name(name),
    }
}

/// Write `text` as the file at `path`, whole: it is written beside its
/// place and moved in, so no reader sees half of it. A file already there
/// is written over only when storypnt made it as the same sort of file as
/// `text` (`made_as`), so a slip of `--out`, or a file of the author's
/// that has the name an export would take, cannot cost the author a file.
pub fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    may_write(path, made_as(text))?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fresh = path.with_file_name(format!(".{name}.new"));
    std::fs::write(&fresh, text).map_err(|error| format!("cannot write {}: {error}", fresh.display()))?;
    std::fs::rename(&fresh, path).map_err(|error| {
        let _ = std::fs::remove_file(&fresh);
        format!("cannot write {}: {error}", path.display())
    })
}

/// Whether a file of the sort `made` may be written at `path`: there is
/// nothing there, or what is there is storypnt's own file of that sort.
fn may_write(path: &Path, made: Option<Made>) -> Result<(), String> {
    if path.is_dir() {
        return Err(format!("{} is a folder", path.display()));
    }
    if names_a_folder(path) {
        return Err(format!("there is no folder {}", path.display()));
    }
    if std::fs::symlink_metadata(path).is_err() {
        return Ok(());
    }
    let head = head_of(path)?;
    if head.starts_with(b"SQLite format 3\0") {
        return Err(format!(
            "{} is a database, perhaps a story; storypnt will not write over it",
            path.display()
        ));
    }
    let there = made_as(&String::from_utf8_lossy(&head));
    if there.is_none() || there != made {
        return Err(format!(
            "{} is there already and is not a file storypnt made like this one; \
             storypnt will not write over it",
            path.display()
        ));
    }
    Ok(())
}

/// The sorts of file storypnt writes outside a story.
#[derive(PartialEq)]
enum Made {
    Book(Format),
    /// A story written out as text by `storypnt dump`.
    Dump,
}

/// What storypnt made a file as, read from its start, or `None` for a
/// file it did not make.
fn made_as(head: &str) -> Option<Made> {
    if crate::dump::begins_a_dump(head) {
        return Some(Made::Dump);
    }
    export::written_as(head).map(Made::Book)
}

/// The first few thousand bytes of the file at `path`: enough to hold
/// the mark storypnt puts at the top of what it writes.
fn head_of(path: &Path) -> Result<Vec<u8>, String> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| std::io::Read::read_to_end(&mut std::io::Read::take(file, 4096), &mut head))
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Ok(head)
}

/// Whether `place` ends in a separator, as `books/` does: it names a
/// folder, and no file can be written there.
fn names_a_folder(place: &Path) -> bool {
    place
        .as_os_str()
        .to_string_lossy()
        .chars()
        .last()
        .is_some_and(std::path::is_separator)
}

/// Refuse a place the author named before anything is made for it: the
/// folder a file goes in must be there already, and a file already in its
/// place must be a book storypnt wrote in the same format. A book by
/// chapter makes its own folder.
pub fn ready_to_write(named: Option<&Path>, format: Format) -> Result<(), String> {
    let Some(place) = named else { return Ok(()) };
    if format == Format::Chapters || place.is_dir() {
        return Ok(());
    }
    if names_a_folder(place) {
        return Err(format!("there is no folder {} to write the book in", place.display()));
    }
    match place.parent() {
        Some(folder) if !folder.as_os_str().is_empty() && !folder.is_dir() => {
            Err(format!("there is no folder {} to write the book in", folder.display()))
        }
        // A file there already is checked now, so that no draft is made
        // for a book that cannot be written.
        _ => may_write(place, Some(Made::Book(format))),
    }
}

/// Write an export at `place`: the file, or for a book by chapter, a file
/// for each chapter in the folder `place`, made if it is not there. Each is
/// written beside its place and moved in, so no reader sees half of one.
/// Gives back what was written.
pub fn write_export(place: &Path, exported: &Exported) -> Result<Vec<PathBuf>, String> {
    let write = |path: &Path, text: &str| write_whole(path, text).map(|()| path.to_path_buf());
    match &exported.files {
        Files::One(text) => Ok(vec![write(place, text)?]),
        Files::Folder(files) => {
            // The names are storypnt's own, made from numbers and cleaned
            // titles, so each lands inside the folder. (SAFE-008) Every
            // file is checked before any is written, so a file of the
            // author's among them leaves the folder as it was.
            if place.is_dir() {
                for (name, text) in files {
                    may_write(&place.join(name), made_as(text))?;
                }
            }
            std::fs::create_dir_all(place).map_err(|error| format!("cannot make {}: {error}", place.display()))?;
            files
                .iter()
                .map(|(name, text)| write(&place.join(name), text))
                .collect()
        }
    }
}
