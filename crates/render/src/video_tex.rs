//! Native Windows Media Foundation decoder for embedded MP4 `.tex` video textures
//! (`TEXB0004` with `is_video_mp4 == true`).
//!
//! Uses built-in OS Media Foundation (`IMFSourceReader` + `MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING`)
//! reading directly from an in-memory COM `IStream` (`SHCreateMemStream`) — zero external DLLs,
//! zero temporary files, and hardware-accelerated H.264/HEVC decoding on Windows 10/11.

#[cfg(target_os = "windows")]
mod imp {
    use std::cell::RefCell;

    use windows::Win32::Media::MediaFoundation::{
        IMF2DBuffer, IMFAttributes, IMFSourceReader, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
        MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
        MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION,
        MFCreateAttributes, MFCreateMFByteStreamOnStream, MFCreateMediaType,
        MFCreateSourceReaderFromByteStream, MFMediaType_Video, MFSTARTUP_LITE, MFShutdown,
        MFStartup, MFVideoFormat_RGB32,
    };
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::SHCreateMemStream;
    use windows::core::{GUID, Interface};

    /// RAII guard for COM + Media Foundation lifetime on the decoder's owning thread.
    struct MfLifetimeGuard {
        com_initialized: bool,
        mf_started: bool,
    }

