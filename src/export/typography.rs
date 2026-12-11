//! Typography, set as a book goes out and never kept: the quotation marks
//! a book's language uses in place of straight ones, apostrophes, dashes
//! and ellipses. What the author typed stays as typed in the story.
//! (OUT-006)
//!
//! Only what a typewriter could not type is changed. A curly quote, a dash
//! or an ellipsis the author typed already is left as it is.

use crate::prose::{Block, Span};

/// The marks a language quotes with: an outer pair, and a pair for a
/// quotation inside a quotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marks {
    pub open: char,
    pub close: char,
    pub open_inner: char,
    pub close_inner: char,
    /// French sets a narrow space that does not break inside its
    /// guillemets, and before `;`, `:`, `!` and `?`.
    pub french: bool,
}

/// The space French typography puts inside guillemets and before high
/// punctuation: narrow, and never broken across lines.
const NARROW: char = '\u{202f}';

impl Marks {
    /// The marks of the language `lang` names (a tag such as `en-GB` or
    /// `de`), and English's for any other or none.
    pub fn of(lang: Option<&str>) -> Marks {
        let primary = lang.map(crate::language::primary).unwrap_or_default();
        let marks = |open, close, open_inner, close_inner| Marks {
            open,
            close,
            open_inner,
            close_inner,
            french: false,
        };
        match primary.as_str() {
            "de" => marks('„', '“', '‚', '‘'),
            "fr" => Marks {
                french: true,
                ..marks('«', '»', '“', '”')
            },
            "es" | "it" | "pt" | "ca" => marks('«', '»', '“', '”'),
            "sv" | "fi" => marks('”', '”', '’', '’'),
            "da" => marks('»', '«', '›', '‹'),
            // Bokmål, Nynorsk, and Norwegian without saying which.
            "nb" | "nn" | "no" => marks('«', '»', '‘', '’'),
            "pl" => marks('„', '”', '‚', '’'),
            _ => marks('“', '”', '‘', '’'),
        }
    }
}

/// Every block's text set in `marks`, a paragraph at a time: a quotation
/// opened in one paragraph and never closed does not run into the next.
pub fn blocks(blocks: &[Block], marks: &Marks) -> Vec<Block> {
    blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(spans) => Block::Paragraph(spans_set(spans, marks)),
            Block::Quote(paragraphs) => Block::Quote(paragraphs.iter().map(|spans| spans_set(spans, marks)).collect()),
            Block::Verse(lines) => Block::Verse(lines.iter().map(|line| spans_set(line, marks)).collect()),
            Block::SceneBreak => Block::SceneBreak,
        })
        .collect()
}

/// A heading or a title set in `marks`.
pub fn line(text: &str, marks: &Marks) -> String {
    let mut setter = Setter::new(marks);
    setter.set(text)
}

/// A paragraph's runs set in `marks`, reading across the runs, so a quote
/// that opens before an italic word closes after it.
fn spans_set(spans: &[Span], marks: &Marks) -> Vec<Span> {
    let mut setter = Setter::new(marks);
    spans
        .iter()
        .map(|span| Span {
            text: setter.set(&span.text),
            emphasis: span.emphasis,
        })
        .collect()
}

/// Words that begin with a dropped letter, whose apostrophe is never an
/// opening quotation mark.
const ELIDED: &[&str] = &[
    "tis", "twas", "twere", "twill", "em", "cause", "til", "till", "n", "round", "bout", "nuff", "ere",
];

/// Sets text, carrying what it has read from one run to the next.
struct Setter<'m> {
    marks: &'m Marks,
    /// The character before the one being read: as typed, but for a
    /// quotation mark, as set, so that a mark just opened is seen as one.
    before: Option<char>,
    /// Whether a quotation, or one inside it, is open.
    outer_open: bool,
    inner_open: bool,
}

