//! Local AI engine parameters, presets, strict CLI/env builders, and telemetry parsers.

use akita_core::state::LocalAiTelemetry;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Supported local inference engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LocalEngineKind {
    #[default]
    LlamaCpp,
    Tintero,
}

/// Hardware/performance preset profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LocalAiPreset {
    LowVram,
    #[default]
    Balanced,
    MaxSpeedNeon,
}

/// Parameters for `llama-server`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlamaParams {
    pub ngl: u32,
    pub ctx_size: u32,
    pub flash_attn: bool,
    pub cache_type_k: String,
    pub cache_type_v: String,
    pub threads: u32,
    pub temp: f32,
    pub top_p: f32,
    pub top_k: u32,
    pub min_p: f32,
    pub spec_type: Option<String>,
    pub spec_draft_n_max: Option<u32>,
    pub ncmoe: Option<u32>,
    pub alias: Option<String>,
    pub draft_path: Option<String>,
}

impl Default for LlamaParams {
    fn default() -> Self {
        Self::from_preset(LocalAiPreset::Balanced)
    }
}

impl LlamaParams {
    /// Returns a pre-tuned parameter set for the given [`LocalAiPreset`].
    pub fn from_preset(preset: LocalAiPreset) -> Self {
        match preset {
            LocalAiPreset::LowVram => Self {
                ngl: 24,
                ctx_size: 8_192,
                flash_attn: true,
                cache_type_k: "q4_0".to_owned(),
                cache_type_v: "q4_0".to_owned(),
                threads: 8,
                temp: 0.7,
                top_p: 0.9,
                top_k: 40,
                min_p: 0.05,
                spec_type: None,
                spec_draft_n_max: None,
                ncmoe: Some(12),
                alias: None,
                draft_path: None,
            },
            LocalAiPreset::Balanced => Self {
                ngl: 99,
                ctx_size: 32_768,
                flash_attn: true,
                cache_type_k: "q8_0".to_owned(),
                cache_type_v: "q8_0".to_owned(),
                threads: 12,
                temp: 0.7,
                top_p: 0.95,
                top_k: 40,
                min_p: 0.05,
                spec_type: None,
                spec_draft_n_max: None,
                ncmoe: None,
                alias: None,
                draft_path: None,
            },
            LocalAiPreset::MaxSpeedNeon => Self {
                ngl: 999,
                ctx_size: 65_536,
                flash_attn: true,
                cache_type_k: "q8_0".to_owned(),
                cache_type_v: "q8_0".to_owned(),
                threads: 16,
                temp: 0.6,
                top_p: 0.95,
                top_k: 40,
                min_p: 0.05,
                spec_type: Some("ngram-simple".to_owned()),
                spec_draft_n_max: Some(16),
                ncmoe: None,
                alias: None,
                draft_path: None,
            },
        }
    }
}

/// Parameters for the Tintero local inference runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TinteroParams {
    pub tintero_dir: String,
    pub config_file: String,
    pub kv_quant: String,
    pub elastic: bool,
    pub prefix: bool,
    pub draft_n: u32,
    pub vram_reserve_mib: u32,
    pub host_cache_mib: u32,
    pub slot_park_mib: u32,
}

impl Default for TinteroParams {
    fn default() -> Self {
        Self::from_preset(LocalAiPreset::Balanced)
    }
}

