//! Wallpaper rotation helper using Win32 `SystemParametersInfoW`.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SystemParametersInfoW,
};

const SUPPORTED_EXTS: &[&str] = &["jpg", "jpeg", "png", "bmp", "webp"];

fn is_wallpaper_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| SUPPORTED_EXTS.iter().any(|s| s.eq_ignore_ascii_case(ext)))
}

fn collect_images(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if recursive {
                collect_images(&path, true, out);
            }
        } else if is_wallpaper_file(&path) {
            out.push(path);
        }
    }
}

/// Lists all supported wallpaper image paths inside `folder` in deterministic sorted order.
pub fn list_wallpapers(folder: &str, recursive: bool) -> Vec<PathBuf> {
    let root = Path::new(folder.trim());
    if !root.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    collect_images(root, recursive, &mut files);
    files.sort();
    files
}

fn current_wallpaper_path() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    // SAFETY: `buf` is a valid writable UTF-16 buffer of length `buf.len()`.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            windows::Win32::UI::WindowsAndMessaging::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    if !ok {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if end == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..end])))
}

/// Rotates the Windows desktop wallpaper to the next image in `folder`.
/// Returns the friendly display name of the newly applied wallpaper.
pub fn rotate_next(folder: &str, recursive: bool) -> Result<String, String> {
    let files = list_wallpapers(folder, recursive);
    if files.is_empty() {
        return Err(format!("No se encontraron fondos en: {folder}"));
    }

    let cur_norm = current_wallpaper_path().map(|p| p.to_string_lossy().to_ascii_lowercase());
    let next_idx = cur_norm
        .as_deref()
        .and_then(|cur| {
            files
                .iter()
                .position(|p| p.to_string_lossy().to_ascii_lowercase() == cur)
        })
        .map_or(0, |i| (i + 1) % files.len());

    let next_path = &files[next_idx];
    let wide: Vec<u16> = next_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: `wide` is a valid null-terminated UTF-16 path string for `SPI_SETDESKWALLPAPER`.
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr().cast_mut().cast()),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .map_err(|e| format!("SystemParametersInfoW failed: {e}"))?;

    let display = next_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Wallpaper")
        .to_owned();
    Ok(display)
}

/// Opens a native Windows folder picker dialog and returns the selected directory path.
pub fn pick_wallpaper_folder(initial: &str) -> Option<String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let escaped = initial.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $d.Description = 'Selecciona la carpeta de fondos de pantalla para Akita Shell'; \
         if (Test-Path '{escaped}') {{ $d.SelectedPath = '{escaped}' }}; \
         $top = New-Object System.Windows.Forms.Form; $top.TopMost = $true; \
         if ($d.ShowDialog($top) -eq 'OK') {{ Write-Output $d.SelectedPath }}"
    );
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let picked = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if picked.is_empty() {
        None
    } else {
        Some(picked)
    }
}
