//! Windows Global System Media Transport Controls (GSMTC) client.

use akita_core::state::MediaState;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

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

fn run_on_mta<T, F>(f: F) -> Result<T, Win32Error>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, Win32Error> + Send + 'static,
{
    std::thread::spawn(move || {
        let _com = ComGuard::init_mta()?;
        f()
    })
    .join()
    .map_err(|_| Win32Error::Message("GSMTC background thread panicked".to_owned()))?
}

/// Client for querying and controlling Windows GSMTC media sessions.
#[derive(Debug, Clone)]
pub struct GsmtcClient {
    ignore_apps: Vec<String>,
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
        Self { ignore_apps }
    }

    /// Queries the active media session on a background MTA thread.
    ///
    /// Gracefully returns [`MediaState::default()`] if no active non-ignored session exists.
    pub fn query_media(&self) -> MediaState {
        let ignore_apps = self.ignore_apps.clone();
        run_on_mta(move || query_media_inner(&ignore_apps)).unwrap_or_default()
    }

    /// Toggles play/pause on the active non-ignored media session.
    pub fn play_pause(&self) -> Result<(), Win32Error> {
        let ignore_apps = self.ignore_apps.clone();
        run_on_mta(move || {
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
        })
    }

    /// Skips to the next track on the active non-ignored media session.
    pub fn next(&self) -> Result<(), Win32Error> {
        let ignore_apps = self.ignore_apps.clone();
        run_on_mta(move || {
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
        })
    }

    /// Skips to the previous track on the active non-ignored media session.
    pub fn previous(&self) -> Result<(), Win32Error> {
        let ignore_apps = self.ignore_apps.clone();
        run_on_mta(move || {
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
        })
    }
}

fn is_ignored(source_app: &str, ignore_apps: &[String]) -> bool {
    let lower = source_app.to_ascii_lowercase();
    ignore_apps
        .iter()
        .any(|pat| !pat.is_empty() && lower.contains(&pat.to_ascii_lowercase()))
}

fn active_session(
    ignore_apps: &[String],
) -> Result<Option<GlobalSystemMediaTransportControlsSession>, Win32Error> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .map_err(|e| Win32Error::api("GSMTC::RequestAsync", e))?
        .get()
        .map_err(|e| Win32Error::api("GSMTC::RequestAsync::get", e))?;

    if let Ok(current) = manager.GetCurrentSession() {
        let app = current
            .SourceAppUserModelId()
            .map_or_default(|s| s.to_string_lossy());
        if !is_ignored(&app, ignore_apps) {
            return Ok(Some(current));
        }
    }

    let sessions = manager
        .GetSessions()
        .map_err(|e| Win32Error::api("GSMTC::GetSessions", e))?;
    let count = sessions.Size().unwrap_or(0);
    for idx in 0..count {
        if let Ok(session) = sessions.GetAt(idx) {
            let app = session
                .SourceAppUserModelId()
                .map_or_default(|s| s.to_string_lossy());
            if !is_ignored(&app, ignore_apps) {
                return Ok(Some(session));
            }
        }
    }

    Ok(None)
}

fn query_media_inner(ignore_apps: &[String]) -> Result<MediaState, Win32Error> {
    let Some(session) = active_session(ignore_apps)? else {
        return Ok(MediaState::default());
    };

    let source_app = session
        .SourceAppUserModelId()
        .map_or_default(|s| s.to_string_lossy());

    let is_playing = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .is_ok_and(|status| {
            status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
        });

    let props = session
        .TryGetMediaPropertiesAsync()
        .map_err(|e| Win32Error::api("TryGetMediaPropertiesAsync", e))?
        .get()
        .map_err(|e| Win32Error::api("TryGetMediaPropertiesAsync::get", e))?;

    let title = props.Title().map_or_default(|s| s.to_string_lossy());
    let artist = props.Artist().map_or_default(|s| s.to_string_lossy());
    let album = props.AlbumTitle().map_or_default(|s| s.to_string_lossy());

    Ok(MediaState {
        is_playing,
        title,
        artist,
        album,
        source_app,
    })
}
