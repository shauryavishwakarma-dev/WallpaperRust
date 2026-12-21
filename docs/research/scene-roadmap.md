# Scene Wallpaper Support Roadmap & Visual Parity Strategy

Scene wallpapers are the largest, riskiest, and most technically complex part of Wallpaper Engine compatibility. This roadmap orders implementation stages so that **the riskiest technical unknowns are de-risked earliest**, with clear relative effort estimates and objective visual verification against real Wallpaper Engine at every stage.

---

## 1. Risk-Ordered Implementation Stages

### Stage S0: Virtual Asset Layer, `.pkg` & `.tex` Parser (`frame-pkg` + `frame-tools`)
- **Why First**: Every scene depends on reading `scene.pkg`, decoding `.tex` (DXT/BC, RGBA8, RG88, R8, LZ4 compression, mipmaps, spritesheets, MP4-in-TEX), and resolving fallback assets from the user's local Steam WE `assets/` directory.
- **Key Risks**:
  - Undocumented `TEXB`/`TEXV`/`PKGV` version variations in newer WE workshop items.
  - Channel swizzling, sRGB vs linear color spaces, and premultiplied alpha flags.
- **Relative Effort**: **Medium (M)**
- **Verification**:
  - Clean-room specs written first in `docs/formats/pkg.md` and `docs/formats/tex.md`.
  - `frame-tools pkg extract` and `frame-tools tex to-png` run on real `.pkg`/`.tex` fixtures in `tests/fixtures/`; decoded PNGs visually inspected and compared against RePKG reference output (byte/pixel equality within 0–1 LSB for DXT decompression).

### Stage S1: WE Shader Dialect -> `naga` / `wgpu` Translation Prototype (**HIGHEST RISK — De-Risk Early!**)
- **Why Second (Before Full Scene Graph!)**: Wallpaper Engine's shader system is the single biggest technical risk in the entire project. WE stock effects and workshop shaders use a custom GLSL/HLSL hybrid (`// [COMBO]`, `#include`, `CAST2/3/4`, `texSample2D`, `MUL`, implicit scalar-to-vector promotions, legacy GLSL 120/330 syntax, combined `sampler2D` uniforms, `g_Texture0..N`, `g_Time`, `g_PointerPosition`, `g_ModelViewProjectionMatrix`, `// [MATERIAL]` uniform metadata). `wgpu` requires valid WGSL or SPIR-V via `naga` (which expects strict GLSL 450 Vulkan semantics with explicit `layout(set=..., binding=...)` and separated/explicit uniform blocks).
- **Key Risks**:
  - `naga`'s GLSL frontend rejects legacy GLSL 120/330 constructs, non-constant array indexing, implicit float/int casts, and combined samplers without explicit bindings.
  - Preprocessor directives (`#include`, `COMBO` defines, macro expansion) and WE's built-in helper headers (`common.h`, `common_fragment.h`, `common_blending.h`) must be translated faithfully without modifying or bundling WE's files.
  - Alternative path if `naga`'s GLSL frontend proves too rigid on edge-case WE shaders: compile preprocessed GLSL 450 -> SPIR-V via `shaderc` or `glslang`, then ingest SPIR-V into `naga`/`wgpu` (evaluate & benchmark during S1!).
- **Relative Effort**: **Very High (XL)**
- **Verification**:
  - Build a corpus test in `frame-tools` that scans all stock shaders in the user's local `<WE_ROOT>/assets/shaders/` and `<WE_ROOT>/assets/effects/`, translates every shader (with default combos) to `naga` IR / WGSL, and reports pass rate + exact parse/validation errors. Target >95% compilation pass rate across stock WE shaders before moving on.

### Stage S2: Scene Data Model & Static Layered Rendering (`frame-scene` + `frame-render`)
- **Scope**:
  - `scene.json` camera (orthographic + perspective), clear color, bloom config, ambient color, layer hierarchy (parent-child transforms, `origin`, `scale`, `angles`, `size`, `parallaxDepth`, `visible`, `alpha`, `color`, `alignment`).
  - Image layers (static textures + animated spritesheet `.tex` playback), solid layers, composition layers (`composelayer`), and blend modes (`normal`, `additive`, `translucent`, `multiply`, `screen`, etc.).
  - Headless off-screen `wgpu` rendering mode (renders deterministic frame at fixed `t = 0.0` to PNG for automated frame comparison!).
- **Key Risks**:
  - Coordinate system handedness, Y-axis orientation, aspect-ratio/cover/contain camera math, and pivot/origin alignment matching real WE exactly.
