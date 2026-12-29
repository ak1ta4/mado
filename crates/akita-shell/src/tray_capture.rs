//! Native Win32 System Tray interceptor (`Shell_TrayWnd` proxy technique used by YASB / Zebar / akita-notch).
//!
//! Creates a hidden zero-size `Shell_TrayWnd` window on a dedicated thread, intercepts
//! `WM_COPYDATA` `Shell_NotifyIcon` messages, records each icon (PNG, tooltip, exe, stable pin ID),
//! and forwards every message to Explorer's real `Shell_TrayWnd`.

use std::collections::HashMap;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Value, json};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_LWIN, VK_RWIN, keybd_event,
};
use windows::Win32::UI::Shell::{ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, FindWindowExW, GW_HWNDPREV, GWL_EXSTYLE, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, HICON, HWND_BROADCAST, HWND_MESSAGE, HWND_TOPMOST,
    IsWindow, IsWindowVisible, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SendMessageTimeoutW, SendNotifyMessageW, SetForegroundWindow, SetTimer, SetWindowPos,
    TranslateMessage, WM_COMMAND, WM_COPYDATA, WM_DESTROY, WM_DISPLAYCHANGE, WM_SETTINGCHANGE,
    WM_SYSCOMMAND, WM_TIMER, WNDCLASSEXW, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{GUID, PWSTR, w};

use akita_win32::hicon_to_premultiplied_bgra;
use crate::icon_extract::{file_icon_data_url, hicon_to_png_data_url};

#[repr(C)]
#[derive(Clone, Copy)]
struct NotifyIconData32 {
    cb_size: u32,
    hwnd: u32,
    uid: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: u32,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: GUID,
    h_balloon_icon: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TrayData {
    magic: i32,
    msg: u32,
    nid: NotifyIconData32,
}

#[derive(Clone)]
struct CapturedIcon {
    hwnd: u32,
    uid: u32,
    cb: u32,
    version: u32,
    tip: String,
    png: String,
    bgra: Option<(u32, u32, Vec<u8>)>,
    exe: String,
    pin: String,
    hidden: bool,
    guid: GUID,
}

struct SharedTray {
    icons: Mutex<HashMap<String, CapturedIcon>>,
    png_cache: Mutex<HashMap<u32, String>>,
    bgra_cache: Mutex<HashMap<u32, (u32, u32, Vec<u8>)>>,
    dirty: AtomicBool,
    notify_hwnd: AtomicIsize,
    notify_msg: u32,
    proxy_hwnd: AtomicIsize,
    real_tray: AtomicIsize,
    last_real: AtomicIsize,
    taskbar_created_msg: AtomicU32,
    win_key_grace_ticks: AtomicU32,
    ticks: Mutex<(u32, i32)>,
}

static SHARED: OnceLock<Arc<SharedTray>> = OnceLock::new();

fn shared() -> Option<&'static Arc<SharedTray>> {
    SHARED.get()
}

fn u32_to_hwnd(v: u32) -> HWND {
    HWND((v.cast_signed() as isize) as *mut std::ffi::c_void)
}

fn u32_to_hicon(v: u32) -> HICON {
    HICON((v.cast_signed() as isize) as *mut std::ffi::c_void)
}

fn utf16_slice_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}

fn format_guid(g: GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7],
    )
}

fn is_empty_guid(g: GUID) -> bool {
    g.data1 == 0 && g.data2 == 0 && g.data3 == 0 && g.data4 == [0; 8]
}

fn process_info_for_hwnd(hwnd: HWND) -> (String, String) {
    let mut pid = 0u32;
    // SAFETY: `GetWindowThreadProcessId` writes the process ID into `pid`.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
    }
    if pid == 0 {
        return (String::new(), String::new());
    }
    // SAFETY: Opens process with limited query rights and closes the handle before returning.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (String::new(), String::new());
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &raw mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return (String::new(), String::new());
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = std::path::Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        (stem, full)
    }
}

fn process_name_for_hwnd(hwnd: HWND) -> String {
    process_info_for_hwnd(hwnd).0
}

fn window_text_for_hwnd(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is a valid mutable UTF-16 buffer for `GetWindowTextW`.
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
        .trim()
        .to_owned()
}

/// Raw tray item with premultiplied BGRA pixels for native Direct2D rendering.
#[derive(Clone)]
pub struct TrayRawItem {
    pub key: String,
    pub tip: String,
    pub exe: String,
    pub bgra: Option<(u32, u32, Vec<u8>)>,
}

pub struct TrayCaptureGuard {
    handle: Option<std::thread::JoinHandle<()>>,
}

impl TrayCaptureGuard {
    pub fn start(notify_hwnd: HWND, notify_msg: u32) -> Self {
        let state = SHARED.get_or_init(|| {
            Arc::new(SharedTray {
                icons: Mutex::new(HashMap::new()),
                png_cache: Mutex::new(HashMap::new()),
            bgra_cache: Mutex::new(HashMap::new()),
                dirty: AtomicBool::new(false),
                notify_hwnd: AtomicIsize::new(notify_hwnd.0 as isize),
                notify_msg,
                proxy_hwnd: AtomicIsize::new(0),
                real_tray: AtomicIsize::new(0),
                last_real: AtomicIsize::new(0),
                taskbar_created_msg: AtomicU32::new(0),
                win_key_grace_ticks: AtomicU32::new(0),
                ticks: Mutex::new((0, -1)),
            })
        });
        state
            .notify_hwnd
            .store(notify_hwnd.0 as isize, Ordering::Relaxed);

        let handle = std::thread::spawn(move || {
            run_tray_proxy_loop();
        });
        Self {
            handle: Some(handle),
        }
    }

