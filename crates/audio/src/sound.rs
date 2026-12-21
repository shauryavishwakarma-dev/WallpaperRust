//! Scene ambient audio playback (`kind=Sound` objects in `scene.json`).
//!
//! Decodes `.mp3`, `.ogg`/Vorbis, `.wav`, and `.flac` tracks embedded in `.pkg` archives
//! via pure-Rust `rodio` (`symphonia` codecs) and streams them to the default Windows
//! WASAPI output device, pausing cleanly whenever the wallpaper pauses (fullscreen,
//! maximized window, Battery Saver, or lock screen).

use std::collections::HashMap;
use std::io::Cursor;

#[cfg(target_os = "windows")]
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
#[cfg(not(target_os = "windows"))]
use rodio::{Decoder, Player, Source};

/// Wallpaper Engine `playbackmode` for a `kind=Sound` scene object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SoundPlaybackMode {
    /// Loop continuously (`"loop"`).
    #[default]
    Loop,
    /// Play tracks sequentially / randomly (`"random"`).
    Random,
    /// Play once (`"single"`).
    Single,
}

impl SoundPlaybackMode {
    /// Parses a `scene.json` `playbackmode` string (`"loop"`, `"random"`, `"single"`).
    #[must_use]
    pub fn parse_str(raw: Option<&str>) -> Self {
        match raw.unwrap_or("loop").trim().to_ascii_lowercase().as_str() {
            "random" => Self::Random,
            "single" => Self::Single,
            _ => Self::Loop,
        }
    }
}

/// One sound layer's raw encoded audio payloads extracted from a scene `.pkg` or folder.
#[derive(Debug, Clone)]
pub struct SoundLayerSpec {
    /// Human-readable layer name (e.g. `"ChillLofi-Suburbs_1.mp3"`).
    pub name: String,
    /// Raw encoded audio file bytes (`.mp3`, `.ogg`, `.wav`, `.flac`).
    pub tracks: Vec<Vec<u8>>,
    /// Per-layer volume (`0.0..=1.0`).
    pub volume: f32,
    /// Playback repetition mode.
    pub mode: SoundPlaybackMode,
    /// When `true` (`"startsilent": true`), stay silent until explicitly triggered by SceneScript `layer.play()`.
    pub start_silent: bool,
}

struct ActiveSoundLayer {
    player: Player,
    base_volume: f32,
}

struct TriggerableSoundLayer {
    tracks: Vec<Vec<u8>>,
    base_volume: f32,
    next_track: usize,
}

#[cfg(not(target_os = "windows"))]
mod linux_sink {
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::num::NonZero;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use libloading::Library;
    use rodio::mixer::{Mixer, MixerSource, mixer};

    #[repr(C)]
    struct PaSampleSpec {
        format: c_int,
        rate: u32,
        channels: u8,
    }

    const PA_STREAM_PLAYBACK: c_int = 1;
    const PA_SAMPLE_FLOAT32LE: c_int = 5;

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
    type FnPaSimpleWrite = unsafe extern "C" fn(
        s: *mut c_void,
        data: *const c_void,
        bytes: usize,
        error: *mut c_int,
    ) -> c_int;
    type FnPaSimpleFree = unsafe extern "C" fn(s: *mut c_void);

