//! Prose as storypnt keeps it: plain text with a small part of Markdown,
//! set out for authors in the README under "Writing prose". (TEXT-007)
//!
//! - A blank line ends a paragraph. The line breaks inside a paragraph are
//!   where an editor wrapped it, and are not kept.
//! - `*words*` or `_words_` is emphasis, set in italics. Doubled marks
//!   (`**words**`) read the same way.
//! - A line of three or more `*`, `-` or `_`, alone, is a scene break.
//! - Lines that start with `>` are a quoted block: a letter, a sign.
//! - Lines that start with `|` are verse, or any lines whose breaks must be
//!   kept as written.
//! - A `\` before `*`, `_`, `>`, `|` or `\` keeps that character as itself.
//!
//! Nothing else is markup: no headings, lists, links or code. A model is
//! asked for the same, so whoever wrote a scene, it reads the same way, and
//! the exports can set it properly. Pure.

/// A block of a scene.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Paragraph(Vec<Span>),
    /// A quoted block, made of its own paragraphs.
    Quote(Vec<Vec<Span>>),
    /// Lines kept as written. An empty one is the gap between stanzas.
    Verse(Vec<Vec<Span>>),
    SceneBreak,
}

/// A run of text, in italics or not.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub emphasis: bool,
}

/// What one line of the source is.
enum Source<'a> {
    Blank,
    Break,
    Quote(&'a str),
    Verse(&'a str),
    Text(&'a str),
}

fn source(line: &str) -> Source<'_> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Source::Blank;
    }
    if is_scene_break(trimmed) {
        return Source::Break;
    }
    let start = line.trim_start();
    if let Some(rest) = start.strip_prefix('>') {
        return Source::Quote(rest.strip_prefix(' ').unwrap_or(rest));
    }
    if let Some(rest) = start.strip_prefix('|') {
        return Source::Verse(rest.strip_prefix(' ').unwrap_or(rest));
    }
    Source::Text(line)
}

/// Three or more of one of `*`, `-` or `_`, with nothing else but spaces.
/// Every line is asked, so a line of words is answered at its first letter.
fn is_scene_break(trimmed: &str) -> bool {
    let mut marks = trimmed.chars().filter(|c| *c != ' ');
    let Some(first) = marks.next().filter(|c| ['*', '-', '_'].contains(c)) else {
        return false;
    };
    let mut count = 1;
    for c in marks {
        if c != first {
            return false;
        }
        count += 1;
    }
    count >= 3
}

/// A scene's text as blocks.
pub fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    // The block being gathered: its kind, and its lines so far.
    let mut paragraph: Vec<&str> = Vec::new();
    let mut quote: Vec<Vec<&str>> = Vec::new();
    let mut verse: Vec<&str> = Vec::new();

    fn flush(blocks: &mut Vec<Block>, paragraph: &mut Vec<&str>, quote: &mut Vec<Vec<&str>>, verse: &mut Vec<&str>) {
        if !paragraph.is_empty() {
            blocks.push(Block::Paragraph(spans(&paragraph.join(" "))));
            paragraph.clear();
        }
        if !quote.is_empty() {
            let paragraphs = quote
                .iter()
                .filter(|lines| !lines.is_empty())
                .map(|lines| spans(&lines.join(" ")))
                .collect();
            blocks.push(Block::Quote(paragraphs));
            quote.clear();
        }
        if !verse.is_empty() {
            blocks.push(Block::Verse(verse.iter().map(|line| spans(line)).collect()));
            verse.clear();
        }
    }

    for line in text.lines() {
        match source(line) {
            Source::Blank => flush(&mut blocks, &mut paragraph, &mut quote, &mut verse),
            Source::Break => {
                flush(&mut blocks, &mut paragraph, &mut quote, &mut verse);
                blocks.push(Block::SceneBreak);
            }
            Source::Quote(rest) => {
                if quote.is_empty() {
                    flush(&mut blocks, &mut paragraph, &mut quote, &mut verse);
                    quote.push(Vec::new());
                }
                if rest.trim().is_empty() {
                    // `>` alone parts two paragraphs of the quote.
                    quote.push(Vec::new());
                } else if let Some(last) = quote.last_mut() {
                    last.push(rest.trim());
                }
            }
            Source::Verse(rest) => {
                if verse.is_empty() {
                    flush(&mut blocks, &mut paragraph, &mut quote, &mut verse);
                }
                verse.push(rest.trim_end());
            }
            Source::Text(line) => {
                if !quote.is_empty() || !verse.is_empty() {
                    flush(&mut blocks, &mut paragraph, &mut quote, &mut verse);
                }
                paragraph.push(line.trim());
            }
        }
    }
    flush(&mut blocks, &mut paragraph, &mut quote, &mut verse);
    blocks
}

