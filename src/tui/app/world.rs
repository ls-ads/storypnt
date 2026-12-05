//! The World view's keys: every kind and its objects on the left, one
//! object's sheet on the right. (WORLD-005)

use ratatui::crossterm::event::KeyCode;

use super::{App, Editing, Goal, View};
use crate::content;
use crate::model::{Id, Kind, SHAPE_WORDS, Shape, Sheet, Side, Value};
use crate::plot;
use crate::tools::DefinitionTarget;
use crate::tui::overlay::{Pick, Picker};
use crate::tui::sheet::{Around, Link, SheetPane};
use crate::tui::tree::{Group, Row, Tree};
use crate::world::{World, signed};

/// Shown by `?` while the list on the left has focus. Kept in step with
/// the keys below by hand: a key added there is added here. (NAV-005)
pub(super) const HELP_TREE: &str = "\
The list on the left: every kind of thing, and the things themselves.

  j  k             down, up            (5j moves five lines)
  gg  G            first line, last    (12G or 12gg: line 12)
  Ctrl-d  Ctrl-u   half a page down, up
  l  h             open a kind, or step into it; step out, or fold it
  Enter            fold or unfold a kind; on an object, go to its sheet
  Tab              the other pane      (also Ctrl-w h and Ctrl-w l)
  a                add one of the kind under the cursor
  dd               delete the object under the cursor
  L                lock it against models and agents, or unlock it
  y                copy its name
  E                edit the kind's definition in your editor
  @                show values as they stand after an event";

/// Shown by `?` while the sheet on the right has focus.
pub(super) const HELP_SHEET: &str = "\
The sheet on the right: the object's fields, one to a line.

  j  k             down, up            (5j moves five fields)
  gg  G            first field, last
  Ctrl-d  Ctrl-u   half a page down, up
  l  h             turn a dial up, down  (5l turns it up five)
  Enter  e         edit: a line, a pick from a list, or your editor
  Space            turn a yes-or-no over
  gd  Ctrl-o       go to what the field points at; come back
  a                add a field of your own to this kind
  dd               remove a field of your own
  s                hold the field static on a dynamic character
  L                lock the object against models and agents, or unlock it
  y                copy the value
  E                edit the field's definition in your editor
  @                show values as they stand after an event
  Tab              the other pane      (also Ctrl-w h and Ctrl-w l)";

/// Which pane of the World view has the keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    Tree,
    Sheet,
}

pub(super) struct WorldView {
    pub tree: Tree,
    pub sheet: SheetPane,
    pub focus: Focus,
    /// The event the sheet shows values after (`@`); `None` for the
    /// opening values, which are the ones stored and edited. (WORLD-009)
    pub at: Option<Id>,
    /// Objects left by `gd`, for `Ctrl-o` to come back to.
    pub jumps: Vec<Id>,
}

impl WorldView {
    pub fn new() -> WorldView {
        WorldView {
            tree: Tree::new(Vec::new()),
            sheet: SheetPane::default(),
            focus: Focus::Tree,
            at: None,
            jumps: Vec::new(),
        }
    }
}

impl App {
    // ---- keeping the view in step ----

    pub(super) fn reload_world_view(&mut self) {
        let world = self.world.clone();
        let groups = world
            .kinds()
            .iter()
            .map(|kind| Group {
                kind: kind.clone(),
                entries: world.entries(&kind.id),
                locked: world
                    .objects_of(&kind.id)
                    .filter(|object| object.locked)
                    .map(|object| object.id.clone())
                    .collect(),
            })
            .collect();
        self.world_view.tree.load(groups);
        if self.world_view.at.as_ref().is_some_and(|event| !world.contains(event)) {
            self.world_view.at = None;
        }
        self.show_selected();
    }

    /// Show the sheet of whatever the cursor in the tree is on.
    pub(super) fn show_selected(&mut self) {
        let object = self.world_view.tree.object().map(|entry| entry.id.clone());
        let shown = object.and_then(|object| sheet_for(&self.world, &object, self.world_view.at.as_ref()));
        match shown {
            Some((sheet, around)) => self.world_view.sheet.load(Some(sheet), around),
            None => self.world_view.sheet.load(None, Around::default()),
        }
        // A sheet with nothing on it cannot hold the focus.
        if self.world_view.sheet.sheet().is_none() {
            self.world_view.focus = Focus::Tree;
        }
    }

