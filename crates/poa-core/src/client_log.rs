//! Port of backend/app/client_log.py.
//!
//! Read-only tailer for Path of Exile 2's `logs/Client.txt`. The module never
//! touches game memory or game files. It discovers the log, follows appended
//! lines, and keeps a small snapshot of the current zone and character.
//!
//! All input that usually comes from the process environment or the clock is a
//! parameter here, so tests stay pure and need no background thread.

use std::cmp::Reverse;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

use regex::{Regex, RegexBuilder};
use serde::Serialize;

/// The only file name the tailer may read.
pub const CLIENT_LOG_FILE_NAME: &str = "client.txt";
/// Read only the last 256 KB on startup: fast even for a 500 MB log.
pub const INITIAL_TAIL_BYTES: u64 = 256 * 1024;
/// One poll reads at most 4 MB, so memory stays bounded on a huge append.
pub const MAX_POLL_READ_BYTES: u64 = 4 * 1024 * 1024;
/// Re-run path discovery at most every 15 s while the log is missing.
pub const REDETECT_INTERVAL_SECONDS: f64 = 15.0;
/// The overlay shows at most five recent zones.
pub const RECENT_ZONES_MAX: usize = 5;
/// A Steam library file larger than this is not a real library list.
pub const STEAM_VDF_MAX_BYTES: u64 = 1024 * 1024;
/// Hard cap on discovered paths, so a hostile file cannot grow memory.
pub const MAX_DISCOVERED_PATHS: usize = 128;

const TIMESTAMP_PREFIX: &str = r"^(?P<ts>\d{4}/\d{2}/\d{2}\s+\d{2}:\d{2}:\d{2})\s+.*?\]\s*";
const STEAM_CLIENT_RELATIVE_PATH: &str = "steamapps/common/Path of Exile 2/logs/Client.txt";
const LINUX_STEAM_CLIENT_PATH: &str =
    ".local/share/Steam/steamapps/common/Path of Exile 2/logs/Client.txt";
const WINDOWS_DRIVES: [&str; 5] = ["C", "D", "E", "F", "G"];
const WINDOWS_INSTALL_PREFIXES: [&str; 6] = [
    "Program Files (x86)/Steam/steamapps/common/Path of Exile 2",
    "SteamLibrary/steamapps/common/Path of Exile 2",
    "Games/Steam/steamapps/common/Path of Exile 2",
    "Program Files (x86)/Grinding Gear Games/Path of Exile 2",
    "Program Files/Grinding Gear Games/Path of Exile 2",
    "Games/Path of Exile 2",
];

const _: () = assert!(INITIAL_TAIL_BYTES > 0);
const _: () = assert!(MAX_POLL_READ_BYTES >= INITIAL_TAIL_BYTES);
const _: () = assert!(RECENT_ZONES_MAX > 0);

static ZONE_ENTERED_RE: LazyLock<Regex> = LazyLock::new(|| {
    compile_pattern(&format!(
        "{TIMESTAMP_PREFIX}{}",
        r":\s*(?:You have entered\s+(?P<zone>.+?)\.|(?P<zone_tr>.+?)\s+bölgesine girdiniz\.)\s*$"
    ))
});

static LOADING_SCREEN_ZONE_RE: LazyLock<Regex> = LazyLock::new(|| {
    compile_pattern(&format!(
        "{TIMESTAMP_PREFIX}{}",
        r"\[LOADING SCREEN\]\s*\((?P<zone>[^)]+)\)\s*Duration\s*="
    ))
});

static LEVEL_UP_RE: LazyLock<Regex> = LazyLock::new(|| {
    compile_pattern(&format!(
        "{TIMESTAMP_PREFIX}{}",
        concat!(
            r":\s*(?P<name>[^\s(]+)\s+\((?P<cls>[^)]+)\)\s+",
            r"(?:is now level|artık seviye)\s+(?P<level>\d+)\s*$"
        )
    ))
});

static AREA_GEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    compile_pattern(&format!(
        "{TIMESTAMP_PREFIX}{}",
        r#"Generating level\s+(?P<area_level>\d+)\s+area\s+"(?P<area_id>[^"]+)""#
    ))
});

static STEAM_LIBRARY_PATH_RE: LazyLock<Regex> = LazyLock::new(|| {
    let regex = Regex::new(r#""path"\s+"([^"]+)""#).expect("steam library pattern is valid");
    debug_assert_eq!(regex.captures_len(), 2);
    regex
});

fn compile_pattern(pattern: &str) -> Regex {
    debug_assert!(!pattern.is_empty());
    let regex = RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .expect("client log pattern is a valid regex");
    debug_assert_eq!(regex.as_str(), pattern);
    regex
}

/// One parsed Client.txt event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientLogEvent {
    ZoneEntered {
        timestamp: String,
        zone: String,
    },
    LevelUp {
        timestamp: String,
        character_name: String,
        character_class: String,
        character_level: u32,
    },
    AreaGenerated {
        timestamp: String,
        area_level: u32,
        area_id: String,
    },
}

impl ClientLogEvent {
    /// The event name used by the original Python dictionaries.
    pub fn event_name(&self) -> &'static str {
        let name = match self {
            Self::ZoneEntered { .. } => "zone_entered",
            Self::LevelUp { .. } => "level_up",
            Self::AreaGenerated { .. } => "area_generated",
        };
        debug_assert!(!name.is_empty());
        name
    }

    /// The log timestamp that produced the event.
    pub fn timestamp(&self) -> &str {
        let timestamp = match self {
            Self::ZoneEntered { timestamp, .. }
            | Self::LevelUp { timestamp, .. }
            | Self::AreaGenerated { timestamp, .. } => timestamp,
        };
        debug_assert!(!timestamp.is_empty());
        timestamp
    }
}

/// One entry of `recent_zones`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RecentZone {
    pub zone: String,
    pub area_level: Option<u32>,
    pub timestamp: String,
}

/// Snapshot published to the overlay. Field names are the JSON names.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ClientLogState {
    pub found: bool,
    pub log_path: String,
    pub zone: String,
    pub area_id: String,
    pub area_level: Option<u32>,
    pub character_name: String,
    pub character_class: String,
    pub character_level: Option<u32>,
    pub last_event_at: String,
    pub updated_at: f64,
    pub recent_zones: Vec<RecentZone>,
}

impl ClientLogState {
    fn record_zone(&mut self, entry: RecentZone) {
        debug_assert!(self.recent_zones.len() <= RECENT_ZONES_MAX);
        let same_zone = self
            .recent_zones
            .first()
            .is_some_and(|first| first.zone == entry.zone);
        if same_zone {
            self.recent_zones[0] = entry;
        } else {
            self.recent_zones.insert(0, entry);
            self.recent_zones.truncate(RECENT_ZONES_MAX);
        }
        debug_assert!(self.recent_zones.len() <= RECENT_ZONES_MAX);
    }
}

