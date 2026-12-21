//! Lightweight native `libmpv` video wallpaper player for Linux.
//!
//! Uses `libmpv.so.2`'s native Wayland/DMABUF/GPU window (`vo=dmabuf-wayland,gpu,wlshm,x11`)
//! instead of `GtkGLArea` + `WebKitGTK`, eliminating Mesa/LLVM GL shader overhead (~300 MB)
//! and WebKit processes (~450 MB) so idle live wallpaper RAM stays around ~100-150 MB.

use std::ffi::{CString, c_char, c_double, c_int, c_void};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

type FnCreate = unsafe extern "C" fn() -> *mut c_void;
type FnInit = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnTerminate = unsafe extern "C" fn(*mut c_void);
type FnSetOptStr = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type FnSetPropStr = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type FnCommand = unsafe extern "C" fn(*mut c_void, *const *const c_char) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(*mut c_void, c_double) -> *mut MpvEvent;
type FnWakeup = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

const MPV_EVENT_SHUTDOWN: c_int = 1;

struct MpvHandlePtr(*mut c_void);
// SAFETY: `mpv_handle` is thread-safe for `mpv_set_property_string`, `mpv_command`,
// `mpv_wait_event`, and `mpv_wakeup`.
unsafe impl Send for MpvHandlePtr {}
// SAFETY: Same as above (`libmpv` client API synchronization guarantee).
unsafe impl Sync for MpvHandlePtr {}

fn proxy_cache_path(media_path: &Path, max_w: i32) -> PathBuf {
    let cache_root = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    media_path.to_string_lossy().hash(&mut hasher);
    if let Ok(meta) = std::fs::metadata(media_path) {
        meta.len().hash(&mut hasher);
        if let Ok(mtime) = meta.modified() {
            mtime.hash(&mut hasher);
        }
    }
    let key = hasher.finish();
    cache_root
        .join("frame-rust")
        .join("proxy")
        .join(format!("{key:016x}_{max_w}.mp4"))
}

fn trim_glibc_heap() {
    unsafe extern "C" {
        fn malloc_trim(pad: usize) -> c_int;
    }
    // SAFETY: Standard glibc heap trim releasing freed 4K decoder arenas back to the OS.
    unsafe {
        malloc_trim(0);
    }
}

fn video_width(media_path: &Path) -> Option<i32> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width",
            "-of",
            "csv=p=0",
        ])
        .arg(media_path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<i32>()
        .ok()
}

