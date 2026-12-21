# Wallpaper Engine Content Types, Disk Layout & Web API Research

This document summarizes how Wallpaper Engine (WE) organizes content on disk, how to locate a user's Steam installation and Workshop content on Windows, the four wallpaper types, the `project.json` schema and user property system, and WE's documented Web Wallpaper JavaScript API.

---

## 1. Steam Installation & On-Disk Layout (Windows)

Wallpaper Engine's Steam App ID is **`431960`**.

### 1.1 Locating Steam & Wallpaper Engine on Windows
To comply with our **no-bundled-assets** rule, `frame-rust` must detect the user's local Steam installation at runtime (with an explicit manual override path in settings):

1. **Query Windows Registry for primary Steam root**:
   - `HKCU\Software\Valve\Steam` -> `SteamPath` (REG_SZ, uses forward slashes, e.g. `c:/program files (x86)/steam`)
   - Fallback: `HKLM\SOFTWARE\WOW6432Node\Valve\Steam` -> `InstallPath` (64-bit Windows) or `HKLM\SOFTWARE\Valve\Steam` -> `InstallPath` (32-bit).
2. **Parse `<SteamPath>/steamapps/libraryfolders.vdf`** (Valve KeyValues text format):
   - Modern Steam writes numbered entries (`"0"`, `"1"`, ...) each containing `"path"` and an `"apps"` map listing installed App IDs (e.g. `"431960"`).
   - Locate the library folder containing app `431960` (or probe all listed library folders if `"apps"` metadata is absent).
3. **Key Paths Resolved**:
   - **WE Application Root**: `<LibraryPath>/steamapps/common/wallpaper_engine/`
   - **WE Default Stock Assets & Built-In Shaders/Effects**: `<LibraryPath>/steamapps/common/wallpaper_engine/assets/` (contains `shaders/`, `effects/`, `materials/`, `particles/`, `presets/`, etc. — loaded read-only at runtime, never copied into our repo).
   - **WE Built-in / Default Wallpapers**: `<LibraryPath>/steamapps/common/wallpaper_engine/projects/defaultprojects/` and `projects/myprojects/`.
   - **Subscribed Steam Workshop Wallpapers**: `<LibraryPath>/steamapps/workshop/content/431960/<workshop_item_id>/`.

> **Uncertainty**: We should verify the exact subdirectory layout of `<WE_ROOT>/assets/` (specifically whether stock shaders/effects live as loose files or inside a `.pkg` archive such as `assets/materials` / `assets/effects`) against the owner's actual WE installation once Phase 4 begins.

### 1.2 Typical Workshop Folder Layout (`.../431960/<id>/`)
- `project.json` — Required manifest describing wallpaper type, entry file, title, tags, and user-customizable properties.
- `preview.jpg` or `preview.gif` — Thumbnail shown in the library browser.
- Entry payload depending on `type`:
  - **Scene**: `scene.pkg` (packed binary archive containing `scene.json`, `materials/*.json`, `shaders/*`, `models/*.json`, `particles/*.json`, `.tex` textures) OR unpacked loose files (`scene.json` + subfolders) for local/unpacked projects.
  - **Video**: `*.mp4`, `*.webm`, `*.mkv`, `*.mov`, `*.avi` (referenced by `file` in `project.json`).
  - **Web**: `index.html` (or custom `.html` in `file`) plus local `.js`, `.css`, images, audio, and shaders.
  - **Application**: `.exe` (referenced by `file`) and accompanying runtime files.

---

## 2. The Four Wallpaper Types

| `project.json` `type` | Entry `file` Example | Runtime Crate | Notes |
|---|---|---|---|
| `video` (also static images via image/scene/video) | `video.mp4` / `loop.webm` | `frame-video` | Hardware-decoded via `libmpv`; supports scaling modes, playback rate, audio mute/volume, color adjustments. |
| `web` | `index.html` | `frame-web` | Hosted in WebView2; injects WE's JS API shim (`wallpaperPropertyListener`, audio, media, directory helpers). |
| `application` | `app.exe` | `frame-desktop-host` | Launches child executable, waits for its main HWND, strips chrome, reparents behind desktop icons, and forwards mouse/keyboard input. Security prompt required before running arbitrary executables! |
| `scene` | `scene.json` (often inside `scene.pkg`) | `frame-pkg`, `frame-scene`, `frame-render`, `frame-script` | Proprietary 2D/3D layered scene graph, custom shader dialect, multi-pass effects, particles, puppet meshes, lighting, SceneScript JS, and audio reactivity. |