    pub(super) fn world_move_by(&mut self, delta: isize) {
        match self.world_view.focus {
            Focus::Tree => {
                self.world_view.tree.move_by(delta);
                self.show_selected();
            }
            Focus::Sheet => self.world_view.sheet.move_by(delta),
        }
    }

    pub(super) fn world_go_to(&mut self, index: usize) {
        match self.world_view.focus {
            Focus::Tree => {
                self.world_view.tree.go_to(index);
                self.show_selected();
            }
            Focus::Sheet => self.world_view.sheet.go_to(index),
        }
    }

    pub(super) fn focus_sheet(&mut self) {
        if self.world_view.sheet.sheet().is_some() {
            self.world_view.focus = Focus::Sheet;
        } else {
            self.say("move to an object first: its sheet opens on the right");
        }
    }

    /// Show `object`'s sheet in the World view, from anywhere.
    pub(super) fn open_sheet(&mut self, object: &Id) {
        self.show_view(View::World);
        if self.world_view.tree.select(object) {
            self.show_selected();
            self.world_view.focus = Focus::Sheet;
        }
    }

    // ---- keys ----

    pub(super) fn on_world_key(&mut self, code: KeyCode, times: isize) {
        match code {
            KeyCode::Tab | KeyCode::BackTab => return self.switch_focus(),
            KeyCode::Char('L') => return self.toggle_lock(),
            KeyCode::Char('@') => return self.ask_point_in_story(),
            KeyCode::Char('E') => return self.edit_definition(),
            _ => {}
        }
        match self.world_view.focus {
            Focus::Tree => self.on_tree_key(code),
            Focus::Sheet => self.on_sheet_key(code, times),
        }
    }

