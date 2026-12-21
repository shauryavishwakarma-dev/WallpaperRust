//! Windows desktop wallpaper window hosting (Progman/WorkerW embedding,
//! multi-monitor lifecycle, DPI handling, fullscreen/battery pause, and input forwarding).

pub mod app_embed;
pub mod embed;
pub mod error;
pub mod host;
pub mod input;
#[cfg(not(target_os = "windows"))]
pub mod linux_backend;
pub mod monitor;
pub mod pause;
#[cfg(target_os = "windows")]
pub mod raii;
pub mod tray;
pub mod window;

#[cfg(not(target_os = "windows"))]
pub use app_embed::{AppWallpaperConfig, EmbeddedAppWallpaper};
#[cfg(target_os = "windows")]
pub use app_embed::{AppWallpaperConfig, EmbeddedAppWallpaper, reparent_window_into_host};
#[cfg(not(target_os = "windows"))]
pub use embed::{
    DesktopEmbedTarget, DesktopHierarchySnapshot, EmbeddingMode, SurfaceCompositionHint,
};
#[cfg(target_os = "windows")]
pub use embed::{
    DesktopEmbedTarget, DesktopHierarchySnapshot, EmbeddingMode, SurfaceCompositionHint,
    attach_window_to_desktop, inspect_desktop_hierarchy, list_top_level_shell_windows,
    probe_and_prepare_desktop, refresh_desktop_surface,
};
pub use error::{DesktopHostError, Result};
pub use host::{DesktopHost, DesktopHostConfig, HostFrameEvents};
#[cfg(target_os = "windows")]
pub use input::{
    CursorSnapshot, poll_left_mouse_button, project_cursor_to_monitors, register_raw_mouse_input,
    sample_cursor_snapshot,
};
#[cfg(not(target_os = "windows"))]
pub use input::{
    CursorSnapshot, poll_left_mouse_button, project_cursor_to_monitors, sample_cursor_snapshot,
};
#[cfg(not(target_os = "windows"))]
pub use linux_backend::{
    LinuxSessionInfo, check_runtime_libraries, detect_linux_session, enumerate_monitors_linux,
    gnome_bridge_available, ipc_socket_path, query_linux_on_battery, query_linux_power_saver,
};
#[cfg(not(target_os = "windows"))]
pub use monitor::{
    DEFAULT_DPI, MonitorInfo, MonitorTopologyDiff, PixelRect, enable_per_monitor_dpi_awareness,
    enumerate_monitors,
};
#[cfg(target_os = "windows")]
pub use monitor::{
    DEFAULT_DPI, MonitorInfo, MonitorTopologyDiff, PixelRect, enable_per_monitor_dpi_awareness,
    enumerate_monitors, map_screen_rect_to_parent,
};
pub use pause::{
    AppPauseRule, AppRuleBehavior, FullscreenPauseScope, PausePolicy, PauseReason, PauseSignals,
    evaluate_app_rule_mute, evaluate_pause_states, query_battery_saver_active,
    query_on_battery_power, sample_live_pause_signals,
};
pub use tray::{SystemTrayIcon, TrayCommand};
#[cfg(not(target_os = "windows"))]
pub use window::WallpaperWindow;
#[cfg(target_os = "windows")]
pub use window::{EmbeddedWindowInspection, Synthetic24h2Host, WallpaperWindow};

