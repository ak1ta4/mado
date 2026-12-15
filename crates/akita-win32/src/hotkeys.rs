//! Global hotkey specification parser and RAII `RegisterHotKey` registry.

use std::collections::HashSet;
use std::str::FromStr;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
    VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LEFT, VK_NEXT,
    VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_5, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD,
    VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};

use crate::error::Win32Error;

/// Parsed Win32 global hotkey specification (`modifiers`, `vk`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeySpec {
    pub modifiers: u32,
    pub vk: u32,
}

impl HotkeySpec {
    /// Parses a hotkey string such as `"Ctrl+Q"`, `"Ctrl+Alt+S"`, `"Ctrl+Alt+T"`, or `"Alt+Q"`.
    pub fn parse(spec: &str) -> Result<Self, Win32Error> {
        Self::parse_allow_unmodified(spec)
    }

    /// Parses a hotkey string, explicitly allowing modifier-less keys (such as `"h"`, `"left"`,
    /// `"escape"`, or `"enter"` used in `GlazeWM` binding modes like `resize`).
    pub fn parse_allow_unmodified(spec: &str) -> Result<Self, Win32Error> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err(Win32Error::InvalidHotkey(spec.to_owned()));
        }

        let mut modifiers = 0u32;
        let mut vk: Option<u32> = None;

        for raw_part in trimmed.split('+') {
            let token = raw_part.trim();
            if token.is_empty() {
                return Err(Win32Error::InvalidHotkey(spec.to_owned()));
            }

            let upper = token.to_ascii_uppercase();
            match upper.as_str() {
                "CTRL" | "CONTROL" => modifiers |= MOD_CONTROL.0,
                "ALT" => modifiers |= MOD_ALT.0,
                "SHIFT" => modifiers |= MOD_SHIFT.0,
                "WIN" | "SUPER" | "META" => modifiers |= MOD_WIN.0,
                _ => {
                    if vk.is_some() {
                        return Err(Win32Error::InvalidHotkey(spec.to_owned()));
                    }
                    vk = Some(
                        parse_virtual_key(&upper)
                            .ok_or_else(|| Win32Error::InvalidHotkey(spec.to_owned()))?,
                    );
                }
            }
        }

        let vk = vk.ok_or_else(|| Win32Error::InvalidHotkey(spec.to_owned()))?;
        Ok(Self { modifiers, vk })
    }
}

impl FromStr for HotkeySpec {
    type Err = Win32Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

fn parse_virtual_key(upper: &str) -> Option<u32> {
    if upper.len() == 1 {
        let b = upper.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(u32::from(b));
        }
    }

    if let Some(num_str) = upper.strip_prefix('F')
        && let Ok(n) = num_str.parse::<u32>()
        && (1..=24).contains(&n)
    {
        return Some(u32::from(VK_F1.0) + (n - 1));
    }

    let key = match upper {
        "SPACE" => VK_SPACE.0,
        "ENTER" | "RETURN" => VK_RETURN.0,
        "ESC" | "ESCAPE" => VK_ESCAPE.0,
        "TAB" => VK_TAB.0,
        "BACKSPACE" | "BACK" => VK_BACK.0,
        "DELETE" | "DEL" => VK_DELETE.0,
        "INSERT" | "INS" => VK_INSERT.0,
        "HOME" => VK_HOME.0,
        "END" => VK_END.0,
        "PAGEUP" | "PGUP" => VK_PRIOR.0,
        "PAGEDOWN" | "PGDN" => VK_NEXT.0,
        "UP" => VK_UP.0,
        "DOWN" => VK_DOWN.0,
        "LEFT" => VK_LEFT.0,
        "RIGHT" => VK_RIGHT.0,
        "PLUS" | "=" => VK_OEM_PLUS.0,
        "MINUS" | "-" => VK_OEM_MINUS.0,
        "COMMA" | "," => VK_OEM_COMMA.0,
        "PERIOD" | "." => VK_OEM_PERIOD.0,
        "SLASH" | "/" => VK_OEM_2.0,
        "BACKSLASH" | "\\" => VK_OEM_5.0,
        "SEMICOLON" | ";" => VK_OEM_1.0,
        "QUOTE" | "'" => VK_OEM_7.0,
        "TILDE" | "~" | "`" => VK_OEM_3.0,
        _ => return None,
    };

    Some(u32::from(key))
}

/// RAII registry for Win32 global hotkeys (`RegisterHotKey` / `UnregisterHotKey`).
#[derive(Debug)]
pub struct GlobalHotkeyRegistry {
    hwnd: Option<HWND>,
    registered_ids: HashSet<i32>,
}

impl GlobalHotkeyRegistry {
    /// Creates a new registry targeting `hwnd` (or the current thread message queue if `None`).
    pub fn new(hwnd: Option<HWND>) -> Self {
        Self {
            hwnd,
            registered_ids: HashSet::new(),
        }
    }

    /// Registers `spec` under `id`.
    pub fn register(&mut self, id: i32, spec: HotkeySpec) -> Result<(), Win32Error> {
        // SAFETY: `RegisterHotKey` registers a system-wide hotkey for `self.hwnd` (or thread).
        unsafe {
            RegisterHotKey(
                self.hwnd.unwrap_or_default(),
                id,
                HOT_KEY_MODIFIERS(spec.modifiers),
                spec.vk,
            )
        }
        .map_err(|e| Win32Error::api("RegisterHotKey", e))?;
        self.registered_ids.insert(id);
        Ok(())
    }

