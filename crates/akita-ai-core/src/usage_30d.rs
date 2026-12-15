//! 30-day token usage aggregation, pricing, and JSONL session log parsing.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Token and cost usage record for a single day and provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyUsage {
    pub date: NaiveDate,
    pub provider: String,
    pub input_tokens: u64,
    pub cache_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
}

impl DailyUsage {
    /// Total tokens across input, cache, and output.
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.cache_tokens)
            .saturating_add(self.output_tokens)
    }
}

/// Per-million-token pricing in USD.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ModelPricing {
    pub input_per_mtok: f64,
    pub cache_per_mtok: f64,
    pub output_per_mtok: f64,
}

impl Default for ModelPricing {
    fn default() -> Self {
        Self {
            input_per_mtok: 3.0,
            cache_per_mtok: 0.30,
            output_per_mtok: 15.0,
        }
    }
}

impl ModelPricing {
    /// Returns configurable default pricing estimates for common model families.
    pub fn for_model(model: &str) -> Self {
        let lower = model.trim().to_ascii_lowercase();
        if lower.contains("opus") {
            Self {
                input_per_mtok: 15.0,
                cache_per_mtok: 1.50,
                output_per_mtok: 75.0,
            }
        } else if lower.contains("haiku") {
            Self {
                input_per_mtok: 0.80,
                cache_per_mtok: 0.08,
                output_per_mtok: 4.0,
            }
        } else if lower.contains("flash") {
            Self {
                input_per_mtok: 0.15,
                cache_per_mtok: 0.0375,
                output_per_mtok: 0.60,
            }
        } else if lower.contains("gemini") {
            Self {
                input_per_mtok: 1.25,
                cache_per_mtok: 0.31,
                output_per_mtok: 10.0,
            }
        } else if lower.contains("gpt-5") || lower.contains("codex") || lower.contains("o3") {
            Self {
                input_per_mtok: 2.0,
                cache_per_mtok: 0.50,
                output_per_mtok: 8.0,
            }
        } else {
            Self::default()
        }
    }

    /// Computes USD cost from token counts.
    pub fn compute_cost(&self, input_tokens: u64, cache_tokens: u64, output_tokens: u64) -> f64 {
        const MTOK: f64 = 1_000_000.0;
        (input_tokens as f64 / MTOK) * self.input_per_mtok
            + (cache_tokens as f64 / MTOK) * self.cache_per_mtok
            + (output_tokens as f64 / MTOK) * self.output_per_mtok
    }
}

/// Per-provider usage totals within a single day.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProviderDayUsage {
    pub input_tokens: u64,
    pub cache_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub cost_usd: f64,
}

/// Single day bucket with stacked per-provider breakdown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyBucket {
    pub date: NaiveDate,
    pub by_provider: BTreeMap<String, ProviderDayUsage>,
    pub total_tokens: u64,
    pub total_cost_usd: f64,
}

/// 30-day contiguous daily usage series with zero-filled gaps.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Usage30DaySeries {
    pub days: Vec<DailyBucket>,
    pub total_tokens: u64,
    pub total_cost_usd: f64,
}

impl Usage30DaySeries {
    /// Builds a 30-day series ending on `end_date` (inclusive), filling missing days with `0`.
    pub fn from_records(records: &[DailyUsage], end_date: NaiveDate) -> Self {
        let start_date = end_date - Duration::days(29);
        let mut days = Vec::with_capacity(30);
        for offset in 0..30 {
            days.push(DailyBucket {
                date: start_date + Duration::days(offset),
                by_provider: BTreeMap::new(),
                total_tokens: 0,
                total_cost_usd: 0.0,
            });
        }

        let mut total_tokens = 0_u64;
        let mut total_cost_usd = 0.0_f64;

        for rec in records {
            if rec.date < start_date || rec.date > end_date {
                continue;
            }
            let idx = (rec.date - start_date).num_days() as usize;
            let bucket = &mut days[idx];
            let rec_tokens = rec.total_tokens();

            let entry = bucket.by_provider.entry(rec.provider.clone()).or_default();
            entry.input_tokens = entry.input_tokens.saturating_add(rec.input_tokens);
            entry.cache_tokens = entry.cache_tokens.saturating_add(rec.cache_tokens);
            entry.output_tokens = entry.output_tokens.saturating_add(rec.output_tokens);
            entry.total_tokens = entry.total_tokens.saturating_add(rec_tokens);
            entry.cost_usd += rec.cost_usd;

            bucket.total_tokens = bucket.total_tokens.saturating_add(rec_tokens);
            bucket.total_cost_usd += rec.cost_usd;

            total_tokens = total_tokens.saturating_add(rec_tokens);
            total_cost_usd += rec.cost_usd;
        }

        Self {
            days,
            total_tokens,
            total_cost_usd,
        }
    }
}

/// Parses local CLI agent session JSONL logs into [`DailyUsage`] records.
///
/// Malformed lines, empty lines, or entries without valid timestamps/tokens are
/// skipped without panicking.
pub fn parse_session_jsonl(
    jsonl: &str,
    default_provider: &str,
    pricing: Option<&ModelPricing>,
) -> Vec<DailyUsage> {
    let mut out = Vec::new();
    for line in jsonl.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(record) = parse_jsonl_entry(&val, default_provider, pricing) {
            out.push(record);
        }
    }
    out
}

