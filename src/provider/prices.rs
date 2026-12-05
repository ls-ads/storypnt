//! What models cost: the author's own figures where given, else a table
//! storypnt carries, dated, and marked as an estimate wherever it is used.
//! (MODEL-004)
//!
//! Vendors do not say their prices when asked (OpenRouter is the one that
//! does), so the table is what an estimate rests on until the author sets
//! a price in `providers.ini`. Every figure is in millionths of a dollar
//! per million tokens, so a price of $4 a million is 4,000,000, and the
//! cost of one token in millionths of a dollar is the price in dollars.

/// When the table below was read from the vendors' pages.
pub const TABLE_DATE: &str = "2026-12-04";

/// Prices per million tokens, in millionths of a dollar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prices {
    pub input: u64,
    pub output: u64,
    /// Input read back from the vendor's prompt cache.
    pub cache_read: u64,
    /// Input written to the cache, where that costs more than plain input.
    pub cache_write: u64,
}

impl Prices {
    pub const FREE: Prices = Prices {
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
    };
}

/// Where a price came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Set by the author in `providers.ini`.
    Author,
    /// Said by the vendor when asked.
    Vendor,
    /// storypnt's table: an estimate, as of `TABLE_DATE`.
    Table,
    /// A model on this machine: nothing to pay.
    Local,
    /// A vendor's agent program, on the author's subscription: paid for
    /// already, and counted against the plan's own limits, not in money.
    Subscription,
}

impl Source {
    /// Words to put beside a price.
    pub fn described(self) -> String {
        match self {
            Source::Author => "at the price in providers.ini".to_string(),
            Source::Vendor => "at the vendor's price".to_string(),
            Source::Table => format!("at list prices of {TABLE_DATE}, an estimate"),
            Source::Local => "free: it runs on this machine".to_string(),
            Source::Subscription => "on your subscription, which counts it against its own limits".to_string(),
        }
    }
}

/// One model the table knows: its id, prices in dollars a million tokens
/// (input, output, cache read, cache write), its context and the most it
/// may write in one answer.
struct Listed {
    id: &'static str,
    dollars: [f64; 4],
    context: u64,
    max_output: u64,
}

const fn entry(id: &'static str, dollars: [f64; 4], context: u64, max_output: u64) -> Listed {
    Listed {
        id,
        dollars,
        context,
        max_output,
    }
}

const M: u64 = 1_000_000;
const K128: u64 = 128_000;

