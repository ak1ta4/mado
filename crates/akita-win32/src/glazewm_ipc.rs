//! Lightweight `GlazeWM` WebSocket/IPC client (`ws://127.0.0.1:6123`).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use akita_core::state::WorkspaceInfo;
use serde::Deserialize;

use crate::error::Win32Error;

const DEFAULT_TIMEOUT_MS: u64 = 150;

/// Lightweight Phase 1 `GlazeWM` IPC client over `ws://127.0.0.1:6123`.
#[derive(Debug, Clone)]
pub struct GlazeWmClient {
    addr: SocketAddr,
    timeout: Duration,
}

impl Default for GlazeWmClient {
    fn default() -> Self {
        Self::new(
            SocketAddr::from(([127, 0, 0, 1], 6123)),
            Duration::from_millis(DEFAULT_TIMEOUT_MS),
        )
    }
}

impl GlazeWmClient {
    /// Creates a new [`GlazeWmClient`] targeting `addr` with `timeout`.
    pub const fn new(addr: SocketAddr, timeout: Duration) -> Self {
        Self { addr, timeout }
    }

    /// Queries `GlazeWM` workspaces (`query workspaces`).
    ///
    /// Returns an empty `Vec` cleanly when `GlazeWM` is not running or unreachable.
    pub fn query_workspaces(&self) -> Vec<WorkspaceInfo> {
        self.try_query_workspaces().unwrap_or_default()
    }

    /// Queries `GlazeWM` workspaces, returning an error if connection or protocol fails.
    pub fn try_query_workspaces(&self) -> Result<Vec<WorkspaceInfo>, Win32Error> {
        let mut stream = TcpStream::connect_timeout(&self.addr, self.timeout)?;
        stream.set_read_timeout(Some(self.timeout))?;
        stream.set_write_timeout(Some(self.timeout))?;

        let handshake = format!(
            "GET / HTTP/1.1\r\n\
             Host: {}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n",
            self.addr
        );
        stream.write_all(handshake.as_bytes())?;

        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line)?;
        if !status_line.contains("101") {
            return Err(Win32Error::Message(format!(
                "GlazeWM WebSocket upgrade rejected: {}",
                status_line.trim()
            )));
        }

        // Drain HTTP response headers up to the blank line.
        loop {
            let mut line = String::new();
            let read = reader.read_line(&mut line)?;
            if read == 0 || line == "\r\n" || line == "\n" {
                break;
            }
        }

        let mut stream = reader.into_inner();
        write_ws_text_frame(&mut stream, "query workspaces")?;
        let payload = read_ws_text_frame(&mut stream)?;
        let _ = write_ws_close_frame(&mut stream);

        parse_glazewm_workspaces_json(&payload)
    }
}

fn write_ws_text_frame(stream: &mut TcpStream, text: &str) -> Result<(), Win32Error> {
    let bytes = text.as_bytes();
    let mask = [0x12u8, 0x34, 0x56, 0x78];
    let mut frame = Vec::with_capacity(6 + bytes.len());
    frame.push(0x81); // FIN + text opcode
    if bytes.len() < 126 {
        frame.push(0x80 | (bytes.len() as u8));
    } else {
        frame.push(0x80 | 0x7E);
        frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, &b) in bytes.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    stream.write_all(&frame)?;
    Ok(())
}

fn write_ws_close_frame(stream: &mut TcpStream) -> Result<(), Win32Error> {
    stream.write_all(&[0x88, 0x80, 0x00, 0x00, 0x00, 0x00])?;
    Ok(())
}

fn read_ws_text_frame(stream: &mut TcpStream) -> Result<String, Win32Error> {
    let mut header = [0u8; 2];
    stream.read_exact(&mut header)?;
    let masked = (header[1] & 0x80) != 0;
    let mut len = u64::from(header[1] & 0x7F);
    if len == 126 {
        let mut ext = [0u8; 2];
        stream.read_exact(&mut ext)?;
        len = u64::from(u16::from_be_bytes(ext));
    } else if len == 127 {
        let mut ext = [0u8; 8];
        stream.read_exact(&mut ext)?;
        len = u64::from_be_bytes(ext);
    }

    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask)?;
    }

    let capped = usize::try_from(len).unwrap_or(0);
    let mut payload = vec![0u8; capped];
    stream.read_exact(&mut payload)?;
    if masked {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }

    String::from_utf8(payload)
        .map_err(|e| Win32Error::Message(format!("invalid UTF-8 from GlazeWM: {e}")))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GlazeWmEnvelope {
    data: Option<GlazeWmData>,
    workspaces: Option<Vec<GlazeWmWorkspace>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GlazeWmData {
    workspaces: Option<Vec<GlazeWmWorkspace>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GlazeWmWorkspace {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    has_focus: Option<bool>,
    #[serde(default)]
    is_displayed: Option<bool>,
    #[serde(default)]
    children: Vec<serde_json::Value>,
}

/// Parses a `GlazeWM` `query workspaces` JSON payload into [`WorkspaceInfo`] entries.
pub fn parse_glazewm_workspaces_json(json: &str) -> Result<Vec<WorkspaceInfo>, Win32Error> {
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let raw_workspaces = if trimmed.starts_with('[') {
        serde_json::from_str::<Vec<GlazeWmWorkspace>>(trimmed)?
    } else {
        let envelope: GlazeWmEnvelope = serde_json::from_str(trimmed)?;
        envelope
            .data
            .and_then(|d| d.workspaces)
            .or(envelope.workspaces)
            .unwrap_or_default()
    };

    Ok(raw_workspaces
        .into_iter()
        .map(|ws| {
            let name = ws
                .display_name
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| ws.name.clone());
            let id = if ws.id.is_empty() {
                name.clone()
            } else {
                ws.id
            };
            let is_focused = ws.has_focus.or(ws.is_displayed).unwrap_or(false);
            WorkspaceInfo {
                id,
                name,
                is_focused,
                window_count: ws.children.len(),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_glazewm_query_workspaces_envelope() {
        let json = r#"{
            "messageType": "client_response",
            "data": {
                "workspaces": [
                    {
                        "id": "ws-1",
                        "name": "1",
                        "displayName": "Code",
                        "hasFocus": true,
                        "isDisplayed": true,
                        "children": [{ "type": "window" }, { "type": "window" }]
                    },
                    {
                        "id": "ws-2",
                        "name": "2",
                        "displayName": null,
                        "hasFocus": false,
                        "isDisplayed": false,
                        "children": []
                    }
                ]
            },
            "success": true
        }"#;

        let workspaces = parse_glazewm_workspaces_json(json).expect("valid GlazeWM JSON");
        assert_eq!(workspaces.len(), 2);
        assert_eq!(workspaces[0].id, "ws-1");
        assert_eq!(workspaces[0].name, "Code");
        assert!(workspaces[0].is_focused);
        assert_eq!(workspaces[0].window_count, 2);

        assert_eq!(workspaces[1].id, "ws-2");
        assert_eq!(workspaces[1].name, "2");
        assert!(!workspaces[1].is_focused);
        assert_eq!(workspaces[1].window_count, 0);
    }

    #[test]
    fn unreachable_glazewm_returns_empty_vec() {
        let client = GlazeWmClient::new(
            SocketAddr::from(([127, 0, 0, 1], 1)),
            Duration::from_millis(25),
        );
        assert_eq!(client.query_workspaces(), Vec::new());
    }
}
