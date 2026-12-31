//! Quota collection from local CLI tools, history files, and cache.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use akita_ai_core::quotas::{
    parse_antigravity_usage, parse_claude_usage, parse_codex_usage, parse_opencode_go_usage,
};
use akita_core::state::{AiQuotaSummary, ProviderQuota};
use chrono::Utc;
use serde_json::Value;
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

const OPENCODE_GO_USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";
const OPENCODE_POLL_INTERVAL: Duration = Duration::from_secs(180);
const CODEX_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const CODEX_POLL_INTERVAL: Duration = Duration::from_secs(180);

fn is_valid_api_key(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() < 8 {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    !matches!(lower.as_str(), "no-key" | "none" | "local" | "placeholder" | "changeme")
        && !trimmed.chars().any(char::is_control)
}

fn extract_opencode_key_from_auth_json(raw: &str) -> Option<String> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let obj = val.as_object()?;
    for section in ["opencode-go", "opencode", "opencode-zen", "go"] {
        if let Some(entry) = obj.get(section) {
            if let Some(s) = entry.as_str()
                && is_valid_api_key(s)
            {
                return Some(s.trim().to_owned());
            }
            if let Some(sub) = entry.as_object() {
                for field in ["key", "apiKey", "api_key", "token", "access"] {
                    if let Some(s) = sub.get(field).and_then(Value::as_str)
                        && is_valid_api_key(s)
                    {
                        return Some(s.trim().to_owned());
                    }
                }
            }
        }
    }
    for field in ["apiKey", "api_key", "key"] {
        if let Some(s) = obj.get(field).and_then(Value::as_str)
            && is_valid_api_key(s)
        {
            return Some(s.trim().to_owned());
        }
    }
    None
}

fn extract_opencode_key_from_config_json(raw: &str) -> Option<String> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let providers = val.get("provider")?.as_object()?;
    for name in ["opencode-go", "opencode", "opencode-zen"] {
        if let Some(s) = providers
            .get(name)
            .and_then(|p| p.get("options"))
            .and_then(|o| o.get("apiKey").or_else(|| o.get("api_key")))
            .and_then(Value::as_str)
            && is_valid_api_key(s)
        {
            return Some(s.trim().to_owned());
        }
    }
    None
}