/// The table, from the vendors' own pages and models.dev, as of
/// `TABLE_DATE`. A cache write that costs nothing extra is the input
/// price. Where a vendor charges more for long prompts, the table has the
/// price for prompts as long as a brief is.
const TABLE: &[Listed] = &[
    // Anthropic. Cache writes are the five-minute kind.
    entry("claude-fable-5-2", [8.0, 40.0, 0.20, 10.0], M, K128),
    entry("claude-mythos-5-2", [8.0, 40.0, 0.20, 10.0], M, K128),
    entry("claude-fable-5-1", [10.0, 50.0, 0.25, 12.5], M, K128),
    entry("claude-mythos-5-1", [10.0, 50.0, 0.25, 12.5], M, K128),
    entry("claude-fable-5", [10.0, 50.0, 1.0, 12.5], M, K128),
    entry("claude-opus-5-5", [4.0, 20.0, 0.20, 5.0], M, K128),
    entry("claude-opus-5", [5.0, 25.0, 0.50, 6.25], M, K128),
    entry("claude-opus-4-8", [5.0, 25.0, 0.50, 6.25], M, K128),
    entry("claude-sonnet-5-5", [2.0, 10.0, 0.10, 2.5], M, K128),
    entry("claude-sonnet-5", [2.0, 10.0, 0.20, 2.5], M, K128),
    entry("claude-haiku-5-5", [0.10, 0.50, 0.01, 0.125], M, K128),
    // OpenAI; a prompt longer than 272,000 tokens is charged more.
    entry("gpt-6.2-astra", [8.0, 40.0, 0.40, 8.0], 1_050_000, K128),
    entry("gpt-6.2-sol", [2.0, 10.0, 0.10, 2.0], 1_050_000, K128),
    entry("gpt-6.1-terra", [1.0, 5.0, 0.05, 1.0], 1_050_000, K128),
    entry("gpt-6-luna", [0.10, 0.50, 0.01, 0.10], 1_050_000, K128),
    // Google. Gemini 3.8 Flash doubles on 1 January 2027.
    entry("gemini-4-neon", [3.0, 15.0, 0.15, 3.0], 1_048_576, 65_536),
    entry("gemini-4-carbon", [4.0, 20.0, 0.40, 4.0], 1_048_576, 32_768),
    entry("gemini-4-hydrogen", [1.50, 7.50, 0.15, 1.50], 1_048_576, 65_536),
    entry("gemini-3.8-flash", [0.75, 3.75, 0.075, 0.75], 1_048_576, 65_536),
    entry("gemini-3.5-flash-lite", [0.30, 2.50, 0.03, 0.30], 1_048_576, 65_536),
    // Others, over Chat Completions. DeepSeek's are its busier hours.
    entry("grok-4.7", [2.0, 6.0, 0.50, 2.0], 500_000, K128),
    entry("grok-4.3", [1.25, 2.50, 0.30, 1.25], M, K128),
    entry("deepseek-v4-pro", [1.32, 3.96, 0.012, 1.32], M, 384_000),
    entry("deepseek-flash", [0.30, 1.20, 0.006, 0.30], M, 384_000),
    entry("mistral-large-4", [0.70, 2.10, 0.07, 0.70], 1_048_576, 262_144),
    entry("kimi-k3.1-pro", [2.0, 10.0, 0.20, 2.0], 262_144, K128),
    entry("glm-5.4", [1.40, 4.40, 0.14, 1.40], 200_000, 131_072),
    entry("minimax-m4", [0.80, 3.10, 0.08, 0.80], M, K128),
    entry("qwen4-max", [1.50, 4.50, 0.15, 1.50], M, K128),
];

/// What the table says a model costs, if it knows it.
pub fn listed_prices(id: &str) -> Option<Prices> {
    find(id).map(|listed| {
        let [input, output, cache_read, cache_write] = listed.dollars.map(per_million);
        Prices {
            input,
            output,
            cache_read,
            cache_write,
        }
    })
}

/// The table's context and output limits for a model, if it knows them.
pub fn listed_limits(id: &str) -> Option<(u64, u64)> {
    find(id).map(|listed| (listed.context, listed.max_output))
}

pub(super) use listed_prices as listed;

/// The model in the table with the model's id, which may carry a date
/// (`claude-haiku-5-5-20261101`), a tag (`model:latest`) or a router's
/// prefix (`anthropic/claude-opus-5.5`). Only a date or a tag may follow
/// the table's id: `claude-opus-5-9` is a model the table does not know,
/// not `claude-opus-5` with something after it.
fn find(id: &str) -> Option<&'static Listed> {
    let id = id.rsplit('/').next().unwrap_or(id);
    let id = plain(id);
    TABLE.iter().find(|listed| {
        let key = plain(listed.id);
        id.strip_prefix(&key).is_some_and(|rest| {
            let dated = rest
                .strip_prefix('-')
                .is_some_and(|date| date.chars().take(4).filter(char::is_ascii_digit).count() == 4);
            rest.is_empty() || rest.starts_with([':', '@']) || dated || rest == "-latest"
        })
    })
}

/// An id with dots and case set aside: `GPT-6.2-Sol` is `gpt-6-2-sol`.
fn plain(id: &str) -> String {
    id.to_lowercase().replace('.', "-")
}

/// Dollars a million tokens, as millionths of a dollar a million.
fn per_million(dollars: f64) -> u64 {
    (dollars * 1_000_000.0).round() as u64
}

