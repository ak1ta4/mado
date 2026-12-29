//! Configuration loading, saving, and defaults for `akita-shell`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors that can occur when loading or saving [`AkitaConfig`].
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to determine %APPDATA% config directory")]
    NoConfigDir,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML parse error: {0}")]
    TomlRead(#[from] toml::de::Error),
    #[error("TOML serialize error: {0}")]
    TomlWrite(#[from] toml::ser::Error),
}

/// Global hotkey bindings (editable in `%APPDATA%\akita-shell\config.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub launcher: String,
    pub ask_ai: String,
    pub soundswitch: String,
    pub next_wallpaper: String,
    pub theme_cycle: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            launcher: "Ctrl+Q".to_owned(),
            ask_ai: "Alt+Q".to_owned(),
            soundswitch: "Ctrl+Alt+Z".to_owned(),
            next_wallpaper: "Ctrl+Alt+W".to_owned(),
            theme_cycle: "Ctrl+Alt+T".to_owned(),
        }
    }
}

/// Wallpaper rotation settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperConfig {
    /// Directory containing wallpaper images (`.jpg`, `.jpeg`, `.png`, `.bmp`, `.webp`).
    pub folder: String,
    /// Whether to scan subdirectories inside `folder`.
    pub recursive: bool,
}

impl Default for WallpaperConfig {
    fn default() -> Self {
        Self {
            folder: r"D:\OneDrive\Pictures\Wallpapers\Themes".to_owned(),
            recursive: true,
        }
    }
}

/// Window manager integration settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WmConfig {
    pub enabled: bool,
}

impl Default for WmConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Configuration for a local `llama-server` model preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalAiModelConfig {
    pub name: String,
    pub port: u16,
    #[serde(default)]
    pub model_path: String,
    #[serde(default)]
    pub extra_args: Vec<String>,
}

/// Local AI runtime configuration (no API keys or secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalAiConfig {
    pub llama_server_path: String,
    pub models: Vec<LocalAiModelConfig>,
}

impl Default for LocalAiConfig {
    fn default() -> Self {
        Self {
            llama_server_path: r"C:\Users\akita\AppData\Local\Programs\llama-cpp\llama-server.exe"
                .to_owned(),
            models: vec![
                LocalAiModelConfig {
                    name: "tintero-q4".to_owned(),
                    port: 8085,
                    model_path: String::new(),
                    extra_args: Vec::new(),
                },
                LocalAiModelConfig {
                    name: "tintero-iq3".to_owned(),
                    port: 8085,
                    model_path: String::new(),
                    extra_args: Vec::new(),
                },
                LocalAiModelConfig {
                    name: "qwen4-cyber".to_owned(),
                    port: 8080,
                    model_path: String::new(),
                    extra_args: Vec::new(),
                },
            ],
        }
    }
}

/// Audio output allowlist configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    pub allowed_outputs: Vec<String>,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            allowed_outputs: vec![
                "FiiO K11".to_owned(),
                "Salida digital".to_owned(),
                "Optical".to_owned(),
                "S/PDIF".to_owned(),
            ],
        }
    }
}

/// Smooth-style floating islands UI configuration (`v2-smooth`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmoothConfig {
    /// Hide the native Windows taskbar (`Shell_TrayWnd`) using `SW_HIDE` (never auto-hide).
    pub hide_taskbar: bool,
    /// Also hide secondary monitor taskbars (`Shell_SecondaryTrayWnd`).
    pub hide_secondary_taskbar: bool,
}

impl Default for SmoothConfig {
    fn default() -> Self {
        Self {
            hide_taskbar: true,
            hide_secondary_taskbar: true,
        }
    }
}

/// Root configuration for `akita-shell`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AkitaConfig {
    pub label: String,
    pub clock_24h: bool,
    pub autostart: bool,
    pub app_bar: bool,
    pub app_bar_height: u32,
    pub home_server: String,
    pub kairos_url: String,
    pub kairos_token: String,
    pub theme: String,
    #[serde(alias = "shell_theme")]
    pub layout_theme: String,
    pub hotkeys: HotkeyConfig,
    pub wallpaper: WallpaperConfig,
    pub wm: WmConfig,
    pub audio: AudioConfig,
    pub local_ai: LocalAiConfig,
    pub smooth: SmoothConfig,
}

impl Default for AkitaConfig {
    fn default() -> Self {
        Self {
            label: "Mado".to_owned(),
            clock_24h: true,
            autostart: true,
            app_bar: true,
            app_bar_height: 40,
            home_server: "http://127.0.0.1:47800".to_owned(),
            kairos_url: String::new(),
            kairos_token: String::new(),
            theme: "akita-oled".to_owned(),
            layout_theme: "islands".to_owned(),
            hotkeys: HotkeyConfig::default(),
            wallpaper: WallpaperConfig::default(),
            wm: WmConfig::default(),
            audio: AudioConfig::default(),
            local_ai: LocalAiConfig::default(),
            smooth: SmoothConfig::default(),
        }
    }
}

impl AkitaConfig {
    /// Returns `true` when both `kairos_url` and `kairos_token` are configured (non-empty).
    pub fn has_kairos(&self) -> bool {
        !self.kairos_url.trim().is_empty() && !self.kairos_token.trim().is_empty()
    }

