//! Local AI process lifecycle, passive port checking, and panel-gated HTTP telemetry.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use akita_ai_core::local_ai::{
    LlamaParams, LocalAiValidationError, LocalEngineKind, TinteroParams, build_llama_server_args,
    build_tintero_env, parse_prometheus_metrics,
};
use akita_core::state::{LocalAiState, LocalAiStatus, LocalAiTelemetry};
use thiserror::Error;
use tracing::{debug, warn};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SPARKLINE_CAPACITY: usize = 24;
const TELEMETRY_TIMEOUT: Duration = Duration::from_millis(300);

/// Errors returned by [`LocalAiController`].
#[derive(Debug, Error)]
pub enum LocalControllerError {
    #[error("validation failed: {0}")]
    Validation(#[from] LocalAiValidationError),
    #[error("failed to spawn local AI process: {0}")]
    Spawn(#[from] std::io::Error),
}

/// Manages the local `llama-server` or `Tintero` process and telemetry sparkline.
#[derive(Debug)]
pub struct LocalAiController {
    child: Option<Child>,
    engine: LocalEngineKind,
    status: LocalAiStatus,
    active_model: Option<String>,
    port: Option<u16>,
    last_telemetry: LocalAiTelemetry,
    sparkline: VecDeque<f32>,
}

impl Default for LocalAiController {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalAiController {
    /// Creates a new stopped [`LocalAiController`].
    pub fn new() -> Self {
        Self {
            child: None,
            engine: LocalEngineKind::LlamaCpp,
            status: LocalAiStatus::Stopped,
            active_model: None,
            port: None,
            last_telemetry: LocalAiTelemetry::default(),
            sparkline: VecDeque::with_capacity(SPARKLINE_CAPACITY),
        }
    }

    /// Starts `llama-server` with validated arguments and `CREATE_NO_WINDOW`.
    pub fn start_llama(
        &mut self,
        exe_path: &str,
        model_name: &str,
        model_path: &str,
        host: &str,
        port: u16,
        params: &LlamaParams,
    ) -> Result<(), LocalControllerError> {
        let args = build_llama_server_args(model_path, host, port, params)?;
        self.stop();

        let mut cmd = Command::new(exe_path);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        self.status = LocalAiStatus::Starting;
        let child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                self.status = LocalAiStatus::Error;
                return Err(LocalControllerError::Spawn(err));
            }
        };

        self.child = Some(child);
        self.engine = LocalEngineKind::LlamaCpp;
        self.active_model = Some(model_name.to_owned());
        self.port = Some(port);
        self.status = LocalAiStatus::Running;
        Ok(())
    }

    /// Starts a Tintero process with validated environment variables and `CREATE_NO_WINDOW`.
    pub fn start_tintero(
        &mut self,
        exe_path: &str,
        model_name: &str,
        port: u16,
        params: &TinteroParams,
    ) -> Result<(), LocalControllerError> {
        if port == 0 {
            return Err(LocalControllerError::Validation(
                LocalAiValidationError::InvalidPort,
            ));
        }
        let envs = build_tintero_env(params)?;
        self.stop();

        let mut cmd = Command::new(exe_path);
        cmd.envs(envs)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        self.status = LocalAiStatus::Starting;
        let child = match cmd.spawn() {
            Ok(c) => c,
            Err(err) => {
                self.status = LocalAiStatus::Error;
                return Err(LocalControllerError::Spawn(err));
            }
        };

        self.child = Some(child);
        self.engine = LocalEngineKind::Tintero;
        self.active_model = Some(model_name.to_owned());
        self.port = Some(port);
        self.status = LocalAiStatus::Running;
        Ok(())
    }

    /// Stops any managed child process cleanly (`kill()` + `wait()`).
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            if let Err(err) = child.kill() {
                debug!("failed to kill local AI child: {err}");
            }
            if let Err(err) = child.wait() {
                debug!("failed to wait on local AI child: {err}");
            }
        }
        self.status = LocalAiStatus::Stopped;
        self.active_model = None;
        self.port = None;
        self.last_telemetry = LocalAiTelemetry::default();
    }

    /// Passively checks child process and OS TCP listener table without sending any HTTP request.
    ///
    /// This never connects to the socket or wakes a sleeping on-demand model.
    pub fn refresh_status_passive(&mut self) -> LocalAiStatus {
        if let Some(ref mut child) = self.child {
            match child.try_wait() {
                Ok(None) => {
                    self.status = LocalAiStatus::Running;
                }
                Ok(Some(exit)) => {
                    self.child = None;
                    self.status = if exit.success() {
                        LocalAiStatus::Stopped
                    } else {
                        LocalAiStatus::Error
                    };
                }
                Err(err) => {
                    warn!("try_wait failed on local AI child: {err}");
                    self.child = None;
                    self.status = LocalAiStatus::Error;
                }
            }
            return self.status;
        }

        if let Some(port) = self.port {
            self.status = if is_tcp_port_listening_passive(port) {
                LocalAiStatus::Running
            } else {
                LocalAiStatus::Stopped
            };
        } else {
            self.status = LocalAiStatus::Stopped;
        }
        self.status
    }

    /// Polls `/metrics` over a raw `TcpStream` ONLY when `status == Running` and `panel_open == true`.
    pub fn poll_telemetry_if_panel_open(
        &mut self,
        host: &str,
        port: u16,
        panel_open: bool,
    ) -> Option<LocalAiTelemetry> {
        if self.status != LocalAiStatus::Running || !panel_open {
            return None;
        }

        let body = fetch_http_metrics_raw(host, port)?;
        let ext = parse_prometheus_metrics(&body);
        let telemetry = ext.base;

        self.push_sparkline_sample(telemetry.tokens_per_sec);
        self.last_telemetry = telemetry.clone();
        Some(telemetry)
    }

    /// Pushes a tokens/sec sample into the 24-sample sparkline ring buffer.
    pub fn push_sparkline_sample(&mut self, tok_s: f32) {
        let safe = if tok_s.is_finite() {
            tok_s.max(0.0)
        } else {
            0.0
        };
        if self.sparkline.len() == SPARKLINE_CAPACITY {
            self.sparkline.pop_front();
        }
        self.sparkline.push_back(safe);
    }

    /// Returns the 24-sample sparkline buffer.
    pub fn sparkline(&self) -> &VecDeque<f32> {
        &self.sparkline
    }

    /// Returns the active engine kind.
    pub fn engine(&self) -> LocalEngineKind {
        self.engine
    }

    /// Returns a [`LocalAiState`] snapshot for `akita-core`.
    pub fn state(&self) -> LocalAiState {
        LocalAiState {
            status: self.status,
            active_model: self.active_model.clone(),
            port: self.port,
            telemetry: self.last_telemetry.clone(),
        }
    }
}