impl TinteroParams {
    /// Returns a pre-tuned Tintero configuration for the given [`LocalAiPreset`].
    pub fn from_preset(preset: LocalAiPreset) -> Self {
        match preset {
            LocalAiPreset::LowVram => Self {
                tintero_dir: r"C:\tintero".to_owned(),
                config_file: "tintero.toml".to_owned(),
                kv_quant: "iq3".to_owned(),
                elastic: true,
                prefix: true,
                draft_n: 0,
                vram_reserve_mib: 1_536,
                host_cache_mib: 4_096,
                slot_park_mib: 512,
            },
            LocalAiPreset::Balanced => Self {
                tintero_dir: r"C:\tintero".to_owned(),
                config_file: "tintero.toml".to_owned(),
                kv_quant: "q4".to_owned(),
                elastic: true,
                prefix: true,
                draft_n: 4,
                vram_reserve_mib: 1_024,
                host_cache_mib: 8_192,
                slot_park_mib: 1_024,
            },
            LocalAiPreset::MaxSpeedNeon => Self {
                tintero_dir: r"C:\tintero".to_owned(),
                config_file: "tintero.toml".to_owned(),
                kv_quant: "q8".to_owned(),
                elastic: false,
                prefix: true,
                draft_n: 8,
                vram_reserve_mib: 512,
                host_cache_mib: 16_384,
                slot_park_mib: 2_048,
            },
        }
    }
}

