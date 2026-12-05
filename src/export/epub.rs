//! The book as an EPUB 3 ebook (OUT-002): reflowable, with a cover, a
//! list of contents, the publishing details from the story's sheet
//! (OUT-005), the accessibility metadata a reader's software reads, and
//! the content notes where the author asks for them (OUT-011). It is made
//! for the store the author names where stores' rules conflict (OUT-009),
//! and checked as epubcheck would check it before it is zipped (OUT-010).
//!
//! Each part and each chapter is a file of its own, which every reader
//! takes as a new page. The style sheet sets as little as it can, so each
//! reader's own font, size, margins and colours hold, as Kindle requires.
//! An NCX is kept beside the EPUB 3 contents for readers that know only
//! EPUB 2. The same draft makes the same file, byte for byte: every date
//! in it is the draft's.

mod check;
mod pages;

pub use check::problems;

use super::cover::{self, Image};
use super::details::{NotesAt, isbn_checks, isbn_digits};
use super::{Manuscript, xml};
use crate::dates::Civil;
use pages::{Level, Page};

/// How storypnt marks an EPUB as its own: first in the package's
/// metadata, which is near the start of the file, where an export looks to
/// tell its own earlier book from a file of the author's.
pub const MARK: &str = "<meta name=\"generator\" content=\"storypnt\"/>";

/// The folder in the archive that holds the book.
const ROOT: &str = "EPUB";

/// The store an ebook is made for, where stores disagree. (OUT-009)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Store {
    /// Any reader, and every store but Amazon's: the cover is carried on
    /// a page of its own as well as in the package, as Kobo wants it, and
    /// French spacing is kept.
    Any,
    /// Kindle Direct Publishing: the cover is carried in the package
    /// alone, since a page of it as well may show it twice; with no cover
    /// image there is none, since KDP adds the cover the author uploads;
    /// and only the spaces Kindle supports are used.
    Kindle,
}

/// An ebook, and what the author should be told about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Epub {
    pub bytes: Vec<u8>,
    pub said: Vec<String>,
}

/// The book as an EPUB for `store`, with `cover` as its cover if the
/// author has one. An error means storypnt made a book that is not right,
/// and nothing should be written.
pub fn epub(book: &Manuscript, store: Store, cover: Option<&Image>) -> Result<Epub, String> {
    let set = book.typeset();
    let mut said = Vec::new();
    let lang = match &set.lang {
        Some(lang) => lang.clone(),
        None => {
            said.push(
                "the story's spelling names no language storypnt knows, so the ebook's language is given as \
                 und, undetermined; a store wants it, so set the spelling on the story sheet, as en-GB"
                    .to_string(),
            );
            "und".to_string()
        }
    };
    let identifier = match &set.details.isbn_ebook {
        Some(isbn) if isbn_checks(isbn) => format!("urn:isbn:{}", isbn_digits(isbn)),
        Some(isbn) => {
            said.push(format!(
                "the ebook ISBN on the publishing sheet, {isbn}, does not check, so the ebook is known by a UUID instead"
            ));
            format!("urn:uuid:{}", book.uuid)
        }
        None => format!("urn:uuid:{}", book.uuid),
    };
    let image = match (cover, store) {
        (Some(image), _) => Some(image.clone()),
        (None, Store::Any) => Some(cover::plain(&set.title, set.details.author.as_deref())),
        (None, Store::Kindle) => None,
    };
    let image = image.map(|image| (format!("images/cover.{}", image.kind.ending()), image));

    let mut pages = Vec::new();
    if let (Some((file, _)), Store::Any) = (&image, store) {
        pages.push(pages::cover(file, &set.title));
    }
    pages.push(pages::title(&set));
    let notes_at = if set.notes.is_empty() {
        NotesAt::Nowhere
    } else {
        set.details.notes_at
    };
    pages.extend(pages::notices(&set, notes_at == NotesAt::Back));
    if let Some(dedication) = &set.details.dedication {
        pages.push(pages::dedication(dedication));
    }
    // The contents go here, after the front matter, as Kindle wants them.
    let contents_at = pages.len();
    let (text, chapters) = pages::text(&set);
    if notes_at == NotesAt::Front {
        pages.push(pages::notes(&set.notes, &chapters, "frontmatter"));
    }
    pages.extend(text);
    if let Some(acknowledgements) = &set.details.acknowledgements {
        pages.push(pages::matter(
            "acknowledgements",
            "Acknowledgements",
            Some("acknowledgments"),
            acknowledgements,
        ));
    }
    if let Some(about) = &set.details.about {
        pages.push(pages::matter("about", "About the author", None, about));
    }
    if notes_at == NotesAt::Back {
        pages.push(pages::notes(&set.notes, &chapters, "backmatter"));
    }
    // A book with nothing to list lists its title page, since a list of
    // contents must list something.
    if pages.iter().all(|page| page.level == Level::None)
        && let Some(title) = pages.iter_mut().find(|page| page.id == "titlepage")
    {
        title.level = Level::Top;
    }
    // The contents are a page of the book only when there is a choice of
    // where to go: two or more parts or chapters.
    let shown = pages
        .iter()
        .filter(|page| page.matter == "bodymatter" && page.level != Level::None)
        .count()
        > 1;
    let contents = Contents { at: contents_at, shown };

    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("mimetype".to_string(), b"application/epub+zip".to_vec()),
        ("META-INF/container.xml".to_string(), CONTAINER.as_bytes().to_vec()),
    ];
    let mut text_file = |name: &str, text: String| {
        let text = match store {
            Store::Any => text,
            Store::Kindle => kindle_spaces(&text),
        };
        files.push((format!("{ROOT}/{name}"), text.into_bytes()));
    };
    let image_ref = image.as_ref().map(|(file, image)| (file.as_str(), image));
    text_file(
        "package.opf",
        package(&set, &identifier, &lang, &pages, contents, image_ref, book.made),
    );
    text_file("nav.xhtml", navigation(&lang, &pages, contents));
    text_file("toc.ncx", ncx(&set.title, &identifier, &lang, &pages));
    text_file("style.css", STYLE.to_string());
    for page in &pages {
        text_file(&page.file(), pages::document(&lang, page));
    }
    if let Some((file, image)) = &image {
        files.push((format!("{ROOT}/{file}"), image.bytes.clone()));
    }

    let problems = check::problems(&files);
    if !problems.is_empty() {
        return Err(format!(
            "storypnt made an EPUB that is not right, so it was not written: {}. The fault is storypnt's",
            problems.join("; ")
        ));
    }
    let entries: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    Ok(Epub {
        bytes: crate::zip::stored(&entries, book.made),
        said,
    })
}

