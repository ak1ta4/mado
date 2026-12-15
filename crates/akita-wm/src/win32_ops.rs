//! Safe wrappers around Win32 windowing, DWM, and monitor enumeration APIs.

use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;

use akita_wm_layout::{MonitorId, MonitorRect, Rect, WindowId, WindowMeta};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CLOAK, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    BeginDeferWindowPos, BringWindowToTop, DeferWindowPos, EndDeferWindowPos, EnumWindows,
    GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    HDWP, IsIconic, IsWindow, IsWindowVisible, IsZoomed, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOZORDER, SetCursorPos,
    SetForegroundWindow, SetWindowPos, ShowWindow, WM_CLOSE, WS_CHILD, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};
use windows::core::PWSTR;

/// Converts a [`WindowId`] back into a Win32 [`HWND`].
pub fn hwnd_from_id(id: WindowId) -> HWND {
    HWND(id.0 as *mut c_void)
}

/// Converts a Win32 [`HWND`] into a [`WindowId`].
pub fn id_from_hwnd(hwnd: HWND) -> WindowId {
    WindowId(hwnd.0 as isize)
}

/// Enumerates all active display monitors sorted left-to-right by `rcMonitor.left`.
pub fn enumerate_monitors() -> Vec<MonitorRect> {
    struct EnumEntry {
        left: i32,
        top: i32,
        work_area: Rect,
        dpi_scale: f32,
    }

    unsafe extern "system" fn enum_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _lprect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        // SAFETY: `lparam` is a valid pointer to `Vec<EnumEntry>` for the duration of
        // `EnumDisplayMonitors`.
        let entries = unsafe { &mut *(lparam.0 as *mut Vec<EnumEntry>) };

        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `hmonitor` is provided by `EnumDisplayMonitors` and `mi.cbSize` is initialized.
        if unsafe { GetMonitorInfoW(hmonitor, &raw mut mi) }.as_bool() {
            let mut dpi_x = 96u32;
            let mut dpi_y = 96u32;
            // SAFETY: `hmonitor` is valid and `dpi_x`/`dpi_y` are valid out-pointers.
            let dpi_scale = if unsafe {
                GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y)
            }
            .is_ok()
            {
                (dpi_x as f32 / 96.0).max(0.25)
            } else {
                1.0
            };

            let work = mi.rcWork;
            entries.push(EnumEntry {
                left: mi.rcMonitor.left,
                top: mi.rcMonitor.top,
                work_area: Rect::new(
                    work.left,
                    work.top,
                    work.right - work.left,
                    work.bottom - work.top,
                ),
                dpi_scale,
            });
        }
        BOOL(1)
    }

    let mut entries: Vec<EnumEntry> = Vec::new();
    let ptr = (&raw mut entries) as isize;
    // SAFETY: `enum_proc` only mutates `entries` synchronously during `EnumDisplayMonitors`.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(enum_proc), LPARAM(ptr)) };

    entries.sort_by_key(|e| (e.left, e.top));
    entries
        .into_iter()
        .enumerate()
        .map(|(idx, e)| MonitorRect {
            id: MonitorId(idx),
            work_area: e.work_area,
            dpi_scale: e.dpi_scale,
        })
        .collect()
}

/// Returns `true` if `hwnd` is a top-level, visible, unowned, uncloaked, non-toolwindow window
/// that does not belong to the `akita-shell` process itself.
pub fn is_manageable_window(hwnd: HWND) -> bool {
    // SAFETY: `IsWindow` safely validates any HWND value.
    if !unsafe { IsWindow(hwnd) }.as_bool() {
        return false;
    }
    // SAFETY: `hwnd` is a valid window handle.
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return false;
    }

    // Skip windows owned by the current process (e.g. akita-shell's own bar/overlays).
    let mut pid = 0u32;
    // SAFETY: `hwnd` is valid and `pid` is a valid out-pointer.
    let _ = unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    // SAFETY: `GetCurrentProcessId` has no preconditions.
    if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
        return false;
    }

    // SAFETY: `hwnd` is valid.
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    if (style & WS_CHILD.0) != 0 {
        return false;
    }

    // SAFETY: `hwnd` is valid.
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 || (ex_style & WS_EX_NOACTIVATE.0) != 0 {
        return false;
    }

    // Must not have an owner window.
    // SAFETY: `hwnd` is valid.
    if let Ok(owner) = unsafe { GetWindow(hwnd, GW_OWNER) }
        && !owner.0.is_null()
    {
        return false;
    }

    // Skip windows cloaked by the Windows shell (e.g. UWP suspended apps on other virtual desktops).
    let mut cloaked = 0u32;
    // SAFETY: `hwnd` is valid and `cloaked` matches `size_of::<u32>()`.
    !(unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && cloaked != 0)
}

