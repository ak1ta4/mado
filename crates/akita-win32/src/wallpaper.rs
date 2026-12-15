//! Windows desktop wallpaper path lookup and lightweight RGB pixel sampling.

use std::path::{Path, PathBuf};

use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat};
use windows::Storage::{FileAccessMode, StorageFile};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
    RegQueryValueExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::HSTRING;
use windows::core::PCWSTR;

/// Reads the current Windows desktop wallpaper path from `HKCU\Control Panel\Desktop\WallPaper`,
/// falling back to `SystemParametersInfoW(SPI_GETDESKWALLPAPER)`.
pub fn read_current_wallpaper_path() -> Option<PathBuf> {
    if let Some(path) = read_wallpaper_from_registry()
        && path.exists()
    {
        return Some(path);
    }

    let mut buf = [0u16; 512];
    // SAFETY: `buf` is a valid mutable UTF-16 buffer of length `buf.len()`.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_ok() {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if end > 0 {
            let path = PathBuf::from(String::from_utf16_lossy(&buf[..end]));
            if path.exists() {
                return Some(path);
            }
        }
    }

    None
}

struct KeyGuard(HKEY);

impl Drop for KeyGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` was opened by `RegOpenKeyExW`.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

struct UninitGuard(bool);

impl Drop for UninitGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Balances `CoInitializeEx` on this thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn read_wallpaper_from_registry() -> Option<PathBuf> {
    let subkey: Vec<u16> = "Control Panel\\Desktop\0".encode_utf16().collect();
    let value_name: Vec<u16> = "WallPaper\0".encode_utf16().collect();
    let mut hkey = HKEY::default();

    // SAFETY: `subkey` is null-terminated UTF-16 and `hkey` is a valid out-pointer.
    let open_status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &raw mut hkey,
        )
    };
    if open_status.is_err() {
        return None;
    }

    let _guard = KeyGuard(hkey);

    let mut reg_type = REG_VALUE_TYPE::default();
    let mut byte_len: u32 = 0;
    // SAFETY: Querying required buffer size with `lpData = None`.
    let size_status = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&raw mut reg_type),
            None,
            Some(&raw mut byte_len),
        )
    };
    if size_status.is_err() || reg_type != REG_SZ || byte_len < 2 {
        return None;
    }

    let mut buf = vec![0u8; byte_len as usize];
    // SAFETY: `buf` is allocated with `byte_len` bytes matching `RegQueryValueExW`.
    let read_status = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&raw mut reg_type),
            Some(buf.as_mut_ptr()),
            Some(&raw mut byte_len),
        )
    };
    if read_status.is_err() {
        return None;
    }

    let u16_len = (byte_len as usize) / 2;
    let mut wide = Vec::with_capacity(u16_len);
    for &chunk in buf[..u16_len * 2].as_chunks::<2>().0 {
        wide.push(u16::from_le_bytes(chunk));
    }
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    if end == 0 {
        return None;
    }

    Some(PathBuf::from(String::from_utf16_lossy(&wide[..end])))
}

/// Samples up to `max_samples` RGB `[u8; 3]` pixels from the current Windows wallpaper
/// for `akita_core::theme::extract_adaptive_palette`.
///
/// Returns an empty vector if no wallpaper is set or the image cannot be decoded.
pub fn sample_wallpaper_rgb(max_samples: usize) -> Vec<[u8; 3]> {
    let Some(path) = read_current_wallpaper_path() else {
        return Vec::new();
    };
    sample_image_rgb(&path, max_samples)
}

/// Samples up to `max_samples` RGB `[u8; 3]` pixels from an image file at `path`.
pub fn sample_image_rgb(path: &Path, max_samples: usize) -> Vec<[u8; 3]> {
    if max_samples == 0 || !path.exists() {
        return Vec::new();
    }
    let path_owned = path.to_path_buf();
    std::thread::spawn(move || decode_and_sample(&path_owned, max_samples))
        .join()
        .unwrap_or_default()
}

fn decode_and_sample(path: &Path, max_samples: usize) -> Vec<[u8; 3]> {
    // SAFETY: Initializes COM MTA on this worker thread for WinRT imaging APIs.
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let should_uninit = hr.is_ok();
    if hr.is_err() && hr != RPC_E_CHANGED_MODE {
        return Vec::new();
    }

    let _guard = UninitGuard(should_uninit);

    let path_hstr = HSTRING::from(path.as_os_str());
    let Ok(file_op) = StorageFile::GetFileFromPathAsync(&path_hstr) else {
        return Vec::new();
    };
    let Ok(file) = file_op.get() else {
        return Vec::new();
    };
    let Ok(stream_op) = file.OpenAsync(FileAccessMode::Read) else {
        return Vec::new();
    };
    let Ok(stream) = stream_op.get() else {
        return Vec::new();
    };
    let Ok(decoder_op) = BitmapDecoder::CreateAsync(&stream) else {
        return Vec::new();
    };
    let Ok(decoder) = decoder_op.get() else {
        return Vec::new();
    };

    let Ok(pixel_op) = decoder.GetPixelDataTransformedAsync(
        BitmapPixelFormat::Rgba8,
        BitmapAlphaMode::Ignore,
        None,
        windows::Graphics::Imaging::ExifOrientationMode::IgnoreExifOrientation,
        windows::Graphics::Imaging::ColorManagementMode::DoNotColorManage,
    ) else {
        return Vec::new();
    };
    let Ok(pixel_provider) = pixel_op.get() else {
        return Vec::new();
    };
    let Ok(pixels) = pixel_provider.DetachPixelData() else {
        return Vec::new();
    };

    let raw = pixels.as_slice();
    let total_pixels = raw.len() / 4;
    if total_pixels == 0 {
        return Vec::new();
    }

    let step = (total_pixels / max_samples).max(1);
    let mut out = Vec::with_capacity(max_samples.min(total_pixels));
    let mut idx = 0;
    while idx < total_pixels && out.len() < max_samples {
        let base = idx * 4;
        out.push([raw[base], raw[base + 1], raw[base + 2]]);
        idx += step;
    }
    out
}
