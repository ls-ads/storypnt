//! Books out: the manuscript as one Markdown file, a Markdown file for each
//! chapter, plain text, a single HTML file (OUT-001), an EPUB ebook
//! (OUT-002), for Kindle or for any other store (OUT-009), a manuscript
//! to submit, in DOCX (OUT-003), or a PDF for print, set by the author's
//! own typst from the Typst source storypnt writes (OUT-004, D-018).
//!
//! Pure, as `compile` is: it is given the story and each scene's text, and
//! gives back the text of the files. `tools` makes the draft that every
//! export is traced to (TEXT-008) and reads its prose; the faces write the
//! files where the author says (SAFE-008).
//!
//! Every format sets the book out alike: the title, the name of each part
//! and chapter, and a chapter's scenes one after another with a scene
//! break between them. A scene's own title is the author's handle on it,
//! not part of the book, and is left out; so are scenes with no prose yet,
//! and chapters and parts with none. Prose is read as storypnt reads it
//! (TEXT-007) and written in each format's own terms, so what is markup in
//! storypnt is markup in the file, and what is not stays text.

use std::collections::HashMap;
use std::path::Path;

use crate::compile::Book;
use crate::model::Id;
use crate::names::file_title;
use crate::plot;
use crate::prose::{self, Block, Span};
use crate::world::{UNNAMED, World};

pub mod cover;
pub mod details;
pub mod docx;
pub mod epub;
pub mod typography;
pub mod typst;
pub mod xml;

use details::{BookNote, Details};
use typography::Marks;
pub use typst::Trim;

/// The formats, by the names the author gives them.
pub const FORMATS: &str = "markdown, chapters, text, html, epub, kindle, docx, pdf or typst";

/// The trim sizes a book for print is set at, named after its format as
/// `pdf:6x9`.
pub const TRIMS: &str = "5x8, 5.25x8, 5.5x8.5 (the usual), 6x9, a5 or b";

/// What the author is told of a format `name` that is none: a trim
/// misnamed is told the trims, any other name the formats.
pub fn unknown_format(name: &str) -> String {
    match name.split_once(':') {
        Some((format, trim)) if matches!(format.to_ascii_lowercase().as_str(), "pdf" | "typst" | "typ") => {
            format!("there is no trim size called {trim}: say {TRIMS}")
        }
        _ => format!("there is no format called {name}: say {FORMATS}"),
    }
}

