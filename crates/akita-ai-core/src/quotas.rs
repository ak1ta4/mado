//! AI quota pace calculation and provider usage JSON parsers.

use akita_core::state::{ProviderQuota, QuotaWindow};
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Severity level for quota consumption pace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PaceSeverity {
    #[default]
    Normal,
    Warning,
    Critical,
}

/// Expected vs. actual quota pace for a single rate-limit window (`arch.gimeno.dev` style).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct QuotaPace {
    pub expected_percent: f32,
    pub actual_percent: f32,
    pub delta_percent: f32,
    pub severity: PaceSeverity,
}

impl QuotaPace {
    /// Computes the expected linear pace marker and severity for a quota window.
    pub fn compute(
        used_percent: f32,
        window_seconds: u64,
        resets_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Self {
        let actual_percent = if used_percent.is_finite() {
            used_percent.clamp(0.0, 100.0)
        } else {
            0.0
        };

        let expected_percent = if window_seconds == 0 {
            if now >= resets_at { 100.0 } else { 0.0 }
        } else {
            let secs = i64::try_from(window_seconds).unwrap_or(i64::MAX);
            let window_start = resets_at - TimeDelta::seconds(secs);
            let elapsed = (now - window_start).num_seconds().clamp(0, secs);
            ((elapsed as f64 / secs as f64) * 100.0) as f32
        };

        let delta_percent = actual_percent - expected_percent;
        let severity = if actual_percent > 90.0 {
            PaceSeverity::Critical
        } else if actual_percent > 70.0 {
            PaceSeverity::Warning
        } else {
            PaceSeverity::Normal
        };

        Self {
            expected_percent,
            actual_percent,
            delta_percent,
            severity,
        }
    }
}

/// Infers standard window duration in seconds from a human-readable window label.
pub fn infer_window_seconds(label: &str) -> Option<u64> {
    let lower = label.trim().to_ascii_lowercase();
    if lower.contains("5h") || lower.contains("5-hour") || lower.contains("session") {
        Some(18_000)
    } else if lower.contains("7d") || lower.contains("7-day") || lower.contains("weekly") {
        Some(604_800)
    } else if lower.contains("1d") || lower.contains("24h") || lower.contains("daily") {
        Some(86_400)
    } else {
        None
    }
}

/// Errors produced when parsing provider quota JSON payloads.
#[derive(Debug, Error)]
pub enum QuotaParseError {
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported or empty quota payload for {0}")]
    UnsupportedShape(&'static str),
}

/// Returns a compact status-bar label showing remaining `%` of the most restrictive window.
pub fn compact_bar_label(quota: &ProviderQuota) -> String {
    let Some(most_used) = quota
        .windows
        .iter()
        .max_by(|a, b| a.used_percent.total_cmp(&b.used_percent))
    else {
        return "--".to_owned();
    };
    let remaining = (100.0 - most_used.used_percent).clamp(0.0, 100.0);
    format!("{remaining:.0}%")
}

/// Parses `agy usage --json` output into a [`ProviderQuota`].
///
/// Handles both JSON arrays of model/window buckets and JSON objects with
/// `buckets`, `models`, `windows`, `quotas`, or keyed window maps.
pub fn parse_antigravity_usage(json: &str) -> Result<ProviderQuota, QuotaParseError> {
    let value: Value = serde_json::from_str(json)?;
    let mut windows = Vec::new();

    match &value {
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                if let Some(w) = parse_window_value(item, Some(&format!("bucket-{}", idx + 1))) {
                    windows.push(w);
                }
            }
        }
        Value::Object(map) => {
            let mut extracted = false;
            // Official `agy usage --json` envelope: `{ command: { data: { groups: [{ name, buckets: [{ window, id, remaining_fraction, reset_time }] }] } } }`
            if let Some(groups) = value
                .pointer("/command/data/groups")
                .and_then(Value::as_array)
            {
                let gem = groups
                    .iter()
                    .find(|g| {
                        g.get("name")
                            .and_then(Value::as_str)
                            .is_some_and(|n| n.to_ascii_lowercase().starts_with("gemini"))
                    })
                    .or_else(|| groups.first());
                if let Some(buckets) = gem.and_then(|g| g.get("buckets")).and_then(Value::as_array)
                {
                    for b in buckets {
                        if let Some(rem) = b.get("remaining_fraction").and_then(Value::as_f64) {
                            let left = rem.clamp(0.0, 1.0);
                            let used = ((1.0 - left) * 100.0) as f32;
                            let raw_win = b
                                .get("window")
                                .or_else(|| b.get("id"))
                                .and_then(Value::as_str)
                                .unwrap_or("5h");
                            let label = if raw_win.contains("week") {
                                "7d".to_owned()
                            } else if raw_win.contains("5h") {
                                "5h".to_owned()
                            } else {
                                raw_win.to_owned()
                            };
                            let resets_at = b
                                .get("reset_time")
                                .and_then(Value::as_str)
                                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                                .map(|dt| dt.with_timezone(&Utc));
                            windows.push(QuotaWindow {
                                label,
                                used_percent: used,
                                resets_at,
                            });
                        }
                    }
                    if !windows.is_empty() {
                        extracted = true;
                    }
                }
            }

            if !extracted {
                for key in ["windows", "buckets", "models", "quotas"] {
                    if let Some(Value::Array(items)) = map.get(key) {
                        for (idx, item) in items.iter().enumerate() {
                            if let Some(w) =
                                parse_window_value(item, Some(&format!("bucket-{}", idx + 1)))
                            {
                                windows.push(w);
                            }
                        }
                        extracted = true;
                        break;
                    }
                }
            }

            if !extracted {
                if extract_used_percent(&value).is_some() {
                    if let Some(w) = parse_window_value(&value, Some("5h")) {
                        windows.push(w);
                    }
                } else {
                    for (key, child) in map {
                        if child.is_object()
                            && let Some(w) = parse_window_value(child, Some(key))
                        {
                            windows.push(w);
                        }
                    }
                }
            }
        }
        _ => return Err(QuotaParseError::UnsupportedShape("antigravity")),
    }

