//! The Plot view's keys: moving events, tuning them in place, and their
//! impacts in the pane below. (PLOT-002, PLOT-003, PLOT-004, PLOT-008)

use ratatui::crossterm::event::KeyCode;

use super::world::fields_of;
use super::{App, Goal, View};
use crate::model::{Id, Side, Value, join_ids};
use crate::plot;
use crate::tools::Order;
use crate::tui::overlay::{Pick, Picker};
use crate::tui::plot::{Column, Line};

/// Shown by `?` in the plot. Kept in step with the keys below by hand.
pub(super) const HELP_PLOT: &str = "\
The plot: events down the screen, arcs as lanes, magnitude and tension.

  j  k             select an event     (5j moves five)
  gg  G            the first event, the last
  J  K             move it later, earlier   (5J)
                   on a chapter's heading: move the chapter
  v                select several, then J K or dd move them together
  dd  p  P         cut the event; put it after, before another
  h  l             lower, raise the dial lit in the heading
  w  b  0          next, previous, first column: the arc lanes, then the dials
  Space            on a lane: the event joins that arc, or leaves it
  i  Tab          its impacts, in the pane below
  o  O             a new event after, before this one
  c                the earlier events that caused it
  t                telling order, or story time   (↶ told out of time)
  C                the content dials in place of magnitude and tension
  zc zo za         fold, open, turn over this chapter;  zM zR all
  Enter            the event's whole sheet, in World
  gs               the scene that tells it, in Draft
  y                copy its summary";

/// Shown by `?` in the impact pane.
pub(super) const HELP_IMPACTS: &str = "\
Impacts: what the event does to someone or something.

  j  k             the next impact, the one before
  gg  G            the first impact, the last
  a                a new impact: pick who or what it is on
  h  l             worse off, better off   (−5 to +5)
  e                what changes, in a few words
  f                a field of theirs it changes, and to what
  dd               remove the impact
  Enter            its whole sheet, in World
  zc zo za zM zR   fold and open chapters, as among the events
  Esc  i  Tab      back to the events";

impl App {
    pub(super) fn on_plot_key(&mut self, code: KeyCode, times: isize) {
        if self.plot.on_impacts {
            return self.on_impact_key(code, times);
        }
        match code {
            KeyCode::Char('J') => self.move_in_plot(times as i64),
            KeyCode::Char('K') => self.move_in_plot(-(times as i64)),
            KeyCode::Char('p') => self.put_events(true),
            KeyCode::Char('P') => self.put_events(false),
            KeyCode::Char('v') => {
                self.plot.anchor = match (&self.plot.anchor, self.plot.event()) {
                    (None, Some(event)) => Some(event.clone()),
                    _ => None,
                };
            }
            KeyCode::Char('l') | KeyCode::Right => self.turn_plot_dial(times as i64),
            KeyCode::Char('h') | KeyCode::Left => self.turn_plot_dial(-(times as i64)),
            // Tab moves between panes, as in every view of the family's
            // viewers (convention 11.4); w and b step through the columns,
            // as they step through words in vi.
            KeyCode::Tab | KeyCode::BackTab => self.focus_impacts(),
            KeyCode::Char('w') => self.plot.next_column(true),
            KeyCode::Char('b') => self.plot.next_column(false),
            // 0 is a motion, never the start of a count. (Convention 11.3)
            KeyCode::Char('0') => self.plot.first_column(),
            KeyCode::Char(' ') => self.toggle_arc(),
            KeyCode::Char('i') => self.focus_impacts(),
            KeyCode::Char('o') => self.ask_new_event(true),
            KeyCode::Char('O') => self.ask_new_event(false),
            KeyCode::Char('c') => self.ask_caused_by(),
            KeyCode::Char('t') => {
                self.plot.switch_order();
                let order = match self.plot.order {
                    Order::Telling => "telling order: as the book tells it",
                    Order::Time => "story time: as it happens · J K now move events in time",
                };
                self.say(order);
            }
            KeyCode::Char('C') => {
                self.plot.content = !self.plot.content;
                self.plot.first_dial();
            }
            KeyCode::Enter => match self.plot.line() {
                Some(Line::Event(event)) => {
                    let event = event.id.clone();
                    self.open_sheet(&event);
                }
                Some(Line::Chapter(_)) => self.plot.fold(None),
                None => {}
            },
            KeyCode::Char('y') => {
                let name = self
                    .plot
                    .event()
                    .map(|id| self.world.name(id).to_string())
                    .unwrap_or_default();
                self.copy(name, "the summary");
            }
            _ => {}
        }
    }