/// Validation errors for local AI CLI/env construction.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LocalAiValidationError {
    #[error("field '{field}' must not be empty")]
    EmptyField { field: &'static str },
    #[error("field '{field}' contains disallowed shell metacharacters")]
    DisallowedCharacters { field: &'static str },
    #[error("field '{field}' out of allowed range ({min}..={max})")]
    OutOfRange {
        field: &'static str,
        min: String,
        max: String,
    },
    #[error("port must be between 1 and 65535")]
    InvalidPort,
}

const FORBIDDEN_METACHARS: &[char] = &[
    '&', '|', ';', '$', '`', '>', '<', '\n', '\r', '\0', '"', '\'',
];

fn validate_safe_str(
    field: &'static str,
    value: &str,
    allow_empty: bool,
) -> Result<(), LocalAiValidationError> {
    if !allow_empty && value.trim().is_empty() {
        return Err(LocalAiValidationError::EmptyField { field });
    }
    if value.chars().any(|c| FORBIDDEN_METACHARS.contains(&c)) {
        return Err(LocalAiValidationError::DisallowedCharacters { field });
    }
    Ok(())
}

fn validate_range_u32(
    field: &'static str,
    val: u32,
    min: u32,
    max: u32,
) -> Result<(), LocalAiValidationError> {
    if val < min || val > max {
        return Err(LocalAiValidationError::OutOfRange {
            field,
            min: min.to_string(),
            max: max.to_string(),
        });
    }
    Ok(())
}

fn validate_range_f32(
    field: &'static str,
    val: f32,
    min: f32,
    max: f32,
) -> Result<(), LocalAiValidationError> {
    if !val.is_finite() || val < min || val > max {
        return Err(LocalAiValidationError::OutOfRange {
            field,
            min: min.to_string(),
            max: max.to_string(),
        });
    }
    Ok(())
}

/// Validates parameters and builds a safe argument vector for `llama-server`.
pub fn build_llama_server_args(
    model_path: &str,
    host: &str,
    port: u16,
    params: &LlamaParams,
) -> Result<Vec<String>, LocalAiValidationError> {
    validate_safe_str("model_path", model_path, false)?;
    validate_safe_str("host", host, false)?;
    if port == 0 {
        return Err(LocalAiValidationError::InvalidPort);
    }
    validate_range_u32("ngl", params.ngl, 0, 999)?;
    validate_range_u32("ctx_size", params.ctx_size, 128, 1_048_576)?;
    validate_range_u32("threads", params.threads, 1, 256)?;
    validate_range_f32("temp", params.temp, 0.0, 5.0)?;
    validate_range_f32("top_p", params.top_p, 0.0, 1.0)?;
    validate_range_u32("top_k", params.top_k, 0, 100_000)?;
    validate_range_f32("min_p", params.min_p, 0.0, 1.0)?;
    validate_safe_str("cache_type_k", &params.cache_type_k, false)?;
    validate_safe_str("cache_type_v", &params.cache_type_v, false)?;

    if let Some(ref st) = params.spec_type {
        validate_safe_str("spec_type", st, false)?;
    }
    if let Some(n) = params.spec_draft_n_max {
        validate_range_u32("spec_draft_n_max", n, 1, 256)?;
    }
    if let Some(ncmoe) = params.ncmoe {
        validate_range_u32("ncmoe", ncmoe, 0, 512)?;
    }
    if let Some(ref alias) = params.alias {
        validate_safe_str("alias", alias, false)?;
    }
    if let Some(ref draft) = params.draft_path {
        validate_safe_str("draft_path", draft, false)?;
    }

    let mut args = vec![
        "-m".to_owned(),
        model_path.to_owned(),
        "--host".to_owned(),
        host.to_owned(),
        "--port".to_owned(),
        port.to_string(),
        "-ngl".to_owned(),
        params.ngl.to_string(),
        "-c".to_owned(),
        params.ctx_size.to_string(),
        "-ctk".to_owned(),
        params.cache_type_k.clone(),
        "-ctv".to_owned(),
        params.cache_type_v.clone(),
        "-t".to_owned(),
        params.threads.to_string(),
        "--temp".to_owned(),
        format!("{:.2}", params.temp),
        "--top-p".to_owned(),
        format!("{:.2}", params.top_p),
        "--top-k".to_owned(),
        params.top_k.to_string(),
        "--min-p".to_owned(),
        format!("{:.2}", params.min_p),
        "--metrics".to_owned(),
    ];

    if params.flash_attn {
        args.push("-fa".to_owned());
        args.push("on".to_owned());
    }
    if let Some(ref st) = params.spec_type {
        args.push("--spec-type".to_owned());
        args.push(st.clone());
    }
    if let Some(n) = params.spec_draft_n_max {
        args.push("--draft-max".to_owned());
        args.push(n.to_string());
    }
    if let Some(ncmoe) = params.ncmoe {
        args.push("-ncmoe".to_owned());
        args.push(ncmoe.to_string());
    }
    if let Some(ref alias) = params.alias {
        args.push("--alias".to_owned());
        args.push(alias.clone());
    }
    if let Some(ref draft) = params.draft_path {
        args.push("-md".to_owned());
        args.push(draft.clone());
    }

    Ok(args)
}

/// Validates [`TinteroParams`] and builds environment variable pairs.
pub fn build_tintero_env(
    params: &TinteroParams,
) -> Result<Vec<(String, String)>, LocalAiValidationError> {
    validate_safe_str("tintero_dir", &params.tintero_dir, false)?;
    validate_safe_str("config_file", &params.config_file, false)?;
    validate_safe_str("kv_quant", &params.kv_quant, false)?;
    validate_range_u32("draft_n", params.draft_n, 0, 128)?;
    validate_range_u32("vram_reserve_mib", params.vram_reserve_mib, 0, 262_144)?;
    validate_range_u32("host_cache_mib", params.host_cache_mib, 0, 1_048_576)?;
    validate_range_u32("slot_park_mib", params.slot_park_mib, 0, 262_144)?;

    Ok(vec![
        ("TINTERO_DIR".to_owned(), params.tintero_dir.clone()),
        ("TINTERO_CONFIG".to_owned(), params.config_file.clone()),
        ("TINTERO_KV_QUANT".to_owned(), params.kv_quant.clone()),
        (
            "TINTERO_ELASTIC".to_owned(),
            if params.elastic { "1" } else { "0" }.to_owned(),
        ),
        (
            "TINTERO_PREFIX".to_owned(),
            if params.prefix { "1" } else { "0" }.to_owned(),
        ),
        ("TINTERO_DRAFT_N".to_owned(), params.draft_n.to_string()),
        (
            "TINTERO_VRAM_RESERVE_MIB".to_owned(),
            params.vram_reserve_mib.to_string(),
        ),
        (
            "TINTERO_HOST_CACHE_MIB".to_owned(),
            params.host_cache_mib.to_string(),
        ),
        (
            "TINTERO_SLOT_PARK_MIB".to_owned(),
            params.slot_park_mib.to_string(),
        ),
    ])
}

/// Extended telemetry parsed from `llama-server` `/metrics` or `/slots`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ExtendedLocalAiTelemetry {
    pub base: LocalAiTelemetry,
    pub prefill_tok_s: f32,
    pub gen_tok_s: f32,
    pub cache_hit_tokens: u64,
}

