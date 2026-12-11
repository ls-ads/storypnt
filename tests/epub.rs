//! Ebooks out: "The Salt Stair" as an EPUB for any store and for Kindle,
//! read back from the archive and checked piece by piece. (OUT-002,
//! OUT-005, OUT-009, OUT-010, OUT-011)
//!
//! With `STORYPNT_EPUBCHECK` set to a folder, the books are also written
//! there for epubcheck, which CI runs on them.

mod common;

use std::path::PathBuf;

use common::stair::Book;
use storypnt::export::Format;
use storypnt::export::epub::problems;
use storypnt::export::xml::{self, Element};
use storypnt::tools::{Exported, Files, export_place, ready_to_write, write_export};

/// The files in an exported EPUB, in the order they are zipped.
fn unzipped(exported: &Exported) -> Vec<(String, Vec<u8>)> {
    match &exported.files {
        Files::Zip(bytes) => storypnt::zip::read_stored(bytes).expect("an archive storypnt wrote"),
        _ => panic!("an EPUB was wanted"),
    }
}

/// The text of the file `name` in the book.
fn text<'a>(files: &'a [(String, Vec<u8>)], name: &str) -> &'a str {
    let (_, bytes) = files
        .iter()
        .find(|(file, _)| file == name)
        .unwrap_or_else(|| panic!("there is no {name}"));
    std::str::from_utf8(bytes).unwrap()
}

fn has(files: &[(String, Vec<u8>)], name: &str) -> bool {
    files.iter().any(|(file, _)| file == name)
}

fn package(files: &[(String, Vec<u8>)]) -> Element {
    xml::parse(text(files, "EPUB/package.opf")).unwrap()
}

/// The pages in the order they are read.
fn spine(package: &Element) -> Vec<String> {
    package
        .find("itemref")
        .iter()
        .map(|item| item.attribute("idref").unwrap().to_string())
        .collect()
}

/// The text of each element called `name` in the package's metadata.
fn metadata(package: &Element, name: &str) -> Vec<String> {
    package.find(name).iter().map(|element| element.text()).collect()
}

