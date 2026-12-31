//! Mado Smooth V2 (v8 OLED x Gruvbox) — Native Rust Win32 + Transparent Per-Monitor-V2
//! WebView2 (`wry`) + Embedded GlazeWM + Deep Everything-style Search + Full Local AI Telemetry.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::num::NonZeroIsize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use akita_ai_runtime::quotas_collector::{
    fetch_antigravity_quota, fetch_codex_quota, fetch_opencode_go_quota,
};
use akita_audio::{AudioManager, set_default_endpoint_all_roles};
use akita_core::config::AkitaConfig;
use akita_core::state::{AudioState, MediaState, ProviderQuota};
use akita_search::{SearchEntry, SearchIndex, fuzzy_score, try_eval_query};
use akita_win32::{
    AppBarGuard, GlobalHotkeyRegistry, GsmtcClient, HotkeySpec, ProcessSummary,
    SystemStatsSampler, TaskbarHideGuard, TrayIcon, close_window,
    configure_transparent_overlay_window, focus_or_toggle_window, force_kill_pid,
    force_kill_window, is_foreground_fullscreen, list_taskbar_windows, list_top_processes,
    set_autostart,
};
use chrono::{Datelike, Local};
use glazewm_wm::EmbeddedGlazeWm;
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::{info, warn};
use windows::Win32::Foundation::{CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, RGN_OR, SetWindowRgn,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_CONTROL, VK_LBUTTON,
    VK_LWIN, VK_MENU, VK_RBUTTON, VK_RWIN, keybd_event,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BringWindowToTop, CallNextHookEx, ChangeWindowMessageFilterEx, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, FindWindowExW, GA_ROOT,
    GCLP_HICON, GCLP_HICONSM, GWL_EXSTYLE, GWLP_USERDATA, GetAncestor, GetClassLongPtrW,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, HHOOK, HICON, ICON_BIG, ICON_SMALL, ICON_SMALL2, IDC_ARROW,
    IsWindowVisible, KBDLLHOOKSTRUCT, KillTimer, LoadCursorW, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SMTO_ABORTIFHUNG, SW_HIDE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW,
    SetCursorPos, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos,
    SetWindowsHookExW, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_GETICON, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_NCCREATE, WM_NULL, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
    WindowFromPoint,
};
use windows::core::{PCWSTR, PWSTR, w};
use wry::dpi::{PhysicalPosition, PhysicalSize, Position, Size};
use wry::{Rect, WebView, WebViewBuilder, WebViewBuilderExtWindows};

use crate::app::read_razer_mouse_battery;
use crate::home_client;
use crate::icon_extract::{file_icon_data_url, hicon_to_png_data_url};
use crate::local_ai_manager::LocalAiManager;
use crate::tray_capture::TrayCaptureGuard;
use crate::wallpaper_rotator;

const SMOOTH_HTML: &str = include_str!("../assets/smooth/index.html");
const SMOOTH_CSS: &str = include_str!("../assets/smooth/style.css");
const SMOOTH_JS: &str = include_str!("../assets/smooth/app.js");

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WM_APP_BG: u32 = WM_APP + 21;
const WM_APP_IPC: u32 = WM_APP + 22;
const WM_APP_TRAY_UPD: u32 = WM_APP + 23;
const WM_APP_WIN_TAP: u32 = WM_APP + 24;
const WM_APP_TRAY: u32 = WM_APP + 25;

const TRAY_CMD_GAMING_MODE: u32 = 1001;
const TRAY_CMD_OPEN_CONFIG: u32 = 1002;
const TRAY_CMD_SWITCH_NOTCH: u32 = 1003;
const TRAY_CMD_AUTOSTART: u32 = 1004;
const TRAY_CMD_RESTART: u32 = 1005;
const TRAY_CMD_EXIT: u32 = 1006;

static WIN_HOOK_TARGET_HWND: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static WIN_KEY_DOWN: AtomicBool = AtomicBool::new(false);
static WIN_COMBO_USED: AtomicBool = AtomicBool::new(false);
static GAMING_MODE_ACTIVE: AtomicBool = AtomicBool::new(false);

const TIMER_WIN_ANCHOR: usize = 1;
const TIMER_OUTSIDE: usize = 2;
const WIN_ANCHOR_MS: u32 = 25;
const OUTSIDE_MS: u32 = 35;

const HK_SOUNDSWITCH: i32 = 201;
const HK_NEXT_WALLPAPER: i32 = 202;
const HK_GAMING_MODE: i32 = 203;
const HK_LAUNCHER: i32 = 204;
const HK_ASK_AI: i32 = 205;

fn combined_smooth_html() -> String {
    let mut html = SMOOTH_HTML.to_owned();
    for (path, png) in [
        ("../antigravity-logo.png", include_bytes!("../assets/antigravity-logo.png").as_slice()),
        ("../opencode-go-logo.png", include_bytes!("../assets/opencode-go-logo.png").as_slice()),
        ("../codex-logo.png", include_bytes!("../assets/codex-logo.png").as_slice()),
    ] {
        html = html.replace(path, &format!("data:image/png;base64,{}", base64_encode(png)));
    }
    html.replace(
            "<link rel=\"stylesheet\" href=\"style.css\">",
            &format!("<style>{SMOOTH_CSS}</style>"),
        )
        .replace(
            "<script src=\"app.js\"></script>",
            &format!("<script>{SMOOTH_JS}</script>"),
        )
}

struct HwndHandle(isize);

impl HasWindowHandle for HwndHandle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let nz = NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        let raw = Win32WindowHandle::new(nz);
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(raw)) })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PhysRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    radius: i32,
}

impl PhysRect {
    fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Debug, Deserialize)]
struct IpcMsg {
    ch: String,
    #[serde(default)]
    payload: Value,
}

#[derive(Debug, Deserialize)]
struct JsRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    #[serde(default)]
    r: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SmoothPrefs {
    #[serde(default)]
    app_order: Vec<String>,
    #[serde(default)]
    tray_pinned: Vec<String>,
    #[serde(default)]
    tray_initialized: bool,
    #[serde(default)]
    launcher_usage: HashMap<String, u32>,
    #[serde(default)]
    logo_style: String,
}

#[derive(Debug, Clone)]
struct FileEntry {
    name: String,
    name_lower: String,
    path: String,
    parent_short: String,
    ext: String,
    is_dir: bool,
}

#[derive(Default)]
struct DeepIndex {
    apps: Vec<SearchEntry>,
    app_icons: HashMap<String, String>,
    files: Vec<FileEntry>,
    ready: bool,
}

enum BgMsg {
    Live {
        apps: Vec<Value>,
        cpu: f32,
        gpu: Option<f32>,
        ram_used_gb: f32,
        ram_total_gb: f32,
        ram_pct: f32,
        net_rx: String,
        net_tx: String,
        sys_detail: Value,
        audio: AudioState,
        media: MediaState,
        media_thumb: Option<String>,
        media_timeline: Option<(f64, f64)>,
        lang: String,
        fullscreen: bool,
    },
    Extras {
        gemini: Option<ProviderQuota>,
        opencode: Option<ProviderQuota>,
        codex: Option<ProviderQuota>,
        mouse_battery: Option<(u8, bool)>,
        todos: Value,
        weather: Option<Value>,
    },
    Procs(Vec<ProcessSummary>),
    AudioDetail(Value),
    Todos(Value),
    LocalAi(Value),
    SearchResults(Value),
    SearchStats { apps: usize, files: usize },
    MediaThumb(String, String),
    Toast(String, String),
}

struct SmoothShell {
    hwnd: HWND,
    webview: WebView,
    config: AkitaConfig,
    monitor_rect: (i32, i32, i32, i32),
    dpi_scale: f32,
    shape_rects: Vec<PhysRect>,
    panel_open: bool,
    active_popover: String,
    popover_opened_fg: isize,
    popover_opened_at: Instant,
    prev_mouse_down: bool,
    is_focusable: bool,
    is_fullscreen: bool,
    gaming_mode: bool,
    ready: bool,

    // Live state
    prefs: SmoothPrefs,
    apps: Vec<Value>,
    tray_items: Vec<Value>,
    cpu: f32,
    cpu_hist: VecDeque<f32>,
    gpu: Option<f32>,
    gpu_hist: VecDeque<f32>,
    ram_used_gb: f32,
    ram_total_gb: f32,
    ram_pct: f32,
    net_rx: String,
    net_tx: String,
    sys_detail: Value,
    media: MediaState,
    media_thumb: String,
    media_timeline: Option<(f64, f64)>,
    weather_json: Value,
    audio: AudioState,
    lang: String,
    gemini: Option<ProviderQuota>,
    opencode: Option<ProviderQuota>,
    codex: Option<ProviderQuota>,
    mouse_battery: Option<(u8, bool)>,
    local_ai_json: Value,
    todos_json: Value,
    last_proc_fetch: Instant,
    last_lai_poll: Instant,
    search_counts: (usize, usize),
    ask_ai_hk_registered: bool,
    prev_alt_q: bool,
    prev_gaming_combo: bool,
    last_winx_hwnd: isize,
    last_menu_hwnd: isize,
    last_tray_click_x: i32,
    last_tray_click_at: Instant,
    top_reserve: i32,
    overlay_height: i32,

    // OS / Background services
    _app_bar: Option<AppBarGuard>,
    _taskbar_guard: Option<TaskbarHideGuard>,
    tray_icon: Option<TrayIcon>,
    taskbar_created_msg: u32,
    _hotkeys: GlobalHotkeyRegistry,
    tray_capture: TrayCaptureGuard,
    gsmtc: GsmtcClient,
    local_ai: Arc<Mutex<LocalAiManager>>,
    deep_index: Arc<Mutex<DeepIndex>>,
    _embedded_glazewm: Option<EmbeddedGlazeWm>,
    bg_tx: Sender<BgMsg>,
    bg_rx: Receiver<BgMsg>,
    ipc_rx: Receiver<String>,
    shutdown: Arc<AtomicBool>,
    quota_trigger: Arc<AtomicBool>,
}

