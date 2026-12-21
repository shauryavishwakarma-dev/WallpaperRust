//! Runtime-selected Linux desktop backend detection, monitor enumeration, power/lock
//! pause signals, and runtime library diagnostics.

use std::path::Path;
use std::process::Command;

use crate::embed::EmbeddingMode;
use crate::monitor::{DEFAULT_DPI, MonitorInfo, PixelRect};

/// Detected Linux runtime environment summary.
#[derive(Debug, Clone)]
pub struct LinuxSessionInfo {
    /// Selected embedding strategy.
    pub mode: EmbeddingMode,
    /// `true` if `WAYLAND_DISPLAY` is set.
    pub is_wayland: bool,
    /// `true` if `DISPLAY` is set.
    pub is_x11: bool,
    /// Normalized `XDG_CURRENT_DESKTOP` value.
    pub desktop: String,
    /// Actionable human-readable warnings (e.g., Wayland app-reparenting notice or missing extension).
    pub notices: Vec<String>,
}

/// Detects the active Linux display server and desktop environment to select the best backend.
#[must_use]
pub fn detect_linux_session() -> LinuxSessionInfo {
    let wayland_display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    let x11_display = std::env::var("DISPLAY").unwrap_or_default();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_wayland = !wayland_display.trim().is_empty();
    let is_x11 = !x11_display.trim().is_empty();
    let mut notices = Vec::new();

    let mode = if is_wayland {
        if desktop.contains("gnome") {
            if !gnome_bridge_available() {
                notices.push(
                    "GNOME Wayland detected; install/enable the companion extension in extensions/gnome-shell/ for behind-icons placement and fullscreen detection.".to_string(),
                );
            }
            EmbeddingMode::GnomeShellExtension
        } else {
            // Hyprland, Sway, Niri, River, COSMIC, Labwc, KDE Plasma all support wlr-layer-shell.
            EmbeddingMode::WaylandLayerShell
        }
    } else {
        EmbeddingMode::X11DesktopFallback
    };

    LinuxSessionInfo {
        mode,
        is_wayland,
        is_x11,
        desktop,
        notices,
    }
}

/// Checks whether the companion GNOME Shell extension D-Bus bridge is currently reachable.
#[must_use]
pub fn gnome_bridge_available() -> bool {
    Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "io.github.frame_rust.GnomeBridge",
            "--object-path",
            "/io/github/frame_rust/GnomeBridge",
            "--method",
            "io.github.frame_rust.GnomeBridge.GetMonitors",
        ])
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Probes optional runtime shared libraries (`libmpv`, `webkit2gtk-4.1`, `libvulkan`) and
/// returns actionable human-readable guidance for any missing libraries.
#[must_use]
pub fn check_runtime_libraries() -> Vec<String> {
    let mut missing = Vec::new();
    let has_mpv = [
        "/usr/lib",
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
    ]
    .iter()
    .any(|dir| {
        Path::new(dir).join("libmpv.so.2").exists() || Path::new(dir).join("libmpv.so.1").exists()
    });
    if !has_mpv {
        missing.push(
            "Missing libmpv (libmpv.so.2 / libmpv.so.1): hardware-accelerated video wallpapers will fall back to WebKitGTK or remain unavailable until installed (e.g. `sudo apt install libmpv2`, `sudo dnf install mpv-libs`, `sudo pacman -S mpv`).".to_string(),
        );
    }
    let has_webkit = [
        "/usr/lib",
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
    ]
    .iter()
    .any(|dir| Path::new(dir).join("libwebkit2gtk-4.1.so.0").exists());
    if !has_webkit {
        missing.push(
            "Missing libwebkit2gtk-4.1.so.0: required for frame-ui and Web wallpapers (e.g. `sudo apt install libwebkit2gtk-4.1-0`, `sudo dnf install webkit2gtk4.1`, `sudo pacman -S webkit2gtk-4.1`).".to_string(),
        );
    }
    let has_vulkan = [
        "/usr/lib",
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
    ]
    .iter()
    .any(|dir| Path::new(dir).join("libvulkan.so.1").exists());
    if !has_vulkan {
        missing.push(
            "Missing libvulkan.so.1: falling back to OpenGL/GLES renderer. Install your GPU's Vulkan ICD for best performance.".to_string(),
        );
    }
    missing
}

