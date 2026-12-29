//! Windows Global System Media Transport Controls (GSMTC) client with
//! Win32 window-title fallback for Spotify, `YouTube`, Twitch, and web/desktop players.

use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};

use akita_core::state::MediaState;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
    VK_MEDIA_PREV_TRACK, keybd_event,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
};
use windows::core::PWSTR;

use crate::error::Win32Error;

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init_mta() -> Result<Self, Win32Error> {
        // SAFETY: `CoInitializeEx` initializes COM on the current worker thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(Win32Error::api("CoInitializeEx", hr.into()))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Matches the successful `CoInitializeEx` call on this thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

type MtaJob = Box<dyn FnOnce() + Send + 'static>;

fn mta_worker_tx() -> &'static mpsc::Sender<MtaJob> {
    static TX: OnceLock<mpsc::Sender<MtaJob>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<MtaJob>();
        let _ = std::thread::Builder::new()
            .name("mado-gsmtc-mta".to_owned())
            .spawn(move || {
                let _com = ComGuard::init_mta();
                while let Ok(job) = rx.recv() {
                    job();
                }
            });
        tx
    })
}

fn run_on_mta<T, F>(f: F) -> Result<T, Win32Error>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, Win32Error> + Send + 'static,
{
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    mta_worker_tx()
        .send(Box::new(move || {
            let _ = reply_tx.send(f());
        }))
        .map_err(|_| Win32Error::Message("GSMTC worker thread unavailable".to_owned()))?;
    reply_rx
        .recv()
        .map_err(|_| Win32Error::Message("GSMTC worker dropped reply".to_owned()))?
}

/// Client for querying and controlling Windows GSMTC media sessions, with
/// automatic Win32 window-title fallback for Spotify, `YouTube`, Twitch, and players.
#[derive(Debug, Clone)]
pub struct GsmtcClient {
    ignore_apps: Vec<String>,
    last_spotify: Arc<Mutex<Option<MediaState>>>,
}

impl Default for GsmtcClient {
    fn default() -> Self {
        Self::new(vec!["Claude".to_owned()])
    }
}

impl GsmtcClient {
    /// Creates a new [`GsmtcClient`] ignoring sessions whose `source_app` matches any entry
    /// in `ignore_apps` (case-insensitive substring match).
    pub fn new(ignore_apps: Vec<String>) -> Self {
        Self {
            ignore_apps,
            last_spotify: Arc::new(Mutex::new(None)),
        }
    }

    /// Queries the active media session with strict priority:
    /// 1. Playing dedicated music player (Spotify, Tidal, Apple Music, VLC, etc.) — GSMTC or Win32 window title
    /// 2. Playing browser media (`YouTube`, Twitch, `SoundCloud`, etc.) — GSMTC or browser window title
    /// 3. Paused dedicated music player (including cached Spotify track while Spotify is open)
    /// 4. Paused browser media (GSMTC)
    pub fn query_media(&self) -> MediaState {
        let ignore_apps = self.ignore_apps.clone();
        let gsmtc_sessions =
            run_on_mta(move || query_gsmtc_states(&ignore_apps)).unwrap_or_default();
        let fallback = query_window_media_fallback(&self.ignore_apps);

        // Update Spotify last-track cache whenever Spotify is playing (from GSMTC or window title).
        let gsmtc_playing_dedicated = gsmtc_sessions
            .iter()
            .find(|s| s.is_playing && !is_browser_source(&s.source_app))
            .cloned();
        let gsmtc_playing_browser = gsmtc_sessions
            .iter()
            .find(|s| s.is_playing && is_browser_source(&s.source_app))
            .cloned();
        let gsmtc_paused_dedicated = gsmtc_sessions
            .iter()
            .find(|s| !s.is_playing && !is_browser_source(&s.source_app))
            .cloned();
        let gsmtc_paused_browser = gsmtc_sessions
            .iter()
            .find(|s| !s.is_playing && is_browser_source(&s.source_app))
            .cloned();

        let playing_dedicated = gsmtc_playing_dedicated.or(fallback.dedicated_playing);
        if let Some(track) = playing_dedicated {
            if track.source_app.to_ascii_lowercase().contains("spotify")
                && let Ok(mut guard) = self.last_spotify.lock()
            {
                *guard = Some(track.clone());
            }
            return track;
        }

        // Priority 2: Playing browser media (GSMTC first, then window-title fallback).
        if let Some(track) = gsmtc_playing_browser.or(fallback.browser_playing) {
            return track;
        }

        // Priority 3: Paused dedicated music player (GSMTC or cached Spotify while Spotify is open).
        if let Some(track) = gsmtc_paused_dedicated {
            return track;
        }
        if fallback.spotify_paused {
            if let Ok(guard) = self.last_spotify.lock()
                && let Some(prev) = guard.as_ref()
            {
                let mut paused = prev.clone();
                paused.is_playing = false;
                return paused;
            }
        } else if let Ok(mut guard) = self.last_spotify.lock() {
            *guard = None;
        }

        // Priority 4: Paused browser media.
        gsmtc_paused_browser.unwrap_or_default()
    }