    #[allow(clippy::unused_self)]
    pub fn rescan(&self) {
        trigger_rescan();
    }

    #[allow(clippy::unused_self)]
    pub fn take_snapshot_if_dirty(&self) -> Option<Value> {
        let st = shared()?;
        if !st.dirty.swap(false, Ordering::AcqRel) {
            return None;
        }
        Some(snapshot_json())
    }

    #[allow(clippy::unused_self)]
    pub fn snapshot(&self) -> Value {
        snapshot_json()
    }

    #[allow(clippy::unused_self)]
    pub fn snapshot_raw(&self) -> Vec<TrayRawItem> {
        snapshot_raw_items()
    }

    #[allow(clippy::unused_self)]
    pub fn click(&self, key: &str, button: &str) {
        click_tray_icon(key, button);
    }
}

impl Drop for TrayCaptureGuard {
    fn drop(&mut self) {
        if let Some(st) = shared() {
            let raw = st.proxy_hwnd.swap(0, Ordering::AcqRel);
            if raw != 0 {
                let h = HWND(raw as *mut std::ffi::c_void);
                // SAFETY: Posts `WM_DESTROY` / closes our proxy window cleanly on shutdown.
                unsafe {
                    let _ = PostMessageW(h, WM_DESTROY, WPARAM(0), LPARAM(0));
                }
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn find_real_tray(proxy: HWND) -> HWND {
    let mut h = HWND::default();
    loop {
        // SAFETY: Enumerates top-level `Shell_TrayWnd` windows to locate Explorer's taskbar.
        let next = unsafe { FindWindowExW(None, h, w!("Shell_TrayWnd"), None) };
        match next {
            Ok(found) if !found.is_invalid() => {
                if found != proxy {
                    return found;
                }
                h = found;
            }
            _ => return HWND::default(),
        }
    }
}

fn class_name_for_hwnd(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is a valid mutable UTF-16 buffer for `GetClassNameW`.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn is_windows_shell_overlay_window(hwnd: HWND, real: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    if hwnd == real {
        return true;
    }
    let class = class_name_for_hwnd(hwnd);
    if class == "Shell_TrayWnd"
        || class == "Shell_SecondaryTrayWnd"
        || class == "NotifyIconOverflowWindow"
        || class == "TopLevelWindowForOverflowXamlIsland"
        || class == "TaskListThumbnailWnd"
        || class == "XamlExplorerHostIslandWindow"
    {
        return true;
    }
    let stem = process_name_for_hwnd(hwnd);
    stem.eq_ignore_ascii_case("StartMenuExperienceHost")
        || stem.eq_ignore_ascii_case("SearchHost")
        || stem.eq_ignore_ascii_case("SearchApp")
        || stem.eq_ignore_ascii_case("ShellExperienceHost")
        || stem.eq_ignore_ascii_case("TextInputHost")
        || stem.eq_ignore_ascii_case("ShellHost")
}

fn is_windows_shell_overlay_foreground(real: HWND) -> bool {
    // SAFETY: Queries the current foreground window.
    let fg = unsafe { GetForegroundWindow() };
    is_windows_shell_overlay_window(fg, real)
}

fn is_taskbar_autohide() -> bool {
    let mut abd = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    // SAFETY: `abd` has `cbSize` set; `ABM_GETSTATE` returns the taskbar state bitmask.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &raw mut abd) };
    (state & (ABS_AUTOHIDE as usize)) != 0
}

fn taskbar_monitor_rect(taskbar: HWND, is_primary: bool) -> Option<RECT> {
    // SAFETY: Resolves the monitor that actually owns `taskbar`. When an auto-hidden
    // bottom taskbar tucks off-screen on a multi-monitor setup with another monitor
    // directly below it, most of `taskbar`'s rect overhangs into the lower monitor so
    // `MonitorFromWindow` picks the wrong monitor. Probing the on-screen 2px sliver edge
    // (top edge for bottom taskbar, then other edges) stays on the true owning monitor.
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(taskbar, &raw mut rect).is_ok() {
            let cx = rect.left + (rect.right - rect.left) / 2;
            let cy = rect.top + (rect.bottom - rect.top) / 2;
            let probes = [
                POINT { x: cx, y: rect.top },
                POINT {
                    x: cx,
                    y: rect.bottom - 1,
                },
                POINT { x: rect.left, y: cy },
                POINT {
                    x: rect.right - 1,
                    y: cy,
                },
            ];
            for pt in probes {
                let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONULL);
                if !mon.is_invalid() {
                    let mut info = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(mon, &raw mut info).as_bool() {
                        return Some(info.rcMonitor);
                    }
                }
            }
        }

        let mon = if is_primary {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        } else {
            MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST)
        };
        if mon.is_invalid() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &raw mut info).as_bool() {
            Some(info.rcMonitor)
        } else {
            None
        }
    }
}

fn is_rect_unhidden_on_monitor(rect: RECT, mon: RECT) -> bool {
    let vis_w = (rect.right.min(mon.right) - rect.left.max(mon.left)).max(0);
    let vis_h = (rect.bottom.min(mon.bottom) - rect.top.max(mon.top)).max(0);
    // When auto-hidden, the taskbar tucks off-screen leaving a <= 2px sliver;
    // when slid up via Win key or hover, its visible overlap is >= 16px on both axes.
    vis_w >= 16 && vis_h >= 16
}

fn is_point_near_taskbar_edge(pt: POINT, rect: RECT, mon: RECT) -> bool {
    const EDGE_MARGIN: i32 = 6;
    if pt.x < mon.left || pt.x >= mon.right || pt.y < mon.top || pt.y >= mon.bottom {
        return false;
    }
    let horizontal = (rect.right - rect.left) >= (rect.bottom - rect.top);
    if horizontal {
        let near_bottom = rect.bottom >= mon.bottom - 2;
        if near_bottom {
            pt.y >= mon.bottom - EDGE_MARGIN
        } else {
            pt.y < mon.top + EDGE_MARGIN
        }
    } else {
        let near_right = rect.right >= mon.right - 2;
        if near_right {
            pt.x >= mon.right - EDGE_MARGIN
        } else {
            pt.x < mon.left + EDGE_MARGIN
        }
    }
}

fn is_taskbar_unhidden(taskbar: HWND, is_primary: bool) -> bool {
    // SAFETY: Inspects taskbar visibility and on-monitor bounding rectangle.
    unsafe {
        if !IsWindowVisible(taskbar).as_bool() {
            return false;
        }
        let mut rect = RECT::default();
        if GetWindowRect(taskbar, &raw mut rect).is_err() {
            return false;
        }
        let Some(mon) = taskbar_monitor_rect(taskbar, is_primary) else {
            return false;
        };
        is_rect_unhidden_on_monitor(rect, mon)
    }
}

fn is_cursor_near_taskbar_edge(taskbar: HWND, is_primary: bool) -> bool {
    // SAFETY: Compares current cursor position against the taskbar's edge on its monitor.
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&raw mut pt).is_err() {
            return false;
        }
        let mut rect = RECT::default();
        if GetWindowRect(taskbar, &raw mut rect).is_err() {
            return false;
        }
        let Some(mon) = taskbar_monitor_rect(taskbar, is_primary) else {
            return false;
        };
        is_point_near_taskbar_edge(pt, rect, mon)
    }
}

