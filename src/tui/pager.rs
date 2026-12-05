//! Reading prose in a pane: the text set out as prose (TEXT-007), wrapped to
//! the pane's width and scrolled with the usual motions. Emphasis is shown
//! in italics, a quoted block set in, verse kept line by line and a scene
//! break centred. Nothing here edits; `e` hands the text to the author's
//! editor. (EDIT-001)
//!
//! A brief is read here too, line by line as written rather than as prose:
//! its lines and indents carry its shape. (GEN-002)

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::text;
use super::theme::Theme;
use crate::prose::{self, Block, Span};

#[derive(Default)]
pub struct Pager {
    text: String,
    /// The text is read line by line as written, not as prose.
    plain: bool,
    /// A line under the text: which version this is, and its length.
    pub footer: String,
    /// A line above the footer, in a warning colour: why a scene is stale.
    pub note: String,
    /// The first line drawn.
    top: usize,
    /// How many lines fitted when last drawn, and how many there were.
    height: usize,
    total: usize,
    /// How wide the lines were when last drawn.
    width: usize,
}

impl Pager {
    /// Show `text` as prose. The place read to is kept when it is the
    /// same text.
    pub fn load(&mut self, text: String, footer: String) {
        if text != self.text {
            self.top = 0;
        }
        self.text = text;
        self.plain = false;
        self.footer = footer;
        self.note = String::new();
    }

    /// Show `text` line by line as it is written: a brief.
    pub fn load_plain(&mut self, text: String, footer: String) {
        self.load(text, footer);
        self.plain = true;
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn scroll(&mut self, delta: isize) {
        let last = self.total.saturating_sub(self.height.max(1));
        self.top = self.top.saturating_add_signed(delta).min(last);
    }

    /// Put `line` at the top, or the end of the text if it is past it:
    /// `G` asks for the last line as the largest number there is.
    pub fn go_to(&mut self, line: usize) {
        let last = self.total.saturating_sub(self.height.max(1));
        self.top = line.min(last);
    }

    pub fn half_page(&self) -> isize {
        (self.height / 2).max(1) as isize
    }

    /// The first line drawn.
    pub fn top(&self) -> usize {
        self.top
    }

    /// The words of each line as last drawn: what `/` searches while
    /// reading. A line's number is where `go_to` takes it.
    pub fn search_lines(&self) -> Vec<String> {
        let lines = if self.plain {
            lay_out_plain(&self.text, self.width.max(1))
        } else {
            lay_out(&self.text, self.width.max(1))
        };
        lines
            .into_iter()
            .map(|line| line.runs.into_iter().map(|(words, _)| words).collect())
            .collect()
    }

    pub fn draw(&mut self, area: Rect, buf: &mut Buffer, empty: &str, theme: &Theme) {
        if area.width < 3 || area.height == 0 {
            return;
        }
        let room = area.width.saturating_sub(2) as usize;
        // Under the text, after a blank line: the note, wrapped to three
        // lines at most, then the footer.
        let mut below: Vec<(String, _)> = lay_out_plain(&self.note, room)
            .into_iter()
            .take(NOTE_LINES)
            .map(|line| (line.runs.into_iter().map(|(words, _)| words).collect(), theme.peach))
            .collect();
        if !self.footer.is_empty() {
            below.push((self.footer.clone(), theme.overlay));
        }
        let footer_lines = if !below.is_empty() && area.height as usize > below.len() + 1 {
            below.len() + 1
        } else {
            0
        };
        let height = (area.height as usize).saturating_sub(footer_lines);
        if self.is_empty() {
            buf.set_stringn(
                area.x + 1,
                area.y,
                text::fit(empty, room),
                room,
                Style::new().fg(theme.overlay),
            );
        } else {
            let lines = if self.plain {
                lay_out_plain(&self.text, room)
            } else {
                lay_out(&self.text, room)
            };
            self.total = lines.len();
            self.height = height;
            self.width = room;
            self.top = self.top.min(self.total.saturating_sub(height.max(1)));
            for (at, line) in lines.iter().skip(self.top).take(height).enumerate() {
                let y = area.y + at as u16;
                let colour = match line.set {
                    Set::Quoted => theme.subtext,
                    Set::Break => theme.overlay,
                    Set::Plain => theme.text,
                    Set::Heading => theme.blue,
                };
                let mut x = area.x + 1 + line.indent as u16;
                for (words, emphasis) in &line.runs {
                    let left = (area.x + 1 + room as u16).saturating_sub(x) as usize;
                    let style = Style::new().fg(colour);
                    let style = if line.set == Set::Heading {
                        style.add_modifier(Modifier::BOLD)
                    } else {
                        style
                    };
                    let style = if *emphasis {
                        style.add_modifier(Modifier::ITALIC)
                    } else {
                        style
                    };
                    (x, _) = buf.set_stringn(x, y, words, left, style);
                }
            }
        }
        if footer_lines > 0 {
            for (n, (line, colour)) in below.iter().enumerate() {
                let y = area.bottom() - (below.len() - n) as u16;
                let shown = text::fit(&text::clean(line, 400), room);
                buf.set_stringn(area.x + 1, y, shown, room, Style::new().fg(*colour));
            }
        }
    }
}

/// How a line is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Set {
    Plain,
    /// Part of a quoted block: set in, and in a quieter colour.
    Quoted,
    /// A scene break.
    Break,
    /// A heading in a brief.
    Heading,
}

