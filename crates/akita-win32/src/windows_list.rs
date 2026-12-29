//! Open top-level application window enumeration, icon extraction (premultiplied BGRA),
//! and focus/minimize/close actions.

use std::mem::size_of;
use std::path::Path;

use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, GCLP_HICON, GCLP_HICONSM, GW_OWNER, GWL_EXSTYLE, GetClassLongPtrW,
    GetForegroundWindow, GetIconInfo, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, ICON_SMALL2, ICONINFO,
    IsIconic, IsWindowVisible, PostMessageW, SMTO_ABORTIFHUNG, SW_MINIMIZE, SW_RESTORE,
    SendMessageTimeoutW, SetForegroundWindow, ShowWindow, WM_CLOSE, WM_GETICON, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{PCWSTR, PWSTR};

/// A visible application window suitable for display in a taskbar dock island.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskbarWindow {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub exe_name: String,
    pub exe_path: String,
    pub is_foreground: bool,
    pub is_minimized: bool,
}

/// Enumerates visible top-level application windows using standard Windows taskbar rules.
pub fn list_taskbar_windows() -> Vec<TaskbarWindow> {
    struct Ctx {
        fg: HWND,
        self_pid: u32,
        out: Vec<TaskbarWindow>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to `Ctx` alive for the duration of `EnumWindows`.
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };

        // SAFETY: Querying standard window visibility/style attributes.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }

            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
                return BOOL(1);
            }
            if (ex_style & WS_EX_NOACTIVATE.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
                return BOOL(1);
            }

            // Skip owned windows unless explicitly marked WS_EX_APPWINDOW.
            if (ex_style & WS_EX_APPWINDOW.0) == 0
                && let Ok(owner) = GetWindow(hwnd, GW_OWNER)
                && !owner.0.is_null()
            {
                return BOOL(1);
            }

            // Skip UWP/virtual-desktop cloaked windows.
            let mut cloaked: u32 = 0;
            let dwm_ok = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
            if dwm_ok.is_ok() && cloaked != 0 {
                return BOOL(1);
            }

            let title_len = GetWindowTextLengthW(hwnd);
            if title_len <= 0 {
                return BOOL(1);
            }
            let mut title_buf = vec![0u16; (title_len as usize) + 1];
            let copied = GetWindowTextW(hwnd, &mut title_buf);
            if copied <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&title_buf[..copied as usize]);
            if title.trim().is_empty() || title == "Program Manager" {
                return BOOL(1);
            }

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
            if pid == 0 || pid == ctx.self_pid {
                return BOOL(1);
            }

            let (exe_name, exe_path) =
                process_exe_info(pid).unwrap_or_else(|| (title.clone(), String::new()));
            let lower = exe_name.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "mado"
                    | "glazewm"
                    | "applicationframehost"
                    | "textinputhost"
                    | "shellexperiencehost"
                    | "searchhost"
                    | "startmenuexperiencehost"
                    | "lockapp"
                    | "systemsettings"
            ) {
                return BOOL(1);
            }

            ctx.out.push(TaskbarWindow {
                hwnd: hwnd.0 as isize,
                pid,
                title,
                exe_name,
                exe_path,
                is_foreground: hwnd == ctx.fg,
                is_minimized: IsIconic(hwnd).as_bool(),
            });
        }

        BOOL(1)
    }

    // SAFETY: `GetForegroundWindow` and `EnumWindows` are standard Win32 calls.
    let fg = unsafe { GetForegroundWindow() };
    let mut ctx = Ctx {
        fg,
        self_pid: std::process::id(),
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM((&raw mut ctx) as isize));
    }
    ctx.out
}

/// Extracts a premultiplied BGRA bitmap `(width, height, bgra_pixels)` for a window or `.exe`.
pub fn extract_window_icon_bgra(hwnd_raw: isize, exe_path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);

    // 1. Try executable shell icon first (highest quality, crisp 32x32, no window timeout).
    if !exe_path.is_empty()
        && let Some(bmp) = extract_file_icon_bgra(exe_path)
    {
        return Some(bmp);
    }

    // 2. Fallback to window's own HICON (`WM_GETICON` / `GetClassLongPtrW`).
    if !hwnd.0.is_null() {
        unsafe {
            for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
                let mut res: usize = 0;
                let ok = SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    WPARAM(kind as usize),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    120,
                    Some(&raw mut res),
                );
                if ok.0 != 0 && res != 0 {
                    if let Some(bmp) = hicon_to_premultiplied_bgra(HICON(res as *mut std::ffi::c_void)) {
                        return Some(bmp);
                    }
                }
            }
            for idx in [GCLP_HICON, GCLP_HICONSM] {
                let raw = GetClassLongPtrW(hwnd, idx);
                if raw != 0 {
                    if let Some(bmp) = hicon_to_premultiplied_bgra(HICON(raw as *mut std::ffi::c_void)) {
                        return Some(bmp);
                    }
                }
            }
        }
    }

    None
}

