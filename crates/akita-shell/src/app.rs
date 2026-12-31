//! Native Rust + `WebView2` (`wry`) + Embedded Official `GlazeWM` runtime for `akita-shell`.
//!
//! Renders the exact `akita-notch` HTML/CSS/SVG/JS interface inside a transparent,
//! Per-Monitor-V2 DPI-aware Win32 `WebView2` host with OS-level `SetWindowRgn` click-through,
//! reliable click-outside collapse, native `CoreAudio` `SoundSwitch` (`Ctrl+Alt+Z`, `FiiO` K11 ↔
//! Optical), Razer Synapse mouse battery reader, Antigravity `agy` quotas, passive Local AI
//! control, and the real `GlazeWM` engine running on a dedicated background thread.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::num::NonZeroIsize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use akita_ai_runtime::quotas_collector::{
    fetch_antigravity_quota, fetch_codex_quota, fetch_opencode_go_quota,
};
use akita_audio::{AudioManager, set_default_endpoint_all_roles};
use akita_core::config::AkitaConfig;
use akita_core::state::{AudioState, MediaState, ProviderQuota};
use akita_search::{SearchEntry, SearchIndex};
use akita_win32::{
    AppBarGuard, GlobalHotkeyRegistry, GsmtcClient, HotkeySpec, TrayIcon,
    configure_transparent_overlay_window, is_foreground_fullscreen, move_offscreen, set_autostart,
};
use glazewm_wm::EmbeddedGlazeWm;
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::{debug, error, info, warn};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, RGN_OR, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, VK_CONTROL, VK_LBUTTON, VK_MENU,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DispatchMessageW, GWL_EXSTYLE, GWLP_USERDATA, GetCursorPos, GetForegroundWindow,
    GetMessageW, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IDC_ARROW, KillTimer,
    LoadCursorW, LoadIconW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, MSGFLT_ALLOW,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SPI_SETWORKAREA,
    SW_SHOWNORMAL, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TrackPopupMenu, TranslateMessage, WM_APP, WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY, WM_NCCREATE,
    WM_NULL, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::{PCWSTR, PWSTR, w};
use wry::dpi::{PhysicalPosition, PhysicalSize, Position, Size};
use wry::{Rect, WebView, WebViewBuilder};

use crate::home_client;
use crate::icon_extract::file_icon_data_url;
use crate::keyboard_battery::{KeyboardBatteryInfo, read_keyboard_battery};
use crate::local_ai_manager::LocalAiManager;
use crate::tray_capture::TrayCaptureGuard;
use crate::wallpaper_rotator;

const NOTCH_HTML: &str = include_str!("../assets/notch/index.html");
const NOTCH_CSS: &str = include_str!("../assets/notch/style.css");
const NOTCH_BRIDGE_JS: &str = include_str!("../assets/notch/bridge.js");
const NOTCH_ICONS_JS: &str = include_str!("../assets/notch/icons.js");
const NOTCH_APP_JS: &str = include_str!("../assets/notch/app.js");

const TIMER_MOUSE: usize = 1;
const TIMER_POLL: usize = 2;
const MOUSE_INTERVAL_MS: u32 = 16;
const POLL_INTERVAL_MS: u32 = 1000;

const WM_APP_BG_EVENT: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_IPC: u32 = WM_APP + 3;
const WM_APP_TRAY_UPDATE: u32 = WM_APP + 4;
const WM_APP_APPBAR: u32 = WM_APP + 5;
const ABN_POSCHANGED: usize = 1;

const HOTKEY_LAUNCHER: i32 = 1;
const HOTKEY_SOUNDSWITCH: i32 = 2;
const HOTKEY_ASK: i32 = 3;
const HOTKEY_NEXT_WALLPAPER: i32 = 4;
const HOTKEY_GAMING_MODE: i32 = 5;

const TRAY_CMD_GAMING_MODE: u32 = 100;
const TRAY_CMD_OPEN_CONFIG: u32 = 101;
const TRAY_CMD_RELOAD_CONFIG: u32 = 102;
const TRAY_CMD_RESTART: u32 = 103;
const TRAY_CMD_AUTOSTART: u32 = 104;
const TRAY_CMD_EXIT: u32 = 105;

const QUOTA_REFRESH_SECS: u64 = 180;

fn combined_html() -> String {
    // Strip strict Electron CSP meta tag so inline style/script + local http://127.0.0.1:47800 fetch work.
    let without_csp = NOTCH_HTML.replace(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'\">",
        "",
    );
    let with_css = without_csp.replace(
        "<link rel=\"stylesheet\" href=\"style.css\">",
        &format!("<style>{NOTCH_CSS}</style>"),
    );
    with_css
        .replace(
            "<script src=\"icons.js\"></script>",
            &format!("<script>{NOTCH_BRIDGE_JS}</script>\n<script>{NOTCH_ICONS_JS}</script>"),
        )
        .replace(
            "<script src=\"app.js\"></script>",
            &format!("<script>{NOTCH_APP_JS}</script>"),
        )
}

struct HwndHandle(isize);

impl HasWindowHandle for HwndHandle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let nz = NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        let raw = Win32WindowHandle::new(nz);
        // SAFETY: `self.0` is a valid live `HWND` owned by the current UI thread.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(raw)) })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PhysRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl PhysRect {
    fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Debug, Deserialize)]
struct IpcEnvelope {
    id: u64,
    ch: String,
    #[serde(default)]
    payload: Value,
}

#[derive(Debug, Deserialize)]
struct JsShapeRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct MouseBatteryInfo {
    pub(crate) level: u8,
    pub(crate) charging: bool,
    status: String,
    timestamp_ms: i64,
    product: String,
}

enum BgMessage {
    SearchEntries(Vec<SearchEntry>),
    LiveState {
        audio: AudioState,
        media: MediaState,
        win_title: String,
        win_exe: String,
        lang: String,
    },
    Extras {
        gemini: ProviderQuota,
        opencode: Option<ProviderQuota>,
        codex: Option<ProviderQuota>,
        mouse: Option<MouseBatteryInfo>,
        keyboard: Option<KeyboardBatteryInfo>,
    },
    IpcReply {
        id: u64,
        value: Value,
    },
    NativeEmit(Value),
    AudioRefreshed(AudioState),
    WallpaperFolderUpdated(String),
}

struct ShellApp {
    hwnd: HWND,
    webview: WebView,
    config: AkitaConfig,
    monitor_rect: (i32, i32, i32, i32),
    dpi_scale: f32,
    shape_rects: Vec<PhysRect>,
    panel_open: bool,
    is_hovering_notch: bool,
    prev_lbutton_down: bool,
    is_focusable: bool,
    is_fullscreen: bool,
    gaming_mode: bool,
    updating_app_bar: bool,
    last_audio: AudioState,
    last_media: MediaState,
    last_win_title: String,
    last_win_exe: String,
    last_lang: String,
    last_gemini: Option<ProviderQuota>,
    last_opencode: Option<ProviderQuota>,
    last_codex: Option<ProviderQuota>,
    last_mouse: Option<MouseBatteryInfo>,
    last_keyboard: Option<KeyboardBatteryInfo>,
    bar_tray_pins: Vec<String>,
    launcher_usage: HashMap<String, u32>,
    file_icon_cache: Arc<Mutex<HashMap<String, Option<String>>>>,
    last_thumb_key: String,
    media_thumb_cache: Arc<Mutex<HashMap<String, Option<String>>>>,
    last_pushed_state_json: String,
    soundswitch_hotkey_registered: bool,
    prev_soundswitch_combo: bool,
    ask_hotkey_registered: bool,
    prev_ask_combo: bool,
    app_bar: Option<AppBarGuard>,
    tray: Option<TrayIcon>,
    taskbar_created_msg: u32,
    tray_capture: TrayCaptureGuard,
    hotkeys: GlobalHotkeyRegistry,
    gsmtc: GsmtcClient,
    local_ai: Arc<Mutex<LocalAiManager>>,
    embedded_glazewm: Option<EmbeddedGlazeWm>,
    search_index: SearchIndex,
    bg_tx: Sender<BgMessage>,
    bg_rx: Receiver<BgMessage>,
    ipc_rx: Receiver<String>,
    shutdown_flag: Arc<AtomicBool>,
}

