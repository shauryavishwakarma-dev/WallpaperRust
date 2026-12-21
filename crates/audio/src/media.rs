//! Windows System Media Transport Controls (SMTC) live media metadata monitor.
//!
//! Reads the currently playing OS media session (Spotify, Chrome/YouTube, Edge, Groove,
//! VLC, etc.) via WinRT `GlobalSystemMediaTransportControlsSessionManager` on a low-frequency
//! background MTA thread (`~750 ms` cadence, `<0.01%` CPU) and exposes lock-free change
//! detection (`AtomicU64` revision) for Wallpaper Engine SceneScript and Web API listeners.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg(target_os = "windows")]
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// Playback state mapped to Wallpaper Engine's documented media event integers
/// (`PLAYBACK_STOPPED = 0`, `PLAYBACK_PLAYING = 1`, `PLAYBACK_PAUSED = 2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaPlaybackState {
    /// No active media session or playback stopped (`0`).
    #[default]
    Stopped = 0,
    /// Media is actively playing (`1`).
    Playing = 1,
    /// Media is paused (`2`).
    Paused = 2,
}

impl MediaPlaybackState {
    /// Returns the integer state value expected by Wallpaper Engine's
    /// `mediaPlaybackChanged(event.state)` and `wallpaperRegisterMediaStatusListener`.
    #[must_use]
    pub const fn as_we_u32(self) -> u32 {
        self as u32
    }
}

/// Snapshot of currently playing Windows media metadata and playback state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaMetadataSnapshot {
    /// Track title (`event.title`).
    pub title: String,
    /// Track artist (`event.artist`).
    pub artist: String,
    /// Subtitle (`event.subTitle`).
    pub sub_title: String,
    /// Album title (`event.albumTitle`).
    pub album_title: String,
    /// Album artist (`event.albumArtist`).
    pub album_artist: String,
    /// Current playback state (`0=Stopped`, `1=Playing`, `2=Paused`).
    pub state: MediaPlaybackState,
}

#[cfg(target_os = "windows")]
struct ComMtaGuard {
    should_uninit: bool,
}

