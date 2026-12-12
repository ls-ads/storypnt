//! The terminal view: what each key does.
//!
//! `App` holds no story data of its own beyond what is on screen. Every
//! change is a call on `Story`, after which the screen is read afresh from
//! the world it gives back, so what the author sees is always what the
//! file holds. (WORLD-006)
//!
//! Keys that work in every view are here: moving, counts, undo and the
//! history, `/` search, `:` commands, `?`, and the prompt and pickers that
//! collect answers. Each view's own keys are in a module of their own
//! (`world`, `plot`, `draft`, `run`, `review`); the `:` commands are in
//! `command`; how it all looks is in `draw`.

mod checks;
mod command;
mod draft;
mod draw;
mod files;
mod find;
mod marks;
mod plot;
mod review;
mod run;
mod sent;
mod talk;
mod world;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind};

use super::chord::Chord;
use super::clip;
use super::draft::DraftPane;
use super::line::Line;
use super::overlay::{Overlay, Pick, Picker, next_holding, next_match};
use super::plan_box::PlanBox;
use super::plot::PlotPane;
use super::review::ReviewPane;
use super::run::RunPane;
use super::talk::TalkBox;
use super::text;
use super::theme::Theme;
use crate::config::Configured;
use crate::model::{Id, Kind, Side};
use crate::policy::{StoryKey, Trust};
use crate::tools::{DefinitionTarget, Receipt, SceneLine, Story};
use crate::workcopy::{Places, WorkingCopy};
use crate::world::{World, thousands};

pub use command::{ReadWork, Shown};
pub use files::{ExportWork, Exporting};
pub use run::{AskWork, Then, Work};
pub use talk::TalkWork;
use world::{Focus, WorldView};

/// The most digits a count may have. Five is already more lines than fit.
const COUNT_DIGITS: usize = 5;

/// The views, in the order the top line shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    World,
    Plot,
    Draft,
    Run,
    Review,
}

impl View {
    pub const ALL: [View; 5] = [View::World, View::Plot, View::Draft, View::Run, View::Review];

    pub fn label(self) -> &'static str {
        match self {
            View::World => "World",
            View::Plot => "Plot",
            View::Draft => "Draft",
            View::Run => "Run",
            View::Review => "Review",
        }
    }

    /// The number it goes by, as `4gt` and the top line have it.
    pub fn number(self) -> usize {
        match self {
            View::World => 1,
            View::Plot => 2,
            View::Draft => 3,
            View::Run => 4,
            View::Review => 5,
        }
    }

    pub fn numbered(number: usize) -> Option<View> {
        View::ALL.into_iter().find(|view| view.number() == number)
    }
}

/// Something only the main loop can do, because it owns the terminal.
pub enum Request {
    /// Hand the screen to the author's editor. (EDIT-002)
    Edit(EditRequest),
    /// Put text on the system clipboard. (NAV-006)
    Copy(String),
    /// Set a run to work on a thread of its own. (PERF-002)
    Work(Work),
    /// Set a turn of a talk to work on a thread of its own. (GEN-008)
    Talk(Box<TalkWork>),
    /// Clear the screen and draw it all again: `Ctrl-l`. (NAV-008)
    Redraw,
    /// Write the book on a thread of its own: `:export`. (PERF-002)
    Export(ExportWork),
    /// Measure every scene against its brief on a thread of its own, for
    /// Draft's stale marks. (PERF-002)
    Measure(Measure),
    /// Work out a report on the whole book on a thread of its own:
    /// `:stale`, `:authorship`. (PERF-002)
    Read(ReadWork),
    /// Ask the vendors for their prices on a thread of its own, before
    /// the first plan. (PERF-002, MODEL-004)
    Ask(AskWork),
}

impl Request {
    /// Whether it needs the keyboard and the screen, so must be served
    /// while the reader waits: an editor, the clipboard, a redraw. The
    /// others are set going whenever the loop is awake.
    pub fn needs_the_terminal(&self) -> bool {
        matches!(self, Request::Edit(_) | Request::Copy(_) | Request::Redraw)
    }
}

/// Draft's scenes to measure against their briefs, from the story at
/// `path`, as asked at the `n`th reload. Only the newest one asked for is
/// shown when it comes back.
pub struct Measure {
    pub path: PathBuf,
    pub n: u64,
}

impl Measure {
    /// Through a connection to the story of its own, as a run's is. It
    /// only reads, and is let go without the close that folds the log
    /// back: that would look to the view like another program's change.
    pub fn work(&self) -> Result<Vec<SceneLine>, String> {
        Story::open(&self.path)?.scene_lines()
    }
}

/// Text to open in the author's editor, and what to do with what comes back.
pub struct EditRequest {
    pub text: String,
    /// The ending the file is given, so the editor knows what it holds.
    pub suffix: &'static str,
    purpose: Editing,
}

enum Editing {
    /// A prose field of an object.
    Prose { object: Id, field: Id, side: Side },
    /// A scene's prose: the scene, or the event a scene will tell.
    Scene(Id),
    /// The definition of a kind or a field.
    Definition(DefinitionTarget),
}

/// The first key of a two-key command, waiting for the second.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pending {
    /// `g`, with the count typed before it: the 12 of `12gg`, the 2 of `2gt`.
    G(Option<usize>),
    /// `d`, waiting for the second `d`.
    D,
    /// `z`, waiting for a fold command.
    Z,
    /// `Ctrl-w`, waiting for a direction.
    Window,
    /// `m`, waiting for the letter that names a mark.
    Mark,
    /// `'` or `` ` ``, waiting for the letter of the mark to go to.
    GoToMark,
}

/// What a prompt or a picker is collecting an answer for.
enum Goal {
    // ---- World ----
    /// The name of a new object of this kind.
    AddObject(Kind),
    /// A value typed for one field.
    SetText {
        object: Id,
        field: Id,
        side: Side,
    },
    /// A value picked for one field: an option, an object, a field.
    SetValue {
        object: Id,
        field: Id,
        side: Side,
    },
    /// The objects a refs field holds, ticked.
    SetRefs {
        object: Id,
        field: Id,
    },
    /// The label of a new field of the author's own.
    NewField {
        kind: Id,
    },
    /// Its type.
    NewFieldShape {
        kind: Id,
        label: String,
    },
    /// The plural-free label of a new kind.
    NewKind,
    /// The two people of a new relationship, one at a time.
    Partner {
        first: Option<Id>,
    },
    /// The event the sheet shows values after (`@`).
    PointInStory,
    /// Which of a refs field's objects `gd` goes to.
    Follow,
    // ---- Plot ----
    NewEvent {
        anchor: Option<Id>,
        after: bool,
    },
    ImpactOn {
        event: Id,
    },
    ImpactField {
        impact: Id,
    },
    ImpactDirection {
        impact: Id,
    },
    ImpactChange {
        impact: Id,
    },
    ImpactWords {
        impact: Id,
    },
    CausedBy {
        event: Id,
    },
    // ---- Draft ----
    SceneVersion {
        scene: Id,
    },
    /// Whether to keep what an editor saved before it ended with an error.
    KeepEdited {
        request: EditRequest,
        text: String,
    },
    // ---- anywhere ----
    Search {
        forwards: bool,
        origin: usize,
    },
    Command,
    /// A line of the list `:find` gives: one of `found`.
    Found {
        pattern: String,
        found: Vec<crate::find::Found>,
    },
    /// A line of the list `:checks` gives: one of `findings`, each in the
    /// scene of the same place in `scenes`, as it was when the list was made.
    Checked {
        findings: Vec<crate::check::Finding>,
        scenes: Vec<Option<crate::model::Id>>,
    },
    Branch,
    StateVersion,
    BookDraft,
    Chapter,
    // ---- Review ----
    /// A value of a proposal, changed by the author before applying it:
    /// edit `n` of the proposal's edits.
    ReviewEdit {
        proposal: Id,
        n: usize,
    },
    // ---- Run ----
    /// What the author says to the model in the talk open here.
    Talk,
}

