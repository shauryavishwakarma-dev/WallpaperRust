//! Linux `frame-ui` desktop manager powered by GTK3 + WebKitGTK (`wry::WebViewBuilderExtUnix`).
//!
//! Reuses the exact `crates/ui/assets/` frontend (`index.html`, `styles.css`, `app.js`,
//! `logo.png`, `tray.png`) unchanged, rewriting `https://frameui.localhost/` URLs to WebKitGTK's
//! `frameui://localhost/` custom protocol at serve time.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use frame_desktop_host::{
    check_runtime_libraries, detect_linux_session, enumerate_monitors_linux, ipc_socket_path,
};
use frame_scene::{AppSettings, scan_wallpaper_library};
use gtk::prelude::*;
use serde_json::{Value, json};
use wry::WebViewBuilder;
use wry::WebViewBuilderExtUnix;
use wry::http::{Response, StatusCode, header};

use crate::catalog;
use crate::linux_sources;

/// Embedded `index.html` reused verbatim from `crates/ui/assets/index.html`.
pub const UI_INDEX_HTML: &str = include_str!("../assets/index.html");
/// Embedded `styles.css` reused verbatim from `crates/ui/assets/styles.css`.
pub const UI_STYLES_CSS: &str = include_str!("../assets/styles.css");
/// Embedded `app.js` reused verbatim from `crates/ui/assets/app.js`.
pub const UI_APP_JS: &str = include_str!("../assets/app.js");
/// Embedded `logo.png` reused verbatim from `crates/ui/assets/logo.png`.
pub const UI_LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");
/// Embedded `tray.png` reused verbatim from `crates/ui/assets/tray.png`.
pub const UI_TRAY_PNG: &[u8] = include_bytes!("../assets/tray.png");

const WIN_ORIGIN: &str = "https://frameui.localhost/";
const LINUX_ORIGIN: &str = "frameui://localhost/";
const AUTOSTART_DESKTOP_TEMPLATE: &str =
    include_str!("../../../packaging/frame-rust-autostart.desktop");

/// Configuration for the Linux `frame-ui` desktop manager.
#[derive(Debug, Clone)]
pub struct UiAppConfig {
    /// Start hidden without showing the manager window (restores last wallpaper).
    pub start_minimized: bool,
    /// Restore the last applied wallpaper on startup (default `true`).
    pub auto_resume: bool,
    /// Optional explicit path to `settings.json`.
    pub config_path: Option<PathBuf>,
    /// Optional explicit path to `frame-tools` worker binary.
    pub tools_exe: Option<PathBuf>,
}

impl Default for UiAppConfig {
    fn default() -> Self {
        Self {
            start_minimized: false,
            auto_resume: true,
            config_path: None,
            tools_exe: None,
        }
    }
}

/// Returns the XDG autostart `.desktop` file path (`~/.config/autostart/frame-rust.desktop`).
#[must_use]
pub fn autostart_desktop_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("autostart").join("frame-rust.desktop")
}

/// Installs or removes `~/.config/autostart/frame-rust.desktop` from `packaging/frame-rust-autostart.desktop`.
pub fn set_autostart_enabled(enabled: bool, exe_path: &Path) -> Result<(), String> {
    let desktop_path = autostart_desktop_path();
    if !enabled {
        if desktop_path.exists() {
            std::fs::remove_file(&desktop_path)
                .map_err(|e| format!("failed to remove `{}`: {e}", desktop_path.display()))?;
        }
        return Ok(());
    }
    if let Some(parent) = desktop_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create `{}`: {e}", parent.display()))?;
    }
    let exec_bin = if exe_path.as_os_str().is_empty() {
        "frame-ui".to_string()
    } else {
        exe_path.display().to_string()
    };
    let content = AUTOSTART_DESKTOP_TEMPLATE.replace("Exec=frame-ui", &format!("Exec={exec_bin}"));
    std::fs::write(&desktop_path, content)
        .map_err(|e| format!("failed to write `{}`: {e}", desktop_path.display()))
}

enum WallpaperBackend {
    Mpv(crate::linux_mpv::MpvPlayer),
    Image,
    Web(wry::WebView),
}

impl WallpaperBackend {
    fn set_paused(&self, paused: bool) {
        match self {
            Self::Mpv(mpv) => mpv.set_paused(paused),
            Self::Image => {}
            Self::Web(wv) => {
                let _ = wv.evaluate_script(&format!(
                    "window.__frameSetPaused && window.__frameSetPaused({paused});"
                ));
            }
        }
    }

    fn set_muted(&self, muted: bool) {
        match self {
            Self::Mpv(mpv) => mpv.set_muted(muted),
            Self::Image => {}
            Self::Web(wv) => {
                let _ = wv.evaluate_script(&format!(
                    "window.__frameSetMuted && window.__frameSetMuted({muted});"
                ));
            }
        }
    }
}

struct ActiveWallpaperWindow {
    window: Option<gtk::Window>,
    backend: WallpaperBackend,
    server_stop: Arc<std::sync::atomic::AtomicBool>,
    path: String,
    title: String,
    wp_type: String,
    paused: bool,
}

impl Drop for ActiveWallpaperWindow {
    fn drop(&mut self) {
        self.server_stop
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(ref win) = self.window {
            win.close();
        }
    }
}

struct SharedState {
    settings: AppSettings,
    config_path: PathBuf,
    warnings: Vec<String>,
    active: Option<ActiveWallpaperWindow>,
}

enum BgEvent {
    Workshop(Value),
    External(Value),
    ExternalProgress(Value),
    ExternalDownloaded {
        id: String,
        ok: bool,
        msg: String,
        apply: bool,
        dir: Option<PathBuf>,
    },
}

