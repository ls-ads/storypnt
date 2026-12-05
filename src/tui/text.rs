//! Small helpers for putting a story's text on screen.
//!
//! Text is measured and cut one grapheme at a time: what a reader sees as
//! one character, which may be several code points (é typed as e and an
//! accent, ❤️, a family emoji). The screen lays text out the same way, so
//! what is measured here is what gets drawn.

use ratatui::buffer::CellWidth;
use unicode_segmentation::UnicodeSegmentation;

/// Make text safe to print on one line: control characters, which could move
/// the cursor or change colours, become spaces. Reads at most `max_chars`
/// characters so that a huge value costs nothing to display.
pub fn clean(text: &str, max_chars: usize) -> String {
    text.chars()
        .take(max_chars)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Pasted text as one line: a line break becomes one space, as does any
/// other control character.
pub fn one_line(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// The graphemes of `text`, each with the number of columns it takes.
pub fn graphemes(text: &str) -> impl Iterator<Item = (&str, usize)> {
    text.graphemes(true)
        .map(|grapheme| (grapheme, grapheme_width(grapheme)))
}

/// A grapheme holding a control character takes no room: the screen leaves
/// those out rather than let them move the cursor.
fn grapheme_width(grapheme: &str) -> usize {
    if grapheme.contains(char::is_control) {
        0
    } else {
        usize::from(grapheme.cell_width())
    }
}

/// How many terminal columns `text` occupies.
pub fn width(text: &str) -> usize {
    graphemes(text).map(|(_, width)| width).sum()
}

/// Shorten `text` to fit `max_width` columns, ending with `…` if cut.
pub fn fit(text: &str, max_width: usize) -> String {
    if width(text) <= max_width {
        return text.to_string();
    }
    let mut fitted = String::new();
    let mut used = 0;
    for (grapheme, columns) in graphemes(text) {
        // Leave one column for the ellipsis.
        if used + columns + 1 > max_width {
            break;
        }
        fitted.push_str(grapheme);
        used += columns;
    }
    if max_width > 0 {
        fitted.push('…');
    }
    fitted
}

/// The longest start of `text` that fits `max_width` columns, with no `…`:
/// for breaking a word too long for its line. Never empty when `text` is
/// not, so that breaking always gets somewhere.
pub fn fit_exact(text: &str, max_width: usize) -> String {
    let mut fitted = String::new();
    let mut used = 0;
    for (grapheme, columns) in graphemes(text) {
        if used + columns > max_width && !fitted.is_empty() {
            break;
        }
        fitted.push_str(grapheme);
        used += columns;
    }
    fitted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_exact_takes_whole_graphemes_and_always_takes_one() {
        assert_eq!(fit_exact("abcdef", 4), "abcd");
        assert_eq!(fit_exact("日本語", 3), "日");
        assert_eq!(fit_exact("日本語", 1), "日");
        assert_eq!(fit_exact("", 4), "");
    }

    #[test]
    fn clean_replaces_control_characters_and_stops_at_the_limit() {
        assert_eq!(clean("a\tb\nc\x1b[31m", 100), "a b c [31m");
        assert_eq!(clean("abcdef", 3), "abc");
    }

    #[test]
    fn a_paste_becomes_one_line_with_one_space_for_each_break() {
        assert_eq!(one_line("The Salt\r\nStair\tsteps\n"), "The Salt Stair steps ");
    }

    #[test]
    fn width_counts_what_the_screen_shows() {
        assert_eq!(width("Mira"), 4);
        assert_eq!(width("日本"), 4);
        // Each of these is one grapheme: an emoji shown as a picture, a
        // family of three joined into one, and an e with its accent added.
        assert_eq!(width("❤️"), 2);
        assert_eq!(width("👨‍👩‍👧"), 2);
        assert_eq!(width("e\u{301}"), 1);
        assert_eq!(width("a\tb"), 2);
    }

    #[test]
    fn fit_cuts_by_columns_not_bytes() {
        assert_eq!(fit("short", 10), "short");
        assert_eq!(fit("a longer line", 6), "a lon…");
        // Each of these takes two columns.
        assert_eq!(fit("日本語の名前", 5), "日本…");
        assert_eq!(fit("anything", 0), "");
    }

    #[test]
    fn fit_never_splits_a_grapheme_nor_runs_past_the_room() {
        assert_eq!(fit("❤️❤️❤️", 3), "❤️…");
        assert_eq!(fit("👨‍👩‍👧👨‍👩‍👧", 3), "👨‍👩‍👧…");
        for text in [
            "❤️❤️❤️",
            "👨‍👩‍👧 and family",
            "Zoë e\u{301}e\u{301}e\u{301}",
            "日本語の名前",
        ] {
            for room in 0..14 {
                let fitted = fit(text, room);
                assert!(width(&fitted) <= room, "{text:?} in {room} columns: {fitted:?}");
            }
        }
    }
}