- **Relative Effort**: **Medium-High (M-L)**
- **Verification**:
  - Render 2–3 static/layered real scene fixtures at fixed resolution (e.g., 1920×1080) and compare against real WE screenshots via `frame-tools compare`.

### Stage S3: Multi-Pass Effect Chains, Render Targets & Post-Processing (`frame-render`)
- **Scope**:
  - Per-layer effect stacks (`effects[]` in `scene.json`), ping-pong intermediate render targets (`_rt_FullFrameBuffer`, `_rt_MipMappedFrameBuffer`, named FBOs, half/quarter-res downscale targets), `copybackground` / framebuffer capture passes, and scene-level HDR bloom + tone mapping.
  - Mouse parallax and shader uniform binding (`g_Time`, `g_Daytime`, `g_PointerPosition`, `g_Screen`, `g_TextureNResolution`).
- **Key Risks**:
  - Render target lifecycle, alpha compositing order (premultiplied vs straight alpha across chained effects), and mipmap regeneration between passes.
  - Stock effects that read `_rt_FullFrameBuffer` (refraction, blur, water ripple, god rays).
- **Relative Effort**: **High (L)**
- **Verification**:
  - Visual diff against real WE on scenes using popular stock effects (water waves, foliage sway, blur, shake, bloom, pulse, scroll).

### Stage S4: Particle Systems (`frame-scene` + `frame-render`)
- **Scope**:
  - Particle definitions (`particles/*.json`): emitters (`boxrandom`, `sphererandom`, `duration`), initializers (lifetime, size, velocity, color, alpha, rotation, turbulence, map-sequence), operators (movement, alpha fade, size change, color change, turbulence/curl noise, vortex, control point attractors, angular movement, oscillation), child emitters, and renderers (`sprite`, `spritetrail`, `rope`, `ropetrail`).
- **Key Risks**:
  - Deterministic vs PRNG seeding makes exact pixel-for-pixel diffing against WE impossible for random particles; verification must shift to statistical/structural parity (density, bounds, motion trajectories, color distribution) plus unit tests on every initializer/operator.
  - Rope/trail geometry generation and high particle counts staying under frame budget.
- **Relative Effort**: **High (L)**
- **Verification**:
  - Unit tests per operator/initializer + visual side-by-side comparison & masked SSIM / histogram checks on particle-heavy scenes.

### Stage S5: Puppet Warp / Skeletal Mesh Animation (`frame-pkg` + `frame-scene` + `frame-render`)
- **Scope**:
  - Parsing `.mdl` binary mesh/skeleton/animation files (`MDLV*` headers, vertex weights, bone hierarchies, keyframe animations, animation layers, blend trees, spring/jiggle physics).
  - GPU or CPU linear-blend skinning feeding vertex buffers into the standard layer + effect pipeline.
- **Key Risks**:
  - Multiple `MDLV` binary versions across WE history and inverse-bind-pose / quaternion interpolation conventions.
- **Relative Effort**: **High (L)**
- **Verification**:
  - Static pose comparison at deterministic animation timestamp `t` against real WE (pixel diff via `frame-tools compare`), plus bone-transform unit tests.

### Stage S6: SceneScript JS Runtime (`frame-script`)
- **Scope**:
  - Benchmark **`boa_engine` vs `rquickjs`** on representative SceneScript workloads (per-frame `update()` loops at 60 FPS across 50+ bound properties, startup time, memory footprint, sandbox/timeout enforcement).
  - Implement WE's SceneScript API surface: `Vec2`, `Vec3`, `Vec4`, `engine` (`frametime`, `runtime`, `timeOfDay`, `canvasSize`, `screenResolution`, `userProperties`, `registerAudioBuffers`), `thisScene` (`getLayer`, `enumerateLayers`, `createLayer`), `thisLayer`, `thisObject`, `shared`, `input`, and Media Integration events (`mediaPlaybackChanged`, `mediaPropertiesChanged`, `mediaThumbnailChanged`).
  - Enforce execution time/instruction limits so a buggy workshop script cannot hang the wallpaper process.
- **Key Risks**:
  - Subtle JS-to-Rust property reflection semantics (mutable vector getters like `thisLayer.origin.x += ...` or returning new values from `update(value)`).
  - Performance overhead if JS-to-Rust boundary crossings happen hundreds of times per frame.
- **Relative Effort**: **High (L)**
- **Verification**:
  - Dedicated SceneScript test suite (unit tests for `Vec2/3/4`, property bindings, clocks/timers, user property changes) + real interactive/clock scene wallpapers compared against WE.