/// Why a user supplied path was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientLogError {
    NotClientTxt,
    NotFound,
}

impl std::fmt::Display for ClientLogError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotClientTxt => {
                formatter.write_str("The log path must point to Path of Exile 2's Client.txt file.")
            }
            Self::NotFound => formatter.write_str("Client.txt was not found at that path."),
        }
    }
}

impl std::error::Error for ClientLogError {}

/// Expand only `~` and `~/...` (or `~\\...` on Windows).
///
/// Named users such as `~other` need an OS user lookup and stay unchanged.
pub fn expand_user_path(raw: &str, home: &Path) -> PathBuf {
    if raw == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        let expanded = home.join(rest);
        debug_assert!(expanded.starts_with(home));
        return expanded;
    }
    let unchanged = PathBuf::from(raw);
    debug_assert_eq!(unchanged, PathBuf::from(raw));
    unchanged
}

/// Clean and validate a user path. An empty value clears the override.
pub fn validate_client_txt_path(raw: &str, home: &Path) -> Result<PathBuf, ClientLogError> {
    let cleaned = raw.trim().trim_matches('"');
    if cleaned.is_empty() {
        return Ok(PathBuf::new());
    }
    let path = expand_user_path(cleaned, home);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name != CLIENT_LOG_FILE_NAME {
        return Err(ClientLogError::NotClientTxt);
    }
    if !path.is_file() {
        return Err(ClientLogError::NotFound);
    }
    debug_assert!(path.is_file());
    Ok(path)
}

/// The Steam library list files checked on every platform.
pub fn steam_library_vdf_candidates(home: &Path) -> Vec<PathBuf> {
    let candidates = vec![
        PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf"),
        PathBuf::from(r"C:\Program Files\Steam\steamapps\libraryfolders.vdf"),
        home.join(".local/share/Steam/steamapps/libraryfolders.vdf"),
        home.join(".steam/steam/steamapps/libraryfolders.vdf"),
    ];
    debug_assert_eq!(candidates.len(), 4);
    debug_assert!(candidates.iter().all(|path| !path.as_os_str().is_empty()));
    candidates
}

fn push_unique_path(paths: &mut Vec<PathBuf>, candidate: PathBuf) {
    debug_assert!(!candidate.as_os_str().is_empty());
    if paths.len() >= MAX_DISCOVERED_PATHS {
        debug_assert_eq!(paths.len(), MAX_DISCOVERED_PATHS);
        return;
    }
    let key = candidate.to_string_lossy().to_lowercase();
    let duplicate = paths
        .iter()
        .any(|existing| existing.to_string_lossy().to_lowercase() == key);
    if !duplicate {
        paths.push(candidate);
    }
    debug_assert!(paths.len() <= MAX_DISCOVERED_PATHS);
}

/// Parse `"path" "..."` entries from a Steam `libraryfolders.vdf` text.
pub fn parse_steam_library_paths(vdf_text: &str) -> Vec<PathBuf> {
    debug_assert_eq!(STEAM_LIBRARY_PATH_RE.captures_len(), 2);
    let mut roots = Vec::new();
    for captures in STEAM_LIBRARY_PATH_RE.captures_iter(vdf_text) {
        let Some(raw_path) = captures.get(1) else {
            debug_assert!(false, "group 1 exists whenever the whole pattern matches");
            continue;
        };
        let cleaned = raw_path.as_str().replace("\\\\", "\\");
        push_unique_path(&mut roots, PathBuf::from(cleaned));
        if roots.len() >= MAX_DISCOVERED_PATHS {
            break;
        }
    }
    debug_assert!(roots.len() <= MAX_DISCOVERED_PATHS);
    roots
}

fn read_text_bounded(path: &Path, max_bytes: u64) -> Option<String> {
    assert!(max_bytes > 0, "a read bound must be positive");
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    let mut limited = file.take(max_bytes);
    limited.read_to_end(&mut bytes).ok()?;
    debug_assert!(bytes.len() as u64 <= max_bytes);
    Some(decode_utf8_ignoring_invalid(&bytes))
}

/// Read the Steam library roots from the existing VDF files.
pub fn discover_steam_library_roots(vdf_candidates: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for vdf_path in vdf_candidates {
        let Some(text) = read_text_bounded(vdf_path, STEAM_VDF_MAX_BYTES) else {
            continue;
        };
        for root in parse_steam_library_paths(&text) {
            push_unique_path(&mut roots, root);
            if roots.len() >= MAX_DISCOVERED_PATHS {
                break;
            }
        }
        if roots.len() >= MAX_DISCOVERED_PATHS {
            break;
        }
    }
    debug_assert!(roots.len() <= MAX_DISCOVERED_PATHS);
    debug_assert!(roots.iter().all(|root| !root.as_os_str().is_empty()));
    roots
}

/// Every Client.txt location the original Python code tried, in its order.
pub fn client_txt_candidates(home: &Path, steam_library_roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for root in steam_library_roots.iter().take(MAX_DISCOVERED_PATHS) {
        push_unique_path(&mut candidates, root.join(STEAM_CLIENT_RELATIVE_PATH));
    }
    for drive in WINDOWS_DRIVES {
        for prefix in WINDOWS_INSTALL_PREFIXES {
            let path = format!("{drive}:/{prefix}/logs/Client.txt");
            push_unique_path(&mut candidates, PathBuf::from(path));
        }
    }
    push_unique_path(&mut candidates, home.join(LINUX_STEAM_CLIENT_PATH));
    debug_assert!(!candidates.is_empty());
    debug_assert!(candidates.len() <= MAX_DISCOVERED_PATHS);
    candidates
}