struct Prompt {
    label: String,
    line: Line,
    goal: Goal,
}

pub struct App {
    story: Story,
    /// Each write to the story, marked as it goes, for the screen to say
    /// it is saving when one is slow. (PERF-002)
    saving: Arc<crate::saving::Saving>,
    /// The story as last read.
    world: Arc<World>,
    /// The story's name, shown at the top right.
    title: String,
    theme: Theme,
    view: View,
    world_view: WorldView,
    plot: PlotPane,
    draft: DraftPane,
    review: ReviewPane,
    run: RunPane,
    /// A run's plan, open for the author's yes. (SAFE-015)
    plan_box: Option<PlanBox>,
    /// A talk offered, open for the author's yes. (SAFE-015, GEN-008)
    talk_box: Option<TalkBox>,
    /// The models a test gives, to plan with instead of `providers.ini`.
    models_given: Option<Vec<Configured>>,
    /// The models set up, with what their vendors said of them: `None`
    /// until the first plan asks them. A plan prices a model at its
    /// vendor's own price where the vendor gives one. (MODEL-004)
    said: Option<Vec<Configured>>,
    /// Models a test gives whose vendors are still to be asked, as
    /// `providers.ini`'s would be.
    models_to_ask: Option<Vec<Configured>>,
    /// Whether the vendors are being asked now, on a thread of their own.
    asking: bool,
    /// Set by `q` while a run works: quit once it has stopped.
    quit_after_run: bool,
    /// Whether the input being acted on came as several keys at once, as
    /// a paste does where the terminal does not mark it: no answer to a
    /// plan is taken from that.
    burst: bool,
    /// How many proposals wait in Review: the badge.
    waiting: i64,
    /// Where this machine keeps whether agents may write to this story
    /// directly, and the story as it knows it. `None` when it cannot tell.
    trust: Option<(Trust, StoryKey)>,
    /// The manuscript as files on disk, kept in step while storypnt runs.
    /// (EDIT-003)
    working_copy: Option<WorkingCopy>,
    /// Where another program's requests arrive: `storypnt send`. (EDIT-008)
    inbox: Option<crate::send::Inbox>,
    /// How many times Draft has been measured against the briefs, so a
    /// measurement overtaken by a newer one is passed by. (PERF-002)
    measures: u64,
    /// Raised by Ctrl-c while the book is being written by `:export`.
    exporting: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Where this machine remembers the working copy's folder, the story as
    /// it knows it, and the folder `:files` uses when given none.
    places: Option<(Places, StoryKey, PathBuf)>,
    /// Where the story file is, for what is written beside it: the working
    /// copy and exports.
    story_path: Option<PathBuf>,
    prompt: Option<Prompt>,
    picker: Option<(Picker, Goal)>,
    overlay: Option<Overlay>,
    /// The latest thing to tell the author, and whether it is an error.
    message: Option<(String, bool)>,
    /// Set when the change just made started a branch of the history, so
    /// that a message said after it keeps the news rather than replacing
    /// it. Cleared with each key.
    branch_note: Option<String>,
    /// Digits typed so far for a count, as in `5j`.
    count: String,
    pending: Option<Pending>,
    /// The key that closed the prompt or a picker (Enter), or that a plan
    /// refused (a y that came in a paste), so that `on_input` can set aside
    /// whatever arrived together with it.
    answered: Option<&'static str>,
    /// The last search, and which way it went.
    search: Option<(String, bool)>,
    /// What the main loop is asked to do, in order.
    requests: VecDeque<Request>,
    /// How many changes redo would bring back: the `↶` badge.
    redoable: usize,
    /// The change redo would bring back first, while there is one: if
    /// another program then writes on top of it, the author is told where
    /// it went. (D-033)
    redo_next: Option<i64>,
    /// The newest state version, for the top line: `state 3+`.
    state_name: Option<String>,
    /// The views not worked out again since the story last changed.
    behind: Vec<View>,
    /// Marks set with `m`: the view each was set in, and what it is on.
    marks: HashMap<char, (View, Id)>,
    pub quit: bool,
}

impl App {
    /// The marks of each write to the story, for a watcher. (PERF-002)
    pub fn saving(&self) -> Arc<crate::saving::Saving> {
        self.saving.clone()
    }

    pub fn new(mut story: Story, title: String, theme: Theme) -> Result<App, String> {
        // What is done here is the person's, recorded as the viewer's.
        // (Convention A16)
        story.act_for_the_person(crate::tools::IN_VIEWER);
        let world = story.world()?;
        let notice = story.take_notice();
        let saving = Arc::new(crate::saving::Saving::default());
        story.watch_saving(saving.clone());
        // Plot and Draft start empty and are worked out when first shown.
        let nothing = Arc::new(World::default());
        let mut app = App {
            saving,
            world_view: WorldView::new(),
            plot: PlotPane::new(nothing.clone()),
            draft: DraftPane::new(nothing, Vec::new()),
            review: ReviewPane::default(),
            run: RunPane::default(),
            plan_box: None,
            talk_box: None,
            models_given: None,
            said: None,
            models_to_ask: None,
            asking: false,
            quit_after_run: false,
            burst: false,
            waiting: 0,
            trust: None,
            working_copy: None,
            inbox: None,
            exporting: None,
            measures: 0,
            places: None,
            story_path: None,
            story,
            world,
            title,
            theme,
            view: View::World,
            prompt: None,
            picker: None,
            overlay: None,
            message: notice.map(|notice| (notice, false)),
            branch_note: None,
            count: String::new(),
            pending: None,
            answered: None,
            search: None,
            requests: VecDeque::new(),
            redoable: 0,
            redo_next: None,
            state_name: None,
            behind: Vec::new(),
            marks: HashMap::new(),
            quit: false,
        };
        app.reload()?;
        // The story's own sheet is shown first: its title, its premise and
        // the settings of the whole book are where an author starts.
        if let Some(story) = app.world.story().map(|story| story.id.clone())
            && app.world_view.tree.select(&story)
        {
            app.show_selected();
        }
        Ok(app)
    }

    /// Remember, with `trust`, whether agents may write to the story at
    /// `path` directly, and let `:direct` change it. Without this, `:direct`
    /// says it cannot.
    pub fn trusting(&mut self, trust: Trust, path: &Path) {
        if let Ok(key) = StoryKey::of(&self.story, path) {
            self.trust = Some((trust, key));
            // Review shows whether agents write directly: read it again.
            if !self.behind.contains(&View::Review) {
                self.behind.push(View::Review);
            }
        }
    }

    /// Hand the story back so the caller can close it.
    pub fn into_story(self) -> Story {
        self.story
    }

    /// What the main loop is asked to do, once.
    pub fn take_request(&mut self) -> Option<Request> {
        self.requests.pop_front()
    }

