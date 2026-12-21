//! Data model for `project.json`, `scene.json`, materials, effects,
//! particle systems, puppet rigs, and Steam library resolution.

pub mod config;
pub mod flex;
pub mod jsonc;
pub mod library;
pub mod material;
pub mod particle;
pub mod project;
pub mod scene;
pub mod steam;

pub use config::{
    AppRule, AppRuleAction, AppSettings, MonitorWallpaperAssignment, NamedPlaylist,
    SETTINGS_SCHEMA_VERSION, WallpaperAudioOverride, WallpaperDisplayOverride,
    normalize_wallpaper_key,
};
pub use library::{
    LibraryScanResult, WallpaperLibraryEntry, WallpaperSource, scan_wallpaper_library,
};

pub use material::{
    EffectDefinition, EffectFboSpec, EffectPassBind, EffectPassSpec, MaterialDefinition,
    MaterialPass, ModelDefinition,
};
pub use particle::{
    ParticleChild, ParticleControlPoint, ParticleDefinition, ParticleEntry,
    ParticleInstanceOverride,
};
pub use project::{
    ComboOption, ProjectError, ProjectGeneral, ProjectProperty, Result, WallpaperProject,
    WallpaperType,
};
pub use scene::{
    BoundPropertyValue, CameraPathKeyframe, CameraPathTrack, CameraPathsFile, DynamicValue,
    EffectPassOverride, OrthogonalProjection, SceneCamera, SceneDocument, SceneEffect,
    SceneGeneral, SceneObject, SceneObjectKind, UserPropertyBinding, parse_vec2_str,
    parse_vec3_str,
};
pub use steam::{
    WALLPAPER_ENGINE_APP_ID, WallpaperEnginePaths, auto_detect_wallpaper_engine_paths,
    parse_steam_library_paths, resolve_we_assets_dir,
};

/// Returns the crate identifier for smoke testing the workspace layout.
#[must_use]
pub const fn crate_name() -> &'static str {
    "frame-scene"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_smoke_test() {
        assert_eq!(crate_name(), "frame-scene");
    }
}