/// One line as the pane shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// Columns in from the left of the pane.
    pub indent: usize,
    /// Runs of words, each in italics or not.
    pub runs: Vec<(String, bool)>,
    pub set: Set,
}

impl Shown {
    fn blank() -> Shown {
        Shown {
            indent: 0,
            runs: Vec::new(),
            set: Set::Plain,
        }
    }
}

/// The most lines a note under the text may take.
const NOTE_LINES: usize = 3;

/// How far a quoted block and verse are set in.
const QUOTE_INDENT: usize = 4;
const VERSE_INDENT: usize = 2;
/// A scene break as the pane shows it.
const SCENE_BREAK: &str = "*   *   *";

/// `text` set out as prose for a pane `width` columns wide: paragraphs
/// wrapped at spaces, a blank line between blocks, a quoted block set in,
/// verse lines kept as written, a scene break centred. Control characters
/// are cleaned away.
pub fn lay_out(text: &str, width: usize) -> Vec<Shown> {
    let width = width.max(1);
    // Line by line, as `clean` would turn the line breaks into spaces too.
    let clean = text
        .lines()
        .map(|line| text::clean(line, usize::MAX))
        .collect::<Vec<_>>()
        .join("\n");
    let mut lines = Vec::new();
    for block in prose::parse(&clean) {
        if !lines.is_empty() {
            lines.push(Shown::blank());
        }
        match block {
            Block::Paragraph(spans) => lines.extend(fill(&spans, width, 0, Set::Plain)),
            Block::Quote(paragraphs) => {
                for (n, spans) in paragraphs.iter().enumerate() {
                    if n > 0 {
                        lines.push(Shown::blank());
                    }
                    lines.extend(fill(spans, width, QUOTE_INDENT.min(width / 2), Set::Quoted));
                }
            }
            Block::Verse(verse) => {
                for spans in &verse {
                    if spans.is_empty() {
                        lines.push(Shown::blank());
                    } else {
                        lines.extend(fill(spans, width, VERSE_INDENT.min(width / 2), Set::Plain));
                    }
                }
            }
            Block::SceneBreak => {
                let shown = text::fit(SCENE_BREAK, width);
                lines.push(Shown {
                    indent: width.saturating_sub(text::width(&shown)) / 2,
                    runs: vec![(shown, false)],
                    set: Set::Break,
                });
            }
        }
    }
    lines
}

/// `text` line by line as written, for a brief: each line kept and wrapped
/// at spaces, what wraps set in under the line's own start, and a line
/// starting `# ` shown as a heading without its mark. Nothing is read as
/// emphasis: a brief shows the marks it describes.
pub fn lay_out_plain(text: &str, width: usize) -> Vec<Shown> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for line in text.lines() {
        let line = text::clean(line, usize::MAX);
        let (line, set) = match line.strip_prefix("# ") {
            Some(heading) => (heading.to_string(), Set::Heading),
            None => (line, Set::Plain),
        };
        let words = line.trim_start();
        if words.is_empty() {
            lines.push(Shown::blank());
            continue;
        }
        let indent = (line.len() - words.len()).min(width / 2);
        let spans = [Span {
            text: words.to_string(),
            emphasis: false,
        }];
        lines.extend(fill(&spans, width, indent, set));
    }
    lines
}