/// Reads Linux AC/battery state from `/sys/class/power_supply/` without external dependencies.
#[must_use]
pub fn query_linux_on_battery() -> bool {
    let root = Path::new("/sys/class/power_supply");
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    let mut saw_battery = false;
    let mut any_ac_online = false;
    for entry in entries.flatten() {
        let p = entry.path();
        let kind = std::fs::read_to_string(p.join("type"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if kind == "battery" {
            saw_battery = true;
            let status = std::fs::read_to_string(p.join("status"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if status == "discharging" {
                return true;
            }
        } else if (kind == "mains" || kind == "usb")
            && std::fs::read_to_string(p.join("online"))
                .unwrap_or_default()
                .trim()
                == "1"
        {
            any_ac_online = true;
        }
    }
    saw_battery && !any_ac_online
}

/// Queries `powerprofilesctl get` for `power-saver` mode.
#[must_use]
pub fn query_linux_power_saver() -> bool {
    Command::new("powerprofilesctl")
        .arg("get")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .eq_ignore_ascii_case("power-saver")
        })
}

/// Enumerates connected monitors via `xrandr --listmonitors` (works on X11 and XWayland).
#[must_use]
pub fn enumerate_monitors_linux() -> Vec<MonitorInfo> {
    if let Ok(out) = Command::new("xrandr").arg("--listmonitors").output()
        && out.status.success()
    {
        let parsed = parse_xrandr_listmonitors(&String::from_utf8_lossy(&out.stdout));
        if !parsed.is_empty() {
            return parsed;
        }
    }
    Vec::new()
}

/// Parses `xrandr --listmonitors` lines such as:
/// `0: +*DP-1 2560/597x1440/336+0+0  DP-1`
#[must_use]
pub fn parse_xrandr_listmonitors(output: &str) -> Vec<MonitorInfo> {
    let mut monitors = Vec::new();
    for (idx, line) in output.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Monitors:") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let flags_and_name = parts[1];
        let is_primary = flags_and_name.contains('*');
        let geom = parts[2];
        let name = parts[3].to_string();
        if let Some((w_part, rest)) = geom.split_once('x') {
            let w_px = w_part.split('/').next().and_then(|s| s.parse::<i32>().ok());
            let mut h_and_pos = rest.split('+');
            let h_px = h_and_pos
                .next()
                .and_then(|s| s.split('/').next())
                .and_then(|s| s.parse::<i32>().ok());
            let x_px = h_and_pos
                .next()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            let y_px = h_and_pos
                .next()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            if let (Some(w), Some(h)) = (w_px, h_px)
                && w > 0
                && h > 0
            {
                let bounds = PixelRect::new(x_px, y_px, x_px + w, y_px + h);
                monitors.push(MonitorInfo {
                    device_name: name,
                    handle: (idx as isize) + 1,
                    bounds,
                    work_area: bounds,
                    dpi_x: DEFAULT_DPI,
                    dpi_y: DEFAULT_DPI,
                    is_primary,
                });
            }
        }
    }
    monitors.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| a.device_name.cmp(&b.device_name))
    });
    monitors
}

/// Returns the per-user Unix domain socket path for `frame-ui` <-> `frame-tools` IPC.
#[must_use]
pub fn ipc_socket_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("frame-rust.sock")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xrandr_listmonitors_output() {
        let sample = "\
Monitors: 2
 0: +*DP-1 2560/597x1440/336+0+0  DP-1
 1: +HDMI-1 1920/527x1080/296+2560+0  HDMI-1
";
        let mons = parse_xrandr_listmonitors(sample);
        assert_eq!(mons.len(), 2);
        assert_eq!(mons[0].device_name, "DP-1");
        assert!(mons[0].is_primary);
        assert_eq!(mons[0].bounds, PixelRect::new(0, 0, 2560, 1440));
        assert_eq!(mons[1].device_name, "HDMI-1");
        assert!(!mons[1].is_primary);
        assert_eq!(mons[1].bounds, PixelRect::new(2560, 0, 4480, 1080));
    }

    #[test]
    fn detects_session_and_socket_path_without_panicking() {
        let info = detect_linux_session();
        assert!(!format!("{:?}", info.mode).is_empty());
        let sock = ipc_socket_path();
        assert!(sock.to_string_lossy().ends_with("frame-rust.sock"));
    }
}