/// Find Client.txt: the configured path, then the environment override, then
/// the well-known install locations. The newest existing candidate wins.
pub fn detect_client_txt_path(
    configured_path: &str,
    env_override: &str,
    home: &Path,
    steam_library_roots: &[PathBuf],
) -> Option<PathBuf> {
    for raw in [configured_path, env_override] {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = expand_user_path(trimmed, home);
        if path.is_file() {
            debug_assert_eq!(path, expand_user_path(trimmed, home));
            return Some(path);
        }
    }

    let mut found: Vec<(PathBuf, SystemTime)> = Vec::new();
    for candidate in client_txt_candidates(home, steam_library_roots) {
        if !candidate.is_file() {
            continue;
        }
        let modified = std::fs::metadata(&candidate)
            .and_then(|metadata| metadata.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        found.push((candidate, modified));
    }
    debug_assert!(found.len() <= MAX_DISCOVERED_PATHS);
    found.sort_by_key(|entry| Reverse(entry.1));
    debug_assert!(found.windows(2).all(|pair| pair[0].1 >= pair[1].1));
    let selected = found.into_iter().next().map(|(path, _)| path);
    debug_assert!(selected.as_ref().is_none_or(|path| path.is_file()));
    selected
}

/// Decode UTF-8 and drop invalid bytes, matching Python's `errors="ignore"`.
fn decode_utf8_ignoring_invalid(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                text.push_str(valid);
                break;
            }
            Err(error) => {
                let valid_len = error.valid_up_to();
                if let Ok(valid) = std::str::from_utf8(&rest[..valid_len]) {
                    text.push_str(valid);
                } else {
                    debug_assert!(false, "valid_up_to is always valid UTF-8");
                }
                match error.error_len() {
                    Some(invalid_len) => {
                        debug_assert!(invalid_len >= 1);
                        debug_assert!(valid_len + invalid_len <= rest.len());
                        rest = &rest[valid_len + invalid_len..];
                    }
                    None => rest = &[],
                }
            }
        }
    }
    debug_assert!(text.len() <= bytes.len());
    text
}

/// Parse one Client.txt line. Irrelevant lines return `None`.
pub fn parse_client_log_line(line: &str) -> Option<ClientLogEvent> {
    let stripped = line.trim();
    if stripped.is_empty() {
        return None;
    }
    debug_assert!(!stripped.is_empty());
    if let Some(event) = parse_zone_line(stripped) {
        return Some(event);
    }
    if let Some(event) = parse_loading_line(stripped) {
        return Some(event);
    }
    if let Some(event) = parse_level_line(stripped) {
        return Some(event);
    }
    parse_area_line(stripped)
}

fn parse_zone_line(line: &str) -> Option<ClientLogEvent> {
    let captures = ZONE_ENTERED_RE.captures(line)?;
    let timestamp = captures.name("ts")?.as_str();
    debug_assert!(!timestamp.is_empty());
    let zone = match captures.name("zone") {
        Some(found) if !found.as_str().trim().is_empty() => found.as_str().trim(),
        _ => captures.name("zone_tr")?.as_str().trim(),
    };
    if zone.is_empty() {
        return None;
    }
    debug_assert!(!zone.is_empty());
    Some(ClientLogEvent::ZoneEntered {
        timestamp: timestamp.to_string(),
        zone: zone.to_string(),
    })
}

fn parse_loading_line(line: &str) -> Option<ClientLogEvent> {
    let captures = LOADING_SCREEN_ZONE_RE.captures(line)?;
    let zone = captures.name("zone")?.as_str().trim();
    let lowered = zone.to_lowercase();
    if zone.is_empty() || lowered == "(null)" || lowered == "null" || lowered == "login" {
        return None;
    }
    let timestamp = captures.name("ts")?.as_str();
    debug_assert!(!timestamp.is_empty());
    Some(ClientLogEvent::ZoneEntered {
        timestamp: timestamp.to_string(),
        zone: zone.to_string(),
    })
}

fn parse_level_line(line: &str) -> Option<ClientLogEvent> {
    let captures = LEVEL_UP_RE.captures(line)?;
    let timestamp = captures.name("ts")?.as_str();
    let character_name = captures.name("name")?.as_str().trim();
    let character_class = captures.name("cls")?.as_str().trim();
    // A value beyond u32 cannot be a real PoE level, so the line is noise.
    let character_level = captures.name("level")?.as_str().parse::<u32>().ok()?;
    debug_assert!(!character_name.is_empty());
    debug_assert!(!character_class.is_empty());
    Some(ClientLogEvent::LevelUp {
        timestamp: timestamp.to_string(),
        character_name: character_name.to_string(),
        character_class: character_class.to_string(),
        character_level,
    })
}

fn parse_area_line(line: &str) -> Option<ClientLogEvent> {
    let captures = AREA_GEN_RE.captures(line)?;
    let timestamp = captures.name("ts")?.as_str();
    let area_level = captures.name("area_level")?.as_str().parse::<u32>().ok()?;
    let area_id = captures.name("area_id")?.as_str().trim();
    debug_assert!(!area_id.is_empty());
    debug_assert!(!timestamp.is_empty());
    Some(ClientLogEvent::AreaGenerated {
        timestamp: timestamp.to_string(),
        area_level,
        area_id: area_id.to_string(),
    })
}

/// Inputs for discovery: everything the process environment would provide.
#[derive(Clone, Debug)]
pub struct ClientLogConfig {
    pub configured_path: String,
    pub env_override: String,
    pub home: PathBuf,
    pub steam_library_roots: Vec<PathBuf>,
}

impl ClientLogConfig {
    pub fn new(
        configured_path: &str,
        env_override: &str,
        home: &Path,
        steam_library_roots: &[PathBuf],
    ) -> Self {
        debug_assert!(!home.as_os_str().is_empty());
        let roots: Vec<PathBuf> = steam_library_roots
            .iter()
            .take(MAX_DISCOVERED_PATHS)
            .cloned()
            .collect();
        debug_assert!(roots.len() <= MAX_DISCOVERED_PATHS);
        Self {
            configured_path: configured_path.to_string(),
            env_override: env_override.to_string(),
            home: home.to_path_buf(),
            steam_library_roots: roots,
        }
    }

    /// Build the config from `POE2_CLIENT_TXT`, the home directory, and Steam.
    pub fn from_environment(configured_path: &str) -> Self {
        let home = home_directory();
        let steam_library_roots =
            discover_steam_library_roots(&steam_library_vdf_candidates(&home));
        let env_override = std::env::var("POE2_CLIENT_TXT").unwrap_or_default();
        debug_assert!(steam_library_roots.len() <= MAX_DISCOVERED_PATHS);
        Self::new(configured_path, &env_override, &home, &steam_library_roots)
    }
}

fn home_directory() -> PathBuf {
    let home = ["HOME", "USERPROFILE"]
        .iter()
        .find_map(|name| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| PathBuf::from("."));
    debug_assert!(!home.as_os_str().is_empty());
    home
}

fn read_tail(path: &Path, offset: u64, max_bytes: u64) -> std::io::Result<Vec<u8>> {
    assert!(max_bytes > 0, "a read bound must be positive");
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buffer = Vec::new();
    let mut limited = file.take(max_bytes);
    limited.read_to_end(&mut buffer)?;
    debug_assert!(buffer.len() as u64 <= max_bytes);
    Ok(buffer)
}

