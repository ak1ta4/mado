//! Native wireless keyboard battery reader via Windows `SetupAPI` (`DEVPKEY_Bluetooth_BatteryLevel`).

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, DIGCF_PRESENT, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDevicePropertyW,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_FriendlyName, DEVPROPKEY, DEVPROPTYPE,
};
use windows::core::GUID;

/// `DEVPKEY_Bluetooth_BatteryLevel` (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`, pid 2).
const DEVPKEY_BLUETOOTH_BATTERY_LEVEL: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};

#[derive(Debug, Clone)]
pub struct KeyboardBatteryInfo {
    pub level: u8,
    pub charging: bool,
    pub product: String,
    pub source: String,
    pub timestamp_ms: i64,
}

/// Scans present `PnP` devices for a wireless keyboard exposing `DEVPKEY_Bluetooth_BatteryLevel`.
pub fn read_keyboard_battery() -> Option<KeyboardBatteryInfo> {
    // SAFETY: Standard SetupAPI enumeration over present devices; `SetupDiDestroyDeviceInfoList`
    // is always called before returning.
    unsafe {
        let hdev = SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT).ok()?;
        let mut dev_info = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };

        let mut idx = 0u32;
        let mut fallback: Option<KeyboardBatteryInfo> = None;

        while SetupDiEnumDeviceInfo(hdev, idx, &raw mut dev_info).is_ok() {
            idx += 1;

            let mut prop_type = DEVPROPTYPE(0);
            let mut bat_buf = [0u8; 4];
            let mut req_size = 0u32;
            let bat_key = DEVPKEY_BLUETOOTH_BATTERY_LEVEL;
            let got_bat = SetupDiGetDevicePropertyW(
                hdev,
                &raw const dev_info,
                &raw const bat_key,
                &raw mut prop_type,
                Some(&mut bat_buf),
                Some(&raw mut req_size),
                0,
            )
            .is_ok();

            if !got_bat || req_size == 0 {
                continue;
            }
            let level = bat_buf[0];
            if level > 100 {
                continue;
            }

            let mut name_buf = [0u8; 512];
            let mut name_req = 0u32;
            let mut name_type = DEVPROPTYPE(0);
            let friendly_key = DEVPKEY_Device_FriendlyName;
            let name = if SetupDiGetDevicePropertyW(
                hdev,
                &raw const dev_info,
                &raw const friendly_key,
                &raw mut name_type,
                Some(&mut name_buf),
                Some(&raw mut name_req),
                0,
            )
            .is_ok()
                && name_req >= 2
            {
                let u16_len = (name_req as usize / 2).min(name_buf.len() / 2);
                let mut wide = Vec::with_capacity(u16_len);
                for chunk in name_buf[..u16_len * 2].as_chunks::<2>().0 {
                    let v = u16::from_le_bytes([chunk[0], chunk[1]]);
                    if v == 0 {
                        break;
                    }
                    wide.push(v);
                }
                String::from_utf16_lossy(&wide)
            } else {
                String::from("Teclado Bluetooth")
            };

            let lower = name.to_ascii_lowercase();
            // Skip mice / headsets / audio devices so we only pick keyboards.
            if lower.contains("mouse")
                || lower.contains("ratón")
                || lower.contains("deathadder")
                || lower.contains("headset")
                || lower.contains("airpods")
                || lower.contains("buds")
            {
                continue;
            }

            let info = KeyboardBatteryInfo {
                level,
                charging: false,
                product: name,
                source: "Bluetooth".to_owned(),
                timestamp_ms: chrono::Utc::now().timestamp_millis(),
            };

            let is_kbd = lower.contains("keyboard")
                || lower.contains("teclado")
                || lower.contains("bridge75")
                || lower.contains("keychron")
                || lower.contains("nuphy")
                || lower.contains("aula")
                || lower.contains("kbd");
            if is_kbd {
                let _ = SetupDiDestroyDeviceInfoList(hdev);
                return Some(info);
            }
            if fallback.is_none() {
                fallback = Some(info);
            }
        }

        let _ = SetupDiDestroyDeviceInfoList(hdev);
        fallback
    }
}
