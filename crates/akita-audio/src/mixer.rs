//! Windows `CoreAudio` device enumeration, mixer control, and `SoundSwitch` cycling.

use std::path::Path;

use akita_core::state::{AudioDeviceInfo, AudioSessionInfo, AudioState};
use tracing::debug;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionControl2, IAudioSessionEnumerator,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_core::{Interface, PWSTR};

use crate::error::AudioError;
use crate::policy_config::{ComGuard, set_default_endpoint_all_roles};

/// Converts a `0..=100` percentage to a clamped `0.0..=1.0` scalar.
#[inline]
pub fn percent_to_scalar(percent: u8) -> f32 {
    f32::from(percent.min(100)) / 100.0
}

/// Converts a `0.0..=1.0` scalar to a clamped `0..=100` percentage.
#[inline]
pub fn scalar_to_percent(scalar: f32) -> u8 {
    let clamped = scalar.clamp(0.0, 1.0);
    (clamped * 100.0).round() as u8
}

fn device_matches_allowlist(dev: &AudioDeviceInfo, allowed: &[String]) -> bool {
    let name_lower = dev.name.to_ascii_lowercase();
    let id_lower = dev.id.to_ascii_lowercase();
    allowed.iter().any(|entry| {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            return false;
        }
        let needle = trimmed.to_ascii_lowercase();
        name_lower.contains(&needle) || id_lower.contains(&needle)
    })
}

/// Filters `devices` by `allowed` using a case-insensitive substring match on `name` or `id`.
///
/// If `allowed` is empty, all `devices` are returned unchanged.
pub fn filter_devices_by_allowlist(
    devices: Vec<AudioDeviceInfo>,
    allowed: &[String],
) -> Vec<AudioDeviceInfo> {
    if allowed.is_empty() {
        return devices;
    }
    devices
        .into_iter()
        .filter(|dev| device_matches_allowlist(dev, allowed))
        .collect()
}

/// Pure `SoundSwitch` selection logic: chooses the next output device to activate.
///
/// If `allowed` is non-empty, only devices matching `allowed` (case-insensitive substring match
/// on `name` or `id`) are considered, with no fallback to disallowed devices.
pub fn select_next_device<'a>(
    devices: &'a [AudioDeviceInfo],
    allowed: &[String],
) -> Option<&'a AudioDeviceInfo> {
    if devices.is_empty() {
        return None;
    }

    let candidates: Vec<&AudioDeviceInfo> = if allowed.is_empty() {
        devices.iter().collect()
    } else {
        devices
            .iter()
            .filter(|dev| device_matches_allowlist(dev, allowed))
            .collect()
    };

    if candidates.is_empty() {
        return None;
    }

    let current_idx = candidates.iter().position(|dev| dev.is_default);
    let next_idx = match current_idx {
        Some(idx) => (idx + 1) % candidates.len(),
        None => 0,
    };

    candidates.get(next_idx).copied()
}

/// Manages Windows `CoreAudio` endpoints, master volume, `SoundSwitch` cycling, and per-app sessions.
#[derive(Debug, Default, Clone, Copy)]
pub struct AudioManager;

impl AudioManager {
    /// Creates a new `AudioManager`.
    pub fn new() -> Self {
        Self
    }

    /// Lists all active audio output (render) devices.
    pub fn list_render_devices(&self) -> Result<Vec<AudioDeviceInfo>, AudioError> {
        list_devices_for_flow(eRender)
    }

    /// Lists all active audio input (capture) devices.
    pub fn list_capture_devices(&self) -> Result<Vec<AudioDeviceInfo>, AudioError> {
        list_devices_for_flow(eCapture)
    }

    /// Returns `(volume_percent, is_muted)` for the default render endpoint.
    pub fn get_master_volume(&self) -> Result<(u8, bool), AudioError> {
        let _com = ComGuard::init()?;
        let enumerator = create_device_enumerator()?;
        let device = default_render_device(&enumerator)?;
        let endpoint = activate_endpoint_volume(&device)?;

        // SAFETY: `endpoint` is a valid `IAudioEndpointVolume` COM pointer.
        let scalar = unsafe { endpoint.GetMasterVolumeLevelScalar()? };
        // SAFETY: `endpoint` is a valid `IAudioEndpointVolume` COM pointer.
        let muted = unsafe { endpoint.GetMute()? }.as_bool();

        Ok((scalar_to_percent(scalar), muted))
    }