fn snake_to_camel_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut upper_next = false;
    for ch in s.chars() {
        if ch == '_' {
            upper_next = true;
        } else if upper_next {
            out.extend(ch.to_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn snake_to_camel_keys(val: Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(snake_to_camel_str(&k), snake_to_camel_keys(v));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.into_iter().map(snake_to_camel_keys).collect()),
        other => other,
    }
}

fn build_snapshot_json(st: &SharedState, toast: Option<(&str, &str)>) -> Value {
    let lib = scan_wallpaper_library(&st.settings.extra_library_dirs, None);
    let installed_ids: BTreeSet<String> = lib.entries.iter().map(|e| e.id.clone()).collect();
    let library: Vec<Value> = lib
        .entries
        .iter()
        .map(|entry| {
            let norm_key = frame_scene::normalize_wallpaper_key(&entry.dir);
            let is_fav = st.settings.favorites.iter().any(|f| f == &norm_key);
            let preview_url = entry
                .preview_path
                .as_ref()
                .map(|p| format!("{LINUX_ORIGIN}preview?path={}", url_encode(&p.to_string_lossy())));
            let dir_str = entry.dir.to_string_lossy().to_string();
            json!({
                "key": norm_key,
                "normKey": norm_key,
                "id": entry.id,
                "title": entry.title,
                "typeLabel": entry.type_label(),
                "wallpaperType": entry.type_label(),
                "source": format!("{:?}", entry.source),
                "sourceLabel": format!("{:?}", entry.source),
                "path": dir_str,
                "dir": dir_str,
                "entryFile": entry.entry_file.to_string_lossy(),
                "previewUrl": preview_url,
                "hasAudio": false,
                "hasMedia": false,
                "favorite": is_fav,
                "isFavorite": is_fav,
                "isDownloaded": dir_str.contains("/frame-rust/downloads/") || dir_str.contains("/frame-rust/catalog/"),
                "properties": [],
            })
        })
        .collect();

    let scanned_roots: Vec<String> = lib
        .scanned_roots
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();

    let monitors: Vec<Value> = enumerate_monitors_linux()
        .into_iter()
        .map(|m| {
            json!({
                "deviceName": m.device_name,
                "isPrimary": m.is_primary,
                "x": m.bounds.left,
                "y": m.bounds.top,
                "width": m.bounds.width(),
                "height": m.bounds.height(),
                "dpi": m.dpi_x,
                "scale": m.scale_factor(),
            })
        })
        .collect();

    let settings_val =
        snake_to_camel_keys(serde_json::to_value(&st.settings).unwrap_or_else(|_| json!({})));
    let toast_val = toast
        .map(|(kind, msg)| json!({ "kind": kind, "message": msg }))
        .unwrap_or(Value::Null);

    let (running, paused, active_title, active_type, active_path, active_key) =
        match st.active.as_ref() {
            Some(a) => (
                true,
                a.paused,
                json!(a.title),
                json!(a.wp_type),
                json!(a.path),
                json!(frame_scene::normalize_wallpaper_key(Path::new(&a.path))),
            ),
            None => (
                false,
                false,
                Value::Null,
                Value::Null,
                Value::Null,
                Value::Null,
            ),
        };

    json!({
        "library": library,
        "scannedRoots": scanned_roots,
        "monitors": monitors,
        "settings": settings_val,
        "status": {
            "state": if !running { "stopped" } else if paused { "paused" } else { "running" },
            "running": running,
            "paused": paused,
            "muted": st.settings.muted,
            "activeTitle": active_title,
            "activeType": active_type,
            "activeKey": active_key,
            "activePath": active_path,
            "pid": if running { json!(std::process::id()) } else { Value::Null },
        },
        "configPath": st.config_path.to_string_lossy(),
        "appVersion": env!("CARGO_PKG_VERSION"),
        "weInstalled": false,
        "toast": toast_val,
        "catalog": catalog::list_free_catalog(&installed_ids),
    })
}

fn send_to_ui(ui_stream: &Arc<Mutex<Option<UnixStream>>>, payload: &str) {
    let Ok(mut guard) = ui_stream.lock() else {
        return;
    };
    let Some(ref mut stream) = *guard else {
        return;
    };
    if stream.write_all(payload.as_bytes()).is_err() || stream.write_all(b"\n").is_err() {
        *guard = None;
    }
}

fn push_state(
    ui_stream: &Arc<Mutex<Option<UnixStream>>>,
    st: &SharedState,
    toast: Option<(&str, &str)>,
) {
    let snap = build_snapshot_json(st, toast);
    if let Ok(json_str) = serde_json::to_string(&snap) {
        let js = format!("window.__frameReceiveState && window.__frameReceiveState({json_str});");
        send_to_ui(ui_stream, &format!("EVAL:{js}"));
    }
}

fn spawn_manager_ui_child(subtitle: &str) {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("frame-ui"));
    if let Ok(mut child) = Command::new(exe)
        .args(["--manager-ui", "--subtitle", subtitle])
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn open_with_system(target: &str) {
    let _ = Command::new("xdg-open").arg(target).spawn();
}

fn pick_wallpaper_file(parent: &gtk::Window) -> Option<PathBuf> {
    let dialog = gtk::FileChooserDialog::with_buttons(
        Some("Import Wallpaper File or Archive"),
        Some(parent),
        gtk::FileChooserAction::Open,
        &[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Import", gtk::ResponseType::Accept),
        ],
    );
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Wallpapers (video, image, web, Live2D, zip, 7z)"));
    for pat in [
        "*.mp4",
        "*.webm",
        "*.mkv",
        "*.mov",
        "*.avi",
        "*.ogv",
        "*.png",
        "*.jpg",
        "*.jpeg",
        "*.webp",
        "*.gif",
        "*.bmp",
        "*.html",
        "*.htm",
        "*.zip",
        "*.7z",
        "*.model3.json",
    ] {
        filter.add_pattern(pat);
    }
    dialog.add_filter(filter);
    let all = gtk::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    dialog.add_filter(all);

    let chosen = if dialog.run() == gtk::ResponseType::Accept {
        dialog.filename()
    } else {
        None
    };
    dialog.close();
    chosen
}

fn pick_folder(parent: &gtk::Window, title: &str) -> Option<PathBuf> {
    let dialog = gtk::FileChooserDialog::with_buttons(
        Some(title),
        Some(parent),
        gtk::FileChooserAction::SelectFolder,
        &[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Select", gtk::ResponseType::Accept),
        ],
    );
    let chosen = if dialog.run() == gtk::ResponseType::Accept {
        dialog.filename()
    } else {
        None
    };
    dialog.close();
    chosen
}

fn serve_protocol(uri_path: &str, query: Option<&str>) -> Response<Cow<'static, [u8]>> {
    let path = uri_path.trim_start_matches('/');
    match path {
        "" | "index.html" => {
            let rewritten = UI_INDEX_HTML.replace(WIN_ORIGIN, LINUX_ORIGIN);
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                .header(header::CACHE_CONTROL, "no-store")
                .body(Cow::Owned(rewritten.into_bytes()))
                .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())))
        }
        "styles.css" => {
            let mut rewritten = UI_STYLES_CSS.replace(WIN_ORIGIN, LINUX_ORIGIN);
            // Fix GTK/WebKitGTK native light <select> dropdown contrast in dark theme.
            rewritten.push_str(
                "\nselect, option { background-color: #1e2128 !important; color: #f1f5f9 !important; }\n",
            );
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "text/css; charset=utf-8")
                .body(Cow::Owned(rewritten.into_bytes()))
                .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())))
        }
        "app.js" => {
            let rewritten = UI_APP_JS.replace(WIN_ORIGIN, LINUX_ORIGIN);
            Response::builder()
                .status(StatusCode::OK)
                .header(
                    header::CONTENT_TYPE,
                    "application/javascript; charset=utf-8",
                )
                .body(Cow::Owned(rewritten.into_bytes()))
                .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())))
        }
        "logo.png" => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/png")
            .body(Cow::Borrowed(UI_LOGO_PNG))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice()))),
        "tray.png" => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/png")
            .body(Cow::Borrowed(UI_TRAY_PNG))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice()))),
        "preview" => {
            if let Some(q) = query
                && let Some(raw) = q.strip_prefix("path=")
            {
                let decoded = url_decode(raw);
                let disk_path = Path::new(&decoded);
                if disk_path.is_file()
                    && let Ok(bytes) = std::fs::read(disk_path)
                {
                    let mime = match disk_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str()
                    {
                        "png" => "image/png",
                        "gif" => "image/gif",
                        "webp" => "image/webp",
                        _ => "image/jpeg",
                    };
                    return Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_TYPE, mime)
                        .body(Cow::Owned(bytes))
                        .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())));
                }
            }
            Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Cow::Borrowed(b"Not found".as_slice()))
                .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())))
        }
        _ => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Cow::Borrowed(b"Not found".as_slice()))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice()))),
    }
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn is_image_ext(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "avif" | "svg"
    )
}