/// The text of the `meta` with `property`.
fn property(package: &Element, property: &str) -> Vec<String> {
    package
        .find("meta")
        .iter()
        .filter(|meta| meta.attribute("property") == Some(property))
        .map(|meta| meta.text())
        .collect()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn an_ebook_holds_the_book_as_it_is_set_out_and_passes_its_own_check() {
    let mut book = Book::new();
    let epub = book.export(Format::Epub);
    let files = unzipped(&epub);
    assert_eq!(problems(&files), Vec::<String>::new());
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(&names[..3], ["mimetype", "META-INF/container.xml", "EPUB/package.opf"]);

    let package = package(&files);
    // A part's page, then its chapters; Low Water has no prose, so no
    // page; the scene in no chapter is a page of its own at the end.
    assert_eq!(
        spine(&package),
        [
            "cover",
            "titlepage",
            "nav",
            "part-1",
            "chapter-01",
            "part-2",
            "chapter-02",
            "chapter-03"
        ]
    );
    assert_eq!(metadata(&package, "dc:title"), ["The Salt Stair: a “novel”"]);
    assert_eq!(metadata(&package, "dc:language"), ["en-GB"]);
    let identifier = &metadata(&package, "dc:identifier")[0];
    assert!(identifier.starts_with("urn:uuid:"), "{identifier}");
    // The same story is known by the same identifier at every export.
    assert_eq!(identifier, &metadata(&package, "dc:identifier")[0]);
    assert!(property(&package, "schema:accessibilityFeature").contains(&"tableOfContents".to_string()));
    assert_eq!(property(&package, "schema:accessibilityHazard"), ["none"]);

    // The prose, typeset and escaped, with a break between scenes.
    let letter = text(&files, "EPUB/chapter-01.xhtml");
    assert!(letter.contains("<h3>The Letter</h3>"), "{letter}");
    assert!(
        letter.contains("<p class=\"open\">The stair gave way under <em>her</em>"),
        "{letter}"
    );
    assert!(letter.contains("its regards &amp; its &lt;regrets&gt;."), "{letter}");
    assert!(letter.contains("<hr class=\"break\"/>"), "{letter}");
    let ledger = text(&files, "EPUB/chapter-02.xhtml");
    assert!(ledger.contains("<h3>Ledger &amp; Lies</h3>"), "{ledger}");

    // The contents: each part, with its chapters under it.
    let nav = xml::parse(text(&files, "EPUB/nav.xhtml")).unwrap();
    let toc = nav
        .find("nav")
        .into_iter()
        .find(|nav| nav.attribute("epub:type") == Some("toc"))
        .unwrap();
    let entries: Vec<String> = toc.find("a").iter().map(|link| link.text()).collect();
    assert_eq!(entries, ["One: The Quay", "The Letter", "Two", "Ledger & Lies"]);
    let ncx = xml::parse(text(&files, "EPUB/toc.ncx")).unwrap();
    assert_eq!(ncx.find("navPoint").len(), 4);

    // With no image of the author's, the cover is a plain one.
    assert!(has(&files, "EPUB/images/cover.svg"));
    assert!(text(&files, "EPUB/images/cover.svg").contains("The Salt Stair:"));
    let place = export_place(&book.path(), None, &epub);
    assert_eq!(place, book.folder.file("stair-draft-1.epub"));
    let told = epub.told(&place);
    assert!(
        told.contains(&"there is no cover image beside the story (stair-cover.jpg, stair-cover.jpeg, stair-cover.png), so the cover is plain".to_string()),
        "{told:?}"
    );

    // The same draft makes the same file, byte for byte.
    assert_eq!(book.export(Format::Epub).files, epub.files);
}

#[test]
fn the_publishing_sheet_goes_into_the_ebook_and_the_contact_block_does_not() {
    let mut book = Book::new();
    book.publish();
    std::fs::copy(fixture("cover.png"), book.folder.file("stair-cover.png")).unwrap();
    let epub = book.export(Format::Epub);
    let files = unzipped(&epub);
    assert_eq!(problems(&files), Vec::<String>::new());
    let package = package(&files);

    assert_eq!(metadata(&package, "dc:identifier"), ["urn:isbn:9781402894626"]);
    assert_eq!(
        metadata(&package, "dc:title"),
        ["The Salt Stair: a “novel”", "A Novel of the Quay"]
    );
    assert_eq!(metadata(&package, "dc:creator"), ["Mira Vance", "Jo Park"]);
    assert_eq!(metadata(&package, "dc:contributor"), ["Ana Ruiz", "Kit"]);
    assert!(property(&package, "role").contains(&"trl".to_string()));
    assert_eq!(property(&package, "belongs-to-collection"), ["The Tide Books"]);
    assert_eq!(property(&package, "group-position"), ["2"]);
    assert_eq!(
        metadata(&package, "dc:subject"),
        ["FIC019000", "Literary", "harbour town", "ledger"]
    );
    assert_eq!(metadata(&package, "dc:publisher"), ["Gull Press"]);
    assert_eq!(metadata(&package, "dc:rights"), ["© 2027 Mira Vance"]);

    // The author's own cover, carried both ways.
    let cover = package
        .find("item")
        .into_iter()
        .find(|item| item.attribute("properties") == Some("cover-image"))
        .unwrap();
    assert_eq!(cover.attribute("media-type"), Some("image/png"));
    assert!(has(&files, "EPUB/images/cover.png"));
    assert!(text(&files, "EPUB/cover.xhtml").contains("src=\"images/cover.png\""));
    assert!(
        epub.told(&book.path())
            .contains(&"its cover is stair-cover.png".to_string())
    );

    assert_eq!(
        spine(&package),
        [
            "cover",
            "titlepage",
            "copyright",
            "dedication",
            "nav",
            "part-1",
            "chapter-01",
            "part-2",
            "chapter-02",
            "chapter-03",
            "acknowledgements",
            "about"
        ]
    );
    let title = text(&files, "EPUB/titlepage.xhtml");
    for credit in [
        "A Novel of the Quay",
        "Mira Vance",
        "Ana Ruiz, translator",
        "Gull Press",
    ] {
        assert!(title.contains(credit), "{credit} is not on the title page:\n{title}");
    }
    let notices = text(&files, "EPUB/copyright.xhtml");
    assert!(notices.contains("© 2027 Mira Vance"), "{notices}");
    assert!(notices.contains("ISBN 978-1-4028-9462-6"), "{notices}");
    assert!(notices.contains("every line revised by me"), "{notices}");
    assert!(text(&files, "EPUB/dedication.xhtml").contains("For M.<br/>\nwho waited."));
    assert!(text(&files, "EPUB/acknowledgements.xhtml").contains("Thanks to the <em>Quay</em> writers."));

    // The address is for a manuscript's first page, never an ebook.
    for (name, bytes) in &files {
        assert!(!String::from_utf8_lossy(bytes).contains("Quay Street"), "{name}");
    }
}

#[test]
fn content_notes_go_where_the_sheet_says() {
    let mut book = Book::new();
    let fall = book.called("The stair gives way");
    let reading = book.called("The town reads the ledger");
    book.note("addiction", &reading, "only mentioned");
    book.note("addiction", &fall, "on the page");
    let sheet = book.sheet();

    book.set(&sheet, "content_notes", "at the front");
    let files = unzipped(&book.export(Format::Epub));
    assert_eq!(problems(&files), Vec::<String>::new());
    let order = spine(&package(&files));
    assert_eq!(order[2..5], ["nav", "notes", "part-1"]);
    let notes = text(&files, "EPUB/notes.xhtml");
    assert!(
        notes.contains(
            "<li>addiction (on the page): <a href=\"chapter-01.xhtml\">The Letter</a>, \
             <a href=\"chapter-02.xhtml\">Ledger &amp; Lies</a></li>"
        ),
        "{notes}"
    );

    // At the back, and the notices say so with a link.
    book.set(&sheet, "content_notes", "at the back");
    let files = unzipped(&book.export(Format::Epub));
    assert_eq!(problems(&files), Vec::<String>::new());
    let order = spine(&package(&files));
    assert_eq!(order.last().map(String::as_str), Some("notes"));
    assert_eq!(order[2], "copyright");
    assert!(text(&files, "EPUB/copyright.xhtml").contains("<a href=\"notes.xhtml\">at the back</a>"));

    book.set(&sheet, "content_notes", "not at all");
    let files = unzipped(&book.export(Format::Epub));
    assert!(!has(&files, "EPUB/notes.xhtml"));
    assert!(!has(&files, "EPUB/copyright.xhtml"));
}

#[test]
fn a_book_for_kindle_carries_its_cover_in_the_package_alone_and_only_spaces_kindle_shows() {
    let mut book = Book::new();
    let story = book.story.world().unwrap().story().unwrap().id.clone();
    book.set(&story, "spelling", "French");
    book.event("Elle parle", None, Some("\"Bonjour !\" dit-elle."));
    std::fs::copy(fixture("cover.jpg"), book.folder.file("stair-cover.jpg")).unwrap();

    let any = unzipped(&book.export(Format::Epub));
    let kindle_book = book.export(Format::Kindle);
    let kindle = unzipped(&kindle_book);
    assert_eq!(problems(&kindle), Vec::<String>::new());
    // French sets a narrow space inside its guillemets, which Kindle
    // cannot show: it is given a no-break space.
    let last = |files: &[(String, Vec<u8>)]| text(files, "EPUB/chapter-03.xhtml").to_string();
    assert!(
        last(&any).contains("«\u{202f}Bonjour\u{202f}!\u{202f}»"),
        "{}",
        last(&any)
    );
    assert!(
        last(&kindle).contains("«\u{a0}Bonjour\u{a0}!\u{a0}»"),
        "{}",
        last(&kindle)
    );
    assert!(
        !kindle
            .iter()
            .any(|(_, bytes)| String::from_utf8_lossy(bytes).contains('\u{202f}'))
    );

    // The cover is in the package, and no page shows it as well.
    let package = package(&kindle);
    assert!(!has(&kindle, "EPUB/cover.xhtml"));
    assert_eq!(spine(&package)[0], "titlepage");
    assert!(has(&kindle, "EPUB/images/cover.jpg"));
    assert!(text(&kindle, "EPUB/package.opf").contains("<meta name=\"cover\" content=\"cover-image\"/>"));
    assert_eq!(
        export_place(&book.path(), None, &kindle_book),
        book.folder
            .file(&format!("stair-draft-{}-kindle.epub", kindle_book.draft))
    );

    // With no image, a book for Kindle has no cover: KDP adds the one
    // the author uploads.
    std::fs::remove_file(book.folder.file("stair-cover.jpg")).unwrap();
    let bare = book.export(Format::Kindle);
    let files = unzipped(&bare);
    assert!(!files.iter().any(|(name, _)| name.starts_with("EPUB/images/")));
    assert!(
        bare.told(&book.path())
            .iter()
            .any(|line| line.ends_with("KDP adds the cover you upload"))
    );
    assert_eq!(problems(&files), Vec::<String>::new());
}

#[test]
fn an_ebook_is_written_over_only_by_an_ebook_storypnt_made() {
    let mut book = Book::new();
    let place = book.folder.file("book.epub");
    write_export(&place, &book.export(Format::Epub)).unwrap();
    write_export(&place, &book.export(Format::Kindle)).unwrap();
    assert!(ready_to_write(Some(&place), Format::Epub).is_ok());
    assert!(ready_to_write(Some(&place), Format::Html).is_err());
    assert!(write_export(&place, &book.export(Format::Html)).is_err());

    // An EPUB another program made is the author's, and is left alone.
    let theirs = storypnt::zip::stored(
        &[
            ("mimetype", b"application/epub+zip".as_slice()),
            ("META-INF/container.xml", b"<container/>".as_slice()),
        ],
        0,
    );
    let own = book.folder.file("mine.epub");
    std::fs::write(&own, &theirs).unwrap();
    assert!(ready_to_write(Some(&own), Format::Epub).is_err());
    assert!(write_export(&own, &book.export(Format::Epub)).is_err());
    assert_eq!(std::fs::read(&own).unwrap(), theirs);
}

#[test]
fn a_cover_that_is_not_an_image_stops_the_export_before_a_draft_is_made() {
    let mut book = Book::new();
    std::fs::write(book.folder.file("stair-cover.png"), "not a picture").unwrap();
    let path = book.path();
    let refused = book.story.export(Format::Epub, "stair", Some(&path)).unwrap_err();
    assert!(refused.contains("is not a JPEG or a PNG"), "{refused}");
    assert!(book.story.drafts().unwrap().is_empty());
    // Other formats take no cover, and do not look.
    assert!(book.story.export(Format::Html, "stair", Some(&path)).is_ok());
}

#[test]
fn a_story_with_nothing_set_still_makes_a_book_that_passes() {
    let mut book = Book::empty();
    let epub = book.export(Format::Epub);
    let files = unzipped(&epub);
    assert_eq!(problems(&files), Vec::<String>::new());
    let package = package(&files);
    assert_eq!(spine(&package), ["cover", "titlepage"]);
    assert_eq!(metadata(&package, "dc:language"), ["und"]);
    let told = epub.told(&book.path());
    assert!(told.iter().any(|line| line.contains("as en-GB")), "{told:?}");
}

type Archive = Vec<(String, Vec<u8>)>;

/// The file `name` with the first `from` in it made `to`.
fn edit(files: &mut Archive, name: &str, from: &str, to: &str) {
    let (_, bytes) = files.iter_mut().find(|(file, _)| file == name).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains(from), "{from} is not in {name}");
    *bytes = text.replacen(from, to, 1).into_bytes();
}

