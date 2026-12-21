# Windows 11 24H2 Embedding & `wgpu` Swapchain Experiment

**Date**: 2026-12-11
**Host Environment**:
- OS: `Microsoft Windows 11 Pro`, Version `10.0.26200` (Build `26200` — Windows 11 24H2+ Raised Desktop)
- GPUs: Hybrid laptop — `AMD Radeon 780M Graphics` (Integrated) + `NVIDIA GeForce RTX 4070 Laptop GPU` (Discrete)
- Toolchain & Crates: `rustc 1.100.1`, `windows v0.101.0`, `wgpu v31.0.1`

---

## 1. Test Harness & Methodology

Because automated command execution runs in a non-interactive desktop session where live Explorer `Progman` is isolated from the test session (`EnumWindows` sees 4 windows), we built `Synthetic24h2Host` in `crates/desktop-host/src/window.rs` to reproduce the exact Win32 window hierarchy and DWM composition flags of Windows 11 24H2:
- Top-level parent window with `WS_EX_NOREDIRECTIONBITMAP` (mirroring 24H2 `Progman`).
- Child overlay window with `WS_EX_LAYERED` + `LWA_ALPHA` (mirroring `SHELLDLL_DefView`).
- Wallpaper child window attached via `attach_window_to_desktop` (`SetParent(parent)` + `SetWindowPos(child, overlay, ...)`).

We executed `cargo run -p frame-tools -- bench-wgpu-24h2`, testing 5 combinations of graphics backend, DX12 swapchain type, and child extended window style across 30 rendered frames + live `1280x720 -> 1920x1080` resize + clean teardown.

---

## 2. Empirical Results

| Case | Backend & Swapchain | Child Extended Style | Z-Order Behind Overlay | Adapter Selected (`LowPower`) | Render 30 Frames | Live Resize | Avg Frame (Fifo VSync) | Format |
|---|---|---|---|---|---|---|---|---|
| **A** | DX12 `DxgiFromVisual` (DirectComposition) | `WS_EX_NOREDIRECTIONBITMAP` | `true` | `AMD Radeon 780M Graphics` (`Dx12`, `IntegratedGpu`) | `true` | `true` | `16.04 ms` | `Bgra8UnormSrgb` |
| **B** | DX12 `DxgiFromVisual` (DirectComposition) | `WS_EX_LAYERED` | `true` | `AMD Radeon 780M Graphics` (`Dx12`, `IntegratedGpu`) | `true` | `true` | `15.96 ms` | `Bgra8UnormSrgb` |
| **C** | DX12 `DxgiFromHwnd` | `WS_EX_LAYERED` | `true` | `AMD Radeon 780M Graphics` (`Dx12`, `IntegratedGpu`) | `true` | `true` | `15.82 ms` | `Bgra8UnormSrgb` |
| **D** | DX12 `DxgiFromHwnd` | `WS_EX_NOREDIRECTIONBITMAP` | `true` | `AMD Radeon 780M Graphics` (`Dx12`, `IntegratedGpu`) | `true` | `true` | `15.77 ms` | `Bgra8UnormSrgb` |
| **E** | Vulkan | `WS_EX_LAYERED` | `true` | `AMD Radeon 780M Graphics` (`Vulkan`, `IntegratedGpu`) | `true` | `true` | `16.41 ms` | `Rgba8UnormSrgb` |

All 5 cases completed with `device_lost = false` and zero leaks on teardown.

---

## 3. Critical Engineering Findings

1. **Create Top-Level First, Then Reparent (`SetParent`)**:
   - Creating a `WS_CHILD | WS_EX_LAYERED` window directly with a `WS_EX_NOREDIRECTIONBITMAP` parent in `CreateWindowExW` failed (`NULL`).
   - Creating the window as `WS_POPUP` first, then switching style to `WS_CHILD` and calling `SetParent` + `SetWindowPos(child, defview, ...)` succeeded reliably and verified `GetParent == parent` and `GetWindow(GW_HWNDPREV) == overlay`.
2. **Always Prefer `Backends::DX12` + `PowerPreference::LowPower` on Windows**:
   - Passing `Backends::DX12 | Backends::VULKAN` caused `wgpu v31` to pick Vulkan instead of DX12, bypassing `Dx12SwapchainKind::DxgiFromVisual`.
   - Explicitly selecting `Backends::DX12` + `PowerPreference::LowPower` reliably chose the integrated `AMD Radeon 780M Graphics` GPU instead of waking the discrete `RTX 4070`, drastically reducing idle/desktop power consumption on hybrid laptops.
3. **`DxgiFromVisual` + `WS_EX_NOREDIRECTIONBITMAP` Is the Efficiency Winner (with Runtime Fallback)**:
   - Combining `Dx12SwapchainKind::DxgiFromVisual` (DirectComposition) with `WS_EX_NOREDIRECTIONBITMAP` avoids allocating a redundant GDI redirection bitmap in DWM (~8 MB saved per 1080p monitor, ~33 MB per 4K monitor) and aligns natively with 24H2's `Raised Desktop` composition model.
   - Because live Explorer `Progman` may still exhibit shell-specific quirks when icons are toggled or DWM restarts, `frame-tools` exposes `--child-style layered|dcomp` and `--presentation visual|hwnd` so Case B and Case C remain one flag away during manual desktop verification (`docs/MANUAL_TESTS.md`).
4. **`wgpu` `Suboptimal` Texture Lifecycle Bug Caught Early**:
   - Calling `surface.configure` immediately upon receiving `CurrentSurfaceTexture::Suboptimal(tex)` invalidates `tex` and causes `create_view` to panic. The surface must be reconfigured **after** `queue.present(tex)` completes.
