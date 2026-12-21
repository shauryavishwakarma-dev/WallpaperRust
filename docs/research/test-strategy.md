# Test & Verification Strategy

Because a live wallpaper engine spans pure data parsers, GPU shaders, embedded runtimes, and live Windows Explorer desktop composition, verification is split cleanly into **three tiers**:
1. **Autonomous Agent Verification** (runs in `cargo test` / `cargo xtask ci` on every commit with no human intervention).
2. **Fixture-Backed & Visual Parity Verification** (runs automatically once local gitignored fixtures exist in `tests/fixtures/`).
3. **Human Desktop Verification** (executed by the project owner on a real Windows desktop via `docs/MANUAL_TESTS.md`).

---

## 1. What the Agent Can Verify Alone

### 1.1 Always-On Unit & Property Tests (`cargo test --workspace`)
- **`frame-pkg`**: Synthetic binary `.pkg` and `.tex` buffers testing header parsing, bounds checks, malformed/truncated input handling, LZ4 decompression, BC1/BC3/RGBA8 unpacking, and unknown-version graceful errors (fuzz-friendly, zero panics on untrusted bytes).
- **`frame-scene`**: Serde round-trip and deserialization tests for synthetic `project.json` (all 4 wallpaper types, case-insensitive `type`, all user property types & conditions), `scene.json` (layers, transforms, cameras, blend modes, effects, particles), and Steam `libraryfolders.vdf` parsing.
- **`frame-render`**:
  - Shader preprocessor & WE-to-`naga` translation unit tests (validating `COMBO`, `#include`, `CAST*`, `texSample2D`, uniform layout generation, and `naga` IR validation without even needing a display!).
  - Camera projection, aspect-ratio scaling (`cover`, `contain`, `stretch`), parallax math, and render-graph pass ordering unit tests.
  - Headless `wgpu` rendering tests (using hardware adapter or Microsoft WARP software rasterizer `wgpu::Backends::DX12` fallback adapter) verifying clear color, quad transforms, blend modes, and multi-pass ping-pong FBO output by reading back RGBA pixels.
- **`frame-script`**: Unit tests for `Vec2`/`Vec3`/`Vec4`, `engine`/`thisLayer` bindings, property updates, error isolation, and execution timeout guards.
- **`frame-audio`**: Synthetic PCM sine-wave tests verifying FFT bin mapping, stereo split (64L + 64R), clamping, and attack/release smoothing without needing live desktop audio.
- **`frame-desktop-host`**: Pure-logic unit tests for multi-monitor virtual-to-parent coordinate transforms (including negative monitor coordinates), DPI scaling math, monitor topology diffing (hotplug add/remove/resize), and fullscreen rectangle overlap heuristics.
- **`frame-tools`**: Unit tests for `compare` (PSNR, SSIM, max/p99 diff on synthetic PNGs with known pixel differences), `pkg`, `tex`, and `scene` CLI subcommands.