/// Returns `true` if `hwnd` is currently minimized (`IsIconic`).
pub fn is_window_minimized(hwnd: HWND) -> bool {
    // SAFETY: `hwnd` is checked by `IsIconic`.
    unsafe { IsIconic(hwnd) }.as_bool()
}

/// Returns the current foreground window as a [`WindowId`], if any.
pub fn foreground_window() -> Option<WindowId> {
    // SAFETY: `GetForegroundWindow` has no preconditions.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        None
    } else {
        Some(id_from_hwnd(hwnd))
    }
}

/// Requests focus on `hwnd`.
pub fn focus_window(hwnd: HWND) -> bool {
    // SAFETY: `SetForegroundWindow` safely handles any HWND.
    unsafe { SetForegroundWindow(hwnd) }.as_bool()
}

/// Reliably transfers foreground focus to `hwnd` across threads and monitors by temporarily
/// attaching thread input queues.
pub fn focus_window_reliable(hwnd: HWND) -> bool {
    // SAFETY: `GetForegroundWindow` and `GetCurrentThreadId` have no preconditions.
    let fg = unsafe { GetForegroundWindow() };
    // SAFETY: `GetCurrentThreadId` has no preconditions.
    let current_tid = unsafe { GetCurrentThreadId() };
    let fg_tid = if fg.0.is_null() {
        0
    } else {
        // SAFETY: `fg` is a non-null HWND returned by `GetForegroundWindow`.
        unsafe { GetWindowThreadProcessId(fg, None) }
    };
    // SAFETY: `GetWindowThreadProcessId` safely validates `hwnd`.
    let target_tid = unsafe { GetWindowThreadProcessId(hwnd, None) };

    let attached_fg = if fg_tid != 0 && fg_tid != current_tid {
        // SAFETY: Both thread IDs are non-zero and distinct.
        unsafe { AttachThreadInput(current_tid, fg_tid, true) }.as_bool()
    } else {
        false
    };
    let attached_target = if target_tid != 0 && target_tid != current_tid && target_tid != fg_tid {
        // SAFETY: Both thread IDs are non-zero and distinct.
        unsafe { AttachThreadInput(current_tid, target_tid, true) }.as_bool()
    } else {
        false
    };

    // SAFETY: `BringWindowToTop` and `SetForegroundWindow` safely handle any HWND.
    let _ = unsafe { BringWindowToTop(hwnd) };
    // SAFETY: `SetForegroundWindow` safely handles any HWND.
    let ok = unsafe { SetForegroundWindow(hwnd) }.as_bool();

    if attached_target {
        // SAFETY: Matches the prior `AttachThreadInput(..., true)` call.
        let _ = unsafe { AttachThreadInput(current_tid, target_tid, false) };
    }
    if attached_fg {
        // SAFETY: Matches the prior `AttachThreadInput(..., true)` call.
        let _ = unsafe { AttachThreadInput(current_tid, fg_tid, false) };
    }

    ok
}

/// Returns the current Win32 window rectangle (`GetWindowRect`) for `hwnd`.
pub fn get_window_rect(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out-pointer to `RECT`.
    if unsafe { GetWindowRect(hwnd, &raw mut rect) }.is_ok() {
        Some(Rect::new(
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        ))
    } else {
        None
    }
}

/// Returns the index into `monitors` that contains `hwnd`'s center point, falling back to the
/// nearest monitor center (or `0` if `monitors` is empty or `GetWindowRect` fails).
pub fn get_window_monitor_index(hwnd: HWND, monitors: &[MonitorRect]) -> usize {
    if monitors.is_empty() {
        return 0;
    }
    let Some(rect) = get_window_rect(hwnd) else {
        return 0;
    };
    let (cx, cy) = rect.center();

    if let Some(idx) = monitors.iter().position(|m| {
        cx >= m.work_area.x
            && cx < m.work_area.right()
            && cy >= m.work_area.y
            && cy < m.work_area.bottom()
    }) {
        return idx;
    }

    monitors
        .iter()
        .enumerate()
        .min_by_key(|(_, m)| {
            let (mx, my) = m.work_area.center();
            let dx = i64::from(cx - mx);
            let dy = i64::from(cy - my);
            dx * dx + dy * dy
        })
        .map_or(0, |(idx, _)| idx)
}

