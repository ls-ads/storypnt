//! "The Salt Stair", the story the export tests set out in every format.

use std::path::PathBuf;

use super::Folder;
use storypnt::export::Format;
use storypnt::model::{Id, Side};
use storypnt::tools::{AUTHOR, Exported, Story};

pub struct Book {
    pub story: Story,
    pub folder: Folder,
}

impl Book {
    /// Two parts and three chapters, a scene in no chapter, one with no
    /// prose yet, and prose with every mark storypnt reads and characters
    /// Markdown would take for its own.
    pub fn new() -> Book {
        let mut book = Book::empty();
        let story_id = book.story.world().unwrap().story().unwrap().id.clone();
        book.set(&story_id, "name", "The Salt Stair: a \"novel\"");
        book.set(&story_id, "spelling", "British English");
        book.add("part", "One: The Quay");
        book.add("part", "Two");
        for (chapter, part) in [
            ("The Letter", "One: The Quay"),
            ("Low Water", "One: The Quay"),
            ("Ledger & Lies", "Two"),
        ] {
            let chapter = book.add("chapter", chapter);
            book.set(&chapter, "part", part);
        }
        book.event(
            "The stair gives way",
            Some("The Letter"),
            Some(
                "The stair gave way under *her*, the sixth landing, the one she had\nalways mistrusted.\n\n\
                 She fell # floors, give or take: 2 * 3 of them.\n\n***\n\nWhen she woke, the gulls were [still] there.",
            ),
        );
        book.event(
            "Oswin lies",
            Some("The Letter"),
            Some("> Dear Mira,\n>\n> The Board sends its regards & its <regrets>.\n\nOswin _smiled_."),
        );
        book.event("Pell finds the ledger", Some("Low Water"), None);
        book.event(
            "The town reads the ledger",
            Some("Ledger & Lies"),
            Some(
                "| The tide comes in\n|   the tide goes out\n|\n| and the town forgets.\n\n\
                 - not a list, but a dash\n\n1984. The year the ledger began.",
            ),
        );
        book.event("The tide turns", None, Some("The tide turned at $5 a fathom, @dawn."));
        book
    }

    /// A story with nothing in it yet, in a folder of its own.
    pub fn empty() -> Book {
        let folder = Folder::new();
        let story = Story::create(&folder.file("stair.storypnt")).unwrap();
        Book { story, folder }
    }

    pub fn add(&mut self, kind_key: &str, name: &str) -> Id {
        let kind = self.story.world().unwrap().kind_by_key(kind_key).unwrap().id.clone();
        self.story.add_object(&kind, name).unwrap()
    }

    pub fn set(&mut self, object: &Id, key: &str, text: &str) {
        let world = self.story.world().unwrap();
        let kind = world.kind_of(object).unwrap();
        let field = world.field_by_key(&kind.id, key).unwrap().id.clone();
        self.story.set_text(object, &field, Side::Both, text).unwrap();
    }

    pub fn event(&mut self, summary: &str, chapter: Option<&str>, prose: Option<&str>) -> Id {
        let event = self.story.add_event_near(None, true, summary).unwrap();
        if let Some(chapter) = chapter {
            self.set(&event, "chapter", chapter);
        }
        if let Some(prose) = prose {
            self.story.save_prose(&event, prose, AUTHOR, "").unwrap();
        }
        event
    }

    /// The object called `name`.
    pub fn called(&mut self, name: &str) -> Id {
        self.story.world().unwrap().called(name)[0].clone()
    }

    /// The story's publishing sheet.
    pub fn sheet(&mut self) -> Id {
        let world = self.story.world().unwrap();
        world.objects_of_key("publishing")[0].id.clone()
    }

    /// The publishing sheet filled in, as an author ready to publish has
    /// it, with the content notes at the back.
    pub fn publish(&mut self) {
        let sheet = self.sheet();
        for (key, text) in [
            ("name", "Mira Vance"),
            ("subtitle", "A Novel of the Quay"),
            ("contributors", "Ana Ruiz, translator\nJo Park, co-author\nKit, juggler"),
            ("series", "The Tide Books"),
            ("series_number", "2"),
            (
                "description",
                "A stair gives way, and a town learns what its ledger hides.",
            ),
            ("publisher", "Gull Press"),
            ("isbn_ebook", "978-1-4028-9462-6"),
            ("isbn_print", "0-306-40615-2"),
            ("categories", "FIC019000, Literary"),
            ("keywords", "harbour town, ledger"),
            ("rights", "© 2027 Mira Vance"),
            (
                "ai_use",
                "Drafted with a model from my outline; every line revised by me.",
            ),
            ("dedication", "For M.\nwho waited."),
            ("acknowledgements", "Thanks to the *Quay* writers."),
            ("about", "Mira Vance lives by the sea."),
            ("content_notes", "at the back"),
            ("contact", "Mira Q. Vance\n12 Quay Street\nmira@example.com"),
        ] {
            self.set(&sheet, key, text);
        }
    }

    /// A content note on `on`: `topic`, shown as `shown`.
    pub fn note(&mut self, topic: &str, on: &Id, shown: &str) {
        let world = self.story.world().unwrap();
        let kind = world.kind_by_key("topic").unwrap().id.clone();
        let topic = world
            .objects_of(&kind)
            .find(|object| world.name(&object.id) == topic)
            .unwrap()
            .id
            .clone();
        let note = self
            .story
            .add_joined("content_note", &[("topic", &topic), ("on", on)])
            .unwrap();
        self.set(&note, "shown", shown);
    }

    pub fn export(&mut self, format: Format) -> Exported {
        let story = self.path();
        self.story.export(format, "stair", Some(&story)).unwrap()
    }

    pub fn path(&self) -> PathBuf {
        self.folder.file("stair.storypnt")
    }
}