    pub(super) struct LinuxMixerSink {
        mixer: Mixer,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl LinuxMixerSink {
        pub(super) fn open_default() -> Result<Self, String> {
            let channels = NonZero::new(2u16).ok_or("invalid channels")?;
            let rate = NonZero::new(48_000u32).ok_or("invalid rate")?;
            let (mix, mut source) = mixer(channels, rate);

            // Dynamically load `libpulse-simple.so.0` (served by PipeWire's `pipewire-pulse`
            // or PulseAudio) without requiring compile-time C headers.
            // SAFETY: Standard shared library load for `libpulse-simple.so.0`; symbols are
            // verified immediately before calling.
            let lib = unsafe { Library::new("libpulse-simple.so.0") }
                .map_err(|e| format!("libpulse-simple.so.0 unavailable: {e}"))?;

            // SAFETY: Resolving standard PulseAudio Simple API symbols.
            let (fn_new, fn_write, fn_free) = unsafe {
                let fn_new: FnPaSimpleNew = *lib
                    .get::<FnPaSimpleNew>(b"pa_simple_new\0")
                    .map_err(|e| format!("pa_simple_new: {e}"))?;
                let fn_write: FnPaSimpleWrite = *lib
                    .get::<FnPaSimpleWrite>(b"pa_simple_write\0")
                    .map_err(|e| format!("pa_simple_write: {e}"))?;
                let fn_free: FnPaSimpleFree = *lib
                    .get::<FnPaSimpleFree>(b"pa_simple_free\0")
                    .map_err(|e| format!("pa_simple_free: {e}"))?;
                (fn_new, fn_write, fn_free)
            };

            let app_name = CString::new("frame-rust").map_err(|e| e.to_string())?;
            let stream_name = CString::new("Wallpaper Audio").map_err(|e| e.to_string())?;
            let spec = PaSampleSpec {
                format: PA_SAMPLE_FLOAT32LE,
                rate: 48_000,
                channels: 2,
            };
            let mut pa_err: c_int = 0;
            // SAFETY: All pointers are valid NUL-terminated C strings or stack-allocated structs.
            let raw_pa = unsafe {
                fn_new(
                    std::ptr::null(),
                    app_name.as_ptr(),
                    PA_STREAM_PLAYBACK,
                    std::ptr::null(),
                    stream_name.as_ptr(),
                    &spec,
                    std::ptr::null(),
                    std::ptr::null(),
                    &mut pa_err,
                )
            };
            if raw_pa.is_null() {
                return Err(format!("pa_simple_new failed (err={pa_err})"));
            }

            let pa_ptr = raw_pa as usize;
            let stop = Arc::new(AtomicBool::new(false));
            let stop_bg = Arc::clone(&stop);

            let thread = thread::Builder::new()
                .name("frame-audio-out".to_string())
                .spawn(move || {
                    audio_pump_loop(lib, pa_ptr, fn_write, fn_free, &mut source, &stop_bg);
                })
                .map_err(|e| {
                    // SAFETY: Free `raw_pa` if spawning the worker thread fails.
                    unsafe { fn_free(raw_pa) };
                    format!("failed to spawn audio output thread: {e}")
                })?;

            Ok(Self {
                mixer: mix,
                stop,
                thread: Some(thread),
            })
        }

        pub(super) fn mixer(&self) -> &Mixer {
            &self.mixer
        }
    }

    impl Drop for LinuxMixerSink {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        }
    }