/// Extracts a premultiplied BGRA bitmap from a file/exe path via `SHGetFileInfoW`.
pub fn extract_file_icon_bgra(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info = SHFILEINFOW::default();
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
    let out = hicon_to_premultiplied_bgra(info.hIcon);
    unsafe {
        let _ = DestroyIcon(info.hIcon);
    }
    out
}

/// Converts a Win32 `HICON` into a top-down premultiplied BGRA byte buffer ready for Direct2D.
pub fn hicon_to_premultiplied_bgra(hicon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    if hicon.is_invalid() {
        return None;
    }
    unsafe {
        let mut icon_info = ICONINFO::default();
        if GetIconInfo(hicon, &raw mut icon_info).is_err() {
            return None;
        }
        let color_bmp = icon_info.hbmColor;
        let mask_bmp = icon_info.hbmMask;

        let result = (|| {
            if color_bmp.is_invalid() {
                return None;
            }
            let mut bm = BITMAP::default();
            if GetObjectW(color_bmp, size_of::<BITMAP>() as i32, Some((&raw mut bm).cast())) == 0 {
                return None;
            }
            let w = bm.bmWidth.unsigned_abs();
            let h = bm.bmHeight.unsigned_abs();
            if w == 0 || h == 0 || w > 256 || h > 256 {
                return None;
            }

            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return None;
            }

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bgra = vec![0u8; (w * h * 4) as usize];
            let rows = GetDIBits(
                hdc,
                color_bmp,
                0,
                h,
                Some(bgra.as_mut_ptr().cast()),
                &raw mut bmi,
                DIB_RGB_COLORS,
            );
            if rows == 0 {
                let _ = DeleteDC(hdc);
                return None;
            }

            // If all alpha bytes are 0, derive alpha from the monochrome mask bitmap.
            let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
            if !has_alpha && !mask_bmp.is_invalid() {
                let mut mask_buf = vec![0u8; (w * h * 4) as usize];
                let mask_rows = GetDIBits(
                    hdc,
                    mask_bmp,
                    0,
                    h,
                    Some(mask_buf.as_mut_ptr().cast()),
                    &raw mut bmi,
                    DIB_RGB_COLORS,
                );
                if mask_rows != 0 {
                    for (px, m) in bgra.chunks_exact_mut(4).zip(mask_buf.chunks_exact(4)) {
                        px[3] = if m[0] == 0 { 255 } else { 0 };
                    }
                } else {
                    for px in bgra.chunks_exact_mut(4) {
                        px[3] = 255;
                    }
                }
            }
            let _ = DeleteDC(hdc);

            // Premultiply RGB by A for Direct2D `D2D1_ALPHA_MODE_PREMULTIPLIED`.
            for px in bgra.chunks_exact_mut(4) {
                let a = u16::from(px[3]);
                if a < 255 {
                    px[0] = ((u16::from(px[0]) * a + 127) / 255) as u8;
                    px[1] = ((u16::from(px[1]) * a + 127) / 255) as u8;
                    px[2] = ((u16::from(px[2]) * a + 127) / 255) as u8;
                }
            }

            Some((w, h, bgra))
        })();

        if !color_bmp.is_invalid() {
            let _ = DeleteObject(color_bmp);
        }
        if !mask_bmp.is_invalid() {
            let _ = DeleteObject(mask_bmp);
        }
        result
    }
}