impl From<ExtendedLocalAiTelemetry> for LocalAiTelemetry {
    fn from(ext: ExtendedLocalAiTelemetry) -> Self {
        ext.base
    }
}

/// Parses Prometheus text exposition from `llama-server` `/metrics`.
pub fn parse_prometheus_metrics(text: &str) -> ExtendedLocalAiTelemetry {
    let mut out = ExtendedLocalAiTelemetry::default();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(metric_raw) = parts.next() else {
            continue;
        };
        let Some(val_raw) = parts.next() else {
            continue;
        };
        let Ok(val) = val_raw.parse::<f64>() else {
            continue;
        };
        if !val.is_finite() {
            continue;
        }

        let metric = metric_raw.split('{').next().unwrap_or(metric_raw);
        match metric {
            "llamacpp:predicted_tokens_seconds"
            | "llama_predicted_tokens_seconds"
            | "tintero:predicted_tokens_seconds"
            | "tintero_predicted_tokens_seconds"
            | "tintero:decode_tokens_per_second"
            | "tintero_decode_tokens_per_second"
            | "tintero:decode_tok_s"
            | "tintero_decode_tok_s"
            | "tintero:gen_tok_s"
            | "tintero_gen_tok_s"
            | "tokens_per_sec" => {
                out.gen_tok_s = val as f32;
                out.base.tokens_per_sec = val as f32;
            }
            "llamacpp:prompt_tokens_seconds"
            | "llama_prompt_tokens_seconds"
            | "tintero:prompt_tokens_seconds"
            | "tintero_prompt_tokens_seconds"
            | "tintero:prefill_tokens_per_second"
            | "tintero_prefill_tokens_per_second"
            | "tintero:prefill_tok_s"
            | "tintero_prefill_tok_s" => {
                out.prefill_tok_s = val as f32;
            }
            "llamacpp:requests_processing"
            | "llama_requests_processing"
            | "llamacpp:slots_active"
            | "tintero:requests_processing"
            | "tintero_requests_processing"
            | "tintero:active_requests"
            | "tintero_active_requests" => {
                out.base.active_slots = val.max(0.0) as u32;
            }
            "llamacpp:vram_used_mb"
            | "tintero:vram_used_mb"
            | "tintero_vram_used_mb"
            | "vram_used_mb" => {
                out.base.vram_used_mb = val.max(0.0) as u32;
            }
            "llamacpp:cache_hit_tokens"
            | "llamacpp:n_cache_hit_tokens"
            | "llamacpp:prompt_tokens_cached_total"
            | "tintero:prompt_tokens_cached_total"
            | "tintero_prompt_tokens_cached_total"
            | "tintero:cache_hit_tokens"
            | "tintero_cache_hit_tokens" => {
                out.cache_hit_tokens = val.max(0.0) as u64;
            }
            _ => {}
        }
    }

    out
}