/// Moves the mouse cursor to the center of `rect`.
pub fn jump_cursor_to_rect_center(rect: Rect) {
    let (cx, cy) = rect.center();
    // SAFETY: `SetCursorPos` takes screen coordinates with no pointer preconditions.
    let _ = unsafe { SetCursorPos(cx, cy) };
}

/// Computes the invisible DWM shadow/resize border delta `(left, top, right, bottom)` for `hwnd`,
/// clamped to `0..=32` per edge.
pub fn get_dwm_border_delta(hwnd: HWND) -> (i32, i32, i32, i32) {
    let mut win_rect = RECT::default();
    // SAFETY: `win_rect` is a valid out-pointer to `RECT`.
    if unsafe { GetWindowRect(hwnd, &raw mut win_rect) }.is_err() {
        return (0, 0, 0, 0);
    }

    let mut frame_rect = RECT::default();
    // SAFETY: `frame_rect` is a `RECT` matching `size_of::<RECT>()` for `DWMWA_EXTENDED_FRAME_BOUNDS`.
    if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut frame_rect).cast::<c_void>(),
            size_of::<RECT>() as u32,
        )
    }
    .is_err()
    {
        return (0, 0, 0, 0);
    }

    let left = (frame_rect.left - win_rect.left).clamp(0, 32);
    let top = (frame_rect.top - win_rect.top).clamp(0, 32);
    let right = (win_rect.right - frame_rect.right).clamp(0, 32);
    let bottom = (win_rect.bottom - frame_rect.bottom).clamp(0, 32);
    (left, top, right, bottom)
}

/// Posts `WM_CLOSE` to `hwnd` to close it gracefully.
pub fn close_window(hwnd: HWND) -> windows::core::Result<()> {
    // SAFETY: `PostMessageW` with `WM_CLOSE` safely posts a close request to `hwnd`.
    unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) }
}

/// Minimizes `hwnd` via `ShowWindow(SW_MINIMIZE)`.
pub fn minimize_window(hwnd: HWND) -> bool {
    // SAFETY: `ShowWindow` safely handles any HWND value.
    unsafe { ShowWindow(hwnd, SW_MINIMIZE) }.as_bool()
}

/// Maximizes `hwnd` via `ShowWindow(SW_MAXIMIZE)`.
pub fn maximize_window(hwnd: HWND) -> bool {
    // SAFETY: `ShowWindow` safely handles any HWND value.
    unsafe { ShowWindow(hwnd, SW_MAXIMIZE) }.as_bool()
}

/// Restores `hwnd` via `ShowWindow(SW_RESTORE)`.
pub fn restore_window(hwnd: HWND) -> bool {
    // SAFETY: `ShowWindow` safely handles any HWND value.
    unsafe { ShowWindow(hwnd, SW_RESTORE) }.as_bool()
}

/// Enumerates all currently manageable top-level windows.
pub fn enumerate_manageable_windows() -> Vec<WindowId> {
    unsafe extern "system" fn enum_win_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to `Vec<WindowId>` for the duration of `EnumWindows`.
        let list = unsafe { &mut *(lparam.0 as *mut Vec<WindowId>) };
        if is_manageable_window(hwnd) {
            list.push(id_from_hwnd(hwnd));
        }
        BOOL(1)
    }

    let mut windows = Vec::new();
    let ptr = (&raw mut windows) as isize;
    // SAFETY: `enum_win_proc` mutates `windows` synchronously during `EnumWindows`.
    let _ = unsafe { EnumWindows(Some(enum_win_proc), LPARAM(ptr)) };
    windows
}