fn extract_opencode_key_from_export_json(raw: &str) -> Option<String> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let items = val.as_array()?;
    let mut fallback: Option<String> = None;
    for item in items {
        let integration = item
            .get("integrationID")
            .or_else(|| item.get("integrationId"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if !integration.contains("opencode") && integration != "go" {
            continue;
        }
        let Some(v) = item.get("value").and_then(Value::as_object) else {
            continue;
        };
        let token = ["access", "accessToken", "access_token", "apiKey", "key", "token"]
            .iter()
            .find_map(|k| v.get(*k).and_then(Value::as_str))
            .filter(|s| is_valid_api_key(s))
            .map(|s| s.trim().to_owned());
        if let Some(tok) = token {
            if item.get("active").and_then(Value::as_bool).unwrap_or(false) {
                return Some(tok);
            }
            if fallback.is_none() {
                fallback = Some(tok);
            }
        }
    }
    fallback
}

fn find_opencode_cli() -> PathBuf {
    if let Some(local) = dirs::data_local_dir() {
        let winget_links = local.join("Microsoft").join("WinGet").join("Links").join("opencode.exe");
        if winget_links.is_file() {
            return winget_links;
        }
    }
    if let Some(home) = dirs::home_dir() {
        let local_bin = home.join(".opencode").join("bin").join("opencode.exe");
        if local_bin.is_file() {
            return local_bin;
        }
    }
    PathBuf::from("opencode")
}

fn read_opencode_key_from_cli_export() -> Option<String> {
    let exe = find_opencode_cli();
    let mut cmd = Command::new(exe);
    cmd.args(["auth", "export"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().ok()?;
    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    extract_opencode_key_from_export_json(&raw)
}

/// Resolves the `OpenCode` Go API key from `OPENCODE_API_KEY` / `OPENCODE_GO_API_KEY`,
/// local `OpenCode` credential/config files, or `opencode auth export` without logging secrets.
fn read_opencode_api_key() -> Option<String> {
    for env_name in ["OPENCODE_API_KEY", "OPENCODE_GO_API_KEY"] {
        if let Ok(val) = std::env::var(env_name)
            && is_valid_api_key(&val)
        {
            return Some(val.trim().to_owned());
        }
    }

    let mut auth_paths = Vec::new();
    let mut config_paths = Vec::new();
    if let Some(home) = dirs::home_dir() {
        auth_paths.push(home.join(".local").join("share").join("opencode").join("auth.json"));
        auth_paths.push(home.join(".opencode").join("auth.json"));
        config_paths.push(home.join(".config").join("opencode").join("opencode.json"));
    }
    if let Some(appdata) = dirs::config_dir() {
        auth_paths.push(appdata.join("opencode").join("auth.json"));
        config_paths.push(appdata.join("opencode").join("opencode.json"));
    }
    if let Some(local) = dirs::data_local_dir() {
        auth_paths.push(local.join("opencode").join("auth.json"));
    }

    for path in auth_paths {
        if let Ok(content) = fs::read_to_string(&path)
            && let Some(key) = extract_opencode_key_from_auth_json(&content)
        {
            return Some(key);
        }
    }
    for path in config_paths {
        if let Ok(content) = fs::read_to_string(&path)
            && let Some(key) = extract_opencode_key_from_config_json(&content)
        {
            return Some(key);
        }
    }

    read_opencode_key_from_cli_export()
}

/// Fetches `OpenCode` Go quota (`rolling5h`, `weekly`, `monthly`) with a 3-minute
/// in-memory cooldown and disk cache fallback.
///
/// Fails silently (`None`) if no API key is configured or network is unavailable,
/// and passes the bearer token via `curl` stdin config (`-K -`) so the secret never
/// appears in process arguments or logs.
pub fn fetch_opencode_go_quota() -> Option<ProviderQuota> {
    type CacheEntry = (Instant, Option<ProviderQuota>);
    static CACHE: OnceLock<Mutex<Option<CacheEntry>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));

    if let Ok(guard) = cache.lock()
        && let Some((ts, cached)) = guard.as_ref()
        && ts.elapsed() < OPENCODE_POLL_INTERVAL
    {
        return cached.clone();
    }

    let Some(api_key) = read_opencode_api_key() else {
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((Instant::now(), None));
        }
        return None;
    };

    let mut cmd = Command::new("curl.exe");
    cmd.args(["-sSL", "--max-time", "6", "-K", "-", OPENCODE_GO_USAGE_URL])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let fetched = cmd.spawn().ok().and_then(|mut child| {
        if let Some(mut stdin) = child.stdin.take() {
            let escaped = api_key.replace('\\', "\\\\").replace('"', "\\\"");
            let _ = writeln!(stdin, "header = \"Authorization: Bearer {escaped}\"");
            let _ = writeln!(stdin, "header = \"Accept: application/json\"");
        }
        let output = child.wait_with_output().ok()?;
        if !output.status.success() || output.stdout.is_empty() {
            return None;
        }
        let body = String::from_utf8_lossy(&output.stdout);
        parse_opencode_go_usage(&body).ok()
    });

    let result = if let Some(quota) = fetched {
        update_cached_provider(&quota);
        Some(quota)
    } else {
        load_cached_provider("OpenCode Go").map(|cached| ProviderQuota {
            status_note: Some("cached".to_owned()),
            ..cached
        })
    };

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), result.clone()));
    }
    result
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct CodexAuth {
    access_token: String,
    account_id: Option<String>,
}

fn extract_codex_auth_from_json(raw: &str) -> Option<CodexAuth> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let tokens = val.get("tokens");
    let access = tokens
        .and_then(|t| t.get("access_token"))
        .or_else(|| val.get("access_token"))
        .and_then(Value::as_str)?;
    if !is_valid_api_key(access) {
        return None;
    }
    let account_id = tokens
        .and_then(|t| t.get("account_id"))
        .or_else(|| val.get("account_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .map(ToOwned::to_owned);

    Some(CodexAuth {
        access_token: access.trim().to_owned(),
        account_id,
    })
}

fn codex_home_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("CODEX_HOME") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    dirs::home_dir().map(|home| home.join(".codex"))
}

/// Reads the ChatGPT OAuth tokens written by `codex login` from
/// `%USERPROFILE%\.codex\auth.json` (or `$CODEX_HOME/auth.json`).
fn read_codex_auth() -> Option<CodexAuth> {
    let mut candidates = Vec::new();
    if let Some(home) = codex_home_dir() {
        candidates.push(home.join("auth.json"));
    }
    if let Some(config) = dirs::config_dir() {
        candidates.push(config.join("codex").join("auth.json"));
    }
    for path in candidates {
        if let Ok(raw) = fs::read_to_string(&path)
            && let Some(auth) = extract_codex_auth_from_json(&raw)
        {
            return Some(auth);
        }
    }
    None
}

