//! Calling a model: the one place storypnt reaches the network. (DIST-007,
//! SAFE-016)
//!
//! Nearly every vendor speaks one of four wire formats, so storypnt speaks
//! those four and nothing else (MODEL-001):
//!
//! - `anthropic` — Anthropic's Messages API.
//! - `openai` — OpenAI's Responses API.
//! - `compatible` — Chat Completions, which most others speak: Mistral,
//!   xAI, DeepSeek, OpenRouter, and Ollama, LM Studio or llama.cpp on your
//!   own machine.
//! - `gemini` — Google's Gemini API.
//!
//! Each lives in a module of its own behind one interface, `Format`: how
//! to ask, and how to read the events of the answer. Everything else (the
//! connection, the stream, stopping, telling an ending apart) is here and
//! in `http`, the same for all four (MODEL-003).
//!
//! A model is asked in one of two ways. `call` sends a brief and gives
//! back the text written to it, with no tools of any kind (GEN-009).
//! `converse` carries on a talk with the author, in which the model may
//! ask for the tools storypnt offers it (GEN-008); the types of a talk are
//! in `talk.rs`.
//!
//! A fifth way in, `agent`, reaches no vendor itself: it runs the vendor's
//! own agent program, which does, on the author's subscription (MODEL-002).
//! It is in `agent.rs`, and only `call` and `about` here know it is not
//! a wire format.
//!
//! How a call is stopped is D-026: every call makes its own ureq agent, and
//! pulling its `Stop` shuts that agent down, which drops the connection at
//! once, so the vendor stops writing and billing (SAFE-005). No read of the
//! answer waits for ever, so a thread blocked on a vendor that does not
//! notice the close still wakes up, sees the stop and lets go.
//!
//! Nothing here ever sends a request a second time by itself: a call that
//! failed may already be running, and charging, at the vendor.

pub mod address;
mod agent;
pub(crate) use agent::reduce_environment;
mod anthropic;
pub mod batch;
mod chat;
mod gemini;
mod http;
pub mod key;
pub mod prices;
mod responses;
mod talk;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value as Json;

pub use agent::program_name;
pub use key::{Key, KeySource};
pub use prices::{Prices, Source};
pub use talk::{Said, Talk, Tool, ToolCall, ToolResult};

/// How long one read of an answer may wait before the worker looks at its
/// stop. Long, because before the answer's head arrives running out of
/// time ends the call, and a busy vendor can be slow to start; after the
/// head it only wakes the worker, which reads on. (D-026)
pub const WAIT: Duration = Duration::from_secs(60);

/// How many `WAIT`s may pass with nothing arriving but signs of life
/// before a call is given up: five minutes, at `WAIT`.
const SILENT_WAITS: u32 = 5;

/// Why a call that was given up for quiet ended.
const QUIET: &str = "the vendor sent nothing for five minutes";

/// A wire format: which of the four a model is reached through, or the
/// vendor's own agent program, which reaches it for storypnt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wire {
    Anthropic,
    OpenAi,
    Compatible,
    Gemini,
    Agent,
}

impl Wire {
    /// The four wire formats. An agent program is not one of them.
    pub const ALL: [Wire; 4] = [Wire::Anthropic, Wire::OpenAi, Wire::Compatible, Wire::Gemini];

