//! The pages of an ebook, each an XHTML file of its own: the cover, the
//! title page, the notices, the dedication, the content notes, a page for
//! each part's name and one for each chapter, and the matter at the back.
//!
//! The words storypnt puts on these pages itself ("Contents", "Content
//! notes") are English for now, whatever the book's language.

use super::super::details::BookNote;
use super::super::{Chapter, Manuscript, stanzas, xml};
use crate::prose::{self, Block, Span};

/// A page of the book.
pub(super) struct Page {
    /// Its id in the package, which names its file as well.
    pub id: String,
    /// What it is called in its own head, and in the contents.
    pub title: String,
    pub level: Level,
    /// The landmark it is, for a reader's software to go to.
    pub landmark: Option<&'static str>,
    /// Which part of the book it is in: `frontmatter`, `bodymatter` or
    /// `backmatter`.
    pub matter: &'static str,
    /// What its body holds, as XHTML.
    pub body: String,
}

/// Where a page sits in the contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Level {
    /// Not in them.
    None,
    Top,
    /// Under the part before it.
    Under,
}

impl Page {
    pub fn file(&self) -> String {
        format!("{}.xhtml", self.id)
    }

    fn new(id: &str, title: &str, matter: &'static str, body: String) -> Page {
        Page {
            id: id.to_string(),
            title: title.to_string(),
            level: Level::None,
            landmark: None,
            matter,
            body,
        }
    }
}

/// A page as its file holds it.
pub(super) fn document(lang: &str, page: &Page) -> String {
    let lang = xml::attribute(lang);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" \
         lang=\"{lang}\" xml:lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>{}</title>\n\
         <link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n\
         <body epub:type=\"{}\">\n{}</body>\n</html>\n",
        xml::text(page.title.trim()),
        page.matter,
        page.body
    )
}

/// The cover as a page of its own: the image alone, as Kobo wants it.
pub(super) fn cover(image_file: &str, title: &str) -> Page {
    let body = format!(
        "<section epub:type=\"cover\" class=\"cover\">\n<img class=\"cover\" src=\"{}\" alt=\"{}\"/>\n</section>\n",
        xml::attribute(image_file),
        xml::attribute(title.trim())
    );
    Page {
        landmark: Some("cover"),
        ..Page::new("cover", "Cover", "frontmatter", body)
    }
}

/// The title page: the title, the subtitle, who wrote it and who else is
/// credited, and the publisher.
pub(super) fn title(set: &Manuscript) -> Page {
    let details = &set.details;
    let mut body = String::from("<section epub:type=\"titlepage\" class=\"titlepage\">\n");
    body.push_str(&format!("<h1 class=\"title\">{}</h1>\n", xml::text(set.title.trim())));
    let mut line = |class: &str, text: &str| body.push_str(&format!("<p class=\"{class}\">{}</p>\n", xml::text(text)));
    if let Some(subtitle) = &details.subtitle {
        line("subtitle", subtitle);
    }
    if let Some(author) = &details.author {
        line("author", author);
    }
    for contributor in &details.contributors {
        match &contributor.role {
            Some(role) => line("contributor", &format!("{}, {role}", contributor.name)),
            None => line("contributor", &contributor.name),
        }
    }
    if let Some(publisher) = &details.publisher {
        line("publisher", publisher);
    }
    body.push_str("</section>\n");
    Page::new("titlepage", &set.title, "frontmatter", body)
}

/// The notices after the title page: the rights, the ebook's ISBN, the
/// statement of how AI was used, and, when the content notes are at the
/// back, the line that says so (OUT-011). `None` when there are none.
pub(super) fn notices(set: &Manuscript, notes_at_back: bool) -> Option<Page> {
    let details = &set.details;
    let mut body = String::new();
    if let Some(rights) = &details.rights {
        body.push_str(&typed(rights, None));
    }
    if let Some(isbn) = &details.isbn_ebook {
        body.push_str(&format!("<p>ISBN {}</p>\n", xml::text(isbn)));
    }
    if let Some(ai_use) = &details.ai_use {
        body.push_str(&typed(ai_use, None));
    }
    if notes_at_back {
        body.push_str("<p>Content notes for this book are <a href=\"notes.xhtml\">at the back</a>.</p>\n");
    }
    if body.is_empty() {
        return None;
    }
    let body = format!("<section epub:type=\"copyright-page\" class=\"copyright\">\n{body}</section>\n");
    Some(Page::new("copyright", "Copyright", "frontmatter", body))
}