/// Fetches Codex (ChatGPT plan) quota from `GET https://chatgpt.com/backend-api/wham/usage`
/// using the local `codex login` credentials, with a 3-minute in-memory cooldown and
/// disk cache fallback.
///
/// Passes the bearer token and account id via `curl` stdin config (`-K -`) so the secret
/// never appears in process arguments or logs. Returns `None` if Codex is not logged in
/// and no cached provider exists.
pub fn fetch_codex_quota() -> Option<ProviderQuota> {
    type CacheEntry = (Instant, Option<ProviderQuota>);
    static CACHE: OnceLock<Mutex<Option<CacheEntry>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));

    if let Ok(guard) = cache.lock()
        && let Some((ts, cached)) = guard.as_ref()
        && ts.elapsed() < CODEX_POLL_INTERVAL
    {
        return cached.clone();
    }

    let fetched = read_codex_auth().and_then(|auth| {
        let mut cmd = Command::new("curl.exe");
        cmd.args(["-sSL", "--max-time", "8", "-K", "-", CODEX_USAGE_URL])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        cmd.spawn().ok().and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                let escaped_token = auth.access_token.replace('\\', "\\\\").replace('"', "\\\"");
                let _ = writeln!(stdin, "header = \"Authorization: Bearer {escaped_token}\"");
                if let Some(account_id) = auth.account_id.as_deref() {
                    let escaped_account = account_id.replace('\\', "\\\\").replace('"', "\\\"");
                    let _ = writeln!(stdin, "header = \"ChatGPT-Account-Id: {escaped_account}\"");
                }
                let _ = writeln!(stdin, "header = \"Accept: application/json\"");
            }
            let output = child.wait_with_output().ok()?;
            if !output.status.success() || output.stdout.is_empty() {
                return None;
            }
            let body = String::from_utf8_lossy(&output.stdout);
            parse_codex_usage(&body).ok()
        })
    });

    let result = if let Some(quota) = fetched {
        update_cached_provider(&quota);
        Some(quota)
    } else {
        load_cached_provider("Codex").map(|cached| ProviderQuota {
            status_note: Some("cached".to_owned()),
            ..cached
        })
    };

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), result.clone()));
    }
    result
}

/// Reads Codex usage from the live ChatGPT backend (preferred), falling back to
/// legacy local `usage.json` files when offline and no cache exists.
pub fn read_codex_quota() -> Option<ProviderQuota> {
    if let Some(quota) = fetch_codex_quota() {
        return Some(quota);
    }
    let home = dirs::home_dir()?;
    let candidates = [
        codex_home_dir().map(|dir| dir.join("usage.json")),
        Some(
            home.join(".local")
                .join("share")
                .join("opencode")
                .join("usage.json"),
        ),
    ];
    for path in candidates.into_iter().flatten() {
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

    #[test]
    fn extracts_codex_auth_tokens_and_ignores_missing_oauth() {
        let raw = r#"{
            "auth_mode": "chatgpt",
            "OPENAI_API_KEY": null,
            "tokens": {
                "access_token": "eyJhbGciOiJSUzI1NiJ9.payload.signature",
                "refresh_token": "rt-secret",
                "account_id": "acct-1234"
            }
        }"#;
        let auth = extract_codex_auth_from_json(raw).expect("codex auth");
        assert_eq!(auth.access_token, "eyJhbGciOiJSUzI1NiJ9.payload.signature");
        assert_eq!(auth.account_id.as_deref(), Some("acct-1234"));

        let api_key_only = r#"{"auth_mode":"apikey","OPENAI_API_KEY":"sk-test-1234567890","tokens":null}"#;
        assert!(extract_codex_auth_from_json(api_key_only).is_none());

        let bad = r#"{"tokens":{"access_token":"short","account_id":"acct"}}"#;
        assert!(extract_codex_auth_from_json(bad).is_none());

        let control = r#"{"tokens":{"access_token":"valid-token-1234\nEvil","account_id":"acct"}}"#;
        assert!(extract_codex_auth_from_json(control).is_none());
    }

    #[test]
    fn extracts_opencode_api_key_and_rejects_placeholders() {
        let auth = r#"{"opencode-go":{"type":"api","key":"sk-oc-test-12345678"}}"#;
        assert_eq!(
            extract_opencode_key_from_auth_json(auth).as_deref(),
            Some("sk-oc-test-12345678")
        );

        let cfg = r#"{"provider":{"opencode":{"options":{"apiKey":"sk-oc-cfg-87654321"}}}}"#;
        assert_eq!(
            extract_opencode_key_from_config_json(cfg).as_deref(),
            Some("sk-oc-cfg-87654321")
        );

        let placeholder = r#"{"opencode-go":{"key":"no-key"}}"#;
        assert!(extract_opencode_key_from_auth_json(placeholder).is_none());

        let exported = r#"[{"id":"1","integrationID":"opencode","active":true,"value":{"type":"oauth","access":"oc-live-access-token-123456"}}]"#;
        assert_eq!(
            extract_opencode_key_from_export_json(exported).as_deref(),
            Some("oc-live-access-token-123456")
        );
    }
}