/// Incremental read-only tailer for Client.txt.
#[derive(Debug)]
pub struct ClientLogWatcher {
    config: ClientLogConfig,
    resolved_path: Option<PathBuf>,
    offset: u64,
    initialized: bool,
    last_redetect_at: f64,
    state: ClientLogState,
}

impl ClientLogWatcher {
    pub fn new(config: ClientLogConfig) -> Self {
        debug_assert!(!config.home.as_os_str().is_empty());
        debug_assert!(config.steam_library_roots.len() <= MAX_DISCOVERED_PATHS);
        Self {
            config,
            resolved_path: None,
            offset: 0,
            initialized: false,
            last_redetect_at: 0.0,
            state: ClientLogState::default(),
        }
    }

    pub fn state(&self) -> &ClientLogState {
        debug_assert!(self.state.recent_zones.len() <= RECENT_ZONES_MAX);
        &self.state
    }

    /// Override the path, reset the snapshot, and scan the new log at once.
    pub fn set_path(&mut self, new_path: &str, now: f64) -> ClientLogState {
        self.config.configured_path = new_path.trim().to_string();
        self.resolved_path = None;
        self.offset = 0;
        self.initialized = false;
        self.state = ClientLogState::default();
        debug_assert!(self.state.recent_zones.is_empty());
        debug_assert_eq!(self.offset, 0);
        self.poll(now).1
    }

    /// Read newly appended lines. `now` is seconds, as from a monotonic or
    /// wall clock; it drives the 15 s re-detect gate and `updated_at`.
    pub fn poll(&mut self, now: f64) -> (bool, ClientLogState) {
        assert!(now.is_finite(), "poll timestamp must be finite");
        if let Some(found) = self.redetect_if_missing(now) {
            return (found, self.state.clone());
        }
        debug_assert!(self.resolved_path.is_some());
        let path = match self.resolved_path.as_ref() {
            Some(path) => path.clone(),
            None => {
                debug_assert!(false, "a path is resolved after redetect_if_missing");
                return (false, self.state.clone());
            }
        };
        let size = match std::fs::metadata(&path) {
            Ok(metadata) => metadata.len(),
            Err(_) => return (false, self.state.clone()),
        };
        let mut changed = self.note_resolved_path(&path);
        let jumped_mid_file = self.advance_to_start(size);
        if size == self.offset {
            return (changed, self.state.clone());
        }
        let chunk = match read_tail(&path, self.offset, MAX_POLL_READ_BYTES) {
            Ok(chunk) => chunk,
            Err(_) => return (changed, self.state.clone()),
        };
        if self.consume_chunk(&chunk, jumped_mid_file, now) {
            changed = true;
        }
        (changed, self.state.clone())
    }

    /// `None` means the path is ready. `Some(found)` short-circuits the poll.
    fn redetect_if_missing(&mut self, now: f64) -> Option<bool> {
        debug_assert!(now.is_finite());
        let is_file = self.resolved_path.as_deref().is_some_and(Path::is_file);
        if is_file {
            return None;
        }
        if self.initialized && now - self.last_redetect_at < REDETECT_INTERVAL_SECONDS {
            return Some(false);
        }
        self.last_redetect_at = now;
        self.resolved_path = detect_client_txt_path(
            &self.config.configured_path,
            &self.config.env_override,
            &self.config.home,
            &self.config.steam_library_roots,
        );
        if self.resolved_path.is_none() {
            self.initialized = true;
            let was_found = self.state.found;
            self.state.found = false;
            self.state.log_path = self.config.configured_path.clone();
            return Some(was_found);
        }
        self.offset = 0;
        self.initialized = false;
        debug_assert_eq!(self.offset, 0);
        None
    }

    fn note_resolved_path(&mut self, path: &Path) -> bool {
        let path_text = path.to_string_lossy().into_owned();
        debug_assert!(!path_text.is_empty());
        if self.state.found && self.state.log_path == path_text {
            return false;
        }
        self.state.found = true;
        self.state.log_path = path_text;
        debug_assert!(self.state.found);
        true
    }

    /// Seek to the last 256 KB on the first read, or restart after truncation.
    /// Returns true when the seek jumped into the middle of a line.
    fn advance_to_start(&mut self, size: u64) -> bool {
        if !self.initialized {
            let start = size.saturating_sub(INITIAL_TAIL_BYTES);
            self.offset = start;
            self.initialized = true;
            debug_assert!(self.offset <= size);
            return start > 0;
        }
        if size < self.offset {
            self.offset = 0;
        }
        debug_assert!(self.offset <= size);
        false
    }

    /// Consume only complete lines and keep the offset at the last newline.
    fn consume_chunk(&mut self, chunk: &[u8], jumped_mid_file: bool, now: f64) -> bool {
        debug_assert!(chunk.len() as u64 <= MAX_POLL_READ_BYTES);
        let Some(last_newline) = chunk.iter().rposition(|byte| *byte == b'\n') else {
            // A single line longer than the poll budget would stall forever.
            // Such a line cannot be a real event, so skip it to keep progress.
            if chunk.len() as u64 == MAX_POLL_READ_BYTES {
                self.offset = self.offset.saturating_add(MAX_POLL_READ_BYTES);
            }
            return false;
        };
        let complete_len = last_newline + 1;
        debug_assert!(complete_len > 0);
        let previous_offset = self.offset;
        self.offset = self.offset.saturating_add(complete_len as u64);
        debug_assert!(self.offset >= previous_offset);
        let text = decode_utf8_ignoring_invalid(&chunk[..complete_len]);
        let mut lines = text.lines();
        if jumped_mid_file {
            lines.next();
        }
        let mut changed = false;
        for line in lines {
            if let Some(event) = parse_client_log_line(line)
                && self.apply_event(&event, now)
            {
                changed = true;
            }
        }
        changed
    }

