//! Books out: one story set out in every format and compared with the
//! files in tests/export/. A change to what an export writes shows up as a
//! difference from those files, to be read and accepted on purpose: run
//! with `STORYPNT_BLESS=1` to write them afresh, then read the diff.
//! (OUT-001, TEXT-008, SAFE-008)

mod common;

use std::path::{Path, PathBuf};

use common::Folder;
use storypnt::export::Format;
use storypnt::model::{Id, Side};
use storypnt::tools::{AUTHOR, Exported, Files, Story, export_place, write_export};

struct Book {
    story: Story,
    folder: Folder,
}

impl Book {
    /// "The Salt Stair": two parts and three chapters, a scene in no
    /// chapter, one with no prose yet, and prose with every mark storypnt
    /// reads and characters Markdown would take for its own.
    fn new() -> Book {
        let folder = Folder::new();
        let story = Story::create(&folder.file("stair.storypnt")).unwrap();
        let mut book = Book { story, folder };
        let story_id = book.story.world().unwrap().story().unwrap().id.clone();
        book.set(&story_id, "name", "The Salt Stair: a \"novel\"");
        book.set(&story_id, "spelling", "British English");
        book.add("part", "One: The Quay");
        book.add("part", "Two");
        for (chapter, part) in [
            ("The Letter", "One: The Quay"),
            ("Low Water", "One: The Quay"),
            ("Ledger & Lies", "Two"),
        ] {
            let chapter = book.add("chapter", chapter);
            book.set(&chapter, "part", part);
        }
        book.event(
            "The stair gives way",
            Some("The Letter"),
            Some(
                "The stair gave way under *her*, the sixth landing, the one she had\nalways mistrusted.\n\n\
                 She fell # floors, give or take: 2 * 3 of them.\n\n***\n\nWhen she woke, the gulls were [still] there.",
            ),
        );
        book.event(
            "Oswin lies",
            Some("The Letter"),
            Some("> Dear Mira,\n>\n> The Board sends its regards & its <regrets>.\n\nOswin _smiled_."),
        );
        book.event("Pell finds the ledger", Some("Low Water"), None);
        book.event(
            "The town reads the ledger",
            Some("Ledger & Lies"),
            Some(
                "| The tide comes in\n|   the tide goes out\n|\n| and the town forgets.\n\n\
                 - not a list, but a dash\n\n1984. The year the ledger began.",
            ),
        );
        book.event("The tide turns", None, Some("The tide turned at $5 a fathom, @dawn."));
        book
    }

    fn add(&mut self, kind_key: &str, name: &str) -> Id {
        let kind = self.story.world().unwrap().kind_by_key(kind_key).unwrap().id.clone();
        self.story.add_object(&kind, name).unwrap()
    }

    fn set(&mut self, object: &Id, key: &str, text: &str) {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(object).unwrap();
        let field = world.field_by_key(&kind.id, key).unwrap().id.clone();
        self.story.set_text(object, &field, Side::Both, text).unwrap();
    }

    fn event(&mut self, summary: &str, chapter: Option<&str>, prose: Option<&str>) -> Id {
        let event = self.story.add_event_near(None, true, summary).unwrap();
        if let Some(chapter) = chapter {
            self.set(&event, "chapter", chapter);
        }
        if let Some(prose) = prose {
            self.story.save_prose(&event, prose, AUTHOR, "").unwrap();
        }
        event
    }

    fn export(&mut self, format: Format) -> Exported {
        self.story.export(format, "stair").unwrap()
    }

    fn path(&self) -> PathBuf {
        self.folder.file("stair.storypnt")
    }
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/export")
        .join(name)
}

/// Compare `text` with the golden file `name`, or write it there when
/// blessing.
fn compare(name: &str, text: &str) {
    let path = golden(name);
    if std::env::var_os("STORYPNT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    // A checkout may have turned the file's line endings into CRLF.
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("{} is missing: run with STORYPNT_BLESS=1", path.display()))
        .replace("\r\n", "\n");
    assert!(
        text == expected,
        "the export differs from {}; if the change is wanted, run with STORYPNT_BLESS=1 and read the diff.\n\
         --- now ---\n{text}",
        path.display()
    );
}