fn start_loopback_media_server(
    media_path: PathBuf,
    player_html: String,
    stop_flag: Arc<std::sync::atomic::AtomicBool>,
) -> Result<u16, String> {
    use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("failed to bind loopback media server: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("failed to get loopback port: {e}"))?
        .port();
    let _ = listener.set_nonblocking(true);

    std::thread::spawn(move || {
        let html_bytes = Arc::new(player_html.into_bytes());
        while !stop_flag.load(std::sync::atomic::Ordering::Acquire) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let media_path = media_path.clone();
                    let html_bytes = Arc::clone(&html_bytes);
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let mut reader = match stream.try_clone() {
                            Ok(s) => BufReader::new(s),
                            Err(_) => return,
                        };
                        let mut req_line = String::new();
                        if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                            return;
                        }
                        let req_path = req_line
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/")
                            .split('?')
                            .next()
                            .unwrap_or("/");
                        let mut range_hdr: Option<String> = None;
                        loop {
                            let mut line = String::new();
                            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                                break;
                            }
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                break;
                            }
                            if let Some((k, v)) = trimmed.split_once(':')
                                && k.trim().eq_ignore_ascii_case("range")
                            {
                                range_hdr = Some(v.trim().to_string());
                            }
                        }

                        if req_path == "/" || req_path == "/index.html" {
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                                html_bytes.len()
                            );
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(&html_bytes);
                            return;
                        }
                        if req_path != "/media" {
                            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            return;
                        }
                        let Ok(mut file) = std::fs::File::open(&media_path) else {
                            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            return;
                        };
                        let total = file.metadata().map(|m| m.len()).unwrap_or(0);
                        let mime = guess_mime(&media_path);
                        let (start, end, partial) = if let Some(rh) = range_hdr
                            && let Some(spec) = rh.strip_prefix("bytes=")
                            && let Some((s_str, e_str)) = spec.split_once('-')
                            && let Ok(s) = s_str.trim().parse::<u64>()
                            && s < total
                        {
                            let e = e_str
                                .trim()
                                .parse::<u64>()
                                .unwrap_or(total.saturating_sub(1))
                                .min(total.saturating_sub(1));
                            (s, e, true)
                        } else {
                            (0, total.saturating_sub(1), false)
                        };
                        let len = end.saturating_sub(start) + 1;
                        let hdr = if partial {
                            format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
                            )
                        } else {
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
                            )
                        };
                        if stream.write_all(hdr.as_bytes()).is_err() {
                            return;
                        }
                        let _ = file.seek(SeekFrom::Start(start));
                        let mut remaining = len;
                        let mut buf = vec![0u8; 64 * 1024];
                        while remaining > 0 {
                            let to_read = remaining.min(buf.len() as u64) as usize;
                            match file.read(&mut buf[..to_read]) {
                                Ok(0) => break,
                                Ok(n) => {
                                    if stream.write_all(&buf[..n]).is_err() {
                                        break;
                                    }
                                    remaining -= n as u64;
                                }
                                Err(_) => break,
                            }
                        }
                    });
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                Err(_) => break,
            }
        }
    });

    Ok(port)
}

fn spawn_live_wallpaper_window(
    wp_dir: &Path,
    muted: bool,
    volume: f64,
    speed: f64,
    object_fit: &str,
) -> Result<ActiveWallpaperWindow, String> {
    let proj = frame_scene::WallpaperProject::load_from_dir(wp_dir)
        .map_err(|e| format!("failed to load project.json: {e}"))?;
    let entry_path = proj
        .resolve_entry_path(wp_dir)
        .map_err(|e| format!("failed to resolve wallpaper entry: {e}"))?;
    if !entry_path.is_file() {
        return Err(format!(
            "Wallpaper entry not found: {}",
            entry_path.display()
        ));
    }

    let is_image = is_image_ext(&entry_path);
    let is_html = matches!(
        entry_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "html" | "htm"
    );

    let fit = match object_fit {
        "contain" | "fill" | "none" => object_fit,
        _ => "cover",
    };
    let vol = volume.clamp(0.0, 1.0);
    let spd = speed.clamp(0.25, 2.0);
    let muted_js = if muted || vol <= 0.001 {
        "true"
    } else {
        "false"
    };
    let muted_attr = if muted || vol <= 0.001 { " muted" } else { "" };

    let (mon_x, mon_y, mon_w, mon_h) = enumerate_monitors_linux()
        .first()
        .map(|m| {
            (
                m.bounds.left,
                m.bounds.top,
                m.bounds.width() as i32,
                m.bounds.height() as i32,
            )
        })
        .unwrap_or((0, 0, 1920, 1080));

    let server_stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let poster_dir = wp_dir.to_path_buf();
    let poster_entry = entry_path.clone();
    let poster_preview = proj.preview.clone();
    std::thread::spawn(move || {
        sync_gnome_desktop_background(&poster_dir, &poster_entry, poster_preview.as_deref());
    });

    let mut gtk_win: Option<gtk::Window> = None;
    let backend = if !is_html
        && !is_image
        && let Ok(mpv) = crate::linux_mpv::MpvPlayer::spawn(
            &entry_path,
            (mon_x, mon_y, mon_w, mon_h),
            muted,
            vol,
            spd,
            fit,
        ) {
        WallpaperBackend::Mpv(mpv)
    } else {
        let win = gtk::Window::new(gtk::WindowType::Toplevel);
        win.set_title("frame-rust-wallpaper");
        win.set_decorated(false);
        win.set_skip_taskbar_hint(true);
        win.set_skip_pager_hint(true);
        win.set_accept_focus(false);
        win.set_keep_below(true);
        win.stick();
        win.set_default_size(mon_w, mon_h);
        win.move_(mon_x, mon_y);

        let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
        win.add(&vbox);

        let b = if is_html {
            let wp_root = wp_dir.to_path_buf();
            let entry_name = entry_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("index.html");
            let start_url = format!("framemedia://localhost/{entry_name}");
            let wv = WebViewBuilder::new()
                .with_background_color((0, 0, 0, 255))
                .with_custom_protocol("framemedia".to_string(), move |_id, req| {
                    let rel = req.uri().path().trim_start_matches('/');
                    let candidate = wp_root.join(if rel.is_empty() { "index.html" } else { rel });
                    if candidate.is_file()
                        && let Ok(bytes) = std::fs::read(&candidate)
                    {
                        let mime = guess_mime(&candidate);
                        return Response::builder()
                            .status(StatusCode::OK)
                            .header(header::CONTENT_TYPE, mime)
                            .body(Cow::Owned(bytes))
                            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())));
                    }
                    Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .body(Cow::Borrowed(b"Not found".as_slice()))
                        .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())))
                })
                .with_url(&start_url)
                .build_gtk(&vbox)
                .map_err(|e| format!("failed to build web wallpaper view: {e}"))?;
            WallpaperBackend::Web(wv)
        } else if is_image {
            if let Ok(pixbuf) =
                gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&entry_path, mon_w, mon_h, false)
            {
                let img = gtk::Image::from_pixbuf(Some(&pixbuf));
                vbox.pack_start(&img, true, true, 0);
                WallpaperBackend::Image
            } else {
                let html_body = format!(
                    r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
html,body{{margin:0;padding:0;width:100%;height:100%;overflow:hidden;background:#000;}}
img{{width:100%;height:100%;object-fit:{fit};display:block;}}
</style></head><body><img src="/media" /></body></html>"#
                );
                let port =
                    start_loopback_media_server(entry_path, html_body, Arc::clone(&server_stop))?;
                let url = format!("http://127.0.0.1:{port}/index.html");
                let wv = WebViewBuilder::new()
                    .with_background_color((0, 0, 0, 255))
                    .with_url(&url)
                    .build_gtk(&vbox)
                    .map_err(|e| format!("failed to build image wallpaper view: {e}"))?;
                WallpaperBackend::Web(wv)
            }
        } else {
            let html_body = format!(
                r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>
html,body{{margin:0;padding:0;width:100%;height:100%;overflow:hidden;background:#000;}}
video{{width:100%;height:100%;object-fit:{fit};display:block;background:#000;}}
</style></head><body>
<video id="v" autoplay loop playsinline preload="auto"{muted_attr} src="/media"></video>
<script>
const v=document.getElementById("v");
v.volume={vol:.4}; v.muted={muted_js}; v.playbackRate={spd:.4};
function tryPlay(){{const p=v.play(); if(p&&p.catch)p.catch(()=>{{v.muted=true;v.play().catch(()=>{{}});}});}}
v.addEventListener("canplay",tryPlay,{{once:true}}); tryPlay();
window.__frameSetPaused=p=>{{if(p)v.pause();else tryPlay();}};
window.__frameSetMuted=m=>{{v.muted=Boolean(m);}};
window.__frameSetVolume=val=>{{v.volume=Math.max(0,Math.min(1,val));}};
window.__frameSetSpeed=s=>{{v.playbackRate=Math.max(0.25,Math.min(2,s));}};
window.__frameSetFit=f=>{{v.style.objectFit=f;}};
</script></body></html>"#
            );
            let port =
                start_loopback_media_server(entry_path, html_body, Arc::clone(&server_stop))?;
            let url = format!("http://127.0.0.1:{port}/index.html");
            let wv = WebViewBuilder::new()
                .with_background_color((0, 0, 0, 255))
                .with_autoplay(true)
                .with_url(&url)
                .build_gtk(&vbox)
                .map_err(|e| format!("failed to build media wallpaper view: {e}"))?;
            WallpaperBackend::Web(wv)
        };
        win.show_all();
        gtk_win = Some(win);
        b
    };

    // Ask companion GNOME Shell extension to embed behind desktop icons once Wayland maps the surface.
    for delay_ms in [150u64, 450, 900, 1600, 3000] {
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(delay_ms), || {
            let _ = Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "io.github.frame_rust.GnomeBridge",
                    "--object-path",
                    "/io/github/frame_rust/GnomeBridge",
                    "--method",
                    "io.github.frame_rust.GnomeBridge.SetWallpaperWindow",
                    "frame-rust-wallpaper",
                ])
                .spawn();
        });
    }

    Ok(ActiveWallpaperWindow {
        window: gtk_win,
        backend,
        server_stop,
        path: wp_dir.to_string_lossy().to_string(),
        title: if proj.title.trim().is_empty() {
            "Wallpaper".to_string()
        } else {
            proj.title
        },
        wp_type: if is_html {
            "Web".to_string()
        } else if is_image {
            "Image".to_string()
        } else {
            "Video".to_string()
        },
        paused: false,
    })
}