/// Parses JSON array returned by `llama-server` `/slots`.
pub fn parse_slots_json(json: &str) -> Result<ExtendedLocalAiTelemetry, serde_json::Error> {
    let val: Value = serde_json::from_str(json)?;
    let mut out = ExtendedLocalAiTelemetry::default();

    let Some(slots) = val.as_array() else {
        return Ok(out);
    };

    let mut gen_sum = 0.0_f64;
    let mut gen_count = 0_u32;
    let mut prefill_sum = 0.0_f64;
    let mut prefill_count = 0_u32;

    for slot in slots {
        let is_processing = slot
            .get("is_processing")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| slot.get("state").and_then(Value::as_u64).unwrap_or(0) > 0);
        if is_processing {
            out.base.active_slots = out.base.active_slots.saturating_add(1);
        }

        if let Some(cache_n) = slot
            .get("cache_n")
            .or_else(|| slot.get("n_past"))
            .and_then(Value::as_u64)
        {
            out.cache_hit_tokens = out.cache_hit_tokens.saturating_add(cache_n);
        }

        if let Some(timings) = slot.get("timings") {
            if let Some(g) = timings.get("predicted_per_second").and_then(Value::as_f64)
                && g.is_finite()
            {
                gen_sum += g;
                gen_count += 1;
            }
            if let Some(p) = timings.get("prompt_per_second").and_then(Value::as_f64)
                && p.is_finite()
            {
                prefill_sum += p;
                prefill_count += 1;
            }
        }
    }

    if gen_count > 0 {
        let avg = (gen_sum / f64::from(gen_count)) as f32;
        out.gen_tok_s = avg;
        out.base.tokens_per_sec = avg;
    }
    if prefill_count > 0 {
        out.prefill_tok_s = (prefill_sum / f64::from(prefill_count)) as f32;
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_llama_args_and_rejects_metacharacters() {
        let params = LlamaParams::from_preset(LocalAiPreset::MaxSpeedNeon);
        let args = build_llama_server_args(r"C:\models\qwen-32b.gguf", "127.0.0.1", 8080, &params)
            .unwrap();
        assert!(args.contains(&"-m".to_owned()));
        assert!(args.contains(&"--metrics".to_owned()));
        assert!(args.contains(&"--spec-type".to_owned()));

        let err = build_llama_server_args("model.gguf; calc.exe", "127.0.0.1", 8080, &params)
            .unwrap_err();
        assert_eq!(
            err,
            LocalAiValidationError::DisallowedCharacters {
                field: "model_path"
            }
        );

        let bad_port = build_llama_server_args("model.gguf", "127.0.0.1", 0, &params).unwrap_err();
        assert_eq!(bad_port, LocalAiValidationError::InvalidPort);
    }

    #[test]
    fn builds_valid_tintero_env_and_validates_ranges() {
        let mut params = TinteroParams::from_preset(LocalAiPreset::Balanced);
        let env = build_tintero_env(&params).unwrap();
        assert!(
            env.iter()
                .any(|(k, v)| k == "TINTERO_KV_QUANT" && v == "q4")
        );
        assert!(env.iter().any(|(k, v)| k == "TINTERO_ELASTIC" && v == "1"));

        params.kv_quant = "q4|whoami".to_owned();
        assert!(build_tintero_env(&params).is_err());
    }

    #[test]
    fn parses_prometheus_metrics_and_slots_json() {
        let prom = r"
# HELP llamacpp:predicted_tokens_seconds Average generation speed
# TYPE llamacpp:predicted_tokens_seconds gauge
llamacpp:predicted_tokens_seconds 42.5
llamacpp:prompt_tokens_seconds 310.0
llamacpp:requests_processing 2
llamacpp:vram_used_mb 6144
llamacpp:cache_hit_tokens 1024
";
        let t = parse_prometheus_metrics(prom);
        assert!((t.base.tokens_per_sec - 42.5).abs() < 0.01);
        assert!((t.gen_tok_s - 42.5).abs() < 0.01);
        assert!((t.prefill_tok_s - 310.0).abs() < 0.01);
        assert_eq!(t.base.active_slots, 2);
        assert_eq!(t.base.vram_used_mb, 6144);
        assert_eq!(t.cache_hit_tokens, 1024);

        let slots = r#"[
            {"id": 0, "is_processing": true, "cache_n": 512, "timings": {"predicted_per_second": 50.0, "prompt_per_second": 200.0}},
            {"id": 1, "is_processing": false, "cache_n": 256}
        ]"#;
        let ts = parse_slots_json(slots).unwrap();
        assert_eq!(ts.base.active_slots, 1);
        assert_eq!(ts.cache_hit_tokens, 768);
        assert!((ts.base.tokens_per_sec - 50.0).abs() < 0.01);
        assert!((ts.prefill_tok_s - 200.0).abs() < 0.01);
    }
}
