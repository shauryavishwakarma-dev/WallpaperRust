# Wallpaper Engine Shader Translation Audit (Stage S1)

Date: 2026-12-11
Tool: `cargo run -p frame-tools -- shader-audit`
Translator: `crates/render/src/we_shader.rs` (clean-room WE shader dialect -> Vulkan GLSL 450 -> `naga v31.0.1` -> WGSL)

## Summary

Audited against the user's local Wallpaper Engine stock shader corpus (`assets/shaders/` and `assets/effects/`):

| Scope | Total | Passed | Failed | Pass Rate |
| --- | ---: | ---: | ---: | ---: |
| All `.vert` / `.frag` files | 464 | 440 | 24 | **94.8%** |
| GLSL-dialect files (excluding `shaders/HLSL/*`) | 458 | 440 | 18 | **96.1%** |

Core scene shaders required for Stage S2 & S3 — including `genericimage2.{vert,frag}`, `genericimage4.{vert,frag}`, `effects/foliagesway`, `effects/shine`, `effects/waterwaves`, `effects/blur`, `effects/blend`, `effects/fluidsimulation`, and `downsample_quarter` — all translate, validate in `naga`, and emit WGSL cleanly.

## Key Dialect Findings & Clean-Room Translation Rules

1. **No C `##` token pasting in `naga`'s GLSL preprocessor (`pp-rs`)**:
   - Splitting combined `sampler2D` into separate Vulkan/WGSL `texture2D` + `sampler` bindings cannot use `#define texSample2D(t, uv) texture(sampler2D(t, t##_sampler), uv)`.
   - Solved cleanly in Rust by rewriting `texSample2D*` / `texSampleCube` call sites before passing GLSL 450 to `naga`.
2. **Stage-separated bind groups & IR-reflected `std140` layouts**:
   - Vertex uniforms & textures bind to `@group(0)` (`binding = 0` for `_WeUniforms`, `1+` for textures/samplers).
   - Fragment uniforms & textures bind to `@group(1)` (`binding = 0` for `_WeUniforms`, `1+` for textures/samplers).
   - Exact `std140` member offsets and total UBO byte spans are read directly from `naga::Module` IR (`TypeInner::Struct`), eliminating hand-rolled padding drift.
3. **Inter-stage `varying` location alignment**:
   - `translate_we_shader_pair` assigns `@location(N)` slots on the vertex stage (accounting for array lengths such as `vec2 v_TexCoord[4]`) and threads the exact location map into the fragment stage.
4. **Combo macro defaults (`// [COMBO]`)**:
   - Defaults are parsed from `// [COMBO] { ... }` metadata comments, evaluated during conditional preprocessing (`#if` / `#ifdef` / `#elif`), and emitted as `#define` macros so code expressions such as `ApplyBlending(BLENDMODE, ...)` also resolve.
5. **GLSL 450 compatibility rewrites**:
   - Rename reserved GLSL 450 identifier `sample` -> `_we_sample` (outside member swizzles and comments).
   - Strip `#version`, `precision`, `#region`/`#endregion`, and WE `#require` directives.
   - Provide `mul(...)` overloads, scalar-broadcast `pow(vecN, float)` overloads, and `gl_VertexID` / `gl_InstanceID` aliases.

## Categorized Remaining Failures (24 / 464)

1. **Pure DirectX 11 HLSL fallback files (6 files)**:
   - `shaders/HLSL/dx11fallback.{vert,frag}`, `dx11playlistgaussian.{vert,frag}`, `dx11playlisttransition.{vert,frag}` — written in raw HLSL (`float4`/`float3`), not WE's cross-API GLSL dialect. Not used by scene wallpapers.
2. **Engine-injected `#require LightingV1` lighting generator (4 files)**:
   - `shaders/chroma4.frag`, `foliage4.frag`, `fur4.frag`, `generic4.frag` call `PerformLighting_V1(...)` synthesized dynamically by WE when `LIGHTING` is enabled. Deferred to Stage S6 (3D Lighting).
3. **HLSL implicit vector truncation / mixed-type overloads (6 files)**:
   - `effects/cloudmotion/.../cloudmotion.vert`, `effects/shimmer/.../shimmer.frag` (2), `effects/glitter/.../glitter_combine.frag`, `effects/watercaustics/.../caustics.frag`, `effects/nitro/.../nitro.frag` — e.g., assigning `vec4` to `vec2` or passing `vec4` to `rotateVec2(vec2, float)` without `.xy`. Can be handled in Stage S3 with a lightweight expression type-aware or targeted fixup pass if needed by real user scenes.
4. **Engine-injected compile-time constants / shadow-caster / editor-only shaders (8 files)**:
   - `shaders/fur4.vert` (`INSTANCECOUNT`), `shaders/puppettexturechannels.{vert,frag}` (`BLENDROWCOUNT`), `shaders/shadowcaster*.vert` (3 depth-only vertex shaders), `shaders/editorpaintbrush.frag` (editor tool), `shaders/volumetricsfront.frag` (`texSample2DBackBuffer` with screen-coord overload). Deferred to Stages S5/S6.
