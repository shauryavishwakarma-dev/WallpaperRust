//! Zero-dependency native Windows (`WinHttp`) auto-update checker & `.msi` installer launcher
//! backed by GitHub Releases (`shauryavishwakarma-dev/EngineRust`).

use std::ffi::c_void;
use std::fs;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER,
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption,
};
use windows::core::PCWSTR;

/// GitHub repository queried for official releases.
pub const GITHUB_REPO_OWNER: &str = "shauryavishwakarma-dev";
/// GitHub repository name queried for official releases.
pub const GITHUB_REPO_NAME: &str = "EngineRust";
/// Current compiled application version (`Cargo.toml`).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Result of checking GitHub Releases for a newer version.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    /// Currently running application version (e.g. `"1.0.0"`).
    pub current_version: String,
    /// Latest release tag reported by GitHub (e.g. `"v1.1.0"`).
    pub latest_version: Option<String>,
    /// True strictly when `latest_version > current_version`.
    pub update_available: bool,
    /// Direct download URL for the preferred `.msi` installer (if attached to the release).
    pub msi_url: Option<String>,
    /// Suggested filename for the `.msi` installer.
    pub msi_name: Option<String>,
    /// Reported `.msi` asset size in bytes (from GitHub Releases metadata), if available.
    pub msi_size_bytes: Option<u64>,
    /// GitHub Release HTML page URL.
    pub release_url: Option<String>,
    /// Short human-readable summary of release notes.
    pub release_notes: String,
    /// Non-empty when the network check failed.
    pub error: Option<String>,
}

