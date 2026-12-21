# Windows Desktop Embedding Research (Windows 10 & Windows 11 24H2)

This document details how to embed per-monitor rendering windows behind Windows desktop icons across Windows 10 and Windows 11 (including the breaking composition changes introduced in **Windows 11 24H2 / Build 26100+**), along with multi-monitor geometry, Per-Monitor V2 DPI scaling, input forwarding, and known pitfalls.

> **Clean-Room Note**: Both Lively Wallpaper (`rocksdanister/lively`) and Wallpaper Engine are studied strictly at the Win32 architectural level (documented APIs, public issues, and community analyses). No GPL code from Lively is copied or translated.

---

## 1. The Evolution of the Windows Desktop Window Hierarchy

### 1.1 Classic Windows 10 & Windows 11 (21H2–23H2) Behavior
Historically (popularized by Gerald Degeneve's CodeProject article *"Draw Behind Desktop Icons in Windows 8+"* and used by Wallpaper Engine, Lively Wallpaper, and Rainmeter), the desktop window stack behaves as follows:

1. At boot, `explorer.exe` owns a top-level `Progman` window (`Program Manager`) which contains `SHELLDLL_DefView` (hosting the `SysListView32` desktop icon grid).
2. Sending the undocumented message `0x052C` (`WM_SPAWN_WORKER`) via `SendMessageTimeoutW(progman, 0x052C, 0xD, 0x1, SMTO_NORMAL, 1000, ...)` (or `0, 0` on older builds) tells Explorer to spawn a top-level `WorkerW` window behind the desktop icons to separate the wallpaper transition surface from `SHELLDLL_DefView`.
3. After `0x052C`, enumerating top-level windows with `EnumWindows` reveals:
   - A top-level `WorkerW` (or `Progman`) that is the parent of `SHELLDLL_DefView`.
   - Immediately behind it in Z-order (`FindWindowExW(None, hwnd_with_defview, "WorkerW", None)`), an empty top-level `WorkerW` window representing the wallpaper layer.
4. Calling `SetParent(my_hwnd, wallpaper_workerw)` places `my_hwnd` behind desktop icons and above the static wallpaper.

### 1.2 Breaking Changes in Windows 11 24H2 (Build 26100+) — "Raised Desktop"
Starting in Windows 11 Insider Build 26xxx and shipping in **Windows 11 24H2**, Microsoft refactored Explorer's desktop composition to support HDR wallpapers and reduce GDI redirection overhead (tracked heavily in Lively Wallpaper issues `#2074`, `#2464`, `#2486`, and community Win32 investigations):

- **`Progman` uses `WS_EX_NOREDIRECTIONBITMAP`**: `Progman` no longer holds a standard GDI redirection surface.
- **No separate top-level `WorkerW` sibling for wallpaper**: Sending `0x052C` puts the desktop into its **"Raised Desktop"** state, where **both** `SHELLDLL_DefView` and the wallpaper `WorkerW` become **direct child windows of `Progman`** instead of top-level siblings:
  ```text
  Progman (WS_EX_NOREDIRECTIONBITMAP)
  ├── SHELLDLL_DefView (WS_EX_LAYERED, transparent except icons/selection)
  │   └── SysListView32 (FolderView — desktop icons)
  └── WorkerW (child of Progman, renders the system wallpaper)
  ```
- **Why legacy apps broke**:
  - `FindWindowExW(None, hwnd, "WorkerW", None)` searches top-level windows and either returns `NULL` or returns an unrelated `WorkerW`, causing wallpapers to vanish, cover desktop icons, or trigger endless Explorer refresh/flashing loops.
  - Reparenting a plain child window directly into `WorkerW` or `Progman` without `WS_EX_LAYERED` causes composition/clipping issues under DWM on 24H2 because `Progman` has `WS_EX_NOREDIRECTIONBITMAP` and expects layered/DirectComposition-compatible child surfaces.

---

## 2. Recommended Embedding Strategy (Dual-Path Auto-Detection)

We recommend implementing a **runtime hierarchy probe** inside `frame-desktop-host` that detects whether the host OS uses the **24H2 Raised Desktop child-of-`Progman` hierarchy** or the **classic sibling `WorkerW` hierarchy**, rather than relying solely on OS build-number checks (which can be misled by Explorer patches or compatibility shims).

### 2.1 Primary Approach (Windows 11 24H2+ Raised Desktop + Classic Fallback)
1. **Locate `Progman`**: `FindWindowW("Progman", None)`.
2. **Trigger worker/raised state**: Call `SendMessageTimeoutW(progman, 0x052C, 0xD, 0x1, SMTO_NORMAL, 1000, &mut result)` (with fallback retry using `wParam = 0, lParam = 0` if needed).
3. **Probe hierarchy dynamically**:
   - **Check Path A (24H2 Raised Desktop)**:
     - Check if `SHELLDLL_DefView` is a direct child of `Progman`: `let defview = FindWindowExW(progman, None, "SHELLDLL_DefView", None)`.
     - Check if a child `WorkerW` exists under `Progman`: `let child_workerw = FindWindowExW(progman, None, "WorkerW", None)`.
     - Also check `GetWindowLongPtrW(progman, GWL_EXSTYLE)` for `WS_EX_NOREDIRECTIONBITMAP`.
     - If `defview` and `child_workerw` are direct children of `Progman` (24H2 layout):
       - Ensure our wallpaper window has `WS_CHILD` (after `SetParent`) and `WS_EX_LAYERED` (with `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)` or DirectComposition swapchain) and `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`.
       - Call `SetParent(hwnd, progman)`.
       - Position strictly **below `SHELLDLL_DefView`** and **above the background `WorkerW`** using:
         `SetWindowPos(hwnd, defview, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW)`
         (Passing `defview` as `hWndInsertAfter` places `hwnd` immediately behind `SHELLDLL_DefView` in Z-order!)
   - **Check Path B (Classic Windows 10 / Windows 11 ≤23H2)**:
     - Enumerate top-level windows via `EnumWindows` to find the top-level window owning `SHELLDLL_DefView`, then locate the next top-level `WorkerW` via `FindWindowExW(None, owner_hwnd, "WorkerW", None)`.
     - Strip top-level styles (`WS_POPUP`, `WS_CAPTION`, `WS_THICKFRAME`), add `WS_CHILD`, and call `SetParent(hwnd, workerw)`.
     - Position inside `workerw` client coordinates via `SetWindowPos`.

### 2.2 Named Fallback Strategy
If the Raised Desktop `SetParent(progman) + SetWindowPos(behind defview)` path fails on an unusual Windows build (for example, if icons are hidden and `SHELLDLL_DefView` is absent or detached, as seen in Lively issue `#2464`):
- **Fallback 1 (Child `WorkerW` parent)**: If `child_workerw` exists under `Progman`, attempt `SetParent(hwnd, child_workerw)` with `WS_EX_LAYERED`.
- **Fallback 2 (Unparented Desktop-Bottom Band / Diagnostic Mode)**: Keep a borderless `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` window pinned with `HWND_BOTTOM` (intercepting `WM_WINDOWPOSCHANGING` to stay at `HWND_BOTTOM`). Note that `HWND_BOTTOM` sits *above* desktop icons when icons are clicked or `Win+D` is pressed, so this is strictly a degraded diagnostic fallback (with a visible warning to the user), not a parity replacement.

### 2.3 Empirical Verification Required in Phase 1
- **Uncertainty #1 (wgpu DXGI swapchain + `WS_EX_LAYERED` on 24H2)**: On 24H2, combining `WS_EX_LAYERED` with a flip-model DXGI swapchain (`DXGI_SWAP_EFFECT_FLIP_DISCARD`) can behave differently depending on whether `CreateSwapChainForHwnd` vs `CreateSwapChainForComposition` (DirectComposition) is used. We must test `wgpu` on the owner's actual Windows 11 machine in Phase 1 and verify whether `WS_EX_LAYERED` + `LWA_ALPHA` works directly with `wgpu` or if `WS_EX_NOREDIRECTIONBITMAP` + `CreateSwapChainForComposition` (supported by `wgpu` via `SurfaceTargetUnsafe::CompositionVisual` / raw window handle) is needed.
- **Uncertainty #2 (Hidden desktop icons on 24H2)**: Lively issue `#2464` reported failures when "Show desktop icons" is unchecked. We must explicitly test this toggle during Phase 1 manual testing.

---

## 3. Multi-Monitor Geometry & Per-Monitor DPI Scaling

### 3.1 DPI Awareness
- Declare **Per-Monitor V2 DPI Awareness** at startup (via application manifest `<dpiAwareness>PerMonitorV2</dpiAwareness>` AND early call to `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` before creating any window).
- Never use DPI-virtualized coordinates; all monitor rectangles and swapchain dimensions must be in **physical pixels**.

### 3.2 Coordinate Space Translation (Critical Pitfall!)
Windows' virtual desktop coordinate system can have **negative `x` or `y` coordinates** whenever a secondary monitor is positioned to the left of or above the primary monitor.
- `EnumDisplayMonitors` + `GetMonitorInfoW` returns each monitor's `rcMonitor` in **virtual screen coordinates** (where `(0, 0)` is the top-left of the primary monitor).
- However, once our wallpaper window is a **child** of `Progman` or `WorkerW`, `SetWindowPos` expects **parent client coordinates**, where `(0, 0)` corresponds to the top-left of the virtual desktop (`SM_XVIRTUALSCREEN`, `SM_YVIRTUALSCREEN`) — NOT the primary monitor's `(0, 0)`!
- **Correct conversion**: Always map the monitor's `RECT` using `MapWindowPoints(HWND_DESKTOP, parent_hwnd, ...)` (or subtract `GetWindowRect(parent_hwnd)`'s `left`/`top`). Failing to do this shifts every wallpaper off-screen whenever a monitor is placed left of the primary display.

