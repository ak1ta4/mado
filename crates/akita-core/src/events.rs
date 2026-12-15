//! Shell-wide event, command, and HUD toast types.

use serde::{Deserialize, Serialize};

use crate::state::{
    ActivePanel, AiQuotaSummary, AudioState, LocalAiState, MediaState, SearchResultItem,
    SystemStats, WorkspaceInfo,
};

/// Category of an ephemeral HUD toast notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudKind {
    Info,
    Audio,
    Media,
    Theme,
    LocalAi,
    Warning,
    Error,
}

/// Ephemeral HUD toast displayed by the shell overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HudToast {
    pub kind: HudKind,
    pub title: String,
    pub subtitle: Option<String>,
    pub duration_ms: u32,
}

impl HudToast {
    pub fn new(kind: HudKind, title: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            subtitle: None,
            duration_ms: 2200,
        }
    }

    #[must_use]
    pub fn with_subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }
}

/// Events emitted by background services and platform listeners toward the shell state/UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ShellEvent {
    AudioUpdated(AudioState),
    AudioDeviceSwitched {
        device_name: String,
    },
    MediaUpdated(MediaState),
    AiQuotasUpdated(AiQuotaSummary),
    LocalAiUpdated(LocalAiState),
    WorkspacesUpdated(Vec<WorkspaceInfo>),
    SystemStatsUpdated(SystemStats),
    SearchResultsReady {
        query: String,
        results: Vec<SearchResultItem>,
    },
    ThemeChanged {
        theme_name: String,
    },
    FullscreenChanged {
        is_fullscreen: bool,
    },
    PanelChanged(ActivePanel),
    ShowHud(HudToast),
}

/// Commands dispatched from UI interactions or global hotkeys to shell subsystems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellCommand {
    TogglePanel(ActivePanel),
    ClosePanels,
    SwitchDefaultAudioDevice { device_id: String },
    CycleAudioDevice,
    SetMasterVolume { volume_percent: u8 },
    ToggleMasterMute,
    SetSessionVolume { pid: u32, volume_percent: u8 },
    MediaPlayPause,
    MediaNext,
    MediaPrevious,
    StartLocalAiModel { model_name: String },
    StopLocalAiModel,
    FocusWorkspace { workspace_id: String },
    CycleTheme,
    SelectTheme { theme_name: String },
    SearchQuery { query: String },
    ExecuteSearchResult { id: String },
    ToggleFullscreenAppBar,
    Quit,
}