    fn audio_pump_loop(
        _lib: Library,
        pa_ptr: usize,
        fn_write: FnPaSimpleWrite,
        fn_free: FnPaSimpleFree,
        source: &mut MixerSource,
        stop: &AtomicBool,
    ) {
        let pa = pa_ptr as *mut c_void;
        let mut buf = vec![0.0f32; 960 * 2]; // 20 ms stereo frames at 48 kHz
        while !stop.load(Ordering::Acquire) {
            let mut filled = 0usize;
            for slot in &mut buf {
                match source.next() {
                    Some(sample) => {
                        *slot = sample;
                        filled += 1;
                    }
                    None => break,
                }
            }
            if filled == 0 {
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            let mut err: c_int = 0;
            let bytes = filled * std::mem::size_of::<f32>();
            // SAFETY: `pa` is a live `pa_simple*` owned exclusively by this thread, and
            // `buf[..filled]` contains `bytes` valid bytes.
            let rc = unsafe { fn_write(pa, buf.as_ptr().cast::<c_void>(), bytes, &mut err) };
            if rc < 0 {
                tracing::debug!(
                    pa_err = err,
                    "pa_simple_write returned error; stopping audio pump"
                );
                break;
            }
        }
        // SAFETY: Paired with `pa_simple_new` and executed exactly once before `_lib` drops.
        unsafe { fn_free(pa) };
    }
}

/// Manages live playback of all `kind=Sound` layers in an active scene wallpaper.
///
/// Opens an OS audio output sink lazily only when at least one valid track is supplied.
pub struct SceneSoundPlayer {
    // Keep `_sink` alive for the lifetime of `layers` (dropping `_sink` stops output).
    #[cfg(target_os = "windows")]
    _sink: Option<MixerDeviceSink>,
    #[cfg(not(target_os = "windows"))]
    _sink: Option<linux_sink::LinuxMixerSink>,
    layers: Vec<ActiveSoundLayer>,
    triggerable: HashMap<String, TriggerableSoundLayer>,
    one_shots: Vec<(Player, f32)>,
    master_volume: f32,
    paused: bool,
}

impl SceneSoundPlayer {
    /// Starts playback for all valid `specs` at `master_volume` (`0.0..=1.0`).
    ///
    /// Returns an empty inert player (zero audio threads) if `specs` is empty or
    /// if the system has no available audio output device.
    #[must_use]
    pub fn start(specs: Vec<SoundLayerSpec>, master_volume: f32, start_paused: bool) -> Self {
        let master = master_volume.clamp(0.0, 1.0);
        if specs.is_empty() {
            return Self {
                _sink: None,
                layers: Vec::new(),
                triggerable: HashMap::new(),
                one_shots: Vec::new(),
                master_volume: master,
                paused: start_paused,
            };
        }

        #[cfg(target_os = "windows")]
        let mut sink_handle = match DeviceSinkBuilder::open_default_sink() {
            Ok(s) => s,
            Err(err) => {
                tracing::warn!(error = %err, "no audio output device available for scene sound layers");
                return Self {
                    _sink: None,
                    layers: Vec::new(),
                    triggerable: HashMap::new(),
                    one_shots: Vec::new(),
                    master_volume: master,
                    paused: start_paused,
                };
            }
        };
        #[cfg(target_os = "windows")]
        // Avoid printing rodio's default drop message to stderr on clean Ctrl-C exit.
        sink_handle.log_on_drop(false);

        #[cfg(not(target_os = "windows"))]
        let sink_handle = match linux_sink::LinuxMixerSink::open_default() {
            Ok(s) => s,
            Err(err) => {
                tracing::warn!(error = %err, "no audio output device available for scene sound layers");
                return Self {
                    _sink: None,
                    layers: Vec::new(),
                    triggerable: HashMap::new(),
                    one_shots: Vec::new(),
                    master_volume: master,
                    paused: start_paused,
                };
            }
        };

        let mut layers = Vec::new();
        let mut triggerable = HashMap::new();
        for spec in specs {
            if spec.tracks.is_empty() {
                continue;
            }
            let base_volume = spec.volume.clamp(0.0, 1.0);
            if spec.start_silent {
                triggerable.insert(
                    spec.name,
                    TriggerableSoundLayer {
                        tracks: spec.tracks,
                        base_volume,
                        next_track: 0,
                    },
                );
                continue;
            }

            let player = Player::connect_new(sink_handle.mixer());
            player.set_volume(base_volume * master);
            if start_paused {
                player.pause();
            }

            let mut appended = 0usize;
            for bytes in &spec.tracks {
                match Decoder::new(Cursor::new(bytes.clone())) {
                    Ok(src) => {
                        match spec.mode {
                            SoundPlaybackMode::Loop | SoundPlaybackMode::Random => {
                                player.append(src.repeat_infinite());
                            }
                            SoundPlaybackMode::Single => {
                                player.append(src);
                            }
                        }
                        appended += 1;
                        // For looping single-track ambient beds, avoid queuing duplicate infinite sources.
                        if matches!(spec.mode, SoundPlaybackMode::Loop) {
                            break;
                        }
                    }
                    Err(err) => {
                        tracing::warn!(
                            layer = %spec.name,
                            error = %err,
                            "failed to decode scene sound track"
                        );
                    }
                }
            }

            if appended > 0 {
                layers.push(ActiveSoundLayer {
                    player,
                    base_volume,
                });
                triggerable.insert(
                    spec.name,
                    TriggerableSoundLayer {
                        tracks: spec.tracks,
                        base_volume,
                        next_track: 0,
                    },
                );
            }
        }

        if layers.is_empty() && triggerable.is_empty() {
            return Self {
                _sink: None,
                layers,
                triggerable,
                one_shots: Vec::new(),
                master_volume: master,
                paused: start_paused,
            };
        }

        Self {
            _sink: Some(sink_handle),
            layers,
            triggerable,
            one_shots: Vec::new(),
            master_volume: master,
            paused: start_paused,
        }
    }