    /// The word for it in `providers.ini`.
    pub fn name(self) -> &'static str {
        match self {
            Wire::Anthropic => "anthropic",
            Wire::OpenAi => "openai",
            Wire::Compatible => "compatible",
            Wire::Gemini => "gemini",
            Wire::Agent => "agent",
        }
    }

    /// What the word stands for, in a line for `config show`: the one
    /// most often misread is `compatible`, which is not OpenAI's own API.
    pub fn means(self) -> &'static str {
        match self {
            Wire::Anthropic => "Anthropic's Messages API",
            Wire::OpenAi => "OpenAI's own Responses API, at api.openai.com",
            Wire::Compatible => {
                "the Chat Completions format that many servers copy (OpenRouter, Ollama, vLLM, LM Studio and more), \
                 at the endpoint named; storypnt reads its prices and limits from the profile, as such a server rarely says them"
            }
            Wire::Gemini => "Google's Gemini API",
            Wire::Agent => "a vendor's agent program, run on this machine, which reaches the model itself",
        }
    }

    /// The word read back, with the spellings a person is likely to type.
    pub fn from_name(name: &str) -> Option<Wire> {
        match name.trim().to_lowercase().as_str() {
            "anthropic" | "claude" => Some(Wire::Anthropic),
            "openai" | "responses" => Some(Wire::OpenAi),
            "compatible" | "openai-compatible" | "chat" => Some(Wire::Compatible),
            "gemini" | "google" => Some(Wire::Gemini),
            "agent" | "acp" => Some(Wire::Agent),
            _ => None,
        }
    }

    /// Where the vendor answers, when the author names nowhere else.
    /// Chat Completions has no one home, so the author always names it;
    /// an agent program has no address at all.
    pub fn default_url(self) -> Option<&'static str> {
        match self {
            Wire::Anthropic => Some("https://api.anthropic.com"),
            Wire::OpenAi => Some("https://api.openai.com/v1"),
            Wire::Compatible | Wire::Agent => None,
            Wire::Gemini => Some("https://generativelanguage.googleapis.com"),
        }
    }

    /// The environment variable a vendor's own tools read the key from,
    /// used when the author names no other source.
    pub fn default_key(self) -> Option<&'static str> {
        match self {
            Wire::Anthropic => Some("ANTHROPIC_API_KEY"),
            Wire::OpenAi => Some("OPENAI_API_KEY"),
            Wire::Compatible | Wire::Agent => None,
            Wire::Gemini => Some("GEMINI_API_KEY"),
        }
    }

    /// The vendor, as a person names it.
    pub fn vendor(self) -> &'static str {
        match self {
            Wire::Anthropic => "Anthropic",
            Wire::OpenAi => "OpenAI",
            Wire::Compatible => "OpenAI-compatible",
            Wire::Gemini => "Google",
            Wire::Agent => "an agent program",
        }
    }

    /// For a model that takes a key: how the vendor's subscription is
    /// used instead, where the vendor allows one at all. (MODEL-002)
    pub fn by_subscription(self) -> Option<&'static str> {
        match self {
            Wire::Anthropic => Some("a Claude subscription can draft through Claude Code instead"),
            Wire::OpenAi => Some("a ChatGPT subscription can draft through Codex instead"),
            Wire::Gemini => Some("a Gemini subscription can draft through Gemini CLI instead"),
            Wire::Compatible | Wire::Agent => None,
        }
    }

    /// How requests are written and answers read; none for an agent
    /// program, which is spoken to in `agent.rs`.
    fn format(self) -> Option<&'static dyn Format> {
        match self {
            Wire::Anthropic => Some(&anthropic::Anthropic),
            Wire::OpenAi => Some(&responses::Responses),
            Wire::Compatible => Some(&chat::Chat),
            Wire::Gemini => Some(&gemini::Gemini),
            Wire::Agent => None,
        }
    }
}

/// One model the author has set up: all it takes to call it.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// The author's own name for it, as `providers.ini` heads it.
    pub name: String,
    pub wire: Wire,
    /// The vendor's id for the model: `claude-opus-5-5`.
    pub id: String,
    /// Where the vendor answers, without a trailing slash. Empty for an
    /// agent program.
    pub url: String,
    /// For an agent program, the command that starts it; empty for any
    /// other model.
    pub command: String,
    /// Who sells it, as shown beside each version it writes (TEXT-003).
    pub vendor: String,
    pub key: KeySource,
    /// Prices per million tokens and the limits, where the author set them.
    pub prices: Option<Prices>,
    pub context: Option<u64>,
    pub max_output: Option<u64>,
    /// Whether it can ask for tools, where the author said (`tools`).
    pub tools: Option<bool>,
    /// What the vendor says of the model, once storypnt has asked it
    /// (`harness::ask_vendors`): its prices and limits. Nothing till then.
    pub said: About,
}

impl Model {
    /// Tokens this model's vendor counts for a word of English, before a
    /// story's own versions can say: a tokenizer makes an ordinary word one
    /// token or a little more, and some newer ones make more. Each vendor's
    /// figure is kept here, with the rest of what is known of it. (MODEL-003)
    pub fn tokens_per_word(&self) -> f64 {
        match self.wire {
            Wire::Anthropic => 1.8,
            Wire::OpenAi | Wire::Gemini => 1.35,
            Wire::Compatible | Wire::Agent => 1.5,
        }
    }