impl Drop for LocalAiController {
    fn drop(&mut self) {
        self.stop();
    }
}

fn fetch_http_metrics_raw(host: &str, port: u16) -> Option<String> {
    fetch_http_get_body(host, port, "/metrics")
        .or_else(|| fetch_http_get_body(host, port, "/metrics/prometheus"))
}

fn fetch_http_get_body(host: &str, port: u16, path: &str) -> Option<String> {
    let addr: SocketAddr = format!("{host}:{port}").to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, TELEMETRY_TIMEOUT).ok()?;
    let _ = stream.set_read_timeout(Some(TELEMETRY_TIMEOUT));
    let _ = stream.set_write_timeout(Some(TELEMETRY_TIMEOUT));

    let req = format!("GET {path} HTTP/1.0\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = String::new();
    let _ = stream.read_to_string(&mut buf);
    let (headers, body) = split_http_response(&buf)?;
    let status = headers
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status) {
        return None;
    }
    Some(body.to_owned())
}

fn split_http_response(raw_response: &str) -> Option<(&str, &str)> {
    if let Some((hdr, body)) = raw_response.split_once("\r\n\r\n") {
        Some((hdr, body))
    } else if let Some((hdr, body)) = raw_response.split_once("\n\n") {
        Some((hdr, body))
    } else {
        None
    }
}