fn is_window_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: `cloaked` is a valid out-pointer of size `size_of::<u32>()`.
    let res = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    res.is_ok() && cloaked != 0
}

fn has_blocking_app_above(real: HWND, proxy: HWND, notify_hwnd: HWND) -> bool {
    // SAFETY: Walks Z-order predecessors above `real` to see if any visible application
    // window overlaps the taskbar and is currently covering it.
    unsafe {
        let mut real_rect = RECT::default();
        if GetWindowRect(real, &raw mut real_rect).is_err() {
            return false;
        }
        let mut cur = real;
        for _ in 0..64 {
            let Ok(prev) = GetWindow(cur, GW_HWNDPREV) else {
                break;
            };
            if prev.is_invalid() || prev == cur {
                break;
            }
            cur = prev;
            if cur == proxy || cur == notify_hwnd {
                continue;
            }
            if !IsWindowVisible(cur).as_bool() || is_window_cloaked(cur) {
                continue;
            }
            let mut wr = RECT::default();
            if GetWindowRect(cur, &raw mut wr).is_err() {
                continue;
            }
            if wr.right - wr.left <= 2 || wr.bottom - wr.top <= 2 {
                continue;
            }
            let overlaps = wr.left < real_rect.right
                && wr.right > real_rect.left
                && wr.top < real_rect.bottom
                && wr.bottom > real_rect.top;
            if !overlaps {
                continue;
            }
            if is_windows_shell_overlay_window(cur, real) {
                continue;
            }
            return true;
        }
        false
    }
}

fn raise_secondary_taskbars(
    proxy: HWND,
    notify_hwnd: HWND,
    autohide: bool,
    fg_fullscreen: bool,
    global_active: bool,
) {
    let mut h = HWND::default();
    loop {
        // SAFETY: Enumerates secondary monitor taskbars (`Shell_SecondaryTrayWnd`).
        let next = unsafe { FindWindowExW(None, h, w!("Shell_SecondaryTrayWnd"), None) };
        match next {
            Ok(found) if !found.is_invalid() => {
                // SAFETY: Inspects secondary taskbar TOPMOST style and raises it if needed.
                unsafe {
                    let ex_style = GetWindowLongW(found, GWL_EXSTYLE).cast_unsigned();
                    let lost_topmost = !fg_fullscreen && (ex_style & WS_EX_TOPMOST.0) == 0;
                    let active = global_active
                        || (autohide
                            && (is_taskbar_unhidden(found, false)
                                || (!fg_fullscreen && is_cursor_near_taskbar_edge(found, false))));
                    let covered = active && has_blocking_app_above(found, proxy, notify_hwnd);
                    if lost_topmost || covered {
                        let _ = SetWindowPos(
                            found,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                        );
                    }
                }
                h = found;
            }
            _ => break,
        }
    }
}