/// Where the page of contents goes, and whether there is one.
#[derive(Clone, Copy)]
struct Contents {
    /// Its place among the pages.
    at: usize,
    shown: bool,
}

const CONTAINER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">
<rootfiles>
<rootfile full-path=\"EPUB/package.opf\" media-type=\"application/oebps-package+xml\"/>
</rootfiles>
</container>
";

/// The style sheet. Body text is given no font, size, line height,
/// colour or side margin, so the reader's own hold: Kindle refuses a book
/// that forces them. Every rule is on a class or a heading, never on a
/// bare `div` or `span`, which Kobo puts in a book itself.
const STYLE: &str =
    "h1, h2, h3 { text-align: center; font-weight: normal; margin: 2em 0 1.5em 0; page-break-after: avoid; }
h1.title { margin-top: 4em; }
p { margin: 0; text-indent: 1.2em; }
p.open { text-indent: 0; }
.titlepage p, .copyright p, .dedication p { text-align: center; text-indent: 0; }
p.subtitle { margin-bottom: 2em; }
p.author { margin-top: 1em; }
p.publisher { margin-top: 4em; }
.copyright p { margin-top: 1em; }
.dedication { margin-top: 4em; }
p.dedication { font-style: italic; }
blockquote { margin: 1em 5%; }
blockquote p { text-indent: 0; margin-bottom: 0.5em; }
p.verse { text-indent: 0; text-align: left; margin: 1em 5%; }
hr.break { border: 0; border-top: 1px solid; margin: 1.5em 40%; }
.cover { text-align: center; }
img.cover { max-width: 100%; max-height: 100%; }
ul.notes li { margin-bottom: 0.5em; }
nav ol { list-style-type: none; }
";

/// What a screen reader's user is told the book is like.
const SUMMARY: &str = "Text alone, read in the order the story is told, with a heading for each part and \
                       chapter and a list of contents. Nothing in it moves, flashes or makes a sound.";

