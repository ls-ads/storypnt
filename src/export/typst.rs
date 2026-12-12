//! The book as Typst source, from which typst sets a PDF to print
//! (OUT-004, D-018).
//!
//! storypnt does not set type itself: it writes the book as one `.typ`
//! file, and the author's own `typst` program makes the PDF from it
//! (`tools::typeset`). Without typst, the author can take the file to it
//! or to anyone who has it.
//!
//! Story text never becomes Typst markup or code. Every word of the book,
//! titles included, is written into the file as a Typst string, escaped by
//! `string` alone, and set by a fixed piece of Typst below that reads those
//! strings as values. So no passage, however it is written, can be read as
//! a command. The file imports nothing, so typst never fetches a package.
//!
//! What the book is set as, and why:
//!
//! - **Trim**: one of the sizes printers of fiction offer (`Trim`).
//! - **Margins**: 0.875 in on the inside, which Kindle Direct Publishing
//!   asks of its thickest books, so the gutter is wide enough whatever the
//!   page count, and 0.5 in on the other three sides, the least
//!   IngramSpark asks. No bleed, no crop marks.
//! - **Font**: Libertinus Serif, which typst carries inside itself, so it
//!   is always there; typst is told to ignore the system's fonts, so the
//!   same book comes out on every machine, and it embeds the font in the
//!   PDF.
//! - **Pages**: an even number, as a printer binds them; a blank page is
//!   added at the end when needed.
//! - **Not made**: PDF/X, which IngramSpark recommends and typst cannot
//!   write. Kindle Direct Publishing does not ask for it.

use super::{Manuscript, Piece, pieces, stanzas};
use crate::prose::{Block, Span};

/// The first line of every file this writes: how storypnt knows the file
/// as its own when it would write over it.
pub const MARK: &str = "// Typst source of a book, made by storypnt.";

/// The book's font, which typst carries inside itself.
pub const FONT: &str = "Libertinus Serif";

/// A trim size: the size of the printed page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trim {
    /// 5 × 8 in, a small trade paperback.
    FiveByEight,
    /// 5.25 × 8 in.
    FiveQuarterByEight,
    /// 5.5 × 8.5 in, the most common for a novel.
    FiveHalfByEightHalf,
    /// 6 × 9 in, the largest usual for fiction.
    SixByNine,
    /// A5, 148 × 210 mm.
    A5,
    /// B-format, 129 × 198 mm, the British paperback.
    BFormat,
}

impl Trim {
    pub const ALL: [Trim; 6] = [
        Trim::FiveByEight,
        Trim::FiveQuarterByEight,
        Trim::FiveHalfByEightHalf,
        Trim::SixByNine,
        Trim::A5,
        Trim::BFormat,
    ];

    /// The size when none is named.
    pub const USUAL: Trim = Trim::FiveHalfByEightHalf;

    /// The name the author gives it, after `pdf:`.
    pub fn key(self) -> &'static str {
        match self {
            Trim::FiveByEight => "5x8",
            Trim::FiveQuarterByEight => "5.25x8",
            Trim::FiveHalfByEightHalf => "5.5x8.5",
            Trim::SixByNine => "6x9",
            Trim::A5 => "a5",
            Trim::BFormat => "b",
        }
    }

    pub fn named(name: &str) -> Option<Trim> {
        let name = name.trim().to_ascii_lowercase().replace('×', "x");
        Trim::ALL.into_iter().find(|trim| trim.key() == name)
    }

    /// How it is spoken of: "5.5 × 8.5 in".
    pub fn said(self) -> &'static str {
        match self {
            Trim::FiveByEight => "5 × 8 in",
            Trim::FiveQuarterByEight => "5.25 × 8 in",
            Trim::FiveHalfByEightHalf => "5.5 × 8.5 in",
            Trim::SixByNine => "6 × 9 in",
            Trim::A5 => "A5",
            Trim::BFormat => "B-format",
        }
    }

    /// Its width and height, as Typst lengths.
    fn size(self) -> (&'static str, &'static str) {
        match self {
            Trim::FiveByEight => ("5in", "8in"),
            Trim::FiveQuarterByEight => ("5.25in", "8in"),
            Trim::FiveHalfByEightHalf => ("5.5in", "8.5in"),
            Trim::SixByNine => ("6in", "9in"),
            Trim::A5 => ("148mm", "210mm"),
            Trim::BFormat => ("129mm", "198mm"),
        }
    }

    /// The size of the text: a little smaller on the narrowest pages.
    fn type_size(self) -> &'static str {
        match self {
            Trim::FiveByEight | Trim::FiveQuarterByEight | Trim::BFormat => "10.5pt",
            Trim::FiveHalfByEightHalf | Trim::A5 => "11pt",
            Trim::SixByNine => "11.5pt",
        }
    }
}

