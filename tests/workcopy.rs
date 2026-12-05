//! The working copy: the manuscript as Markdown files beside the story,
//! kept in step both ways. (EDIT-003, EDIT-004, SAFE-008, D-015)

mod common;

use std::path::Path;

use common::Folder;
use storypnt::model::{Id, Side};
use storypnt::policy::StoryKey;
use storypnt::tools::{AUTHOR, Story};
use storypnt::workcopy::{MANIFEST, Places, WorkingCopy};

struct Book {
    story: Story,
    folder: Folder,
}

impl Book {
    /// Two chapters: the first tells two events, the second one; the
    /// first event has prose.
    fn new() -> Book {
        let folder = Folder::new();
        let mut story = Story::create(&folder.file("tides.storypnt")).unwrap();
        let chapter = story.world().unwrap().kind_by_key("chapter").unwrap().id.clone();
        story.add_object(&chapter, "The Letter").unwrap();
        story.add_object(&chapter, "Low Water").unwrap();
        let mut book = Book { story, folder };
        let fall = book.event("The stair gives way", "The Letter");
        book.event("Oswin lies", "The Letter");
        book.event("Pell finds the ledger", "Low Water");
        book.story
            .save_prose(&fall, "The stair gave way under her.", AUTHOR, "")
            .unwrap();
        book
    }

    fn event(&mut self, summary: &str, chapter: &str) -> Id {
        let event = self.story.add_event_near(None, true, summary).unwrap();
        self.set(&event, "chapter", chapter);
        event
    }

    fn set(&mut self, object: &Id, key: &str, text: &str) {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(object).unwrap();
        let field = world.field_by_key(&kind.id, key).unwrap().id.clone();
        self.story.set_text(object, &field, Side::Both, text).unwrap();
    }

    fn called(&mut self, name: &str) -> Id {
        self.story.world().unwrap().called(name)[0].clone()
    }

    fn copy_folder(&self) -> std::path::PathBuf {
        self.folder.file("tides-manuscript")
    }

    fn prose(&mut self, name: &str) -> String {
        let id = self.called(name);
        self.story.prose(&id).unwrap().map(|(_, text)| text).unwrap_or_default()
    }

    /// The scene that holds an event's prose.
    fn scene(&mut self, name: &str) -> Id {
        let id = self.called(name);
        self.story.prose(&id).unwrap().unwrap().0.scene
    }

    /// What is in the story's folder besides the story itself.
    fn beside_the_story(&self) -> Vec<String> {
        self.folder
            .names()
            .into_iter()
            .filter(|name| !name.starts_with("tides.storypnt"))
            .collect()
    }
}

/// The names in a folder that are not storypnt's record, sorted.
fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != MANIFEST)
        .collect();
    names.sort();
    names
}

fn read(folder: &Path, name: &str) -> String {
    std::fs::read_to_string(folder.join(name)).unwrap()
}

/// Write a file as an editor would, a moment later, so its time and
/// length both say it changed.
fn save(folder: &Path, name: &str, text: &str) {
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(folder.join(name), text).unwrap();
}

#[test]
fn the_manuscript_is_put_on_disk_one_file_per_scene_in_reading_order() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    let (_copy, looked) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    assert_eq!(looked.written, 3);
    assert_eq!(
        files(&folder),
        vec![
            "01.01-the-stair-gives-way.md",
            "01.02-oswin-lies.md",
            "02.01-pell-finds-the-ledger.md"
        ]
    );
    assert_eq!(
        read(&folder, "01.01-the-stair-gives-way.md"),
        "The stair gave way under her.\n"
    );
    assert_eq!(
        read(&folder, "01.02-oswin-lies.md"),
        "",
        "a planned scene is an empty file"
    );
    assert!(folder.join(MANIFEST).exists());
    // Nothing is put anywhere but the folder.
    assert_eq!(book.beside_the_story(), vec!["tides-manuscript"]);
}