/// The runs of a line or paragraph, with its emphasis found and its
/// escapes taken out.
pub fn spans(text: &str) -> Vec<Span> {
    // Most prose has no marks at all, and reads as it is written: a
    // search through the whole book reads every paragraph of it.
    if !text.contains(['*', '_', '\\']) {
        let mut found = Vec::new();
        push(&mut found, text.to_string(), false);
        return found;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut found: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c == '\\' && at + 1 < chars.len() && "*_>|\\".contains(chars[at + 1]) {
            plain.push(chars[at + 1]);
            at += 2;
            continue;
        }
        // A doubled mark (`**`, `__`) is read as emphasis too, so that
        // bold from a model does not leave stray marks on the page.
        let width = if chars.get(at + 1) == Some(&c) { 2 } else { 1 };
        if (c == '*' || c == '_')
            && opens(&chars, at, width)
            && let Some(close) = closing(&chars, at, width)
        {
            push(&mut found, std::mem::take(&mut plain), false);
            let inner: String = chars[at + width..close].iter().collect();
            for span in spans(&inner) {
                push(&mut found, span.text, true);
            }
            at = close + width;
            continue;
        }
        plain.push(c);
        at += 1;
    }
    push(&mut found, plain, false);
    found
}

/// Add a run, joining it to the last if that reads the same way.
fn push(found: &mut Vec<Span>, text: String, emphasis: bool) {
    if text.is_empty() {
        return;
    }
    match found.last_mut() {
        Some(last) if last.emphasis == emphasis => last.text.push_str(&text),
        _ => found.push(Span { text, emphasis }),
    }
}

/// Whether the `width` marks at `at` can open emphasis: a word starts right
/// after them, and an `_` is not inside a word (`snake_case` is not
/// emphasis).
fn opens(chars: &[char], at: usize, width: usize) -> bool {
    let next = chars.get(at + width).copied();
    let before = at.checked_sub(1).map(|i| chars[i]);
    let starts_word = next.is_some_and(|c| !c.is_whitespace() && c != chars[at]);
    let inside_word = chars[at] == '_' && before.is_some_and(char::is_alphanumeric);
    starts_word && !inside_word
}

/// Where the emphasis opened at `at` closes: the next as many of the same
/// mark that end a word and, for `_`, are not inside one.
fn closing(chars: &[char], at: usize, width: usize) -> Option<usize> {
    let mark = chars[at];
    let mut i = at + width + 1;
    while i + width <= chars.len() {
        if chars[i] == '\\' {
            i += 2;
            continue;
        }
        if chars[i..i + width].iter().all(|c| *c == mark) {
            let ends_word = !chars[i - 1].is_whitespace();
            let inside_word = mark == '_' && chars.get(i + width).is_some_and(|c| c.is_alphanumeric());
            if ends_word && !inside_word {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Words in a piece of prose: runs of letters or digits, with the
/// apostrophes and hyphens inside a word kept in it, and the accents.
pub fn count_words(text: &str) -> i64 {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’' || c == '-' || is_accent(c)))
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count() as i64
}

/// Whether `c` is an accent written apart from the letter before it, as
/// some editors and file systems write `ë`: `e`, then a combining
/// diaeresis. It is part of the word its letter is in.
pub fn is_accent(c: char) -> bool {
    matches!(
        c,
        '\u{300}'..='\u{36F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}'
    )
}

/// The words of a run of spans, without their markup.
pub fn plain(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(spans: &[Span]) -> Vec<(&str, bool)> {
        spans.iter().map(|span| (span.text.as_str(), span.emphasis)).collect()
    }

    #[test]
    fn lines_run_together_into_paragraphs_and_a_blank_line_parts_them() {
        let blocks = parse("The quay had not\nfinished falling.\n\nShe ran.\n");
        assert_eq!(blocks.len(), 2);
        let Block::Paragraph(first) = &blocks[0] else {
            panic!("{blocks:?}")
        };
        assert_eq!(plain(first), "The quay had not finished falling.");
    }

    #[test]
    fn emphasis_with_stars_or_underscores_but_not_inside_a_word() {
        assert_eq!(
            text(&spans("She *would* not, _could_ not.")),
            [
                ("She ", false),
                ("would", true),
                (" not, ", false),
                ("could", true),
                (" not.", false)
            ]
        );
        assert_eq!(text(&spans("snake_case_name")), [("snake_case_name", false)]);
        assert_eq!(text(&spans("2 * 3 * 4")), [("2 * 3 * 4", false)]);
        assert_eq!(text(&spans("a lone *star")), [("a lone *star", false)]);
        assert_eq!(text(&spans(r"a \*kept\* star")), [("a *kept* star", false)]);
        assert_eq!(text(&spans("**Closed.**")), [("Closed.", true)]);
    }

    #[test]
    fn scene_breaks_quotes_and_verse() {
        let blocks = parse(
            "Before.\n\n* * *\n\nAfter.\n> Dear Mira,\n> come home.\n>\n> O.\n\n| The tide goes out,\n| the tide comes in.\n|\n| And so.\n---\n",
        );
        assert_eq!(blocks[1], Block::SceneBreak);
        let Block::Quote(paragraphs) = &blocks[3] else {
            panic!("{blocks:?}")
        };
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(plain(&paragraphs[0]), "Dear Mira, come home.");
        let Block::Verse(lines) = &blocks[4] else {
            panic!("{blocks:?}")
        };
        let lines: Vec<String> = lines.iter().map(|line| plain(line)).collect();
        assert_eq!(lines, ["The tide goes out,", "the tide comes in.", "", "And so."]);
        assert_eq!(blocks[5], Block::SceneBreak);
        assert_eq!(blocks.len(), 6);
    }

    #[test]
    fn a_dash_line_of_two_is_words_not_a_break() {
        let blocks = parse("--\n");
        assert_eq!(
            blocks,
            [Block::Paragraph(vec![Span {
                text: "--".to_string(),
                emphasis: false
            }])]
        );
    }
}
