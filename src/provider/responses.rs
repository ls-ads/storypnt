//! OpenAI's Responses API.
//!
//! The stable part of the brief is the instructions and the scene's own
//! part the input, so every call starts with the same text, which is what
//! OpenAI's cache keeps without being asked. Nothing is stored at OpenAI
//! (`store: false`).

use serde_json::{Value as Json, json};

use super::{About, Ask, Ending, Format, Got, Key, Model, Reader, Request, Sse, in_path, number};

pub(super) struct Responses;

fn headers(key: Option<&Key>) -> Vec<(&'static str, String)> {
    key.map(|key| vec![("authorization", format!("Bearer {}", key.reveal()))])
        .unwrap_or_default()
}

impl Format for Responses {
    fn ask(&self, model: &Model, key: Option<&Key>, ask: &Ask) -> Request {
        let body = json!({
            "model": model.id,
            "stream": true,
            "store": false,
            "instructions": ask.stable,
            "input": ask.varying,
            "max_output_tokens": ask.max_output,
        });
        Request {
            url: format!("{}/responses", model.url),
            headers: headers(key),
            body: Some(body),
        }
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(Answer::default())
    }

    fn about(&self, model: &Model, key: Option<&Key>) -> Option<Request> {
        Some(Request {
            url: format!("{}/models/{}", model.url, in_path(&model.id)),
            headers: headers(key),
            body: None,
        })
    }

    /// OpenAI says only that the model exists, not its limits.
    fn read_about(&self, _model: &Model, _reply: &Json) -> Result<About, String> {
        Ok(About::default())
    }
}

#[derive(Default)]
struct Answer {
    /// What the model said instead of writing, if it refused.
    refusal: String,
}

impl Reader for Answer {
    fn event(&mut self, event: &Sse, got: &mut Got) -> Result<(), String> {
        let Ok(data) = serde_json::from_str::<Json>(&event.data) else {
            return Ok(());
        };
        let kind = data.get("type").and_then(Json::as_str).unwrap_or_default();
        let text = |name: &str| data.get(name).and_then(Json::as_str).unwrap_or_default();
        match kind {
            "response.output_text.delta" => got.text.push_str(text("delta")),
            "response.refusal.delta" => self.refusal.push_str(text("delta")),
            "response.completed" => {
                read_usage(&data, got);
                got.end = Some(match self.refusal.trim() {
                    "" => Ending::Finished,
                    refusal => Ending::Refused(refusal.to_string()),
                });
            }
            "response.incomplete" => {
                read_usage(&data, got);
                let reason = data
                    .pointer("/response/incomplete_details/reason")
                    .and_then(Json::as_str)
                    .unwrap_or_default();
                got.end = Some(match reason {
                    "content_filter" => Ending::Refused("OpenAI's content filter stopped it".to_string()),
                    _ => Ending::CutOff,
                });
            }
            "response.failed" => {
                let message = data
                    .pointer("/response/error/message")
                    .and_then(Json::as_str)
                    .unwrap_or("the answer failed");
                return Err(format!("OpenAI stopped the answer: {message}"));
            }
            "error" => {
                let message = data
                    .get("message")
                    .or_else(|| data.pointer("/error/message"))
                    .and_then(Json::as_str)
                    .unwrap_or("an error");
                return Err(format!("OpenAI stopped the answer: {message}"));
            }
            _ => {}
        }
        Ok(())
    }
}

/// The counts in the finished response. OpenAI's input count includes
/// what was read from the cache, as storypnt's does.
fn read_usage(data: &Json, got: &mut Got) {
    let Some(usage) = data.pointer("/response/usage") else {
        return;
    };
    got.usage.input = usage.get("input_tokens").and_then(number).unwrap_or(0);
    got.usage.output = usage.get("output_tokens").and_then(number).unwrap_or(0);
    got.usage.cache_read = usage
        .pointer("/input_tokens_details/cached_tokens")
        .and_then(number)
        .unwrap_or(0);
}