    fn on_tree_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('l') | KeyCode::Right => {
                self.world_view.tree.open();
                self.show_selected();
            }
            KeyCode::Char('h') | KeyCode::Left => {
                self.world_view.tree.close();
                self.show_selected();
            }
            KeyCode::Enter => match self.world_view.tree.row() {
                Some(Row::Kind(_)) => self.world_view.tree.toggle(),
                Some(Row::Object(..)) => self.focus_sheet(),
                None => {}
            },
            KeyCode::Char('a') => self.start_add(),
            KeyCode::Char('y') => {
                let name = self
                    .world_view
                    .tree
                    .object()
                    .map(|entry| entry.name.clone())
                    .unwrap_or_default();
                self.copy(name, "the name");
            }
            _ => {}
        }
    }

    fn on_sheet_key(&mut self, code: KeyCode, times: isize) {
        match code {
            KeyCode::Char('l') | KeyCode::Right => self.turn_dial(times),
            KeyCode::Char('h') | KeyCode::Left => self.turn_dial(-times),
            KeyCode::Enter | KeyCode::Char('e') => self.start_edit(),
            KeyCode::Char(' ') => self.toggle_flag(),
            KeyCode::Char('a') => {
                if let Some(sheet) = self.world_view.sheet.sheet() {
                    let kind = sheet.kind.id.clone();
                    let label = format!("new field of every {}: ", sheet.kind.label);
                    self.open_prompt(label, "", Goal::NewField { kind });
                }
            }
            KeyCode::Char('s') => self.toggle_hold(),
            KeyCode::Char('y') => {
                let value = self
                    .world_view
                    .sheet
                    .row()
                    .map(|row| row.shown.clone())
                    .unwrap_or_default();
                self.copy(value, "the value");
            }
            _ => {}
        }
    }

    // ---- adding ----

    fn start_add(&mut self) {
        let Some(kind) = self.world_view.tree.kind().cloned() else {
            return;
        };
        if kind.single {
            self.say(format!(
                "a story has one {} sheet, made with it: Enter opens it",
                kind.label
            ));
            return;
        }
        if kind.built_in && kind.key == "relationship" {
            return self.pick_partner(None, None);
        }
        let label = format!("new {}: ", kind.label);
        self.open_prompt(label, "", Goal::AddObject(kind));
    }

    pub(super) fn add_object(&mut self, kind: &Kind, typed: &str) {
        let added = self.story.add_object(&kind.id, typed);
        if let Some(object) = self.changed(added) {
            if self.view == View::World && self.world_view.tree.select(&object) {
                self.show_selected();
            }
            let name = self.world.name(&object).to_string();
            self.say(format!("added {} {name}", kind.label));
        }
    }

    /// A relationship is made by picking its two people, one after the
    /// other. `first` is the one already picked; `picked` the latest.
    pub(super) fn pick_partner(&mut self, first: Option<Id>, picked: Option<Id>) {
        let world = self.world.clone();
        match (first, picked) {
            (Some(first), Some(second)) => {
                let made = self.story.add_relationship(&first, &second);
                if let Some(relationship) = self.changed(made) {
                    self.open_sheet(&relationship);
                    // Named from the world as it is now, with the relationship in it.
                    let name = self.world.name(&relationship).to_string();
                    self.say(format!("{name} · h l set how each sees the other"));
                }
            }
            (None, Some(first)) => {
                let options = people(&world, Some(&first));
                let title = format!("{} and who?", world.name(&first));
                self.open_picker(Picker::one(title, options), Goal::Partner { first: Some(first) });
            }
            (first, None) => {
                let options = people(&world, first.as_ref());
                if options.len() < 2 && first.is_none() {
                    self.say("a relationship needs two characters: add them first");
                    return;
                }
                self.open_picker(Picker::one("relationship between", options), Goal::Partner { first });
            }
        }
    }

    pub(super) fn ask_field_shape(&mut self, kind: Id, label: &str) {
        if label.trim().is_empty() {
            self.message = Some(("a field needs a name".to_string(), true));
            return;
        }
        let options = SHAPE_WORDS
            .iter()
            .map(|word| Pick::new(format!("{word:<7} {}", shape_words(word)), *word))
            .collect();
        let goal = Goal::NewFieldShape {
            kind,
            label: label.trim().to_string(),
        };
        self.open_picker(Picker::one(format!("{}: what it holds", label.trim()), options), goal);
    }

    pub(super) fn add_field(&mut self, kind: &Id, label: &str, shape: &str) {
        let added = self.story.add_field(kind, label, shape);
        if let Some(field) = self.changed(added) {
            self.world_view.sheet.select(&field, Side::Both);
            let more = if shape == "dial" || shape == "choice" {
                " · E sets its range or its options"
            } else {
                ""
            };
            self.say(format!("added the field {label}{more}"));
        }
    }

    pub(super) fn add_kind(&mut self, label: &str) {
        let added = self.story.add_kind(label);
        if let Some(kind) = self.changed(added) {
            // The new kind is put under the cursor, so that the a the message
            // speaks of adds one of it.
            self.show_view(View::World);
            if self.world_view.tree.select_kind(&kind) {
                self.world_view.focus = Focus::Tree;
                self.show_selected();
            }
            let label = self
                .world
                .kind(&kind)
                .map_or_else(String::new, |kind| kind.label.clone());
            self.say(format!(
                "added the kind {label}: a adds one, and a on its sheet adds fields"
            ));
        }
    }

    // ---- changing a field ----

    fn start_edit(&mut self) {
        let world = self.world.clone();
        if let Some(link) = self.world_view.sheet.link().cloned() {
            return self.jump_to(link.target);
        }
        let (Some(sheet), Some(row)) = (self.world_view.sheet.sheet(), self.world_view.sheet.row()) else {
            return;
        };
        let (object, field, side) = (sheet.object.clone(), row.field.id.clone(), row.side);
        let label = match side {
            Side::Both => row.field.label.clone(),
            _ => format!("{} {}", row.field.label, world.direction(&object, side)),
        };
        // An edit changes the opening value, even while the sheet shows the
        // value after an event (`@`), so it starts from the opening value:
        // Enter twice changes nothing.
        let current = world.value(&object, &field, side).cloned();
        match &row.field.shape {
            Shape::Line | Shape::When | Shape::Tags | Shape::Number => {
                let start = match (&row.field.shape, &current) {
                    (Shape::Number, Some(Value::Number(n))) => n.to_string(),
                    (_, Some(value)) => world.shown(&row.field, value),
                    (_, None) => String::new(),
                };
                self.open_prompt(format!("{label}: "), &start, Goal::SetText { object, field, side });
            }
            Shape::Dial(dial) => {
                let start = current
                    .as_ref()
                    .and_then(Value::number)
                    .map_or_else(String::new, |n| n.to_string());
                let prompt = format!("{label} ({} to {}): ", dial.low, dial.high);
                self.open_prompt(prompt, &start, Goal::SetText { object, field, side });
            }
            Shape::Prose => {
                let text = current.as_ref().and_then(Value::text).unwrap_or("").to_string();
                self.open_editor(text, ".md", Editing::Prose { object, field, side });
            }
            Shape::Flag => self.toggle_flag(),
            Shape::Choice(choices) => {
                let mut options = vec![Pick::none("(not set)")];
                options.extend(
                    choices
                        .iter()
                        .map(|choice| Pick::new(choice.label.clone(), choice.id.0.clone())),
                );
                let held = current.as_ref().and_then(Value::text);
                let picker = Picker::one(label, options).point_at(held);
                self.open_picker(picker, Goal::SetValue { object, field, side });
            }
            Shape::Ref(target) => {
                let mut options = vec![Pick::none("(not set)")];
                options.extend(candidates(&world, target.as_ref(), &object));
                let held = current.as_ref().and_then(Value::text);
                let picker = Picker::one(label, options).point_at(held);
                self.open_picker(picker, Goal::SetValue { object, field, side });
            }
            Shape::Refs(target) => {
                let held: Vec<String> = current
                    .as_ref()
                    .and_then(Value::text)
                    .map(crate::model::ref_ids)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|id| id.0)
                    .collect();
                let options = candidates(&world, target.as_ref(), &object);
                let picker = Picker::several(label, options, |pick| {
                    pick.value.as_ref().is_some_and(|value| held.contains(value))
                });
                self.open_picker(picker, Goal::SetRefs { object, field });
            }
            Shape::Field => {
                let Some(target) = world.reference(&object, "target") else {
                    self.say("say what the impact is on first: its on field");
                    return;
                };
                let mut options = vec![Pick::none("(no field: a change of fortune)")];
                options.extend(fields_of(&world, &target));
                let held = current.as_ref().and_then(Value::text);
                let picker = Picker::one(label, options).point_at(held);
                self.open_picker(picker, Goal::SetValue { object, field, side });
            }
            Shape::Order => {}
        }
    }

    fn turn_dial(&mut self, steps: isize) {
        let (Some(sheet), Some(row)) = (self.world_view.sheet.sheet(), self.world_view.sheet.row()) else {
            return;
        };
        if !matches!(row.field.shape, Shape::Dial(_)) {
            let label = row.field.label.clone();
            self.say(format!("{label} is not a dial: press Enter to change it"));
            return;
        }
        let (object, field, side) = (sheet.object.clone(), row.field.id.clone(), row.side);
        let changed = self.story.step_dial(&object, &field, side, steps as i64);
        self.changed(changed);
    }

    fn toggle_flag(&mut self) {
        let (Some(sheet), Some(row)) = (self.world_view.sheet.sheet(), self.world_view.sheet.row()) else {
            return;
        };
        if !matches!(row.field.shape, Shape::Flag) {
            return;
        }
        let (object, field) = (sheet.object.clone(), row.field.id.clone());
        let changed = self.story.toggle_flag(&object, &field);
        self.changed(changed);
    }

    fn toggle_hold(&mut self) {
        let (Some(sheet), Some(row)) = (self.world_view.sheet.sheet(), self.world_view.sheet.row()) else {
            return;
        };
        let (object, field, label) = (sheet.object.clone(), row.field.id.clone(), row.field.label.clone());
        let held = self.story.toggle_hold(&object, &field);
        if let Some(held) = self.changed(held) {
            self.world_view.sheet.select(&field, Side::Both);
            if held {
                self.say(format!(
                    "{label} is static now: no event changes it (s again lets it change)"
                ));
            } else {
                self.say(format!("{label} changes with events again"));
            }
        }
    }

    fn toggle_lock(&mut self) {
        let object = match self.world_view.focus {
            Focus::Tree => self.world_view.tree.object().map(|entry| entry.id.clone()),
            Focus::Sheet => self.world_view.sheet.sheet().map(|sheet| sheet.object.clone()),
        };
        let Some(object) = object else {
            self.say("move to an object to lock it");
            return;
        };
        let locked = self.story.toggle_lock(&object);
        if let Some(locked) = self.changed(locked) {
            let name = self.world.name(&object).to_string();
            if locked {
                self.say(format!("{name} is locked: models and agents must leave it alone"));
            } else {
                self.say(format!("{name} is unlocked"));
            }
        }
    }

    fn edit_definition(&mut self) {
        let target = match self.world_view.focus {
            Focus::Tree => self
                .world_view
                .tree
                .kind()
                .map(|kind| DefinitionTarget::Kind(kind.id.clone())),
            Focus::Sheet => self
                .world_view
                .sheet
                .row()
                .map(|row| DefinitionTarget::Field(row.field.id.clone())),
        };
        let Some(target) = target else { return };
        self.edit_definition_of(target);
    }

    pub(super) fn edit_definition_of(&mut self, target: DefinitionTarget) {
        match self.story.definition_text(&target) {
            Ok(text) => self.open_editor(text, ".txt", Editing::Definition(target)),
            Err(error) => self.message = Some((error, true)),
        }
    }

    // ---- deleting ----

    pub(super) fn delete_in_world(&mut self) {
        match self.world_view.focus {
            Focus::Tree => {
                let (Some(entry), Some(kind)) = (
                    self.world_view.tree.object().cloned(),
                    self.world_view.tree.kind().cloned(),
                ) else {
                    self.say("move to an object to delete it");
                    return;
                };
                let deleted = self.story.delete_object(&entry.id);
                if self.changed(deleted).is_some() {
                    self.say(format!("deleted {} {} (u brings it back)", kind.label, entry.name));
                }
            }
            Focus::Sheet => {
                let Some(row) = self.world_view.sheet.row() else { return };
                if row.field.built_in {
                    let label = row.field.label.clone();
                    self.say(format!(
                        "{label} is built in and stays; Enter and an empty value clears it"
                    ));
                    return;
                }
                let (field, label) = (row.field.id.clone(), row.field.label.clone());
                let removed = self.story.remove_field(&field);
                if self.changed(removed).is_some() {
                    self.say(format!("removed the field {label} (u brings it back, values and all)"));
                }
            }
        }
    }

    // ---- going places ----

    /// `gd`: go to what the field under the cursor points at.
    pub(super) fn follow(&mut self) {
        if self.world_view.focus == Focus::Tree {
            return self.say("gd works on the sheet: it goes to what a field points at");
        }
        if let Some(link) = self.world_view.sheet.link().cloned() {
            return self.jump_to(link.target);
        }
        let world = self.world.clone();
        let Some(row) = self.world_view.sheet.row() else { return };
        let targets: Vec<Id> = match (&row.field.shape, row.value.as_ref().and_then(Value::text)) {
            (Shape::Ref(_), Some(id)) => vec![Id::new(id)],
            (Shape::Refs(_), Some(ids)) => crate::model::ref_ids(ids),
            _ => Vec::new(),
        };
        let targets: Vec<Id> = targets.into_iter().filter(|id| world.contains(id)).collect();
        match targets.as_slice() {
            [] => self.say("this field points at nothing: gd follows a reference"),
            [one] => self.jump_to(one.clone()),
            many => {
                let options = many.iter().map(|id| Pick::new(world.name(id), id.0.clone())).collect();
                self.open_picker(Picker::one("go to", options), Goal::Follow);
            }
        }
    }

    pub(super) fn jump_to(&mut self, target: Id) {
        if let Some(here) = self.world_view.sheet.sheet().map(|sheet| sheet.object.clone()) {
            self.world_view.jumps.push(here);
        }
        self.open_sheet(&target);
    }

    /// `Ctrl-o`: back to where `gd` left from.
    pub(super) fn come_back(&mut self) {
        while let Some(back) = self.world_view.jumps.pop() {
            if self.world.contains(&back) {
                self.open_sheet(&back);
                return;
            }
        }
        self.say("nowhere to come back to: gd goes somewhere first");
    }

    /// `@`: pick the event the sheet shows values after.
    fn ask_point_in_story(&mut self) {
        let world = self.world.clone();
        let mut options = vec![Pick::none("the opening: before any event (@@)")];
        let told = plot::telling(&world);
        for event in plot::story_time(&world, &told) {
            options.push(Pick::new(world.name(&event), event.0.clone()));
        }
        let at = self.world_view.at.as_ref().map(|id| id.0.clone());
        let picker = Picker::one("show values after", options).point_at(at.as_deref());
        self.open_picker(picker, Goal::PointInStory);
    }

    pub(super) fn set_point_in_story(&mut self, event: Option<Id>) {
        self.world_view.at = event;
        self.show_selected();
        // The sheet's title names the event; the message says what an edit
        // there does, which is the surprise.
        match &self.world_view.at {
            Some(_) => self.say("edits still change the opening values · @@ goes back to them"),
            None => self.say("the opening values"),
        }
    }
}