    /// The first request that does not need the terminal, taken from among
    /// the others, which keep their order.
    pub fn take_background_request(&mut self) -> Option<Request> {
        let at = self.requests.iter().position(|request| !request.needs_the_terminal())?;
        self.requests.remove(at)
    }

    /// The measuring asked for, if any, taken from among the requests:
    /// for a caller that does it in place of the loop's thread.
    pub fn take_measure(&mut self) -> Option<Measure> {
        let at = self
            .requests
            .iter()
            .position(|request| matches!(request, Request::Measure(_)))?;
        match self.requests.remove(at) {
            Some(Request::Measure(measure)) => Some(measure),
            _ => None,
        }
    }

    /// The report asked for, if any, taken from among the requests: for a
    /// caller that works it out in place of the loop's thread.
    pub fn take_reading(&mut self) -> Option<ReadWork> {
        let at = self
            .requests
            .iter()
            .position(|request| matches!(request, Request::Read(_)))?;
        match self.requests.remove(at) {
            Some(Request::Read(work)) => Some(work),
            _ => None,
        }
    }

    /// Draft's scenes measured against their briefs, as asked at the `n`th
    /// reload: shown unless a newer measurement has been asked for since,
    /// or Draft has fallen behind a change. (PERF-002)
    pub fn measured(&mut self, n: u64, lines: Result<Vec<SceneLine>, String>) {
        if n != self.measures || self.behind.contains(&View::Draft) {
            return;
        }
        match lines {
            Ok(lines) => {
                // The same scenes as shown, but for a run's writing since,
                // which a reload will measure again in its turn. The page
                // is set again only if the scene on it has changed its
                // marks, as they are written under its prose.
                let before = self.draft.scene().map(|scene| scene.stale.clone());
                if self.draft.take_measured(lines) && self.draft.scene().map(|scene| scene.stale.clone()) != before {
                    self.draft.paged = None;
                    self.load_pager();
                }
            }
            Err(error) => self.message = Some((error, true)),
        }
    }

    /// The view on screen.
    pub fn view(&self) -> View {
        self.view
    }

    // ---- keeping the screen in step with the story ----

    /// Read the story again, and everything on screen with it.
    fn reload(&mut self) -> Result<(), String> {
        self.world = self.story.world()?;
        // What was cut is held only while it is out of the story. Once an
        // undo, a redo or another program puts any of it back, it is in
        // place again, and p would move it as well.
        if self.plot.cut.iter().any(|event| self.world.contains(event)) {
            self.plot.cut.clear();
        }
        self.behind = View::ALL.to_vec();
        self.catch_up()?;
        self.redoable = self.story.redoable()?;
        self.redo_next = match self.redoable {
            0 => None,
            _ => self.story.next_redo()?,
        };
        self.state_name = self.story.state_name()?;
        self.waiting = self.story.waiting()?;
        Ok(())
    }

    /// Work the view on screen out again, if the story has changed since
    /// it last was. The other views wait until they are shown: on a big
    /// story, all three together take longer than a keystroke may, and
    /// what is not on screen need not be ready. (PERF-004)
    fn catch_up(&mut self) -> Result<(), String> {
        let Some(at) = self.behind.iter().position(|view| *view == self.view) else {
            return Ok(());
        };
        self.behind.remove(at);
        match self.view {
            View::World => self.reload_world_view(),
            View::Plot => self.plot.load(self.world.clone()),
            View::Draft => {
                // Shown at once with the stale marks it had, where a scene
                // is at the same version still; measured afresh away from
                // the loop, since a big book's briefs take a while.
                let known = self.draft.stale_by_version();
                let mut scenes = self.story.scene_lines_unmeasured()?;
                for line in &mut scenes {
                    if let Some(stale) = line.version.as_ref().and_then(|version| known.get(&version.id)) {
                        line.stale = stale.clone();
                    }
                }
                self.draft.load(self.world.clone(), scenes);
                self.load_pager();
                match self.story_path.clone() {
                    Some(path) => {
                        self.measures += 1;
                        self.requests.retain(|request| !matches!(request, Request::Measure(_)));
                        self.requests
                            .push_back(Request::Measure(Measure { path, n: self.measures }));
                    }
                    // A story kept nowhere known is measured here.
                    None => {
                        let scenes = self.story.scene_lines()?;
                        self.draft.load(self.world.clone(), scenes);
                        self.load_pager();
                    }
                }
            }
            View::Run => self.load_runs()?,
            View::Review => {
                let proposals = self.story.proposals()?;
                self.review.load(proposals, self.direct());
            }
        }
        Ok(())
    }

    /// Whether the author lets agents write to this story directly here.
    fn direct(&self) -> bool {
        self.trust.as_ref().is_some_and(|(trust, key)| trust.is_direct(key))
    }

    /// `Ctrl-l`: read the story again from its file, and draw the whole
    /// screen afresh, for a terminal something else has drawn over.
    /// (NAV-008)
    fn redraw(&mut self) {
        self.refresh();
        self.requests.push_back(Request::Redraw);
    }

    /// After a change: read the story again, and say so if the change
    /// started a new branch of the history. (D-033)
    fn refresh(&mut self) {
        let reloaded = self.reload();
        self.check(reloaded);
        if let Some(kept) = self.story.take_branch_notice() {
            self.branch_started(kept, "new branch");
        }
    }

    /// Say that a change started a new branch of the history, and keep
    /// saying it until the next key: `kept` undone changes are on the
    /// branch it left.
    fn branch_started(&mut self, kept: usize, what: &str) {
        let changes = if kept == 1 {
            "change is".to_string()
        } else {
            format!("{kept} undone changes are")
        };
        let note = format!("{what} · the {changes} kept · g- reaches them");
        self.message = Some(match self.message.take() {
            Some((said, false)) => (format!("{said} · {note}"), false),
            Some(error) => error,
            None => (note.clone(), false),
        });
        self.branch_note = Some(note);
    }

    /// Read the story again if another process has changed it since it
    /// was last read: an agent working on the same file. (FILE-005)
    ///
    /// Keys typed so far for a count or a two-key command were meant for
    /// what was under the cursor then, which may have gone or moved: they
    /// are dropped, so a `d` before the change and a `d` after it delete
    /// nothing the author did not see. Gives back the keys dropped.
    fn notice_outside_changes(&mut self) -> Option<String> {
        match self.story.changed_elsewhere() {
            Ok(true) => {
                let undone = self.redo_next.map(|next| (next, self.redoable));
                let reloaded = self.reload();
                self.check(reloaded);
                // An agent writing directly while the author is a step
                // back sets the undone change aside, as the author's own
                // change would: say so, or redo would seem to have lost it.
                if let Some((next, kept)) = undone
                    && matches!(self.story.reaches(next), Ok(false))
                {
                    self.branch_started(kept, "another program's change started a new branch");
                }
                let typed = self.typed();
                self.pending = None;
                self.count.clear();
                (!typed.is_empty()).then_some(typed)
            }
            Ok(false) => None,
            Err(error) => {
                self.message = Some((error, true));
                None
            }
        }
    }