#[test]
fn a_file_saved_in_an_editor_becomes_the_authors_next_version() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    let (mut copy, _) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    save(&folder, "01.02-oswin-lies.md", "He said the Board had sent it.\n");
    let looked = copy.look(&mut book.story).unwrap();
    assert_eq!(looked.taken, vec!["01.02-oswin-lies.md"]);
    assert!(looked.changed_the_story());
    assert_eq!(book.prose("Oswin lies"), "He said the Board had sent it.");
    let lie = book.called("Oswin lies");
    let (version, _) = book.story.prose(&lie).unwrap().unwrap();
    assert_eq!(version.writer, AUTHOR);
    // The file is left as the author saved it, and a second look finds
    // nothing to do.
    assert_eq!(read(&folder, "01.02-oswin-lies.md"), "He said the Board had sent it.\n");
    assert_eq!(copy.look(&mut book.story).unwrap(), Default::default());
    // Saved again, it is another version.
    save(
        &folder,
        "01.02-oswin-lies.md",
        "He said the Board had sent it, and smiled.\n",
    );
    copy.look(&mut book.story).unwrap();
    assert_eq!(book.prose("Oswin lies"), "He said the Board had sent it, and smiled.");
    assert_eq!(book.story.scene_versions(&version.scene).unwrap().len(), 2);
}

#[test]
fn a_scene_changed_in_the_story_is_written_out_again() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    let (mut copy, _) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    let fall = book.called("The stair gives way");
    book.story
        .save_prose(&fall, "The sixth landing gave way.", AUTHOR, "")
        .unwrap();
    let looked = copy.look(&mut book.story).unwrap();
    assert_eq!(looked.written, 1);
    assert!(!looked.changed_the_story());
    assert_eq!(
        read(&folder, "01.01-the-stair-gives-way.md"),
        "The sixth landing gave way.\n"
    );
}

#[test]
fn when_both_changed_neither_is_lost_and_the_author_picks() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    let (mut copy, _) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    let fall = book.called("The stair gives way");
    book.story
        .save_prose(&fall, "The story's own change.", AUTHOR, "")
        .unwrap();
    save(&folder, "01.01-the-stair-gives-way.md", "The file's own change.\n");
    let looked = copy.look(&mut book.story).unwrap();
    assert_eq!(looked.both, vec![("01.01-the-stair-gives-way.md".to_string(), 3)]);
    assert!(looked.summary().contains("v to choose"), "{}", looked.summary());
    // The story's version stays current, and the file shows it...
    assert_eq!(book.prose("The stair gives way"), "The story's own change.");
    assert_eq!(
        read(&folder, "01.01-the-stair-gives-way.md"),
        "The story's own change.\n"
    );
    // ...and the file's text is a version too, the author's to choose.
    let scene = book.scene("The stair gives way");
    let versions = book.story.scene_versions(&scene).unwrap();
    let kept = versions.iter().find(|row| row.number == 3).unwrap();
    assert_eq!(
        book.story.version_text(&kept.id).unwrap().unwrap(),
        "The file's own change."
    );
    assert_eq!(kept.writer, AUTHOR);
}

#[test]
fn a_file_follows_its_scene_when_it_moves_and_a_change_made_while_closed_is_kept() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    {
        let (_copy, _) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    }
    // With storypnt closed, the author edits a file and the plan moves
    // the event to the other chapter.
    save(&folder, "01.02-oswin-lies.md", "Written while storypnt was closed.\n");
    let lie = book.called("Oswin lies");
    book.set(&lie, "chapter", "Low Water");
    let (_copy, looked) = WorkingCopy::open(&mut book.story, &folder).unwrap();
    assert_eq!(looked.taken, vec!["01.02-oswin-lies.md"]);
    assert_eq!(book.prose("Oswin lies"), "Written while storypnt was closed.");
    // Oswin's lie comes before Pell's find, so it leads the chapter now.
    assert_eq!(looked.renamed, 2);
    assert_eq!(
        files(&folder),
        vec![
            "01.01-the-stair-gives-way.md",
            "02.01-oswin-lies.md",
            "02.02-pell-finds-the-ledger.md"
        ]
    );
    assert_eq!(
        read(&folder, "02.01-oswin-lies.md"),
        "Written while storypnt was closed.\n"
    );
}