/// Every name a format is given by, as a tool's schema lists them: each
/// format once, and a book for print at each trim size.
pub fn format_names() -> Vec<String> {
    let mut names: Vec<String> = [
        "markdown", "chapters", "text", "html", "epub", "kindle", "docx", "pdf", "typst",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect();
    for format in ["pdf", "typst"] {
        names.extend(Trim::ALL.iter().map(|trim| format!("{format}:{}", trim.key())));
    }
    names
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// One Markdown file, which Pandoc reads as storypnt does.
    Markdown,
    /// A folder with a Markdown file for each chapter.
    Chapters,
    /// Plain text, a line to a paragraph.
    Text,
    /// One HTML file, needing nothing beside it.
    Html,
    /// An EPUB ebook, for any reader and every store but Amazon's.
    Epub,
    /// An EPUB ebook as Kindle Direct Publishing takes it.
    Kindle,
    /// A manuscript in Word's DOCX format, laid out as agents and editors
    /// ask for one.
    Docx,
    /// A PDF for print at a trim size, set by the author's own typst.
    Pdf(Trim),
    /// The Typst source of that PDF, for an author without typst, or who
    /// would set it themselves.
    Typst(Trim),
}

impl Format {
    pub fn named(name: &str) -> Option<Format> {
        let name = name.to_ascii_lowercase();
        // A book for print names its trim after a colon: `pdf:6x9`.
        if let Some((format, trim)) = name.split_once(':') {
            let trim = Trim::named(trim)?;
            return match format {
                "pdf" => Some(Format::Pdf(trim)),
                "typst" | "typ" => Some(Format::Typst(trim)),
                _ => None,
            };
        }
        match name.as_str() {
            "pdf" => Some(Format::Pdf(Trim::USUAL)),
            "typst" | "typ" => Some(Format::Typst(Trim::USUAL)),
            "markdown" | "md" => Some(Format::Markdown),
            "chapters" => Some(Format::Chapters),
            "text" | "txt" => Some(Format::Text),
            "html" | "htm" => Some(Format::Html),
            "epub" => Some(Format::Epub),
            "kindle" | "kdp" => Some(Format::Kindle),
            "docx" | "word" => Some(Format::Docx),
            _ => None,
        }
    }

    /// The format a file's ending names, if any.
    pub fn of_file(path: &Path) -> Option<Format> {
        let ending = path.extension()?.to_str()?;
        match ending.to_ascii_lowercase().as_str() {
            "md" | "markdown" => Some(Format::Markdown),
            "txt" | "text" => Some(Format::Text),
            "html" | "htm" => Some(Format::Html),
            "epub" => Some(Format::Epub),
            "docx" => Some(Format::Docx),
            "pdf" => Some(Format::Pdf(Trim::USUAL)),
            "typ" => Some(Format::Typst(Trim::USUAL)),
            _ => None,
        }
    }

    /// How the format is spoken of.
    pub fn name(self) -> String {
        match self {
            Format::Markdown => "Markdown".to_string(),
            Format::Chapters => "Markdown by chapter".to_string(),
            Format::Text => "plain text".to_string(),
            Format::Html => "HTML".to_string(),
            Format::Epub => "EPUB".to_string(),
            Format::Kindle => "EPUB for Kindle".to_string(),
            Format::Docx => "a DOCX manuscript".to_string(),
            Format::Pdf(trim) => format!("a PDF for print at {}", trim.said()),
            Format::Typst(trim) => format!("Typst source for print at {}", trim.said()),
        }
    }

    /// The format a file of this one is known as when it is read back: an
    /// EPUB for Kindle is an EPUB.
    pub fn read_back_as(self) -> Format {
        match self {
            Format::Kindle => Format::Epub,
            // The trim is not read back: a book at one size may be written
            // over by the same book at another.
            Format::Pdf(_) => Format::Pdf(Trim::USUAL),
            Format::Typst(_) => Format::Typst(Trim::USUAL),
            format => format,
        }
    }

    /// The ending of the file it makes, or `None` for a folder of them.
    pub fn ending(self) -> Option<&'static str> {
        match self {
            Format::Markdown => Some("md"),
            Format::Chapters => None,
            Format::Text => Some("txt"),
            Format::Html => Some("html"),
            Format::Epub | Format::Kindle => Some("epub"),
            Format::Docx => Some("docx"),
            Format::Pdf(_) => Some("pdf"),
            Format::Typst(_) => Some("typ"),
        }
    }

    /// Whether it is an ebook, which takes a cover.
    pub fn is_ebook(self) -> bool {
        matches!(self, Format::Epub | Format::Kindle)
    }
}

/// What a PDF typst made from storypnt's source holds: its keywords, as
/// typst writes them.
pub const PDF_MARK: &[u8] = b"storypnt";

/// The line in an HTML book's head that names storypnt as its maker.
const GENERATOR: &str = "<meta name=\"generator\" content=\"storypnt\">";

/// The format of a book storypnt wrote, read from the start of its file,
/// or `None` for any other text. Each format carries storypnt's mark at
/// the top: the `storypnt` line of Markdown's metadata, the generator in
/// HTML's head, and in plain text the stamp under the title. That is how
/// an export tells its own earlier file, which it may write over, from a
/// file of the author's that happens to have the same name.
pub fn written_as(head: &str) -> Option<Format> {
    let head = head.strip_prefix('\u{feff}').unwrap_or(head);
    let mut lines = head.lines().map(|line| line.trim_end_matches('\r'));
    let first = lines.next()?;
    if first == typst::MARK {
        return Some(Format::Typst(Trim::USUAL));
    }
    if first == "---" {
        let marked = lines
            .take_while(|line| *line != "---")
            .any(|line| line.starts_with("storypnt: "));
        return marked.then_some(Format::Markdown);
    }
    if first.eq_ignore_ascii_case("<!DOCTYPE html>") {
        let top = head.split("</head>").next().unwrap_or(head);
        return top.contains(GENERATOR).then_some(Format::Html);
    }
    lines.next().filter(|line| is_stamp(line)).map(|_| Format::Text)
}

/// The format of an archive storypnt wrote, read from its first few
/// thousand bytes, or `None` for any other file. An EPUB begins with its
/// `mimetype`, and storypnt's mark is first in the package that follows;
/// a DOCX begins with its list of content types, and storypnt names itself
/// as the application in the properties that follow.
pub fn packed_as(head: &[u8]) -> Option<Format> {
    let holds = |mark: &[u8]| head.windows(mark.len()).any(|window| window == mark);
    // A PDF storypnt had typst make carries the keyword `storypnt`, which
    // may be anywhere in it: the whole file is looked through.
    if head.starts_with(b"%PDF-") {
        return holds(PDF_MARK).then_some(Format::Pdf(Trim::USUAL));
    }
    if !head.starts_with(b"PK\x03\x04") {
        return None;
    }
    // The first file's name, and what it holds if stored, follow its
    // 30-byte header.
    let first = |name: &[u8]| head.get(30..30 + name.len()) == Some(name);
    if first(b"mimetypeapplication/epub+zip") && holds(epub::MARK.as_bytes()) {
        Some(Format::Epub)
    } else if first(b"[Content_Types].xml") && holds(docx::MARK.as_bytes()) {
        Some(Format::Docx)
    } else {
        None
    }
}

