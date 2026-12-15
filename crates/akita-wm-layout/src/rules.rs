//! Window matching rules and `GlazeWM` YAML configuration importer.

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::geometry::{Direction, EdgeInsets};

/// Identifying metadata for an OS window used to evaluate [`WindowRule`]s.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WindowMeta {
    pub process: String,
    pub class: String,
    pub title: String,
}

/// Action to apply when a [`WindowRule`] matches a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuleAction {
    Ignore,
    SetFloating,
    SetTiling,
    EnablePassthrough,
    DisablePassthrough,
}

/// String matching predicate for window metadata fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StringMatcher {
    Equals(String),
    Regex(String),
    NotRegex(String),
}

impl StringMatcher {
    /// Returns `true` if `value` satisfies this matcher.
    pub fn matches(&self, value: &str) -> bool {
        match self {
            Self::Equals(expected) => value == expected,
            Self::Regex(pattern) => Regex::new(pattern).is_ok_and(|re| re.is_match(value)),
            Self::NotRegex(pattern) => Regex::new(pattern).is_ok_and(|re| !re.is_match(value)),
        }
    }

    /// Validates any compiled regex pattern in this matcher.
    pub fn validate(&self) -> Result<(), WmConfigError> {
        match self {
            Self::Equals(_) => Ok(()),
            Self::Regex(pattern) | Self::NotRegex(pattern) => {
                Regex::new(pattern).map_err(|source| WmConfigError::InvalidRegex {
                    pattern: pattern.clone(),
                    source,
                })?;
                Ok(())
            }
        }
    }
}

/// Single match clause against a window's process, class, and/or title.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[allow(clippy::struct_field_names)]
pub struct WindowMatch {
    pub window_process: Option<StringMatcher>,
    pub window_class: Option<StringMatcher>,
    pub window_title: Option<StringMatcher>,
}

impl WindowMatch {
    /// Returns `true` if all specified matchers match `meta`.
    pub fn matches_meta(&self, meta: &WindowMeta) -> bool {
        let proc_ok = self
            .window_process
            .as_ref()
            .is_none_or(|m| m.matches(&meta.process));
        let class_ok = self
            .window_class
            .as_ref()
            .is_none_or(|m| m.matches(&meta.class));
        let title_ok = self
            .window_title
            .as_ref()
            .is_none_or(|m| m.matches(&meta.title));
        proc_ok && class_ok && title_ok
    }
}

/// Rule mapping one or more match clauses to a list of [`RuleAction`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowRule {
    pub commands: Vec<RuleAction>,
    pub matches: Vec<WindowMatch>,
}

impl WindowRule {
    /// Returns `true` if any match clause in this rule matches `meta`.
    pub fn matches_meta(&self, meta: &WindowMeta) -> bool {
        self.matches.iter().any(|m| m.matches_meta(meta))
    }
}

/// Evaluates all `rules` against `meta`, returning matching actions in order.
pub fn evaluate_rules(rules: &[WindowRule], meta: &WindowMeta) -> Vec<RuleAction> {
    let mut actions = Vec::new();
    for rule in rules {
        if rule.matches_meta(meta) {
            actions.extend_from_slice(&rule.commands);
        }
    }
    actions
}

/// Method used to hide windows on inactive workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HideMethod {
    #[default]
    Cloak,
    Hide,
}

/// Imported workspace entry from a `GlazeWM` configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedWorkspaceConfig {
    pub name: String,
    pub bind_to_monitor: Option<usize>,
}

/// Action triggered by a `GlazeWM` keybinding or binding mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WmAction {
    FocusDirection(Direction),
    MoveDirection(Direction),
    MoveToWorkspace(String),
    FocusWorkspace(String),
    ResizeWidth(f32),
    ResizeHeight(f32),
    EnableBindingMode(String),
    DisableBindingMode(String),
    TogglePause,
    ToggleTilingDirection,
    CycleFocus,
    ToggleFloatingCentered,
    ToggleTiling,
    ToggleFullscreen,
    ToggleMinimized,
    CloseFocused,
    WmExit,
    WmReloadConfig,
    WmRedraw,
    ShellExec(String),
}

