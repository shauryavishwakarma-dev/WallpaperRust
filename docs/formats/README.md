# Clean-Room Format Specifications

All binary and structured file format specifications used for implementation belong in this directory, written **strictly in our own words** before corresponding code is written in `crates/pkg` or `crates/scene`.

## Rules
1. Study public documentation, community specs, and reference projects (respecting licenses recorded in `docs/research/licenses.md`).
2. Never copy or translate code from GPL-licensed projects (such as `linux-wallpaperengine`).
3. Document byte layouts, endianness, magic strings, version differences, compression flags, and edge cases here first (e.g., `pkg-v1-v2.md`, `tex-format.md`, `scene-json.md`).
4. Verify every documented assumption against real fixture files in `tests/fixtures/` using unit tests and `frame-tools`.
