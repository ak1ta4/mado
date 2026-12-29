//! Win32 platform services and utilities for `akita-shell`.

pub mod appbar;
pub mod autostart;
pub mod error;
pub mod fullscreen;
pub mod glazewm_ipc;
pub mod hotkeys;
pub mod media;
pub mod sysstats;
pub mod taskbar;
pub mod tray;
pub mod wallpaper;
pub mod windows_list;

pub use appbar::{
    AppBarGuard, WindowBackdrop, configure_transparent_overlay_window, move_offscreen,
};
pub use autostart::{is_autostart_enabled, set_autostart};
pub use error::Win32Error;
pub use fullscreen::{WinEventHook, is_foreground_fullscreen};
pub use glazewm_ipc::{GlazeWmClient, parse_glazewm_workspaces_json};
pub use hotkeys::{GlobalHotkeyRegistry, HotkeySpec};
pub use media::{GsmtcClient, decode_image_bytes_to_bgra};
pub use sysstats::SystemStatsSampler;
pub use taskbar::{TaskbarHideGuard, restore_all_taskbars};
pub use tray::TrayIcon;
pub use windows_list::{
    LocalAiProcessHint, ProcessSummary, TaskbarWindow, close_window, detect_local_ai_process_hint,
    extract_file_icon_bgra, extract_window_icon_bgra, focus_or_toggle_window, force_kill_pid,
    force_kill_window, hicon_to_premultiplied_bgra, list_taskbar_windows, list_top_processes,
};
pub use wallpaper::{read_current_wallpaper_path, sample_image_rgb, sample_wallpaper_rgb};