/// Keybinding mapping one or more hotkey strings to a sequence of [`WmAction`]s.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WmKeybinding {
    pub bindings: Vec<String>,
    pub actions: Vec<WmAction>,
}

/// Named binding mode (such as `resize` or `passthrough`) with its own keybindings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WmBindingMode {
    pub name: String,
    pub keybindings: Vec<WmKeybinding>,
}

/// Parsed subset of a `GlazeWM` YAML configuration relevant to `akita-wm`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedWmConfig {
    pub inner_gap: i32,
    pub outer_gap: EdgeInsets,
    pub scale_with_dpi: bool,
    pub focused_border_color: Option<String>,
    pub other_border_color: Option<String>,
    pub workspaces: Vec<ImportedWorkspaceConfig>,
    pub window_rules: Vec<WindowRule>,
    pub keybindings: Vec<WmKeybinding>,
    pub binding_modes: Vec<WmBindingMode>,
    pub hide_method: HideMethod,
}

impl Default for ImportedWmConfig {
    fn default() -> Self {
        Self {
            inner_gap: 8,
            outer_gap: EdgeInsets::all(8),
            scale_with_dpi: true,
            focused_border_color: None,
            other_border_color: None,
            workspaces: Vec::new(),
            window_rules: Vec::new(),
            keybindings: Vec::new(),
            binding_modes: Vec::new(),
            hide_method: HideMethod::Cloak,
        }
    }
}

/// Errors returned by [`import_glazewm_yaml`].
#[derive(Debug, Error)]
pub enum WmConfigError {
    #[error("YAML parse error: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("invalid gap value '{0}'")]
    InvalidGap(String),
    #[error("unknown window rule command '{0}'")]
    UnknownCommand(String),
    #[error("invalid keybinding command '{0}'")]
    InvalidKeybindingCommand(String),
    #[error("invalid regex '{pattern}': {source}")]
    InvalidRegex {
        pattern: String,
        source: regex::Error,
    },
}

// --- Raw serde structs for GlazeWM YAML ---

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawGlazeWmConfig {
    gaps: Option<RawGaps>,
    window_effects: Option<RawWindowEffects>,
    workspaces: Vec<RawWorkspace>,
    window_rules: Vec<RawWindowRule>,
    keybindings: Vec<RawKeybinding>,
    binding_modes: Vec<RawBindingMode>,
    general: Option<RawGeneral>,
}