/// Passively checks whether any local process is listening on `port` (IPv4 or IPv6)
/// without opening a socket.
#[cfg(windows)]
pub fn is_tcp_port_listening_passive(port: u16) -> bool {
    is_tcp_port_listening_v4(port) || is_tcp_port_listening_v6(port)
}

#[cfg(windows)]
fn is_tcp_port_listening_v4(port: u16) -> bool {
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP_STATE_LISTEN, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    let mut size: u32 = 0;
    for _ in 0..3 {
        // SAFETY: Querying required buffer size with null pointer when `size == 0`.
        if size == 0 {
            let first = unsafe {
                GetExtendedTcpTable(
                    None,
                    &raw mut size,
                    false,
                    u32::from(AF_INET.0),
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if first != ERROR_INSUFFICIENT_BUFFER.0 && first != NO_ERROR.0 {
                return false;
            }
            if size == 0 {
                return false;
            }
        }

        // Add headroom so newly opened sockets between calls do not fail with ERROR_INSUFFICIENT_BUFFER.
        let alloc_bytes = (size as usize).saturating_add(1024);
        let word_count = alloc_bytes.div_ceil(std::mem::size_of::<u32>());
        let mut buffer = vec![0_u32; word_count];
        let byte_len = buffer.len() * std::mem::size_of::<u32>();
        let mut cap = byte_len as u32;

        // SAFETY: `buffer` has `cap` bytes allocated and is 4-byte aligned.
        let res = unsafe {
            GetExtendedTcpTable(
                Some(buffer.as_mut_ptr().cast()),
                &raw mut cap,
                false,
                u32::from(AF_INET.0),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if res == ERROR_INSUFFICIENT_BUFFER.0 {
            size = cap;
            continue;
        }
        if res != NO_ERROR.0 || buffer.is_empty() {
            return false;
        }

        // SAFETY: `MIB_TCPTABLE_OWNER_PID` is 4-byte aligned and starts with `dwNumEntries: u32`.
        let table = unsafe { &*buffer.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>() };
        let count = table.dwNumEntries as usize;
        let rows_ptr = table.table.as_ptr();
        let header_bytes = std::mem::size_of::<u32>();
        let row_bytes = std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
        if byte_len < header_bytes + count.saturating_mul(row_bytes) {
            return false;
        }

        // SAFETY: `count` rows fit inside `buffer` as verified above.
        // Only match loopback (`127.0.0.1`) or wildcard (`0.0.0.0`) listeners so LAN/Tailscale
        // port-forwarding proxies (e.g. `tailscaled` or `svchost` portproxy) do not cause false positives.
        let rows = unsafe { std::slice::from_raw_parts(rows_ptr, count) };
        return rows.iter().any(|row| {
            let ip = std::net::Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
            row.dwState == MIB_TCP_STATE_LISTEN.0 as u32
                && u16::from_be(row.dwLocalPort as u16) == port
                && (ip.is_unspecified() || ip.is_loopback())
        });
    }
    false
}

#[cfg(windows)]
fn is_tcp_port_listening_v6(port: u16) -> bool {
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP_STATE_LISTEN, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows::Win32::Networking::WinSock::AF_INET6;

    let mut size: u32 = 0;
    for _ in 0..3 {
        if size == 0 {
            // SAFETY: Querying required buffer size with null pointer.
            let first = unsafe {
                GetExtendedTcpTable(
                    None,
                    &raw mut size,
                    false,
                    u32::from(AF_INET6.0),
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if first != ERROR_INSUFFICIENT_BUFFER.0 && first != NO_ERROR.0 {
                return false;
            }
            if size == 0 {
                return false;
            }
        }

        let alloc_bytes = (size as usize).saturating_add(1024);
        let word_count = alloc_bytes.div_ceil(std::mem::size_of::<u32>());
        let mut buffer = vec![0_u32; word_count];
        let byte_len = buffer.len() * std::mem::size_of::<u32>();
        let mut cap = byte_len as u32;

        // SAFETY: `buffer` has `cap` bytes allocated and is 4-byte aligned.
        let res = unsafe {
            GetExtendedTcpTable(
                Some(buffer.as_mut_ptr().cast()),
                &raw mut cap,
                false,
                u32::from(AF_INET6.0),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if res == ERROR_INSUFFICIENT_BUFFER.0 {
            size = cap;
            continue;
        }
        if res != NO_ERROR.0 || buffer.is_empty() {
            return false;
        }

        // SAFETY: `MIB_TCP6TABLE_OWNER_PID` is 4-byte aligned and starts with `dwNumEntries: u32`.
        let table = unsafe { &*buffer.as_ptr().cast::<MIB_TCP6TABLE_OWNER_PID>() };
        let count = table.dwNumEntries as usize;
        let rows_ptr = table.table.as_ptr();
        let header_bytes = std::mem::size_of::<u32>();
        let row_bytes = std::mem::size_of::<MIB_TCP6ROW_OWNER_PID>();
        if byte_len < header_bytes + count.saturating_mul(row_bytes) {
            return false;
        }

        // SAFETY: `count` rows fit inside `buffer` as verified above.
        // Only match IPv6 loopback (`::1`) or wildcard (`::`) listeners.
        let rows = unsafe { std::slice::from_raw_parts(rows_ptr, count) };
        return rows.iter().any(|row| {
            let ip = std::net::Ipv6Addr::from(row.ucLocalAddr);
            row.dwState == MIB_TCP_STATE_LISTEN.0 as u32
                && u16::from_be(row.dwLocalPort as u16) == port
                && (ip.is_unspecified() || ip.is_loopback())
        });
    }
    false
}

#[cfg(not(windows))]
pub fn is_tcp_port_listening_passive(_port: u16) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn poll_telemetry_is_noop_when_panel_closed_or_stopped() {
        let mut ctrl = LocalAiController::new();
        assert!(
            ctrl.poll_telemetry_if_panel_open("127.0.0.1", 8080, false)
                .is_none()
        );
        assert!(
            ctrl.poll_telemetry_if_panel_open("127.0.0.1", 8080, true)
                .is_none()
        );

        ctrl.status = LocalAiStatus::Running;
        assert!(
            ctrl.poll_telemetry_if_panel_open("127.0.0.1", 8080, false)
                .is_none()
        );
    }

    #[test]
    fn sparkline_ring_buffer_caps_at_24_samples() {
        let mut ctrl = LocalAiController::new();
        for i in 0..30 {
            ctrl.push_sparkline_sample(i as f32);
        }
        assert_eq!(ctrl.sparkline().len(), 24);
        assert!((ctrl.sparkline()[0] - 6.0).abs() < 0.01);
        assert!((ctrl.sparkline()[23] - 29.0).abs() < 0.01);
    }

    #[test]
    fn passive_tcp_listener_detection_and_raw_http_metrics_poll() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        #[cfg(windows)]
        assert!(is_tcp_port_listening_passive(port));

        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req_buf = [0_u8; 512];
                let _ = stream.read(&mut req_buf);
                let body =
                    "llamacpp:predicted_tokens_seconds 37.5\nllamacpp:requests_processing 1\n";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let mut ctrl = LocalAiController::new();
        ctrl.status = LocalAiStatus::Running;
        let telemetry = ctrl
            .poll_telemetry_if_panel_open("127.0.0.1", port, true)
            .unwrap();
        assert!((telemetry.tokens_per_sec - 37.5).abs() < 0.01);
        assert_eq!(telemetry.active_slots, 1);
        assert_eq!(ctrl.sparkline().len(), 1);

        let _ = handle.join();
    }
}
