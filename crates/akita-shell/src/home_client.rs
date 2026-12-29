//! Lightweight native HTTP/1.1 client for Kairos 24/7 Reminders sync and legacy `home-dashboard`
//! (`http://127.0.0.1:47800`) stats/fallback.
//!
//! Runs natively in Rust so `WebView2`'s `about:blank` origin never hits CORS blocks.
//! When `kairos_url` and `kairos_token` are configured in `config.toml`, reminders sync against
//! Kairos with `Authorization: Bearer <token>`, `ETag` / `If-None-Match` (`304 Not Modified`),
//! and persistent local offline caching in `%APPDATA%\mado\reminders-cache.json`.

use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use akita_core::config::AkitaConfig;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::warn;

const HOME_TIMEOUT: Duration = Duration::from_millis(2000);
const KAIROS_TIMEOUT: Duration = Duration::from_millis(3500);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Selects the active reminders backend: Kairos 24/7 when both `kairos_url` and `kairos_token`
/// are configured, or legacy `home_server` fallback otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemindersSource {
    pub home_server: String,
    pub kairos_url: String,
    pub kairos_token: String,
}

impl RemindersSource {
    /// Constructs a [`RemindersSource`] from [`AkitaConfig`].
    pub fn from_config(config: &AkitaConfig) -> Self {
        Self {
            home_server: config.home_server.trim().trim_end_matches('/').to_owned(),
            kairos_url: config.kairos_url.trim().trim_end_matches('/').to_owned(),
            kairos_token: config.kairos_token.trim().to_owned(),
        }
    }

    /// Returns `true` when Kairos 24/7 sync is enabled (both URL and Bearer token are non-empty).
    pub fn use_kairos(&self) -> bool {
        !self.kairos_url.is_empty() && !self.kairos_token.is_empty()
    }

    fn source_kind(&self) -> &'static str {
        if self.use_kairos() {
            "kairos"
        } else {
            "home_server"
        }
    }

    fn active_url(&self) -> &str {
        if self.use_kairos() {
            &self.kairos_url
        } else {
            &self.home_server
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedUrl {
    https: bool,
    host: String,
    port: u16,
    base_path: String,
}

#[derive(Debug, Clone)]
struct HttpResponse {
    status: u16,
    etag: Option<String>,
    body: Vec<u8>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct RemindersCacheFile {
    #[serde(default)]
    source_kind: String,
    #[serde(default)]
    source_url: String,
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    updated_at_ms: i64,
    #[serde(default)]
    todos: Vec<Value>,
}

#[derive(Debug, Default)]
struct RemindersCacheState {
    loaded_from_disk: bool,
    has_data: bool,
    file: RemindersCacheFile,
}

fn cache_state() -> &'static Mutex<RemindersCacheState> {
    static CACHE: OnceLock<Mutex<RemindersCacheState>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(RemindersCacheState::default()))
}

fn reminders_cache_path() -> Option<PathBuf> {
    dirs::config_dir().map(|base| base.join("mado").join("reminders-cache.json"))
}

fn ensure_cache_loaded(state: &mut RemindersCacheState, path: Option<&Path>) {
    if state.loaded_from_disk {
        return;
    }
    state.loaded_from_disk = true;
    let Some(path) = path else {
        return;
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    if let Ok(parsed) = serde_json::from_str::<RemindersCacheFile>(&raw) {
        state.file = parsed;
        state.has_data = true;
    }
}

fn persist_cache_file(file: &RemindersCacheFile, path: Option<&Path>) {
    let Some(path) = path else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let Ok(bytes) = serde_json::to_vec_pretty(file) else {
        return;
    };
    let tmp_path = path.with_extension("json.tmp");
    if fs::write(&tmp_path, &bytes).is_ok() && fs::rename(&tmp_path, path).is_ok() {
        return;
    }
    let _ = fs::remove_file(&tmp_path);
    let _ = fs::write(path, &bytes);
}

fn update_cache(src: &RemindersSource, todos: Vec<Value>, etag: Option<String>) {
    let path = reminders_cache_path();
    let Ok(mut guard) = cache_state().lock() else {
        return;
    };
    ensure_cache_loaded(&mut guard, path.as_deref());
    guard.file = RemindersCacheFile {
        source_kind: src.source_kind().to_owned(),
        source_url: src.active_url().to_owned(),
        etag,
        updated_at_ms: chrono::Utc::now().timestamp_millis(),
        todos,
    };
    guard.has_data = true;
    let snapshot = guard.file.clone();
    drop(guard);
    persist_cache_file(&snapshot, path.as_deref());
}

fn invalidate_cached_etag(src: &RemindersSource) {
    let path = reminders_cache_path();
    let Ok(mut guard) = cache_state().lock() else {
        return;
    };
    ensure_cache_loaded(&mut guard, path.as_deref());
    if guard.has_data && guard.file.source_kind == src.source_kind() {
        guard.file.etag = None;
    }
}

fn get_cached_etag(src: &RemindersSource) -> Option<String> {
    let path = reminders_cache_path();
    let Ok(mut guard) = cache_state().lock() else {
        return None;
    };
    ensure_cache_loaded(&mut guard, path.as_deref());
    if guard.has_data
        && guard.file.source_kind == src.source_kind()
        && guard.file.source_url == src.active_url()
    {
        guard.file.etag.clone()
    } else {
        None
    }
}

fn get_cached_todos_for_source(src: &RemindersSource) -> Option<Vec<Value>> {
    let path = reminders_cache_path();
    let Ok(mut guard) = cache_state().lock() else {
        return None;
    };
    ensure_cache_loaded(&mut guard, path.as_deref());
    if guard.has_data && guard.file.source_kind == src.source_kind() {
        Some(guard.file.todos.clone())
    } else {
        None
    }
}

fn cached_or_error_payload(src: &RemindersSource) -> Value {
    if let Some(todos) = get_cached_todos_for_source(src) {
        json!({
            "ok": true,
            "todos": todos,
            "cached": true,
            "source": src.source_kind(),
        })
    } else {
        json!({
            "ok": false,
            "todos": [],
            "cached": false,
            "source": src.source_kind(),
        })
    }
}

/// Immediately reads the persisted offline reminders cache (no network I/O).
///
/// Useful at startup so the UI never starts blank while the first sync is in flight.
pub fn load_cached_todos(src: &RemindersSource) -> Value {
    cached_or_error_payload(src)
}

fn parse_url(base_url: &str, default_http_port: u16) -> Option<ParsedUrl> {
    let trimmed = base_url.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        (false, trimmed)
    };

    let default_port = if https { 443 } else { default_http_port };
    let (authority, base_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/').to_owned()),
        None => (rest, String::new()),
    };
    if authority.is_empty() {
        return None;
    }

    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let close = bracketed.find(']')?;
        let host = bracketed[..close].to_owned();
        let after = &bracketed[close + 1..];
        let port = after
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        (host, port)
    } else if let Some((h, p)) = authority.rsplit_once(':')
        && let Ok(port) = p.parse::<u16>()
    {
        (h.to_owned(), port)
    } else {
        (authority.to_owned(), default_port)
    };

    if host.is_empty() {
        return None;
    }

    Some(ParsedUrl {
        https,
        host,
        port,
        base_path,
    })
}

