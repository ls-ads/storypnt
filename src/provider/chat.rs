//! Chat Completions: the format most vendors speak besides the big three,
//! from Mistral, xAI and DeepSeek to OpenRouter, and the servers that run a
//! model on your own machine, such as Ollama, LM Studio and llama.cpp.
//!
//! The stable part of the brief is the system message and the scene's own
//! part the user's. Vendors that cache do it by the start of the request,
//! so every call starts with the same text.

use serde_json::{Value as Json, json};

use super::{About, Ask, Ending, Format, Got, Key, Model, Prices, Reader, Request, Sse, number};

pub(super) struct Chat;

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
        Ok(About {
            context: listed.get("context_length").and_then(number),
            max_output: listed.pointer("/top_provider/max_completion_tokens").and_then(number),
            prices,
        })
    }
}

#[derive(Default)]
struct Answer {
    /// How the vendor said the text ended, kept until the stream ends,
    /// since the counts come after it.
    finish: Option<Ending>,
    refusal: String,
}

impl Reader for Answer {
    fn event(&mut self, event: &Sse, got: &mut Got) -> Result<(), String> {
        if event.data.trim() == "[DONE]" {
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
            got.end = Some(self.ending());
        }
    }
}

impl Answer {
    fn ending(&mut self) -> Ending {
        match (self.refusal.trim(), self.finish.take()) {
            ("", Some(finish)) => finish,
            ("", None) => Ending::Finished,
            (refusal, _) => Ending::Refused(refusal.to_string()),
        }
    }
}