/// Each way a writer could break an ebook is found before it is written.
/// (OUT-010)
#[test]
fn the_check_finds_what_would_make_an_ebook_invalid() {
    let mut book = Book::new();
    let files = unzipped(&book.export(Format::Epub));
    let says = |change: &dyn Fn(&mut Archive), what: &str| {
        let mut broken = files.clone();
        change(&mut broken);
        let found = problems(&broken);
        assert!(
            found.iter().any(|problem| problem.contains(what)),
            "{what:?} is not in {found:?}"
        );
    };
    says(&|files| files.swap(0, 1), "the first file is not `mimetype`");
    says(
        &|files| files.retain(|(name, _)| name != "EPUB/chapter-02.xhtml"),
        "`EPUB/chapter-02.xhtml` is in the manifest but not in the book",
    );
    says(
        &|files| files.push(("EPUB/stray.xhtml".to_string(), b"<p/>".to_vec())),
        "`EPUB/stray.xhtml` is in the book but not in the manifest",
    );
    says(
        &|files| files.push(("EPUB/my page.xhtml".to_string(), Vec::new())),
        "is not a plain path",
    );
    says(
        &|files| edit(files, "EPUB/chapter-01.xhtml", "</em>", ""),
        "`EPUB/chapter-01.xhtml` is not well-formed XML",
    );
    says(
        &|files| edit(files, "EPUB/chapter-01.xhtml", "<h3>", "<h3 id=\"a\"><span id=\"a\"/>"),
        "the id `a` is given twice",
    );
    says(
        &|files| edit(files, "EPUB/chapter-01.xhtml", "</section>", "<script/></section>"),
        "holds a script",
    );
    says(
        &|files| edit(files, "EPUB/cover.xhtml", " alt=\"The Salt Stair: a “novel”\"", ""),
        "not described in words",
    );
    says(
        &|files| edit(files, "EPUB/nav.xhtml", "nav.xhtml#toc", "nav.xhtml#nowhere"),
        "there is no such id",
    );
    says(
        &|files| {
            edit(
                files,
                "EPUB/nav.xhtml",
                "href=\"part-1.xhtml\"",
                "href=\"chapter-03.xhtml\"",
            )
        },
        "not in reading order",
    );
    says(
        &|files| edit(files, "EPUB/package.opf", "<itemref idref=\"part-2\"/>", ""),
        "`EPUB/part-2.xhtml`, which is not in the spine",
    );
    says(
        &|files| {
            edit(
                files,
                "EPUB/package.opf",
                "media-type=\"image/svg+xml\"",
                "media-type=\"image/png\"",
            )
        },
        "does not hold the image/png it is listed as",
    );
    says(
        &|files| edit(files, "EPUB/package.opf", "<dc:language>en-GB</dc:language>", ""),
        "the book's language is not given",
    );
    says(
        &|files| {
            edit(
                files,
                "EPUB/package.opf",
                "<meta property=\"dcterms:modified\">20",
                "<meta property=\"dcterms:modified\">",
            )
        },
        "one modified date",
    );
    says(
        &|files| edit(files, "EPUB/toc.ncx", "content=\"urn:uuid:", "content=\"urn:uuid:0"),
        "another identifier",
    );
}