fn join_path(base_path: &str, path: &str) -> String {
    let base = base_path.trim_end_matches('/');
    let sub = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    if base.is_empty() {
        sub
    } else {
        format!("{base}{sub}")
    }
}

fn decode_chunked(mut body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(pos) = body.windows(2).position(|w| w == b"\r\n") {
        let size_str = std::str::from_utf8(&body[..pos])
            .unwrap_or("0")
            .split(';')
            .next()
            .unwrap_or("0")
            .trim();
        let Ok(chunk_len) = usize::from_str_radix(size_str, 16) else {
            break;
        };
        body = &body[pos + 2..];
        if chunk_len == 0 || chunk_len > body.len() {
            break;
        }
        out.extend_from_slice(&body[..chunk_len]);
        body = &body[chunk_len..];
        if body.starts_with(b"\r\n") {
            body = &body[2..];
        }
    }
    out
}

fn parse_http_response(mut raw: &[u8]) -> Option<HttpResponse> {
    loop {
        let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
        let header_str = std::str::from_utf8(&raw[..header_end]).ok()?;
        let status_line = header_str.lines().next().unwrap_or("");
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);

        // Skip intermediate 1xx responses (e.g. `100 Continue`).
        if (100..200).contains(&status) {
            raw = &raw[header_end + 4..];
            continue;
        }
        if status == 0 {
            return None;
        }

        let mut etag = None;
        let mut is_chunked = false;
        for line in header_str.lines().skip(1) {
            if let Some((name, val)) = line.split_once(':') {
                let lower = name.trim().to_ascii_lowercase();
                if lower == "etag" {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        etag = Some(trimmed.to_owned());
                    }
                } else if lower == "transfer-encoding"
                    && val.to_ascii_lowercase().contains("chunked")
                {
                    is_chunked = true;
                }
            }
        }

        let body_slice = &raw[header_end + 4..];
        let body = if status == 304 || status == 204 {
            Vec::new()
        } else if is_chunked {
            decode_chunked(body_slice)
        } else {
            body_slice.to_vec()
        };

        return Some(HttpResponse { status, etag, body });
    }
}

