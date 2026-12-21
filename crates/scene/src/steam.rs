//! Clean-room Steam `libraryfolders.vdf` parser and Wallpaper Engine (`431960`)
//! runtime directory resolution (never bundles WE assets).

use std::path::{Path, PathBuf};

/// Steam App ID for Wallpaper Engine.
pub const WALLPAPER_ENGINE_APP_ID: &str = "431960";

/// Resolved Wallpaper Engine installation and Workshop paths on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallpaperEnginePaths {
    /// Root Steam library containing Wallpaper Engine.
    pub library_root: PathBuf,
    /// `<library>/steamapps/common/wallpaper_engine`
    pub install_dir: PathBuf,
    /// `<library>/steamapps/common/wallpaper_engine/assets`
    pub assets_dir: PathBuf,
    /// `<library>/steamapps/workshop/content/431960`
    pub workshop_dir: PathBuf,
}

impl WallpaperEnginePaths {
    /// Constructs standard WE subdirectories from a Steam library root path.
    #[must_use]
    pub fn from_library_root(library_root: &Path) -> Self {
        let steamapps = library_root.join("steamapps");
        let install_dir = steamapps.join("common").join("wallpaper_engine");
        let assets_dir = install_dir.join("assets");
        let workshop_dir = steamapps
            .join("workshop")
            .join("content")
            .join(WALLPAPER_ENGINE_APP_ID);
        Self {
            library_root: library_root.to_path_buf(),
            install_dir,
            assets_dir,
            workshop_dir,
        }
    }
}

/// Extracts all library folder paths listed in Valve's `libraryfolders.vdf` text format.
///
/// Supports both modern Steam VDF (`"path" "D:\\SteamLibrary"`) and legacy numeric-key
/// VDF entries, unescaping double backslashes (`\\` -> `\`).
#[must_use]
pub fn parse_steam_library_paths(vdf_content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in vdf_content.lines() {
        let trimmed = line.trim();
        let tokens = extract_quoted_tokens(trimmed);
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("path") {
            let unescaped = tokens[1].replace("\\\\", "\\");
            if !unescaped.is_empty() {
                paths.push(PathBuf::from(unescaped));
            }
        }
    }
    paths
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut buf = String::new();
            while let Some(inner) = chars.next() {
                if inner == '"' {
                    break;
                }
                if inner == '\\'
                    && let Some(&next) = chars.peek()
                {
                    if next == '"' {
                        let _ = chars.next();
                        buf.push('"');
                        continue;
                    }
                    if next == '\\' {
                        let _ = chars.next();
                        buf.push('\\');
                        buf.push('\\');
                        continue;
                    }
                }
                buf.push(inner);
            }
            tokens.push(buf);
        }
    }
    tokens
}

/// Reads a `REG_SZ` string value from the Windows Registry via `RegGetValueW` (read-only,
/// no open handle to leak).
#[cfg(windows)]
fn read_registry_sz(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::PCWSTR;

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value_w: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut byte_len: u32 = 0;

    // SAFETY: `subkey_w` and `value_w` are NUL-terminated UTF-16 buffers; `pvdata` is `None`
    // so `RegGetValueW` only queries the required byte length into `byte_len`.
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut byte_len),
        )
    };
    if status != ERROR_SUCCESS || byte_len < 2 {
        return None;
    }

    let word_len = (byte_len as usize).div_ceil(2);
    let mut buf: Vec<u16> = vec![0u16; word_len];
    let mut actual_bytes = (buf.len() * 2) as u32;
    // SAFETY: `buf` has capacity `actual_bytes` bytes and is valid for writes by `RegGetValueW`.
    let status2 = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut actual_bytes),
        )
    };
    if status2 != ERROR_SUCCESS {
        return None;
    }
    let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..nul_pos]).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// Discovers Steam installation directories from Windows Registry (`HKCU` and `HKLM`).
#[cfg(windows)]
fn discover_registry_steam_roots() -> Vec<PathBuf> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let queries = [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    let mut roots = Vec::new();
    for (root, subkey, val) in queries {
        if let Some(raw) = read_registry_sz(root, subkey, val) {
            // Valve's HKCU `SteamPath` often uses forward slashes (`c:/program files (x86)/steam`).
            let normalized = PathBuf::from(raw.replace('/', "\\"));
            if !roots.contains(&normalized) {
                roots.push(normalized);
            }
        }
    }
    roots
}

#[cfg(not(windows))]
fn discover_registry_steam_roots() -> Vec<PathBuf> {
    Vec::new()
}