/// The package document: the book's metadata, every file in it, and the
/// order its pages are read in.
fn package(
    set: &Manuscript,
    identifier: &str,
    lang: &str,
    pages: &[Page],
    contents: Contents,
    image: Option<(&str, &Image)>,
    made: i64,
) -> String {
    let details = &set.details;
    let mut meta = vec![
        MARK.to_string(),
        format!("<meta name=\"storypnt\" content=\"{}\"/>", xml::attribute(&set.stamp)),
        format!(
            "<dc:identifier id=\"book-id\">{}</dc:identifier>",
            xml::text(identifier)
        ),
        format!("<dc:title id=\"main-title\">{}</dc:title>", xml::text(set.title.trim())),
    ];
    if let Some(subtitle) = &details.subtitle {
        meta.push("<meta refines=\"#main-title\" property=\"title-type\">main</meta>".to_string());
        meta.push(format!("<dc:title id=\"subtitle\">{}</dc:title>", xml::text(subtitle)));
        meta.push("<meta refines=\"#subtitle\" property=\"title-type\">subtitle</meta>".to_string());
    }
    meta.push(format!("<dc:language>{}</dc:language>", xml::text(lang)));
    // The author, then each contributor, an author among them as a
    // creator and the rest as contributors, by their MARC role.
    let mut credits: Vec<(&str, Option<&str>)> = Vec::new();
    if let Some(author) = &details.author {
        credits.push((author, Some("aut")));
    }
    for contributor in &details.contributors {
        credits.push((&contributor.name, contributor.marc()));
    }
    let (mut creators, mut contributors) = (0, 0);
    for (name, role) in credits {
        let (element, id) = if role == Some("aut") {
            creators += 1;
            ("dc:creator", format!("creator-{creators}"))
        } else {
            contributors += 1;
            ("dc:contributor", format!("contributor-{contributors}"))
        };
        meta.push(format!("<{element} id=\"{id}\">{}</{element}>", xml::text(name)));
        if let Some(role) = role {
            meta.push(format!(
                "<meta refines=\"#{id}\" property=\"role\" scheme=\"marc:relators\">{role}</meta>"
            ));
        }
    }
    let mut plain = |element: &str, text: &Option<String>| {
        if let Some(text) = text {
            meta.push(format!("<{element}>{}</{element}>", xml::text(text)));
        }
    };
    plain("dc:publisher", &details.publisher);
    plain("dc:description", &details.description);
    plain("dc:rights", &details.rights);
    for subject in details.categories.iter().chain(&details.keywords) {
        meta.push(format!("<dc:subject>{}</dc:subject>", xml::text(subject)));
    }
    if let Some(series) = &details.series {
        meta.push(format!(
            "<meta property=\"belongs-to-collection\" id=\"series\">{}</meta>",
            xml::text(series)
        ));
        meta.push("<meta refines=\"#series\" property=\"collection-type\">series</meta>".to_string());
        if let Some(number) = details.series_number {
            meta.push(format!(
                "<meta refines=\"#series\" property=\"group-position\">{number}</meta>"
            ));
        }
    }
    meta.push(format!(
        "<meta property=\"dcterms:modified\">{}</meta>",
        Civil::of(made).iso()
    ));
    if image.is_some() {
        meta.push("<meta name=\"cover\" content=\"cover-image\"/>".to_string());
    }
    // How the book can be read: text, with a cover described in words if
    // it has one. (OUT-002)
    let mut modes = vec!["textual"];
    let mut features = vec![
        "structuralNavigation",
        "tableOfContents",
        "readingOrder",
        "displayTransformability",
    ];
    if image.is_some() {
        modes.push("visual");
        features.push("alternativeText");
    }
    for mode in modes {
        meta.push(format!("<meta property=\"schema:accessMode\">{mode}</meta>"));
    }
    meta.push("<meta property=\"schema:accessModeSufficient\">textual</meta>".to_string());
    for feature in features {
        meta.push(format!(
            "<meta property=\"schema:accessibilityFeature\">{feature}</meta>"
        ));
    }
    meta.push("<meta property=\"schema:accessibilityHazard\">none</meta>".to_string());
    meta.push(format!(
        "<meta property=\"schema:accessibilitySummary\">{SUMMARY}</meta>"
    ));

    let mut items = vec![
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>".to_string(),
        "<item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>".to_string(),
        "<item id=\"style\" href=\"style.css\" media-type=\"text/css\"/>".to_string(),
    ];
    if let Some((file, image)) = image {
        items.push(format!(
            "<item id=\"cover-image\" href=\"{file}\" media-type=\"{}\" properties=\"cover-image\"/>",
            image.kind.media_type()
        ));
    }
    let mut spine = Vec::new();
    for (n, page) in pages.iter().enumerate() {
        if n == contents.at && contents.shown {
            spine.push("<itemref idref=\"nav\"/>".to_string());
        }
        items.push(format!(
            "<item id=\"{}\" href=\"{}\" media-type=\"application/xhtml+xml\"/>",
            page.id,
            page.file()
        ));
        spine.push(format!("<itemref idref=\"{}\"/>", page.id));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"book-id\" \
         xml:lang=\"{}\">\n\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n{}\n</metadata>\n\
         <manifest>\n{}\n</manifest>\n\
         <spine toc=\"ncx\">\n{}\n</spine>\n</package>\n",
        xml::attribute(lang),
        meta.join("\n"),
        items.join("\n"),
        spine.join("\n")
    )
}

/// The pages listed in the contents, two levels deep: each entry at the
/// top, with the chapters under it when it is a part.
fn listed(pages: &[Page]) -> Vec<(&Page, Vec<&Page>)> {
    let mut entries: Vec<(&Page, Vec<&Page>)> = Vec::new();
    let mut in_part = false;
    for page in pages {
        match page.level {
            Level::None => {}
            Level::Under if in_part => {
                if let Some((_, under)) = entries.last_mut() {
                    under.push(page);
                }
            }
            _ => {
                in_part = page.id.starts_with("part-");
                entries.push((page, Vec::new()));
            }
        }
    }
    entries
}

