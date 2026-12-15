//! Pure-Rust layout geometry and hit-testing for the 3-island Oriel + akita-notch bar and panels.

use akita_core::events::ShellCommand;
use akita_core::state::{
    ActivePanel, AudioDeviceInfo, AudioSessionInfo, LocalAiStatus, SearchResultItem, ShellState,
    WorkspaceInfo,
};

/// Axis-aligned rectangle in DIPs (device-independent pixels).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center_x(self) -> f32 {
        self.x + self.w * 0.5
    }

    pub fn center_y(self) -> f32 {
        self.y + self.h * 0.5
    }

    #[must_use]
    pub fn inset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - 2.0 * dx).max(0.0),
            h: (self.h - 2.0 * dy).max(0.0),
        }
    }

    /// Returns `true` if `(px, py)` lies inside `[x, x + w) x [y, y + h)`.
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

/// Interactive region mapped to a [`ShellCommand`].
#[derive(Debug, Clone, PartialEq)]
pub struct HitTarget {
    pub rect: UiRect,
    pub command: ShellCommand,
}

/// Computed geometry for the 3 floating islands (left workspaces, center notch, right status).
#[derive(Debug, Clone)]
pub struct BarLayout {
    pub left_island_rect: UiRect,
    pub right_island_rect: UiRect,
    pub akita_label_rect: UiRect,
    pub left_divider_x: f32,
    pub workspace_rects: Vec<(UiRect, WorkspaceInfo)>,
    pub pill_rect: UiRect,
    pub cpu_rect: UiRect,
    pub ai_quota_rect: UiRect,
    pub local_ai_rect: UiRect,
    pub audio_rect: UiRect,
    pub theme_rect: UiRect,
    pub hit_targets: Vec<HitTarget>,
}