    /// Whether this model's vendor may say what the model costs, when
    /// asked: a hosted endpoint speaking the compatible format, as
    /// OpenRouter does. (MODEL-003, MODEL-004)
    pub fn vendor_may_say_its_price(&self) -> bool {
        self.wire == Wire::Compatible && !self.is_local()
    }

    /// The model's name and vendor, as a version records them.
    pub fn signature(&self) -> String {
        format!("{} ({})", self.id, self.vendor)
    }

    /// Whether it runs on this machine, where nothing leaves it and
    /// nothing is paid for.
    pub fn is_local(&self) -> bool {
        address::is_local(&self.url)
    }

    /// What it charges, and where that figure comes from: the author's own,
    /// else the vendor's where it has said, else storypnt's dated table,
    /// else nothing for a model on this machine. `None` when nobody knows.
    /// (MODEL-004)
    pub fn price(&self) -> Option<(Prices, Source)> {
        if let Some(prices) = self.prices {
            return Some((prices, Source::Author));
        }
        // Paid for by the author's subscription, not by the token.
        if self.wire == Wire::Agent {
            return Some((Prices::FREE, Source::Subscription));
        }
        if let Some(prices) = self.said.prices {
            return Some((prices, Source::Vendor));
        }
        if let Some(prices) = prices::listed(&self.id) {
            return Some((prices, Source::Table));
        }
        self.is_local().then_some((Prices::FREE, Source::Local))
    }

    /// Whether it can ask for tools, which a talk needs, and who says so:
    /// the author, else the vendor, else storypnt's table, which lists only
    /// models that can. `None` when nobody knows: a talk is then offered,
    /// as most models served today can. (MODEL-004)
    pub fn tools(&self) -> Option<(bool, Source)> {
        if let Some(tools) = self.tools {
            return Some((tools, Source::Author));
        }
        if let Some(tools) = self.said.tools {
            return Some((tools, Source::Vendor));
        }
        prices::listed_limits(&self.id).map(|_| (true, Source::Table))
    }

    /// The most it may write in one answer: the author's figure, else the
    /// vendor's, else storypnt's table. (MODEL-004)
    pub fn most_output(&self) -> Option<u64> {
        self.max_output
            .or(self.said.max_output)
            .or_else(|| prices::listed_limits(&self.id).map(|(_, most)| most))
    }
}

/// What a model is asked: one brief, in two parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// What every scene of the book shares, sent first and marked for the
    /// vendor's prompt cache, so later calls pay less for it. (MODEL-008)
    pub stable: String,
    /// The rest of the brief: this scene's own.
    pub varying: String,
    /// The most the answer may run to, in tokens, thinking included.
    pub max_output: u64,
}

/// Tokens a call used, as the vendor counted them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Every token sent, those read from the cache and written to it too.
    pub input: u64,
    /// Every token written back, any thinking included.
    pub output: u64,
    /// Of `input`, how many were read from the vendor's cache.
    pub cache_read: u64,
    /// Of `input`, how many were written to it.
    pub cache_write: u64,
}

impl Usage {
    /// What it cost at `prices`, in millionths of a dollar.
    pub fn cost(&self, prices: &Prices) -> u64 {
        let plain = self.input.saturating_sub(self.cache_read + self.cache_write);
        prices::cost(plain, prices.input)
            + prices::cost(self.cache_read, prices.cache_read)
            + prices::cost(self.cache_write, prices.cache_write)
            + prices::cost(self.output, prices.output)
    }

    /// What the cache saved against sending everything at the full price,
    /// in millionths of a dollar. (MODEL-008)
    pub fn saved(&self, prices: &Prices) -> u64 {
        let full = prices::cost(self.input, prices.input) + prices::cost(self.output, prices.output);
        full.saturating_sub(self.cost(prices))
    }
}

/// How an answer ended. Only a finished one is a draft: the others are
/// shown against the scene and never kept as if finished. (MODEL-007)
#[derive(Clone, Debug, PartialEq)]
pub enum Ending {
    /// The model came to the end of what it had to say.
    Finished,
    /// It reached the most it was allowed to write and was cut off.
    CutOff,
    /// The model, or the vendor's filter, would not write it: in the
    /// vendor's words where it gave any.
    Refused(String),
    /// Stopped from this side: by the author, or by the run's limit.
    Stopped,
    /// It failed: what went wrong, said plainly.
    Failed(Failure),
}