#[test]
fn a_save_under_the_name_a_file_had_before_it_moved_is_not_lost() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    let (mut copy, _) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    let lie = book.called("Oswin lies");
    book.set(&lie, "chapter", "Low Water");
    copy.look(&mut book.story).unwrap();
    assert!(!folder.join("01.02-oswin-lies.md").exists());
    // An editor that had the file open writes it where it was.
    save(&folder, "01.02-oswin-lies.md", "Saved in the old place.\n");
    let looked = copy.look(&mut book.story).unwrap();
    assert_eq!(looked.taken, vec!["02.01-oswin-lies.md"]);
    assert_eq!(book.prose("Oswin lies"), "Saved in the old place.");
    assert!(!folder.join("01.02-oswin-lies.md").exists());
    assert_eq!(read(&folder, "02.01-oswin-lies.md"), "Saved in the old place.\n");
}

#[test]
fn a_file_deleted_on_disk_is_made_again() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    let (mut copy, _) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    std::fs::remove_file(folder.join("01.01-the-stair-gives-way.md")).unwrap();
    let looked = copy.look(&mut book.story).unwrap();
    assert_eq!(looked.written, 1);
    assert!(!looked.changed_the_story());
    assert_eq!(
        read(&folder, "01.01-the-stair-gives-way.md"),
        "The stair gave way under her.\n"
    );
}

#[test]
fn a_scene_that_leaves_the_book_leaves_its_file_and_finds_it_again_on_undo() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    let (mut copy, _) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    let pell = book.called("Pell finds the ledger");
    book.story.delete_object(&pell).unwrap();
    let looked = copy.look(&mut book.story).unwrap();
    assert!(looked.summary().contains("left the book"), "{}", looked.summary());
    assert!(folder.join("02.01-pell-finds-the-ledger.md").exists());
    // Said once, not at every look.
    let lie = book.called("Oswin lies");
    book.story.save_prose(&lie, "Later.", AUTHOR, "").unwrap();
    assert!(copy.look(&mut book.story).unwrap().notes.is_empty());
    // Undone back to before the delete, through the prose and the scene
    // made for it: no file is lost or in the way.
    while book.story.world().unwrap().called("Pell finds the ledger").is_empty() {
        book.story.undo().unwrap().unwrap();
    }
    let looked = copy.look(&mut book.story).unwrap();
    assert!(looked.notes.is_empty(), "{:?}", looked.notes);
    assert_eq!(files(&folder).len(), 3);
    // The file is the scene's again: a save is taken in.
    save(&folder, "02.01-pell-finds-the-ledger.md", "Pell found it.\n");
    copy.look(&mut book.story).unwrap();
    assert_eq!(book.prose("Pell finds the ledger"), "Pell found it.");
}

#[test]
fn a_file_not_storypnts_is_never_written_over() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("01.02-oswin-lies.md"), "my own notes").unwrap();
    let (_copy, looked) = WorkingCopy::make(&mut book.story, &folder).unwrap();
    assert_eq!(read(&folder, "01.02-oswin-lies.md"), "my own notes");
    assert!(looked.summary().contains("in the way"), "{}", looked.summary());
    assert_eq!(book.prose("Oswin lies"), "", "nothing was taken from it");
}

/// A title is only ever part of a name inside the folder. (SAFE-008)
#[test]
fn a_title_never_reaches_outside_the_folder() {
    let mut book = Book::new();
    book.event("../../outside", "Low Water");
    let folder = book.copy_folder();
    WorkingCopy::make(&mut book.story, &folder).unwrap();
    assert!(
        files(&folder).contains(&"02.02-outside.md".to_string()),
        "{:?}",
        files(&folder)
    );
    assert_eq!(book.beside_the_story(), vec!["tides-manuscript"]);
}

#[test]
fn another_storys_working_copy_is_refused() {
    let mut book = Book::new();
    let folder = book.copy_folder();
    WorkingCopy::make(&mut book.story, &folder).unwrap();
    let mut other = Story::create(&book.folder.file("other.storypnt")).unwrap();
    let refused = WorkingCopy::make(&mut other, &folder).err().unwrap();
    assert!(refused.contains("another story"), "{refused}");
}

#[test]
fn where_a_working_copy_is_kept_is_remembered_outside_the_story() {
    let book = Book::new();
    let places = Places::at(book.folder.file("state").join("copies"));
    let key = StoryKey::of(&book.story, &book.folder.file("tides.storypnt")).unwrap();
    assert_eq!(places.folder(&key), None);
    places.set(&key, Some(&book.copy_folder())).unwrap();
    assert_eq!(places.folder(&key), Some(book.copy_folder()));
    places.set(&key, None).unwrap();
    assert_eq!(places.folder(&key), None);
}
