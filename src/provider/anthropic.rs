//! Anthropic's Messages API.
//!
//! The stable part of the brief goes in the system prompt, marked for the
//! prompt cache; the scene's own part is the one message. The answer's
//! thinking, where the model thinks, is not text and is passed over, but
//! it is counted in the output, as it is billed.

use serde_json::{Value as Json, json};

use super::{About, Ask, Ending, Format, Got, Key, Model, Reader, Request, Sse, in_path, number};

/// The version of the API these requests are written for.
const VERSION: &str = "2026-10-21";

pub(super) struct Anthropic;

impl Anthropic {
    fn headers(key: Option<&Key>) -> Vec<(&'static str, String)> {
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
        })
    }
}

/// One answer as its events arrive.
#[derive(Default)]
struct Answer {
    /// Why the model stopped, once `message_delta` has said.
    stop_reason: Option<String>,
    /// The vendor's explanation of a refusal, where it gives one.
    explained: Option<String>,
}

impl Reader for Answer {
    fn event(&mut self, event: &Sse, got: &mut Got) -> Result<(), String> {
        let Ok(data) = serde_json::from_str::<Json>(&event.data) else {
            return Ok(());
        };
        let kind = data.get("type").and_then(Json::as_str).unwrap_or_default();
        match kind {
            "message_start" => {
                if let Some(usage) = data.pointer("/message/usage") {
                    read_usage(usage, got);
                }
            }
            "content_block_delta" => {
                if data.pointer("/delta/type").and_then(Json::as_str) == Some("text_delta")
                    && let Some(text) = data.pointer("/delta/text").and_then(Json::as_str)
                {
                    got.text.push_str(text);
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
            "message_stop" => got.end = Some(self.ending()),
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
fn read_usage(usage: &Json, got: &mut Got) {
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