/// An object's sheet and what goes around it, as it stands after `at`.
fn sheet_for(world: &World, object: &Id, at: Option<&Id>) -> Option<(Sheet, Around)> {
    let mut sheet = world.sheet(object)?;
    let mut around = Around::default();
    if sheet.kind.key == "relationship" {
        around.sides = [world.direction(object, Side::AB), world.direction(object, Side::BA)];
    }
    if let Some(event) = at.filter(|event| world.contains(event)) {
        let told = plot::telling(world);
        let standing = plot::standing(world, object, event, &told);
        for row in &mut sheet.rows {
            if let Some(stands) = standing.get(&(row.field.id.clone(), row.side))
                && let Some(moved_by) = &stands.moved_by
            {
                row.value = stands.value.clone();
                row.shown = row
                    .value
                    .as_ref()
                    .map_or_else(String::new, |value| world.shown(&row.field, value));
                row.moved_by = Some(world.name(moved_by).to_string());
            }
        }
        around.at = Some(world.name(event).to_string());
    }
    for row in &sheet.rows {
        if let (Some(key), false) = (&row.field.content, row.field.ceiling)
            && let Some(level) = row.value.as_ref().and_then(Value::number)
            && let Some((ceiling, by)) = content::ceiling(world, object, key)
            && level > ceiling
        {
            around.held_down.push((row.field.id.clone(), ceiling, by));
        }
    }
    let key = sheet.kind.key.as_str();
    let built_in = sheet.kind.built_in;
    if built_in {
        add_links(world, object, key, &mut around);
    }
    Some((sheet, around))
}

