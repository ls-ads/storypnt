//! The book as a manuscript to submit, in Word's DOCX format (OUT-003),
//! laid out as agents, editors and magazines ask: Times New Roman at 12
//! points, double-spaced, an inch of margin all round, the right edge
//! ragged, each paragraph's first line indented by half an inch, `#` alone
//! on a line between scenes, and at the top of each page but the first,
//! on the right, the author's surname, a word or two of the title and the
//! page number.
//!
//! The first page has the contact block from the publishing sheet at its
//! top left, the length at its top right, and the title and byline low on
//! the page. A book of parts or chapters is laid out as a novel: that page
//! stands alone, the pages are numbered from the first page of text, and
//! each part and chapter opens a new page with its heading set low. A book
//! with neither is laid out as a short story, its text starting on the
//! first page below the byline.
//!
//! Where the guides disagree, this follows Shunn's: a paragraph straight
//! after a heading or a break is indented as the others are. A submission
//! carries none of what the publishing sheet adds to a printed book, so
//! the dedication, notices and back matter are left out. The paper is
//! Letter where the book's language is that of a country using it, A4
//! elsewhere. The words storypnt adds itself, "by", "words" and "END",
//! are English for now, as the ebook's headings are. The same draft makes
//! the same file, byte for byte.

use super::{Manuscript, Piece, pieces, stanzas, xml};
use crate::dates::Civil;
use crate::prose::{self, Block, Span};

/// How storypnt marks a manuscript as its own: the application named in
/// the document's properties, the second file in the archive, where an
/// export looks to tell its own earlier manuscript from a file of the
/// author's.
pub const MARK: &str = "<Application>storypnt</Application>";

/// A manuscript, and what the author should be told about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Docx {
    pub bytes: Vec<u8>,
    pub said: Vec<String>,
}

/// Word measures a page in twentieths of a point, 1440 to the inch.
const INCH: u32 = 1440;
/// The space one blank line takes in double-spaced 12-point type.
const LINE: u32 = 480;
/// The height of a single-spaced line of 12-point Times New Roman.
const SINGLE: u32 = 276;

/// The size of a sheet of paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Paper {
    width: u32,
    height: u32,
}

const LETTER: Paper = Paper {
    width: 12_240,
    height: 15_840,
};
const A4: Paper = Paper {
    width: 11_906,
    height: 16_838,
};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// The book as a manuscript. An error means storypnt made a file that is
/// not right, and nothing should be written.
pub fn docx(book: &Manuscript) -> Result<Docx, String> {
    let set = book.typeset();
    let details = &set.details;
    let paper = paper(set.lang.as_deref());
    let pieces = pieces(&set);
    let novel = pieces
        .iter()
        .any(|piece| matches!(piece, Piece::Part(_) | Piece::Chapter { .. }));
    let words: i64 = pieces
        .iter()
        .map(|piece| match piece {
            Piece::Block(block) => words_in(block),
            _ => 0,
        })
        .sum();

    let contact: Vec<&str> = details
        .contact
        .as_deref()
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let author = details.author.as_deref().or(contact.first().copied());
    let surname = details.surname();
    let mut said = Vec::new();
    if contact.is_empty() {
        said.push(
            "the publishing sheet has no contact block, so the manuscript's first page gives no name or address \
             to answer it by"
                .to_string(),
        );
    }
    if surname.is_none() {
        said.push("the publishing sheet names no author, so the running head has no surname".to_string());
    }

    let mut paragraphs = first_page(&contact, &length(words), &set.title, author, paper);
    let mut text = text_paragraphs(&pieces);
    let last_section = if novel {
        // The title page is a section of its own, with no running head;
        // the text's section starts on a new page, numbered 1.
        if let Some(byline) = paragraphs.last_mut() {
            byline.ends = Some(section(paper, Layout::TitlePage));
        }
        // So the first part or chapter needs no page break of its own.
        if let Some(first) = text.first_mut().filter(|first| first.style == "Opening") {
            first.set = "<w:pageBreakBefore w:val=\"0\"/>".to_string();
        }
        section(paper, Layout::Novel)
    } else {
        // A short story's text starts a blank line below the byline.
        paragraphs.push(Paragraph::new("Normal", String::new()));
        section(paper, Layout::Story)
    };
    if !text.is_empty() {
        text.push(Paragraph::new("End", run("END", false)));
    }
    paragraphs.extend(text);

    let head = match &surname {
        Some(surname) => format!("{surname} / {} / ", title_words(&set.title)),
        None => format!("{} / ", title_words(&set.title)),
    };
    let files: Vec<(String, Vec<u8>)> = [
        ("[Content_Types].xml", CONTENT_TYPES.to_string()),
        ("docProps/app.xml", app(words)),
        ("_rels/.rels", PACKAGE_RELATIONSHIPS.to_string()),
        ("docProps/core.xml", core(&set, author)),
        ("word/document.xml", document(&paragraphs, &last_section)),
        ("word/_rels/document.xml.rels", DOCUMENT_RELATIONSHIPS.to_string()),
        ("word/styles.xml", styles(set.lang.as_deref(), paper)),
        ("word/settings.xml", SETTINGS.to_string()),
        ("word/header1.xml", header(&head)),
    ]
    .into_iter()
    .map(|(name, text)| (name.to_string(), text.into_bytes()))
    .collect();

    let problems = problems(&files);
    if !problems.is_empty() {
        return Err(format!(
            "storypnt made a DOCX that is not right, so it was not written: {}. The fault is storypnt's",
            problems.join("; ")
        ));
    }
    let entries: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    Ok(Docx {
        bytes: crate::zip::stored(&entries, book.made),
        said,
    })
}

