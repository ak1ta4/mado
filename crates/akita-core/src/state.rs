//! Shared shell state and subsystem snapshots.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Currently open overlay panel, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ActivePanel {
    #[default]
    None,
    Launcher,
    AudioMixer,
    AiQuotas,
    LocalAi,
    ControlCenter,
}

/// Media playback snapshot (GSMTC).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MediaState {
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
}

/// Audio output/input device descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_muted: bool,
    pub volume_percent: u8,
}

/// Per-application audio session descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioSessionInfo {
    pub pid: u32,
    pub app_name: String,
    pub volume_percent: u8,
    pub is_muted: bool,
}

/// Aggregate audio subsystem state.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AudioState {
    pub master_volume_percent: u8,
    pub master_muted: bool,
    pub active_device_name: String,
    pub devices: Vec<AudioDeviceInfo>,
    pub sessions: Vec<AudioSessionInfo>,
}

/// Single rate-limit/quota window for an AI provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaWindow {
    pub label: String,
    pub used_percent: f32,
    pub resets_at: Option<DateTime<Utc>>,
}

/// Quota snapshot for a single AI provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderQuota {
    pub provider: String,
    pub windows: Vec<QuotaWindow>,
    pub status_note: Option<String>,
}

/// Summary of all monitored AI provider quotas.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AiQuotaSummary {
    pub providers: Vec<ProviderQuota>,
    pub updated_at: Option<DateTime<Utc>>,
}

/// Lifecycle status of the local `llama-server` runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LocalAiStatus {
    #[default]
    Stopped,
    Starting,
    Running,
    Error,
}

/// Runtime telemetry from `llama-server`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LocalAiTelemetry {
    pub tokens_per_sec: f32,
    pub active_slots: u32,
    pub vram_used_mb: u32,
}

/// Local AI subsystem snapshot.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LocalAiState {
    pub status: LocalAiStatus,
    pub active_model: Option<String>,
    pub port: Option<u16>,
    pub telemetry: LocalAiTelemetry,
}

/// Workspace descriptor from the window manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: String,
    pub name: String,
    pub is_focused: bool,
    pub window_count: usize,
}

/// System resource utilization snapshot.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SystemStats {
    pub cpu_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub gpu_percent: Option<f32>,
}

/// Single search/launcher result item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResultItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub category: String,
}

/// Root shared state snapshot for `akita-shell`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ShellState {
    pub active_panel: ActivePanel,
    pub active_theme: String,
    pub is_fullscreen: bool,
    pub media: MediaState,
    pub audio: AudioState,
    pub ai_quotas: AiQuotaSummary,
    pub local_ai: LocalAiState,
    pub workspaces: Vec<WorkspaceInfo>,
    pub system: SystemStats,
}
