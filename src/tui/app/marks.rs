//! Marks, as in vim: `m` and a letter remembers what is under the cursor,
//! and `'` (or `` ` ``) with the letter goes back to it, in the view it was
//! set in. They last while storypnt runs. (NAV-002)

use super::{App, View};

impl App {
    /// `m` and a letter: an object in World, an event in Plot, a scene in
    /// Draft.
    pub(super) fn set_mark(&mut self, letter: char) {
        let here = match self.view {
            View::World => self.world_view.tree.object().map(|entry| entry.id.clone()),
            View::Plot => self.plot.event().cloned(),
            View::Draft => self.draft.scene().and_then(|scene| scene.slot.id().cloned()),
            View::Run | View::Review => None,
        };
        let Some(here) = here else {
            return self.say("nothing to mark here: marks go on objects, events and scenes");
        };
        let name = self.world.name(&here).to_string();
        self.marks.insert(letter, (self.view, here));
        self.say(format!("mark {letter}: {name} · '{letter} comes back to it"));
    }

    /// `'` and a letter.
    pub(super) fn go_to_mark(&mut self, letter: char) {
        let Some((view, target)) = self.marks.get(&letter).cloned() else {
            return self.say(format!("no mark {letter}: m{letter} sets one"));
        };
        if !self.world.contains(&target) {
            return self.say(format!("mark {letter} is on something deleted: u may bring it back"));
        }
        match view {
            // As gd does, so that Ctrl-o comes back.
            View::World | View::Run | View::Review => self.jump_to(target),
            View::Plot => {
                self.show_view(View::Plot);
                self.plot.select(&target);
            }
            View::Draft => {
                self.show_view(View::Draft);
                if self.draft.select(&target) {
                    self.load_pager();
                }
            }
        }
    }
}
