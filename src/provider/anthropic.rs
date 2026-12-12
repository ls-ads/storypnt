//! Anthropic's Messages API.
//!
//! The stable part of the brief goes in the system prompt, marked for the
//! prompt cache; the scene's own part is the one message. The answer's
//! thinking, where the model thinks, is not text and is passed over, but
//! it is counted in the output, as it is billed.
//!
//! In a talk, the model's turns are said back as the content blocks it
//! sent, its thinking and the signatures on it included, and the tools'
//! answers as `tool_result` blocks. The end of what has been said is
//! marked for the cache too, so each call reads the talk so far from it.

use serde_json::{Value as Json, json};

use super::talk::arguments;
use super::{About, Ask, Ending, Format, Got, Key, Model, Reader, Request, Said, Sse, Talk, ToolCall, in_path, number};

/// The version of the API these requests are written for.
const VERSION: &str = "2026-10-21";

pub(super) struct Anthropic;

impl Anthropic {
    pub(super) fn headers(key: Option<&Key>) -> Vec<(&'static str, String)> {
        let mut headers = vec![("anthropic-version", VERSION.to_string())];
        if let Some(key) = key {
            headers.push(("x-api-key", key.reveal().to_string()));
        }
        headers
    }
}

impl Format for Anthropic {
    fn ask(&self, model: &Model, key: Option<&Key>, ask: &Ask) -> Request {
        let body = json!({
            "model": model.id,
            "max_tokens": ask.max_output,
            "stream": true,
            "system": [{
                "type": "text",
                "text": ask.stable,
                "cache_control": {"type": "ephemeral"},
            }],
            "messages": [{"role": "user", "content": ask.varying}],
        });
        Request {
            url: format!("{}/v1/messages", model.url),
            headers: Anthropic::headers(key),
            body: Some(body),
        }
    }

    fn talk(&self, model: &Model, key: Option<&Key>, talk: &Talk) -> Request {
        let tools: Vec<Json> = talk
            .tools
            .iter()
            .map(|tool| json!({"name": tool.name, "description": tool.description, "input_schema": tool.schema}))
            .collect();
        let mut messages: Vec<Json> = Vec::new();
        for said in &talk.said {
            match said {
                Said::Author(text) => from_author(&mut messages, json!({"type": "text", "text": text})),
                // A turn with nothing in it is not one Anthropic takes back.
                Said::Model(turn) if turn.as_array().is_some_and(|blocks| !blocks.is_empty()) => {
                    messages.push(json!({"role": "assistant", "content": turn}));
                }
                Said::Model(_) => {}
                Said::Results(results) => {
                    for result in results {
                        let answered = json!({
                            "type": "tool_result",
                            "tool_use_id": result.id,
                            "content": result.text,
                            "is_error": result.failed,
                        });
                        from_author(&mut messages, answered);
                    }
                }
            }
        }
        // Everything said so far begins the next call too: marking where it
        // ends lets that call read it from the cache.
        if let Some(last) = messages
            .last_mut()
            .and_then(|message| message["content"].as_array_mut())
            .and_then(|content| content.last_mut())
        {
            last["cache_control"] = json!({"type": "ephemeral"});
        }
        let body = json!({
            "model": model.id,
            "max_tokens": talk.max_output,
            "stream": true,
            "system": [{
                "type": "text",
                "text": talk.system,
                "cache_control": {"type": "ephemeral"},
            }],
            "tools": tools,
            "messages": messages,
        });
        Request {
            url: format!("{}/v1/messages", model.url),
            headers: Anthropic::headers(key),
            body: Some(body),
        }
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(Answer::default())
    }

    fn about(&self, model: &Model, key: Option<&Key>) -> Option<Request> {
        Some(Request {
            url: format!("{}/v1/models/{}", model.url, in_path(&model.id)),
            headers: Anthropic::headers(key),
            body: None,
        })
    }

    fn read_about(&self, _model: &Model, reply: &Json) -> Result<About, String> {
        Ok(About {
            context: reply.get("max_input_tokens").and_then(number),
            max_output: reply.get("max_tokens").and_then(number),
            prices: None,
            tools: None,
        })
    }
}

/// Add `block` to the author's side of the talk: to the last message, when
/// it is on that side already, since Anthropic wants the sides to take
/// turns.
fn from_author(messages: &mut Vec<Json>, block: Json) {
    if let Some(last) = messages.last_mut().filter(|message| message["role"] == "user")
        && let Some(content) = last["content"].as_array_mut()
    {
        content.push(block);
        return;
    }
    messages.push(json!({"role": "user", "content": [block]}));
}

/// One answer as its events arrive.
#[derive(Default)]
struct Answer {
    /// Why the model stopped, once `message_delta` has said.
    stop_reason: Option<String>,
    /// The vendor's explanation of a refusal, where it gives one.
    explained: Option<String>,
    /// The answer's content blocks, in order, as they arrive.
    blocks: Vec<Block>,
}

