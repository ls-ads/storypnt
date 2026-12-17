//! The browser imports a manuscript, not a desktop database. Each scene
//! contributes a single event in manuscript order; no provider is attached.
use crate::model::{Field, Id, Kind, Shape, Side, Value};
use crate::world::{Object, World};
use crate::{measure, plot};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub mod tools {
    use crate::{compile::Change, model::Id, plot::Slot};
    pub const AUTHOR: &str = "author";
    #[derive(Clone, Debug, Copy, PartialEq)]
    pub enum Order {
        Telling,
        Time,
    }
    #[derive(Clone, Debug, PartialEq)]
    pub struct VersionRow {
        pub id: Id,
        pub writer: String,
        pub words: i64,
    }
    pub struct SceneLine {
        pub slot: Slot,
        pub version: Option<VersionRow>,
        pub stale: Vec<Change>,
        pub unwritten: Option<Unwritten>,
    }
    pub enum Unwritten {}
    impl Unwritten {
        pub fn word(&self) -> &'static str {
            match *self {}
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Scene {
    pub title: String,
    pub text: String,
    pub brief: String,
    #[serde(rename = "final")]
    pub finished: bool,
    #[serde(skip)]
    pub previous: Option<String>,
    #[serde(skip)]
    pub edits: usize,
}
pub struct Book {
    pub title: String,
    pub scenes: Vec<Scene>,
}

pub fn scene_id(index: usize) -> Id {
    Id::new(format!("scene-{index}"))
}
pub fn event_id(index: usize) -> Id {
    Id::new(format!("event-{index}"))
}

fn object(key: &str, id: Id, index: usize, title: &str) -> Object {
    let mut obj = Object {
        id,
        kind: Id::new(key),
        position: index as i64,
        locked: false,
        values: Default::default(),
        held: Default::default(),
    };
    obj.set(
        Id::new(format!("{key}-title")),
        Side::Both,
        Value::Text(title.to_owned()),
    );
    obj
}

fn field(kind: &str, key: &str, label: &str, shape: Shape) -> (Id, Field) {
    (
        Id::new(kind),
        Field {
            id: Id::new(format!("{kind}-{key}")),
            key: key.into(),
            label: label.into(),
            shape,
            is_name: key == "title",
            each_way: false,
            content: None,
            ceiling: false,
            hidden: false,
            built_in: true,
            start: None,
            hint: String::new(),
        },
    )
}

impl Book {
    pub fn read(data: serde_json::Value) -> Self {
        let title = data["title"].as_str().unwrap_or("Untitled manuscript").to_string();
        let mut scenes: Vec<Scene> = serde_json::from_value(data["scenes"].clone()).unwrap_or_default();
        if scenes.is_empty() {
            scenes.push(Scene {
                text: data["text"].as_str().unwrap_or_default().into(),
                ..Scene::default()
            })
        }
        for (n, scene) in scenes.iter_mut().enumerate() {
            if scene.title.trim().is_empty() {
                scene.title = format!("Scene {}", n + 1)
            }
        }
        Self { title, scenes }
    }

    pub fn build(&self) -> (Arc<World>, Vec<tools::SceneLine>) {
        let mut kinds = vec![];
        let mut fields = vec![];
        for (key, plural) in [("story", "Story"), ("scene", "Scenes"), ("event", "Events")] {
            kinds.push(Kind {
                id: Id::new(key),
                label: key.to_string(),
                key: key.to_string(),
                plural: plural.into(),
                built_in: true,
                folded: false,
                single: key == "story",
            });
            fields.push(field(key, "title", "Title", Shape::Line));
        }
        fields.push(field("scene", "brief", "Brief", Shape::Prose));
        fields.push(field("scene", "actual_words", "Words", Shape::Number));
        fields.push(field("scene", "final", "Final", Shape::Flag));
        let mut objects = vec![object("story", Id::new("book"), 0, &self.title)];
        let mut lines = vec![];
        for (i, s) in self.scenes.iter().enumerate() {
            let words = measure::measure(&s.text).words;
            let mut scene = object("scene", scene_id(i), i, &s.title);
            scene.set(Id::new("scene-actual_words"), Side::Both, Value::Number(words));
            scene.set(Id::new("scene-final"), Side::Both, Value::Number(i64::from(s.finished)));
            scene.set(Id::new("scene-brief"), Side::Both, Value::Text(s.brief.clone()));
            objects.push(scene);
            objects.push(object("event", event_id(i), i, &s.title));
            lines.push(tools::SceneLine {
                slot: plot::Slot {
                    scene: Some(scene_id(i)),
                    events: vec![event_id(i)],
                    chapter: None,
                },
                version: (!s.text.is_empty()).then(|| tools::VersionRow {
                    id: scene_id(i),
                    writer: tools::AUTHOR.into(),
                    words,
                }),
                stale: vec![],
                unwritten: None,
            });
        }
        (Arc::new(World::new(kinds, fields, objects)), lines)
    }
}
