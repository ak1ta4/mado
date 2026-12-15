//! Undocumented Windows `IPolicyConfig` COM wrapper for `SoundSwitch` endpoint switching.

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_core::{GUID, PCWSTR};

use crate::error::AudioError;

/// `CLSID_CPolicyConfigClient` (`{870af99c-171d-4f9e-af0d-e63df40c2bc9}`).
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870a_f99c_171d_4f9e_af0d_e63d_f40c_2bc9);

mod com {
    #![allow(clippy::transmute_ptr_to_ptr)]

    use core::ffi::c_void;
    use windows::Win32::Media::Audio::ERole;
    use windows_core::{HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

    /// Undocumented Windows `IPolicyConfig` COM interface (`{f8679f50-850a-41cf-9c72-430f290290c8}`).
    ///
    /// The vtable slots must match Windows' `IPolicyConfig` layout in exact order so
    /// `SetDefaultEndpoint` lands at slot 13.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub(super) unsafe trait IPolicyConfig: IUnknown {
        fn get_mix_format(&self, device_id: PCWSTR, format: *mut *mut c_void) -> HRESULT;
        fn get_device_format(
            &self,
            device_id: PCWSTR,
            default: i32,
            format: *mut *mut c_void,
        ) -> HRESULT;
        fn reset_device_format(&self, device_id: PCWSTR) -> HRESULT;
        fn set_device_format(
            &self,
            device_id: PCWSTR,
            endpoint_format: *const c_void,
            mix_format: *const c_void,
        ) -> HRESULT;
        fn get_processing_period(
            &self,
            device_id: PCWSTR,
            default: i32,
            default_period: *mut i64,
            min_period: *mut i64,
        ) -> HRESULT;
        fn set_processing_period(&self, device_id: PCWSTR, period: *const i64) -> HRESULT;
        fn get_share_mode(&self, device_id: PCWSTR, mode: *mut c_void) -> HRESULT;
        fn set_share_mode(&self, device_id: PCWSTR, mode: *const c_void) -> HRESULT;
        fn get_property_value(
            &self,
            device_id: PCWSTR,
            store: i32,
            key: *const c_void,
            value: *mut c_void,
        ) -> HRESULT;
        fn set_property_value(
            &self,
            device_id: PCWSTR,
            store: i32,
            key: *const c_void,
            value: *const c_void,
        ) -> HRESULT;
        fn set_default_endpoint(&self, device_id: PCWSTR, role: ERole) -> HRESULT;
        fn set_endpoint_visibility(&self, device_id: PCWSTR, visible: i32) -> HRESULT;
    }

    pub(super) unsafe fn set_default_endpoint(
        policy: &IPolicyConfig,
        device_id: PCWSTR,
        role: ERole,
    ) -> HRESULT {
        // SAFETY: Caller guarantees `policy` is a valid `IPolicyConfig` and `device_id` is a
        // valid null-terminated UTF-16 string.
        unsafe { policy.set_default_endpoint(device_id, role) }
    }
}

use com::IPolicyConfig;

/// RAII guard that balances `CoInitializeEx` with `CoUninitialize` when needed.
pub(crate) struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    /// Ensures COM is initialized on the calling thread.
    pub(crate) fn init() -> Result<Self, AudioError> {
        // SAFETY: `CoInitializeEx` with `None` reserved pointer is valid on any thread.
        // If COM is already initialized in another apartment mode (`RPC_E_CHANGED_MODE`),
        // COM remains usable on this thread and must not be uninitialized by this guard.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == RPC_E_CHANGED_MODE {
            return Ok(Self {
                should_uninit: false,
            });
        }
        hr.ok()?;
        Ok(Self {
            should_uninit: true,
        })
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: This guard called `CoInitializeEx` successfully (`S_OK` or `S_FALSE`)
            // on this thread, so `CoUninitialize` is required to balance the reference count.
            unsafe { CoUninitialize() };
        }
    }
}

/// Converts a Rust string slice into a null-terminated UTF-16 buffer for Win32 APIs.
pub(crate) fn encode_wide_device_id(device_id: &str) -> Result<Vec<u16>, AudioError> {
    if device_id.is_empty() || device_id.contains('\0') {
        return Err(AudioError::InvalidDeviceId(device_id.to_string()));
    }
    Ok(device_id
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect())
}

/// Sets the default Windows audio endpoint for `eConsole`, `eMultimedia`, and `eCommunications`.
pub fn set_default_endpoint_all_roles(device_id: &str) -> Result<(), AudioError> {
    let wide_id = encode_wide_device_id(device_id)?;
    let _com = ComGuard::init()?;

    // SAFETY: COM is initialized on this thread via `ComGuard`, `CLSID_POLICY_CONFIG_CLIENT`
    // implements `IPolicyConfig`, and `CLSCTX_ALL` instantiates the in-proc/local COM server.
    let policy_config: IPolicyConfig =
        unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)? };

    let device_ptr = PCWSTR(wide_id.as_ptr());
    for role in [eConsole, eMultimedia, eCommunications] {
        // SAFETY: `device_ptr` points to a valid null-terminated UTF-16 string that outlives
        // this call, and `role` is a valid `ERole` enumerator.
        unsafe { com::set_default_endpoint(&policy_config, device_ptr, role) }.ok()?;
    }

    Ok(())
}