impl<'m> Setter<'m> {
    fn new(marks: &'m Marks) -> Setter<'m> {
        Setter {
            marks,
            before: None,
            outer_open: false,
            inner_open: false,
        }
    }

    fn set(&mut self, text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while at < chars.len() {
            let c = chars[at];
            // What this character is set as, when it opens a quotation.
            let mut opened = None;
            let next = chars.get(at + 1).copied();
            // A mark with a space or an opening before it and a word after
            // it opens; one with a word before it and a space or a stop
            // after it closes. Typed with spaces both sides, as French is,
            // it opens if none is open.
            let space_before = self.before.is_none_or(|before| {
                before.is_whitespace() || "([{—–-/".contains(before) || is_opening(before, self.marks)
            });
            let space_after = next.is_none_or(|next| next.is_whitespace() || ".,;:!?)]}…".contains(next));
            match c {
                '"' => {
                    let opens = match (space_before, space_after) {
                        (true, false) => true,
                        (false, true) => false,
                        _ => !self.outer_open,
                    };
                    self.outer_open = opens;
                    if opens {
                        out.push(self.marks.open);
                        opened = Some(self.marks.open);
                        if self.marks.french {
                            out.push(NARROW);
                            at += skip_spaces(&chars, at + 1);
                        }
                    } else {
                        if self.marks.french {
                            trim_trailing_spaces(&mut out);
                            out.push(NARROW);
                        }
                        out.push(self.marks.close);
                    }
                }
                '\'' => {
                    let word: String = chars[at + 1..].iter().take_while(|c| c.is_alphanumeric()).collect();
                    let elided = ELIDED.contains(&word.to_lowercase().as_str())
                        || word.chars().next().is_some_and(|c| c.is_ascii_digit());
                    // As with `"`: before a word it opens, and alone, with
                    // a space or an end on each side (before italics, or an
                    // ellipsis), it opens if none is open.
                    let opens = space_before && !elided && (!space_after || !self.inner_open);
                    if opens {
                        out.push(self.marks.open_inner);
                        opened = Some(self.marks.open_inner);
                        self.inner_open = true;
                    } else if self.inner_open && next.is_none_or(|next| !next.is_alphanumeric()) {
                        out.push(self.marks.close_inner);
                        self.inner_open = false;
                    } else {
                        out.push('’');
                    }
                }
                '-' if next == Some('-') => {
                    // Two hyphens or three: a dash.
                    out.push('—');
                    at += 1;
                    if chars.get(at + 1) == Some(&'-') {
                        at += 1;
                    }
                }
                '-' if self.before == Some(' ') && next == Some(' ') => out.push('–'),
                '.' if next == Some('.') && chars.get(at + 2) == Some(&'.') => {
                    out.push('…');
                    at += 2;
                }
                ' ' if self.marks.french && next.is_some_and(|next| ";:!?".contains(next)) => out.push(NARROW),
                c => out.push(c),
            }
            self.before = Some(opened.unwrap_or(chars[at]));
            at += 1;
        }
        out
    }
}

/// Whether `c` opens a quotation in these marks, so what follows it opens
/// too. Swedish and Finnish open and close with the same mark, and those
/// marks count only as closing.
fn is_opening(c: char, marks: &Marks) -> bool {
    (c == marks.open && marks.open != marks.close) || (c == marks.open_inner && marks.open_inner != marks.close_inner)
}

/// How many spaces follow `from`, to be passed over.
fn skip_spaces(chars: &[char], from: usize) -> usize {
    chars[from..].iter().take_while(|c| **c == ' ').count()
}

fn trim_trailing_spaces(out: &mut String) {
    while out.ends_with(' ') {
        out.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prose;

    fn english(text: &str) -> String {
        line(text, &Marks::of(Some("en-GB")))
    }

    #[test]
    fn straight_quotes_curl_by_where_they_stand() {
        assert_eq!(english("\"Come in,\" she said."), "“Come in,” she said.");
        assert_eq!(
            english("He said, \"It's 'Bram' to you.\""),
            "He said, “It’s ‘Bram’ to you.”"
        );
        assert_eq!(english("(\"Quiet.\")"), "(“Quiet.”)");
        assert_eq!(english("the boys' boat"), "the boys’ boat");
        assert_eq!(
            english("rock 'n' roll in the '90s, 'tis said"),
            "rock ’n’ roll in the ’90s, ’tis said"
        );
        assert_eq!(english("“Already curled,” she said"), "“Already curled,” she said");
    }

    #[test]
    fn hyphens_become_dashes_and_dots_an_ellipsis() {
        assert_eq!(english("Wait--no. Yes---go."), "Wait—no. Yes—go.");
        assert_eq!(english("dawn - and then dusk"), "dawn – and then dusk");
        assert_eq!(english("a well-kept, 1914-1918 war"), "a well-kept, 1914-1918 war");
        assert_eq!(english("And then..."), "And then…");
    }

    #[test]
    fn each_language_quotes_in_its_own_marks() {
        let set = |lang: &str, text: &str| line(text, &Marks::of(Some(lang)));
        assert_eq!(set("de", "\"Komm 'rein'!\""), "„Komm ‚rein‘!“");
        assert_eq!(
            set("fr", "Il dit : \" Viens ! \""),
            "Il dit\u{202f}: «\u{202f}Viens\u{202f}!\u{202f}»"
        );
        assert_eq!(set("es", "\"Ven\", dijo."), "«Ven», dijo.");
        assert_eq!(set("sv", "\"Kom\", sa hon."), "”Kom”, sa hon.");
        assert_eq!(set("nb", "\"Kom 'inn'\", sa hun."), "«Kom ‘inn’», sa hun.");
        assert_eq!(set("xx", "\"Come\""), "“Come”");
    }

    #[test]
    fn a_quote_reads_across_italics_and_closes_by_the_paragraph() {
        let blocks_of = |text: &str| blocks(&prose::parse(text), &Marks::of(Some("en")));
        let set = blocks_of("\"*Run*,\" she said.\n\n'Unclosed\n\n'Next'");
        let texts: Vec<String> = set
            .iter()
            .map(|block| match block {
                Block::Paragraph(spans) => spans.iter().map(|span| span.text.as_str()).collect(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(texts, ["“Run,” she said.", "‘Unclosed", "‘Next’"]);
    }
}