/// The words of a run of spans, each word its own runs: a word can be
/// partly in italics (`*un*done`).
fn words(spans: &[Span]) -> Vec<Vec<(String, bool)>> {
    let mut words: Vec<Vec<(String, bool)>> = vec![Vec::new()];
    for span in spans {
        for (n, piece) in span.text.split(' ').enumerate() {
            if n > 0 {
                words.push(Vec::new());
            }
            if !piece.is_empty()
                && let Some(word) = words.last_mut()
            {
                word.push((piece.to_string(), span.emphasis));
            }
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Add words to a line's runs, joining them to the last run if that reads
/// the same way.
fn add(runs: &mut Vec<(String, bool)>, words: &str, emphasis: bool) {
    match runs.last_mut() {
        Some((last, same)) if *same == emphasis => last.push_str(words),
        _ => runs.push((words.to_string(), emphasis)),
    }
}

/// Spans wrapped at spaces into lines `width` wide, set in by `indent`.
fn fill(spans: &[Span], width: usize, indent: usize, set: Set) -> Vec<Shown> {
    let room = width.saturating_sub(indent).max(1);
    let line_of = |runs: Vec<(String, bool)>| Shown { indent, runs, set };
    let mut lines = Vec::new();
    let mut runs: Vec<(String, bool)> = Vec::new();
    let mut used = 0;
    for word in words(spans) {
        let word_width: usize = word.iter().map(|(piece, _)| text::width(piece)).sum();
        if used > 0 && used + 1 + word_width > room {
            lines.push(line_of(std::mem::take(&mut runs)));
            used = 0;
        }
        if used > 0 {
            // The space between two words in italics is in italics too.
            let emphasis = runs.last().is_some_and(|(_, last)| *last) && word[0].1;
            add(&mut runs, " ", emphasis);
            used += 1;
        }
        if used == 0 && word_width > room {
            // A word wider than the whole line is cut across lines, in the
            // way its start reads.
            let emphasis = word[0].1;
            let mut rest: String = word.iter().map(|(piece, _)| piece.as_str()).collect();
            while text::width(&rest) > room {
                let piece = text::fit_exact(&rest, room);
                rest = rest[piece.len()..].to_string();
                lines.push(line_of(vec![(piece, emphasis)]));
            }
            used = text::width(&rest);
            add(&mut runs, &rest, emphasis);
            continue;
        }
        for (piece, emphasis) in &word {
            add(&mut runs, piece, *emphasis);
        }
        used += word_width;
    }
    if !runs.is_empty() {
        lines.push(line_of(runs));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each line's words alone, without how they are set.
    fn words_of(lines: &[Shown]) -> Vec<String> {
        lines
            .iter()
            .map(|line| line.runs.iter().map(|(words, _)| words.as_str()).collect())
            .collect()
    }

    #[test]
    fn prose_wraps_at_spaces_and_keeps_its_paragraphs() {
        let lines = lay_out("The quay had not finished falling.\n\nShe ran.", 12);
        assert_eq!(
            words_of(&lines),
            ["The quay had", "not finished", "falling.", "", "She ran."]
        );
    }

    #[test]
    fn the_line_breaks_inside_a_paragraph_are_not_kept() {
        let lines = lay_out("The quay had\nnot finished.", 40);
        assert_eq!(words_of(&lines), ["The quay had not finished."]);
    }

    #[test]
    fn a_word_too_long_for_the_line_is_cut() {
        assert_eq!(words_of(&lay_out("abcdefghij", 4)), ["abcd", "efgh", "ij"]);
    }

    #[test]
    fn emphasis_is_kept_as_italic_runs_and_loses_its_marks() {
        let lines = lay_out("She had *never* been *un*done.", 40);
        assert_eq!(
            lines[0].runs,
            [
                ("She had ".to_string(), false),
                ("never".to_string(), true),
                (" been ".to_string(), false),
                ("un".to_string(), true),
                ("done.".to_string(), false),
            ]
        );
    }

    #[test]
    fn a_quote_is_set_in_verse_keeps_its_lines_and_a_break_is_centred() {
        let text =
            "She read it.\n\n> Come to the quay\n> at noon.\n\n***\n\n| The tide goes out,\n| the tide comes in.";
        let lines = lay_out(text, 30);
        assert_eq!(
            words_of(&lines),
            [
                "She read it.",
                "",
                "Come to the quay at noon.",
                "",
                "*   *   *",
                "",
                "The tide goes out,",
                "the tide comes in.",
            ]
        );
        assert_eq!((lines[2].indent, lines[2].set), (QUOTE_INDENT, Set::Quoted));
        assert_eq!((lines[4].indent, lines[4].set), ((30 - 9) / 2, Set::Break));
        assert_eq!(lines[6].indent, VERSE_INDENT);
    }

    #[test]
    fn a_brief_keeps_its_lines_and_indents_and_shows_no_marks() {
        let text = "# THE STORY\ntitle: Tides\n\nMira\n  voice: short; *never* says sorry";
        let lines = lay_out_plain(text, 24);
        assert_eq!(
            words_of(&lines),
            [
                "THE STORY",
                "title: Tides",
                "",
                "Mira",
                "voice: short; *never*",
                "says sorry"
            ]
        );
        assert_eq!(lines[0].set, Set::Heading);
        assert_eq!((lines[4].indent, lines[5].indent), (2, 2));
    }

    #[test]
    fn control_characters_never_reach_the_screen() {
        let lines = lay_out("a\x1b[31mred\tword", 40);
        assert_eq!(words_of(&lines), ["a [31mred word"]);
    }
}