fn ensure_tray_zorder(proxy: HWND, real: HWND) {
    let notify_hwnd = shared().map_or_default(|st| {
        HWND(st.notify_hwnd.load(Ordering::Relaxed) as *mut std::ffi::c_void)
    });

    // Track Windows key presses so Explorer's auto-hidden taskbar is raised
    // immediately as it begins sliding up, before any app can cover it.
    // SAFETY: `GetAsyncKeyState` has no preconditions.
    let win_key_down = unsafe {
        ((GetAsyncKeyState(i32::from(VK_LWIN.0)) as u16) & 0x8000) != 0
            || ((GetAsyncKeyState(i32::from(VK_RWIN.0)) as u16) & 0x8000) != 0
    };
    let win_key_grace = if let Some(st) = shared() {
        if win_key_down {
            // 16 ticks * 50ms = 800ms grace window while Start Menu & taskbar animate in.
            st.win_key_grace_ticks.store(16, Ordering::Relaxed);
            true
        } else {
            let prev = st.win_key_grace_ticks.load(Ordering::Relaxed);
            if prev > 0 {
                st.win_key_grace_ticks.store(prev - 1, Ordering::Relaxed);
                true
            } else {
                false
            }
        }
    } else {
        win_key_down
    };

    // SAFETY: Only calls `SetWindowPos` when Explorer's taskbar actually lost TOPMOST
    // (outside genuine fullscreen games) or is being covered by an application window
    // while unhidden, cursor-hovered at the taskbar edge, or Start Menu / Search is open.
    unsafe {
        let fg_fullscreen = akita_win32::is_foreground_fullscreen(notify_hwnd);
        let autohide = is_taskbar_autohide();
        let shell_overlay_active = is_windows_shell_overlay_foreground(real);
        let global_active = shell_overlay_active || win_key_grace;
        let real_valid = !real.is_invalid() && IsWindow(real).as_bool();
        if real_valid {
            let ex_style = GetWindowLongW(real, GWL_EXSTYLE).cast_unsigned();
            let lost_topmost = !fg_fullscreen && (ex_style & WS_EX_TOPMOST.0) == 0;
            let autohide_shown = autohide && is_taskbar_unhidden(real, true);
            let cursor_near_edge =
                autohide && !fg_fullscreen && is_cursor_near_taskbar_edge(real, true);
            let taskbar_active = global_active || autohide_shown || cursor_near_edge;
            let covered_by_app =
                taskbar_active && has_blocking_app_above(real, proxy, notify_hwnd);

            if lost_topmost || covered_by_app || win_key_down {
                let _ = SetWindowPos(
                    real,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                );
            }
        }

        raise_secondary_taskbars(proxy, notify_hwnd, autohide, fg_fullscreen, global_active);

        let first = FindWindowExW(None, None, w!("Shell_TrayWnd"), None).unwrap_or_default();
        if first != proxy {
            let _ = SetWindowPos(
                proxy,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
            );
        }
    }
}