    /// Toggles play/pause on the active non-ignored media session (with media-key fallback).
    pub fn play_pause(&self) -> Result<(), Win32Error> {
        if self.prefer_media_key_for_spotify() {
            send_media_key(VK_MEDIA_PLAY_PAUSE.0 as u8);
            return Ok(());
        }
        let ignore_apps = self.ignore_apps.clone();
        let res = run_on_mta(move || {
            let session = active_session(&ignore_apps)?
                .ok_or_else(|| Win32Error::Message("no active GSMTC session".to_owned()))?;
            let ok = session
                .TryTogglePlayPauseAsync()
                .map_err(|e| Win32Error::api("TryTogglePlayPauseAsync", e))?
                .get()
                .map_err(|e| Win32Error::api("TryTogglePlayPauseAsync::get", e))?;
            if ok {
                Ok(())
            } else {
                Err(Win32Error::Message(
                    "play/pause command rejected".to_owned(),
                ))
            }
        });
        if res.is_err() {
            send_media_key(VK_MEDIA_PLAY_PAUSE.0 as u8);
        }
        Ok(())
    }

    /// Skips to the next track on the active non-ignored media session (with media-key fallback).
    pub fn next(&self) -> Result<(), Win32Error> {
        if self.prefer_media_key_for_spotify() {
            send_media_key(VK_MEDIA_NEXT_TRACK.0 as u8);
            return Ok(());
        }
        let ignore_apps = self.ignore_apps.clone();
        let res = run_on_mta(move || {
            let session = active_session(&ignore_apps)?
                .ok_or_else(|| Win32Error::Message("no active GSMTC session".to_owned()))?;
            let ok = session
                .TrySkipNextAsync()
                .map_err(|e| Win32Error::api("TrySkipNextAsync", e))?
                .get()
                .map_err(|e| Win32Error::api("TrySkipNextAsync::get", e))?;
            if ok {
                Ok(())
            } else {
                Err(Win32Error::Message(
                    "next track command rejected".to_owned(),
                ))
            }
        });
        if res.is_err() {
            send_media_key(VK_MEDIA_NEXT_TRACK.0 as u8);
        }
        Ok(())
    }

    /// Skips to the previous track on the active non-ignored media session (with media-key fallback).
    pub fn previous(&self) -> Result<(), Win32Error> {
        if self.prefer_media_key_for_spotify() {
            send_media_key(VK_MEDIA_PREV_TRACK.0 as u8);
            return Ok(());
        }
        let ignore_apps = self.ignore_apps.clone();
        let res = run_on_mta(move || {
            let session = active_session(&ignore_apps)?
                .ok_or_else(|| Win32Error::Message("no active GSMTC session".to_owned()))?;
            let ok = session
                .TrySkipPreviousAsync()
                .map_err(|e| Win32Error::api("TrySkipPreviousAsync", e))?
                .get()
                .map_err(|e| Win32Error::api("TrySkipPreviousAsync::get", e))?;
            if ok {
                Ok(())
            } else {
                Err(Win32Error::Message(
                    "previous track command rejected".to_owned(),
                ))
            }
        });
        if res.is_err() {
            send_media_key(VK_MEDIA_PREV_TRACK.0 as u8);
        }
        Ok(())
    }

