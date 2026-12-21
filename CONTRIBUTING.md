# Contributing to frame-rust

Contributions, bug reports, and rendering fixes are welcome.

## Development Setup

- **OS:** Windows 10 or Windows 11 (x64)
- **Toolchain:** Stable Rust (edition 2024) + MSVC Build Tools
- **Run checks:**

```powershell
cargo xtask ci
```

`cargo xtask ci` runs formatting (`cargo fmt --all -- --check`), strict Clippy (`--workspace --all-targets -- -D warnings`), and the full workspace test suite (`cargo test --workspace`). Pull requests should pass all three checks.

## Important Rules

- **Clean-room implementations only:** Do not copy or port code from GPL-licensed projects (such as `linux-wallpaperengine`) or disassemble/patch third-party binaries. `frame-rust` is dual-licensed under `MIT OR Apache-2.0`.
- **No copyrighted assets:** Never commit Wallpaper Engine assets, default shaders, Workshop wallpapers, or proprietary SDK binaries to git. Keep local test fixtures inside gitignored directories.
- **Unsafe & Win32 hygiene:** Every `unsafe` block must include a `// SAFETY:` comment explaining its invariants (enforced by Clippy). Wrap Win32/COM handles in RAII types with `Drop`.
- **Keep PRs focused:** One fix or feature per PR makes review much faster. For visual or UI changes, include a before/after screenshot if possible.
