# Reference Implementations Analysis

This document analyzes three major community projects—**`linux-wallpaperengine`**, **`RePKG`**, and **`Lively Wallpaper`**—at the level of architecture, supported features, known gaps, and clean-room boundaries. It also maps `linux-wallpaperengine`'s scene rendering pipeline onto our Rust Cargo workspace crates.

> **Strict Rule**: `linux-wallpaperengine` and `Lively Wallpaper` are **GPL-3.0**. We must never copy or translate code from them. All implementation in `frame-rust` must derive from clean-room format specs in `docs/formats/`, public documentation (`docs.wallpaperengine.io`, Microsoft Learn), and empirical fixture tests.

---

## 1. `Almamu/linux-wallpaperengine`

- **Repository**: https://github.com/Almamu/linux-wallpaperengine
- **License**: **GPL-3.0** (verified in `docs/research/licenses.md`)
- **Language / Graphics Backend**: C++ / OpenGL 3.3+ (X11 via XRandR, Wayland via `wlr-layer-shell-unstable-v1` + `xdg-output-unstable-v1`).

### 1.1 What It Supports
- **Runtime asset resolution**: Reads WE's own `assets/` directory (stock shaders, effects, materials, particles) and Steam Workshop items (`431960`) from the user's Steam installation without bundling proprietary assets.
- **Video wallpapers**: Uses `libmpv` / FFmpeg.
- **Web wallpapers**: Uses CEF (Chromium Embedded Framework).
- **Scene wallpapers**:
  - `.pkg` archive extraction and `.tex` decoding (including DXT/BC compressed textures, spritesheets, mipmaps).
  - Multi-layer 2D/3D scene graph (`CScene`) with orthographic/perspective cameras and mouse parallax.
  - Multi-pass image effects via OpenGL Framebuffer Objects (`CFBO`) and ping-pong rendering.
  - WE shader dialect preprocessing (`COMBO`, `#include`, `CAST*`, `texSample2D`, material uniforms) to OpenGL GLSL.
  - Particle systems (emitters, initializers, operators, renderers).
  - Puppet warp skeletal/mesh animations (`.mdl` / `MDLV` headers).
  - Partial SceneScript support using an embedded **QuickJS** runtime.
  - Audio reactivity via PulseAudio / SDL2 FFT.

### 1.2 What It Does Not Support / Known Limitations
Citing the project's README ("Expect some limitations and quirks!") and public GitHub issues:
- **Missing/incomplete scene object types**: Certain text objects, dynamic light / volume light objects, and newer scene extensions log unsupported warnings or render imperfectly.
- **Shader compilation edge cases**: Complex custom workshop shaders occasionally fail OpenGL 3.3 translation/compilation depending on driver strictness.
- **Particle & puppet edge cases**: Specific particle renderers (e.g., rope trails / falling-star tracking bugs) and newer `.mdl` binary revisions (`MDLV*`) periodically require format updates.
- **SceneScript parity gaps**: Because Windows WE uses a closed-source `scenescript64.dll`, edge-case API hooks, timeline bindings, and engine proxy properties still lag real WE.
- **No Windows desktop embedding**: Built strictly for Linux X11/Wayland, not Windows `Progman`/`WorkerW` or DirectX/WGPU.

### 1.3 What We Can Learn vs. What We Must Not Copy
- **Learn**:
  - Proven architectural split: separating wallpaper type dispatch (`Scene` / `Video` / `Web`), virtual filesystem (layering workshop `.pkg` -> loose workshop folder -> WE `assets/`), FBO ping-pong chains for multi-pass effects, and shader permutation caching keyed by `(shader_path, combo_flags)`.
  - Real-world failure modes (e.g., `MDLV` version drift, shader combo explosion, QuickJS lifecycle).
- **Must NOT Copy**:
  - Zero C++ source code, zero shader-patching routines, zero particle/puppet math translations. Write our own clean-room specs in `docs/formats/` and design idiomatic Rust + `wgpu`/`naga` abstractions from scratch.

---

## 2. `notscuffed/repkg` (and Active Community Forks)

- **Repository**: https://github.com/notscuffed/repkg
- **License**: **MIT** (verified in `docs/research/licenses.md`)
- **Language**: C# (.NET CLI tool).

