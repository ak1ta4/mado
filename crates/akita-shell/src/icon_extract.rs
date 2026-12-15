//! Native Win32 `HICON` and file-path icon extraction to `data:image/png;base64,...`.

use std::mem::size_of;
use std::path::{Path, PathBuf};

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, WIN32_FIND_DATAW};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellLinkW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW,
    ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::{Interface, PCWSTR};

/// Extracts the clean shell icon (without `.lnk` shortcut arrow overlay) for an `.exe`, `.lnk`,
/// Steam URI (`steam://rungameid/<id>`), file, or folder as a PNG/JPEG data URL.
pub fn file_icon_data_url(path: &str) -> Option<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(appid) = trimmed.strip_prefix("steam://rungameid/") {
        return steam_game_icon_data_url(appid);
    }

    if Path::new(trimmed)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        && let Some(clean) = extract_clean_lnk_icon(trimmed)
    {
        return Some(clean);
    }

    shgetfileinfo_icon_data_url(trimmed)
}

fn shgetfileinfo_icon_data_url(path: &str) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info = SHFILEINFOW::default();
    // SAFETY: `wide` is null-terminated UTF-16 and `info` is a valid out-pointer.
    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&raw mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let out = hicon_to_png_data_url(info.hIcon);
    // SAFETY: `info.hIcon` was created by `SHGetFileInfoW` and must be destroyed.
    unsafe {
        let _ = DestroyIcon(info.hIcon);
    }
    out
}

fn extract_icon_from_module(module_path: &str, index: i32) -> Option<String> {
    let expanded = expand_env_vars(module_path);
    if !Path::new(&expanded).exists() {
        return None;
    }
    let wide: Vec<u16> = expanded.encode_utf16().chain(std::iter::once(0)).collect();
    let mut large = HICON::default();
    // SAFETY: `wide` is null-terminated UTF-16 and `large` is a valid out-pointer.
    let count = unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), index, Some(&raw mut large), None, 1) };
    if count == 0 || large.is_invalid() {
        return None;
    }
    let out = hicon_to_png_data_url(large);
    // SAFETY: `large` was created by `ExtractIconExW` and must be destroyed.
    unsafe {
        let _ = DestroyIcon(large);
    }
    out
}

