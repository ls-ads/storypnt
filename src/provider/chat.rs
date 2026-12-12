//! Chat Completions: the format most vendors speak besides the big three,
//! from Mistral, xAI and DeepSeek to OpenRouter, and the servers that run a
//! model on your own machine, such as Ollama, LM Studio and llama.cpp.
//!
//! The stable part of the brief is the system message and the scene's own
//! part the user's. Vendors that cache do it by the start of the request,
//! so every call starts with the same text.
//!
//! In a talk, the model's turn is said back as the assistant message it
//! sent, its requests for tools included, and each tool's answer as a
//! message of its own.

use serde_json::{Value as Json, json};

use super::talk::arguments;
use super::{About, Ask, Ending, Format, Got, Key, Model, Prices, Reader, Request, Said, Sse, Talk, ToolCall, number};

pub(super) struct Chat;

/// Whether an assistant turn has neither words nor tools asked for.
fn is_empty_turn(turn: &Json) -> bool {
    let no_words = turn.get("content").and_then(Json::as_str).is_none_or(str::is_empty);
    let no_calls = turn
        .get("tool_calls")
        .and_then(Json::as_array)
        .is_none_or(Vec::is_empty);
    no_words && no_calls
}

fn headers(key: Option<&Key>) -> Vec<(&'static str, String)> {
    key.map(|key| vec![("authorization", format!("Bearer {}", key.reveal()))])
        .unwrap_or_default()
}

impl Format for Chat {
    fn ask(&self, model: &Model, key: Option<&Key>, ask: &Ask) -> Request {
        let body = json!({
            "model": model.id,
            "stream": true,
            "stream_options": {"include_usage": true},
            "max_tokens": ask.max_output,
            "messages": [
                {"role": "system", "content": ask.stable},
                {"role": "user", "content": ask.varying},
            ],
        });
        Request {
            url: format!("{}/chat/completions", model.url),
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
                    "function": {"name": tool.name, "description": tool.description, "parameters": tool.schema},
                })
            })
            .collect();
        let mut messages = vec![json!({"role": "system", "content": talk.system})];
        for said in &talk.said {
            match said {
                Said::Author(text) => messages.push(json!({"role": "user", "content": text})),
                // An answer with no words and no tools asked for is left
                // out, as the other formats leave it: an assistant message
                // needs one or the other, and a vendor that checks refuses
                // the call, and every later call of the talk with it.
                Said::Model(turn) if turn.is_object() && !is_empty_turn(turn) => messages.push(turn.clone()),
                Said::Model(_) => {}
                Said::Results(results) => {
                    for result in results {
                        messages.push(json!({"role": "tool", "tool_call_id": result.id, "content": result.text}));
                    }
                }
            }
        }
        let body = json!({
            "model": model.id,
            "stream": true,
            "stream_options": {"include_usage": true},
            "max_tokens": talk.max_output,
            "messages": messages,
            "tools": tools,
        });
        Request {
            url: format!("{}/chat/completions", model.url),
            headers: headers(key),
            body: Some(body),
        }
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(Answer::default())
    }

    /// The list of models: every vendor that speaks the format has one,
    /// and OpenRouter's gives limits and prices too.
    fn about(&self, model: &Model, key: Option<&Key>) -> Option<Request> {
        Some(Request {
            url: format!("{}/models", model.url),
            headers: headers(key),
            body: None,
        })
    }

    fn read_about(&self, model: &Model, reply: &Json) -> Result<About, String> {
        let listed = reply
            .get("data")
            .and_then(Json::as_array)
            .and_then(|models| {
                // Ollama lists a model with its tag, `llama3.3:latest`, and
                // answers to the name without it.
                let latest = format!("{}:latest", model.id);
                models.iter().find(|entry| {
                    let id = entry.get("id").and_then(Json::as_str);
                    id == Some(model.id.as_str()) || id == Some(latest.as_str())
                })
            })
            .ok_or_else(|| format!("{} lists no model \"{}\"", model.vendor, model.id))?;
        let price = |name: &str| {
            listed
                .pointer(&format!("/pricing/{name}"))
                .and_then(|value| value.as_f64().or_else(|| value.as_str()?.parse().ok()))
                // Dollars a token, as millionths of a dollar a million.
                .map(|dollars| (dollars * 1e12).round() as u64)
        };
        let prices = match (price("prompt"), price("completion")) {
            (Some(input), Some(output)) => Some(Prices {
                input,
                output,
                cache_read: price("input_cache_read").unwrap_or(input),
                cache_write: price("input_cache_write").unwrap_or(input),
            }),
            _ => None,
        };
        let tools = listed
            .get("supported_parameters")
            .and_then(Json::as_array)
            .map(|supported| supported.iter().any(|name| name == "tools"));
        Ok(About {
            context: listed.get("context_length").and_then(number),
            max_output: listed.pointer("/top_provider/max_completion_tokens").and_then(number),
            prices,
            tools,
        })
    }
}

