//! Exporting the book (OUT-001). Every export is of a draft, so a book
//! file can always be traced to one (TEXT-008): the newest draft if it
//! holds the book as it stands, or one made for the export. The draft's
//! prose is set out by `export`, and the files are written where the
//! author says. An ebook (OUT-002) takes its cover from the image beside
//! the story named for it, if there is one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{Story, typeset};
use crate::compile;
use crate::export::cover::Image;
use crate::export::docx;
use crate::export::epub::{self, Store};
use crate::export::{self, Format, Manuscript, typst};
use crate::model::Id;
use crate::plot;
use crate::world::World;

/// One chapter or one part of the book, to export alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Chapter(String),
    Part(String),
}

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
    /// Those left out because they go only to the author's model: for an
    /// agent's export. (13.12)
    pub kept: usize,
    /// Anything more the author should be told: where an ebook's cover
    /// came from, and what it lacks.
    pub said: Vec<String>,
    /// For one chapter or part alone, its kind and its place in the book:
    /// "chapter 3". Files are named by it, never by the chapter's own
    /// title, which is story text. (SAFE-008)
    pub piece: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Files {
    One(String),
    Folder(Vec<(String, String)>),
    /// A file that is not text: an EPUB or a DOCX, which are zip
    /// archives, or a PDF.
    Zip(Vec<u8>),
}

impl Story {
    /// The book in `format`, from the newest draft if it holds the book as
    /// it stands and from a new one if not. `title` is used when the story
    /// has no title of its own. `story`, the story's file, is where an
    /// ebook's cover is looked for beside it. Writes nothing to disk.
    pub fn export(&mut self, format: Format, title: &str, story: Option<&Path>) -> Result<Exported, String> {
        self.export_piece(format, title, story, None)
    }

    /// As `export`, but of one chapter or one part only when `piece` names
    /// one: the same draft, with every other scene left out.
    pub fn export_piece(
        &mut self,
        format: Format,
        title: &str,
        story: Option<&Path>,
        piece: Option<&Piece>,
    ) -> Result<Exported, String> {
        self.export_leaving_out(format, title, story, piece, &[])
    }

