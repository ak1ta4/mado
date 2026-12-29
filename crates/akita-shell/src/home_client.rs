//! Lightweight local HTTP/1.1 client for `home-dashboard` (`http://127.0.0.1:47800`).
//!
//! Runs natively in Rust so `WebView2`'s `about:blank` origin never hits CORS blocks.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt as _;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_millis(2000);

fn parse_host_port(base_url: &str) -> (&str, u16) {
    let trimmed = base_url
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("127.0.0.1:47800");
    if let Some((h, p)) = trimmed.rsplit_once(':')
        && let Ok(port) = p.parse::<u16>()
    {
        return (h, port);
    }
    (trimmed, 47800)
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

fn http_json(base_url: &str, method: &str, path: &str, body: Option<&str>) -> Option<Value> {
    let (host, port) = parse_host_port(base_url);
    let addr: SocketAddr = format!("{host}:{port}").parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, TIMEOUT).ok()?;
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));

    let payload = body.unwrap_or("");
    let req = format!(
        "{method} {path} HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         X-Home: 1\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {payload}",
        payload.len()
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let header_str = std::str::from_utf8(&raw[..header_end]).ok()?;
    let status_line = header_str.lines().next().unwrap_or("");
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status_code) {
        return None;
    }

    let is_chunked = header_str
        .lines()
        .any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));

    let body_bytes = if is_chunked {
        decode_chunked(&raw[header_end + 4..])
    } else {
        raw[header_end + 4..].to_vec()
    };

    if body_bytes.is_empty() {
        return Some(Value::Null);
    }
    serde_json::from_slice(&body_bytes).ok()
}

fn query_nvidia_gpu_stats() -> Option<Value> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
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
    let mut val = http_json(base_url, "GET", "/api/stats", None).unwrap_or(Value::Null);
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

pub fn get_todos(base_url: &str) -> Value {
    match http_json(base_url, "GET", "/api/data", None) {
        Some(d) => {
            let todos = d
                .get("todos")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new()));
            json!({ "ok": true, "todos": todos })
        }
        None => json!({ "ok": false, "todos": [] }),
    }
}

fn valid_due(s: &str) -> String {
    let b = s.as_bytes();
    if b.len() == 16
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
        && b[11..13].iter().all(u8::is_ascii_digit)
        && b[14..16].iter().all(u8::is_ascii_digit)
    {
        s.to_owned()
    } else {
        String::new()
    }
}

fn edit_todos<F>(base_url: &str, f: F) -> Value
where
    F: FnOnce(&mut Vec<Value>),
{
    let Some(mut data) = http_json(base_url, "GET", "/api/data", None) else {
        return json!({ "ok": false, "todos": [] });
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
        return json!({ "ok": false, "todos": [] });
    };
    if http_json(base_url, "PUT", "/api/data", Some(&body)).is_some() {
        json!({ "ok": true, "todos": todos })
    } else {
        json!({ "ok": false, "todos": [] })
    }
}

pub fn todo_add(base_url: &str, text: &str, due: &str) -> Value {
    let trimmed: String = text.trim().chars().take(300).collect();
    if trimmed.is_empty() {
        return get_todos(base_url);
    }
    let due_clean = valid_due(due);
    let now_ms = chrono::Utc::now().timestamp_millis();
    let id = format!("akita-{now_ms}");
    edit_todos(base_url, |list| {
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

pub fn todo_update(base_url: &str, id: &str, text: &str, due: &str) -> Value {
    let trimmed: String = text.trim().chars().take(300).collect();
    if trimmed.is_empty() {
        return get_todos(base_url);
    }
    let due_clean = valid_due(due);
    edit_todos(base_url, |list| {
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

pub fn todo_toggle(base_url: &str, id: &str) -> Value {
    edit_todos(base_url, |list| {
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

pub fn todo_delete(base_url: &str, id: &str) -> Value {
    edit_todos(base_url, |list| {
        list.retain(|item| item.get("id").and_then(Value::as_str) != Some(id));
    })
}

pub fn todo_reorder(base_url: &str, order: &[String]) -> Value {
    edit_todos(base_url, |list| {
        list.sort_by_key(|item| {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("");
            order.iter().position(|o| o == id).unwrap_or(usize::MAX)
        });
    })
}