#[derive(Default)]
struct Answer {
    /// How the vendor said the text ended, kept until the stream ends,
    /// since the counts come after it.
    finish: Option<Ending>,
    refusal: String,
    /// The tools asked for, each as its pieces arrive, by its index.
    asking: Vec<Asking>,
}

/// A request for a tool, as its pieces arrive.
#[derive(Default)]
struct Asking {
    id: String,
    name: String,
    /// Its arguments, as JSON written a piece at a time.
    arguments: String,
}

impl Reader for Answer {
    fn event(&mut self, event: &Sse, got: &mut Got) -> Result<(), String> {
        if event.data.trim() == "[DONE]" {
            self.whole(got);
            got.end = Some(self.ending());
            return Ok(());
        }
        let Ok(data) = serde_json::from_str::<Json>(&event.data) else {
            return Ok(());
        };
        if let Some(error) = data.get("error") {
            let message = error
                .get("message")
                .and_then(Json::as_str)
                .or_else(|| error.as_str())
                .unwrap_or("an error");
            return Err(format!("the vendor stopped the answer: {message}"));
        }
        if let Some(choice) = data.pointer("/choices/0") {
            if let Some(text) = choice.pointer("/delta/content").and_then(Json::as_str) {
                got.text.push_str(text);
            }
            if let Some(refusal) = choice.pointer("/delta/refusal").and_then(Json::as_str) {
                self.refusal.push_str(refusal);
            }
            let pieces = choice.pointer("/delta/tool_calls").and_then(Json::as_array);
            for (at, piece) in pieces.into_iter().flatten().enumerate() {
                let index = piece
                    .get("index")
                    .and_then(Json::as_u64)
                    .map_or(at, |index| index as usize);
                if self.asking.len() <= index {
                    self.asking.resize_with(index + 1, Asking::default);
                }
                let asking = &mut self.asking[index];
                if let Some(id) = piece.get("id").and_then(Json::as_str).filter(|id| !id.is_empty()) {
                    asking.id = id.to_string();
                }
                // A name comes whole, though some servers send it again
                // with every piece.
                if let Some(name) = piece.pointer("/function/name").and_then(Json::as_str)
                    && name != asking.name
                {
                    asking.name.push_str(name);
                }
                if let Some(written) = piece.pointer("/function/arguments").and_then(Json::as_str) {
                    asking.arguments.push_str(written);
                }
            }
            match choice.get("finish_reason").and_then(Json::as_str) {
                Some("length") => self.finish = Some(Ending::CutOff),
                Some("content_filter") => {
                    self.finish = Some(Ending::Refused("the vendor's content filter stopped it".to_string()));
                }
                Some(_) => self.finish = Some(Ending::Finished),
                None => {}
            }
        }
        if let Some(usage) = data.get("usage").filter(|usage| usage.is_object()) {
            got.usage.input = usage.get("prompt_tokens").and_then(number).unwrap_or(0);
            got.usage.output = usage.get("completion_tokens").and_then(number).unwrap_or(0);
            // OpenAI's way of saying what the cache held, and DeepSeek's.
            got.usage.cache_read = usage
                .pointer("/prompt_tokens_details/cached_tokens")
                .or_else(|| usage.get("prompt_cache_hit_tokens"))
                .and_then(number)
                .unwrap_or(0);
        }
        Ok(())
    }

    /// Some servers close the stream without `[DONE]`: the answer has ended
    /// all the same if they said how.
    fn at_end(&mut self, got: &mut Got) {
        if got.end.is_none() && self.finish.is_some() {
            self.whole(got);
            got.end = Some(self.ending());
        }
    }
}

impl Answer {
    /// The answer has ended: the tools it asked for, and the turn as it is
    /// said back.
    fn whole(&mut self, got: &mut Got) {
        let asked: Vec<&Asking> = self.asking.iter().filter(|asking| !asking.name.is_empty()).collect();
        got.calls = asked
            .iter()
            .map(|asking| ToolCall {
                id: asking.id.clone(),
                name: asking.name.clone(),
                arguments: arguments(&asking.arguments),
            })
            .collect();
        let content = match got.text.is_empty() {
            true => Json::Null,
            false => Json::String(got.text.clone()),
        };
        let mut turn = json!({"role": "assistant", "content": content});
        if !asked.is_empty() {
            let calls: Vec<Json> = asked
                .iter()
                .map(|asking| {
                    // A tool asked for with nothing is said back with an
                    // empty object, which every server reads.
                    let written = match asking.arguments.trim() {
                        "" => "{}",
                        written => written,
                    };
                    json!({
                        "id": asking.id,
                        "type": "function",
                        "function": {"name": asking.name, "arguments": written},
                    })
                })
                .collect();
            turn["tool_calls"] = Json::Array(calls);
        }
        got.turn = turn;
    }

    fn ending(&mut self) -> Ending {
        match (self.refusal.trim(), self.finish.take()) {
            ("", Some(finish)) => finish,
            ("", None) => Ending::Finished,
            (refusal, _) => Ending::Refused(refusal.to_string()),
        }
    }
}
