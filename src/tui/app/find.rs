//! `:find TEXT`: one search through the whole story, listed. Enter goes to
//! what was found, on the sheet or in the prose, and `n` and `N` go on from
//! there as they do after `/`. (PERF-006)

use super::{App, Goal, View};
use crate::find::{Found, Place};
use crate::model::Side;
use crate::tui::draft::Shows;
use crate::tui::overlay::{Pick, Picker};
use crate::world::thousands;

/// The most the list shows. Past this a search wants a longer phrase, and
/// the list's title says how many there were.
const MOST_SHOWN: usize = 500;

impl App {
    pub(super) fn find(&mut self, pattern: &str) {
        if pattern.is_empty() {
            return self.say("find what? :find TEXT looks through every name, value and scene");
        }
        let found = match self.story.find(pattern) {
            Ok(found) => found,
            Err(error) => return self.message = Some((error, true)),
        };
        if found.is_empty() {
            self.message = Some((format!("not in any name, value or scene: {pattern}"), true));
            return;
        }
        let mut title = format!("\"{pattern}\" in {}", counted(&found));
        if found.len() > MOST_SHOWN {
            title.push_str(&format!(" · the first {MOST_SHOWN} shown"));
        }
        let options = found
            .iter()
            .take(MOST_SHOWN)
            .enumerate()
            .map(|(at, hit)| Pick::new(self.found_label(hit), at.to_string()))
            .collect();
        let goal = Goal::Found {
            pattern: pattern.to_string(),
            found,
        };
        self.open_picker(Picker::one(title, options), goal);
    }

    /// A line of the list: what holds it and where, then the words around
    /// the first match.
    fn found_label(&self, hit: &Found) -> String {
        let name = self.world.name(&hit.object);
        let times = if hit.count > 1 {
            format!(", {} times", thousands(hit.count as i64))
        } else {
            String::new()
        };
        match &hit.place {
            Place::Name => {
                let kind = self.world.kind_of(&hit.object).map_or("", |kind| kind.label.as_str());
                format!("{name} · {kind}{times}")
            }
            Place::Field(field, side) => {
                let label = self.world.field(field).map_or("", |field| field.label.as_str());
                let side = match side {
                    Side::Both => String::new(),
                    side => format!(" ({})", self.world.direction(&hit.object, *side)),
                };
                format!("{name} · {label}{side}{times}: {}", hit.excerpt)
            }
            Place::Prose => format!("{name} · prose{times}: {}", hit.excerpt),
        }
    }

    /// Enter on a line of the list.
    pub(super) fn go_to_found(&mut self, hit: Found, pattern: String) {
        if !self.world.contains(&hit.object) {
            return self.say("that is no longer in the story: u may bring it back");
        }
        match hit.place {
            Place::Name => self.jump_to(hit.object),
            Place::Field(field, side) => {
                self.jump_to(hit.object);
                self.world_view.sheet.select(&field, side);
            }
            Place::Prose => {
                self.show_view(View::Draft);
                if !self.draft.select(&hit.object) {
                    return self.say("that scene is no longer in the book");
                }
                // The prose is where it was found, not the brief or the
                // checks the pane may have been showing.
                if self.draft.shows != Shows::Prose {
                    self.draft.shows = Shows::Prose;
                    self.draft.paged = None;
                }
                self.load_pager();
                self.draft.reading = true;
                self.draft.pager.seek(&pattern);
            }
        }
        self.search = Some((pattern, true));
    }
}

/// How many of each were found: `2 names, 4 values and 6 scenes`.
fn counted(found: &[Found]) -> String {
    let names = found.iter().filter(|hit| hit.place == Place::Name).count();
    let scenes = found.iter().filter(|hit| hit.place == Place::Prose).count();
    let values = found.len() - names - scenes;
    let parts: Vec<String> = [
        (names, "name", "names"),
        (values, "value", "values"),
        (scenes, "scene", "scenes"),
    ]
    .into_iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(count, one, many)| format!("{} {}", thousands(count as i64), if count == 1 { one } else { many }))
    .collect();
    match parts.as_slice() {
        [first, second, last] => format!("{first}, {second} and {last}"),
        [first, last] => format!("{first} and {last}"),
        _ => parts.concat(),
    }
}