fn escape_curl_config_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn https_request_via_curl(
    url: &str,
    method: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    timeout: Duration,
) -> Option<HttpResponse> {
    let max_secs = timeout.as_secs().max(1);
    let mut cfg = format!(
        "url = \"{}\"\nrequest = \"{}\"\nmax-time = \"{}\"\n",
        escape_curl_config_value(url),
        escape_curl_config_value(method),
        max_secs,
    );
    for (k, v) in headers {
        let header_line = format!("{k}: {v}");
        cfg.push_str("header = \"");
        cfg.push_str(&escape_curl_config_value(&header_line));
        cfg.push_str("\"\n");
    }
    if let Some(payload) = body {
        cfg.push_str("header = \"Content-Type: application/json\"\n");
        cfg.push_str("data-raw = \"");
        cfg.push_str(&escape_curl_config_value(payload));
        cfg.push_str("\"\n");
    }

    let mut child = Command::new("curl.exe")
        .args(["-sS", "-i", "--http1.1", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    parse_http_response(&out.stdout)
}

fn http_request(
    base_url: &str,
    default_http_port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    timeout: Duration,
) -> Option<HttpResponse> {
    let parsed = parse_url(base_url, default_http_port)?;
    let full_path = join_path(&parsed.base_path, path);

    if parsed.https {
        let host_part = if parsed.host.contains(':') {
            format!("[{}]", parsed.host)
        } else {
            parsed.host.clone()
        };
        let full_url = if parsed.port == 443 {
            format!("https://{host_part}{full_path}")
        } else {
            format!("https://{host_part}:{}{full_path}", parsed.port)
        };
        return https_request_via_curl(&full_url, method, headers, body, timeout);
    }

    let addrs: Vec<_> = (parsed.host.as_str(), parsed.port)
        .to_socket_addrs()
        .ok()?
        .collect();
    let mut stream = None;
    for addr in addrs {
        if let Ok(s) = TcpStream::connect_timeout(&addr, timeout) {
            stream = Some(s);
            break;
        }
    }
    let mut stream = stream?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let host_header = if parsed.host.contains(':') {
        if parsed.port == 80 {
            format!("[{}]", parsed.host)
        } else {
            format!("[{}]:{}", parsed.host, parsed.port)
        }
    } else if parsed.port == 80 {
        parsed.host.clone()
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };

    let mut req = format!("{method} {full_path} HTTP/1.1\r\nHost: {host_header}\r\n");
    for (k, v) in headers {
        req.push_str(k);
        req.push_str(": ");
        req.push_str(v);
        req.push_str("\r\n");
    }
    if let Some(payload) = body {
        req.push_str("Content-Type: application/json\r\n");
        let _ = write!(req, "Content-Length: {}\r\n", payload.len());
    }
    req.push_str("Connection: close\r\n\r\n");
    if let Some(payload) = body {
        req.push_str(payload);
    }

    stream.write_all(req.as_bytes()).ok()?;

    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    if raw.is_empty() {
        return None;
    }
    parse_http_response(&raw)
}

fn home_http_json(base_url: &str, method: &str, path: &str, body: Option<&str>) -> Option<Value> {
    let resp = http_request(
        base_url,
        47800,
        method,
        path,
        &[("X-Home", "1")],
        body,
        HOME_TIMEOUT,
    )?;
    if !(200..300).contains(&resp.status) {
        return None;
    }
    if resp.body.is_empty() {
        return Some(Value::Null);
    }
    serde_json::from_slice(&resp.body).ok()
}

fn kairos_request(
    src: &RemindersSource,
    method: &str,
    path: &str,
    if_none_match: Option<&str>,
    body: Option<&str>,
) -> Option<HttpResponse> {
    let auth = format!("Bearer {}", src.kairos_token);
    let mut headers: Vec<(&str, &str)> = vec![
        ("Authorization", auth.as_str()),
        ("Accept", "application/json"),
    ];
    if let Some(etag) = if_none_match {
        headers.push(("If-None-Match", etag));
    }
    http_request(
        &src.kairos_url,
        80,
        method,
        path,
        &headers,
        body,
        KAIROS_TIMEOUT,
    )
}

fn query_nvidia_gpu_stats() -> Option<Value> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));

    if let Ok(guard) = cache.lock()
        && let Some((ts, val)) = guard.as_ref()
        && ts.elapsed() < Duration::from_millis(3000)
    {
        return Some(val.clone());
    }

    let out = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next()?.trim();
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() < 5 {
        return None;
    }

    let raw_name = parts[0];
    let short_name = raw_name
        .strip_prefix("NVIDIA GeForce ")
        .or_else(|| raw_name.strip_prefix("NVIDIA "))
        .unwrap_or(raw_name);
    let util = parts[1].parse::<f64>().ok()?.round();
    let temp = parts[2].parse::<f64>().ok().map(f64::round);
    let vram_used_gb = parts[3].parse::<f64>().ok()? / 1024.0;
    let vram_total_gb = parts[4].parse::<f64>().ok()? / 1024.0;

    let val = json!({
        "name": short_name,
        "util": util,
        "temp": temp,
        "vramUsed": vram_used_gb,
        "vramTotal": vram_total_gb
    });
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), val.clone()));
    }
    Some(val)
}