/// Entrypoint for the Mado Smooth V2 desktop shell.
pub fn run(config: AkitaConfig, try_mode: bool) -> Result<(), String> {
    let monitor_rect = primary_monitor_rect();
    let dpi_scale = primary_monitor_dpi_scale();
    // Bar is top=10, height=38 -> bottom=48. GlazeWM adds outer_gap.top=10 -> windows start at 58px!
    let top_reserve = (48.0 * dpi_scale).round() as i32;

    let (bg_tx, bg_rx) = mpsc::channel::<BgMsg>();
    let (ipc_tx, ipc_rx) = mpsc::channel::<String>();
    let shutdown = Arc::new(AtomicBool::new(false));
    let quota_trigger = Arc::new(AtomicBool::new(false));

    let bar_h = (top_reserve + 40).max(110);
    let hwnd = create_overlay_window((monitor_rect.0, monitor_rect.1, monitor_rect.2, bar_h))?;
    configure_transparent_overlay_window(hwnd);

    // Allow Explorer (Medium-IL) tray clicks and `TaskbarCreated` broadcasts to reach elevated Mado.
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    unsafe {
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_APP_TRAY, MSGFLT_ALLOW, None);
        if taskbar_created_msg != 0 {
            let _ = ChangeWindowMessageFilterEx(hwnd, taskbar_created_msg, MSGFLT_ALLOW, None);
        }
    }

    // Register Mado's own Windows system tray icon BEFORE starting `TrayCaptureGuard` so
    // `Shell_NotifyIconW(NIM_ADD)` registers directly with Explorer's real `Shell_TrayWnd`.
    let tray_icon = match TrayIcon::new_default(hwnd, WM_APP_TRAY) {
        Ok(icon) => Some(icon),
        Err(err) => {
            warn!(error = %err, "failed to register Mado Windows tray icon at startup; will retry on TaskbarCreated");
            None
        }
    };

    let taskbar_guard = if true || config.smooth.hide_taskbar || try_mode {
        Some(TaskbarHideGuard::hide(config.smooth.hide_secondary_taskbar))
    } else {
        None
    };

    let app_bar = if config.app_bar {
        match AppBarGuard::new(hwnd, top_reserve) {
            Ok(g) => Some(g),
            Err(err) => {
                warn!(error = %err, "failed to register Smooth AppBarGuard");
                None
            }
        }
    } else {
        None
    };

    // Prevent Chromium WebView2 from hijacking hardware media keys AND keep it off the RTX 4070 GPU
    // so Mado uses 0 MiB VRAM and never competes with tintero / local LLM!
    let hwnd_raw = hwnd.0 as usize;
    let webview = WebViewBuilder::new()
        .with_additional_browser_args("--disable-features=HardwareMediaKeyHandling --disable-gpu")
        .with_transparent(true)
        .with_html(combined_smooth_html())
        .with_ipc_handler(move |req| {
            let body = req.body().to_owned();
            if ipc_tx.send(body).is_ok() {
                let target = HWND(hwnd_raw as *mut std::ffi::c_void);
                unsafe {
                    let _ = PostMessageW(target, WM_APP_IPC, WPARAM(0), LPARAM(0));
                }
            }
        })
        .with_bounds(Rect {
            position: Position::Physical(PhysicalPosition::new(0, 0)),
            size: Size::Physical(PhysicalSize::new(
                monitor_rect.2.max(1) as u32,
                bar_h.max(1) as u32,
            )),
        })
        .build_as_child(&HwndHandle(hwnd.0 as isize))
        .map_err(|e| format!("failed to build smooth WebView2: {e}"))?;

    let _ = set_autostart(config.autostart);

    let mut hotkeys = GlobalHotkeyRegistry::new(Some(hwnd));
    let _ = register_hk(&mut hotkeys, HK_SOUNDSWITCH, &config.hotkeys.soundswitch);
    let _ = register_hk(&mut hotkeys, HK_NEXT_WALLPAPER, &config.hotkeys.next_wallpaper);
    let _ = register_hk(&mut hotkeys, HK_GAMING_MODE, "Ctrl+Alt+G");
    let launcher_hk = if config.hotkeys.launcher.trim().is_empty() {
        "Ctrl+Q"
    } else {
        config.hotkeys.launcher.as_str()
    };
    let _ = register_hk(&mut hotkeys, HK_LAUNCHER, launcher_hk);
    let ask_ai_hk = if config.hotkeys.ask_ai.trim().is_empty() {
        "Alt+Q"
    } else {
        config.hotkeys.ask_ai.as_str()
    };
    let ask_ai_hk_registered = register_hk(&mut hotkeys, HK_ASK_AI, ask_ai_hk);

    let embedded_glazewm = if config.wm.enabled {
        match EmbeddedGlazeWm::spawn(None) {
            Ok(wm) => {
                info!("embedded GlazeWM spawned for smooth v2");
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

    let tray_capture = TrayCaptureGuard::start(hwnd, WM_APP_TRAY_UPD);
    let local_ai = Arc::new(Mutex::new(LocalAiManager::new()));
    let deep_index = Arc::new(Mutex::new(DeepIndex::default()));
    let initial_audio = AudioManager::new().snapshot_filtered(&config.audio.allowed_outputs);
    let initial_mouse = read_razer_mouse_battery().map(|m| (m.level, m.charging));
    let initial_lai = local_ai
        .lock()
        .map(|mut m| m.status_json())
        .unwrap_or_else(|_| json!({}));
    let initial_todos = home_client::load_cached_todos(&home_client::RemindersSource::from_config(&config));

    let mut shell = Box::new(SmoothShell {
        hwnd,
        webview,
        config: config.clone(),
        monitor_rect,
        dpi_scale,
        shape_rects: vec![PhysRect {
            left: 0,
            top: 0,
            right: monitor_rect.2,
            bottom: top_reserve,
            radius: (10.0 * dpi_scale).round() as i32,
        }],
        panel_open: false,
        active_popover: String::new(),
        popover_opened_fg: 0,
        popover_opened_at: Instant::now(),
        prev_mouse_down: false,
        is_focusable: false,
        is_fullscreen: false,
        gaming_mode: false,
        ready: false,

        prefs: load_prefs(),
        apps: Vec::new(),
        tray_items: Vec::new(),
        cpu: 0.0,
        cpu_hist: VecDeque::from(vec![0.0; 48]),
        gpu: None,
        gpu_hist: VecDeque::from(vec![0.0; 48]),
        ram_used_gb: 0.0,
        ram_total_gb: 32.0,
        ram_pct: 0.0,
        net_rx: "0 KB/s".to_owned(),
        net_tx: "0 KB/s".to_owned(),
        sys_detail: json!({}),
        media: MediaState::default(),
        media_thumb: String::new(),
        media_timeline: None,
        weather_json: Value::Null,
        audio: initial_audio,
        lang: query_keyboard_lang(),
        gemini: None,
        opencode: None,
        codex: None,
        mouse_battery: initial_mouse,
        local_ai_json: initial_lai,
        todos_json: initial_todos,
        last_proc_fetch: Instant::now() - Duration::from_secs(60),
        last_lai_poll: Instant::now() - Duration::from_secs(60),
        search_counts: (0, 0),
        ask_ai_hk_registered,
        prev_alt_q: false,
        prev_gaming_combo: false,
        last_winx_hwnd: 0,
        last_menu_hwnd: 0,
        last_tray_click_x: 0,
        last_tray_click_at: Instant::now() - Duration::from_secs(60),
        top_reserve,
        overlay_height: bar_h,

        _app_bar: app_bar,
        _taskbar_guard: taskbar_guard,
        tray_icon,
        taskbar_created_msg,
        _hotkeys: hotkeys,
        tray_capture,
        gsmtc: GsmtcClient::default(),
        local_ai: Arc::clone(&local_ai),
        deep_index: Arc::clone(&deep_index),
        _embedded_glazewm: embedded_glazewm,
        bg_tx: bg_tx.clone(),
        bg_rx,
        ipc_rx,
        shutdown: Arc::clone(&shutdown),
        quota_trigger: Arc::clone(&quota_trigger),
    });

    shell.apply_window_region();

    WIN_HOOK_TARGET_HWND.store(hwnd_raw, Ordering::Relaxed);
    let kb_hook = unsafe {
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(win_key_ll_hook), HINSTANCE::default(), 0).ok()
    };

    let ptr = Box::into_raw(shell);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let _ = SetTimer(hwnd, TIMER_WIN_ANCHOR, WIN_ANCHOR_MS, None);
    }

    spawn_live_worker(hwnd_raw, config.clone(), bg_tx.clone(), Arc::clone(&shutdown));
    spawn_local_ai_worker(
        hwnd_raw,
        Arc::clone(&local_ai),
        bg_tx.clone(),
        Arc::clone(&shutdown),
    );
    spawn_extras_worker(
        hwnd_raw,
        config,
        bg_tx.clone(),
        Arc::clone(&shutdown),
        Arc::clone(&quota_trigger),
    );
    spawn_deep_indexer(hwnd_raw, Arc::clone(&deep_index), bg_tx);

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&raw mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
        shutdown.store(true, Ordering::Relaxed);
        if let Some(h) = kb_hook {
            let _ = UnhookWindowsHookEx(h);
        }
        WIN_HOOK_TARGET_HWND.store(0, Ordering::Relaxed);
        let _ = KillTimer(hwnd, TIMER_WIN_ANCHOR);
        let _ = KillTimer(hwnd, TIMER_OUTSIDE);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(ptr));
    }

    Ok(())
}

impl SmoothShell {
    fn emit_js(&self, ch: &str, data: &Value) {
        if !self.ready {
            return;
        }
        if let Ok(json) = serde_json::to_string(data) {
            let script = format!("window.__smoothEmit && window.__smoothEmit({ch:?}, {json});");
            let _ = self.webview.evaluate_script(&script);
        }
    }

    fn sync_overlay_height(&mut self, want_h: i32) {
        let want_h = want_h.max(1);
        if self.overlay_height == want_h {
            return;
        }
        self.overlay_height = want_h;
        let w = self.monitor_rect.2.max(1);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND::default(),
                self.monitor_rect.0,
                self.monitor_rect.1,
                w,
                want_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let _ = self.webview.set_bounds(Rect {
            position: Position::Physical(PhysicalPosition::new(0, 0)),
            size: Size::Physical(PhysicalSize::new(w as u32, want_h as u32)),
        });
    }

    fn apply_window_region(&mut self) {
        if self.shape_rects.is_empty() {
            return;
        }
        let max_bottom = self.shape_rects.iter().map(|r| r.bottom).max().unwrap_or(0);
        let bar_h = (self.top_reserve + 40).max(110);
        let open_h = self
            .monitor_rect
            .3
            .min((960.0 * self.dpi_scale).round() as i32)
            .max(900);
        let want_h = if max_bottom <= bar_h {
            bar_h
        } else {
            open_h.max(max_bottom + 24)
        };
        self.sync_overlay_height(want_h);
        unsafe {
            let first = self.shape_rects[0];
            let d0 = (first.radius * 2).max(0);
            let acc = CreateRoundRectRgn(first.left, first.top, first.right + 2, first.bottom + 2, d0, d0);
            for r in &self.shape_rects[1..] {
                let d = (r.radius * 2).max(0);
                let part = CreateRoundRectRgn(r.left, r.top, r.right + 2, r.bottom + 2, d, d);
                let _ = CombineRgn(acc, acc, part, RGN_OR);
                let _ = DeleteObject(part);
            }
            let _ = SetWindowRgn(self.hwnd, acc, true);
        }
    }