/// `text` as a Typst string: in quotes, with the backslash, the quote and
/// every control character written as escapes. Nothing else in a Typst
/// string means anything, so this is all the escaping there is.
pub fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A string, or `none`.
fn maybe(text: Option<&str>) -> String {
    text.filter(|text| !text.trim().is_empty())
        .map_or_else(|| "none".to_string(), string)
}

/// A Typst array of `items`, each already written. The trailing comma
/// keeps an array of one an array.
fn array(items: impl IntoIterator<Item = String>) -> String {
    let items: Vec<String> = items.into_iter().collect();
    if items.is_empty() {
        "()".to_string()
    } else {
        format!("({},)", items.join(", "))
    }
}

/// A run of text as `((text, emphasis), ...)`.
fn spans(spans: &[Span]) -> String {
    array(
        spans
            .iter()
            .map(|span| format!("({}, {})", string(&span.text), span.emphasis)),
    )
}

/// A block as an array whose first item says what it is.
fn block(block: &Block) -> String {
    match block {
        Block::Paragraph(text) => format!("(\"p\", {})", spans(text)),
        Block::Quote(paragraphs) => format!("(\"quote\", {})", array(paragraphs.iter().map(|text| spans(text)))),
        Block::Verse(lines) => {
            let stanzas = stanzas(lines).into_iter().map(|stanza| {
                array(stanza.iter().map(|line| {
                    let text: String = line.iter().map(|span| span.text.as_str()).collect();
                    let indent = text.len() - text.trim_start_matches(' ').len();
                    format!("({indent}, {})", spans(&trimmed_start(line, indent)))
                }))
            });
            format!("(\"verse\", {})", array(stanzas))
        }
        Block::SceneBreak => "(\"break\",)".to_string(),
    }
}

/// A line of verse without its first `indent` spaces, which the layout
/// gives back as space that does not collapse.
fn trimmed_start(line: &[Span], indent: usize) -> Vec<Span> {
    let mut left = indent;
    let mut out = Vec::new();
    for span in line {
        let cut = left.min(span.text.len() - span.text.trim_start_matches(' ').len());
        left -= cut;
        let text = span.text[cut..].to_string();
        if !text.is_empty() {
            out.push(Span { text, ..span.clone() });
        }
    }
    out
}

/// The language for hyphenation: the first part of the book's tag, when
/// it is two or three letters, as typst takes it.
fn language(lang: Option<&str>) -> Option<String> {
    let first = lang?.split(['-', '_']).next()?.to_ascii_lowercase();
    (matches!(first.len(), 2 | 3) && first.chars().all(|c| c.is_ascii_lowercase())).then_some(first)
}

/// The book as Typst source, at `trim`.
pub fn source(book: &Manuscript, trim: Trim) -> String {
    let book = &book.typeset();
    let details = &book.details;
    let mut out = String::new();
    out.push_str(MARK);
    out.push_str("\n// Every word of the book is in `book` below, as strings; the rest\n");
    out.push_str("// sets them. Make the PDF with: typst compile --ignore-system-fonts\n\n");

    // The book's words, as strings.
    out.push_str("#let book = (\n");
    out.push_str(&format!("  title: {},\n", string(&book.title)));
    out.push_str(&format!("  subtitle: {},\n", maybe(details.subtitle.as_deref())));
    out.push_str(&format!("  author: {},\n", maybe(details.author.as_deref())));
    out.push_str(&format!("  stamp: {},\n", string(&book.stamp)));
    out.push_str(&format!("  rights: {},\n", maybe(details.rights.as_deref())));
    out.push_str(&format!("  ai_use: {},\n", maybe(details.ai_use.as_deref())));
    out.push_str(&format!("  dedication: {},\n", maybe(details.dedication.as_deref())));
    out.push_str(&format!(
        "  lang: {},\n",
        language(book.lang.as_deref()).map_or_else(|| "none".to_string(), |lang| string(&lang))
    ));
    // The book in reading order: a part's name, a chapter's name, a scene
    // break, or a block of prose.
    let all = pieces(book);
    let pieces = all.iter().map(|piece| match piece {
        Piece::Part(name) => format!("(\"part\", {})", string(name)),
        Piece::Chapter { name, .. } => format!("(\"chapter\", {})", string(name)),
        Piece::Break => "(\"break\",)".to_string(),
        Piece::Block(content) => block(content),
    });
    out.push_str("  pieces: (\n");
    for piece in pieces {
        out.push_str(&format!("    {piece},\n"));
    }
    out.push_str("  ),\n)\n\n");

    // The page, and the type.
    let (width, height) = trim.size();
    out.push_str(&format!(
        "#let trim = (width: {width}, height: {height}, size: {})\n",
        trim.type_size()
    ));
    out.push_str(&format!("#let font = {}\n", string(FONT)));
    out.push_str(LAYOUT);
    out
}