pub fn get_stats(base_url: &str) -> Value {
    let mut val = home_http_json(base_url, "GET", "/api/stats", None).unwrap_or(Value::Null);
    if let Some(obj) = val.as_object_mut() {
        let gpu_missing = obj
            .get("gpu")
            .and_then(Value::as_object)
            .and_then(|g| g.get("util"))
            .is_none_or(Value::is_null);
        if gpu_missing && let Some(gpu) = query_nvidia_gpu_stats() {
            obj.insert("gpu".to_owned(), gpu);
        }
    }
    val
}

fn is_ymd_hm(b: &[u8]) -> bool {
    b.len() >= 16
        && b[4] == b'-'
        && b[7] == b'-'
        && (b[10] == b'T' || b[10] == b' ')
        && b[13] == b':'
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
        && b[11..13].iter().all(u8::is_ascii_digit)
        && b[14..16].iter().all(u8::is_ascii_digit)
}

fn is_ymd(b: &[u8]) -> bool {
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
}

fn valid_due(s: &str) -> String {
    let trimmed = s.trim();
    let b = trimmed.as_bytes();
    if b.len() == 16 && is_ymd_hm(b) {
        if b[10] == b' ' {
            format!("{}T{}", &trimmed[..10], &trimmed[11..16])
        } else {
            trimmed.to_owned()
        }
    } else if is_ymd(b) {
        trimmed.to_owned()
    } else {
        String::new()
    }
}

fn normalize_due_from_kairos(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // RFC3339 timestamps with explicit timezone (`Z` or `±HH:MM`) are converted to local wall time
    // so Mado's calendar, overdue badge, and toast reminders match the user's local clock.
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return dt
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%dT%H:%M")
            .to_string();
    }
    let b = trimmed.as_bytes();
    if is_ymd_hm(b) {
        return format!("{}T{}", &trimmed[..10], &trimmed[11..16]);
    }
    if is_ymd(b) {
        return trimmed.to_owned();
    }
    trimmed.to_owned()
}

fn parse_created_timestamp(val: Option<&Value>) -> i64 {
    let Some(val) = val else {
        return 0;
    };
    if let Some(n) = val.as_i64() {
        return if n > 0 && n < 10_000_000_000 {
            n.saturating_mul(1000)
        } else {
            n
        };
    }
    let Some(s) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
        return 0;
    };
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return dt.timestamp_millis();
    }
    for fmt in [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
            return ndt.and_utc().timestamp_millis();
        }
    }
    0
}

fn map_kairos_reminder(r: &Value) -> Option<Value> {
    let id = match r.get("id")? {
        Value::String(s) if !s.trim().is_empty() => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let text = r.get("text").and_then(Value::as_str).unwrap_or("").to_owned();
    let done = r
        .get("done")
        .and_then(|v| v.as_bool().or_else(|| v.as_i64().map(|n| n != 0)))
        .unwrap_or(false);
    let due = r
        .get("due_at")
        .and_then(Value::as_str)
        .map_or_else(String::new, normalize_due_from_kairos);
    let created = parse_created_timestamp(r.get("created_at"));

    Some(json!({
        "id": id,
        "text": text,
        "done": done,
        "due": due,
        "created": created,
        "notified": false,
    }))
}

fn map_kairos_reminders_payload(val: &Value) -> Option<Vec<Value>> {
    let arr = val
        .get("reminders")
        .and_then(Value::as_array)
        .or_else(|| val.as_array())?;
    Some(arr.iter().filter_map(map_kairos_reminder).collect())
}

fn fetch_kairos_todos(src: &RemindersSource, use_etag: bool) -> Value {
    let cached_etag = if use_etag {
        get_cached_etag(src)
    } else {
        None
    };

    let Some(resp) = kairos_request(src, "GET", "/api/reminders", cached_etag.as_deref(), None)
    else {
        warn!(url = %src.kairos_url, "Kairos GET /api/reminders failed; serving offline cache");
        return cached_or_error_payload(src);
    };

    if resp.status == 304 {
        if let Some(todos) = get_cached_todos_for_source(src) {
            if let Some(new_etag) = resp.etag {
                update_cache(src, todos.clone(), Some(new_etag));
            }
            return json!({
                "ok": true,
                "todos": todos,
                "cached": false,
                "source": "kairos",
            });
        }
        // Cache was empty despite 304; retry unconditionally.
        return fetch_kairos_todos(src, false);
    }

    if (200..300).contains(&resp.status)
        && let Ok(parsed) = serde_json::from_slice::<Value>(&resp.body)
        && let Some(todos) = map_kairos_reminders_payload(&parsed)
    {
        update_cache(src, todos.clone(), resp.etag);
        return json!({
            "ok": true,
            "todos": todos,
            "cached": false,
            "source": "kairos",
        });
    }

    warn!(
        url = %src.kairos_url,
        status = resp.status,
        "Kairos GET /api/reminders returned unexpected response; serving offline cache"
    );
    cached_or_error_payload(src)
}

fn kairos_replace_in_cache(src: &RemindersSource, mapped: Value) -> Option<Vec<Value>> {
    let mut todos = get_cached_todos_for_source(src)?;
    let target_id = mapped.get("id").and_then(Value::as_str).unwrap_or("");
    let slot = todos
        .iter_mut()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(target_id))?;
    *slot = mapped;
    update_cache(src, todos.clone(), None);
    Some(todos)
}