    if windows.is_empty() {
        return Err(QuotaParseError::UnsupportedShape("antigravity"));
    }

    let status_note = value
        .get("status_note")
        .or_else(|| value.get("note"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    Ok(ProviderQuota {
        provider: "Antigravity".to_owned(),
        windows,
        status_note,
    })
}

/// Parses Claude `plan-usage-history.json` into a [`ProviderQuota`].
///
/// Supports either a single snapshot object or an array of historical snapshots
/// (selecting the most recent entry).
pub fn parse_claude_usage(json: &str) -> Result<ProviderQuota, QuotaParseError> {
    let value: Value = serde_json::from_str(json)?;
    let snapshot = match &value {
        Value::Array(items) => items
            .iter()
            .max_by_key(|item| extract_snapshot_timestamp(item))
            .ok_or(QuotaParseError::UnsupportedShape("claude"))?,
        Value::Object(_) => &value,
        _ => return Err(QuotaParseError::UnsupportedShape("claude")),
    };

    let mut windows = Vec::new();
    let window_keys = [
        ("five_hour", "5h"),
        ("fiveHour", "5h"),
        ("5h", "5h"),
        ("seven_day", "7d"),
        ("sevenDay", "7d"),
        ("7d", "7d"),
        ("seven_day_sonnet", "7d Sonnet"),
        ("seven_day_opus", "7d Opus"),
    ];

    let mut seen_labels = Vec::new();
    for (key, label) in window_keys {
        if let Some(node) = snapshot.get(key)
            && !seen_labels.contains(&label)
            && let Some(w) = parse_window_value(node, Some(label))
        {
            seen_labels.push(label);
            windows.push(w);
        }
    }

    if windows.is_empty()
        && let Some(Value::Array(items)) = snapshot.get("windows")
    {
        for (idx, item) in items.iter().enumerate() {
            if let Some(w) = parse_window_value(item, Some(&format!("window-{}", idx + 1))) {
                windows.push(w);
            }
        }
    }

    if windows.is_empty() {
        return Err(QuotaParseError::UnsupportedShape("claude"));
    }

    Ok(ProviderQuota {
        provider: "Claude".to_owned(),
        windows,
        status_note: None,
    })
}

/// Parses Codex usage JSON into a [`ProviderQuota`].
///
/// Supports the ChatGPT backend `GET /backend-api/wham/usage` payload
/// (`rate_limit.primary_window` / `secondary_window`) and legacy local
/// `usage.json` shapes. Windows are labelled from `limit_window_seconds`
/// (18000 -> `5h`, 604800 -> `7d`) instead of assuming slot order, so plans
/// with a single weekly window still display correctly.
pub fn parse_codex_usage(json: &str) -> Result<ProviderQuota, QuotaParseError> {
    let value: Value = serde_json::from_str(json)?;
    let provider = value
        .get("provider")
        .and_then(Value::as_str)
        .map_or_else(|| "Codex".to_owned(), normalize_provider_name);

    let mut windows = Vec::new();

    if let Some(rate_limit) = value.get("rate_limit") {
        let slots = [("primary_window", "5h"), ("secondary_window", "7d")];
        for (key, fallback) in slots {
            let Some(node) = rate_limit.get(key) else {
                continue;
            };
            let label = label_from_window_seconds(node, fallback);
            if let Some(w) = parse_window_value(node, Some(&label)) {
                // Avoid duplicate labels if a plan reports the same span twice.
                if !windows
                    .iter()
                    .any(|existing: &QuotaWindow| existing.label == w.label)
                {
                    windows.push(w);
                }
            }
        }
    }

    if windows.is_empty() {
        if let Some(Value::Array(items)) = value.get("windows").or_else(|| value.get("quotas")) {
            for (idx, item) in items.iter().enumerate() {
                if let Some(w) = parse_window_value(item, Some(&format!("window-{}", idx + 1))) {
                    windows.push(w);
                }
            }
        } else if let Some(arr) = value.as_array() {
            for (idx, item) in arr.iter().enumerate() {
                if let Some(w) = parse_window_value(item, Some(&format!("window-{}", idx + 1))) {
                    windows.push(w);
                }
            }
        } else if let Some(map) = value.as_object() {
            for (key, child) in map {
                if child.is_object()
                    && key != "rate_limit"
                    && let Some(w) = parse_window_value(child, Some(key))
                {
                    windows.push(w);
                }
            }
        }
    }

    if windows.is_empty() {
        return Err(QuotaParseError::UnsupportedShape("codex"));
    }

    Ok(ProviderQuota {
        provider,
        windows,
        status_note: None,
    })
}

/// Parses `OpenCode` Go plan usage JSON (`GET https://opencode.ai/zen/go/v1/usage`)
/// containing its three windows: `rolling5h`, `weekly`, and `monthly`.
pub fn parse_opencode_go_usage(json: &str) -> Result<ProviderQuota, QuotaParseError> {
    let value: Value = serde_json::from_str(json)?;
    let root = value.get("usage").unwrap_or(&value);
    if !root.is_object() {
        return Err(QuotaParseError::UnsupportedShape("opencode-go"));
    }

    let specs: &[(&[&str], &str)] = &[
        (&["rolling", "rolling5h", "rolling_5h", "fiveHour", "five_hour", "5h"], "5h"),
        (&["weekly", "week", "sevenDay", "seven_day", "7d"], "7d"),
        (&["monthly", "month", "thirtyDay", "thirty_day", "30d"], "30d"),
    ];

    let mut windows = Vec::new();
    let now = Utc::now();

    for (keys, label) in specs {
        let Some(node) = keys.iter().find_map(|k| root.get(*k)).filter(|v| v.is_object()) else {
            continue;
        };

        let used_percent = extract_f64(
            node,
            &[
                "usagePercent",
                "usage_percent",
                "usedPercent",
                "used_percent",
                "utilization",
                "percent",
            ],
        )
        .or_else(|| {
            let used = extract_f64(node, &["usageDollars", "usage_dollars", "usedDollars", "used"])?;
            let limit =
                extract_f64(node, &["limitDollars", "limit_dollars", "maxDollars", "limit"])?;
            if limit > 0.0 {
                Some((used / limit) * 100.0)
            } else {
                None
            }
        });

        let Some(pct) = used_percent else {
            continue;
        };

        let resets_at = extract_f64(
            node,
            &["resetInSec", "reset_in_sec", "resetInSeconds", "reset_in_seconds"],
        )
        .and_then(|secs| {
            if secs.is_finite() && secs >= 0.0 {
                let s = secs.round() as i64;
                Some(now + chrono::Duration::seconds(s))
            } else {
                None
            }
        })
        .or_else(|| {
            ["resetsAt", "resetAt", "resets_at", "reset_at"]
                .iter()
                .find_map(|k| node.get(*k).and_then(Value::as_str))
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Utc))
        });

        #[allow(clippy::cast_possible_truncation)]
        windows.push(QuotaWindow {
            label: (*label).to_owned(),
            used_percent: pct.clamp(0.0, 100.0) as f32,
            resets_at,
        });
    }