### 3.3 One Window Per Monitor vs Single Spanning Window
We will create **one window per active monitor** (`HMONITOR` / device name `\\.\DISPLAYn`):
- Allows independent wallpaper types per monitor (e.g., video on Monitor 1, scene on Monitor 2, web on Monitor 3).
- Allows independent pause/resume per monitor (e.g., pause only the monitor running a fullscreen game, while keeping other monitors alive).
- Avoids GPU max-texture-size limits on wide 3×4K setups and cleanly handles mixed DPI scales and mixed refresh rates.

### 3.4 Monitor Hotplug & Explorer Restart Recovery
- Listen for `WM_DISPLAYCHANGE` and `WM_DPICHANGED` on a dedicated hidden top-level message-only/observer window (note: child windows behind `Progman` may not reliably receive top-level broadcasts, so a dedicated hidden top-level window is essential!).
- Register `RegisterWindowMessageW("TaskbarCreated")` on that same top-level observer window: when `explorer.exe` crashes or restarts, Windows broadcasts `TaskbarCreated`. Upon receiving it, `desktop-host` re-runs the `Progman`/`WorkerW` probe and re-attaches all monitor windows cleanly.
- On clean exit, destroy all child wallpaper windows and trigger a desktop refresh (`SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, NULL, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)` or `RedrawWindow` / `InvalidateRect` on `Progman`/`WorkerW`) so no stale frame remains painted.

