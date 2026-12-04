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
//! - `tui` — the terminal view. A face: it shows a story and turns keys into
//!   calls on `tools`. It never touches the story file itself.
//! - `tools` — everything that can be done to a story, in one place. Every
//!   change goes through here and is committed together with its entry in
//!   the change log.
//! - `history` — undo and redo, by walking that log.
//! - `model` — the shapes a story is made of: kinds, fields, values.
//! - `store` — the story file, a SQLite database. The only module that
//!   speaks SQL.
//!
//! The rule that keeps this honest: a face calls `tools` and nothing below
//! it. `tests/layers.rs` fails if one reaches past.

pub mod cli;
pub mod history;
pub mod model;
pub mod store;
pub mod tools;
pub mod tui;
