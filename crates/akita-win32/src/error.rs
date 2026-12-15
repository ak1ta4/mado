//! Error types for Win32 platform services.

use thiserror::Error;

/// Errors returned by `akita-win32` platform services.
#[derive(Debug, Error)]
pub enum Win32Error {
    /// Underlying Windows API / `WinRT` failure.
    #[error("Win32 API call '{operation}' failed: {source}")]
    Win32Api {
        operation: &'static str,
        #[source]
        source: windows_core::Error,
    },

    /// Invalid hotkey specification string.
    #[error("invalid hotkey specification '{0}'")]
    InvalidHotkey(String),

    /// Standard I/O error (e.g., `GlazeWM` IPC socket).
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization/deserialization error.
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),

    /// Generic platform error with context.
    #[error("{0}")]
    Message(String),
}

impl Win32Error {
    /// Wraps a `windows_core::Error` with the failing operation name.
    pub fn api(operation: &'static str, source: windows_core::Error) -> Self {
        Self::Win32Api { operation, source }
    }
}