    /// As `export_piece`, with the scenes at the places `kept` names left
    /// out of the book as though they did not stand in it: an agent's
    /// export, of a book whose scenes go to the author's model alone.
    /// (13.12)
    pub fn export_leaving_out(
        &mut self,
        format: Format,
        title: &str,
        story: Option<&Path>,
        piece: Option<&Piece>,
        kept: &[usize],
    ) -> Result<Exported, String> {
        // The piece is found first, so a name that means nothing stops the
        // export before a draft is made for it.
        let chosen = match piece {
            Some(piece) => Some(chosen_piece(&*self.world()?, piece)?),
            None => None,
        };
        // The cover is read first, so an image that cannot be used stops
        // the export before a draft is made for it.
        let cover = match story {
            Some(story) if format.is_ebook() => cover_beside(story)?,
            _ => None,
        };
        // So is a PDF with no typst to make it.
        if let Format::Pdf(_) = format {
            typeset::ready()?;
        }
        let (draft, new_draft) = self.draft_for_export(&format!("exported as {}", format.name()))?;
        let row = self
            .drafts()?
            .into_iter()
            .find(|row| row.number == draft)
            .ok_or("the draft for the export has gone")?;
        let held: HashMap<Id, Id> = self.store.draft_scenes(draft)?.into_iter().collect();
        let world = self.world()?;
        let mut prose = Vec::new();
        let mut unwritten = 0;
        let mut left_out = 0;
        for (at, slot) in compile::Book::new(&world).scenes().iter().enumerate() {
            let wanted = chosen.as_ref().is_none_or(|(id, _)| {
                slot.chapter.as_ref() == Some(id)
                    || slot
                        .chapter
                        .as_ref()
                        .and_then(|chapter| world.reference(chapter, "part"))
                        .as_ref()
                        == Some(id)
            });
            if wanted && kept.contains(&at) {
                left_out += 1;
                prose.push(None);
                continue;
            }
            let text = match slot.scene.as_ref().and_then(|scene| held.get(scene)) {
                Some(version) if wanted => self.version_text(version)?,
                _ => None,
            };
            if wanted && text.as_deref().is_none_or(|text| text.trim().is_empty()) {
                unwritten += 1;
            }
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
        let mut book = Manuscript::new(&world, own.unwrap_or(title), &stamp, row.made, &prose);
        // Scenes outside the piece were given no prose, so the manuscript
        // counted them as unwritten; only the piece's own count.
        book.unwritten = unwritten;
        let mut said = Vec::new();
        let files = match format {
            Format::Markdown => Files::One(export::markdown(&book)),
            Format::Chapters => Files::Folder(export::markdown_chapters(&book)),
            Format::Text => Files::One(export::text(&book)),
            Format::Html => Files::One(export::html(&book)),
            Format::Epub | Format::Kindle => {
                let store = if format == Format::Kindle {
                    Store::Kindle
                } else {
                    Store::Any
                };
                let made = epub::epub(&book, store, cover.as_ref().map(|(_, image)| image))?;
                said.push(cover_told(story, cover.as_ref().map(|(name, _)| name.as_str()), store));
                said.extend(made.said);
                Files::Zip(made.bytes)
            }
            Format::Docx => {
                let made = docx::docx(&book)?;
                said.extend(made.said);
                Files::Zip(made.bytes)
            }
            Format::Typst(trim) => {
                said.push("typst compile --ignore-system-fonts makes the PDF from it".to_string());
                Files::One(typst::source(&book, trim))
            }
            Format::Pdf(trim) => {
                said.extend(typeset::told(trim.said()));
                Files::Zip(typeset::pdf(&typst::source(&book, trim), book.made)?)
            }
        };
        Ok(Exported {
            format,
            draft,
            new_draft,
            files,
            scenes: book.scenes(),
            unwritten: book.unwritten,
            kept: left_out,
            said,
            piece: chosen.map(|(_, said)| said),
        })
    }
}

/// The files an ebook's cover is looked for in: beside the story, named
/// for it, `tides-cover.jpg` or `tides-cover.png` beside `tides.storypnt`.
/// The names are made from the story's own file name and never from text
/// in the story. (SAFE-008)
pub fn cover_files(story: &Path) -> Vec<PathBuf> {
    let stem = story.file_stem().map_or("story".into(), |stem| stem.to_string_lossy());
    ["jpg", "jpeg", "png", "JPG", "JPEG", "PNG"]
        .iter()
        .map(|ending| story.with_file_name(format!("{stem}-cover.{ending}")))
        .collect()
}

/// The cover beside `story`, with its file's name, if there is one. An
/// image there that is not a JPEG or a PNG is an error, not passed over:
/// the author meant it for the cover.
fn cover_beside(story: &Path) -> Result<Option<(String, Image)>, String> {
    for path in cover_files(story) {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let name = path
                    .file_name()
                    .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                return match Image::read(bytes) {
                    Some(image) => Ok(Some((name, image))),
                    None => Err(format!(
                        "{} is not a JPEG or a PNG, so it cannot be the cover",
                        path.display()
                    )),
                };
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        }
    }
    Ok(None)
}