fn gnome_bg_backup_path() -> PathBuf {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    cache.join("frame-rust").join("gnome-prev-bg.json")
}

fn read_gsetting(schema: &str, key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if val.is_empty() { None } else { Some(val) }
}

/// Syncs GNOME's native desktop background (`picture-uri` / `picture-uri-dark`) to a
/// full-resolution poster frame of the active wallpaper so Activities Overview and
/// App Drawer workspace thumbnails reflect the selected wallpaper instead of a stale image.
fn sync_gnome_desktop_background(wp_dir: &Path, entry_path: &Path, preview_rel: Option<&str>) {
    let backup_path = gnome_bg_backup_path();
    let Some(cache_dir) = backup_path.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(cache_dir);

    if !backup_path.exists()
        && let (Some(uri), Some(uri_dark)) = (
            read_gsetting("org.gnome.desktop.background", "picture-uri"),
            read_gsetting("org.gnome.desktop.background", "picture-uri-dark"),
        )
    {
        let saved = json!({
            "picture_uri": uri,
            "picture_uri_dark": uri_dark,
        });
        let _ = std::fs::write(&backup_path, saved.to_string());
    }

    // Alternate A/B filename so GNOME Shell always detects a URI change and reloads cleanly.
    let a_path = cache_dir.join("gnome-poster-a.jpg");
    let b_path = cache_dir.join("gnome-poster-b.jpg");
    let current = read_gsetting("org.gnome.desktop.background", "picture-uri").unwrap_or_default();
    let target = if current.contains("gnome-poster-a.jpg") {
        b_path
    } else {
        a_path
    };

    let mut ready = false;
    if is_image_ext(entry_path) && entry_path.is_file() {
        if Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-i"])
            .arg(entry_path)
            .args(["-vframes", "1", "-q:v", "2"])
            .arg(&target)
            .status()
            .is_ok_and(|s| s.success())
            && target.is_file()
        {
            ready = true;
        }
    } else if !matches!(
        entry_path.extension().and_then(|e| e.to_str()),
        Some("html" | "htm")
    ) && entry_path.is_file()
        && Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-ss", "0.5", "-i"])
            .arg(entry_path)
            .args(["-vframes", "1", "-q:v", "2"])
            .arg(&target)
            .status()
            .is_ok_and(|s| s.success())
        && target.is_file()
    {
        ready = true;
    }

    if !ready && let Some(prev) = preview_rel {
        let candidate = wp_dir.join(prev);
        if candidate.is_file() && std::fs::copy(&candidate, &target).is_ok() {
            ready = true;
        }
    }
    if !ready {
        for name in ["preview.jpg", "preview.png"] {
            let candidate = wp_dir.join(name);
            if candidate.is_file() && std::fs::copy(&candidate, &target).is_ok() {
                ready = true;
                break;
            }
        }
    }

    if ready {
        let uri = format!("file://{}", target.to_string_lossy());
        let _ = Command::new("gsettings")
            .args(["set", "org.gnome.desktop.background", "picture-uri", &uri])
            .status();
        let _ = Command::new("gsettings")
            .args([
                "set",
                "org.gnome.desktop.background",
                "picture-uri-dark",
                &uri,
            ])
            .status();
    }
}

fn restore_gnome_desktop_background() {
    let backup_path = gnome_bg_backup_path();
    let Ok(raw) = std::fs::read_to_string(&backup_path) else {
        return;
    };
    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
        if let Some(uri) = val.get("picture_uri").and_then(Value::as_str) {
            let clean = uri.trim_matches('\'');
            let _ = Command::new("gsettings")
                .args(["set", "org.gnome.desktop.background", "picture-uri", clean])
                .status();
        }
        if let Some(uri_dark) = val.get("picture_uri_dark").and_then(Value::as_str) {
            let clean = uri_dark.trim_matches('\'');
            let _ = Command::new("gsettings")
                .args([
                    "set",
                    "org.gnome.desktop.background",
                    "picture-uri-dark",
                    clean,
                ])
                .status();
        }
    }
    let _ = std::fs::remove_file(&backup_path);
}

fn guess_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    }
}

#[allow(dead_code)]
fn serve_media_with_ranges(
    media_path: &Path,
    player_html: &str,
    uri_path: &str,
    range_header: Option<&str>,
) -> Response<Cow<'static, [u8]>> {
    use std::io::{Read, Seek, SeekFrom};
    let path = uri_path.trim_start_matches('/');
    if path.is_empty() || path == "index.html" {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-store")
            .body(Cow::Owned(player_html.as_bytes().to_vec()))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())));
    }
    if path != "media" {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Cow::Borrowed(b"Not found".as_slice()))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())));
    }
    let Ok(mut file) = std::fs::File::open(media_path) else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Cow::Borrowed(b"Missing media".as_slice()))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())));
    };
    let total = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mime = guess_mime(media_path);
    if let Some(rh) = range_header
        && let Some(spec) = rh.strip_prefix("bytes=")
        && let Some((s_str, e_str)) = spec.split_once('-')
        && let Ok(start) = s_str.trim().parse::<u64>()
        && start < total
    {
        let max_chunk = 4 * 1024 * 1024u64;
        let requested_end = e_str.trim().parse::<u64>().unwrap_or(start + max_chunk - 1);
        let end = requested_end.min(start + max_chunk - 1).min(total - 1);
        let len = (end - start + 1) as usize;
        let mut buf = vec![0u8; len];
        let _ = file.seek(SeekFrom::Start(start));
        let n = file.read(&mut buf).unwrap_or(0);
        buf.truncate(n);
        let actual_end = start + n.saturating_sub(1) as u64;
        return Response::builder()
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_TYPE, mime)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(
                header::CONTENT_RANGE,
                format!("bytes {start}-{actual_end}/{total}"),
            )
            .header(header::CONTENT_LENGTH, n.to_string())
            .body(Cow::Owned(buf))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())));
    }
    let cap = total.min(8 * 1024 * 1024) as usize;
    let mut buf = vec![0u8; cap];
    let n = file.read(&mut buf).unwrap_or(0);
    buf.truncate(n);
    Response::builder()
        .status(if (n as u64) < total {
            StatusCode::PARTIAL_CONTENT
        } else {
            StatusCode::OK
        })
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, n.to_string())
        .body(Cow::Owned(buf))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"".as_slice())))
}

/// Linux desktop manager application controller.
pub struct UiApp {
    config: UiAppConfig,
    settings: AppSettings,
    config_path: PathBuf,
    warnings: Vec<String>,
}

impl UiApp {
    /// Initializes settings, runs non-fatal runtime library & desktop session checks,
    /// and prepares the Unix socket IPC endpoint.
    pub fn new(config: UiAppConfig) -> Result<Self, String> {
        let config_path = config
            .config_path
            .clone()
            .unwrap_or_else(AppSettings::default_path);
        let settings = AppSettings::load_or_default(&config_path)?;

        let session = detect_linux_session();
        let mut warnings = session.notices;
        warnings.extend(check_runtime_libraries());

        tracing::info!(
            mode = ?session.mode,
            wayland = session.is_wayland,
            x11 = session.is_x11,
            desktop = %session.desktop,
            ipc_socket = %ipc_socket_path().display(),
            "initialized Linux frame-ui session"
        );
        for w in &warnings {
            tracing::warn!("{w}");
        }

        Ok(Self {
            config,
            settings,
            config_path,
            warnings,
        })
    }

