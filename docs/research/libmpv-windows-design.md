# Phase 2 Video Playback Architecture: `libmpv` on Windows (Zero-Copy D3D11VA)

This document records the architectural analysis and efficiency trade-offs for integrating `libmpv` on Windows 10/11 in `frame-video`, along with the automated benchmark plan (`frame-tools bench-video`) ready to run once an LGPL `libmpv-2.dll` and sample video fixture are placed locally.

---

## 1. Candidate Windows Rendering Paths Compared

| Path | How Frames Reach Screen | Copies / Interop Overhead | Extra Engine Memory | Licensing & ABI Compatibility |
|---|---|---|---|---|
| **Path 1 (Chosen for Standalone Video): Direct `wid` (`vo=gpu-next`, `gpu-api=d3d11`, `hwdec=d3d11va`, `d3d11va-zero-copy=yes`)** | Hardware video decoder (`D3D11VA`) -> direct shader sample (`d3d11va-zero-copy=yes`) -> single D3D11 flip-model swapchain on our embedded monitor `HWND` | **0 CPU copies, 0 GPU interop copies** | **Lowest** — no `wgpu::Device` or `wgpu::Surface` needed on video-only monitors (~40–60 MB RAM saved) | Works with any LGPL `libmpv` API v2.x DLL loaded dynamically via `libloading` |
| **Path 2: `mpv_render_context_create` (D3D11 `render_d3d11.h`) -> `wgpu`** | Hardware decoder -> mpv renders into shared `ID3D11Texture2D` -> DXGI shared handle -> `ID3D12Resource` (`wgpu-hal`) -> `wgpu` pass -> `wgpu` swapchain | +1 GPU-to-GPU pass & DX11-to-DX12 sync fence per frame | Requires both D3D11 + D3D12 (`wgpu`) devices alive simultaneously | Only available in mpv `0.42.0+`; best reserved for **Phase 4+ Scene MP4-in-TEX** where video must be sampled by scene shaders |
| **Path 3 (Rejected): `mpv_render_context_create` (OpenGL)** | Hardware decoder -> WGL/ANGLE/DXGI interop or CPU readback -> OpenGL texture | High driver/power overhead; wakes dGPU on many hybrid laptops | High (OpenGL + WGL + wgpu) | Legacy path; inferior efficiency vs native D3D11 |

---

## 2. Efficiency Optimizations Applied in `frame-video`

To outperform Wallpaper Engine on CPU, GPU, and RAM usage for looping video wallpapers:
1. **Zero-copy D3D11VA default**: `vo=gpu-next`, `gpu-api=d3d11`, `hwdec=d3d11va`, `d3d11va-zero-copy=yes`, `d3d11-flip=yes`, `hwdec-codecs=all` (with `GpuNextD3d11Copy` and `GpuD3d11` fallbacks if a driver exhibits padding edge lines).
2. **Optional iGPU pinning**: `--adapter "<GPU name>"` passes `d3d11-adapter` to `libmpv` so hybrid laptops (e.g., Radeon 780M + RTX 4070) decode and present strictly on the integrated GPU.
3. **Strip interactive media-player bloat**: `config=no`, `load-scripts=no`, `ytdl=no`, `osc=no`, `osd-level=0`, `input-default-bindings=no`, `input-vo-keyboard=no`, `input-cursor=no`, `cache=no`, `demuxer-max-bytes=16MiB`, `demuxer-max-back-bytes=4MiB`, `scale=bilinear`, `dither-depth=no`.
4. **Native single-pass scaling**: `fill` (`panscan=1.0`), `fit` (`panscan=0.0`), `stretch` (`keepaspect=no`), `center` (`video-unscaled=yes`) are evaluated inside mpv's own GPU pass with zero extra render targets.
5. **Kernel-sleep host loop**: Because mpv decodes and presents on its own GPU thread, the Rust host thread sleeps via `MsgWaitForMultipleObjectsEx(250ms)` (~0.0% CPU) and sets `pause=yes` per monitor immediately when a fullscreen app, Battery Saver, or lock screen is active.

---

## 3. Clean Licensing Design (`libloading` Dynamic Loader)

Instead of statically linking the LGPL-2.1 `libmpv2` crate, `frame-video` implements a minimal MIT/Apache-2.0 dynamic FFI loader in `crates/video/src/mpv_ffi.rs` using `libloading v0.9.1`:
- Loads only 13 stable `include/mpv/client.h` ABI v2.x symbols at runtime.
- Verifies `mpv_client_api_version() >> 16 == 2` before calling any other symbol.
- Keeps `Arc<MpvLibrary>` alive inside every `MpvHandle` so `mpv_terminate_destroy` always runs before the DLL can unload.
- Users drop an **LGPL-2.1 (`-Dgpl=false`)** `libmpv-2.dll` / `mpv-2.dll` into `third_party/mpv/libmpv-2.dll` (gitignored), next to the binary, or pass `--mpv-dll <path>` / `FRAME_MPV_DLL`.

---

## 4. Empirical Live Benchmark Results (Windows 11 Build 26200)

Executed `cargo run --release -p frame-tools -- bench-video tests/fixtures/video/sample_video --seconds 3` using:
- **DLL**: `third_party/mpv/libmpv-2.dll` (LGPL-2.1 build from `zhongfly/mpv-winbuild` release `2026-12-10-afd386480c`, `libmpv` Client API **2.7**, gitignored)
- **Media**: Real 1920×1080 60 FPS Steam Workshop video wallpaper (`tests/fixtures/video/sample_video`, gitignored)
- **Harness**: `Synthetic24h2Host` (`WS_EX_NOREDIRECTIONBITMAP` parent + `WS_EX_LAYERED` overlay)

| Case | Backend + Child Style | Active `vo` | Active `hwdec` | Size | Measured FPS |
|---|---|---|---|---|---|
| **A (Default)** | `gpu-next` + `d3d11` + `d3d11va` zero-copy + `WS_EX_NOREDIRECTIONBITMAP` | `gpu-next` | `d3d11va` | `1920x1080` | **60.00 FPS** |
| **B** | `gpu-next` + `d3d11` + `d3d11va` zero-copy + `WS_EX_LAYERED` | `gpu-next` | `d3d11va` | `1920x1080` | **60.00 FPS** |
| **C** | `gpu-next` + `d3d11` + `d3d11va` copy + `WS_EX_NOREDIRECTIONBITMAP` | `gpu-next` | `d3d11va` | `1920x1080` | **60.00 FPS** |
| **D** | `gpu` + `d3d11` + `d3d11va` + `WS_EX_NOREDIRECTIONBITMAP` | `gpu` | `d3d11va` | `1920x1080` | **60.00 FPS** |

All 4 cases locked onto hardware `d3d11va` decoding at full 60.00 FPS with clean teardown. Case A remains our default for maximum efficiency (zero CPU readback, zero GDI redirection bitmap, zero `wgpu` overhead).
