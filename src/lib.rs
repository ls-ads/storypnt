//! storypnt: a story-writing harness for the terminal.
//!
//! A story is kept as data (its characters, places, events and the plot that
//! orders them), and a model writes the draft from that data. storypnt is the
//! program that keeps the data, runs the model and hands the prose to the
//! writer's own editor.
//!
//! Layout so far:
//!
//! - `cli` — reads the command line.
//!
//! Everything else arrives with the first milestone.

pub mod cli;