fn expand_env_vars(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let var = &after[..end];
            if let Ok(val) = std::env::var(var) {
                out.push_str(&val);
            } else {
                out.push('%');
                out.push_str(var);
                out.push('%');
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

/// Resolves a `.lnk` shortcut via `IShellLinkW` and extracts its icon directly from the
/// icon resource or target `.exe`, completely avoiding Windows' blue shortcut arrow overlay.
fn extract_clean_lnk_icon(lnk_path: &str) -> Option<String> {
    // SAFETY: Initializes COM STA on this worker thread and releases all COM objects before uninit.
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> Option<String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let persist: IPersistFile = link.cast().ok()?;
            let wide: Vec<u16> = lnk_path.encode_utf16().chain(std::iter::once(0)).collect();
            persist.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;

            let mut icon_buf = [0u16; 512];
            let mut icon_idx = 0i32;
            if link.GetIconLocation(&mut icon_buf, &raw mut icon_idx).is_ok() {
                let end = icon_buf.iter().position(|&c| c == 0).unwrap_or(icon_buf.len());
                if end > 0 {
                    let loc = String::from_utf16_lossy(&icon_buf[..end]);
                    if let Some(png) = extract_icon_from_module(&loc, icon_idx) {
                        return Some(png);
                    }
                    let expanded = expand_env_vars(&loc);
                    if Path::new(&expanded).exists()
                        && let Some(png) = shgetfileinfo_icon_data_url(&expanded)
                    {
                        return Some(png);
                    }
                }
            }

            let mut target_buf = [0u16; 512];
            let mut find_data = WIN32_FIND_DATAW::default();
            if link
                .GetPath(&mut target_buf, &raw mut find_data, 0)
                .is_ok()
            {
                let end = target_buf
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(target_buf.len());
                if end > 0 {
                    let target = String::from_utf16_lossy(&target_buf[..end]);
                    if Path::new(&target).exists() {
                        return shgetfileinfo_icon_data_url(&target);
                    }
                }
            }
            None
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

fn steam_game_icon_data_url(appid: &str) -> Option<String> {
    let appid = appid.trim();
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut cache_dirs = Vec::new();
    for env_key in ["PROGRAMFILES(X86)", "PROGRAMFILES"] {
        if let Some(base) = std::env::var_os(env_key) {
            cache_dirs.push(
                PathBuf::from(base)
                    .join("Steam")
                    .join("appcache")
                    .join("librarycache"),
            );
        }
    }
    cache_dirs.push(PathBuf::from(
        r"C:\Program Files (x86)\Steam\appcache\librarycache",
    ));

    for dir in cache_dirs {
        if !dir.is_dir() {
            continue;
        }
        // Classic flat cache: <appid>_icon.jpg
        let flat = dir.join(format!("{appid}_icon.jpg"));
        if flat.is_file()
            && let Ok(bytes) = std::fs::read(&flat)
        {
            return Some(format!("data:image/jpeg;base64,{}", base64_encode(&bytes)));
        }
        // New Steam per-appid subdir: <appid>/<hash>.jpg (prefer smallest square icon)
        let sub = dir.join(appid);
        if sub.is_dir()
            && let Ok(entries) = std::fs::read_dir(&sub)
        {
            let mut best: Option<(u64, PathBuf)> = None;
            for e in entries.flatten() {
                let p = e.path();
                if p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("png"))
                    && let Ok(meta) = e.metadata()
                {
                    let len = meta.len();
                    if len > 512 && len < 150_000 {
                        let name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        // Skip wide headers/logos; prefer hash icons (hex filename)
                        if name.contains("header") || name.contains("library") || name.contains("logo") {
                            continue;
                        }
                        if best.as_ref().is_none_or(|(b_len, _)| len < *b_len) {
                            best = Some((len, p));
                        }
                    }
                }
            }
            if let Some((_, p)) = best
                && let Ok(bytes) = std::fs::read(&p)
            {
                let mime = if p
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                {
                    "image/png"
                } else {
                    "image/jpeg"
                };
                return Some(format!("data:{mime};base64,{}", base64_encode(&bytes)));
            }
        }
    }
    None
}

/// Converts a live Win32 `HICON` into a `data:image/png;base64,...` string without destroying `hicon`.
pub fn hicon_to_png_data_url(hicon: HICON) -> Option<String> {
    if hicon.is_invalid() {
        return None;
    }
    // SAFETY: All GDI handles obtained from `GetIconInfo` and `CreateCompatibleDC` are released
    // before returning.
    unsafe {
        let mut icon_info = ICONINFO::default();
        GetIconInfo(hicon, &raw mut icon_info).ok()?;

        let cleanup = |ii: &ICONINFO| {
            if !ii.hbmColor.is_invalid() {
                let _ = DeleteObject(ii.hbmColor);
            }
            if !ii.hbmMask.is_invalid() {
                let _ = DeleteObject(ii.hbmMask);
            }
        };

        if icon_info.hbmColor.is_invalid() {
            cleanup(&icon_info);
            return None;
        }

        let mut bmp = BITMAP::default();
        let got = GetObjectW(
            icon_info.hbmColor,
            i32::try_from(size_of::<BITMAP>()).unwrap_or(0),
            Some((&raw mut bmp).cast()),
        );
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            cleanup(&icon_info);
            return None;
        }

        let w = bmp.bmWidth as usize;
        let h = bmp.bmHeight as usize;
        if w > 256 || h > 256 {
            cleanup(&icon_info);
            return None;
        }

        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            cleanup(&icon_info);
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bmp.bmWidth,
                biHeight: -bmp.bmHeight, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bgra = vec![0u8; w * h * 4];
        let lines = GetDIBits(
            hdc,
            icon_info.hbmColor,
            0,
            h as u32,
            Some(bgra.as_mut_ptr().cast()),
            &raw mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(hdc);
        cleanup(&icon_info);

        if lines == 0 {
            return None;
        }

        // Convert BGRA -> RGBA and fix legacy all-zero alpha bitmaps.
        let any_alpha = bgra.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
        let mut rgba = Vec::with_capacity(bgra.len());
        for px in bgra.as_chunks::<4>().0 {
            let a = if any_alpha { px[3] } else { 255 };
            rgba.push(px[2]);
            rgba.push(px[1]);
            rgba.push(px[0]);
            rgba.push(a);
        }

        let png = encode_rgba_png(w as u32, h as u32, &rgba);
        Some(format!("data:image/png;base64,{}", base64_encode(&png)))
    }
}

/// Minimal, standards-compliant RGBA PNG encoder using uncompressed zlib stored blocks.
fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() + 128);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    // IHDR
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    write_png_chunk(&mut out, *b"IHDR", &ihdr);

    // Raw filtered scanlines (filter byte 0 = None per row)
    let stride = (width as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * (height as usize));
    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }

    // Wrap in zlib stream with uncompressed DEFLATE stored blocks (max 65535 bytes/block)
    let mut zlib = Vec::with_capacity(raw.len() + 16);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut offset = 0usize;
    while offset < raw.len() {
        let end = (offset + 65535).min(raw.len());
        let is_last = end == raw.len();
        let len = (end - offset) as u16;
        zlib.push(u8::from(is_last));
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..end]);
        offset = end;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    write_png_chunk(&mut out, *b"IDAT", &zlib);
    write_png_chunk(&mut out, *b"IEND", &[]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    crc = crc32_update(crc, &kind);
    crc = crc32_update(crc, data);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_png_signature() {
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128];
        let png = encode_rgba_png(2, 2, &rgba);
        assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert!(png.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]));
    }
}