    /// While the author is idle: read the story again if another program
    /// has changed it, an agent at work, and give back whether there is
    /// anything new to draw. Keys typed toward a count or a two-key command
    /// are dropped with a note, as when the change is noticed at a key.
    pub fn look_for_outside_changes(&mut self) -> bool {
        let mut changed = false;
        if !matches!(self.story.changed_elsewhere(), Ok(false)) {
            if let Some(typed) = self.notice_outside_changes() {
                self.say(format!(
                    "another program changed the story, so the {typed} typed before it was dropped"
                ));
            }
            changed = true;
        }
        self.keep_files_in_step() || changed
    }

    /// Show `problem` on the status line as an error, from outside: what
    /// storypnt found wrong before the story was shown.
    pub fn warn(&mut self, problem: String) {
        // A notice already showing, such as where an upgrade left the old
        // copy, is kept beside the warning rather than lost under it.
        let shown = match self.message.take() {
            Some((notice, _)) => format!("{notice} · {problem}"),
            None => problem,
        };
        self.message = Some((shown, true));
    }

    fn say(&mut self, message: impl Into<String>) {
        let message = message.into();
        let message = match &self.branch_note {
            Some(note) => format!("{message} · {note}"),
            None => message,
        };
        self.message = Some((message, false));
    }

