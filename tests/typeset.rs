//! The book for print: a PDF the author's own typst sets from the Typst
//! source storypnt writes. (OUT-004)
//!
//! The tests that run typst need it on PATH. CI installs a pinned release
//! on Linux and says so in STORYPNT_TYPST_TEST; anywhere else without it,
//! they do nothing.

mod common;

use common::Folder;
use common::stair::Book;
use storypnt::export::{Format, Trim};
use storypnt::tools::{Files, export_place, typeset, write_export};

/// Whether typst is here to run, failing on Linux CI, which installs it.
/// The real typst is let into the sandbox by its full path, the one
/// program of the person's a typesetting test may reach.
fn typst_here() -> bool {
    if std::env::var_os("STORYPNT_TYPST_TEST").is_some() {
        assert!(
            common::let_in("typst"),
            "STORYPNT_TYPST_TEST is set, but no typst is on PATH"
        );
        return true;
    }
    assert!(
        !(cfg!(target_os = "linux") && std::env::var_os("CI").is_some()),
        "CI on Linux should have installed typst for this test"
    );
    eprintln!("typst is not installed here: STORYPNT_TYPST_TEST is not set");
    false
}

/// Prose written to be read as Typst, if anything let it.
const HOSTILE: &str = "#import \"@preview/evil:0.1.0\": * and #read(\"/etc/passwd\") and \
    #panic(\"stop\") and \"); #panic(\"out\") // and $x^2$ and <a> @a and `raw` and \\ and ]";

fn pdf(exported: &storypnt::tools::Exported) -> &[u8] {
    match &exported.files {
        Files::Zip(bytes) => bytes,
        _ => panic!("a PDF was wanted"),
    }
}

fn typst_folders() -> usize {
    typeset::folders_in(&std::env::temp_dir()).len()
}

#[test]
fn a_book_is_set_as_a_pdf_whatever_its_prose_says() {
    if !typst_here() {
        return;
    }
    let mut book = Book::new();
    book.event("The trap", Some("Low Water"), Some(HOSTILE));
    book.add("chapter", HOSTILE);
    let before = typst_folders();
    for trim in Trim::ALL {
        let exported = book.export(Format::Pdf(trim));
        let bytes = pdf(&exported);
        assert!(bytes.starts_with(b"%PDF-"), "{trim:?} made no PDF");
        // The font is named in the PDF as embedded, under a subset's tag.
        let holds = |mark: &[u8]| bytes.windows(mark.len()).any(|window| window == mark);
        assert!(holds(b"LibertinusSerif"), "{trim:?}: the font is not in the PDF");
        assert!(holds(b"/FontFile"), "{trim:?}: no font is embedded");
        // And it is known as storypnt's own when it is written over.
        assert_eq!(storypnt::export::packed_as(bytes), Some(Format::Pdf(Trim::USUAL)));
    }
    // Each run's folder is gone once it is over.
    assert!(typst_folders() <= before, "typst's folder was left behind");

    // A PDF storypnt made is written over; a PDF of the author's is not.
    let exported = book.export(Format::Pdf(Trim::SixByNine));
    let place = export_place(&book.path(), None, &exported);
    write_export(&place, &exported).unwrap();
    write_export(&place, &exported).unwrap();
    let theirs = book.folder.file("theirs.pdf");
    std::fs::write(&theirs, b"%PDF-1.7\n% the author's own\n").unwrap();
    assert!(write_export(&theirs, &exported).is_err());
    assert_eq!(std::fs::read(&theirs).unwrap(), b"%PDF-1.7\n% the author's own\n");
}

/// The source storypnt writes for the author to set elsewhere is the one
/// it sets itself, and typst takes it with no other file.
#[test]
fn the_typst_source_is_set_by_typst_alone() {
    if !typst_here() {
        return;
    }
    let mut book = Book::new();
    book.event("The trap", Some("Low Water"), Some(HOSTILE));
    let exported = book.export(Format::Typst(Trim::A5));
    let Files::One(source) = &exported.files else {
        panic!("one file was wanted")
    };
    assert!(!source.contains("#import \"@"));
    let folder = Folder::new();
    std::fs::write(folder.file("book.typ"), source).unwrap();
    let typst = common::fenced(common::real("typst").expect("typst is installed"))
        .arg("compile")
        .arg("--ignore-system-fonts")
        .arg("--root")
        .arg(folder.path())
        .arg(folder.file("book.typ"))
        .output()
        .unwrap();
    assert!(typst.status.success(), "{}", String::from_utf8_lossy(&typst.stderr));
    assert!(folder.file("book.pdf").exists());
}

/// Without typst, the author is told so in one sentence, with what to do
/// instead, before any draft is made.
#[test]
fn without_typst_the_author_is_told_and_nothing_is_made() {
    let folder = Folder::new();
    let path = folder.file("tides.storypnt");
    let mut story = storypnt::tools::Story::create(&path).unwrap();
    let event = story.add_event_near(None, true, "The stair gives way").unwrap();
    story
        .save_prose(&event, "The stair gave way.", storypnt::tools::AUTHOR, "")
        .unwrap();
    story.close().unwrap();
    // A PATH with nothing on it.
    let empty = folder.file("empty");
    std::fs::create_dir(&empty).unwrap();
    let out = common::storypnt()
        .current_dir(folder.path())
        .args(["export", "tides.storypnt", "--format", "pdf"])
        .env("PATH", &empty)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
    assert_eq!(said, format!("storypnt: {}\n", typeset::ABSENT));
    assert_eq!(folder.names(), vec!["empty", "tides.storypnt"]);
    // No draft was made for a book that was never written.
    let markdown = common::storypnt()
        .current_dir(folder.path())
        .args(["export", "tides.storypnt"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&markdown.stdout).starts_with("made draft 1 "),
        "{}",
        String::from_utf8_lossy(&markdown.stdout)
    );
}