    /// Sets the master volume (`0..=100`) on the default render endpoint.
    pub fn set_master_volume(&self, percent: u8) -> Result<(), AudioError> {
        let _com = ComGuard::init()?;
        let enumerator = create_device_enumerator()?;
        let device = default_render_device(&enumerator)?;
        let endpoint = activate_endpoint_volume(&device)?;
        let scalar = percent_to_scalar(percent);

        // SAFETY: `endpoint` is a valid `IAudioEndpointVolume` COM pointer and `null()`
        // is documented as valid for `pguidEventContext`.
        unsafe { endpoint.SetMasterVolumeLevelScalar(scalar, std::ptr::null())? };
        Ok(())
    }

    /// Toggles the mute state of the default render endpoint and returns the new mute state.
    pub fn toggle_master_mute(&self) -> Result<bool, AudioError> {
        let _com = ComGuard::init()?;
        let enumerator = create_device_enumerator()?;
        let device = default_render_device(&enumerator)?;
        let endpoint = activate_endpoint_volume(&device)?;

        // SAFETY: `endpoint` is a valid `IAudioEndpointVolume` COM pointer.
        let currently_muted = unsafe { endpoint.GetMute()? }.as_bool();
        let new_muted = !currently_muted;
        // SAFETY: `endpoint` is a valid `IAudioEndpointVolume` COM pointer.
        unsafe { endpoint.SetMute(new_muted, std::ptr::null())? };
        Ok(new_muted)
    }

    /// Lists active render devices filtered by `allowed`.
    pub fn list_render_devices_filtered(
        &self,
        allowed: &[String],
    ) -> Result<Vec<AudioDeviceInfo>, AudioError> {
        let devices = self.list_render_devices()?;
        Ok(filter_devices_by_allowlist(devices, allowed))
    }

    /// Cycles the default output device (`SoundSwitch`).
    ///
    /// When `allowed` is non-empty, cycles ONLY through matching active render devices (by
    /// case-insensitive substring match on `name` or `id`); otherwise cycles through all active
    /// render devices.
    pub fn cycle_output_device(&self, allowed: &[String]) -> Result<AudioDeviceInfo, AudioError> {
        let devices = self.list_render_devices_filtered(allowed)?;
        let next = select_next_device(&devices, allowed).ok_or(AudioError::NoDeviceFound)?;
        set_default_endpoint_all_roles(&next.id)?;
        let mut updated = next.clone();
        updated.is_default = true;
        Ok(updated)
    }

    /// Lists active per-application audio sessions on the default render endpoint.
    pub fn list_audio_sessions(&self) -> Result<Vec<AudioSessionInfo>, AudioError> {
        let _com = ComGuard::init()?;
        let enumerator = create_device_enumerator()?;
        let device = default_render_device(&enumerator)?;
        let session_enumerator = get_session_enumerator(&device)?;

        // SAFETY: `session_enumerator` is a valid `IAudioSessionEnumerator` COM pointer.
        let count = unsafe { session_enumerator.GetCount()? };
        let mut sessions = Vec::with_capacity(count.max(0) as usize);

        for idx in 0..count {
            // SAFETY: `idx` is within `0..count` returned by `GetCount`.
            let Ok(control) = (unsafe { session_enumerator.GetSession(idx) }) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(simple_vol) = control.cast::<ISimpleAudioVolume>() else {
                continue;
            };

            // SAFETY: `control2` is a valid `IAudioSessionControl2` COM pointer.
            let pid = unsafe { control2.GetProcessId() }.unwrap_or(0);
            // SAFETY: `simple_vol` is a valid `ISimpleAudioVolume` COM pointer.
            let scalar = unsafe { simple_vol.GetMasterVolume() }.unwrap_or(1.0);
            // SAFETY: `simple_vol` is a valid `ISimpleAudioVolume` COM pointer.
            let is_muted = unsafe { simple_vol.GetMute() }
                .is_ok_and(windows::Win32::Foundation::BOOL::as_bool);

            let app_name = if pid == 0 {
                "System Sounds".to_string()
            } else {
                resolve_process_name(pid).unwrap_or_else(|| {
                    // SAFETY: `control2` is a valid `IAudioSessionControl2` COM pointer.
                    unsafe { control2.GetDisplayName() }
                        .ok()
                        .and_then(pwstr_to_string_and_free)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("PID {pid}"))
                })
            };

            sessions.push(AudioSessionInfo {
                pid,
                app_name,
                volume_percent: scalar_to_percent(scalar),
                is_muted,
            });
        }