fn parse_jsonl_entry(
    val: &Value,
    default_provider: &str,
    pricing: Option<&ModelPricing>,
) -> Option<DailyUsage> {
    let date = extract_date(val)?;
    let usage = find_usage_object(val)?;

    let input_tokens = extract_u64(usage, &["input_tokens", "prompt_tokens", "input"]).unwrap_or(0);
    let cache_read = extract_u64(
        usage,
        &[
            "cache_read_input_tokens",
            "cached_input_tokens",
            "cached_tokens",
            "cache_tokens",
        ],
    )
    .unwrap_or(0);
    let cache_create = extract_u64(usage, &["cache_creation_input_tokens"]).unwrap_or(0);
    let cache_tokens = cache_read.saturating_add(cache_create);
    let output_tokens =
        extract_u64(usage, &["output_tokens", "completion_tokens", "output"]).unwrap_or(0);

    if input_tokens == 0 && cache_tokens == 0 && output_tokens == 0 {
        return None;
    }

    let model = val
        .get("model")
        .or_else(|| val.get("message").and_then(|m| m.get("model")))
        .and_then(Value::as_str)
        .unwrap_or("");

    let provider = val
        .get("provider")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_provider)
        .to_owned();

    let cost_usd = val
        .get("cost_usd")
        .or_else(|| val.get("cost"))
        .or_else(|| usage.get("cost_usd"))
        .and_then(Value::as_f64)
        .unwrap_or_else(|| {
            let p = pricing
                .copied()
                .unwrap_or_else(|| ModelPricing::for_model(model));
            p.compute_cost(input_tokens, cache_tokens, output_tokens)
        });

    Some(DailyUsage {
        date,
        provider,
        input_tokens,
        cache_tokens,
        output_tokens,
        cost_usd,
    })
}

fn find_usage_object(val: &Value) -> Option<&Value> {
    val.get("usage")
        .or_else(|| val.get("message").and_then(|m| m.get("usage")))
        .or_else(|| val.get("token_usage"))
        .or_else(|| {
            val.get("payload")
                .and_then(|p| p.get("info"))
                .and_then(|i| {
                    i.get("last_token_usage")
                        .or_else(|| i.get("total_token_usage"))
                })
        })
        .filter(|v| v.is_object())
}

fn extract_u64(obj: &Value, keys: &[&str]) -> Option<u64> {
    for key in keys {
        if let Some(v) = obj.get(*key).and_then(Value::as_u64) {
            return Some(v);
        }
    }
    None
}

fn extract_date(val: &Value) -> Option<NaiveDate> {
    let candidates = [
        val.get("timestamp"),
        val.get("ts"),
        val.get("created_at"),
        val.get("date"),
        val.get("message").and_then(|m| m.get("timestamp")),
    ];
    for cand in candidates.into_iter().flatten() {
        match cand {
            Value::String(s) => {
                if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
                    return Some(dt.with_timezone(&Utc).date_naive());
                }
                if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
                    return Some(d);
                }
            }
            Value::Number(n) => {
                if let Some(raw) = n.as_i64() {
                    let dt = if raw >= 1_000_000_000_000 {
                        DateTime::from_timestamp_millis(raw)
                    } else {
                        DateTime::from_timestamp(raw, 0)
                    };
                    if let Some(dt) = dt {
                        return Some(dt.date_naive());
                    }
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_fills_30_days_and_stacks_by_provider() {
        let end = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        let d1 = NaiveDate::from_ymd_opt(2026, 6, 15).unwrap();
        let d_out_of_range = NaiveDate::from_ymd_opt(2026, 5, 1).unwrap();

        let records = vec![
            DailyUsage {
                date: d1,
                provider: "Claude".to_owned(),
                input_tokens: 1_000,
                cache_tokens: 500,
                output_tokens: 200,
                cost_usd: 0.05,
            },
            DailyUsage {
                date: d1,
                provider: "Codex".to_owned(),
                input_tokens: 2_000,
                cache_tokens: 0,
                output_tokens: 300,
                cost_usd: 0.03,
            },
            DailyUsage {
                date: d_out_of_range,
                provider: "Claude".to_owned(),
                input_tokens: 999,
                cache_tokens: 0,
                output_tokens: 0,
                cost_usd: 1.0,
            },
        ];

        let series = Usage30DaySeries::from_records(&records, end);
        assert_eq!(series.days.len(), 30);
        assert_eq!(
            series.days[0].date,
            NaiveDate::from_ymd_opt(2026, 6, 1).unwrap()
        );
        assert_eq!(series.days[29].date, end);
        assert_eq!(series.total_tokens, 4_000);
        assert!((series.total_cost_usd - 0.08).abs() < 1e-9);

        let june15 = &series.days[14];
        assert_eq!(june15.by_provider.len(), 2);
        assert_eq!(june15.by_provider["Claude"].total_tokens, 1_700);
        assert_eq!(june15.by_provider["Codex"].total_tokens, 2_300);
        assert_eq!(series.days[0].total_tokens, 0);
    }

    #[test]
    fn parse_session_jsonl_handles_malformed_and_varied_lines() {
        let jsonl = r#"
not valid json at all
{"type": "ping"}
{"timestamp": "2026-06-20T14:22:00Z", "model": "claude-sonnet-4", "usage": {"input_tokens": 1000, "cache_read_input_tokens": 2000, "output_tokens": 500}}
{"ts": 1781965320, "provider": "Codex", "message": {"usage": {"prompt_tokens": 400, "completion_tokens": 100}}, "cost_usd": 0.012}
"#;
        let records = parse_session_jsonl(jsonl, "Claude", None);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].provider, "Claude");
        assert_eq!(records[0].input_tokens, 1000);
        assert_eq!(records[0].cache_tokens, 2000);
        assert_eq!(records[0].output_tokens, 500);
        assert!(records[0].cost_usd > 0.0);

        assert_eq!(records[1].provider, "Codex");
        assert_eq!(records[1].input_tokens, 400);
        assert_eq!(records[1].output_tokens, 100);
        assert!((records[1].cost_usd - 0.012).abs() < 1e-9);
    }
}