    fn prefer_media_key_for_spotify(&self) -> bool {
        let fb = query_window_media_fallback(&self.ignore_apps);
        fb.dedicated_playing
            .as_ref()
            .is_some_and(|m| m.source_app.eq_ignore_ascii_case("Spotify"))
            || fb.spotify_paused
    }

    /// Reads the raw thumbnail image bytes `(content_type, bytes)` from the active GSMTC session,
    /// if the media player provides one.
    /// Reads the active GSMTC media thumbnail directly decoded as premultiplied BGRA `(w, h, bytes)`
    /// scaled to at most 128x128 for direct GPU upload into Direct2D.
    ///
    /// Strictly matches `expected_title` / `expected_artist` (prioritizing actively `Playing` sessions)
    /// so a stale paused browser video thumbnail is never returned for a currently playing song.
    pub fn query_thumbnail_bgra_for(
        &self,
        expected_title: &str,
        expected_artist: &str,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let ignore_apps = self.ignore_apps.clone();
        let title_owned = expected_title.trim().to_ascii_lowercase();
        let artist_owned = expected_artist.trim().to_ascii_lowercase();
        run_on_mta(move || {
            Ok(query_thumbnail_bgra_matching(
                &ignore_apps,
                &title_owned,
                &artist_owned,
            ))
        })
        .ok()
        .flatten()
    }

    pub fn query_thumbnail_bgra(&self) -> Option<(u32, u32, Vec<u8>)> {
        self.query_thumbnail_bgra_for("", "")
    }

    /// Queries GSMTC thumbnail raw `(mime, bytes)` strictly matching `expected_title`/`expected_artist`.
    pub fn query_thumbnail_for(
        &self,
        expected_title: &str,
        expected_artist: &str,
    ) -> Option<(String, Vec<u8>)> {
        let ignore_apps = self.ignore_apps.clone();
        let title_owned = expected_title.trim().to_ascii_lowercase();
        let artist_owned = expected_artist.trim().to_ascii_lowercase();
        run_on_mta(move || {
            Ok(query_thumbnail_matching(
                &ignore_apps,
                &title_owned,
                &artist_owned,
            ))
        })
        .ok()
        .flatten()
    }

    pub fn query_timeline_for(
        &self,
        expected_title: &str,
        expected_artist: &str,
    ) -> Option<(f64, f64)> {
        let ignore_apps = self.ignore_apps.clone();
        let title_owned = expected_title.trim().to_ascii_lowercase();
        let artist_owned = expected_artist.trim().to_ascii_lowercase();
        run_on_mta(move || {
            let sessions = collect_sessions(&ignore_apps).ok().unwrap_or_default();
            let is_playing = |s: &GlobalSystemMediaTransportControlsSession| {
                s.GetPlaybackInfo()
                    .and_then(|info| info.PlaybackStatus())
                    .is_ok_and(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            };
            let Some(session) = sessions
                .iter()
                .find(|s| is_playing(s) && session_matches_track(s, &title_owned, &artist_owned))
                .or_else(|| {
                    sessions
                        .iter()
                        .find(|s| session_matches_track(s, &title_owned, &artist_owned))
                })
            else {
                return Ok(None);
            };
            let Ok(tl) = session.GetTimelineProperties() else {
                return Ok(None);
            };
            let Ok(end) = tl.EndTime() else {
                return Ok(None);
            };
            let Ok(pos) = tl.Position() else {
                return Ok(None);
            };
            let dur_s = (end.Duration as f64) / 10_000_000.0;
            let pos_s = (pos.Duration as f64) / 10_000_000.0;
            if dur_s > 1.0 {
                Ok(Some((pos_s.clamp(0.0, dur_s), dur_s)))
            } else {
                Ok(None)
            }
        })
        .ok()
        .flatten()
    }

    pub fn query_thumbnail(&self) -> Option<(String, Vec<u8>)> {
        let ignore_apps = self.ignore_apps.clone();
        run_on_mta(move || Ok(query_thumbnail_inner(&ignore_apps))).ok().flatten()
    }
}

fn send_media_key(vk: u8) {
    // SAFETY: Standard Win32 virtual media key press/release with EXTENDEDKEY flag.
    unsafe {
        keybd_event(vk, 0, KEYEVENTF_EXTENDEDKEY, 0);
        keybd_event(vk, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0);
    }
}

fn is_ignored(source_app: &str, ignore_apps: &[String]) -> bool {
    let lower = source_app.to_ascii_lowercase();
    ignore_apps
        .iter()
        .any(|pat| !pat.is_empty() && lower.contains(&pat.to_ascii_lowercase()))
}

fn collect_sessions(
    ignore_apps: &[String],
) -> Result<Vec<GlobalSystemMediaTransportControlsSession>, Win32Error> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .map_err(|e| Win32Error::api("GSMTC::RequestAsync", e))?
        .get()
        .map_err(|e| Win32Error::api("GSMTC::RequestAsync::get", e))?;