/// Live streaming download/install progress event pushed to the Update Modal UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    /// `"connecting"` | `"downloading"` | `"verifying"` | `"launching"` | `"error"`
    pub stage: String,
    /// Progress percentage (`0..=100`).
    pub percent: u8,
    /// Bytes downloaded so far.
    pub downloaded_bytes: u64,
    /// Total expected bytes (`0` if server omitted `Content-Length`).
    pub total_bytes: u64,
    /// Human-readable status text.
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Parsed SemVer core + pre-release flag (`major.minor.patch[-pre]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemVer {
    /// Major version component.
    pub major: u32,
    /// Minor version component.
    pub minor: u32,
    /// Patch version component.
    pub patch: u32,
    /// True if a `-alpha`/`-beta`/`-rc` suffix was present.
    pub is_prerelease: bool,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch, !self.is_prerelease).cmp(&(
            other.major,
            other.minor,
            other.patch,
            !other.is_prerelease,
        ))
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Parses a SemVer string such as `"v1.0.0"`, `"0.2.1-beta"`, or `"1.2.3"`.
#[must_use]
pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, is_prerelease) = match trimmed.split_once('-') {
        Some((c, _)) => (c, true),
        None => (trimmed, false),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some(SemVer {
        major,
        minor,
        patch,
        is_prerelease,
    })
}

/// Queries GitHub Releases API for the latest official `frame-rust` release.
#[must_use]
pub fn check_for_updates() -> UpdateCheckResult {
    let path = format!("/repos/{GITHUB_REPO_OWNER}/{GITHUB_REPO_NAME}/releases/latest");
    match winhttp_https_get_bytes("api.github.com", &path, true) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            parse_github_release_json(&text, CURRENT_VERSION)
        }
        Err(err) => UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: None,
            update_available: false,
            msi_url: None,
            msi_name: None,
            msi_size_bytes: None,
            release_url: Some(format!(
                "https://github.com/{GITHUB_REPO_OWNER}/{GITHUB_REPO_NAME}/releases"
            )),
            release_notes: String::new(),
            error: Some(err),
        },
    }
}

/// Parses a GitHub Releases API JSON payload and compares it against `current_version`.
#[must_use]
pub fn parse_github_release_json(json: &str, current_version: &str) -> UpdateCheckResult {
    let parsed: GithubRelease = match serde_json::from_str(json) {
        Ok(r) => r,
        Err(err) => {
            return UpdateCheckResult {
                current_version: current_version.to_string(),
                latest_version: None,
                update_available: false,
                msi_url: None,
                msi_name: None,
                msi_size_bytes: None,
                release_url: Some(format!(
                    "https://github.com/{GITHUB_REPO_OWNER}/{GITHUB_REPO_NAME}/releases"
                )),
                release_notes: String::new(),
                error: Some(format!("failed to parse GitHub release metadata: {err}")),
            };
        }
    };

    if parsed.draft {
        return UpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: None,
            update_available: false,
            msi_url: None,
            msi_name: None,
            msi_size_bytes: None,
            release_url: Some(parsed.html_url),
            release_notes: String::new(),
            error: None,
        };
    }

    let current_sv = parse_semver(current_version);
    let latest_sv = parse_semver(&parsed.tag_name).map(|mut sv| {
        if parsed.prerelease {
            sv.is_prerelease = true;
        }
        sv
    });
    let update_available = match (current_sv, latest_sv) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    };

    let msi_asset = parsed
        .assets
        .iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"));

    let summary_notes: String = parsed
        .body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(8)
        .collect::<Vec<_>>()
        .join("\n");

    UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: Some(parsed.tag_name),
        update_available,
        msi_url: msi_asset.map(|a| a.browser_download_url.clone()),
        msi_name: msi_asset.map(|a| a.name.clone()),
        msi_size_bytes: msi_asset.and_then(|a| (a.size > 0).then_some(a.size)),
        release_url: if parsed.html_url.is_empty() {
            Some(format!(
                "https://github.com/{GITHUB_REPO_OWNER}/{GITHUB_REPO_NAME}/releases"
            ))
        } else {
            Some(parsed.html_url)
        },
        release_notes: summary_notes,
        error: None,
    }
}

/// Downloads a verified `.msi` installer from GitHub Releases into `%TEMP%\frame-rust-updates\`
/// without launching it yet (so the caller can shut down all running executables cleanly first).
pub fn download_msi_with_progress<F>(
    msi_url: &str,
    msi_name: Option<&str>,
    expected_size_bytes: Option<u64>,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(UpdateDownloadProgress),
{
    let expected_total = expected_size_bytes.unwrap_or(0);
    on_progress(UpdateDownloadProgress {
        stage: "connecting".to_string(),
        percent: 0,
        downloaded_bytes: 0,
        total_bytes: expected_total,
        message: "Connecting to GitHub Releases…".to_string(),
    });

    let (host, path) = match parse_trusted_github_https_url(msi_url) {
        Ok(v) => v,
        Err(err) => {
            on_progress(UpdateDownloadProgress {
                stage: "error".to_string(),
                percent: 0,
                downloaded_bytes: 0,
                total_bytes: expected_total,
                message: err.clone(),
            });
            return Err(err);
        }
    };

    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_pct: u8 = 255;
    let bytes = match winhttp_https_get_bytes_streaming(
        &host,
        &path,
        false,
        expected_total,
        |downloaded, total| {
            let pct = downloaded
                .saturating_mul(95)
                .checked_div(total)
                .map_or(0, |v| v.min(95) as u8);
            if pct != last_pct || last_emit.elapsed() >= Duration::from_millis(60) {
                last_pct = pct;
                last_emit = Instant::now();
                on_progress(UpdateDownloadProgress {
                    stage: "downloading".to_string(),
                    percent: pct.max(1),
                    downloaded_bytes: downloaded,
                    total_bytes: total,
                    message: "Downloading Windows installer…".to_string(),
                });
            }
        },
    ) {
        Ok(b) => b,
        Err(err) => {
            on_progress(UpdateDownloadProgress {
                stage: "error".to_string(),
                percent: 0,
                downloaded_bytes: 0,
                total_bytes: expected_total,
                message: err.clone(),
            });
            return Err(err);
        }
    };

    let final_total = bytes.len() as u64;
    on_progress(UpdateDownloadProgress {
        stage: "verifying".to_string(),
        percent: 97,
        downloaded_bytes: final_total,
        total_bytes: final_total,
        message: "Verifying Windows Installer package…".to_string(),
    });

    // Verify Windows Installer OLE Compound File magic (`D0 CF 11 E0 A1 B1 1A E1`).
    if bytes.len() < 8 || bytes[..8] != [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        let err = "downloaded update file is not a valid Windows .msi installer".to_string();
        on_progress(UpdateDownloadProgress {
            stage: "error".to_string(),
            percent: 0,
            downloaded_bytes: final_total,
            total_bytes: final_total,
            message: err.clone(),
        });
        return Err(err);
    }

    let safe_name = msi_name
        .and_then(|n| Path::new(n).file_name().and_then(|f| f.to_str()))
        .filter(|n| n.to_ascii_lowercase().ends_with(".msi"))
        .unwrap_or("frame-rust-update.msi");
    let dir = std::env::temp_dir().join("frame-rust-updates");
    fs::create_dir_all(&dir)
        .map_err(|e| format!("failed to create update dir `{}`: {e}", dir.display()))?;
    let dest = dir.join(safe_name);
    let tmp_dest = dir.join(format!("{safe_name}.tmp.{}", std::process::id()));
    fs::write(&tmp_dest, &bytes)
        .map_err(|e| format!("failed to save installer `{}`: {e}", tmp_dest.display()))?;
    let _ = fs::remove_file(&dest);
    fs::rename(&tmp_dest, &dest)
        .map_err(|e| format!("failed to finalize installer `{}`: {e}", dest.display()))?;

    on_progress(UpdateDownloadProgress {
        stage: "launching".to_string(),
        percent: 100,
        downloaded_bytes: final_total,
        total_bytes: final_total,
        message: "Closing frame-rust to install update…".to_string(),
    });

    Ok(dest)
}

/// PowerShell helper script run detached (`CREATE_NO_WINDOW`) after `frame-rust.exe` tears down
/// its workers, tray, and mutex. Waits for `FRAME_UPDATE_PID` and any remaining `frame-tools`
/// processes to exit so zero files are locked, runs `msiexec.exe /i <msi> /passive /norestart`,
/// and automatically relaunches the upgraded `frame-rust.exe`.
const DETACHED_MSI_UPDATER_PS1: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
$waitPid = 0
[void][int]::TryParse($env:FRAME_UPDATE_PID, [ref]$waitPid)
$msiPath = $env:FRAME_UPDATE_MSI
$currentExe = $env:FRAME_UPDATE_EXE
$defaultExe = $env:FRAME_UPDATE_DEFAULT_EXE
$logPath = $env:FRAME_UPDATE_LOG

function Write-Log([string]$msg) {
  if ($logPath) {
    $ts = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss')
    Add-Content -Path $logPath -Value "[$ts] $msg" -Encoding UTF8
  }
}

Write-Log "Updater started (waitPid=$waitPid, msi=$msiPath)"

# 1. Wait for frame-rust.exe (waitPid) to exit cleanly (up to 15s) so file locks release.
if ($waitPid -gt 0) {
  for ($i = 0; $i -lt 150; $i++) {
    $proc = Get-Process -Id $waitPid -ErrorAction SilentlyContinue
    if (-not $proc) { break }
    Start-Sleep -Milliseconds 100
  }
}

# 2. Ensure any leftover frame-tools.exe worker has exited before msiexec touches bin/.
for ($i = 0; $i -lt 40; $i++) {
  $workers = Get-Process -Name 'frame-tools' -ErrorAction SilentlyContinue
  if (-not $workers) { break }
  if ($i -eq 15) {
    foreach ($w in $workers) { Stop-Process -Id $w.Id -Force -ErrorAction SilentlyContinue }
  }
  Start-Sleep -Milliseconds 100
}
Start-Sleep -Milliseconds 300

# 3. Run unattended passive Windows Installer upgrade (shows native progress bar, zero reboot).
$exitCode = -1
if ($msiPath -and (Test-Path -LiteralPath $msiPath)) {
  try {
    $quotedMsi = '"' + $msiPath.Replace('"', '""') + '"'
    $msiArgs = @('/i', $quotedMsi, '/passive', '/norestart')
    if ($env:FRAME_UPDATE_MSI_LOG) {
      $quotedLog = '"' + $env:FRAME_UPDATE_MSI_LOG.Replace('"', '""') + '"'
      $msiArgs += @('/l*v', $quotedLog)
    }
    Write-Log "Launching msiexec.exe $($msiArgs -join ' ')"
    $p = Start-Process -FilePath 'msiexec.exe' -ArgumentList $msiArgs -Wait -PassThru
    if ($p) { $exitCode = $p.ExitCode }
    Write-Log "msiexec exited with code $exitCode"
    if ($exitCode -eq 0) {
      Remove-Item -LiteralPath $msiPath -Force -ErrorAction SilentlyContinue
    }
  } catch {
    Write-Log "msiexec failed: $_"
  }
} else {
  Write-Log "MSI path missing or not found: $msiPath"
}

# 4. Relaunch the upgraded frame-rust.exe automatically.
$targetExe = $null
if ($defaultExe -and (Test-Path -LiteralPath $defaultExe)) {
  $targetExe = $defaultExe
} elseif ($currentExe -and (Test-Path -LiteralPath $currentExe)) {
  $targetExe = $currentExe
}
if ($targetExe) {
  Write-Log "Relaunching $targetExe"
  Start-Process -FilePath $targetExe -WorkingDirectory (Split-Path -Parent $targetExe)
}
"#;

/// Win32 creation flags for the detached windowless updater helper.
///
/// IMPORTANT: Never combine `CREATE_NO_WINDOW` (0x0800_0000) with `DETACHED_PROCESS` (0x0000_0008):
/// `CreateProcessW` rejects that combination with `ERROR_INVALID_PARAMETER` (87).
#[cfg(windows)]
const UPDATER_CREATION_FLAGS: u32 = 0x0800_0000 | 0x0000_0200; // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP

fn resolve_powershell_exe() -> PathBuf {
    if let Some(sys_root) = std::env::var_os("SystemRoot") {
        let full = PathBuf::from(sys_root)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if full.is_file() {
            return full;
        }
    }
    PathBuf::from("powershell.exe")
}

/// Spawns a detached, windowless updater helper that waits for `wait_pid` (`frame-rust.exe`)
/// and any `frame-tools.exe` workers to exit, runs `msiexec.exe /i <msi> /passive /norestart`,
/// and automatically relaunches the upgraded `frame-rust.exe`.
///
/// Must be called ONLY right before `frame-rust.exe` terminates (after stopping workers,
/// closing UI/tray, and dropping the single-instance mutex).
pub fn launch_detached_msi_upgrade(
    msi_path: &Path,
    wait_pid: u32,
    relaunch_exe: Option<&Path>,
) -> Result<(), String> {
    let dir = msi_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| std::env::temp_dir().join("frame-rust-updates"));
    fs::create_dir_all(&dir)
        .map_err(|e| format!("failed to prepare updater dir `{}`: {e}", dir.display()))?;
    let script_path = dir.join("apply-update.ps1");
    fs::write(&script_path, DETACHED_MSI_UPDATER_PS1)
        .map_err(|e| format!("failed to write updater script: {e}"))?;

    let default_exe = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|base| {
            base.join("Programs")
                .join("frame-rust")
                .join("frame-rust.exe")
        });
    let logs_dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|base| base.join("frame-rust").join("logs"));
    if let Some(ref ld) = logs_dir {
        let _ = fs::create_dir_all(ld);
    }
    let log_path = logs_dir.as_ref().map(|d| d.join("update.log"));
    let msi_log_path = logs_dir.as_ref().map(|d| d.join("msi-upgrade.log"));

    let mut cmd = Command::new(resolve_powershell_exe());
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-WindowStyle",
        "Hidden",
        "-File",
    ])
    .arg(&script_path)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .env("FRAME_UPDATE_PID", wait_pid.to_string())
    .env("FRAME_UPDATE_MSI", msi_path);
    if let Some(exe) = relaunch_exe {
        cmd.env("FRAME_UPDATE_EXE", exe);
    }
    if let Some(def_exe) = default_exe {
        cmd.env("FRAME_UPDATE_DEFAULT_EXE", def_exe);
    }
    if let Some(lp) = log_path {
        cmd.env("FRAME_UPDATE_LOG", lp);
    }
    if let Some(mlp) = msi_log_path {
        cmd.env("FRAME_UPDATE_MSI_LOG", mlp);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(UPDATER_CREATION_FLAGS);
    }

    cmd.spawn()
        .map_err(|e| format!("failed to launch detached updater: {e}"))?;
    Ok(())
}

fn parse_trusted_github_https_url(url: &str) -> Result<(String, String), String> {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .ok_or_else(|| "update URL must use HTTPS".to_string())?;
    let (host, path) = rest
        .split_once('/')
        .ok_or_else(|| "invalid update URL".to_string())?;
    let host_lc = host.to_ascii_lowercase();
    let trusted = host_lc == "github.com"
        || host_lc == "objects.githubusercontent.com"
        || host_lc == "release-assets.githubusercontent.com";
    if !trusted {
        return Err(format!("refusing untrusted update host `{host}`"));
    }
    Ok((host.to_string(), format!("/{path}")))
}

struct OwnedWinHttp(*mut c_void);

impl OwnedWinHttp {
    fn new(ptr: *mut c_void) -> Option<Self> {
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }
}

impl Drop for OwnedWinHttp {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid WinHTTP handle closed once on drop.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn encode_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn winhttp_https_get_bytes(host: &str, path: &str, github_api: bool) -> Result<Vec<u8>, String> {
    winhttp_https_get_bytes_streaming(host, path, github_api, 0, |_, _| {})
}

fn winhttp_https_get_bytes_streaming<F>(
    host: &str,
    path: &str,
    github_api: bool,
    fallback_total: u64,
    mut on_chunk: F,
) -> Result<Vec<u8>, String>
where
    F: FnMut(u64, u64),
{
    let ua = encode_wide(concat!(
        "frame-rust/",
        env!("CARGO_PKG_VERSION"),
        " (Windows NT 10.0; Win64; x64)"
    ));
    let host_w = encode_wide(host);
    let verb_w = encode_wide("GET");
    let path_w = encode_wide(path);

    // SAFETY: Standard WinHTTP session -> connection -> HTTPS request wrapped in RAII handles.
    let session = OwnedWinHttp::new(unsafe {
        WinHttpOpen(
            PCWSTR::from_raw(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    })
    .ok_or_else(|| "WinHttpOpen failed".to_string())?;

    // SAFETY: Valid WinHTTP session handle and NUL-terminated UTF-16 host string.
    let connect = OwnedWinHttp::new(unsafe {
        WinHttpConnect(session.0, PCWSTR::from_raw(host_w.as_ptr()), 443, 0)
    })
    .ok_or_else(|| format!("WinHttpConnect({host}) failed"))?;

    // SAFETY: Valid WinHTTP connection handle; HTTPS flag enabled.
    let request = OwnedWinHttp::new(unsafe {
        WinHttpOpenRequest(
            connect.0,
            PCWSTR::from_raw(verb_w.as_ptr()),
            PCWSTR::from_raw(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    })
    .ok_or_else(|| "WinHttpOpenRequest failed".to_string())?;

    // Follow GitHub release CDN redirects cleanly.
    let policy_bytes = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS.to_le_bytes();
    // SAFETY: `policy_bytes` is a valid 4-byte `u32` matching `WINHTTP_OPTION_REDIRECT_POLICY`.
    unsafe {
        let _ = WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy_bytes),
        );
    }

    if github_api {
        let hdr = encode_wide("Accept: application/vnd.github+json\r\n");
        // SAFETY: Valid WinHTTP request handle and UTF-16 header slice.
        unsafe {
            let _ = WinHttpAddRequestHeaders(request.0, &hdr[..hdr.len() - 1], 0);
        }
    }

    // SAFETY: Sends prepared HTTPS GET request and awaits response headers.
    unsafe {
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .map_err(|e| format!("HTTPS request failed: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| format!("HTTPS response failed: {e}"))?;
    }

    // Query server-reported Content-Length for accurate progress percentages.
    let mut content_len: u32 = 0;
    let mut content_len_size: u32 = std::mem::size_of::<u32>() as u32;
    // SAFETY: `content_len` is a valid 4-byte `u32` buffer matching `WINHTTP_QUERY_FLAG_NUMBER`.
    let total_bytes = if unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut content_len as *mut u32).cast()),
            &mut content_len_size,
            std::ptr::null_mut(),
        )
    }
    .is_ok()
        && content_len > 0
    {
        u64::from(content_len)
    } else {
        fallback_total
    };

    let mut out = if total_bytes > 0 && total_bytes <= 64 * 1024 * 1024 {
        Vec::with_capacity(total_bytes as usize)
    } else {
        Vec::new()
    };
    const MAX_BYTES: usize = 64 * 1024 * 1024;
    const CHUNK_CAP: usize = 32 * 1024;
    let mut chunk = vec![0u8; CHUNK_CAP];
    loop {
        let mut avail: u32 = 0;
        // SAFETY: Valid request handle and writable `avail`.
        unsafe {
            WinHttpQueryDataAvailable(request.0, &mut avail)
                .map_err(|e| format!("WinHttpQueryDataAvailable failed: {e}"))?;
        }
        if avail == 0 {
            break;
        }
        let to_read = (avail as usize).min(CHUNK_CAP);
        if out.len().saturating_add(to_read) > MAX_BYTES {
            return Err("downloaded update exceeded 64 MiB safety limit".to_string());
        }
        let mut read: u32 = 0;
        // SAFETY: Valid buffer slice for `to_read` bytes.
        unsafe {
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                to_read as u32,
                &mut read,
            )
            .map_err(|e| format!("WinHttpReadData failed: {e}"))?;
        }
        if read == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..read as usize]);
        on_chunk(out.len() as u64, total_bytes);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_prerelease_and_major_bumps() {
        let beta = parse_semver("v0.2.1-beta").unwrap();
        let stable_same = parse_semver("0.2.1").unwrap();
        let v1 = parse_semver("v1.0.0").unwrap();
        let v1_1 = parse_semver("1.1.0").unwrap();

        assert!(stable_same > beta);
        assert!(v1 > stable_same);
        assert!(v1_1 > v1);
    }

    #[test]
    fn parses_github_release_payload_and_selects_msi_asset() {
        let sample = r###"{
            "tag_name": "v1.1.0",
            "html_url": "https://github.com/shauryavishwakarma-dev/EngineRust/releases/tag/v1.1.0",
            "body": "## Highlights\n- Faster startup\n- New shaders",
            "prerelease": false,
            "draft": false,
            "assets": [
                {
                    "name": "frame-rust-v1.1.0-win64-portable.zip",
                    "browser_download_url": "https://github.com/shauryavishwakarma-dev/EngineRust/releases/download/v1.1.0/frame-rust-v1.1.0-win64-portable.zip"
                },
                {
                    "name": "frame-rust-v1.1.0-win64-setup.msi",
                    "browser_download_url": "https://github.com/shauryavishwakarma-dev/EngineRust/releases/download/v1.1.0/frame-rust-v1.1.0-win64-setup.msi",
                    "size": 6098944
                }
            ]
        }"###;
        let res = parse_github_release_json(sample, "1.0.0");
        assert!(res.update_available);
        assert_eq!(res.latest_version.as_deref(), Some("v1.1.0"));
        assert_eq!(
            res.msi_name.as_deref(),
            Some("frame-rust-v1.1.0-win64-setup.msi")
        );
        assert_eq!(res.msi_size_bytes, Some(6_098_944));
        assert!(res.msi_url.as_deref().unwrap().ends_with(".msi"));

        let up_to_date = parse_github_release_json(sample, "1.1.0");
        assert!(!up_to_date.update_available);
    }

    #[test]
    fn rejects_untrusted_update_hosts() {
        assert!(
            parse_trusted_github_https_url(
                "https://github.com/shauryavishwakarma-dev/EngineRust/a.msi"
            )
            .is_ok()
        );
        assert!(parse_trusted_github_https_url("https://evil.example.com/a.msi").is_err());
        assert!(parse_trusted_github_https_url("http://github.com/a.msi").is_err());
    }

    #[test]
    fn detached_updater_script_waits_for_pid_runs_passive_msi_and_relaunches() {
        assert!(DETACHED_MSI_UPDATER_PS1.contains("FRAME_UPDATE_PID"));
        assert!(DETACHED_MSI_UPDATER_PS1.contains("frame-tools"));
        assert!(DETACHED_MSI_UPDATER_PS1.contains("'/passive'"));
        assert!(DETACHED_MSI_UPDATER_PS1.contains("'/norestart'"));
        assert!(DETACHED_MSI_UPDATER_PS1.contains("Start-Process -FilePath $targetExe"));
    }

    #[cfg(windows)]
    #[test]
    fn spawns_windowless_powershell_with_exact_updater_creation_flags() {
        let dir = std::env::temp_dir().join(format!("frame-rust-upd-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("probe.ps1");
        let marker = dir.join("ok.txt");
        fs::write(
            &script,
            "Set-Content -Path $env:FRAME_TEST_MARKER -Value 'ok' -NoNewline",
        )
        .unwrap();

        let mut cmd = Command::new(resolve_powershell_exe());
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .env("FRAME_TEST_MARKER", &marker)
        .creation_flags(UPDATER_CREATION_FLAGS);

        let mut child = cmd
            .spawn()
            .expect("CreateProcessW must accept UPDATER_CREATION_FLAGS");
        let status = child.wait().expect("probe powershell exited");
        assert!(status.success(), "probe powershell status: {status}");
        assert_eq!(fs::read_to_string(&marker).unwrap_or_default(), "ok");
        let _ = fs::remove_dir_all(&dir);
    }
}