### 1.2 Quality Gates (`cargo xtask ci`)
Every commit must pass:
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings` (with workspace lints `unsafe_op_in_unsafe_fn = "deny"` and `clippy::undocumented_unsafe_blocks = "deny"`)
- `cargo test --workspace`

### 1.3 Fixture-Backed Integration Tests (Skip Gracefully When Fixtures Absent)
When real files are placed in `tests/fixtures/` (gitignored), integration tests automatically run:
- `frame-tools pkg extract` on real `.pkg` fixtures.
- `frame-tools tex to-png` on real `.tex` fixtures + sanity checks (non-zero dimensions, valid PNG, expected alpha/dimensions).
- `frame-tools scene dump` on real `scene.json` / `scene.pkg` fixtures verifying zero unexpected deserialization failures.
- Corpus shader compilation test against the user's local Steam WE `assets/` directory (when present).
- Headless `frame-tools render-frame` + `frame-tools compare` against owner-captured real WE reference PNGs.

---

## 2. What Requires the Owner (`docs/MANUAL_TESTS.md`)

The agent **cannot** reliably observe live Windows DWM desktop composition behind Explorer icons or real physical display behavior. The owner must verify:
- Desktop icon Z-order (icons rendered crisply *in front of* the wallpaper, clickable and draggable) on real Windows 10 / Windows 11 24H2.
- `Win+D`, `Alt+Tab`, Task View (`Win+Tab`), Start Menu, and Taskbar behavior.
- Real multi-monitor placement with mixed DPI scales and negative monitor coordinates.
- Physical monitor hotplug, resolution/DPI change, and `explorer.exe` restart recovery.
- Clean desktop restoration on exit (no frozen residual wallpaper frame).
- Mouse hover/click forwarding behind icons (and ensuring desktop icons + right-click context menu remain unbroken).
- Fullscreen game / borderless fullscreen app pause & resume, plus Battery Saver pause.
- Actual Task Manager CPU %, GPU 3D %, and Video Decode % idle/active resource usage.
- Capturing reference PNG screenshots from real Wallpaper Engine for scene parity comparisons.

All owner verification steps are tracked in `docs/MANUAL_TESTS.md`.

---

## 3. Exact Fixtures Needed from the Owner (`tests/fixtures/`)

Please place small, real local fixtures in `tests/fixtures/` when we reach the corresponding phase (**do NOT commit them** — `.gitignore` already excludes everything in `tests/fixtures/*` except `README.md`).

Below is the exact directory layout and minimal fixture set needed:

```text
tests/fixtures/
├── pkg/
│   └── sample.pkg                 # 1 small .pkg archive (<10 MB) from a simple WE scene wallpaper
├── tex/
│   ├── sample_dxt5.tex            # 1 DXT5/BC3 compressed .tex (e.g., extracted from a scene)
│   ├── sample_rgba.tex            # 1 uncompressed RGBA8888 or R8/RG88 .tex (optional, very helpful)
│   └── sample_spritesheet.tex     # 1 animated spritesheet .tex (TEXS block, needed in Scene S2)
├── scenes/
│   ├── simple_static/             # 1 minimal scene wallpaper folder (project.json + scene.pkg or scene.json)
│   │   ├── project.json           #   Ideally 1-3 static image layers, 0-1 simple effects, no particles
│   │   ├── scene.pkg
│   │   └── reference_1080p.png    #   Owner screenshot captured from real WE (1920x1080, icons hidden)
│   └── simple_effect/             # 1 scene wallpaper with 1-2 stock effects (e.g., water ripple / foliage / bloom)
│       ├── project.json           #   Needed starting Stage S3
│       ├── scene.pkg
│       └── reference_1080p.png
├── video/
│   └── sample_video/              # 1 short looping video wallpaper (<20 MB, 5-10s MP4 or WebM + project.json)
│       ├── project.json
│       └── *.mp4 / *.webm
└── web/
    └── sample_web/                # 1 small HTML/JS web wallpaper using wallpaperPropertyListener + audio listener
        ├── project.json
        └── index.html (+ assets)
```

### When Each Fixture Is Needed
- **Phase 1 (`desktop-host` MVP)**: **No fixtures required!** (Renders a procedural animated color).
- **Phase 2 (`video`)**: Only `tests/fixtures/video/sample_video/` (any short 5–10s looping `.mp4` + `project.json` — can even be a CC0 sample video wrapped in a minimal `project.json`).
- **Phase 3 (`web`)**: `tests/fixtures/web/sample_web/` (a small real Workshop web wallpaper or a custom HTML test page exercising all WE Web API listeners).
- **Phase 4+ (`pkg` / `scene`)**: `tests/fixtures/pkg/`, `tests/fixtures/tex/`, `tests/fixtures/scenes/`, plus knowing your local Steam WE `assets/` path for runtime stock-shader loading.