### 2.1 What It Supports
- Parsing and extracting `.pkg` (`PKGV0001`, `PKGV0002`, and mobile `.mpkg` variants) container files into loose files.
- Parsing `.tex` texture containers (`TEXV` header, `TEXI` image metadata, `TEXB` mipmap/binary container, `TEXS` spritesheet frame tables).
- Handling LZ4-compressed mipmap payloads and common GPU texture formats (RGBA8888, DXT1/BC1, DXT3/BC2, DXT5/BC3, RG88, R8) as well as embedded standard image/video payloads (PNG/JPG/MP4-in-TEX).
- Converting `.tex` images to standard `.png`/`.gif` for offline inspection.

### 2.2 What It Does Not Support / Known Limitations
Citing RePKG's GitHub issues and community forks (such as `masterLazy/RePKG.Neo`):
- **Newer WE format revisions**: Upstream `notscuffed/repkg` has lagged behind newer WE updates introducing new `TEXB` versions, BC7 or mobile ETC2/ASTC texture formats, and updated flags, throwing `Invalid magic header` or `Unsupported texture format` errors.
- **Color space & channel swizzling quirks**: Normal maps or non-standard channel swizzles (e.g., `RG88` normal packing or premultiplied alpha flags) can export with distorted colors if flags are not interpreted carefully.
- **Not a runtime engine**: Only extracts/converts static assets; does not parse `scene.json` behavior, shaders, particles, or animations.

### 2.3 What We Can Learn vs. What We Must Not Copy
- **Learn**:
  - High-level container structure (`PKGV*`, `TEXV*`, `TEXI*`, `TEXB*`, `TEXS*`), how LZ4 block framing works in `.tex`, and which GPU block-compressed formats we can upload **directly** to `wgpu` (`Bc1RgbaUnorm`, `Bc2RgbaUnorm`, `Bc3RgbaUnorm`, `Bc7RgbaUnorm`) instead of decompressing to RGBA8 on the CPU!
  - Which version gaps exist so `frame-pkg` reports unknown magic/version numbers gracefully with clear diagnostic output instead of panicking.
- **Must NOT Copy**:
  - Even though RePKG is MIT, follow our clean-room policy: write `docs/formats/pkg.md` and `docs/formats/tex.md` in our own words first, then implement `frame-pkg` from those specs and validate against real fixtures.

---

## 3. `rocksdanister/lively` (Lively Wallpaper)

- **Repository**: https://github.com/rocksdanister/lively
- **License**: **GPL-3.0** (verified in `docs/research/licenses.md`)
- **Language / Stack**: C# / .NET (WinUI 3 + Windows App SDK), `mpv` for video, WebView2/CEF for web.

### 3.1 What It Supports
- Windows 10 and Windows 11 (including **24H2** fixes in v2.2+ after tracking issues `#2074`, `#2464`, `#2486`).
- Video/GIF (`mpv`), Web (Chromium/WebView2), and native Application/Game wallpapers.
- Multi-monitor layouts (per-display, spanning, duplicate), fullscreen app/game auto-pause, battery/power rules, audio visualizer APIs, and screensaver mode.
- Mouse/keyboard input forwarding to embedded wallpapers behind desktop icons (`RawInputMsgWindow`).

### 3.2 What It Does Not Support / Known Limitations
- **No Wallpaper Engine `.pkg` / Scene wallpaper support**: Lively cannot play WE scene wallpapers (its own format is `LivelyInfo.json` + web/video/app).
- **24H2 shell fragility**: Public issues (`#2464`, `#2486`, `#2537`) highlight edge cases when desktop icons are hidden, explorer restarts, or DWM flashes during wallpaper switches.
- **Input forwarding caveats**: Issues `#3042` (scroll wheel forwarding) and `#3322` (stuck click/focus desync after Alt-Tab) illustrate subtle Win32 input state pitfalls.

### 3.3 What We Can Learn vs. What We Must Not Copy
- **Learn**:
  - Windows 11 24H2 Raised Desktop composition pitfalls (`Progman` + `WS_EX_NOREDIRECTIONBITMAP` + `WS_EX_LAYERED` child ordering behind `SHELLDLL_DefView`).
  - Per-monitor fullscreen pause heuristics and asynchronous Raw Input forwarding + focus-loss button-release cleanup.