pub(super) fn dedication(text: &str) -> Page {
    let body = format!(
        "<section epub:type=\"dedication\" class=\"dedication\">\n{}</section>\n",
        typed(text, Some("dedication"))
    );
    Page::new("dedication", "Dedication", "frontmatter", body)
}

/// The content notes page: a topic to a line, how far the book goes with
/// it, and a link to each chapter that has it. (OUT-011)
///
/// `chapters` holds each chapter's file and name, by its place in the
/// book; `None` for scenes in no chapter, which have no name to give.
pub(super) fn notes(notes: &[BookNote], chapters: &[Option<(String, String)>], matter: &'static str) -> Page {
    let mut body = String::from("<section class=\"notes\">\n<h2>Content notes</h2>\n<ul class=\"notes\">\n");
    for note in notes {
        let mut item = xml::text(&note.topic);
        if let Some(shown) = &note.shown {
            item.push_str(&format!(" ({})", xml::text(shown)));
        }
        let links: Vec<String> = note
            .chapters
            .iter()
            .filter_map(|&place| chapters.get(place).cloned().flatten())
            .map(|(file, name)| format!("<a href=\"{file}\">{}</a>", xml::text(&name)))
            .collect();
        if !links.is_empty() {
            item.push_str(&format!(": {}", links.join(", ")));
        }
        body.push_str(&format!("<li>{item}</li>\n"));
    }
    body.push_str("</ul>\n</section>\n");
    Page {
        level: Level::Top,
        ..Page::new("notes", "Content notes", matter, body)
    }
}

/// The book's text: a page for each part's name and one for each
/// chapter, the first of them the landmark where reading starts. With
/// them, each chapter's file and name by its place in the book, for the
/// content notes to point at.
pub(super) fn text(set: &Manuscript) -> (Vec<Page>, Vec<Option<(String, String)>>) {
    let count: usize = set.parts.iter().map(|part| part.chapters.len()).sum();
    let width = count.to_string().len().max(2);
    let mut pages = Vec::new();
    let mut chapters = Vec::new();
    let mut parts = 0;
    for part in &set.parts {
        if let Some(name) = &part.name {
            parts += 1;
            let body = format!(
                "<section epub:type=\"part\" class=\"part\">\n<h2>{}</h2>\n</section>\n",
                xml::text(name)
            );
            pages.push(Page {
                level: Level::Top,
                ..Page::new(&format!("part-{parts}"), name, "bodymatter", body)
            });
        }
        for chapter in &part.chapters {
            let id = format!("chapter-{:0width$}", chapters.len() + 1);
            let heading = if part.name.is_some() { "h3" } else { "h2" };
            let body = chapter_body(chapter, heading);
            let page = match &chapter.name {
                Some(name) => Page {
                    level: if part.name.is_some() { Level::Under } else { Level::Top },
                    ..Page::new(&id, name, "bodymatter", body)
                },
                // Scenes in no chapter are in the contents only when they
                // are the whole book, under its title.
                None => Page {
                    level: if count == 1 { Level::Top } else { Level::None },
                    ..Page::new(&id, &set.title, "bodymatter", body)
                },
            };
            chapters.push(chapter.name.clone().map(|name| (page.file(), name)));
            pages.push(page);
        }
    }
    if let Some(first) = pages.first_mut() {
        first.landmark = Some("bodymatter");
    }
    (pages, chapters)
}

/// A chapter: its name, then its scenes with a break between each.
fn chapter_body(chapter: &Chapter, heading: &str) -> String {
    let mut body = String::from("<section epub:type=\"chapter\" class=\"chapter\">\n");
    if let Some(name) = &chapter.name {
        body.push_str(&format!("<{heading}>{}</{heading}>\n", xml::text(name)));
    }
    // A paragraph that opens a chapter, or follows a break, a quotation
    // or verse, is set flush, as a book sets it.
    let mut opening = true;
    for (n, scene) in chapter.scenes.iter().enumerate() {
        if n > 0 {
            body.push_str("<hr class=\"break\"/>\n");
            opening = true;
        }
        blocks(scene, &mut opening, &mut body);
    }
    body.push_str("</section>\n");
    body
}