/// Whether `line` is a draft's stamp in full, "draft 3 · state 14", as
/// every draft made since drafts recorded their state is stamped. The
/// shorter "draft 3" is not taken as one: an author's own draft may well
/// be headed so.
fn is_stamp(line: &str) -> bool {
    let number = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    line.strip_prefix("draft ")
        .and_then(|rest| rest.split_once(" · state "))
        .is_some_and(|(draft, state)| number(draft) && number(state))
}

/// The book as it goes out: its parts, their chapters, their scenes.
#[derive(Clone, Debug, PartialEq)]
pub struct Manuscript {
    pub title: String,
    /// Which draft this is, and of which state: "draft 3 · state 14".
    pub stamp: String,
    /// When the draft was made, in seconds since 1970: the date a file
    /// that carries one is given, so a draft always makes the same file.
    pub made: i64,
    /// The UUID an ebook with no ISBN is known by, the same at every
    /// export of the story.
    pub uuid: String,
    /// The language, as a BCP 47 tag, when storypnt can name it.
    pub lang: Option<String>,
    /// The publishing details, from the story's publishing sheet.
    pub details: Details,
    /// The topics the content notes on what is set out name.
    pub notes: Vec<BookNote>,
    pub parts: Vec<Part>,
    /// The scenes left out because they have no prose yet.
    pub unwritten: usize,
}

/// A part of the book, or the chapters in none when `name` is `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: Option<String>,
    pub chapters: Vec<Chapter>,
}

/// A chapter, or the scenes in none when `name` is `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub name: Option<String>,
    pub scenes: Vec<Vec<Block>>,
}

impl Manuscript {
    /// The book set out from the story, of the draft stamped `stamp` and
    /// made at `made`. `prose` holds each scene's text in reading order, as
    /// `compile::Book` has the scenes.
    pub fn new(world: &World, title: &str, stamp: &str, made: i64, prose: &[Option<String>]) -> Manuscript {
        let book = Book::new(world);
        let part_order = plot::parts(world);
        let chapter_order = plot::chapters(world);
        let mut manuscript = Manuscript {
            title: title.to_string(),
            stamp: stamp.to_string(),
            made,
            uuid: details::book_uuid(world),
            lang: details::lang_of(world),
            details: Details::of(world),
            notes: Vec::new(),
            parts: Vec::new(),
            unwritten: 0,
        };
        // Where the last scene set out was: its part and its chapter.
        let mut last: Option<(Option<Id>, Option<Id>)> = None;
        // The scenes and events set out, whose content notes the book's
        // readers may be shown, each with the place of its chapter among
        // those set out.
        let mut set_out = HashMap::new();
        let mut chapters: usize = 0;
        for (slot, text) in book.scenes().iter().zip(prose) {
            let blocks = text.as_deref().map(scene_blocks).unwrap_or_default();
            if blocks.is_empty() {
                manuscript.unwritten += 1;
                continue;
            }
            let chapter = slot.chapter.clone();
            let part = chapter.as_ref().and_then(|chapter| world.reference(chapter, "part"));
            let here = (part.clone(), chapter.clone());
            if last.as_ref() != Some(&here) {
                if last.as_ref().map(|(last_part, _)| last_part) != Some(&part) {
                    let name = part.as_ref().map(|part| heading(world, part, "Part", &part_order));
                    manuscript.parts.push(Part {
                        name,
                        chapters: Vec::new(),
                    });
                }
                let name = chapter
                    .as_ref()
                    .map(|chapter| heading(world, chapter, "Chapter", &chapter_order));
                if let Some(part) = manuscript.parts.last_mut() {
                    part.chapters.push(Chapter {
                        name,
                        scenes: Vec::new(),
                    });
                    chapters += 1;
                }
                last = Some(here);
            }
            for id in slot.scene.iter().chain(&slot.events) {
                set_out.insert(id.clone(), chapters.saturating_sub(1));
            }
            if let Some(chapter) = manuscript.parts.last_mut().and_then(|part| part.chapters.last_mut()) {
                chapter.scenes.push(blocks);
            }
        }
        manuscript.notes = details::book_notes(world, &set_out);
        manuscript
    }