    fn on_impact_key(&mut self, code: KeyCode, times: isize) {
        match code {
            KeyCode::Char('i') | KeyCode::Tab | KeyCode::BackTab => self.plot.on_impacts = false,
            KeyCode::Char('a') => self.ask_impact_target(),
            KeyCode::Char('l') | KeyCode::Right => self.turn_impact(times as i64),
            KeyCode::Char('h') | KeyCode::Left => self.turn_impact(-(times as i64)),
            KeyCode::Char('e') => {
                if let Some(impact) = self.plot.impact() {
                    let words = self.world.text(&impact, "what").unwrap_or("").to_string();
                    self.open_prompt("what changes: ", &words, Goal::ImpactWords { impact });
                }
            }
            KeyCode::Char('f') => self.ask_impact_field(),
            KeyCode::Enter => {
                if let Some(impact) = self.plot.impact() {
                    self.open_sheet(&impact);
                }
            }
            _ => {}
        }
    }

    pub(super) fn focus_impacts(&mut self) {
        if self.plot.event().is_none() {
            self.say("move to an event first: its impacts show below");
            return;
        }
        self.plot.on_impacts = true;
        if self.plot.impacts().is_empty() {
            self.say("no impacts yet: a adds one");
        }
    }

    pub(super) fn on_z_key(&mut self, code: KeyCode) {
        if !self.plot.has_chapters() {
            self.say("folds work on chapters: there are none in this order");
            return;
        }
        match code {
            KeyCode::Char('c') => self.plot.fold(Some(false)),
            KeyCode::Char('o') => self.plot.fold(Some(true)),
            KeyCode::Char('a') => self.plot.fold(None),
            KeyCode::Char('M') => self.plot.fold_all(false),
            KeyCode::Char('R') => self.plot.fold_all(true),
            _ => {}
        }
    }

    // ---- moving events ----

    fn move_in_plot(&mut self, steps: i64) {
        if let Some(Some(chapter)) = self.plot.chapter() {
            let chapter = chapter.clone();
            let moved = self.story.move_in_book(&chapter, steps);
            if let Some(false) = self.changed(moved) {
                self.say("the chapter is already at that end of the book");
            }
            return;
        }
        let run = self.plot.selection();
        if run.is_empty() {
            return;
        }
        let order = self.plot.order;
        let moved = self.story.move_events(&run, steps, order);
        match self.changed(moved) {
            Some(true) => {
                self.plot.select(&run[0]);
            }
            Some(false) => self.say("already at that end"),
            None => {}
        }
    }

    /// `dd`: take the selected events out, to be put back with `p` or `P`.
    pub(super) fn cut_events(&mut self) {
        if self.plot.on_impacts {
            if let Some(impact) = self.plot.impact() {
                let deleted = self.story.delete_object(&impact);
                if self.changed(deleted).is_some() {
                    self.say("removed the impact (u brings it back)");
                }
            }
            return;
        }
        if let Some(Some(_)) = self.plot.chapter() {
            self.say("dd takes out events; a chapter is deleted from its sheet in World");
            return;
        }
        let run = self.plot.selection();
        if run.is_empty() {
            return;
        }
        let deleted = self.story.delete_objects(&run);
        if self.changed(deleted).is_some() {
            let count = run.len();
            self.plot.cut = run;
            self.plot.anchor = None;
            let what = if count == 1 {
                "the event".to_string()
            } else {
                format!("{count} events")
            };
            self.say(format!("cut {what} · p puts after the cursor, P before · u undoes"));
        }
    }

