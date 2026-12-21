# Clean-Room Specification: `.tex` Texture Container

> **Clean-Room Origin**: Written in our own words from public format documentation and community analyses (see `docs/research/licenses.md`). No GPL source code was copied or translated.

---

## 1. Purpose & Endianness
Wallpaper Engine compiles scene textures, normal maps, masks, animated sprite sheets, and short embedded video textures into `.tex` binary containers. All multi-byte integers and floats are **little-endian**.

Each structural section starts with an **8-byte ASCII magic + 1 NUL terminator** (9 bytes total), such as `"TEXV0005\0"`.

---

## 2. Top-Level Section Sequence

```text
1. Version Magic      : 9 bytes  ("TEXV0005\0" — also accept "TEXV0001".."TEXV0004")
2. Image Info Header  : 9 bytes  ("TEXI0001\0") + header fields
3. Binary Container   : 9 bytes  ("TEXB0001\0" .. "TEXB0004\0") + images & mipmaps
4. Optional Sprites   : 9 bytes  ("TEXS0001\0" .. "TEXS0003\0") + frame table (only if IsGif / sprite flag set or EOF not reached)
```

---

## 3. Section 2: `TEXI0001` Header Fields

| Order | Type | Field | Description |
|---|---|---|---|
| 1 | `u32` | `format_id` | Pixel/compression format enum (see Section 5) |
| 2 | `u32` | `flags` | Bitmask (`TexFlags`, see Section 6) |
| 3 | `u32` | `texture_width` | Allocated GPU texture width (often padded to power-of-two or block multiple) |
| 4 | `u32` | `texture_height` | Allocated GPU texture height |
| 5 | `u32` | `image_width` | Visible source image width (crop to this when exporting PNG) |
| 6 | `u32` | `image_height` | Visible source image height |
| 7 | `u32` | `unk_int0` | Reserved/unknown metadata integer (preserved in diagnostics) |

---

## 4. Section 3: `TEXB` Image & Mipmap Container

### 4.1 Container Header by Version
All `TEXB` versions start with `image_count: u32` (number of images / frames stored; usually `1`, or `>1` for GIF/sprite frames).

- **`TEXB0001` / `TEXB0002`**: No extra container header fields before images.
- **`TEXB0003`**: Adds `free_image_format: i32` (`-1` = raw/DXT GPU pixels; `>= 0` = FreeImage encoded format such as `2` JPEG, `13` PNG, `25` GIF, `29` TIFF, `35` WebP, etc.).
- **`TEXB0004`**: Adds `free_image_format: i32` AND `is_video_mp4: u32` (`1` = embedded MP4 stream when `free_image_format == -1`).

### 4.2 Per-Image & Per-Mipmap Records
For each image `0..image_count`:
- `mipmap_count: u32`
- For each mipmap `0..mipmap_count`:
  - **Only for `TEXB0004` with `is_video_mp4 == 1`** (empirically verified against real `PKGV0022` / `TEXB0004` Workshop `.tex` files — when `is_video_mp4 == 0`, `TEXB0004` uses the exact same mipmap layout as `TEXB0003`!):
    - `param1: u32`, `param2: u32`
    - `condition_json`: NUL-terminated UTF-8 string
    - `param3: u32`
  - **Common fields (all versions)**:
    - `width: u32`, `height: u32`
    - **For `TEXB0002`, `TEXB0003`, `TEXB0004`**:
      - `is_lz4_compressed: u32` (`0` = raw, `1` = raw LZ4 block)
      - `decompressed_bytes: u32` (target uncompressed byte size when `is_lz4_compressed == 1`)
    - `byte_count: u32` (exact number of payload bytes stored in stream)
    - `payload: [u8; byte_count]`

When `is_lz4_compressed == 1`, decompress `payload` with standard **LZ4 raw block decompression** (`lz4_flex::block::decompress`) using `decompressed_bytes` as the exact output buffer size.

---

## 5. `TexFormat` Pixel Format Table

| `format_id` | Format Name | Bytes/Pixel or Block | `frame-pkg` PNG Decode Support |
|---|---|---|---|
| `0` | `RGBA8888` | 4 bytes/pixel (R, G, B, A) | **Supported** (direct copy) |
| `4` | `DXT5` (BC3) | 16 bytes / 4×4 block | **Supported** (clean-room BC3 block decoder) |
| `6` | `DXT3` (BC2) | 16 bytes / 4×4 block | **Supported** (clean-room BC2 block decoder) |
| `7` | `DXT1` (BC1) | 8 bytes / 4×4 block | **Supported** (clean-room BC1 block decoder) |
| `8` | `RG88` | 2 bytes/pixel (R, G) | **Supported** (expanded to RGBA `(R, G, 0, 255)` or `(R, R, R, G)` when flagged) |
| `9` | `R8` | 1 byte/pixel (R) | **Supported** (expanded to grayscale RGBA `(R, R, R, 255)`) |
| Other IDs (e.g., BC7, ETC2, ASTC, RG16F, RGBA16F) | `Unknown(u32)` | Varies | **Explicitly reported as Unsupported** — never silently ignored! |

---

## 6. `TexFlags` Bitmask

| Bit | Mask | Meaning |
|---|---|---|
| 0 | `0x01` | `NO_INTERPOLATION` (nearest-neighbor sampling) |
| 1 | `0x02` | `CLAMP_UVS` (clamp texture coordinates instead of wrap) |
| 2 | `0x04` | `IS_GIF` (animated sprite/frame sequence, expects `TEXS` block) |
| 3 | `0x08` | `PLACEHOLDER` |
| 4 | `0x10` | `IS_VIDEO_TEXTURE` (MP4-backed texture) |
| 5 | `0x20` | `SRGB` (linear/sRGB hint) |
| 6 | `0x40` | `IS_3D_TEXTURE` (volumetric texture) |

All unknown flag bits are preserved raw in `flags_raw: u32` and surfaced by diagnostics.

---

## 7. Section 4: Optional `TEXS` Sprite Sheet Frame Info

Present after `TEXB` when `IS_GIF` is set (or bytes remain beginning with `"TEXS"`):
- Magic: `"TEXS0001\0"`, `"TEXS0002\0"`, or `"TEXS0003\0"`
- `frame_count: u32`
- If `TEXS0003`: `gif_width: u32`, `gif_height: u32`
- Repeated `frame_count` times:
  - `image_id: u32`
  - `frame_time: f32` (seconds)
  - For `TEXS0001`: `x, y, width, width_y, height_x, height` as `i32`
  - For `TEXS0002` / `TEXS0003`: `x, y, width, width_y, height_x, height` as `f32`

---

## 8. Uncertainties to Verify Against Real Fixtures
1. Exact `TEXB0004` mipmap header prefix (`param1`, `param2`, `condition_json`, `param3`) on real modern Steam Workshop `.tex` files.
2. Whether any workshop `.tex` files use newer `format_id` integers (such as BC7 or R16F/RGBA16F) — our decoder explicitly reports `UnsupportedFormat(id)` rather than silently producing garbage pixels.
3. Exact FreeImage format IDs encountered in `TEXB0003`/`TEXB0004` embedded-image textures (we detect standard PNG/JPEG/GIF/WebP by both `free_image_format` AND magic bytes!).
