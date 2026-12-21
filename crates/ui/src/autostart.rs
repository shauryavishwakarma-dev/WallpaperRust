//! Windows auto-start manager supporting instant per-user Task Scheduler logon tasks
//! (bypassing Explorer's 10–30 second `StartupDelayInMSec` without requiring Admin/UAC)
//! with automatic `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` fallback.
//!
//! Never modifies Task Scheduler or the Windows Registry unless the user explicitly toggles
//! **Start with Windows** in Settings and saves.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::PCWSTR;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "frame-rust";
const TASK_NAME: &str = "frame-rust";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// RAII wrapper around an opened Win32 `HKEY`.
struct OwnedRegKey(HKEY);

impl Drop for OwnedRegKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` was successfully opened by `RegOpenKeyExW` and is owned here.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

fn encode_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Formats the quoted Windows `Run` command line launching `exe_path` directly into the tray.
#[must_use]
pub fn format_autostart_command(exe_path: &Path) -> String {
    format!("\"{}\" --minimized", exe_path.display())
}

/// Builds a UTF-16-ready Windows Task Scheduler 1.2 XML definition that runs `exe_path`
/// immediately on logon for `user_id` (`DOMAIN\USER`) at `LeastPrivilege` (no Admin/UAC required),
/// bypassing Explorer's startup delay and never timing out or blocking on battery power.
#[must_use]
pub fn build_logon_task_xml(exe_path: &Path, user_id: &str) -> String {
    let escaped_user = xml_escape(user_id);
    let escaped_exe = xml_escape(&exe_path.display().to_string());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{escaped_user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{escaped_user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{escaped_exe}</Command>
      <Arguments>--minimized</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

fn current_windows_user_id() -> Option<String> {
    let user = std::env::var("USERNAME").ok()?;
    let trimmed = user.trim();
    if trimmed.is_empty() {
        return None;
    }
    match std::env::var("USERDOMAIN") {
        Ok(domain) if !domain.trim().is_empty() => Some(format!("{}\\{trimmed}", domain.trim())),
        _ => Some(trimmed.to_string()),
    }
}

fn schtasks_path() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    format!(r"{root}\System32\schtasks.exe")
}

fn is_scheduled_task_enabled() -> bool {
    Command::new(schtasks_path())
        .args(["/Query", "/TN", TASK_NAME])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

fn create_scheduled_task(exe_path: &Path) -> Result<(), String> {
    let user_id = current_windows_user_id()
        .ok_or_else(|| "could not resolve current Windows user for scheduled task".to_string())?;
    let xml = build_logon_task_xml(exe_path, &user_id);
    // Encode as UTF-16 LE with BOM as required by `schtasks /XML`.
    let mut bytes = Vec::with_capacity(2 + xml.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let xml_path =
        std::env::temp_dir().join(format!("frame-rust-autostart-{}.xml", std::process::id()));
    std::fs::write(&xml_path, &bytes).map_err(|e| format!("failed to write task XML: {e}"))?;
    let output = Command::new(schtasks_path())
        .args(["/Create", "/F", "/TN", TASK_NAME, "/XML"])
        .arg(&xml_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let _ = std::fs::remove_file(&xml_path);
    match output {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("schtasks failed ({}): {stderr}", out.status))
        }
        Err(e) => Err(format!("failed to invoke schtasks: {e}")),
    }
}

fn delete_scheduled_task() {
    let _ = Command::new(schtasks_path())
        .args(["/Delete", "/F", "/TN", TASK_NAME])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn is_registry_run_enabled() -> bool {
    let subkey = encode_wide(RUN_SUBKEY);
    let mut raw = HKEY::default();
    // SAFETY: `subkey` is NUL-terminated UTF-16 and `raw` receives the opened key handle.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE,
            &mut raw,
        )
    };
    if status.is_err() {
        return false;
    }
    let key = OwnedRegKey(raw);
    let name = encode_wide(VALUE_NAME);
    let mut byte_len = 0u32;
    // SAFETY: Querying value presence/size with `None` data pointer is documented Win32 behavior.
    let q = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            None,
            None,
            None,
            Some(&mut byte_len),
        )
    };
    q.is_ok() && byte_len > 2
}

fn set_registry_run_enabled(enabled: bool, exe_path: Option<&Path>) -> Result<(), String> {
    let subkey = encode_wide(RUN_SUBKEY);
    let mut raw = HKEY::default();
    // SAFETY: `subkey` is NUL-terminated UTF-16 and `raw` receives the opened key handle.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut raw,
        )
    };
    if status.is_err() {
        return Err(format!("Failed to open HKCU Run registry key: {status:?}"));
    }
    let key = OwnedRegKey(raw);
    let name = encode_wide(VALUE_NAME);

    if enabled {
        let exe = exe_path.ok_or_else(|| "missing executable path".to_string())?;
        let cmd = format_autostart_command(exe);
        let wide = encode_wide(&cmd);
        let bytes =
            // SAFETY: `wide` is a valid aligned `Vec<u16>` slice reinterpreted as little-endian bytes for `REG_SZ`.
            unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
        // SAFETY: `key.0` is open with `KEY_SET_VALUE`, `name` is NUL-terminated, and `bytes` is NUL-terminated UTF-16.
        let res =
            unsafe { RegSetValueExW(key.0, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(bytes)) };
        if res.is_err() {
            return Err(format!(
                "Failed to write HKCU Run auto-start entry: {res:?}"
            ));
        }
    } else {
        // SAFETY: `key.0` is open with `KEY_SET_VALUE` and `name` is NUL-terminated UTF-16.
        let res = unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) };
        // Deleting a non-existent value (`ERROR_FILE_NOT_FOUND = 2`) is already disabled.
        if res.is_err() && res.0 != 2 {
            return Err(format!(
                "Failed to remove HKCU Run auto-start entry: {res:?}"
            ));
        }
    }
    Ok(())
}

/// Returns `true` if either the fast Task Scheduler logon task or `HKCU\...\Run\frame-rust` is present.
#[must_use]
pub fn is_autostart_enabled() -> bool {
    is_scheduled_task_enabled() || is_registry_run_enabled()
}

/// Enables or disables automatic startup for the current `frame-rust` executable.
///
/// When enabled, prefers a per-user `LeastPrivilege` Task Scheduler logon task (zero Admin/UAC,
/// no Explorer startup delay) and removes any legacy `HKCU\...\Run` entry to avoid duplicate
/// launches. Automatically falls back to `HKCU\...\Run` if Task Scheduler is unavailable.
pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Failed to locate frame-rust executable path: {e}"))?;
        match create_scheduled_task(&exe) {
            Ok(()) => {
                tracing::info!("enabled instant Task Scheduler logon auto-start");
                let _ = set_registry_run_enabled(false, None);
                Ok(())
            }
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    "Task Scheduler logon task unavailable; falling back to HKCU Run"
                );
                set_registry_run_enabled(true, Some(&exe))
            }
        }
    } else {
        delete_scheduled_task();
        set_registry_run_enabled(false, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_quoted_minimized_autostart_command() {
        let cmd = format_autostart_command(Path::new(r"C:\Program Files\frame-rust\frame-ui.exe"));
        assert_eq!(
            cmd,
            r#""C:\Program Files\frame-rust\frame-ui.exe" --minimized"#
        );
    }

    #[test]
    fn builds_escaped_least_privilege_logon_task_xml() {
        let xml = build_logon_task_xml(
            Path::new(r"C:\Users\A&B\AppData\Local\Programs\frame-rust\frame-rust.exe"),
            r"PC\Alice",
        );
        assert!(xml.contains("<LogonTrigger>"));
        assert!(xml.contains("<UserId>PC\\Alice</UserId>"));
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("C:\\Users\\A&amp;B\\AppData"));
        assert!(xml.contains("<Arguments>--minimized</Arguments>"));
    }

    #[test]
    fn read_only_autostart_query_succeeds_without_modifying_registry() {
        let _ = is_autostart_enabled();
    }
}