*(Note: `project.json` may also contain `type: "preset"` for user-saved presets referencing a base wallpaper, or case variations like `"Scene"` / `"Web"` / `"Video"` — our parser must match `type` case-insensitively!)*

---

## 3. `project.json` Schema & Property System

### 3.1 Top-Level Fields (Observed in Official Docs & Workshop Items)
- `title` (`string`): Display name.
- `description` (`string`, optional): Description text.
- `file` (`string`): Relative path to the entry asset (`scene.json`, `index.html`, `myvideo.mp4`, `game.exe`).
- `type` (`string`): `"scene"`, `"web"`, `"video"`, `"application"` (case-insensitive).
- `preview` (`string`, optional): Relative path to preview image/gif.
- `contentrating` (`string`, optional): `"Everyone"`, `"Questionable"`, `"Mature"`.
- `tags` (`string[]`, optional): Categories.
- `workshopid` (`string` or `number`, optional): Steam Workshop ID.
- `monetization` / `visibility` (`string`, optional): Workshop metadata.
- `general` (`object`, optional):
  - `supportsaudioprocessing` (`bool`): Whether wallpaper requests audio spectrum data.
  - `supportsmultimedia` (`bool`): Whether wallpaper requests Windows media session metadata.
  - `properties` (`map<string, PropertyDef>`): User-customizable properties (note: some older/example docs show `properties` directly or under `general.properties` — `frame-scene` should inspect `general.properties` primarily and verify real fixtures!).
  - `localization` (`map<string, map<string, string>>`, optional): Translated UI strings for property labels (`ui_browse_properties_*`).

### 3.2 Property System (`general.properties`)
Each property entry has a unique key (used by both Web API and SceneScript/scene bindings) and fields:
- `type`:
  - `bool` — Checkbox (`value`: boolean)
  - `color` — RGB color picker (`value`: space-separated normalized floats `"1 0.5 0"`, e.g. `0.0..1.0` — note: some older docs/configs use `0..255` or `0..1`; official WE uses normalized `"R G B"` strings like `"0.5 0.5 0.5"`, which must be verified against real fixtures!)
  - `slider` — Numeric range (`value`, `min`, `max`, `step` / `precision`, `editable`)
  - `combo` — Dropdown (`value`, `options`: `[{ "label": "...", "value": "..." }]`)
  - `textinput` — Editable text field (`value`: string)
  - `text` — Static display label / section header in UI
  - `file` — File picker (`value`: file path, optional `fileType`: `"image"` / `"video"`)
  - `directory` — Directory picker (`mode`: `"fetchall"` or `"ondemand"`)
  - `scenetexture` — Scene-specific texture replacement
- `text`: Label shown in UI (may be a localization key).
- `order`: Integer controlling display order in the UI.
- `condition`: Optional JS-like expression controlling visibility (e.g., `"my_toggle.value == true"`).
- `value`: Default value.

---

## 4. Official Web Wallpaper JavaScript API (`docs.wallpaperengine.io`)

`frame-web` must inject a preload script before page scripts execute so all listeners are available synchronously (WE docs explicitly warn creators not to wrap registration inside `window.onload`).

### 4.1 Property & Lifecycle Listener (`window.wallpaperPropertyListener`)
Created by the wallpaper author as a global object; the host invokes these callbacks:
- `applyUserProperties(properties)`: Invoked on load and whenever a user property changes. Each changed property is passed as `properties[key] = { value: ... }` (and metadata as needed).
- `applyGeneralProperties(properties)`: Invoked on load and when global engine settings change — notably `properties.fps` (user FPS limit) and `properties.language`.
- `setPaused(isPaused)`: Invoked when the wallpaper pauses/resumes (fullscreen app, lock screen, battery saver).
- `userDirectoryFilesAddedOrChanged(propertyName, changedFiles)`: Used with `directory` properties in `fetchall` mode.
- `userDirectoryFilesRemoved(propertyName, removedFiles)`: Complement for `fetchall` directory tracking.

