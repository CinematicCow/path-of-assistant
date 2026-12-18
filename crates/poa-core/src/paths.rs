//! Data directory resolution and bundled asset lookup.

use std::path::{Path, PathBuf};

/// Directory name used under the platform user data root.
pub const APP_DIR_NAME: &str = "Path of Assistant";

/// Directory name used under XDG data home on Unix-like systems.
pub const APP_DIR_NAME_UNIX: &str = "path-of-assistant";

/// Inputs for platform data directory resolution. Split from the process so tests stay pure.
pub struct PlatformDirs<'a> {
    pub os: &'a str,
    pub home: Option<&'a Path>,
    pub xdg_data_home: Option<&'a Path>,
    pub app_data: Option<&'a Path>,
}

/// Resolve the data directory: `POA_DATA_DIR` when non-empty, else the platform directory.
pub fn data_dir_from(poa_data_dir: Option<&Path>, platform_dir: Option<&Path>) -> Option<PathBuf> {
    poa_data_dir
        .filter(|path| !path.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .or_else(|| platform_dir.map(Path::to_path_buf))
}

/// Resolve the platform user data directory for the given operating system.
///
/// macOS uses `~/Library/Application Support`, Windows `%APPDATA%`, and other systems the
/// XDG data home with a `~/.local/share` fallback.
pub fn platform_data_dir(dirs: &PlatformDirs<'_>) -> Option<PathBuf> {
    assert!(!dirs.os.is_empty(), "operating system name is not empty");
    let home = dirs.home.filter(|path| !path.as_os_str().is_empty());
    let xdg_data_home = dirs
        .xdg_data_home
        .filter(|path| !path.as_os_str().is_empty());
    let app_data = dirs.app_data.filter(|path| !path.as_os_str().is_empty());
    match dirs.os {
        "macos" => home.map(|home| {
            home.join("Library")
                .join("Application Support")
                .join(APP_DIR_NAME)
        }),
        "windows" => match app_data {
            Some(app_data) => Some(app_data.join(APP_DIR_NAME)),
            None => home.map(|home| home.join("AppData").join("Roaming").join(APP_DIR_NAME)),
        },
        _ => xdg_data_home
            .map(|xdg| xdg.join(APP_DIR_NAME_UNIX))
            .or_else(|| home.map(|home| home.join(".local").join("share").join(APP_DIR_NAME_UNIX))),
    }
}

/// The runtime data directory.
///
/// The last resort is the temp directory, used only when the OS exposes no home or app data
/// path, so the function stays total without panicking.
pub fn data_dir() -> PathBuf {
    let home = env_path("HOME").or_else(|| env_path("USERPROFILE"));
    let xdg_data_home = env_path("XDG_DATA_HOME");
    let app_data = env_path("APPDATA");
    let dirs = PlatformDirs {
        os: std::env::consts::OS,
        home: home.as_deref(),
        xdg_data_home: xdg_data_home.as_deref(),
        app_data: app_data.as_deref(),
    };
    let platform = platform_data_dir(&dirs);
    let poa_data_dir = env_path("POA_DATA_DIR");
    let resolved = data_dir_from(poa_data_dir.as_deref(), platform.as_deref());
    resolved.unwrap_or_else(|| std::env::temp_dir().join(APP_DIR_NAME))
}

/// Create the data directory and its parents, returning the resolved path.
pub fn ensure_data_dir() -> Result<PathBuf, std::io::Error> {
    ensure_dir(&data_dir())
}

/// Create `dir` and its parents. Split from [`ensure_data_dir`] so tests use a temp path.
pub fn ensure_dir(dir: &Path) -> Result<PathBuf, std::io::Error> {
    assert!(!dir.as_os_str().is_empty(), "directory path is not empty");
    std::fs::create_dir_all(dir)?;
    debug_assert!(dir.exists(), "created directory exists");
    Ok(dir.to_path_buf())
}

pub fn sessions_db() -> PathBuf {
    data_file("sessions.db")
}

pub fn pob_builds_dir() -> PathBuf {
    data_file("pob_builds")
}

pub fn tmp_uploads_dir() -> PathBuf {
    data_file("tmp_uploads")
}

pub fn app_settings_file() -> PathBuf {
    data_file("app_settings.json")
}

pub fn trade_price_state_file() -> PathBuf {
    data_file("trade_price_state.json")
}

pub fn trade_data_cache_file() -> PathBuf {
    data_file("trade_data_cache.json")
}

pub fn item_translations_file() -> PathBuf {
    data_file("item_translations.json")
}

pub fn overlay_prefs_file() -> PathBuf {
    data_file("overlay_prefs.json")
}

pub fn overlay_settings_file() -> PathBuf {
    data_file("overlay_settings.json")
}

pub fn overlay_positions_file() -> PathBuf {
    data_file("overlay_positions.json")
}

fn data_file(name: &str) -> PathBuf {
    assert!(!name.is_empty(), "data file name is not empty");
    let path = data_dir().join(name);
    debug_assert_eq!(
        path.file_name().and_then(|value| value.to_str()),
        Some(name)
    );
    path
}

fn env_path(name: &str) -> Option<PathBuf> {
    assert!(!name.is_empty(), "environment variable name is not empty");
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

/// Bundled data asset by full file name.
pub fn asset_bytes(name: &str) -> Option<&'static [u8]> {
    let bytes: &'static [u8] = match name {
        "tree.json" => include_bytes!("../../../assets/data/tree.json"),
        "item_text_turkish.json" => include_bytes!("../../../assets/data/item_text_turkish.json"),
        "weapon_bases.json" => include_bytes!("../../../assets/data/weapon_bases.json"),
        _ => return None,
    };
    debug_assert!(!bytes.is_empty(), "bundled asset is not empty");
    Some(bytes)
}