    /// Returns the default config file path: `%APPDATA%\mado\config.toml`.
    pub fn default_path() -> Result<PathBuf, ConfigError> {
        let base = dirs::config_dir().ok_or(ConfigError::NoConfigDir)?;
        Ok(base.join("mado").join("config.toml"))
    }

    /// Loads configuration from the default path, migrating from legacy `akita-shell\config.toml`
    /// if present, or creating and returning the default configuration if neither exists.
    pub fn load_or_default() -> Result<Self, ConfigError> {
        let path = Self::default_path()?;
        if !path.exists()
            && let Some(base) = dirs::config_dir()
        {
            let legacy = base.join("akita-shell").join("config.toml");
            if legacy.exists() {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::copy(&legacy, &path);
            }
        }
        if path.exists() {
            let raw = fs::read_to_string(&path)?;
            let cfg: Self = toml::from_str(&raw)?;
            if !raw.contains("[wallpaper]")
                || !raw.contains("next_wallpaper")
                || !raw.contains("ask_ai")
                || !raw.contains("autostart")
                || !raw.contains("kairos_url")
                || !raw.contains("kairos_token")
            {
                let _ = cfg.save_to(&path);
            }
            Ok(cfg)
        } else {
            let cfg = Self::default();
            cfg.save_to(&path)?;
            Ok(cfg)
        }
    }

    /// Loads configuration from a specific TOML file path.
    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        let content = fs::read_to_string(path)?;
        let cfg = toml::from_str(&content)?;
        Ok(cfg)
    }

    /// Saves configuration to the default path.
    pub fn save(&self) -> Result<(), ConfigError> {
        let path = Self::default_path()?;
        self.save_to(&path)
    }

    /// Saves configuration to a specific TOML file path, creating parent directories if needed.
    pub fn save_to(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let serialized = toml::to_string_pretty(self)?;
        fs::write(path, serialized)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_values_match_spec() {
        let cfg = AkitaConfig::default();
        assert_eq!(cfg.label, "Mado");
        assert!(cfg.clock_24h);
        assert!(cfg.autostart);
        assert!(cfg.app_bar);
        assert_eq!(cfg.app_bar_height, 40);
        assert_eq!(cfg.home_server, "http://127.0.0.1:47800");
        assert_eq!(cfg.kairos_url, "");
        assert_eq!(cfg.kairos_token, "");
        assert!(!cfg.has_kairos());
        assert_eq!(cfg.theme, "akita-oled");
        assert_eq!(cfg.hotkeys.launcher, "Ctrl+Q");
        assert_eq!(cfg.hotkeys.ask_ai, "Alt+Q");
        assert_eq!(cfg.hotkeys.soundswitch, "Ctrl+Alt+Z");
        assert_eq!(cfg.hotkeys.next_wallpaper, "Ctrl+Alt+W");
        assert_eq!(cfg.hotkeys.theme_cycle, "Ctrl+Alt+T");
        assert!(cfg.wallpaper.recursive);
        assert!(cfg.wm.enabled);
        assert!(cfg.audio.allowed_outputs.contains(&"FiiO K11".to_owned()));
        assert!(
            cfg.audio
                .allowed_outputs
                .contains(&"Salida digital".to_owned())
        );
        assert_eq!(
            cfg.local_ai.llama_server_path,
            r"C:\Users\akita\AppData\Local\Programs\llama-cpp\llama-server.exe"
        );
        assert_eq!(cfg.local_ai.models.len(), 3);
        assert_eq!(cfg.local_ai.models[0].name, "tintero-q4");
        assert_eq!(cfg.local_ai.models[0].port, 8085);
        assert_eq!(cfg.local_ai.models[1].name, "tintero-iq3");
        assert_eq!(cfg.local_ai.models[1].port, 8085);
        assert_eq!(cfg.local_ai.models[2].name, "qwen4-cyber");
        assert_eq!(cfg.local_ai.models[2].port, 8080);
    }

    #[test]
    fn toml_roundtrip_preserves_config() {
        let cfg = AkitaConfig {
            app_bar_height: 48,
            wm: WmConfig { enabled: true },
            theme: "akita-oled".to_owned(),
            ..Default::default()
        };

        let dir = std::env::temp_dir().join("akita_core_config_test");
        let path = dir.join("config.toml");
        cfg.save_to(&path).expect("save_to should succeed");

        let loaded = AkitaConfig::load_from(&path).expect("load_from should succeed");
        assert_eq!(cfg, loaded);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn kairos_config_roundtrip_and_detection() {
        let cfg = AkitaConfig {
            kairos_url: "http://192.168.1.46:3080".to_owned(),
            kairos_token: "kairos_secret_token".to_owned(),
            ..Default::default()
        };
        assert!(cfg.has_kairos());

        let partial = AkitaConfig {
            kairos_url: "http://192.168.1.46:3080".to_owned(),
            kairos_token: "   ".to_owned(),
            ..Default::default()
        };
        assert!(!partial.has_kairos());

        let dir = std::env::temp_dir().join("akita_core_kairos_config_test");
        let path = dir.join("config.toml");
        cfg.save_to(&path).expect("save_to should succeed");

        let loaded = AkitaConfig::load_from(&path).expect("load_from should succeed");
        assert_eq!(loaded.kairos_url, "http://192.168.1.46:3080");
        assert_eq!(loaded.kairos_token, "kairos_secret_token");
        assert!(loaded.has_kairos());

        let _ = fs::remove_dir_all(&dir);
    }
}
