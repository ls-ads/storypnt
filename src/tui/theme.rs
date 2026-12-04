//! Colours. Catppuccin Mocha, the same palette and the same slots as gridpnt,
//! so the two tools look like one family. (LOOK-001)
//!
//! No background is ever painted except for a highlight or a badge, so the
//! terminal's own background, transparent or not, shows through. (LOOK-003)

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Ordinary text.
    pub text: Color,
    /// Quieter text: labels, the words beside a dial.
    pub subtext: Color,
    /// Quietest text: hints, things not set.
    pub overlay: Color,
    /// Borders of the pane without focus; the cursor row with focus.
    pub surface2: Color,
    /// The cursor row without focus.
    pub surface0: Color,
    /// Text on a coloured badge.
    pub crust: Color,
    /// The accent: the focused border, the filled part of a dial.
    pub mauve: Color,
    pub red: Color,
    pub peach: Color,
    pub green: Color,
    pub teal: Color,
    pub blue: Color,
    /// True when the terminal asked for no colour: highlights then use
    /// reverse video and underline instead.
    pub no_color: bool,
}

/// How many colours the terminal can show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorDepth {
    TrueColor,
    Indexed256,
    None,
}

impl Theme {
    pub const fn catppuccin_mocha() -> Self {
        Theme {
            text: Color::Rgb(0xcd, 0xd6, 0xf4),
            subtext: Color::Rgb(0xa6, 0xad, 0xc8),
            overlay: Color::Rgb(0x6c, 0x70, 0x86),
            surface2: Color::Rgb(0x58, 0x5b, 0x70),
            surface0: Color::Rgb(0x31, 0x32, 0x44),
            crust: Color::Rgb(0x11, 0x11, 0x1b),
            mauve: Color::Rgb(0xcb, 0xa6, 0xf7),
            red: Color::Rgb(0xf3, 0x8b, 0xa8),
            peach: Color::Rgb(0xfa, 0xb3, 0x87),
            green: Color::Rgb(0xa6, 0xe3, 0xa1),
            teal: Color::Rgb(0x94, 0xe2, 0xd5),
            blue: Color::Rgb(0x89, 0xb4, 0xfa),
            no_color: false,
        }
    }

    /// The same theme, reduced to what the terminal can show.
    pub fn for_depth(&self, depth: ColorDepth) -> Theme {
        let convert: fn(Color) -> Color = match depth {
            ColorDepth::TrueColor => return self.clone(),
            ColorDepth::Indexed256 => to_256,
            ColorDepth::None => |_| Color::Reset,
        };
        Theme {
            text: convert(self.text),
            subtext: convert(self.subtext),
            overlay: convert(self.overlay),
            surface2: convert(self.surface2),
            surface0: convert(self.surface0),
            crust: convert(self.crust),
            mauve: convert(self.mauve),
            red: convert(self.red),
            peach: convert(self.peach),
            green: convert(self.green),
            teal: convert(self.teal),
            blue: convert(self.blue),
            no_color: depth == ColorDepth::None,
        }
    }

    /// Style for a solid label such as the name of the current view.
    pub fn badge(&self, bg: Color) -> Style {
        if self.no_color {
            Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::new().fg(self.crust).bg(bg).add_modifier(Modifier::BOLD)
        }
    }

    /// Style for the row under the cursor, in the pane with focus or without.
    pub fn cursor_style(&self, focused: bool) -> Style {
        if self.no_color {
            if focused {
                Style::new().add_modifier(Modifier::REVERSED)
            } else {
                Style::new().add_modifier(Modifier::UNDERLINED)
            }
        } else {
            Style::new().bg(if focused { self.surface2 } else { self.surface0 })
        }
    }
}

/// The built-in theme, fitted to the terminal storypnt was started in.
pub fn load() -> Theme {
    let var = |name: &str| std::env::var(name).ok();
    Theme::catppuccin_mocha().for_depth(detect_depth(&var))
}

/// Work out the terminal's colour capability from environment variables.
pub fn detect_depth(var: &dyn Fn(&str) -> Option<String>) -> ColorDepth {
    // Per https://no-color.org: any non-empty NO_COLOR disables colour.
    if var("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return ColorDepth::None;
    }
    let term = var("TERM").unwrap_or_default().to_ascii_lowercase();
    if term == "dumb" {
        return ColorDepth::None;
    }
    let colorterm = var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
    if colorterm.contains("truecolor") || colorterm.contains("24bit") {
        return ColorDepth::TrueColor;
    }
    if var("WT_SESSION").is_some_and(|v| !v.is_empty()) || term.ends_with("-direct") {
        return ColorDepth::TrueColor;
    }
    if term.contains("256color") {
        return ColorDepth::Indexed256;
    }
    if cfg!(windows) {
        ColorDepth::TrueColor
    } else {
        ColorDepth::Indexed256
    }
}

/// Map an RGB colour to the nearest entry in the standard xterm 256-colour
/// palette (the 6x6x6 colour cube 16..=231 and the grey ramp 232..=255).
pub fn to_256(color: Color) -> Color {
    let Color::Rgb(r, g, b) = color else {
        return color;
    };
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

    let mut best_index = 16u8;
    let mut best_dist = u32::MAX;
    for ri in 0..6u8 {
        for gi in 0..6u8 {
            for bi in 0..6u8 {
                let d = dist_sq(r, g, b, LEVELS[ri as usize], LEVELS[gi as usize], LEVELS[bi as usize]);
                if d < best_dist {
                    best_dist = d;
                    best_index = 16 + 36 * ri + 6 * gi + bi;
                }
            }
        }
    }
    for step in 0..24u8 {
        let grey = 8 + 10 * step;
        let d = dist_sq(r, g, b, grey, grey, grey);
        if d < best_dist {
            best_dist = d;
            best_index = 232 + step;
        }
    }
    Color::Indexed(best_index)
}

fn dist_sq(r1: u8, g1: u8, b1: u8, r2: u8, g2: u8, b2: u8) -> u32 {
    let dr = i32::from(r1) - i32::from(r2);
    let dg = i32::from(g1) - i32::from(g2);
    let db = i32::from(b1) - i32::from(b2);
    (dr * dr + dg * dg + db * db) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |name: &str| pairs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    #[test]
    fn colour_depth_respects_no_color_truecolor_and_256() {
        assert_eq!(
            detect_depth(&env(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")])),
            ColorDepth::None
        );
        assert_eq!(detect_depth(&env(&[("TERM", "dumb")])), ColorDepth::None);
        assert_eq!(
            detect_depth(&env(&[("COLORTERM", "truecolor"), ("TERM", "xterm-256color")])),
            ColorDepth::TrueColor
        );
        assert_eq!(detect_depth(&env(&[("TERM", "tmux-256color")])), ColorDepth::Indexed256);
        assert_eq!(detect_depth(&env(&[("WT_SESSION", "abc")])), ColorDepth::TrueColor);
    }

    #[test]
    fn the_theme_degrades_to_indexed_colours_or_none() {
        let indexed = Theme::catppuccin_mocha().for_depth(ColorDepth::Indexed256);
        assert!(matches!(indexed.mauve, Color::Indexed(_)));
        assert!(!indexed.no_color);

        let plain = Theme::catppuccin_mocha().for_depth(ColorDepth::None);
        assert_eq!(plain.mauve, Color::Reset);
        assert!(plain.no_color);
        assert!(plain.badge(plain.green).add_modifier.contains(Modifier::REVERSED));
        assert!(plain.cursor_style(true).add_modifier.contains(Modifier::REVERSED));
    }
}