        Ok(sessions)
    }

    /// Sets the volume (`0..=100`) for all audio sessions belonging to `pid`.
    pub fn set_session_volume(&self, pid: u32, volume_percent: u8) -> Result<(), AudioError> {
        let _com = ComGuard::init()?;
        let enumerator = create_device_enumerator()?;
        let device = default_render_device(&enumerator)?;
        let session_enumerator = get_session_enumerator(&device)?;
        let scalar = percent_to_scalar(volume_percent);

        // SAFETY: `session_enumerator` is a valid `IAudioSessionEnumerator` COM pointer.
        let count = unsafe { session_enumerator.GetCount()? };
        let mut matched = false;

        for idx in 0..count {
            // SAFETY: `idx` is within `0..count`.
            let Ok(control) = (unsafe { session_enumerator.GetSession(idx) }) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            // SAFETY: `control2` is a valid `IAudioSessionControl2`.
            if unsafe { control2.GetProcessId() }.unwrap_or(0) != pid {
                continue;
            }
            if let Ok(simple_vol) = control.cast::<ISimpleAudioVolume>() {
                // SAFETY: `simple_vol` is a valid `ISimpleAudioVolume`.
                unsafe { simple_vol.SetMasterVolume(scalar, std::ptr::null())? };
                matched = true;
            }
        }

        if matched {
            Ok(())
        } else {
            Err(AudioError::SessionNotFound(pid))
        }
    }

    /// Toggles the mute state for all audio sessions belonging to `pid`.
    pub fn toggle_session_mute(&self, pid: u32) -> Result<bool, AudioError> {
        let _com = ComGuard::init()?;
        let enumerator = create_device_enumerator()?;
        let device = default_render_device(&enumerator)?;
        let session_enumerator = get_session_enumerator(&device)?;

        // SAFETY: `session_enumerator` is a valid `IAudioSessionEnumerator` COM pointer.
        let count = unsafe { session_enumerator.GetCount()? };
        let mut new_mute_state = None;

        for idx in 0..count {
            // SAFETY: `idx` is within `0..count`.
            let Ok(control) = (unsafe { session_enumerator.GetSession(idx) }) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            // SAFETY: `control2` is a valid `IAudioSessionControl2`.
            if unsafe { control2.GetProcessId() }.unwrap_or(0) != pid {
                continue;
            }
            if let Ok(simple_vol) = control.cast::<ISimpleAudioVolume>() {
                let target_mute = if let Some(m) = new_mute_state {
                    m
                } else {
                    // SAFETY: `simple_vol` is a valid `ISimpleAudioVolume`.
                    let currently_muted = unsafe { simple_vol.GetMute()? }.as_bool();
                    let next = !currently_muted;
                    new_mute_state = Some(next);
                    next
                };
                // SAFETY: `simple_vol` is a valid `ISimpleAudioVolume`.
                unsafe { simple_vol.SetMute(target_mute, std::ptr::null())? };
            }
        }

        new_mute_state.ok_or(AudioError::SessionNotFound(pid))
    }

    /// Captures a full `AudioState` snapshot, gracefully degrading if no audio device is present.
    pub fn snapshot(&self) -> AudioState {
        self.snapshot_filtered(&[])
    }

    /// Captures an `AudioState` snapshot with render devices filtered by `allowed`.
    pub fn snapshot_filtered(&self, allowed: &[String]) -> AudioState {
        let (master_volume_percent, master_muted) = match self.get_master_volume() {
            Ok(v) => v,
            Err(err) => {
                debug!(?err, "failed to read master audio volume");
                (0, false)
            }
        };

        let devices = match self.list_render_devices_filtered(allowed) {
            Ok(devs) => devs,
            Err(err) => {
                debug!(?err, "failed to list render devices");
                Vec::new()
            }
        };

        let active_device_name = devices
            .iter()
            .find(|d| d.is_default)
            .map_or_default(|d| d.name.clone());

        let sessions = match self.list_audio_sessions() {
            Ok(sess) => sess,
            Err(err) => {
                debug!(?err, "failed to list audio sessions");
                Vec::new()
            }
        };

        AudioState {
            master_volume_percent,
            master_muted,
            active_device_name,
            devices,
            sessions,
        }
    }
}

fn create_device_enumerator() -> Result<IMMDeviceEnumerator, AudioError> {
    // SAFETY: COM is initialized via `ComGuard`, and `MMDeviceEnumerator` is a documented
    // Windows CoreAudio coclass implementing `IMMDeviceEnumerator`.
    Ok(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? })
}

fn default_render_device(enumerator: &IMMDeviceEnumerator) -> Result<IMMDevice, AudioError> {
    // SAFETY: `enumerator` is a valid `IMMDeviceEnumerator` COM pointer.
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .map_err(|_| AudioError::NoDeviceFound)
}

