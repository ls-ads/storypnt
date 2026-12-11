//! Books out: one story set out in every format and compared with the
//! files in tests/export/. A change to what an export writes shows up as a
//! difference from those files, to be read and accepted on purpose: run
//! with `STORYPNT_BLESS=1` to write them afresh, then read the diff.
//! (OUT-001, TEXT-008, SAFE-008)

mod common;

use std::path::{Path, PathBuf};

use common::Folder;
use common::stair::Book;
use storypnt::export::Format;
use storypnt::tools::{AUTHOR, Exported, Files, Piece, Story, export_place, ready_to_write, write_export, write_whole};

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
        Files::Folder(_) | Files::Zip(_) => panic!("one file of text was wanted"),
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
    let exported = story.export(Format::Text, "empty", None).unwrap();
    assert_eq!(one(&exported), "empty\ndraft 1 · state 1\n");
    assert_eq!(
        exported.told(Path::new("empty-draft-1.txt"))[1],
        "no scene has prose yet, so it holds only the title"
    );
}

/// The publishing sheet goes into every format that carries such things:
/// Pandoc's metadata block in Markdown, and HTML's head. (OUT-005)
#[test]
fn the_publishing_sheet_is_carried_by_markdown_and_html() {
    let mut book = Book::new();
    book.publish();
    let markdown = one(&book.export(Format::Markdown)).to_string();
    assert!(
        markdown.contains("subtitle: \"A Novel of the Quay\"\nauthor: \"Mira Vance\"\n"),
        "{markdown}"
    );
    assert!(markdown.contains("belongs-to-collection: \"The Tide Books\"\ngroup-position: 2\n"));
    assert!(markdown.contains("keywords: [\"harbour town\", \"ledger\"]\n"));
    let html = one(&book.export(Format::Html)).to_string();
    assert!(html.contains("<meta name=\"author\" content=\"Mira Vance\">"), "{html}");
    assert!(html.contains("<meta name=\"keywords\" content=\"harbour town, ledger\">"));
    // The contact block is for a manuscript's first page alone.
    assert!(!markdown.contains("Quay Street") && !html.contains("Quay Street"));
}

/// A written scene made to tell a different event moves in the book,
/// so the book is not the earlier draft's. (TEXT-008)
#[test]
fn a_written_scene_moved_to_another_event_is_a_new_draft() {
    let mut book = Book::new();
    let first = book.export(Format::Markdown);
    let tide = book.called("The tide turns");
    let world = book.story.world().unwrap();
    let scene = world
        .objects_of_key("scene")
        .into_iter()
        .find(|scene| world.references(&scene.id, "tells").contains(&tide))
        .unwrap()
        .id
        .clone();
    book.set(&scene, "tells", "Oswin lies");
    let again = book.export(Format::Markdown);
    assert_ne!(one(&again), one(&first), "the scene did not move");
    assert_ne!(
        again.draft,
        first.draft,
        "a different book is stamped as the same draft:\n{}",
        one(&again)
    );
}

/// The text of each paragraph of `text` as typography sets it in `lang`,
/// with italics between `<` and `>`.
fn set(lang: &str, text: &str) -> Vec<String> {
    use storypnt::export::typography::{Marks, blocks};
    use storypnt::prose::{Block, parse};
    blocks(&parse(text), &Marks::of(Some(lang)))
        .iter()
        .map(|block| match block {
            Block::Paragraph(spans) => spans
                .iter()
                .map(|span| {
                    if span.emphasis {
                        format!("<{}>", span.text)
                    } else {
                        span.text.clone()
                    }
                })
                .collect(),
            other => panic!("{other:?}"),
        })
        .collect()
}

/// A quotation that opens just inside another opens with the
/// inner opening mark, not an apostrophe. (OUT-006)
#[test]
fn a_quotation_opening_just_inside_another_opens_with_the_inner_mark() {
    assert_eq!(
        set("en-GB", "\"'Bram' is my name,\" he said."),
        ["“‘Bram’ is my name,” he said."]
    );
    assert_eq!(set("de", "\"'Komm', sagte sie.\""), ["„‚Komm‘, sagte sie.“"]);
}

/// Speech that starts in italics, or with an ellipsis, is opened by a
/// single quotation mark as by a double one. (OUT-006)
#[test]
fn single_quotes_open_before_italics_and_an_ellipsis() {
    assert_eq!(set("en-GB", "'*Run!*' she said."), ["‘<Run!>’ she said."]);
    assert_eq!(set("en-GB", "'...and then,' she said."), ["‘…and then,’ she said."]);
    // As double quotes already do.
    assert_eq!(set("en-US", "\"*Run!*\" she said."), ["“<Run!>” she said."]);
    assert_eq!(set("en-US", "\"...and then,\" she said."), ["“…and then,” she said."]);
}

/// "UK" and "US", as an author writes them in `spelling` for
/// English (UK) and English (US), are not read as the tags of other
/// languages. (OUT-005, OUT-006)
#[test]
fn a_spelling_of_uk_or_us_is_english() {
    assert!(storypnt::language::is_english(Some("US")), "US is not read as English");
    assert!(storypnt::language::is_english(Some("UK")), "UK is not read as English");
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "spelling", "UK");
    let html = one(&book.export(Format::Html)).to_string();
    assert!(html.contains("<html lang=\"en-GB\">"), "{}", &html[..120]);
}

/// One chapter, or one part, exported alone: the same draft as the whole
/// book, with every other scene left out, in a file named for the piece's
/// place in the book rather than its title. (OUT-001, SAFE-008)
#[test]
fn one_chapter_or_one_part_is_exported_alone() {
    let mut book = Book::new();
    let story = book.path();
    let chapter = book
        .story
        .export_piece(
            Format::Markdown,
            "stair",
            Some(&story),
            Some(&Piece::Chapter("The Letter".into())),
        )
        .unwrap();
    let text = one(&chapter);
    assert!(text.contains("gave way") && text.contains("Oswin"), "{text}");
    assert!(!text.contains("town forgets") && !text.contains("fathom"), "{text}");
    assert_eq!(chapter.draft, 1);
    assert_eq!(chapter.unwritten, 0);
    let place = export_place(&story, None, &chapter);
    assert_eq!(place, book.folder.file("stair-draft-1-chapter-1.md"));
    assert!(
        chapter.told(&place)[0].starts_with("made chapter 1 of draft 1 and wrote it as Markdown"),
        "{:?}",
        chapter.told(&place)
    );

    let part = book
        .story
        .export_piece(Format::Text, "stair", Some(&story), Some(&Piece::Part("Two".into())))
        .unwrap();
    let text = one(&part);
    assert!(text.contains("town forgets"), "{text}");
    assert!(!text.contains("gave way"), "{text}");
    // The same draft serves the whole book afterwards: a piece makes none.
    assert_eq!(part.draft, 1);
    assert!(!book.export(Format::Markdown).new_draft);

    // A chapter with no prose yet says so, and a name that is no chapter
    // stops the export.
    let empty = book
        .story
        .export_piece(
            Format::Markdown,
            "stair",
            Some(&story),
            Some(&Piece::Chapter("Low Water".into())),
        )
        .unwrap();
    assert_eq!((empty.scenes, empty.unwritten), (0, 1));
    let refused = book
        .story
        .export_piece(
            Format::Markdown,
            "stair",
            Some(&story),
            Some(&Piece::Chapter("Two".into())),
        )
        .unwrap_err();
    assert_eq!(refused, "no chapter is called Two");
}