    fn put_events(&mut self, after: bool) {
        if self.plot.cut.is_empty() {
            self.say("nothing is cut: dd cuts an event first");
            return;
        }
        let Some(anchor) = self.plot.event().cloned() else {
            self.say("p and P put next to an event: move to one");
            return;
        };
        let run = self.plot.cut.clone();
        let order = self.plot.order;
        let put = self.story.put_events(&run, &anchor, after, order);
        if self.changed(put).is_some() {
            self.plot.cut.clear();
            self.plot.select(&run[0]);
        }
    }

    // ---- tuning in place ----

    fn turn_plot_dial(&mut self, steps: i64) {
        let Some(event) = self.plot.event().cloned() else {
            return;
        };
        let Column::Dial(at) = self.plot.column() else {
            self.say("h l turn a dial: w to the magnitude or tension column");
            return;
        };
        let key = self.plot.dial_key(at).to_string();
        let Some(field) = self.event_field(&key) else { return };
        let turned = self.story.step_dial(&event, &field, Side::Both, steps);
        self.changed(turned);
    }

    fn toggle_arc(&mut self) {
        let Some(event) = self.plot.event().cloned() else {
            return;
        };
        let Column::Lane(lane) = self.plot.column() else {
            self.say("Space works on a lane: w to an arc's column");
            return;
        };
        let Some(arc) = self.plot.lane(lane).cloned() else {
            return;
        };
        let Some(field) = self.event_field("arcs") else { return };
        let mut arcs = self.world.references(&event, "arcs");
        let on = arcs.contains(&arc);
        if on {
            arcs.retain(|id| *id != arc);
        } else {
            arcs.push(arc.clone());
        }
        let value = (!arcs.is_empty()).then(|| Value::Text(join_ids(&arcs)));
        let set = self.story.set_value(&event, &field, Side::Both, value);
        if self.changed(set).is_some() {
            let name = self.world.name(&arc).to_string();
            self.say(if on {
                format!("off the arc {name}")
            } else {
                format!("on the arc {name}")
            });
        }
    }

    /// The field of the built-in event kind with this key.
    fn event_field(&mut self, key: &str) -> Option<Id> {
        let found = self
            .world
            .kind_by_key("event")
            .and_then(|kind| self.world.field_by_key(&kind.id, key))
            .map(|field| field.id.clone());
        if found.is_none() {
            self.message = Some((format!("this story's events have no {key} field"), true));
        }
        found
    }

    fn ask_new_event(&mut self, after: bool) {
        let anchor = self.plot.event().cloned();
        let label = match &anchor {
            Some(event) => {
                let way = if after { "after" } else { "before" };
                format!(
                    "new event {way} {}: ",
                    crate::tui::text::fit(self.world.name(event), 30)
                )
            }
            None => "new event: ".to_string(),
        };
        self.open_prompt(label, "", Goal::NewEvent { anchor, after });
    }

    pub(super) fn add_event(&mut self, anchor: Option<Id>, after: bool, summary: &str) {
        if summary.trim().is_empty() {
            self.message = Some(("an event needs a summary: what happens, in a line".to_string(), true));
            return;
        }
        let added = self.story.add_event_near(anchor.as_ref(), after, summary);
        if let Some(event) = self.changed(added) {
            if self.view == View::Plot {
                self.plot.select(&event);
            }
            self.say("added · h l magnitude · w tension · i impacts");
        }
    }