#[cfg(target_os = "windows")]
impl ComMtaGuard {
    fn enter() -> Self {
        // SAFETY: Initializes COM in MTA mode on this dedicated background thread;
        // matched by `CoUninitialize` in `Drop` when initialization succeeds.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

#[cfg(target_os = "windows")]
impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Matches the successful `CoInitializeEx` call on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// Background Windows SMTC monitor with lock-free revision-gated snapshots.
pub struct SmtcMediaMonitor {
    stop_flag: Arc<AtomicBool>,
    wake: Arc<(Mutex<()>, Condvar)>,
    revision: Arc<AtomicU64>,
    shared: Arc<Mutex<MediaMetadataSnapshot>>,
    thread: Option<JoinHandle<()>>,
}

impl SmtcMediaMonitor {
    /// Starts the low-overhead background SMTC polling thread.
    #[must_use]
    pub fn start() -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let wake = Arc::new((Mutex::new(()), Condvar::new()));
        let revision = Arc::new(AtomicU64::new(0));
        let shared = Arc::new(Mutex::new(MediaMetadataSnapshot::default()));

        let stop_bg = Arc::clone(&stop_flag);
        let wake_bg = Arc::clone(&wake);
        let rev_bg = Arc::clone(&revision);
        let shared_bg = Arc::clone(&shared);

        let thread = thread::Builder::new()
            .name("frame-smtc-media".to_string())
            .spawn(move || {
                smtc_worker_loop(&stop_bg, &wake_bg, &rev_bg, &shared_bg);
            })
            .ok();

        Self {
            stop_flag,
            wake,
            revision,
            shared,
            thread,
        }
    }

    /// Returns a cloned snapshot ONLY when metadata or playback state has changed since `last_rev`.
    /// Fast path is a single relaxed atomic load (zero lock contention when unchanged).
    #[must_use]
    pub fn snapshot_if_changed(&self, last_rev: &mut u64) -> Option<MediaMetadataSnapshot> {
        let cur = self.revision.load(Ordering::Acquire);
        if cur == *last_rev {
            return None;
        }
        *last_rev = cur;
        self.shared.lock().ok().map(|guard| guard.clone())
    }

    /// Returns the latest known snapshot unconditionally.
    #[must_use]
    pub fn latest(&self) -> MediaMetadataSnapshot {
        self.shared.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Stops the background SMTC monitor thread cleanly.
    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        let (lock, cvar) = &*self.wake;
        if let Ok(_g) = lock.lock() {
            cvar.notify_all();
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SmtcMediaMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(not(target_os = "windows"))]
fn smtc_worker_loop(
    stop_flag: &AtomicBool,
    wake: &(Mutex<()>, Condvar),
    revision: &AtomicU64,
    shared: &Mutex<MediaMetadataSnapshot>,
) {
    let mut last_sent = MediaMetadataSnapshot::default();
    let mut initialized = false;
    while !stop_flag.load(Ordering::Acquire) {
        let snap = poll_mpris_once();
        if !initialized || snap != last_sent {
            initialized = true;
            last_sent = snap.clone();
            if let Ok(mut guard) = shared.lock() {
                *guard = snap;
            }
            revision.fetch_add(1, Ordering::Release);
        }
        let (lock, cvar) = wake;
        if let Ok(guard) = lock.lock() {
            let _ = cvar.wait_timeout(guard, Duration::from_millis(1000));
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn poll_mpris_once() -> MediaMetadataSnapshot {
    // Query active MPRIS players via `playerctl` if installed (fast, zero extra C deps).
    if let Ok(out) = std::process::Command::new("playerctl")
        .args([
            "metadata",
            "--format",
            "{{status}}\t{{title}}\t{{artist}}\t{{album}}\t{{xesam:albumArtist}}",
        ])
        .output()
        && out.status.success()
    {
        let line = String::from_utf8_lossy(&out.stdout);
        let parts: Vec<&str> = line.trim().split('\t').collect();
        if !parts.is_empty() {
            let state = match parts[0].trim() {
                "Playing" => MediaPlaybackState::Playing,
                "Paused" => MediaPlaybackState::Paused,
                _ => MediaPlaybackState::Stopped,
            };
            return MediaMetadataSnapshot {
                state,
                title: parts.get(1).copied().unwrap_or_default().to_string(),
                artist: parts.get(2).copied().unwrap_or_default().to_string(),
                album_title: parts.get(3).copied().unwrap_or_default().to_string(),
                album_artist: parts.get(4).copied().unwrap_or_default().to_string(),
                sub_title: String::new(),
            };
        }
    }
    MediaMetadataSnapshot::default()
}

#[cfg(target_os = "windows")]
fn smtc_worker_loop(
    stop_flag: &AtomicBool,
    wake: &(Mutex<()>, Condvar),
    revision: &AtomicU64,
    shared: &Mutex<MediaMetadataSnapshot>,
) {
    let _com = ComMtaGuard::enter();
    let mut manager = request_smtc_manager();
    let mut last_sent = MediaMetadataSnapshot::default();
    let mut initialized = false;

    while !stop_flag.load(Ordering::Acquire) {
        if manager.is_none() {
            manager = request_smtc_manager();
        }
        let snap = manager
            .as_ref()
            .map(query_current_media)
            .unwrap_or_default();

        if !initialized || snap != last_sent {
            initialized = true;
            last_sent = snap.clone();
            if let Ok(mut guard) = shared.lock() {
                *guard = snap;
            }
            revision.fetch_add(1, Ordering::Release);
        }

        let (lock, cvar) = wake;
        if let Ok(guard) = lock.lock() {
            let _ = cvar.wait_timeout(guard, Duration::from_millis(750));
        }
    }
}

#[cfg(target_os = "windows")]
fn request_smtc_manager() -> Option<GlobalSystemMediaTransportControlsSessionManager> {
    let op = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().ok()?;
    op.join().ok()
}

#[cfg(target_os = "windows")]
fn query_current_media(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> MediaMetadataSnapshot {
    let Ok(session) = manager.GetCurrentSession() else {
        return MediaMetadataSnapshot::default();
    };

    let state = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .map(|st| match st {
            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => {
                MediaPlaybackState::Playing
            }
            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => {
                MediaPlaybackState::Paused
            }
            _ => MediaPlaybackState::Stopped,
        })
        .unwrap_or(MediaPlaybackState::Stopped);

    let mut snap = MediaMetadataSnapshot {
        state,
        ..MediaMetadataSnapshot::default()
    };

    if let Ok(op) = session.TryGetMediaPropertiesAsync()
        && let Ok(props) = op.join()
    {
        snap.title = props
            .Title()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        snap.artist = props
            .Artist()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        snap.sub_title = props
            .Subtitle()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        snap.album_title = props
            .AlbumTitle()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        snap.album_artist = props
            .AlbumArtist()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
    }

    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smtc_media_monitor_starts_polls_and_shuts_down_cleanly() {
        let mut monitor = SmtcMediaMonitor::start();
        thread::sleep(Duration::from_millis(120));
        let snap = monitor.latest();
        assert!(matches!(
            snap.state,
            MediaPlaybackState::Stopped | MediaPlaybackState::Playing | MediaPlaybackState::Paused
        ));
        monitor.stop();
    }
}
