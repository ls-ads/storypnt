//! Two drafts of the book compared, or a draft and the book as it stands:
//! which scenes hold another version, and what changed in the story
//! between the states they were made in. (TEXT-008)

use std::collections::{HashMap, HashSet};

use crate::compile;
use crate::model::Id;
use crate::store::{DraftRow, VersionRow};

use super::Story;
use super::versions::Difference;

/// What differs between two drafts, or between a draft and the book now.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftsCompared {
    pub from: DraftRow,
    /// `None` when compared with the book as it stands.
    pub to: Option<DraftRow>,
    /// Words in each.
    pub words: (i64, i64),
    /// Each scene that holds another version in the second than in the
    /// first: in the order of the book as it stands, then those that have
    /// left the book.
    pub scenes: Vec<SceneCompared>,
    /// What changed in the story between the states the two were made in:
    /// `None` when either was made before there was a state version.
    pub story: Option<Vec<Difference>>,
}

/// One scene's version in each of two drafts: `None` where a draft holds no
/// prose for it.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneCompared {
    pub scene: Id,
    pub before: Option<VersionRow>,
    pub after: Option<VersionRow>,
}

impl Story {
    /// Draft `from` against draft `to`, or against the book as it stands
    /// when `to` is `None`.
    pub fn compare_drafts(&mut self, from: i64, to: Option<i64>) -> Result<DraftsCompared, String> {
        let drafts = self.store.drafts()?;
        let find = |number: i64| {
            drafts
                .iter()
                .find(|draft| draft.number == number)
                .cloned()
                .ok_or_else(|| format!("there is no draft {number}"))
        };
        let first = find(from)?;
        let second = to.map(find).transpose()?;
        let world = self.world()?;
        let before: HashMap<Id, Id> = self.store.draft_scenes(first.number)?.into_iter().collect();
        let after: HashMap<Id, Id> = match &second {
            Some(draft) => self.store.draft_scenes(draft.number)?.into_iter().collect(),
            None => world
                .objects_of_key("scene")
                .into_iter()
                .filter_map(|scene| Some((scene.id.clone(), Id::new(world.text(&scene.id, "current")?))))
                .collect(),
        };
        let versions: HashMap<Id, VersionRow> = self
            .store
            .versions()?
            .into_iter()
            .map(|row| (row.id.clone(), row))
            .collect();

        // The book's order as it stands; a scene that has left it goes
        // after, in the order of its id, so the list reads the same each
        // time.
        let mut order: Vec<Id> = compile::Book::new(&world)
            .scenes()
            .iter()
            .filter_map(|slot| slot.scene.clone())
            .collect();
        let in_book: HashSet<Id> = order.iter().cloned().collect();
        let mut left: Vec<Id> = before
            .keys()
            .chain(after.keys())
            .filter(|scene| !in_book.contains(*scene))
            .cloned()
            .collect();
        left.sort();
        left.dedup();
        order.extend(left);
        let version = |id: Option<&Id>| id.and_then(|id| versions.get(id)).cloned();
        let scenes = order
            .into_iter()
            .filter(|scene| before.get(scene) != after.get(scene))
            .map(|scene| SceneCompared {
                before: version(before.get(&scene)),
                after: version(after.get(&scene)),
                scene,
            })
            .collect();

        let words_now = || {
            after
                .values()
                .filter_map(|id| versions.get(id))
                .map(|row| row.words)
                .fold(0i64, i64::saturating_add)
        };
        let words = (first.words, second.as_ref().map_or_else(words_now, |draft| draft.words));
        let story = match (first.state_version, second.as_ref().map(|draft| draft.state_version)) {
            (0, _) | (_, Some(0)) => None,
            (from, Some(to)) if from == to => Some(Vec::new()),
            (from, to) => Some(self.compare_states(from, to)?),
        };
        Ok(DraftsCompared {
            from: first,
            to: second,
            words,
            scenes,
            story,
        })
    }
}
