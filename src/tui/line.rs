//! The text of the one-line prompt, and the cursor in it.
//!
//! This is as much editing as storypnt does itself: one line, for a name, a
//! number or a short phrase. Anything longer belongs in the author's own
//! editor. (EDIT-001)

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::text;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    chars: Vec<char>,
    /// Where the next character goes: 0 is before the first, `len` after the last.
    cursor: usize,
}

impl Line {
    /// A line holding `content`, with the cursor at the end, ready to add to.
    pub fn new(content: &str) -> Line {
        let chars: Vec<char> = content.chars().collect();
        let cursor = chars.len();
        Line { chars, cursor }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// Apply one key. Gives back false if the key means nothing to a line,
    /// so the caller can decide what else it might be.
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        // AltGr arrives as Ctrl+Alt on Windows and types a character, so it
        // must not be read as a Ctrl command.
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
        match (key.code, ctrl) {
            (KeyCode::Left, _) | (KeyCode::Char('b'), true) => self.cursor = self.cursor.saturating_sub(1),
            (KeyCode::Right, _) | (KeyCode::Char('f'), true) => self.cursor = (self.cursor + 1).min(self.chars.len()),
            (KeyCode::Home, _) | (KeyCode::Char('a'), true) => self.cursor = 0,
            (KeyCode::End, _) | (KeyCode::Char('e'), true) => self.cursor = self.chars.len(),
            (KeyCode::Backspace, _) | (KeyCode::Char('h'), true) => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    self.chars.remove(self.cursor);
                }
            }
            (KeyCode::Delete, _) => {
                if self.cursor < self.chars.len() {
                    self.chars.remove(self.cursor);
                }
            }
            // Delete back to the start of the line.
            (KeyCode::Char('u'), true) => {
                self.chars.drain(..self.cursor);
                self.cursor = 0;
            }
            // Delete from the cursor to the end of the line.
            (KeyCode::Char('k'), true) => self.chars.truncate(self.cursor),
            // Delete the word before the cursor, and the spaces after it.
            (KeyCode::Char('w'), true) => {
                let mut start = self.cursor;
                while start > 0 && self.chars[start - 1].is_whitespace() {
                    start -= 1;
                }
                while start > 0 && !self.chars[start - 1].is_whitespace() {
                    start -= 1;
                }
                self.chars.drain(start..self.cursor);
                self.cursor = start;
            }
            (KeyCode::Char(c), false) => {
                self.chars.insert(self.cursor, c);
                self.cursor += 1;
            }
            _ => return false,
        }
        true
    }

    /// The part of the line that fits in `room` columns with the cursor in
    /// view, and the column the cursor sits at within it.
    pub fn window(&self, room: usize) -> (String, usize) {
        // Keep one column free so a cursor at the very end has somewhere to be.
        let room = room.saturating_sub(1);
        // Walk left from the cursor until the room is used up: a long line
        // scrolls so that what was just typed stays visible.
        let mut start = self.cursor;
        let mut before = 0;
        while start > 0 {
            let w = text::char_width(self.chars[start - 1]);
            if before + w > room {
                break;
            }
            before += w;
            start -= 1;
        }
        // Then fill whatever room is left with what follows the cursor.
        let mut end = self.cursor;
        let mut used = before;
        while end < self.chars.len() {
            let w = text::char_width(self.chars[end]);
            if used + w > room {
                break;
            }
            used += w;
            end += 1;
        }
        (self.chars[start..end].iter().collect(), before)
    }
}

#[cfg(test)]
mod tests {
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
    fn a_key_the_line_has_no_use_for_is_handed_back() {
        let mut line = Line::new("x");
        assert!(!line.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)));
        assert!(!line.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        assert_eq!(line.text(), "x");
    }
}
