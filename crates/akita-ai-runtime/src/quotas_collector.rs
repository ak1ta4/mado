//! Quota collection from local CLI tools, history files, and cache.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use akita_ai_core::quotas::{parse_antigravity_usage, parse_claude_usage, parse_codex_usage};
use akita_core::state::{AiQuotaSummary, ProviderQuota};
use chrono::Utc;
use tracing::{debug, warn};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Returns `%APPDATA%\akita-shell\cache\quotas.json`.
pub fn quotas_cache_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("akita-shell").join("cache").join("quotas.json"))
}

/// Touches `~/.gemini/antigravity-cli/last_check.timestamp` with the current epoch seconds.
pub fn touch_antigravity_timestamp() -> std::io::Result<()> {
    let Some(home) = dirs::home_dir() else {
        return Ok(());
    };
    let ts_path = home
        .join(".gemini")
        .join("antigravity-cli")
        .join("last_check.timestamp");
    touch_timestamp_file(&ts_path)
}

fn touch_timestamp_file(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let epoch_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    fs::write(path, epoch_secs.to_string())
}

fn find_agy_cli() -> PathBuf {
    let mut candidates = Vec::new();
    if let Some(local) = dirs::data_local_dir() {
        candidates.push(local.join("agy").join("bin").join("agy.exe"));
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".agy").join("bin").join("agy.exe"));
        candidates.push(home.join(".local").join("bin").join("agy.exe"));
    }
    for path in candidates {
        if path.exists() {
            return path;
        }
    }
    PathBuf::from("agy")
}

/// Fetches Antigravity quota via `agy usage --json` (with `CREATE_NO_WINDOW` on Windows).
///
/// Touches `~/.gemini/antigravity-cli/last_check.timestamp` before spawning so the
/// CLI updater does not open a terminal window or steal focus. Falls back to the
/// cached result in `%APPDATA%\akita-shell\cache\quotas.json` on failure.
pub fn fetch_antigravity_quota() -> ProviderQuota {
    if let Err(err) = touch_antigravity_timestamp() {
        debug!("failed to touch antigravity timestamp: {err}");
    }

    let exe = find_agy_cli();
    let mut cmd = Command::new(&exe);
    cmd.args(["usage", "--json"])
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    match cmd.output() {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            match parse_antigravity_usage(&stdout) {
                Ok(quota) => {
                    update_cached_provider(&quota);
                    return quota;
                }
                Err(err) => {
                    warn!("failed to parse agy usage output: {err}");
                }
            }
        }
        Ok(output) => {
            debug!("agy usage exited with status {}", output.status);
        }
        Err(err) => {
            debug!("failed to spawn agy usage: {err}");
        }
    }

    if let Some(cached) = load_cached_provider("Antigravity") {
        return ProviderQuota {
            status_note: Some("cached".to_owned()),
            ..cached
        };
    }

    ProviderQuota {
        provider: "Antigravity".to_owned(),
        windows: Vec::new(),
        status_note: Some("unavailable".to_owned()),
    }
}

/// Reads the newest Claude `plan-usage-history.json` from `%APPDATA%\Claude-Data\*`
/// and `%USERPROFILE%\.claude`.
pub fn read_claude_quota() -> Option<ProviderQuota> {
    let mut candidates = Vec::new();
    if let Some(appdata) = dirs::config_dir() {
        candidates.push(appdata.join("Claude-Data"));
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".claude"));
    }

    let newest = find_newest_plan_history(&candidates)?;
    let content = fs::read_to_string(&newest).ok()?;
    parse_claude_usage(&content).ok()
}

fn find_newest_plan_history(roots: &[PathBuf]) -> Option<PathBuf> {
    let mut files = Vec::new();
    for root in roots {
        if !root.exists() {
            continue;
        }
        let direct = root.join("plan-usage-history.json");
        if direct.is_file() {
            files.push(direct);
        }
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let nested = path.join("plan-usage-history.json");
                    if nested.is_file() {
                        files.push(nested);
                    }
                }
            }
        }
    }

    files.into_iter().max_by_key(|p| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH)
    })
}

/// Reads Codex/OpenCode usage JSON if a local usage file exists.
pub fn read_codex_quota() -> Option<ProviderQuota> {
    let home = dirs::home_dir()?;
    let candidates = [
        home.join(".codex").join("usage.json"),
        home.join(".local")
            .join("share")
            .join("opencode")
            .join("usage.json"),
    ];
    for path in candidates {
        if path.is_file()
            && let Ok(content) = fs::read_to_string(&path)
            && let Ok(quota) = parse_codex_usage(&content)
        {
            return Some(quota);
        }
    }
    None
}

/// Collects quotas from all configured/available providers and caches the summary.
pub fn collect_all_quotas() -> AiQuotaSummary {
    let mut providers = Vec::new();
    providers.push(fetch_antigravity_quota());

    if let Some(claude) = read_claude_quota() {
        providers.push(claude);
    } else if let Some(cached) = load_cached_provider("Claude") {
        providers.push(ProviderQuota {
            status_note: Some("cached".to_owned()),
            ..cached
        });
    }

    if let Some(codex) = read_codex_quota() {
        providers.push(codex);
    }

    let summary = AiQuotaSummary {
        providers,
        updated_at: Some(Utc::now()),
    };
    save_cached_summary(&summary);
    summary
}

fn load_cached_summary() -> Option<AiQuotaSummary> {
    let path = quotas_cache_path()?;
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

fn load_cached_provider(provider: &str) -> Option<ProviderQuota> {
    let summary = load_cached_summary()?;
    summary
        .providers
        .into_iter()
        .find(|p| p.provider.eq_ignore_ascii_case(provider))
}

fn save_cached_summary(summary: &AiQuotaSummary) {
    let Some(path) = quotas_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return;
    }
    if let Ok(json) = serde_json::to_string_pretty(summary) {
        let _ = fs::write(path, json);
    }
}

fn update_cached_provider(quota: &ProviderQuota) {
    let mut summary = load_cached_summary().unwrap_or_default();
    if let Some(existing) = summary
        .providers
        .iter_mut()
        .find(|p| p.provider.eq_ignore_ascii_case(&quota.provider))
    {
        *existing = quota.clone();
    } else {
        summary.providers.push(quota.clone());
    }
    summary.updated_at = Some(Utc::now());
    save_cached_summary(&summary);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_timestamp_file_writes_epoch_seconds() {
        let dir = std::env::temp_dir().join("akita_ai_runtime_ts_test");
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("antigravity-cli").join("last_check.timestamp");

        touch_timestamp_file(&path).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        let parsed: u64 = raw.trim().parse().unwrap();
        assert!(parsed > 1_700_000_000);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_newest_plan_history_picks_most_recent_file() {
        let dir = std::env::temp_dir().join("akita_ai_runtime_claude_test");
        let _ = fs::remove_dir_all(&dir);
        let profile_a = dir.join("Claude-Data").join("profile-a");
        let profile_b = dir.join("Claude-Data").join("profile-b");
        fs::create_dir_all(&profile_a).unwrap();
        fs::create_dir_all(&profile_b).unwrap();

        let file_a = profile_a.join("plan-usage-history.json");
        let file_b = profile_b.join("plan-usage-history.json");
        fs::write(&file_a, "{}").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(25));
        fs::write(&file_b, "{}").unwrap();

        let found = find_newest_plan_history(&[dir.join("Claude-Data")]).unwrap();
        assert_eq!(found, file_b);

        let _ = fs::remove_dir_all(&dir);
    }
}