impl BarLayout {
    /// Computes the 3-island top layout for a viewport of `(width, _height)` and `state`.
    ///
    /// `pill_expand` is a spring-animated progress in `0.0..=1.0`.
    pub fn compute(width: f32, _height: f32, state: &ShellState, pill_expand: f32) -> Self {
        let expand = pill_expand.clamp(0.0, 1.0);
        let island_y = 5.0;
        let island_h = 30.0;
        let item_h = 22.0;
        let item_y = island_y + (island_h - item_h) * 0.5;
        let mut hit_targets = Vec::new();

        // 1. Left floating island: "秋田" + divider + compact workspace pills (22x22).
        let left_x = 12.0;
        let mut left_cursor = left_x + 8.0;
        let akita_label_rect = UiRect::new(left_cursor, item_y, 38.0, item_h);
        hit_targets.push(HitTarget {
            rect: akita_label_rect,
            command: ShellCommand::TogglePanel(ActivePanel::Launcher),
        });
        left_cursor = akita_label_rect.right() + 6.0;
        let left_divider_x = left_cursor;
        left_cursor += 7.0;

        let mut workspace_rects = Vec::new();
        for ws in state.workspaces.iter().take(9) {
            let ws_rect = UiRect::new(left_cursor, item_y, 22.0, 22.0);
            hit_targets.push(HitTarget {
                rect: ws_rect,
                command: ShellCommand::FocusWorkspace {
                    workspace_id: ws.id.clone(),
                },
            });
            workspace_rects.push((ws_rect, ws.clone()));
            left_cursor = ws_rect.right() + 4.0;
        }

        let left_island_w = if workspace_rects.is_empty() {
            (akita_label_rect.right() - left_x) + 8.0
        } else {
            (left_cursor - 4.0 - left_x) + 8.0
        };
        let left_island_rect = UiRect::new(left_x, island_y, left_island_w.max(48.0), island_h);

        // 2. Right floating island (laid out right-to-left): CPU, AI Quota, Local AI, Audio, Theme.
        let right_edge = (width - 12.0).max(left_island_rect.right() + 120.0);
        let mut right_cursor = right_edge - 6.0;
        let gap = 4.0;

        let theme_rect = UiRect::new(right_cursor - 28.0, item_y, 28.0, item_h);
        hit_targets.push(HitTarget {
            rect: theme_rect,
            command: ShellCommand::CycleTheme,
        });
        right_cursor = theme_rect.x - gap;

        let audio_rect = UiRect::new(right_cursor - 54.0, item_y, 54.0, item_h);
        hit_targets.push(HitTarget {
            rect: audio_rect,
            command: ShellCommand::TogglePanel(ActivePanel::AudioMixer),
        });
        right_cursor = audio_rect.x - gap;

        let local_ai_w = if state.local_ai.status == LocalAiStatus::Running {
            66.0
        } else {
            26.0
        };
        let local_ai_rect = UiRect::new(right_cursor - local_ai_w, item_y, local_ai_w, item_h);
        hit_targets.push(HitTarget {
            rect: local_ai_rect,
            command: ShellCommand::TogglePanel(ActivePanel::LocalAi),
        });
        right_cursor = local_ai_rect.x - gap;

        let ai_quota_rect = UiRect::new(right_cursor - 52.0, item_y, 52.0, item_h);
        hit_targets.push(HitTarget {
            rect: ai_quota_rect,
            command: ShellCommand::TogglePanel(ActivePanel::AiQuotas),
        });
        right_cursor = ai_quota_rect.x - gap;

        let cpu_rect = UiRect::new(right_cursor - 52.0, item_y, 52.0, item_h);
        hit_targets.push(HitTarget {
            rect: cpu_rect,
            command: ShellCommand::TogglePanel(ActivePanel::ControlCenter),
        });

        let right_island_x = cpu_rect.x - 8.0;
        let right_island_rect = UiRect::new(
            right_island_x,
            island_y,
            (right_edge - right_island_x).max(0.0),
            island_h,
        );

        // 3. Center Dynamic Island / Notch: hangs flush from top edge (y = 0.0).
        let base_pill_w = if state.media.is_playing { 250.0 } else { 186.0 };
        let expanded_pill_w = base_pill_w + 54.0;
        let desired_pill_w = base_pill_w + (expanded_pill_w - base_pill_w) * expand;
        let max_avail_w = (right_island_rect.x - left_island_rect.right() - 24.0).max(80.0);
        let pill_w = desired_pill_w.min(max_avail_w);
        let pill_h = 32.0 + 4.0 * expand;

        let center_x = width * 0.5;
        let min_x = left_island_rect.right() + 12.0;
        let max_x = (right_island_rect.x - 12.0 - pill_w).max(min_x);
        let pill_x = (center_x - pill_w * 0.5).clamp(min_x, max_x);
        let pill_rect = UiRect::new(pill_x, 0.0, pill_w, pill_h);

        hit_targets.push(HitTarget {
            rect: pill_rect,
            command: ShellCommand::TogglePanel(ActivePanel::ControlCenter),
        });

        Self {
            left_island_rect,
            right_island_rect,
            akita_label_rect,
            left_divider_x,
            workspace_rects,
            pill_rect,
            cpu_rect,
            ai_quota_rect,
            local_ai_rect,
            audio_rect,
            theme_rect,
            hit_targets,
        }
    }

    /// Returns the 3 interactive floating island rectangles for `WM_NCHITTEST` click-through.
    pub const fn interactive_rects(&self) -> [UiRect; 3] {
        [
            self.left_island_rect,
            self.pill_rect,
            self.right_island_rect,
        ]
    }

    /// Returns the [`ShellCommand`] under `(x, y)` if any interactive bar element is hit.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<ShellCommand> {
        self.hit_targets
            .iter()
            .rev()
            .find(|t| t.rect.contains(x, y))
            .map(|t| t.command.clone())
    }
}

/// Layout for an individual per-app audio session row.
#[derive(Debug, Clone)]
pub struct AudioSessionRowLayout {
    pub row_rect: UiRect,
    pub bar_rect: UiRect,
    pub session: AudioSessionInfo,
}

/// Layout for the Audio Mixer / `SoundSwitch` panel.
#[derive(Debug, Clone)]
pub struct AudioMixerLayout {
    pub master_mute_rect: UiRect,
    pub device_rows: Vec<(UiRect, AudioDeviceInfo)>,
    pub session_rows: Vec<AudioSessionRowLayout>,
}

