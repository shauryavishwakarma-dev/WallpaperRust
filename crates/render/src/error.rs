//! Error types for `frame-render`.

use std::fmt;

/// Surface acquisition status when presenting cannot proceed normally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceAcquireFailure {
    /// Swapchain acquire timed out.
    Timeout,
    /// Swapchain is outdated (resize/DPI change) even after reconfigure retry.
    Outdated,
    /// Swapchain or GPU device was lost.
    Lost,
    /// Internal validation error.
    Validation,
}

/// Errors returned by `wgpu` initialization, surface creation, and rendering.
#[derive(Debug)]
pub enum RenderError {
    /// No suitable GPU adapter was found.
    AdapterNotFound(String),
    /// Requesting a logical `wgpu::Device` failed.
    DeviceRequest(String),
    /// Creating a `wgpu::Surface` from a window handle failed.
    SurfaceCreation(String),
    /// The surface reported no supported texture formats for the selected adapter.
    UnsupportedSurface,
    /// Acquiring the next swapchain texture failed.
    SurfaceAcquire(SurfaceAcquireFailure),
    /// A surface handle could not be extracted from the host window.
    InvalidWindowHandle(String),
    /// A scene asset, model, material, or `.pkg` archive could not be loaded.
    SceneAsset(String),
    /// Uploading or decoding a `.tex` GPU texture failed.
    TextureUpload(String),
    /// Translating or compiling a WE shader failed.
    ShaderCompile(String),
    /// Filesystem or PNG output I/O error.
    Io(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AdapterNotFound(msg) => write!(f, "No compatible GPU adapter found: {msg}"),
            Self::DeviceRequest(msg) => write!(f, "Failed to request GPU device: {msg}"),
            Self::SurfaceCreation(msg) => write!(f, "Failed to create wgpu surface: {msg}"),
            Self::UnsupportedSurface => {
                write!(f, "Selected GPU adapter cannot present to this surface")
            }
            Self::SurfaceAcquire(err) => write!(f, "Surface acquire error: {err:?}"),
            Self::InvalidWindowHandle(msg) => write!(f, "Invalid window handle: {msg}"),
            Self::SceneAsset(msg) => write!(f, "Scene asset error: {msg}"),
            Self::TextureUpload(msg) => write!(f, "GPU texture upload error: {msg}"),
            Self::ShaderCompile(msg) => write!(f, "Shader compile error: {msg}"),
            Self::Io(msg) => write!(f, "Render I/O error: {msg}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Convenience result alias for `frame-render`.
pub type Result<T> = std::result::Result<T, RenderError>;
