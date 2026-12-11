//! Manuscripts out: "The Salt Stair" as a Word manuscript to submit, read
//! back from the archive paragraph by paragraph. (OUT-003)
//!
//! With `STORYPNT_DOCXCHECK` set to a folder, the manuscripts are also
//! written there for the validator in Microsoft's Open XML SDK, which CI
//! runs on them.

mod common;

use std::path::PathBuf;

use common::stair::Book;
use storypnt::export::docx::problems;
use storypnt::export::xml::{self, Element};
use storypnt::export::{Format, packed_as};
use storypnt::tools::{Exported, Files, ready_to_write, write_export};

type Archive = Vec<(String, Vec<u8>)>;

/// The files in an exported DOCX, in the order they are zipped.
fn unzipped(exported: &Exported) -> Archive {
    match &exported.files {
        Files::Zip(bytes) => storypnt::zip::read_stored(bytes).expect("an archive storypnt wrote"),
        _ => panic!("a DOCX was wanted"),
    }
}

fn text<'a>(files: &'a Archive, name: &str) -> &'a str {
    let (_, bytes) = files
        .iter()
        .find(|(file, _)| file == name)
        .unwrap_or_else(|| panic!("there is no {name}"));
    std::str::from_utf8(bytes).unwrap()
}

fn part(files: &Archive, name: &str) -> Element {
    xml::parse(text(files, name)).unwrap()
}

/// Each paragraph of the document: its style, and its text with a tab as
/// `\t` and a line break as `\n`.
fn paragraphs(files: &Archive) -> Vec<(String, String)> {
    let document = part(files, "word/document.xml");
    document
        .find("w:p")
        .iter()
        .map(|paragraph| {
            let style = paragraph
                .find("w:pStyle")
                .first()
                .and_then(|style| style.attribute("w:val"))
                .unwrap_or_default()
                .to_string();
            let mut words = String::new();
            for element in paragraph.all() {
                match element.name.as_str() {
                    "w:t" => words.push_str(&element.text()),
                    // A tab stop among the paragraph's settings has a
                    // value; a tab in its text has none.
                    "w:tab" if element.attribute("w:val").is_none() => words.push('\t'),
                    "w:br" => words.push('\n'),
                    _ => {}
                }
            }
            (style, words)
        })
        .collect()
}

fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn a_manuscript_is_a_docx_that_passes_its_own_check_and_is_made_the_same_each_time() {
    let mut book = Book::new();
    book.publish();
    let exported = book.export(Format::Docx);
    let files = unzipped(&exported);
    assert_eq!(problems(&files), Vec::<String>::new());
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "[Content_Types].xml",
            "docProps/app.xml",
            "_rels/.rels",
            "docProps/core.xml",
            "word/document.xml",
            "word/_rels/document.xml.rels",
            "word/styles.xml",
            "word/settings.xml",
            "word/header1.xml",
        ]
    );
    let Files::Zip(bytes) = &exported.files else {
        unreachable!()
    };
    assert_eq!(packed_as(&bytes[..bytes.len().min(4096)]), Some(Format::Docx));

    // Its properties name the book, its author, what it is about, its
    // language and the draft it is.
    let core = part(&files, "docProps/core.xml");
    assert_eq!(core.find("dc:title")[0].text(), "The Salt Stair: a “novel”");
    assert_eq!(core.find("dc:creator")[0].text(), "Mira Vance");
    assert_eq!(
        core.find("dc:description")[0].text(),
        "A stair gives way, and a town learns what its ledger hides."
    );
    assert_eq!(core.find("cp:keywords")[0].text(), "harbour town; ledger");
    assert_eq!(core.find("cp:category")[0].text(), "FIC019000; Literary");
    assert_eq!(core.find("dc:language")[0].text(), "en-GB");
    let version = core.find("cp:version")[0].text();
    assert!(
        version.starts_with(&format!("draft {} · state ", exported.draft)),
        "{version}"
    );

    // The same draft makes the same file, byte for byte.
    let again = book.export(Format::Docx);
    assert_eq!(again.draft, exported.draft);
    assert_eq!(again.files, exported.files);
}