    fn set_focusable(&mut self, focusable: bool) {
        if self.is_focusable != focusable {
            self.is_focusable = focusable;
            unsafe {
                let cur = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                let next = if focusable {
                    cur & !(WS_EX_NOACTIVATE.0 as isize)
                } else {
                    cur | (WS_EX_NOACTIVATE.0 as isize)
                };
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next);
            }
        }
        if focusable {
            let fg = unsafe { GetForegroundWindow() };
            let fg_root = unsafe { GetAncestor(fg, GA_ROOT) };
            let already_fg = fg == self.hwnd || fg_root == self.hwnd;
            if !already_fg {
                unsafe {
                    let fg_tid = if !fg.0.is_null() {
                        GetWindowThreadProcessId(fg, None)
                    } else {
                        0
                    };
                    let my_tid = GetCurrentThreadId();
                    let attached = fg_tid != 0
                        && fg_tid != my_tid
                        && AttachThreadInput(fg_tid, my_tid, true).as_bool();
                    let _ = BringWindowToTop(self.hwnd);
                    let _ = SetForegroundWindow(self.hwnd);
                    if attached {
                        let _ = AttachThreadInput(fg_tid, my_tid, false);
                    }
                }
                let _ = self.webview.focus();
            }
        }
    }

    fn push_full_state(&self) {
        if !self.ready {
            return;
        }
        let now = Local::now();
        let clock = now.format("%H:%M").to_string();
        let dow = match now.weekday() {
            chrono::Weekday::Mon => "Lunes",
            chrono::Weekday::Tue => "Martes",
            chrono::Weekday::Wed => "Miércoles",
            chrono::Weekday::Thu => "Jueves",
            chrono::Weekday::Fri => "Viernes",
            chrono::Weekday::Sat => "Sábado",
            chrono::Weekday::Sun => "Domingo",
        };
        let mon_name = match now.month() {
            1 => "enero", 2 => "febrero", 3 => "marzo", 4 => "abril", 5 => "mayo", 6 => "junio",
            7 => "julio", 8 => "agosto", 9 => "septiembre", 10 => "octubre", 11 => "noviembre",
            _ => "diciembre",
        };
        let date_full = format!("{dow}, {} de {mon_name}", now.day());
        let date_short = format!(
            "{} {} {}",
            dow.chars().take(3).collect::<String>(),
            now.day(),
            mon_name.chars().take(3).collect::<String>()
        );
        let date_numeric = now.format("%d/%m/%Y").to_string();

        let ordered_apps = self.ordered_apps();
        let ordered_tray = self.ordered_tray();

        // Quotas strictly as % CONSUMIDO (used_percent) + full window details for donut cards
        let agy_5h = self.gemini.as_ref().and_then(|q| find_quota_used(q, "5h"));
        let agy_7d = self.gemini.as_ref().and_then(|q| find_quota_used(q, "7d").or_else(|| find_quota_used(q, "week")));
        let oc_5h = self.opencode.as_ref().and_then(|q| find_quota_used(q, "5h"));
        let oc_7d = self.opencode.as_ref().and_then(|q| find_quota_used(q, "7d").or_else(|| find_quota_used(q, "week")));
        let oc_30d = self.opencode.as_ref().and_then(|q| find_quota_used(q, "30d").or_else(|| find_quota_used(q, "month")));
        let codex_5h = self.codex.as_ref().and_then(|q| find_quota_used(q, "5h"));
        let codex_7d = self.codex.as_ref().and_then(|q| find_quota_used(q, "7d").or_else(|| find_quota_used(q, "week")));

        let user_name = std::env::var("USERNAME").unwrap_or_else(|_| "akita".to_owned());

        let payload = json!({
            "apps": ordered_apps,
            "tray": ordered_tray,
            "trayPinned": self.prefs.tray_pinned,
            "cpu": self.cpu,
            "cpuHist": self.cpu_hist,
            "gpu": self.gpu,
            "gpuHist": self.gpu_hist,
            "ramUsedGb": self.ram_used_gb,
            "ramTotalGb": self.ram_total_gb,
            "ramPct": self.ram_pct,
            "netRx": self.net_rx,
            "netTx": self.net_tx,
            "sysDetail": self.sys_detail,
            "media": {
                "title": self.media.title,
                "artist": self.media.artist,
                "playing": self.media.is_playing,
                "thumb": self.media_thumb,
                "pos": self.media_timeline.map(|(p, _)| p),
                "dur": self.media_timeline.map(|(_, d)| d),
            },
            "weather": self.weather_json,
            "quotas": {
                "agy5h": agy_5h,
                "agy7d": agy_7d,
                "oc5h": oc_5h,
                "oc7d": oc_7d,
                "oc30d": oc_30d,
                "codex5h": codex_5h,
                "codex7d": codex_7d,
                "agyWindows": serialize_quota_windows(self.gemini.as_ref()),
                "ocWindows": serialize_quota_windows(self.opencode.as_ref()),
                "codexWindows": serialize_quota_windows(self.codex.as_ref()),
            },
            // Pass FULL raw status_json() so JS gets prefill, gen, gpu, apiDisplay, apiUrl, state, models!
            "localAi": self.local_ai_json,
            "audio": {
                "volume": self.audio.master_volume_percent,
                "muted": self.audio.master_muted,
                "device": self.audio.active_device_name,
                "devices": self.audio.devices.iter().map(|d| json!({
                    "id": d.id,
                    "name": d.name,
                    "active": d.is_default,
                })).collect::<Vec<Value>>(),
            },
            "mouseBattery": self.mouse_battery.map(|(level, charging)| json!({ "level": level, "charging": charging })),
            "lang": self.lang,
            "clock": clock,
            "dateFull": date_full,
            "dateNumeric": date_numeric,
            "dateShort": date_short,
            "userName": user_name,
            "autostart": self.config.autostart,
            "gamingMode": self.gaming_mode,
            "logoStyle": if self.prefs.logo_style == "akita" { "akita" } else { "mado" },
            "todos": self.todos_json,
            "searchCounts": { "apps": self.search_counts.0, "files": self.search_counts.1 },
        });

        self.emit_js("state", &payload);
    }

    fn ordered_apps(&self) -> Vec<Value> {
        let mut apps = self.apps.clone();
        let order = &self.prefs.app_order;
        // Minimized apps ALWAYS sit on the LEFT (pinned next to the logo); open/active apps sit to the RIGHT!
        apps.sort_by_key(|a| {
            let minimized = a.get("minimized").and_then(Value::as_bool).unwrap_or(false);
            let k = a.get("key").and_then(Value::as_str).unwrap_or("");
            let pos = order.iter().position(|o| o == k).unwrap_or(usize::MAX);
            (!minimized, pos)
        });
        apps
    }

    fn ordered_tray(&self) -> Vec<Value> {
        let mut items = self.tray_items.clone();
        let pins = &self.prefs.tray_pinned;
        items.sort_by_key(|t| {
            let k = t.get("key").and_then(Value::as_str).unwrap_or("");
            pins.iter().position(|p| p == k).unwrap_or(usize::MAX)
        });
        items
    }

    fn refresh_tray_snapshot(&mut self) {
        let snap = self.tray_capture.snapshot();
        if let Some(arr) = snap.as_array() {
            self.tray_items = arr.clone();
            if !self.prefs.tray_initialized && !self.tray_items.is_empty() {
                self.prefs.tray_pinned = self
                    .tray_items
                    .iter()
                    .take(3)
                    .filter_map(|t| t.get("key").and_then(Value::as_str).map(ToOwned::to_owned))
                    .collect();
                self.prefs.tray_initialized = true;
                save_prefs(&self.prefs);
            }
        }
    }

    fn drain_bg(&mut self) {
        let mut dirty = false;
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMsg::Live {
                    apps,
                    cpu,
                    gpu,
                    ram_used_gb,
                    ram_total_gb,
                    ram_pct,
                    net_rx,
                    net_tx,
                    sys_detail,
                    audio,
                    media,
                    media_thumb,
                    media_timeline,
                    lang,
                    fullscreen,
                } => {
                    self.apps = apps;
                    self.cpu = cpu;
                    if self.cpu_hist.len() >= 48 {
                        self.cpu_hist.pop_front();
                    }
                    self.cpu_hist.push_back(cpu);
                    self.gpu = gpu;
                    if self.gpu_hist.len() >= 48 {
                        self.gpu_hist.pop_front();
                    }
                    self.gpu_hist.push_back(gpu.unwrap_or(0.0));
                    self.ram_used_gb = ram_used_gb;
                    self.ram_total_gb = ram_total_gb;
                    self.ram_pct = ram_pct;
                    self.net_rx = net_rx;
                    self.net_tx = net_tx;
                    self.sys_detail = sys_detail;
                    self.audio = audio;
                    self.media = media;
                    self.media_timeline = media_timeline;
                    if let Some(th) = media_thumb {
                        self.media_thumb = th;
                    }
                    self.lang = lang;

                    let _ = fullscreen; // Handled instantaneously every 25ms in on_win_anchor_tick!

                    // Prune dead/force-killed tray icons via IsWindow() and refresh live icon updates every tick
                    self.refresh_tray_snapshot();

                    if self.active_popover == "hub:system"
                        && self.last_proc_fetch.elapsed() >= Duration::from_secs(2)
                    {
                        self.spawn_fetch_procs();
                    }
                    if self.active_popover == "hub:localai"
                        && self.last_lai_poll.elapsed() >= Duration::from_millis(1200)
                    {
                        self.spawn_fetch_local_ai();
                    }
                    dirty = true;
                }
                BgMsg::Extras {
                    gemini,
                    opencode,
                    codex,
                    mouse_battery,
                    todos,
                    weather,
                } => {
                    self.gemini = gemini;
                    self.opencode = opencode;
                    self.codex = codex;
                    self.mouse_battery = mouse_battery;
                    self.todos_json = todos;
                    if let Some(w) = weather {
                        self.weather_json = w;
                    }
                    dirty = true;
                }
                BgMsg::Procs(list) => {
                    if let Ok(v) = serde_json::to_value(list) {
                        self.emit_js("procs", &v);
                    }
                }
                BgMsg::AudioDetail(val) => {
                    self.emit_js("audioDetail", &val);
                }
                BgMsg::Todos(val) => {
                    self.todos_json = val.clone();
                    self.emit_js("todos", &val);
                }
                BgMsg::LocalAi(val) => {
                    self.local_ai_json = val;
                    dirty = true;
                }
                BgMsg::SearchResults(val) => {
                    self.emit_js("searchResults", &val);
                }
                BgMsg::SearchStats { apps, files } => {
                    self.search_counts = (apps, files);
                    dirty = true;
                }
                BgMsg::MediaThumb(key, data_url) => {
                    let cur_key = format!("{}|{}", self.media.title, self.media.artist);
                    if cur_key == key && !data_url.is_empty() {
                        self.media_thumb = data_url;
                        dirty = true;
                    }
                }
                BgMsg::Toast(title, sub) => {
                    self.emit_js("toast", &json!({ "title": title, "sub": sub }));
                }
            }
        }
        if dirty {
            self.push_full_state();
        }
    }

    fn drain_ipc(&mut self) {
        let msgs: Vec<String> = self.ipc_rx.try_iter().collect();
        for raw in msgs {
            let Ok(msg) = serde_json::from_str::<IpcMsg>(&raw) else {
                continue;
            };
            self.handle_ipc(msg);
        }
    }

    fn set_gaming_mode(&mut self, enabled: bool) {
        if self.gaming_mode == enabled {
            return;
        }
        self.gaming_mode = enabled;
        GAMING_MODE_ACTIVE.store(enabled, Ordering::Relaxed);
        if enabled {
            // Close popovers, drop top AppBar & TaskbarHideGuard so native Windows taskbar works 100% normally!
            self.close_popovers_now();
            self._app_bar = None;
            self._taskbar_guard = None;
            akita_win32::restore_all_taskbars();
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            if let Some(wm) = self._embedded_glazewm.as_ref() {
                wm.refresh_work_area();
            }
        } else {
            // Re-enable Mado: refresh monitor geometry, show Mado FIRST so SHAppBarMessage succeeds
            // reliably, hide native taskbars, restore exact top AppBar reservation, and force GlazeWM
            // to re-read the updated work area so tiled windows never sit behind Mado's bar.
            self.monitor_rect = primary_monitor_rect();
            self.dpi_scale = primary_monitor_dpi_scale();
            self.top_reserve = (48.0 * self.dpi_scale).round() as i32;
            let (mx, my, mw, _) = self.monitor_rect;
            self.is_fullscreen = false;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND::default(),
                    mx,
                    my,
                    mw,
                    self.overlay_height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            self.apply_window_region();

            self._taskbar_guard = Some(TaskbarHideGuard::hide(
                self.config.smooth.hide_secondary_taskbar,
            ));
            if self.config.app_bar {
                match AppBarGuard::new_with_rect_and_callback(
                    self.hwnd,
                    (mx, my, mx + mw, my + self.top_reserve),
                    0,
                ) {
                    Ok(g) => {
                        self._app_bar = Some(g);
                    }
                    Err(err) => {
                        warn!(error = %err, "failed to restore Smooth AppBarGuard after Gaming Mode");
                    }
                }
            }
            if let Some(wm) = self._embedded_glazewm.as_ref() {
                wm.refresh_work_area();
            }
            self.emit_js("toast", &json!({ "title": "Modo Juego", "sub": "Desactivado · Mado activo" }));
        }
        self.push_full_state();
    }

    fn handle_hotkey(&mut self, id: i32) {
        match id {
            HK_SOUNDSWITCH => self.do_sound_switch(),
            HK_NEXT_WALLPAPER => self.do_next_wallpaper(),
            HK_GAMING_MODE => {
                let next = !self.gaming_mode;
                self.set_gaming_mode(next);
            }
            HK_LAUNCHER => {
                if self.gaming_mode {
                    return;
                }
                if self.is_fullscreen {
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    }
                }
                let default_res = execute_deep_search(&self.deep_index, &self.prefs.launcher_usage, "", 0);
                self.set_focusable(true);
                self.emit_js("openSearch", &default_res);
            }
            HK_ASK_AI => {
                if self.gaming_mode {
                    return;
                }
                if self.is_fullscreen {
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    }
                }
                self.emit_js("toggleHubTab", &json!({ "tab": "localai" }));
            }
            _ => {}
        }
    }

    fn do_sound_switch(&self) {
        let tx = self.bg_tx.clone();
        let allowed = self.config.audio.allowed_outputs.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            let mgr = AudioManager::new();
            if let Ok(dev) = mgr.cycle_output_device(&allowed) {
                let _ = tx.send(BgMsg::Toast("Salida de audio".to_owned(), dev.name));
            }
            let detail = collect_audio_detail(&mgr, &allowed);
            let _ = tx.send(BgMsg::AudioDetail(detail));
            notify_hwnd(hwnd_raw, WM_APP_BG);
            if com {
                unsafe { CoUninitialize(); }
            }
        });
    }

    fn do_next_wallpaper(&self) {
        let dir = self.config.wallpaper.folder.clone();
        let recursive = self.config.wallpaper.recursive;
        let tx = self.bg_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let msg = match wallpaper_rotator::rotate_next(&dir, recursive) {
                Ok(name) => name,
                Err(e) => e,
            };
            let _ = tx.send(BgMsg::Toast("Fondo de pantalla".to_owned(), msg));
            notify_hwnd(hwnd_raw, WM_APP_BG);
        });
    }

    fn handle_ipc(&mut self, msg: IpcMsg) {
        match msg.ch.as_str() {
            "ready" => {
                self.ready = true;
                self.refresh_tray_snapshot();
                self.push_full_state();
            }
            "shape" => {
                if let Some(arr) = msg.payload.get("rects").and_then(Value::as_array) {
                    let dpi = self.dpi_scale as f64;
                    let mut next = Vec::with_capacity(arr.len());
                    for item in arr {
                        if let Ok(r) = serde_json::from_value::<JsRect>(item.clone())
                            && r.w > 1.0
                            && r.h > 1.0
                        {
                            next.push(PhysRect {
                                left: (r.x * dpi).floor().max(0.0) as i32,
                                top: (r.y * dpi).floor().max(0.0) as i32,
                                right: ((r.x + r.w) * dpi).ceil() as i32,
                                bottom: ((r.y + r.h) * dpi).ceil() as i32,
                                radius: (r.r * dpi).round().max(0.0) as i32,
                            });
                        }
                    }
                    if !next.is_empty() && next != self.shape_rects {
                        self.shape_rects = next;
                        self.apply_window_region();
                    }
                }
            }
            "setFocus" => {
                let want = msg.payload.get("focus").and_then(Value::as_bool).unwrap_or(false);
                self.set_focusable(want);
            }
            "popoverChanged" => {
                let open = msg.payload.get("open").and_then(Value::as_bool).unwrap_or(false);
                let which = msg.payload.get("which").and_then(Value::as_str).unwrap_or("").to_owned();
                self.panel_open = open;
                self.active_popover = if open { which.clone() } else { String::new() };
                // ONLY steal foreground focus for Search Spotlight (or explicit setFocus when typing a reminder).
                // Keeping WS_EX_NOACTIVATE on IA / Sistema / Audio / Red / Mado ensures keyboard remaps
                // (Play/Stop/Next) ALWAYS keep working immediately while the Hub is open!
                if open && which == "search" {
                    self.set_focusable(true);
                } else {
                    self.set_focusable(false);
                }
                if open {
                    self.popover_opened_fg = unsafe { GetForegroundWindow().0 as isize };
                    self.popover_opened_at = Instant::now();
                    self.prev_mouse_down = is_mouse_down();
                    drain_async_keys();
                    unsafe {
                        let _ = SetTimer(self.hwnd, TIMER_OUTSIDE, OUTSIDE_MS, None);
                    }
                } else {
                    unsafe {
                        let _ = KillTimer(self.hwnd, TIMER_OUTSIDE);
                    }
                }
            }
            "openWinStart" => {
                self.emit_js("toggleHubTab", &json!({ "tab": "resumen" }));
            }
            "openWinX" => send_win_x_key(),
            "appFocus" => {
                if let Some(h) = msg.payload.get("hwnd").and_then(Value::as_i64) {
                    focus_or_toggle_window(h as isize);
                }
            }
            "appClose" => {
                if let Some(h) = msg.payload.get("hwnd").and_then(Value::as_i64) {
                    close_window(h as isize);
                }
            }
            "appKill" => {
                let hwnd = msg.payload.get("hwnd").and_then(Value::as_i64).unwrap_or(0) as isize;
                let pid = msg.payload.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
                let ok = if hwnd != 0 {
                    force_kill_window(hwnd)
                } else {
                    force_kill_pid(pid)
                };
                if ok {
                    self.emit_js("toast", &json!({ "title": "Proceso", "sub": "Aplicación detenida" }));
                }
            }
            "appLaunch" => {
                if let Some(p) = msg.payload.get("path").and_then(Value::as_str) {
                    shell_open(p);
                }
            }
            "appOpenFolder" => {
                if let Some(p) = msg.payload.get("path").and_then(Value::as_str) {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(format!("/select,{p}"))
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                }
            }
            "reorderApps" => {
                if let Some(arr) = msg.payload.get("order").and_then(Value::as_array) {
                    self.prefs.app_order = arr
                        .iter()
                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                        .collect();
                    save_prefs(&self.prefs);
                    self.push_full_state();
                }
            }
            "requestPerf" => self.spawn_fetch_procs(),
            "killPid" => {
                if let Some(pid) = msg.payload.get("pid").and_then(Value::as_u64) {
                    if force_kill_pid(pid as u32) {
                        self.emit_js("toast", &json!({ "title": "Proceso", "sub": format!("PID {pid} finalizado") }));
                        self.spawn_fetch_procs();
                    }
                }
            }
            "openTaskmgr" => { let _ = std::process::Command::new("taskmgr.exe").spawn(); }
            "openResmon" => { let _ = std::process::Command::new("resmon.exe").spawn(); }
            "openUri" => {
                if let Some(u) = msg.payload.get("uri").and_then(Value::as_str) {
                    shell_open(u);
                }
            }
            "requestHome" => {
                let src = home_client::RemindersSource::from_config(&self.config);
                let tx = self.bg_tx.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    let todos = home_client::get_todos(&src);
                    let _ = tx.send(BgMsg::Todos(todos));
                    notify_hwnd(hwnd_raw, WM_APP_BG);
                });
            }
            "todoAdd" => {
                if let Some(text) = msg.payload.get("text").and_then(Value::as_str) {
                    let text = text.to_owned();
                    let due = msg.payload.get("due").and_then(Value::as_str).unwrap_or("").to_owned();
                    let src = home_client::RemindersSource::from_config(&self.config);
                    let tx = self.bg_tx.clone();
                    let hwnd_raw = self.hwnd.0 as usize;
                    std::thread::spawn(move || {
                        let todos = home_client::todo_add(&src, &text, &due);
                        let _ = tx.send(BgMsg::Todos(todos));
                        notify_hwnd(hwnd_raw, WM_APP_BG);
                    });
                }
            }
            "todoUpdate" => {
                let id = msg.payload.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                let text = msg.payload.get("text").and_then(Value::as_str).unwrap_or("").to_owned();
                let due = msg.payload.get("due").and_then(Value::as_str).unwrap_or("").to_owned();
                if !id.is_empty() && !text.trim().is_empty() {
                    let src = home_client::RemindersSource::from_config(&self.config);
                    let tx = self.bg_tx.clone();
                    let hwnd_raw = self.hwnd.0 as usize;
                    std::thread::spawn(move || {
                        let todos = home_client::todo_update(&src, &id, &text, &due);
                        let _ = tx.send(BgMsg::Todos(todos));
                        notify_hwnd(hwnd_raw, WM_APP_BG);
                    });
                }
            }
            "todoReorder" => {
                if let Some(arr) = msg.payload.get("order").and_then(Value::as_array) {
                    let ids: Vec<String> = arr
                        .iter()
                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                        .collect();
                    let src = home_client::RemindersSource::from_config(&self.config);
                    let tx = self.bg_tx.clone();
                    let hwnd_raw = self.hwnd.0 as usize;
                    std::thread::spawn(move || {
                        let todos = home_client::todo_reorder(&src, &ids);
                        let _ = tx.send(BgMsg::Todos(todos));
                        notify_hwnd(hwnd_raw, WM_APP_BG);
                    });
                }
            }
            "todoToggle" => {
                if let Some(id) = msg.payload.get("id").and_then(Value::as_str) {
                    let id = id.to_owned();
                    let src = home_client::RemindersSource::from_config(&self.config);
                    let tx = self.bg_tx.clone();
                    let hwnd_raw = self.hwnd.0 as usize;
                    std::thread::spawn(move || {
                        let todos = home_client::todo_toggle(&src, &id);
                        let _ = tx.send(BgMsg::Todos(todos));
                        notify_hwnd(hwnd_raw, WM_APP_BG);
                    });
                }
            }
            "todoDelete" => {
                if let Some(id) = msg.payload.get("id").and_then(Value::as_str) {
                    let id = id.to_owned();
                    let src = home_client::RemindersSource::from_config(&self.config);
                    let tx = self.bg_tx.clone();
                    let hwnd_raw = self.hwnd.0 as usize;
                    std::thread::spawn(move || {
                        let todos = home_client::todo_delete(&src, &id);
                        let _ = tx.send(BgMsg::Todos(todos));
                        notify_hwnd(hwnd_raw, WM_APP_BG);
                    });
                }
            }
            "mediaPrev" => { let _ = self.gsmtc.previous(); }
            "mediaPlayPause" => { let _ = self.gsmtc.play_pause(); }
            "mediaNext" => { let _ = self.gsmtc.next(); }
            "requestAi" | "refreshQuotas" => {
                self.quota_trigger.store(true, Ordering::Relaxed);
                self.spawn_fetch_local_ai();
            }
            "requestLocalAi" => {
                self.spawn_fetch_local_ai();
            }
            "localAiSelect" => {
                if let Some(id) = msg.payload.get("id").and_then(Value::as_str) {
                    let id = id.to_owned();
                    let lai = Arc::clone(&self.local_ai);
                    let tx = self.bg_tx.clone();
                    let hwnd_raw = self.hwnd.0 as usize;
                    std::thread::spawn(move || {
                        if let Ok(mut guard) = lai.lock() {
                            guard.select(&id);
                            let next = guard.status_json();
                            let _ = tx.send(BgMsg::LocalAi(next));
                            notify_hwnd(hwnd_raw, WM_APP_BG);
                        }
                    });
                }
            }
            "localAiToggle" => {
                let id_opt = msg
                    .payload
                    .get("id")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let action_opt = msg
                    .payload
                    .get("action")
                    .and_then(Value::as_str)
                    .map(str::to_ascii_lowercase);
                let lai = Arc::clone(&self.local_ai);
                let tx = self.bg_tx.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    if let Ok(mut guard) = lai.lock() {
                        let cur = guard.status_json();
                        let state = cur.get("state").and_then(Value::as_str).unwrap_or("unloaded");
                        let active_id = cur.get("activeId").and_then(Value::as_str).unwrap_or("");
                        let selected = id_opt
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .or_else(|| cur.get("selected").and_then(Value::as_str))
                            .unwrap_or("")
                            .to_owned();
                        let is_active = (state == "loaded" || state == "loading")
                            && (id_opt.is_none() || active_id == selected);
                        let want_stop = match action_opt.as_deref() {
                            Some("stop" | "unload") => true,
                            Some("start" | "load") => false,
                            _ => is_active,
                        };
                        if want_stop {
                            if state == "loaded" || state == "loading" {
                                guard.stop();
                                let _ = tx.send(BgMsg::Toast("IA Local".to_owned(), "Modelo descargado".to_owned()));
                            }
                        } else if !is_active {
                            guard.start(if selected.is_empty() { None } else { Some(selected.as_str()) });
                            let _ = tx.send(BgMsg::Toast("IA Local".to_owned(), format!("Cargando {selected}...")));
                        }
                        let next = guard.status_json();
                        let _ = tx.send(BgMsg::LocalAi(next));
                        notify_hwnd(hwnd_raw, WM_APP_BG);
                    }
                });
            }
            "copyText" => {
                if let Some(text) = msg.payload.get("text").and_then(Value::as_str) {
                    let safe = text.replace('\'', "''");
                    let _ = std::process::Command::new("powershell.exe")
                        .args(["-NoProfile", "-Command", &format!("Set-Clipboard -Value '{safe}'")])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                    let label = msg.payload.get("label").and_then(Value::as_str).unwrap_or("Copiado al portapapeles");
                    self.emit_js("toast", &json!({ "title": label, "sub": text }));
                }
            }
            "searchQuery" => {
                let q = msg.payload.get("q").and_then(Value::as_str).unwrap_or("").to_owned();
                let seq = msg.payload.get("seq").and_then(Value::as_u64).unwrap_or(0);
                let idx = Arc::clone(&self.deep_index);
                let usage = self.prefs.launcher_usage.clone();
                let tx = self.bg_tx.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    let res = execute_deep_search(&idx, &usage, &q, seq);
                    let _ = tx.send(BgMsg::SearchResults(res));
                    notify_hwnd(hwnd_raw, WM_APP_BG);
                });
            }
            "searchOpen" => {
                let target = msg.payload.get("target").and_then(Value::as_str).unwrap_or("").to_owned();
                let key = msg.payload.get("key").and_then(Value::as_str).unwrap_or("").to_owned();
                let kind = msg.payload.get("kind").and_then(Value::as_str).unwrap_or("file");
                if !key.is_empty() {
                    *self.prefs.launcher_usage.entry(key).or_insert(0) += 1;
                    save_prefs(&self.prefs);
                }
                if kind == "calc" {
                    let safe = target.replace('\'', "''");
                    let _ = std::process::Command::new("powershell.exe")
                        .args(["-NoProfile", "-Command", &format!("Set-Clipboard -Value '{safe}'")])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                    self.emit_js("toast", &json!({ "title": "Calculadora", "sub": format!("{target} copiado") }));
                } else if kind == "action" {
                    self.run_quick_action(&target);
                } else if !target.is_empty() {
                    shell_open(&target);
                }
            }
            "searchReveal" => {
                if let Some(path) = msg.payload.get("path").and_then(Value::as_str) {
                    let _ = std::process::Command::new("explorer.exe")
                        .args(["/select,", path])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                }
            }
            "trayClick" => {
                let key = msg.payload.get("key").and_then(Value::as_str).unwrap_or("");
                let btn = msg.payload.get("button").and_then(Value::as_str).unwrap_or("left");
                let tip = msg.payload.get("tip").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
                let anchor_x = msg
                    .payload
                    .get("x")
                    .and_then(Value::as_f64)
                    .map(|x| self.monitor_rect.0 + (x * self.dpi_scale as f64).round() as i32);

                // Windows 11 system Bluetooth tray icon runs inside ShellExperienceHost/SystemSettings and
                // ignores synthetic Shell_NotifyIcon messages -> open Windows Bluetooth panel cleanly!
                if tip.contains("bluetooth") {
                    shell_open("ms-settings:bluetooth");
                    return;
                }

                let safe_y = self.monitor_rect.1 + (58.0 * self.dpi_scale).round() as i32;
                let mut pt = POINT::default();
                let click_x = anchor_x.unwrap_or_else(|| {
                    if unsafe { GetCursorPos(&raw mut pt) }.is_ok() { pt.x } else { self.monitor_rect.0 + self.monitor_rect.2 - 120 }
                });
                self.last_tray_click_x = click_x;
                self.last_tray_click_at = Instant::now();
                self.last_menu_hwnd = 0;

                if btn == "right" && unsafe { GetCursorPos(&raw mut pt) }.is_ok() && pt.y < safe_y {
                    unsafe {
                        let _ = SetCursorPos(click_x, safe_y);
                    }
                }
                self.tray_capture.click(key, btn);
            }
            "toggleTrayPin" => {
                if let Some(key) = msg.payload.get("key").and_then(Value::as_str) {
                    if let Some(pos) = self.prefs.tray_pinned.iter().position(|k| k == key) {
                        self.prefs.tray_pinned.remove(pos);
                    } else {
                        self.prefs.tray_pinned.push(key.to_owned());
                    }
                    self.prefs.tray_initialized = true;
                    save_prefs(&self.prefs);
                    self.push_full_state();
                }
            }
            "reorderTray" => {
                if let Some(arr) = msg.payload.get("order").and_then(Value::as_array) {
                    self.prefs.tray_pinned = arr
                        .iter()
                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                        .collect();
                    self.prefs.tray_initialized = true;
                    save_prefs(&self.prefs);
                    self.push_full_state();
                }
            }
            "requestAudio" => self.spawn_fetch_audio_detail(),
            "setMasterVol" => {
                if let Some(pct) = msg.payload.get("percent").and_then(Value::as_u64) {
                    let p = pct.min(100) as u8;
                    self.audio.master_volume_percent = p;
                    self.audio.master_muted = false;
                    std::thread::spawn(move || {
                        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
                        let _ = AudioManager::new().set_master_volume(p);
                        if com { unsafe { CoUninitialize(); } }
                    });
                }
            }
            "toggleMute" => {
                let tx = self.bg_tx.clone();
                let allowed = self.config.audio.allowed_outputs.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
                    let mgr = AudioManager::new();
                    let _ = mgr.toggle_master_mute();
                    let detail = collect_audio_detail(&mgr, &allowed);
                    let _ = tx.send(BgMsg::AudioDetail(detail));
                    notify_hwnd(hwnd_raw, WM_APP_BG);
                    if com { unsafe { CoUninitialize(); } }
                });
            }
            "soundSwitch" => self.do_sound_switch(),
            "setAudioDevice" => {
                if let Some(id) = msg.payload.get("id").and_then(Value::as_str) {
                    let id = id.to_owned();
                    let tx = self.bg_tx.clone();
                    let allowed = self.config.audio.allowed_outputs.clone();
                    let hwnd_raw = self.hwnd.0 as usize;
                    std::thread::spawn(move || {
                        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
                        let _ = set_default_endpoint_all_roles(&id);
                        let mgr = AudioManager::new();
                        let detail = collect_audio_detail(&mgr, &allowed);
                        let _ = tx.send(BgMsg::AudioDetail(detail));
                        notify_hwnd(hwnd_raw, WM_APP_BG);
                        if com { unsafe { CoUninitialize(); } }
                    });
                }
            }
            "setSessionVol" => {
                let pid = msg.payload.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
                let pct = msg.payload.get("percent").and_then(Value::as_u64).unwrap_or(100).min(100) as u8;
                std::thread::spawn(move || {
                    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
                    let _ = AudioManager::new().set_session_volume(pid, pct);
                    if com { unsafe { CoUninitialize(); } }
                });
            }
            "toggleSessionMute" => {
                let pid = msg.payload.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
                let tx = self.bg_tx.clone();
                let allowed = self.config.audio.allowed_outputs.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                std::thread::spawn(move || {
                    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
                    let mgr = AudioManager::new();
                    let _ = mgr.toggle_session_mute(pid);
                    let detail = collect_audio_detail(&mgr, &allowed);
                    let _ = tx.send(BgMsg::AudioDetail(detail));
                    notify_hwnd(hwnd_raw, WM_APP_BG);
                    if com { unsafe { CoUninitialize(); } }
                });
            }
            "nextWallpaper" => self.do_next_wallpaper(),
            "toggleGamingMode" => {
                let next = !self.gaming_mode;
                self.set_gaming_mode(next);
            }
            "setLogoStyle" => {
                if let Some(style) = msg.payload.get("style").and_then(Value::as_str) {
                    self.prefs.logo_style = if style == "akita" { "akita".to_owned() } else { "mado".to_owned() };
                    save_prefs(&self.prefs);
                    self.push_full_state();
                }
            }
            "setLayoutTheme" => {
                let target = msg
                    .payload
                    .get("theme")
                    .and_then(Value::as_str)
                    .unwrap_or("islands");
                let normalized = if target.eq_ignore_ascii_case("notch") {
                    "notch"
                } else {
                    "islands"
                };
                self.config.layout_theme = normalized.to_owned();
                let _ = self.config.save();
                if normalized == "notch" {
                    // Drop AppBar, TaskbarGuard, and EmbeddedGlazeWm BEFORE spawning Notch so the
                    // outgoing process never tears down the new process's AppBar work area!
                    self._app_bar = None;
                    self._embedded_glazewm = None;
                    self._taskbar_guard = None;
                    akita_win32::restore_all_taskbars();
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe)
                            .args(["--theme", "notch", "--switch-delay"])
                            .spawn();
                    }
                    unsafe {
                        PostQuitMessage(0);
                    }
                } else {
                    self.push_full_state();
                }
            }
            "toggleAutostart" => {
                self.config.autostart = !self.config.autostart;
                let _ = set_autostart(self.config.autostart);
                self.push_full_state();
            }
            "openSettings" => shell_open("ms-settings:"),
            "power" => {
                let act = msg.payload.get("action").and_then(Value::as_str).unwrap_or("");
                self.run_power_action(act);
            }
            _ => {}
        }
    }

    fn run_quick_action(&mut self, action: &str) {
        match action {
            "taskmgr" => { let _ = std::process::Command::new("taskmgr.exe").spawn(); }
            "terminal" => { shell_open("wt.exe"); }
            "settings" => { shell_open("ms-settings:"); }
            "explorer" => { shell_open("explorer.exe"); }
            "wallpaper" => self.do_next_wallpaper(),
            "soundswitch" => self.do_sound_switch(),
            "lock" | "sleep" | "restart" | "shutdown" | "exit" => self.run_power_action(action),
            _ => {}
        }
    }

    fn ensure_tray_icon(&mut self) {
        if let Some(ref mut icon) = self.tray_icon {
            let _ = icon.ensure_added();
        } else if let Ok(icon) = TrayIcon::new_default(self.hwnd, WM_APP_TRAY) {
            self.tray_icon = Some(icon);
        }
    }

    fn restart_self(&mut self) {
        self._app_bar = None;
        self._embedded_glazewm = None;
        self._taskbar_guard = None;
        akita_win32::restore_all_taskbars();
        if let Ok(exe) = std::env::current_exe() {
            let candidate = exe.with_file_name("mado.exe");
            let target = if candidate.exists() { candidate } else { exe };
            let target_str = target.display().to_string().replace('\'', "''");
            let script = format!("Start-Sleep -Milliseconds 700; Start-Process -FilePath '{target_str}'");
            let _ = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        unsafe {
            PostQuitMessage(0);
        }
    }

    fn show_tray_menu(&mut self) {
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
                TRAY_CMD_SWITCH_NOTCH as usize,
                w!("Cambiar a tema Notch"),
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
            TRAY_CMD_OPEN_CONFIG => {
                if let Ok(path) = AkitaConfig::default_path() {
                    if !path.exists() {
                        let _ = self.config.save_to(&path);
                    }
                    shell_open(&path.display().to_string());
                }
            }
            TRAY_CMD_SWITCH_NOTCH => {
                self.config.layout_theme = "notch".to_owned();
                let _ = self.config.save();
                self._app_bar = None;
                self._embedded_glazewm = None;
                self._taskbar_guard = None;
                akita_win32::restore_all_taskbars();
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe)
                        .args(["--theme", "notch", "--switch-delay"])
                        .spawn();
                }
                unsafe {
                    PostQuitMessage(0);
                }
            }
            TRAY_CMD_AUTOSTART => {
                self.config.autostart = !self.config.autostart;
                let _ = set_autostart(self.config.autostart);
                let _ = self.config.save();
                self.push_full_state();
            }
            TRAY_CMD_RESTART => self.restart_self(),
            TRAY_CMD_EXIT => unsafe {
                PostQuitMessage(0);
            },
            _ => {}
        }
    }

    fn run_power_action(&self, act: &str) {
        match act {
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
            "exit" => unsafe { PostQuitMessage(0); },
            _ => {}
        }
    }

    fn spawn_fetch_procs(&mut self) {
        self.last_proc_fetch = Instant::now();
        let tx = self.bg_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let procs = list_top_processes(10);
            let _ = tx.send(BgMsg::Procs(procs));
            notify_hwnd(hwnd_raw, WM_APP_BG);
        });
    }

    fn spawn_fetch_local_ai(&mut self) {
        self.last_lai_poll = Instant::now();
        let lai = Arc::clone(&self.local_ai);
        let tx = self.bg_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            if let Ok(mut guard) = lai.lock() {
                let status = guard.status_json();
                let _ = tx.send(BgMsg::LocalAi(status));
                notify_hwnd(hwnd_raw, WM_APP_BG);
            }
        });
    }

    fn spawn_fetch_audio_detail(&self) {
        let tx = self.bg_tx.clone();
        let allowed = self.config.audio.allowed_outputs.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            let mgr = AudioManager::new();
            let detail = collect_audio_detail(&mgr, &allowed);
            let _ = tx.send(BgMsg::AudioDetail(detail));
            notify_hwnd(hwnd_raw, WM_APP_BG);
            if com { unsafe { CoUninitialize(); } }
        });
    }

    fn on_outside_check(&mut self) {
        if !self.panel_open {
            return;
        }
        if self.popover_opened_at.elapsed() < Duration::from_millis(160) {
            self.prev_mouse_down = is_mouse_down();
            return;
        }

        let fg = unsafe { GetForegroundWindow() };
        let fg_root = unsafe { GetAncestor(fg, GA_ROOT) };
        let mut we_are_fg = fg == self.hwnd || fg_root == self.hwnd;
        let mut webview_popup_rect: Option<RECT> = None;

        // Keep open while Win+Shift+S / Snipping Tool OR WebView2 native popups (<input type="date/time">) are active
        if !we_are_fg && !fg.0.is_null() {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(fg, Some(&raw mut pid)); }
            if let Some(p) = exe_path_for_pid(pid) {
                let low = p.to_ascii_lowercase();
                if low.ends_with("\\screenclippinghost.exe") || low.ends_with("\\snippingtool.exe") {
                    self.prev_mouse_down = is_mouse_down();
                    return;
                }
                if low.ends_with("\\msedgewebview2.exe") {
                    we_are_fg = true;
                    let mut rc = RECT::default();
                    if unsafe { GetWindowRect(fg, &raw mut rc) }.is_ok() {
                        webview_popup_rect = Some(rc);
                    }
                }
            }
        }

        let down = is_mouse_down();
        if down && !self.prev_mouse_down {
            let mut pt = POINT::default();
            if unsafe { GetCursorPos(&raw mut pt) }.is_ok() {
                let lx = pt.x - self.monitor_rect.0;
                let ly = pt.y - self.monitor_rect.1;
                let in_wv_pop = webview_popup_rect.is_some_and(|rc| {
                    pt.x >= rc.left && pt.x <= rc.right && pt.y >= rc.top && pt.y <= rc.bottom
                });
                if !in_wv_pop && !self.shape_rects.iter().any(|r| r.contains(lx, ly)) {
                    self.close_popovers_now();
                    return;
                }
            }
        }
        self.prev_mouse_down = down;

        if !we_are_fg && any_typing_key_pressed() {
            self.close_popovers_now();
        }
    }

    fn close_popovers_now(&mut self) {
        self.panel_open = false;
        self.active_popover.clear();
        self.set_focusable(false);
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_OUTSIDE);
        }
        self.emit_js("closePopovers", &json!({}));
    }

    fn on_win_anchor_tick(&mut self) {
        // 0. Always listen for Ctrl+Alt+G (even in Gaming Mode!) so returning to Mado NEVER gets stuck!
        let g_combo = unsafe {
            (GetAsyncKeyState(i32::from(VK_CONTROL.0)) as u16 & 0x8000) != 0
                && (GetAsyncKeyState(i32::from(VK_MENU.0)) as u16 & 0x8000) != 0
                && (GetAsyncKeyState(i32::from(b'G')) as u16 & 0x8000) != 0
        };
        if g_combo && !self.prev_gaming_combo {
            let next = !self.gaming_mode;
            self.set_gaming_mode(next);
        }
        self.prev_gaming_combo = g_combo;

        // When Gaming Mode is ON, hands-off completely so Windows native taskbar & games run untouched!
        if self.gaming_mode {
            return;
        }

        // 1. INSTANT (~25ms) fullscreen detection so exiting fullscreen video brings the bar back immediately!
        let fs = is_foreground_fullscreen(self.hwnd);
        if fs != self.is_fullscreen && !self.panel_open {
            self.is_fullscreen = fs;
            unsafe {
                let _ = ShowWindow(
                    self.hwnd,
                    if fs { SW_HIDE } else { SW_SHOWNOACTIVATE },
                );
            }
        }

        // 2. Fallback Alt+Q detector if another app held Alt+Q at startup
        if !self.ask_ai_hk_registered {
            let combo_down = unsafe {
                (GetAsyncKeyState(i32::from(VK_CONTROL.0)) as u16 & 0x8000) == 0
                    && (GetAsyncKeyState(i32::from(VK_MENU.0)) as u16 & 0x8000) != 0
                    && (GetAsyncKeyState(i32::from(b'Q')) as u16 & 0x8000) != 0
            };
            if combo_down && !self.prev_alt_q {
                self.handle_hotkey(HK_ASK_AI);
            }
            self.prev_alt_q = combo_down;
        }

        let dpi = self.dpi_scale;
        let mon_x = self.monitor_rect.0;
        let mon_y = self.monitor_rect.1;
        let mon_w = self.monitor_rect.2;
        let margin_top = (58.0 * dpi).round() as i32;
        let margin_side = (10.0 * dpi).round() as i32;

        let mut winx_visible = false;

        unsafe {
            // 3. Win+X popup (`Xaml_WindowedPopupClass` owned by explorer.exe):
            // Move STRICTLY ONCE per popup lifecycle AND skip touching Shell_TrayWnd while open (0% flicker!)
            let mut prev = HWND::default();
            loop {
                let Ok(pop) = FindWindowExW(HWND::default(), prev, w!("Xaml_WindowedPopupClass"), PCWSTR::null()) else {
                    break;
                };
                if pop.0.is_null() {
                    break;
                }
                prev = pop;
                if !IsWindowVisible(pop).as_bool() {
                    continue;
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(pop, Some(&raw mut pid));
                let is_explorer = exe_path_for_pid(pid)
                    .map(|p| p.to_ascii_lowercase().ends_with("\\explorer.exe"))
                    .unwrap_or(false);
                if !is_explorer {
                    continue;
                }
                let mut r = RECT::default();
                if GetWindowRect(pop, &raw mut r).is_err() {
                    continue;
                }
                let w = r.right - r.left;
                let h = r.bottom - r.top;
                if w > 120 && w < (480.0 * dpi) as i32 && h > 180 {
                    winx_visible = true;
                    let raw = pop.0 as isize;
                    if self.last_winx_hwnd != raw {
                        self.last_winx_hwnd = raw;
                        let tx = mon_x + margin_side;
                        let ty = mon_y + margin_top;
                        let _ = SetWindowPos(
                            pop,
                            HWND::default(),
                            tx,
                            ty,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
            }
            if !winx_visible {
                self.last_winx_hwnd = 0;
            }

            // 4. Center native Windows tray context menus (`#32768`) cleanly under the clicked icon & 10px below bar (ONCE!)
            let recent_tray = self.last_tray_click_at.elapsed() < Duration::from_secs(2);
            let mut m_prev = HWND::default();
            let mut found_menu = false;
            while let Ok(menu) = FindWindowExW(HWND::default(), m_prev, w!("#32768"), PCWSTR::null()) {
                if menu.0.is_null() {
                    break;
                }
                m_prev = menu;
                if !IsWindowVisible(menu).as_bool() {
                    continue;
                }
                found_menu = true;
                let raw = menu.0 as isize;
                let mut r = RECT::default();
                if GetWindowRect(menu, &raw mut r).is_ok() {
                    let mw = r.right - r.left;
                    let min_top = mon_y + margin_top;
                    if recent_tray && self.last_menu_hwnd != raw && mw > 40 {
                        self.last_menu_hwnd = raw;
                        let ideal_x = self.last_tray_click_x - mw / 2;
                        let min_x = mon_x + margin_side;
                        let max_x = (mon_x + mon_w - margin_side - mw).max(min_x);
                        let target_x = ideal_x.clamp(min_x, max_x);
                        let target_y = if r.top < min_top || (r.top - min_top).abs() < 80 { min_top } else { r.top };
                        let _ = SetWindowPos(
                            menu,
                            HWND::default(),
                            target_x,
                            target_y,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    } else if r.top < min_top && r.top >= mon_y - 10 {
                        let _ = SetWindowPos(
                            menu,
                            HWND::default(),
                            r.left,
                            min_top,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
            }
            if !found_menu {
                self.last_menu_hwnd = 0;
            }

            // 5. Keep native Windows taskbars cloaked ONLY when Win+X isn't active (eliminates Win+X flicker!)
            if !winx_visible {
                akita_win32::taskbar::ensure_taskbars_cloaked(self.config.smooth.hide_secondary_taskbar);
                if let Ok(tb) = FindWindowExW(HWND::default(), HWND::default(), w!("Shell_TrayWnd"), PCWSTR::null())
                    && !tb.0.is_null()
                    && IsWindowVisible(tb).as_bool()
                {
                    let _ = ShowWindow(tb, SW_HIDE);
                }
                let mut sec_prev = HWND::default();
                while let Ok(sec) = FindWindowExW(HWND::default(), sec_prev, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) {
                    if sec.0.is_null() {
                        break;
                    }
                    if self.config.smooth.hide_secondary_taskbar && IsWindowVisible(sec).as_bool() {
                        let _ = ShowWindow(sec, SW_HIDE);
                    }
                    sec_prev = sec;
                }
            }
        }
    }
}

// ==================== DEEP SEARCH ENGINE (EVERYTHING-STYLE) ====================

fn spawn_deep_indexer(hwnd_raw: usize, index: Arc<Mutex<DeepIndex>>, tx: Sender<BgMsg>) {
    std::thread::spawn(move || {
        let mut s_idx = SearchIndex::new();
        let _ = s_idx.scan_start_menu();
        let _ = s_idx.scan_steam_games();
        let apps = s_idx.entries().to_vec();

        // Pre-cache icons for apps AND Steam games cleanly!
        let mut app_icons = HashMap::new();
        for e in &apps {
            if let Some(appid) = e.exec_target.strip_prefix("steam://rungameid/") {
                if let Some(icon) = steam_game_icon_data_url(appid) {
                    app_icons.insert(e.id.clone(), icon);
                }
            } else if !e.exec_target.is_empty() {
                if let Some(icon) = file_icon_data_url(&e.exec_target) {
                    app_icons.insert(e.id.clone(), icon);
                }
            }
        }

        let app_count = apps.len();
        if let Ok(mut guard) = index.lock() {
            guard.apps = apps;
            guard.app_icons = app_icons;
        }
        let _ = tx.send(BgMsg::SearchStats { apps: app_count, files: 0 });
        notify_hwnd(hwnd_raw, WM_APP_BG);

        // Deep scan user folders + extra drives (D:, E:) up to 65,000 files/folders
        let files = scan_deep_filesystem(65_000);
        let file_count = files.len();
        if let Ok(mut guard) = index.lock() {
            guard.files = files;
            guard.ready = true;
        }
        let _ = tx.send(BgMsg::SearchStats { apps: app_count, files: file_count });
        notify_hwnd(hwnd_raw, WM_APP_BG);
    });
}

fn should_skip_dir(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "node_modules"
            | ".git"
            | "target"
            | "__pycache__"
            | ".venv"
            | "venv"
            | ".cache"
            | ".cargo"
            | ".rustup"
            | "appdata"
            | "$recycle.bin"
            | "system volume information"
            | "windows"
            | "programdata"
            | "program files"
            | "program files (x86)"
            | "recovery"
            | "perflogs"
            | "msocache"
            | ".next"
            | "dist"
            | "build"
            | "obj"
            | "bin"
    )
}

fn scan_deep_filesystem(max_entries: usize) -> Vec<FileEntry> {
    let mut out = Vec::with_capacity(8192);
    let mut roots: Vec<(PathBuf, u8)> = Vec::new();

    if let Some(home) = dirs::home_dir() {
        for sub in [
            "Desktop",
            "Downloads",
            "Documents",
            "Pictures",
            "Videos",
            "Music",
            "Proyectos",
            "Projects",
            "OneDrive",
        ] {
            let p = home.join(sub);
            if p.is_dir() {
                roots.push((p, 6));
            }
        }
    }

    // Secondary drives (D:\, E:\, F:\) up to depth 4
    for drive in ["D:\\", "E:\\", "F:\\"] {
        let p = PathBuf::from(drive);
        if p.is_dir() {
            roots.push((p, 4));
        }
    }

    let home_str = dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let mut stack: Vec<(PathBuf, u8)> = roots;
    while let Some((dir, max_depth)) = stack.pop() {
        if out.len() >= max_entries {
            break;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            if out.len() >= max_entries {
                break;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') && name != ".env" {
                continue;
            }
            let name_lower = name.to_ascii_lowercase();
            let is_dir = ft.is_dir();
            if is_dir && should_skip_dir(&name_lower) {
                continue;
            }
            let path_buf = entry.path();
            let path = path_buf.to_string_lossy().to_string();
            let parent_short = shorten_parent(&path_buf, &home_str);
            let ext = if is_dir {
                "folder".to_owned()
            } else {
                path_buf
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default()
            };

            out.push(FileEntry {
                name,
                name_lower,
                path,
                parent_short,
                ext,
                is_dir,
            });

            if is_dir && max_depth > 1 {
                stack.push((path_buf, max_depth - 1));
            }
        }
    }

    out
}

fn shorten_parent(path: &Path, home_str: &str) -> String {
    let parent = path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    if !home_str.is_empty() && parent.starts_with(home_str) {
        let rest = parent[home_str.len()..].trim_start_matches('\\');
        if rest.is_empty() {
            "~".to_owned()
        } else {
            format!("~\\{rest}")
        }
    } else {
        parent
    }
}

fn execute_deep_search(
    index: &Arc<Mutex<DeepIndex>>,
    usage: &HashMap<String, u32>,
    raw_query: &str,
    seq: u64,
) -> Value {
    let q = raw_query.trim();
    let q_low = q.to_ascii_lowercase();
    let mut items: Vec<Value> = Vec::new();

    // 1. Live Calculator
    if !q.is_empty()
        && let Some(calc_res) = try_eval_query(q)
    {
        items.push(json!({
            "kind": "calc",
            "key": format!("calc:{q}"),
            "name": calc_res,
            "sub": format!("Resultado de {q} · Enter para copiar"),
            "target": calc_res,
            "badge": "CALC",
            "icon": "",
        }));
    }

    // 2. Built-in Quick Commands
    let quick_cmds = [
        ("Administrador de tareas", "Abrir Task Manager", "taskmgr", "taskmgr administrador tareas procesos cpu"),
        ("Terminal (Windows Terminal)", "Abrir consola wt.exe", "terminal", "terminal cmd powershell wt consola"),
        ("Configuración de Windows", "Abrir ms-settings:", "settings", "configuracion settings ajustes windows"),
        ("Explorador de archivos", "Abrir Windows Explorer", "explorer", "explorador archivos carpetas explorer"),
        ("Cambiar fondo de pantalla", "Siguiente wallpaper de Mado", "wallpaper", "fondo pantalla wallpaper siguiente"),
        ("Cambiar salida de audio", "Alternar dispositivo de audio", "soundswitch", "audio salida sonido altavoces cascos"),
        ("Bloquear equipo", "Bloquear sesión de Windows", "lock", "bloquear lock sesion"),
        ("Suspender PC", "Poner equipo en suspensión", "sleep", "suspender dormir sleep"),
    ];

    let guard = index.lock().ok();

    if q.is_empty() {
        // Default view: Most used apps + quick actions
        if let Some(ref idx) = guard {
            let mut scored_apps: Vec<(u32, &SearchEntry)> = idx
                .apps
                .iter()
                .map(|a| {
                    let k = format!("app:{}", a.id);
                    let u = usage.get(&k).copied().unwrap_or(0);
                    (u, a)
                })
                .collect();
            scored_apps.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
            let mut seen_def = std::collections::HashSet::new();
            for (_, a) in scored_apps {
                if !seen_def.insert(a.title.to_ascii_lowercase()) {
                    continue;
                }
                let is_steam = a.exec_target.starts_with("steam://");
                items.push(json!({
                    "kind": "app",
                    "section": "apps",
                    "key": format!("app:{}", a.id),
                    "name": a.title,
                    "sub": if is_steam { "Juego de Steam" } else { "Aplicación" },
                    "target": a.exec_target,
                    "badge": if is_steam { "JUEGO" } else { "APP" },
                    "icon": idx.app_icons.get(&a.id).cloned().unwrap_or_default(),
                }));
                if items.len() >= 7 {
                    break;
                }
            }
        }
        return json!({ "seq": seq, "q": q, "items": items });
    }

    // 3. Unified scored search with strict App deduplication & strong App priority
    let mut app_items: Vec<(i64, Value)> = Vec::new();
    let mut file_items: Vec<(i64, Value)> = Vec::new();
    let mut action_items: Vec<(i64, Value)> = Vec::new();

    if let Some(ref idx) = guard {
        let mut seen_app_titles: std::collections::HashSet<String> = std::collections::HashSet::new();
        for a in &idx.apps {
            let t_low = a.title.to_ascii_lowercase();
            let sub_low = a.subtitle.to_ascii_lowercase();
            let exact_sub = t_low.contains(&q_low) || sub_low.contains(&q_low);
            let fz = fuzzy_score(q, &a.title).unwrap_or(0);
            if !exact_sub && fz < 65 {
                continue;
            }
            if !seen_app_titles.insert(t_low.clone()) {
                continue;
            }
            let u = usage.get(&format!("app:{}", a.id)).copied().unwrap_or(0) as i64;
            let mut score = 2500 + fz + u * 120;
            if t_low == q_low {
                score += 2200;
            } else if t_low.starts_with(&q_low) {
                score += 1500;
            } else if t_low.contains(&q_low) {
                score += 950;
            } else if sub_low.contains(&q_low) {
                score += 400;
            }
            let is_steam = a.exec_target.starts_with("steam://");
            let clean_sub = if is_steam {
                "Juego de Steam".to_owned()
            } else {
                "Aplicación".to_owned()
            };
            app_items.push((
                score,
                json!({
                    "kind": "app",
                    "section": "apps",
                    "key": format!("app:{}", a.id),
                    "name": a.title,
                    "sub": clean_sub,
                    "target": a.exec_target,
                    "badge": if is_steam { "JUEGO" } else { "APP" },
                    "icon": idx.app_icons.get(&a.id).cloned().unwrap_or_default(),
                }),
            ));
        }

        // 4. Deep Filesystem Search (Everything-style substring + token match over RAM index!)
        let tokens: Vec<&str> = q_low.split_whitespace().collect();
        let mut file_hits: Vec<(i64, &FileEntry)> = Vec::new();
        for f in &idx.files {
            let all_match = tokens.iter().all(|tok| {
                f.name_lower.contains(tok) || f.parent_short.to_ascii_lowercase().contains(tok)
            });
            if !all_match {
                continue;
            }
            let mut score = 200i64;
            if f.name_lower == q_low {
                score += 1800;
            } else if f.name_lower.starts_with(&q_low) {
                score += 1250;
            } else if f.name_lower.contains(&q_low) {
                score += 800;
            }
            if f.is_dir {
                score += 60;
            }
            score -= (f.name.len().min(60)) as i64;
            file_hits.push((score, f));
        }
        file_hits.sort_by(|a, b| b.0.cmp(&a.0));
        for (sc, f) in file_hits.into_iter().take(10) {
            let thumb = if !f.is_dir {
                file_thumbnail_or_icon(&f.path, &f.ext)
            } else {
                String::new()
            };
            file_items.push((
                sc,
                json!({
                    "kind": if f.is_dir { "folder" } else { "file" },
                    "section": "files",
                    "key": format!("file:{}", f.path),
                    "name": f.name,
                    "sub": f.parent_short,
                    "target": f.path,
                    "badge": if f.is_dir { "CARPETA".to_owned() } else if f.ext.is_empty() { "ARCHIVO".to_owned() } else { f.ext.to_ascii_uppercase() },
                    "icon": thumb,
                    "isThumb": !f.is_dir && is_image_ext(&f.ext),
                }),
            ));
        }
    }

    // 5. Quick System Actions matching query
    for (title, sub, action, keywords) in quick_cmds {
        if title.to_ascii_lowercase().contains(&q_low) || keywords.contains(&q_low) {
            action_items.push((
                700,
                json!({
                    "kind": "action",
                    "section": "actions",
                    "key": format!("action:{action}"),
                    "name": title,
                    "sub": sub,
                    "target": action,
                    "badge": "ACCIÓN",
                    "icon": "",
                }),
            ));
        }
    }

    app_items.sort_by(|a, b| b.0.cmp(&a.0));
    file_items.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, item) in app_items.into_iter().take(6) {
        items.push(item);
    }
    for (_, item) in file_items.into_iter().take(8) {
        items.push(item);
    }
    for (_, item) in action_items.into_iter().take(3) {
        items.push(item);
    }

    json!({ "seq": seq, "q": q, "items": items })
}

fn is_image_ext(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico")
}

fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        _ => "image/jpeg",
    }
}

fn file_thumbnail_or_icon(path: &str, ext: &str) -> String {
    if is_image_ext(ext) {
        if let Ok(meta) = fs::metadata(path)
            && meta.len() > 0
            && meta.len() <= 2_200_000
            && let Ok(bytes) = fs::read(path)
        {
            return format!("data:{};base64,{}", mime_for_ext(ext), base64_encode(&bytes));
        }
    }
    file_icon_data_url(path).unwrap_or_default()
}

fn steam_game_icon_data_url(appid: &str) -> Option<String> {
    let appid = appid.trim();
    if appid.is_empty() {
        return None;
    }
    let cache_roots = [
        PathBuf::from(r"C:\Program Files (x86)\Steam\appcache\librarycache"),
        PathBuf::from(r"C:\Program Files\Steam\appcache\librarycache"),
    ];

    for root in cache_roots {
        if !root.is_dir() {
            continue;
        }
        // 1. Modern Steam folder layout: librarycache/<appid>/
        let sub = root.join(appid);
        if sub.is_dir() {
            // Prefer exact square icon hash jpg (small 1KB-30KB non-header/non-blur) or header.jpg
            let mut candidates: Vec<PathBuf> = Vec::new();
            if let Ok(rd) = fs::read_dir(&sub) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if fname.ends_with(".jpg") || fname.ends_with(".png") {
                        if fname == "header.jpg" {
                            candidates.push(p);
                        } else if !fname.contains("hero") && !fname.contains("blur") && !fname.contains("logo") && !fname.contains("library_600") {
                            // Hash icon like b6e290dd....jpg -> put first!
                            candidates.insert(0, p);
                        }
                    }
                }
            }
            for cand in [sub.join("header.jpg"), sub.join("library_600x900.jpg")] {
                if cand.is_file() {
                    candidates.push(cand);
                }
            }
            for p in candidates {
                if let Ok(bytes) = fs::read(&p)
                    && bytes.len() > 100
                    && bytes.len() <= 600_000
                {
                    let mime = if p.extension().and_then(|s| s.to_str()) == Some("png") {
                        "image/png"
                    } else {
                        "image/jpeg"
                    };
                    return Some(format!("data:{mime};base64,{}", base64_encode(&bytes)));
                }
            }
        }
        // 2. Classic flat layout: <appid>_icon.jpg / <appid>_header.jpg
        for suffix in ["_icon.jpg", "_header.jpg", "_library_600x900.jpg"] {
            let p = root.join(format!("{appid}{suffix}"));
            if p.is_file()
                && let Ok(bytes) = fs::read(&p)
                && bytes.len() > 100
                && bytes.len() <= 600_000
            {
                return Some(format!("data:image/jpeg;base64,{}", base64_encode(&bytes)));
            }
        }
    }
    None
}

// ==================== BACKGROUND WORKERS ====================

fn spawn_live_worker(
    hwnd_raw: usize,
    config: AkitaConfig,
    tx: Sender<BgMsg>,
    shutdown: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut sampler = SystemStatsSampler::new();
        let gsmtc = GsmtcClient::default();
        let mut icon_cache: HashMap<String, String> = HashMap::new();
        let mut last_media_key = String::new();
        let mut thumb_cache: HashMap<String, String> = HashMap::new();
        let mut last_gpu_poll = Instant::now() - Duration::from_secs(10);
        let mut cached_gpu: Option<f32> = None;
        let mut cached_net: (f32, f32) = (0.0, 0.0);
        let mut cached_sys_detail = json!({});
        let mut tick: u64 = 0;

        while !shutdown.load(Ordering::Relaxed) {
            let stats = sampler.sample();
            let ram_pct = if stats.ram_total_gb > 0.0 {
                (stats.ram_used_gb / stats.ram_total_gb) * 100.0
            } else {
                0.0
            };
            if last_gpu_poll.elapsed() >= Duration::from_secs(2) {
                last_gpu_poll = Instant::now();
                let st = home_client::get_stats(&config.home_server);
                let gpu_from_home = st
                    .get("gpu")
                    .and_then(|g| g.get("util").or_else(|| g.get("load")).or_else(|| g.get("usage")))
                    .and_then(Value::as_f64)
                    .map(|v| v as f32);
                if gpu_from_home.is_some() {
                    cached_gpu = gpu_from_home;
                } else if cached_gpu.is_none() {
                    cached_gpu = query_nvidia_util_direct();
                }
                let rx = st.get("down").and_then(Value::as_f64).unwrap_or(0.0) as f32 / 1024.0;
                let tx_net = st.get("up").and_then(Value::as_f64).unwrap_or(0.0) as f32 / 1024.0;
                cached_net = (rx, tx_net);
                if st.is_object() {
                    cached_sys_detail = json!({
                        "cpuName": st.get("cpuName").and_then(Value::as_str).unwrap_or("CPU"),
                        "threads": st.get("threads").and_then(Value::as_u64).unwrap_or(0),
                        "uptime": st.get("uptime").and_then(Value::as_u64).unwrap_or(0),
                        "disks": st.get("disks").cloned().unwrap_or_else(|| json!([])),
                        "gpu": st.get("gpu").cloned().unwrap_or(Value::Null),
                        "iface": st.get("iface").and_then(Value::as_str).unwrap_or("Ethernet"),
                        "ip": st.get("ip").and_then(Value::as_str).unwrap_or(""),
                        "linkMbps": st.get("linkMbps").and_then(Value::as_u64).unwrap_or(0),
                        "top": st.get("top").cloned().unwrap_or_else(|| json!([])),
                    });
                }
            }

            let raw_wins = list_taskbar_windows();
            let apps = group_taskbar_windows(&raw_wins, &mut icon_cache);
            let audio = AudioManager::new().snapshot_filtered(&config.audio.allowed_outputs);
            let media = gsmtc.query_media();
            let lang = query_keyboard_lang();
            let fullscreen = is_foreground_fullscreen(HWND(hwnd_raw as *mut std::ffi::c_void));

            let m_key = if media.title.is_empty() {
                String::new()
            } else {
                format!("{}|{}", media.title, media.artist)
            };

            let media_thumb = if m_key != last_media_key {
                last_media_key.clone_from(&m_key);
                if m_key.is_empty() {
                    Some(String::new())
                } else if let Some(cached) = thumb_cache.get(&m_key) {
                    Some(cached.clone())
                } else {
                    let fetched_gsmtc = gsmtc
                        .query_thumbnail_for(&media.title, &media.artist)
                        .map(|(mime, bytes)| format!("data:{mime};base64,{}", base64_encode(&bytes)))
                        .unwrap_or_default();
                    if !fetched_gsmtc.is_empty() {
                        thumb_cache.insert(m_key, fetched_gsmtc.clone());
                        Some(fetched_gsmtc)
                    } else {
                        // Fetch iTunes artwork asynchronously so live stats/clock NEVER block!
                        let tx_art = tx.clone();
                        let a_artist = media.artist.clone();
                        let a_title = media.title.clone();
                        let a_key = m_key.clone();
                        std::thread::spawn(move || {
                            if let Some(url) = fetch_itunes_artwork_data_url(&a_artist, &a_title) {
                                let _ = tx_art.send(BgMsg::MediaThumb(a_key, url));
                                notify_hwnd(hwnd_raw, WM_APP_BG);
                            }
                        });
                        Some(String::new())
                    }
                }
            } else {
                None
            };

            let media_timeline = if media.title.is_empty() {
                None
            } else {
                gsmtc.query_timeline_for(&media.title, &media.artist)
            };

            let _ = tx.send(BgMsg::Live {
                apps,
                cpu: stats.cpu_percent,
                gpu: cached_gpu.or(stats.gpu_percent),
                ram_used_gb: stats.ram_used_gb,
                ram_total_gb: stats.ram_total_gb,
                ram_pct,
                net_rx: format_rate(cached_net.0),
                net_tx: format_rate(cached_net.1),
                sys_detail: cached_sys_detail.clone(),
                audio,
                media,
                media_thumb,
                media_timeline,
                lang,
                fullscreen,
            });
            notify_hwnd(hwnd_raw, WM_APP_BG);

            tick = tick.wrapping_add(1);
            let sleep_ms = if tick <= 3 { 450 } else { 950 };
            for _ in 0..(sleep_ms / 100) {
                if shutdown.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}

fn spawn_local_ai_worker(
    hwnd_raw: usize,
    local_ai: Arc<Mutex<LocalAiManager>>,
    tx: Sender<BgMsg>,
    shutdown: Arc<AtomicBool>,
) {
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
                if tx.send(BgMsg::LocalAi(status)).is_err() {
                    break;
                }
                notify_hwnd(hwnd_raw, WM_APP_BG);
            }

            let sleep_ticks = if is_active { 15 } else { 20 };
            for _ in 0..sleep_ticks {
                if shutdown.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}

fn spawn_extras_worker(
    hwnd_raw: usize,
    config: AkitaConfig,
    tx: Sender<BgMsg>,
    shutdown: Arc<AtomicBool>,
    quota_trigger: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let mut last_quota = Instant::now() - Duration::from_secs(300);
        let mut last_weather = Instant::now() - Duration::from_secs(3600);
        let mut last_gemini: Option<ProviderQuota> = None;
        let mut last_opencode: Option<ProviderQuota> = None;
        let mut last_codex: Option<ProviderQuota> = None;

        while !shutdown.load(Ordering::Relaxed) {
            let forced = quota_trigger.swap(false, Ordering::Relaxed);
            if forced || last_quota.elapsed() >= Duration::from_secs(60) {
                last_quota = Instant::now();
                let q = fetch_antigravity_quota();
                if !q.windows.is_empty() {
                    last_gemini = Some(q);
                }
                if let Some(q) = fetch_opencode_go_quota() {
                    last_opencode = Some(q);
                }
                if let Some(q) = fetch_codex_quota() {
                    last_codex = Some(q);
                }
            }

            let weather_update = if last_weather.elapsed() >= Duration::from_secs(1200) {
                last_weather = Instant::now();
                fetch_live_weather()
            } else {
                None
            };

            let mouse_battery = read_razer_mouse_battery().map(|m| (m.level, m.charging));
            let reminders_src = home_client::RemindersSource::from_config(&config);
            let todos = home_client::get_todos(&reminders_src);

            let _ = tx.send(BgMsg::Extras {
                gemini: last_gemini.clone(),
                opencode: last_opencode.clone(),
                codex: last_codex.clone(),
                mouse_battery,
                todos,
                weather: weather_update,
            });
            notify_hwnd(hwnd_raw, WM_APP_BG);

            for _ in 0..80 {
                if shutdown.load(Ordering::Relaxed) || quota_trigger.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}

// ==================== DATA HELPERS ====================

fn serialize_quota_windows(q: Option<&ProviderQuota>) -> Vec<Value> {
    let Some(q) = q else { return Vec::new(); };
    q.windows
        .iter()
        .map(|w| {
            let used = w.used_percent.clamp(0.0, 100.0).round() as u8;
            json!({
                "label": w.label,
                "used": used,
                "remaining": 100u8.saturating_sub(used),
                "reset": w.resets_at,
            })
        })
        .collect()
}

fn find_quota_used(q: &ProviderQuota, needle: &str) -> Option<u8> {
    let n = needle.to_ascii_lowercase();
    q.windows
        .iter()
        .find(|w| w.label.to_ascii_lowercase().contains(&n))
        .map(|w| w.used_percent.clamp(0.0, 100.0).round() as u8)
}

fn window_hicon_data_url(hwnd_raw: isize) -> Option<String> {
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    if hwnd.0.is_null() {
        return None;
    }
    unsafe {
        let mut hicon_raw = 0usize;
        for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
            let mut res = 0usize;
            if SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(kind as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                120,
                Some(&raw mut res),
            )
            .0 != 0
                && res != 0
            {
                hicon_raw = res;
                break;
            }
        }
        if hicon_raw == 0 {
            let big = GetClassLongPtrW(hwnd, GCLP_HICON);
            let sm = GetClassLongPtrW(hwnd, GCLP_HICONSM);
            hicon_raw = if big != 0 { big } else { sm };
        }
        if hicon_raw != 0 {
            return hicon_to_png_data_url(HICON(hicon_raw as *mut std::ffi::c_void));
        }
    }
    None
}

fn group_taskbar_windows(
    wins: &[akita_win32::TaskbarWindow],
    icon_cache: &mut HashMap<String, String>,
) -> Vec<Value> {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, (&akita_win32::TaskbarWindow, usize, bool)> = HashMap::new();

    for w in wins {
        let key = if !w.exe_name.is_empty() {
            w.exe_name.to_ascii_lowercase()
        } else {
            format!("hwnd:{}", w.hwnd)
        };
        if let Some(entry) = map.get_mut(&key) {
            entry.1 += 1;
            if w.is_foreground {
                entry.0 = w;
                entry.2 = true;
            } else if entry.0.is_minimized && !w.is_minimized {
                entry.0 = w;
            }
        } else {
            order.push(key.clone());
            map.insert(key, (w, 1, w.is_foreground));
        }
    }

    let mut out = Vec::with_capacity(order.len());
    for key in order {
        let Some((w, count, active)) = map.get(&key) else {
            continue;
        };
        // NEVER cache None! Try cached -> file_icon_data_url -> live window HICON fallback.
        let icon = if let Some(hit) = icon_cache.get(&key) {
            hit.clone()
        } else {
            let extracted = if !w.exe_path.is_empty() {
                file_icon_data_url(&w.exe_path)
            } else {
                None
            }
            .or_else(|| window_hicon_data_url(w.hwnd));
            if let Some(url) = extracted {
                icon_cache.insert(key.clone(), url.clone());
                url
            } else {
                String::new()
            }
        };
        out.push(json!({
            "key": key,
            "hwnd": w.hwnd,
            "pid": w.pid,
            "title": w.title,
            "exe": w.exe_name,
            "path": w.exe_path,
            "active": *active,
            "minimized": w.is_minimized,
            "count": *count,
            "icon": icon,
        }));
    }
    out
}

fn collect_audio_detail(mgr: &AudioManager, allowed: &[String]) -> Value {
    let snap = mgr.snapshot_filtered(allowed);
    let sessions = mgr.list_audio_sessions().unwrap_or_default();
    let sess_json: Vec<Value> = sessions
        .into_iter()
        .map(|s| {
            let icon = exe_path_for_pid(s.pid)
                .and_then(|p| file_icon_data_url(&p))
                .unwrap_or_default();
            json!({
                "pid": s.pid,
                "name": s.app_name,
                "volume": s.volume_percent,
                "muted": s.is_muted,
                "icon": icon,
            })
        })
        .collect();

    json!({
        "volume": snap.master_volume_percent,
        "muted": snap.master_muted,
        "device": snap.active_device_name,
        "devices": snap.devices.into_iter().map(|d| json!({
            "id": d.id,
            "name": d.name,
            "active": d.is_default,
        })).collect::<Vec<Value>>(),
        "sessions": sess_json,
    })
}

fn fetch_live_weather() -> Option<Value> {
    let ps = r#"$ErrorActionPreference='SilentlyContinue'
$geo = Invoke-RestMethod -Uri 'http://ip-api.com/json/?fields=status,city,lat,lon' -TimeoutSec 4
if (-not $geo -or $geo.status -ne 'success') { exit 1 }
$lat = [string]$geo.lat -replace ',','.'
$lon = [string]$geo.lon -replace ',','.'
$url = "https://api.open-meteo.com/v1/forecast?latitude=$lat&longitude=$lon&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1"
$w = Invoke-RestMethod -Uri $url -TimeoutSec 4
if (-not $w -or -not $w.current) { exit 1 }
[pscustomobject]@{
  city = $geo.city
  temp = [math]::Round($w.current.temperature_2m)
  feels = [math]::Round($w.current.apparent_temperature)
  humidity = [math]::Round($w.current.relative_humidity_2m)
  wind = [math]::Round($w.current.wind_speed_10m)
  code = [int]$w.current.weather_code
  isDay = ([int]$w.current.is_day -eq 1)
  high = [math]::Round($w.daily.temperature_2m_max[0])
  low = [math]::Round($w.daily.temperature_2m_min[0])
} | ConvertTo-Json -Compress"#;
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let txt = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if txt.starts_with('{') {
        serde_json::from_str::<Value>(&txt).ok()
    } else {
        None
    }
}

fn query_nvidia_util_direct() -> Option<f32> {
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .parse::<f32>()
        .ok()
}

fn format_rate(kb_s: f32) -> String {
    if kb_s >= 1024.0 {
        format!("{:.1} MB/s", kb_s / 1024.0)
    } else if kb_s >= 10.0 {
        format!("{:.0} KB/s", kb_s)
    } else {
        format!("{:.1} KB/s", kb_s.max(0.0))
    }
}

fn fetch_itunes_artwork_data_url(artist: &str, title: &str) -> Option<String> {
    let q = format!("{} {}", artist.trim(), title.trim());
    let q = q.trim();
    if q.len() < 3 {
        return None;
    }
    let clean_q: String = q
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .take(80)
        .collect();
    let artist_low = artist.trim().to_ascii_lowercase();
    let ps_script = format!(
        "$ErrorActionPreference='SilentlyContinue'; \
         $u='https://itunes.apple.com/search?media=music&limit=5&term=' + [uri]::EscapeDataString('{clean_q}'); \
         $r=Invoke-RestMethod -Uri $u -TimeoutSec 3; \
         $al='{artist_low}'; \
         $hit=$null; \
         if($r.results){{ \
           if($al.Length -ge 2){{ $hit=$r.results | Where-Object {{ $_.artistName -and $_.artistName.ToLower().Contains($al) }} | Select-Object -First 1 }} \
           if(-not $hit){{ $hit=$r.results[0] }} \
         }} \
         if($hit -and $hit.artworkUrl100){{ \
           $img=$hit.artworkUrl100 -replace '100x100','300x300'; \
           $bytes=(Invoke-WebRequest -Uri $img -UseBasicParsing -TimeoutSec 3).Content; \
           [Convert]::ToBase64String($bytes) \
         }}"
    );
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let b64 = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if b64.len() > 200 {
        Some(format!("data:image/jpeg;base64,{b64}"))
    } else {
        None
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

// ==================== PREFS ====================

fn prefs_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("mado").join("smooth_prefs.json")
}

fn load_prefs() -> SmoothPrefs {
    fs::read_to_string(prefs_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_prefs(prefs: &SmoothPrefs) {
    let path = prefs_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(prefs) {
        let _ = fs::write(path, json);
    }
}

// ==================== WIN32 HELPERS ====================

fn register_hk(reg: &mut GlobalHotkeyRegistry, id: i32, raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Ok(spec) = HotkeySpec::parse(trimmed) {
        return reg.register(id, spec).is_ok();
    }
    false
}

fn notify_hwnd(hwnd_raw: usize, msg: u32) {
    let target = HWND(hwnd_raw as *mut std::ffi::c_void);
    unsafe {
        let _ = PostMessageW(target, msg, WPARAM(0), LPARAM(0));
    }
}

unsafe extern "system" fn win_key_ll_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && !GAMING_MODE_ACTIVE.load(Ordering::Relaxed) {
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let vk = kb.vkCode;
        let is_win = vk == u32::from(VK_LWIN.0) || vk == u32::from(VK_RWIN.0);
        let msg = wparam.0 as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        // Ignore our own injected dummy mask key (0xE8)
        let is_injected = (kb.flags.0 & 0x10) != 0;

        if !is_injected {
            if is_win {
                if is_down {
                    if !WIN_KEY_DOWN.swap(true, Ordering::Relaxed) {
                        WIN_COMBO_USED.store(false, Ordering::Relaxed);
                    }
                } else if is_up {
                    let was_down = WIN_KEY_DOWN.swap(false, Ordering::Relaxed);
                    let combo = WIN_COMBO_USED.swap(false, Ordering::Relaxed);
                    if was_down && !combo {
                        // Suppress Windows Start Menu cleanly via unassigned mask VK (0xE8)
                        // while letting Win keyup complete naturally (zero stuck Win key!).
                        unsafe {
                            keybd_event(0xE8, 0, KEYBD_EVENT_FLAGS(0), 0);
                            keybd_event(0xE8, 0, KEYEVENTF_KEYUP, 0);
                        }
                        let target = WIN_HOOK_TARGET_HWND.load(Ordering::Relaxed);
                        if target != 0 {
                            notify_hwnd(target, WM_APP_WIN_TAP);
                        }
                    }
                }
            } else if is_down && WIN_KEY_DOWN.load(Ordering::Relaxed) {
                WIN_COMBO_USED.store(true, Ordering::Relaxed);
            }
        }
    }
    unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) }
}

fn send_win_x_key() {
    unsafe {
        keybd_event(VK_LWIN.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(b'X', 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(b'X', 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_LWIN.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

fn shell_open(target: &str) {
    let wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn is_mouse_down() -> bool {
    unsafe {
        (GetAsyncKeyState(i32::from(VK_LBUTTON.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_RBUTTON.0)) as u16 & 0x8000) != 0
    }
}

fn drain_async_keys() {
    unsafe {
        for vk in [0x08..=0x09, 0x0D..=0x0D, 0x1B..=0x1B, 0x20..=0x20, 0x30..=0x5A, 0x60..=0x6F] {
            for k in vk {
                let _ = GetAsyncKeyState(k);
            }
        }
    }
}

fn any_typing_key_pressed() -> bool {
    unsafe {
        let mod_held = (GetAsyncKeyState(i32::from(VK_LWIN.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_RWIN.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_CONTROL.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_MENU.0)) as u16 & 0x8000) != 0;
        if mod_held {
            drain_async_keys();
            return false;
        }
        for vk in [0x08..=0x09, 0x0D..=0x0D, 0x1B..=0x1B, 0x20..=0x20, 0x30..=0x5A] {
            for k in vk {
                if (GetAsyncKeyState(k) & 1) != 0 {
                    return true;
                }
            }
        }
        false
    }
}

fn is_taskbar_left_aligned() -> bool {
    unsafe {
        let mut val: u32 = 1;
        let mut sz: u32 = 4;
        let ok = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"),
            w!("TaskbarAl"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut val).cast()),
            Some(&raw mut sz),
        );
        ok.is_ok() && val == 0
    }
}

fn exe_path_for_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &raw mut len).is_ok();
        let _ = CloseHandle(h);
        if ok && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }
}

fn query_keyboard_lang() -> String {
    unsafe {
        let fg = GetForegroundWindow();
        let tid = if fg.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, None)
        };
        let hkl = GetKeyboardLayout(tid);
        let lang_id = (hkl.0 as usize) & 0x03FF;
        match lang_id {
            0x0A => "ES",
            0x09 => "EN",
            0x0C => "FR",
            0x07 => "DE",
            0x10 => "IT",
            0x16 => "PT",
            0x11 => "JA",
            0x04 => "ZH",
            _ => "ES",
        }
        .to_owned()
    }
}

fn primary_monitor_rect() -> (i32, i32, i32, i32) {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &raw mut info).as_bool() {
            let r = info.rcMonitor;
            return (r.left, r.top, r.right - r.left, r.bottom - r.top);
        }
        (0, 0, 1920, 1080)
    }
}

fn primary_monitor_dpi_scale() -> f32 {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut dx = 96u32;
        let mut dy = 96u32;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &raw mut dx, &raw mut dy).is_ok() && dx >= 96 {
            return dx as f32 / 96.0;
        }
        1.0
    }
}

