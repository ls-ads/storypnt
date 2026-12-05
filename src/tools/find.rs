//! Searching the whole story: the world and the current prose of every
//! scene, read together and handed to `find`, which only looks. (PERF-006)

use std::collections::HashMap;

use super::Story;
use crate::find::{self, Found};
use crate::model::Id;
use crate::plot;

impl Story {
    /// Every name, value and scene's prose that holds `pattern`, listed as
    /// `find::search` lists them, with the scenes in the order the book
    /// tells them. Changes nothing.
    pub fn find(&mut self, pattern: &str) -> Result<Vec<Found>, String> {
        let world = self.world()?;
        let mut texts: HashMap<Id, String> = self.store.read(|store| store.current_texts())?.into_iter().collect();
        // Every scene the author made has a place in the book, those
        // telling no event last, so this misses no prose.
        let prose: Vec<(Id, String)> = plot::scenes(&world, &plot::telling(&world))
            .into_iter()
            .filter_map(|slot| slot.scene)
            .filter_map(|scene| texts.remove(&scene).map(|text| (scene, text)))
            .collect();
        Ok(find::search(&world, &prose, pattern))
    }
}
