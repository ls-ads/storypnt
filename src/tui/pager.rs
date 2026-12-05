//! Reading prose in a pane: the text set out as prose (TEXT-007), wrapped to
//! the pane's width and scrolled with the usual motions. Emphasis is shown
//! in italics, a quoted block set in, verse kept line by line and a scene
//! break centred. Nothing here edits; `e` hands the text to the author's
//! editor. (EDIT-001)
//!
//! A brief is read here too, line by line as written rather than as prose:
//! its lines and indents carry its shape. (GEN-002)
//!
//! So is a comparison of two versions of a scene: the words taken out
//! struck through, those put in marked, in the newer version's paragraphs.
//! (TEXT-006)

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::text;
use super::theme::Theme;
use crate::diff::{self, Piece, Token};
use crate::find::count;
use crate::prose::{self, Block, Span};

#[derive(Default)]
pub struct Pager {
    text: String,
    reads: Reads,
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
    /// What to bring to the top when next drawn: only then are the lines
    /// laid out at the pane's width, so only then is it known which line
    /// holds it.
    seek: Option<String>,
    /// Keep the end of the text in view as it grows: an answer arriving
    /// from a model.
    pub follow: bool,
}

/// How the text is read.
#[derive(Default)]
enum Reads {
    #[default]
    Prose,
    /// Line by line as written: a brief.
    Plain,
    /// Two versions compared, under a heading that names them; the text
    /// is the newer.
    Compared { heading: String, pieces: Vec<Piece> },
}

impl Pager {
    /// Show `text` as prose. The place read to is kept when it is the
    /// same text.
    pub fn load(&mut self, text: String, footer: String) {
        if text != self.text {
            self.top = 0;
        }
        self.seek = None;
        self.text = text;
        self.reads = Reads::Prose;
        self.footer = footer;
        self.note = String::new();
    }

    /// Show `text` line by line as it is written: a brief.
    pub fn load_plain(&mut self, text: String, footer: String) {
        self.load(text, footer);
        self.reads = Reads::Plain;
    }

    /// Show two versions compared, from the top, under `heading`, a line
    /// or more that names them; `newer` is what `y` copies.
    pub fn load_compared(&mut self, heading: &str, pieces: Vec<Piece>, newer: String, footer: String) {
        self.load(newer, footer);
        self.top = 0;
        let heading = heading.lines().map(|line| format!("# {line}")).collect::<Vec<_>>();
        self.reads = Reads::Compared {
            heading: heading.join("\n"),
            pieces,
        };
    }

    /// The text set out for a pane `width` columns wide, as it is read.
    fn lay_out(&self, width: usize) -> Vec<Shown> {
        match &self.reads {
            Reads::Prose => lay_out(&self.text, width),
            Reads::Plain => lay_out_plain(&self.text, width),
            Reads::Compared { heading, pieces } => {
                let mut lines = lay_out_plain(heading, width);
                lines.push(Shown::blank());
                lines.extend(lay_out_compared(pieces, width));
                lines
            }
        }
    }

    /// Add `more` to the end of the text, as it arrives.
    pub fn append(&mut self, more: &str) {
        self.text.push_str(more);
    }

    pub fn is_empty(&self) -> bool {
        match &self.reads {
            Reads::Compared { .. } => false,
            _ => self.text.trim().is_empty(),
        }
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

    /// Bring the first line that holds `pattern` to the top, once the text
    /// is drawn. `:find` goes into a scene this way.
    pub fn seek(&mut self, pattern: &str) {
        self.seek = Some(pattern.to_string());
    }

    /// The words of each line as last drawn. A line's number is where
    /// `go_to` takes it.
    pub fn search_lines(&self) -> Vec<String> {
        self.lay_out(self.width.max(1)).iter().map(Shown::words).collect()
    }

    /// For each line as last drawn, whether `pattern` starts on it: what
    /// `/` and `n` look for while reading. A phrase the pane wraps onto the
    /// next line is found on the line where it starts.
    pub fn lines_holding(&self, pattern: &str) -> Vec<bool> {
        holding(&self.lay_out(self.width.max(1)), pattern)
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
            let lines = self.lay_out(room);
            self.total = lines.len();
            self.height = height;
            self.width = room;
            if let Some(pattern) = self.seek.take()
                && let Some(at) = holding(&lines, &pattern).iter().position(|holds| *holds)
            {
                self.top = at;
            }
            if self.follow {
                self.top = usize::MAX;
            }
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
                for (words, look) in &line.runs {
                    let left = (area.x + 1 + room as u16).saturating_sub(x) as usize;
                    let style = Style::new().fg(colour);
                    let style = if line.set == Set::Heading {
                        style.add_modifier(Modifier::BOLD)
                    } else {
                        style
                    };
                    let style = match look {
                        Look::Plain => style,
                        Look::Emphasis => style.add_modifier(Modifier::ITALIC),
                        // Struck through as well as coloured, so the
                        // difference is there without colour too.
                        Look::Gone => style.fg(theme.red).add_modifier(Modifier::CROSSED_OUT),
                        Look::New => style.fg(theme.green).add_modifier(Modifier::UNDERLINED),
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

/// How a run of words looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// In italics.
    Emphasis,
    /// Taken out, in a comparison.
    Gone,
    /// Put in, in a comparison.
    New,
}

/// One line as the pane shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// Columns in from the left of the pane.
    pub indent: usize,
    /// Runs of words, each with how it looks.
    pub runs: Vec<(String, Look)>,
    pub set: Set,
}

/// For each of `lines`, whether `pattern` starts on it. A run of lines with
/// no blank between them is read as one text, joined where the pane wrapped
/// it, so a phrase that runs onto the next line is still found: a line holds
/// it when the text from that line on holds it more times than the text
/// from the next line on.
fn holding(lines: &[Shown], pattern: &str) -> Vec<bool> {
    let mut holds = vec![false; lines.len()];
    let mut rest = String::new();
    let mut after = 0;
    for (at, line) in lines.iter().enumerate().rev() {
        let words = line.words();
        if words.trim().is_empty() {
            (rest, after) = (String::new(), 0);
            continue;
        }
        rest = if rest.is_empty() {
            words
        } else {
            format!("{words} {rest}")
        };
        let here = count(&rest, pattern);
        holds[at] = here > after;
        after = here;
    }
    holds
}

impl Shown {
    /// The line's words, as drawn.
    fn words(&self) -> String {
        self.runs.iter().map(|(words, _)| words.as_str()).collect()
    }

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
            Block::Paragraph(spans) => lines.extend(fill(words(&spans), width, 0, Set::Plain)),
            Block::Quote(paragraphs) => {
                for (n, spans) in paragraphs.iter().enumerate() {
                    if n > 0 {
                        lines.push(Shown::blank());
                    }
                    lines.extend(fill(words(spans), width, QUOTE_INDENT.min(width / 2), Set::Quoted));
                }
            }
            Block::Verse(verse) => {
                for spans in &verse {
                    if spans.is_empty() {
                        lines.push(Shown::blank());
                    } else {
                        lines.extend(fill(words(spans), width, VERSE_INDENT.min(width / 2), Set::Plain));
                    }
                }
            }
            Block::SceneBreak => {
                let shown = text::fit(SCENE_BREAK, width);
                lines.push(Shown {
                    indent: width.saturating_sub(text::width(&shown)) / 2,
                    runs: vec![(shown, Look::Plain)],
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
        lines.extend(fill(self::words(&spans), width, indent, set));
    }
    lines
}

/// Two versions compared, for a pane `width` columns wide: the newer
/// version's paragraphs, with the words taken out and put in among the
/// words kept. A paragraph break taken out or put in is shown as `¶`, so
/// paragraphs joined or split can be seen; the lines follow the newer.
/// What prose marks as emphasis is shown with its marks, as written.
pub fn lay_out_compared(pieces: &[Piece], width: usize) -> Vec<Shown> {
    let width = width.max(1);
    let look = |change: diff::Change| match change {
        diff::Change::Same => Look::Plain,
        diff::Change::Gone => Look::Gone,
        diff::Change::New => Look::New,
    };
    let mut lines = Vec::new();
    let mut words: Vec<Vec<(String, Look)>> = Vec::new();
    let flush = |words: &mut Vec<Vec<(String, Look)>>, lines: &mut Vec<Shown>| {
        lines.extend(fill(std::mem::take(words), width, 0, Set::Plain));
    };
    for piece in pieces {
        match (&piece.token, piece.change) {
            (Token::Word(word), change) => words.push(vec![(text::clean(word, usize::MAX), look(change))]),
            (Token::Paragraph, diff::Change::Gone) => words.push(vec![("¶".to_string(), Look::Gone)]),
            (Token::Line, diff::Change::Gone) => words.push(vec![("/".to_string(), Look::Gone)]),
            (Token::Paragraph, change) => {
                if change == diff::Change::New {
                    words.push(vec![("¶".to_string(), Look::New)]);
                }
                flush(&mut words, &mut lines);
                lines.push(Shown::blank());
            }
            (Token::Line, _) => flush(&mut words, &mut lines),
        }
    }
    flush(&mut words, &mut lines);
    lines
}

/// The words of a run of spans, each word its own runs: a word can be
/// partly in italics (`*un*done`).
fn words(spans: &[Span]) -> Vec<Vec<(String, Look)>> {
    let mut words: Vec<Vec<(String, Look)>> = vec![Vec::new()];
    for span in spans {
        let look = if span.emphasis { Look::Emphasis } else { Look::Plain };
        for (n, piece) in span.text.split(' ').enumerate() {
            if n > 0 {
                words.push(Vec::new());
            }
            if !piece.is_empty()
                && let Some(word) = words.last_mut()
            {
                word.push((piece.to_string(), look));
            }
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Add words to a line's runs, joining them to the last run if that looks
/// the same.
fn add(runs: &mut Vec<(String, Look)>, words: &str, look: Look) {
    match runs.last_mut() {
        Some((last, same)) if *same == look => last.push_str(words),
        _ => runs.push((words.to_string(), look)),
    }
}

/// Words wrapped at spaces into lines `width` wide, set in by `indent`.
fn fill(words: Vec<Vec<(String, Look)>>, width: usize, indent: usize, set: Set) -> Vec<Shown> {
    let room = width.saturating_sub(indent).max(1);
    let line_of = |runs: Vec<(String, Look)>| Shown { indent, runs, set };
    let mut lines = Vec::new();
    let mut runs: Vec<(String, Look)> = Vec::new();
    let mut used = 0;
    for word in words {
        let word_width: usize = word.iter().map(|(piece, _)| text::width(piece)).sum();
        if used > 0 && used + 1 + word_width > room {
            lines.push(line_of(std::mem::take(&mut runs)));
            used = 0;
        }
        if used > 0 {
            // The space between two words in italics is in italics too,
            // and between two taken out, taken out.
            let look = match runs.last() {
                Some((_, last)) if *last == word[0].1 => *last,
                _ => Look::Plain,
            };
            add(&mut runs, " ", look);
            used += 1;
        }
        if used == 0 && word_width > room {
            // A word wider than the whole line is cut across lines, in the
            // way its start looks.
            let look = word[0].1;
            let mut rest: String = word.iter().map(|(piece, _)| piece.as_str()).collect();
            while text::width(&rest) > room {
                let piece = text::fit_exact(&rest, room);
                rest = rest[piece.len()..].to_string();
                lines.push(line_of(vec![(piece, look)]));
            }
            used = text::width(&rest);
            add(&mut runs, &rest, look);
            continue;
        }
        for (piece, look) in &word {
            add(&mut runs, piece, *look);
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
                ("She had ".to_string(), Look::Plain),
                ("never".to_string(), Look::Emphasis),
                (" been ".to_string(), Look::Plain),
                ("un".to_string(), Look::Emphasis),
                ("done.".to_string(), Look::Plain),
            ]
        );
    }

    #[test]
    fn a_comparison_marks_what_was_taken_out_and_put_in_in_the_newer_paragraphs() {
        let pieces = diff::compare(
            "The stair gave way under her.\n\nShe fell.",
            "The old stair held.\n\nShe fell. She rose.",
        );
        let lines = lay_out_compared(&pieces, 40);
        assert_eq!(
            words_of(&lines),
            ["The old stair gave way under her. held.", "", "She fell. She rose."]
        );
        assert_eq!(
            lines[0].runs,
            [
                ("The ".to_string(), Look::Plain),
                ("old".to_string(), Look::New),
                (" stair ".to_string(), Look::Plain),
                ("gave way under her.".to_string(), Look::Gone),
                (" ".to_string(), Look::Plain),
                ("held.".to_string(), Look::New),
            ]
        );
        assert_eq!(lines[2].runs[1], ("She rose.".to_string(), Look::New));
        // A paragraph split shows where; verse keeps its lines.
        let split = lay_out_compared(&diff::compare("One. Two.", "One.\n\nTwo."), 40);
        assert_eq!(words_of(&split), ["One. ¶", "", "Two."]);
        let verse = lay_out_compared(&diff::compare("| a\n| b", "| a\n| c"), 40);
        assert_eq!(words_of(&verse), ["| a", "| b c"]);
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