    /// The book with its typography set for its language (OUT-006): what
    /// every format but Markdown writes. Markdown is a source that a
    /// program such as Pandoc sets for itself, and it gets the text as it
    /// was typed.
    pub fn typeset(&self) -> Manuscript {
        let marks = Marks::of(self.lang.as_deref());
        let line = |text: &str| typography::line(text, &marks);
        let lines = |text: &Option<String>| text.as_deref().map(line);
        let mut set = self.clone();
        set.title = line(&self.title);
        let details = &mut set.details;
        details.subtitle = lines(&self.details.subtitle);
        details.series = lines(&self.details.series);
        details.description = lines(&self.details.description);
        details.rights = lines(&self.details.rights);
        details.ai_use = lines(&self.details.ai_use);
        details.dedication = lines(&self.details.dedication);
        details.acknowledgements = lines(&self.details.acknowledgements);
        details.about = lines(&self.details.about);
        for note in &mut set.notes {
            note.topic = line(&note.topic);
        }
        for part in &mut set.parts {
            part.name = part.name.as_deref().map(line);
            for chapter in &mut part.chapters {
                chapter.name = chapter.name.as_deref().map(line);
                for scene in &mut chapter.scenes {
                    *scene = typography::blocks(scene, &marks);
                }
            }
        }
        set
    }

    /// The scenes set out.
    pub fn scenes(&self) -> usize {
        self.parts
            .iter()
            .flat_map(|part| &part.chapters)
            .map(|chapter| chapter.scenes.len())
            .sum()
    }
}

/// A scene's blocks, without a scene break at either end: the break
/// between scenes is the book's to place.
fn scene_blocks(text: &str) -> Vec<Block> {
    let mut blocks = prose::parse(text);
    while blocks.first() == Some(&Block::SceneBreak) {
        blocks.remove(0);
    }
    while blocks.last() == Some(&Block::SceneBreak) {
        blocks.pop();
    }
    blocks
}

/// What a part or chapter is called: its name, or for one without, its
/// place among the others ("Chapter 3").
fn heading(world: &World, id: &Id, word: &str, order: &[Id]) -> String {
    let name = world.name(id).trim();
    if name.is_empty() || name == UNNAMED {
        let place = order.iter().position(|other| other == id).map_or(0, |at| at + 1);
        format!("{word} {place}")
    } else {
        name.to_string()
    }
}

/// The book as a run of pieces, set out the same way for every format.
enum Piece<'a> {
    Part(&'a str),
    /// A chapter's name, and whether it sits in a part, so a level below
    /// the part's heading. A chapter in no part is a heading of the part's
    /// own level, so one after the parts is not read as inside the last.
    Chapter {
        name: &'a str,
        in_part: bool,
    },
    Break,
    Block(&'a Block),
}

fn pieces(book: &Manuscript) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    for part in &book.parts {
        if let Some(name) = &part.name {
            pieces.push(Piece::Part(name));
        }
        for chapter in &part.chapters {
            let after_text = pieces.iter().any(|piece| matches!(piece, Piece::Block(_)));
            chapter_pieces(chapter, part.name.is_some(), after_text, &mut pieces);
        }
    }
    pieces
}

fn chapter_pieces<'a>(chapter: &'a Chapter, in_part: bool, after_text: bool, pieces: &mut Vec<Piece<'a>>) {
    match &chapter.name {
        Some(name) => pieces.push(Piece::Chapter { name, in_part }),
        // Scenes in no chapter, after the chapters: set apart by a break.
        None if after_text => pieces.push(Piece::Break),
        None => {}
    }
    for (n, scene) in chapter.scenes.iter().enumerate() {
        if n > 0 {
            pieces.push(Piece::Break);
        }
        pieces.extend(scene.iter().map(Piece::Block));
    }
}

// ---- Markdown ----

/// The book as one Markdown file.
pub fn markdown(book: &Manuscript) -> String {
    render_markdown(book, &pieces(book))
}