/// Layout for a single AI provider quota window bar.
#[derive(Debug, Clone)]
pub struct QuotaWindowLayout {
    pub label: String,
    pub used_percent: f32,
    pub bar_rect: UiRect,
    /// Horizontal x-coordinate of the red expected-pace marker, if provided.
    pub pace_marker_x: Option<f32>,
}

/// Layout for a single AI provider card.
#[derive(Debug, Clone)]
pub struct ProviderCardLayout {
    pub card_rect: UiRect,
    pub provider_name: String,
    pub status_note: Option<String>,
    pub windows: Vec<QuotaWindowLayout>,
}

/// Layout for the AI Quotas panel.
#[derive(Debug, Clone)]
pub struct AiQuotasLayout {
    pub provider_cards: Vec<ProviderCardLayout>,
    pub chart_rect: UiRect,
}

/// Layout for the Local AI (`llama-server`) panel.
#[derive(Debug, Clone)]
pub struct LocalAiLayout {
    pub model_buttons: Vec<(UiRect, String, bool)>,
    pub toggle_button_rect: UiRect,
    pub telemetry_rect: UiRect,
    pub sparkline_rect: UiRect,
}

/// Layout for the Launcher / Search panel.
#[derive(Debug, Clone)]
pub struct LauncherLayout {
    pub search_box_rect: UiRect,
    pub result_rows: Vec<(UiRect, SearchResultItem)>,
}

/// Layout for the Control Center summary panel.
#[derive(Debug, Clone)]
pub struct ControlCenterLayout {
    pub stats_rect: UiRect,
    pub quick_toggles: Vec<(UiRect, String, ShellCommand)>,
}

/// Computed geometry and hit targets for the currently open overlay panel.
#[derive(Debug, Clone)]
pub struct PanelLayout {
    pub active_panel: ActivePanel,
    pub card_rect: UiRect,
    pub header_rect: UiRect,
    pub close_rect: UiRect,
    pub audio_panel: Option<AudioMixerLayout>,
    pub ai_quotas_panel: Option<AiQuotasLayout>,
    pub local_ai_panel: Option<LocalAiLayout>,
    pub launcher_panel: Option<LauncherLayout>,
    pub control_center_panel: Option<ControlCenterLayout>,
    pub hit_targets: Vec<HitTarget>,
}

impl PanelLayout {
    /// Computes the centered floating glass panel layout directly below the center notch.
    pub fn compute(
        width: f32,
        height: f32,
        state: &ShellState,
        search_results: &[SearchResultItem],
        expected_pace_markers: &[f32],
        available_models: &[String],
    ) -> Option<Self> {
        if state.active_panel == ActivePanel::None {
            return None;
        }

        let panel_w = 640.0_f32.min((width - 24.0).max(240.0));
        let panel_x = ((width - panel_w) * 0.5).max(12.0);
        let panel_y = 40.0;
        let max_panel_h = (height - panel_y - 12.0).clamp(180.0, 300.0);

        let mut hit_targets = Vec::new();
        let pad = 16.0;
        let header_h = 26.0;
        let inner_w = (panel_w - 2.0 * pad).max(0.0);

        let mut audio_panel = None;
        let mut ai_quotas_panel = None;
        let mut local_ai_panel = None;
        let mut launcher_panel = None;
        let mut control_center_panel = None;

        let content_y = panel_y + pad + header_h + 12.0;
        let content_h: f32;

        match state.active_panel {
            ActivePanel::AudioMixer => {
                let mut cursor_y = content_y;
                let master_mute_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 30.0);
                hit_targets.push(HitTarget {
                    rect: master_mute_rect,
                    command: ShellCommand::ToggleMasterMute,
                });
                cursor_y += 38.0;

                let mut device_rows = Vec::new();
                for dev in state.audio.devices.iter().take(3) {
                    let rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 28.0);
                    hit_targets.push(HitTarget {
                        rect,
                        command: ShellCommand::SwitchDefaultAudioDevice {
                            device_id: dev.id.clone(),
                        },
                    });
                    device_rows.push((rect, dev.clone()));
                    cursor_y += 32.0;
                }

                if !state.audio.sessions.is_empty() {
                    cursor_y += 4.0;
                }

                let mut session_rows = Vec::new();
                for sess in state.audio.sessions.iter().take(3) {
                    let row_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 28.0);
                    let bar_w = (inner_w * 0.52).max(100.0);
                    let bar_rect = UiRect::new(
                        row_rect.right() - bar_w - 10.0,
                        row_rect.y + 8.0,
                        bar_w,
                        12.0,
                    );
                    let seg_w = bar_rect.w / 10.0;
                    for step in 1..=10u8 {
                        let seg_rect = UiRect::new(
                            bar_rect.x + f32::from(step - 1) * seg_w,
                            bar_rect.y,
                            seg_w,
                            bar_rect.h,
                        );
                        hit_targets.push(HitTarget {
                            rect: seg_rect,
                            command: ShellCommand::SetSessionVolume {
                                pid: sess.pid,
                                volume_percent: step * 10,
                            },
                        });
                    }
                    session_rows.push(AudioSessionRowLayout {
                        row_rect,
                        bar_rect,
                        session: sess.clone(),
                    });
                    cursor_y += 32.0;
                }