#[test]
fn a_novel_has_a_title_page_and_each_part_and_chapter_opens_a_page() {
    let mut book = Book::new();
    book.publish();
    let files = unzipped(&book.export(Format::Docx));
    assert_eq!(
        paragraphs(&files),
        owned(&[
            // The title page.
            ("Contact", "Mira Q. Vance\t76 words"),
            ("Contact", "12 Quay Street"),
            ("Contact", "mira@example.com"),
            ("Title", "The Salt Stair: a “novel”"),
            ("Byline", "by Mira Vance"),
            // The text, typeset; the chapter with no prose yet is left out.
            // Each part and chapter opens a page, its heading set low.
            ("Opening", ""),
            ("Heading1", "One: The Quay"),
            ("Opening", ""),
            ("Heading2", "The Letter"),
            (
                "BodyText",
                "The stair gave way under her, the sixth landing, the one she had always mistrusted."
            ),
            ("BodyText", "She fell # floors, give or take: 2 * 3 of them."),
            ("SceneBreak", "#"),
            ("BodyText", "When she woke, the gulls were [still] there."),
            ("SceneBreak", "#"),
            ("BlockText", "Dear Mira,"),
            ("BlockText", "The Board sends its regards & its <regrets>."),
            ("BodyText", "Oswin smiled."),
            ("Opening", ""),
            ("Heading1", "Two"),
            ("Opening", ""),
            ("Heading2", "Ledger & Lies"),
            (
                "Verse",
                "The tide comes in\n  the tide goes out\n\nand the town forgets."
            ),
            ("BodyText", "- not a list, but a dash"),
            ("BodyText", "1984. The year the ledger began."),
            ("SceneBreak", "#"),
            ("BodyText", "The tide turned at $5 a fathom, @dawn."),
            ("End", "END"),
        ])
    );
    let document = text(&files, "word/document.xml");
    assert!(
        document.contains("<w:r><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">her</w:t></w:r>"),
        "the emphasis is in italics"
    );

    // The title page is a section of its own, with no running head; the
    // text's section has it, and numbers its pages from 1.
    let document = part(&files, "word/document.xml");
    let sections = document.find("w:sectPr");
    assert_eq!(sections.len(), 2);
    assert!(sections[0].find("w:headerReference").is_empty());
    assert_eq!(sections[1].find("w:headerReference")[0].attribute("r:id"), Some("rId3"));
    assert_eq!(sections[1].find("w:pgNumType")[0].attribute("w:start"), Some("1"));
    // Each opening starts a page by its style; the first is at the top of
    // the text's first page already, and is kept from starting another.
    let breaks: Vec<Option<&str>> = document
        .find("w:p")
        .into_iter()
        .filter(|paragraph| paragraph.find("w:pStyle")[0].attribute("w:val") == Some("Opening"))
        .map(|opening| {
            opening
                .find("w:pageBreakBefore")
                .first()
                .and_then(|set| set.attribute("w:val"))
        })
        .collect();
    assert_eq!(breaks, [Some("0"), None, None, None]);
    // An opening is a third of the page high: on A4, 16838 / 3 less the
    // inch of margin above it.
    let styles = text(&files, "word/styles.xml");
    assert!(
        styles.contains("<w:spacing w:line=\"4172\" w:lineRule=\"exact\"/>"),
        "{styles}"
    );
}

#[test]
fn every_page_after_the_first_is_headed_with_the_surname_the_title_and_the_page() {
    let mut book = Book::new();
    book.publish();
    let files = unzipped(&book.export(Format::Docx));
    let header = part(&files, "word/header1.xml");
    assert_eq!(header.text().trim(), "Vance / Salt Stair / 1");
    assert_eq!(header.find("w:fldSimple")[0].attribute("w:instr"), Some(" PAGE "));

    // The type, spacing and indent the guides ask for, in the book's
    // language, on A4 for British English with an inch of margin.
    let styles = text(&files, "word/styles.xml");
    for setting in [
        "w:ascii=\"Times New Roman\"",
        "<w:sz w:val=\"24\"/>",
        "<w:color w:val=\"000000\"/>",
        "w:line=\"480\" w:lineRule=\"auto\"",
        "<w:ind w:firstLine=\"720\"/>",
        "<w:lang w:val=\"en-GB\"/>",
    ] {
        assert!(styles.contains(setting), "{setting} is not in {styles}");
    }
    let document = text(&files, "word/document.xml");
    assert!(document.contains("<w:pgSz w:w=\"11906\" w:h=\"16838\"/>"));
    assert!(document.contains("w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\""));
    // The length sits on a tab stop at the right margin.
    assert!(document.contains("<w:tab w:val=\"right\" w:pos=\"9026\"/>"));
}

#[test]
fn american_english_is_set_on_letter() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "spelling", "American English");
    let files = unzipped(&book.export(Format::Docx));
    let document = text(&files, "word/document.xml");
    assert!(document.contains("<w:pgSz w:w=\"12240\" w:h=\"15840\"/>"));
    assert!(text(&files, "word/styles.xml").contains("<w:lang w:val=\"en-US\"/>"));
}

#[test]
fn without_a_contact_block_the_first_page_gives_the_length_alone_and_the_author_is_told() {
    let mut book = Book::new();
    let exported = book.export(Format::Docx);
    let files = unzipped(&exported);
    assert_eq!(problems(&files), Vec::<String>::new());
    let paragraphs = paragraphs(&files);
    assert_eq!(
        paragraphs[..4],
        owned(&[
            ("Contact", "76 words"),
            ("Title", "The Salt Stair: a “novel”"),
            ("Opening", ""),
            ("Heading1", "One: The Quay"),
        ])
    );
    let header = part(&files, "word/header1.xml");
    assert_eq!(header.text().trim(), "Salt Stair / 1");
    let told = exported.told(&book.path());
    assert!(told[0].contains("as a DOCX manuscript to"), "{told:?}");
    assert!(told.iter().any(|line| line.contains("no contact block")), "{told:?}");
    assert!(told.iter().any(|line| line.contains("no surname")), "{told:?}");
}

