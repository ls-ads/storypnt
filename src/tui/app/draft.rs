//! The Draft view's keys: the manuscript tree on the left, the scene under
//! the cursor to read on the right, or its brief. (TEXT-001, TEXT-004,
//! EDIT-002, GEN-002)

use ratatui::crossterm::event::KeyCode;

use super::{App, Editing, Goal};
use crate::model::Id;
use crate::tui::draft::{Row, Shows};
use crate::tui::overlay::{Pick, Picker};
use crate::world::thousands;

/// Shown by `?` in the Draft view. Kept in step with the keys below.
pub(super) const HELP_DRAFT: &str = "\
The manuscript: parts, chapters and scenes, with words against targets.
A scene is planned (no prose yet), drafted (a model or agent wrote it),
edited (you wrote it) or final; STALE when its brief has changed since
its prose was written, and the pane on the right says what changed.

  j  k             down, up; on the right, scroll
  l  h             open a part or chapter, or step in; step out, or fold
  Enter            read the scene on the right; on a chapter, fold it
  Tab              the other pane
  e                write the scene in your editor: saving makes a version
  b                the brief: what a writer is told for the scene; b again
                   goes back to the prose
  x                check the scene against the story: what its draft and
                   the plan get wrong; x again goes back to the prose
  v                the scene's versions: Enter makes one current
  s                mark the scene final, or not
  J  K             on a part or chapter: move it later, earlier
  y                copy the scene's prose";

impl App {
    pub(super) fn on_draft_key(&mut self, code: KeyCode, times: isize) {
        if self.draft.reading {
            match code {
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Char('h') | KeyCode::Left => self.draft.reading = false,
                KeyCode::Char('e') => self.edit_scene(),
                KeyCode::Char('y') => self.copy_scene(),
                KeyCode::Char('b') => self.toggle_shows(Shows::Brief),
                KeyCode::Char('x') => self.toggle_shows(Shows::Findings),
                _ => {}
            }
            return;
        }
        match code {
            KeyCode::Char('l') | KeyCode::Right => {
                self.draft.open();
                self.load_pager();
            }
            KeyCode::Char('h') | KeyCode::Left => {
                self.draft.close();
                self.load_pager();
            }
            KeyCode::Enter => match self.draft.row() {
                Some(Row::Scene(..)) => self.draft_read(),
                _ => self.draft.toggle(),
            },
            KeyCode::Tab | KeyCode::BackTab => self.draft_read(),
            KeyCode::Char('e') => self.edit_scene(),
            KeyCode::Char('b') => self.toggle_shows(Shows::Brief),
            KeyCode::Char('x') => self.toggle_shows(Shows::Findings),
            KeyCode::Char('v') => self.scene_versions(),
            KeyCode::Char('s') => self.toggle_final(),
            KeyCode::Char('J') => self.move_book_object(times as i64),
            KeyCode::Char('K') => self.move_book_object(-(times as i64)),
            KeyCode::Char('y') => self.copy_scene(),
            _ => {}
        }
    }

    /// Move the focus to the scene on the right, to read it.
    pub(super) fn draft_read(&mut self) {
        if self.draft.scene().is_none() {
            self.say("move to a scene to read it");
            return;
        }
        self.load_pager();
        self.draft.reading = true;
    }

    /// `b` or `x`: the pane on the right shows each scene's brief, or what
    /// the checks find in it; the same key again shows the prose.
    fn toggle_shows(&mut self, shows: Shows) {
        self.draft.shows = if self.draft.shows == shows { Shows::Prose } else { shows };
        self.draft.paged = None;
        self.load_pager();
        if self.draft.scene().is_none() {
            match self.draft.shows {
                Shows::Brief => self.say("on a scene, the pane on the right shows its brief"),
                Shows::Findings => self.say("on a scene, the pane on the right shows what the checks find"),
                Shows::Prose => {}
            }
        }
    }