/// What points at an object, listed under its sheet, and the line that
/// sums it up.
fn add_links(world: &World, object: &Id, key: &str, around: &mut Around) {
    let link = |label: String, target: &Id| Link {
        label,
        target: target.clone(),
    };
    let events_with = |field: &str| {
        world
            .objects_of_key("event")
            .into_iter()
            .filter(|event| world.references(&event.id, field).contains(object))
            .count()
    };
    match key {
        "character" => {
            let known: Vec<Id> = world.pointing_at("knowledge", "holder", object);
            let wrong = known
                .iter()
                .filter(|knowledge| world.choice(knowledge, "how") == Some("believes it wrongly"))
                .count();
            let mut summary = String::new();
            // Dynamic but never changed: an impact is missing, or they need
            // not be dynamic. Either way the author should know, so it comes
            // first, where a narrow pane does not cut it. (CHECK-007)
            if world.is_dynamic(object) && world.pointing_at("impact", "target", object).is_empty() {
                summary.push_str("dynamic, yet no event changes them · ");
            }
            summary.push_str(&format!("knows {} facts", known.len() - wrong));
            if wrong > 0 {
                summary.push_str(&format!(" · believes {wrong} wrongly"));
            }
            summary.push_str(&format!(" · in {} events", events_with("who")));
            around.summary = Some(summary);
            for relationship in world.relationships_of(object) {
                let other = [world.reference(&relationship, "a"), world.reference(&relationship, "b")]
                    .into_iter()
                    .flatten()
                    .find(|id| id != object);
                let other = other.map_or("?".to_string(), |id| world.name(&id).to_string());
                let kinds = world.text(&relationship, "kinds").unwrap_or("");
                let label = if kinds.is_empty() {
                    format!("⇄ {other}")
                } else {
                    format!("⇄ {other} · {kinds}")
                };
                around.links.push(link(label, &relationship));
            }
            for knowledge in known {
                if let Some(fact) = world.reference(&knowledge, "fact") {
                    let verb = if world.choice(&knowledge, "how") == Some("believes it wrongly") {
                        "believes"
                    } else {
                        "knows"
                    };
                    around.links.push(link(format!("{verb}: {}", world.name(&fact)), &fact));
                }
            }
        }
        "event" => {
            for impact in world.pointing_at("impact", "event", object) {
                let line = crate::tui::plot::impact_line(world, &impact);
                around.links.push(link(format!("impact: {line}"), &impact));
            }
            for note in world.pointing_at("content_note", "on", object) {
                around
                    .links
                    .push(link(format!("content note: {}", world.name(&note)), &note));
            }
            for scene in world.objects_of_key("scene") {
                if world.references(&scene.id, "tells").contains(object) {
                    around
                        .links
                        .push(link(format!("told in: {}", world.name(&scene.id)), &scene.id));
                }
            }
            let mut causes = Vec::new();
            for later in world.objects_of_key("event") {
                if world.references(&later.id, "caused_by").contains(object) {
                    causes.push(later.id.clone());
                }
            }
            for later in causes {
                around
                    .links
                    .push(link(format!("leads to: {}", world.name(&later)), &later));
            }
        }
        "fact" => {
            for knowledge in world.pointing_at("knowledge", "fact", object) {
                around.links.push(link(world.name(&knowledge).to_string(), &knowledge));
            }
        }
        "topic" => {
            for note in world.pointing_at("content_note", "topic", object) {
                around.links.push(link(world.name(&note).to_string(), &note));
            }
        }
        "arc" => around.summary = Some(format!("{} events on it", events_with("arcs"))),
        "place" => {
            let here = world
                .objects_of_key("event")
                .into_iter()
                .filter(|event| world.reference(&event.id, "where").as_ref() == Some(object))
                .count();
            around.summary = Some(format!("{here} events happen here"));
        }
        "group" => around.summary = Some(format!("in {} events", events_with("groups"))),
        "relationship" => {
            let moved = world.pointing_at("impact", "target", object).len();
            if moved > 0 {
                around.summary = Some(format!("{moved} impacts on it"));
            }
            for impact in world.pointing_at("impact", "target", object) {
                let event = world.reference(&impact, "event");
                let amount = world.number(&impact, "amount").unwrap_or(0);
                if let Some(event) = event {
                    around
                        .links
                        .push(link(format!("{}: {}", world.name(&event), signed(amount)), &event));
                }
            }
        }
        _ => {}
    }
}