/// How the book is set. Fixed: nothing in it comes from the story.
const LAYOUT: &str = r#"
#set document(keywords: ("storypnt",))
#set text(font: font, size: trim.size, hyphenate: true)
#set text(lang: book.lang) if book.lang != none
#set par(justify: true, first-line-indent: 1.5em, leading: 0.6em, spacing: 0.6em)

// Pages marked quiet carry no running head and no number: the title
// page and the pages behind it. A chapter's opening page has no running
// head, but keeps its number.
#let quiet = [#metadata(none) <storypnt-quiet>]
#let opening = [#metadata(none) <storypnt-opening>]
#let marked(label, at) = query(label).any(found => found.location().page() == at)

#set page(
  width: trim.width,
  height: trim.height,
  margin: (inside: 0.875in, outside: 0.5in, top: 0.5in + 0.3in, bottom: 0.5in + 0.3in),
  header: context {
    let at = here().page()
    if not marked(<storypnt-quiet>, at) and not marked(<storypnt-opening>, at) {
      set text(size: 0.85em, style: "italic")
      if calc.even(at) {
        align(left, if book.author != none { book.author } else { book.title })
      } else {
        align(right, book.title)
      }
    }
  },
  footer: context {
    let at = here().page()
    if not marked(<storypnt-quiet>, at) {
      align(center, text(size: 0.85em, counter(page).display()))
    }
  },
)

#let words(spans) = { for (run, emphasis) in spans { if emphasis { emph(run) } else { run } } }

#let scene-break = block(width: 100%, above: 1.2em, below: 1.2em, align(center, "*   *   *"))