    if windows.is_empty() {
        return Err(QuotaParseError::UnsupportedShape("opencode-go"));
    }

    Ok(ProviderQuota {
        provider: "OpenCode Go".to_owned(),
        windows,
        status_note: None,
    })
}

fn extract_f64(node: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|k| node.get(*k))
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim_end_matches('%').parse::<f64>().ok()))
        })
}

fn normalize_provider_name(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "opencode" => "OpenCode".to_owned(),
        "codex" => "Codex".to_owned(),
        _ => raw.trim().to_owned(),
    }
}

fn label_from_window_seconds(node: &Value, fallback: &str) -> String {
    let Some(secs) = node
        .get("limit_window_seconds")
        .or_else(|| node.get("window_seconds"))
        .and_then(Value::as_u64)
    else {
        return fallback.to_owned();
    };
    if secs >= 86_400 && secs % 86_400 == 0 {
        format!("{}d", secs / 86_400)
    } else if secs >= 3_600 && secs % 3_600 == 0 {
        format!("{}h", secs / 3_600)
    } else {
        fallback.to_owned()
    }
}

fn extract_snapshot_timestamp(item: &Value) -> i64 {
    for key in [
        "timestamp",
        "recorded_at",
        "captured_at",
        "updated_at",
        "ts",
    ] {
        if let Some(dt) = item.get(key).and_then(parse_datetime_value) {
            return dt.timestamp();
        }
    }
    0
}