fn activate_endpoint_volume(device: &IMMDevice) -> Result<IAudioEndpointVolume, AudioError> {
    // SAFETY: `device` is a valid `IMMDevice` COM pointer.
    Ok(unsafe { device.Activate(CLSCTX_ALL, None)? })
}

fn get_session_enumerator(device: &IMMDevice) -> Result<IAudioSessionEnumerator, AudioError> {
    // SAFETY: `device` is a valid `IMMDevice` COM pointer.
    let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None)? };
    // SAFETY: `manager` is a valid `IAudioSessionManager2` COM pointer.
    Ok(unsafe { manager.GetSessionEnumerator()? })
}

fn list_devices_for_flow(flow: EDataFlow) -> Result<Vec<AudioDeviceInfo>, AudioError> {
    let _com = ComGuard::init()?;
    let enumerator = create_device_enumerator()?;

    // SAFETY: `enumerator` is a valid `IMMDeviceEnumerator`.
    let default_id = unsafe { enumerator.GetDefaultAudioEndpoint(flow, eConsole) }
        .ok()
        .and_then(|dev| device_id(&dev).ok());

    // SAFETY: `enumerator` is a valid `IMMDeviceEnumerator`.
    let collection = unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)? };
    // SAFETY: `collection` is a valid `IMMDeviceCollection`.
    let count = unsafe { collection.GetCount()? };

    let mut devices = Vec::with_capacity(count as usize);
    for idx in 0..count {
        // SAFETY: `idx` is within `0..count`.
        let Ok(device) = (unsafe { collection.Item(idx) }) else {
            continue;
        };
        let Ok(id) = device_id(&device) else {
            continue;
        };
        let name = device_friendly_name(&device).unwrap_or_else(|| id.clone());
        let is_default = default_id.as_deref() == Some(id.as_str());

        let (volume_percent, is_muted) = match activate_endpoint_volume(&device) {
            Ok(ep) => {
                // SAFETY: `ep` is a valid `IAudioEndpointVolume`.
                let scalar = unsafe { ep.GetMasterVolumeLevelScalar() }.unwrap_or(1.0);
                // SAFETY: `ep` is a valid `IAudioEndpointVolume`.
                let muted =
                    unsafe { ep.GetMute() }.is_ok_and(windows::Win32::Foundation::BOOL::as_bool);
                (scalar_to_percent(scalar), muted)
            }
            Err(_) => (100, false),
        };

        devices.push(AudioDeviceInfo {
            id,
            name,
            is_default,
            is_muted,
            volume_percent,
        });
    }

    Ok(devices)
}

fn device_id(device: &IMMDevice) -> Result<String, AudioError> {
    // SAFETY: `device` is a valid `IMMDevice` COM pointer.
    let pwstr = unsafe { device.GetId()? };
    pwstr_to_string_and_free(pwstr).ok_or(AudioError::NoDeviceFound)
}

fn device_friendly_name(device: &IMMDevice) -> Option<String> {
    // SAFETY: `device` is a valid `IMMDevice` COM pointer.
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    // SAFETY: `store` is a valid `IPropertyStore` and `PKEY_Device_FriendlyName` is a valid key.
    let mut prop = unsafe { store.GetValue(&PKEY_Device_FriendlyName) }.ok()?;
    // SAFETY: `prop` is a valid initialized `PROPVARIANT`; `PropVariantToStringAlloc` allocates
    // a `PWSTR` freed via `CoTaskMemFree`.
    let pwstr = unsafe { PropVariantToStringAlloc(&raw const prop) }.ok();
    // Explicitly drop `prop` (which calls `PropVariantClear` in `windows` 0.58).
    let _ = &mut prop;
    pwstr.and_then(pwstr_to_string_and_free)
}

fn pwstr_to_string_and_free(pwstr: PWSTR) -> Option<String> {
    if pwstr.is_null() {
        return None;
    }
    // SAFETY: `pwstr` is a non-null COM-allocated UTF-16 string pointer; `to_string` reads up to
    // the null terminator and `CoTaskMemFree` frees the COM allocation afterward.
    let result = unsafe { pwstr.to_string() }.ok();
    // SAFETY: `pwstr` was allocated by a COM allocator (`IMMDevice::GetId`, `PropVariantToStringAlloc`, etc.).
    unsafe { CoTaskMemFree(Some(pwstr.as_ptr().cast())) };
    result
}

/// RAII wrapper for a Win32 `HANDLE`.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an open Win32 handle owned by this wrapper.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

