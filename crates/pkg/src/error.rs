//! Error types for `.pkg` and `.tex` parsing and decoding.

use std::fmt;
use std::path::PathBuf;

/// Errors returned by `frame-pkg` parsers and texture decoders.
#[derive(Debug)]
pub enum PkgError {
    /// I/O failure reading/writing files.
    Io {
        /// File path involved.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// Unexpected end of binary input while reading `context`.
    UnexpectedEof {
        /// Field or section being parsed.
        context: &'static str,
        /// Byte offset where the read failed.
        offset: usize,
    },
    /// Invalid UTF-8 encountered in a header or path string.
    InvalidUtf8 {
        /// Context describing the string field.
        context: &'static str,
    },
    /// String or payload length exceeded safety cap or file bounds.
    OutOfBounds {
        /// Field or entry name.
        context: String,
    },
    /// Unsupported `.pkg` magic version string.
    UnsupportedPkgVersion(String),
    /// Unsupported `.tex` section magic (`TEXV*`, `TEXI*`, `TEXB*`, `TEXS*`).
    UnsupportedTexMagic {
        /// Expected section prefix (e.g. `"TEXV"`, `"TEXI"`, `"TEXB"`, `"TEXS"`).
        expected: &'static str,
        /// Actual magic string found.
        found: String,
    },
    /// Texture pixel format ID is not yet supported for CPU/PNG decoding.
    UnsupportedTexFormat {
        /// Raw numeric format ID from `TEXI0001`.
        format_id: u32,
    },
    /// `.tex` contains an embedded MP4 video stream (`TEXB0004` `is_video_mp4 = 1`)
    /// rather than a static image.
    EmbeddedVideoTexture,
    /// LZ4 block decompression failed.
    Lz4Decompress(String),
    /// Embedded standard image decoding or PNG writing failed.
    ImageCodec(String),
    /// Archive entry path attempted directory traversal or was empty.
    UnsafeEntryPath(String),
    /// Requested image or mipmap index does not exist in `.tex`.
    MissingImageData(&'static str),
    /// Unsupported `.mdl` section magic (`MDLV*`, `MDLS*`, `MDLA*`).
    UnsupportedMdlMagic {
        /// Expected section prefix (e.g. `"MDLV"`, `"MDLS"`, `"MDLA"`).
        expected: &'static str,
        /// Actual magic string found.
        found: String,
    },
    /// `.mdl` submesh declares unrecognized vertex attribute bitmask flags.
    UnsupportedMdlVertexFlags {
        /// Full vertex declaration bitmask.
        flags: u32,
        /// Unknown bits not in the documented attribute set.
        unknown_bits: u32,
    },
}

impl fmt::Display for PkgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "I/O error on `{}`: {source}", path.display()),
            Self::UnexpectedEof { context, offset } => {
                write!(
                    f,
                    "Unexpected EOF while reading `{context}` at byte offset {offset}"
                )
            }
            Self::InvalidUtf8 { context } => write!(f, "Invalid UTF-8 in `{context}`"),
            Self::OutOfBounds { context } => write!(f, "Bounds/size violation: {context}"),
            Self::UnsupportedPkgVersion(v) => write!(f, "Unsupported .pkg version magic: `{v}`"),
            Self::UnsupportedTexMagic { expected, found } => {
                write!(f, "Unsupported .tex {expected} magic: `{found}`")
            }
            Self::UnsupportedTexFormat { format_id } => {
                write!(
                    f,
                    "Unsupported .tex pixel format ID {format_id} (known decoded: 0=RGBA8888, 4=DXT5, 6=DXT3, 7=DXT1, 8=RG88, 9=R8)"
                )
            }
            Self::EmbeddedVideoTexture => {
                write!(
                    f,
                    ".tex contains an embedded MP4 video stream, not a static image"
                )
            }
            Self::Lz4Decompress(msg) => write!(f, "LZ4 decompression failed: {msg}"),
            Self::ImageCodec(msg) => write!(f, "Image decode/encode error: {msg}"),
            Self::UnsafeEntryPath(p) => write!(f, "Unsafe archive entry path rejected: `{p}`"),
            Self::MissingImageData(msg) => write!(f, "Missing texture image data: {msg}"),
            Self::UnsupportedMdlMagic { expected, found } => {
                write!(f, "Unsupported .mdl {expected} magic: `{found}`")
            }
            Self::UnsupportedMdlVertexFlags {
                flags,
                unknown_bits,
            } => {
                write!(
                    f,
                    "Unsupported .mdl vertex_flags {flags:#010x} (unknown bits {unknown_bits:#010x})"
                )
            }
        }
    }
}

impl std::error::Error for PkgError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Convenience result alias for `frame-pkg`.
pub type Result<T> = std::result::Result<T, PkgError>;
