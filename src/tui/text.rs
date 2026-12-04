//! Small helpers for putting a story's text on screen.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Make text safe to print on one line: control characters, which could move
/// the cursor or change colours, become spaces. Reads at most `max_chars`
/// characters so that a huge value costs nothing to display.
pub fn clean(text: &str, max_chars: usize) -> String {
    text.chars()
        .take(max_chars)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// How many terminal columns `text` occupies.
pub fn width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// How many terminal columns one character occupies.
pub fn char_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

/// Shorten `text` to fit `max_width` columns, ending with `…` if cut.
pub fn fit(text: &str, max_width: usize) -> String {
    if width(text) <= max_width {
        return text.to_string();
    }
    let mut fitted = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = char_width(c);
        // Leave one column for the ellipsis.
        if used + w + 1 > max_width {
            break;
        }
        fitted.push(c);
        used += w;
    }
    if max_width > 0 {
        fitted.push('…');
    }
    fitted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_replaces_control_characters_and_stops_at_the_limit() {
        assert_eq!(clean("a\tb\nc\x1b[31m", 100), "a b c [31m");
        assert_eq!(clean("abcdef", 3), "abc");
    }

    #[test]
    fn fit_cuts_by_columns_not_bytes() {
        assert_eq!(fit("short", 10), "short");
        assert_eq!(fit("a longer line", 6), "a lon…");
        // Each of these takes two columns.
        assert_eq!(fit("日本語の名前", 5), "日本…");
        assert_eq!(fit("anything", 0), "");
    }
}
