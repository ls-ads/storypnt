//! Which modifier came with a key, as far as storypnt is concerned.

use ratatui::crossterm::event::KeyModifiers;

/// Shift is not counted: it is part of the character, so `G` arrives as
/// Shift and G. AltGr types characters such as `@` on many keyboards, and
/// Windows reports it as Ctrl and Alt together, so that counts as plain
/// typing too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chord {
    Plain,
    Ctrl,
    Alt,
}

impl Chord {
    pub fn of(modifiers: KeyModifiers) -> Chord {
        let ctrl = modifiers.contains(KeyModifiers::CONTROL);
        let alt = modifiers.contains(KeyModifiers::ALT);
        match (ctrl, alt) {
            (true, false) => Chord::Ctrl,
            (false, true) => Chord::Alt,
            _ => Chord::Plain,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_is_part_of_the_character_and_altgr_types() {
        assert_eq!(Chord::of(KeyModifiers::NONE), Chord::Plain);
        assert_eq!(Chord::of(KeyModifiers::SHIFT), Chord::Plain);
        assert_eq!(Chord::of(KeyModifiers::CONTROL | KeyModifiers::ALT), Chord::Plain);
        assert_eq!(Chord::of(KeyModifiers::CONTROL), Chord::Ctrl);
        assert_eq!(Chord::of(KeyModifiers::CONTROL | KeyModifiers::SHIFT), Chord::Ctrl);
        assert_eq!(Chord::of(KeyModifiers::ALT), Chord::Alt);
    }
}
