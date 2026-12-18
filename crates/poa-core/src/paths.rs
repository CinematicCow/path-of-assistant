//! Data directory resolution and bundled asset lookup.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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
/// When no home or app-data path exists, the fallback is a private, per-process directory
/// under the temp root. A shared predictable name would invite symlink attacks.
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
    resolved.unwrap_or_else(private_temp_data_dir)
}

/// A private fallback directory under the temp root, used when no home path exists.
fn private_temp_data_dir() -> PathBuf {
    let token = private_temp_token();
    assert!(!token.is_empty(), "fallback token is not empty");
    std::env::temp_dir().join(format!("{APP_DIR_NAME_UNIX}-{token}"))
}

/// Random per-process token for the fallback directory name.
///
/// `RandomState` is seeded by the OS, so another user cannot predict the name. The token is
/// cached: every path helper in one process must agree on one directory.
fn private_temp_token() -> &'static str {
    static TOKEN: OnceLock<String> = OnceLock::new();
    TOKEN.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        let token = format!("{:016x}", hasher.finish());
        debug_assert_eq!(token.len(), 16, "token is 16 hex digits");
        token
    })
}

/// Create the data directory and its parents, returning the resolved path.
pub fn ensure_data_dir() -> Result<PathBuf, std::io::Error> {
    ensure_dir(&data_dir())
}

/// Create `dir` and its parents. Split from [`ensure_data_dir`] so tests use a temp path.
///
/// New directories are owner-only on Unix. A final component that is a symlink is refused,
/// so a planted link cannot redirect writes.
pub fn ensure_dir(dir: &Path) -> Result<PathBuf, std::io::Error> {
    assert!(!dir.as_os_str().is_empty(), "directory path is not empty");
    create_owner_only_dir(dir)?;
    reject_symlink(dir)?;
    debug_assert!(dir.exists(), "created directory exists");
    Ok(dir.to_path_buf())
}

fn create_owner_only_dir(dir: &Path) -> Result<(), std::io::Error> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)
}

/// Refuse a symlink at `dir`. `create_dir_all` follows links, so the check runs after.
fn reject_symlink(dir: &Path) -> Result<(), std::io::Error> {
    let metadata = std::fs::symlink_metadata(dir)?;
    if metadata.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("refusing symlink directory: {}", dir.display()),
        ));
    }
    debug_assert!(metadata.is_dir(), "ensured path is a directory");
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_directory_is_private_and_stable() {
        let token = private_temp_token();
        assert_eq!(token.len(), 16, "token is 16 hex digits");
        assert!(
            token.chars().all(|character| character.is_ascii_hexdigit()),
            "token is hexadecimal"
        );
        assert_eq!(
            private_temp_token(),
            token,
            "token is stable in one process"
        );
        let path = private_temp_data_dir();
        assert!(path.starts_with(std::env::temp_dir()));
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        assert!(name.starts_with(APP_DIR_NAME_UNIX));
        assert!(name.ends_with(token));
        assert_ne!(path, std::env::temp_dir().join(APP_DIR_NAME));
    }
}