/// The book as a Markdown file for each chapter: each file's name and
/// text, in reading order. A part's name heads its first chapter's file;
/// scenes in no chapter have a file named after the book.
pub fn markdown_chapters(book: &Manuscript) -> Vec<(String, String)> {
    let count: usize = book.parts.iter().map(|part| part.chapters.len()).sum();
    let width = count.to_string().len().max(2);
    let mut files = Vec::new();
    for part in &book.parts {
        for (n, chapter) in part.chapters.iter().enumerate() {
            let mut pieces = Vec::new();
            if n == 0
                && let Some(name) = &part.name
            {
                pieces.push(Piece::Part(name));
            }
            chapter_pieces(chapter, part.name.is_some(), false, &mut pieces);
            let title = chapter.name.as_deref().unwrap_or(&book.title);
            let name = format!("{:0width$}-{}.md", files.len() + 1, file_title(title));
            files.push((name, render_markdown(book, &pieces)));
        }
    }
    files
}

/// The pieces as Markdown, under a metadata block that Pandoc reads: the
/// title, the language, what the publishing sheet gives (OUT-005), and the
/// draft. Each file carries its draft, so it can be traced back on its own.
fn render_markdown(book: &Manuscript, pieces: &[Piece]) -> String {
    let details = &book.details;
    let mut out = String::from("---\n");
    let mut field = |key: &str, text: &str| out.push_str(&format!("{key}: {}\n", yaml_string(&markdown_inline(text))));
    field("title", &book.title);
    let fields = [
        ("subtitle", &details.subtitle),
        ("author", &details.author),
        ("publisher", &details.publisher),
        ("rights", &details.rights),
        ("description", &details.description),
        ("belongs-to-collection", &details.series),
    ];
    for (key, text) in fields {
        if let Some(text) = text {
            field(key, text);
        }
    }
    if let (Some(_), Some(number)) = (&details.series, details.series_number) {
        out.push_str(&format!("group-position: {number}\n"));
    }
    for (key, list) in [("subject", &details.categories), ("keywords", &details.keywords)] {
        if !list.is_empty() {
            let items: Vec<String> = list.iter().map(|item| yaml_string(&markdown_inline(item))).collect();
            out.push_str(&format!("{key}: [{}]\n", items.join(", ")));
        }
    }
    if let Some(lang) = &book.lang {
        out.push_str(&format!("lang: {lang}\n"));
    }
    out.push_str(&format!("storypnt: {}\n", yaml_string(&book.stamp)));
    out.push_str("---\n");
    for piece in pieces {
        out.push('\n');
        match piece {
            Piece::Part(name) => out.push_str(&format!("# {}\n", markdown_inline(name))),
            Piece::Chapter { name, in_part } => {
                let mark = if *in_part { "##" } else { "#" };
                out.push_str(&format!("{mark} {}\n", markdown_inline(name)));
            }
            Piece::Break => out.push_str("* * *\n"),
            Piece::Block(block) => out.push_str(&markdown_block(block)),
        }
    }
    out
}

