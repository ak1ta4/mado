//! Win32 system tray icon (`Shell_NotifyIconW`) with RAII cleanup on `Drop`.

use std::mem::size_of;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{HICON, IDI_APPLICATION, LoadIconW};
use windows::core::PCWSTR;

use crate::error::Win32Error;

/// RAII wrapper for a Win32 system tray icon (`Shell_NotifyIconW`).
#[derive(Debug)]
pub struct TrayIcon {
    hwnd: HWND,
    id: u32,
    callback_message: u32,
    hicon: HICON,
    tooltip: String,
    added: bool,
}

impl TrayIcon {
    /// Creates and registers a system tray icon with tooltip `"Mado"`.
    pub fn new_default(hwnd: HWND, callback_message: u32) -> Result<Self, Win32Error> {
        Self::new(hwnd, 1, callback_message, "Mado")
    }

    /// Creates and registers a system tray icon for `hwnd`.
    pub fn new(
        hwnd: HWND,
        id: u32,
        callback_message: u32,
        tooltip: &str,
    ) -> Result<Self, Win32Error> {
        // SAFETY: Loads the embedded executable icon (resource ID 1 from `winresource`),
        // falling back to `IDI_APPLICATION` if no custom icon resource is present.
        let hicon = unsafe {
            GetModuleHandleW(None)
                .ok()
                .and_then(|hinst| {
                    LoadIconW(hinst, PCWSTR(std::ptr::without_provenance(1))).ok()
                })
                .or_else(|| LoadIconW(None, IDI_APPLICATION).ok())
        }
        .ok_or_else(|| Win32Error::Message("LoadIconW failed".to_owned()))?;

        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: id,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: callback_message,
            hIcon: hicon,
            ..Default::default()
        };
        write_tooltip(&mut nid.szTip, tooltip);

        // SAFETY: `nid` is fully initialized with `cbSize` and valid `hWnd`.
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &raw const nid).as_bool() };
        if !ok {
            return Err(Win32Error::Message(
                "Shell_NotifyIconW(NIM_ADD) failed".to_owned(),
            ));
        }

        Ok(Self {
            hwnd,
            id,
            callback_message,
            hicon,
            tooltip: tooltip.to_owned(),
            added: true,
        })
    }

    /// Ensures the icon is registered with Explorer's tray (e.g. after `TaskbarCreated` or
    /// Explorer restart). Returns `true` if `NIM_ADD` succeeded, or leaves an already-present
    /// icon untouched without flicker.
    pub fn ensure_added(&mut self) -> bool {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: self.callback_message,
            hIcon: self.hicon,
            ..Default::default()
        };
        write_tooltip(&mut nid.szTip, &self.tooltip);

        // SAFETY: `nid` is fully initialized with `cbSize`, valid `hWnd`, and static `hIcon`.
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &raw const nid).as_bool() };
        if ok {
            self.added = true;
        }
        ok
    }

    /// Updates the tray icon tooltip text.
    pub fn set_tooltip(&mut self, tooltip: &str) -> Result<(), Win32Error> {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            uFlags: NIF_TIP,
            ..Default::default()
        };
        write_tooltip(&mut nid.szTip, tooltip);

        // SAFETY: `nid` is initialized with `cbSize`, `hWnd`, `uID`, and `NIF_TIP`.
        let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw const nid).as_bool() };
        if ok {
            tooltip.clone_into(&mut self.tooltip);
            Ok(())
        } else {
            Err(Win32Error::Message(
                "Shell_NotifyIconW(NIM_MODIFY) failed".to_owned(),
            ))
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: self.id,
                ..Default::default()
            };
            // SAFETY: `nid` identifies the tray icon registered in `TrayIcon::new`.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &raw const nid);
            }
            self.added = false;
        }
    }
}

fn write_tooltip(dst: &mut [u16; 128], text: &str) {
    dst.fill(0);
    for (slot, unit) in dst.iter_mut().take(127).zip(text.encode_utf16()) {
        *slot = unit;
    }
}
