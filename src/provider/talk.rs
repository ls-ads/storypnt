//! A conversation with a model that may ask for tools: what has been said,
//! the tools it may ask for, and what they gave back. (GEN-008)
//!
//! What the model said goes back to it exactly as its vendor sent it, in
//! that vendor's own form: thinking and the signatures on it included,
//! which some vendors check against everything said before it. So a talk
//! only ever grows. Nothing said is changed or taken out, and neither are
//! the instructions or the tools, or the vendor would no longer accept the
//! model's own earlier thinking. It also means a talk is with one model
//! from its first word to its last.

use serde_json::Value as Json;

/// A tool the model may ask for.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    /// What it does, for the model to read.
    pub description: String,
    /// What it takes, as a JSON Schema.
    pub schema: Json,
}

/// The model asking for a tool.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    /// The vendor's name for this request, which the answer must carry;
    /// empty where the vendor gives none.
    pub id: String,
    pub name: String,
    /// What it asked the tool for: an object, or `Null` when what the
    /// model wrote was not JSON.
    pub arguments: Json,
}

/// What a tool gave back.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolResult {
    /// The `id` of the call it answers.
    pub id: String,
    pub name: String,
    pub text: String,
    /// Whether the tool failed, and `text` says why.
    pub failed: bool,
}

/// One turn of a talk.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// The author's words.
    Author(String),
    /// The model's turn, as its vendor sent it, to be sent back unchanged.
    Model(Json),
    /// What the tools the model asked for gave back, in the order asked.
    Results(Vec<ToolResult>),
}

/// A talk, ready to send.
#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    /// What the model is told before anything is said: the same from the
    /// first call of a talk to the last.
    pub system: String,
    pub said: Vec<Said>,
    /// The same from the first call to the last, too.
    pub tools: Vec<Tool>,
    /// The most one answer may run to, in tokens, thinking included.
    pub max_output: u64,
}

/// A tool's arguments as the model wrote them: nothing at all is no
/// arguments, and anything but JSON is `Null`.
pub(crate) fn arguments(written: &str) -> Json {
    match written.trim() {
        "" => Json::Object(Default::default()),
        text => serde_json::from_str(text).unwrap_or(Json::Null),
    }
}