    let mut list = Vec::new();
    if let Ok(sessions) = manager.GetSessions() {
        let count = sessions.Size().unwrap_or(0);
        for idx in 0..count {
            if let Ok(session) = sessions.GetAt(idx) {
                let app = session
                    .SourceAppUserModelId()
                    .map_or_default(|s| s.to_string_lossy());
                if !is_ignored(&app, ignore_apps) {
                    list.push(session);
                }
            }
        }
    }
    if list.is_empty()
        && let Ok(current) = manager.GetCurrentSession()
    {
        let app = current
            .SourceAppUserModelId()
            .map_or_default(|s| s.to_string_lossy());
        if !is_ignored(&app, ignore_apps) {
            list.push(current);
        }
    }
    Ok(list)
}

fn active_session(
    ignore_apps: &[String],
) -> Result<Option<GlobalSystemMediaTransportControlsSession>, Win32Error> {
    let sessions = collect_sessions(ignore_apps)?;
    let is_playing = |s: &GlobalSystemMediaTransportControlsSession| {
        s.GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .is_ok_and(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
    };
    let is_browser = |s: &GlobalSystemMediaTransportControlsSession| {
        let app = s
            .SourceAppUserModelId()
            .map_or_default(|v| v.to_string_lossy());
        is_browser_source(&app)
    };
    if let Some(s) = sessions.iter().find(|s| is_playing(s) && !is_browser(s)) {
        return Ok(Some(s.clone()));
    }
    if let Some(s) = sessions.iter().find(|s| is_playing(s)) {
        return Ok(Some(s.clone()));
    }
    if let Some(s) = sessions.iter().find(|s| !is_browser(s)) {
        return Ok(Some(s.clone()));
    }
    Ok(sessions.into_iter().next())
}

fn read_session_state(session: &GlobalSystemMediaTransportControlsSession) -> Option<MediaState> {
    let source_app = session
        .SourceAppUserModelId()
        .map_or_default(|s| s.to_string_lossy());
    let is_playing = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .is_ok_and(|status| {
            status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
        });
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().map_or_default(|s| s.to_string_lossy());
    let artist = props.Artist().map_or_default(|s| s.to_string_lossy());
    let album = props.AlbumTitle().map_or_default(|s| s.to_string_lossy());
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    Some(MediaState {
        is_playing,
        title,
        artist,
        album,
        source_app,
    })
}

fn query_gsmtc_states(ignore_apps: &[String]) -> Result<Vec<MediaState>, Win32Error> {
    let sessions = collect_sessions(ignore_apps)?;
    let mut out = Vec::new();
    for session in &sessions {
        if let Some(state) = read_session_state(session) {
            out.push(state);
        }
    }
    Ok(out)
}

fn session_matches_track(
    session: &GlobalSystemMediaTransportControlsSession,
    expected_title: &str,
    expected_artist: &str,
) -> bool {
    if expected_title.is_empty() && expected_artist.is_empty() {
        return true;
    }
    let Ok(op) = session.TryGetMediaPropertiesAsync() else {
        return false;
    };
    let Ok(props) = op.get() else {
        return false;
    };
    let s_title = props
        .Title()
        .map_or_default(|s| s.to_string_lossy())
        .trim()
        .to_ascii_lowercase();
    let s_artist = props
        .Artist()
        .map_or_default(|s| s.to_string_lossy())
        .trim()
        .to_ascii_lowercase();
    if !expected_title.is_empty()
        && !s_title.is_empty()
        && (s_title == expected_title
            || s_title.contains(expected_title)
            || expected_title.contains(&s_title))
    {
        return true;
    }
    if !expected_artist.is_empty()
        && !s_artist.is_empty()
        && expected_title.is_empty()
        && (s_artist.contains(expected_artist) || expected_artist.contains(&s_artist))
    {
        return true;
    }
    false
}

fn query_thumbnail_bgra_matching(
    ignore_apps: &[String],
    expected_title: &str,
    expected_artist: &str,
) -> Option<(u32, u32, Vec<u8>)> {
    let sessions = collect_sessions(ignore_apps).ok()?;
    let is_playing = |s: &GlobalSystemMediaTransportControlsSession| {
        s.GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .is_ok_and(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
    };
    // 1. Strictly prefer an actively Playing session matching the current track.
    // 2. Otherwise allow a paused session ONLY if its title/artist matches the current track.
    let session = sessions
        .iter()
        .find(|s| is_playing(s) && session_matches_track(s, expected_title, expected_artist))
        .or_else(|| {
            sessions
                .iter()
                .find(|s| session_matches_track(s, expected_title, expected_artist))
        })?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.get().ok()?;
    let src_w = decoder.PixelWidth().ok()?;
    let src_h = decoder.PixelHeight().ok()?;
    if src_w == 0 || src_h == 0 {
        return None;
    }
    let scale = (128.0 / (src_w.max(src_h) as f32)).min(1.0);
    let dst_w = ((src_w as f32) * scale).round().max(1.0) as u32;
    let dst_h = ((src_h as f32) * scale).round().max(1.0) as u32;
    let transform = BitmapTransform::new().ok()?;
    let _ = transform.SetScaledWidth(dst_w);
    let _ = transform.SetScaledHeight(dst_h);
    let provider = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .get()
        .ok()?;
    let bytes = provider.DetachPixelData().ok()?;
    if bytes.len() < (dst_w * dst_h * 4) as usize {
        return None;
    }
    Some((dst_w, dst_h, bytes.to_vec()))
}

fn query_thumbnail_matching(
    ignore_apps: &[String],
    expected_title: &str,
    expected_artist: &str,
) -> Option<(String, Vec<u8>)> {
    let sessions = collect_sessions(ignore_apps).ok()?;
    let is_playing = |s: &GlobalSystemMediaTransportControlsSession| {
        s.GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .is_ok_and(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
    };
    let session = sessions
        .iter()
        .find(|s| is_playing(s) && session_matches_track(s, expected_title, expected_artist))
        .or_else(|| {
            sessions
                .iter()
                .find(|s| session_matches_track(s, expected_title, expected_artist))
        })?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = usize::try_from(stream.Size().ok()?).ok()?;
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let content_type = stream
        .ContentType()
        .map_or_else(|_| "image/jpeg".to_owned(), |s| s.to_string_lossy());
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(u32::try_from(size).ok()?).ok()?.get().ok()? as usize;
    if loaded == 0 {
        return None;
    }
    let mut bytes = vec![0u8; loaded];
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = if content_type.starts_with("image/") {
        content_type
    } else {
        "image/jpeg".to_owned()
    };
    Some((mime, bytes))
}

fn query_thumbnail_inner(ignore_apps: &[String]) -> Option<(String, Vec<u8>)> {
    let session = active_session(ignore_apps).ok()??;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = usize::try_from(stream.Size().ok()?).ok()?;
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let content_type = stream
        .ContentType()
        .map_or_else(|_| "image/jpeg".to_owned(), |s| s.to_string_lossy());
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(u32::try_from(size).ok()?).ok()?.get().ok()? as usize;
    if loaded == 0 {
        return None;
    }
    let mut bytes = vec![0u8; loaded];
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = if content_type.starts_with("image/") {
        content_type
    } else {
        "image/jpeg".to_owned()
    };
    Some((mime, bytes))
}

fn is_browser_source(source_app: &str) -> bool {
    let lower = source_app.to_ascii_lowercase();
    [
        "firefox",
        "chrome",
        "msedge",
        "edge",
        "brave",
        "opera",
        "vivaldi",
        "zen",
        "waterfox",
        "floorp",
        "librewolf",
        "chromium",
        "thorium",
        "arc.exe",
    ]
    .iter()
    .any(|b| lower.contains(b))
}

#[derive(Default)]
struct WindowFallbackResult {
    dedicated_playing: Option<MediaState>,
    browser_playing: Option<MediaState>,
    spotify_paused: bool,
}

struct EnumWindowsState<'a> {
    ignore_apps: &'a [String],
    spotify_playing: Option<MediaState>,
    browser_playing: Option<MediaState>,
    other_playing: Option<MediaState>,
    spotify_paused: bool,
}

unsafe extern "system" fn enum_media_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` points to `EnumWindowsState` alive for the duration of `EnumWindows`.
    let state = unsafe { &mut *(lparam.0 as *mut EnumWindowsState<'_>) };
    // SAFETY: Querying window text length for an enumerated top-level window.
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return BOOL(1);
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    // SAFETY: Buffer has `len + 1` u16 slots for the title + NUL terminator.
    let written = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if written <= 0 {
        return BOOL(1);
    }
    let title = String::from_utf16_lossy(&buf[..written as usize]);
    let mut pid = 0u32;
    // SAFETY: Standard Win32 query for the owning process ID.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
    }
    if pid == 0 {
        return BOOL(1);
    }
    let Some(exe_name) = process_exe_name(pid) else {
        return BOOL(1);
    };
    if is_ignored(&exe_name, state.ignore_apps) {
        return BOOL(1);
    }

    let exe_lower = exe_name.to_ascii_lowercase();
    if exe_lower == "spotify.exe" {
        if let Some(media) = parse_media_window_title(&exe_lower, &title) {
            if state.spotify_playing.is_none() {
                state.spotify_playing = Some(media);
            }
        } else if title.trim().starts_with("Spotify") {
            state.spotify_paused = true;
        }
        return BOOL(1);
    }

    if let Some(media) = parse_media_window_title(&exe_lower, &title) {
        if is_browser_exe(&exe_lower) {
            if state.browser_playing.is_none() {
                state.browser_playing = Some(media);
            }
        } else if state.other_playing.is_none() {
            state.other_playing = Some(media);
        }
    }
    BOOL(1)
}

fn query_window_media_fallback(ignore_apps: &[String]) -> WindowFallbackResult {
    let mut state = EnumWindowsState {
        ignore_apps,
        spotify_playing: None,
        browser_playing: None,
        other_playing: None,
        spotify_paused: false,
    };

    // SAFETY: `enum_media_window_proc` is a valid callback and `&raw mut state` remains valid until `EnumWindows` returns.
    unsafe {
        let _ = EnumWindows(
            Some(enum_media_window_proc),
            LPARAM((&raw mut state) as isize),
        );
    }

    WindowFallbackResult {
        dedicated_playing: state.spotify_playing.or(state.other_playing),
        browser_playing: state.browser_playing,
        spotify_paused: state.spotify_paused,
    }
}

fn process_exe_name(pid: u32) -> Option<String> {
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is safe for any PID.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = vec![0u16; 512];
    let mut size = buf.len() as u32;
    // SAFETY: `buf` is a writable UTF-16 buffer of length `size`.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &raw mut size,
        )
    }
    .is_ok();
    // SAFETY: `handle` was successfully opened by `OpenProcess`.
    unsafe {
        let _ = CloseHandle(handle);
    }
    if !ok || size == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..size as usize]);
    full.rsplit(['\\', '/']).next().map(str::to_owned)
}

fn is_browser_exe(exe_lower: &str) -> bool {
    matches!(
        exe_lower,
        "firefox.exe"
            | "chrome.exe"
            | "msedge.exe"
            | "brave.exe"
            | "opera.exe"
            | "opera_gx.exe"
            | "vivaldi.exe"
            | "zen.exe"
            | "waterfox.exe"
            | "arc.exe"
            | "floorp.exe"
            | "librewolf.exe"
            | "thorium.exe"
            | "chromium.exe"
    )
}

fn strip_browser_suffix(raw: &str) -> &str {
    const SUFFIXES: &[&str] = &[
        " — Mozilla Firefox",
        " - Mozilla Firefox",
        " — Firefox Developer Edition",
        " - Firefox Developer Edition",
        " — Zen Browser",
        " - Zen Browser",
        " — Waterfox",
        " - Waterfox",
        " — Floorp",
        " - Floorp",
        " — LibreWolf",
        " - LibreWolf",
        " - Google Chrome",
        " - Microsoft\u{200b} Edge",
        " - Microsoft Edge",
        " - Brave",
        " - Opera",
        " - Opera GX",
        " - Vivaldi",
        " - Arc",
        " - Chromium",
        " - Thorium",
    ];
    let mut cur = raw.trim();
    for suffix in SUFFIXES {
        if let Some(stripped) = cur.strip_suffix(suffix) {
            cur = stripped.trim();
            break;
        }
    }
    // Strip leading notification counts like "(3) " or play glyph "▶ ".
    if cur.starts_with('(')
        && let Some(close) = cur.find(") ")
        && cur[1..close].chars().all(|c| c.is_ascii_digit())
    {
        cur = cur[close + 2..].trim();
    }
    cur = cur.trim_start_matches(['▶', '▸', '►', ' ']);
    cur.trim()
}

/// Parses a Win32 window title from a media player or browser tab into a [`MediaState`].
pub(crate) fn parse_media_window_title(exe_lower: &str, raw_title: &str) -> Option<MediaState> {
    let trimmed = raw_title.trim();
    if trimmed.is_empty() {
        return None;
    }

    if exe_lower == "spotify.exe" {
        if trimmed.starts_with("Spotify") {
            return None;
        }
        let (artist, title) = trimmed.split_once(" - ")?;
        let artist = artist.trim();
        let title = title.trim();
        if title.is_empty() {
            return None;
        }
        return Some(MediaState {
            is_playing: true,
            title: title.to_owned(),
            artist: artist.to_owned(),
            album: String::new(),
            source_app: "Spotify".to_owned(),
        });
    }

    if is_browser_exe(exe_lower) {
        let cleaned = strip_browser_suffix(trimmed);
        if let Some(body) = cleaned.strip_suffix(" - YouTube Music") {
            return parse_site_media(body, "YouTube Music", true);
        }
        if let Some(body) = cleaned.strip_suffix(" - YouTube") {
            return parse_site_media(body, "YouTube", true);
        }
        if let Some(body) = cleaned.strip_suffix(" - Twitch") {
            return parse_site_media(body, "Twitch", false);
        }
        if let Some(body) = cleaned.strip_suffix(" - SoundCloud") {
            return parse_site_media(body, "SoundCloud", true);
        }
        if let Some(body) = cleaned.strip_suffix(" - Apple Music") {
            return parse_site_media(body, "Apple Music", true);
        }
        if let Some(body) = cleaned.strip_suffix(" - Deezer") {
            return parse_site_media(body, "Deezer", true);
        }
        if let Some(body) = cleaned.strip_suffix(" - TIDAL") {
            return parse_site_media(body, "TIDAL", true);
        }
        if let Some(body) = cleaned
            .strip_suffix(" | Spotify")
            .or_else(|| cleaned.strip_suffix(" - Spotify"))
        {
            return parse_site_media(body, "Spotify", true);
        }
        return None;
    }

    if exe_lower == "vlc.exe"
        && let Some(body) = trimmed.strip_suffix(" - VLC media player")
    {
        return parse_site_media(body, "VLC", true);
    }

    None
}

fn parse_site_media(body: &str, source_app: &str, split_artist_title: bool) -> Option<MediaState> {
    let body = body.trim();
    if body.is_empty()
        || body.eq_ignore_ascii_case(source_app)
        || body.eq_ignore_ascii_case("Home")
        || body.eq_ignore_ascii_case("Inicio")
        || body.eq_ignore_ascii_case("Subscriptions")
        || body.eq_ignore_ascii_case("Suscripciones")
    {
        return None;
    }

    let (artist, title) = if split_artist_title
        && let Some((a, t)) = body.split_once(" - ")
        && !a.trim().is_empty()
        && !t.trim().is_empty()
    {
        (a.trim().to_owned(), t.trim().to_owned())
    } else {
        (source_app.to_owned(), body.to_owned())
    };

    Some(MediaState {
        is_playing: true,
        title,
        artist,
        album: String::new(),
        source_app: source_app.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spotify_playing_and_paused_titles() {
        let playing = parse_media_window_title("spotify.exe", "MEMI - LOVE SONG")
            .expect("spotify playing title");
        assert!(playing.is_playing);
        assert_eq!(playing.artist, "MEMI");
        assert_eq!(playing.title, "LOVE SONG");
        assert_eq!(playing.source_app, "Spotify");

        assert!(parse_media_window_title("spotify.exe", "Spotify Premium").is_none());
        assert!(parse_media_window_title("spotify.exe", "Spotify Free").is_none());
    }

    #[test]
    fn parses_youtube_and_twitch_browser_tabs() {
        let yt = parse_media_window_title(
            "firefox.exe",
            "(2) Daft Punk - Instant Crush - YouTube — Mozilla Firefox",
        )
        .expect("youtube tab");
        assert!(yt.is_playing);
        assert_eq!(yt.artist, "Daft Punk");
        assert_eq!(yt.title, "Instant Crush");
        assert_eq!(yt.source_app, "YouTube");

        let tw = parse_media_window_title("chrome.exe", "IlloJuan - Twitch - Google Chrome")
            .expect("twitch tab");
        assert!(tw.is_playing);
        assert_eq!(tw.artist, "Twitch");
        assert_eq!(tw.title, "IlloJuan");
        assert_eq!(tw.source_app, "Twitch");
    }

    #[test]
    fn ignores_non_media_browser_tabs() {
        assert!(
            parse_media_window_title("firefox.exe", "ak1ta4/mado — Mozilla Firefox").is_none()
        );
        assert!(parse_media_window_title("firefox.exe", "YouTube — Mozilla Firefox").is_none());
    }
}


/// Decodes raw JPEG/PNG image bytes into premultiplied BGRA `(w, h, bytes)` scaled to <= 128x128
/// using Windows Imaging (`BitmapDecoder`) on an MTA thread.
pub fn decode_image_bytes_to_bgra(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let owned = bytes.to_vec();
    run_on_mta(move || Ok(decode_image_bytes_inner(&owned)))
        .ok()
        .flatten()
}

fn decode_image_bytes_inner(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let stream = InMemoryRandomAccessStream::new().ok()?;
    let writer = DataWriter::CreateDataWriter(&stream).ok()?;
    writer.WriteBytes(bytes).ok()?;
    writer.StoreAsync().ok()?.get().ok()?;
    writer.FlushAsync().ok()?.get().ok()?;
    let _ = writer.DetachStream();
    stream.Seek(0).ok()?;

    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.get().ok()?;
    let src_w = decoder.PixelWidth().ok()?;
    let src_h = decoder.PixelHeight().ok()?;
    if src_w == 0 || src_h == 0 {
        return None;
    }
    let scale = (128.0 / (src_w.max(src_h) as f32)).min(1.0);
    let dst_w = ((src_w as f32) * scale).round().max(1.0) as u32;
    let dst_h = ((src_h as f32) * scale).round().max(1.0) as u32;
    let transform = BitmapTransform::new().ok()?;
    let _ = transform.SetScaledWidth(dst_w);
    let _ = transform.SetScaledHeight(dst_h);
    let provider = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .get()
        .ok()?;
    let px = provider.DetachPixelData().ok()?;
    if px.len() < (dst_w * dst_h * 4) as usize {
        return None;
    }
    Some((dst_w, dst_h, px.to_vec()))
}
