//! Audio subsystem error types.

use thiserror::Error;

/// Errors returned by Windows `CoreAudio` and `SoundSwitch` operations.
#[derive(Debug, Error)]
pub enum AudioError {
    /// Underlying Windows COM / `CoreAudio` API failure.
    #[error("Windows audio error: {0}")]
    Windows(#[from] windows::core::Error),

    /// No matching audio endpoint was found.
    #[error("no audio device found")]
    NoDeviceFound,

    /// No audio session matched the requested process ID.
    #[error("audio session for PID {0} not found")]
    SessionNotFound(u32),

    /// Device ID could not be converted to a valid Win32 wide string.
    #[error("invalid audio device ID: {0}")]
    InvalidDeviceId(String),
}
