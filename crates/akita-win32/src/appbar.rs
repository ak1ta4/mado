//! Desktop `AppBar` registration, DWM backdrop styling, and offscreen hiding.

use std::mem::size_of;

use akita_core::theme::BackdropKind;
use windows::Win32::Foundation::{BOOL, HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMSBT_MAINWINDOW, DWMSBT_NONE,
    DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Shell::{
    ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
};

use crate::error::Win32Error;

/// RAII guard for a top-edge Windows desktop `AppBar`.
///
/// Automatically unregisters the `AppBar` via `ABM_REMOVE` when dropped so the
/// desktop work area is never left permanently reserved.
#[derive(Debug)]
pub struct AppBarGuard {
    hwnd: HWND,
    rect: RECT,
    callback_message: u32,
    registered: bool,
}

impl AppBarGuard {
    /// Registers `hwnd` as a top-edge `AppBar` and reserves `height` pixels across
    /// the primary screen width (or `monitor_rect` if updated later).
    pub fn new(hwnd: HWND, height: i32) -> Result<Self, Win32Error> {
        Self::new_with_callback(hwnd, height, 0)
    }

    /// Registers `hwnd` as a top-edge `AppBar` with a Win32 callback message
    /// (for `ABN_POSCHANGED` / `ABN_FULLSCREENAPP`) and reserves `height` pixels.
    pub fn new_with_callback(
        hwnd: HWND,
        height: i32,
        callback_message: u32,
    ) -> Result<Self, Win32Error> {
        // SAFETY: `GetSystemMetrics` is safe to call with `SM_CXSCREEN`.
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
        Self::new_with_rect_and_callback(
            hwnd,
            (0, 0, screen_width, height.max(1)),
            callback_message,
        )
    }

    /// Registers `hwnd` as a top-edge `AppBar` with a Win32 callback message and
    /// commits the exact `(left, top, right, bottom)` reservation in a single
    /// `ABM_NEW` + `ABM_QUERYPOS` + `ABM_SETPOS` pass.
    pub fn new_with_rect_and_callback(
        hwnd: HWND,
        desired: (i32, i32, i32, i32),
        callback_message: u32,
    ) -> Result<Self, Win32Error> {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            uCallbackMessage: callback_message,
            uEdge: ABE_TOP,
            ..Default::default()
        };

        // SAFETY: `abd` is properly initialized with `cbSize` and a valid `HWND`.
        let added = unsafe { SHAppBarMessage(ABM_NEW, &raw mut abd) };
        if added == 0 {
            return Err(Win32Error::Message(
                "SHAppBarMessage(ABM_NEW) failed to register AppBar".to_owned(),
            ));
        }

        let height = (desired.3 - desired.1).max(1);
        let mut guard = Self {
            hwnd,
            rect: RECT {
                left: desired.0,
                top: desired.1,
                right: desired.2.max(desired.0 + 1),
                bottom: desired.1 + height,
            },
            callback_message,
            registered: true,
        };

        guard.update_position((
            desired.0,
            desired.1,
            desired.2.max(desired.0 + 1),
            desired.1 + height,
        ));
        Ok(guard)
    }

    /// Ensures the `AppBar` is registered (re-registering if Explorer restarted)
    /// and commits the requested position `(left, top, right, bottom)`.
    /// Returns the actual `(left, top, right, bottom)` granted by the shell.
    pub fn update_position(&mut self, desired: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        if !self.registered {
            let mut reg = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: self.hwnd,
                uCallbackMessage: self.callback_message,
                uEdge: ABE_TOP,
                ..Default::default()
            };
            // SAFETY: `reg` is initialized with `cbSize` and a valid `HWND`.
            if unsafe { SHAppBarMessage(ABM_NEW, &raw mut reg) } != 0 {
                self.registered = true;
            }
        }
        let height = (desired.3 - desired.1).max(1);
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: self.callback_message,
            uEdge: ABE_TOP,
            rc: RECT {
                left: desired.0,
                top: desired.1,
                right: desired.2,
                bottom: desired.1 + height,
            },
            ..Default::default()
        };

        // SAFETY: `abd` is initialized with `cbSize`, valid `hWnd`, `ABE_TOP`, and `rc`.
        unsafe {
            SHAppBarMessage(ABM_QUERYPOS, &raw mut abd);
        }
        abd.rc.bottom = abd.rc.top + height;
        // SAFETY: `abd` has been adjusted by `ABM_QUERYPOS` and now commits via `ABM_SETPOS`.
        unsafe {
            SHAppBarMessage(ABM_SETPOS, &raw mut abd);
        }

        self.rect = abd.rc;
        (abd.rc.left, abd.rc.top, abd.rc.right, abd.rc.bottom)
    }

    /// Re-registers the `AppBar` (useful after `explorer.exe` restarts) and commits `desired`.
    pub fn ensure_registered_and_update(
        &mut self,
        desired: (i32, i32, i32, i32),
    ) -> (i32, i32, i32, i32) {
        let mut reg = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: self.callback_message,
            uEdge: ABE_TOP,
            ..Default::default()
        };
        // SAFETY: `ABM_NEW` returns 0 harmlessly if already registered, or re-registers after Explorer restart.
        let _ = unsafe { SHAppBarMessage(ABM_NEW, &raw mut reg) };
        self.registered = true;
        self.update_position(desired)
    }

    /// Returns the last committed `AppBar` rectangle `(left, top, right, bottom)`.
    pub const fn rect(&self) -> (i32, i32, i32, i32) {
        (
            self.rect.left,
            self.rect.top,
            self.rect.right,
            self.rect.bottom,
        )
    }
}