fn parse_window_value(node: &Value, default_label: Option<&str>) -> Option<QuotaWindow> {
    let used_percent = extract_used_percent(node)?;
    let label = node
        .get("label")
        .or_else(|| node.get("name"))
        .or_else(|| node.get("model"))
        .or_else(|| node.get("model_id"))
        .or_else(|| node.get("modelId"))
        .or_else(|| node.get("window"))
        .or_else(|| node.get("bucket"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| default_label.map(ToOwned::to_owned))
        .unwrap_or_else(|| "quota".to_owned());

    let resets_at = node
        .get("resets_at")
        .or_else(|| node.get("resetsAt"))
        .or_else(|| node.get("reset_at"))
        .or_else(|| node.get("resetAt"))
        .or_else(|| node.get("reset_time"))
        .or_else(|| node.get("resetTime"))
        .and_then(parse_datetime_value);

    Some(QuotaWindow {
        label,
        used_percent: used_percent.clamp(0.0, 100.0),
        resets_at,
    })
}

fn extract_used_percent(node: &Value) -> Option<f32> {
    for key in ["used_percent", "usedPercent", "utilization", "percent_used"] {
        if let Some(v) = node.get(key).and_then(Value::as_f64) {
            return Some(v as f32);
        }
    }
    for key in ["remaining_percent", "remainingPercent"] {
        if let Some(v) = node.get(key).and_then(Value::as_f64) {
            return Some((100.0 - v) as f32);
        }
    }
    for key in ["remaining_fraction", "remainingFraction"] {
        if let Some(v) = node.get(key).and_then(Value::as_f64) {
            return Some(((1.0 - v) * 100.0) as f32);
        }
    }
    for key in ["used_fraction", "usedFraction"] {
        if let Some(v) = node.get(key).and_then(Value::as_f64) {
            return Some((v * 100.0) as f32);
        }
    }
    None
}

fn parse_datetime_value(v: &Value) -> Option<DateTime<Utc>> {
    match v {
        Value::String(s) => DateTime::parse_from_rfc3339(s)
            .map(|dt| dt.with_timezone(&Utc))
            .ok()
            .or_else(|| s.parse::<i64>().ok().and_then(datetime_from_epoch_auto)),
        Value::Number(n) => n.as_i64().and_then(datetime_from_epoch_auto),
        _ => None,
    }
}

fn datetime_from_epoch_auto(raw: i64) -> Option<DateTime<Utc>> {
    // Distinguish milliseconds from seconds (>= 1e12 is ms in modern epochs).
    if raw >= 1_000_000_000_000 {
        DateTime::from_timestamp_millis(raw)
    } else {
        DateTime::from_timestamp(raw, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_pace_computes_expected_delta_and_severity() {
        let now = DateTime::parse_from_rfc3339("2026-06-01T12:30:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let resets_at = DateTime::parse_from_rfc3339("2026-06-01T15:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        // 5h window = 18_000s; 2.5h remaining => 50% elapsed => expected 50.0%
        let pace = QuotaPace::compute(65.0, 18_000, resets_at, now);
        assert!((pace.expected_percent - 50.0).abs() < 0.01);
        assert!((pace.actual_percent - 65.0).abs() < 0.01);
        assert!((pace.delta_percent - 15.0).abs() < 0.01);
        assert_eq!(pace.severity, PaceSeverity::Normal);

        let warn = QuotaPace::compute(75.0, 18_000, resets_at, now);
        assert_eq!(warn.severity, PaceSeverity::Warning);

        let crit = QuotaPace::compute(92.0, 18_000, resets_at, now);
        assert_eq!(crit.severity, PaceSeverity::Critical);
    }

    #[test]
    fn quota_pace_handles_boundaries_and_zero_window() {
        let now = DateTime::parse_from_rfc3339("2026-06-01T16:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let resets_at = DateTime::parse_from_rfc3339("2026-06-01T15:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let past = QuotaPace::compute(10.0, 18_000, resets_at, now);
        assert!((past.expected_percent - 100.0).abs() < 0.01);

        let zero = QuotaPace::compute(10.0, 0, resets_at, now);
        assert!((zero.expected_percent - 100.0).abs() < 0.01);
    }

    #[test]
    fn parses_antigravity_array_and_object_shapes() {
        let array_json = r#"[
            {"model": "gemini-2.5-pro", "remainingFraction": 0.75, "resetTime": "2026-06-01T18:00:00Z"},
            {"model": "claude-sonnet-4", "usedPercent": 60.0, "resetsAt": "2026-06-01T20:00:00Z"}
        ]"#;
        let q1 = parse_antigravity_usage(array_json).unwrap();
        assert_eq!(q1.provider, "Antigravity");
        assert_eq!(q1.windows.len(), 2);
        assert_eq!(q1.windows[0].label, "gemini-2.5-pro");
        assert!((q1.windows[0].used_percent - 25.0).abs() < 0.01);
        assert_eq!(compact_bar_label(&q1), "40%");

        let obj_json = r#"{
            "5h": {"used_percent": 15.0, "resets_at": "2026-06-01T18:00:00Z"},
            "7d": {"remaining_percent": 40.0, "resets_at": "2026-06-07T00:00:00Z"}
        }"#;
        let q2 = parse_antigravity_usage(obj_json).unwrap();
        assert_eq!(q2.windows.len(), 2);
        assert_eq!(compact_bar_label(&q2), "40%");
    }

    #[test]
    fn parses_claude_plan_usage_history() {
        let json = r#"[
            {
                "timestamp": "2026-06-01T10:00:00Z",
                "five_hour": {"utilization": 10.0, "resets_at": "2026-06-01T15:00:00Z"},
                "seven_day": {"utilization": 5.0, "resets_at": "2026-06-07T00:00:00Z"}
            },
            {
                "timestamp": "2026-06-01T12:00:00Z",
                "five_hour": {"utilization": 34.0, "resets_at": "2026-06-01T15:00:00Z"},
                "seven_day": {"utilization": 22.0, "resets_at": "2026-06-07T00:00:00Z"}
            }
        ]"#;
        let q = parse_claude_usage(json).unwrap();
        assert_eq!(q.provider, "Claude");
        assert_eq!(q.windows.len(), 2);
        assert_eq!(q.windows[0].label, "5h");
        assert!((q.windows[0].used_percent - 34.0).abs() < 0.01);
        assert_eq!(q.windows[1].label, "7d");
        assert!((q.windows[1].used_percent - 22.0).abs() < 0.01);
        assert_eq!(compact_bar_label(&q), "66%");
    }

    #[test]
    fn parses_codex_and_opencode_usage() {
        let codex_json = r#"{
            "rate_limit": {
                "primary_window": {"used_percent": 45.0, "limit_window_seconds": 18000, "reset_at": 1780318800},
                "secondary_window": {"used_percent": 12.5, "limit_window_seconds": 604800, "reset_at": 1780923600}
            }
        }"#;
        let q = parse_codex_usage(codex_json).unwrap();
        assert_eq!(q.provider, "Codex");
        assert_eq!(q.windows.len(), 2);
        assert_eq!(q.windows[0].label, "5h");
        assert_eq!(q.windows[1].label, "7d");
        assert!(q.windows[0].resets_at.is_some());
        assert_eq!(compact_bar_label(&q), "55%");

        let opencode_json = r#"{
            "provider": "opencode",
            "windows": [{"label": "5h", "used_percent": 80.0}]
        }"#;
        let q_oc = parse_codex_usage(opencode_json).unwrap();
        assert_eq!(q_oc.provider, "OpenCode");
        assert_eq!(compact_bar_label(&q_oc), "20%");
    }

    #[test]
    fn parses_codex_wham_usage_live_shape_and_single_weekly_window() {
        let live = r#"{
            "plan_type": "plus",
            "rate_limit": {
                "allowed": true,
                "limit_reached": false,
                "primary_window": {
                    "used_percent": 0,
                    "limit_window_seconds": 18000,
                    "reset_after_seconds": 17873,
                    "reset_at": 1798756831
                },
                "secondary_window": {
                    "used_percent": 12,
                    "limit_window_seconds": 604800,
                    "reset_after_seconds": 604673,
                    "reset_at": 1799343631
                }
            },
            "additional_rate_limits": null,
            "code_review_rate_limit": null
        }"#;
        let q = parse_codex_usage(live).expect("live wham usage");
        assert_eq!(q.provider, "Codex");
        assert_eq!(q.windows.len(), 2);
        assert_eq!(q.windows[0].label, "5h");
        assert!((q.windows[0].used_percent - 0.0).abs() < 0.01);
        assert_eq!(q.windows[0].resets_at.unwrap().timestamp(), 1_798_756_831);
        assert_eq!(q.windows[1].label, "7d");
        assert!((q.windows[1].used_percent - 12.0).abs() < 0.01);
        assert_eq!(q.windows[1].resets_at.unwrap().timestamp(), 1_799_343_631);

        let weekly_only = r#"{
            "plan_type": "team",
            "rate_limit": {
                "primary_window": {
                    "used_percent": 9,
                    "limit_window_seconds": 604800,
                    "reset_at": 1799343631
                },
                "secondary_window": null
            }
        }"#;
        let q_weekly = parse_codex_usage(weekly_only).expect("weekly only");
        assert_eq!(q_weekly.windows.len(), 1);
        assert_eq!(q_weekly.windows[0].label, "7d");
        assert!((q_weekly.windows[0].used_percent - 9.0).abs() < 0.01);
    }

    #[test]
    fn compact_bar_label_empty_returns_dashes() {
        let q = ProviderQuota {
            provider: "Empty".to_owned(),
            windows: Vec::new(),
            status_note: None,
        };
        assert_eq!(compact_bar_label(&q), "--");
    }

    #[test]
    fn parses_opencode_go_three_windows() {
        let raw = r#"{
            "rolling5h": {
                "usageDollars": 2.34,
                "limitDollars": 12.0,
                "usagePercent": 19.5,
                "resetInSec": 7200
            },
            "weekly": {
                "usageDollars": 9.0,
                "limitDollars": 30.0,
                "resetInSec": 345600
            },
            "monthly": {
                "usagePercent": 42.0,
                "resetsAt": "2027-01-01T00:00:00Z"
            }
        }"#;
        let q = parse_opencode_go_usage(raw).expect("opencode go usage");
        assert_eq!(q.provider, "OpenCode Go");
        assert_eq!(q.windows.len(), 3);
        assert_eq!(q.windows[0].label, "5h");
        assert!((q.windows[0].used_percent - 19.5).abs() < 0.01);
        assert!(q.windows[0].resets_at.is_some());
        assert_eq!(q.windows[1].label, "7d");
        assert!((q.windows[1].used_percent - 30.0).abs() < 0.01);
        assert_eq!(q.windows[2].label, "30d");
        assert!((q.windows[2].used_percent - 42.0).abs() < 0.01);
        assert!(q.windows[2].resets_at.is_some());

        // Real OpenCode Go live response shape (`usage.rolling`, `usage.weekly`, `usage.monthly`).
        let live_raw = r#"{"usage":{"rolling":{"status":"ok","percent":12,"resetsAt":"2026-12-16T05:57:35.245Z"},"weekly":{"status":"ok","percent":34,"resetsAt":"2026-12-21T00:00:00.000Z"},"monthly":{"status":"ok","percent":56,"resetsAt":"2027-01-16T00:27:06.000Z"}}}"#;
        let q_live = parse_opencode_go_usage(live_raw).expect("live opencode go shape");
        assert_eq!(q_live.windows.len(), 3);
        assert_eq!(q_live.windows[0].label, "5h");
        assert!((q_live.windows[0].used_percent - 12.0).abs() < 0.01);
        assert_eq!(q_live.windows[1].label, "7d");
        assert!((q_live.windows[1].used_percent - 34.0).abs() < 0.01);
        assert_eq!(q_live.windows[2].label, "30d");
        assert!((q_live.windows[2].used_percent - 56.0).abs() < 0.01);
    }
}