    fn ask_caused_by(&mut self) {
        let Some(event) = self.plot.event().cloned() else {
            return;
        };
        let world = self.world.clone();
        let held: Vec<Id> = world.references(&event, "caused_by");
        let options: Vec<Pick> = plot::telling(&world)
            .into_iter()
            .filter(|other| *other != event)
            .map(|other| Pick::new(world.name(&other), other.0.clone()))
            .collect();
        let picker = Picker::several(format!("{} was caused by", world.name(&event)), options, |pick| {
            pick.value
                .as_ref()
                .is_some_and(|value| held.iter().any(|id| id.0 == *value))
        });
        self.open_picker(picker, Goal::CausedBy { event });
    }

    pub(super) fn set_caused_by(&mut self, event: &Id, ticked: Vec<String>) {
        let Some(field) = self.event_field("caused_by") else {
            return;
        };
        let ids: Vec<Id> = ticked.into_iter().map(Id::new).collect();
        let value = (!ids.is_empty()).then(|| Value::Text(join_ids(&ids)));
        let set = self.story.set_value(event, &field, Side::Both, value);
        self.changed(set);
    }

    /// `gs`: over to the Draft view, at the scene telling this event.
    /// `:beats NAME`: a beat template's placeholder events, at the end of
    /// the telling, in the arc whose sheet is open in World if one is.
    /// One change: `u` takes them all back. (PLOT-010)
    pub(super) fn add_beats(&mut self, named: &str) {
        if named.is_empty() {
            let said = format!(":beats NAME adds a template's events: {}", crate::beats::names());
            return self.say(said);
        }
        let Some(template) = crate::beats::named(named) else {
            return self.message = Some((crate::beats::unknown(named), true));
        };
        let arc = match self.view {
            View::World => self
                .world_view
                .sheet
                .sheet()
                .map(|sheet| sheet.object.clone())
                .filter(|object| self.world.is_kind(object, "arc")),
            _ => None,
        };
        let added = self.story.add_beats(template, arc.as_ref());
        if let Some(events) = self.changed(added) {
            let into = arc.map_or(String::new(), |arc| format!(" to {}", self.world.name(&arc)));
            self.show_view(View::Plot);
            if let Some(first) = events.first() {
                self.plot.select(first);
            }
            self.say(format!(
                "added {} {} beats{into} · rename and move them as the story needs · u takes them back",
                events.len(),
                template.name
            ));
        }
    }

    pub(super) fn go_to_scene(&mut self) {
        let Some(event) = self.plot.event().cloned() else {
            return;
        };
        self.show_view(View::Draft);
        if self.draft.select(&event) {
            self.load_pager();
        } else {
            let shown = self.world.choice(&event, "shown").unwrap_or("on the page").to_string();
            self.say(format!("no scene tells it: it is {shown}, not on the page"));
        }
    }

    // ---- impacts (PLOT-004, PLOT-011) ----

    fn ask_impact_target(&mut self) {
        let Some(event) = self.plot.event().cloned() else {
            return;
        };
        let world = self.world.clone();
        let mut options = Vec::new();
        // An item too: an impact that sets who holds it is how one is
        // gained partway through the book.
        for key in ["character", "relationship", "arc", "group", "place", "item"] {
            for object in world.objects_of_key(key) {
                let kind = world.kind(&object.kind).map_or("", |kind| kind.label.as_str());
                options.push(Pick::new(
                    format!("{} · {kind}", world.name(&object.id)),
                    object.id.0.clone(),
                ));
            }
        }
        if options.is_empty() {
            self.say("nothing for an impact to be on yet: add a character, arc or place in World");
            return;
        }
        self.open_picker(Picker::one("an impact on", options), Goal::ImpactOn { event });
    }

    pub(super) fn add_impact(&mut self, event: &Id, target: &Id) {
        let added = self.story.add_joined("impact", &[("event", event), ("target", target)]);
        if let Some(impact) = self.changed(added) {
            self.plot.select(event);
            self.plot.on_impacts = true;
            self.plot.select_impact(&impact);
            self.say("h l worse or better off · e what changes · f a field it changes");
        }
    }