    /// Fill the pane on the right for what the cursor is on: a scene's
    /// current prose or its brief, or a part's or chapter's summary.
    pub(super) fn load_pager(&mut self) {
        let Some(row) = self.draft.row().cloned() else { return };
        if self.draft.paged.as_ref() == Some(&row) {
            return;
        }
        if self.draft.shows == Shows::Findings
            && matches!(row, Row::Scene(..))
            && let Some(target) = self.draft.scene().and_then(|scene| scene.slot.id().cloned())
        {
            let (text, footer) = match self.story.check_scene(&target) {
                Ok(Some(findings)) => {
                    let footer = match findings.len() {
                        0 => "the checks find nothing · x shows the prose".to_string(),
                        1 => "1 finding · x shows the prose".to_string(),
                        n => format!("{n} findings · x shows the prose"),
                    };
                    (crate::check::report(&self.world, &findings), footer)
                }
                Ok(None) => (String::new(), "this scene is not in the book".to_string()),
                Err(error) => (String::new(), error),
            };
            self.draft.pager.load_plain(text, footer);
            self.draft.paged = Some(row);
            return;
        }
        if self.draft.shows == Shows::Brief
            && matches!(row, Row::Scene(..))
            && let Some(target) = self.draft.scene().and_then(|scene| scene.slot.id().cloned())
        {
            let (text, footer) = match self.story.brief(&target) {
                Ok(Some(brief)) => {
                    let text = brief.text();
                    let footer = format!(
                        "the brief · {} words · b shows the prose",
                        thousands(crate::tools::count_words(&text))
                    );
                    (text, footer)
                }
                Ok(None) => (String::new(), "this scene has no brief".to_string()),
                Err(error) => (String::new(), error),
            };
            self.draft.pager.load_plain(text, footer);
            self.draft.paged = Some(row);
            return;
        }
        let mut note = String::new();
        let (text, footer) = match &row {
            Row::Scene(..) => {
                let Some(scene) = self.draft.scene().cloned() else {
                    return;
                };
                if let Some(first) = scene.stale.first() {
                    note = match scene.stale.len() {
                        1 => format!("stale: {}", first.summary()),
                        n => format!("stale: {} · and {} more · b shows the brief", first.summary(), n - 1),
                    };
                }
                let target = scene.slot.id().cloned();
                let prose = match &target {
                    Some(target) => self.story.prose(target),
                    None => Ok(None),
                };
                match prose {
                    Ok(Some((version, text))) => {
                        let writer = match version.writer.as_str() {
                            crate::tools::AUTHOR => "you".to_string(),
                            _ if !version.name.is_empty() => version.name.clone(),
                            other => other.to_string(),
                        };
                        let footer = format!(
                            "v{} · {writer} · {} words · e edits it",
                            version.number,
                            thousands(version.words)
                        );
                        (text, footer)
                    }
                    Ok(None) => (String::new(), "planned · e writes it in your editor".to_string()),
                    Err(error) => (String::new(), error),
                }
            }
            Row::Chapter(Some(id), _) | Row::Part(Some(id)) => {
                let summary = self.world.text(id, "summary").unwrap_or("").to_string();
                let notes = self.world.text(id, "notes").unwrap_or("").to_string();
                let text = [summary, notes]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                (text, "J K move it · its sheet is in World".to_string())
            }
            _ => (String::new(), String::new()),
        };
        self.draft.pager.load(text, footer);
        self.draft.pager.note = note;
        self.draft.paged = Some(row);
    }

    /// `e`: write the scene under the cursor in the author's editor.
    fn edit_scene(&mut self) {
        let Some(scene) = self.draft.scene().cloned() else {
            self.say("move to a scene to write it");
            return;
        };
        let Some(target) = scene.slot.id().cloned() else { return };
        let text = match self.story.prose(&target) {
            Ok(found) => found.map(|(_, text)| text).unwrap_or_default(),
            Err(error) => {
                self.message = Some((error, true));
                return;
            }
        };
        self.open_editor(text, ".md", Editing::Scene(target));
    }

    fn copy_scene(&mut self) {
        let text = self.draft.pager.text().to_string();
        self.copy(text, "the scene");
    }

    /// `v`: the versions of the scene under the cursor, to make one current.
    fn scene_versions(&mut self) {
        let Some(scene) = self.draft.scene().cloned() else {
            self.say("move to a scene to see its versions");
            return;
        };
        let Some(id) = scene.slot.scene.clone() else {
            self.say("this scene has no prose yet: e writes it");
            return;
        };
        let current = self.world.text(&id, "current").map(str::to_string);
        let versions = match self.story.scene_versions(&id) {
            Ok(versions) => versions,
            Err(error) => {
                self.message = Some((error, true));
                return;
            }
        };
        let options: Vec<Pick> = versions
            .iter()
            .rev()
            .map(|version| {
                let mark = if Some(&version.id.0) == current.as_ref() {
                    " · current"
                } else {
                    ""
                };
                let writer = if version.writer == crate::tools::AUTHOR {
                    "you"
                } else {
                    version.writer.as_str()
                };
                let label = format!(
                    "v{} · {writer} · {} words{mark}",
                    version.number,
                    thousands(version.words)
                );
                Pick::new(label, version.id.0.clone())
            })
            .collect();
        let picker = Picker::one(format!("versions of {}", self.world.name(&id)), options).point_at(current.as_deref());
        self.open_picker(picker, Goal::SceneVersion { scene: id });
    }

    fn toggle_final(&mut self) {
        let Some(scene) = self.draft.scene().cloned() else {
            return;
        };
        let Some(id) = scene.slot.scene.clone() else {
            self.say("this scene has no prose yet: e writes it first");
            return;
        };
        let Some(field) = self
            .world
            .kind_by_key("scene")
            .and_then(|kind| self.world.field_by_key(&kind.id, "final"))
            .map(|field| field.id.clone())
        else {
            return;
        };
        let toggled = self.story.toggle_flag(&id, &field);
        if let Some(true) = self.changed(toggled) {
            let done = self.world.flag(&id, "final");
            self.say(if done { "final: done with it" } else { "no longer final" });
        }
    }

    fn move_book_object(&mut self, steps: i64) {
        let Some(object) = self.draft.book_object().cloned() else {
            self.say("J K move a part or a chapter; events move in Plot");
            return;
        };
        let moved = self.story.move_in_book(&object, steps);
        if let Some(false) = self.changed(moved) {
            self.say("already at that end of the book");
        }
        self.load_pager();
    }

    pub(super) fn draft_select_chapter(&mut self, chapter: &Id) {
        if self.draft.select_chapter(chapter) {
            self.load_pager();
        }
    }
}