/// The matter at the back, acknowledgements and the like: a heading, and
/// the author's text read as prose is, so emphasis is kept.
pub(super) fn matter(id: &str, heading: &str, epub_type: Option<&str>, text: &str) -> Page {
    let typed = epub_type
        .map(|kind| format!(" epub:type=\"{kind}\""))
        .unwrap_or_default();
    let mut body = format!("<section{typed} class=\"{id}\">\n<h2>{}</h2>\n", xml::text(heading));
    let mut opening = true;
    blocks(&prose::parse(text), &mut opening, &mut body);
    body.push_str("</section>\n");
    Page {
        level: Level::Top,
        ..Page::new(id, heading, "backmatter", body)
    }
}

fn blocks(blocks: &[Block], opening: &mut bool, out: &mut String) {
    for block in blocks {
        match block {
            Block::Paragraph(spans) => {
                let class = if *opening { " class=\"open\"" } else { "" };
                out.push_str(&format!("<p{class}>{}</p>\n", spans_xhtml(spans).trim()));
                *opening = false;
            }
            Block::Quote(paragraphs) => {
                out.push_str("<blockquote>\n");
                for spans in paragraphs {
                    out.push_str(&format!("<p>{}</p>\n", spans_xhtml(spans).trim()));
                }
                out.push_str("</blockquote>\n");
                *opening = true;
            }
            // Each stanza a paragraph, its lines kept apart.
            Block::Verse(lines) => {
                for stanza in stanzas(lines) {
                    let lines: Vec<String> = stanza.iter().map(|line| verse_line(line)).collect();
                    out.push_str(&format!("<p class=\"verse\">{}</p>\n", lines.join("<br/>\n")));
                }
                *opening = true;
            }
            Block::SceneBreak => {
                out.push_str("<hr class=\"break\"/>\n");
                *opening = true;
            }
        }
    }
}

/// A line of verse, its indent kept with spaces that do not collapse.
fn verse_line(line: &[Span]) -> String {
    let text = spans_xhtml(line);
    let indent = text.len() - text.trim_start_matches(' ').len();
    format!("{}{}", "\u{a0}".repeat(indent), &text[indent..])
}

fn spans_xhtml(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| {
            let text = xml::text(&span.text);
            let inner = text.trim();
            if !span.emphasis || inner.is_empty() {
                return text;
            }
            let before = &text[..text.len() - text.trim_start().len()];
            let after = &text[text.trim_end().len()..];
            format!("{before}<em>{inner}</em>{after}")
        })
        .collect()
}

/// What the author typed on the publishing sheet, as paragraphs: a blank
/// line parts two, and a line they broke stays broken, as a dedication's
/// lines are.
fn typed(text: &str, class: Option<&str>) -> String {
    let class = class.map(|class| format!(" class=\"{class}\"")).unwrap_or_default();
    let mut paragraphs: Vec<Vec<String>> = vec![Vec::new()];
    for line in text.lines().map(str::trim) {
        match paragraphs.last_mut() {
            Some(lines) if !line.is_empty() => lines.push(xml::text(line)),
            Some(lines) if !lines.is_empty() => paragraphs.push(Vec::new()),
            _ => {}
        }
    }
    paragraphs
        .iter()
        .filter(|lines| !lines.is_empty())
        .map(|lines| format!("<p{class}>{}</p>\n", lines.join("<br/>\n")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_author_typed_keeps_its_paragraphs_and_lines() {
        assert_eq!(
            typed("For M.\nwho waited.\n\n  And for the gulls.  ", Some("dedication")),
            "<p class=\"dedication\">For M.<br/>\nwho waited.</p>\n<p class=\"dedication\">And for the gulls.</p>\n"
        );
        assert_eq!(typed("\n\n", None), "");
    }

    #[test]
    fn prose_is_set_as_xhtml_with_the_first_paragraph_flush() {
        let mut out = String::new();
        let mut opening = true;
        blocks(
            &prose::parse("She *ran* & fell.\n\nThen <slept>.\n\n***\n\n| one\n|   two"),
            &mut opening,
            &mut out,
        );
        assert_eq!(
            out,
            "<p class=\"open\">She <em>ran</em> &amp; fell.</p>\n<p>Then &lt;slept&gt;.</p>\n\
             <hr class=\"break\"/>\n<p class=\"verse\">one<br/>\n\u{a0}\u{a0}two</p>\n"
        );
    }
}