#[test]
fn a_story_with_no_parts_or_chapters_is_laid_out_as_a_short_story() {
    let mut book = Book::empty();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "name", "The Gull");
    let sheet = book.sheet();
    book.set(&sheet, "name", "Jo Park");
    book.set(&sheet, "contact", "Joanna Park\njo@example.com");
    book.event(
        "The gull waits",
        None,
        Some("A gull stood on the *stair*.\n\nIt did not move."),
    );
    let exported = book.export(Format::Docx);
    let files = unzipped(&exported);
    assert_eq!(problems(&files), Vec::<String>::new());
    assert_eq!(
        paragraphs(&files),
        owned(&[
            ("Contact", "Joanna Park\t10 words"),
            ("Contact", "jo@example.com"),
            ("Title", "The Gull"),
            ("Byline", "by Jo Park"),
            // A blank line, and the text starts on the first page.
            ("Normal", ""),
            ("BodyText", "A gull stood on the stair."),
            ("BodyText", "It did not move."),
            ("End", "END"),
        ])
    );
    // One section, whose first page has no running head; the head names
    // the surname from the contact block.
    let document = part(&files, "word/document.xml");
    let sections = document.find("w:sectPr");
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].find("w:titlePg").len(), 1);
    assert_eq!(sections[0].find("w:headerReference").len(), 1);
    assert!(sections[0].find("w:pgNumType").is_empty());
    assert_eq!(part(&files, "word/header1.xml").text().trim(), "Park / Gull / 1");
    assert!(exported.said.is_empty(), "{:?}", exported.said);
}

#[test]
fn a_manuscript_is_written_over_only_by_a_manuscript_storypnt_made() {
    let mut book = Book::new();
    let place = book.folder.file("book.docx");
    write_export(&place, &book.export(Format::Docx)).unwrap();
    write_export(&place, &book.export(Format::Docx)).unwrap();
    assert!(ready_to_write(Some(&place), Format::Docx).is_ok());
    assert!(ready_to_write(Some(&place), Format::Epub).is_err());
    assert!(write_export(&place, &book.export(Format::Epub)).is_err());

    // A Word document another program made is the author's, and is left
    // alone.
    let theirs = storypnt::zip::stored(
        &[
            ("[Content_Types].xml", b"<Types/>".as_slice()),
            (
                "docProps/app.xml",
                b"<Properties><Application>Microsoft Office Word</Application></Properties>".as_slice(),
            ),
        ],
        0,
    );
    let own = book.folder.file("mine.docx");
    std::fs::write(&own, &theirs).unwrap();
    assert!(ready_to_write(Some(&own), Format::Docx).is_err());
    assert!(write_export(&own, &book.export(Format::Docx)).is_err());
    assert_eq!(std::fs::read(&own).unwrap(), theirs);
}

/// The manuscripts CI gives the Open XML SDK's validator, when it asks
/// for them: a novel on A4 and one on Letter, one with nothing on the
/// publishing sheet, a short story, and a story with nothing in it.
#[test]
fn manuscripts_are_written_for_the_validator_when_asked() {
    let Some(folder) = std::env::var_os("STORYPNT_DOCXCHECK") else {
        return;
    };
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();

    let mut published = Book::new();
    published.publish();
    write_export(&folder.join("novel.docx"), &published.export(Format::Docx)).unwrap();

    let mut american = Book::new();
    american.publish();
    let story = american.story.world().unwrap().story().unwrap().id.clone();
    american.set(&story, "spelling", "American English");
    write_export(&folder.join("american.docx"), &american.export(Format::Docx)).unwrap();

    let mut plain = Book::new();
    write_export(&folder.join("plain.docx"), &plain.export(Format::Docx)).unwrap();

    let mut short = Book::empty();
    let sheet = short.sheet();
    short.set(&sheet, "contact", "Joanna Park\njo@example.com");
    short.event("The gull waits", None, Some("A gull stood on the *stair*."));
    write_export(&folder.join("story.docx"), &short.export(Format::Docx)).unwrap();

    let mut empty = Book::empty();
    write_export(&folder.join("empty.docx"), &empty.export(Format::Docx)).unwrap();
}

/// An author who writes "US" for their spelling, as the
/// spelling field's own hint has it (English (US)), gets an American
/// manuscript: on Letter, marked as American English. (OUT-002, OUT-006)
#[test]
fn a_spelling_of_us_is_set_on_letter() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "spelling", "US");
    let files = unzipped(&book.export(Format::Docx));
    let document = text(&files, "word/document.xml");
    let size = document
        .split("<w:pgSz ")
        .nth(1)
        .and_then(|rest| rest.split("/>").next())
        .unwrap_or_default();
    let styles = text(&files, "word/styles.xml");
    let lang = styles
        .split("<w:lang ")
        .nth(1)
        .and_then(|rest| rest.split("/>").next())
        .unwrap_or_default();
    assert_eq!(
        (size, lang),
        ("w:w=\"12240\" w:h=\"15840\"", "w:val=\"en-US\""),
        "not an American manuscript"
    );
}