/// Letter for a book in the language of a country that uses Letter, or
/// in English naming no country, since the guides are American; A4 for
/// the rest of the world.
fn paper(lang: Option<&str>) -> Paper {
    let Some(lang) = lang else { return LETTER };
    let mut parts = lang.split('-');
    let language = parts.next().unwrap_or_default();
    let region = parts.find(|part| {
        (part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
            || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
    });
    let letter = match region {
        // Latin America (419) mostly uses Letter as well.
        Some(region) => {
            ["US", "CA", "MX", "PH", "CL", "CO", "VE", "419"].contains(&region.to_ascii_uppercase().as_str())
        }
        None => language.eq_ignore_ascii_case("en"),
    };
    if letter { LETTER } else { A4 }
}

/// The words of a block of prose.
fn words_in(block: &Block) -> i64 {
    let count = |spans: &Vec<Span>| prose::count_words(&prose::plain(spans));
    match block {
        Block::Paragraph(spans) => count(spans),
        Block::Quote(paragraphs) => paragraphs.iter().map(count).sum(),
        Block::Verse(lines) => lines.iter().map(count).sum(),
        Block::SceneBreak => 0,
    }
}

/// The book's length as a manuscript gives it: rounded, since editing
/// will change it, to the hundred words, or for a novella to the five
/// hundred and for a novel to the thousand. A very short text is given
/// exactly.
fn length(words: i64) -> String {
    if words < 100 {
        let s = if words == 1 { "" } else { "s" };
        return format!("{words} word{s}");
    }
    let step = match words {
        ..17_500 => 100,
        17_500..40_000 => 500,
        _ => 1_000,
    };
    let rounded = (words + step / 2) / step * step;
    format!("about {} words", grouped(rounded))
}

/// A number with its thousands parted by commas: 80,000.
fn grouped(number: i64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (n, digit) in digits.chars().enumerate() {
        if n > 0 && (digits.len() - n).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A word or two of the title for the running head: what comes before a
/// colon or a dash, less an article at its start, and of a long title its
/// first two words.
fn title_words(title: &str) -> String {
    let main = title.split([':', '—', '–']).next().unwrap_or(title);
    let mut words: Vec<&str> = main.split_whitespace().collect();
    if words.len() > 1 && ["the", "a", "an"].contains(&words[0].to_lowercase().as_str()) {
        words.remove(0);
    }
    if words.len() > 3 {
        words.truncate(2);
    }
    // Not ending on an ampersand or the like.
    while words.len() > 1 && !words.last().is_some_and(|word| word.chars().any(char::is_alphanumeric)) {
        words.pop();
    }
    match words.join(" ") {
        words if words.is_empty() => title.trim().to_string(),
        words => words,
    }
}

/// A paragraph of the document.
struct Paragraph {
    style: &'static str,
    /// What it sets beyond its style, in the order Word's schema has it.
    set: String,
    runs: String,
    /// The properties of the section it ends, if it ends one.
    ends: Option<String>,
}

impl Paragraph {
    fn new(style: &'static str, runs: String) -> Paragraph {
        Paragraph {
            style,
            set: String::new(),
            runs,
            ends: None,
        }
    }

    fn xml(&self) -> String {
        format!(
            "<w:p><w:pPr><w:pStyle w:val=\"{}\"/>{}{}</w:pPr>{}</w:p>\n",
            self.style,
            self.set,
            self.ends.as_deref().unwrap_or_default(),
            self.runs
        )
    }
}

/// The first page's head: the contact block, single-spaced, with the
/// length on its first line at the right margin; then the title and the
/// byline, a little under halfway down the page.
fn first_page(contact: &[&str], length: &str, title: &str, author: Option<&str>, paper: Paper) -> Vec<Paragraph> {
    let mut page = Vec::new();
    match contact.split_first() {
        Some((first, rest)) => {
            let mut top = Paragraph::new(
                "Contact",
                format!("{}{}", run(first, false), run(&format!("\t{length}"), false)),
            );
            top.set = format!(
                "<w:tabs><w:tab w:val=\"right\" w:pos=\"{}\"/></w:tabs>",
                paper.width - 2 * INCH
            );
            page.push(top);
            page.extend(rest.iter().map(|line| Paragraph::new("Contact", run(line, false))));
        }
        None => {
            let mut top = Paragraph::new("Contact", run(length, false));
            top.set = "<w:jc w:val=\"right\"/>".to_string();
            page.push(top);
        }
    }
    // Shunn puts the title between a third and half of the way down.
    let above = INCH + page.len() as u32 * SINGLE;
    let drop = (paper.height * 5 / 12).saturating_sub(above).max(LINE);
    let mut heading = Paragraph::new("Title", run(title, false));
    heading.set = format!("<w:spacing w:before=\"{drop}\"/>");
    page.push(heading);
    if let Some(author) = author {
        page.push(Paragraph::new("Byline", run(&format!("by {author}"), false)));
    }
    page
}

/// The text: headings, prose and breaks. Each part and chapter opens a
/// page with an empty paragraph a third of the page high, then its
/// heading: Word drops the space asked for before a paragraph that opens
/// a page, but never the height of a line.
fn text_paragraphs(pieces: &[Piece]) -> Vec<Paragraph> {
    let mut out = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Part(name) => {
                out.push(Paragraph::new("Opening", String::new()));
                out.push(Paragraph::new("Heading1", run(name, false)));
            }
            // A chapter in a part is a level below it, so a reader's list
            // of headings nests as the book does.
            Piece::Chapter { name, in_part } => {
                let style = if *in_part { "Heading2" } else { "Heading1" };
                out.push(Paragraph::new("Opening", String::new()));
                out.push(Paragraph::new(style, run(name, false)));
            }
            Piece::Break => out.push(Paragraph::new("SceneBreak", run("#", false))),
            Piece::Block(block) => out.extend(block_paragraphs(block)),
        }
    }
    out
}

fn block_paragraphs(block: &Block) -> Vec<Paragraph> {
    match block {
        Block::Paragraph(spans) => vec![Paragraph::new("BodyText", runs(spans))],
        Block::Quote(paragraphs) => paragraphs
            .iter()
            .map(|spans| Paragraph::new("BlockText", runs(spans)))
            .collect(),
        // One paragraph, its lines kept apart by line breaks with their
        // indents kept, and a blank line between stanzas.
        Block::Verse(lines) => {
            let stanzas: Vec<String> = stanzas(lines)
                .iter()
                .map(|stanza| {
                    let lines: Vec<String> = stanza
                        .iter()
                        .map(|line| line.iter().map(|span| run(&span.text, span.emphasis)).collect())
                        .collect();
                    lines.join(BREAK)
                })
                .collect();
            vec![Paragraph::new("Verse", stanzas.join(&BREAK.repeat(2)))]
        }
        Block::SceneBreak => vec![Paragraph::new("SceneBreak", run("#", false))],
    }
}

/// A line break inside a paragraph.
const BREAK: &str = "<w:r><w:br/></w:r>";

/// A paragraph's runs, without the spaces at its two ends.
fn runs(spans: &[Span]) -> String {
    let mut texts: Vec<(&str, bool)> = spans.iter().map(|span| (span.text.as_str(), span.emphasis)).collect();
    for text in texts.iter_mut() {
        text.0 = text.0.trim_start();
        if !text.0.is_empty() {
            break;
        }
    }
    for text in texts.iter_mut().rev() {
        text.0 = text.0.trim_end();
        if !text.0.is_empty() {
            break;
        }
    }
    texts.iter().map(|(text, italic)| run(text, *italic)).collect()
}

/// Text as Word's runs, in italics or not. A tab is an element of its own
/// in Word, not a character of the text.
fn run(text: &str, italic: bool) -> String {
    let style = if italic { "<w:rPr><w:i/></w:rPr>" } else { "" };
    let mut out = String::new();
    for (n, piece) in text.split('\t').enumerate() {
        if n > 0 {
            out.push_str(&format!("<w:r>{style}<w:tab/></w:r>"));
        }
        if !piece.is_empty() {
            out.push_str(&format!(
                "<w:r>{style}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
                xml::text(piece)
            ));
        }
    }
    out
}

/// Which section of the document a section's properties are for.
#[derive(Clone, Copy)]
enum Layout {
    /// A novel's title page: no running head.
    TitlePage,
    /// A novel's text: the running head, and pages numbered from 1.
    Novel,
    /// A short story, all one section: the running head on every page but
    /// the first.
    Story,
}

/// A section's properties: its running head, paper and margins, and how
/// its pages are numbered, in the order Word's schema has them.
fn section(paper: Paper, layout: Layout) -> String {
    let head = match layout {
        Layout::TitlePage => "",
        Layout::Novel | Layout::Story => "<w:headerReference w:type=\"default\" r:id=\"rId3\"/>",
    };
    let numbering = match layout {
        Layout::Novel => "<w:pgNumType w:start=\"1\"/>",
        _ => "",
    };
    let first_page = match layout {
        Layout::Story => "<w:titlePg/>",
        _ => "",
    };
    format!(
        "<w:sectPr>{head}<w:pgSz w:w=\"{}\" w:h=\"{}\"/>\
         <w:pgMar w:top=\"{INCH}\" w:right=\"{INCH}\" w:bottom=\"{INCH}\" w:left=\"{INCH}\" \
         w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>{numbering}{first_page}</w:sectPr>",
        paper.width, paper.height
    )
}

fn document(paragraphs: &[Paragraph], last_section: &str) -> String {
    let mut out = format!("{DECLARATION}<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\">\n<w:body>\n");
    for paragraph in paragraphs {
        out.push_str(&paragraph.xml());
    }
    out.push_str(last_section);
    out.push_str("\n</w:body>\n</w:document>\n");
    out
}

/// The running head: its words, then the page's number.
fn header(words: &str) -> String {
    format!(
        "{DECLARATION}<w:hdr xmlns:w=\"{W}\">\n<w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr>{}\
         <w:fldSimple w:instr=\" PAGE \"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>\n</w:hdr>\n",
        run(words, false)
    )
}

/// The styles. Every one is Times New Roman at 12 points in black, as the
/// guides ask, headings included; they differ only in where they sit. The
/// built-in names are used where Word has one, so a converter or a
/// reader's list of headings knows a chapter for a chapter.
fn styles(lang: Option<&str>, paper: Paper) -> String {
    let lang = lang
        .map(|lang| format!("<w:lang w:val=\"{}\"/>", xml::attribute(lang)))
        .unwrap_or_default();
    // A part or chapter heading stands below an empty paragraph as tall
    // as a third of the page, less the margin above it.
    let low = paper.height / 3 - INCH;
    let heading = |id: &str, name: &str, level: u32| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/>\
             <w:next w:val=\"BodyText\"/><w:qFormat/><w:pPr><w:keepNext/>\
             <w:spacing w:after=\"{LINE}\"/><w:jc w:val=\"center\"/><w:outlineLvl w:val=\"{level}\"/>\
             </w:pPr></w:style>\n"
        )
    };
    let plain = |id: &str, name: &str, properties: &str| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/>\
             <w:qFormat/><w:pPr>{properties}</w:pPr></w:style>\n"
        )
    };
    let mut out = format!(
        "{DECLARATION}<w:styles xmlns:w=\"{W}\">\n<w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\" w:eastAsia=\"Times New Roman\" \
         w:cs=\"Times New Roman\"/><w:color w:val=\"000000\"/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/>{lang}\
         </w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"0\" w:line=\"{LINE}\" w:lineRule=\"auto\"/>\
         </w:pPr></w:pPrDefault></w:docDefaults>\n\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\n"
    );
    out.push_str(&plain("BodyText", "Body Text", "<w:ind w:firstLine=\"720\"/>"));
    out.push_str(&plain(
        "Opening",
        "Chapter Opening",
        &format!("<w:keepNext/><w:pageBreakBefore/><w:spacing w:line=\"{low}\" w:lineRule=\"exact\"/>"),
    ));
    out.push_str(&heading("Heading1", "heading 1", 0));
    out.push_str(&heading("Heading2", "heading 2", 1));
    out.push_str(&plain(
        "Contact",
        "Contact",
        "<w:spacing w:line=\"240\" w:lineRule=\"auto\"/>",
    ));
    out.push_str(&plain("Title", "Title", "<w:jc w:val=\"center\"/>"));
    out.push_str(&plain("Byline", "Byline", "<w:jc w:val=\"center\"/>"));
    out.push_str(&plain("BlockText", "Block Text", "<w:ind w:left=\"720\"/>"));
    out.push_str(&plain("Verse", "Verse", "<w:ind w:left=\"720\"/>"));
    out.push_str(&plain("SceneBreak", "Scene Break", "<w:jc w:val=\"center\"/>"));
    out.push_str(&plain("End", "End", "<w:jc w:val=\"center\"/>"));
    out.push_str(&plain(
        "Header",
        "header",
        "<w:spacing w:line=\"240\" w:lineRule=\"auto\"/><w:jc w:val=\"right\"/>",
    ));
    out.push_str("</w:styles>\n");
    out
}