/// The navigation document: the contents, and the landmarks a reader's
/// software goes to.
fn navigation(lang: &str, pages: &[Page], contents: Contents) -> String {
    let link = |page: &Page| format!("<a href=\"{}\">{}</a>", page.file(), xml::text(page.title.trim()));
    let mut toc = String::new();
    for (page, under) in listed(pages) {
        toc.push_str(&format!("<li>{}", link(page)));
        if !under.is_empty() {
            toc.push_str("\n<ol>\n");
            for page in under {
                toc.push_str(&format!("<li>{}</li>\n", link(page)));
            }
            toc.push_str("</ol>\n");
        }
        toc.push_str("</li>\n");
    }
    let landmark = |kind: &str, href: &str, label: &str| {
        format!(
            "<li><a epub:type=\"{kind}\" href=\"{href}\">{}</a></li>",
            xml::text(label.trim())
        )
    };
    let mut landmarks = Vec::new();
    for page in pages.iter().filter(|page| page.landmark == Some("cover")) {
        landmarks.push(landmark("cover", &page.file(), &page.title));
    }
    // The contents are a landmark only when they are a page of the book:
    // a link to a page out of the reading order is not allowed.
    if contents.shown {
        landmarks.push(landmark("toc", "nav.xhtml#toc", "Contents"));
    }
    for page in pages.iter().filter(|page| page.landmark == Some("bodymatter")) {
        landmarks.push(landmark("bodymatter", &page.file(), &page.title));
    }
    let mut body = format!("<nav epub:type=\"toc\" id=\"toc\">\n<h2>Contents</h2>\n<ol>\n{toc}</ol>\n</nav>\n");
    if !landmarks.is_empty() {
        body.push_str(&format!(
            "<nav epub:type=\"landmarks\" id=\"landmarks\" hidden=\"hidden\">\n<h2>Landmarks</h2>\n<ol>\n{}\n</ol>\n</nav>\n",
            landmarks.join("\n")
        ));
    }
    let page = Page {
        id: "nav".to_string(),
        title: "Contents".to_string(),
        level: Level::None,
        landmark: None,
        matter: "frontmatter",
        body,
    };
    pages::document(lang, &page)
}

/// The contents again as an NCX, for readers that know only EPUB 2.
fn ncx(title: &str, identifier: &str, lang: &str, pages: &[Page]) -> String {
    let entries = listed(pages);
    let depth = if entries.iter().any(|(_, under)| !under.is_empty()) {
        2
    } else {
        1
    };
    let mut played = 0;
    let mut point = |page: &Page| {
        played += 1;
        format!(
            "<navPoint id=\"point-{played}\" playOrder=\"{played}\"><navLabel><text>{}</text></navLabel>\
             <content src=\"{}\"/>",
            xml::text(page.title.trim()),
            page.file()
        )
    };
    let mut points = String::new();
    for (page, under) in entries {
        points.push_str(&point(page));
        points.push('\n');
        for page in under {
            points.push_str(&point(page));
            points.push_str("</navPoint>\n");
        }
        points.push_str("</navPoint>\n");
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\" xml:lang=\"{}\">\n<head>\n\
         <meta name=\"dtb:uid\" content=\"{}\"/>\n<meta name=\"dtb:depth\" content=\"{depth}\"/>\n\
         <meta name=\"dtb:totalPageCount\" content=\"0\"/>\n<meta name=\"dtb:maxPageNumber\" content=\"0\"/>\n\
         </head>\n<docTitle><text>{}</text></docTitle>\n<navMap>\n{points}</navMap>\n</ncx>\n",
        xml::attribute(lang),
        xml::attribute(identifier),
        xml::text(title.trim())
    )
}

/// Text with the spaces Kindle cannot show made ones it can: a narrow or
/// figure space, which must not break, becomes a no-break space; any
/// other space an ordinary one; and a space of no width is dropped.
/// (OUT-009)
fn kindle_spaces(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\u{202f}' | '\u{2007}' => Some('\u{a0}'),
            '\u{2000}'..='\u{200a}' | '\u{205f}' | '\u{3000}' | '\u{1680}' => Some(' '),
            '\u{200b}' | '\u{2060}' | '\u{feff}' => None,
            c => Some(c),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kindle_is_given_only_the_spaces_it_shows() {
        assert_eq!(
            kindle_spaces("«\u{202f}Oui\u{202f}» a\u{2009}b\u{200b}c\u{200a}d"),
            "«\u{a0}Oui\u{a0}» a bc d"
        );
    }
}