fn kairos_upsert_in_cache(src: &RemindersSource, mapped: Value) -> Option<Vec<Value>> {
    let mut todos = get_cached_todos_for_source(src)?;
    let target_id = mapped.get("id").and_then(Value::as_str).unwrap_or("");
    if let Some(slot) = todos
        .iter_mut()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(target_id))
    {
        *slot = mapped;
    } else {
        todos.push(mapped);
    }
    update_cache(src, todos.clone(), None);
    Some(todos)
}

fn kairos_remove_from_cache(src: &RemindersSource, id: &str) -> Option<Vec<Value>> {
    let mut todos = get_cached_todos_for_source(src)?;
    todos.retain(|item| item.get("id").and_then(Value::as_str) != Some(id));
    update_cache(src, todos.clone(), None);
    Some(todos)
}

fn kairos_todo_add(src: &RemindersSource, text: &str, due: &str) -> Value {
    let trimmed: String = text.trim().chars().take(300).collect();
    if trimmed.is_empty() {
        return fetch_kairos_todos(src, true);
    }
    let due_clean = valid_due(due);
    let due_at = if due_clean.is_empty() {
        Value::Null
    } else {
        Value::String(due_clean)
    };
    let Ok(body) = serde_json::to_string(&json!({
        "text": trimmed,
        "due_at": due_at,
    })) else {
        return cached_or_error_payload(src);
    };

    let Some(resp) = kairos_request(src, "POST", "/api/reminders", None, Some(&body)) else {
        warn!(url = %src.kairos_url, "Kairos POST /api/reminders failed");
        return cached_or_error_payload(src);
    };

    if !(200..300).contains(&resp.status) {
        warn!(url = %src.kairos_url, status = resp.status, "Kairos POST /api/reminders rejected");
        return cached_or_error_payload(src);
    }

    invalidate_cached_etag(src);
    let created_mapped = serde_json::from_slice::<Value>(&resp.body)
        .ok()
        .and_then(|v| v.get("reminder").cloned().or(Some(v)))
        .and_then(|r| map_kairos_reminder(&r));

    // Fetch authoritative list (and fresh ETag) so server-assigned ordering/position is reflected.
    if let Some(get_resp) = kairos_request(src, "GET", "/api/reminders", None, None)
        && (200..300).contains(&get_resp.status)
        && let Ok(parsed) = serde_json::from_slice::<Value>(&get_resp.body)
        && let Some(todos) = map_kairos_reminders_payload(&parsed)
    {
        update_cache(src, todos.clone(), get_resp.etag);
        return json!({
            "ok": true,
            "todos": todos,
            "cached": false,
            "source": "kairos",
        });
    }

    if let Some(mapped) = created_mapped {
        let todos = kairos_upsert_in_cache(src, mapped.clone()).unwrap_or_else(|| {
            let list = vec![mapped];
            update_cache(src, list.clone(), None);
            list
        });
        return json!({
            "ok": true,
            "todos": todos,
            "cached": false,
            "source": "kairos",
        });
    }

    cached_or_error_payload(src)
}

fn kairos_todo_update(src: &RemindersSource, id: &str, text: &str, due: &str) -> Value {
    let trimmed: String = text.trim().chars().take(300).collect();
    if trimmed.is_empty() {
        return fetch_kairos_todos(src, true);
    }
    let Ok(num_id) = id.trim().parse::<i64>() else {
        return fetch_kairos_todos(src, true);
    };
    let due_clean = valid_due(due);
    let due_at = if due_clean.is_empty() {
        Value::Null
    } else {
        Value::String(due_clean)
    };
    let Ok(body) = serde_json::to_string(&json!({
        "text": trimmed,
        "due_at": due_at,
    })) else {
        return cached_or_error_payload(src);
    };

    let path = format!("/api/reminders/{num_id}");
    let Some(resp) = kairos_request(src, "PATCH", &path, None, Some(&body)) else {
        warn!(url = %src.kairos_url, id = num_id, "Kairos PATCH /api/reminders/:id failed");
        return cached_or_error_payload(src);
    };
    if !(200..300).contains(&resp.status) {
        warn!(
            url = %src.kairos_url,
            id = num_id,
            status = resp.status,
            "Kairos PATCH /api/reminders/:id rejected"
        );
        return cached_or_error_payload(src);
    }

    invalidate_cached_etag(src);
    if let Ok(v) = serde_json::from_slice::<Value>(&resp.body)
        && let Some(rem) = v.get("reminder").cloned().or(Some(v))
        && let Some(mapped) = map_kairos_reminder(&rem)
        && let Some(todos) = kairos_replace_in_cache(src, mapped)
    {
        return json!({
            "ok": true,
            "todos": todos,
            "cached": false,
            "source": "kairos",
        });
    }

    fetch_kairos_todos(src, false)
}