### Stage S7: Lighting, Text Layers & Audio Reactivity (`frame-audio` + `frame-render`)
- **Scope**:
  - Dynamic 2D/3D point/spot/directional lights and normal-map lighting passes in scenes.
  - Text layers (`text` objects with TrueType font loading, alignment, color, dynamic SceneScript updates).
  - WASAPI loopback audio capture + FFT (`frame-audio`) wired into both SceneScript `registerAudioBuffers(16/32/64)` and shader/effect audio bindings.
- **Key Risks**:
  - Matching WE's FFT frequency bin curve, gain scaling, and smoothing attack/release feel.
- **Relative Effort**: **Medium-High (M-L)**
- **Verification**:
  - Synthetic audio test harness (feeding known 60 Hz, 440 Hz, 4 kHz sine waves into `frame-audio` and comparing bin response against WE), plus visual checks on audio-reactive and lit scenes.

---

## 2. Relative Effort Summary

| Stage | Subsystem | Risk Level | Relative Effort | Primary Blocker / Unknown |
|---|---|---|---|---|
| S0 | `.pkg` / `.tex` + Virtual FS | Medium | M | Newer `TEXB` formats & alpha/swizzle flags |
| S1 | WE Shader -> `naga`/`wgpu` | **Critical** | **XL** | GLSL/HLSL dialect translation & `naga` strictness |
| S2 | Static Layers & Camera | Medium | M–L | Coordinate/projection/blending exactness |
| S3 | Multi-Pass Effects & FBOs | High | L | Render target chains, `_rt_FullFrameBuffer`, bloom |
| S4 | Particle Systems | High | L | Operator completeness, trails/ropes, perf |
| S5 | Puppet Warp (`.mdl`) | High | L | Multiple `MDLV` binary versions & skinning math |
| S6 | SceneScript JS Runtime | High | L | `boa` vs `rquickjs` perf & engine API breadth |
| S7 | Lighting, Text & Audio | Medium | M–L | FFT response curve parity & font metrics |

---

## 3. Parity Verification Methodology (Comparing Against Real Wallpaper Engine)

We will **not** declare behavioral parity by eye alone. Starting in S2, `frame-tools compare` will provide repeatable quantitative comparison against real Wallpaper Engine:

### 3.1 Reference Capture Method
1. Run the target scene wallpaper in real Wallpaper Engine on a single monitor at a fixed resolution (e.g., `1920x1080`, 100% DPI, default user properties, mouse parked at `(0, 0)` or center, desktop icons temporarily hidden via Desktop -> View -> Show desktop icons).
2. Capture a lossless PNG screenshot (using Windows Graphics Capture / DXGI Desktop Duplication or clean full-screen capture tool with no JPEG compression).
3. For time-dependent animations that have deterministic phase (e.g., periodic waves, puppet idle loop, static lighting), capture either a deterministic frame or a short sequence of frames; for non-deterministic particles, compare with particles isolated or via temporal-average / region-masked metrics.
4. Render the same scene in `frame-rust` using headless `wgpu` off-screen rendering (`frame-tools render-frame --scene <path> --size 1920x1080 --time <t> --out out.png`).

### 3.2 Diff Metrics & Acceptance Tolerances
`frame-tools compare ref.png cand.png --diff-out diff.png` will compute three metrics and emit a visual amplified diff heatmap:

| Metric | What It Catches | Target Tolerance (Static / Deterministic Scenes) | Target Tolerance (Multi-Pass Effects / Shaders) |
|---|---|---|---|
| **PSNR (Peak Signal-to-Noise Ratio)** | Overall color/gamma/projection accuracy | **≥ 35 dB** (ideally ≥ 40 dB) | **≥ 30 dB** |
| **SSIM (Structural Similarity Index)** | Alignment, scaling, aspect ratio, blur/bloom structure | **≥ 0.98** | **≥ 0.95** |
| **99th-Percentile Per-Channel Error (0–255)** | Localized shader bugs, inverted channels, broken blend modes | **≤ 4 / 255** | **≤ 12 / 255** |
| **Flip / Diff Heatmap Inspection** | Any localized artifact masked by whole-image averages | No unexplained structural blocks | Differences limited to sub-pixel filtering / RNG noise |

- If a diff fails tolerance, the amplified heatmap (`diff.png`) immediately pinpoints whether the discrepancy is global (gamma/sRGB, aspect ratio, UV flip) or localized (blend mode, shader math, mask channel).

---

## 4. Sources
- Wallpaper Engine Scene & Shader Documentation: https://docs.wallpaperengine.io/en/scene/
- Wallpaper Engine SceneScript Reference: https://docs.wallpaperengine.io/en/scene/scenescript/
- `wgpu` & `naga` Documentation: https://docs.rs/wgpu/ and https://docs.rs/naga/