    /// Launches the live GTK3 + WebKitGTK `frame-ui` desktop manager with background tray
    /// persistence and on-demand manager window creation/destruction.
    pub fn run(&mut self) -> Result<(), String> {
        let session = detect_linux_session();
        if !session.is_wayland && !session.is_x11 {
            return Err(
                "No graphical session detected (WAYLAND_DISPLAY and DISPLAY are unset). Start frame-ui inside a Wayland or X11 desktop session."
                    .to_string(),
            );
        }

        let sock_path = ipc_socket_path();
        if let Ok(mut stream) = UnixStream::connect(&sock_path) {
            if !self.config.start_minimized {
                let _ = stream.write_all(b"OPEN\n");
            }
            tracing::info!("frame-ui already running; signaled existing instance");
            return Ok(());
        }
        let _ = std::fs::remove_file(&sock_path);

        gtk::init().map_err(|e| format!("failed to initialize GTK3: {e}"))?;
        gtk::glib::set_prgname(Some("wallpaper-rust"));
        gtk::glib::set_application_name("Wallpaper Rust");

        if let Some(gtk_settings) = gtk::Settings::default() {
            gtk_settings.set_gtk_application_prefer_dark_theme(true);
        }

        let initial_active = if self.config.auto_resume {
            let saved_dir = self
                .settings
                .assignment_for_monitor("default")
                .or_else(|| self.settings.monitors.values().next())
                .map(|a| a.wallpaper_path.clone());
            if let Some(dir) = saved_dir.filter(|d| d.exists()) {
                let muted = self.settings.muted;
                let vol = (self.settings.master_volume as f64) / 100.0;
                match spawn_live_wallpaper_window(&dir, muted, vol, 1.0, "cover") {
                    Ok(active) => Some(active),
                    Err(err) => {
                        tracing::warn!(error = %err, "failed to restore last wallpaper");
                        None
                    }
                }
            } else {
                None
            }
        } else {
            None
        };

        #[allow(clippy::arc_with_non_send_sync)]
        let shared = Arc::new(Mutex::new(SharedState {
            settings: self.settings.clone(),
            config_path: self.config_path.clone(),
            warnings: self.warnings.clone(),
            active: initial_active,
        }));

        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let (bg_tx, bg_rx) = std::sync::mpsc::channel::<BgEvent>();
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<BackgroundCmd>();
        let ui_stream: Arc<Mutex<Option<UnixStream>>> = Arc::new(Mutex::new(None));

        // Listen on `$XDG_RUNTIME_DIR/frame-rust.sock` so re-launching `frame-ui` wakes the UI
        // and `--manager-ui` child processes can stream commands cleanly without WebKit in daemon.
        if let Ok(listener) = UnixListener::bind(&sock_path) {
            let cmd_tx_sock = cmd_tx.clone();
            let ipc_tx_sock = tx.clone();
            let ui_stream_sock = Arc::clone(&ui_stream);
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut reader = BufReader::new(match stream.try_clone() {
                        Ok(s) => s,
                        Err(_) => continue,
                    });
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() {
                        match line.trim() {
                            "OPEN" => {
                                let _ = cmd_tx_sock.send(BackgroundCmd::OpenUi);
                            }
                            "QUIT" => {
                                let _ = cmd_tx_sock.send(BackgroundCmd::Quit);
                            }
                            "ATTACH_UI" => {
                                if let Ok(mut guard) = ui_stream_sock.lock() {
                                    *guard = Some(stream);
                                }
                                let ipc_tx_loop = ipc_tx_sock.clone();
                                let ui_clear = Arc::clone(&ui_stream_sock);
                                std::thread::spawn(move || {
                                    let mut msg = String::new();
                                    while reader.read_line(&mut msg).unwrap_or(0) > 0 {
                                        let trimmed = msg.trim();
                                        if !trimmed.is_empty() {
                                            let _ = ipc_tx_loop.send(trimmed.to_string());
                                        }
                                        msg.clear();
                                    }
                                    if let Ok(mut guard) = ui_clear.lock() {
                                        *guard = None;
                                    }
                                });
                            }
                            _ => {}
                        }
                    }
                }
            });
        }

        // System tray icon (AppIndicator3) so the user can reopen, pause, mute, or exit.
        let _tray = LinuxTray::create(cmd_tx.clone());

        let mode_label = format!("Linux • {:?}", session.mode);
        if !self.config.start_minimized {
            spawn_manager_ui_child(&mode_label);
        }

        let shared_loop = Arc::clone(&shared);
        let ui_loop = Arc::clone(&ui_stream);
        let sock_cleanup = sock_path.clone();

        gtk::glib::timeout_add_local(std::time::Duration::from_millis(32), move || {
            // Handle tray / Unix-socket commands.
            while let Ok(bcmd) = cmd_rx.try_recv() {
                match bcmd {
                    BackgroundCmd::OpenUi => {
                        let already_open = ui_loop.lock().ok().is_some_and(|g| g.is_some());
                        if already_open {
                            send_to_ui(&ui_loop, "PRESENT");
                        } else {
                            spawn_manager_ui_child(&mode_label);
                        }
                    }
                    BackgroundCmd::TogglePause => {
                        if let Ok(mut st) = shared_loop.lock() {
                            if let Some(ref mut active) = st.active {
                                active.paused = !active.paused;
                                active.backend.set_paused(active.paused);
                            }
                            push_state(&ui_loop, &st, None);
                        }
                    }
                    BackgroundCmd::ToggleMute => {
                        if let Ok(mut st) = shared_loop.lock() {
                            st.settings.muted = !st.settings.muted;
                            let muted = st.settings.muted;
                            if let Some(ref active) = st.active {
                                active.backend.set_muted(muted);
                            }
                            let _ = st.settings.save(&st.config_path);
                            push_state(&ui_loop, &st, None);
                        }
                    }
                    BackgroundCmd::StopWallpaper => {
                        if let Ok(mut st) = shared_loop.lock() {
                            st.active = None;
                            st.settings.monitors.clear();
                            let _ = st.settings.save(&st.config_path);
                            std::thread::spawn(restore_gnome_desktop_background);
                            push_state(&ui_loop, &st, Some(("info", "Wallpaper stopped")));
                        }
                    }
                    BackgroundCmd::Quit => {
                        if let Ok(mut st) = shared_loop.lock() {
                            st.active = None;
                        }
                        restore_gnome_desktop_background();
                        send_to_ui(&ui_loop, "QUIT");
                        let _ = std::fs::remove_file(&sock_cleanup);
                        gtk::main_quit();
                        return gtk::glib::ControlFlow::Break;
                    }
                }
            }

            // Drain async Discover / Workshop / Download results.
            while let Ok(ev) = bg_rx.try_recv() {
                match ev {
                    BgEvent::Workshop(res) => {
                        if let Ok(s) = serde_json::to_string(&res) {
                            let js = format!(
                                "window.__frameReceiveWorkshop && window.__frameReceiveWorkshop({s});"
                            );
                            send_to_ui(&ui_loop, &format!("EVAL:{js}"));
                        }
                    }
                    BgEvent::External(res) => {
                        if let Ok(s) = serde_json::to_string(&res) {
                            let js = format!(
                                "window.__frameReceiveExternal && window.__frameReceiveExternal({s});"
                            );
                            send_to_ui(&ui_loop, &format!("EVAL:{js}"));
                        }
                    }
                    BgEvent::ExternalProgress(prog) => {
                        if let Ok(s) = serde_json::to_string(&prog) {
                            let js = format!(
                                "window.__frameExternalDownloadProgress && window.__frameExternalDownloadProgress({s});"
                            );
                            send_to_ui(&ui_loop, &format!("EVAL:{js}"));
                        }
                    }
                    BgEvent::ExternalDownloaded {
                        id,
                        ok,
                        mut msg,
                        apply,
                        dir,
                    } => {
                        let id_json = serde_json::to_string(&id).unwrap_or_else(|_| "\"\"".into());
                        let done_js = format!(
                            "window.__frameExternalDownloadDone && window.__frameExternalDownloadDone({id_json}, {ok});"
                        );
                        send_to_ui(&ui_loop, &format!("EVAL:{done_js}"));
                        let mut final_ok = ok;
                        if let Ok(mut st) = shared_loop.lock() {
                            if ok
                                && apply
                                && let Some(wp_dir) = dir
                            {
                                let muted = st.settings.muted;
                                let vol = (st.settings.master_volume as f64) / 100.0;
                                match spawn_live_wallpaper_window(&wp_dir, muted, vol, 1.0, "cover")
                                {
                                    Ok(active) => {
                                        let title = active.title.clone();
                                        st.settings.set_monitor_wallpaper("default", wp_dir);
                                        let _ = st.settings.save(&st.config_path);
                                        st.active = Some(active);
                                        send_to_ui(&ui_loop, "PRESENT");
                                        msg = format!("Downloaded & applied \"{title}\"");
                                    }
                                    Err(err) => {
                                        final_ok = false;
                                        msg = err;
                                    }
                                }
                            }
                            push_state(
                                &ui_loop,
                                &st,
                                Some((if final_ok { "ok" } else { "error" }, &msg)),
                            );
                        }
                    }
                }
            }

            // Drain incoming JS IPC requests from `--manager-ui`.
            while let Ok(raw) = rx.try_recv() {
                let Ok(val) = serde_json::from_str::<Value>(&raw) else {
                    continue;
                };
                let cmd = val.get("cmd").and_then(Value::as_str).unwrap_or("");
                match cmd {
                    "bootstrap" => {
                        if let Ok(st) = shared_loop.lock() {
                            let toast_msg = st.warnings.first().cloned();
                            push_state(&ui_loop, &st, toast_msg.as_deref().map(|m| ("info", m)));
                        }
                    }
                    "refreshLibrary" => {
                        if let Ok(st) = shared_loop.lock() {
                            push_state(&ui_loop, &st, Some(("info", "Library refreshed")));
                        }
                    }
                    "importLocalFilePath" => {
                        if let Some(p) = val.get("path").and_then(Value::as_str) {
                            let res = linux_sources::import_local_wallpaper_file(Path::new(p));
                            if let Ok(st) = shared_loop.lock() {
                                match res {
                                    Ok((_dir, title)) => {
                                        push_state(
                                            &ui_loop,
                                            &st,
                                            Some(("ok", &format!("Imported \"{title}\""))),
                                        );
                                    }
                                    Err(err) => {
                                        push_state(&ui_loop, &st, Some(("error", &err)));
                                    }
                                }
                            }
                        }
                    }
                    "linkFolderPath" => {
                        let target = val
                            .get("target")
                            .and_then(Value::as_str)
                            .unwrap_or("extraDir");
                        if let Some(p) = val.get("path").and_then(Value::as_str)
                            && let Ok(mut st) = shared_loop.lock()
                        {
                            let dir = PathBuf::from(p);
                            if target == "weAssets" {
                                st.settings.we_assets_override = Some(dir.clone());
                            } else if !st.settings.extra_library_dirs.contains(&dir) {
                                st.settings.extra_library_dirs.push(dir.clone());
                            }
                            let _ = st.settings.save(&st.config_path);
                            push_state(
                                &ui_loop,
                                &st,
                                Some(("ok", &format!("Linked folder {}", dir.display()))),
                            );
                        }
                    }
                    "installCatalogItem" => {
                        let id = val.get("id").and_then(Value::as_str).unwrap_or("");
                        let res = catalog::install_catalog_wallpaper(id);
                        if let Ok(st) = shared_loop.lock() {
                            match res {
                                Ok((_dir, title)) => {
                                    push_state(
                                        &ui_loop,
                                        &st,
                                        Some((
                                            "ok",
                                            &format!("Installed \"{title}\" from Free Catalog"),
                                        )),
                                    );
                                }
                                Err(err) => push_state(&ui_loop, &st, Some(("error", &err))),
                            }
                        }
                    }
                    "fetchExternalSource" => {
                        let query = val.get("query").cloned().unwrap_or_else(|| json!({}));
                        let tx_bg = bg_tx.clone();
                        std::thread::spawn(move || {
                            let res = linux_sources::fetch_external_source_linux(&query);
                            let _ = tx_bg.send(BgEvent::External(res));
                        });
                    }
                    "downloadExternalWallpaper" => {
                        let item = val.get("item").cloned().unwrap_or_else(|| json!({}));
                        let apply = val.get("apply").and_then(Value::as_bool).unwrap_or(false);
                        let id = item
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let tx_bg = bg_tx.clone();
                        std::thread::spawn(move || {
                            let id_prog = id.clone();
                            let tx_prog = tx_bg.clone();
                            let mut last_emit = std::time::Instant::now()
                                .checked_sub(std::time::Duration::from_secs(1))
                                .unwrap_or_else(std::time::Instant::now);
                            let mut last_stage = String::new();
                            let (ok, msg, dir) =
                                match linux_sources::download_external_wallpaper_linux_with_progress(
                                    &item,
                                    |stage, downloaded, total, message| {
                                        let now = std::time::Instant::now();
                                        if stage != last_stage
                                            || now.duration_since(last_emit).as_millis() >= 200
                                        {
                                            last_emit = now;
                                            last_stage = stage.to_string();
                                            let pct = downloaded
                                                .saturating_mul(100)
                                                .checked_div(total)
                                                .unwrap_or(0)
                                                .min(100);
                                            let _ =
                                                tx_prog.send(BgEvent::ExternalProgress(json!({
                                                    "id": id_prog,
                                                    "stage": stage,
                                                    "percent": pct,
                                                    "downloadedBytes": downloaded,
                                                    "totalBytes": total,
                                                    "message": message,
                                                })));
                                        }
                                    },
                                ) {
                                    Ok((d, title)) => {
                                        (true, format!("Downloaded \"{title}\""), Some(d))
                                    }
                                    Err(err) => (false, err, None),
                                };
                            let _ = tx_bg.send(BgEvent::ExternalDownloaded {
                                id,
                                ok,
                                msg,
                                apply,
                                dir,
                            });
                        });
                    }
                    "fetchWorkshop" => {
                        let query = val.get("query").cloned().unwrap_or_else(|| json!({}));
                        let tx_bg = bg_tx.clone();
                        std::thread::spawn(move || {
                            let res = linux_sources::fetch_workshop_linux(&query);
                            let _ = tx_bg.send(BgEvent::Workshop(res));
                        });
                    }
                    "openSteamWorkshop" | "openSteamWorkshopBrowser" => {
                        if let Some(id) = val.get("id").and_then(Value::as_str) {
                            let url = if cmd == "openSteamWorkshop" {
                                format!("steam://url/CommunityFilePage/{id}")
                            } else {
                                format!(
                                    "https://steamcommunity.com/sharedfiles/filedetails/?id={id}"
                                )
                            };
                            open_with_system(&url);
                        }
                    }
                    "openExternalUrl" => {
                        if let Some(url) = val.get("url").and_then(Value::as_str) {
                            open_with_system(url);
                        }
                    }
                    "openFolder" => {
                        if let Some(p) = val.get("path").and_then(Value::as_str) {
                            let path = Path::new(p);
                            let target = if path.is_file() {
                                path.parent().unwrap_or(path)
                            } else {
                                path
                            };
                            open_with_system(&target.to_string_lossy());
                        }
                    }
                    "openLogsFolder" => {
                        let dir = crate::logs_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        open_with_system(&dir.to_string_lossy());
                    }
                    "toggleFavorite" => {
                        if let Some(p) = val.get("path").and_then(Value::as_str)
                            && let Ok(mut st) = shared_loop.lock()
                        {
                            let key = frame_scene::normalize_wallpaper_key(Path::new(p));
                            if let Some(idx) = st.settings.favorites.iter().position(|f| f == &key)
                            {
                                st.settings.favorites.remove(idx);
                            } else {
                                st.settings.favorites.push(key);
                            }
                            let _ = st.settings.save(&st.config_path);
                            push_state(&ui_loop, &st, None);
                        }
                    }
                    "deleteDownloadedWallpaper" => {
                        if let Some(p) = val.get("path").and_then(Value::as_str)
                            && let Ok(st) = shared_loop.lock()
                        {
                            let path = Path::new(p);
                            if (p.contains("/frame-rust/downloads/")
                                || p.contains("/frame-rust/catalog/"))
                                && path.is_dir()
                            {
                                let _ = std::fs::remove_dir_all(path);
                                push_state(&ui_loop, &st, Some(("ok", "Deleted wallpaper")));
                            }
                        }
                    }
                    "dismissWorkshopNotice" => {
                        if let Ok(mut st) = shared_loop.lock() {
                            st.settings.workshop_notice_dismissed = true;
                            let _ = st.settings.save(&st.config_path);
                            push_state(&ui_loop, &st, None);
                        }
                    }
                    "completeOnboarding" => {
                        if let Ok(mut st) = shared_loop.lock() {
                            if let Some(p) = val.get("quality_preset").and_then(Value::as_str) {
                                st.settings.quality_preset = p.to_string();
                            }
                            if let Some(f) = val.get("target_fps").and_then(Value::as_u64) {
                                st.settings.target_fps = f as u32;
                            }
                            if let Some(v) = val.get("pause_on_fullscreen").and_then(Value::as_bool)
                            {
                                st.settings.pause_on_fullscreen = v;
                            }
                            if let Some(v) = val.get("pause_on_maximized").and_then(Value::as_bool)
                            {
                                st.settings.pause_on_maximized = v;
                            }
                            if let Some(v) =
                                val.get("pause_on_battery_saver").and_then(Value::as_bool)
                            {
                                st.settings.pause_on_battery_saver = v;
                            }
                            if let Some(v) = val.get("close_to_tray").and_then(Value::as_bool) {
                                st.settings.close_to_tray = v;
                            }
                            if let Some(sw) = val.get("start_with_windows").and_then(Value::as_bool)
                            {
                                let exe = std::env::current_exe()
                                    .unwrap_or_else(|_| PathBuf::from("frame-ui"));
                                let _ = set_autostart_enabled(sw, &exe);
                                st.settings.start_with_windows = sw;
                            }
                            st.settings.onboarding_completed = true;
                            st.settings.sanitize();
                            let _ = st.settings.save(&st.config_path);
                            push_state(&ui_loop, &st, None);
                        }
                    }
                    "toggleMute" => {
                        if let Ok(mut st) = shared_loop.lock() {
                            st.settings.muted = !st.settings.muted;
                            let muted = st.settings.muted;
                            if let Some(ref active) = st.active {
                                active.backend.set_muted(muted);
                            }
                            let _ = st.settings.save(&st.config_path);
                            push_state(&ui_loop, &st, None);
                        }
                    }
                    "togglePause" => {
                        if let Ok(mut st) = shared_loop.lock() {
                            if let Some(ref mut active) = st.active {
                                active.paused = !active.paused;
                                active.backend.set_paused(active.paused);
                            }
                            push_state(&ui_loop, &st, None);
                        }
                    }
                    "saveSettings" => {
                        if let Some(patch) = val.get("settings")
                            && let Ok(mut st) = shared_loop.lock()
                            && let Ok(mut parsed) =
                                serde_json::from_value::<AppSettings>(patch.clone())
                        {
                            parsed.sanitize();
                            let exe = std::env::current_exe()
                                .unwrap_or_else(|_| PathBuf::from("frame-ui"));
                            let _ = set_autostart_enabled(parsed.start_with_windows, &exe);
                            let _ = parsed.save(&st.config_path);
                            st.settings = parsed;
                            push_state(&ui_loop, &st, Some(("ok", "Settings saved")));
                        }
                    }
                    "applyWallpaper" => {
                        let req_path = val
                            .get("path")
                            .or_else(|| val.get("wallpaperPath"))
                            .and_then(Value::as_str)
                            .map(PathBuf::from);
                        if let Ok(mut st) = shared_loop.lock() {
                            if let Some(dir) = req_path {
                                let muted = st.settings.muted;
                                let vol = (st.settings.master_volume as f64) / 100.0;
                                match spawn_live_wallpaper_window(&dir, muted, vol, 1.0, "cover") {
                                    Ok(active) => {
                                        let title = active.title.clone();
                                        st.settings.set_monitor_wallpaper("default", dir);
                                        let _ = st.settings.save(&st.config_path);
                                        st.active = Some(active);
                                        send_to_ui(&ui_loop, "PRESENT");
                                        push_state(
                                            &ui_loop,
                                            &st,
                                            Some(("ok", &format!("Applied \"{title}\""))),
                                        );
                                    }
                                    Err(err) => {
                                        push_state(&ui_loop, &st, Some(("error", &err)));
                                    }
                                }
                            } else {
                                push_state(
                                    &ui_loop,
                                    &st,
                                    Some(("error", "No wallpaper path selected")),
                                );
                            }
                        }
                    }
                    "stopWallpaper" => {
                        if let Ok(mut st) = shared_loop.lock() {
                            st.active = None;
                            st.settings.monitors.clear();
                            let _ = st.settings.save(&st.config_path);
                            std::thread::spawn(restore_gnome_desktop_background);
                            push_state(&ui_loop, &st, Some(("info", "Wallpaper stopped")));
                        }
                    }
                    _ => {}
                }
            }
            gtk::glib::ControlFlow::Continue
        });

        let _ = &self.config.tools_exe;
        gtk::main();
        let _ = std::fs::remove_file(&sock_path);
        Ok(())
    }
}