/// What went wrong with a call.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub message: String,
    /// Whether it failed before any answer began: the vendor may still be
    /// working on it, and charging for it, so it is not sent again without
    /// the author. (D-026)
    pub before_answer: bool,
}

/// Everything a call brought back.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    pub usage: Usage,
    pub ending: Ending,
    /// Whether the request reached the vendor, as far as can be told: the
    /// answer began, or the call broke off after it was sent and before any
    /// reply. Vendors charge for work begun, though a call stopped or
    /// broken off may never say what it used. A call refused outright, or
    /// never connected, was not worked on.
    pub sent: bool,
    /// What an agent program did with tools of its own: each one refused,
    /// and each one it used without asking, as it named them. Empty for
    /// any other model. (GEN-009)
    pub tools: Vec<String>,
    /// In a talk, the tools the model asked for, in order. (GEN-008)
    pub calls: Vec<ToolCall>,
    /// In a talk, the model's turn as its vendor sent it, to be said back
    /// unchanged; `Null` when the answer did not finish.
    pub turn: Json,
}

impl Answer {
    /// An answer with nothing in it, that ended as `ending`.
    fn empty(ending: Ending, sent: bool) -> Answer {
        Answer {
            text: String::new(),
            usage: Usage::default(),
            ending,
            sent,
            tools: Vec::new(),
            calls: Vec::new(),
            turn: Json::Null,
        }
    }
}

/// The way to stop a call from another thread. Pulling it shuts the
/// vendor's connection there and then. (SAFE-005, D-026)
#[derive(Clone, Default)]
pub struct Stop {
    pulled: Arc<AtomicBool>,
    agent: Arc<Mutex<Option<ureq::Agent>>>,
}

impl Stop {
    pub fn new() -> Stop {
        Stop::default()
    }

    /// Stop: the call in flight ends now, and any call made with this stop
    /// afterwards ends before it starts.
    pub fn pull(&self) {
        self.pulled.store(true, Ordering::SeqCst);
        let agent = self.agent.lock().map(|mut agent| agent.take()).unwrap_or(None);
        if let Some(agent) = agent {
            agent.shutdown();
        }
    }

    pub fn pulled(&self) -> bool {
        self.pulled.load(Ordering::SeqCst)
    }

    /// Hold on to a clone of the agent a call is made with, so pulling can
    /// shut it down. False if the stop was pulled already.
    fn hold(&self, agent: &ureq::Agent) -> bool {
        if let Ok(mut held) = self.agent.lock() {
            *held = Some(agent.clone());
        }
        // Pulled while the agent was being handed over: shut it down here,
        // since `pull` may have found nothing to shut.
        if self.pulled() {
            self.pull();
            return false;
        }
        true
    }

    fn let_go(&self) {
        if let Ok(mut held) = self.agent.lock() {
            *held = None;
        }
    }
}

/// The limits a vendor reports for a model, where it reports them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub context: Option<u64>,
    pub max_output: Option<u64>,
    /// Prices, from the few vendors that say (OpenRouter).
    pub prices: Option<Prices>,
    /// Whether the model can ask for tools, which a talk needs, from the
    /// vendors that say (OpenRouter lists what each model supports).
    pub tools: Option<bool>,
}

/// A request, ready to send.
pub(crate) struct Request {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    /// `None` for a request that only asks (a GET).
    pub body: Option<Json>,
}

/// One event of a server-sent stream: its name, if it has one, and its
/// data lines joined.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sse {
    pub event: Option<String>,
    pub data: String,
}

/// What a vendor's events have told so far.
#[derive(Debug, Default)]
pub(crate) struct Got {
    pub text: String,
    pub usage: Usage,
    /// How the vendor said the answer ended, once it has.
    pub end: Option<Ending>,
    /// The tools the model asked for, once each request is whole.
    pub calls: Vec<ToolCall>,
    /// The model's turn in the vendor's own form, once the answer ends.
    pub turn: Json,
}

/// One wire format. Adding a vendor that speaks none of the four means
/// writing one of these, in a module of its own, and passing the tests in
/// `tests/providers.rs`. (MODEL-003)
pub(crate) trait Format: Sync {
    /// The request that asks `model` for `ask`, as a stream.
    fn ask(&self, model: &Model, key: Option<&Key>, ask: &Ask) -> Request;
    /// The request that carries on `talk`, offering its tools, as a stream.
    fn talk(&self, model: &Model, key: Option<&Key>, talk: &Talk) -> Request;
    /// A fresh reader for one answer's events.
    fn reader(&self) -> Box<dyn Reader>;
    /// The request that asks the vendor about the model, if it can be asked.
    fn about(&self, model: &Model, key: Option<&Key>) -> Option<Request>;
    /// What the vendor's reply to `about` says of the model.
    fn read_about(&self, model: &Model, reply: &Json) -> Result<About, String>;
}

/// Reads one answer's events, in order.
pub(crate) trait Reader {
    /// Take in one event. An `Err` is the vendor's own error, sent in the
    /// stream after the answer began.
    fn event(&mut self, event: &Sse, got: &mut Got) -> Result<(), String>;

    /// The vendor closed the stream: say how the answer ended, if the
    /// events have said so without the vendor's last word.
    fn at_end(&mut self, _got: &mut Got) {}
}

/// Ask `model` for `ask`, handing each piece of text to `on_text` as it
/// arrives, until the answer ends or `stop` is pulled. `wait` is how long
/// one read may wait (`WAIT`, but shorter in tests). The key is borrowed
/// for this call only (SAFE-006).
pub fn call(
    model: &Model,
    key: Option<&Key>,
    ask: &Ask,
    stop: &Stop,
    wait: Duration,
    on_text: &mut dyn FnMut(&str, &Usage),
) -> Answer {
    let Some(format) = model.wire.format() else {
        return agent::call(model, ask, stop, wait, on_text);
    };
    stream(model, format, &format.ask(model, key, ask), stop, wait, on_text)
}

/// Carry on `talk` with `model`, handing each piece of text to `on_text`
/// as it arrives, as `call` does. The model may answer by asking for
/// tools: they are in the answer's `calls`, and its turn, to be said back
/// once the tools have answered, in its `turn`. (GEN-008)
///
/// An agent program is not given storypnt's tools this way: one is given
/// none at all (GEN-009), and works on a story through `storypnt mcp`.
pub fn converse(
    model: &Model,
    key: Option<&Key>,
    talk: &Talk,
    stop: &Stop,
    wait: Duration,
    on_text: &mut dyn FnMut(&str, &Usage),
) -> Answer {
    let Some(format) = model.wire.format() else {
        let message = format!(
            "{} is an agent program, which is given no tools: it can work on the story through storypnt mcp instead",
            model.name
        );
        return Answer::empty(
            Ending::Failed(Failure {
                message,
                before_answer: false,
            }),
            false,
        );
    };
    stream(model, format, &format.talk(model, key, talk), stop, wait, on_text)
}

/// Send `request` to `model` and read the answer as `format` writes it,
/// until it ends or `stop` is pulled.
fn stream(
    model: &Model,
    format: &dyn Format,
    request: &Request,
    stop: &Stop,
    wait: Duration,
    on_text: &mut dyn FnMut(&str, &Usage),
) -> Answer {
    let mut reader = format.reader();
    let mut got = Got::default();
    let failed = |message: String, before_answer: bool| Ending::Failed(Failure { message, before_answer });

    let agent = http::agent(wait, model.is_local());
    if !stop.hold(&agent) {
        return Answer::empty(Ending::Stopped, false);
    }
    let opened = http::open(&agent, request, model);
    let mut stream = match opened {
        Ok(stream) => stream,
        Err(error) if stop.pulled() => {
            stop.let_go();
            return Answer::empty(Ending::Stopped, error.before_answer);
        }
        Err(error) => {
            stop.let_go();
            let before_answer = error.before_answer;
            return Answer::empty(failed(error.message, before_answer), before_answer);
        }
    };

    // When something last came that was more than a sign of life: a
    // vendor may keep the line open with comments or pings while nothing is
    // written, and a call left to itself must still end. (SAFE-005)
    let mut heard = Instant::now();
    let quiet_too_long = |heard: Instant| heard.elapsed() >= wait * SILENT_WAITS;
    let ending = loop {
        if stop.pulled() {
            break Ending::Stopped;
        }
        match stream.next() {
            http::Next::Event(event) if event.event.as_deref() == Some("ping") => {
                if quiet_too_long(heard) {
                    break failed(QUIET.to_string(), false);
                }
            }
            http::Next::Event(event) => {
                heard = Instant::now();
                let before = got.text.len();
                if let Err(message) = reader.event(&event, &mut got) {
                    break failed(message, false);
                }
                // Text that arrives after a stop is not wanted (D-026).
                if stop.pulled() {
                    break Ending::Stopped;
                }
                if got.text.len() > before {
                    on_text(&got.text[before..], &got.usage);
                }
                if got.end.is_some() {
                    break got.end.take().unwrap_or(Ending::Finished);
                }
            }
            http::Next::Alive | http::Next::Waited => {
                if quiet_too_long(heard) {
                    break failed(QUIET.to_string(), false);
                }
            }
            http::Next::End => {
                reader.at_end(&mut got);
                break match got.end.take() {
                    Some(ending) => ending,
                    None => failed("the connection closed before the answer ended".to_string(), false),
                };
            }
            http::Next::Failed(_) if stop.pulled() => break Ending::Stopped,
            http::Next::Failed(message) => break failed(message, false),
        }
    };
    // Dropping the stream closes the connection, if the vendor has not.
    drop(stream);
    stop.let_go();
    // Only a finished turn is said back: one cut short is not whole.
    let finished = ending == Ending::Finished;
    Answer {
        text: got.text,
        usage: got.usage,
        ending,
        sent: true,
        tools: Vec::new(),
        calls: if finished { got.calls } else { Vec::new() },
        turn: if finished { got.turn } else { Json::Null },
    }
}

/// Ask the vendor what it says of `model`: its limits, and its prices where
/// it gives them. Costs nothing, and sends no story text. (MODEL-004)
pub fn about(model: &Model, key: Option<&Key>, wait: Duration) -> Result<About, String> {
    let Some(format) = model.wire.format() else {
        return Ok(About::default());
    };
    let Some(request) = format.about(model, key) else {
        return Ok(About::default());
    };
    let agent = http::agent(wait, model.is_local());
    let reply = http::fetch(&agent, &request, model)?;
    format.read_about(model, &reply)
}

/// Start an agent program and open a conversation with it, then leave:
/// what it says of itself, if it starts, speaks the protocol and is signed
/// in. Sends no story text and asks nothing of the vendor's model.
pub fn about_program(model: &Model, wait: Duration) -> Result<String, String> {
    agent::about(model, wait)
}

/// `text` with every character a URL path cannot hold as it is written as
/// `%XX`, for a model's id in a path.
pub(crate) fn in_path(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A number from a reply, if it is one.
pub(crate) fn number(value: &Json) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(url: &str) -> Model {
        Model {
            name: "local".to_string(),
            wire: Wire::Compatible,
            id: "llama".to_string(),
            url: url.to_string(),
            command: String::new(),
            vendor: "Ollama".to_string(),
            key: KeySource::None,
            prices: None,
            context: None,
            max_output: None,
            tools: None,
            said: About::default(),
        }
    }

    #[test]
    fn a_model_on_this_machine_is_free_and_one_elsewhere_is_unknown() {
        assert_eq!(
            model("http://localhost:11434/v1").price(),
            Some((Prices::FREE, Source::Local))
        );
        assert_eq!(
            model("http://127.0.0.1:8080").price(),
            Some((Prices::FREE, Source::Local))
        );
        assert_eq!(model("https://openrouter.ai/api/v1").price(), None);
    }

    #[test]
    fn the_cache_saves_what_it_reads_at_less_than_the_full_price() {
        let prices = Prices {
            input: 4_000_000,
            output: 20_000_000,
            cache_read: 200_000,
            cache_write: 5_000_000,
        };
        let usage = Usage {
            input: 10_000,
            output: 1_000,
            cache_read: 8_000,
            cache_write: 0,
        };
        // 2,000 tokens at $4, 8,000 at $0.20 and 1,000 at $20 a million.
        assert_eq!(usage.cost(&prices), 8_000 + 1_600 + 20_000);
        assert_eq!(usage.saved(&prices), 40_000 + 20_000 - 29_600);
    }

    #[test]
    fn a_models_id_is_made_safe_for_a_path() {
        assert_eq!(in_path("gemini-4-neon"), "gemini-4-neon");
        assert_eq!(in_path("a/b c"), "a%2Fb%20c");
    }
}