fn keep_on_top(proxy: HWND) {
    let real = shared()
        .map_or_default(|st| HWND(st.real_tray.load(Ordering::Acquire) as *mut std::ffi::c_void));
    ensure_tray_zorder(proxy, real);
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TbButton64 {
    i_bitmap: i32,
    id_command: i32,
    fs_state: u8,
    fs_style: u8,
    b_reserved: [u8; 6],
    dw_data: usize,
    i_string: isize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ExplorerTrayData64 {
    hwnd: usize,
    uid: u32,
    callback_msg: u32,
    reserved: [u32; 2],
    h_icon: usize,
}

fn find_explorer_notification_toolbars(real_tray: HWND) -> Vec<HWND> {
    let mut toolbars = Vec::new();
    // SAFETY: Enumerates standard Explorer notification `ToolbarWindow32` child windows.
    unsafe {
        if !real_tray.is_invalid()
            && let Ok(notify) = FindWindowExW(real_tray, None, w!("TrayNotifyWnd"), None)
            && !notify.is_invalid()
        {
            if let Ok(pager) = FindWindowExW(notify, None, w!("SysPager"), None)
                && !pager.is_invalid()
                && let Ok(tb) = FindWindowExW(pager, None, w!("ToolbarWindow32"), None)
                && !tb.is_invalid()
            {
                toolbars.push(tb);
            }
            if let Ok(tb) = FindWindowExW(notify, None, w!("ToolbarWindow32"), None)
                && !tb.is_invalid()
                && !toolbars.contains(&tb)
            {
                toolbars.push(tb);
            }
        }
        if let Ok(overflow) = FindWindowExW(None, None, w!("NotifyIconOverflowWindow"), None)
            && !overflow.is_invalid()
            && let Ok(tb) = FindWindowExW(overflow, None, w!("ToolbarWindow32"), None)
            && !tb.is_invalid()
            && !toolbars.contains(&tb)
        {
            toolbars.push(tb);
        }
    }
    toolbars
}

fn scrape_explorer_toolbars() {
    const TB_GETBUTTON: u32 = 0x0417;
    const TB_BUTTONCOUNT: u32 = 0x0418;

    let Some(st) = shared() else {
        return;
    };
    let real = HWND(st.real_tray.load(Ordering::Acquire) as *mut std::ffi::c_void);
    let toolbars = find_explorer_notification_toolbars(real);
    if toolbars.is_empty() {
        return;
    }

    let mut changed = false;
    for tb in toolbars {
        // SAFETY: Reads `TBBUTTON` / `TRAYDATA` structs from Explorer's notification toolbar
        // to capture pre-existing icons (e.g. Riot Vanguard, Windows Security, Mado) that do not
        // re-send `NIM_ADD` on `TaskbarCreated`.
        unsafe {
            let mut count_raw = 0usize;
            if SendMessageTimeoutW(
                tb,
                TB_BUTTONCOUNT,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                500,
                Some(&raw mut count_raw),
            )
            .0 == 0
            {
                continue;
            }
            let count = count_raw.min(256);
            if count == 0 {
                continue;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(tb, Some(&raw mut pid));
            if pid == 0 {
                continue;
            }
            let Ok(proc_handle) = OpenProcess(PROCESS_VM_READ | PROCESS_VM_OPERATION, false, pid)
            else {
                continue;
            };
            let remote_buf = VirtualAllocEx(
                proc_handle,
                None,
                size_of::<TbButton64>(),
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            );
            if remote_buf.is_null() {
                let _ = CloseHandle(proc_handle);
                continue;
            }

            for idx in 0..count {
                let mut ok_btn = 0usize;
                if SendMessageTimeoutW(
                    tb,
                    TB_GETBUTTON,
                    WPARAM(idx),
                    LPARAM(remote_buf as isize),
                    SMTO_ABORTIFHUNG,
                    300,
                    Some(&raw mut ok_btn),
                )
                .0 == 0
                    || ok_btn == 0
                {
                    continue;
                }

                let mut btn = TbButton64::default();
                let mut read_n = 0usize;
                if ReadProcessMemory(
                    proc_handle,
                    remote_buf,
                    (&raw mut btn).cast(),
                    size_of::<TbButton64>(),
                    Some(&raw mut read_n),
                )
                .is_err()
                    || btn.dw_data == 0
                {
                    continue;
                }

                let mut tdata = ExplorerTrayData64::default();
                if ReadProcessMemory(
                    proc_handle,
                    btn.dw_data as *const std::ffi::c_void,
                    (&raw mut tdata).cast(),
                    size_of::<ExplorerTrayData64>(),
                    Some(&raw mut read_n),
                )
                .is_err()
                {
                    continue;
                }

                let hwnd_u32 = tdata.hwnd as u32;
                if hwnd_u32 == 0 {
                    continue;
                }
                let icon_hwnd = u32_to_hwnd(hwnd_u32);
                if !IsWindow(icon_hwnd).as_bool() {
                    continue;
                }

                let mut tip = String::new();
                if btn.i_string > 0x10000 {
                    let mut tip_buf = [0u16; 128];
                    if ReadProcessMemory(
                        proc_handle,
                        btn.i_string as *const std::ffi::c_void,
                        tip_buf.as_mut_ptr().cast(),
                        size_of::<[u16; 128]>(),
                        Some(&raw mut read_n),
                    )
                    .is_ok()
                    {
                        utf16_slice_to_string(&tip_buf).trim().clone_into(&mut tip);
                    }
                }

                let (exe, full_path) = process_info_for_hwnd(icon_hwnd);
                if tip.is_empty() {
                    tip = window_text_for_hwnd(icon_hwnd);
                }

                let hicon = HICON(tdata.h_icon as *mut std::ffi::c_void);
                let png = if tdata.h_icon != 0 {
                    hicon_to_png_data_url(hicon)
                } else {
                    None
                }
                .or_else(|| {
                    (!full_path.is_empty())
                        .then(|| file_icon_data_url(&full_path))
                        .flatten()
                })
                .unwrap_or_default();
                let bgra = if tdata.h_icon != 0 {
                    hicon_to_premultiplied_bgra(hicon)
                } else {
                    None
                };

                let default_key = format!("{hwnd_u32:X}:{}", tdata.uid);
                if let Ok(mut icons) = st.icons.lock() {
                    let existing_key = icons
                        .iter()
                        .find(|(_, o)| o.hwnd == hwnd_u32 && o.uid == tdata.uid)
                        .map(|(k, _)| k.clone());
                    let key = existing_key.unwrap_or(default_key);
                    let entry = icons.entry(key).or_insert_with(|| {
                        let pin = if !exe.is_empty() {
                            format!("{}:{}", exe.to_ascii_lowercase(), tdata.uid)
                        } else if !tip.is_empty() {
                            format!("tip:{}:{}", tip.to_ascii_lowercase(), tdata.uid)
                        } else {
                            format!("hwnd:{hwnd_u32:X}:{}", tdata.uid)
                        };
                        changed = true;
                        CapturedIcon {
                            hwnd: hwnd_u32,
                            uid: tdata.uid,
                            cb: tdata.callback_msg,
                            version: 0,
                            tip: tip.clone(),
                            png: png.clone(),
                            bgra: bgra.clone(),
                            exe: exe.clone(),
                            pin,
                            hidden: false,
                            guid: GUID::default(),
                        }
                    });
                    if entry.cb == 0 && tdata.callback_msg != 0 {
                        entry.cb = tdata.callback_msg;
                        changed = true;
                    }
                    if entry.tip.is_empty() && !tip.is_empty() {
                        entry.tip = tip;
                        changed = true;
                    }
                    if entry.exe.is_empty() && !exe.is_empty() {
                        entry.exe = exe;
                        changed = true;
                    }
                    if entry.png.is_empty() && !png.is_empty() {
                        entry.png = png;
                        changed = true;
                    }
                    if entry.bgra.is_none() && bgra.is_some() {
                        entry.bgra = bgra;
                        changed = true;
                    }
                }
            }

            let _ = VirtualFreeEx(proc_handle, remote_buf, 0, MEM_RELEASE);
            let _ = CloseHandle(proc_handle);
        }
    }

    if changed {
        notify_tray_changed(st);
    }
}

fn notify_tray_changed(st: &SharedTray) {
    st.dirty.store(true, Ordering::Release);
    let target_raw = st.notify_hwnd.load(Ordering::Relaxed);
    if target_raw != 0 {
        let target = HWND(target_raw as *mut std::ffi::c_void);
        // SAFETY: Thread-safe wakeup to the main UI thread.
        unsafe {
            let _ = PostMessageW(target, st.notify_msg, WPARAM(0), LPARAM(0));
        }
    }
}

fn trigger_rescan() {
    let Some(st) = shared() else {
        return;
    };
    let raw = st.proxy_hwnd.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    let proxy = HWND(raw as *mut std::ffi::c_void);
    keep_on_top(proxy);
    scrape_explorer_toolbars();
    // SAFETY: Broadcasts standard `TaskbarCreated` to both top-level windows AND `HWND_MESSAGE`
    // message-only windows so all tray apps (including Electron, Qt, Rust, Vanguard) re-register.
    unsafe {
        let msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        if msg != 0 {
            let _ = SendNotifyMessageW(HWND_BROADCAST, msg, WPARAM(0), LPARAM(0));
            let mut msg_win = HWND::default();
            for _ in 0..512 {
                let Ok(next) = FindWindowExW(HWND_MESSAGE, msg_win, None, None) else {
                    break;
                };
                if next.is_invalid() || next == msg_win {
                    break;
                }
                msg_win = next;
                if msg_win != proxy {
                    let _ = PostMessageW(msg_win, msg, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}

fn run_tray_proxy_loop() {
    let Some(st) = shared() else {
        return;
    };
    // SAFETY: Registers a hidden `Shell_TrayWnd` proxy window on this dedicated thread.
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return;
        };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("Shell_TrayWnd"),
            ..Default::default()
        };
        let _ = RegisterClassExW(&raw const wc);

        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("Shell_TrayWnd"),
            None,
            WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        ) else {
            return;
        };

        st.proxy_hwnd.store(hwnd.0 as isize, Ordering::Release);
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        st.taskbar_created_msg
            .store(taskbar_created, Ordering::Release);
        // Allow non-elevated apps (Discord, Spotify, Steam, NVIDIA, Razer, OneDrive, Explorer)
        // to send tray and shell notifications even when `mado.exe` runs elevated (UIPI).
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_COMMAND, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_SYSCOMMAND, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_SETTINGCHANGE, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_DISPLAYCHANGE, MSGFLT_ALLOW, None);
        if taskbar_created != 0 {
            let _ = ChangeWindowMessageFilterEx(hwnd, taskbar_created, MSGFLT_ALLOW, None);
        }
        let real = find_real_tray(hwnd);
        st.real_tray.store(real.0 as isize, Ordering::Release);
        st.last_real.store(real.0 as isize, Ordering::Release);
        keep_on_top(hwnd);
        let _ = SetTimer(hwnd, 1, 50, None);
        trigger_rescan();

        let mut msg = MSG::default();
        while GetMessageW(&raw mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }

        let _ = DestroyWindow(hwnd);
        st.proxy_hwnd.store(0, Ordering::Release);
    }
}

fn forward_to_real(msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(st) = shared() else {
        return LRESULT(0);
    };
    let proxy = HWND(st.proxy_hwnd.load(Ordering::Acquire) as *mut std::ffi::c_void);
    let mut real = HWND(st.real_tray.load(Ordering::Acquire) as *mut std::ffi::c_void);
    // SAFETY: Checks whether the cached Explorer taskbar HWND is still valid.
    let valid = !real.is_invalid() && unsafe { IsWindow(real).as_bool() };
    if !valid {
        real = find_real_tray(proxy);
        st.real_tray.store(real.0 as isize, Ordering::Release);
    }
    if real.is_invalid() {
        return LRESULT(0);
    }
    let mut out = 0usize;
    // SAFETY: Forwards the tray message to Explorer's real `Shell_TrayWnd` with a 3s timeout.
    unsafe {
        let _ = SendMessageTimeoutW(
            real,
            msg,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG,
            3000,
            Some(&raw mut out),
        );
    }
    LRESULT(out.cast_signed())
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            keep_on_top(hwnd);
            on_tray_tick(hwnd);
            LRESULT(0)
        }
        WM_COPYDATA => {
            // SAFETY: `lparam` points to a valid `COPYDATASTRUCT` during `WM_COPYDATA`.
            if let Some(cds) = unsafe { (lparam.0 as *const COPYDATASTRUCT).as_ref() }
                && cds.dwData == 1
                && cds.cbData >= 24
                && !cds.lpData.is_null()
            {
                on_notify_copydata(cds);
            }
            forward_to_real(msg, wparam, lparam)
        }
        WM_DESTROY => {
            // SAFETY: Ends the tray proxy message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_COMMAND | WM_SYSCOMMAND | WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
            forward_to_real(msg, wparam, lparam)
        }
        m if m >= 0x0400 => {
            // Do not re-forward `TaskbarCreated` since `HWND_BROADCAST` already delivers it to Explorer.
            let tc = shared().map_or(0, |st| st.taskbar_created_msg.load(Ordering::Relaxed));
            if tc != 0 && m == tc {
                LRESULT(0)
            } else {
                forward_to_real(msg, wparam, lparam)
            }
        }
        // SAFETY: Standard fallback for unhandled messages.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn on_tray_tick(proxy: HWND) {
    let Some(st) = shared() else {
        return;
    };
    let mut should_rescan = false;
    if let Ok(mut guard) = st.ticks.lock() {
        guard.0 = guard.0.saturating_add(1);
        let ticks = guard.0;
        if ticks == 80 || ticks == 480 {
            should_rescan = true;
        }
        if ticks.is_multiple_of(8) {
            let cur = find_real_tray(proxy);
            let cur_raw = cur.0 as isize;
            let last_raw = st.last_real.load(Ordering::Acquire);
            if cur_raw != 0 && cur_raw != last_raw {
                if last_raw != 0 {
                    guard.1 = (ticks + 24).cast_signed();
                }
                st.last_real.store(cur_raw, Ordering::Release);
                st.real_tray.store(cur_raw, Ordering::Release);
            }
        }
        if guard.1 >= 0 && ticks == guard.1 as u32 {
            should_rescan = true;
            guard.1 = -1;
        }
    }
    if should_rescan {
        trigger_rescan();
    }
}

fn on_notify_copydata(cds: &COPYDATASTRUCT) {
    let Some(st) = shared() else {
        return;
    };
    let mut buf = [0u8; size_of::<TrayData>()];
    let copy_len = (cds.cbData as usize).min(buf.len());
    // SAFETY: `cds.lpData` is valid for `cds.cbData` bytes during `WM_COPYDATA`.
    unsafe {
        std::ptr::copy_nonoverlapping(cds.lpData.cast::<u8>(), buf.as_mut_ptr(), copy_len);
    }
    // SAFETY: `buf` is zero-initialized and sized identically to `#[repr(C)] TrayData`.
    let td: TrayData = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<TrayData>()) };
    let n = td.nid;

    let by_guid = (n.u_flags & 0x20) != 0 && !is_empty_guid(n.guid_item);
    let mut key = if by_guid {
        format_guid(n.guid_item)
    } else {
        format!("{:X}:{}", n.hwnd, n.uid)
    };

    let mut changed = false;
    if let Ok(mut icons) = st.icons.lock() {
        if !icons.contains_key(&key)
            && td.msg != 0
            && let Some(found_key) = icons
                .iter()
                .find(|(_, o)| {
                    (!is_empty_guid(n.guid_item) && o.guid == n.guid_item)
                        || (n.hwnd != 0 && o.hwnd == n.hwnd && o.uid == n.uid)
                })
                .map(|(k, _)| k.clone())
        {
            key = found_key;
        }

        match td.msg {
            0 | 1 => {
                // NIM_ADD / NIM_MODIFY
                let (exe_now, full_path_now) = process_info_for_hwnd(u32_to_hwnd(n.hwnd));
                let entry = icons.entry(key).or_insert_with(|| {
                    let pin = if by_guid {
                        format_guid(n.guid_item)
                    } else if !exe_now.is_empty() {
                        format!("{}:{}", exe_now.to_ascii_lowercase(), n.uid)
                    } else {
                        format!("hwnd:{:X}:{}", n.hwnd, n.uid)
                    };
                    CapturedIcon {
                        hwnd: n.hwnd,
                        uid: n.uid,
                        cb: 0,
                        version: 0,
                        tip: String::new(),
                        png: String::new(),
                        bgra: None,
                        exe: exe_now.clone(),
                        pin,
                        hidden: false,
                        guid: n.guid_item,
                    }
                });
                if n.hwnd != 0 {
                    entry.hwnd = n.hwnd;
                }
                if entry.exe.is_empty() && !exe_now.is_empty() {
                    entry.exe = exe_now;
                }
                if (n.u_flags & 0x01) != 0 {
                    entry.cb = n.u_callback_message;
                }
                if (n.u_flags & 0x04) != 0 {
                    entry.tip = utf16_slice_to_string(&n.sz_tip);
                }
                if entry.tip.is_empty() && entry.exe.is_empty() && n.hwnd != 0 {
                    entry.tip = window_text_for_hwnd(u32_to_hwnd(n.hwnd));
                }
                if (n.u_flags & 0x08) != 0 {
                    entry.hidden = (n.dw_state & n.dw_state_mask & 0x1) != 0;
                }
                if (n.u_flags & 0x02) != 0 && n.h_icon != 0 {
                    // Always re-extract directly on NIM_ADD/NIM_MODIFY because Windows GDI
                    // frequently reuses HICON handle values after DestroyIcon (e.g. Discord unread dot).
                    if let Some(png) = hicon_to_png_data_url(u32_to_hicon(n.h_icon)) {
                        entry.png = png;
                    }
                    if let Some(bgra) = hicon_to_premultiplied_bgra(u32_to_hicon(n.h_icon)) {
                        entry.bgra = Some(bgra);
                    }
                }
                if entry.png.is_empty() && !full_path_now.is_empty()
                    && let Some(png) = file_icon_data_url(&full_path_now)
                {
                    entry.png = png;
                }
                changed = true;
            }
            2 => {
                // NIM_DELETE
                if icons.remove(&key).is_some() {
                    changed = true;
                }
            }
            4 => {
                // NIM_SETVERSION
                if let Some(ic) = icons.get_mut(&key) {
                    ic.version = n.u_version;
                }
            }
            _ => {}
        }
    }

    if changed {
        notify_tray_changed(st);
    }
}