    /// Plays a one-shot instance of a named `kind=Sound` layer (triggered by SceneScript `layer.play()`).
    pub fn trigger_layer(&mut self, name: &str) {
        if self.paused || self.master_volume <= 1e-4 {
            return;
        }
        let Some(ref sink) = self._sink else {
            return;
        };
        self.one_shots.retain(|(p, _)| !p.empty());
        let Some(entry) = self.triggerable.get_mut(name) else {
            return;
        };
        if entry.tracks.is_empty() {
            return;
        }
        let idx = entry.next_track % entry.tracks.len();
        entry.next_track = entry.next_track.wrapping_add(1);
        let bytes = entry.tracks[idx].clone();
        match Decoder::new(Cursor::new(bytes)) {
            Ok(src) => {
                let player = Player::connect_new(sink.mixer());
                player.set_volume(entry.base_volume * self.master_volume);
                player.append(src);
                self.one_shots.push((player, entry.base_volume));
            }
            Err(err) => {
                tracing::warn!(layer = %name, error = %err, "failed to decode triggered sound effect");
            }
        }
    }

    /// Number of actively playing/ready scene sound layers (ambient + triggerable).
    #[must_use]
    pub fn active_layer_count(&self) -> usize {
        self.layers.len() + self.triggerable.len().saturating_sub(self.layers.len())
    }

    /// Pauses or resumes all scene sound layers cleanly (no-op if state is unchanged).
    pub fn set_paused(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        for layer in &self.layers {
            if paused {
                layer.player.pause();
            } else {
                layer.player.play();
            }
        }
        for (p, _) in &self.one_shots {
            if paused {
                p.pause();
            } else {
                p.play();
            }
        }
    }

    /// Updates master output volume (`0.0..=1.0`) across all sound layers.
    pub fn set_master_volume(&mut self, volume: f32) {
        self.master_volume = volume.clamp(0.0, 1.0);
        for layer in &self.layers {
            layer
                .player
                .set_volume(layer.base_volume * self.master_volume);
        }
        for (p, base_vol) in &self.one_shots {
            p.set_volume(*base_vol * self.master_volume);
        }
    }

    /// Stops all sound layers immediately.
    pub fn stop(&mut self) {
        for layer in &self.layers {
            layer.player.stop();
        }
        for (p, _) in &self.one_shots {
            p.stop();
        }
        self.layers.clear();
        self.one_shots.clear();
        self.triggerable.clear();
        self._sink = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_minimal_wav_bytes(samples: u32) -> Vec<u8> {
        let data_len = samples * 2;
        let riff_len = 36 + data_len;
        let mut out = Vec::with_capacity((44 + data_len) as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_len.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&44100u32.to_le_bytes()); // sample rate
        out.extend_from_slice(&(44100u32 * 2).to_le_bytes()); // byte rate
        out.extend_from_slice(&2u16.to_le_bytes()); // block align
        out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.resize((44 + data_len) as usize, 0);
        out
    }

    #[test]
    fn decodes_synthetic_wav_and_handles_pause_volume_lifecycle() {
        let wav = build_minimal_wav_bytes(4410);
        let decoded = Decoder::new(Cursor::new(wav.clone()));
        assert!(decoded.is_ok(), "minimal PCM WAV should decode cleanly");

        let spec = SoundLayerSpec {
            name: "test-ambient.wav".into(),
            tracks: vec![wav.clone()],
            volume: 0.5,
            mode: SoundPlaybackMode::Loop,
            start_silent: false,
        };
        let sfx = SoundLayerSpec {
            name: "jump".into(),
            tracks: vec![wav],
            volume: 1.0,
            mode: SoundPlaybackMode::Single,
            start_silent: true,
        };
        let mut player = SceneSoundPlayer::start(vec![spec, sfx], 0.0, true);
        player.set_master_volume(0.25);
        player.set_paused(false);
        player.trigger_layer("jump");
        player.set_paused(true);
        player.stop();
        assert_eq!(player.active_layer_count(), 0);
    }
}