fn kairos_todo_toggle(src: &RemindersSource, id: &str) -> Value {
    let Ok(num_id) = id.trim().parse::<i64>() else {
        return fetch_kairos_todos(src, true);
    };
    let id_str = num_id.to_string();

    let mut current_done = get_cached_todos_for_source(src).and_then(|list| {
        list.iter()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(id_str.as_str()))
            .and_then(|item| item.get("done").and_then(Value::as_bool))
    });

    if current_done.is_none() {
        let fetched = fetch_kairos_todos(src, false);
        current_done = fetched
            .get("todos")
            .and_then(Value::as_array)
            .and_then(|list| {
                list.iter()
                    .find(|item| item.get("id").and_then(Value::as_str) == Some(id_str.as_str()))
                    .and_then(|item| item.get("done").and_then(Value::as_bool))
            });
    }

    let Some(was_done) = current_done else {
        return cached_or_error_payload(src);
    };

    let Ok(body) = serde_json::to_string(&json!({ "done": !was_done })) else {
        return cached_or_error_payload(src);
    };
    let path = format!("/api/reminders/{num_id}");
    let Some(resp) = kairos_request(src, "PATCH", &path, None, Some(&body)) else {
        warn!(url = %src.kairos_url, id = num_id, "Kairos PATCH toggle failed");
        return cached_or_error_payload(src);
    };
    if !(200..300).contains(&resp.status) {
        warn!(
            url = %src.kairos_url,
            id = num_id,
            status = resp.status,
            "Kairos PATCH toggle rejected"
        );
        return cached_or_error_payload(src);
    }

    invalidate_cached_etag(src);
    if let Ok(v) = serde_json::from_slice::<Value>(&resp.body)
        && let Some(rem) = v.get("reminder").cloned().or(Some(v))
        && let Some(mapped) = map_kairos_reminder(&rem)
        && let Some(todos) = kairos_replace_in_cache(src, mapped)
    {
        return json!({
            "ok": true,
            "todos": todos,
            "cached": false,
            "source": "kairos",
        });
    }

    fetch_kairos_todos(src, false)
}

fn kairos_todo_delete(src: &RemindersSource, id: &str) -> Value {
    let Ok(num_id) = id.trim().parse::<i64>() else {
        return fetch_kairos_todos(src, true);
    };
    let id_str = num_id.to_string();
    let path = format!("/api/reminders/{num_id}");
    let Some(resp) = kairos_request(src, "DELETE", &path, None, None) else {
        warn!(url = %src.kairos_url, id = num_id, "Kairos DELETE /api/reminders/:id failed");
        return cached_or_error_payload(src);
    };
    if !(200..300).contains(&resp.status) {
        warn!(
            url = %src.kairos_url,
            id = num_id,
            status = resp.status,
            "Kairos DELETE /api/reminders/:id rejected"
        );
        return cached_or_error_payload(src);
    }

    invalidate_cached_etag(src);
    if let Some(todos) = kairos_remove_from_cache(src, &id_str) {
        return json!({
            "ok": true,
            "todos": todos,
            "cached": false,
            "source": "kairos",
        });
    }

    fetch_kairos_todos(src, false)
}

fn kairos_todo_reorder(src: &RemindersSource, order: &[String]) -> Value {
    let ids: Vec<i64> = order
        .iter()
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .collect();
    if ids.is_empty() {
        return fetch_kairos_todos(src, true);
    }
    let Ok(body) = serde_json::to_string(&json!({ "ids": ids })) else {
        return cached_or_error_payload(src);
    };

    let Some(resp) = kairos_request(src, "PUT", "/api/reminders/reorder", None, Some(&body)) else {
        warn!(url = %src.kairos_url, "Kairos PUT /api/reminders/reorder failed");
        return cached_or_error_payload(src);
    };
    if !(200..300).contains(&resp.status) {
        warn!(
            url = %src.kairos_url,
            status = resp.status,
            "Kairos PUT /api/reminders/reorder rejected"
        );
        return cached_or_error_payload(src);
    }

    invalidate_cached_etag(src);
    if let Ok(parsed) = serde_json::from_slice::<Value>(&resp.body)
        && let Some(todos) = map_kairos_reminders_payload(&parsed)
    {
        update_cache(src, todos.clone(), resp.etag);
        return json!({
            "ok": true,
            "todos": todos,
            "cached": false,
            "source": "kairos",
        });
    }

    fetch_kairos_todos(src, false)
}

