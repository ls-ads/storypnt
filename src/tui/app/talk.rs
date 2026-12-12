//! Talking the story over with a model, in the Run view. `t` offers a
//! talk, in a box that says what it sends and what it may cost, and
//! nothing is sent until `y`; then `t` says something in it. Each turn
//! works on a thread of its own, as a run does, and the answer shows under
//! the talk's steps as it arrives. `T` reads the whole talk. (GEN-008,
//! SAFE-003, SAFE-005, PERF-002)

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::run::Then;
use super::{App, Goal, Request, View};
use crate::harness::talk::{self, Ended, Heard, Turn};
use crate::policy::Trust;
use crate::provider::{Said, Stop, prices};
use crate::tui::chord::Chord;
use crate::tui::overlay::Overlay;
use crate::tui::run::Live;
use crate::tui::talk::{TalkBox, TalkPane};

/// How wide `T` sets the talk out.
const READ_WIDTH: usize = 76;

/// A turn of a talk for the main loop to set to work on a thread of its
/// own, as a run is.
pub struct TalkWork {
    /// The view keeps a clone of its stop.
    pub turn: Turn,
    /// Everything said before this turn.
    pub said: Vec<Said>,
}

impl App {
    /// `t` in the Run view: say something in the talk open here, or offer
    /// one if none is.
    pub(super) fn talk_key(&mut self) {
        let Some(talk) = &self.run.talk else {
            return self.offer_talk(None, None);
        };
        let name = talk.model.model.name.clone();
        if talk.answering() {
            return self.say(format!("{name} is answering: Ctrl-c stops it"));
        }
        self.open_prompt(format!("say to {name}: "), "", Goal::Talk);
    }

    /// `:talk MODEL $BUDGET`: offer a talk with the model named, or the
    /// usual one, held to the budget named, or the usual one. A talk open
    /// here ends once the new one begins.
    pub(super) fn talk_named(&mut self, rest: &str) {
        let mut named: Vec<&str> = Vec::new();
        let mut budget = None;
        // A name may be typed in quotes, as at a shell.
        let rest = rest.replace('"', "");
        for word in rest.split_whitespace() {
            let Some(dollars) = word.strip_prefix('$') else {
                named.push(word);
                continue;
            };
            match prices::read_dollars(dollars) {
                Some(cost) if cost > 0 => budget = Some(cost),
                _ => {
                    let error = format!("{word} is not an amount of dollars: :talk MODEL $2 holds a talk to $2");
                    self.message = Some((error, true));
                    return;
                }
            }
        }
        let named = named.join(" ");
        self.offer_talk((!named.is_empty()).then_some(named.as_str()), budget);
    }

    /// Open a talk with `named`, or the usual model, for the author's yes.
    pub(super) fn offer_talk(&mut self, named: Option<&str>, limit_cost: Option<u64>) {
        if let Some(live) = &self.run.live {
            let busy = format!("run {} is at work: Ctrl-c stops it", live.run);
            return self.say(busy);
        }
        let Some(models) = self.models(Then::Talk(named.map(str::to_string), limit_cost)) else {
            return;
        };
        let offered = (|| {
            let model = talk::chosen(&models, named)?.clone();
            let offer = talk::offer(&self.story, &model, limit_cost)?;
            Ok(TalkBox {
                offer,
                models,
                limit_cost,
            })
        })();
        match offered {
            Ok(talk_box) => self.talk_box = Some(talk_box),
            Err(error) => self.message = Some((error, true)),
        }
    }

    /// A key while a talk is offered: `y` begins it, `m` offers it with
    /// the next model, Esc leaves it.
    pub(super) fn on_talk_box_key(&mut self, key: KeyEvent) {
        match (key.code, Chord::of(key.modifiers)) {
            (KeyCode::Char('y'), Chord::Plain) => self.begin_talk(),
            (KeyCode::Char('m'), Chord::Plain) => self.offer_next_model(),
            (KeyCode::Esc, _) | (KeyCode::Char('q' | 'n'), Chord::Plain) | (KeyCode::Char('c'), Chord::Ctrl) => {
                self.talk_box = None;
                self.say("no talk begun: nothing was sent");
            }
            _ => {}
        }
    }

    /// `m` in the box: offer the talk with the next model set up.
    fn offer_next_model(&mut self) {
        let Some(talk_box) = &self.talk_box else { return };
        let Some(next) = talk_box.next_model() else {
            return self.say("there is no other model to talk with: storypnt config set sets one up");
        };
        match talk::offer(&self.story, &next, talk_box.limit_cost) {
            Ok(offer) => {
                if let Some(talk_box) = &mut self.talk_box {
                    talk_box.offer = offer;
                }
                self.say(format!("offered with {}", next.model.name));
            }
            Err(error) => self.message = Some((error, true)),
        }
    }