- **Must NOT Copy**:
  - Zero C#/P-Invoke code from Lively (GPL-3.0). Build `frame-desktop-host` cleanly from Microsoft Learn Win32 documentation and our `docs/research/desktop-embedding.md` design.

---

## 4. Mapping `linux-wallpaperengine`'s Scene Pipeline onto `frame-rust` Crates

Understanding how a complete WE scene renderer decomposes into subsystems lets us keep strict boundaries between our Cargo workspace crates:

| `linux-wallpaperengine` Concept | Responsibility in Scene Rendering | Target `frame-rust` Crate | Key Architectural Difference in `frame-rust` |
|---|---|---|---|
| Virtual Filesystem / `CPackage` / `CTexture` | Layered asset lookup (`.pkg` -> wallpaper dir -> WE `assets/`), `.pkg` index parsing, `.tex` header + LZ4 + mipmap/spritesheet decoding | **`frame-pkg`** | Zero-copy/streaming Rust reader; uploads BC1/BC2/BC3/BC7 blocks directly to `wgpu` instead of forcing CPU decode when GPU supports BC compression. |
| `CScene` Data Model / `CProject` / `CObject` / `CMaterial` / `CEffect` / `CParticle` | Deserializing `project.json`, `scene.json`, material JSONs, effect pass chains, particle configs, `.mdl` puppet rigs, user property bindings | **`frame-scene`** | Pure `serde` + strongly typed Rust domain structs with zero GPU or Win32 dependency — fully unit-testable headless! |
| `CFBO` / `CRenderContext` / `CImage` / `CShader` | Off-screen render targets, ping-pong effect passes, blend modes, camera/parallax transforms, shader preprocessing & compilation, HDR bloom, lighting | **`frame-render`** | Built on **`wgpu` (DX12/Vulkan)** instead of legacy OpenGL 3.3; translates preprocessed WE shaders through **`naga`** (GLSL/WGSL -> DXIL/SPIR-V) with explicit bind-group layouts and `DeviceLost` recovery. |
| Particle Simulation & Puppet Skinning | Updating emitter pools, initializers, operators, control points, bone matrices, mesh vertex deformation | **`frame-render`** (simulation/GPU buffers) + **`frame-scene`** (definitions) | Clean separation between immutable parsed definitions (`frame-scene`) and mutable per-frame simulation state (`frame-render`). |
| Embedded QuickJS (`SceneScript`) | Executing per-property JS expressions (`update()`, `init()`, `applyUserProperties()`, `cursorMove()`, media/audio hooks) | **`frame-script`** | Abstracted behind a trait so we can benchmark **`boa_engine` vs `rquickjs`** before committing, and isolate script errors/infinite loops with instruction/time budgets. |
| PulseAudio / SDL2 Audio + FFT | Capturing desktop audio loopback and computing 128-band stereo spectrum (64L + 64R) | **`frame-audio`** | Native Windows **WASAPI loopback** (`IAudioCaptureClient`) + Rust FFT (`rustfft`), shared identically by both `frame-render` (Scene) and `frame-web` (Web API). |
| X11 / Wayland Output Driver | Creating wallpaper surface per monitor, DPI/resize, mouse coords | **`frame-desktop-host`** | Native Windows `Progman`/`WorkerW` (Win10 + Win11 24H2 Raised Desktop), `PerMonitorV2` DPI, Raw Input forwarding, fullscreen & battery-saver pausing. |
| CLI debug tools (none dedicated / ad-hoc) | Offline inspection, `.pkg` extract, `.tex` -> PNG, scene dump, automated frame comparison | **`frame-tools`** | First-class Rust CLI built from day one to enable autonomous testing and pixel-level parity checks against real WE. |

---

## 5. Sources
- `linux-wallpaperengine`: https://github.com/Almamu/linux-wallpaperengine
- `RePKG`: https://github.com/notscuffed/repkg
- `RePKG.Neo` (community fork tracking newer TEX/PKG revisions): https://github.com/masterLazy/RePKG.Neo
- `Lively Wallpaper`: https://github.com/rocksdanister/lively
- Wallpaper Engine Shader & Scene Documentation: https://docs.wallpaperengine.io/en/scene/