enum BackgroundCmd {
    OpenUi,
    TogglePause,
    ToggleMute,
    StopWallpaper,
    Quit,
}

/// Runs the short-lived WebKitGTK manager UI child process (`frame-ui --manager-ui`).
/// Exiting on window close frees 100% of WebKit/JSC memory while the daemon stays lean.
pub fn run_manager_ui_process(subtitle: &str) -> Result<(), String> {
    let sock_path = ipc_socket_path();
    let mut stream = UnixStream::connect(&sock_path)
        .map_err(|e| format!("failed to connect to daemon socket: {e}"))?;
    stream
        .write_all(b"ATTACH_UI\n")
        .map_err(|e| format!("failed to attach UI stream: {e}"))?;

    gtk::init().map_err(|e| format!("failed to initialize GTK3: {e}"))?;
    gtk::glib::set_prgname(Some("wallpaper-rust"));
    gtk::glib::set_application_name("Wallpaper Rust");
    if let Some(gtk_settings) = gtk::Settings::default() {
        gtk_settings.set_gtk_application_prefer_dark_theme(true);
    }

    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Wallpaper Rust");
    window.set_default_size(1240, 800);
    window.set_position(gtk::WindowPosition::Center);

    let header = gtk::HeaderBar::new();
    header.set_title(Some("Wallpaper Rust"));
    header.set_subtitle(Some(subtitle));
    header.set_show_close_button(true);
    window.set_titlebar(Some(&header));

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
    window.add(&vbox);

    let (ipc_tx, ipc_rx) = std::sync::mpsc::channel::<String>();
    let webview = WebViewBuilder::new()
        .with_devtools(cfg!(debug_assertions))
        .with_background_color((18, 19, 22, 255))
        .with_custom_protocol("frameui".to_string(), |_wv_id, req| {
            serve_protocol(req.uri().path(), req.uri().query())
        })
        .with_ipc_handler(move |req| {
            let _ = ipc_tx.send(req.body().to_string());
        })
        .with_url(format!("{LINUX_ORIGIN}index.html"))
        .build_gtk(&vbox)
        .map_err(|e| format!("failed to create WebKitGTK view: {e}"))?;

    let (ev_tx, ev_rx) = std::sync::mpsc::channel::<String>();
    let reader_stream = stream
        .try_clone()
        .map_err(|e| format!("failed to clone daemon stream: {e}"))?;
    std::thread::spawn(move || {
        let mut reader = BufReader::new(reader_stream);
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            let _ = ev_tx.send(line.trim_end_matches(['\r', '\n']).to_string());
            line.clear();
        }
    });

    window.connect_delete_event(move |_, _| {
        gtk::main_quit();
        gtk::glib::Propagation::Proceed
    });

    window.show_all();

    let mut out_stream = stream;
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(24), move || {
        while let Ok(raw) = ipc_rx.try_recv() {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                let cmd = val.get("cmd").and_then(Value::as_str).unwrap_or("");
                match cmd {
                    "importWallpaperFile" => {
                        if let Some(p) = pick_wallpaper_file(&window) {
                            let fwd = json!({
                                "cmd": "importLocalFilePath",
                                "path": p.to_string_lossy(),
                            });
                            let _ = out_stream.write_all(fwd.to_string().as_bytes());
                            let _ = out_stream.write_all(b"\n");
                        }
                        continue;
                    }
                    "importWallpaperFolder" | "browseFolder" => {
                        let target = val
                            .get("target")
                            .and_then(Value::as_str)
                            .unwrap_or("extraDir");
                        let title = if target == "weAssets" {
                            "Select Wallpaper Engine assets folder"
                        } else {
                            "Select Wallpaper Library Folder"
                        };
                        if let Some(dir) = pick_folder(&window, title) {
                            let fwd = json!({
                                "cmd": "linkFolderPath",
                                "target": target,
                                "path": dir.to_string_lossy(),
                            });
                            let _ = out_stream.write_all(fwd.to_string().as_bytes());
                            let _ = out_stream.write_all(b"\n");
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            let _ = out_stream.write_all(raw.as_bytes());
            let _ = out_stream.write_all(b"\n");
        }

        while let Ok(msg) = ev_rx.try_recv() {
            if msg == "PRESENT" {
                window.present();
            } else if msg == "QUIT" {
                gtk::main_quit();
                return gtk::glib::ControlFlow::Break;
            } else if let Some(js) = msg.strip_prefix("EVAL:") {
                let _ = webview.evaluate_script(js);
            }
        }
        gtk::glib::ControlFlow::Continue
    });

    gtk::main();
    Ok(())
}

struct LinuxTray {
    _lib: libloading::Library,
    _menu: gtk::Menu,
}

impl LinuxTray {
    fn create(cmd_tx: std::sync::mpsc::Sender<BackgroundCmd>) -> Option<Self> {
        use gtk::glib::translate::ToGlibPtr;
        use std::ffi::{CString, c_char, c_int, c_void};

        // SAFETY: Dynamically loading `libayatana-appindicator3.so.1` (or `libappindicator3.so.1`).
        let lib = unsafe {
            libloading::Library::new("libayatana-appindicator3.so.1")
                .or_else(|_| libloading::Library::new("libappindicator3.so.1"))
        }
        .ok()?;

        type FnNew = unsafe extern "C" fn(*const c_char, *const c_char, c_int) -> *mut c_void;
        type FnSetStatus = unsafe extern "C" fn(*mut c_void, c_int);
        type FnSetMenu = unsafe extern "C" fn(*mut c_void, *mut c_void);

        // SAFETY: Resolving standard AppIndicator3 C API symbols.
        let (fn_new, fn_set_status, fn_set_menu) = unsafe {
            let fn_new: FnNew = *lib.get::<FnNew>(b"app_indicator_new\0").ok()?;
            let fn_set_status: FnSetStatus =
                *lib.get::<FnSetStatus>(b"app_indicator_set_status\0").ok()?;
            let fn_set_menu: FnSetMenu = *lib.get::<FnSetMenu>(b"app_indicator_set_menu\0").ok()?;
            (fn_new, fn_set_status, fn_set_menu)
        };

        let menu = gtk::Menu::new();
        let item_open = gtk::MenuItem::with_label("Open Wallpaper Rust");
        let item_pause = gtk::MenuItem::with_label("Pause / Resume");
        let item_mute = gtk::MenuItem::with_label("Mute / Unmute");
        let item_stop = gtk::MenuItem::with_label("Stop Wallpaper");
        let item_quit = gtk::MenuItem::with_label("Exit");

        let tx1 = cmd_tx.clone();
        item_open.connect_activate(move |_| {
            let _ = tx1.send(BackgroundCmd::OpenUi);
        });
        let tx2 = cmd_tx.clone();
        item_pause.connect_activate(move |_| {
            let _ = tx2.send(BackgroundCmd::TogglePause);
        });
        let tx3 = cmd_tx.clone();
        item_mute.connect_activate(move |_| {
            let _ = tx3.send(BackgroundCmd::ToggleMute);
        });
        let tx4 = cmd_tx.clone();
        item_stop.connect_activate(move |_| {
            let _ = tx4.send(BackgroundCmd::StopWallpaper);
        });
        item_quit.connect_activate(move |_| {
            let _ = cmd_tx.send(BackgroundCmd::Quit);
        });

        menu.append(&item_open);
        menu.append(&gtk::SeparatorMenuItem::new());
        menu.append(&item_pause);
        menu.append(&item_mute);
        menu.append(&item_stop);
        menu.append(&gtk::SeparatorMenuItem::new());
        menu.append(&item_quit);
        menu.show_all();

        let id_c = CString::new("frame-rust").ok()?;
        let icon_name =
            if std::path::Path::new("/usr/share/icons/hicolor/256x256/apps/frame-rust.png")
                .is_file()
            {
                "frame-rust"
            } else {
                "applications-graphics"
            };
        let icon_c = CString::new(icon_name).ok()?;
        // SAFETY: Valid NUL-terminated C strings and live `gtk::Menu` pointer.
        unsafe {
            let indicator = fn_new(
                id_c.as_ptr(),
                icon_c.as_ptr(),
                0, /* ApplicationStatus */
            );
            if indicator.is_null() {
                return None;
            }
            if let Ok(fn_theme) = lib.get::<unsafe extern "C" fn(*mut c_void, *const c_char)>(
                b"app_indicator_set_icon_theme_path\0",
            ) && let Ok(theme_dir) = CString::new("/usr/share/icons/hicolor/256x256/apps")
                && std::path::Path::new("/usr/share/icons/hicolor/256x256/apps/frame-rust.png")
                    .is_file()
            {
                fn_theme(indicator, theme_dir.as_ptr());
            }
            fn_set_status(indicator, 1 /* Active */);
            let menu_ptr: *mut gtk::ffi::GtkMenu = menu.to_glib_none().0;
            fn_set_menu(indicator, menu_ptr.cast::<c_void>());
        }

        Some(Self {
            _lib: lib,
            _menu: menu,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_frontend_assets_match_original_ui() {
        assert!(UI_INDEX_HTML.contains("Wallpaper Rust"));
        assert!(UI_INDEX_HTML.contains("Installed"));
        assert!(UI_INDEX_HTML.contains("Discover"));
        assert!(UI_INDEX_HTML.contains("Favorites"));
        assert!(!UI_STYLES_CSS.is_empty());
        assert!(!UI_APP_JS.is_empty());
        assert!(!UI_LOGO_PNG.is_empty());
        assert!(!UI_TRAY_PNG.is_empty());
    }

    #[test]
    fn autostart_desktop_path_uses_xdg_convention() {
        let p = autostart_desktop_path();
        assert!(p.ends_with("autostart/frame-rust.desktop"));
    }

    #[test]
    fn protocol_rewrites_localhost_origin_for_webkitgtk() {
        let resp = serve_protocol("/index.html", None);
        assert_eq!(resp.status(), StatusCode::OK);
        let html = std::str::from_utf8(resp.body().as_ref()).expect("utf8 html");
        assert!(html.contains("frameui://localhost/styles.css"));
        assert!(!html.contains("https://frameui.localhost/"));
    }
}