    /// Show an error on the status line. Nothing here is worth stopping for:
    /// a refused change leaves the story exactly as it was.
    fn check(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            self.message = Some((error, true));
        }
    }

    /// Show the outcome of a change: read the story again if it was made,
    /// or say why not. Gives back what the change gave, if it was made.
    fn changed<T>(&mut self, result: Result<T, String>) -> Option<T> {
        match result {
            Ok(value) => {
                self.refresh();
                Some(value)
            }
            Err(error) => {
                self.message = Some((error, true));
                None
            }
        }
    }

    // ---- input ----

    /// Act on input that arrived together, in order.
    ///
    /// A terminal that does not mark pastes (Windows, and a few others)
    /// delivers a paste as keys, all at once, and a line break in it as
    /// Enter. So once Enter has closed the prompt or a picker, whatever
    /// came with it is set aside rather than run as commands. A person does
    /// not type faster than the screen answers, so nothing typed is lost.
    pub fn on_input(&mut self, events: &[Event]) {
        let dropped = self.notice_outside_changes();
        self.act_on(events);
        if let Some(typed) = dropped
            && self.message.is_none()
        {
            self.say(format!(
                "another program changed the story, so the {typed} typed before it was dropped"
            ));
        }
    }

    fn act_on(&mut self, events: &[Event]) {
        // Ctrl-c stops a run at work wherever it comes among the keys: what
        // follows an Enter is set aside, as a paste's would be, and a Ctrl-c
        // must not be set aside with it. The other keys are acted on as
        // they would have been, and the run stopped after them, however
        // they end. (SAFE-005)
        let stops = |event: &Event| {
            matches!(event, Event::Key(key) if key.kind != KeyEventKind::Release
                && (key.code, Chord::of(key.modifiers)) == (KeyCode::Char('c'), Chord::Ctrl))
        };
        if self.run.live.is_some() && events.iter().any(stops) {
            let others: Vec<Event> = events.iter().filter(|event| !stops(event)).cloned().collect();
            self.act_on_each(&others);
            return self.stop_run();
        }
        self.act_on_each(events);
    }

    fn act_on_each(&mut self, events: &[Event]) {
        self.burst = events.iter().filter(|event| is_input(event)).count() > 1;
        for (at, event) in events.iter().enumerate() {
            self.answered = None;
            match event {
                Event::Key(key) if key.kind != KeyEventKind::Release => self.on_key(*key),
                Event::Paste(pasted) => self.on_paste(pasted),
                // A resize needs nothing beyond the redraw that follows.
                _ => {}
            }
            // The editor takes the terminal: what came after the key that
            // opened it was meant for the screen as it was. A copy waits for
            // nothing, so the keys after it go on.
            if self.quit || matches!(self.requests.back(), Some(Request::Edit(_))) {
                return;
            }
            let rest = events[at + 1..].iter().filter(|event| is_input(event)).count();
            if let Some(key) = self.answered
                && rest > 0
            {
                self.note_ignored(rest, key);
                return;
            }
        }
    }

    /// Text pasted into a terminal that marks pastes, as most do outside
    /// Windows. It goes into an open prompt as typed text, on one line.
    /// Anywhere else it is not read at all: as keys, it would run as commands.
    fn on_paste(&mut self, pasted: &str) {
        self.message = None;
        self.branch_note = None;
        self.count.clear();
        self.pending = None;
        self.overlay = None;
        match &mut self.prompt {
            Some(prompt) => {
                prompt.line.insert(&text::one_line(pasted));
                self.search_as_typed();
            }
            None => self.say("a paste goes only into a prompt: press a, or Enter on a field, first"),
        }
    }

    /// Add to the message that `count` keys that arrived with `key` were
    /// not acted on.
    fn note_ignored(&mut self, count: usize, key: &str) {
        let keys = if count == 1 {
            "the key".to_string()
        } else {
            format!("the {count} keys")
        };
        let note = format!("ignored {keys} that came with {key}");
        self.message = Some(match self.message.take() {
            Some((said, error)) => (format!("{said}; {note}"), error),
            None => (note, false),
        });
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        self.message = None;
        self.branch_note = None;
        // Ctrl-c stops a run at work whatever else is open, since it is
        // what stops the spending. (SAFE-005)
        if self.run.live.is_some() && (key.code, Chord::of(key.modifiers)) == (KeyCode::Char('c'), Chord::Ctrl) {
            return self.stop_run();
        }
        if self.prompt.is_some() {
            return self.on_prompt_key(key);
        }
        if self.picker.is_some() {
            return self.on_picker_key(key);
        }
        if self.plan_box.is_some() {
            return self.on_plan_key(key);
        }
        if self.talk_box.is_some() {
            return self.on_talk_box_key(key);
        }
        if let Some(overlay) = &mut self.overlay {
            let scrolled = match (key.code, Chord::of(key.modifiers)) {
                (KeyCode::Char('j'), Chord::Plain) | (KeyCode::Down, _) => overlay.scroll(1),
                (KeyCode::Char('k'), Chord::Plain) | (KeyCode::Up, _) => overlay.scroll(-1),
                (KeyCode::Char('d'), Chord::Ctrl) => overlay.scroll(10),
                (KeyCode::Char('u'), Chord::Ctrl) => overlay.scroll(-10),
                _ => false,
            };
            if !scrolled {
                self.overlay = None;
            }
            return;
        }

        let chord = Chord::of(key.modifiers);
        let pending = self.pending.take();

        // Digits build a count. A leading 0 is not a count.
        if let (KeyCode::Char(c), Chord::Plain, None) = (key.code, chord, pending)
            && c.is_ascii_digit()
            && (c != '0' || !self.count.is_empty())
        {
            if self.count.len() < COUNT_DIGITS {
                self.count.push(c);
            }
            return;
        }
        let count: Option<usize> = self.count.parse().ok();
        self.count.clear();
        let times = count.unwrap_or(1) as isize;

        // The second key of a two-key command. Any other key drops it.
        match pending {
            Some(Pending::G(number)) => return self.on_g_key(key.code, chord, number),
            Some(Pending::D) => {
                if (key.code, chord) == (KeyCode::Char('d'), Chord::Plain) {
                    self.delete_here();
                }
                return;
            }
            Some(Pending::Z) => {
                if chord == Chord::Plain {
                    self.on_z_key(key.code);
                }
                return;
            }
            Some(Pending::Window) => {
                match key.code {
                    KeyCode::Char('h') | KeyCode::Left => self.focus_left(),
                    KeyCode::Char('l') | KeyCode::Right => self.focus_right(),
                    KeyCode::Char('w') => self.switch_focus(),
                    _ => {}
                }
                return;
            }
            Some(pending @ (Pending::Mark | Pending::GoToMark)) => {
                if let (KeyCode::Char(letter), Chord::Plain) = (key.code, chord)
                    && letter.is_ascii_lowercase()
                {
                    match pending {
                        Pending::Mark => self.set_mark(letter),
                        _ => self.go_to_mark(letter),
                    }
                }
                return;
            }
            None => {}
        }

        match (key.code, chord) {
            (KeyCode::Char('q'), Chord::Plain) => self.ask_to_quit(),
            (KeyCode::Char('c'), Chord::Ctrl) if self.exporting.is_some() && self.run.live.is_none() => {
                self.stop_export()
            }
            (KeyCode::Char('c'), Chord::Ctrl) => self.stop_run(),
            (KeyCode::Char('l'), Chord::Ctrl) => self.redraw(),
            (KeyCode::Char('?'), Chord::Plain) => self.show_help(),
            (KeyCode::Char(':'), Chord::Plain) => self.open_prompt(":", "", Goal::Command),
            (KeyCode::Char('/'), Chord::Plain) => self.start_search(),
            (KeyCode::Char('n'), Chord::Plain) => self.search_again(true),
            (KeyCode::Char('N'), Chord::Plain) => self.search_again(false),
            (KeyCode::Char('w'), Chord::Ctrl) => self.pending = Some(Pending::Window),
            (KeyCode::Char('j'), Chord::Plain) | (KeyCode::Down, _) => self.move_by(times),
            (KeyCode::Char('k'), Chord::Plain) | (KeyCode::Up, _) => self.move_by(-times),
            (KeyCode::Char('d'), Chord::Ctrl) => self.move_by(self.half_page() * times),
            (KeyCode::Char('u'), Chord::Ctrl) => self.move_by(-self.half_page() * times),
            (KeyCode::Char('g'), Chord::Plain) => self.pending = Some(Pending::G(count)),
            (KeyCode::Char('G'), Chord::Plain) => self.go_to(count.map_or(usize::MAX, |line| line.saturating_sub(1))),
            (KeyCode::Char('u'), Chord::Plain) if self.view == View::Review => self.undo_decision(times),
            (KeyCode::Char('u'), Chord::Plain) => self.walk_history(times, false),
            (KeyCode::Char('r'), Chord::Ctrl) => self.walk_history(times, true),
            // In Review, d rejects at once: there is nothing for dd to delete.
            (KeyCode::Char('d'), Chord::Plain) if self.view != View::Review => self.pending = Some(Pending::D),
            (KeyCode::Char('m'), Chord::Plain) => self.pending = Some(Pending::Mark),
            (KeyCode::Char('\'' | '`'), Chord::Plain) => self.pending = Some(Pending::GoToMark),
            (KeyCode::Char('z'), Chord::Plain) if self.view == View::Plot => self.pending = Some(Pending::Z),
            (KeyCode::Esc, _) => self.on_escape(),
            // The views act on plain keys only, and on Tab. Ctrl-l, which
            // many people press to redraw a terminal, must not turn a dial.
            (code, Chord::Plain) | (code @ (KeyCode::Tab | KeyCode::BackTab), _) => match self.view {
                View::World => self.on_world_key(code, times),
                View::Plot => self.on_plot_key(code, times),
                View::Draft => self.on_draft_key(code, times),
                View::Run => self.on_run_key(code),
                View::Review => self.on_review_key(code),
            },
            (KeyCode::Char('o'), Chord::Ctrl) if self.view == View::World => self.come_back(),
            _ => {}
        }
    }

    /// The key after `g`.
    fn on_g_key(&mut self, code: KeyCode, chord: Chord, number: Option<usize>) {
        if chord != Chord::Plain {
            return;
        }
        match code {
            KeyCode::Char('g') => self.go_to(number.map_or(0, |line| line.saturating_sub(1))),
            KeyCode::Char('t') => match number {
                Some(n) => match View::numbered(n) {
                    Some(view) => self.show_view(view),
                    None => self.say(format!("there is no view {n}: the views are 1 to 5")),
                },
                None => self.next_view(true),
            },
            KeyCode::Char('T') => self.next_view(false),
            KeyCode::Char('-') => self.step_in_time(false, number.unwrap_or(1)),
            KeyCode::Char('+') => self.step_in_time(true, number.unwrap_or(1)),
            KeyCode::Char('d') if self.view == View::World => self.follow(),
            KeyCode::Char('d') if self.view == View::Review => self.review_go_to(),
            KeyCode::Char('s') if self.view == View::Plot => self.go_to_scene(),
            _ => {}
        }
    }

    fn on_escape(&mut self) {
        // Esc drops a half-typed count or command, which has happened above;
        // in the plot it also lets go of a selection and of what was cut.
        if self.view == View::Plot {
            if self.plot.anchor.take().is_some() {
                return;
            }
            if self.plot.on_impacts {
                self.plot.on_impacts = false;
                return;
            }
            if !self.plot.cut.is_empty() {
                self.plot.cut.clear();
                self.say("let go of what was cut: u brings it back");
            }
        }
        if self.view == View::Draft && self.draft.reading {
            self.draft.reading = false;
        }
    }

    fn on_prompt_key(&mut self, key: KeyEvent) {
        match (key.code, Chord::of(key.modifiers)) {
            (KeyCode::Enter, _) => self.finish_prompt(),
            (KeyCode::Esc, _) | (KeyCode::Char('c'), Chord::Ctrl) => {
                if let Some(Prompt {
                    goal: Goal::Search { origin, .. },
                    ..
                }) = self.prompt.take()
                {
                    self.search_go(origin);
                }
            }
            _ => {
                let Some(prompt) = &mut self.prompt else { return };
                if prompt.line.on_key(key) {
                    self.search_as_typed();
                }
            }
        }
    }

    /// A search moves to the first match as it is typed or pasted, and back
    /// to where it started while nothing matches. (NAV-003)
    fn search_as_typed(&mut self) {
        let Some(Prompt {
            goal: Goal::Search { forwards, origin },
            line,
            ..
        }) = &self.prompt
        else {
            return;
        };
        let (forwards, origin, pattern) = (*forwards, *origin, line.text().to_string());
        match self.find_next(origin, &pattern, forwards) {
            Some(at) => self.search_go(at),
            None => self.search_go(origin),
        }
    }

    fn on_picker_key(&mut self, key: KeyEvent) {
        let Some((picker, _)) = &mut self.picker else { return };
        match (key.code, Chord::of(key.modifiers)) {
            (KeyCode::Char('j'), Chord::Plain) | (KeyCode::Down, _) => picker.move_by(1),
            (KeyCode::Char('k'), Chord::Plain) | (KeyCode::Up, _) => picker.move_by(-1),
            (KeyCode::Char('d'), Chord::Ctrl) => picker.move_by(10),
            (KeyCode::Char('u'), Chord::Ctrl) => picker.move_by(-10),
            (KeyCode::Char('g'), Chord::Plain) | (KeyCode::Home, _) => picker.go_to(0),
            (KeyCode::Char('G'), Chord::Plain) | (KeyCode::End, _) => picker.go_to(usize::MAX),
            (KeyCode::Char(' '), Chord::Plain) if picker.ticks.is_some() => {
                picker.tick();
                picker.move_by(1);
            }
            // `@@` goes back to the opening values: the second `@` picks
            // the first line of the list `@` opened.
            (KeyCode::Char('@'), Chord::Plain) if matches!(self.picker, Some((_, Goal::PointInStory))) => {
                if let Some((picker, _)) = &mut self.picker {
                    picker.go_to(0);
                }
                self.finish_picker();
            }
            // `c` compares the version or the draft under the cursor.
            (KeyCode::Char('c'), Chord::Plain) if matches!(self.picker, Some((_, Goal::SceneVersion { .. }))) => {
                self.compare_picked_version();
            }
            (KeyCode::Char('c'), Chord::Plain) if matches!(self.picker, Some((_, Goal::BookDraft))) => {
                self.compare_picked_draft();
            }
            (KeyCode::Enter, _) => self.finish_picker(),
            (KeyCode::Esc, _) | (KeyCode::Char('q'), Chord::Plain) | (KeyCode::Char('c'), Chord::Ctrl) => {
                self.picker = None;
            }
            _ => {}
        }
    }

    fn open_prompt(&mut self, label: impl Into<String>, start: &str, goal: Goal) {
        self.prompt = Some(Prompt {
            label: label.into(),
            line: Line::new(start),
            goal,
        });
    }

    fn open_picker(&mut self, picker: Picker, goal: Goal) {
        if picker.options.is_empty() {
            self.say("there is nothing to choose from yet");
            return;
        }
        self.picker = Some((picker, goal));
    }

    fn finish_prompt(&mut self) {
        let Some(prompt) = self.prompt.take() else { return };
        self.answered = Some("Enter");
        let typed = prompt.line.text().to_string();
        match prompt.goal {
            Goal::Search { forwards, origin } => {
                if typed.is_empty() {
                    self.search_go(origin);
                } else {
                    match self.find_next(origin, &typed, forwards) {
                        Some(at) => self.search_go(at),
                        None => self.message = Some((format!("not found: {typed}"), true)),
                    }
                    self.search = Some((typed, forwards));
                }
            }
            Goal::Command => self.run_command(&typed),
            Goal::Talk => self.say_to_model(&typed),
            goal => self.answer(goal, &typed, Vec::new()),
        }
    }

    fn finish_picker(&mut self) {
        let Some((picker, goal)) = self.picker.take() else {
            return;
        };
        self.answered = Some("Enter");
        if picker.ticks.is_some() {
            let ticked = picker.ticked();
            return self.answer(goal, "", ticked);
        }
        let Some(picked) = picker.picked().cloned() else { return };
        self.answer_pick(goal, picked);
    }

    /// Act on what was typed in the prompt, or ticked in a list of several.
    fn answer(&mut self, goal: Goal, typed: &str, ticked: Vec<String>) {
        match goal {
            Goal::AddObject(kind) => self.add_object(&kind, typed),
            Goal::SetText { object, field, side } => {
                let set = self.story.set_text(&object, &field, side, typed);
                self.changed(set);
            }
            Goal::SetRefs { object, field } => {
                let ids: Vec<Id> = ticked.into_iter().map(Id::new).collect();
                let value = (!ids.is_empty()).then(|| crate::model::Value::Text(crate::model::join_ids(&ids)));
                let set = self.story.set_value(&object, &field, Side::Both, value);
                self.changed(set);
            }
            Goal::CausedBy { event } => self.set_caused_by(&event, ticked),
            Goal::NewField { kind } => self.ask_field_shape(kind, typed),
            Goal::NewKind => self.add_kind(typed),
            Goal::NewEvent { anchor, after } => self.add_event(anchor, after, typed),
            Goal::ImpactChange { impact } => self.set_impact_text(&impact, "change", typed),
            Goal::ImpactWords { impact } => self.set_impact_text(&impact, "what", typed),
            Goal::ReviewEdit { proposal, n } => self.apply_retyped(&proposal, n, typed),
            _ => {}
        }
    }

    /// Act on a line picked from a picker.
    fn answer_pick(&mut self, goal: Goal, picked: Pick) {
        match goal {
            Goal::Branch => {
                if let Some(seq) = picked.value.and_then(|seq| seq.parse::<i64>().ok()) {
                    let receipts = self.story.go_to_change(seq);
                    if self.changed(receipts).is_some() {
                        self.say(format!("went to the end of that branch: {}", picked.label));
                    }
                }
            }
            Goal::StateVersion => {
                if let Some(number) = picked.value.and_then(|n| n.parse::<i64>().ok()) {
                    let went = self.story.go_to_state(number);
                    if let Some(changes) = self.changed(went) {
                        let changes = if changes == 1 {
                            "1 change".to_string()
                        } else {
                            format!("{changes} changes")
                        };
                        self.say(format!("back to state {number}: {changes} (u undoes it)"));
                    }
                }
            }
            Goal::BookDraft => {
                if let Some(number) = picked.value.and_then(|n| n.parse::<i64>().ok()) {
                    let went = self.story.restore_draft(number);
                    if let Some(scenes) = self.changed(went) {
                        let scenes = if scenes == 1 {
                            "1 scene".to_string()
                        } else {
                            format!("{scenes} scenes")
                        };
                        self.say(format!(
                            "back to draft {number}: {scenes} changed version (u undoes it)"
                        ));
                    }
                }
            }
            Goal::SceneVersion { scene } => {
                if let Some(version) = picked.value {
                    let made = self.story.make_current(&scene, &Id::new(version));
                    if let Some(true) = self.changed(made) {
                        self.say(format!("{} is current now", picked.label));
                    }
                }
            }
            Goal::Chapter => {
                if let Some(chapter) = picked.value {
                    self.show_view(View::Draft);
                    self.draft_select_chapter(&Id::new(chapter));
                }
            }
            Goal::Found { pattern, found } => {
                let at = picked.value.and_then(|at| at.parse::<usize>().ok());
                if let Some(hit) = at.and_then(|at| found.into_iter().nth(at)) {
                    self.go_to_found(hit, pattern);
                }
            }
            Goal::Checked { findings, scenes } => {
                let at = picked.value.and_then(|at| at.parse::<usize>().ok());
                let scene = at.and_then(|at| scenes.get(at).cloned().flatten());
                if let Some(finding) = at.and_then(|at| findings.into_iter().nth(at)) {
                    self.go_to_finding(finding, scene);
                }
            }
            Goal::SetValue { object, field, side } => {
                let value = picked.value.map(crate::model::Value::Text);
                let set = self.story.set_value(&object, &field, side, value);
                self.changed(set);
            }
            Goal::NewFieldShape { kind, label } => {
                if let Some(shape) = picked.value {
                    self.add_field(&kind, &label, &shape);
                }
            }
            Goal::Partner { first } => self.pick_partner(first, picked.value.map(Id::new)),
            Goal::PointInStory => self.set_point_in_story(picked.value.map(Id::new)),
            Goal::Follow => {
                if let Some(target) = picked.value {
                    self.jump_to(Id::new(target));
                }
            }
            Goal::ImpactOn { event } => {
                if let Some(target) = picked.value {
                    self.add_impact(&event, &Id::new(target));
                }
            }
            Goal::KeepEdited { request, text } => match picked.value {
                Some(_) => self.edited(request, Ok(text)),
                None => self.say("left what the editor saved: nothing was changed"),
            },
            Goal::ImpactField { impact } => self.set_impact_field(&impact, picked.value),
            Goal::ImpactDirection { impact } => self.set_impact_direction(&impact, picked.value),
            _ => {}
        }
    }

    // ---- views and panes ----

    fn show_view(&mut self, view: View) {
        self.view = view;
        let caught_up = self.catch_up();
        self.check(caught_up);
        if view == View::Draft {
            self.load_pager();
        }
    }

    fn next_view(&mut self, forwards: bool) {
        let at = View::ALL.iter().position(|view| *view == self.view).unwrap_or(0);
        let count = View::ALL.len();
        let next = if forwards {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        self.show_view(View::ALL[next]);
    }

    fn half_page(&self) -> isize {
        match self.view {
            View::World => match self.world_view.focus {
                Focus::Tree => self.world_view.tree.half_page(),
                Focus::Sheet => self.world_view.sheet.half_page(),
            },
            View::Plot => self.plot.half_page(),
            View::Draft if self.draft.reading => self.draft.pager.half_page(),
            View::Draft => self.draft.half_page(),
            View::Run => self.run.half_page(),
            View::Review => self.review.half_page(),
        }
    }

    fn move_by(&mut self, delta: isize) {
        match self.view {
            View::World => self.world_move_by(delta),
            View::Plot => {
                if self.plot.on_impacts {
                    self.plot.move_impact(delta);
                } else {
                    self.plot.move_by(delta);
                }
            }
            View::Draft => {
                if self.draft.reading {
                    self.draft.pager.scroll(delta);
                } else {
                    self.draft.move_by(delta);
                    self.load_pager();
                }
            }
            View::Run => self.run_move_by(delta),
            View::Review => self.review.move_by(delta),
        }
    }

    fn go_to(&mut self, index: usize) {
        match self.view {
            View::World => self.world_go_to(index),
            View::Plot if self.plot.on_impacts => self.plot.go_to_impact(index),
            View::Plot => self.plot.go_to(index),
            View::Draft => {
                if self.draft.reading {
                    self.draft.pager.go_to(index);
                } else {
                    self.draft.go_to(index);
                    self.load_pager();
                }
            }
            View::Run => self.run_go_to(index),
            View::Review => self.review.go_to(index),
        }
    }

    fn focus_left(&mut self) {
        match self.view {
            View::World => self.world_view.focus = Focus::Tree,
            View::Plot => self.plot.on_impacts = false,
            View::Draft => self.draft.reading = false,
            View::Run => self.run.on_steps = false,
            View::Review => {}
        }
    }

    fn focus_right(&mut self) {
        match self.view {
            View::World => self.focus_sheet(),
            View::Plot => self.focus_impacts(),
            View::Draft => self.draft_read(),
            View::Run => self.run.on_steps = true,
            View::Review => {}
        }
    }

    fn switch_focus(&mut self) {
        let left = match self.view {
            View::World => self.world_view.focus == Focus::Tree,
            View::Plot => !self.plot.on_impacts,
            View::Draft => !self.draft.reading,
            View::Run => !self.run.on_steps,
            View::Review => true,
        };
        if left { self.focus_right() } else { self.focus_left() }
    }

    fn show_help(&mut self) {
        let (title, content) = match self.view {
            View::World if self.world_view.focus == Focus::Tree => ("keys · world list", world::HELP_TREE),
            View::World => ("keys · sheet", world::HELP_SHEET),
            View::Plot if self.plot.on_impacts => ("keys · impacts", plot::HELP_IMPACTS),
            View::Plot => ("keys · plot", plot::HELP_PLOT),
            View::Draft => ("keys · draft", draft::HELP_DRAFT),
            View::Run => ("keys · run", run::HELP_RUN),
            View::Review => ("keys · review", review::HELP_REVIEW),
        };
        let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
        lines.push(String::new());
        lines.extend(HELP_EVERYWHERE.lines().map(str::to_string));
        self.overlay = Some(Overlay::from_lines(title, lines));
    }

    // ---- copying and the editor ----

    fn copy(&mut self, text: String, what: &str) {
        if text.is_empty() {
            self.say(format!("{what} is empty: nothing to copy"));
            return;
        }
        if text.len() > clip::MOST {
            let kb = |bytes: usize| thousands(bytes.div_ceil(1000) as i64);
            let error = format!(
                "{what} is {} KB, too long to copy through the terminal ({} KB at most)",
                kb(text.len()),
                kb(clip::MOST)
            );
            self.message = Some((error, true));
            return;
        }
        self.requests.push_back(Request::Copy(text));
        // Sent, not copied: whether the terminal acts on it, nothing says.
        self.say(format!(
            "sent {what} to the terminal's clipboard (tmux needs set-clipboard on)"
        ));
    }

    fn open_editor(&mut self, text: String, suffix: &'static str, purpose: Editing) {
        self.requests
            .push_back(Request::Edit(EditRequest { text, suffix, purpose }));
    }

    /// The editor has closed: `saved` is what the file held, or why the
    /// editor could not be used. Nothing changes if the text did not.
    pub fn edited(&mut self, request: EditRequest, saved: Result<String, String>) {
        self.branch_note = None;
        let saved = match saved {
            Ok(saved) => saved,
            // A message of several lines names a file the author must be
            // able to find: it is shown whole, in a box.
            Err(error) if error.contains('\n') => {
                let lines = error.lines().map(str::to_string).collect();
                self.overlay = Some(Overlay::from_lines("nothing was changed", lines));
                return;
            }
            Err(error) => {
                self.message = Some((error, true));
                return;
            }
        };
        if saved == request.text {
            self.say("unchanged: nothing to save");
            return;
        }
        match request.purpose {
            Editing::Prose { object, field, side } => {
                let value = (!saved.trim().is_empty()).then_some(crate::model::Value::Text(saved));
                let set = self.story.set_value(&object, &field, side, value);
                if let Some(true) = self.changed(set) {
                    self.say("saved: u takes it back");
                }
            }
            Editing::Scene(target) => {
                let saved = self.story.save_prose(&target, &saved, crate::tools::AUTHOR, "");
                match self.changed(saved) {
                    Some(Some(version)) => {
                        self.say(format!(
                            "saved as version {} · {} words · u takes it back",
                            version.number, version.words
                        ));
                    }
                    Some(None) => self.say("unchanged: nothing to save"),
                    None => {}
                }
            }
            Editing::Definition(target) => {
                let defined = self.story.define(&target, &saved);
                if let Some(true) = self.changed(defined) {
                    self.say("definition saved: u takes it back");
                }
            }
        }
    }

    /// The editor ended with an error after saving `text`. Vim's `:cq`
    /// does that on purpose and some editors do it by accident, so the
    /// author is asked whether to keep the text. Keeping it is first: a
    /// change made by mistake is one `u` away, text thrown away is gone.
    pub fn edited_then_failed(&mut self, request: EditRequest, text: String, error: String) {
        let picker = Picker::one(
            format!("{error} · keep what it saved?"),
            vec![
                Pick::new("keep it (u takes it back)", "keep"),
                Pick::none("leave it: nothing changes"),
            ],
        );
        self.open_picker(picker, Goal::KeepEdited { request, text });
    }

    // ---- search (NAV-003) ----

    fn start_search(&mut self) {
        let (_, current) = self.search_lines();
        self.open_prompt(
            "/",
            "",
            Goal::Search {
                forwards: true,
                origin: current,
            },
        );
    }

    fn search_again(&mut self, same_way: bool) {
        let Some((pattern, forwards)) = self.search.clone() else {
            self.say("nothing searched for yet: / starts a search");
            return;
        };
        let forwards = if same_way { forwards } else { !forwards };
        let (_, current) = self.search_lines();
        match self.find_next(current, &pattern, forwards) {
            Some(at) => self.search_go(at),
            None => self.message = Some((format!("not found: {pattern}"), true)),
        }
    }

    /// The line after `from` (or before it) that holds `pattern` in the
    /// pane with focus. Prose being read is searched as it runs on from
    /// line to line, not line by line.
    fn find_next(&self, from: usize, pattern: &str, forwards: bool) -> Option<usize> {
        if self.view == View::Draft && self.draft.reading {
            return next_holding(&self.draft.pager.lines_holding(pattern), from, forwards);
        }
        let (lines, _) = self.search_lines();
        next_match(&lines, from, pattern, forwards)
    }

    /// The lines `/` looks through in the pane with focus, and the line the
    /// cursor is on.
    fn search_lines(&self) -> (Vec<String>, usize) {
        match self.view {
            View::World => match self.world_view.focus {
                Focus::Tree => {
                    let (_, lines, current) = self.world_view.tree.every_line();
                    (lines, current)
                }
                Focus::Sheet => (self.world_view.sheet.lines(), self.world_view.sheet.cursor()),
            },
            View::Plot if self.plot.on_impacts => (self.plot.impact_lines(), self.plot.impact_cursor()),
            View::Plot => (self.plot.search_lines(), self.plot.cursor()),
            View::Draft if self.draft.reading => (self.draft.pager.search_lines(), self.draft.pager.top()),
            View::Draft => (self.draft.search_lines(), self.draft.cursor()),
            View::Run => (self.run.search_lines(), self.run.cursor()),
            View::Review => (self.review.search_lines(), self.review.cursor()),
        }
    }

    fn search_go(&mut self, at: usize) {
        match self.view {
            View::World => match self.world_view.focus {
                Focus::Tree => {
                    let (rows, _, _) = self.world_view.tree.every_line();
                    if let Some(row) = rows.get(at) {
                        self.world_view.tree.reveal(*row);
                        self.show_selected();
                    }
                }
                Focus::Sheet => self.world_view.sheet.go_to(at),
            },
            View::Plot if self.plot.on_impacts => self.plot.go_to_impact(at),
            View::Plot => self.plot.go_to(at),
            View::Draft if self.draft.reading => self.draft.pager.go_to(at),
            View::Draft => {
                self.draft.go_to(at);
                self.load_pager();
            }
            View::Run => self.run_go_to(at),
            View::Review => self.review.go_to(at),
        }
    }

    // ---- the history (D-033) ----

    /// Undo (`forwards` false) or redo `times` changes, then show the last
    /// one touched, so the author sees what moved.
    fn walk_history(&mut self, times: isize, forwards: bool) {
        let mut last: Option<Receipt> = None;
        let mut done = 0;
        for _ in 0..times.max(1) {
            let step = if forwards { self.story.redo() } else { self.story.undo() };
            match step {
                Ok(Some(receipt)) => {
                    last = Some(receipt);
                    done += 1;
                }
                Ok(None) => break,
                Err(error) => {
                    self.message = Some((error, true));
                    break;
                }
            }
        }
        let reloaded = self.reload();
        self.check(reloaded);

        let word = if forwards { "redone" } else { "undone" };
        let Some(receipt) = last else {
            if self.message.is_none() {
                self.say(format!("nothing to {}", if forwards { "redo" } else { "undo" }));
            }
            return;
        };
        self.show_receipt(&receipt);
        if self.message.is_none() {
            let text = text::clean(&receipt.text, 200);
            if done > 1 {
                self.say(format!("{word} {done} changes; the last was {text}"));
            } else {
                self.say(format!("{word}: {text}"));
            }
        }
    }

    /// `g-` and `g+`: walk the states the story has passed through, oldest
    /// to newest, whatever branch each is on.
    fn step_in_time(&mut self, forwards: bool, times: usize) {
        let mut last = None;
        for _ in 0..times.max(1) {
            match self.story.step_in_time(forwards) {
                Ok(receipts) if receipts.is_empty() => break,
                Ok(receipts) => last = receipts.into_iter().last(),
                Err(error) => {
                    self.message = Some((error, true));
                    break;
                }
            }
        }
        let reloaded = self.reload();
        self.check(reloaded);
        match last {
            Some(receipt) => {
                self.show_receipt(&receipt);
                let way = if forwards { "forward" } else { "back" };
                self.say(format!("{way} in time: {}", text::clean(&receipt.text, 200)));
            }
            None if self.message.is_none() => {
                self.say(if forwards {
                    "that is the newest state"
                } else {
                    "that is the oldest state"
                });
            }
            None => {}
        }
    }

    /// Put the cursor on what a change touched, in the view on screen.
    fn show_receipt(&mut self, receipt: &Receipt) {
        match self.view {
            View::World => {
                if self.world_view.tree.select(&receipt.object) {
                    self.show_selected();
                    if let Some(field) = &receipt.field {
                        self.world_view.sheet.select(field, receipt.side);
                    }
                }
            }
            View::Plot => {
                let event = if self.world.is_kind(&receipt.object, "impact") {
                    self.world.reference(&receipt.object, "event")
                } else {
                    Some(receipt.object.clone())
                };
                if let Some(event) = event {
                    self.plot.select(&event);
                }
            }
            View::Draft => {
                if self.draft.select(&receipt.object) {
                    self.load_pager();
                }
            }
            View::Run | View::Review => {}
        }
    }

    /// `dd`, in whichever view.
    fn delete_here(&mut self) {
        match self.view {
            View::World => self.delete_in_world(),
            View::Plot => self.cut_events(),
            View::Draft => self.say("dd works in World and Plot: here, v lists a scene's versions"),
            View::Run | View::Review => {}
        }
    }
}

/// Shown by `?` under every view's own keys.
const HELP_EVERYWHERE: &str = "\
Everywhere
  gt  gT  2gt      next view, previous, view 2
  /  n  N          search this pane, then the next match, the one before
  u  Ctrl-r        undo, redo          (earlier sessions too)
  g-  g+           every state the story was in, across branches
  ma  'a           mark what is under the cursor as a; go back to it
  Ctrl-w h  l  w   the pane on the left, on the right, the other one
  :find TEXT       search every name, value and scene; Enter goes there
  :                a command: :state :states :compare :draft :drafts
                   :branches :history :kind :define :knows :content
                   :stale :checks :authorship :files :export :run :talk
  Ctrl-c           stop a run at work, or a model answering in a talk;
                   with nothing at work, quit
  Ctrl-l           read the story again and redraw the screen
  ?                this list
  q                quit; every change is already saved (a run at work
                   is stopped first)";

/// Whether `event` is something the author did: a key going down, or a
/// paste. Windows reports keys coming back up too, which count for nothing.
fn is_input(event: &Event) -> bool {
    match event {
        Event::Key(key) => key.kind != KeyEventKind::Release,
        Event::Paste(_) => true,
        _ => false,
    }
}