    impl MfLifetimeGuard {
        fn init() -> Result<Self, String> {
            // SAFETY: `CoInitializeEx` initializes COM on the current thread (tolerating `RPC_E_CHANGED_MODE`).
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let com_initialized = hr.is_ok();
            // SAFETY: `MFStartup(MF_VERSION, MFSTARTUP_LITE)` initializes Windows Media Foundation.
            unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }
                .map_err(|e| format!("MFStartup failed: {e}"))?;
            Ok(Self {
                com_initialized,
                mf_started: true,
            })
        }
    }

    impl Drop for MfLifetimeGuard {
        fn drop(&mut self) {
            if self.mf_started {
                // SAFETY: Paired with `MFStartup` on the same thread/process.
                unsafe {
                    let _ = MFShutdown();
                }
            }
            if self.com_initialized {
                // SAFETY: Paired with successful `CoInitializeEx`.
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct VideoTexState {
        reader: IMFSourceReader,
        stride: i32,
        frame_duration: f32,
        next_decode_time: f32,
        rgba_scratch: Vec<u8>,
    }

    /// Looping in-memory MP4 video texture decoder backed by Windows Media Foundation.
    pub struct VideoTexturePlayer {
        width: u32,
        height: u32,
        state: RefCell<VideoTexState>,
        // Dropped last so `IMFSourceReader` releases BEFORE `MFShutdown`.
        _mf: MfLifetimeGuard,
    }

    impl VideoTexturePlayer {
        /// Initializes an in-memory Media Foundation reader from raw MP4 bytes and decodes the
        /// initial frame `(width, height, rgba_pixels)` ready for GPU texture upload.
        pub fn from_mp4_bytes(mp4_bytes: &[u8]) -> Result<(Self, Vec<u8>), String> {
            if mp4_bytes.len() < 16 {
                return Err("MP4 buffer too small".to_string());
            }
            let mf = MfLifetimeGuard::init()?;

            // SAFETY: `SHCreateMemStream` copies `mp4_bytes` into a COM-refcounted memory `IStream`.
            let istream = unsafe { SHCreateMemStream(Some(mp4_bytes)) }
                .ok_or_else(|| "SHCreateMemStream returned null".to_string())?;
            // SAFETY: `istream` is a valid COM `IStream`.
            let byte_stream = unsafe { MFCreateMFByteStreamOnStream(&istream) }
                .map_err(|e| format!("MFCreateMFByteStreamOnStream failed: {e}"))?;

            let mut attrs: Option<IMFAttributes> = None;
            // SAFETY: Allocates an `IMFAttributes` container for source reader flags.
            unsafe { MFCreateAttributes(&mut attrs, 1) }
                .map_err(|e| format!("MFCreateAttributes failed: {e}"))?;
            let attrs = attrs.ok_or_else(|| "MFCreateAttributes returned None".to_string())?;
            // SAFETY: Enables Media Foundation color-space conversion (NV12/YUV -> RGB32).
            unsafe { attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1) }
                .map_err(|e| format!("SetUINT32(ENABLE_VIDEO_PROCESSING) failed: {e}"))?;

            // SAFETY: Creates the synchronous `IMFSourceReader` over the in-memory MP4 byte stream.
            let reader = unsafe { MFCreateSourceReaderFromByteStream(&byte_stream, &attrs) }
                .map_err(|e| format!("MFCreateSourceReaderFromByteStream failed: {e}"))?;

            let stream_idx = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            // SAFETY: Configures output type to uncompressed 32-bit `MFVideoFormat_RGB32` (BGRX8).
            let out_type = unsafe { MFCreateMediaType() }
                .map_err(|e| format!("MFCreateMediaType failed: {e}"))?;
            // SAFETY: Sets major type to Video and subtype to RGB32.
            unsafe {
                out_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|e| format!("SetGUID(MAJOR_TYPE) failed: {e}"))?;
                out_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                    .map_err(|e| format!("SetGUID(SUBTYPE) failed: {e}"))?;
                reader
                    .SetCurrentMediaType(stream_idx, None, &out_type)
                    .map_err(|e| format!("SetCurrentMediaType(RGB32) failed: {e}"))?;
            }

            // SAFETY: Queries resolved output frame size from the configured `IMFMediaType`.
            let cur_type = unsafe { reader.GetCurrentMediaType(stream_idx) }
                .map_err(|e| format!("GetCurrentMediaType failed: {e}"))?;
            // SAFETY: `cur_type` is a valid COM `IMFMediaType` queried above.
            let packed_size = unsafe { cur_type.GetUINT64(&MF_MT_FRAME_SIZE) }
                .map_err(|e| format!("GetUINT64(FRAME_SIZE) failed: {e}"))?;
            let width = ((packed_size >> 32) as u32).clamp(1, 4096);
            let height = ((packed_size & 0xFFFF_FFFF) as u32).clamp(1, 4096);

            // SAFETY: `cur_type` is a valid COM `IMFMediaType`; missing stride falls back to `width * 4`.
            let stride = unsafe { cur_type.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
                .map(|v| v as i32)
                .unwrap_or((width * 4) as i32);
            // SAFETY: `cur_type` is a valid COM `IMFMediaType`; missing frame rate falls back to 30 FPS.
            let frame_duration = unsafe { cur_type.GetUINT64(&MF_MT_FRAME_RATE) }
                .ok()
                .and_then(|packed| {
                    let num = (packed >> 32) as u32;
                    let den = (packed & 0xFFFF_FFFF) as u32;
                    if num > 0 && den > 0 {
                        Some((den as f32 / num as f32).clamp(1.0 / 120.0, 0.5))
                    } else {
                        None
                    }
                })
                .unwrap_or(1.0 / 30.0);

            let mut rgba_scratch = vec![0u8; (width as usize) * (height as usize) * 4];
            let mut state = VideoTexState {
                reader,
                stride,
                frame_duration,
                next_decode_time: frame_duration,
                rgba_scratch: Vec::new(),
            };
            let _ = decode_next_frame_into(
                &mut state.reader,
                width,
                height,
                &mut state.stride,
                &mut rgba_scratch,
            );
            let first_frame = rgba_scratch.clone();
            state.rgba_scratch = rgba_scratch;

            Ok((
                Self {
                    width,
                    height,
                    state: RefCell::new(state),
                    _mf: mf,
                },
                first_frame,
            ))
        }

        /// Video frame width in pixels.
        #[must_use]
        pub const fn width(&self) -> u32 {
            self.width
        }

        /// Video frame height in pixels.
        #[must_use]
        pub const fn height(&self) -> u32 {
            self.height
        }

        /// Advances the embedded video stream when `time_sec` crosses the next frame interval and
        /// uploads the freshly decoded RGBA8 frame to `texture`.
        pub fn advance_and_upload(
            &self,
            queue: &wgpu::Queue,
            texture: &wgpu::Texture,
            time_sec: f32,
        ) {
            let mut st = self.state.borrow_mut();
            if time_sec < st.next_decode_time {
                return;
            }
            // Advance deadline cleanly without burst-decoding if the wallpaper was paused.
            let fd = st.frame_duration;
            st.next_decode_time = (st.next_decode_time + fd).max(time_sec + fd * 0.5);

            let VideoTexState {
                reader,
                stride,
                rgba_scratch,
                ..
            } = &mut *st;
            if decode_next_frame_into(reader, self.width, self.height, stride, rgba_scratch) {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    rgba_scratch,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(self.width * 4),
                        rows_per_image: Some(self.height),
                    },
                    wgpu::Extent3d {
                        width: self.width,
                        height: self.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
    }

    fn decode_next_frame_into(
        reader: &mut IMFSourceReader,
        width: u32,
        height: u32,
        stride: &mut i32,
        out_rgba: &mut [u8],
    ) -> bool {
        let stream_idx = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let mut rewound = false;
        for _attempt in 0..6 {
            let mut flags = 0u32;
            let mut sample = None;
            // SAFETY: Synchronous `ReadSample` call with valid output pointers.
            if unsafe {
                reader.ReadSample(
                    stream_idx,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )
            }
            .is_err()
            {
                return false;
            }
            if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
                // Re-query the negotiated row stride when H.264/HEVC decoders update output alignment
                // on the first sample (e.g., non-16-aligned widths like `3000px` padded to `3008px`).
                // SAFETY: `reader` is a valid initialized `IMFSourceReader`.
                if let Ok(cur_type) = unsafe { reader.GetCurrentMediaType(stream_idx) } {
                    // SAFETY: `cur_type` is a valid COM `IMFMediaType` queried above.
                    if let Ok(new_stride) = unsafe { cur_type.GetUINT32(&MF_MT_DEFAULT_STRIDE) } {
                        *stride = new_stride as i32;
                    }
                }
            }
            if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                if !rewound {
                    rewound = true;
                    let zero_pos = PROPVARIANT::from(0i64);
                    let guid_null = GUID::zeroed();
                    // SAFETY: Rewinds the stream to timestamp 0 for seamless looping.
                    if unsafe { reader.SetCurrentPosition(&guid_null, &zero_pos) }.is_ok() {
                        continue;
                    }
                }
                return false;
            }
            let Some(sample) = sample else {
                continue;
            };
            // Prefer `GetBufferByIndex(0)` -> `IMF2DBuffer::Lock2D` BEFORE `ConvertToContiguousBuffer`
            // so Media Foundation gives us the exact native 2D surface pitch (including non-16-aligned
            // widths like `3000px` padded to `3008px` or negative bottom-up RGB32 surfaces).
            // SAFETY: `sample` is a valid COM `IMFSample` returned by `ReadSample`.
            let first_buf = unsafe { sample.GetBufferByIndex(0) };
            if let Ok(raw_buf) = first_buf
                && let Ok(buf2d) = raw_buf.cast::<IMF2DBuffer>()
            {
                let mut scanline0: *mut u8 = std::ptr::null_mut();
                let mut pitch: i32 = 0;
                // SAFETY: Locks 2D video buffer for read-only extraction; paired with `Unlock2D`.
                if unsafe { buf2d.Lock2D(&mut scanline0, &mut pitch) }.is_ok()
                    && !scanline0.is_null()
                {
                    let row_bytes = (width as usize) * 4;
                    let abs_pitch = pitch.unsigned_abs().max(row_bytes as u32) as usize;
                    let h = height as usize;
                    let copy_bytes = row_bytes.min(abs_pitch);
                    for y in 0..h {
                        // SAFETY: `scanline0` points to row 0; `pitch` (positive top-down or negative
                        // bottom-up) advances by `y * pitch` bytes within the locked 2D surface.
                        let row_ptr = unsafe { scanline0.offset((y as isize) * (pitch as isize)) };
                        // SAFETY: Locked 2D video buffer row is valid for at least `copy_bytes` bytes.
                        let src_row = unsafe { std::slice::from_raw_parts(row_ptr, copy_bytes) };
                        let dst_off = y * row_bytes;
                        let dst_row = &mut out_rgba[dst_off..dst_off + copy_bytes];
                        for (sp, dp) in src_row
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
                        {
                            dp[0] = sp[2];
                            dp[1] = sp[1];
                            dp[2] = sp[0];
                            dp[3] = 255;
                        }
                    }
                    // SAFETY: Paired with `Lock2D` above.
                    unsafe {
                        let _ = buf2d.Unlock2D();
                    }
                    return true;
                }
            }
            // SAFETY: Flattens the decoded frame into a contiguous buffer for lock/copy.
            let Ok(buf) = (unsafe { sample.ConvertToContiguousBuffer() }) else {
                return false;
            };
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let mut cur_len = 0u32;
            // SAFETY: Locks the contiguous buffer for read-only pixel extraction; paired with `Unlock`.
            if unsafe { buf.Lock(&mut ptr, None, Some(&mut cur_len)) }.is_err() || ptr.is_null() {
                return false;
            }
            let src_len = cur_len as usize;
            // SAFETY: `ptr` is valid for `src_len` bytes until `buf.Unlock()`.
            let src = unsafe { std::slice::from_raw_parts(ptr, src_len) };
            copy_bgrx_to_rgba(src, width, height, *stride, out_rgba);
            // SAFETY: Releases the lock acquired above.
            unsafe {
                let _ = buf.Unlock();
            }
            return true;
        }
        false
    }

    /// Converts a Windows Media Foundation `RGB32` (`BGRX`) surface (supporting both top-down and
    /// negative bottom-up strides) into tightly packed `RGBA8` with opaque alpha.
    pub(crate) fn copy_bgrx_to_rgba(
        src: &[u8],
        width: u32,
        height: u32,
        stride: i32,
        dst: &mut [u8],
    ) {
        let w = width as usize;
        let h = height as usize;
        let row_bytes = w * 4;
        let abs_stride = stride.unsigned_abs().max(row_bytes as u32) as usize;
        let bottom_up = stride < 0;

        for y in 0..h {
            let src_y = if bottom_up { h - 1 - y } else { y };
            let src_off = src_y.saturating_mul(abs_stride);
            let dst_off = y * row_bytes;
            if src_off + row_bytes > src.len() || dst_off + row_bytes > dst.len() {
                continue;
            }
            let srow = &src[src_off..src_off + row_bytes];
            let drow = &mut dst[dst_off..dst_off + row_bytes];
            for (sp, dp) in srow
                .as_chunks::<4>()
                .0
                .iter()
                .zip(drow.as_chunks_mut::<4>().0.iter_mut())
            {
                dp[0] = sp[2]; // R
                dp[1] = sp[1]; // G
                dp[2] = sp[0]; // B
                dp[3] = 255; // A
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub use imp::VideoTexturePlayer;

#[cfg(not(target_os = "windows"))]
mod imp_unix {
    use std::cell::RefCell;
    use std::io::Read;
    use std::path::PathBuf;
    use std::process::{Child, ChildStdout, Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    struct TempMp4File {
        path: PathBuf,
    }

    impl Drop for TempMp4File {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    struct UnixVideoTexState {
        child: Child,
        stdout: ChildStdout,
        frame_duration: f32,
        next_decode_time: f32,
        rgba_scratch: Vec<u8>,
    }

    impl Drop for UnixVideoTexState {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// Looping in-memory MP4 video texture decoder backed by `ffprobe` + `ffmpeg` on Linux.
    pub struct VideoTexturePlayer {
        width: u32,
        height: u32,
        state: RefCell<UnixVideoTexState>,
        _tmp_file: TempMp4File,
    }

    impl VideoTexturePlayer {
        /// Decodes the initial frame of an embedded MP4 `.tex` stream and prepares looping playback.
        pub fn from_mp4_bytes(mp4_bytes: &[u8]) -> Result<(Self, Vec<u8>), String> {
            if mp4_bytes.len() < 16 {
                return Err("MP4 buffer too small".to_string());
            }
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp_dir = std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let tmp_path = tmp_dir.join(format!("frame-rust-tex-{}-{seq}.mp4", std::process::id()));
            std::fs::write(&tmp_path, mp4_bytes)
                .map_err(|e| format!("failed to stage MP4 .tex payload: {e}"))?;
            let tmp_file = TempMp4File { path: tmp_path };

            let probe = Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=width,height,r_frame_rate",
                    "-of",
                    "csv=p=0",
                ])
                .arg(&tmp_file.path)
                .output()
                .map_err(|e| format!("ffprobe unavailable for MP4 .tex decoding: {e}"))?;

            if !probe.status.success() {
                return Err(format!(
                    "ffprobe rejected MP4 .tex stream: {}",
                    String::from_utf8_lossy(&probe.stderr).trim()
                ));
            }
            let line = String::from_utf8_lossy(&probe.stdout);
            let parts: Vec<&str> = line.trim().split(',').collect();
            if parts.len() < 2 {
                return Err(format!("unexpected ffprobe output: `{}`", line.trim()));
            }
            let width = parts[0]
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("invalid ffprobe width `{}`", parts[0]))?;
            let height = parts[1]
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("invalid ffprobe height `{}`", parts[1]))?;
            if width == 0 || height == 0 {
                return Err("zero-sized MP4 video texture".to_string());
            }

            let fps = parts
                .get(2)
                .and_then(|raw| {
                    let mut sp = raw.trim().split('/');
                    let num = sp.next()?.parse::<f32>().ok()?;
                    let den = sp.next().and_then(|d| d.parse::<f32>().ok()).unwrap_or(1.0);
                    (den > 0.0 && num > 0.0).then_some(num / den)
                })
                .unwrap_or(30.0)
                .clamp(1.0, 120.0);
            let frame_duration = 1.0 / fps;

            let mut child = Command::new("ffmpeg")
                .args(["-v", "error", "-stream_loop", "-1", "-i"])
                .arg(&tmp_file.path)
                .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("ffmpeg unavailable for MP4 .tex decoding: {e}"))?;

            let mut stdout = child
                .stdout
                .take()
                .ok_or_else(|| "ffmpeg stdout pipe missing".to_string())?;
            let frame_bytes = (width as usize) * (height as usize) * 4;
            let mut first_frame = vec![0u8; frame_bytes];
            stdout
                .read_exact(&mut first_frame)
                .map_err(|e| format!("failed reading initial MP4 .tex frame from ffmpeg: {e}"))?;

            Ok((
                Self {
                    width,
                    height,
                    state: RefCell::new(UnixVideoTexState {
                        child,
                        stdout,
                        frame_duration,
                        next_decode_time: frame_duration,
                        rgba_scratch: vec![0u8; frame_bytes],
                    }),
                    _tmp_file: tmp_file,
                },
                first_frame,
            ))
        }

        /// Video frame width in pixels.
        #[must_use]
        pub const fn width(&self) -> u32 {
            self.width
        }

        /// Video frame height in pixels.
        #[must_use]
        pub const fn height(&self) -> u32 {
            self.height
        }

        /// Advances the embedded video stream when `time_sec` crosses the next frame interval
        /// and uploads the freshly decoded RGBA8 frame to `texture`.
        pub fn advance_and_upload(
            &self,
            queue: &wgpu::Queue,
            texture: &wgpu::Texture,
            time_sec: f32,
        ) {
            let mut st = self.state.borrow_mut();
            if time_sec < st.next_decode_time {
                return;
            }
            let fd = st.frame_duration;
            st.next_decode_time = (st.next_decode_time + fd).max(time_sec + fd * 0.5);

            let UnixVideoTexState {
                stdout,
                rgba_scratch,
                ..
            } = &mut *st;
            if stdout.read_exact(rgba_scratch).is_ok() {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    rgba_scratch,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(self.width * 4),
                        rows_per_image: Some(self.height),
                    },
                    wgpu::Extent3d {
                        width: self.width,
                        height: self.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub use imp_unix::VideoTexturePlayer;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn converts_top_down_and_bottom_up_bgrx_to_rgba() {
        // 2x2 image: row 0 = blue/green in BGRX, row 1 = red/white
        let src = [
            255, 0, 0, 0, 0, 255, 0, 0, // row 0 (B=255, G=255)
            0, 0, 255, 0, 255, 255, 255, 0, // row 1 (R=255, white)
        ];
        let mut dst = vec![0u8; 16];
        imp::copy_bgrx_to_rgba(&src, 2, 2, 8, &mut dst);
        assert_eq!(&dst[0..4], &[0, 0, 255, 255]); // blue
        assert_eq!(&dst[8..12], &[255, 0, 0, 255]); // red

        // Negative stride flips vertical row order.
        let mut dst_flip = vec![0u8; 16];
        imp::copy_bgrx_to_rgba(&src, 2, 2, -8, &mut dst_flip);
        assert_eq!(&dst_flip[0..4], &[255, 0, 0, 255]); // red now at top
        assert_eq!(&dst_flip[8..12], &[0, 0, 255, 255]); // blue now at bottom
    }

    #[test]
    fn rejects_invalid_mp4_payload_without_panicking() {
        let res = VideoTexturePlayer::from_mp4_bytes(b"not-a-valid-mp4-stream-at-all");
        assert!(res.is_err());
    }
}
