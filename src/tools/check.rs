//! Checking the book: the plan and the current prose of every scene, read
//! together and handed to `check`, which only reports. (CHECK-001,
//! CHECK-002, CHECK-006)

use super::Story;
use crate::check::{self, Finding};
use crate::compile;
use crate::model::Id;

/// What checking the whole book found, and how much of it there was to read.
#[derive(Clone, Debug)]
pub struct Checked {
    pub findings: Vec<Finding>,
    /// The scenes with prose, which were checked as drafts.
    pub drafted: usize,
    /// Every scene of the book.
    pub scenes: usize,
}

impl Story {
    /// Check the plan and every scene's current prose. Changes nothing.
    pub fn check(&mut self) -> Result<Checked, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        let mut prose = Vec::new();
        for slot in book.scenes() {
            prose.push(self.current_text(&world, slot)?);
        }
        Ok(Checked {
            findings: check::book(&world, &prose),
            drafted: prose.iter().flatten().count(),
            scenes: prose.len(),
        })
    }

    /// Check one scene, known by itself or an event it tells: its prose, if
    /// it has any, and the plan where it touches the scene. `None` when it
    /// is not in the book.
    pub fn check_scene(&mut self, target: &Id) -> Result<Option<Vec<Finding>>, String> {
        let world = self.world()?;
        let book = compile::Book::new(&world);
        let Some(at) = book.position(target) else {
            return Ok(None);
        };
        let text = self.current_text(&world, &book.scenes()[at])?;
        Ok(Some(check::scene(&world, at, text.as_deref())))
    }
}