fn home_edit_todos<F>(src: &RemindersSource, f: F) -> Value
where
    F: FnOnce(&mut Vec<Value>),
{
    let Some(mut data) = home_http_json(&src.home_server, "GET", "/api/data", None) else {
        return cached_or_error_payload(src);
    };
    let mut todos = data
        .get("todos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    f(&mut todos);
    if let Some(obj) = data.as_object_mut() {
        obj.insert("todos".to_owned(), Value::Array(todos.clone()));
    }
    let Ok(body) = serde_json::to_string(&data) else {
        return cached_or_error_payload(src);
    };
    if home_http_json(&src.home_server, "PUT", "/api/data", Some(&body)).is_some() {
        update_cache(src, todos.clone(), None);
        json!({ "ok": true, "todos": todos, "cached": false, "source": "home_server" })
    } else {
        cached_or_error_payload(src)
    }
}

pub fn get_todos(src: &RemindersSource) -> Value {
    if src.use_kairos() {
        return fetch_kairos_todos(src, true);
    }

    match home_http_json(&src.home_server, "GET", "/api/data", None) {
        Some(d) => {
            let todos = d
                .get("todos")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            update_cache(src, todos.clone(), None);
            json!({ "ok": true, "todos": todos, "cached": false, "source": "home_server" })
        }
        None => cached_or_error_payload(src),
    }
}

pub fn todo_add(src: &RemindersSource, text: &str, due: &str) -> Value {
    if src.use_kairos() {
        return kairos_todo_add(src, text, due);
    }

    let trimmed: String = text.trim().chars().take(300).collect();
    if trimmed.is_empty() {
        return get_todos(src);
    }
    let due_clean = valid_due(due);
    let now_ms = chrono::Utc::now().timestamp_millis();
    let id = format!("akita-{now_ms}");
    home_edit_todos(src, |list| {
        list.push(json!({
            "id": id,
            "text": trimmed,
            "done": false,
            "created": now_ms,
            "due": due_clean,
            "notified": false
        }));
    })
}

pub fn todo_update(src: &RemindersSource, id: &str, text: &str, due: &str) -> Value {
    if src.use_kairos() {
        return kairos_todo_update(src, id, text, due);
    }

    let trimmed: String = text.trim().chars().take(300).collect();
    if trimmed.is_empty() {
        return get_todos(src);
    }
    let due_clean = valid_due(due);
    home_edit_todos(src, |list| {
        for item in list.iter_mut() {
            if item.get("id").and_then(Value::as_str) == Some(id)
                && let Some(obj) = item.as_object_mut()
            {
                let same_due = obj.get("due").and_then(Value::as_str) == Some(due_clean.as_str());
                obj.insert("text".to_owned(), Value::String(trimmed.clone()));
                obj.insert("due".to_owned(), Value::String(due_clean.clone()));
                if !same_due {
                    obj.insert("notified".to_owned(), Value::Bool(false));
                }
            }
        }
    })
}

pub fn todo_toggle(src: &RemindersSource, id: &str) -> Value {
    if src.use_kairos() {
        return kairos_todo_toggle(src, id);
    }

    home_edit_todos(src, |list| {
        for item in list.iter_mut() {
            if item.get("id").and_then(Value::as_str) == Some(id)
                && let Some(obj) = item.as_object_mut()
            {
                let done = obj.get("done").and_then(Value::as_bool).unwrap_or(false);
                obj.insert("done".to_owned(), Value::Bool(!done));
            }
        }
    })
}

pub fn todo_delete(src: &RemindersSource, id: &str) -> Value {
    if src.use_kairos() {
        return kairos_todo_delete(src, id);
    }

    home_edit_todos(src, |list| {
        list.retain(|item| item.get("id").and_then(Value::as_str) != Some(id));
    })
}

pub fn todo_reorder(src: &RemindersSource, order: &[String]) -> Value {
    if src.use_kairos() {
        return kairos_todo_reorder(src, order);
    }

    home_edit_todos(src, |list| {
        list.sort_by_key(|item| {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("");
            order.iter().position(|o| o == id).unwrap_or(usize::MAX)
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_url_handles_http_https_ports_and_paths() {
        assert_eq!(
            parse_url("http://192.168.1.46:3080", 80),
            Some(ParsedUrl {
                https: false,
                host: "192.168.1.46".to_owned(),
                port: 3080,
                base_path: String::new(),
            })
        );
        assert_eq!(
            parse_url("https://kairos.example.com/app/", 80),
            Some(ParsedUrl {
                https: true,
                host: "kairos.example.com".to_owned(),
                port: 443,
                base_path: "/app".to_owned(),
            })
        );
        assert_eq!(
            parse_url("http://100.114.132.124:3080/", 80),
            Some(ParsedUrl {
                https: false,
                host: "100.114.132.124".to_owned(),
                port: 3080,
                base_path: String::new(),
            })
        );
    }

    #[test]
    fn parse_http_response_extracts_status_etag_and_chunked_body() {
        let raw = b"HTTP/1.1 200 OK\r\nETag: \"abc-123\"\r\nTransfer-Encoding: chunked\r\n\r\n10\r\n{\"reminders\":[]}\r\n0\r\n\r\n";
        let resp = parse_http_response(raw).expect("response should parse");
        assert_eq!(resp.status, 200);
        assert_eq!(resp.etag.as_deref(), Some("\"abc-123\""));
        assert_eq!(resp.body, br#"{"reminders":[]}"#);

        let not_mod = b"HTTP/1.1 304 Not Modified\r\nETag: W/\"v2\"\r\n\r\n";
        let resp304 = parse_http_response(not_mod).expect("304 should parse");
        assert_eq!(resp304.status, 304);
        assert_eq!(resp304.etag.as_deref(), Some("W/\"v2\""));
        assert_eq!(resp304.body, b"");
    }

    #[test]
    fn offline_cache_persists_and_reloads_from_disk() {
        let dir = std::env::temp_dir().join("mado_reminders_cache_unit_test");
        let path = dir.join("reminders-cache.json");
        let _ = fs::remove_dir_all(&dir);

        let cache_file = RemindersCacheFile {
            source_kind: "kairos".to_owned(),
            source_url: "http://192.168.1.46:3080".to_owned(),
            etag: Some("\"etag-v1\"".to_owned()),
            updated_at_ms: 1_798_567_200_000,
            todos: vec![json!({
                "id": "10",
                "text": "Recordatorio offline",
                "done": false,
                "due": "2026-12-30T09:00",
                "created": 1_798_567_200_000_i64,
                "notified": false,
            })],
        };
        persist_cache_file(&cache_file, Some(&path));

        let mut reloaded = RemindersCacheState::default();
        ensure_cache_loaded(&mut reloaded, Some(&path));
        assert!(reloaded.has_data);
        assert_eq!(reloaded.file.source_kind, "kairos");
        assert_eq!(reloaded.file.etag.as_deref(), Some("\"etag-v1\""));
        assert_eq!(reloaded.file.todos.len(), 1);
        assert_eq!(reloaded.file.todos[0]["id"], "10");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn maps_kairos_reminder_to_mado_todo_format() {
        let payload = json!({
            "reminders": [
                {
                    "id": 42,
                    "text": "Revisar homelab",
                    "due_at": "2026-12-30T14:30:00",
                    "done": false,
                    "show_in_feed": true,
                    "priority": 1,
                    "position": 0,
                    "created_at": "2026-12-29T18:00:00Z",
                    "updated_at": "2026-12-29T18:05:00Z"
                },
                {
                    "id": 43,
                    "text": "Sin fecha",
                    "due_at": null,
                    "done": true,
                    "show_in_feed": false,
                    "priority": 0,
                    "position": 1,
                    "created_at": "2026-12-29 19:00:00",
                    "updated_at": "2026-12-29 19:00:00"
                }
            ]
        });

        let mapped = map_kairos_reminders_payload(&payload).expect("payload should map");
        assert_eq!(mapped.len(), 2);

        assert_eq!(mapped[0]["id"], "42");
        assert_eq!(mapped[0]["text"], "Revisar homelab");
        assert_eq!(mapped[0]["done"], false);
        assert_eq!(mapped[0]["due"], "2026-12-30T14:30");
        assert_eq!(mapped[0]["created"], 1_798_567_200_000_i64);

        assert_eq!(mapped[1]["id"], "43");
        assert_eq!(mapped[1]["text"], "Sin fecha");
        assert_eq!(mapped[1]["done"], true);
        assert_eq!(mapped[1]["due"], "");
        assert_eq!(mapped[1]["created"], 1_798_570_800_000_i64);
    }

    #[test]
    fn reminders_source_falls_back_when_kairos_incomplete() {
        let mut cfg = AkitaConfig::default();
        assert!(!RemindersSource::from_config(&cfg).use_kairos());

        cfg.kairos_url = "http://192.168.1.46:3080/".to_owned();
        assert!(!RemindersSource::from_config(&cfg).use_kairos());

        cfg.kairos_token = "tok_123".to_owned();
        let src = RemindersSource::from_config(&cfg);
        assert!(src.use_kairos());
        assert_eq!(src.kairos_url, "http://192.168.1.46:3080");
    }
}