fn resolve_process_name(pid: u32) -> Option<String> {
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is safe for any PID.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let owned = OwnedHandle(handle);

    let mut buffer = [0u16; 260];
    let mut size = buffer.len() as u32;
    // SAFETY: `owned.0` is a valid process handle and `buffer` has capacity `size`.
    unsafe {
        QueryFullProcessImageNameW(
            owned.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &raw mut size,
        )
    }
    .ok()?;

    let full_path = String::from_utf16_lossy(&buffer[..size as usize]);
    let file_name = Path::new(&full_path)
        .file_stem()
        .or_else(|| Path::new(&full_path).file_name())
        .and_then(|s| s.to_str())?;
    Some(file_name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_devices() -> Vec<AudioDeviceInfo> {
        vec![
            AudioDeviceInfo {
                id: "{dev-1}".to_string(),
                name: "Speakers (Realtek)".to_string(),
                is_default: true,
                is_muted: false,
                volume_percent: 50,
            },
            AudioDeviceInfo {
                id: "{dev-2}".to_string(),
                name: "Headphones (HyperX)".to_string(),
                is_default: false,
                is_muted: false,
                volume_percent: 80,
            },
            AudioDeviceInfo {
                id: "{dev-3}".to_string(),
                name: "Monitor (HDMI)".to_string(),
                is_default: false,
                is_muted: true,
                volume_percent: 100,
            },
        ]
    }

    #[test]
    fn volume_clamping_and_conversion() {
        assert_eq!(percent_to_scalar(0), 0.0);
        assert_eq!(percent_to_scalar(50), 0.5);
        assert_eq!(percent_to_scalar(100), 1.0);
        assert_eq!(percent_to_scalar(255), 1.0);

        assert_eq!(scalar_to_percent(-0.5), 0);
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.496), 50);
        assert_eq!(scalar_to_percent(1.0), 100);
        assert_eq!(scalar_to_percent(1.5), 100);
    }

    #[test]
    fn cycle_all_devices_wraps_around() {
        let devices = sample_devices();
        let next = select_next_device(&devices, &[]).unwrap();
        assert_eq!(next.id, "{dev-2}");

        // When last device is default, wraps to first.
        let mut wrapped = devices;
        wrapped[0].is_default = false;
        wrapped[2].is_default = true;
        let next = select_next_device(&wrapped, &[]).unwrap();
        assert_eq!(next.id, "{dev-1}");
    }

    #[test]
    fn cycle_allowlist_filters_without_fallback() {
        let devices = sample_devices();
        let allowed = vec!["Speakers (Realtek)".to_string(), "{dev-3}".to_string()];
        let next = select_next_device(&devices, &allowed).unwrap();
        assert_eq!(next.id, "{dev-3}");

        // Non-matching allowlist does not fall back to disallowed devices.
        let unknown = vec!["Nonexistent Device".to_string()];
        assert!(select_next_device(&devices, &unknown).is_none());

        assert!(select_next_device(&[], &allowed).is_none());
    }

    #[test]
    fn filter_devices_by_allowlist_and_cycle_only_allowed() {
        let devices = vec![
            AudioDeviceInfo {
                id: "{fiio}".to_string(),
                name: "Altavoces (FiiO K11)".to_string(),
                is_default: true,
                volume_percent: 80,
                is_muted: false,
            },
            AudioDeviceInfo {
                id: "{hdmi}".to_string(),
                name: "Monitor HDMI (NVIDIA High Definition Audio)".to_string(),
                is_default: false,
                volume_percent: 100,
                is_muted: false,
            },
            AudioDeviceInfo {
                id: "{optical}".to_string(),
                name: "Salida digital (High Definition Audio Device)".to_string(),
                is_default: false,
                volume_percent: 50,
                is_muted: false,
            },
        ];

        let allowed = vec!["FiiO K11".to_string(), "Salida digital".to_string()];
        let filtered = filter_devices_by_allowlist(devices.clone(), &allowed);
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].id, "{fiio}");
        assert_eq!(filtered[1].id, "{optical}");

        // Cycling switches only between FiiO K11 and Salida digital, never HDMI.
        let next = select_next_device(&devices, &allowed).unwrap();
        assert_eq!(next.id, "{optical}");

        let mut flipped = devices;
        flipped[0].is_default = false;
        flipped[2].is_default = true;
        let back = select_next_device(&flipped, &allowed).unwrap();
        assert_eq!(back.id, "{fiio}");
    }

    #[test]
    fn headless_smoke_snapshot_does_not_panic() {
        let mgr = AudioManager::new();
        let state = mgr.snapshot();
        // Either succeeds with real devices or degrades gracefully on headless CI.
        assert!(state.master_volume_percent <= 100);
    }
}
