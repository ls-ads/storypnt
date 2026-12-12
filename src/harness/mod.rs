//! The built-in harness: models storypnt calls itself to write the book.
//! (GEN-001, GEN-004, GEN-005, GEN-007, GEN-013, SAFE-003, SAFE-004)
//!
//! A run is planned first: the scenes it covers in reading order, what
//! each is to have done to it (drafted, seamed, revised or kept), by which
//! model, and what that is expected to take and cost. The author sees the
//! plan and says yes before anything is sent. Then the worker goes through
//! it step by step, on a thread of its own, keeping each step's end as it
//! comes, so a run that is stopped, or a storypnt that is killed, carries
//! on from where it was.
//!
//! A model here is sent a brief and sends back prose, or is sent prose
//! and sends back what it read in it: it is given no tools of any kind,
//! so it can reach nothing but the text it writes. (GEN-009) The one
//! exception is a talk, where the author talks the story over with a
//! model, and it is given the story tools an agent has over MCP, under
//! the same policy, and no others. (GEN-008)
//!
//! - `plan`: what a run covers, and the plan the author confirms.
//! - `estimate`: tokens and money, worked out before anything is sent.
//! - `hold`: one storypnt at work on a run at a time.
//! - `reading`: a model reading a draft, for what it established and
//!   against the scene's limits and the story's records.
//! - `revise`: asking for only the passages to change, and making them.
//! - `talk`: the author talking with a model in the Run view.
//! - `tasks`: the named tasks, and a task made ready for the caller's model.
//! - `vendors`: what vendors say of their models' prices, asked first.
//! - `work`: the worker.
//! - `words`: a plan in words, as the faces show it.

mod asked;
mod estimate;
mod hold;
mod inconsistencies;
mod plan;
mod premise;
mod reading;
mod revise;
pub mod talk;
pub mod tasks;
mod vendors;
mod words;
mod work;

pub use asked::{Asked, dollars, plan_asked, plan_json};
pub use estimate::{CACHE_MIN, SCENE_WORDS};
pub use hold::held_elsewhere;
pub use plan::{
    Action, Passed, Plan, Scope, Step, any_content_level, default_limit, plan, plan_compare, plan_resume, routed,
    routed_all, routed_in, scope_named, scope_of, unfinished, unfinished_run, unrouted_by,
};
pub use vendors::{any_to_ask, ask_vendors, with_what_vendors_said};
pub use words::{begun, counted, step_line, summary};
pub use work::{Batches, Report, start, work, work_with};