---

## 4. Mouse & Keyboard Input Forwarding Behind Desktop Icons

Because `SHELLDLL_DefView` (`SysListView32`) sits in front of our wallpaper windows, Windows sends all pointer/click messages to the desktop icon layer, never directly to our embedded windows.

### 4.1 Forwarding Strategy
Following the pattern established by Wallpaper Engine and Lively Wallpaper (`RawInputMsgWindow`):
1. **Use Raw Input (`RegisterRawInputDevices` with `RIDEV_INPUTSINK`)** on our hidden top-level message window rather than `WH_MOUSE_LL` where possible:
   - `WH_MOUSE_LL` runs synchronously on every mouse event system-wide and can cause cursor stutter if the app stalls (or Windows silently removes the hook after `LowLevelHooksTimeout`).
   - `WM_INPUT` (`RIDEV_INPUTSINK`) is asynchronous, does not block system cursor movement, and requires no DLL injection.
   - Use `GetCursorPos` (or raw input coordinates) to resolve the cursor position in virtual screen space and identify which monitor window it intersects.
2. **Focus / Occlusion Guard (Prevent Click-Through Bugs)**:
   - Only forward mouse **clicks** (`WM_LBUTTONDOWN`/`UP`, etc.) and **wheel** events when the desktop itself is the active/top window under the cursor (`WindowFromPoint` resolves to `SysListView32`, `SHELLDLL_DefView`, `WorkerW`, or `Progman`, AND the cursor is not over a desktop icon — optionally checked or configurable as "mouse move only" vs "full desktop interaction").
   - Forward **mouse movement** (`WM_MOUSEMOVE`) either only when desktop is visible or globally (Wallpaper Engine offers a setting for mouse parallax even while apps are open, pausing when fullscreen).
   - Always send synthetic `WM_LBUTTONUP` / reset pressed state if focus shifts away from the desktop to prevent stuck-button bugs (like Lively issue `#3322`).
