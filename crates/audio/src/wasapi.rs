//! Windows WASAPI loopback audio capture (`AUDCLNT_STREAMFLAGS_LOOPBACK`) with
//! RAII COM lifecycle management, near-zero idle CPU usage, and device-change recovery.

#[cfg(target_os = "windows")]
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::S_OK;
#[cfg(target_os = "windows")]
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
#[cfg(target_os = "windows")]
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AudioSessionStateActive, IAudioCaptureClient, IAudioClient,
    IAudioSessionControl2, IAudioSessionEnumerator, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eRender,
};
#[cfg(target_os = "windows")]
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
#[cfg(target_os = "windows")]
use windows::core::{GUID, Interface};

use crate::fft::{AudioSpectrumSnapshot, SpectrumAnalyzer};

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;

    /// `WAVE_FORMAT_PCM` (`0x0001`).
    pub(super) const WAVE_FORMAT_PCM_TAG: u16 = 0x0001;
    /// `WAVE_FORMAT_IEEE_FLOAT` (`0x0003`).
    pub(super) const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 0x0003;
    /// `WAVE_FORMAT_EXTENSIBLE` (`0xFFFE`).
    pub(super) const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
    /// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` (`00000003-0000-0010-8000-00aa00389b71`).
    pub(super) const SUBTYPE_IEEE_FLOAT: GUID =
        GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
    /// `KSDATAFORMAT_SUBTYPE_PCM` (`00000001-0000-0010-8000-00aa00389b71`).
    pub(super) const SUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);

    /// RAII guard for COM apartment initialization on the WASAPI worker thread.
    pub(super) struct ComApartmentGuard {
        should_uninit: bool,
    }

    impl ComApartmentGuard {
        pub(super) fn init_mta() -> Result<Self, String> {
            // SAFETY: `CoInitializeEx(None, COINIT_MULTITHREADED)` initializes COM on the current
            // worker thread and is paired with `CoUninitialize()` in `Drop`.
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr.is_ok() {
                Ok(Self {
                    should_uninit: true,
                })
            } else {
                Err(format!("CoInitializeEx failed: {hr:?}"))
            }
        }
    }

    impl Drop for ComApartmentGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                // SAFETY: Paired with a successful `CoInitializeEx` call on the same thread.
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    /// RAII guard for COM task-memory buffers returned by `IAudioClient::GetMixFormat`.
    pub(super) struct CoTaskMemGuard<T> {
        ptr: *mut T,
    }

    impl<T> CoTaskMemGuard<T> {
        pub(super) const fn new(ptr: *mut T) -> Self {
            Self { ptr }
        }

        pub(super) const fn as_ptr(&self) -> *const T {
            self.ptr
        }
    }

    impl<T> Drop for CoTaskMemGuard<T> {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: `ptr` was allocated by COM (`CoTaskMemAlloc` inside `GetMixFormat`)
                // and is freed exactly once here.
                unsafe {
                    CoTaskMemFree(Some(self.ptr.cast::<c_void>()));
                }
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum SampleEncoding {
        Float32,
        Int16,
        Unsupported,
    }
}

#[cfg(target_os = "windows")]
use win_impl::{CoTaskMemGuard, ComApartmentGuard, SampleEncoding};

/// Live background WASAPI loopback capture producing Wallpaper Engine–compatible stereo FFT data.
pub struct WasapiLoopbackCapture {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    wake: Arc<(Mutex<()>, Condvar)>,
    snapshot: Arc<Mutex<AudioSpectrumSnapshot>>,
    thread: Option<JoinHandle<()>>,
}

impl WasapiLoopbackCapture {
    /// Starts capturing the default Windows render endpoint in loopback mode on a low-overhead
    /// background thread.
    ///
    /// Never fails hard if no audio device is present: it simply reports silence and retries
    /// periodically until a render endpoint becomes available.
    #[must_use]
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let wake = Arc::new((Mutex::new(()), Condvar::new()));
        let snapshot = Arc::new(Mutex::new(AudioSpectrumSnapshot::SILENT));

        let stop_bg = Arc::clone(&stop);
        let paused_bg = Arc::clone(&paused);
        let wake_bg = Arc::clone(&wake);
        let snap_bg = Arc::clone(&snapshot);
        let thread = thread::Builder::new()
            .name("frame-audio-wasapi".to_string())
            .spawn(move || capture_thread_main(stop_bg, paused_bg, wake_bg, snap_bg))
            .ok();