#let set-piece(piece) = {
  let kind = piece.at(0)
  if kind == "part" {
    pagebreak(weak: true)
    quiet
    v(30%)
    align(center, text(size: 1.6em, piece.at(1)))
    pagebreak()
  } else if kind == "chapter" {
    pagebreak(weak: true)
    opening
    v(15%)
    align(center, text(size: 1.4em, piece.at(1)))
    v(2.5em)
  } else if kind == "break" {
    scene-break
  } else if kind == "p" {
    par[#words(piece.at(1))]
  } else if kind == "quote" {
    pad(x: 2em, for paragraph in piece.at(1) { par(first-line-indent: 0em)[#words(paragraph)] })
  } else if kind == "verse" {
    for stanza in piece.at(1) {
      block(above: 1em, below: 1em, pad(left: 2em, stanza.map(((indent, line)) => { h(indent * 0.5em); words(line) }).join(linebreak())))
    }
  }
}

// The title page.
#quiet
#v(25%)
#align(center, text(size: 2em, book.title))
#if book.subtitle != none { align(center, text(size: 1.2em, style: "italic", book.subtitle)) }
#if book.author != none { v(2em); align(center, text(size: 1.2em, book.author)) }
#pagebreak()

// Behind it: the rights, how AI was used, and which draft this is.
#quiet
#v(1fr)
#for line in (book.rights, book.ai_use, book.stamp) {
  if line != none { par(first-line-indent: 0em, text(size: 0.8em, line)) }
}
#pagebreak()

#if book.dedication != none {
  quiet
  v(25%)
  align(center, text(style: "italic", book.dedication))
  pagebreak()
}

#for piece in book.pieces { set-piece(piece) }

// An even number of pages, as a printer binds them. The page is read
// from a mark set before the blank page, which the blank page cannot move.
#metadata(none) <storypnt-end>
#context if calc.odd(locate(<storypnt-end>).page()) {
  pagebreak()
  quiet
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_cannot_end_early_or_carry_a_control_character() {
        assert_eq!(string("plain"), "\"plain\"");
        assert_eq!(string("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(string("a\\b"), "\"a\\\\b\"");
        assert_eq!(string("one\ntwo\tthree"), "\"one\\ntwo\\tthree\"");
        assert_eq!(string("bell\u{7}"), "\"bell\\u{7}\"");
        // Markup and code characters mean nothing inside a string.
        assert_eq!(string("#import \"@x\" *b* $m$"), "\"#import \\\"@x\\\" *b* $m$\"");
    }

    /// Text written to be read as Typst: markup, code, a package import,
    /// a string's end, and control characters.
    const HOSTILE: &str = "#import \"@preview/evil:0.1.0\": *\n*bold* _it_ $x^2$ #sys.inputs \\ \"); #panic(\"x\") // [#read(\"/etc/passwd\")] <label> @ref `raw` \u{0}\u{1b}";

    fn hostile_book() -> Manuscript {
        let scene = crate::prose::parse(&format!("{HOSTILE}\n\n> {HOSTILE}\n\n*{HOSTILE}*"));
        let details = crate::export::details::Details {
            author: Some(HOSTILE.to_string()),
            subtitle: Some(HOSTILE.to_string()),
            rights: Some(HOSTILE.to_string()),
            dedication: Some(HOSTILE.to_string()),
            ..Default::default()
        };
        Manuscript {
            title: HOSTILE.to_string(),
            stamp: "draft 1 · state 1".to_string(),
            made: 0,
            uuid: String::new(),
            lang: Some(HOSTILE.to_string()),
            details,
            notes: Vec::new(),
            parts: vec![super::super::Part {
                name: Some(HOSTILE.to_string()),
                chapters: vec![super::super::Chapter {
                    name: Some(HOSTILE.to_string()),
                    scenes: vec![scene.clone(), scene],
                }],
            }],
            unwritten: 0,
        }
    }

    /// `source` with every string taken out: what typst reads as code.
    fn without_strings(source: &str) -> String {
        let mut out = String::new();
        let mut chars = source.chars();
        let mut in_string = false;
        while let Some(c) = chars.next() {
            match (in_string, c) {
                (true, '\\') => {
                    chars.next();
                }
                (true, '"') => in_string = false,
                (true, _) => {}
                (false, '"') => {
                    in_string = true;
                    out.push_str("\"\"");
                }
                (false, c) => out.push(c),
            }
        }
        assert!(!in_string, "a string was left open");
        out
    }

    #[test]
    fn no_story_text_can_be_read_as_typst() {
        let source = source(&hostile_book(), Trim::USUAL);
        // No package is imported, so typst fetches nothing.
        assert!(!source.contains("#import \"@"), "the source imports a package");
        assert!(!without_strings(&source).contains("import"));
        // What is left once the strings are out is the book's frame,
        // whatever the story says: the same as for a book with no text.
        let (frame, layout) = source.split_once("\n#let trim").unwrap();
        let (_, data) = frame.split_once("#let book = (\n").unwrap();
        for line in without_strings(data).lines() {
            assert!(
                line.chars()
                    .all(|c| c.is_ascii_alphanumeric() || " _(),:\"".contains(c)),
                "story text escaped its string: {line}"
            );
        }
        assert!(layout.ends_with(LAYOUT));
        // Nothing of the story is left outside a string.
        assert!(!without_strings(&source).contains("passwd"));
        assert!(!without_strings(&source).contains("evil"));
        // And no control character reaches the file.
        assert!(!source.chars().any(|c| c.is_control() && c != '\n'));
    }

    #[test]
    fn a_trim_is_known_by_its_name() {
        for trim in Trim::ALL {
            assert_eq!(Trim::named(trim.key()), Some(trim));
        }
        assert_eq!(Trim::named("6×9"), Some(Trim::SixByNine));
        assert_eq!(Trim::named("7x10"), None);
    }

    #[test]
    fn only_a_short_language_code_is_given_to_typst() {
        assert_eq!(language(Some("en-GB")).as_deref(), Some("en"));
        assert_eq!(language(Some("fil")).as_deref(), Some("fil"));
        assert_eq!(language(Some("x\"); evil")), None);
        assert_eq!(language(None), None);
    }
}