    /// `y`: begin the talk offered, and open the prompt for what to say.
    fn begin_talk(&mut self) {
        // A y that arrives together with other keys is pasted text, not
        // the author's answer. (SAFE-003)
        if self.burst {
            self.answered = Some("y");
            self.say("only a y pressed by itself begins a talk");
            return;
        }
        let Some(talk_box) = self.talk_box.take() else { return };
        if self.story_path.is_none() {
            self.talk_box = Some(talk_box);
            self.message = Some((
                "a talk needs the story file's path, and it is not known here".to_string(),
                true,
            ));
            return;
        }
        let run = match talk::begin(&mut self.story, &talk_box.offer) {
            Ok(run) => run,
            Err(error) => {
                self.message = Some((error, true));
                return;
            }
        };
        let name = talk_box.offer.model.model.name.clone();
        self.run.talk = Some(TalkPane::new(run, talk_box.offer.model));
        // Beginning kept a state version of the story as it stood.
        self.refresh();
        self.show_run(run);
        self.open_prompt(format!("say to {name}: "), "", Goal::Talk);
    }

    /// Enter in the prompt `t` opened: say `words` in the talk, and set the
    /// model's turn to work.
    pub(super) fn say_to_model(&mut self, words: &str) {
        let words = words.trim();
        if words.is_empty() {
            return self.say("nothing was said: t says something");
        }
        if let Some(live) = &self.run.live {
            let busy = format!("run {} is at work: Ctrl-c stops it", live.run);
            return self.say(busy);
        }
        let Some(path) = self.story_path.clone() else {
            self.message = Some((
                "a talk needs the story file's path, and it is not known here".to_string(),
                true,
            ));
            return;
        };
        let Some(talk) = &mut self.run.talk else {
            return self.say("no talk is open: t begins one");
        };
        // The turn has what has been said until it ends, and gives it back.
        let Some(said) = talk.said.take() else {
            return self.say("the model is answering: Ctrl-c stops it");
        };
        talk.said_by_author(words);
        let (run, model) = (talk.run, talk.model.clone());
        let stop = Stop::new();
        // The model is held to what this machine says of agents and this
        // story, as an agent over MCP is.
        let trust = self.trust.as_ref().map_or_else(Trust::here, |(trust, _)| trust.clone());
        let turn = Turn {
            path,
            run,
            model,
            trust,
            words: words.to_string(),
            stop: stop.clone(),
        };
        self.requests
            .push_back(Request::Talk(Box::new(TalkWork { turn, said })));
        self.run.live = Some(Live::new(run, stop));
        self.show_run(run);
        self.say("Ctrl-c stops the answer");
    }

    /// What the turn at work tells, as the main loop hands it over.
    pub fn on_heard(&mut self, heard: Heard) {
        let used = matches!(heard, Heard::Used(_));
        if let Some(talk) = &mut self.run.talk {
            talk.heard(heard);
        }
        // A tool may have changed the story: show what it changed.
        if used {
            self.look_for_outside_changes();
        }
    }

    /// The turn's thread has ended, giving back what has been said, grown
    /// by the turn; and how the turn ended, or why it could not go on.
    pub fn talk_over(&mut self, run: i64, said: Vec<Said>, ended: Result<Ended, String>) {
        if self.run.live.as_ref().is_some_and(|live| live.run == run) {
            self.run.live = None;
        }
        if let Some(talk) = self.run.talk.as_mut().filter(|talk| talk.run == run) {
            talk.turn_over(said, &ended);
        }
        match &ended {
            // The answer is on screen; what Ctrl-c would stop is not.
            Ok(ended) if ended.state == "done" => self.say("answered · t says more · T reads the whole talk"),
            Ok(ended) => {
                let told = format!("talk {run} {}: {}", ended.state, ended.note);
                self.message = Some((told, ended.state == "failed"));
            }
            Err(error) => self.message = Some((format!("talk {run} could not go on: {error}"), true)),
        }
        self.look_for_outside_changes();
        // The list says how the turn ended.
        if !self.behind.contains(&View::Run) {
            self.behind.push(View::Run);
        }
        let caught_up = self.catch_up();
        self.check(caught_up);
        if self.quit_after_run {
            self.quit = true;
        }
    }

    /// `T`: read the whole talk.
    pub(super) fn read_talk(&mut self) {
        let Some(talk) = &self.run.talk else {
            return self.say("no talk is open: t begins one");
        };
        let title = format!("talk {} with {}", talk.run, talk.model.model.name);
        self.overlay = Some(Overlay::from_lines(title, talk.lines(READ_WIDTH)));
    }

    /// Show the Run view with the cursor on run `run`, the talk's.
    fn show_run(&mut self, run: i64) {
        self.show_view(View::Run);
        if self.run.select(run) {
            let loaded = self.load_run_steps();
            self.check(loaded);
        }
    }
}