                content_h = (cursor_y - content_y).max(80.0);
                audio_panel = Some(AudioMixerLayout {
                    master_mute_rect,
                    device_rows,
                    session_rows,
                });
            }
            ActivePanel::AiQuotas => {
                let mut cursor_y = content_y;
                let mut provider_cards = Vec::new();
                let mut pace_idx = 0usize;

                let providers: Vec<_> = state.ai_quotas.providers.iter().take(2).collect();
                for provider in providers {
                    let win_count = provider.windows.len().max(1) as f32;
                    let card_h = 28.0 + win_count * 24.0;
                    let card_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, card_h);
                    let mut windows = Vec::new();
                    let mut win_y = card_rect.y + 24.0;

                    for win in &provider.windows {
                        let bar_rect = UiRect::new(
                            card_rect.x + 12.0,
                            win_y + 12.0,
                            (card_rect.w - 24.0).max(40.0),
                            7.0,
                        );
                        let pace_marker_x = expected_pace_markers.get(pace_idx).map(|pct| {
                            let clamped = pct.clamp(0.0, 100.0) / 100.0;
                            bar_rect.x + bar_rect.w * clamped
                        });
                        pace_idx += 1;

                        windows.push(QuotaWindowLayout {
                            label: win.label.clone(),
                            used_percent: win.used_percent,
                            bar_rect,
                            pace_marker_x,
                        });
                        win_y += 24.0;
                    }

                    provider_cards.push(ProviderCardLayout {
                        card_rect,
                        provider_name: provider.provider.clone(),
                        status_note: provider.status_note.clone(),
                        windows,
                    });
                    cursor_y += card_h + 8.0;
                }

                if provider_cards.is_empty() {
                    cursor_y += 40.0;
                }

                let chart_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 60.0);
                cursor_y += 64.0;
                content_h = (cursor_y - content_y).max(120.0);

                ai_quotas_panel = Some(AiQuotasLayout {
                    provider_cards,
                    chart_rect,
                });
            }
            ActivePanel::LocalAi => {
                let mut cursor_y = content_y;
                let models: Vec<String> = if available_models.is_empty() {
                    vec![
                        state
                            .local_ai
                            .active_model
                            .clone()
                            .unwrap_or_else(|| "qwen2.5-7b-instruct".to_owned()),
                        "llama-3.2-3b-instruct".to_owned(),
                    ]
                } else {
                    available_models.iter().take(4).cloned().collect()
                };

                let mut model_buttons = Vec::new();
                let chip_cols = models.len().clamp(1, 2) as f32;
                let chip_gap = 8.0;
                let chip_w = (inner_w - chip_gap * (chip_cols - 1.0)) / chip_cols;
                for (idx, model) in models.iter().enumerate() {
                    let col = (idx % 2) as f32;
                    let row = (idx / 2) as f32;
                    let is_active = state
                        .local_ai
                        .active_model
                        .as_deref()
                        .is_some_and(|m| m == model);
                    let btn_rect = UiRect::new(
                        panel_x + pad + col * (chip_w + chip_gap),
                        cursor_y + row * 34.0,
                        chip_w,
                        28.0,
                    );
                    hit_targets.push(HitTarget {
                        rect: btn_rect,
                        command: ShellCommand::StartLocalAiModel {
                            model_name: model.clone(),
                        },
                    });
                    model_buttons.push((btn_rect, model.clone(), is_active));
                }
                let model_rows = models.len().div_ceil(2) as f32;
                cursor_y += model_rows * 34.0 + 4.0;

                let toggle_button_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 32.0);
                let toggle_cmd = match state.local_ai.status {
                    LocalAiStatus::Running | LocalAiStatus::Starting => {
                        ShellCommand::StopLocalAiModel
                    }
                    LocalAiStatus::Stopped | LocalAiStatus::Error => {
                        ShellCommand::StartLocalAiModel {
                            model_name: models
                                .first()
                                .cloned()
                                .unwrap_or_else(|| "default".to_owned()),
                        }
                    }
                };
                hit_targets.push(HitTarget {
                    rect: toggle_button_rect,
                    command: toggle_cmd,
                });
                cursor_y += 40.0;

                let telemetry_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 22.0);
                cursor_y += 28.0;

                let sparkline_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 58.0);
                cursor_y += 62.0;

                content_h = (cursor_y - content_y).max(120.0);
                local_ai_panel = Some(LocalAiLayout {
                    model_buttons,
                    toggle_button_rect,
                    telemetry_rect,
                    sparkline_rect,
                });
            }
            ActivePanel::Launcher => {
                let mut cursor_y = content_y;
                let search_box_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 34.0);
                cursor_y += 42.0;

                let mut result_rows = Vec::new();
                for item in search_results.iter().take(5) {
                    let row_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 34.0);
                    hit_targets.push(HitTarget {
                        rect: row_rect,
                        command: ShellCommand::ExecuteSearchResult {
                            id: item.id.clone(),
                        },
                    });
                    result_rows.push((row_rect, item.clone()));
                    cursor_y += 38.0;
                }

                if result_rows.is_empty() {
                    cursor_y += 32.0;
                }

                content_h = (cursor_y - content_y).max(80.0);
                launcher_panel = Some(LauncherLayout {
                    search_box_rect,
                    result_rows,
                });
            }
            ActivePanel::ControlCenter => {
                let mut cursor_y = content_y;
                let stats_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 56.0);
                cursor_y += 66.0;

                let btn_w = ((inner_w - 8.0) * 0.5).max(80.0);
                let mute_rect = UiRect::new(panel_x + pad, cursor_y, btn_w, 34.0);
                let theme_btn_rect = UiRect::new(mute_rect.right() + 8.0, cursor_y, btn_w, 34.0);
                cursor_y += 42.0;

                let appbar_rect = UiRect::new(panel_x + pad, cursor_y, inner_w, 32.0);
                cursor_y += 36.0;

                let quick_toggles = vec![
                    (
                        mute_rect,
                        if state.audio.master_muted {
                            "Unmute Audio".to_owned()
                        } else {
                            "Mute Audio".to_owned()
                        },
                        ShellCommand::ToggleMasterMute,
                    ),
                    (
                        theme_btn_rect,
                        format!("Theme: {}", state.active_theme),
                        ShellCommand::CycleTheme,
                    ),
                    (
                        appbar_rect,
                        "Toggle Fullscreen AppBar".to_owned(),
                        ShellCommand::ToggleFullscreenAppBar,
                    ),
                ];
                for (rect, _, cmd) in &quick_toggles {
                    hit_targets.push(HitTarget {
                        rect: *rect,
                        command: cmd.clone(),
                    });
                }

                content_h = (cursor_y - content_y).max(100.0);
                control_center_panel = Some(ControlCenterLayout {
                    stats_rect,
                    quick_toggles,
                });
            }
            ActivePanel::None => return None,
        }

        let panel_h = (pad + header_h + 12.0 + content_h + pad).min(max_panel_h);
        let card_rect = UiRect::new(panel_x, panel_y, panel_w, panel_h);
        let header_rect = UiRect::new(panel_x + pad, panel_y + pad, inner_w - 32.0, header_h);
        let close_rect = UiRect::new(
            card_rect.right() - pad - 24.0,
            panel_y + pad + 1.0,
            24.0,
            24.0,
        );

        hit_targets.push(HitTarget {
            rect: close_rect,
            command: ShellCommand::ClosePanels,
        });

        Some(Self {
            active_panel: state.active_panel,
            card_rect,
            header_rect,
            close_rect,
            audio_panel,
            ai_quotas_panel,
            local_ai_panel,
            launcher_panel,
            control_center_panel,
            hit_targets,
        })
    }

    /// Returns the [`ShellCommand`] under `(x, y)` if any interactive panel element is hit.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<ShellCommand> {
        self.hit_targets
            .iter()
            .rev()
            .find(|t| t.rect.contains(x, y))
            .map(|t| t.command.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use akita_core::state::{AiQuotaSummary, ProviderQuota, QuotaWindow};

    fn sample_state() -> ShellState {
        ShellState {
            active_panel: ActivePanel::None,
            active_theme: "oriel".to_owned(),
            workspaces: (1..=5)
                .map(|i| WorkspaceInfo {
                    id: format!("ws-{i}"),
                    name: i.to_string(),
                    is_focused: i == 2,
                    window_count: i,
                })
                .collect(),
            ai_quotas: AiQuotaSummary {
                providers: vec![ProviderQuota {
                    provider: "Claude".to_owned(),
                    windows: vec![
                        QuotaWindow {
                            label: "5h".to_owned(),
                            used_percent: 32.0,
                            resets_at: None,
                        },
                        QuotaWindow {
                            label: "7d".to_owned(),
                            used_percent: 58.0,
                            resets_at: None,
                        },
                    ],
                    status_note: None,
                }],
                updated_at: None,
            },
            ..ShellState::default()
        }
    }

    #[test]
    fn rect_contains_bounds() {
        let r = UiRect::new(10.0, 20.0, 100.0, 50.0);
        assert!(r.contains(10.0, 20.0));
        assert!(r.contains(109.9, 69.9));
        assert!(!r.contains(110.0, 20.0));
        assert!(!r.contains(10.0, 70.0));
        assert!(!r.contains(9.9, 20.0));
    }

    #[test]
    fn bar_layout_has_three_separate_islands_and_hit_tests() {
        let state = sample_state();
        let bar = BarLayout::compute(1920.0, 1080.0, &state, 0.0);

        let [left, center, right] = bar.interactive_rects();
        assert_eq!(left.x, 12.0);
        assert_eq!(left.y, 5.0);
        assert_eq!(left.h, 30.0);
        assert_eq!(center.y, 0.0);
        assert!(left.right() < center.x);
        assert!(center.right() < right.x);
        assert_eq!(right.y, 5.0);
        assert_eq!(right.h, 30.0);

        // Workspace 2
        let (ws2_rect, ws2) = &bar.workspace_rects[1];
        assert_eq!(ws2.id, "ws-2");
        assert_eq!(
            bar.hit_test(ws2_rect.center_x(), ws2_rect.center_y()),
            Some(ShellCommand::FocusWorkspace {
                workspace_id: "ws-2".to_owned()
            })
        );

        // CPU -> ControlCenter
        assert_eq!(
            bar.hit_test(bar.cpu_rect.center_x(), bar.cpu_rect.center_y()),
            Some(ShellCommand::TogglePanel(ActivePanel::ControlCenter))
        );

        // Theme cycle
        assert_eq!(
            bar.hit_test(bar.theme_rect.center_x(), bar.theme_rect.center_y()),
            Some(ShellCommand::CycleTheme)
        );

        // Audio mixer toggle
        assert_eq!(
            bar.hit_test(bar.audio_rect.center_x(), bar.audio_rect.center_y()),
            Some(ShellCommand::TogglePanel(ActivePanel::AudioMixer))
        );

        // AI quota toggle
        assert_eq!(
            bar.hit_test(bar.ai_quota_rect.center_x(), bar.ai_quota_rect.center_y()),
            Some(ShellCommand::TogglePanel(ActivePanel::AiQuotas))
        );

        // Local AI toggle
        assert_eq!(
            bar.hit_test(bar.local_ai_rect.center_x(), bar.local_ai_rect.center_y()),
            Some(ShellCommand::TogglePanel(ActivePanel::LocalAi))
        );
    }

    #[test]
    fn dynamic_pill_expands_with_spring_progress() {
        let state = sample_state();
        let compact = BarLayout::compute(1920.0, 1080.0, &state, 0.0);
        let expanded = BarLayout::compute(1920.0, 1080.0, &state, 1.0);
        assert!(expanded.pill_rect.w > compact.pill_rect.w);
        assert!(expanded.pill_rect.h > compact.pill_rect.h);
    }

    #[test]
    fn panel_layout_bounds_and_hit_testing() {
        let mut state = sample_state();
        assert!(PanelLayout::compute(1920.0, 1080.0, &state, &[], &[], &[]).is_none());

        // AudioMixer
        state.active_panel = ActivePanel::AudioMixer;
        state.audio.devices = vec![AudioDeviceInfo {
            id: "dev-1".to_owned(),
            name: "Headphones".to_owned(),
            is_default: true,
            is_muted: false,
            volume_percent: 80,
        }];
        state.audio.sessions = vec![AudioSessionInfo {
            pid: 4242,
            app_name: "Spotify".to_owned(),
            volume_percent: 50,
            is_muted: false,
        }];
        let audio_panel = PanelLayout::compute(1920.0, 1080.0, &state, &[], &[], &[])
            .expect("audio panel layout");
        assert_eq!(audio_panel.card_rect.w, 640.0);
        assert_eq!(audio_panel.card_rect.y, 40.0);
        assert!(audio_panel.card_rect.h <= 300.0);
        let dev_rect = audio_panel.audio_panel.as_ref().unwrap().device_rows[0].0;
        assert_eq!(
            audio_panel.hit_test(dev_rect.center_x(), dev_rect.center_y()),
            Some(ShellCommand::SwitchDefaultAudioDevice {
                device_id: "dev-1".to_owned()
            })
        );

        // AiQuotas
        state.active_panel = ActivePanel::AiQuotas;
        let ai_panel = PanelLayout::compute(1920.0, 1080.0, &state, &[], &[40.0, 60.0], &[])
            .expect("ai panel layout");
        let quotas = ai_panel.ai_quotas_panel.as_ref().unwrap();
        assert_eq!(quotas.provider_cards.len(), 1);
        assert!(quotas.provider_cards[0].windows[0].pace_marker_x.is_some());

        // LocalAi
        state.active_panel = ActivePanel::LocalAi;
        let local_panel = PanelLayout::compute(1920.0, 1080.0, &state, &[], &[], &[])
            .expect("local ai panel layout");
        let toggle = local_panel
            .local_ai_panel
            .as_ref()
            .unwrap()
            .toggle_button_rect;
        assert!(matches!(
            local_panel.hit_test(toggle.center_x(), toggle.center_y()),
            Some(ShellCommand::StartLocalAiModel { .. })
        ));

        // Launcher
        state.active_panel = ActivePanel::Launcher;
        let results = vec![SearchResultItem {
            id: "app:notepad".to_owned(),
            title: "Notepad".to_owned(),
            subtitle: "Text Editor".to_owned(),
            category: "App".to_owned(),
        }];
        let launcher_panel = PanelLayout::compute(1920.0, 1080.0, &state, &results, &[], &[])
            .expect("launcher panel layout");
        let row_rect = launcher_panel.launcher_panel.as_ref().unwrap().result_rows[0].0;
        assert_eq!(
            launcher_panel.hit_test(row_rect.center_x(), row_rect.center_y()),
            Some(ShellCommand::ExecuteSearchResult {
                id: "app:notepad".to_owned()
            })
        );
    }
}