impl ShellApp {
    #[allow(clippy::too_many_arguments)]
    fn new(
        hwnd: HWND,
        config: AkitaConfig,
        monitor_rect: (i32, i32, i32, i32),
        bg_tx: Sender<BgMessage>,
        bg_rx: Receiver<BgMessage>,
        ipc_tx: Sender<String>,
        ipc_rx: Receiver<String>,
        shutdown_flag: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let dpi_scale = primary_monitor_dpi_scale(hwnd);
        let reserved_bar_height =
            reserved_bar_height_px(config.app_bar_height, dpi_scale);
        let overlay_rect = overlay_window_rect(monitor_rect);

        // Register AppBar FIRST so Windows updates `rcWork` BEFORE embedded GlazeWM reads monitors.
        let app_bar = if config.app_bar {
            let (mx, my, mw, _) = monitor_rect;
            match AppBarGuard::new_with_rect_and_callback(
                hwnd,
                (mx, my, mx + mw, my + reserved_bar_height),
                WM_APP_APPBAR,
            ) {
                Ok(guard) => Some(guard),
                Err(err) => {
                    warn!(error = %err, "failed to register AppBarGuard");
                    None
                }
            }
        } else {
            None
        };

        let hwnd_raw = hwnd.0 as usize;
        let webview = WebViewBuilder::new()
            .with_transparent(true)
            .with_html(combined_html())
            .with_ipc_handler(move |req| {
                let body = req.body().to_owned();
                if ipc_tx.send(body).is_ok() {
                    let target = HWND(hwnd_raw as *mut std::ffi::c_void);
                    // SAFETY: `PostMessageW` is thread-safe and posts `WM_APP_IPC` to `hwnd`.
                    unsafe {
                        let _ = PostMessageW(target, WM_APP_IPC, WPARAM(0), LPARAM(0));
                    }
                }
            })
            .with_bounds(Rect {
                position: Position::Physical(PhysicalPosition::new(0, 0)),
                size: Size::Physical(PhysicalSize::new(
                    overlay_rect.2.max(1) as u32,
                    overlay_rect.3.max(1) as u32,
                )),
            })
            .build_as_child(&HwndHandle(hwnd.0 as isize))
            .map_err(|e| format!("wry WebViewBuilder::build_as_child failed: {e}"))?;

        let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        let tray = match TrayIcon::new_default(hwnd, WM_APP_TRAY) {
            Ok(icon) => Some(icon),
            Err(err) => {
                warn!(error = %err, "failed to register system tray icon");
                None
            }
        };

        let mut hotkeys = GlobalHotkeyRegistry::new(Some(hwnd));
        let _ = register_hotkey(&mut hotkeys, HOTKEY_LAUNCHER, &config.hotkeys.launcher);
        let soundswitch_hotkey_registered = register_hotkey(
            &mut hotkeys,
            HOTKEY_SOUNDSWITCH,
            &config.hotkeys.soundswitch,
        );
        let ask_hotkey_registered =
            register_hotkey(&mut hotkeys, HOTKEY_ASK, &config.hotkeys.ask_ai);
        let _ = register_hotkey(
            &mut hotkeys,
            HOTKEY_NEXT_WALLPAPER,
            &config.hotkeys.next_wallpaper,
        );
        let _ = register_hotkey(&mut hotkeys, HOTKEY_GAMING_MODE, "Ctrl+Alt+G");

        // Sync Windows Run autostart entry with config.toml (enabled by default).
        if let Err(err) = set_autostart(config.autostart) {
            warn!(error = %err, enabled = config.autostart, "failed to sync Windows autostart");
        }

        let initial_audio = AudioManager::new().snapshot_filtered(&config.audio.allowed_outputs);
        let gsmtc = GsmtcClient::default();
        let local_ai = Arc::new(Mutex::new(LocalAiManager::new()));

        // Start official embedded GlazeWM asynchronously (non-blocking).
        let embedded_glazewm = if config.wm.enabled {
            match EmbeddedGlazeWm::spawn(None) {
                Ok(wm) => {
                    info!("embedded GlazeWM spawned");
                    Some(wm)
                }
                Err(err) => {
                    warn!(error = %err, "failed to spawn embedded GlazeWM");
                    None
                }
            }
        } else {
            None
        };

        let initial_bar_rect = PhysRect {
            left: 0,
            top: 0,
            right: monitor_rect.2,
            bottom: reserved_bar_height,
        };

        let initial_mouse = read_razer_mouse_battery();
        let initial_keyboard = read_keyboard_battery();
        let bar_tray_pins = load_bar_tray_pins();
        let launcher_usage = load_launcher_usage();
        let tray_capture = TrayCaptureGuard::start(hwnd, WM_APP_TRAY_UPDATE);

        let app = Self {
            hwnd,
            webview,
            config,
            monitor_rect,
            dpi_scale,
            shape_rects: vec![initial_bar_rect],
            panel_open: false,
            is_hovering_notch: false,
            prev_lbutton_down: false,
            is_focusable: false,
            is_fullscreen: false,
            gaming_mode: false,
            updating_app_bar: false,
            last_audio: initial_audio,
            last_media: MediaState::default(),
            last_win_title: String::new(),
            last_win_exe: String::new(),
            last_lang: "ES".to_owned(),
            last_gemini: None,
            last_opencode: None,
            last_codex: None,
            last_mouse: initial_mouse,
            last_keyboard: initial_keyboard,
            bar_tray_pins,
            launcher_usage,
            file_icon_cache: Arc::new(Mutex::new(HashMap::new())),
            last_thumb_key: String::new(),
            media_thumb_cache: Arc::new(Mutex::new(HashMap::new())),
            last_pushed_state_json: String::new(),
            soundswitch_hotkey_registered,
            prev_soundswitch_combo: false,
            ask_hotkey_registered,
            prev_ask_combo: false,
            app_bar,
            tray,
            taskbar_created_msg,
            tray_capture,
            hotkeys,
            gsmtc,
            local_ai,
            embedded_glazewm,
            search_index: SearchIndex::new(),
            bg_tx,
            bg_rx,
            ipc_rx,
            shutdown_flag,
        };

        app.apply_window_region();
        Ok(app)
    }

    fn emit_js(&self, ch: &str, data: &Value) {
        if let Ok(json) = serde_json::to_string(data) {
            let script = format!("window.__notchEmit && window.__notchEmit({ch:?}, {json});");
            let _ = self.webview.evaluate_script(&script);
        }
    }

    fn resolve_js(&self, id: u64, data: &Value) {
        if id == 0 {
            return;
        }
        if let Ok(json) = serde_json::to_string(data) {
            let script = format!("window.__notchResolve && window.__notchResolve({id}, {json});");
            let _ = self.webview.evaluate_script(&script);
        }
    }

    fn apply_window_region(&self) {
        if self.shape_rects.is_empty() {
            return;
        }
        // SAFETY: Creates and combines GDI HRGNs, then transfers ownership of the final region
        // to `SetWindowRgn` (Windows owns and frees the region once set).
        unsafe {
            let combined = CreateRectRgn(0, 0, 0, 0);
            for r in &self.shape_rects {
                let part = CreateRectRgn(r.left, r.top, r.right, r.bottom);
                let _ = CombineRgn(combined, combined, part, RGN_OR);
                let _ = DeleteObject(part);
            }
            let _ = SetWindowRgn(self.hwnd, combined, true);
        }
    }

    fn set_focusable(&mut self, focusable: bool) {
        if self.is_focusable == focusable {
            return;
        }
        self.is_focusable = focusable;
        // SAFETY: `self.hwnd` is valid; toggles `WS_EX_NOACTIVATE` for launcher/input focus.
        unsafe {
            let current = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let noactivate = isize::try_from(WS_EX_NOACTIVATE.0).unwrap_or_default();
            let next = if focusable {
                current & !noactivate
            } else {
                current | noactivate
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next);
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            if focusable {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = self.webview.focus();
            }
        }
    }

    fn on_mouse_timer(&mut self) {
        if self.is_fullscreen {
            return;
        }
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid out-pointer for `GetCursorPos`.
        if unsafe { GetCursorPos(&raw mut pt) }.is_err() {
            return;
        }
        let lx = pt.x - self.monitor_rect.0;
        let ly = pt.y - self.monitor_rect.1;

        // Check hover over center notch (compact strip at top center).
        let center_x = self.monitor_rect.2 / 2;
        let notch_half_w = (150.0 * self.dpi_scale).round() as i32;
        let notch_h = (44.0 * self.dpi_scale).round() as i32;
        let over_notch = ly >= 0 && ly <= notch_h && (lx - center_x).abs() <= notch_half_w;
        if over_notch != self.is_hovering_notch {
            self.is_hovering_notch = over_notch;
            self.emit_js("hover", &Value::Bool(over_notch));
        }

        // Click-outside-to-close: when panel is open and left button transitions down outside all shape rects.
        // SAFETY: `GetAsyncKeyState` has no preconditions.
        let lbutton_down = (unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } as u16 & 0x8000) != 0;
        if self.panel_open && lbutton_down && !self.prev_lbutton_down {
            let inside_any = self.shape_rects.iter().any(|r| r.contains(lx, ly));
            if !inside_any {
                self.panel_open = false;
                self.set_focusable(false);
                self.emit_js("collapse", &Value::Null);
            }
        }
        self.prev_lbutton_down = lbutton_down;

        // Fallback Ctrl+Alt+Z detector if another process (e.g. standalone SoundSwitch)
        // held the global RegisterHotKey slot at startup.
        if !self.soundswitch_hotkey_registered {
            // SAFETY: `GetAsyncKeyState` has no preconditions.
            let combo_down = unsafe {
                (GetAsyncKeyState(i32::from(VK_CONTROL.0)) as u16 & 0x8000) != 0
                    && (GetAsyncKeyState(i32::from(VK_MENU.0)) as u16 & 0x8000) != 0
                    && (GetAsyncKeyState(i32::from(b'Z')) as u16 & 0x8000) != 0
            };
            if combo_down && !self.prev_soundswitch_combo {
                self.cycle_soundswitch();
            }
            self.prev_soundswitch_combo = combo_down;
        }