/// The characters, for picking the people of a relationship; leaving out
/// one already picked.
fn people(world: &World, leave_out: Option<&Id>) -> Vec<Pick> {
    world
        .objects_of_key("character")
        .into_iter()
        .filter(|person| Some(&person.id) != leave_out)
        .map(|person| Pick::new(world.name(&person.id), person.id.0.clone()))
        .collect()
}

/// The objects a reference may point at: those of its kind, or of every
/// kind with the kind named, never the object itself.
fn candidates(world: &World, target: Option<&Id>, object: &Id) -> Vec<Pick> {
    match target {
        Some(kind) => world
            .objects_of(kind)
            .filter(|found| found.id != *object)
            .map(|found| Pick::new(world.name(&found.id), found.id.0.clone()))
            .collect(),
        None => world
            .all()
            .iter()
            .filter(|found| found.id != *object)
            .filter(|found| world.kind(&found.kind).is_some_and(|kind| !kind.single && !kind.folded))
            .map(|found| {
                let kind = world.kind(&found.kind).map_or("", |kind| kind.label.as_str());
                Pick::new(format!("{} · {kind}", world.name(&found.id)), found.id.0.clone())
            })
            .collect(),
    }
}

/// The fields of `target`'s kind an impact may change.
pub(super) fn fields_of(world: &World, target: &Id) -> Vec<Pick> {
    let Some(kind) = world.kind_of(target) else {
        return Vec::new();
    };
    world
        .fields(&kind.id)
        .iter()
        .filter(|field| {
            !field.hidden && !field.is_name && !matches!(field.shape, Shape::Prose | Shape::Order | Shape::Field)
        })
        .filter(|field| !(kind.key == "relationship" && matches!(field.key.as_str(), "a" | "b")))
        .map(|field| Pick::new(field.label.clone(), field.id.0.clone()))
        .collect()
}

/// What each type of field holds, in a few words, for the list `a` opens.
fn shape_words(word: &str) -> &'static str {
    match word {
        "line" => "one line of text",
        "prose" => "long text, written in your editor",
        "dial" => "a number on a scale, with words for each stretch",
        "number" => "a whole number",
        "choice" => "one of a list you set",
        "tags" => "several short labels",
        "ref" => "one other thing in the story",
        "refs" => "several other things",
        "flag" => "yes or no",
        "when" => "a moment in story time, in your words",
        _ => "",
    }
}
