//! Error types for `frame-desktop-host`.

use std::fmt;

/// Errors returned by desktop host platform and embedding operations.
#[derive(Debug)]
pub enum DesktopHostError {
    /// A Win32 API call failed with an HRESULT / last-error wrapper.
    #[cfg(target_os = "windows")]
    Win32 {
        /// Human-readable operation name.
        operation: &'static str,
        /// Underlying Windows error.
        source: windows::core::Error,
    },
    /// A Linux desktop-host (Wayland/X11/D-Bus/portal) operation failed.
    #[cfg(not(target_os = "windows"))]
    Platform(String),
    /// Explorer's `Progman` window could not be located.
    ProgmanNotFound,
    /// Neither Windows 11 24H2 Raised Desktop nor classic `WorkerW` could be located.
    DesktopTargetNotFound,
    /// No active display monitors were enumerated.
    NoMonitorsFound,
    /// A window handle was invalid or null when a non-null handle was required.
    InvalidWindowHandle(&'static str),
    /// Launching or embedding an external application wallpaper failed.
    AppEmbed(String),
}

impl fmt::Display for DesktopHostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(target_os = "windows")]
            Self::Win32 { operation, source } => {
                write!(f, "Win32 call `{operation}` failed: {source}")
            }
            #[cfg(not(target_os = "windows"))]
            Self::Platform(msg) => write!(f, "Linux desktop host error: {msg}"),
            Self::ProgmanNotFound => write!(f, "Explorer `Progman` window not found"),
            Self::DesktopTargetNotFound => {
                write!(
                    f,
                    "Failed to locate desktop embedding target (Progman/WorkerW)"
                )
            }
            Self::NoMonitorsFound => write!(f, "No active display monitors found"),
            Self::InvalidWindowHandle(ctx) => write!(f, "Invalid window handle: {ctx}"),
            Self::AppEmbed(msg) => write!(f, "Application wallpaper error: {msg}"),
        }
    }
}

impl std::error::Error for DesktopHostError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            #[cfg(target_os = "windows")]
            Self::Win32 { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Convenience result alias for `frame-desktop-host`.
pub type Result<T> = std::result::Result<T, DesktopHostError>;

#[cfg(target_os = "windows")]
pub(crate) fn win32_err(operation: &'static str, source: windows::core::Error) -> DesktopHostError {
    DesktopHostError::Win32 { operation, source }
}

#[cfg(target_os = "windows")]
pub(crate) fn last_win32_err(operation: &'static str) -> DesktopHostError {
    DesktopHostError::Win32 {
        operation,
        source: windows::core::Error::from_thread(),
    }
}
