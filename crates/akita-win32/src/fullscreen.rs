//! Fullscreen foreground window detection and `WinEvent` hook helpers.

use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetForegroundWindow,
    GetWindowRect, IsIconic, IsWindowVisible, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS,
};

use crate::error::Win32Error;

type EventCallback = Box<dyn FnMut(u32, HWND) + Send + 'static>;

fn callback_slot() -> &'static Mutex<Option<EventCallback>> {
    static SLOT: OnceLock<Mutex<Option<EventCallback>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Returns `true` if the current foreground window covers its entire monitor
/// (ignoring `shell_hwnd` and desktop shell windows `Progman` / `WorkerW`).
pub fn is_foreground_fullscreen(shell_hwnd: HWND) -> bool {
    // SAFETY: `GetForegroundWindow` is safe to call from any thread.
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() || fg == shell_hwnd {
        return false;
    }

    // SAFETY: `IsWindowVisible` and `IsIconic` safely inspect a window handle.
    let visible = unsafe { IsWindowVisible(fg).as_bool() };
    // SAFETY: `IsIconic` safely checks whether `fg` is minimized.
    let minimized = unsafe { IsIconic(fg).as_bool() };
    if !visible || minimized {
        return false;
    }

    let mut class_buf = [0u16; 128];
    // SAFETY: `class_buf` is a valid mutable UTF-16 buffer of length `class_buf.len()`.
    let len = unsafe { GetClassNameW(fg, &mut class_buf) };
    if len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
        if class_name == "Progman"
            || class_name == "WorkerW"
            || class_name == "Shell_TrayWnd"
            || class_name == "Shell_SecondaryTrayWnd"
            || class_name == "Windows.UI.Core.CoreWindow"
        {
            return false;
        }
    }

    let mut fg_rect = RECT::default();
    // SAFETY: `fg_rect` is a valid out-pointer to `RECT`.
    if unsafe { GetWindowRect(fg, &raw mut fg_rect) }.is_err() {
        return false;
    }

    // SAFETY: `MonitorFromWindow` safely returns the nearest `HMONITOR`.
    let monitor = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_invalid() {
        return false;
    }

    let mut monitor_info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `monitor_info` has `cbSize` set and is a valid out-pointer.
    if !unsafe { GetMonitorInfoW(monitor, &raw mut monitor_info) }.as_bool() {
        return false;
    }

    let mon = monitor_info.rcMonitor;
    fg_rect.left <= mon.left
        && fg_rect.top <= mon.top
        && fg_rect.right >= mon.right
        && fg_rect.bottom >= mon.bottom
}

/// RAII wrapper for `SetWinEventHook` listening to `EVENT_SYSTEM_FOREGROUND`
/// and `EVENT_OBJECT_LOCATIONCHANGE`.
pub struct WinEventHook {
    foreground_hook: HWINEVENTHOOK,
    location_hook: HWINEVENTHOOK,
}

impl WinEventHook {
    /// Installs out-of-context `WinEvent` hooks for foreground switches and window
    /// location changes, invoking `on_event(event_id, hwnd)` on the message loop thread.
    pub fn install<F>(on_event: F) -> Result<Self, Win32Error>
    where
        F: FnMut(u32, HWND) + Send + 'static,
    {
        if let Ok(mut guard) = callback_slot().lock() {
            *guard = Some(Box::new(on_event));
        }

        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        // SAFETY: `win_event_proc` matches `WINEVENTPROC` signature and `WINEVENT_OUTOFCONTEXT`
        // requires `hmodWinEventProc = None`.
        let foreground_hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            )
        };
        if foreground_hook.is_invalid() {
            return Err(Win32Error::Message(
                "SetWinEventHook(EVENT_SYSTEM_FOREGROUND) failed".to_owned(),
            ));
        }

        // SAFETY: `win_event_proc` matches `WINEVENTPROC` signature.
        let location_hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(win_event_proc),
                0,
                0,
                flags,
            )
        };
        if location_hook.is_invalid() {
            // SAFETY: Roll back `foreground_hook` if the second hook failed.
            unsafe {
                let _ = UnhookWinEvent(foreground_hook);
            }
            return Err(Win32Error::Message(
                "SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE) failed".to_owned(),
            ));
        }

        Ok(Self {
            foreground_hook,
            location_hook,
        })
    }
}

impl Drop for WinEventHook {
    fn drop(&mut self) {
        if !self.foreground_hook.is_invalid() {
            // SAFETY: `self.foreground_hook` was returned by `SetWinEventHook`.
            unsafe {
                let _ = UnhookWinEvent(self.foreground_hook);
            }
        }
        if !self.location_hook.is_invalid() {
            // SAFETY: `self.location_hook` was returned by `SetWinEventHook`.
            unsafe {
                let _ = UnhookWinEvent(self.location_hook);
            }
        }
        if let Ok(mut guard) = callback_slot().lock() {
            *guard = None;
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _h_win_event_hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if event == EVENT_OBJECT_LOCATIONCHANGE && id_object != OBJID_WINDOW.0 {
        return;
    }
    if let Ok(mut guard) = callback_slot().lock()
        && let Some(cb) = guard.as_mut()
    {
        cb(event, hwnd);
    }
}
