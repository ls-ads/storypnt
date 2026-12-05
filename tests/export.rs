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
use storypnt::tools::{AUTHOR, Exported, Files, Story, export_place, ready_to_write, write_export, write_whole};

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
    // Typography is set as the book goes out: the title's quotes are curly.
    assert!(one(&changed).starts_with("The Salt Stair: a “novel”\ndraft 2 · state 1\n"));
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

/// A chapter renamed and a scene moved make a different book: it is not
/// stamped as the earlier draft and sent to that draft's place. (TEXT-008)
#[test]
fn a_book_set_out_differently_is_not_exported_as_the_same_draft() {
    let mut book = Book::new();
    let first = book.export(Format::Markdown);
    let letter = book.story.world().unwrap().called("The Letter")[0].clone();
    book.set(&letter, "name", "The First Letter");
    let tide = book.story.world().unwrap().called("The tide turns")[0].clone();
    book.set(&tide, "chapter", "The First Letter");
    let again = book.export(Format::Markdown);
    assert_ne!(one(&again), one(&first));
    assert_ne!(again.draft, first.draft);
}

/// A chapter in no part comes after the parts; its heading is not a level
/// below theirs, which puts it inside the last part.
#[test]
fn a_chapter_in_no_part_is_not_set_out_inside_the_last_part() {
    let folder = Folder::new();
    let story = Story::create(&folder.file("stair.storypnt")).unwrap();
    let mut book = Book { story, folder };
    book.add("part", "Part One");
    let letter = book.add("chapter", "The Letter");
    book.set(&letter, "part", "Part One");
    book.add("chapter", "Epilogue");
    book.event("The stair gives way", Some("The Letter"), Some("She fell."));
    book.event("Years later", Some("Epilogue"), Some("The tide turned."));
    let markdown = one(&book.export(Format::Markdown)).to_string();
    let html = one(&book.export(Format::Html)).to_string();
    assert!(!markdown.contains("\n## Epilogue\n"), "{markdown}");
    assert!(!html.contains(">Epilogue</h3>"), "{html}");
}

/// An export does not write over a file storypnt did not make: the
/// author's own `stair-draft-1.md`, or notes in a folder named for chapters.
#[test]
fn an_export_does_not_write_over_a_file_storypnt_did_not_make() {
    let mut book = Book::new();
    let notes = book.folder.file("notes");
    std::fs::create_dir(&notes).unwrap();
    let own = [book.folder.file("stair-draft-1.md"), notes.join("01-the-letter.md")];
    for file in &own {
        std::fs::write(file, "Mine.\n").unwrap();
    }
    for (format, named) in [(Format::Markdown, None), (Format::Chapters, Some(notes.as_path()))] {
        let exported = book.export(format);
        let _ = write_export(&export_place(&book.path(), named, &exported), &exported);
    }
    let kept: Vec<String> = own.iter().map(|file| std::fs::read_to_string(file).unwrap()).collect();
    assert_eq!(kept, ["Mine.\n", "Mine.\n"]);
}

/// What storypnt wrote it writes over again, in the same format: the
/// same place named twice takes the newer book. A file of another sort it
/// made is left alone too.
#[test]
fn an_export_writes_over_its_own_earlier_file_of_the_same_sort() {
    let mut book = Book::new();
    let place = book.folder.file("book.md");
    write_export(&place, &book.export(Format::Markdown)).unwrap();
    let tide = book.story.world().unwrap().called("The tide turns")[0].clone();
    book.story
        .save_prose(&tide, "The tide turned twice.", AUTHOR, "")
        .unwrap();
    let newer = book.export(Format::Markdown);
    write_export(&place, &newer).unwrap();
    assert_eq!(std::fs::read_to_string(&place).unwrap(), one(&newer));
    assert!(write_export(&place, &book.export(Format::Html)).is_err());

    for format in [Format::Text, Format::Html, Format::Chapters] {
        let exported = book.export(format);
        let place = export_place(&book.path(), None, &exported);
        write_export(&place, &exported).unwrap();
        write_export(&place, &exported).unwrap();
    }

    // A story written out as text is written over by the next one alone.
    let dump = book.folder.file("stair.storypnt.txt");
    let text = book.story.dump().unwrap();
    write_whole(&dump, &text).unwrap();
    write_whole(&dump, &text).unwrap();
    assert!(write_whole(&dump, one(&newer)).is_err());
    assert!(write_whole(&place, &text).is_err());
}

/// `--out books/`, with no folder `books`, is refused and nothing is made.
#[test]
fn a_place_named_as_a_folder_that_is_not_there_is_refused_alike_everywhere() {
    let mut book = Book::new();
    let exported = book.export(Format::Markdown);
    let named = book.folder.file("books").join(""); // ends in a separator
    let before = book.folder.names();
    let refused = ready_to_write(Some(&named), Format::Markdown).is_err()
        || write_export(&export_place(&book.path(), Some(&named), &exported), &exported).is_err();
    assert_eq!((refused, book.folder.names()), (true, before));
}

/// A file of the author's at the place named is refused before the export
/// makes a draft for a book it cannot write; storypnt's own book of the
/// same format there is not.
#[test]
fn a_named_file_of_the_authors_is_refused_before_any_draft_is_made() {
    let mut book = Book::new();
    let notes = book.folder.file("notes.md");
    std::fs::write(&notes, "Mine.\n").unwrap();
    assert!(ready_to_write(Some(&notes), Format::Markdown).is_err());
    assert!(ready_to_write(Some(&book.folder.file("new.md")), Format::Markdown).is_ok());

    let place = book.folder.file("book.md");
    write_export(&place, &book.export(Format::Markdown)).unwrap();
    assert!(ready_to_write(Some(&place), Format::Markdown).is_ok());
    assert!(ready_to_write(Some(&place), Format::Text).is_err());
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