fn markdown_block(block: &Block) -> String {
    match block {
        Block::Paragraph(spans) => format!("{}\n", markdown_paragraph(spans)),
        Block::Quote(paragraphs) => {
            let lines: Vec<String> = paragraphs
                .iter()
                .map(|spans| format!("> {}\n", markdown_paragraph(spans)))
                .collect();
            lines.join(">\n")
        }
        // Each stanza a line block of its own: a blank line parts them.
        Block::Verse(lines) => stanzas(lines)
            .iter()
            .map(|stanza| {
                stanza
                    .iter()
                    .map(|line| format!("| {}\n", markdown_spans(line)))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::SceneBreak => "* * *\n".to_string(),
    }
}

/// A paragraph on one line, with whatever at its start Markdown would take
/// for a list, a heading or the like kept as text.
fn markdown_paragraph(spans: &[Span]) -> String {
    let text = markdown_spans(spans);
    let text = text.trim();
    let start: String = text.chars().take_while(|c| c.is_alphanumeric()).collect();
    let after = &text[start.len()..];
    // `-`, `+` or `:` and a space: a list or a definition.
    if ["- ", "+ ", ": ", "| "].iter().any(|mark| text.starts_with(mark)) || ["-", "+", ":", "|"].contains(&text) {
        return format!("\\{text}");
    }
    // `12.`, `b)` or `iv.` and a space: a numbered list in Pandoc.
    let numbering = !start.is_empty()
        && (start.chars().all(|c| c.is_ascii_digit())
            || start.chars().count() == 1
            || start.chars().all(|c| "ivxlcdmIVXLCDM".contains(c)));
    if numbering && (after.starts_with(". ") || after.starts_with(") ") || after == "." || after == ")") {
        return format!("{start}\\{after}");
    }
    // `(a) ` likewise.
    if let Some(inner) = text.strip_prefix('(') {
        let marker: String = inner.chars().take_while(|c| c.is_alphanumeric()).collect();
        if !marker.is_empty() && inner[marker.len()..].starts_with(") ") {
            return format!("\\{text}");
        }
    }
    text.to_string()
}

/// Runs of text with their emphasis marked and every other character that
/// Markdown, or Pandoc's reading of it, would take as markup escaped.
fn markdown_spans(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| {
            let text = markdown_inline(&span.text);
            if span.emphasis { emphasise(&text, "*") } else { text }
        })
        .collect()
}

/// Text with the characters Markdown reads as markup escaped.
fn markdown_inline(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if "\\*_`[]<>#~^$@&{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text` between `mark`s, any spaces at its ends kept outside them.
fn emphasise(text: &str, mark: &str) -> String {
    let inner = text.trim();
    if inner.is_empty() {
        return text.to_string();
    }
    let before = &text[..text.len() - text.trim_start().len()];
    let after = &text[text.trim_end().len()..];
    format!("{before}{mark}{inner}{mark}{after}")
}

/// A YAML string in double quotes.
fn yaml_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Verse lines as stanzas: an empty line parts them.
fn stanzas(lines: &[Vec<Span>]) -> Vec<&[Vec<Span>]> {
    lines
        .split(|line| prose::plain(line).trim().is_empty())
        .filter(|stanza| !stanza.is_empty())
        .collect()
}

// ---- plain text ----

/// The book as plain text: a line to a paragraph, emphasis between
/// underscores, quotations and verse indented. The title and the draft
/// come first.
pub fn text(book: &Manuscript) -> String {
    let book = &book.typeset();
    let mut out = format!("{}\n{}\n", book.title, book.stamp);
    for piece in pieces(book) {
        out.push('\n');
        match piece {
            // Two blank lines before a heading, so it stands apart.
            Piece::Part(name) | Piece::Chapter { name, .. } => out.push_str(&format!("\n{name}\n")),
            Piece::Break => out.push_str("* * *\n"),
            Piece::Block(block) => out.push_str(&text_block(block)),
        }
    }
    out
}

fn text_block(block: &Block) -> String {
    match block {
        Block::Paragraph(spans) => format!("{}\n", text_spans(spans).trim()),
        Block::Quote(paragraphs) => paragraphs
            .iter()
            .map(|spans| format!("    {}\n", text_spans(spans).trim()))
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Verse(lines) => stanzas(lines)
            .iter()
            .map(|stanza| {
                stanza
                    .iter()
                    .map(|line| format!("    {}\n", text_spans(line)))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::SceneBreak => "* * *\n".to_string(),
    }
}

fn text_spans(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| {
            if span.emphasis {
                emphasise(&span.text, "_")
            } else {
                span.text.clone()
            }
        })
        .collect()
}

// ---- HTML ----

/// How the HTML book is set: for reading on a screen, and printing.
const STYLE: &str = "<style>
body { font-family: Georgia, 'Times New Roman', serif; line-height: 1.5; max-width: 34em; margin: 3em auto; padding: 0 1em; }
h1, h2, h3 { font-weight: normal; text-align: center; margin: 3em 0 1.5em; }
h2 { break-before: page; }
p { margin: 0; text-indent: 1.5em; }
h1 + p, h2 + p, h3 + p, hr + p, blockquote + p, .verse + p, nav + h2 + p { text-indent: 0; }
.stamp { text-align: center; text-indent: 0; color: #666; font-size: 0.85em; }
blockquote { margin: 1em 2em; }
blockquote p { text-indent: 0; margin-bottom: 0.5em; }
p.verse { text-indent: 0; margin: 1em 2em; }
hr { border: none; margin: 1.5em 0; text-align: center; }
hr::after { content: '* * *'; }
nav ol { list-style: none; padding: 0; text-align: center; }
</style>
";

/// The book as one HTML file, with its style inside it. Each chapter can
/// be reached from the contents when there are two or more.
pub fn html(book: &Manuscript) -> String {
    let book = &book.typeset();
    let mut out = String::from("<!DOCTYPE html>\n");
    match &book.lang {
        Some(lang) => out.push_str(&format!("<html lang=\"{lang}\">\n")),
        None => out.push_str("<html>\n"),
    }
    out.push_str("<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str(GENERATOR);
    out.push('\n');
    out.push_str(&format!(
        "<meta name=\"storypnt\" content=\"{}\">\n",
        escape_html(&book.stamp)
    ));
    let details = &book.details;
    let keywords = details.keywords.join(", ");
    let named = [
        ("author", details.author.as_deref()),
        ("description", details.description.as_deref()),
        (
            "keywords",
            Some(keywords.as_str()).filter(|keywords| !keywords.is_empty()),
        ),
    ];
    for (name, content) in named {
        if let Some(content) = content {
            out.push_str(&format!(
                "<meta name=\"{name}\" content=\"{}\">\n",
                escape_html(content)
            ));
        }
    }
    out.push_str(&format!("<title>{}</title>\n", escape_html(&book.title)));
    out.push_str(STYLE);
    out.push_str("</head>\n<body>\n");
    out.push_str(&format!("<h1>{}</h1>\n", escape_html(&book.title)));
    out.push_str(&format!("<p class=\"stamp\">{}</p>\n", escape_html(&book.stamp)));
    let pieces = pieces(book);
    let chapters: Vec<&str> = pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Chapter { name, .. } => Some(*name),
            _ => None,
        })
        .collect();
    if chapters.len() > 1 {
        out.push_str("<nav>\n<ol>\n");
        for (n, name) in chapters.iter().enumerate() {
            out.push_str(&format!(
                "<li><a href=\"#chapter-{}\">{}</a></li>\n",
                n + 1,
                escape_html(name)
            ));
        }
        out.push_str("</ol>\n</nav>\n");
    }
    let (mut parts, mut chapters) = (0, 0);
    for piece in &pieces {
        match piece {
            Piece::Part(name) => {
                parts += 1;
                out.push_str(&format!("<h2 id=\"part-{parts}\">{}</h2>\n", escape_html(name)));
            }
            Piece::Chapter { name, in_part } => {
                chapters += 1;
                let tag = if *in_part { "h3" } else { "h2" };
                out.push_str(&format!(
                    "<{tag} id=\"chapter-{chapters}\">{}</{tag}>\n",
                    escape_html(name)
                ));
            }
            Piece::Break => out.push_str("<hr>\n"),
            Piece::Block(block) => out.push_str(&html_block(block)),
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}

fn html_block(block: &Block) -> String {
    match block {
        Block::Paragraph(spans) => format!("<p>{}</p>\n", html_spans(spans).trim()),
        Block::Quote(paragraphs) => {
            let inner: String = paragraphs
                .iter()
                .map(|spans| format!("<p>{}</p>\n", html_spans(spans).trim()))
                .collect();
            format!("<blockquote>\n{inner}</blockquote>\n")
        }
        Block::Verse(lines) => stanzas(lines)
            .iter()
            .map(|stanza| {
                let lines: Vec<String> = stanza.iter().map(|line| verse_line(line)).collect();
                format!("<p class=\"verse\">{}</p>\n", lines.join("<br>\n"))
            })
            .collect(),
        Block::SceneBreak => "<hr>\n".to_string(),
    }
}

/// A line of verse, its indent kept with spaces that do not collapse.
fn verse_line(line: &[Span]) -> String {
    let text = html_spans(line);
    let indent = text.len() - text.trim_start_matches(' ').len();
    format!("{}{}", "&#160;".repeat(indent), &text[indent..])
}

fn html_spans(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| {
            let text = escape_html(&span.text);
            if span.emphasis {
                let inner = text.trim();
                let before = &text[..text.len() - text.trim_start().len()];
                let after = &text[text.trim_end().len()..];
                format!("{before}<em>{inner}</em>{after}")
            } else {
                text
            }
        })
        .collect()
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(text: &str) -> String {
        match prose::parse(text).as_slice() {
            [Block::Paragraph(spans)] => markdown_paragraph(spans),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_markdown_would_read_as_markup_is_kept_as_text() {
        assert_eq!(paragraph("She *ran*."), "She *ran*.");
        assert_eq!(paragraph("snake_case and 2 * 3"), "snake\\_case and 2 \\* 3");
        assert_eq!(paragraph("# not a heading"), "\\# not a heading");
        assert_eq!(paragraph("- not a list"), "\\- not a list");
        assert_eq!(paragraph("1984. It rained."), "1984\\. It rained.");
        assert_eq!(paragraph("a) a letter"), "a\\) a letter");
        assert_eq!(paragraph("Mix. Then stir."), "Mix\\. Then stir.");
        assert_eq!(paragraph("Then mix. Stir."), "Then mix. Stir.");
        assert_eq!(paragraph("(b) as well"), "\\(b) as well");
        assert_eq!(paragraph("\\> a quote mark"), "\\> a quote mark");
        assert_eq!(paragraph("\\| a bar"), "\\| a bar");
        assert_eq!(
            paragraph("[1] and <b> & $5 @home"),
            "\\[1\\] and \\<b\\> \\& \\$5 \\@home"
        );
    }

    #[test]
    fn markdown_read_back_is_the_prose_it_came_from() {
        let text = "She *ran*, un*believ*ably fast.\n\n> Dear Mira,\n>\n> Come home.\n\n| The tide\n|   comes in\n|\n| and goes.\n\nA \\* star and a #tag.";
        let blocks = scene_blocks(text);
        let written: String = blocks.iter().map(markdown_block).collect::<Vec<_>>().join("\n");
        // What storypnt writes, storypnt reads as it read the original,
        // but for the stanzas, which come back as verse blocks of their own.
        let mut read = prose::parse(&written);
        let mut original = blocks.clone();
        if let Block::Verse(lines) = &original[2] {
            let gap = lines.iter().position(|line| line.is_empty()).unwrap();
            let (first, second) = lines.split_at(gap);
            original.splice(2..3, [Block::Verse(first.to_vec()), Block::Verse(second[1..].to_vec())]);
        }
        // The escapes Markdown needs read back as the characters themselves,
        // except where storypnt keeps them, so compare the words.
        for (a, b) in read.iter_mut().zip(&original) {
            assert_eq!(words(a), words(b));
        }
        assert_eq!(read.len(), original.len());
    }

    fn words(block: &Block) -> Vec<(String, bool)> {
        let flat = |spans: &[Span]| {
            spans
                .iter()
                .map(|span| (span.text.replace('\\', ""), span.emphasis))
                .collect::<Vec<_>>()
        };
        match block {
            Block::Paragraph(spans) => flat(spans),
            Block::Quote(paragraphs) | Block::Verse(paragraphs) => {
                paragraphs.iter().flat_map(|spans| flat(spans)).collect()
            }
            Block::SceneBreak => vec![("***".to_string(), false)],
        }
    }

    #[test]
    fn every_name_a_schema_lists_is_a_format() {
        for name in format_names() {
            assert!(Format::named(&name).is_some(), "{name}");
        }
        assert_eq!(Format::named("pdf:6x9"), Some(Format::Pdf(Trim::SixByNine)));
        assert_eq!(Format::named("typst:a5"), Some(Format::Typst(Trim::A5)));
        assert_eq!(Format::named("pdf:7x10"), None);
        assert_eq!(Format::named("epub:6x9"), None);
    }

    #[test]
    fn a_format_is_known_by_its_name_or_its_files_ending() {
        assert_eq!(Format::named("Markdown"), Some(Format::Markdown));
        assert_eq!(Format::named("txt"), Some(Format::Text));
        assert_eq!(Format::named("rtf"), None);
        assert_eq!(Format::named("PDF"), Some(Format::Pdf(Trim::USUAL)));
        assert_eq!(Format::of_file(Path::new("book.pdf")), Some(Format::Pdf(Trim::USUAL)));
        assert_eq!(Format::of_file(Path::new("book.typ")), Some(Format::Typst(Trim::USUAL)));
        assert_eq!(Format::named("EPUB"), Some(Format::Epub));
        assert_eq!(Format::named("kdp"), Some(Format::Kindle));
        assert_eq!(Format::named("Word"), Some(Format::Docx));
        assert_eq!(Format::of_file(Path::new("book.HTML")), Some(Format::Html));
        assert_eq!(Format::of_file(Path::new("book.epub")), Some(Format::Epub));
        assert_eq!(Format::of_file(Path::new("book.docx")), Some(Format::Docx));
        assert_eq!(Format::of_file(Path::new("book")), None);
    }

    #[test]
    fn a_book_storypnt_wrote_is_told_from_other_files_by_its_top() {
        let markdown = "---\ntitle: \"T\"\nstorypnt: \"draft 1 · state 2\"\n---\n\n# One\n";
        assert_eq!(written_as(markdown), Some(Format::Markdown));
        assert_eq!(written_as("---\ntitle: My notes\n---\n\nstorypnt: here\n"), None);
        let html = format!("<!DOCTYPE html>\n<html>\n<head>\n{GENERATOR}\n</head>\n");
        assert_eq!(written_as(&html), Some(Format::Html));
        let late = format!("<!DOCTYPE html>\n<html><head></head><body>{GENERATOR}");
        assert_eq!(written_as(&late), None);
        assert_eq!(
            written_as("The Salt Stair\r\ndraft 2 · state 7\r\n"),
            Some(Format::Text)
        );
        // An author's own draft may be headed this way.
        assert_eq!(written_as("The Salt Stair\ndraft 2\n"), None);
        assert_eq!(written_as("Mine.\n"), None);
        assert_eq!(written_as(""), None);
    }
}