impl Drop for AppBarGuard {
    fn drop(&mut self) {
        if self.registered {
            let mut abd = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: self.hwnd,
                ..Default::default()
            };
            // SAFETY: `abd` is initialized with `cbSize` and the registered `HWND`.
            unsafe {
                SHAppBarMessage(ABM_REMOVE, &raw mut abd);
            }
            self.registered = false;
        }
    }
}

/// Windows 11 DWM system backdrop material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowBackdrop {
    None,
    Mica,
    Acrylic,
}

impl From<BackdropKind> for WindowBackdrop {
    fn from(value: BackdropKind) -> Self {
        match value {
            BackdropKind::Acrylic => Self::Acrylic,
            BackdropKind::Mica => Self::Mica,
            BackdropKind::Solid => Self::None,
        }
    }
}

impl WindowBackdrop {
    /// Returns the Win32 `DWM_SYSTEMBACKDROP_TYPE` value (`1` = None, `2` = Mica, `3` = Acrylic).
    const fn to_dwm_type(self) -> DWM_SYSTEMBACKDROP_TYPE {
        match self {
            Self::None => DWMSBT_NONE,
            Self::Mica => DWMSBT_MAINWINDOW,
            Self::Acrylic => DWMSBT_TRANSIENTWINDOW,
        }
    }

    /// Applies backdrop material, immersive dark mode, and corner preference to `hwnd`.
    pub fn apply(
        self,
        hwnd: HWND,
        dark_mode: bool,
        rounded_corners: bool,
    ) -> Result<(), Win32Error> {
        let dark = BOOL::from(dark_mode);
        // SAFETY: `dark` lives for the duration of the `DwmSetWindowAttribute` call.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                size_of::<BOOL>() as u32,
            )
        }
        .map_err(|e| Win32Error::api("DwmSetWindowAttribute(DWMWA_USE_IMMERSIVE_DARK_MODE)", e))?;

        let backdrop = self.to_dwm_type();
        // SAFETY: `backdrop` lives for the duration of the `DwmSetWindowAttribute` call.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&raw const backdrop).cast(),
                size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
            )
        }
        .map_err(|e| Win32Error::api("DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE)", e))?;

        let corner_pref: DWM_WINDOW_CORNER_PREFERENCE = if rounded_corners {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
        // SAFETY: `corner_pref` lives for the duration of the `DwmSetWindowAttribute` call.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner_pref).cast(),
                size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            )
        }
        .map_err(|e| Win32Error::api("DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE)", e))?;

        Ok(())
    }
}

/// Configures `hwnd` as a borderless, backdrop-free transparent overlay window
/// suitable for per-pixel alpha `DirectComposition` rendering.
///
/// Disables the Windows 11 system backdrop (`DWMSBT_NONE`), removes the DWM window
/// border (`DWMWA_COLOR_NONE`), disables automatic corner rounding (`DWMWCP_DONOTROUND`),
/// and extends the glass frame across the entire client area.
pub fn configure_transparent_overlay_window(hwnd: HWND) {
    let backdrop = DWMSBT_NONE;
    // SAFETY: `hwnd` is a valid window handle and `backdrop` lives for the call.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&raw const backdrop).cast(),
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
    };

    // `DWMWA_COLOR_NONE` (`0xFFFFFFFE`) suppresses the Windows 11 DWM border around the HWND.
    let border_none: u32 = 0xFFFF_FFFE;
    // SAFETY: `hwnd` is a valid window handle and `border_none` lives for the call.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const border_none).cast(),
            size_of::<u32>() as u32,
        )
    };

    let corner_pref = DWMWCP_DONOTROUND;
    // SAFETY: `hwnd` is a valid window handle and `corner_pref` lives for the call.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner_pref).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    };

    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    // SAFETY: `hwnd` is a valid window handle and `margins` lives for the call.
    let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &raw const margins) };
}

/// Moves `hwnd` offscreen to `(-32000, -32000)` when `offscreen` is `true`, or restores it
/// to `normal_rect` `(x, y, width, height)` when `false`.
///
/// Never calls `SW_HIDE`, avoiding focus and click-routing regressions on Windows.
pub fn move_offscreen(
    hwnd: HWND,
    offscreen: bool,
    normal_rect: (i32, i32, i32, i32),
) -> Result<(), Win32Error> {
    if offscreen {
        // SAFETY: `SetWindowPos` moves the window offscreen without activating or resizing it.
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                -32_000,
                -32_000,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| Win32Error::api("SetWindowPos(offscreen)", e))
    } else {
        let (x, y, width, height) = normal_rect;
        // SAFETY: `SetWindowPos` restores the window to `normal_rect` without stealing focus.
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .map_err(|e| Win32Error::api("SetWindowPos(restore)", e))
    }
}