fn cached_hicon_png(st: &SharedTray, hicon_u32: u32) -> Option<String> {
    if let Ok(cache) = st.png_cache.lock()
        && let Some(hit) = cache.get(&hicon_u32)
    {
        return Some(hit.clone());
    }
    let png = hicon_to_png_data_url(u32_to_hicon(hicon_u32))?;
    if let Ok(mut cache) = st.png_cache.lock() {
        if cache.len() > 300 {
            cache.clear();
        }
        cache.insert(hicon_u32, png.clone());
    }
    Some(png)
}

fn cached_hicon_bgra(st: &SharedTray, hicon_u32: u32) -> Option<(u32, u32, Vec<u8>)> {
    if let Ok(cache) = st.bgra_cache.lock()
        && let Some(hit) = cache.get(&hicon_u32)
    {
        return Some(hit.clone());
    }
    let bgra = hicon_to_premultiplied_bgra(u32_to_hicon(hicon_u32))?;
    if let Ok(mut cache) = st.bgra_cache.lock() {
        if cache.len() > 300 {
            cache.clear();
        }
        cache.insert(hicon_u32, bgra.clone());
    }
    Some(bgra)
}

fn snapshot_raw_items() -> Vec<TrayRawItem> {
    let Some(st) = shared() else {
        return Vec::new();
    };
    let mut list = Vec::new();
    if let Ok(icons) = st.icons.lock() {
        for (key, ic) in icons.iter() {
            let alive = unsafe { IsWindow(u32_to_hwnd(ic.hwnd)).as_bool() };
            if ic.hidden || !alive {
                continue;
            }
            list.push(TrayRawItem {
                key: key.clone(),
                tip: ic.tip.clone(),
                exe: ic.exe.clone(),
                bgra: ic.bgra.clone(),
            });
        }
    }
    list.sort_by(|a, b| a.exe.cmp(&b.exe).then_with(|| a.key.cmp(&b.key)));
    list
}