    fn impact_field_id(&mut self, key: &str) -> Option<Id> {
        let found = self
            .world
            .kind_by_key("impact")
            .and_then(|kind| self.world.field_by_key(&kind.id, key))
            .map(|field| field.id.clone());
        if found.is_none() {
            self.message = Some((format!("this story's impacts have no {key} field"), true));
        }
        found
    }

    fn turn_impact(&mut self, steps: i64) {
        let Some(impact) = self.plot.impact() else {
            self.say("no impact here: a adds one");
            return;
        };
        let Some(field) = self.impact_field_id("amount") else {
            return;
        };
        let turned = self.story.step_dial(&impact, &field, Side::Both, steps);
        if self.changed(turned).is_some() {
            self.plot.select_impact(&impact);
        }
    }

    pub(super) fn set_impact_text(&mut self, impact: &Id, key: &str, typed: &str) {
        let Some(field) = self.impact_field_id(key) else { return };
        let set = self.story.set_text(impact, &field, Side::Both, typed);
        if self.changed(set).is_some() {
            self.plot.select_impact(impact);
        }
    }

    fn ask_impact_field(&mut self) {
        let Some(impact) = self.plot.impact() else {
            self.say("no impact here: a adds one");
            return;
        };
        let world = self.world.clone();
        let Some(target) = world.reference(&impact, "target") else {
            return;
        };
        if !world.is_dynamic(&target) {
            let name = world.name(&target).to_string();
            self.message = Some((format!("{name} is static: set their over time to dynamic first"), true));
            return;
        }
        let mut options = vec![Pick::none("(no field: a change of fortune)")];
        options.extend(fields_of(&world, &target));
        let held = world.text(&impact, "field").map(str::to_string);
        let picker = Picker::one(format!("which field of {}", world.name(&target)), options).point_at(held.as_deref());
        self.open_picker(picker, Goal::ImpactField { impact });
    }

    pub(super) fn set_impact_field(&mut self, impact: &Id, field: Option<String>) {
        let Some(slot) = self.impact_field_id("field") else {
            return;
        };
        let value = field.clone().map(Value::Text);
        let set = self.story.set_value(impact, &slot, Side::Both, value);
        if self.changed(set).is_none() {
            return;
        }
        self.plot.select_impact(impact);
        let Some(chosen) = field.and_then(|id| self.world.field(&Id::new(id)).cloned()) else {
            return;
        };
        if chosen.each_way {
            let options = vec![
                Pick::new("both ways", "both ways"),
                Pick::new("first to second", "first to second"),
                Pick::new("second to first", "second to first"),
            ];
            let picker = Picker::one(format!("{}: which way", chosen.label), options);
            self.open_picker(picker, Goal::ImpactDirection { impact: impact.clone() });
        } else {
            self.ask_impact_change(impact);
        }
    }

    pub(super) fn set_impact_direction(&mut self, impact: &Id, direction: Option<String>) {
        let Some(slot) = self.impact_field_id("direction") else {
            return;
        };
        let Some(direction) = direction else { return };
        let world = self.world.clone();
        let option = world.kind_by_key("impact").and_then(|kind| {
            world
                .field_by_key(&kind.id, "direction")
                .and_then(|field| match &field.shape {
                    crate::model::Shape::Choice(options) => options
                        .iter()
                        .find(|option| option.label == direction)
                        .map(|option| option.id.0.clone()),
                    _ => None,
                })
        });
        let set = self.story.set_value(impact, &slot, Side::Both, option.map(Value::Text));
        if self.changed(set).is_some() {
            self.ask_impact_change(impact);
        }
    }

    fn ask_impact_change(&mut self, impact: &Id) {
        let change = self.world.change_words(impact).unwrap_or_default();
        let label = "to (+2 or −1 moves a dial; anything else is the new value): ";
        self.open_prompt(label, &change, Goal::ImpactChange { impact: impact.clone() });
    }
}
