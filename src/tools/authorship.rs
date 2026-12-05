//! Who wrote the book, read from the versions the story keeps: what the
//! `authorship` module counts and reports. (SAFE-009)

use std::collections::{HashMap, HashSet};

use super::Story;
use crate::authorship::{self, Book, Scene, Version, Writer};
use crate::compile;
use crate::model::Id;
use crate::plot;
use crate::store::VersionRow;
use crate::world::World;

impl Story {
    /// Who wrote the book as it stands: every scene in reading order, with
    /// each version kept of it. `title` is used when the story has no
    /// title of its own.
    pub fn authorship(&mut self, title: &str) -> Result<Book, String> {
        let world = self.world()?;
        let versions = self.store.versions()?;
        let mut scenes = Vec::new();
        for slot in compile::Book::new(&world).scenes() {
            scenes.push(self.scene_record(&world, slot, &versions)?);
        }
        let own = world
            .story()
            .and_then(|story| world.text(&story.id, "name"))
            .filter(|own| !own.trim().is_empty());
        Ok(Book {
            title: own.unwrap_or(title).trim().to_string(),
            scenes,
        })
    }

    /// Who wrote one scene: `target` is the scene or an event it tells.
    /// `None` when it is not in the book.
    pub fn scene_authorship(&mut self, target: &Id) -> Result<Option<Scene>, String> {
        let world = self.world()?;
        let versions = self.store.versions()?;
        let book = compile::Book::new(&world);
        let found = book
            .scenes()
            .iter()
            .find(|slot| slot.scene.as_ref() == Some(target) || slot.events.contains(target));
        match found {
            Some(slot) => self.scene_record(&world, slot, &versions).map(Some),
            None => Ok(None),
        }
    }

    fn scene_record(&self, world: &World, slot: &plot::Slot, versions: &[VersionRow]) -> Result<Scene, String> {
        let name = slot.id().map_or("", |id| world.name(id)).to_string();
        let kept: Vec<&VersionRow> = match &slot.scene {
            Some(scene) => versions.iter().filter(|row| row.scene == *scene).collect(),
            None => Vec::new(),
        };
        let by_id: HashMap<&Id, &VersionRow> = kept.iter().map(|row| (&row.id, *row)).collect();
        // From the current version back through the one each was kept
        // over. A version is only ever kept over an older one of the same
        // scene, but a damaged file is not followed round in a circle.
        let mut line: Vec<&VersionRow> = Vec::new();
        let mut next = slot
            .scene
            .as_ref()
            .and_then(|scene| world.text(scene, "current"))
            .map(Id::new);
        while let Some(id) = next {
            let Some(row) = by_id.get(&id) else { break };
            if line.iter().any(|seen| seen.id == row.id) {
                break;
            }
            line.push(row);
            next = row.based_on.clone();
        }
        line.reverse();
        let mut texts = Vec::new();
        for row in &line {
            let text = self.store.version_text(&row.id)?.unwrap_or_default();
            texts.push((writer(row), text));
        }
        let in_text: HashSet<&Id> = line.iter().map(|row| &row.id).collect();
        let numbers: HashMap<&Id, i64> = kept.iter().map(|row| (&row.id, row.number)).collect();
        let versions = kept
            .iter()
            .map(|row| Version {
                number: row.number,
                writer: writer(row),
                made: row.made,
                words: row.words,
                based_on: row.based_on.as_ref().and_then(|id| numbers.get(id).copied()),
                tokens_in: row.tokens_in,
                tokens_out: row.tokens_out,
                cost: row.cost,
                in_text: in_text.contains(&row.id),
            })
            .collect();
        Ok(Scene {
            name,
            versions,
            shares: authorship::shares(&texts),
        })
    }
}

fn writer(row: &VersionRow) -> Writer {
    Writer::of(&row.writer, &row.name)
}