fn snapshot_json() -> Value {
    let Some(st) = shared() else {
        return Value::Array(Vec::new());
    };
    let mut items: Vec<(String, String, Value)> = Vec::new();
    if let Ok(icons) = st.icons.lock() {
        for (key, ic) in icons.iter() {
            // SAFETY: `IsWindow` safely checks if the owning app window still exists.
            let alive = unsafe { IsWindow(u32_to_hwnd(ic.hwnd)).as_bool() };
            if ic.hidden || !alive {
                continue;
            }
            items.push((
                ic.exe.to_ascii_lowercase(),
                key.clone(),
                json!({
                    "key": key,
                    "pin": ic.pin,
                    "tip": ic.tip,
                    "exe": ic.exe,
                    "icon": ic.png,
                }),
            ));
        }
    }
    items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Value::Array(items.into_iter().map(|(_, _, v)| v).collect())
}

fn click_tray_icon(key: &str, button: &str) {
    let Some(st) = shared() else {
        return;
    };
    let Some(ic) = st.icons.lock().ok().and_then(|m| m.get(key).cloned()) else {
        return;
    };
    if ic.cb == 0 {
        return;
    }
    let h = u32_to_hwnd(ic.hwnd);
    // SAFETY: Standard Win32 tray click forwarding identical to Explorer's taskbar.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&raw mut pid));
        let fg = GetForegroundWindow();
        let fg_tid = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        let attached = fg_tid != 0 && fg_tid != me && AttachThreadInput(me, fg_tid, true).as_bool();
        if !SetForegroundWindow(h).as_bool() {
            keybd_event(0x12, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(0x12, 0, KEYEVENTF_KEYUP, 0);
            let _ = SetForegroundWindow(h);
        }
        let _ = AllowSetForegroundWindow(pid);
        if attached {
            let _ = AttachThreadInput(me, fg_tid, false);
        }

        let mut pt = POINT::default();
        let _ = GetCursorPos(&raw mut pt);

        if ic.version >= 4 {
            let anchor = WPARAM((((pt.y as u32 & 0xFFFF) << 16) | (pt.x as u32 & 0xFFFF)) as usize);
            let l4 = |m: u32| LPARAM(((ic.uid << 16) | (m & 0xFFFF)).cast_signed() as isize);
            match button {
                "right" => {
                    let _ = PostMessageW(h, ic.cb, anchor, l4(0x0204));
                    let _ = PostMessageW(h, ic.cb, anchor, l4(0x0205));
                    let _ = PostMessageW(h, ic.cb, anchor, l4(0x007B));
                }
                "double" => {
                    let _ = PostMessageW(h, ic.cb, anchor, l4(0x0203));
                    let _ = PostMessageW(h, ic.cb, anchor, l4(0x0202));
                }
                _ => {
                    let _ = PostMessageW(h, ic.cb, anchor, l4(0x0201));
                    let _ = PostMessageW(h, ic.cb, anchor, l4(0x0202));
                    let _ = PostMessageW(h, ic.cb, anchor, l4(0x0400));
                }
            }
        } else {
            let wp = WPARAM(ic.uid as usize);
            match button {
                "right" => {
                    let _ = PostMessageW(h, ic.cb, wp, LPARAM(0x0204));
                    let _ = PostMessageW(h, ic.cb, wp, LPARAM(0x0205));
                }
                "double" => {
                    let _ = PostMessageW(h, ic.cb, wp, LPARAM(0x0203));
                    let _ = PostMessageW(h, ic.cb, wp, LPARAM(0x0202));
                }
                _ => {
                    let _ = PostMessageW(h, ic.cb, wp, LPARAM(0x0201));
                    let _ = PostMessageW(h, ic.cb, wp, LPARAM(0x0202));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autohide_taskbar_hidden_sliver_with_stacked_monitor_is_detected_as_hidden() {
        let primary = RECT {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2160,
        };
        let hidden_rect = RECT {
            left: 0,
            top: 2158,
            right: 3840,
            bottom: 2230,
        };
        let shown_rect = RECT {
            left: 0,
            top: 2088,
            right: 3840,
            bottom: 2160,
        };
        assert!(!is_rect_unhidden_on_monitor(hidden_rect, primary));
        assert!(is_rect_unhidden_on_monitor(shown_rect, primary));
    }

    #[test]
    fn cursor_near_bottom_taskbar_edge_triggers_only_at_bottom_strip() {
        let primary = RECT {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2160,
        };
        let hidden_rect = RECT {
            left: 0,
            top: 2158,
            right: 3840,
            bottom: 2230,
        };
        assert!(is_point_near_taskbar_edge(
            POINT { x: 1920, y: 2159 },
            hidden_rect,
            primary
        ));
        assert!(!is_point_near_taskbar_edge(
            POINT { x: 1920, y: 2100 },
            hidden_rect,
            primary
        ));
        assert!(!is_point_near_taskbar_edge(
            POINT { x: 1920, y: 2200 },
            hidden_rect,
            primary
        ));
    }
}