fn create_overlay_window(rect: (i32, i32, i32, i32)) -> Result<HWND, String> {
    static REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();
    let class_name = w!("MadoSmoothOverlayV2");
    let hinst: HINSTANCE = unsafe {
        GetModuleHandleW(PCWSTR::null())
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?
            .into()
    };

    REGISTERED
        .get_or_init(|| unsafe {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst,
                hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
                lpszClassName: class_name,
                ..Default::default()
            };
            if RegisterClassExW(&raw const wc) == 0 {
                return Err("RegisterClassExW(MadoSmoothOverlayV2) failed".to_owned());
            }
            Ok(())
        })
        .clone()?;

    let ex_style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let style = WS_POPUP | WS_VISIBLE;

    unsafe {
        CreateWindowExW(
            ex_style,
            class_name,
            w!("Mado Smooth"),
            style,
            rect.0,
            rect.1,
            rect.2,
            rect.3,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .map_err(|e| format!("CreateWindowExW(Smooth) failed: {e}"))
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        return LRESULT(1);
    }
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SmoothShell };
    if !ptr.is_null() {
        let shell = unsafe { &mut *ptr };
        match msg {
            WM_APP_BG => {
                shell.drain_bg();
                return LRESULT(0);
            }
            WM_APP_IPC => {
                shell.drain_ipc();
                return LRESULT(0);
            }
            WM_APP_TRAY_UPD => {
                shell.refresh_tray_snapshot();
                shell.push_full_state();
                return LRESULT(0);
            }
            WM_APP_TRAY => {
                let event = (lparam.0 as u32) & 0xFFFF;
                if event == WM_LBUTTONUP || event == WM_RBUTTONUP || event == WM_LBUTTONDBLCLK {
                    shell.show_tray_menu();
                }
                return LRESULT(0);
            }
            m if shell.taskbar_created_msg != 0 && m == shell.taskbar_created_msg => {
                shell.ensure_tray_icon();
                return LRESULT(0);
            }
            WM_APP_WIN_TAP => {
                if shell.is_fullscreen {
                    shell.is_fullscreen = false;
                    unsafe {
                        let _ = ShowWindow(shell.hwnd, SW_SHOWNOACTIVATE);
                    }
                }
                shell.emit_js("toggleHubTab", &json!({ "tab": "resumen", "focusTodo": true }));
                return LRESULT(0);
            }
            WM_HOTKEY => {
                shell.handle_hotkey(wparam.0 as i32);
                return LRESULT(0);
            }
            WM_TIMER => {
                if wparam.0 == TIMER_WIN_ANCHOR {
                    shell.on_win_anchor_tick();
                } else if wparam.0 == TIMER_OUTSIDE {
                    shell.on_outside_check();
                }
                return LRESULT(0);
            }
            WM_DISPLAYCHANGE => {
                let mon = primary_monitor_rect();
                shell.monitor_rect = mon;
                let dpi = unsafe { GetDpiForWindow(hwnd) };
                if dpi >= 96 {
                    shell.dpi_scale = dpi as f32 / 96.0;
                }
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        HWND::default(),
                        mon.0,
                        mon.1,
                        mon.2,
                        mon.3,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                let _ = shell.webview.set_bounds(Rect {
                    position: Position::Physical(PhysicalPosition::new(0, 0)),
                    size: Size::Physical(PhysicalSize::new(mon.2.max(1) as u32, mon.3.max(1) as u32)),
                });
                return LRESULT(0);
            }
            WM_CLOSE | WM_DESTROY => {
                unsafe { PostQuitMessage(0); }
                return LRESULT(0);
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