    /// Unregisters a previously registered hotkey `id`.
    pub fn unregister(&mut self, id: i32) -> Result<(), Win32Error> {
        if self.registered_ids.remove(&id) {
            // SAFETY: `id` was previously registered with `self.hwnd`.
            unsafe { UnregisterHotKey(self.hwnd.unwrap_or_default(), id) }
                .map_err(|e| Win32Error::api("UnregisterHotKey", e))?;
        }
        Ok(())
    }

    /// Unregisters all currently registered hotkeys in this registry.
    pub fn clear(&mut self) {
        for id in self.registered_ids.drain() {
            // SAFETY: Each `id` was registered via `RegisterHotKey` for `self.hwnd`.
            unsafe {
                let _ = UnregisterHotKey(self.hwnd.unwrap_or_default(), id);
            }
        }
    }
}

impl Drop for GlobalHotkeyRegistry {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_hotkeys() {
        let ctrl_q = HotkeySpec::parse("Ctrl+Q").expect("Ctrl+Q should parse");
        assert_eq!(ctrl_q.modifiers, MOD_CONTROL.0);
        assert_eq!(ctrl_q.vk, u32::from(b'Q'));

        let ctrl_alt_s = HotkeySpec::parse("Ctrl+Alt+S").expect("Ctrl+Alt+S should parse");
        assert_eq!(ctrl_alt_s.modifiers, MOD_CONTROL.0 | MOD_ALT.0);
        assert_eq!(ctrl_alt_s.vk, u32::from(b'S'));

        let ctrl_alt_t = HotkeySpec::parse("  ctrl + alt + t ").expect("Ctrl+Alt+T should parse");
        assert_eq!(ctrl_alt_t.modifiers, MOD_CONTROL.0 | MOD_ALT.0);
        assert_eq!(ctrl_alt_t.vk, u32::from(b'T'));

        let alt_q = HotkeySpec::parse("Alt+Q").expect("Alt+Q should parse");
        assert_eq!(alt_q.modifiers, MOD_ALT.0);
        assert_eq!(alt_q.vk, u32::from(b'Q'));

        let win_space = HotkeySpec::parse("Win+Space").expect("Win+Space should parse");
        assert_eq!(win_space.modifiers, MOD_WIN.0);
        assert_eq!(win_space.vk, u32::from(VK_SPACE.0));

        let shift_f12 = HotkeySpec::parse("Shift+F12").expect("Shift+F12 should parse");
        assert_eq!(shift_f12.modifiers, MOD_SHIFT.0);
        assert_eq!(shift_f12.vk, u32::from(VK_F1.0) + 11);
    }

    #[test]
    fn rejects_invalid_hotkeys() {
        assert!(HotkeySpec::parse("").is_err());
        assert!(HotkeySpec::parse("Ctrl+").is_err());
        assert!(HotkeySpec::parse("Ctrl+Alt").is_err());
        assert!(HotkeySpec::parse("Ctrl+A+B").is_err());
        assert!(HotkeySpec::parse("Ctrl+UnknownKey").is_err());
    }

    #[test]
    fn parses_glazewm_keybindings_and_unmodified_mode_keys() {
        let alt_h = HotkeySpec::parse("alt+h").expect("alt+h");
        assert_eq!(alt_h.modifiers, MOD_ALT.0);
        assert_eq!(alt_h.vk, u32::from(b'H'));

        let alt_shift_space = HotkeySpec::parse("alt+shift+space").expect("alt+shift+space");
        assert_eq!(alt_shift_space.modifiers, MOD_ALT.0 | MOD_SHIFT.0);
        assert_eq!(alt_shift_space.vk, u32::from(VK_SPACE.0));

        let passthrough_exit = HotkeySpec::parse("ctrl+alt+shift+f12").expect("ctrl+alt+shift+f12");
        assert_eq!(
            passthrough_exit.modifiers,
            MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0
        );
        assert_eq!(passthrough_exit.vk, u32::from(VK_F1.0) + 11);

        let alt_enter = HotkeySpec::parse("alt+enter").expect("alt+enter");
        assert_eq!(alt_enter.modifiers, MOD_ALT.0);
        assert_eq!(alt_enter.vk, u32::from(VK_RETURN.0));

        let ctrl_alt_z = HotkeySpec::parse("ctrl+alt+z").expect("ctrl+alt+z");
        assert_eq!(ctrl_alt_z.modifiers, MOD_CONTROL.0 | MOD_ALT.0);
        assert_eq!(ctrl_alt_z.vk, u32::from(b'Z'));

        let escape = HotkeySpec::parse_allow_unmodified("escape").expect("escape");
        assert_eq!(escape.modifiers, 0);
        assert_eq!(escape.vk, u32::from(VK_ESCAPE.0));

        let h_only = HotkeySpec::parse_allow_unmodified("h").expect("h");
        assert_eq!(h_only.modifiers, 0);
        assert_eq!(h_only.vk, u32::from(b'H'));

        let left_only = HotkeySpec::parse_allow_unmodified("left").expect("left");
        assert_eq!(left_only.modifiers, 0);
        assert_eq!(left_only.vk, u32::from(VK_LEFT.0));

        let enter_only = HotkeySpec::parse_allow_unmodified("enter").expect("enter");
        assert_eq!(enter_only.modifiers, 0);
        assert_eq!(enter_only.vk, u32::from(VK_RETURN.0));
    }
}
