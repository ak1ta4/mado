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
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_LWIN, VK_RWIN, keybd_event,
};
use windows::Win32::UI::Shell::{ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, FindWindowExW, GW_HWNDPREV, GWL_EXSTYLE, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, HICON, HWND_BROADCAST, HWND_TOPMOST, IsWindow, IsWindowVisible, MSG,
    MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageTimeoutW,
    SendNotifyMessageW, SetForegroundWindow, SetTimer, SetWindowPos, TranslateMessage, WM_COMMAND,
    WM_COPYDATA, WM_DESTROY, WM_DISPLAYCHANGE, WM_SETTINGCHANGE, WM_SYSCOMMAND, WM_TIMER,
    WNDCLASSEXW, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{GUID, PWSTR, w};

use crate::icon_extract::hicon_to_png_data_url;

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
    exe: String,
    pin: String,
    hidden: bool,
    guid: GUID,
}

struct SharedTray {
    icons: Mutex<HashMap<String, CapturedIcon>>,
    png_cache: Mutex<HashMap<u32, String>>,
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

fn process_name_for_hwnd(hwnd: HWND) -> String {
    let mut pid = 0u32;
    // SAFETY: `GetWindowThreadProcessId` writes the process ID into `pid`.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
    }
    if pid == 0 {
        return String::new();
    }
    // SAFETY: Opens process with limited query rights and closes the handle before returning.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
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
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        std::path::Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned()
    }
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

fn is_taskbar_unhidden(real: HWND) -> bool {
    // SAFETY: Inspects taskbar visibility and on-monitor bounding rectangle.
    unsafe {
        if !IsWindowVisible(real).as_bool() {
            return false;
        }
        let mut rect = RECT::default();
        if GetWindowRect(real, &raw mut rect).is_err() {
            return false;
        }
        let mon = MonitorFromWindow(real, MONITOR_DEFAULTTONEAREST);
        if mon.is_invalid() {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(mon, &raw mut info).as_bool() {
            return false;
        }
        let m = info.rcMonitor;
        let vis_w = (rect.right.min(m.right) - rect.left.max(m.left)).max(0);
        let vis_h = (rect.bottom.min(m.bottom) - rect.top.max(m.top)).max(0);
        // When auto-hidden, the taskbar tucks off-screen leaving a <= 2px sliver;
        // when slid up via Win key or hover, its visible overlap is >= 16px on both axes.
        vis_w >= 16 && vis_h >= 16
    }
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
            if !IsWindowVisible(cur).as_bool() {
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

fn raise_secondary_taskbars(proxy: HWND, notify_hwnd: HWND) {
    let mut h = HWND::default();
    loop {
        // SAFETY: Enumerates secondary monitor taskbars (`Shell_SecondaryTrayWnd`).
        let next = unsafe { FindWindowExW(None, h, w!("Shell_SecondaryTrayWnd"), None) };
        match next {
            Ok(found) if !found.is_invalid() => {
                if has_blocking_app_above(found, proxy, notify_hwnd) {
                    // SAFETY: Raises secondary taskbar above covering application windows.
                    unsafe {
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
    // or is being covered by an application window while unhidden / Start Menu is open.
    unsafe {
        let real_valid = !real.is_invalid() && IsWindow(real).as_bool();
        if real_valid {
            let ex_style = GetWindowLongW(real, GWL_EXSTYLE).cast_unsigned();
            let lost_topmost = (ex_style & WS_EX_TOPMOST.0) == 0;
            let shell_overlay_active = is_windows_shell_overlay_foreground(real);
            let autohide_shown = is_taskbar_autohide() && is_taskbar_unhidden(real);
            let taskbar_active = shell_overlay_active || autohide_shown || win_key_grace;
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
            if taskbar_active {
                raise_secondary_taskbars(proxy, notify_hwnd);
            }
        }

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
    // SAFETY: Broadcasts standard `TaskbarCreated` message so apps re-register their tray icons.
    unsafe {
        let msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        if msg != 0 {
            let _ = SendNotifyMessageW(HWND_BROADCAST, msg, WPARAM(0), LPARAM(0));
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
                let entry = icons.entry(key).or_insert_with(|| {
                    let exe = process_name_for_hwnd(u32_to_hwnd(n.hwnd));
                    let pin = if by_guid {
                        format_guid(n.guid_item)
                    } else {
                        format!("{}:{}", exe.to_ascii_lowercase(), n.uid)
                    };
                    CapturedIcon {
                        hwnd: n.hwnd,
                        uid: n.uid,
                        cb: 0,
                        version: 0,
                        tip: String::new(),
                        png: String::new(),
                        exe,
                        pin,
                        hidden: false,
                        guid: n.guid_item,
                    }
                });
                if n.hwnd != 0 {
                    entry.hwnd = n.hwnd;
                }
                if (n.u_flags & 0x01) != 0 {
                    entry.cb = n.u_callback_message;
                }
                if (n.u_flags & 0x04) != 0 {
                    entry.tip = utf16_slice_to_string(&n.sz_tip);
                }
                if (n.u_flags & 0x08) != 0 {
                    entry.hidden = (n.dw_state & n.dw_state_mask & 0x1) != 0;
                }
                if (n.u_flags & 0x02) != 0
                    && n.h_icon != 0
                    && let Some(png) = cached_hicon_png(st, n.h_icon)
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

fn snapshot_json() -> Value {
    let Some(st) = shared() else {
        return Value::Array(Vec::new());
    };
    let mut list = Vec::new();
    if let Ok(icons) = st.icons.lock() {
        for (key, ic) in icons.iter() {
            // SAFETY: `IsWindow` safely checks if the owning app window still exists.
            let alive = unsafe { IsWindow(u32_to_hwnd(ic.hwnd)).as_bool() };
            if ic.hidden || !alive {
                continue;
            }
            list.push(json!({
                "key": key,
                "pin": ic.pin,
                "tip": ic.tip,
                "exe": ic.exe,
                "icon": ic.png,
            }));
        }
    }
    Value::Array(list)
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