    fn apply_event(&mut self, event: &ClientLogEvent, now: f64) -> bool {
        let mut changed = false;
        match event {
            ClientLogEvent::AreaGenerated {
                timestamp,
                area_level,
                area_id,
            } => {
                if Some(*area_level) != self.state.area_level
                    || area_id.as_str() != self.state.area_id.as_str()
                {
                    self.state.area_level = Some(*area_level);
                    self.state.area_id.clone_from(area_id);
                    self.state.last_event_at.clone_from(timestamp);
                    changed = true;
                }
            }
            ClientLogEvent::ZoneEntered { timestamp, zone } => {
                if zone.as_str() != self.state.zone.as_str()
                    || timestamp.as_str() != self.state.last_event_at.as_str()
                {
                    self.state.zone.clone_from(zone);
                    self.state.last_event_at.clone_from(timestamp);
                    let entry = RecentZone {
                        zone: zone.clone(),
                        area_level: self.state.area_level,
                        timestamp: timestamp.clone(),
                    };
                    self.state.record_zone(entry);
                    changed = true;
                }
            }
            ClientLogEvent::LevelUp {
                timestamp,
                character_name,
                character_class,
                character_level,
            } => {
                self.state.character_name.clone_from(character_name);
                self.state.character_class.clone_from(character_class);
                self.state.character_level = Some(*character_level);
                self.state.last_event_at.clone_from(timestamp);
                changed = true;
            }
        }
        if changed {
            self.state.updated_at = now;
        }
        debug_assert!(!changed || self.state.updated_at == now);
        debug_assert!(self.state.recent_zones.len() <= RECENT_ZONES_MAX);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let name = format!("poa-t012-{}-{label}-{count}", std::process::id());
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn write(&self, name: &str, contents: &str) -> PathBuf {
            let path = self.path.join(name);
            std::fs::write(&path, contents).expect("write temp file");
            path
        }

        fn write_bytes(&self, name: &str, contents: &[u8]) -> PathBuf {
            let path = self.path.join(name);
            std::fs::write(&path, contents).expect("write temp bytes");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn append(path: &Path, text: &str) {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .expect("open log for append");
        file.write_all(text.as_bytes()).expect("append log line");
    }

    fn home() -> PathBuf {
        PathBuf::from("/home/tester")
    }

    fn watcher_for(path: &Path) -> ClientLogWatcher {
        let configured = path.to_string_lossy();
        ClientLogWatcher::new(ClientLogConfig::new(configured.as_ref(), "", &home(), &[]))
    }

    fn zone_line(timestamp: &str, zone: &str) -> String {
        format!("{timestamp} 1 a [INFO Client 1] : You have entered {zone}.\n")
    }

    fn area_line(timestamp: &str, level: u32, area_id: &str) -> String {
        format!(
            concat!(
                "{} 1 a [DEBUG Client 1] Generating level {} ",
                "area \"{}\" with seed 1\n"
            ),
            timestamp, level, area_id
        )
    }

    #[test]
    fn parses_english_zone_entered() {
        let event = parse_client_log_line(concat!(
            "2026/12/17 15:20:04 123459 cff94590 [INFO Client 8812] : ",
            "You have entered The Ziggurat Encampment.",
        ));
        assert_eq!(
            event,
            Some(ClientLogEvent::ZoneEntered {
                timestamp: "2026/12/17 15:20:04".to_string(),
                zone: "The Ziggurat Encampment".to_string(),
            })
        );
    }

    #[test]
    fn parses_turkish_zone_entered() {
        let event = parse_client_log_line(concat!(
            "2026/12/17 15:20:04 123459 cff94590 [INFO Client 8812] : ",
            "Ardura Kervanı bölgesine girdiniz.",
        ));
        assert_eq!(
            event,
            Some(ClientLogEvent::ZoneEntered {
                timestamp: "2026/12/17 15:20:04".to_string(),
                zone: "Ardura Kervanı".to_string(),
            })
        );
    }

    #[test]
    fn parses_loading_screen_zone() {
        let event = parse_client_log_line(concat!(
            "2026/12/14 23:32:50 236095390 4cba6a97 [INFO Client 29192] ",
            "[LOADING SCREEN] (Ardura Kervanı) Duration = 5.68791 seconds",
        ));
        assert_eq!(
            event,
            Some(ClientLogEvent::ZoneEntered {
                timestamp: "2026/12/14 23:32:50".to_string(),
                zone: "Ardura Kervanı".to_string(),
            })
        );
    }

    #[test]
    fn ignores_null_and_login_loading_screens() {
        for zone in ["(null)", "null", "login", "LOGIN", "  null  "] {
            let line = format!(
                concat!(
                    "2026/12/14 23:32:50 1 a [INFO Client 1] ",
                    "[LOADING SCREEN] ({}) Duration = 1.0 seconds"
                ),
                zone
            );
            assert_eq!(parse_client_log_line(&line), None, "zone {zone:?}");
        }
    }

    #[test]
    fn parses_level_up_in_english_and_turkish() {
        let english = parse_client_log_line(concat!(
            "2026/12/17 15:24:11 123500 cff94590 [INFO Client 8812] : ",
            "ArifDeadeye (Deadeye) is now level 85",
        ));
        assert_eq!(
            english,
            Some(ClientLogEvent::LevelUp {
                timestamp: "2026/12/17 15:24:11".to_string(),
                character_name: "ArifDeadeye".to_string(),
                character_class: "Deadeye".to_string(),
                character_level: 85,
            })
        );
        let turkish = parse_client_log_line(concat!(
            "2026/12/17 15:24:11 123500 cff94590 [INFO Client 8812] : ",
            "ArifDeadeye (Deadeye) artık seviye 85",
        ));
        assert_eq!(
            turkish.as_ref().map(ClientLogEvent::event_name),
            Some("level_up")
        );
        assert_eq!(
            turkish,
            Some(ClientLogEvent::LevelUp {
                timestamp: "2026/12/17 15:24:11".to_string(),
                character_name: "ArifDeadeye".to_string(),
                character_class: "Deadeye".to_string(),
                character_level: 85,
            })
        );
    }

    #[test]
    fn parses_area_generated() {
        let event = parse_client_log_line(concat!(
            "2026/12/17 15:20:01 123456 cff94590 [DEBUG Client 8812] ",
            "Generating level 68 area \"G3_1\" with seed 999",
        ));
        assert_eq!(
            event,
            Some(ClientLogEvent::AreaGenerated {
                timestamp: "2026/12/17 15:20:01".to_string(),
                area_level: 68,
                area_id: "G3_1".to_string(),
            })
        );
    }

    #[test]
    fn ignores_noise_empty_and_missing_timestamp() {
        assert_eq!(parse_client_log_line(""), None);
        assert_eq!(parse_client_log_line("   \t "), None);
        assert_eq!(
            parse_client_log_line("2026/12/17 15:24:12 [INFO Client 8812] random noise"),
            None
        );
        assert_eq!(parse_client_log_line("You have entered Clearfell."), None);
    }

    #[test]
    fn invalid_utf8_is_ignored_like_python() {
        let bytes = [0xFF, 0xFE, b'a', 0xC3, 0x28, b'b'];
        let text = decode_utf8_ignoring_invalid(&bytes);
        assert_eq!(text, "a(b");
        assert_eq!(decode_utf8_ignoring_invalid(b"plain"), "plain");
        assert_eq!(decode_utf8_ignoring_invalid(b""), "");
    }

    #[test]
    fn expands_only_home_shortcuts() {
        let home = home();
        assert_eq!(
            expand_user_path("~/logs/Client.txt", &home),
            home.join("logs/Client.txt")
        );
        assert_eq!(expand_user_path("~", &home), home);
        assert_eq!(
            expand_user_path(r"~\logs\Client.txt", &home),
            home.join(r"logs\Client.txt")
        );
        assert_eq!(
            expand_user_path("/absolute/Client.txt", &home),
            PathBuf::from("/absolute/Client.txt")
        );
        assert_eq!(
            expand_user_path("~other/Client.txt", &home),
            PathBuf::from("~other/Client.txt")
        );
    }

    #[test]
    fn validates_an_existing_client_txt() {
        let dir = TempDir::new("validate");
        let logs = dir.path().join("logs");
        std::fs::create_dir_all(&logs).expect("create logs dir");
        let client = logs.join("Client.txt");
        std::fs::write(&client, "").expect("write Client.txt");
        let secret = dir.write("secrets.txt", "x");

        let quoted = format!("  \"{}\" ", client.display());
        assert_eq!(
            validate_client_txt_path(&quoted, &home()).expect("valid Client.txt"),
            client
        );
        let empty = validate_client_txt_path("", &home()).expect("empty clears the override");
        assert!(empty.as_os_str().is_empty());

        assert_eq!(
            validate_client_txt_path(&secret.to_string_lossy(), &home()),
            Err(ClientLogError::NotClientTxt)
        );
        assert_eq!(
            validate_client_txt_path(
                &logs.join("missing").join("Client.txt").to_string_lossy(),
                &home()
            ),
            Err(ClientLogError::NotFound)
        );
        let directory_named_client = logs.join("DirectoryClient.txt");
        std::fs::create_dir_all(&directory_named_client).expect("create dir");
        assert_eq!(
            validate_client_txt_path(&directory_named_client.to_string_lossy(), &home()),
            Err(ClientLogError::NotClientTxt)
        );
        // A case-insensitive filesystem would see logs/Client.txt, so use a fresh parent.
        let client_dir = dir.path().join("case").join("client.txt");
        std::fs::create_dir_all(&client_dir).expect("create dir");
        assert_eq!(
            validate_client_txt_path(&client_dir.to_string_lossy(), &home()),
            Err(ClientLogError::NotFound)
        );
    }

    #[test]
    fn error_messages_match_the_original() {
        assert_eq!(
            ClientLogError::NotClientTxt.to_string(),
            "The log path must point to Path of Exile 2's Client.txt file."
        );
        assert_eq!(
            ClientLogError::NotFound.to_string(),
            "Client.txt was not found at that path."
        );
    }

    #[test]
    fn parses_steam_library_paths_with_deduplication() {
        let vdf = r#""libraryfolders"
{
    "0" { "path" "C:\\Program Files (x86)\\Steam" }
    "1" { "path" "D:\\SteamLibrary" }
    "2" { "path" "D:\\SteamLibrary" }
    "3" { "path" "d:\\steamlibrary" }
}"#;
        let roots = parse_steam_library_paths(vdf);
        assert_eq!(
            roots,
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary"),
            ]
        );
        assert!(parse_steam_library_paths("no paths here").is_empty());
    }

    #[test]
    fn steam_and_client_candidates_cover_the_original_locations() {
        let home = home();
        let vdf_candidates = steam_library_vdf_candidates(&home);
        assert_eq!(vdf_candidates.len(), 4);
        assert!(vdf_candidates.contains(&home.join(".steam/steam/steamapps/libraryfolders.vdf")));

        let steam_root = PathBuf::from("/steam/library");
        let candidates = client_txt_candidates(&home, std::slice::from_ref(&steam_root));
        assert!(
            candidates
                .contains(&steam_root.join("steamapps/common/Path of Exile 2/logs/Client.txt"))
        );
        assert!(candidates.contains(&PathBuf::from(
            "C:/Program Files (x86)/Steam/steamapps/common/Path of Exile 2/logs/Client.txt"
        )));
        assert!(candidates.contains(&PathBuf::from("G:/Games/Path of Exile 2/logs/Client.txt")));
        assert!(candidates.contains(
            &home.join(".local/share/Steam/steamapps/common/Path of Exile 2/logs/Client.txt")
        ));
        assert!(candidates.iter().all(|path| path.ends_with("Client.txt")));
        let unique = candidates
            .iter()
            .map(|path| path.to_string_lossy().to_lowercase())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(unique.len(), candidates.len());
    }

    #[test]
    fn detects_configured_then_environment_then_known_locations() {
        let dir = TempDir::new("detect");
        let home_dir = dir.path().join("home");
        std::fs::create_dir_all(&home_dir).expect("create home");
        let configured = dir.write("ConfiguredClient.txt", "");
        let from_env = dir.write("EnvClient.txt", "");

        assert_eq!(
            detect_client_txt_path(&configured.to_string_lossy(), "", &home_dir, &[]),
            Some(configured.clone())
        );
        assert_eq!(
            detect_client_txt_path("", &from_env.to_string_lossy(), &home_dir, &[]),
            Some(from_env)
        );
        assert_eq!(detect_client_txt_path("", "", &home_dir, &[]), None);

        let steam_root = dir.path().join("steam");
        let steam_log = steam_root.join("steamapps/common/Path of Exile 2/logs/Client.txt");
        std::fs::create_dir_all(steam_log.parent().expect("parent")).expect("create steam log dir");
        std::fs::write(&steam_log, "").expect("write steam log");
        assert_eq!(
            detect_client_txt_path("", "", &home_dir, &[steam_root]),
            Some(steam_log)
        );
    }

    #[test]
    fn detects_the_linux_home_steam_location() {
        let dir = TempDir::new("detect-home");
        let home_dir = dir.path().join("home");
        let log =
            home_dir.join(".local/share/Steam/steamapps/common/Path of Exile 2/logs/Client.txt");
        std::fs::create_dir_all(log.parent().expect("parent")).expect("create dir");
        std::fs::write(&log, "").expect("write log");
        assert_eq!(detect_client_txt_path("", "", &home_dir, &[]), Some(log));
    }

    #[test]
    fn discovers_steam_roots_from_vdf_files() {
        let dir = TempDir::new("steam-vdf");
        let vdf = dir.write(
            "libraryfolders.vdf",
            r#""libraryfolders" { "0" { "path" "C:\\Steam" } "1" { "path" "D:\\Games" } }"#,
        );
        let missing = dir.path().join("missing.vdf");
        let roots = discover_steam_library_roots(&[missing, vdf]);
        assert_eq!(
            roots,
            vec![PathBuf::from(r"C:\Steam"), PathBuf::from(r"D:\Games")]
        );
    }

    #[test]
    fn reads_only_bounded_tail_bytes() {
        let dir = TempDir::new("bounded");
        let log = dir.write("Client.txt", "0123456789");
        assert_eq!(read_tail(&log, 2, 5).expect("read"), b"23456");
        assert_eq!(
            read_tail(&log, 0, u64::MAX).expect("read all"),
            b"0123456789"
        );
    }

    #[test]
    fn watcher_tails_incrementally() {
        let dir = TempDir::new("incremental");
        let log = dir.write(
            "Client.txt",
            &format!(
                "{}{}",
                area_line("2026/12/17 15:00:00", 65, "Map1"),
                zone_line("2026/12/17 15:00:02", "Clearfell"),
            ),
        );
        let mut watcher = watcher_for(&log);
        let (changed, state) = watcher.poll(100.0);
        assert!(changed);
        assert!(state.found);
        assert_eq!(state.zone, "Clearfell");
        assert_eq!(state.area_level, Some(65));
        assert_eq!(state.updated_at, 100.0);

        let (changed, _) = watcher.poll(101.0);
        assert!(!changed);

        append(
            &log,
            &format!(
                "{}{}{}",
                "2026/12/17 15:05:10 3 a [INFO Client 1] : ArifRanger (Deadeye) is now level 66\n",
                area_line("2026/12/17 15:06:00", 66, "Map2"),
                zone_line("2026/12/17 15:06:03", "Ogham Manor"),
            ),
        );
        let (changed, state) = watcher.poll(102.0);
        assert!(changed);
        assert_eq!(state.character_name, "ArifRanger");
        assert_eq!(state.character_class, "Deadeye");
        assert_eq!(state.character_level, Some(66));
        assert_eq!(state.zone, "Ogham Manor");
        assert_eq!(state.area_level, Some(66));
        assert_eq!(state.recent_zones.len(), 2);
        assert_eq!(state.recent_zones[0].zone, "Ogham Manor");
        assert_eq!(state.recent_zones[1].zone, "Clearfell");
    }

    #[test]
    fn watcher_waits_for_a_complete_line() {
        let dir = TempDir::new("partial");
        let log = dir.write("Client.txt", &zone_line("2026/12/17 15:00:00", "Clearfell"));
        let mut watcher = watcher_for(&log);
        watcher.poll(1.0);

        append(
            &log,
            "2026/12/17 15:01:00 2 a [INFO Client 1] : You have ent",
        );
        let (changed, state) = watcher.poll(2.0);
        assert!(!changed);
        assert_eq!(state.zone, "Clearfell");

        append(&log, "ered Ogham Manor.\n");
        let (changed, state) = watcher.poll(3.0);
        assert!(changed);
        assert_eq!(state.zone, "Ogham Manor");
    }

    #[test]
    fn initial_read_at_exactly_256_kb_keeps_the_first_line() {
        let dir = TempDir::new("boundary");
        let zone = zone_line("2026/12/17 15:00:00", "Boundary Zone");
        let mut content = zone.clone();
        let padding = INITIAL_TAIL_BYTES as usize - zone.len() - 1;
        content.push_str(&"x".repeat(padding));
        content.push('\n');
        assert_eq!(content.len(), INITIAL_TAIL_BYTES as usize);
        let log = dir.write("Client.txt", &content);

        let mut watcher = watcher_for(&log);
        let (_, state) = watcher.poll(1.0);
        assert_eq!(state.zone, "Boundary Zone");
    }

    #[test]
    fn initial_read_skips_the_partial_line_before_the_tail() {
        let dir = TempDir::new("tail");
        let mut content = zone_line("2026/12/17 14:00:00", "Old Zone");
        while content.len() < INITIAL_TAIL_BYTES as usize + 1024 {
            content.push_str("2026/12/17 14:00:01 1 a [INFO Client 1] noise filler line\n");
        }
        content.push_str(&zone_line("2026/12/17 15:00:00", "New Zone"));
        let log = dir.write("Client.txt", &content);

        let mut watcher = watcher_for(&log);
        let (_, state) = watcher.poll(1.0);
        assert_eq!(state.zone, "New Zone");
        assert!(
            !state
                .recent_zones
                .iter()
                .any(|entry| entry.zone == "Old Zone")
        );
    }

    #[test]
    fn truncation_restarts_from_the_beginning() {
        let dir = TempDir::new("truncate");
        let mut old = zone_line("2026/12/17 15:00:00", "Old Zone");
        for _ in 0..50 {
            old.push_str("2026/12/17 15:00:01 1 a [INFO Client 1] noise\n");
        }
        let log = dir.write("Client.txt", &old);
        let mut watcher = watcher_for(&log);
        let (_, state) = watcher.poll(1.0);
        assert_eq!(state.zone, "Old Zone");

        let new = zone_line("2026/12/17 15:01:00", "New Zone");
        assert!(new.len() < old.len());
        std::fs::write(&log, new).expect("truncate log");
        let (_, state) = watcher.poll(2.0);
        assert_eq!(state.zone, "New Zone");
        assert_eq!(state.recent_zones[0].zone, "New Zone");
    }

    #[test]
    fn recent_zones_are_capped_and_replaced() {
        let dir = TempDir::new("recent");
        let log = dir.write("Client.txt", "");
        let mut watcher = watcher_for(&log);
        watcher.poll(1.0);
        for index in 0..7 {
            append(
                &log,
                &zone_line(
                    &format!("2026/12/17 15:00:{index:02}"),
                    &format!("Zone {index}"),
                ),
            );
        }
        watcher.poll(2.0);
        let state = watcher.state();
        assert_eq!(state.recent_zones.len(), RECENT_ZONES_MAX);
        let zones: Vec<&str> = state
            .recent_zones
            .iter()
            .map(|entry| entry.zone.as_str())
            .collect();
        assert_eq!(zones, ["Zone 6", "Zone 5", "Zone 4", "Zone 3", "Zone 2"]);

        append(&log, &zone_line("2026/12/17 15:10:00", "Zone 6"));
        watcher.poll(3.0);
        let state = watcher.state();
        assert_eq!(state.recent_zones.len(), RECENT_ZONES_MAX);
        assert_eq!(state.recent_zones[0].zone, "Zone 6");
        assert_eq!(state.recent_zones[0].timestamp, "2026/12/17 15:10:00");
        assert_eq!(
            state
                .recent_zones
                .iter()
                .filter(|entry| entry.zone == "Zone 6")
                .count(),
            1
        );
    }

    #[test]
    fn recent_zone_keeps_the_area_level_at_zone_entry() {
        let dir = TempDir::new("recent-area");
        let log = dir.write("Client.txt", &zone_line("2026/12/17 15:00:00", "First"));
        let mut watcher = watcher_for(&log);
        watcher.poll(1.0);
        assert_eq!(watcher.state().recent_zones[0].area_level, None);

        append(&log, &area_line("2026/12/17 15:00:01", 70, "G3_1"));
        watcher.poll(2.0);
        assert_eq!(watcher.state().area_level, Some(70));
        assert_eq!(watcher.state().recent_zones[0].area_level, None);

        append(&log, &zone_line("2026/12/17 15:00:02", "Second"));
        watcher.poll(3.0);
        assert_eq!(watcher.state().recent_zones[0].area_level, Some(70));
    }

    #[test]
    fn a_repeated_area_line_is_unchanged() {
        let dir = TempDir::new("repeat-area");
        let line = area_line("2026/12/17 15:00:00", 68, "G3_1");
        let log = dir.write("Client.txt", &line);
        let mut watcher = watcher_for(&log);
        assert!(watcher.poll(1.0).0);
        append(&log, &line);
        assert!(!watcher.poll(2.0).0);
        assert_eq!(watcher.state().updated_at, 1.0);
    }

    #[test]
    fn missing_and_invalid_paths_report_not_found() {
        let dir = TempDir::new("missing");
        let missing = dir.path().join("Client.txt");
        let mut watcher = watcher_for(&missing);
        let (changed, state) = watcher.poll(1.0);
        assert!(!changed);
        assert!(!state.found);
        assert_eq!(state.log_path, missing.to_string_lossy());

        let directory = dir.path().join("logs");
        std::fs::create_dir_all(&directory).expect("create dir");
        let mut watcher = watcher_for(&directory);
        let (_, state) = watcher.poll(2.0);
        assert!(!state.found);
        assert_eq!(state.log_path, directory.to_string_lossy());
    }

    #[test]
    fn redetect_waits_fifteen_seconds() {
        let dir = TempDir::new("redetect");
        let log = dir.path().join("Client.txt");
        let mut watcher = watcher_for(&log);
        let (changed, state) = watcher.poll(100.0);
        assert!(!changed);
        assert!(!state.found);

        std::fs::write(&log, zone_line("2026/12/17 15:00:00", "Clearfell")).expect("create log");
        let (changed, state) = watcher.poll(101.0);
        assert!(!changed);
        assert!(!state.found);

        let (changed, state) = watcher.poll(115.0);
        assert!(changed);
        assert!(state.found);
        assert_eq!(state.zone, "Clearfell");
    }

    #[test]
    fn set_path_resets_and_scans_the_new_log() {
        let dir = TempDir::new("set-path");
        let first = dir.write(
            "FirstClient.txt",
            &zone_line("2026/12/17 15:00:00", "First"),
        );
        let second = dir.write(
            "SecondClient.txt",
            &zone_line("2026/12/17 15:01:00", "Second"),
        );
        let mut watcher = watcher_for(&first);
        watcher.poll(1.0);
        assert_eq!(watcher.state().zone, "First");

        let state = watcher.set_path(&second.to_string_lossy(), 2.0);
        assert_eq!(state.zone, "Second");
        assert_eq!(state.log_path, second.to_string_lossy());
        assert_eq!(state.recent_zones.len(), 1);
    }

    #[test]
    fn log_path_change_marks_the_state_changed() {
        let dir = TempDir::new("path-change");
        let first = dir.write("FirstClient.txt", "");
        let second = dir.write("SecondClient.txt", "");
        let mut watcher = watcher_for(&first);
        assert!(watcher.poll(1.0).0);
        assert!(!watcher.poll(2.0).0);
        // Point the watcher at another existing file through the config path.
        watcher.config.configured_path = second.to_string_lossy().into_owned();
        watcher.resolved_path = None;
        let (changed, state) = watcher.poll(16.0);
        assert!(changed);
        assert_eq!(state.log_path, second.to_string_lossy());
    }

    #[test]
    fn invalid_utf8_in_the_log_is_ignored() {
        let dir = TempDir::new("utf8");
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend_from_slice(zone_line("2026/12/17 15:00:00", "Clearfell").as_bytes());
        let log = dir.write_bytes("Client.txt", &bytes);
        let mut watcher = watcher_for(&log);
        let (_, state) = watcher.poll(1.0);
        assert_eq!(state.zone, "Clearfell");
    }

    #[test]
    fn state_serializes_with_the_exact_json_names() {
        let default_state = ClientLogState::default();
        assert_eq!(
            serde_json::to_string(&default_state).expect("serialize"),
            concat!(
                r#"{"found":false,"log_path":"","zone":"","area_id":"","area_level":null,"#,
                r#""character_name":"","character_class":"","character_level":null,"#,
                r#""last_event_at":"","updated_at":0.0,"recent_zones":[]}"#
            )
        );

        let dir = TempDir::new("json");
        let log = dir.write(
            "Client.txt",
            &format!(
                "{}{}{}",
                area_line("2026/12/17 15:00:00", 68, "G3_1"),
                zone_line("2026/12/17 15:00:01", "Clearfell"),
                "2026/12/17 15:00:02 1 a [INFO Client 1] : Arif (Deadeye) is now level 85\n",
            ),
        );
        let mut watcher = watcher_for(&log);
        watcher.poll(1000.5);
        let value = serde_json::to_value(watcher.state()).expect("serialize state");
        let keys: Vec<&str> = value
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "found",
                "log_path",
                "zone",
                "area_id",
                "area_level",
                "character_name",
                "character_class",
                "character_level",
                "last_event_at",
                "updated_at",
                "recent_zones",
            ]
        );
        assert_eq!(value["found"], serde_json::json!(true));
        assert_eq!(value["zone"], serde_json::json!("Clearfell"));
        assert_eq!(value["area_level"], serde_json::json!(68));
        assert_eq!(value["character_level"], serde_json::json!(85));
        assert_eq!(value["updated_at"], serde_json::json!(1000.5));
        let entry = value["recent_zones"][0].as_object().expect("zone object");
        let entry_keys: Vec<&str> = entry.keys().map(String::as_str).collect();
        assert_eq!(entry_keys, ["zone", "area_level", "timestamp"]);
        assert_eq!(
            value["recent_zones"][0]["area_level"],
            serde_json::json!(68)
        );
    }
}