/// Hints Windows to trim unused load-time heap pages from this process's working set
/// (via `SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0)`).
///
/// Safe to call once after heavy one-time scene loading (`.pkg` parsing, image decoding,
/// shader compilation) has dropped its temporary buffers.
#[cfg(target_os = "windows")]
pub fn trim_process_working_set() {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // SAFETY: `GetCurrentProcess()` returns a pseudo-handle valid for the calling process,
    // and passing `usize::MAX` for both min and max sizes is the documented Win32 signal
    // asking the OS memory manager to trim unused load-time pages from the working set.
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_process_working_set() {}

/// Drops the calling worker process to `BELOW_NORMAL_PRIORITY_CLASS` once initial heavy
/// asset/shader loading has finished, so steady-state wallpaper rendering yields gracefully
/// to foreground games and `frame-ui` while initial switches still run at full CPU speed.
#[cfg(target_os = "windows")]
pub fn lower_process_priority_below_normal() {
    use windows::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, SetPriorityClass,
    };
    // SAFETY: `GetCurrentProcess()` returns a valid pseudo-handle for the current process.
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn lower_process_priority_below_normal() {}

#[cfg(target_os = "windows")]
fn collect_descendant_pids(root_pid: u32) -> Vec<u32> {
    use std::mem::size_of;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` takes a read-only process snapshot.
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    if snap.is_invalid() {
        return Vec::new();
    }

    let mut edges: Vec<(u32, u32)> = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `snap` is a valid snapshot handle and `entry.dwSize` matches `PROCESSENTRY32W`.
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            edges.push((entry.th32ParentProcessID, entry.th32ProcessID));
            // SAFETY: Continuing iteration over the same valid snapshot handle.
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    // SAFETY: Closing the snapshot handle acquired above.
    unsafe {
        let _ = CloseHandle(snap);
    }

    let mut descendants = Vec::new();
    let mut frontier = vec![root_pid];
    while let Some(parent) = frontier.pop() {
        for &(ppid, pid) in &edges {
            if ppid == parent && pid != root_pid && !descendants.contains(&pid) {
                descendants.push(pid);
                frontier.push(pid);
            }
        }
    }
    descendants
}

/// Trims unused working-set pages for the calling process **and** all descendant child processes
/// (such as WebView2's `msedgewebview2.exe` browser, renderer, and GPU sub-processes).
#[cfg(target_os = "windows")]
pub fn trim_process_tree_working_sets() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_SET_QUOTA, SetProcessWorkingSetSize,
    };

    trim_process_working_set();
    // SAFETY: `GetCurrentProcessId()` is a pure read-only Win32 query.
    let self_pid = unsafe { GetCurrentProcessId() };
    for pid in collect_descendant_pids(self_pid) {
        // SAFETY: Requesting only `PROCESS_SET_QUOTA` for our own descendant process.
        if let Ok(handle) = unsafe { OpenProcess(PROCESS_SET_QUOTA, false, pid) }
            && !handle.is_invalid()
        {
            // SAFETY: `usize::MAX` min/max requests Windows to trim idle working-set pages.
            unsafe {
                let _ = SetProcessWorkingSetSize(handle, usize::MAX, usize::MAX);
                let _ = CloseHandle(handle);
            }
        }
    }
}

/// Trims unused working-set pages for the calling process and any direct `msedgewebview2.exe`
/// child sub-tree (without touching sibling non-WebView2 children such as `frame-tools.exe`).
#[cfg(target_os = "windows")]
pub fn trim_webview_children_working_sets() {
    use std::mem::size_of;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_SET_QUOTA, SetProcessWorkingSetSize,
    };

    trim_process_working_set();
    // SAFETY: `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` takes a read-only process snapshot.
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return;
    };
    if snap.is_invalid() {
        return;
    }

    let mut rows: Vec<(u32, u32, String)> = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `snap` is valid and `entry.dwSize` matches `PROCESSENTRY32W`.
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_ascii_lowercase();
            rows.push((entry.th32ParentProcessID, entry.th32ProcessID, name));
            // SAFETY: Continuing iteration over the same valid snapshot handle.
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    // SAFETY: Closing the snapshot handle acquired above.
    unsafe {
        let _ = CloseHandle(snap);
    }

    // SAFETY: `GetCurrentProcessId()` is a pure read-only Win32 query.
    let self_pid = unsafe { GetCurrentProcessId() };
    let mut frontier: Vec<u32> = rows
        .iter()
        .filter(|(ppid, pid, name)| {
            *ppid == self_pid && *pid != self_pid && name == "msedgewebview2.exe"
        })
        .map(|(_, pid, _)| *pid)
        .collect();
    let mut targets = frontier.clone();
    while let Some(parent) = frontier.pop() {
        for (ppid, pid, _) in &rows {
            if *ppid == parent && *pid != self_pid && !targets.contains(pid) {
                targets.push(*pid);
                frontier.push(*pid);
            }
        }
    }

    for pid in targets {
        // SAFETY: Requesting only `PROCESS_SET_QUOTA` for our own WebView2 sub-process.
        if let Ok(handle) = unsafe { OpenProcess(PROCESS_SET_QUOTA, false, pid) }
            && !handle.is_invalid()
        {
            // SAFETY: `usize::MAX` min/max requests Windows to trim idle working-set pages.
            unsafe {
                let _ = SetProcessWorkingSetSize(handle, usize::MAX, usize::MAX);
                let _ = CloseHandle(handle);
            }
        }
    }
}

/// Drops the calling process and all descendant child processes (e.g. `msedgewebview2.exe`)
/// to `BELOW_NORMAL_PRIORITY_CLASS` so background web wallpapers yield CPU to foreground apps.
#[cfg(target_os = "windows")]
pub fn lower_process_tree_priority_below_normal() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcessId, OpenProcess, PROCESS_SET_INFORMATION,
        SetPriorityClass,
    };

    lower_process_priority_below_normal();
    // SAFETY: `GetCurrentProcessId()` is a pure read-only Win32 query.
    let self_pid = unsafe { GetCurrentProcessId() };
    for pid in collect_descendant_pids(self_pid) {
        // SAFETY: Requesting only `PROCESS_SET_INFORMATION` for our own descendant process.
        if let Ok(handle) = unsafe { OpenProcess(PROCESS_SET_INFORMATION, false, pid) }
            && !handle.is_invalid()
        {
            // SAFETY: Lowering priority class of a descendant process owned by this session.
            unsafe {
                let _ = SetPriorityClass(handle, BELOW_NORMAL_PRIORITY_CLASS);
                let _ = CloseHandle(handle);
            }
        }
    }
}

/// Signals an existing named Win32 event (used by background wallpaper workers to notify
/// `WallpaperSupervisor` that frame 1 has presented so any retiring worker can exit with
/// zero blank-desktop gap).
#[cfg(target_os = "windows")]
pub fn signal_named_event(name: &str) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    use windows::core::PCWSTR;

    if name.is_empty() {
        return;
    }
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is NUL-terminated UTF-16 valid across the `OpenEventW` call; if a valid
    // handle is returned we signal it and close it immediately before returning.
    unsafe {
        if let Ok(handle) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR::from_raw(wide.as_ptr())) {
            let _ = SetEvent(handle);
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_process_tree_working_sets() {}

#[cfg(not(target_os = "windows"))]
pub fn trim_webview_children_working_sets() {}

#[cfg(not(target_os = "windows"))]
pub fn lower_process_tree_priority_below_normal() {}

#[cfg(not(target_os = "windows"))]
pub fn signal_named_event(_name: &str) {}

/// Returns the crate identifier for smoke testing the workspace layout.
#[must_use]
pub const fn crate_name() -> &'static str {
    "frame-desktop-host"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_smoke_test() {
        assert_eq!(crate_name(), "frame-desktop-host");
    }
}