/// The document's properties: its title, author, description, keywords,
/// categories, language, the draft it is, and its date, which is the
/// draft's. (OUT-005)
fn core(set: &Manuscript, author: Option<&str>) -> String {
    let time = Civil::of(set.made).iso();
    let mut out = format!(
        "{DECLARATION}<cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n<dc:title>{}</dc:title>\n",
        xml::text(&set.title)
    );
    if let Some(author) = author {
        out.push_str(&format!("<dc:creator>{}</dc:creator>\n", xml::text(author)));
    }
    let details = &set.details;
    if let Some(description) = &details.description {
        out.push_str(&format!(
            "<dc:description>{}</dc:description>\n",
            xml::text(description)
        ));
    }
    // Word and the file managers read a list here parted by semicolons.
    if !details.keywords.is_empty() {
        let keywords = details.keywords.join("; ");
        out.push_str(&format!("<cp:keywords>{}</cp:keywords>\n", xml::text(&keywords)));
    }
    if !details.categories.is_empty() {
        let categories = details.categories.join("; ");
        out.push_str(&format!("<cp:category>{}</cp:category>\n", xml::text(&categories)));
    }
    if let Some(lang) = &set.lang {
        out.push_str(&format!("<dc:language>{}</dc:language>\n", xml::text(lang)));
    }
    out.push_str(&format!("<cp:version>{}</cp:version>\n", xml::text(&set.stamp)));
    out.push_str(&format!(
        "<dcterms:created xsi:type=\"dcterms:W3CDTF\">{time}</dcterms:created>\n\
         <dcterms:modified xsi:type=\"dcterms:W3CDTF\">{time}</dcterms:modified>\n</cp:coreProperties>\n"
    ));
    out
}

