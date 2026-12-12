//! Requests from another program, through `storypnt send`: show a scene,
//! plan a draft of it, or list its checks, as the author's own keys in
//! the Draft view would. A draft is only planned: it waits for the
//! author's yes like any other. (EDIT-008)

use std::path::Path;

use super::{App, View};
use crate::model::Id;
use crate::send::{Asked, Inbox};

impl App {
    /// Take requests from other programs, through a folder of this view's
    /// own in `run`. Without it the view works as before, only unreachable.
    pub fn receiving(&mut self, run: &Path, story: &Path) {
        match Inbox::open(run, story) {
            Ok(inbox) => self.inbox = Some(inbox),
            Err(error) => self.warn(format!("storypnt send cannot reach this view: {error}")),
        }
    }

    /// Act on whatever requests have come, and answer each. Whether any
    /// came, so the screen is drawn again.
    pub fn serve_sent(&mut self) -> bool {
        let Some(inbox) = self.inbox.as_mut() else {
            return false;
        };
        let requests = inbox.take();
        for request in &requests {
            match self.on_sent(&request.asked) {
                Ok(said) => request.answer(&said),
                Err(why) => {
                    self.say(format!("storypnt send: {why}"));
                    request.answer(&format!("refused: {why}"));
                }
            }
        }
        !requests.is_empty()
    }

    fn on_sent(&mut self, asked: &Asked) -> Result<String, String> {
        if self.run.live.is_some() && matches!(asked, Asked::Draft(_)) {
            return Err("a run is at work: Ctrl-c in storypnt stops it".to_string());
        }
        let target = self.sent_target(asked.target())?;
        let name = self.world.name(&target).to_string();
        let in_the_book = || format!("{name} is in no scene of the book");
        match asked {
            Asked::Show(_) => {
                self.show_view(View::Draft);
                if self.draft.select(&target) {
                    self.load_pager();
                } else {
                    // Not a scene: its sheet, as gd would open it.
                    self.show_view(View::World);
                    self.jump_to(target);
                }
                Ok(format!("showing {name}"))
            }
            Asked::Draft(_) => {
                self.show_view(View::Draft);
                if !self.draft.select(&target) {
                    return Err(in_the_book());
                }
                self.plan_from_draft(false);
                Ok(format!(
                    "a draft of {name} is planned: it waits for your yes in storypnt"
                ))
            }
            Asked::Check(_) => {
                self.show_view(View::Draft);
                if !self.draft.select(&target) {
                    return Err(in_the_book());
                }
                self.load_pager();
                self.list_scene_checks();
                Ok(format!("the checks of {name} are shown"))
            }
        }
    }

    /// A target as `send` gives it: a file of the working copy, an id, or
    /// a name only one thing in the story has.
    fn sent_target(&self, target: &str) -> Result<Id, String> {
        let file = Path::new(target);
        if file.is_file() {
            return self
                .working_copy
                .as_ref()
                .and_then(|copy| copy.scene_of(file))
                .filter(|scene| self.world.contains(scene))
                .ok_or_else(|| format!("{target} is not a scene's file in this story's working copy"));
        }
        let id = Id::new(target);
        if self.world.contains(&id) {
            return Ok(id);
        }
        match self.world.called(target).as_slice() {
            [one] => Ok(one.clone()),
            [] => Err(format!("nothing in the story is called {target}")),
            _ => Err(format!("more than one thing is called {target}: give its id")),
        }
    }
}
