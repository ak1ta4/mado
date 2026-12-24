//! Win32 platform services and utilities for `akita-shell`.

pub mod appbar;
pub mod autostart;
pub mod error;
pub mod fullscreen;
pub mod glazewm_ipc;
pub mod hotkeys;
pub mod media;
pub mod sysstats;
pub mod tray;
pub mod wallpaper;

pub use appbar::{
    AppBarGuard, WindowBackdrop, configure_transparent_overlay_window, move_offscreen,
};
pub use autostart::{is_autostart_enabled, set_autostart};
pub use error::Win32Error;
pub use fullscreen::{WinEventHook, is_foreground_fullscreen};
pub use glazewm_ipc::{GlazeWmClient, parse_glazewm_workspaces_json};
pub use hotkeys::{GlobalHotkeyRegistry, HotkeySpec};
pub use media::GsmtcClient;
pub use sysstats::SystemStatsSampler;
pub use tray::TrayIcon;
pub use wallpaper::{read_current_wallpaper_path, sample_image_rgb, sample_wallpaper_rgb};