/// What made the document, and its length.
fn app(words: i64) -> String {
    format!(
        "{DECLARATION}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">\
         {MARK}<Words>{words}</Words></Properties>\n"
    )
}

const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>
<Default Extension=\"xml\" ContentType=\"application/xml\"/>
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>
<Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>
<Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>
<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>
<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>
</Types>
";

const PACKAGE_RELATIONSHIPS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>
<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>
</Relationships>
";

/// The document's relationships; `rId3`, the running head, is named by
/// the sections that carry it.
const DOCUMENT_RELATIONSHIPS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>
<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/>
</Relationships>
";

/// Tab stops every half inch, and the current Word's way of laying out,
/// so Word opens the file as one of its own rather than in compatibility
/// mode.
const SETTINGS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">
<w:defaultTabStop w:val=\"720\"/>
<w:characterSpacingControl w:val=\"doNotCompress\"/>
<w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat>
</w:settings>
";

/// What is wrong with the files of a DOCX: a part that is not well-formed
/// XML, a part with no content type, or a relationship that points at
/// nothing. Empty for a sound one. This is not Word's own check, which CI
/// runs; it catches what a slip in storypnt's own code would break.
pub fn problems(files: &[(String, Vec<u8>)]) -> Vec<String> {
    let mut problems = Vec::new();
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    let mut parsed = Vec::new();
    for (name, bytes) in files {
        match std::str::from_utf8(bytes)
            .map_err(|error| error.to_string())
            .and_then(xml::parse)
        {
            Ok(root) => parsed.push((name.as_str(), root)),
            Err(error) => problems.push(format!("`{name}` is not well-formed XML: {error}")),
        }
    }
    let part = |name: &str| parsed.iter().find(|(part, _)| *part == name).map(|(_, root)| root);

    let Some(types) = part("[Content_Types].xml") else {
        problems.push("there is no `[Content_Types].xml`".to_string());
        return problems;
    };
    let defaults: Vec<&str> = types
        .find("Default")
        .iter()
        .filter_map(|default| default.attribute("Extension"))
        .collect();
    let overrides: Vec<&str> = types
        .find("Override")
        .iter()
        .filter_map(|typed| typed.attribute("PartName"))
        .map(|name| name.trim_start_matches('/'))
        .collect();
    for name in names.iter().filter(|name| **name != "[Content_Types].xml") {
        let ending = name.rsplit('.').next().unwrap_or_default();
        if !overrides.contains(name) && !defaults.contains(&ending) {
            problems.push(format!("`{name}` has no content type"));
        }
    }
    for name in &overrides {
        if !names.contains(name) {
            problems.push(format!("`{name}` is given a content type but is not in the archive"));
        }
    }

    for (name, root) in parsed.iter().filter(|(name, _)| name.ends_with(".rels")) {
        // `word/_rels/document.xml.rels` holds the relationships of
        // `word/document.xml`, whose targets are found from `word/`.
        let folder = name.split("_rels/").next().unwrap_or_default();
        for relationship in root.find("Relationship") {
            let target = relationship.attribute("Target").unwrap_or_default();
            if !names.contains(&format!("{folder}{target}").as_str()) {
                problems.push(format!(
                    "`{name}` points to `{folder}{target}`, which is not in the archive"
                ));
            }
        }
    }
    if let (Some(document), Some(relationships)) = (part("word/document.xml"), part("word/_rels/document.xml.rels")) {
        let ids: Vec<&str> = relationships
            .find("Relationship")
            .iter()
            .filter_map(|relationship| relationship.attribute("Id"))
            .collect();
        for element in document.all() {
            if let Some(id) = element.attribute("r:id").filter(|id| !ids.contains(id)) {
                problems.push(format!(
                    "`word/document.xml` names the relationship `{id}`, which there is not"
                ));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paper_is_letter_where_the_language_is_that_of_a_country_using_it() {
        for lang in [
            None,
            Some("en"),
            Some("en-US"),
            Some("en-CA"),
            Some("es-MX"),
            Some("es-419"),
        ] {
            assert_eq!(paper(lang), LETTER, "{lang:?}");
        }
        for lang in [Some("en-GB"), Some("en-AU"), Some("fr"), Some("de"), Some("zh-Hant-TW")] {
            assert_eq!(paper(lang), A4, "{lang:?}");
        }
    }

    #[test]
    fn the_length_is_rounded_as_the_guides_round_it() {
        assert_eq!(length(0), "0 words");
        assert_eq!(length(1), "1 word");
        assert_eq!(length(76), "76 words");
        assert_eq!(length(1_234), "about 1,200 words");
        assert_eq!(length(17_449), "about 17,400 words");
        assert_eq!(length(23_260), "about 23,500 words");
        assert_eq!(length(81_499), "about 81,000 words");
        assert_eq!(length(81_500), "about 82,000 words");
        assert_eq!(length(1_250_000), "about 1,250,000 words");
    }

    #[test]
    fn the_running_head_takes_a_word_or_two_of_the_title() {
        assert_eq!(title_words("The Salt Stair: a “novel”"), "Salt Stair");
        assert_eq!(title_words("Ledger & Lies"), "Ledger & Lies");
        assert_eq!(title_words("A Long Way Down to the River"), "Long Way");
        assert_eq!(title_words("Tides — A Novel"), "Tides");
        assert_eq!(title_words("Salt & Other Stories of the Quay"), "Salt");
        assert_eq!(title_words("The"), "The");
    }

    #[test]
    fn runs_keep_italics_and_tabs_and_lose_the_spaces_at_the_ends() {
        let spans = [
            Span {
                text: "  She ".to_string(),
                emphasis: false,
            },
            Span {
                text: "ran".to_string(),
                emphasis: true,
            },
            Span {
                text: " & <fell>\tdown. ".to_string(),
                emphasis: false,
            },
        ];
        assert_eq!(
            runs(&spans),
            "<w:r><w:t xml:space=\"preserve\">She </w:t></w:r>\
             <w:r><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">ran</w:t></w:r>\
             <w:r><w:t xml:space=\"preserve\"> &amp; &lt;fell&gt;</w:t></w:r>\
             <w:r><w:tab/></w:r><w:r><w:t xml:space=\"preserve\">down.</w:t></w:r>"
        );
    }
}