#[derive(Debug, Deserialize)]
struct RawKeybinding {
    commands: Vec<String>,
    bindings: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawBindingMode {
    name: String,
    keybindings: Vec<RawKeybinding>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawGaps {
    scale_with_dpi: Option<bool>,
    inner_gap: Option<RawPxValue>,
    outer_gap: Option<RawOuterGap>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawPxValue {
    Int(i32),
    Str(String),
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawOuterGap {
    Uniform(RawPxValue),
    PerSide {
        top: Option<RawPxValue>,
        right: Option<RawPxValue>,
        bottom: Option<RawPxValue>,
        left: Option<RawPxValue>,
    },
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawWindowEffects {
    focused_window: Option<RawWindowEffectTarget>,
    other_windows: Option<RawWindowEffectTarget>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawWindowEffectTarget {
    border: Option<RawBorderEffect>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawBorderEffect {
    enabled: Option<bool>,
    color: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawWorkspace {
    name: RawWorkspaceName,
    bind_to_monitor: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawWorkspaceName {
    Str(String),
    Int(i64),
}

impl RawWorkspaceName {
    fn into_string(self) -> String {
        match self {
            Self::Str(s) => s,
            Self::Int(n) => n.to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawWindowRule {
    commands: Vec<String>,
    #[serde(rename = "match")]
    matches: RawMatchList,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawMatchList {
    Multiple(Vec<RawWindowMatch>),
    Single(RawWindowMatch),
}

#[derive(Debug, Deserialize)]
#[allow(clippy::struct_field_names)]
struct RawWindowMatch {
    window_process: Option<RawStringMatcher>,
    window_class: Option<RawStringMatcher>,
    window_title: Option<RawStringMatcher>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawStringMatcher {
    equals: Option<String>,
    regex: Option<String>,
    #[serde(alias = "not-regex")]
    not_regex: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawGeneral {
    hide_method: Option<String>,
}

fn parse_px(val: &RawPxValue) -> Result<i32, WmConfigError> {
    match val {
        RawPxValue::Int(n) => Ok(*n),
        RawPxValue::Str(s) => {
            let trimmed = s.trim();
            let numeric = trimmed
                .strip_suffix("px")
                .or_else(|| trimmed.strip_suffix("PX"))
                .unwrap_or(trimmed)
                .trim();
            numeric
                .parse::<i32>()
                .map_err(|_| WmConfigError::InvalidGap(s.clone()))
        }
    }
}

fn parse_command(cmd: &str) -> Result<RuleAction, WmConfigError> {
    let normalized = cmd.trim().to_ascii_lowercase().replace(['_', ' '], "-");
    if normalized == "ignore" {
        Ok(RuleAction::Ignore)
    } else if normalized == "set-floating" || normalized.starts_with("set-floating-") {
        Ok(RuleAction::SetFloating)
    } else if normalized == "set-tiling" || normalized.starts_with("set-tiling-") {
        Ok(RuleAction::SetTiling)
    } else if normalized == "enable-passthrough"
        || (normalized.starts_with("wm-enable-binding-mode") && normalized.contains("passthrough"))
    {
        Ok(RuleAction::EnablePassthrough)
    } else if normalized == "disable-passthrough"
        || (normalized.starts_with("wm-disable-binding-mode") && normalized.contains("passthrough"))
    {
        Ok(RuleAction::DisablePassthrough)
    } else {
        Err(WmConfigError::UnknownCommand(cmd.to_owned()))
    }
}

fn convert_matcher(raw: RawStringMatcher) -> Result<Option<StringMatcher>, WmConfigError> {
    let matcher = if let Some(eq) = raw.equals {
        Some(StringMatcher::Equals(eq))
    } else if let Some(re) = raw.regex {
        Some(StringMatcher::Regex(re))
    } else {
        raw.not_regex.map(StringMatcher::NotRegex)
    };
    if let Some(m) = &matcher {
        m.validate()?;
    }
    Ok(matcher)
}

fn convert_match(raw: RawWindowMatch) -> Result<WindowMatch, WmConfigError> {
    Ok(WindowMatch {
        window_process: raw
            .window_process
            .map(convert_matcher)
            .transpose()?
            .flatten(),
        window_class: raw.window_class.map(convert_matcher).transpose()?.flatten(),
        window_title: raw.window_title.map(convert_matcher).transpose()?.flatten(),
    })
}

fn parse_direction(raw: &str) -> Option<Direction> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "left" => Some(Direction::Left),
        "right" => Some(Direction::Right),
        "up" => Some(Direction::Up),
        "down" => Some(Direction::Down),
        _ => None,
    }
}

fn parse_percent_delta(raw: &str) -> Option<f32> {
    let trimmed = raw.trim().trim_end_matches('%').trim();
    trimmed.parse::<f32>().ok()
}

fn extract_flag_value<'a>(tokens: &[&'a str], flag: &str) -> Option<&'a str> {
    tokens
        .windows(2)
        .find(|pair| pair[0].eq_ignore_ascii_case(flag))
        .map(|pair| pair[1])
}

fn parse_wm_action(cmd: &str) -> Result<WmAction, WmConfigError> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return Err(WmConfigError::InvalidKeybindingCommand(cmd.to_owned()));
    }

    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let verb = parts.next().unwrap_or("").to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();

    match verb.as_str() {
        "focus" => {
            if let Some(dir) = extract_flag_value(&tokens, "--direction").and_then(parse_direction)
            {
                Ok(WmAction::FocusDirection(dir))
            } else if let Some(ws) = extract_flag_value(&tokens, "--workspace") {
                Ok(WmAction::FocusWorkspace(ws.to_owned()))
            } else {
                Err(WmConfigError::InvalidKeybindingCommand(cmd.to_owned()))
            }
        }
        "move" => {
            if let Some(dir) = extract_flag_value(&tokens, "--direction").and_then(parse_direction)
            {
                Ok(WmAction::MoveDirection(dir))
            } else if let Some(ws) = extract_flag_value(&tokens, "--workspace") {
                Ok(WmAction::MoveToWorkspace(ws.to_owned()))
            } else {
                Err(WmConfigError::InvalidKeybindingCommand(cmd.to_owned()))
            }
        }
        "resize" => {
            if let Some(w) = extract_flag_value(&tokens, "--width").and_then(parse_percent_delta) {
                Ok(WmAction::ResizeWidth(w))
            } else if let Some(h) =
                extract_flag_value(&tokens, "--height").and_then(parse_percent_delta)
            {
                Ok(WmAction::ResizeHeight(h))
            } else {
                Err(WmConfigError::InvalidKeybindingCommand(cmd.to_owned()))
            }
        }
        "wm-enable-binding-mode" => extract_flag_value(&tokens, "--name")
            .map(|name| WmAction::EnableBindingMode(name.to_owned()))
            .ok_or_else(|| WmConfigError::InvalidKeybindingCommand(cmd.to_owned())),
        "wm-disable-binding-mode" => extract_flag_value(&tokens, "--name")
            .map(|name| WmAction::DisableBindingMode(name.to_owned()))
            .ok_or_else(|| WmConfigError::InvalidKeybindingCommand(cmd.to_owned())),
        "wm-toggle-pause" => Ok(WmAction::TogglePause),
        "toggle-tiling-direction" => Ok(WmAction::ToggleTilingDirection),
        "wm-cycle-focus" => Ok(WmAction::CycleFocus),
        "toggle-floating" => Ok(WmAction::ToggleFloatingCentered),
        "toggle-tiling" => Ok(WmAction::ToggleTiling),
        "toggle-fullscreen" => Ok(WmAction::ToggleFullscreen),
        "toggle-minimized" => Ok(WmAction::ToggleMinimized),
        "close" => Ok(WmAction::CloseFocused),
        "wm-exit" => Ok(WmAction::WmExit),
        "wm-reload-config" => Ok(WmAction::WmReloadConfig),
        "wm-redraw" => Ok(WmAction::WmRedraw),
        "shell-exec" => {
            if rest.is_empty() {
                Err(WmConfigError::InvalidKeybindingCommand(cmd.to_owned()))
            } else {
                Ok(WmAction::ShellExec(rest.to_owned()))
            }
        }
        _ => Err(WmConfigError::InvalidKeybindingCommand(cmd.to_owned())),
    }
}

fn convert_keybinding(raw: RawKeybinding) -> Result<WmKeybinding, WmConfigError> {
    let mut actions = Vec::with_capacity(raw.commands.len());
    for cmd in &raw.commands {
        actions.push(parse_wm_action(cmd)?);
    }
    Ok(WmKeybinding {
        bindings: raw.bindings,
        actions,
    })
}

fn kb(bindings: &[&str], actions: Vec<WmAction>) -> WmKeybinding {
    WmKeybinding {
        bindings: bindings.iter().map(|s| (*s).to_owned()).collect(),
        actions,
    }
}

/// Returns the default `GlazeWM` keybindings matching the standard user configuration.
pub fn default_glazewm_keybindings() -> Vec<WmKeybinding> {
    vec![
        kb(
            &["alt+h", "alt+left"],
            vec![WmAction::FocusDirection(Direction::Left)],
        ),
        kb(
            &["alt+l", "alt+right"],
            vec![WmAction::FocusDirection(Direction::Right)],
        ),
        kb(
            &["alt+k", "alt+up"],
            vec![WmAction::FocusDirection(Direction::Up)],
        ),
        kb(
            &["alt+j", "alt+down"],
            vec![WmAction::FocusDirection(Direction::Down)],
        ),
        kb(
            &["alt+shift+h", "alt+shift+left"],
            vec![WmAction::MoveDirection(Direction::Left)],
        ),
        kb(
            &["alt+shift+l", "alt+shift+right"],
            vec![WmAction::MoveDirection(Direction::Right)],
        ),
        kb(
            &["alt+shift+k", "alt+shift+up"],
            vec![WmAction::MoveDirection(Direction::Up)],
        ),
        kb(
            &["alt+shift+j", "alt+shift+down"],
            vec![WmAction::MoveDirection(Direction::Down)],
        ),
        kb(
            &["alt+shift+1"],
            vec![
                WmAction::MoveToWorkspace("1".to_owned()),
                WmAction::FocusWorkspace("1".to_owned()),
            ],
        ),
        kb(
            &["alt+shift+2"],
            vec![
                WmAction::MoveToWorkspace("2".to_owned()),
                WmAction::FocusWorkspace("2".to_owned()),
            ],
        ),
        kb(
            &["alt+shift+3"],
            vec![
                WmAction::MoveToWorkspace("3".to_owned()),
                WmAction::FocusWorkspace("3".to_owned()),
            ],
        ),
        kb(
            &["alt+shift+4"],
            vec![
                WmAction::MoveToWorkspace("4".to_owned()),
                WmAction::FocusWorkspace("4".to_owned()),
            ],
        ),
        kb(&["alt+u"], vec![WmAction::ResizeWidth(-2.0)]),
        kb(&["alt+p"], vec![WmAction::ResizeWidth(2.0)]),
        kb(&["alt+o"], vec![WmAction::ResizeHeight(2.0)]),
        kb(&["alt+i"], vec![WmAction::ResizeHeight(-2.0)]),
        kb(
            &["alt+r"],
            vec![WmAction::EnableBindingMode("resize".to_owned())],
        ),
        kb(&["alt+shift+p"], vec![WmAction::TogglePause]),
        kb(&["alt+v"], vec![WmAction::ToggleTilingDirection]),
        kb(&["alt+space"], vec![WmAction::CycleFocus]),
        kb(&["alt+shift+space"], vec![WmAction::ToggleFloatingCentered]),
        kb(&["alt+t"], vec![WmAction::ToggleTiling]),
        kb(&["alt+f"], vec![WmAction::ToggleFullscreen]),
        kb(&["alt+m"], vec![WmAction::ToggleMinimized]),
        kb(&["alt+shift+q"], vec![WmAction::CloseFocused]),
        kb(&["alt+shift+e"], vec![WmAction::WmExit]),
        kb(&["alt+shift+r"], vec![WmAction::WmReloadConfig]),
        kb(&["alt+shift+w"], vec![WmAction::WmRedraw]),
        kb(&["alt+enter"], vec![WmAction::ShellExec("cmd".to_owned())]),
    ]
}

/// Returns the default `GlazeWM` binding modes (`resize` and `passthrough`).
pub fn default_glazewm_binding_modes() -> Vec<WmBindingMode> {
    vec![
        WmBindingMode {
            name: "resize".to_owned(),
            keybindings: vec![
                kb(&["h", "left"], vec![WmAction::ResizeWidth(-2.0)]),
                kb(&["l", "right"], vec![WmAction::ResizeWidth(2.0)]),
                kb(&["k", "up"], vec![WmAction::ResizeHeight(2.0)]),
                kb(&["j", "down"], vec![WmAction::ResizeHeight(-2.0)]),
                kb(
                    &["escape", "enter"],
                    vec![WmAction::DisableBindingMode("resize".to_owned())],
                ),
            ],
        },
        WmBindingMode {
            name: "passthrough".to_owned(),
            keybindings: vec![kb(
                &["ctrl+alt+shift+f12"],
                vec![WmAction::DisableBindingMode("passthrough".to_owned())],
            )],
        },
    ]
}

/// Parses a `GlazeWM` YAML configuration string into an [`ImportedWmConfig`].
pub fn import_glazewm_yaml(yaml: &str) -> Result<ImportedWmConfig, WmConfigError> {
    let raw: RawGlazeWmConfig = serde_yaml::from_str(yaml)?;
    let mut cfg = ImportedWmConfig::default();

    if let Some(gaps) = raw.gaps {
        if let Some(scale) = gaps.scale_with_dpi {
            cfg.scale_with_dpi = scale;
        }
        if let Some(inner) = gaps.inner_gap {
            cfg.inner_gap = parse_px(&inner)?;
        }
        if let Some(outer) = gaps.outer_gap {
            cfg.outer_gap = match outer {
                RawOuterGap::Uniform(v) => EdgeInsets::all(parse_px(&v)?),
                RawOuterGap::PerSide {
                    top,
                    right,
                    bottom,
                    left,
                } => EdgeInsets {
                    top: top.as_ref().map_or(Ok(0), parse_px)?,
                    right: right.as_ref().map_or(Ok(0), parse_px)?,
                    bottom: bottom.as_ref().map_or(Ok(0), parse_px)?,
                    left: left.as_ref().map_or(Ok(0), parse_px)?,
                },
            };
        }
    }

    if let Some(effects) = raw.window_effects {
        if let Some(focused) = effects.focused_window
            && let Some(border) = focused.border
            && border.enabled != Some(false)
        {
            cfg.focused_border_color = border.color;
        }
        if let Some(other) = effects.other_windows
            && let Some(border) = other.border
            && border.enabled != Some(false)
        {
            cfg.other_border_color = border.color;
        }
    }

    for ws in raw.workspaces {
        cfg.workspaces.push(ImportedWorkspaceConfig {
            name: ws.name.into_string(),
            bind_to_monitor: ws.bind_to_monitor,
        });
    }

    for rule in raw.window_rules {
        let mut commands = Vec::with_capacity(rule.commands.len());
        for cmd in &rule.commands {
            commands.push(parse_command(cmd)?);
        }
        let raw_matches = match rule.matches {
            RawMatchList::Single(m) => vec![m],
            RawMatchList::Multiple(ms) => ms,
        };
        let mut matches = Vec::with_capacity(raw_matches.len());
        for m in raw_matches {
            matches.push(convert_match(m)?);
        }
        cfg.window_rules.push(WindowRule { commands, matches });
    }

    for raw_kb in raw.keybindings {
        cfg.keybindings.push(convert_keybinding(raw_kb)?);
    }

    for raw_mode in raw.binding_modes {
        let mut mode_kbs = Vec::with_capacity(raw_mode.keybindings.len());
        for raw_kb in raw_mode.keybindings {
            mode_kbs.push(convert_keybinding(raw_kb)?);
        }
        cfg.binding_modes.push(WmBindingMode {
            name: raw_mode.name,
            keybindings: mode_kbs,
        });
    }

    if let Some(general) = raw.general
        && let Some(method) = general.hide_method
    {
        cfg.hide_method = match method.trim().to_ascii_lowercase().as_str() {
            "hide" => HideMethod::Hide,
            _ => HideMethod::Cloak,
        };
    }

    Ok(cfg)
}