### 4.2 Directory Helper (On-Demand Mode)
- `window.wallpaperRequestRandomFileForProperty(propertyName, callback)`: Host picks a random file from the user-configured directory and invokes `callback(propertyName, filePath)`.

### 4.3 Audio Visualization API
- `window.wallpaperRegisterAudioListener(callback)`:
  - Host invokes `callback(audioArray)` at ~30–60 Hz when `supportsaudioprocessing` is enabled.
  - `audioArray` is an array of **128 floats**:
    - Indices `0..63`: Left channel frequency spectrum (low bass -> high treble).
    - Indices `64..127`: Right channel frequency spectrum (low bass -> high treble).
  - Nominal amplitude range is `0.0..1.0`, though loud signals can exceed `1.0` in WE (wallpapers are documented to clamp values if needed).
  - Note: Web wallpapers cannot call `navigator.mediaDevices.getUserMedia()` in WE; they rely exclusively on `wallpaperRegisterAudioListener`.

### 4.4 Media Integration API (Windows SMTC / GlobalSystemMediaTransportControls)
When `supportsmultimedia` is enabled, WE exposes Windows media session state via global registration functions and constants on `window.wallpaperMediaIntegration`:
- `window.wallpaperRegisterMediaStatusListener(callback)` — Reports whether media integration is enabled (`event.enabled`).
- `window.wallpaperRegisterMediaPropertiesListener(callback)` — Reports track metadata (`event.title`, `event.artist`, `event.subTitle`, `event.albumTitle`, `event.albumArtist`, `event.genres`, `event.contentType`).
- `window.wallpaperRegisterMediaPlaybackListener(callback)` — Reports playback state (`event.state`: `PLAYBACK_PLAYING`, `PLAYBACK_PAUSED`, `PLAYBACK_STOPPED`).
- `window.wallpaperRegisterMediaTimelineListener(callback)` — Reports `event.position` and `event.duration` (seconds).
- `window.wallpaperRegisterMediaThumbnailListener(callback)` — Reports album art (`event.thumbnail` as base64 data URI, plus extracted dominant/accent colors: `primaryColor`, `secondaryColor`, `tertiaryColor`, `textColor`, `highContrastColor`).

### 4.5 Plugin Listener (RGB / Hardware Integration)
- `window.wallpaperPluginListener` (e.g., `onPluginLoaded` for iCUE/Chroma LED plugins) — Low priority; can be stubbed safely in initial `frame-web` implementation so wallpapers checking for it do not throw `TypeError`.

---

## 5. Gaps & Items to Verify Against Real Fixtures
1. Exact color string normalization across all wallpaper types (`"0..1"` float triples vs `"0..255"` integer triples in legacy `project.json`).
2. Exact shape of `applyGeneralProperties` keys beyond `fps` and `language` (e.g., `display` / `volume`).
3. Exact `audioArray` FFT bin frequency mapping (linear vs logarithmic frequency spacing, windowing, and smoothing decay curve in real WE) — should be measured against real WE using a simple test web wallpaper that prints bin indices for known sine-wave frequencies!

---

## 6. Sources
- Wallpaper Engine Official Documentation Portal: https://docs.wallpaperengine.io/
- Web Wallpapers Overview & Property Listener: https://docs.wallpaperengine.io/en/web/api/propertylistener.html
- Web Audio Listener: https://docs.wallpaperengine.io/en/web/api/audiolistener.html
- Web Media Integration API: https://docs.wallpaperengine.io/en/web/api/media.html
- Web Customization & Properties (`project.json`): https://docs.wallpaperengine.io/en/web/customization/properties.html
- Steam App ID 431960 & Workshop directory structure: https://help.wallpaperengine.io/