/// Focuses `hwnd`, restoring it if minimized, or minimizes it if already in the foreground.
pub fn focus_or_toggle_window(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    if hwnd.0.is_null() {
        return;
    }
    // SAFETY: Standard Win32 window state manipulation.
    unsafe {
        let fg = GetForegroundWindow();
        if hwnd == fg && !IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        } else {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Sends `WM_CLOSE` to `hwnd`.
pub fn close_window(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    if hwnd.0.is_null() {
        return;
    }
    // SAFETY: `PostMessageW(WM_CLOSE)` safely requests graceful window closure.
    unsafe {
        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

fn process_exe_info(pid: u32) -> Option<(String, String)> {
    // SAFETY: Opens process with limited query permission and closes handle immediately.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &raw mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(ToOwned::to_owned)?;
        Some((stem, full))
    }
}


/// Forcefully terminates a process by PID (`TerminateProcess`).
pub fn force_kill_pid(pid: u32) -> bool {
    use windows::Win32::System::Threading::{PROCESS_TERMINATE, TerminateProcess};
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) else {
            return false;
        };
        let ok = TerminateProcess(handle, 1).is_ok();
        let _ = CloseHandle(handle);
        ok
    }
}

/// Forcefully terminates the owning process of `hwnd_raw`.
pub fn force_kill_window(hwnd_raw: isize) -> bool {
    let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    if hwnd.0.is_null() {
        return false;
    }
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
    }
    force_kill_pid(pid)
}

/// Aggregated summary of a running process for the interactive Performance panel.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ProcessSummary {
    pub name: String,
    pub pid: u32,
    pub mem_mb: u32,
    pub count: u32,
    pub exe_path: String,
}

/// Lists top running user processes sorted by working-set memory (descending).
pub fn list_top_processes(limit: usize) -> Vec<ProcessSummary> {
    use std::collections::HashMap;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::PROCESS_VM_READ;

    let mut grouped: HashMap<String, ProcessSummary> = HashMap::new();
    let self_pid = std::process::id();

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &raw mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 4 && pid != self_pid {
                    let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                    let raw_name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    let stem = raw_name.strip_suffix(".exe").or_else(|| raw_name.strip_suffix(".EXE")).unwrap_or(&raw_name);
                    let lower = stem.to_ascii_lowercase();
                    if !matches!(lower.as_str(), "system" | "registry" | "memory compression" | "idle" | "svchost" | "csrss" | "smss" | "wininit" | "services" | "lsass" | "dwm" | "fontdrvhost" | "conhost") {
                        let mem_mb = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid)
                            .or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid))
                            .ok()
                            .and_then(|h| {
                                let mut pmc = PROCESS_MEMORY_COUNTERS {
                                    cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                                    ..Default::default()
                                };
                                let ok = K32GetProcessMemoryInfo(h, &raw mut pmc, pmc.cb).as_bool();
                                let _ = CloseHandle(h);
                                ok.then_some((pmc.WorkingSetSize / (1024 * 1024)) as u32)
                            })
                            .unwrap_or(0);
                        if mem_mb >= 12 {
                            let e = grouped.entry(lower).or_insert_with(|| {
                                let (_, exe_path) = process_exe_info(pid).unwrap_or_else(|| (stem.to_owned(), String::new()));
                                ProcessSummary {
                                    name: stem.to_owned(),
                                    pid,
                                    mem_mb: 0,
                                    count: 0,
                                    exe_path,
                                }
                            });
                            e.mem_mb = e.mem_mb.saturating_add(mem_mb);
                            e.count = e.count.saturating_add(1);
                        }
                    }
                }
                if Process32NextW(snap, &raw mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    let mut list: Vec<ProcessSummary> = grouped.into_values().collect();
    list.sort_by(|a, b| b.mem_mb.cmp(&a.mem_mb));
    list.truncate(limit);
    list
}

/// Fast snapshot of running processes relevant to Local AI detection (`tintero` / `llama-server`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LocalAiProcessHint {
    pub tintero_exe: bool,
    pub llama_server_exe: bool,
    pub has_script_host: bool,
}

/// Scans the Win32 process snapshot (<1 ms, no subprocess) for native `tintero` / `llama-server`
/// binaries and script hosts (`python`/`powershell`/`pwsh`) that may be launching `tintero-qwen4.ps1`
/// or `tintero.py`.
pub fn detect_local_ai_process_hint() -> LocalAiProcessHint {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let mut hint = LocalAiProcessHint::default();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return hint;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &raw mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let raw_name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                let stem = raw_name
                    .strip_suffix(".exe")
                    .or_else(|| raw_name.strip_suffix(".EXE"))
                    .unwrap_or(&raw_name);
                let lower = stem.to_ascii_lowercase();
                if lower == "tintero"
                    || lower.starts_with("tintero-")
                    || lower.starts_with("tintero_")
                {
                    hint.tintero_exe = true;
                } else if lower == "llama-server" {
                    hint.llama_server_exe = true;
                } else if matches!(
                    lower.as_str(),
                    "python" | "pythonw" | "powershell" | "pwsh"
                ) {
                    hint.has_script_host = true;
                }
                if Process32NextW(snap, &raw mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    hint
}