fn build_low_ram_proxy(src: &Path, dst: &Path, max_w: i32) -> bool {
    let Some(parent) = dst.parent() else {
        return false;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    let tmp = dst.with_extension("tmp.mp4");
    let vf = format!("scale={max_w}:-2");
    let ok = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-i"])
        .arg(src)
        .args([
            "-vf",
            &vf,
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "18",
            "-refs",
            "2",
            "-bf",
            "0",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "copy",
        ])
        .arg(&tmp)
        .status()
        .is_ok_and(|s| s.success())
        && tmp.is_file();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    std::fs::rename(&tmp, dst).is_ok()
}

pub struct MpvPlayer {
    _lib: libloading::Library,
    mpv: Arc<MpvHandlePtr>,
    stop: Arc<AtomicBool>,
    event_thread: Option<JoinHandle<()>>,
    fn_set_prop: FnSetPropStr,
    fn_wakeup: FnWakeup,
    fn_terminate: FnTerminate,
}

impl MpvPlayer {
    pub fn spawn(
        media_path: &Path,
        geometry: (i32, i32, i32, i32),
        muted: bool,
        volume: f64,
        speed: f64,
        fit: &str,
    ) -> Result<Self, String> {
        let (x, y, width, height) = geometry;
        // SAFETY: Dynamically loading `libmpv.so.2` (fallback `libmpv.so.1`).
        let lib = unsafe {
            libloading::Library::new("libmpv.so.2")
                .or_else(|_| libloading::Library::new("libmpv.so.1"))
        }
        .map_err(|e| format!("libmpv unavailable: {e}"))?;

        // SAFETY: Resolving standard `libmpv` C API symbols.
        let (
            fn_create,
            fn_init,
            fn_terminate,
            fn_set_opt,
            fn_set_prop,
            fn_cmd,
            fn_wait_event,
            fn_wakeup,
        ) = unsafe {
            let fn_create: FnCreate = *lib
                .get::<FnCreate>(b"mpv_create\0")
                .map_err(|e| format!("mpv_create missing: {e}"))?;
            let fn_init: FnInit = *lib
                .get::<FnInit>(b"mpv_initialize\0")
                .map_err(|e| format!("mpv_initialize missing: {e}"))?;
            let fn_terminate: FnTerminate = *lib
                .get::<FnTerminate>(b"mpv_terminate_destroy\0")
                .map_err(|e| format!("mpv_terminate_destroy missing: {e}"))?;
            let fn_set_opt: FnSetOptStr = *lib
                .get::<FnSetOptStr>(b"mpv_set_option_string\0")
                .map_err(|e| format!("mpv_set_option_string missing: {e}"))?;
            let fn_set_prop: FnSetPropStr = *lib
                .get::<FnSetPropStr>(b"mpv_set_property_string\0")
                .map_err(|e| format!("mpv_set_property_string missing: {e}"))?;
            let fn_cmd: FnCommand = *lib
                .get::<FnCommand>(b"mpv_command\0")
                .map_err(|e| format!("mpv_command missing: {e}"))?;
            let fn_wait_event: FnWaitEvent = *lib
                .get::<FnWaitEvent>(b"mpv_wait_event\0")
                .map_err(|e| format!("mpv_wait_event missing: {e}"))?;
            let fn_wakeup: FnWakeup = *lib
                .get::<FnWakeup>(b"mpv_wakeup\0")
                .map_err(|e| format!("mpv_wakeup missing: {e}"))?;
            (
                fn_create,
                fn_init,
                fn_terminate,
                fn_set_opt,
                fn_set_prop,
                fn_cmd,
                fn_wait_event,
                fn_wakeup,
            )
        };

        // `libmpv` requires the C numeric locale (`LC_NUMERIC = 1` on glibc/Linux) after `gtk::init()`.
        unsafe extern "C" {
            fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
        }
        // SAFETY: Setting `LC_NUMERIC` (1) to `"C"` as required by `libmpv`.
        unsafe {
            setlocale(1, c"C".as_ptr());
        }

        // SAFETY: Creating a fresh mpv instance.
        let mpv_raw = unsafe { fn_create() };
        if mpv_raw.is_null() {
            return Err("mpv_create returned null".into());
        }

        let set_opt = |k: &str, v: &str| {
            if let (Ok(ck), Ok(cv)) = (CString::new(k), CString::new(v)) {
                // SAFETY: Valid `mpv` handle and C strings.
                unsafe {
                    fn_set_opt(mpv_raw, ck.as_ptr(), cv.as_ptr());
                }
            }
        };

        // Use `vo=wlshm,gpu,x11` first on Wayland so mpv avoids loading Mesa/LLVM (~40 MB),
        // gallium (~10 MB), and NVIDIA shader compiler (~12 MB) when software/zimg SHM suffices.
        set_opt("title", "frame-rust-wallpaper");
        set_opt("vo", "wlshm,gpu,x11");
        set_opt("hwdec", "no");
        set_opt("load-scripts", "no");
        set_opt("load-stats-overlay", "no");
        set_opt("load-console", "no");
        set_opt("load-select", "no");
        set_opt("load-positioning", "no");
        set_opt("load-commands", "no");
        set_opt("load-context-menu", "no");
        set_opt("load-auto-profiles", "no");
        set_opt("ytdl", "no");
        set_opt("sub", "no");
        set_opt("osd-bar", "no");
        set_opt("zimg-threads", "1");
        set_opt("sws-scaler", "fast-bilinear");
        set_opt("sws-fast", "yes");
        set_opt("scale", "bilinear");
        set_opt("dither", "no");
        set_opt("framedrop", "vo");
        set_opt("hr-seek", "no");
        set_opt("profile", "fast");
        set_opt("force-window", "yes");
        set_opt("border", "no");
        set_opt("keep-open", "always");
        set_opt("osc", "no");
        set_opt("osd-level", "0");
        set_opt("input-default-bindings", "no");
        set_opt("input-vo-keyboard", "no");
        set_opt("input-cursor", "no");
        set_opt("input-cursor-passthrough", "yes");
        set_opt("cursor-autohide", "no");
        set_opt("loop-file", "inf");
        set_opt("cache", "no");
        set_opt("demuxer-max-bytes", "512KiB");
        set_opt("demuxer-max-back-bytes", "0");
        set_opt("audio-buffer", "0.04");
        set_opt("vd-lavc-threads", "1");
        set_opt("swapchain-depth", "2");
        set_opt("terminal", "no");
        set_opt("msg-level", "all=error");
        set_opt(
            "geometry",
            &format!("{}x{}+{}+{}", width.max(1), height.max(1), x, y),
        );
        set_opt("mute", if muted { "yes" } else { "no" });
        set_opt(
            "volume",
            &format!("{}", (volume.clamp(0.0, 1.0) * 100.0).round() as i32),
        );
        set_opt("speed", &format!("{:.4}", speed.clamp(0.25, 2.0)));
        apply_fit_opt(&set_opt, fit);

        // SAFETY: Initializing configured mpv instance.
        let init_rc = unsafe { fn_init(mpv_raw) };
        if init_rc < 0 {
            // SAFETY: Cleaning up failed mpv handle.
            unsafe { fn_terminate(mpv_raw) };
            return Err(format!("mpv_initialize failed ({init_rc})"));
        }

        let max_w = width.clamp(960, 1280);
        let proxy_path = proxy_cache_path(media_path, max_w);
        let initial_path = if proxy_path.is_file() {
            proxy_path.as_path()
        } else {
            media_path
        };

        if let (Ok(c_load), Ok(c_path), Ok(c_rep)) = (
            CString::new("loadfile"),
            CString::new(initial_path.to_string_lossy().as_ref()),
            CString::new("replace"),
        ) {
            let argv = [c_load.as_ptr(), c_path.as_ptr(), c_rep.as_ptr(), null()];
            // SAFETY: Valid initialized `mpv` handle and NULL-terminated argv.
            unsafe {
                fn_cmd(mpv_raw, argv.as_ptr());
            }
        }
        trim_glibc_heap();

        let mpv = Arc::new(MpvHandlePtr(mpv_raw));
        let stop = Arc::new(AtomicBool::new(false));
        if !proxy_path.is_file() {
            let src = media_path.to_path_buf();
            let dst = proxy_path;
            let mpv_swap = Arc::clone(&mpv);
            let stop_swap = Arc::clone(&stop);
            std::thread::spawn(move || {
                if video_width(&src).is_some_and(|vw| vw > max_w)
                    && build_low_ram_proxy(&src, &dst, max_w)
                    && !stop_swap.load(Ordering::Acquire)
                    && let (Ok(c_load), Ok(c_path), Ok(c_rep)) = (
                        CString::new("loadfile"),
                        CString::new(dst.to_string_lossy().as_ref()),
                        CString::new("replace"),
                    )
                {
                    let argv = [c_load.as_ptr(), c_path.as_ptr(), c_rep.as_ptr(), null()];
                    // SAFETY: `mpv_swap.0` stays alive until `Drop` joins/stops; `fn_cmd` is thread-safe.
                    unsafe {
                        fn_cmd(mpv_swap.0, argv.as_ptr());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    trim_glibc_heap();
                }
            });
        }
        let mpv_ev = Arc::clone(&mpv);
        let stop_ev = Arc::clone(&stop);
        let event_thread = std::thread::spawn(move || {
            let mut trimmed_after_start = false;
            let mut ticks = 0u32;
            while !stop_ev.load(Ordering::Acquire) {
                // SAFETY: `mpv_ev.0` stays valid until `Drop` joins this thread.
                let ev = unsafe { fn_wait_event(mpv_ev.0, 0.25) };
                if !trimmed_after_start {
                    ticks += 1;
                    if ticks >= 6 {
                        trimmed_after_start = true;
                        trim_glibc_heap();
                    }
                }
                if !ev.is_null() {
                    // SAFETY: Non-null `MpvEvent` pointer returned by `mpv_wait_event`.
                    let eid = unsafe { (*ev).event_id };
                    if eid == MPV_EVENT_SHUTDOWN {
                        break;
                    }
                }
            }
        });

        Ok(Self {
            _lib: lib,
            mpv,
            stop,
            event_thread: Some(event_thread),
            fn_set_prop,
            fn_wakeup,
            fn_terminate,
        })
    }

    fn set_prop(&self, key: &str, val: &str) {
        if let (Ok(k), Ok(v)) = (CString::new(key), CString::new(val)) {
            // SAFETY: Valid `mpv` handle and C strings.
            unsafe {
                (self.fn_set_prop)(self.mpv.0, k.as_ptr(), v.as_ptr());
            }
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.set_prop("pause", if paused { "yes" } else { "no" });
    }

    pub fn set_muted(&self, muted: bool) {
        self.set_prop("mute", if muted { "yes" } else { "no" });
    }

    pub fn set_volume(&self, volume: f64) {
        let v = (volume.clamp(0.0, 1.0) * 100.0).round() as i32;
        self.set_prop("volume", &v.to_string());
    }

    pub fn set_speed(&self, speed: f64) {
        self.set_prop("speed", &format!("{:.4}", speed.clamp(0.25, 2.0)));
    }

    pub fn set_fit(&self, fit: &str) {
        apply_fit_opt(&|k, v| self.set_prop(k, v), fit);
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // SAFETY: Waking up `mpv_wait_event` before joining event thread.
        unsafe {
            (self.fn_wakeup)(self.mpv.0);
        }
        if let Some(th) = self.event_thread.take() {
            let _ = th.join();
        }
        if !self.mpv.0.is_null() {
            // SAFETY: Event thread joined; terminating and destroying mpv handle.
            unsafe {
                (self.fn_terminate)(self.mpv.0);
            }
        }
    }
}

fn apply_fit_opt(set: &dyn Fn(&str, &str), fit: &str) {
    match fit {
        "contain" => {
            set("keepaspect", "yes");
            set("panscan", "0.0");
            set("video-unscaled", "no");
        }
        "fill" => {
            set("keepaspect", "no");
            set("panscan", "0.0");
            set("video-unscaled", "no");
        }
        "none" => {
            set("keepaspect", "yes");
            set("panscan", "0.0");
            set("video-unscaled", "yes");
        }
        _ => {
            set("keepaspect", "yes");
            set("panscan", "1.0");
            set("video-unscaled", "no");
        }
    }
}