3. **Coordinate Mapping**: Convert virtual screen `(x, y)` to monitor-local `(x - rcMonitor.left, y - rcMonitor.top)` and forward either directly into our scene/render input state (for `frame-render`) or via `PostMessageW` / WebView2 input APIs (for `frame-web` and application wallpapers).

---

## 5. Fullscreen Detection, Battery Saver & Idle Power

Design hooks in `frame-desktop-host` from Phase 1:
- **Fullscreen Detection**: Combine `SHQueryUserNotificationState` (`QUNS_BUSY`, `QUNS_RUNNING_D3D_FULL_SCREEN`, `QUNS_PRESENTATION_MODE`) with per-monitor foreground window inspection (`GetForegroundWindow` + `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)` compared against `MonitorFromWindow`'s `rcMonitor`, filtering out `Progman`, `WorkerW`, `SHELLDLL_DefView`, and cloaked UWP windows via `DWMWA_CLOAKED`). Per-monitor checks allow pausing *only* the monitor occupied by a borderless fullscreen game!
- **Battery Saver / Power Events**: Listen to `WM_POWERBROADCAST` (`PBT_POWERSETTINGCHANGE` with `GUID_POWER_SAVING_STATUS` / `GetSystemPowerStatus` -> `SystemStatusFlag == 1`) and `WM_WTSSESSION_CHANGE` (`WTS_SESSION_LOCK` / `WTS_SESSION_UNLOCK`) to pause rendering while locked or on Battery Saver.

---

## 6. Known Pitfalls Summary

| Pitfall | Cause | Mitigation |
|---|---|---|
| Wallpaper covers desktop icons or vanishes on Win 11 24H2 | `Progman` uses `WS_EX_NOREDIRECTIONBITMAP`; `WorkerW` is child of `Progman`, not sibling | Probe `Progman` children dynamically; parent to `Progman` with `WS_EX_LAYERED` behind `SHELLDLL_DefView` |
| Wallpaper disappears on `Win+D` | Window not properly parented inside `Progman`/`WorkerW` | Verify `WS_CHILD` style + `SetParent` + `WS_EX_NOACTIVATE` |
| Offset/clipped wallpaper on multi-monitor | Using screen coords instead of parent client coords with negative left/top monitors | Always transform monitor rects via `MapWindowPoints(HWND_DESKTOP, parent, ...)` |
| Blurry or quarter-sized rendering | Missing `PerMonitorV2` DPI awareness | Set manifest + `SetProcessDpiAwarenessContext` before any Win32 UI call |
| Stuck mouse cursor lag | Using blocking `WH_MOUSE_LL` on a busy render thread | Prefer async `WM_INPUT` (`RIDEV_INPUTSINK`) on dedicated UI/message thread |
| Orphaned/black wallpaper after Explorer restart | `explorer.exe` destroys old `Progman`/`WorkerW` | Listen for `TaskbarCreated` message and re-embed |
| Stale frozen frame after app exits | DWM caches last painted frame on `WorkerW` | Destroy child windows and force desktop wallpaper refresh on exit |

---

## 7. Sources
- Gerald Degeneve, *Draw Behind Desktop Icons in Windows 8+*, CodeProject: https://www.codeproject.com/Articles/856020/Draw-Behind-Desktop-Icons-in-Windows-plus
- Lively Wallpaper Windows 11 24H2 investigation & tracking issues:
  - https://github.com/rocksdanister/lively/issues/2074
  - https://github.com/rocksdanister/lively/issues/2464
  - https://github.com/rocksdanister/lively/issues/2486
  - https://github.com/rocksdanister/lively/issues/2537
- Lively Wallpaper mouse input forwarding discussions:
  - https://github.com/rocksdanister/lively/issues/3042
  - https://github.com/rocksdanister/lively/issues/3322
- Microsoft Learn Win32 documentation:
  - `SetProcessDpiAwarenessContext`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocessdpiawarenesscontext
  - `RegisterRawInputDevices`: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerrawinputdevices
  - `SHQueryUserNotificationState`: https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shqueryusernotificationstate
  - `DwmGetWindowAttribute` (`DWMWA_CLOAKED`, `DWMWA_EXTENDED_FRAME_BOUNDS`): https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute
