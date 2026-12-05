//! The text of the one-line prompt, and the cursor in it.
//!
//! This is as much editing as storypnt does itself: one line, for a name, a
//! number or a short phrase. Anything longer belongs in the author's own
//! editor. (EDIT-001)
//!
//! The cursor moves, and Backspace and Delete remove, one grapheme at a
//! time: what a reader sees as one character, even when it is made of
//! several code points.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use unicode_segmentation::UnicodeSegmentation;

use super::chord::Chord;
use super::text;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    text: String,
    /// Where the next character goes, as a byte offset into `text`: 0 is
    /// before the first, `text.len()` after the last. Always at the edge of
    /// a grapheme.
    cursor: usize,
}

impl Line {
    /// A line holding `content`, with the cursor at the end, ready to add to.
    pub fn new(content: &str) -> Line {
        Line {
            text: content.to_string(),
            cursor: content.len(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Put `typed` in at the cursor, and the cursor after it.
    pub fn insert(&mut self, typed: &str) {
        self.text.insert_str(self.cursor, typed);
        self.cursor += typed.len();
        self.snap();
    }

    /// Apply one key. Gives back false if the key means nothing to a line,
    /// so the caller can decide what else it might be.
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        match (key.code, Chord::of(key.modifiers)) {
            (KeyCode::Left, _) | (KeyCode::Char('b'), Chord::Ctrl) => self.cursor = self.before(),
            (KeyCode::Right, _) | (KeyCode::Char('f'), Chord::Ctrl) => self.cursor = self.after(),
            (KeyCode::Home, _) | (KeyCode::Char('a'), Chord::Ctrl) => self.cursor = 0,
            (KeyCode::End, _) | (KeyCode::Char('e'), Chord::Ctrl) => self.cursor = self.text.len(),
            (KeyCode::Backspace, _) | (KeyCode::Char('h'), Chord::Ctrl) => {
                let start = self.before();
                self.text.replace_range(start..self.cursor, "");
                self.cursor = start;
            }
            (KeyCode::Delete, _) => {
                let end = self.after();
                self.text.replace_range(self.cursor..end, "");
            }
            // Delete back to the start of the line.
            (KeyCode::Char('u'), Chord::Ctrl) => {
                self.text.replace_range(..self.cursor, "");
                self.cursor = 0;
            }
            // Delete from the cursor to the end of the line.
            (KeyCode::Char('k'), Chord::Ctrl) => self.text.truncate(self.cursor),
            // Delete the word before the cursor, and the spaces after it.
            (KeyCode::Char('w'), Chord::Ctrl) => {
                let start = word_start(&self.text[..self.cursor]);
                self.text.replace_range(start..self.cursor, "");
                self.cursor = start;
                self.snap();
            }
            // A control character could move the cursor or change colours
            // on screen, so none is ever typed in.
            (KeyCode::Char(c), Chord::Plain) if !c.is_control() => self.insert(c.encode_utf8(&mut [0; 4])),
            _ => return false,
        }
        true
    }

    /// Where the grapheme before the cursor starts.
    fn before(&self) -> usize {
        self.text
            .grapheme_indices(true)
            .map(|(start, _)| start)
            .take_while(|start| *start < self.cursor)
            .last()
            .unwrap_or(0)
    }

    /// Where the grapheme after the cursor ends.
    fn after(&self) -> usize {
        self.text
            .grapheme_indices(true)
            .map(|(start, grapheme)| start + grapheme.len())
            .find(|end| *end > self.cursor)
            .unwrap_or(self.text.len())
    }

    /// Move the cursor forward to the edge of a grapheme, if it is inside
    /// one. Typing can put it there: an e typed in front of an accent joins
    /// the accent, and the two become one.
    fn snap(&mut self) {
        let at_an_edge =
            self.cursor == self.text.len() || self.text.grapheme_indices(true).any(|(start, _)| start == self.cursor);
        if !at_an_edge {
            self.cursor = self.after();
        }
    }

    /// The part of the line that fits in `room` columns with the cursor in
    /// view, and the column the cursor sits at within it.
    pub fn window(&self, room: usize) -> (String, usize) {
        // Keep one column free so a cursor at the very end has somewhere to be.
        let room = room.saturating_sub(1);
        let (before, after) = self.text.split_at(self.cursor);

        // Walk left from the cursor until the room is used up: a long line
        // scrolls so that what was just typed stays visible.
        let before: Vec<(&str, usize)> = text::graphemes(before).collect();
        let mut used = 0;
        let mut first = before.len();
        while first > 0 && used + before[first - 1].1 <= room {
            used += before[first - 1].1;
            first -= 1;
        }
        let column = used;
        let mut shown: String = before[first..].iter().map(|(grapheme, _)| *grapheme).collect();

        // Then fill whatever room is left with what follows the cursor.
        for (grapheme, columns) in text::graphemes(after) {
            if used + columns > room {
                break;
            }
            used += columns;
            shown.push_str(grapheme);
        }
        (shown, column)
    }
}

/// Where the last word of `before` starts, the spaces after it included, as
/// Ctrl-w in a shell measures it.
fn word_start(before: &str) -> usize {
    before
        .trim_end()
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(at, c)| at + c.len_utf8())
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyModifiers;

    use super::*;

    fn press(line: &mut Line, code: KeyCode) {
        line.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn ctrl(line: &mut Line, c: char) {
        line.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
    }

    #[test]
    fn typing_goes_in_at_the_cursor() {
        let mut line = Line::new("Mra");
        press(&mut line, KeyCode::Left);
        press(&mut line, KeyCode::Left);
        press(&mut line, KeyCode::Char('i'));
        assert_eq!(line.text(), "Mira");
        press(&mut line, KeyCode::End);
        press(&mut line, KeyCode::Char('!'));
        assert_eq!(line.text(), "Mira!");
    }

    #[test]
    fn backspace_and_delete_remove_one_character_each_side() {
        let mut line = Line::new("abcd");
        press(&mut line, KeyCode::Left);
        press(&mut line, KeyCode::Backspace);
        assert_eq!(line.text(), "abd");
        press(&mut line, KeyCode::Delete);
        assert_eq!(line.text(), "ab");
        press(&mut line, KeyCode::Delete);
        assert_eq!(line.text(), "ab");
        press(&mut line, KeyCode::Home);
        press(&mut line, KeyCode::Backspace);
        assert_eq!(line.text(), "ab");
    }

    #[test]
    fn control_keys_delete_a_word_or_to_either_end() {
        let mut line = Line::new("the salt stair  ");
        ctrl(&mut line, 'w');
        assert_eq!(line.text(), "the salt ");
        ctrl(&mut line, 'u');
        assert_eq!(line.text(), "");

        let mut line = Line::new("keep this");
        for _ in 0..5 {
            press(&mut line, KeyCode::Left);
        }
        ctrl(&mut line, 'k');
        assert_eq!(line.text(), "keep");
    }

    #[test]
    fn characters_wider_than_a_byte_are_edited_whole() {
        let mut line = Line::new("Zoë 日本");
        press(&mut line, KeyCode::Backspace);
        assert_eq!(line.text(), "Zoë 日");
        press(&mut line, KeyCode::Home);
        press(&mut line, KeyCode::Right);
        press(&mut line, KeyCode::Right);
        press(&mut line, KeyCode::Delete);
        assert_eq!(line.text(), "Zo 日");
    }

    #[test]
    fn what_reads_as_one_character_is_edited_as_one() {
        // A family is five code points, and this é is an e and an accent.
        let mut line = Line::new("a👨‍👩‍👧e\u{301}");
        press(&mut line, KeyCode::Backspace);
        assert_eq!(line.text(), "a👨‍👩‍👧");
        press(&mut line, KeyCode::Left);
        press(&mut line, KeyCode::Delete);
        assert_eq!(line.text(), "a");

        let mut line = Line::new("❤️x");
        press(&mut line, KeyCode::Home);
        press(&mut line, KeyCode::Right);
        press(&mut line, KeyCode::Char('!'));
        assert_eq!(line.text(), "❤️!x");

        // An e typed in front of an accent joins it, and the cursor goes
        // past the two together.
        let mut line = Line::new("\u{301}x");
        press(&mut line, KeyCode::Home);
        press(&mut line, KeyCode::Char('e'));
        press(&mut line, KeyCode::Char('!'));
        assert_eq!(line.text(), "e\u{301}!x");
    }

    #[test]
    fn a_long_line_scrolls_to_keep_the_cursor_in_view() {
        let line = Line::new("0123456789");
        // Ten columns: nine of text and one for the cursor at the end.
        assert_eq!(line.window(10), ("123456789".to_string(), 9));
        assert_eq!(line.window(40), ("0123456789".to_string(), 10));

        let mut line = Line::new("0123456789");
        press(&mut line, KeyCode::Home);
        assert_eq!(line.window(5), ("0123".to_string(), 0));
    }

    #[test]
    fn the_cursor_sits_where_the_screen_puts_it() {
        let line = Line::new("❤️❤️");
        assert_eq!(line.window(10), ("❤️❤️".to_string(), 4));
        // Three columns to fill: one heart fits, and a second would not.
        assert_eq!(line.window(4), ("❤️".to_string(), 2));
    }

    #[test]
    fn a_key_the_line_has_no_use_for_is_handed_back() {
        let mut line = Line::new("x");
        assert!(!line.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)));
        assert!(!line.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(!line.on_key(KeyEvent::new(KeyCode::Char('\u{1b}'), KeyModifiers::NONE)));
        assert!(!line.on_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::ALT)));
        assert!(!line.on_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL)));
        assert_eq!(line.text(), "x");
    }

    #[test]
    fn altgr_types_its_character() {
        let mut line = Line::default();
        line.on_key(KeyEvent::new(
            KeyCode::Char('@'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ));
        assert_eq!(line.text(), "@");
    }

    #[test]
    fn a_paste_goes_in_at_the_cursor() {
        let mut line = Line::new("The Stair");
        for _ in 0..5 {
            press(&mut line, KeyCode::Left);
        }
        line.insert("Salt ");
        assert_eq!(line.text(), "The Salt Stair");
        press(&mut line, KeyCode::Char('!'));
        assert_eq!(line.text(), "The Salt !Stair");
    }
}
