//! OpenAI's Responses API.
//!
//! The stable part of the brief is the instructions and the scene's own
//! part the input, so every call starts with the same text, which is what
//! OpenAI's cache keeps without being asked. Nothing is stored at OpenAI
//! (`store: false`).
//!
//! In a talk, the model's turn is said back as the items of output it
//! sent, and the tools' answers as `function_call_output` items. Since
//! nothing is stored, its reasoning comes back sealed
//! (`reasoning.encrypted_content`), to be handed back with the rest.

use serde_json::{Value as Json, json};

use super::talk::arguments;
use super::{About, Ask, Ending, Format, Got, Key, Model, Reader, Request, Said, Sse, Talk, ToolCall, in_path, number};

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

    fn talk(&self, model: &Model, key: Option<&Key>, talk: &Talk) -> Request {
        let tools: Vec<Json> = talk
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.schema,
                    "strict": false,
                })
            })
            .collect();
        let mut input: Vec<Json> = Vec::new();
        for said in &talk.said {
            match said {
                Said::Author(text) => input.push(json!({"role": "user", "content": text})),
                Said::Model(turn) => input.extend(turn.as_array().into_iter().flatten().cloned()),
                Said::Results(results) => {
                    for result in results {
                        input
                            .push(json!({"type": "function_call_output", "call_id": result.id, "output": result.text}));
                    }
                }
            }
        }
        let body = json!({
            "model": model.id,
            "stream": true,
            "store": false,
            "include": ["reasoning.encrypted_content"],
            "instructions": talk.system,
            "input": input,
            "tools": tools,
            "max_output_tokens": talk.max_output,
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
    /// The items of output, each once it is whole.
    items: Vec<Json>,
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
            "response.output_item.done" => {
                if let Some(item) = data.get("item") {
                    self.take(item, got);
                }
            }
            "response.completed" => {
                read_usage(&data, got);
                // A server that sends no item on its own still lists them
                // all in the finished response.
                if self.items.is_empty() {
                    for item in data
                        .pointer("/response/output")
                        .and_then(Json::as_array)
                        .into_iter()
                        .flatten()
                    {
                        self.take(item, got);
                    }
                }
                got.turn = Json::Array(self.items.clone());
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

impl Answer {
    /// Keep one whole item of output, and the tool it asks for, if any.
    fn take(&mut self, item: &Json, got: &mut Got) {
        if item["type"] == "function_call" {
            got.calls.push(ToolCall {
                id: item["call_id"].as_str().unwrap_or_default().to_string(),
                name: item["name"].as_str().unwrap_or_default().to_string(),
                arguments: arguments(item["arguments"].as_str().unwrap_or_default()),
            });
        }
        self.items.push(item.clone());
    }
}

/// The counts in the finished response. OpenAI's input count includes
/// what was read from the cache, as storypnt's does.
pub(super) fn read_usage(data: &Json, got: &mut Got) {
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
