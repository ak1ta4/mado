//! Native Windows taskbar (`Shell_TrayWnd` / `Shell_SecondaryTrayWnd`) hide/restore guard.
//!
//! Combines `ShowWindow(SW_HIDE)` with `WS_EX_LAYERED | WS_EX_TRANSPARENT` + `alpha = 0` on
//! Explorer's real taskbars (explicitly skipping our own process's tray proxy `Shell_TrayWnd`)
//! so Auto-Hide or `Win` cannot visually raise them, and cleanly strips `WS_EX_TRANSPARENT` +
//! `WS_EX_LAYERED` + `SWP_FRAMECHANGED` + `SW_SHOW` on Drop / Gaming Mode / `--restore`.

use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowThreadProcessId, LWA_ALPHA,
    SPI_SETWORKAREA, SPIF_SENDCHANGE, SW_HIDE, SW_SHOW, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, SystemParametersInfoW, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};
use windows::core::{PCWSTR, w};

fn is_own_process(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
    }
    pid == std::process::id()
}

fn collect_explorer_taskbars(include_secondary: bool) -> Vec<HWND> {
    let mut out = Vec::new();
    unsafe {
        let mut prev = HWND::default();
        while let Ok(h) = FindWindowExW(HWND::default(), prev, w!("Shell_TrayWnd"), PCWSTR::null()) {
            if h.0.is_null() {
                break;
            }
            prev = h;
            if !is_own_process(h) {
                out.push(h);
            }
        }
        if include_secondary {
            let mut sprev = HWND::default();
            while let Ok(h) = FindWindowExW(
                HWND::default(),
                sprev,
                w!("Shell_SecondaryTrayWnd"),
                PCWSTR::null(),
            ) {
                if h.0.is_null() {
                    break;
                }
                sprev = h;
                if !is_own_process(h) {
                    out.push(h);
                }
            }
        }
    }
    out
}

/// RAII guard that hides the native Windows taskbar(s) and restores them cleanly on `Drop`.
#[derive(Debug)]
pub struct TaskbarHideGuard {
    include_secondary: bool,
}

impl TaskbarHideGuard {
    pub fn hide(include_secondary: bool) -> Self {
        for hwnd in collect_explorer_taskbars(include_secondary) {
            unsafe {
                cloak_taskbar_hwnd(hwnd);
            }
        }
        expand_all_work_areas();
        Self { include_secondary }
    }
}

impl Drop for TaskbarHideGuard {
    fn drop(&mut self) {
        let _ = self.include_secondary;
        restore_all_taskbars();
    }
}

/// Re-applies `alpha = 0` + `WS_EX_TRANSPARENT` on Explorer's taskbars without toggling `SW_HIDE`.
pub fn ensure_taskbars_cloaked(include_secondary: bool) {
    for hwnd in collect_explorer_taskbars(include_secondary) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            if (ex & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0))
                != (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0)
            {
                SetWindowLongPtrW(
                    hwnd,
                    GWL_EXSTYLE,
                    (ex | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize,
                );
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
            }
        }
    }
}

/// Restores every primary and secondary Explorer taskbar to 100% visible & clickable state.
pub fn restore_all_taskbars() {
    for hwnd in collect_explorer_taskbars(true) {
        unsafe {
            uncloak_taskbar_hwnd(hwnd);
        }
    }
}

unsafe fn cloak_taskbar_hwnd(hwnd: HWND) {
    unsafe {
        let orig_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let new_ex = orig_ex | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex as isize);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

unsafe fn uncloak_taskbar_hwnd(hwnd: HWND) {
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let clean = cur & !(WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, clean as isize);
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
}

fn expand_all_work_areas() {
    unsafe extern "system" fn mon_cb(
        hmon: HMONITOR,
        _: HDC,
        _: *mut RECT,
        _: LPARAM,
    ) -> BOOL {
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if GetMonitorInfoW(hmon, &raw mut mi).as_bool() {
                let mut rc = mi.rcMonitor;
                let _ = SystemParametersInfoW(
                    SPI_SETWORKAREA,
                    0,
                    Some((&raw mut rc).cast()),
                    SPIF_SENDCHANGE,
                );
            }
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(mon_cb), LPARAM(0));
    }
}