/// The books CI gives epubcheck, when it asks for them.
#[test]
fn ebooks_are_written_for_epubcheck_when_asked() {
    let Some(folder) = std::env::var_os("STORYPNT_EPUBCHECK") else {
        return;
    };
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();

    let mut published = Book::new();
    published.publish();
    let fall = published.called("The stair gives way");
    published.note("addiction", &fall, "on the page");
    std::fs::copy(fixture("cover.png"), published.folder.file("stair-cover.png")).unwrap();
    write_export(&folder.join("published.epub"), &published.export(Format::Epub)).unwrap();

    let mut kindle = Book::new();
    let story = kindle.story.world().unwrap().story().unwrap().id.clone();
    kindle.set(&story, "spelling", "French");
    kindle.event("Elle parle", None, Some("\"Bonjour !\" dit-elle."));
    let sheet = kindle.sheet();
    kindle.set(&sheet, "content_notes", "at the front");
    let reading = kindle.called("The town reads the ledger");
    kindle.note("addiction", &reading, "only mentioned");
    std::fs::copy(fixture("cover.jpg"), kindle.folder.file("stair-cover.jpg")).unwrap();
    write_export(&folder.join("kindle.epub"), &kindle.export(Format::Kindle)).unwrap();
    write_export(&folder.join("french.epub"), &kindle.export(Format::Epub)).unwrap();

    let mut plain = Book::new();
    write_export(&folder.join("plain.epub"), &plain.export(Format::Epub)).unwrap();
    let mut empty = Book::empty();
    write_export(&folder.join("empty.epub"), &empty.export(Format::Epub)).unwrap();
}

/// A spelling of "US" or "GB" names no language. The ebook is
/// marked as English, or else as und with the author asked to set the
/// spelling, as docs/books.md says; never with a tag that names no
/// language at all, and nothing said. (OUT-005)
#[test]
fn a_spelling_of_a_country_does_not_mark_the_ebook_with_no_language() {
    for (spelling, english) in [("US", "en-US"), ("GB", "en-GB")] {
        let mut book = Book::new();
        let story = book.story.world().unwrap().story().unwrap().id.clone();
        book.set(&story, "spelling", spelling);
        let epub = book.export(Format::Epub);
        let files = unzipped(&epub);
        let language = metadata(&package(&files), "dc:language");
        let told = epub.told(&book.path());
        let asked = told.iter().any(|line| line.contains("set the spelling"));
        assert!(
            language == [english] || (language == ["und"] && asked),
            "spelling {spelling}: the ebook's language is {language:?}, and the author was told {told:?}"
        );
    }
}