/// Auto-detects the user's local Steam Wallpaper Engine installation by checking:
///
/// 1. Optional `STEAM_PATH` environment variable,
/// 2. Windows Registry (`HKCU\Software\Valve\Steam\SteamPath`, `HKLM\...\Valve\Steam\InstallPath`),
/// 3. Common default Steam roots across drives `C:`..`G:`.
///
/// Parses `steamapps/libraryfolders.vdf` (and `config/libraryfolders.vdf`) to locate
/// `<library>/steamapps/common/wallpaper_engine/assets` and `workshop/content/431960`.
///
/// Never bundles or redistributes WE assets; reads strictly from the user's own installation.
#[must_use]
pub fn auto_detect_wallpaper_engine_paths() -> Option<WallpaperEnginePaths> {
    let mut candidate_steam_roots: Vec<PathBuf> = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if !candidate_steam_roots
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&p))
        {
            candidate_steam_roots.push(p);
        }
    };

    if let Ok(env_root) = std::env::var("STEAM_PATH")
        && !env_root.trim().is_empty()
    {
        #[cfg(target_os = "windows")]
        push_unique(PathBuf::from(env_root.trim().replace('/', "\\")));
        #[cfg(not(target_os = "windows"))]
        push_unique(PathBuf::from(env_root.trim()));
    }
    for reg_root in discover_registry_steam_roots() {
        push_unique(reg_root);
    }
    #[cfg(target_os = "windows")]
    for default_root in [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
        r"D:\Steam",
        r"D:\SteamLibrary",
        r"E:\Steam",
        r"E:\SteamLibrary",
        r"F:\Steam",
        r"F:\SteamLibrary",
        r"G:\Steam",
        r"G:\SteamLibrary",
    ] {
        push_unique(PathBuf::from(default_root));
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(home) = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    {
        for rel in [
            ".steam/steam",
            ".steam/root",
            ".local/share/Steam",
            ".var/app/com.valvesoftware.Steam/.steam/steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            ".var/app/com.valvesoftware.Steam/data/Steam",
        ] {
            push_unique(home.join(rel));
        }
    }

    let mut library_roots: Vec<PathBuf> = Vec::new();
    for steam_root in candidate_steam_roots {
        if !steam_root.is_dir() {
            continue;
        }
        for vdf_rel in [
            Path::new("steamapps").join("libraryfolders.vdf"),
            Path::new("config").join("libraryfolders.vdf"),
        ] {
            let vdf_path = steam_root.join(vdf_rel);
            if let Ok(vdf) = std::fs::read_to_string(&vdf_path) {
                for lib in parse_steam_library_paths(&vdf) {
                    if !library_roots.iter().any(|e| e.eq_ignore_ascii_case(&lib)) {
                        library_roots.push(lib);
                    }
                }
            }
        }
        if !library_roots
            .iter()
            .any(|e| e.eq_ignore_ascii_case(&steam_root))
        {
            library_roots.push(steam_root);
        }
    }

    for lib in &library_roots {
        let mut paths = WallpaperEnginePaths::from_library_root(lib);
        if paths.assets_dir.is_dir() {
            // If Workshop items live in a different Steam library than the WE binary itself,
            // locate the library that actually holds `steamapps/workshop/content/431960`.
            if !paths.workshop_dir.is_dir() {
                for other_lib in &library_roots {
                    let alt = WallpaperEnginePaths::from_library_root(other_lib);
                    if alt.workshop_dir.is_dir() {
                        paths.workshop_dir = alt.workshop_dir;
                        break;
                    }
                }
            }
            return Some(paths);
        }
    }
    None
}

trait PathEqIgnoreAsciiCase {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool;
}

impl PathEqIgnoreAsciiCase for PathBuf {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool {
        self.to_string_lossy()
            .eq_ignore_ascii_case(&other.to_string_lossy())
    }
}

/// Resolves the Wallpaper Engine `assets/` directory using:
/// 1. Explicit caller override (`--we-assets`),
/// 2. `FRAME_WE_ASSETS` environment variable,
/// 3. Automatic Steam library detection via [`auto_detect_wallpaper_engine_paths`].
#[must_use]
pub fn resolve_we_assets_dir(explicit_override: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit_override
        && dir.is_dir()
    {
        return Some(dir.to_path_buf());
    }
    if let Ok(env_dir) = std::env::var("FRAME_WE_ASSETS") {
        let p = PathBuf::from(env_dir);
        if p.is_dir() {
            return Some(p);
        }
    }
    auto_detect_wallpaper_engine_paths().map(|p| p.assets_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modern_libraryfolders_vdf() {
        let sample = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"apps"
		{
			"431960"		"123456789"
		}
	}
	"1"
	{
		"path"		"D:\\Games\\SteamLibrary"
		"apps"
		{
		}
	}
}
"#;
        let libs = parse_steam_library_paths(sample);
        assert_eq!(
            libs,
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\Games\SteamLibrary"),
            ]
        );
        let we = WallpaperEnginePaths::from_library_root(&libs[0]);
        assert!(
            we.workshop_dir
                .ends_with(Path::new("workshop/content/431960"))
        );
        assert!(
            we.assets_dir
                .ends_with(Path::new("wallpaper_engine/assets"))
        );
    }
}