/// Dollars as typed, `4` or `0.20`, as millionths of a dollar. `None`
/// for anything that is not a plain amount.
pub fn read_dollars(text: &str) -> Option<u64> {
    let text = text.trim().trim_start_matches('$');
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && part.is_empty() || part.len() > 6 {
        return None;
    }
    let digits = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    if !digits(whole) || !digits(part) {
        return None;
    }
    let whole: u64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let part: u64 = format!("{part:0<6}").parse().ok()?;
    whole.checked_mul(1_000_000)?.checked_add(part)
}

/// What `tokens` cost at `price` a million, in millionths of a dollar,
/// rounded up: an estimate that errs, errs high.
pub fn cost(tokens: u64, price: u64) -> u64 {
    let micros = u128::from(tokens) * u128::from(price);
    u64::try_from(micros.div_ceil(1_000_000)).unwrap_or(u64::MAX)
}

/// An amount of money, in millionths of a dollar, as a person reads it:
/// `$12.34`, `$0.12`, below a cent `$0.004`, and below a tenth of a cent
/// exactly, `$0.0001`, so that a limit that small is shown as it is.
pub fn money(micros: u64) -> String {
    if micros == 0 {
        return "$0".to_string();
    }
    if micros >= 10_000 {
        let cents = (micros + 5_000) / 10_000;
        return format!("${}.{:02}", thousands(cents / 100), cents % 100);
    }
    if micros >= 1_000 {
        let thousandths = micros.div_ceil(1_000);
        return format!("$0.{thousandths:03}");
    }
    let part = format!("{micros:06}");
    format!("$0.{}", part.trim_end_matches('0'))
}

/// A price a million tokens, as a person reads it: `$4`, `$0.20`.
pub fn per_million_shown(micros: u64) -> String {
    let dollars = micros / 1_000_000;
    let rest = micros % 1_000_000;
    if rest == 0 {
        return format!("${dollars}");
    }
    let mut part = format!("{rest:06}");
    while part.ends_with('0') && part.len() > 2 {
        part.pop();
    }
    format!("${dollars}.{part}")
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_found_by_its_id_dated_or_routed() {
        assert_eq!(listed_prices("claude-opus-5-5").map(|p| p.input), Some(4_000_000));
        assert_eq!(listed_prices("claude-opus-5").map(|p| p.input), Some(5_000_000));
        assert_eq!(
            listed_prices("claude-haiku-5-5-20261101").map(|p| p.output),
            Some(500_000)
        );
        assert_eq!(
            listed_prices("anthropic/claude-sonnet-5.5").map(|p| p.cache_read),
            Some(100_000)
        );
        assert_eq!(listed_prices("GPT-6.2-Sol").map(|p| p.output), Some(10_000_000));
        assert_eq!(listed_prices("claude-opus-5-9"), None);
        assert_eq!(listed_prices("llama3.3"), None);
    }

    #[test]
    fn money_is_shown_as_a_person_reads_it() {
        assert_eq!(money(0), "$0");
        assert_eq!(money(4_350_000), "$4.35");
        assert_eq!(money(1_234_567_890), "$1,234.57");
        assert_eq!(money(120_000), "$0.12");
        assert_eq!(money(3_500), "$0.004");
        assert_eq!(money(1_001), "$0.002");
        assert_eq!(money(100), "$0.0001");
        assert_eq!(money(1), "$0.000001");
        assert_eq!(per_million_shown(4_000_000), "$4");
        assert_eq!(per_million_shown(200_000), "$0.20");
        assert_eq!(per_million_shown(125_000), "$0.125");
    }

    #[test]
    fn dollars_are_read_as_typed() {
        assert_eq!(read_dollars("4"), Some(4_000_000));
        assert_eq!(read_dollars("$0.20"), Some(200_000));
        assert_eq!(read_dollars(".5"), Some(500_000));
        assert_eq!(read_dollars("1.2345678"), None);
        assert_eq!(read_dollars("four"), None);
        assert_eq!(read_dollars(""), None);
    }

    #[test]
    fn a_cost_rounds_up() {
        assert_eq!(cost(1_000, 4_000_000), 4_000);
        assert_eq!(cost(1, 100_000), 1);
        assert_eq!(cost(0, 4_000_000), 0);
    }
}