/// Queries process name, Win32 class name, and title for `hwnd`.
pub fn get_window_meta(hwnd: HWND) -> WindowMeta {
    // Title
    // SAFETY: `hwnd` is a window handle.
    let title_len = unsafe { GetWindowTextLengthW(hwnd) };
    let title = if title_len > 0 {
        let mut buf = vec![0u16; (title_len as usize) + 1];
        // SAFETY: `buf` is allocated with `title_len + 1` elements.
        let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    } else {
        String::new()
    };

    // Class name
    let mut class_buf = [0u16; 256];
    // SAFETY: `class_buf` is a valid stack buffer of 256 UTF-16 code units.
    let class_len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
    let class = String::from_utf16_lossy(&class_buf[..class_len.max(0) as usize]);

    // Process executable stem
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out-pointer.
    let _ = unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    let process = if pid != 0 {
        query_process_stem(pid).unwrap_or_default()
    } else {
        String::new()
    };

    WindowMeta {
        process,
        class,
        title,
    }
}

fn query_process_stem(pid: u32) -> Option<String> {
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is safe for any PID.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: `handle` is valid and `buf` has capacity `len`.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &raw mut len,
        )
    }
    .is_ok();
    // SAFETY: `handle` was opened by `OpenProcess`.
    let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };

    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    let stem = Path::new(&full)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&full);
    Some(stem.to_owned())
}

/// Applies all window positions atomically using `BeginDeferWindowPos` / `DeferWindowPos` /
/// `EndDeferWindowPos`, compensating for invisible DWM borders and restoring maximized windows.
/// Falls back to individual `SetWindowPos` calls if the batch fails.
pub fn apply_layout_atomic(placements: &[(WindowId, Rect)]) -> windows::core::Result<()> {
    if placements.is_empty() {
        return Ok(());
    }

    let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOCOPYBITS;
    let mut adjusted = Vec::with_capacity(placements.len());

    for &(win_id, rect) in placements {
        let hwnd = hwnd_from_id(win_id);
        // SAFETY: `IsZoomed` and `ShowWindow` safely handle any HWND.
        if unsafe { IsZoomed(hwnd) }.as_bool() {
            // SAFETY: `ShowWindow` with `SW_RESTORE` restores a maximized window so Win32 honors
            // subsequent resize/move calls.
            let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
        }
        let (dl, dt, dr, db) = get_dwm_border_delta(hwnd);
        let x = rect.x - dl;
        let y = rect.y - dt;
        let w = (rect.width + dl + dr).max(64);
        let h = (rect.height + dt + db).max(64);
        adjusted.push((hwnd, x, y, w, h));
    }

    let apply_individually = || {
        for &(hwnd, x, y, w, h) in &adjusted {
            // SAFETY: `SetWindowPos` safely handles any HWND; errors on individual stubborn
            // windows are ignored so the rest of the batch still applies.
            let _ = unsafe { SetWindowPos(hwnd, None, x, y, w, h, flags) };
        }
    };

    let count = i32::try_from(adjusted.len()).unwrap_or(i32::MAX);
    // SAFETY: `BeginDeferWindowPos` takes a positive count hint.
    let Ok(mut hdwp): windows::core::Result<HDWP> = (unsafe { BeginDeferWindowPos(count) }) else {
        apply_individually();
        return Ok(());
    };

    for &(hwnd, x, y, w, h) in &adjusted {
        // SAFETY: `hdwp` is a valid defer-window-pos handle and `hwnd` is a window handle.
        let Ok(next_hdwp) = (unsafe { DeferWindowPos(hdwp, hwnd, None, x, y, w, h, flags) }) else {
            apply_individually();
            return Ok(());
        };
        hdwp = next_hdwp;
    }

    // SAFETY: `hdwp` is valid and consumed by `EndDeferWindowPos`.
    if unsafe { EndDeferWindowPos(hdwp) }.is_err() {
        apply_individually();
    }
    Ok(())
}

/// Cloaks or uncloaks `hwnd` via `DwmSetWindowAttribute(DWMWA_CLOAK)`.
pub fn set_window_cloaked(hwnd: HWND, cloak: bool) -> windows::core::Result<()> {
    let value: BOOL = BOOL::from(cloak);
    // SAFETY: `value` is a `BOOL` matching `size_of::<BOOL>()` for `DWMWA_CLOAK`.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&raw const value).cast::<c_void>(),
            size_of::<BOOL>() as u32,
        )
    }
}

/// Sets the DWM border color of `hwnd` using a Win32 `COLORREF` (`0x00BBGGRR`).
pub fn set_window_border_color(hwnd: HWND, colorref: u32) -> windows::core::Result<()> {
    // SAFETY: `colorref` is a `u32` (`COLORREF`) matching `size_of::<u32>()` for
    // `DWMWA_BORDER_COLOR`.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const colorref).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    }
}
