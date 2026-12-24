//! Windows autostart registration via Task Scheduler (`Mado`).
//!
//! Because `mado.exe` embeds a `requireAdministrator` UAC manifest (so embedded GlazeWM can tile
//! elevated windows like Task Manager), Windows silently skips `HKCU\...\Run` and `Startup\*.lnk`
//! entries at sign-in. A per-user Task Scheduler logon task with `RunLevel Highest` launches Mado
//! reliably at sign-in with zero UAC prompt.
//!
//! Also cleans up any legacy `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Mado` entry and
//! `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Mado.lnk` shortcut so Mado never
//! launches twice on sign-in.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
};
use windows::core::PCWSTR;

use crate::error::Win32Error;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const TASK_NAME: &str = "Mado";
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const VALUE_NAME: &str = "Mado\0";

struct KeyGuard(HKEY);

impl Drop for KeyGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` was opened by `RegOpenKeyExW`.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn target_exe_path() -> Result<PathBuf, Win32Error> {
    let exe = std::env::current_exe()
        .map_err(|e| Win32Error::Message(format!("failed to resolve current exe path: {e}")))?;
    // If `mado.exe` was hot-rebuilt while running as `mado.old.exe`, register the real `mado.exe`.
    let candidate = exe.with_file_name("mado.exe");
    if candidate.exists() {
        Ok(candidate)
    } else {
        Ok(exe)
    }
}

fn legacy_startup_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|base| {
        PathBuf::from(base)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("Mado.lnk")
    })
}

fn cleanup_legacy_entries() {
    if let Some(lnk) = legacy_startup_shortcut_path()
        && lnk.exists()
    {
        let _ = fs::remove_file(lnk);
    }

    let subkey: Vec<u16> = RUN_SUBKEY.encode_utf16().collect();
    let value_name: Vec<u16> = VALUE_NAME.encode_utf16().collect();
    let mut hkey = HKEY::default();
    // SAFETY: `subkey` is null-terminated UTF-16 and `hkey` is a valid out-pointer.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &raw mut hkey,
        )
    };
    if status.is_ok() {
        let _guard = KeyGuard(hkey);
        // SAFETY: `value_name` is null-terminated UTF-16 and `hkey` is open with `KEY_SET_VALUE`.
        let del = unsafe { RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr())) };
        let _ = del == ERROR_FILE_NOT_FOUND;
    }
}

/// Returns `true` if the `Mado` logon scheduled task currently exists.
pub fn is_autostart_enabled() -> bool {
    Command::new("schtasks.exe")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Enables or disables starting Mado automatically when the current Windows user signs in.
///
/// Uses an elevated (`Highest`) interactive logon task in Windows Task Scheduler so `mado.exe`
/// starts silently without UAC prompts despite its `requireAdministrator` manifest.
pub fn set_autostart(enabled: bool) -> Result<(), Win32Error> {
    if enabled {
        let exe = target_exe_path()?;
        let exe_dir = exe
            .parent()
            .map_or_else(String::new, |p| p.display().to_string());
        let exe_ps = exe.display().to_string().replace('\'', "''");
        let dir_ps = exe_dir.replace('\'', "''");

        let script = format!(
            "$ErrorActionPreference='Stop'; \
             $action = New-ScheduledTaskAction -Execute '{exe_ps}' -WorkingDirectory '{dir_ps}'; \
             $trigger = New-ScheduledTaskTrigger -AtLogOn -User \"$env:USERDOMAIN\\$env:USERNAME\"; \
             $principal = New-ScheduledTaskPrincipal -UserId \"$env:USERDOMAIN\\$env:USERNAME\" -LogonType Interactive -RunLevel Highest; \
             $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew; \
             Register-ScheduledTask -TaskName '{TASK_NAME}' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null"
        );

        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| Win32Error::Message(format!("failed to invoke powershell: {e}")))?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(Win32Error::Message(format!(
                "failed to register autostart task: {stderr}"
            )));
        }
    } else {
        let out = Command::new("schtasks.exe")
            .args(["/Delete", "/F", "/TN", TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| Win32Error::Message(format!("failed to invoke schtasks: {e}")))?;

        if !out.status.success() && is_autostart_enabled() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(Win32Error::Message(format!(
                "failed to delete autostart task: {stderr}"
            )));
        }
    }

    cleanup_legacy_entries();
    Ok(())
}
