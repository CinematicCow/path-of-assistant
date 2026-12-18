//! T-001 tests for data directory resolution and bundled assets.

use std::path::{Path, PathBuf};

use poa_core::paths::{self, PlatformDirs, data_dir_from, platform_data_dir};

fn dirs<'a>(
    os: &'a str,
    home: Option<&'a Path>,
    xdg: Option<&'a Path>,
    app_data: Option<&'a Path>,
) -> PlatformDirs<'a> {
    PlatformDirs {
        os,
        home,
        xdg_data_home: xdg,
        app_data,
    }
}

#[test]
fn poa_data_dir_wins() {
    let poa = Path::new("/custom/poa");
    let platform = Path::new("/platform");
    assert_eq!(
        data_dir_from(Some(poa), Some(platform)),
        Some(PathBuf::from("/custom/poa"))
    );
}

#[test]
fn empty_poa_data_dir_is_ignored() {
    let platform = Path::new("/platform");
    assert_eq!(
        data_dir_from(Some(Path::new("")), Some(platform)),
        Some(PathBuf::from("/platform"))
    );
}

#[test]
fn platform_dir_used_when_poa_absent() {
    let platform = Path::new("/platform");
    assert_eq!(
        data_dir_from(None, Some(platform)),
        Some(PathBuf::from("/platform"))
    );
}

#[test]
fn no_source_returns_none() {
    assert_eq!(data_dir_from(None, None), None);
    assert_eq!(data_dir_from(Some(Path::new("")), None), None);
}

#[test]
fn macos_path() {
    let home = Path::new("/Users/player");
    let resolved = platform_data_dir(&dirs("macos", Some(home), None, None));
    assert_eq!(
        resolved,
        Some(PathBuf::from(
            "/Users/player/Library/Application Support/Path of Assistant"
        ))
    );
}

#[test]
fn windows_prefers_app_data() {
    let home = Path::new("C:/Users/player");
    let app_data = Path::new("C:/Users/player/AppData/Roaming");
    let resolved = platform_data_dir(&dirs("windows", Some(home), None, Some(app_data)));
    assert_eq!(
        resolved,
        Some(PathBuf::from(
            "C:/Users/player/AppData/Roaming/Path of Assistant"
        ))
    );
}

#[test]
fn windows_falls_back_to_home() {
    let home = Path::new("C:/Users/player");
    let resolved = platform_data_dir(&dirs("windows", Some(home), None, None));
    assert_eq!(
        resolved,
        Some(PathBuf::from(
            "C:/Users/player/AppData/Roaming/Path of Assistant"
        ))
    );
}

#[test]
fn linux_prefers_xdg_data_home() {
    let home = Path::new("/home/player");
    let xdg = Path::new("/xdg/data");
    let resolved = platform_data_dir(&dirs("linux", Some(home), Some(xdg), None));
    assert_eq!(resolved, Some(PathBuf::from("/xdg/data/path-of-assistant")));
}

#[test]
fn linux_falls_back_to_home() {
    let home = Path::new("/home/player");
    let resolved = platform_data_dir(&dirs("linux", Some(home), None, None));
    assert_eq!(
        resolved,
        Some(PathBuf::from("/home/player/.local/share/path-of-assistant"))
    );
}

#[test]
fn unknown_os_uses_xdg_convention() {
    let home = Path::new("/home/player");
    let resolved = platform_data_dir(&dirs("freebsd", Some(home), None, None));
    assert_eq!(
        resolved,
        Some(PathBuf::from("/home/player/.local/share/path-of-assistant"))
    );
}

#[test]
fn empty_platform_inputs_are_ignored() {
    let empty = Path::new("");
    let resolved = platform_data_dir(&dirs("linux", Some(empty), Some(empty), None));
    assert_eq!(resolved, None);
    let resolved = platform_data_dir(&dirs("macos", Some(empty), None, None));
    assert_eq!(resolved, None);
}

#[test]
fn asset_lookup_returns_bundled_bytes() {
    let names = ["tree.json", "item_text_turkish.json", "weapon_bases.json"];
    for name in names {
        let bytes = paths::asset_bytes(name).unwrap_or_else(|| panic!("asset {name} exists"));
        assert!(!bytes.is_empty(), "asset {name} is not empty");
        assert_eq!(bytes[0], b'{', "asset {name} is a JSON object");
    }
    assert_eq!(paths::asset_bytes("unknown.json"), None);
    assert_eq!(paths::asset_bytes("data/tree.json"), None);
    assert_eq!(paths::asset_bytes(""), None);
}

#[test]
fn data_file_helpers_end_with_expected_names() {
    let files = [
        (paths::sessions_db(), "sessions.db"),
        (paths::pob_builds_dir(), "pob_builds"),
        (paths::tmp_uploads_dir(), "tmp_uploads"),
        (paths::app_settings_file(), "app_settings.json"),
        (paths::trade_price_state_file(), "trade_price_state.json"),
        (paths::trade_data_cache_file(), "trade_data_cache.json"),
        (paths::item_translations_file(), "item_translations.json"),
        (paths::overlay_prefs_file(), "overlay_prefs.json"),
        (paths::overlay_settings_file(), "overlay_settings.json"),
        (paths::overlay_positions_file(), "overlay_positions.json"),
    ];
    let base = paths::data_dir();
    for (path, expected) in &files {
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some(*expected)
        );
        assert!(path.starts_with(&base), "{path:?} stays under the data dir");
    }
    let mut unique: Vec<&PathBuf> = files.iter().map(|(path, _)| path).collect();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), files.len(), "every data file helper differs");
}

#[test]
fn ensure_dir_creates_the_directory() {
    let path = std::env::temp_dir().join(format!("poa-t001-paths-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    let created = paths::ensure_dir(&path).expect("directory is created");
    assert_eq!(created, path);
    assert!(path.is_dir());
    let again = paths::ensure_dir(&path).expect("existing directory is accepted");
    assert_eq!(again, path);
    let _ = std::fs::remove_dir_all(&path);
}

#[test]
fn ensure_dir_reports_a_file_collision() {
    let path = std::env::temp_dir().join(format!("poa-t001-paths-file-{}", std::process::id()));
    std::fs::write(&path, b"not a directory").expect("write fixture file");
    let result = paths::ensure_dir(&path);
    let _ = std::fs::remove_file(&path);
    assert!(result.is_err(), "a file cannot become a directory");
}
