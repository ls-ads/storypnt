//! storypnt: a story-writing harness for the terminal.
//!
//! A story is kept as data (its characters, places, events and the plot that
//! orders them), and a model writes the draft from that data. storypnt is the
//! program in between: it looks after the data, calls the model, and leaves
//! the prose where the writer's own editor can open it.
//!
//! Layout, from the outside in:
//!
//! - `cli` — reads the command line.
//! - `config`, `config_cli` — the models the author sets up in
//!   `providers.ini`, and `storypnt config`, which looks after them.
//! - `run_cli` — `storypnt run` and `storypnt plan`: a model run with no
//!   terminal view, and the plan for one.
//! - `status_cli` — `storypnt status` and `storypnt settings`: the story
//!   at a glance from local state, and its own settings.
//! - `install` — `storypnt install`: how to register `storypnt mcp` with
//!   an agent harness.
//! - `tui` — the terminal view. A face: it shows a story and turns keys into
//!   calls on `tools`. It never touches the story file itself.
//! - `mcp` — `storypnt mcp`, the face an agent the author runs talks to. It
//!   holds a `policy::Agent` and nothing else.
//! - `harness` — model runs storypnt makes itself: planned and priced
//!   first, then worked through step by step on a thread of their own,
//!   through `tools` like any face.
//! - `toolbox` — the tools an agent is given, over MCP or as the model
//!   the author talks to in the Run view: their list, and running one
//!   through a `policy::Agent`.
//! - `policy` — what agents may do, and the only way they reach a story:
//!   their changes wait for the author unless the author lets them write
//!   directly, and the author's own prose stays current.
//! - `workcopy` — the manuscript as plain files beside the story, for the
//!   author's own editor, kept in step with it both ways.
//! - `tools` — everything that can be done to a story, in one place. Every
//!   change goes through here and is committed together with its record in
//!   the history.
//! - `world` — the story as it stands, read in one go: what the faces show.
//! - `compile` — the brief for a scene: what a writer is told, built from
//!   the story. Pure, and the same story always gives the same brief.
//! - `check` — what a draft or the plan gets wrong against the story,
//!   found by plain rules and only reported. Pure.
//! - `plot` — the order of events, fortune lines, how things stand after
//!   any event and who knows what, worked out from a `World`. Pure.
//! - `content` — content levels and the ceilings that hold them. Pure.
//! - `diff` — what differs between two versions of prose, word by word.
//!   Pure.
//! - `dump` — a whole story as one plain text file, and the reading of it
//!   back: the format of `storypnt dump` and `storypnt load`. Pure.
//! - `export` — the book as Markdown, plain text, HTML, an ebook or a
//!   manuscript to submit, from a draft. Pure.
//! - `bible` — the world as notes to read: `export --format bible`. Pure.
//! - `manuscript` — a manuscript already written, read into parts,
//!   chapters and scenes and brought into a story: `storypnt import`.
//! - `inflate` — DEFLATE read back, for a zip a word processor wrote.
//!   Pure.
//! - `authorship` — who wrote the words of each scene and of the book,
//!   counted from the versions kept. Pure.
//! - `find` — one search through every name, value and scene's prose, and
//!   the matching `/` shares with it. Pure.
//! - `language` — the language a story is written in, read from its
//!   spelling, for the exports and the checks alike. Pure.
//! - `names` — the names storypnt gives files, from cleaned titles.
//! - `shape` — a story's kinds and fields in words an agent or a model
//!   can write values to. Pure.
//! - `prose` — prose as it is kept: plain text with a small part of
//!   Markdown, read into paragraphs, quotes, verse and scene breaks. Pure.
//! - `beats` — beat templates: common shapes of a plot as placeholder
//!   events for a new story or arc to begin with. Pure.
//! - `targets` — word targets: the author's, and the shares of a parent's
//!   for a level with none. Pure.
//! - `values` — what each type of field can hold, and reading what a person
//!   typed. Pure.
//! - `history` — the tree of changes: undo, redo and every branch.
//! - `saving` — whether a write is going on, and for how long, so a view
//!   can say it is saving when one is slow.
//! - `model` — the shapes a story is made of: kinds, fields, values.
//! - `store` — the story file, a SQLite database. The only module that
//!   speaks SQL.
//! - `folders` — where storypnt keeps what is not in a story.
//! - `lsp` — the language server, a face of the author's on the working
//!   copy, in any editor that speaks the protocol.
//! - `send` — requests from another program to a running terminal view,
//!   passed through a private folder, never the network.
//! - `host` — every program storypnt starts on the person's machine, and
//!   the fence that keeps a test's from the person's own.
//! - `os_folder` — the person's own folder as the operating system gives
//!   it, the only place an agent's allowance is read from.
//! - `zip`, `dates` — a zip of files stored as they are, for EPUB and
//!   DOCX, any zip read back, and the calendar date of a moment. Pure.
//! - `provider` — calling a model, in the four wire formats nearly every
//!   vendor speaks: the one module that reaches the network.
//!
//! The rule that keeps this honest: a face calls `tools` and reads what it
//! gives back (a `World` and the plain data in `model` and `plot`), and
//! never reaches the store. `tests/layers.rs` fails if one reaches past.

/// What `storypnt --version` says: the version, and for a release build
/// the commit and the day it was built from, which the release workflow
/// gives the compiler, so two alpha builds can be told apart.
pub fn version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    match (option_env!("STORYPNT_BUILD_COMMIT"), option_env!("STORYPNT_BUILD_DATE")) {
        (Some(commit), Some(date)) => format!("{version} ({commit} {date})"),
        _ => version.to_string(),
    }
}

pub mod allow_cli;
pub mod authorship;
pub mod beats;
pub mod bible;
pub mod check;
pub mod cli;
pub mod compile;
pub mod config;
pub mod config_cli;
pub mod content;
pub mod dates;
pub mod diff;
pub mod dump;
pub mod export;
pub mod find;
pub mod folders;
pub mod harness;
pub mod history;
pub mod host;
pub mod inflate;
pub mod install;
pub mod language;
pub mod lsp;
pub mod manuscript;
pub mod mcp;
pub mod model;
pub mod names;
pub mod os_folder;
pub mod plot;
pub mod policy;
pub mod prose;
pub mod provider;
pub mod run_cli;
pub mod saving;
pub mod send;
pub mod shape;
pub mod status_cli;
pub mod store;
pub mod targets;
pub mod tool_cli;
pub mod toolbox;
pub mod tools;
pub mod tui;
pub mod values;
pub mod workcopy;
pub mod world;
pub mod zip;
