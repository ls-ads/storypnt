//! The Draft view's keys: the manuscript tree on the left, the scene under
//! the cursor to read on the right, or its brief. (TEXT-001, TEXT-004,
//! EDIT-002, GEN-002)

use ratatui::crossterm::event::KeyCode;

use super::{App, Editing, Goal, View};
use crate::diff;
use crate::model::Id;
use crate::tools::VersionRow;
use crate::tui::draft::{Compared, Row, Shows};
use crate::tui::overlay::{Pick, Picker};
use crate::world::thousands;

/// Shown by `?` in the Draft view. Kept in step with the keys below.
pub(super) const HELP_DRAFT: &str = "\
The manuscript: parts, chapters and scenes, with words against targets.
A scene is planned (no prose yet), drafted (a model or agent wrote it),
edited (you wrote it) or final; STALE when its brief has changed since
its prose was written, and the pane on the right says what changed.
:stale lists every stale scene, and all that changed for each.

  j  k             down, up; on the right, scroll
  gg  G            the first line, the last
  l  h             open a part or chapter, or step in; step out, or fold
  Enter            read the scene on the right; on a chapter, fold it
  Tab              the other pane
  e                write the scene in your editor: saving makes a version
  r                draft the scene with a model, or what a chapter or part
                   has not drafted or has let go stale: the plan, what it
                   sends and what it should cost come first, and nothing
                   is sent until y
  R                rebuild every stale scene in the book: each one's step
                   can be changed, or left out, before y
  b                the brief: what a writer is told for the scene; b again
                   goes back to the prose
  x                check the scene against the story: what its draft and
                   the plan get wrong; Enter there lists them, and goes
                   to the words one found or the record it goes against;
                   x again goes back to the prose. :checks lists every
                   finding in the book
  c                compare the current version with the newest other one:
                   words taken out struck through, words put in underlined;
                   c again goes back to the prose
  v                the scene's versions: Enter makes one current, c
                   compares the one under the cursor with the current one
  s                mark the scene final, or not
  J  K             on a part or chapter: move it later, earlier
  y                copy what the right pane shows: the prose, the
                   brief, the findings or a comparison";

impl App {
    pub(super) fn on_draft_key(&mut self, code: KeyCode, times: isize) {
        if self.draft.reading {
            match code {
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Char('h') | KeyCode::Left => self.draft.reading = false,
                KeyCode::Char('e') => self.edit_scene(),
                KeyCode::Char('r') => self.plan_from_draft(false),
                KeyCode::Char('R') => self.plan_from_draft(true),
                KeyCode::Char('y') => self.copy_scene(),
                KeyCode::Char('b') => self.toggle_shows(Shows::Brief),
                KeyCode::Char('x') => self.toggle_shows(Shows::Findings),
                KeyCode::Char('c') => self.compare_newest(),
                KeyCode::Enter if self.draft.shows == Shows::Findings => self.list_scene_checks(),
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
            KeyCode::Char('r') => self.plan_from_draft(false),
            KeyCode::Char('R') => self.plan_from_draft(true),
            KeyCode::Char('b') => self.toggle_shows(Shows::Brief),
            KeyCode::Char('x') => self.toggle_shows(Shows::Findings),
            KeyCode::Char('c') => self.compare_newest(),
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
                Shows::Prose | Shows::Compared(_) => {}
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
        if let Shows::Compared(compared) = &self.draft.shows {
            let here = self.draft.scene().and_then(|scene| scene.slot.scene.as_ref());
            if matches!(row, Row::Scene(..)) && here == Some(&compared.scene) {
                let compared = compared.clone();
                self.load_compared(&compared);
                self.draft.paged = Some(row);
                return;
            }
            // The cursor has left the scene compared: back to prose.
            self.draft.shows = Shows::Prose;
        }
        if self.draft.shows == Shows::Findings
            && matches!(row, Row::Scene(..))
            && let Some(target) = self.draft.scene().and_then(|scene| scene.slot.id().cloned())
        {
            let readings = self.story.model_reading(&target).unwrap_or_default();
            let (text, footer) = match self.story.check_scene(&target) {
                Ok(Some(findings)) => {
                    let footer = match findings.len() {
                        0 => "the checks find nothing · x shows the prose".to_string(),
                        1 => "1 finding · Enter goes to it · x shows the prose".to_string(),
                        n => format!("{n} findings · Enter goes to one · x shows the prose"),
                    };
                    let mut text = crate::check::report(&self.world, &findings);
                    if !readings.is_empty() {
                        text.push('\n');
                        text.push_str(&crate::check::readings_report(&self.world, &readings));
                    }
                    (text, footer)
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
                // Why the run that last tried to write it has left nothing,
                // before anything else. (MODEL-007)
                if let Some(unwritten) = &scene.unwritten {
                    note = match note.is_empty() {
                        true => unwritten.described(),
                        false => format!("{}\n{note}", unwritten.described()),
                    };
                }
                let target = scene.slot.id().cloned();
                let prose = match &target {
                    Some(target) => self.story.prose(target),
                    None => Ok(None),
                };
                match prose {
                    Ok(Some((version, text))) => {
                        let footer = format!(
                            "v{} · {} · {} words · e edits it",
                            version.number,
                            written_by(&version),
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

    /// The pane on the right: two versions of a scene compared.
    fn load_compared(&mut self, compared: &Compared) {
        let texts = self.story.version_text(&compared.older.id).and_then(|older| {
            let newer = self.story.version_text(&compared.newer.id)?;
            Ok(older.zip(newer))
        });
        match texts {
            Ok(Some((older, newer))) => {
                let pieces = diff::compare(&older, &newer);
                let (out, put) = diff::counts(&pieces);
                let current = self.world.text(&compared.scene, "current");
                // Each named as the versions list names it.
                let heading = format!(
                    "{}\n→ {}",
                    version_label(&compared.older, current),
                    version_label(&compared.newer, current)
                );
                let footer = format!("{} out, {} in · c the prose", words(out), thousands(put as i64));
                self.draft.pager.load_compared(&heading, pieces, newer, footer);
            }
            Ok(None) => self
                .draft
                .pager
                .load_plain(String::new(), "a version compared is no longer kept".to_string()),
            Err(error) => self.draft.pager.load_plain(String::new(), error),
        }
    }

    /// `c`: the scene's current version against the newest of its others,
    /// on the right; `c` again goes back to the prose. (TEXT-006)
    fn compare_newest(&mut self) {
        if matches!(self.draft.shows, Shows::Compared(_)) {
            self.draft.shows = Shows::Prose;
            self.draft.paged = None;
            self.load_pager();
            return;
        }
        let Some(scene) = self.draft.scene().cloned() else {
            self.say("move to a scene to compare its versions");
            return;
        };
        let Some(id) = scene.slot.scene.clone() else {
            self.say("this scene has no prose yet: nothing to compare");
            return;
        };
        let versions = match self.story.scene_versions(&id) {
            Ok(versions) => versions,
            Err(error) => return self.message = Some((error, true)),
        };
        let current = self.world.text(&id, "current");
        // With none current, as after going back to a draft that had no
        // prose for it, the newest stands in.
        let base = versions
            .iter()
            .find(|version| Some(version.id.as_str()) == current)
            .or(versions.last())
            .cloned();
        match base {
            Some(base) => self.compare_against_current(id, &versions, &base),
            None => self.say("this scene has no prose yet: nothing to compare"),
        }
    }

    /// `c` in a scene's versions: the one under the cursor against the
    /// current one.
    pub(super) fn compare_picked_version(&mut self) {
        let Some((picker, Goal::SceneVersion { scene })) = self.picker.take() else {
            return;
        };
        let Some(picked) = picker.picked().and_then(|pick| pick.value.clone()) else {
            return;
        };
        let versions = match self.story.scene_versions(&scene) {
            Ok(versions) => versions,
            Err(error) => return self.message = Some((error, true)),
        };
        if let Some(one) = versions.iter().find(|version| version.id.0 == picked).cloned() {
            self.compare_against_current(scene, &versions, &one);
        }
    }

    /// `:compare v2 v3`, or `:compare v2` against the current version: two
    /// versions of the scene under the cursor, by number.
    pub(super) fn compare_numbered(&mut self, numbers: &[i64]) {
        let scene = match self.view {
            View::Draft => self.draft.scene().and_then(|scene| scene.slot.scene.clone()),
            _ => None,
        };
        let Some(scene) = scene else {
            self.say(":compare v2 v3 compares two versions of the scene under the cursor in Draft");
            return;
        };
        let versions = match self.story.scene_versions(&scene) {
            Ok(versions) => versions,
            Err(error) => return self.message = Some((error, true)),
        };
        let find = |number: i64| {
            versions
                .iter()
                .find(|version| version.number == number)
                .cloned()
                .ok_or_else(|| format!("this scene has no v{number}: v lists its versions"))
        };
        match numbers {
            [one] => match find(*one) {
                Ok(one) => self.compare_against_current(scene, &versions, &one),
                Err(error) => self.message = Some((error, true)),
            },
            [one, other] => match find(*one).and_then(|one| Ok((one, find(*other)?))) {
                Ok((one, other)) if one.id != other.id => self.show_compared(scene, &one, &other),
                Ok(_) => self.say("a version is the same as itself: name two"),
                Err(error) => self.message = Some((error, true)),
            },
            _ => self.say(":compare v2 compares v2 with the current version; :compare v2 v3 two"),
        }
    }

    /// `one` of the scene's versions against the current one or, if it is
    /// the current one, against the newest of the others.
    fn compare_against_current(&mut self, scene: Id, versions: &[VersionRow], one: &VersionRow) {
        let current = self.world.text(&scene, "current");
        let other = versions
            .iter()
            .find(|version| Some(version.id.as_str()) == current && version.id != one.id)
            .or_else(|| versions.iter().rev().find(|version| version.id != one.id))
            .cloned();
        match other {
            Some(other) => self.show_compared(scene, one, &other),
            None => self.say("this scene has one version so far: nothing to compare it with"),
        }
    }

    /// Show two versions of a scene compared on the right, the older first.
    fn show_compared(&mut self, scene: Id, one: &VersionRow, other: &VersionRow) {
        let (older, newer) = if one.number <= other.number {
            (one, other)
        } else {
            (other, one)
        };
        self.draft.shows = Shows::Compared(Box::new(Compared {
            scene,
            older: older.clone(),
            newer: newer.clone(),
        }));
        self.draft.paged = None;
        self.load_pager();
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
            .map(|version| Pick::new(version_label(version, current.as_deref()), version.id.0.clone()))
            .collect();
        let title = format!(
            "versions of {} · Enter makes one current · c compares it",
            self.world.name(&id)
        );
        let picker = Picker::one(title, options).point_at(current.as_deref());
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

/// A version as the versions list names it: `v2 · claude-code · 7 words`,
/// and `· current` on the current one.
fn version_label(version: &VersionRow, current: Option<&str>) -> String {
    let mark = if Some(version.id.as_str()) == current {
        " · current"
    } else {
        ""
    };
    format!(
        "v{} · {} · {} words{mark}",
        version.number,
        written_by(version),
        thousands(version.words)
    )
}

/// Who wrote a version, as the author reads it: `you`, or the model or
/// agent by its own name. (TEXT-003)
pub(super) fn written_by(version: &VersionRow) -> String {
    match version.writer.as_str() {
        crate::tools::AUTHOR => "you".to_string(),
        _ if !version.name.is_empty() => version.name.clone(),
        other => other.to_string(),
    }
}

/// A count of words: `1 word`, `12 words`.
fn words(count: usize) -> String {
    match count {
        1 => "1 word".to_string(),
        count => format!("{} words", thousands(count as i64)),
    }
}