/// What the author is told of an ebook's cover.
fn cover_told(story: Option<&Path>, cover: Option<&str>, store: Store) -> String {
    let looked = story.map(|story| {
        let names: Vec<String> = cover_files(story)
            .iter()
            .take(3)
            .filter_map(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
            .collect();
        format!(" ({})", names.join(", "))
    });
    let looked = looked.unwrap_or_default();
    match (cover, store) {
        (Some(name), _) => format!("its cover is {name}"),
        (None, Store::Any) => format!("there is no cover image beside the story{looked}, so the cover is plain"),
        (None, Store::Kindle) => {
            format!("there is no cover image beside the story{looked}, so it has none: KDP adds the cover you upload")
        }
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
        let what = match &self.piece {
            Some(piece) => format!("{piece} of draft {}", self.draft),
            None => format!("draft {}", self.draft),
        };
        let made = made.replacen(&format!("draft {}", self.draft), &what, 1);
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
        match self.kept {
            0 => {}
            1 => lines.push("1 scene that goes only to the author's model is left out".to_string()),
            many => lines.push(format!("{many} scenes that go only to the author's model are left out")),
        }
        lines.extend(self.said.iter().cloned());
        lines
    }
}

/// Where an export goes: the place the author named, or inside it when it
/// is a folder and the export is one file. With none named, beside the
/// story, named for it and the draft (`tides-draft-3.md`), so that each
/// draft's file stands beside the last one's rather than over it. A book
/// for Kindle is named so as well (`tides-draft-3-kindle.epub`), so it
/// stands beside the EPUB for every other store.
pub fn export_place(story: &Path, named: Option<&Path>, exported: &Exported) -> PathBuf {
    let stem = story.file_stem().map_or("story".into(), |stem| stem.to_string_lossy());
    let store = if exported.format == Format::Kindle {
        "-kindle"
    } else {
        ""
    };
    let piece = exported
        .piece
        .as_deref()
        .map_or_else(String::new, |piece| format!("-{}", piece.replace(' ', "-")));
    let name = match exported.format.ending() {
        Some(ending) => format!("{stem}-draft-{}{piece}{store}.{ending}", exported.draft),
        None => format!("{stem}-draft-{}{piece}", exported.draft),
    };
    match named {
        Some(folder) if folder.is_dir() && exported.format != Format::Chapters => folder.join(name),
        Some(place) => place.to_path_buf(),
        None => story.with_file_name(name),
    }
}

/// Write `bytes` as the file at `path`, whole: it is written beside its
/// place and moved in, so no reader sees half of it. A file already there
/// is written over only when storypnt made it as the same sort of file as
/// `bytes` (`made_as`), so a slip of `--out`, or a file of the author's
/// that has the name an export would take, cannot cost the author a file.
pub fn write_whole(path: &Path, bytes: impl AsRef<[u8]>) -> Result<(), String> {
    let bytes = bytes.as_ref();
    may_write(path, made_as(bytes))?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fresh = path.with_file_name(format!(".{name}.new"));
    std::fs::write(&fresh, bytes).map_err(|error| format!("cannot write {}: {error}", fresh.display()))?;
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
    let there = made_as(&head);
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
fn made_as(head: &[u8]) -> Option<Made> {
    if let Some(format) = export::packed_as(head) {
        return Some(Made::Book(format));
    }
    let head = String::from_utf8_lossy(&head[..head.len().min(4096)]);
    if crate::dump::begins_a_dump(&head) {
        return Some(Made::Dump);
    }
    export::written_as(&head).map(Made::Book)
}

/// The first few thousand bytes of the file at `path`: enough to hold
/// the mark storypnt puts at the top of what it writes.
fn head_of(path: &Path) -> Result<Vec<u8>, String> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| std::io::Read::read_to_end(&mut std::io::Read::take(file, 4096), &mut head))
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    // A PDF's mark may be anywhere in it, so a PDF is read whole: a book's
    // is a few megabytes at most.
    if head.starts_with(b"%PDF-") {
        return std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()));
    }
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
        _ => may_write(place, Some(Made::Book(format.read_back_as()))),
    }
}

/// Write an export at `place`: the file, or for a book by chapter, a file
/// for each chapter in the folder `place`, made if it is not there. Each is
/// written beside its place and moved in, so no reader sees half of one.
/// Gives back what was written.
pub fn write_export(place: &Path, exported: &Exported) -> Result<Vec<PathBuf>, String> {
    let write = |path: &Path, bytes: &[u8]| write_whole(path, bytes).map(|()| path.to_path_buf());
    match &exported.files {
        Files::One(text) => Ok(vec![write(place, text.as_bytes())?]),
        Files::Zip(bytes) => Ok(vec![write(place, bytes)?]),
        Files::Folder(files) => {
            // The names are storypnt's own, made from numbers and cleaned
            // titles, so each lands inside the folder. (SAFE-008) Every
            // file is checked before any is written, so a file of the
            // author's among them leaves the folder as it was.
            if place.is_dir() {
                for (name, text) in files {
                    may_write(&place.join(name), made_as(text.as_bytes()))?;
                }
            }
            std::fs::create_dir_all(place).map_err(|error| format!("cannot make {}: {error}", place.display()))?;
            files
                .iter()
                .map(|(name, text)| write(&place.join(name), text.as_bytes()))
                .collect()
        }
    }
}

/// The chapter or part `piece` names, found by its name, its id or
/// `kind:name`, and how it is told: "chapter 3", by its place among the
/// book's chapters.
fn chosen_piece(world: &World, piece: &Piece) -> Result<(Id, String), String> {
    let (kind, name, order) = match piece {
        Piece::Chapter(name) => ("chapter", name, plot::chapters(world)),
        Piece::Part(name) => ("part", name, plot::parts(world)),
    };
    let found: Vec<Id> = world
        .called_as(name)
        .into_iter()
        .filter(|id| world.kind_of(id).is_some_and(|found| found.key == kind))
        .collect();
    let found = match found.as_slice() {
        [one] => one.clone(),
        [] => {
            let by_id = Id::new(name.trim());
            if world.kind_of(&by_id).is_some_and(|found| found.key == kind) {
                by_id
            } else {
                return Err(format!("no {kind} is called {name}"));
            }
        }
        many => {
            return Err(format!(
                "more than one {kind} is called {name}: give its id ({})",
                world.kinds_and_ids(many)
            ));
        }
    };
    let place = order.iter().position(|id| *id == found).map_or(0, |at| at + 1);
    Ok((found, format!("{kind} {place}")))
}
