<p align="center">
  <img src="crates/ui/assets/logo.png" alt="Wallpaper Rust logo" width="96" />
</p>

<h1 align="center">Wallpaper Rust</h1>

<p align="center">
  Lightweight, open-source live wallpaper engine for Linux &amp; Windows in Rust — Wallpaper Engine scenes, Live2D, video, web, and apps.
</p>

<p align="center">
  <a href="https://github.com/shauryavishwakarma-dev/EngineRust/releases/latest"><img src="https://img.shields.io/github/v/release/shauryavishwakarma-dev/EngineRust?color=2ea043&label=release" alt="Latest Release" /></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="License: MIT OR Apache-2.0" /></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%26%20Windows%2010%2F11-0078D4.svg" alt="Platform: Linux & Windows 10/11" />
  <img src="https://img.shields.io/badge/rust-edition%202024-orange.svg" alt="Rust Edition 2024" />
</p>

<p align="center">
  <img src="docs/assets/screenshot-ui.png" alt="Wallpaper Rust desktop wallpaper manager with active live wallpaper" width="900" />
</p>
<p align="center">
  <img src="docs/assets/screenshot-discover.png" alt="Wallpaper Rust Discover tab with MoeWalls and MotionBGs categories" width="900" />
</p>

- Plays **Wallpaper Engine scenes**, **videos**, **web pages**, **Live2D models**behind your desktop icons (including Linux).
- Uses a fraction of the RAM and prefers your integrated GPU so games stay unaffected.
- Automatically pauses when a fullscreen/maximized app is active, on battery, or when the screen is locked.
- Free, open-source, and self-contained — no extra runtimes or manual DLL setup required.

---

## Download & Requirements

### Linux
Download from **[GitHub Releases](https://github.com/shauryavishwakarma-dev/EngineRust/releases/latest)**:
- **Debian / Ubuntu / Pop!\_OS / Mint:** `sudo apt install ./wallpaper-rust_*_amd64.deb`
- **Fedora / RHEL / openSUSE:** `sudo dnf install ./wallpaper-rust-*.x86_64.rpm`
- **Universal (any distro):** `chmod +x wallpaper-rust-*-x86_64.AppImage && ./wallpaper-rust-*-x86_64.AppImage`
- **Autostart:** Installs `/etc/xdg/autostart/frame-rust.desktop` (`frame-ui --minimized`) to restore your last wallpaper on login (toggleable in Settings via `~/.config/autostart/frame-rust.desktop`).

### Windows
1. Download **`WallpaperRust-*-win64.exe`** (or **`WallpaperRust-*-win64-portable.zip`**) from **[GitHub Releases](https://github.com/shauryavishwakarma-dev/EngineRust/releases/latest)**.
2. Run **`WallpaperRust.exe`** (or **`WallpaperRust-*-win64.exe`**) alongside `frame-tools` — hardware-accelerated video (`libmpv-2.dll`, LGPL-2.1) is supported.

| Content Type | Wallpaper Engine / Steam Required? |
| --- | --- |
| **Video, Image, GIF, Web, Live2D (`.model3.json` / `.zip` / `.7z`), App (`.exe`), Free Sources** (Wallhaven, MoeWalls, MotionBGs, NASA, Wikimedia) | **No** — works standalone out of the box |
| **Wallpaper Engine Scene (`.pkg` / `scene.json`) & Steam Workshop** | **Yes** — requires Wallpaper Engine installed on Steam (stock shaders and subscribed items are loaded from your local Steam install at runtime) |

---

## Supported Formats & Features

| Format | Support |
| --- | --- |
| **Scene (2D & 3D)** | `.pkg`, `.tex`, `.mdl` assets; multi-pass effects, particles, skeletal puppet warp, 3D models, `rquickjs` SceneScript, WASAPI stereo audio reactivity, Windows media info (SMTC), and Workshop presets. |
| **Video & Image** | Hardware-decoded `MP4`, `MKV`, `WebM`, `MOV`, `AVI`, `GIF`, `PNG`, `JPG`, `WebP` via bundled `libmpv-2.dll`, with alignment modes and `0.25×–2.0×` playback speed. |
| **Web (HTML/JS)** | Sandboxed WebView2 host with Wallpaper Engine JS API compatibility (properties, audio spectrum, media metadata) and FPS capping. |
| **Live2D** | Native Rust Cubism 3/4/5 (`.model3.json`, or drag-and-drop `.zip`/`.7z`) with clipping masks, physics, breathing, eye blink, idle animations, cursor tracking, and click hit-areas. |
| **Application (`.exe`)** | Embeds Windows apps behind desktop icons and terminates them cleanly on exit via a Win32 Job Object. |

**Desktop App Highlights:**
- Native Windows 11 look (Mica titlebar, system accent color, mixed-DPI support, dark tray menu).
- **Per-Monitor**, **Clone**, and **Span** layouts, custom playlists, and global hotkeys (`Ctrl+Alt+P` Pause, `Ctrl+Alt+M` Mute, `Ctrl+Alt+N` Next).
- **Quality presets** (`Low / Medium / High / Ultra`), **per-app rules** (`Pause / KeepRunning / Mute`), and built-in auto-updates.

---

## Known Limitations

- **Complex Scene shaders & effects:** Compiling all 488 stock shaders to WGSL does not guarantee identical visuals on every Workshop item. Some multi-pass effects, custom GLSL shaders, or blending/lighting edge cases may look different from Wallpaper Engine.
- **3D lighting, shadows & SSAO:** Real-time shadows and SSAO are simplified compared to native Wallpaper Engine and can be toggled off in Quality settings if a 3D scene renders artifacts.
- **Live2D & Web boundaries:** Only Cubism 3/4/5 (`.model3.json` / `.moc3`) models are supported (legacy Cubism 2 `.moc` is not). Web wallpapers rely on documented WE Web APIs inside WebView2.
- **Reporting broken wallpapers:** If a wallpaper renders incorrectly or fails to load, please open an [issue](https://github.com/shauryavishwakarma-dev/EngineRust/issues) with the Workshop ID (or file format) and a screenshot.

---


## Disclaimer

- **Clean-room & no proprietary assets:** All file parsers and shader translation rules are written from scratch in Rust from independent format notes ([`docs/formats/`](docs/formats/)). No GPL code, Wallpaper Engine assets/shaders, or Live2D Cubism SDK binaries are bundled or redistributed.
- **Trademark notice:** `Wallpaper Rust` is an independent open-source project and is **not affiliated with, endorsed by, or associated with** Wallpaper Engine, Steam, Valve Corporation, or Live2D Inc.
