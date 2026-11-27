// Standard API rates from https://developers.openai.com/api/docs/pricing and the
// corresponding model cards. Each rate is in USD per million tokens.
pub(super) const PRICE_VERSION: &str = "openai-standard-2026-11-27";
const LONG_CONTEXT_INPUT_THRESHOLD: i64 = 272_000;

pub(super) struct Quote {
    pub(super) usd: f64,
    pub(super) complete: bool,
}

pub(super) fn quote(
    model: &str,
    input: i64,
    cached: i64,
    write: i64,
    output: i64,
    ttl: Option<&str>,
) -> Option<Quote> {
    let (input_rate, cached_rate, output_rate) = match model {
        "gpt-6.2-astra" => (8.0, 0.4, 40.0),
        "gpt-6.2-sol" | "gpt-6.1-sol" => (2.0, 0.1, 10.0),
        "gpt-6.1-terra" => (1.0, 0.05, 5.0),
        "gpt-6-astra" => (10.0, 1.0, 50.0),
        "gpt-6-luna" => (0.1, 0.01, 0.5),
        _ => return None,
    };

    // Writes and reads use their own rates within the total input.
    let uncached = input.checked_sub(cached)?.checked_sub(write)?;
    if uncached < 0 || cached < 0 || write < 0 || output < 0 {
        return None;
    }

    let (input_multiplier, output_multiplier) = if input > LONG_CONTEXT_INPUT_THRESHOLD {
        (2.0, 1.5)
    } else {
        (1.0, 1.0)
    };
    let write_rate = match ttl {
        Some("30m") => Some(1.25 * input_rate),
        Some("12h") => Some(2.5 * input_rate),
        _ => None,
    };
    let input_cost = uncached as f64 * input_rate
        + cached as f64 * cached_rate
        + write as f64 * write_rate.unwrap_or_default();
    let output_cost = output as f64 * output_rate;
    Some(Quote {
        usd: (input_cost * input_multiplier + output_cost * output_multiplier) / 1_000_000.0,
        complete: write == 0 || write_rate.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_context_rate_uses_total_input_and_applies_to_the_full_request() {
        let short = quote("gpt-6.2-sol", 272_000, 270_000, 0, 1_000, None).unwrap();
        assert!(short.complete);
        assert!((short.usd - 0.041).abs() < 1e-12);

        let long = quote("gpt-6.2-sol", 272_001, 270_000, 0, 1_000, None).unwrap();
        assert!(long.complete);
        assert!((long.usd - 0.077004).abs() < 1e-12);
    }

    #[test]
    fn write_rates_replace_the_uncached_rate_and_require_a_known_lifetime() {
        let half_hour = quote("gpt-6.1-terra", 12_000, 4_000, 7_000, 100, Some("30m")).unwrap();
        let twelve_hours = quote("gpt-6.1-terra", 12_000, 4_000, 7_000, 100, Some("12h")).unwrap();
        let unknown = quote("gpt-6.1-terra", 12_000, 4_000, 7_000, 100, None).unwrap();
        assert!(half_hour.complete);
        assert!(twelve_hours.complete);
        assert!(!unknown.complete);
        assert!((half_hour.usd - 0.01045).abs() < 1e-12);
        assert!((twelve_hours.usd - 0.0192).abs() < 1e-12);
        assert!((unknown.usd - 0.0017).abs() < 1e-12);
    }

    #[test]
    fn unknown_models_and_invalid_counters_have_no_price() {
        assert!(quote("gpt-6.2-sol-fast", 100, 0, 0, 10, None).is_none());
        assert!(quote("gpt-6.2-sol", 10, 9, 2, 10, Some("30m")).is_none());
    }
}
