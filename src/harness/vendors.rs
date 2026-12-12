//! What vendors say of their own models, asked before a run is planned, so
//! that a plan and a run's limits rest on a vendor's own price where it
//! gives one rather than on storypnt's dated table. (MODEL-004)
//!
//! Of the four wire formats only Chat Completions has vendors that say
//! their prices (OpenRouter does), and they say them to anyone: no key is
//! sent, so a key a command gives is not asked for just to make a plan,
//! and nothing of the story goes.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::config::Configured;
use crate::provider::{self, Wire};

/// The longest a plan waits for the vendors, all of them together.
const ASKING: Duration = Duration::from_secs(10);

/// Whether a vendor would be asked of any of `models`: a hosted model whose
/// price the author has not set, on a vendor that says its prices.
pub fn any_to_ask(models: &[Configured]) -> bool {
    models.iter().any(|configured| to_ask(&configured.model))
}

fn to_ask(model: &provider::Model) -> bool {
    model.prices.is_none() && model.wire == Wire::Compatible && !model.is_local()
}

/// Ask the vendor of each model whose price the author has not set what it
/// says of the model, and keep that on the model. A vendor that does not
/// answer in time, or will not say, leaves the model as it was.
pub fn ask_vendors(models: &mut [Configured]) {
    let (told, answers) = mpsc::channel();
    let mut asked = 0;
    for (n, configured) in models.iter().enumerate() {
        let model = &configured.model;
        if !to_ask(model) {
            continue;
        }
        // Each on a thread of its own, so a plan waits for the slowest
        // vendor at most, and one that never answers is left behind.
        let (model, told) = (model.clone(), told.clone());
        let spawned = thread::Builder::new()
            .name(format!("asking {}", model.name))
            .spawn(move || {
                let _ = told.send((n, provider::about(&model, None, ASKING)));
            });
        if spawned.is_ok() {
            asked += 1;
        }
    }
    let until = Instant::now() + ASKING;
    for _ in 0..asked {
        let Some(left) = until.checked_duration_since(Instant::now()) else {
            break;
        };
        let Ok((n, said)) = answers.recv_timeout(left) else {
            break;
        };
        if let Ok(said) = said {
            models[n].model.said = said;
        }
    }
}

/// `models` with what the vendors said of the same models in `asked`: for a
/// face that asks once and reads `providers.ini` afresh for each plan.
pub fn with_what_vendors_said(mut models: Vec<Configured>, asked: &[Configured]) -> Vec<Configured> {
    for configured in &mut models {
        let model = &mut configured.model;
        let same = asked
            .iter()
            .map(|asked| &asked.model)
            .find(|asked| asked.wire == model.wire && asked.id == model.id && asked.url == model.url);
        if let Some(same) = same {
            model.said = same.said.clone();
        }
    }
    models
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config;
    use crate::provider::{About, prices::Prices};

    #[test]
    fn what_a_vendor_said_goes_to_the_same_model_read_again() {
        let ini = "[router]\napi = compatible\nmodel = acme/novelist-9\nurl = https://openrouter.ai/api/v1\n\n\
                   [other]\napi = compatible\nmodel = acme/poet-2\nurl = https://openrouter.ai/api/v1\n";
        let mut asked = config::models(&config::parse(ini)).unwrap();
        let prices = Prices {
            input: 2_000_000,
            output: 10_000_000,
            cache_read: 2_000_000,
            cache_write: 2_000_000,
        };
        asked[0].model.said = About {
            prices: Some(prices),
            ..About::default()
        };
        let read_again = with_what_vendors_said(config::models(&config::parse(ini)).unwrap(), &asked);
        assert_eq!(read_again[0].model.said.prices, Some(prices));
        assert_eq!(read_again[1].model.said, About::default());
    }
}
