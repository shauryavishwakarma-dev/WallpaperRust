# Clean-Room Specification: `.pkg` Archive Container

> **Clean-Room Origin**: Written in our own words from public format analyses and community documentation (see `docs/research/licenses.md`). No GPL source code was copied or translated.

---

## 1. Purpose & Endianness
Wallpaper Engine packs scene assets (`scene.json`, materials, shaders, models, particles, `.tex` textures, audio) into a flat binary container named `scene.pkg` (or mobile `.mpkg`). All multi-byte integers are **little-endian**.

---

## 2. Binary Layout (`PKGV####`, e.g. `PKGV0001`–`PKGV0020+`)

Empirically verified against real Steam Workshop `.pkg` archives (`PKGV0007`, `PKGV0020`): Wallpaper Engine increments the 4-digit ASCII version suffix across editor updates while keeping the identical length-prefixed header and entry table structure:

```text
+-------------------------------------------------------+
| Magic String (length-prefixed UTF-8)                  |
|   u32_le  magic_len       (expected: 8)               |
|   [u8]    magic_bytes     ("PKGV" + 4 ASCII digits)   |
+-------------------------------------------------------+
| Entry Table Header                                    |
|   u32_le  entry_count                                 |
+-------------------------------------------------------+
| Entry Table (repeated `entry_count` times)            |
|   u32_le  path_len                                    |
|   [u8]    path_utf8       (relative forward/backslash)|
|   u32_le  data_offset     (relative to data_base)     |
|   u32_le  data_length     (payload size in bytes)     |
+-------------------------------------------------------+
| Data Payload Section (starts immediately after table; |
|   `data_base = current stream offset`)                |
|   Raw file bytes at `data_base + entry.data_offset`   |
|   of length `entry.data_length`                       |
+-------------------------------------------------------+
```

---

## 3. Parsing Rules & Safety Invariants
1. **Bounded string reads**: Cap `magic_len <= 32` and `path_len <= 4096` before allocating so corrupted/malicious files cannot trigger out-of-memory allocations.
2. **Version check**: Accept `"PKGV0001"` and `"PKGV0002"` explicitly; return a structured `UnsupportedVersion(magic)` error for unknown magic strings instead of silently continuing.
3. **Bounds validation**: For every entry, compute `abs_start = data_base.checked_add(offset)` and `abs_end = abs_start.checked_add(length)` and verify `abs_end <= total_file_len`.
4. **Path normalization & traversal protection**:
   - Normalize `\` separators to `/` inside the in-memory virtual filesystem index.
   - Reject any entry path containing `..`, drive prefixes, or leading `/` when extracting to disk (`pkg-extract`) to prevent Zip-Slip / path traversal attacks.
5. **Zero-copy slicing**: Because the payload bytes are stored uncompressed at `data_base + offset`, an in-memory archive can return `&[u8]` slices directly with zero copying.

---

## 4. Items to Confirm Against Real Fixtures
- Confirm whether any real workshop `PKGV0002` files encountered in `tests/fixtures/scene/` use 64-bit offsets or any extra header bytes beyond `entry_count` (the parser checks exact magic and bounds and will immediately surface any structural mismatch).