/// One content block as it arrives: text, thinking, or a request for a
/// tool.
#[derive(Default)]
struct Block {
    /// As `content_block_start` gave it.
    start: Json,
    /// What its deltas have added: its text, its thinking, or the JSON of
    /// a tool's input, in pieces.
    added: String,
    /// The signature on thinking, which comes last.
    signature: Option<String>,
}

impl Block {
    /// The block whole, as it is said back.
    fn whole(&self) -> Json {
        let mut block = self.start.clone();
        let grown = |field: &str| format!("{}{}", self.start[field].as_str().unwrap_or_default(), self.added);
        match self.start["type"].as_str() {
            Some("text") => block["text"] = Json::String(grown("text")),
            Some("thinking") => {
                block["thinking"] = Json::String(grown("thinking"));
                if let Some(signature) = &self.signature {
                    block["signature"] = Json::String(signature.clone());
                }
            }
            Some("tool_use") => {
                // Anthropic takes back only an object as a tool's input.
                block["input"] = match arguments(&self.added) {
                    Json::Object(input) => Json::Object(input),
                    _ => json!({}),
                };
            }
            _ => {}
        }
        block
    }
}

impl Reader for Answer {
    fn event(&mut self, event: &Sse, got: &mut Got) -> Result<(), String> {
        let Ok(data) = serde_json::from_str::<Json>(&event.data) else {
            return Ok(());
        };
        let kind = data.get("type").and_then(Json::as_str).unwrap_or_default();
        let index = data.get("index").and_then(Json::as_u64).unwrap_or(0) as usize;
        match kind {
            "message_start" => {
                if let Some(usage) = data.pointer("/message/usage") {
                    read_usage(usage, got);
                }
            }
            "content_block_start" => {
                if self.blocks.len() <= index {
                    self.blocks.resize_with(index + 1, Block::default);
                }
                self.blocks[index].start = data.get("content_block").cloned().unwrap_or(Json::Null);
            }
            "content_block_delta" => {
                let delta = data.get("delta").cloned().unwrap_or(Json::Null);
                let piece = |name: &str| delta.get(name).and_then(Json::as_str).unwrap_or_default();
                let block = self.blocks.get_mut(index);
                match delta.get("type").and_then(Json::as_str) {
                    Some("text_delta") => {
                        got.text.push_str(piece("text"));
                        if let Some(block) = block {
                            block.added.push_str(piece("text"));
                        }
                    }
                    Some("thinking_delta") => {
                        if let Some(block) = block {
                            block.added.push_str(piece("thinking"));
                        }
                    }
                    Some("input_json_delta") => {
                        if let Some(block) = block {
                            block.added.push_str(piece("partial_json"));
                        }
                    }
                    Some("signature_delta") => {
                        if let Some(block) = block {
                            block.signature = Some(piece("signature").to_string());
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                if let Some(block) = self.blocks.get(index)
                    && block.start["type"] == "tool_use"
                {
                    got.calls.push(ToolCall {
                        id: block.start["id"].as_str().unwrap_or_default().to_string(),
                        name: block.start["name"].as_str().unwrap_or_default().to_string(),
                        arguments: arguments(&block.added),
                    });
                }
            }
            "message_delta" => {
                if let Some(reason) = data.pointer("/delta/stop_reason").and_then(Json::as_str) {
                    self.stop_reason = Some(reason.to_string());
                }
                self.explained = data
                    .pointer("/delta/stop_details/explanation")
                    .and_then(Json::as_str)
                    .map(str::to_string)
                    .or(self.explained.take());
                if let Some(usage) = data.get("usage") {
                    read_usage(usage, got);
                }
            }
            "message_stop" => {
                got.turn = Json::Array(self.blocks.iter().map(Block::whole).collect());
                got.end = Some(self.ending());
            }
            "error" => {
                let message = data
                    .pointer("/error/message")
                    .and_then(Json::as_str)
                    .unwrap_or("an error");
                return Err(format!("Anthropic stopped the answer: {message}"));
            }
            _ => {}
        }
        Ok(())
    }
}

impl Answer {
    fn ending(&mut self) -> Ending {
        match self.stop_reason.as_deref() {
            Some("max_tokens" | "model_context_window_exceeded") => Ending::CutOff,
            Some("refusal") => Ending::Refused(
                self.explained
                    .take()
                    .unwrap_or_else(|| "the model declined to write it".to_string()),
            ),
            _ => Ending::Finished,
        }
    }
}

/// The counts in a `usage` object. Anthropic counts plain input apart from
/// input read from or written to the cache; storypnt's `input` is all of it.
/// Each count is the total so far, so a later one replaces an earlier.
pub(super) fn read_usage(usage: &Json, got: &mut Got) {
    let count = |name: &str| usage.get(name).and_then(number);
    if let Some(output) = count("output_tokens") {
        got.usage.output = output;
    }
    if let Some(read) = count("cache_read_input_tokens") {
        got.usage.cache_read = read;
    }
    if let Some(written) = count("cache_creation_input_tokens") {
        got.usage.cache_write = written;
    }
    if let Some(plain) = count("input_tokens") {
        got.usage.input = plain + got.usage.cache_read + got.usage.cache_write;
    }
}