fn one(exported: &Exported) -> &str {
    match &exported.files {
        Files::One(text) => text,
        Files::Folder(_) => panic!("one file was wanted"),
    }
}

#[test]
fn each_format_sets_out_the_book_as_its_file_shows() {
    let mut book = Book::new();
    compare("stair.md", one(&book.export(Format::Markdown)));
    compare("stair.txt", one(&book.export(Format::Text)));
    compare("stair.html", one(&book.export(Format::Html)));
    let chapters = book.export(Format::Chapters);
    let Files::Folder(files) = &chapters.files else {
        panic!("a folder was wanted")
    };
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        vec!["01-the-letter.md", "02-ledger-lies.md", "03-the-salt-stair-a-novel.md"],
        "Low Water has no prose, so no file"
    );
    for (name, text) in files {
        compare(&format!("chapters/{name}"), text);
    }
    assert_eq!((chapters.scenes, chapters.unwritten), (4, 1));
}

#[test]
fn every_export_is_of_a_draft_and_one_draft_serves_until_the_book_changes() {
    let mut book = Book::new();
    let first = book.export(Format::Markdown);
    assert_eq!((first.draft, first.new_draft), (1, true));
    assert!(
        one(&first).contains("storypnt: \"draft 1 · state 1\""),
        "{}",
        one(&first)
    );
    let again = book.export(Format::Html);
    assert_eq!((again.draft, again.new_draft), (1, false));
    assert_eq!(book.story.drafts().unwrap().len(), 1);
    assert_eq!(book.story.drafts().unwrap()[0].label, "exported as Markdown");

    // New prose is a new draft of the same state.
    let tide = book.story.world().unwrap().called("The tide turns")[0].clone();
    book.story.save_prose(&tide, "The tide turned.", AUTHOR, "").unwrap();
    let changed = book.export(Format::Text);
    assert_eq!((changed.draft, changed.new_draft), (2, true));
    assert!(one(&changed).starts_with("The Salt Stair: a \"novel\"\ndraft 2 · state 1\n"));
    // Exporting changes nothing in the story itself.
    assert_eq!(book.story.drafts().unwrap().len(), 2);
}

#[test]
fn a_book_goes_beside_its_story_unless_sent_elsewhere() {
    let mut book = Book::new();
    let exported = book.export(Format::Html);
    let place = export_place(&book.path(), None, &exported);
    assert_eq!(place, book.folder.file("stair-draft-1.html"));
    assert_eq!(write_export(&place, &exported).unwrap(), vec![place.clone()]);
    assert!(std::fs::read_to_string(&place).unwrap().starts_with("<!DOCTYPE html>"));

    // Named as a folder, the file goes inside it.
    let shelf = book.folder.file("shelf");
    std::fs::create_dir(&shelf).unwrap();
    assert_eq!(
        export_place(&book.path(), Some(&shelf), &exported),
        shelf.join("stair-draft-1.html")
    );

    // A book by chapter is a folder of its own, made if need be.
    let chapters = book.export(Format::Chapters);
    let place = export_place(&book.path(), None, &chapters);
    assert_eq!(place, book.folder.file("stair-draft-1"));
    let written = write_export(&place, &chapters).unwrap();
    assert_eq!(written.len(), 3);
    assert!(written.iter().all(|file| file.parent() == Some(place.as_path())));
    assert_eq!(
        chapters.told(&place),
        vec![
            format!("wrote draft 1 as Markdown by chapter to {} (3 files)", place.display()),
            "1 scene with no prose yet is left out".to_string()
        ]
    );
}

#[test]
fn a_story_with_no_prose_exports_its_title_and_says_so() {
    let folder = Folder::new();
    let mut story = Story::create(&folder.file("empty.storypnt")).unwrap();
    let exported = story.export(Format::Text, "empty").unwrap();
    assert_eq!(one(&exported), "empty\ndraft 1 · state 1\n");
    assert_eq!(
        exported.told(Path::new("empty-draft-1.txt"))[1],
        "no scene has prose yet, so it holds only the title"
    );
}