        Self {
            stop,
            paused,
            wake,
            snapshot,
            thread,
        }
    }

    /// Pauses or resumes WASAPI loopback capture and FFT processing (stopping the Windows
    /// `IAudioClient` stream while paused so fullscreen games incur zero background FFT CPU).
    pub fn set_paused(&self, paused: bool) {
        let prev = self.paused.swap(paused, Ordering::AcqRel);
        if prev != paused {
            let (lock, cvar) = &*self.wake;
            if let Ok(_g) = lock.lock() {
                cvar.notify_all();
            }
        }
    }

    /// Returns the latest stereo 64-band FFT spectrum snapshot (non-blocking, fast copy).
    #[must_use]
    pub fn snapshot(&self) -> AudioSpectrumSnapshot {
        self.snapshot
            .lock()
            .map(|g| *g)
            .unwrap_or(AudioSpectrumSnapshot::SILENT)
    }

    /// Signals the background capture thread to stop and waits for clean shutdown.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let (lock, cvar) = &*self.wake;
        if let Ok(_g) = lock.lock() {
            cvar.notify_all();
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for WasapiLoopbackCapture {
    fn drop(&mut self) {
        self.stop();
    }
}

fn wait_for_wake(wake: &(Mutex<()>, Condvar), duration: Duration) {
    let (lock, cvar) = wake;
    if let Ok(guard) = lock.lock() {
        let _ = cvar.wait_timeout(guard, duration);
    }
}

#[cfg(target_os = "windows")]
fn capture_thread_main(
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    wake: Arc<(Mutex<()>, Condvar)>,
    shared_snap: Arc<Mutex<AudioSpectrumSnapshot>>,
) {
    let Ok(_com) = ComApartmentGuard::init_mta() else {
        tracing::warn!("WASAPI audio thread failed to initialize COM; audio spectrum disabled");
        return;
    };

    while !stop.load(Ordering::Acquire) {
        if paused.load(Ordering::Acquire) {
            wait_for_wake(&wake, Duration::from_millis(500));
            continue;
        }
        if let Err(err) = run_capture_session(&stop, &paused, &wake, &shared_snap) {
            tracing::debug!(error = %err, "WASAPI loopback session ended; retrying if active");
            if let Ok(mut guard) = shared_snap.lock() {
                *guard = AudioSpectrumSnapshot::SILENT;
            }
            if !stop.load(Ordering::Acquire) {
                wait_for_wake(&wake, Duration::from_secs(1));
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn capture_thread_main(
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    wake: Arc<(Mutex<()>, Condvar)>,
    shared_snap: Arc<Mutex<AudioSpectrumSnapshot>>,
) {
    while !stop.load(Ordering::Acquire) {
        if paused.load(Ordering::Acquire) {
            wait_for_wake(&wake, Duration::from_millis(500));
            continue;
        }
        if let Err(err) = run_pulse_loopback_session(&stop, &paused, &shared_snap) {
            tracing::debug!(error = %err, "PulseAudio/PipeWire loopback unavailable; retrying");
            if let Ok(mut guard) = shared_snap.lock() {
                *guard = AudioSpectrumSnapshot::SILENT;
            }
            if !stop.load(Ordering::Acquire) {
                wait_for_wake(&wake, Duration::from_secs(2));
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn run_pulse_loopback_session(
    stop: &AtomicBool,
    paused: &AtomicBool,
    shared_snap: &Mutex<AudioSpectrumSnapshot>,
) -> Result<(), String> {
    use libloading::Library;
    use std::ffi::{CString, c_char, c_int, c_void};

    #[repr(C)]
    struct PaSampleSpec {
        format: c_int,
        rate: u32,
        channels: u8,
    }

    const PA_STREAM_RECORD: c_int = 2;
    const PA_SAMPLE_FLOAT32LE: c_int = 5;
    const SAMPLE_RATE: u32 = 48_000;

    type FnPaSimpleNew = unsafe extern "C" fn(
        server: *const c_char,
        name: *const c_char,
        dir: c_int,
        dev: *const c_char,
        stream_name: *const c_char,
        ss: *const PaSampleSpec,
        map: *const c_void,
        attr: *const c_void,
        error: *mut c_int,
    ) -> *mut c_void;
    type FnPaSimpleRead = unsafe extern "C" fn(
        s: *mut c_void,
        data: *mut c_void,
        bytes: usize,
        error: *mut c_int,
    ) -> c_int;
    type FnPaSimpleFree = unsafe extern "C" fn(s: *mut c_void);

    // SAFETY: Standard shared library load for `libpulse-simple.so.0` (served by PipeWire's
    // `pipewire-pulse` or PulseAudio). Symbols are resolved immediately before calling.
    let lib = unsafe { Library::new("libpulse-simple.so.0") }
        .map_err(|e| format!("libpulse-simple.so.0 unavailable: {e}"))?;

    // SAFETY: Resolving standard PulseAudio Simple API symbols.
    let (fn_new, fn_read, fn_free) = unsafe {
        let fn_new: FnPaSimpleNew = *lib
            .get::<FnPaSimpleNew>(b"pa_simple_new\0")
            .map_err(|e| format!("pa_simple_new: {e}"))?;
        let fn_read: FnPaSimpleRead = *lib
            .get::<FnPaSimpleRead>(b"pa_simple_read\0")
            .map_err(|e| format!("pa_simple_read: {e}"))?;
        let fn_free: FnPaSimpleFree = *lib
            .get::<FnPaSimpleFree>(b"pa_simple_free\0")
            .map_err(|e| format!("pa_simple_free: {e}"))?;
        (fn_new, fn_read, fn_free)
    };

    let app_name = CString::new("frame-rust").map_err(|e| e.to_string())?;
    let stream_name = CString::new("Wallpaper Audio Spectrum").map_err(|e| e.to_string())?;
    let default_monitor = CString::new("@DEFAULT_MONITOR@").map_err(|e| e.to_string())?;
    let spec = PaSampleSpec {
        format: PA_SAMPLE_FLOAT32LE,
        rate: SAMPLE_RATE,
        channels: 2,
    };
    let mut pa_err: c_int = 0;
    // SAFETY: All pointers are valid NUL-terminated C strings or stack-allocated structs.
    let pa = unsafe {
        fn_new(
            std::ptr::null(),
            app_name.as_ptr(),
            PA_STREAM_RECORD,
            default_monitor.as_ptr(),
            stream_name.as_ptr(),
            &spec,
            std::ptr::null(),
            std::ptr::null(),
            &mut pa_err,
        )
    };
    if pa.is_null() {
        return Err(format!("pa_simple_new(@DEFAULT_MONITOR@) failed: {pa_err}"));
    }

    let mut analyzer = SpectrumAnalyzer::new(SAMPLE_RATE);
    let mut buf = vec![0.0f32; 512 * 2];
    let byte_len = buf.len() * std::mem::size_of::<f32>();

    while !stop.load(Ordering::Acquire) && !paused.load(Ordering::Acquire) {
        let mut err: c_int = 0;
        // SAFETY: `pa` is a valid `pa_simple*` owned exclusively here; `buf` holds `byte_len` bytes.
        let rc = unsafe { fn_read(pa, buf.as_mut_ptr().cast::<c_void>(), byte_len, &mut err) };
        if rc < 0 {
            break;
        }
        analyzer.push_stereo(&buf);
        let snap = analyzer.compute_snapshot();
        if let Ok(mut guard) = shared_snap.lock() {
            *guard = snap;
        }
    }

    // SAFETY: Paired with `pa_simple_new`, called once before `_lib` drops.
    unsafe { fn_free(pa) };
    Ok(())
}

#[cfg(target_os = "windows")]
fn run_capture_session(
    stop: &Arc<AtomicBool>,
    paused: &Arc<AtomicBool>,
    wake: &Arc<(Mutex<()>, Condvar)>,
    shared_snap: &Arc<Mutex<AudioSpectrumSnapshot>>,
) -> Result<(), String> {
    // SAFETY: COM is initialized on this thread via `ComApartmentGuard`.
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| format!("CoCreateInstance(MMDeviceEnumerator): {e}"))?;

    // SAFETY: `enumerator` is a valid COM interface pointer.
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .map_err(|e| format!("GetDefaultAudioEndpoint: {e}"))?;

    // SAFETY: `device` is a valid `IMMDevice` interface pointer.
    let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("IMMDevice::Activate(IAudioClient): {e}"))?;

    // SAFETY: `GetMixFormat` returns a COM-allocated `WAVEFORMATEX*` freed by `CoTaskMemGuard`.
    let raw_fmt = unsafe { audio_client.GetMixFormat() }
        .map_err(|e| format!("IAudioClient::GetMixFormat: {e}"))?;
    let fmt_guard = CoTaskMemGuard::new(raw_fmt);

    // SAFETY: `raw_fmt` is non-null after `GetMixFormat` succeeded; reading packed struct fields
    // via `read_unaligned` is safe regardless of struct alignment.
    let (channels, sample_rate, bits_per_sample, encoding) =
        unsafe { inspect_wave_format(fmt_guard.as_ptr()) };
    if channels == 0 || encoding == SampleEncoding::Unsupported {
        return Err(format!(
            "Unsupported WASAPI mix format (ch={channels}, sr={sample_rate}, bps={bits_per_sample})"
        ));
    }

    // 100 ms buffer (100-ns reference time units: 1_000_000 = 100 ms).
    let buffer_duration_hns: i64 = 1_000_000;
    // SAFETY: `fmt_guard.as_ptr()` is valid for the duration of `Initialize`.
    unsafe {
        audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            buffer_duration_hns,
            0,
            fmt_guard.as_ptr(),
            None,
        )
    }
    .map_err(|e| format!("IAudioClient::Initialize(LOOPBACK): {e}"))?;

    // SAFETY: `audio_client` was successfully initialized above.
    let capture_client: IAudioCaptureClient = unsafe { audio_client.GetService() }
        .map_err(|e| format!("IAudioClient::GetService(IAudioCaptureClient): {e}"))?;

    // SAFETY: Starts WASAPI loopback capture on the initialized client.
    unsafe { audio_client.Start() }.map_err(|e| format!("IAudioClient::Start: {e}"))?;

    let mut analyzer = SpectrumAnalyzer::new(sample_rate);
    let mut scratch_lr: Vec<f32> = Vec::with_capacity(4096);
    let mut was_silent = true;
    let mut stream_paused = false;

    while !stop.load(Ordering::Acquire) {
        if paused.load(Ordering::Acquire) {
            if !stream_paused {
                stream_paused = true;
                // SAFETY: Suspends loopback capture while wallpaper is paused (0% FFT CPU).
                let _ = unsafe { audio_client.Stop() };
                if let Ok(mut guard) = shared_snap.lock() {
                    *guard = AudioSpectrumSnapshot::SILENT;
                }
                was_silent = true;
            }
            wait_for_wake(wake, Duration::from_millis(500));
            continue;
        }
        if stream_paused {
            stream_paused = false;
            // SAFETY: Resumes loopback capture after wallpaper unpauses.
            if let Err(e) = unsafe { audio_client.Start() } {
                return Err(format!("IAudioClient::Start(resume): {e}"));
            }
        }
        let mut received_audio = false;

        loop {
            // SAFETY: `capture_client` is active and valid on this COM thread.
            let packet_frames = match unsafe { capture_client.GetNextPacketSize() } {
                Ok(n) => n,
                Err(e) if e.code() == AUDCLNT_E_DEVICE_INVALIDATED => {
                    // SAFETY: Stop client before dropping and reconnecting.
                    let _ = unsafe { audio_client.Stop() };
                    return Err("audio device invalidated".to_string());
                }
                Err(e) => {
                    // SAFETY: Best-effort stop on unexpected capture error.
                    let _ = unsafe { audio_client.Stop() };
                    return Err(format!("GetNextPacketSize: {e}"));
                }
            };
            if packet_frames == 0 {
                break;
            }

            let mut data_ptr: *mut u8 = std::ptr::null_mut();
            let mut num_frames: u32 = 0;
            let mut flags: u32 = 0;

            // SAFETY: Output pointers are valid stack locations; `ReleaseBuffer` is called right after.
            let get_res = unsafe {
                capture_client.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
            };
            if let Err(e) = get_res {
                // SAFETY: Best-effort stop on buffer acquisition failure.
                let _ = unsafe { audio_client.Stop() };
                return Err(format!("GetBuffer: {e}"));
            }

            let frames = num_frames as usize;
            let silent_flag = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
            if frames > 0 {
                if silent_flag || data_ptr.is_null() {
                    analyzer.push_silence(frames);
                } else {
                    scratch_lr.clear();
                    // SAFETY: WASAPI guarantees `data_ptr` holds `frames * channels * (bits_per_sample / 8)`
                    // valid bytes until `ReleaseBuffer(num_frames)` is called below.
                    unsafe {
                        decode_to_stereo_f32(data_ptr, frames, channels, encoding, &mut scratch_lr);
                    }
                    analyzer.push_stereo(&scratch_lr);
                    received_audio = true;
                }
            }

            // SAFETY: Releases the exact buffer acquired from `GetBuffer` above.
            let _ = unsafe { capture_client.ReleaseBuffer(num_frames) };
        }

        if received_audio {
            let snap = analyzer.compute_snapshot();
            was_silent = snap.is_silent();
            if let Ok(mut guard) = shared_snap.lock() {
                *guard = snap;
            }
        } else if !was_silent {
            // Smoothly decay bars to zero, then skip FFT work entirely during silence (`0%` CPU).
            let snap = analyzer.decay_silence();
            was_silent = snap.is_silent();
            if let Ok(mut guard) = shared_snap.lock() {
                *guard = snap;
            }
        }

        // Back off from ~62 Hz to 20 Hz during sustained silence (safe inside the 100 ms
        // WASAPI loopback buffer) and wake immediately via `Condvar` on pause/stop.
        let sleep_ms = if was_silent { 50 } else { 16 };
        wait_for_wake(wake, Duration::from_millis(sleep_ms));
    }

    // SAFETY: Cleanly stops the active audio stream before releasing COM interfaces.
    let _ = unsafe { audio_client.Stop() };
    Ok(())
}

/// Inspects a COM `WAVEFORMATEX*` (and optional `WAVEFORMATEXTENSIBLE` subformat GUID).
///
/// # Safety
/// `ptr` must point to a valid `WAVEFORMATEX` (and `WAVEFORMATEXTENSIBLE` when `wFormatTag == 0xFFFE`).
#[cfg(target_os = "windows")]
unsafe fn inspect_wave_format(
    ptr: *const WAVEFORMATEX,
) -> (usize, u32, u16, win_impl::SampleEncoding) {
    use win_impl::{
        SUBTYPE_IEEE_FLOAT, SUBTYPE_PCM, SampleEncoding, WAVE_FORMAT_EXTENSIBLE_TAG,
        WAVE_FORMAT_IEEE_FLOAT_TAG, WAVE_FORMAT_PCM_TAG,
    };
    // SAFETY: Caller guarantees `ptr` points to a valid `WAVEFORMATEX`.
    let base = unsafe { std::ptr::read_unaligned(ptr) };
    let channels = base.nChannels as usize;
    let sample_rate = base.nSamplesPerSec;
    let bits = base.wBitsPerSample;

    let encoding = match base.wFormatTag {
        WAVE_FORMAT_IEEE_FLOAT_TAG if bits == 32 => SampleEncoding::Float32,
        WAVE_FORMAT_PCM_TAG if bits == 16 => SampleEncoding::Int16,
        WAVE_FORMAT_EXTENSIBLE_TAG if base.cbSize >= 22 => {
            // SAFETY: `wFormatTag == WAVE_FORMAT_EXTENSIBLE` and `cbSize >= 22` guarantees
            // a full `WAVEFORMATEXTENSIBLE` struct is readable at `ptr`.
            let ext = unsafe { std::ptr::read_unaligned(ptr.cast::<WAVEFORMATEXTENSIBLE>()) };
            let sub = ext.SubFormat;
            if sub == SUBTYPE_IEEE_FLOAT && bits == 32 {
                SampleEncoding::Float32
            } else if sub == SUBTYPE_PCM && bits == 16 {
                SampleEncoding::Int16
            } else {
                SampleEncoding::Unsupported
            }
        }
        _ => SampleEncoding::Unsupported,
    };

    (channels, sample_rate, bits, encoding)
}

/// Converts raw interleaved WASAPI capture frames into interleaved stereo `f32` (`[-1, 1]`).
///
/// # Safety
/// `data_ptr` must be valid for `frames * channels * sample_bytes` bytes.
#[cfg(target_os = "windows")]
unsafe fn decode_to_stereo_f32(
    data_ptr: *const u8,
    frames: usize,
    channels: usize,
    encoding: win_impl::SampleEncoding,
    out_lr: &mut Vec<f32>,
) {
    use win_impl::SampleEncoding;
    out_lr.reserve(frames * 2);
    match encoding {
        SampleEncoding::Float32 => {
            let total_bytes = frames * channels * 4;
            // SAFETY: Caller guarantees `data_ptr` has `total_bytes` valid readable bytes.
            let bytes = unsafe { std::slice::from_raw_parts(data_ptr, total_bytes) };
            for f in 0..frames {
                let base = f * channels * 4;
                let l = f32::from_le_bytes([
                    bytes[base],
                    bytes[base + 1],
                    bytes[base + 2],
                    bytes[base + 3],
                ]);
                let r = if channels >= 2 {
                    f32::from_le_bytes([
                        bytes[base + 4],
                        bytes[base + 5],
                        bytes[base + 6],
                        bytes[base + 7],
                    ])
                } else {
                    l
                };
                out_lr.push(l);
                out_lr.push(r);
            }
        }
        SampleEncoding::Int16 => {
            let total_bytes = frames * channels * 2;
            // SAFETY: Caller guarantees `data_ptr` has `total_bytes` valid readable bytes.
            let bytes = unsafe { std::slice::from_raw_parts(data_ptr, total_bytes) };
            const INV_I16: f32 = 1.0 / 32768.0;
            for f in 0..frames {
                let base = f * channels * 2;
                let l = f32::from(i16::from_le_bytes([bytes[base], bytes[base + 1]])) * INV_I16;
                let r = if channels >= 2 {
                    f32::from(i16::from_le_bytes([bytes[base + 2], bytes[base + 3]])) * INV_I16
                } else {
                    l
                };
                out_lr.push(l);
                out_lr.push(r);
            }
        }
        SampleEncoding::Unsupported => {}
    }
}

/// Lightweight background WASAPI session monitor that detects whether any other Windows
/// application is actively outputting sound (for "Mute wallpaper when another app plays audio").
pub struct OtherAudioMonitor {
    stop: Arc<AtomicBool>,
    wake: Arc<(Mutex<()>, Condvar)>,
    other_playing: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl OtherAudioMonitor {
    /// Starts polling the default render endpoint's active audio sessions at ~1.5 Hz on a
    /// dedicated MTA COM thread (`~0.0%` CPU, safe alongside STA WebView2 threads).
    #[must_use]
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let wake = Arc::new((Mutex::new(()), Condvar::new()));
        let other_playing = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let wake_bg = Arc::clone(&wake);
        let playing_bg = Arc::clone(&other_playing);
        let current_pid = std::process::id();

        let thread = thread::Builder::new()
            .name("frame-audio-session-watch".to_string())
            .spawn(move || other_audio_thread_main(stop_bg, wake_bg, playing_bg, current_pid))
            .ok();

        Self {
            stop,
            wake,
            other_playing,
            thread,
        }
    }

    /// Returns `true` if another process is currently outputting audible audio.
    #[must_use]
    pub fn is_other_app_playing(&self) -> bool {
        self.other_playing.load(Ordering::Acquire)
    }

    /// Stops the background session monitor thread cleanly.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let (lock, cvar) = &*self.wake;
        if let Ok(_g) = lock.lock() {
            cvar.notify_all();
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for OtherAudioMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(target_os = "windows")]
fn other_audio_thread_main(
    stop: Arc<AtomicBool>,
    wake: Arc<(Mutex<()>, Condvar)>,
    other_playing: Arc<AtomicBool>,
    current_pid: u32,
) {
    let Ok(_com) = ComApartmentGuard::init_mta() else {
        return;
    };

    while !stop.load(Ordering::Acquire) {
        let active = poll_other_audio_sessions(current_pid).unwrap_or(false);
        other_playing.store(active, Ordering::Release);
        wait_for_wake(&wake, Duration::from_millis(750));
    }
}

#[cfg(not(target_os = "windows"))]
fn other_audio_thread_main(
    stop: Arc<AtomicBool>,
    wake: Arc<(Mutex<()>, Condvar)>,
    other_playing: Arc<AtomicBool>,
    current_pid: u32,
) {
    let my_pid_str = current_pid.to_string();
    while !stop.load(Ordering::Acquire) {
        let active = poll_pactl_other_audio(&my_pid_str);
        other_playing.store(active, Ordering::Release);
        wait_for_wake(&wake, Duration::from_millis(1200));
    }
}

#[cfg(not(target_os = "windows"))]
fn poll_pactl_other_audio(self_pid: &str) -> bool {
    let Ok(out) = std::process::Command::new("pactl")
        .args(["list", "sink-inputs"])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut is_corked = false;
    let mut is_self = false;
    let mut saw_block = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Sink Input #") {
            if saw_block && !is_corked && !is_self {
                return true;
            }
            saw_block = true;
            is_corked = false;
            is_self = false;
        } else if let Some(val) = trimmed.strip_prefix("Corked:") {
            is_corked = val.trim().eq_ignore_ascii_case("yes");
        } else if let Some(val) = trimmed.strip_prefix("application.process.id =") {
            let pid = val.trim().trim_matches('"');
            if pid == self_pid {
                is_self = true;
            }
        }
    }
    saw_block && !is_corked && !is_self
}

#[cfg(target_os = "windows")]
fn poll_other_audio_sessions(current_pid: u32) -> Result<bool, String> {
    // SAFETY: COM is initialized in MTA on this worker thread via `ComApartmentGuard`.
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|e| format!("CoCreateInstance(MMDeviceEnumerator): {e}"))?;
    // SAFETY: `enumerator` is a valid COM interface pointer.
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .map_err(|e| format!("GetDefaultAudioEndpoint: {e}"))?;
    // SAFETY: `device` is a valid `IMMDevice` pointer.
    let session_mgr: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("IMMDevice::Activate(IAudioSessionManager2): {e}"))?;
    // SAFETY: `session_mgr` is a valid `IAudioSessionManager2` pointer.
    let sessions: IAudioSessionEnumerator = unsafe { session_mgr.GetSessionEnumerator() }
        .map_err(|e| format!("GetSessionEnumerator: {e}"))?;
    // SAFETY: `sessions` is a valid `IAudioSessionEnumerator` pointer.
    let count = unsafe { sessions.GetCount() }.unwrap_or(0);

    for idx in 0..count {
        // SAFETY: `idx < count` on live `IAudioSessionEnumerator`.
        let Ok(ctrl) = (unsafe { sessions.GetSession(idx) }) else {
            continue;
        };
        // SAFETY: `ctrl` is a valid `IAudioSessionControl`.
        let Ok(state) = (unsafe { ctrl.GetState() }) else {
            continue;
        };
        if state != AudioSessionStateActive {
            continue;
        }
        let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
            continue;
        };
        // Ignore Windows system sounds session and our own worker process.
        // SAFETY: `ctrl2` is a valid `IAudioSessionControl2` interface pointer.
        if unsafe { ctrl2.IsSystemSoundsSession() } == S_OK {
            continue;
        }
        // SAFETY: `ctrl2` is a valid `IAudioSessionControl2` interface pointer.
        let pid = unsafe { ctrl2.GetProcessId() }.unwrap_or(0);
        if pid == 0 || pid == current_pid {
            continue;
        }
        // Verify the active session is actually emitting sound (> -54 dB) so paused media tabs
        // with open audio streams do not falsely mute the wallpaper.
        if let Ok(meter) = ctrl2.cast::<IAudioMeterInformation>() {
            // SAFETY: `meter` is a valid `IAudioMeterInformation` interface pointer.
            let peak = unsafe { meter.GetPeakValue() }.unwrap_or(0.0);
            if peak > 0.002 {
                return Ok(true);
            }
        } else {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasapi_loopback_capture_starts_polls_and_shuts_down_cleanly() {
        let mut cap = WasapiLoopbackCapture::start();
        thread::sleep(Duration::from_millis(60));
        let snap = cap.snapshot();
        assert!(snap.peak.is_finite());
        assert!(snap.peak >= 0.0);
        cap.stop();
    }

    #[test]
    fn other_audio_monitor_starts_polls_and_shuts_down_cleanly() {
        let mut mon = OtherAudioMonitor::start();
        thread::sleep(Duration::from_millis(60));
        let _ = mon.is_other_app_playing();
        mon.stop();
    }
}