        // Fallback Alt+Q detector if another process held Alt+Q at startup.
        if !self.ask_hotkey_registered {
            // SAFETY: `GetAsyncKeyState` has no preconditions.
            let combo_down = unsafe {
                (GetAsyncKeyState(i32::from(VK_CONTROL.0)) as u16 & 0x8000) == 0
                    && (GetAsyncKeyState(i32::from(VK_MENU.0)) as u16 & 0x8000) != 0
                    && (GetAsyncKeyState(i32::from(b'Q')) as u16 & 0x8000) != 0
            };
            if combo_down && !self.prev_ask_combo {
                self.emit_js("ask-hotkey", &Value::Null);
            }
            self.prev_ask_combo = combo_down;
        }
    }

    fn reserved_bar_height(&self) -> i32 {
        reserved_bar_height_px(self.config.app_bar_height, self.dpi_scale)
    }

    fn sync_webview_bounds(&self) {
        let overlay = overlay_window_rect(self.monitor_rect);
        let _ = self.webview.set_bounds(Rect {
            position: Position::Physical(PhysicalPosition::new(0, 0)),
            size: Size::Physical(PhysicalSize::new(
                overlay.2.max(1) as u32,
                overlay.3.max(1) as u32,
            )),
        });
    }

    fn ensure_app_bar_position(&mut self) {
        if self.updating_app_bar {
            return;
        }
        self.updating_app_bar = true;
        self.monitor_rect = primary_monitor_rect();
        self.dpi_scale = primary_monitor_dpi_scale(self.hwnd);
        let reserved_bar_height = self.reserved_bar_height();
        if let Some(app_bar) = self.app_bar.as_mut() {
            let (mx, my, mw, _) = self.monitor_rect;
            app_bar.ensure_registered_and_update((mx, my, mx + mw, my + reserved_bar_height));
        }
        self.updating_app_bar = false;
    }

    fn set_gaming_mode(&mut self, enabled: bool) {
        self.gaming_mode = enabled;
        if enabled {
            info!("enabling Gaming Mode: hiding notch and releasing AppBar (GlazeWM stays active)");
            self.panel_open = false;
            self.set_focusable(false);
            let overlay = overlay_window_rect(self.monitor_rect);
            let _ = move_offscreen(self.hwnd, true, overlay);
            self.updating_app_bar = true;
            self.app_bar = None;
            self.updating_app_bar = false;
            if let Some(wm) = self.embedded_glazewm.as_ref() {
                wm.refresh_work_area();
            }
        } else {
            info!("disabling Gaming Mode: restoring notch and AppBar (GlazeWM stays active)");
            self.monitor_rect = primary_monitor_rect();
            // Always query the primary monitor's DPI directly (not `GetDpiForWindow` while
            // `self.hwnd` is still offscreen at `(-32000, -32000)`, which returns a secondary
            // 96 DPI monitor and shrinks the AppBar height from 63px to 42px).
            self.dpi_scale = primary_monitor_dpi_scale(self.hwnd);
            let overlay = overlay_window_rect(self.monitor_rect);
            self.is_fullscreen = false;
            let _ = move_offscreen(self.hwnd, false, overlay);
            self.sync_webview_bounds();
            self.apply_window_region();

            let (nmx, nmy, nmw, _) = self.monitor_rect;
            let reserved_bar_height = self.reserved_bar_height();
            self.updating_app_bar = true;
            if self.config.app_bar {
                if let Some(app_bar) = self.app_bar.as_mut() {
                    app_bar.ensure_registered_and_update((
                        nmx,
                        nmy,
                        nmx + nmw,
                        nmy + reserved_bar_height,
                    ));
                } else {
                    match AppBarGuard::new_with_rect_and_callback(
                        self.hwnd,
                        (nmx, nmy, nmx + nmw, nmy + reserved_bar_height),
                        WM_APP_APPBAR,
                    ) {
                        Ok(guard) => {
                            self.app_bar = Some(guard);
                        }
                        Err(err) => {
                            warn!(error = %err, "failed to restore AppBarGuard after Gaming Mode");
                        }
                    }
                }
            }
            self.updating_app_bar = false;

            if let Some(wm) = self.embedded_glazewm.as_ref() {
                wm.refresh_work_area();
            }
            self.emit_js(
                "native",
                &json!({
                    "type": "audio-toast",
                    "title": "Mado",
                    "device": "Gaming Mode desactivado"
                }),
            );
        }
        self.emit_js("gaming-mode", &Value::Bool(enabled));
    }

    fn on_poll_timer(&mut self) {
        if self.gaming_mode {
            return;
        }
        let fullscreen_now = !self.panel_open && is_foreground_fullscreen(self.hwnd);
        if fullscreen_now != self.is_fullscreen {
            self.is_fullscreen = fullscreen_now;
            let overlay = overlay_window_rect(self.monitor_rect);
            let _ = move_offscreen(self.hwnd, fullscreen_now, overlay);
            if !fullscreen_now {
                self.ensure_app_bar_position();
                if !self.gaming_mode
                    && let Some(wm) = self.embedded_glazewm.as_ref()
                {
                    wm.refresh_work_area();
                }
            }
        }
    }

    fn push_native_state(&mut self, force: bool) {
        let vol = f64::from(self.last_audio.master_volume_percent) / 100.0;
        let media = if self.last_media.title.is_empty() {
            Value::Null
        } else {
            let key = format!("{}|{}", self.last_media.artist, self.last_media.title);
            json!({
                "title": self.last_media.title,
                "artist": self.last_media.artist,
                "album": self.last_media.album,
                "app": self.last_media.source_app,
                "playing": self.last_media.is_playing,
                "key": key,
                "pos": 0,
                "dur": 0,
                "canPrev": true,
                "canNext": true
            })
        };

        let payload = json!({
            "type": "state",
            "vol": vol,
            "mute": self.last_audio.master_muted,
            "mic": 1.0,
            "micMute": false,
            "lang": self.last_lang,
            "langName": self.last_lang,
            "win": {
                "title": self.last_win_title,
                "exe": self.last_win_exe
            },
            "media": media
        });

        if let Ok(serialized) = serde_json::to_string(&payload) {
            if !force && serialized == self.last_pushed_state_json {
                return;
            }
            self.last_pushed_state_json = serialized;
            self.emit_js("native", &payload);
        }
    }

    fn maybe_fetch_media_thumb(&mut self) {
        if self.last_media.title.is_empty() {
            return;
        }
        let key = format!("{}|{}", self.last_media.artist, self.last_media.title);
        if key == self.last_thumb_key {
            return;
        }
        self.last_thumb_key.clone_from(&key);

        if let Ok(guard) = self.media_thumb_cache.lock()
            && let Some(cached) = guard.get(&key)
        {
            if let Some(data_url) = cached {
                self.emit_js(
                    "native",
                    &json!({ "type": "thumb", "key": key, "data": data_url }),
                );
            }
            return;
        }

        let artist = self.last_media.artist.clone();
        let title = self.last_media.title.clone();
        let gsmtc = self.gsmtc.clone();
        let cache = Arc::clone(&self.media_thumb_cache);
        let tx = self.bg_tx.clone();

        std::thread::spawn(move || {
            let data_url = gsmtc
                .query_thumbnail()
                .map(|(mime, bytes)| format!("data:{mime};base64,{}", encode_base64_bytes(&bytes)))
                .or_else(|| fetch_itunes_artwork(&artist, &title));

            if let Ok(mut guard) = cache.lock() {
                guard.insert(key.clone(), data_url.clone());
            }
            if let Some(data) = data_url {
                let _ = tx.send(BgMessage::NativeEmit(json!({
                    "type": "thumb",
                    "key": key,
                    "data": data
                })));
            }
        });
    }

    fn on_bg_event(&mut self) {
        let mut push_state = false;
        let mut push_extras = false;
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMessage::SearchEntries(entries) => {
                    for entry in entries {
                        self.search_index.upsert_entry(entry);
                    }
                    let list = self.launcher_items_json();
                    self.emit_js("launcher-index", &list);
                }
                BgMessage::LiveState {
                    audio,
                    media,
                    win_title,
                    win_exe,
                    lang,
                } => {
                    self.last_audio = audio;
                    self.last_media = media;
                    self.last_win_title = win_title;
                    self.last_win_exe = win_exe;
                    self.last_lang = lang;
                    self.maybe_fetch_media_thumb();
                    push_state = true;
                }
                BgMessage::Extras {
                    gemini,
                    opencode,
                    codex,
                    mouse,
                    keyboard,
                } => {
                    self.last_gemini = Some(gemini);
                    self.last_opencode = opencode;
                    self.last_codex = codex;
                    self.last_mouse = mouse;
                    self.last_keyboard = keyboard;
                    push_extras = true;
                }
                BgMessage::IpcReply { id, value } => {
                    self.resolve_js(id, &value);
                }
                BgMessage::NativeEmit(payload) => {
                    self.emit_js("native", &payload);
                }
                BgMessage::AudioRefreshed(audio) => {
                    self.last_audio = audio;
                    push_state = true;
                }
                BgMessage::WallpaperFolderUpdated(folder) => {
                    self.config.wallpaper.folder.clone_from(&folder);
                    let _ = self.config.save();
                    self.emit_js(
                        "native",
                        &json!({
                            "type": "audio-toast",
                            "title": "Carpeta de fondos",
                            "device": folder
                        }),
                    );
                }
            }
        }
        if push_state && !self.is_fullscreen {
            self.push_native_state(false);
        }
        if push_extras {
            let data = self.build_bar_extras_json();
            self.emit_js("native", &json!({ "type": "bar-extras", "data": data }));
        }
    }

    fn on_tray_update(&self) {
        if let Some(list) = self.tray_capture.take_snapshot_if_dirty() {
            self.emit_js("native", &json!({ "type": "tray", "list": list }));
        }
    }

    fn spawn_async_reply<F>(&self, id: u64, f: F)
    where
        F: FnOnce() -> Value + Send + 'static,
    {
        let tx = self.bg_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let value = f();
            if tx.send(BgMessage::IpcReply { id, value }).is_ok() {
                post_bg_wakeup(hwnd_raw);
            }
        });
    }

    fn on_ipc_event(&mut self) {
        while let Ok(raw) = self.ipc_rx.try_recv() {
            let env: IpcEnvelope = match serde_json::from_str(&raw) {
                Ok(e) => e,
                Err(err) => {
                    debug!(error = %err, "failed to parse notch IPC envelope");
                    continue;
                }
            };
            self.handle_ipc(env);
        }
    }

    fn handle_ipc(&mut self, env: IpcEnvelope) {
        match env.ch.as_str() {
            "config" => {
                let folders = default_folders_json();
                let cfg = json!({
                    "label": self.config.label,
                    "clock24h": self.config.clock_24h,
                    "autostart": self.config.autostart,
                    "folders": folders,
                    "chime": false,
                    "mediaIgnore": ["Claude"],
                    "appBar": self.config.app_bar,
                    "appBarHeight": self.config.app_bar_height,
                    "homeServer": self.config.home_server,
                    "collapseDelay": 1200,
                    "tray": true,
                    "launcherHotkey": self.config.hotkeys.launcher,
                    "barTrayPins": self.bar_tray_pins,
                    "rim": true,
                    "rimStrength": 1
                });
                self.resolve_js(env.id, &cfg);
                self.push_native_state(true);
                let tray_list = self.tray_capture.snapshot();
                self.emit_js("native", &json!({ "type": "tray", "list": tray_list }));
            }
            "shape" => {
                if let Ok(rects) = serde_json::from_value::<Vec<JsShapeRect>>(env.payload)
                    && !rects.is_empty()
                {
                    let s = f64::from(self.dpi_scale);
                    let next: Vec<PhysRect> = rects
                        .into_iter()
                        .map(|r| PhysRect {
                            left: (r.x * s).floor() as i32,
                            top: (r.y * s).floor() as i32,
                            right: ((r.x + r.width) * s).ceil() as i32,
                            bottom: ((r.y + r.height) * s).ceil() as i32,
                        })
                        .collect();
                    if next != self.shape_rects {
                        self.shape_rects = next;
                        self.apply_window_region();
                    }
                }
            }
            "panel-open" => {
                let open = env.payload.as_bool().unwrap_or(false);
                self.panel_open = open;
                if !open {
                    self.set_focusable(false);
                }
            }
            "focusable" => {
                let on = env.payload.as_bool().unwrap_or(false);
                self.set_focusable(on);
            }
            "native" => self.handle_native_cmd(&env.payload),
            "bar-extras" => {
                let resp = self.build_bar_extras_json();
                self.resolve_js(env.id, &resp);
            }
            "local-ai-status" => {
                let mgr = Arc::clone(&self.local_ai);
                self.spawn_async_reply(env.id, move || {
                    mgr.lock()
                        .map_or(Value::Null, |mut m| m.status_json())
                });
            }
            "local-ai-select" => {
                let id_opt = env.payload.as_str().map(ToOwned::to_owned);
                let mgr = Arc::clone(&self.local_ai);
                self.spawn_async_reply(env.id, move || {
                    mgr.lock().map_or(Value::Null, |mut m| {
                        if let Some(id) = id_opt.as_deref() {
                            m.select(id);
                        }
                        m.status_json()
                    })
                });
            }
            "local-ai-start" => {
                let id_opt = env.payload.as_str().map(ToOwned::to_owned);
                let mgr = Arc::clone(&self.local_ai);
                self.spawn_async_reply(env.id, move || {
                    mgr.lock().map_or(Value::Null, |mut m| {
                        m.start(id_opt.as_deref());
                        m.status_json()
                    })
                });
            }
            "local-ai-stop" => {
                let mgr = Arc::clone(&self.local_ai);
                self.spawn_async_reply(env.id, move || {
                    mgr.lock().map_or(Value::Null, |mut m| {
                        m.stop();
                        m.status_json()
                    })
                });
            }
            "local-ai-copy" => {
                let url = self.local_ai.lock().map_or_else(
                    |_| "http://127.0.0.1:8085/v1".to_owned(),
                    |m| m.active_api_url(),
                );
                let _ = std::process::Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!("Set-Clipboard -Value '{url}'"),
                    ])
                    .spawn();
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "launcher-index" => {
                let list = self.launcher_items_json();
                self.resolve_js(env.id, &list);
            }
            "launcher-files" => {
                let q = env.payload.as_str().unwrap_or("").trim().to_owned();
                if q.len() < 2 {
                    self.resolve_js(env.id, &Value::Array(Vec::new()));
                } else {
                    self.spawn_async_reply(env.id, move || search_user_files(&q, 8));
                }
            }
            "launcher-open" => {
                let item_type = env
                    .payload
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("app");
                let item_id = env
                    .payload
                    .get("id")
                    .or_else(|| env.payload.get("path"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !item_id.is_empty() {
                    let key = format!("{item_type}:{item_id}");
                    *self.launcher_usage.entry(key).or_insert(0) += 1;
                    save_launcher_usage(&self.launcher_usage);
                }

                if let Some(target) = env
                    .payload
                    .get("target")
                    .or_else(|| env.payload.get("path"))
                    .and_then(Value::as_str)
                {
                    launch_shell_target(target);
                } else if let Some(id) = env.payload.get("id").and_then(Value::as_str)
                    && let Some(entry) = self.search_index.entries().iter().find(|e| e.id == id)
                {
                    let t = entry.exec_target.clone();
                    launch_shell_target(&t);
                }
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "launcher-reveal" => {
                if let Some(path) = env.payload.as_str() {
                    let _ = std::process::Command::new("explorer.exe")
                        .args(["/select,", path])
                        .spawn();
                }
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "open-home" => {
                launch_shell_target(&self.config.home_server);
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "open-folder" => {
                let idx = env.payload.as_u64().unwrap_or(0) as usize;
                let folders = default_folder_paths();
                if let Some(path) = folders.get(idx) {
                    launch_shell_target(path);
                }
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "open-uri" => {
                if let Some(u) = env.payload.as_str() {
                    launch_shell_target(u);
                }
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "wallpaper-next" => {
                self.rotate_wallpaper();
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "wallpaper-pick" => {
                let initial = self.config.wallpaper.folder.clone();
                let tx = self.bg_tx.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    if let Some(picked) = wallpaper_rotator::pick_wallpaper_folder(&initial)
                        && tx.send(BgMessage::WallpaperFolderUpdated(picked)).is_ok()
                    {
                        post_bg_wakeup(hwnd_raw);
                    }
                });
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "launch" => {
                if let Some(w) = env.payload.as_str() {
                    let target = match w {
                        "taskmgr" => "taskmgr.exe",
                        "terminal" => "wt.exe",
                        "explorer" => "explorer.exe",
                        other => other,
                    };
                    launch_shell_target(target);
                }
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "power" => {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                if let Some(action) = env.payload.as_str() {
                    match action {
                        "lock" => {
                            let _ = std::process::Command::new("rundll32.exe")
                                .args(["user32.dll,LockWorkStation"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        "sleep" => {
                            let _ = std::process::Command::new("rundll32.exe")
                                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        "signout" => {
                            let _ = std::process::Command::new("shutdown.exe")
                                .arg("/l")
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        "restart" => {
                            let _ = std::process::Command::new("shutdown.exe")
                                .args(["/r", "/t", "0"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        "shutdown" => {
                            let _ = std::process::Command::new("shutdown.exe")
                                .args(["/s", "/t", "0"])
                                .creation_flags(CREATE_NO_WINDOW)
                                .spawn();
                        }
                        "restart-mado" => {
                            self.restart_self();
                        }
                        "reload-mado" => {
                            self.reload_config();
                        }
                        "toggle-autostart" => {
                            self.toggle_autostart();
                        }
                        "switch-islands" => {
                            self.config.layout_theme = "islands".to_owned();
                            let _ = self.config.save();
                            self.app_bar = None;
                            self.embedded_glazewm = None;
                            if let Ok(exe) = std::env::current_exe() {
                                let _ = std::process::Command::new(exe)
                                    .args(["--theme", "islands", "--switch-delay"])
                                    .spawn();
                            }
                            unsafe {
                                PostQuitMessage(0);
                            }
                        }
                        "exit-mado" => {
                            self.quit();
                        }
                        _ => {}
                    }
                }
                self.resolve_js(env.id, &Value::Bool(true));
            }
            "power-plans" => {
                self.resolve_js(env.id, &json!([]));
            }
            "theme-get" => {
                self.resolve_js(env.id, &Value::Bool(false));
            }
            "stats" => {
                let base = self.config.home_server.clone();
                self.spawn_async_reply(env.id, move || home_client::get_stats(&base));
            }
            "todos" => {
                let src = home_client::RemindersSource::from_config(&self.config);
                self.spawn_async_reply(env.id, move || home_client::get_todos(&src));
            }
            "todo-add" => {
                let src = home_client::RemindersSource::from_config(&self.config);
                let text = env
                    .payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let due = env
                    .payload
                    .get("due")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                self.spawn_async_reply(env.id, move || home_client::todo_add(&src, &text, &due));
            }
            "todo-update" => {
                let src = home_client::RemindersSource::from_config(&self.config);
                let id_str = env
                    .payload
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let text = env
                    .payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let due = env
                    .payload
                    .get("due")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                self.spawn_async_reply(env.id, move || {
                    home_client::todo_update(&src, &id_str, &text, &due)
                });
            }
            "todo-toggle" => {
                let src = home_client::RemindersSource::from_config(&self.config);
                let id_str = env.payload.as_str().unwrap_or("").to_owned();
                self.spawn_async_reply(env.id, move || home_client::todo_toggle(&src, &id_str));
            }
            "todo-delete" => {
                let src = home_client::RemindersSource::from_config(&self.config);
                let id_str = env.payload.as_str().unwrap_or("").to_owned();
                self.spawn_async_reply(env.id, move || home_client::todo_delete(&src, &id_str));
            }
            "set-pins" => {
                if let Some(arr) = env.payload.as_array() {
                    self.bar_tray_pins = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect();
                    save_bar_tray_pins(&self.bar_tray_pins);
                }
                self.resolve_js(env.id, &json!(self.bar_tray_pins));
            }
            "file-icon" => {
                let path = env.payload.as_str().unwrap_or("").to_owned();
                if path.is_empty() {
                    self.resolve_js(env.id, &Value::Null);
                } else if let Some(cached) = self
                    .file_icon_cache
                    .lock()
                    .ok()
                    .and_then(|c| c.get(&path).cloned())
                {
                    let val = cached.map_or(Value::Null, Value::String);
                    self.resolve_js(env.id, &val);
                } else {
                    let cache = Arc::clone(&self.file_icon_cache);
                    self.spawn_async_reply(env.id, move || {
                        let extracted = file_icon_data_url(&path);
                        let val = extracted
                            .as_ref()
                            .map_or(Value::Null, |s| Value::String(s.clone()));
                        if let Ok(mut c) = cache.lock() {
                            if c.len() > 256 {
                                c.clear();
                            }
                            c.insert(path, extracted);
                        }
                        val
                    });
                }
            }
            "tray-click" => {
                if let Some(key) = env.payload.get("key").and_then(Value::as_str) {
                    let button = env
                        .payload
                        .get("button")
                        .and_then(Value::as_str)
                        .unwrap_or("left");
                    self.tray_capture.click(key, button);
                }
            }
            "gaming-mode-get" => {
                self.resolve_js(env.id, &Value::Bool(self.gaming_mode));
            }
            "gaming-mode-toggle" => {
                let next = !self.gaming_mode;
                self.set_gaming_mode(next);
                self.resolve_js(env.id, &Value::Bool(next));
            }
            "theme-toggle" | "power-plan-set" | "ai-ask-select" | "ai-ask-reset" => {
                self.resolve_js(env.id, &Value::Null);
            }
            "ai-ask" => {
                self.resolve_js(
                    env.id,
                    &json!({ "ok": false, "error": "Usa la pestaña IA Local o T3 Code." }),
                );
            }
            "hold" | "context-menu" | "log" => {}
            other => {
                debug!(ch = other, "unhandled notch IPC channel");
                self.resolve_js(env.id, &Value::Null);
            }
        }
    }

    fn handle_native_cmd(&mut self, payload: &Value) {
        let Some(cmd) = payload.get("cmd").and_then(Value::as_str) else {
            return;
        };
        match cmd {
            "vol" => {
                if let Some(v) = payload.get("v").and_then(Value::as_f64) {
                    let pct = (v.clamp(0.0, 1.0) * 100.0).round() as u8;
                    self.last_audio.master_volume_percent = pct;
                    self.last_audio.master_muted = false;
                    self.push_native_state(false);
                    std::thread::spawn(move || {
                        let _ = AudioManager::new().set_master_volume(pct);
                    });
                }
            }
            "mute" => {
                self.last_audio.master_muted = !self.last_audio.master_muted;
                self.push_native_state(false);
                std::thread::spawn(move || {
                    let _ = AudioManager::new().toggle_master_mute();
                });
            }
            "devices" => {
                let allowed = self.config.audio.allowed_outputs.clone();
                let tx = self.bg_tx.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    let snap = AudioManager::new().snapshot_filtered(&allowed);
                    let list: Vec<Value> = snap
                        .devices
                        .iter()
                        .map(|d| {
                            json!({
                                "id": d.id,
                                "name": d.name,
                                "def": d.is_default
                            })
                        })
                        .collect();
                    if tx
                        .send(BgMessage::NativeEmit(json!({ "type": "devices", "list": list })))
                        .is_ok()
                    {
                        post_bg_wakeup(hwnd_raw);
                    }
                });
            }
            "setdevice" => {
                if let Some(id) = payload.get("id").and_then(Value::as_str) {
                    let id_owned = id.to_owned();
                    let allowed = self.config.audio.allowed_outputs.clone();
                    let tx = self.bg_tx.clone();
                    let hwnd_raw = self.hwnd.0 as usize;
                    std::thread::spawn(move || {
                        if set_default_endpoint_all_roles(&id_owned).is_ok() {
                            let snap = AudioManager::new().snapshot_filtered(&allowed);
                            let dev_name = snap
                                .devices
                                .iter()
                                .find(|d| d.id == id_owned || d.is_default)
                                .map_or_default(|d| d.name.clone());
                            let _ = tx.send(BgMessage::AudioRefreshed(snap));
                            if !dev_name.is_empty() {
                                let _ = tx.send(BgMessage::NativeEmit(json!({
                                    "type": "audio-toast",
                                    "title": "Playback Device",
                                    "device": dev_name
                                })));
                            }
                            post_bg_wakeup(hwnd_raw);
                        }
                    });
                }
            }
            "sessions" => {
                let allowed = self.config.audio.allowed_outputs.clone();
                let tx = self.bg_tx.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    let snap = AudioManager::new().snapshot_filtered(&allowed);
                    let list: Vec<Value> = snap
                        .sessions
                        .iter()
                        .map(|s| {
                            let exe = process_exe_path(s.pid);
                            json!({
                                "key": s.pid.to_string(),
                                "name": s.app_name,
                                "vol": f64::from(s.volume_percent) / 100.0,
                                "mute": s.is_muted,
                                "sys": s.pid == 0,
                                "exe": exe
                            })
                        })
                        .collect();
                    if tx
                        .send(BgMessage::NativeEmit(json!({ "type": "sessions", "list": list })))
                        .is_ok()
                    {
                        post_bg_wakeup(hwnd_raw);
                    }
                });
            }
            "sessset" => {
                if let Some(pid) = payload
                    .get("key")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse::<u32>().ok())
                {
                    let vol_opt = payload
                        .get("v")
                        .and_then(Value::as_f64)
                        .map(|v| (v.clamp(0.0, 1.0) * 100.0).round() as u8);
                    let toggle_mute = payload.get("mute").and_then(Value::as_bool).is_some();
                    std::thread::spawn(move || {
                        let mgr = AudioManager::new();
                        if let Some(pct) = vol_opt {
                            let _ = mgr.set_session_volume(pid, pct);
                        }
                        if toggle_mute {
                            let _ = mgr.toggle_session_mute(pid);
                        }
                    });
                }
            }
            "media" => {
                match payload.get("action").and_then(Value::as_str) {
                    Some("toggle") => {
                        let _ = self.gsmtc.play_pause();
                    }
                    Some("next") => {
                        let _ = self.gsmtc.next();
                    }
                    Some("prev") => {
                        let _ = self.gsmtc.previous();
                    }
                    _ => {}
                }
            }
            "trayrescan" => {
                self.tray_capture.rescan();
            }
            "playpause" => {
                let _ = self.gsmtc.play_pause();
            }
            "next" => {
                let _ = self.gsmtc.next();
            }
            "prev" => {
                let _ = self.gsmtc.previous();
            }
            "layouts" => {
                self.emit_js(
                    "native",
                    &json!({
                        "type": "layouts",
                        "list": [
                            { "code": self.last_lang, "name": self.last_lang, "hkl": "0" }
                        ]
                    }),
                );
            }
            _ => {}
        }
    }

    fn build_bar_extras_json(&self) -> Value {
        let mouse = self.last_mouse.as_ref().map_or(Value::Null, |m| {
            json!({
                "level": m.level,
                "charging": m.charging,
                "status": m.status,
                "t": m.timestamp_ms,
                "product": m.product
            })
        });

        let gemini = self.last_gemini.as_ref().map_or(Value::Null, |g| {
            let find_win = |needle: &str| {
                g.windows
                    .iter()
                    .find(|w| w.label.to_ascii_lowercase().contains(needle))
                    .map(|w| {
                        let used = f64::from(w.used_percent).clamp(0.0, 100.0);
                        let left = (100.0 - used).clamp(0.0, 100.0);
                        json!({
                            "used": (used * 10.0).round() / 10.0,
                            "left": (left * 10.0).round() / 10.0,
                            "reset": w.resets_at.map(|dt| dt.timestamp_millis())
                        })
                    })
            };
            let fh = find_win("5h").or_else(|| {
                g.windows.first().map(|w| {
                    let used = f64::from(w.used_percent).clamp(0.0, 100.0);
                    json!({
                        "used": (used * 10.0).round() / 10.0,
                        "left": ((100.0 - used) * 10.0).round() / 10.0,
                        "reset": w.resets_at.map(|dt| dt.timestamp_millis())
                    })
                })
            });
            let wk = find_win("7d").or_else(|| find_win("week"));
            json!({
                "fh": fh,
                "wk": wk,
                "t": chrono::Utc::now().timestamp_millis(),
                "live": g.status_note.as_deref() != Some("cached")
            })
        });

        let opencode = self.last_opencode.as_ref().map_or(Value::Null, |oc| {
            let find_win = |needle: &str| {
                oc.windows
                    .iter()
                    .find(|w| w.label.to_ascii_lowercase().contains(needle))
                    .map(|w| {
                        let used = f64::from(w.used_percent).clamp(0.0, 100.0);
                        let left = (100.0 - used).clamp(0.0, 100.0);
                        json!({
                            "used": (used * 10.0).round() / 10.0,
                            "left": (left * 10.0).round() / 10.0,
                            "reset": w.resets_at.map(|dt| dt.timestamp_millis())
                        })
                    })
            };
            let fh = find_win("5h");
            let wk = find_win("7d").or_else(|| find_win("week"));
            let mo = find_win("30d").or_else(|| find_win("month"));
            json!({
                "fh": fh,
                "wk": wk,
                "mo": mo,
                "t": chrono::Utc::now().timestamp_millis(),
                "live": oc.status_note.as_deref() != Some("cached")
            })
        });

        let codex = self.last_codex.as_ref().map_or(Value::Null, |cd| {
            let find_win = |needle: &str| {
                cd.windows
                    .iter()
                    .find(|w| w.label.to_ascii_lowercase().contains(needle))
                    .map(|w| {
                        let used = f64::from(w.used_percent).clamp(0.0, 100.0);
                        let left = (100.0 - used).clamp(0.0, 100.0);
                        json!({
                            "used": (used * 10.0).round() / 10.0,
                            "left": (left * 10.0).round() / 10.0,
                            "reset": w.resets_at.map(|dt| dt.timestamp_millis())
                        })
                    })
            };
            let fh = find_win("5h");
            let wk = find_win("7d").or_else(|| find_win("week"));
            json!({
                "fh": fh,
                "wk": wk,
                "t": chrono::Utc::now().timestamp_millis(),
                "live": cd.status_note.as_deref() != Some("cached")
            })
        });

        let keyboard = self.last_keyboard.as_ref().map_or(Value::Null, |k| {
            json!({
                "level": k.level,
                "charging": k.charging,
                "product": k.product,
                "source": k.source,
                "t": k.timestamp_ms
            })
        });

        json!({
            "mouse": mouse,
            "keyboard": keyboard,
            "gemini": gemini,
            "opencode": opencode,
            "codex": codex,
            "now": chrono::Utc::now().timestamp_millis()
        })
    }

    fn launcher_items_json(&self) -> Value {
        let mut apps = Vec::new();
        let mut games = Vec::new();
        for e in self.search_index.entries() {
            if e.category.eq_ignore_ascii_case("Action") {
                continue;
            }
            let lower = e.title.to_ascii_lowercase();
            if lower.contains("uninstall") || lower.contains("desinstalar") {
                continue;
            }
            let item = json!({
                "id": e.id,
                "name": e.title,
                "sub": e.subtitle,
                "target": e.exec_target,
                "path": e.exec_target
            });
            if e.exec_target.starts_with("steam://")
                || e.category.eq_ignore_ascii_case("Steam")
                || e.category.eq_ignore_ascii_case("Game")
            {
                games.push(item);
            } else {
                apps.push(item);
            }
        }
        json!({ "apps": apps, "games": games, "usage": self.launcher_usage })
    }

    fn cycle_soundswitch(&self) {
        let allowed = self.config.audio.allowed_outputs.clone();
        let tx = self.bg_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let mgr = AudioManager::new();
            match mgr.cycle_output_device(&allowed) {
                Ok(dev) => {
                    info!(device = %dev.name, "SoundSwitch cycled output");
                    let snap = mgr.snapshot_filtered(&allowed);
                    let _ = tx.send(BgMessage::AudioRefreshed(snap));
                    let _ = tx.send(BgMessage::NativeEmit(json!({
                        "type": "audio-toast",
                        "title": "Playback Device",
                        "device": dev.name
                    })));
                    post_bg_wakeup(hwnd_raw);
                }
                Err(err) => {
                    warn!(error = %err, "SoundSwitch failed to cycle output");
                }
            }
        });
    }

    fn rotate_wallpaper(&self) {
        let folder = self.config.wallpaper.folder.clone();
        let recursive = self.config.wallpaper.recursive;
        let tx = self.bg_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || match wallpaper_rotator::rotate_next(&folder, recursive) {
            Ok(name) => {
                info!(wallpaper = %name, "rotated desktop wallpaper");
                let _ = tx.send(BgMessage::NativeEmit(json!({
                    "type": "audio-toast",
                    "title": "Wallpaper",
                    "device": name
                })));
                post_bg_wakeup(hwnd_raw);
            }
            Err(err) => {
                warn!(error = %err, "failed to rotate wallpaper");
                let _ = tx.send(BgMessage::NativeEmit(json!({
                    "type": "audio-toast",
                    "title": "Wallpaper",
                    "device": err
                })));
                post_bg_wakeup(hwnd_raw);
            }
        });
    }

    fn on_hotkey(&mut self, id: i32) {
        match id {
            HOTKEY_LAUNCHER => {
                self.panel_open = true;
                self.set_focusable(true);
                self.emit_js("launcher", &Value::Null);
            }
            HOTKEY_SOUNDSWITCH => {
                self.cycle_soundswitch();
            }
            HOTKEY_ASK => {
                self.emit_js("ask-hotkey", &Value::Null);
            }
            HOTKEY_NEXT_WALLPAPER => {
                self.rotate_wallpaper();
            }
            HOTKEY_GAMING_MODE => {
                let next = !self.gaming_mode;
                self.set_gaming_mode(next);
            }
            _ => {}
        }
    }

    fn open_config_file(&self) {
        if let Ok(path) = AkitaConfig::default_path() {
            if !path.exists() {
                let _ = self.config.save_to(&path);
            }
            launch_shell_target(&path.display().to_string());
        }
    }

    fn reload_config(&mut self) {
        match AkitaConfig::load_or_default() {
            Ok(new_cfg) => {
                self.config = new_cfg;
                self.hotkeys.clear();
                let _ = register_hotkey(
                    &mut self.hotkeys,
                    HOTKEY_LAUNCHER,
                    &self.config.hotkeys.launcher,
                );
                self.soundswitch_hotkey_registered = register_hotkey(
                    &mut self.hotkeys,
                    HOTKEY_SOUNDSWITCH,
                    &self.config.hotkeys.soundswitch,
                );
                self.ask_hotkey_registered =
                    register_hotkey(&mut self.hotkeys, HOTKEY_ASK, &self.config.hotkeys.ask_ai);
                let _ = register_hotkey(
                    &mut self.hotkeys,
                    HOTKEY_NEXT_WALLPAPER,
                    &self.config.hotkeys.next_wallpaper,
                );
                let _ = register_hotkey(&mut self.hotkeys, HOTKEY_GAMING_MODE, "Ctrl+Alt+G");
                if let Err(err) = set_autostart(self.config.autostart) {
                    warn!(error = %err, enabled = self.config.autostart, "failed to sync Windows autostart on reload");
                }
                self.emit_js(
                    "native",
                    &json!({ "type": "autostart", "enabled": self.config.autostart }),
                );
                info!("reloaded config.toml and re-registered hotkeys");
                self.emit_js(
                    "native",
                    &json!({
                        "type": "audio-toast",
                        "title": "Mado",
                        "device": "Configuración recargada"
                    }),
                );
            }
            Err(err) => {
                warn!(error = %err, "failed to reload config.toml");
                self.emit_js(
                    "native",
                    &json!({
                        "type": "audio-toast",
                        "title": "Error de configuración",
                        "device": err.to_string()
                    }),
                );
            }
        }
    }

    fn toggle_autostart(&mut self) {
        let next = !self.config.autostart;
        match set_autostart(next) {
            Ok(()) => {
                self.config.autostart = next;
                let _ = self.config.save();
                self.emit_js("native", &json!({ "type": "autostart", "enabled": next }));
                self.emit_js(
                    "native",
                    &json!({
                        "type": "audio-toast",
                        "title": "Inicio con Windows",
                        "device": if next { "Activado" } else { "Desactivado" }
                    }),
                );
            }
            Err(err) => {
                warn!(error = %err, enabled = next, "failed to toggle Windows autostart");
                self.emit_js(
                    "native",
                    &json!({
                        "type": "audio-toast",
                        "title": "Inicio con Windows",
                        "device": err.to_string()
                    }),
                );
            }
        }
    }

    fn restart_self(&mut self) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(exe) = std::env::current_exe() {
            // If `mado.exe` was hot-rebuilt while running as `mado.old.exe`, launch the new `mado.exe`.
            let candidate = exe.with_file_name("mado.exe");
            let target = if candidate.exists() { candidate } else { exe };
            let target_str = target.display().to_string().replace('\'', "''");
            // Wait 700ms so this process finishes unregistering its AppBar and embedded GlazeWM
            // cleanly BEFORE the new instance registers its AppBar and tiles windows.
            let script = format!("Start-Sleep -Milliseconds 700; Start-Process -FilePath '{target_str}'");
            let _ = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        self.quit();
    }

    fn ensure_tray_icon(&mut self) {
        if let Some(ref mut icon) = self.tray {
            let _ = icon.ensure_added();
        } else if let Ok(icon) = TrayIcon::new_default(self.hwnd, WM_APP_TRAY) {
            self.tray = Some(icon);
        }
    }

    fn show_tray_menu(&mut self) {
        // SAFETY: Standard Win32 popup menu anchored at the current cursor position.
        let cmd = unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let gaming_label = if self.gaming_mode {
                w!("Desactivar Gaming Mode (Ctrl+Alt+G)")
            } else {
                w!("Activar Gaming Mode (Ctrl+Alt+G)")
            };
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                TRAY_CMD_GAMING_MODE as usize,
                gaming_label,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                TRAY_CMD_OPEN_CONFIG as usize,
                w!("Abrir configuración (config.toml)"),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                TRAY_CMD_RELOAD_CONFIG as usize,
                w!("Recargar configuración"),
            );
            let autostart_flags = MF_STRING
                | if self.config.autostart {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            let _ = AppendMenuW(
                menu,
                autostart_flags,
                TRAY_CMD_AUTOSTART as usize,
                w!("Iniciar con Windows"),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                TRAY_CMD_RESTART as usize,
                w!("Reiniciar Mado"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, TRAY_CMD_EXIT as usize, w!("Salir"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&raw mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            chosen.0 as u32
        };

        match cmd {
            TRAY_CMD_GAMING_MODE => {
                let next = !self.gaming_mode;
                self.set_gaming_mode(next);
            }
            TRAY_CMD_OPEN_CONFIG => self.open_config_file(),
            TRAY_CMD_RELOAD_CONFIG => self.reload_config(),
            TRAY_CMD_AUTOSTART => self.toggle_autostart(),
            TRAY_CMD_RESTART => self.restart_self(),
            TRAY_CMD_EXIT => self.quit(),
            _ => {}
        }
    }

    fn quit(&mut self) {
        self.shutdown_flag.store(true, Ordering::Relaxed);
        // SAFETY: Posts `WM_QUIT` to terminate the message loop cleanly.
        unsafe {
            PostQuitMessage(0);
        }
    }
}

pub fn run(config: AkitaConfig) -> Result<(), String> {
    let monitor_rect = primary_monitor_rect();

    // SAFETY: `GetModuleHandleW(None)` returns the current executable module handle.
    let hinstance = unsafe { GetModuleHandleW(None) }
        .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
    let class_name = w!("AkitaShellWindowClass");
    // SAFETY: `LoadCursorW` and `LoadIconW` (resource ID 1 embedded by `winresource`) are valid.
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
    let app_icon =
        unsafe { LoadIconW(hinstance, PCWSTR(std::ptr::without_provenance(1))) }.unwrap_or_default();

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance.into(),
        hIcon: app_icon,
        hIconSm: app_icon,
        hCursor: cursor,
        lpszClassName: class_name,
        ..Default::default()
    };

    // SAFETY: `wc` is fully initialized with a valid `wnd_proc` and class name.
    let atom = unsafe { RegisterClassExW(&raw const wc) };
    if atom == 0 {
        return Err("RegisterClassExW failed".to_owned());
    }

    let ex_style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    let style = WS_POPUP | WS_VISIBLE;
    let overlay_rect = overlay_window_rect(monitor_rect);

    // SAFETY: Creates a borderless topmost Win32 overlay window sized to the primary monitor
    // minus a 4px bottom margin (so Explorer never treats Mado as a fullscreen app) and
    // clipped to exact visible UI shapes via `SetWindowRgn`.
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            class_name,
            w!("Mado"),
            style,
            overlay_rect.0,
            overlay_rect.1,
            overlay_rect.2,
            overlay_rect.3,
            None,
            None,
            hinstance,
            None,
        )
    }
    .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

    configure_transparent_overlay_window(hwnd);

    // Allow Medium-IL Explorer shell notifications (tray clicks, AppBar callbacks,
    // display/workarea changes) to reach our elevated High-IL window (UIPI).
    // SAFETY: `hwnd` is a valid top-level window owned by the current thread.
    unsafe {
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_APP_TRAY, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_APP_APPBAR, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_DISPLAYCHANGE, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_SETTINGCHANGE, MSGFLT_ALLOW, None);
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        if taskbar_created != 0 {
            let _ = ChangeWindowMessageFilterEx(hwnd, taskbar_created, MSGFLT_ALLOW, None);
        }
    }

    let (bg_tx, bg_rx) = mpsc::channel();
    let (ipc_tx, ipc_rx) = mpsc::channel();
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let allowed_outputs = config.audio.allowed_outputs.clone();
    let worker_handle = spawn_background_worker(
        hwnd,
        bg_tx.clone(),
        allowed_outputs,
        Arc::clone(&shutdown_flag),
    );

    let app = Box::new(ShellApp::new(
        hwnd,
        config,
        monitor_rect,
        bg_tx,
        bg_rx,
        ipc_tx,
        ipc_rx,
        Arc::clone(&shutdown_flag),
    )?);
    let local_ai_worker_handle = spawn_local_ai_worker(
        hwnd,
        Arc::clone(&app.local_ai),
        app.bg_tx.clone(),
        Arc::clone(&shutdown_flag),
    );
    let app_ptr = Box::into_raw(app);

    // SAFETY: `hwnd` is valid and `app_ptr` lives until after the `GetMessageW` loop exits.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);
        let _ = SetTimer(hwnd, TIMER_MOUSE, MOUSE_INTERVAL_MS, None);
        let _ = SetTimer(hwnd, TIMER_POLL, POLL_INTERVAL_MS, None);
    }

    info!("akita-shell message loop started");
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` is a valid out-pointer for `GetMessageW`.
        let ret = unsafe { GetMessageW(&raw mut msg, None, 0, 0) };
        if ret.0 <= 0 {
            if ret.0 < 0 {
                error!("GetMessageW returned -1");
            }
            break;
        }
        // SAFETY: `msg` was populated by `GetMessageW`.
        unsafe {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }

    shutdown_flag.store(true, Ordering::Relaxed);

    // SAFETY: Detach pointer before reclaiming `Box<ShellApp>` so `Drop` runs cleanly
    // (shuts down embedded GlazeWM and removes AppBar & TrayIcon).
    unsafe {
        let _ = KillTimer(hwnd, TIMER_MOUSE);
        let _ = KillTimer(hwnd, TIMER_POLL);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(app_ptr));
    }

    let _ = worker_handle.join();
    let _ = local_ai_worker_handle.join();
    info!("akita-shell exited cleanly");
    Ok(())
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        // SAFETY: Default handling for `WM_NCCREATE`.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    // SAFETY: `GWLP_USERDATA` is either 0 or a valid `*mut ShellApp` owned by `run()`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut ShellApp;
    if ptr.is_null() {
        if msg == WM_DESTROY {
            // SAFETY: Posts `WM_QUIT` when the window is destroyed.
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        // SAFETY: `DefWindowProcW` handles all messages when no `ShellApp` is attached.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    // SAFETY: `ptr` points to a live `ShellApp` owned by `run()` on this UI thread.
    let app = unsafe { &mut *ptr };

    match msg {
        WM_TIMER => {
            match wparam.0 {
                TIMER_MOUSE => app.on_mouse_timer(),
                TIMER_POLL => app.on_poll_timer(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_BG_EVENT => {
            app.on_bg_event();
            LRESULT(0)
        }
        WM_APP_IPC => {
            app.on_ipc_event();
            LRESULT(0)
        }
        WM_APP_TRAY_UPDATE => {
            app.on_tray_update();
            LRESULT(0)
        }
        WM_APP_APPBAR => {
            if wparam.0 == ABN_POSCHANGED {
                app.ensure_app_bar_position();
                if !app.gaming_mode
                    && let Some(wm) = app.embedded_glazewm.as_ref()
                {
                    wm.refresh_work_area();
                }
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if !app.gaming_mode {
                app.ensure_app_bar_position();
                if !app.is_fullscreen {
                    let overlay = overlay_window_rect(app.monitor_rect);
                    let _ = move_offscreen(app.hwnd, false, overlay);
                    app.sync_webview_bounds();
                }
                if let Some(wm) = app.embedded_glazewm.as_ref() {
                    wm.refresh_work_area();
                }
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if wparam.0 as u32 == SPI_SETWORKAREA.0
                && !app.updating_app_bar
                && let Some(wm) = app.embedded_glazewm.as_ref()
            {
                wm.refresh_work_area_once();
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let event = (lparam.0 as u32) & 0xFFFF;
            if event == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP
                || event == windows::Win32::UI::WindowsAndMessaging::WM_RBUTTONUP
                || event == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDBLCLK
            {
                app.show_tray_menu();
            }
            LRESULT(0)
        }
        m if app.taskbar_created_msg != 0 && m == app.taskbar_created_msg => {
            app.ensure_tray_icon();
            LRESULT(0)
        }
        WM_HOTKEY => {
            app.on_hotkey(i32::try_from(wparam.0).unwrap_or_default());
            LRESULT(0)
        }
        WM_DESTROY => {
            app.shutdown_flag.store(true, Ordering::Relaxed);
            // SAFETY: Posts `WM_QUIT` when the window is destroyed.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: Standard fallback for unhandled window messages.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn spawn_background_worker(
    hwnd: HWND,
    tx: Sender<BgMessage>,
    allowed_outputs: Vec<String>,
    shutdown: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    let hwnd_raw = hwnd.0 as usize;
    std::thread::spawn(move || {
        // Fetch Antigravity Gemini quota + mouse/keyboard battery FIRST so the right bar
        // populates immediately without waiting for Start Menu / Steam indexing.
        let gemini = fetch_antigravity_quota();
        let opencode = fetch_opencode_go_quota();
        let codex = fetch_codex_quota();
        let mouse = read_razer_mouse_battery();
        let keyboard = read_keyboard_battery();
        if tx
            .send(BgMessage::Extras {
                gemini,
                opencode,
                codex,
                mouse,
                keyboard,
            })
            .is_ok()
        {
            post_bg_wakeup(hwnd_raw);
        }

        let mut index = SearchIndex::new();
        let _ = index.scan_start_menu();
        let _ = index.scan_steam_games();
        if tx
            .send(BgMessage::SearchEntries(index.entries().to_vec()))
            .is_ok()
        {
            post_bg_wakeup(hwnd_raw);
        }

        let audio = AudioManager::new();
        let gsmtc = GsmtcClient::default();
        let mut secs_since_extras = 0u64;

        loop {
            if shutdown.load(Ordering::Relaxed) {
                break;
            }

            let audio_snap = audio.snapshot_filtered(&allowed_outputs);
            let media = gsmtc.query_media();
            let (win_title, win_exe, lang) = read_foreground_window_and_lang();
            if tx
                .send(BgMessage::LiveState {
                    audio: audio_snap,
                    media,
                    win_title,
                    win_exe,
                    lang,
                })
                .is_err()
            {
                break;
            }
            post_bg_wakeup(hwnd_raw);

            if secs_since_extras >= QUOTA_REFRESH_SECS {
                secs_since_extras = 0;
                let gemini = fetch_antigravity_quota();
                let opencode = fetch_opencode_go_quota();
                let codex = fetch_codex_quota();
                let mouse = read_razer_mouse_battery();
                let keyboard = read_keyboard_battery();
                if tx
                    .send(BgMessage::Extras {
                        gemini,
                        opencode,
                        codex,
                        mouse,
                        keyboard,
                    })
                    .is_err()
                {
                    break;
                }
                post_bg_wakeup(hwnd_raw);
            }

            for _ in 0..2 {
                if shutdown.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
                secs_since_extras += 1;
            }
        }
    })
}

fn spawn_local_ai_worker(
    hwnd: HWND,
    local_ai: Arc<Mutex<LocalAiManager>>,
    tx: Sender<BgMessage>,
    shutdown: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    let hwnd_raw = hwnd.0 as usize;
    std::thread::spawn(move || {
        let mut last_serialized = String::new();
        while !shutdown.load(Ordering::Relaxed) {
            let status = local_ai
                .lock()
                .map(|mut m| m.status_json())
                .unwrap_or_else(|_| json!({}));
            let is_active = matches!(
                status.get("state").and_then(Value::as_str),
                Some("loaded" | "loading")
            );
            let serialized = serde_json::to_string(&status).unwrap_or_default();
            if serialized != last_serialized {
                last_serialized = serialized;
                if tx
                    .send(BgMessage::NativeEmit(json!({
                        "type": "local-ai",
                        "data": status
                    })))
                    .is_err()
                {
                    break;
                }
                post_bg_wakeup(hwnd_raw);
            }

            let sleep_ticks = if is_active { 15 } else { 20 };
            for _ in 0..sleep_ticks {
                if shutdown.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    })
}

fn post_bg_wakeup(hwnd_raw: usize) {
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    // SAFETY: `PostMessageW` is thread-safe and posts a custom `WM_APP` wakeup to `hwnd`.
    unsafe {
        let _ = PostMessageW(hwnd, WM_APP_BG_EVENT, WPARAM(0), LPARAM(0));
    }
}

fn process_exe_path(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    // SAFETY: Opens process with limited query rights and closes the handle before returning.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut pbuf = [0u16; 512];
        let mut plen = pbuf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(pbuf.as_mut_ptr()),
            &raw mut plen,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok && plen > 0 {
            String::from_utf16_lossy(&pbuf[..plen as usize])
        } else {
            String::new()
        }
    }
}

fn read_foreground_window_and_lang() -> (String, String, String) {
    // SAFETY: Standard Win32 read-only queries on the foreground window, its process path,
    // and its keyboard layout.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return (String::new(), String::new(), "ES".to_owned());
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(fg, &mut buf);
        let title = if len > 0 {
            let t = String::from_utf16_lossy(&buf[..len as usize]);
            if t == "Mado" || t == "Akita Shell" {
                String::new()
            } else {
                t
            }
        } else {
            String::new()
        };

        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(fg, Some(&raw mut pid));
        let exe = if !title.is_empty() && pid != 0 {
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut pbuf = [0u16; 512];
                let mut plen = pbuf.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(pbuf.as_mut_ptr()),
                    &raw mut plen,
                )
                .is_ok();
                let _ = CloseHandle(handle);
                if ok && plen > 0 {
                    String::from_utf16_lossy(&pbuf[..plen as usize])
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        let hkl = GetKeyboardLayout(tid);
        let lang_id = (hkl.0 as usize) & 0x03FF;
        let code = match lang_id {
            0x09 => "EN",
            0x0C => "FR",
            0x07 => "DE",
            0x11 => "JA",
            _ => "ES",
        };
        (title, exe, code.to_owned())
    }
}

fn pins_file_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("mado").join("pins.json"))
}

fn load_bar_tray_pins() -> Vec<String> {
    if let Some(path) = pins_file_path()
        && let Ok(text) = fs::read_to_string(&path)
        && let Ok(pins) = serde_json::from_str::<Vec<String>>(&text)
    {
        return pins;
    }
    if let Some(cfg_dir) = dirs::config_dir() {
        let legacy_shell = cfg_dir.join("akita-shell").join("pins.json");
        if let Ok(text) = fs::read_to_string(legacy_shell)
            && let Ok(pins) = serde_json::from_str::<Vec<String>>(&text)
        {
            return pins;
        }
    }
    // Seed from existing akita-notch config.json on first run (read-only).
    if let Some(home) = dirs::home_dir() {
        let legacy = home
            .join("Documents")
            .join("Proyectos")
            .join("akita-notch")
            .join("config.json");
        if let Ok(text) = fs::read_to_string(legacy)
            && let Ok(val) = serde_json::from_str::<Value>(&text)
            && let Some(arr) = val.get("barTrayPins").and_then(Value::as_array)
        {
            return arr
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect();
        }
    }
    Vec::new()
}

fn save_bar_tray_pins(pins: &[String]) {
    if let Some(path) = pins_file_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(pins) {
            let _ = fs::write(path, json);
        }
    }
}

fn launcher_usage_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("mado").join("launcher-usage.json"))
}

fn load_launcher_usage() -> HashMap<String, u32> {
    if let Some(path) = launcher_usage_path()
        && let Ok(text) = fs::read_to_string(&path)
        && let Ok(map) = serde_json::from_str::<HashMap<String, u32>>(&text)
    {
        return map;
    }
    if let Some(cfg_dir) = dirs::config_dir() {
        for legacy_dir in ["akita-shell", "akita-notch"] {
            let legacy = cfg_dir.join(legacy_dir).join("launcher-usage.json");
            if let Ok(text) = fs::read_to_string(legacy)
                && let Ok(map) = serde_json::from_str::<HashMap<String, u32>>(&text)
            {
                return map;
            }
        }
    }
    HashMap::new()
}

fn save_launcher_usage(usage: &HashMap<String, u32>) {
    if let Some(path) = launcher_usage_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(usage) {
            let _ = fs::write(path, json);
        }
    }
}

/// Passively reads Razer Synapse mouse battery from the tail of `products_*_mw *.log`.
pub(crate) fn read_razer_mouse_battery() -> Option<MouseBatteryInfo> {
    let log_dir = dirs::data_local_dir()?
        .join("Razer")
        .join("RazerAppEngine")
        .join("User Data")
        .join("Logs");
    let mut candidates: Vec<(PathBuf, std::time::SystemTime)> = fs::read_dir(&log_dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("products_")
                && name.contains("_mw ")
                && std::path::Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("log"))
            {
                let mtime = e.metadata().ok()?.modified().ok()?;
                Some((e.path(), mtime))
            } else {
                None
            }
        })
        .collect();
    candidates.sort_by_key(|a| std::cmp::Reverse(a.1));

    for (path, _) in candidates {
        let Ok(mut f) = File::open(&path) else {
            continue;
        };
        let len = f.metadata().map_or(0, |m| m.len());
        let start = len.saturating_sub(256 * 1024);
        if f.seek(SeekFrom::Start(start)).is_err() {
            continue;
        }
        let mut buf = String::new();
        if f.read_to_string(&mut buf).is_err() {
            continue;
        }
        for line in buf.lines().rev() {
            if let Some(pos) = line.find("GET_BATTERY_STATE {") {
                let json_str = line[pos + "GET_BATTERY_STATE ".len()..].trim();
                if let Ok(v) = serde_json::from_str::<Value>(json_str)
                    && v.get("isSuccess").and_then(Value::as_bool) == Some(true)
                    && let Some(level) = v.get("level").and_then(Value::as_u64)
                {
                    let status = v
                        .get("chargingStatus")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let charging = status.to_ascii_lowercase().starts_with("charging");
                    let product = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .and_then(|n| n.strip_prefix("products_"))
                        .and_then(|n| n.split('_').next())
                        .unwrap_or("Razer")
                        .to_owned();
                    return Some(MouseBatteryInfo {
                        level: level.min(100) as u8,
                        charging,
                        status,
                        timestamp_ms: chrono::Utc::now().timestamp_millis(),
                        product,
                    });
                }
            }
        }
    }
    None
}

fn default_folder_paths() -> Vec<String> {
    let home = dirs::home_dir().map_or_else(|| r"C:\Users\akita".to_owned(), |p| p.display().to_string());
    vec![
        home.clone(),
        format!(r"{home}\Downloads"),
        format!(r"{home}\Documents"),
        format!(r"{home}\Pictures"),
        r"D:\OneDrive\Pictures\Wallpapers\Themes".to_owned(),
    ]
}

fn default_folders_json() -> Value {
    let paths = default_folder_paths();
    json!([
        { "title": "Inicio", "path": paths[0] },
        { "title": "Descargas", "path": paths[1] },
        { "title": "Documentos", "path": paths[2] },
        { "title": "Imágenes", "path": paths[3] },
        { "title": "Wallpapers", "path": paths[4] }
    ])
}

fn register_hotkey(registry: &mut GlobalHotkeyRegistry, id: i32, spec_str: &str) -> bool {
    match HotkeySpec::parse(spec_str) {
        Ok(spec) => {
            if let Err(err) = registry.register(id, spec) {
                warn!(id, hotkey = spec_str, error = %err, "failed to register global hotkey");
                false
            } else {
                true
            }
        }
        Err(err) => {
            warn!(id, hotkey = spec_str, error = %err, "invalid hotkey specification");
            false
        }
    }
}

/// Returns the overlay host window rectangle `(x, y, width, height)` for `monitor_rect`.
///
/// Leaves a 4px bottom margin so Windows Explorer's fullscreen detector (which inspects
/// `GetWindowRect` and ignores `SetWindowRgn`) never misclassifies Mado as a fullscreen
/// app on the primary monitor, which otherwise demotes `Shell_TrayWnd` to `HWND_BOTTOM`
/// and makes the auto-hide taskbar slide up behind application windows.
fn overlay_window_rect(monitor_rect: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = monitor_rect;
    (x, y, w.max(1), (h - 4).max(1))
}

fn reserved_bar_height_px(app_bar_height: u32, dpi_scale: f32) -> i32 {
    (app_bar_height.max(42) as f32 * dpi_scale).round() as i32
}

fn get_window_dpi_scale(hwnd: HWND) -> f32 {
    // SAFETY: `GetDpiForWindow` safely returns the effective DPI (or 0 on failure).
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        (dpi as f32 / 96.0).max(0.5)
    }
}

fn primary_monitor_dpi_scale(fallback_hwnd: HWND) -> f32 {
    // SAFETY: Queries the effective DPI of the primary monitor directly so the scale
    // stays accurate even when `fallback_hwnd` is temporarily positioned offscreen.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if !monitor.is_invalid() {
            let mut dpi_x = 0u32;
            let mut dpi_y = 0u32;
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y).is_ok()
                && dpi_y > 0
            {
                return (dpi_y as f32 / 96.0).max(0.5);
            }
        }
    }
    get_window_dpi_scale(fallback_hwnd)
}

fn primary_monitor_rect() -> (i32, i32, i32, i32) {
    // SAFETY: `MonitorFromPoint` is safe to call with any `POINT`.
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is initialized and `info` is a valid out-pointer.
    if unsafe { GetMonitorInfoW(monitor, &raw mut info) }.as_bool() {
        let r = info.rcMonitor;
        (
            r.left,
            r.top,
            (r.right - r.left).max(1),
            (r.bottom - r.top).max(1),
        )
    } else {
        (0, 0, 1920, 1080)
    }
}

fn search_user_files(query: &str, max_results: usize) -> Value {
    let q_lower = query.to_ascii_lowercase();
    let Some(home) = dirs::home_dir() else {
        return Value::Array(Vec::new());
    };
    let roots = [
        home.join("Desktop"),
        home.join("Downloads"),
        home.join("Documents"),
        home.join("Pictures"),
        home.join("Videos"),
    ];

    let mut matches: Vec<(u8, String, String, bool)> = Vec::new();
    let mut stack: Vec<(PathBuf, u8)> = roots
        .into_iter()
        .filter(|p| p.is_dir())
        .map(|p| (p, 0))
        .collect();
    let mut visited = 0usize;

    while let Some((dir, depth)) = stack.pop() {
        if visited > 4000 || matches.len() >= max_results * 3 {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if is_dir {
                let lower = name.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "node_modules" | "target" | ".git" | ".venv" | "__pycache__" | "dist" | "build"
                ) {
                    continue;
                }
                if depth < 2 {
                    stack.push((path.clone(), depth + 1));
                }
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url"))
            {
                continue;
            }

            let lower = name.to_ascii_lowercase();
            if lower.contains(&q_lower) {
                let rank = u8::from(!lower.starts_with(&q_lower));
                matches.push((rank, name.to_owned(), path.display().to_string(), is_dir));
            }
        }
    }

    matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.len().cmp(&b.1.len())));
    let out: Vec<Value> = matches
        .into_iter()
        .take(max_results)
        .map(|(_, name, path, dir)| json!({ "name": name, "path": path, "dir": dir }))
        .collect();
    Value::Array(out)
}

fn launch_shell_target(target: &str) {
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `op` and `file` are null-terminated UTF-16 buffers valid for the call.
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn fetch_itunes_artwork(artist: &str, title: &str) -> Option<String> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let raw_query = if artist.is_empty()
        || artist.eq_ignore_ascii_case("YouTube")
        || artist.eq_ignore_ascii_case("YouTube Music")
        || artist.eq_ignore_ascii_case("Twitch")
        || artist.eq_ignore_ascii_case("VLC")
    {
        title.to_owned()
    } else {
        format!("{artist} {title}")
    };
    let trimmed: String = raw_query.chars().take(120).collect();
    if trimmed.trim().is_empty() {
        return None;
    }

    let search_url = format!(
        "https://itunes.apple.com/search?term={}&entity=song&limit=1",
        percent_encode_query(trimmed.trim())
    );
    let search_out = std::process::Command::new("curl.exe")
        .args(["-sSL", "--max-time", "5", &search_url])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !search_out.status.success() || search_out.stdout.is_empty() {
        return None;
    }

    let parsed: Value = serde_json::from_slice(&search_out.stdout).ok()?;
    let art_100 = parsed
        .get("results")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|item| item.get("artworkUrl100"))
        .and_then(Value::as_str)?;
    let art_300 = art_100.replace("100x100bb", "300x300bb");

    let img_out = std::process::Command::new("curl.exe")
        .args(["-sSL", "--max-time", "5", &art_300])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !img_out.status.success() || img_out.stdout.len() < 64 {
        return None;
    }
    let mime = if img_out.stdout.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else {
        "image/jpeg"
    };
    Some(format!(
        "data:{mime};base64,{}",
        encode_base64_bytes(&img_out.stdout)
    ))
}

fn percent_encode_query(input: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            b => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

fn encode_base64_bytes(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(TABLE[((n >> 18) & 63) as usize]));
        out.push(char::from(TABLE[((n >> 12) & 63) as usize]));
        if chunk.len() > 1 {
            out.push(char::from(TABLE[((n >> 6) & 63) as usize]));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE[(n & 63) as usize]));
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_html_embeds_exact_notch_assets() {
        let html = combined_html();
        assert!(html.contains("window.notch"));
        assert!(html.contains("const ICONS ="));
        assert!(html.contains("barGemini"));
        assert!(html.contains("barMouse"));
        assert!(!html.contains("Content-Security-Policy"));
    }

    #[test]
    fn overlay_window_rect_leaves_bottom_margin() {
        assert_eq!(
            overlay_window_rect((0, 0, 3840, 2160)),
            (0, 0, 3840, 2156)
        );
        assert_eq!(overlay_window_rect((0, 0, 1920, 4)), (0, 0, 1920, 1));
    }

    #[test]
    fn reserved_bar_height_scales_with_dpi() {
        assert_eq!(reserved_bar_height_px(40, 1.5), 63);
        assert_eq!(reserved_bar_height_px(42, 1.0), 42);
    }
}
