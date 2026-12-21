//! Desktop GUI application (`frame-ui`) built on a native window + on-demand
//! system webview (`wry`: WebView2 on Windows, WebKitGTK on Linux), Wallpaper Engine–inspired
//! library browser, dynamic `project.json` property inspector, multi-monitor display map,
//! system tray integration, and an isolated background wallpaper worker supervisor.

#[cfg(target_os = "windows")]
pub mod app;
pub mod archive;
#[cfg(target_os = "windows")]
pub mod autostart;
pub mod catalog;
#[cfg(target_os = "windows")]
pub mod hotkeys;
#[cfg(target_os = "windows")]
pub mod instance;
#[cfg(target_os = "windows")]
pub mod ipc;
#[cfg(not(target_os = "windows"))]
pub mod linux_app;
#[cfg(not(target_os = "windows"))]
pub mod linux_mpv;
#[cfg(not(target_os = "windows"))]
pub mod linux_sources;
#[cfg(target_os = "windows")]
pub mod protocol;
#[cfg(target_os = "windows")]
pub mod sources;
#[cfg(target_os = "windows")]
pub mod supervisor;
#[cfg(target_os = "windows")]
pub mod updater;
#[cfg(target_os = "windows")]
pub mod window;
#[cfg(target_os = "windows")]
pub mod workshop;

/// Returns the per-user diagnostics log directory:
/// - Windows: `%LOCALAPPDATA%\frame-rust\logs`
/// - Linux/Unix: `$XDG_STATE_HOME/frame-rust/logs` (or `~/.local/state/frame-rust/logs`)
#[must_use]
pub fn logs_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| std::path::PathBuf::from(h).join(".local/state"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("frame-rust").join("logs")
}

#[cfg(target_os = "windows")]
pub use app::{UiApp, UiAppConfig};
#[cfg(not(target_os = "windows"))]
pub use linux_app::{UiApp, UiAppConfig};
#[cfg(target_os = "windows")]
pub use supervisor::{SupervisorStatus, WallpaperSupervisor};

/// Returns the crate identifier for smoke testing the workspace layout.
#[must_use]
pub const fn crate_name() -> &'static str {
    "frame-ui"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_smoke_test() {
        assert_eq!(crate_name(), "frame-ui");
    }
}
