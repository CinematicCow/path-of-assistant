//! Port of backend/app/config.py.
//!
//! Precedence is process environment, then `.env` file, then default. Resolution is pure so
//! tests never mutate the process environment.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Maximum bytes read from a `.env` file. A config file is small; a larger one is a mistake.
pub const MAX_ENV_FILE_BYTES: u64 = 1024 * 1024;

/// Number of local CLI providers. Must equal the variant count of [`CliProvider`].
pub const PROVIDER_COUNT: usize = 10;

pub const DEFAULT_CLI_TIMEOUT_SECONDS: u64 = 120;
pub const DEFAULT_AGY_TIMEOUT_SECONDS: u64 = 120;
pub const DEFAULT_CACHE_TTL_SECONDS: u64 = 43_200;
pub const DEFAULT_MAX_PAGE_CHARS: usize = 12_000;
pub const DEFAULT_CORS_ORIGINS: &str = "http://localhost:3000,http://localhost:3001";

/// Accepted timeout range in seconds. A longer timeout can stall a session for minutes.
pub const MIN_TIMEOUT_SECONDS: u64 = 1;
pub const MAX_TIMEOUT_SECONDS: u64 = 600;

/// Accepted cache lifetime range in seconds. Zero disables caching; 30 days is the stale limit.
pub const MIN_CACHE_TTL_SECONDS: u64 = 0;
pub const MAX_CACHE_TTL_SECONDS: u64 = 2_592_000;

/// Accepted range for page text sent to a model.
pub const MIN_MAX_PAGE_CHARS: usize = 1;
pub const MAX_MAX_PAGE_CHARS: usize = 1_000_000;

/// Local AI CLI runtime provider, matching the Python `CliProvider` literal.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CliProvider {
    #[default]
    Agy,
    Gemini,
    Codex,
    Claude,
    Opencode,
    Cursor,
    Copilot,
    Qwen,
    Amp,
    Goose,
}

impl CliProvider {
    /// Every provider, in the order of the Python literal.
    pub const ALL: [CliProvider; PROVIDER_COUNT] = [
        CliProvider::Agy,
        CliProvider::Gemini,
        CliProvider::Codex,
        CliProvider::Claude,
        CliProvider::Opencode,
        CliProvider::Cursor,
        CliProvider::Copilot,
        CliProvider::Qwen,
        CliProvider::Amp,
        CliProvider::Goose,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            CliProvider::Agy => "agy",
            CliProvider::Gemini => "gemini",
            CliProvider::Codex => "codex",
            CliProvider::Claude => "claude",
            CliProvider::Opencode => "opencode",
            CliProvider::Cursor => "cursor",
            CliProvider::Copilot => "copilot",
            CliProvider::Qwen => "qwen",
            CliProvider::Amp => "amp",
            CliProvider::Goose => "goose",
        }
    }

    /// Parse a provider name. Case and surrounding whitespace are ignored.
    pub fn parse(value: &str) -> Option<CliProvider> {
        let normalized = value.trim().to_ascii_lowercase();
        CliProvider::ALL
            .into_iter()
            .find(|provider| provider.as_str() == normalized)
    }

    /// Index into provider tables. The enum is fieldless, so the discriminant is the index.
    pub fn index(self) -> usize {
        let index = self as usize;
        assert!(
            index < PROVIDER_COUNT,
            "provider index within provider table"
        );
        index
    }

    fn env_prefix(self) -> &'static str {
        match self {
            CliProvider::Agy => "AGY",
            CliProvider::Gemini => "GEMINI",
            CliProvider::Codex => "CODEX",
            CliProvider::Claude => "CLAUDE",
            CliProvider::Opencode => "OPENCODE",
            CliProvider::Cursor => "CURSOR",
            CliProvider::Copilot => "COPILOT",
            CliProvider::Qwen => "QWEN",
            CliProvider::Amp => "AMP",
            CliProvider::Goose => "GOOSE",
        }
    }
}

/// One provider's binary and model names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSettings {
    pub bin: String,
    pub fast_model: String,
    pub auto_model: String,
    pub deep_model: String,
}

struct ProviderDefaults {
    bin: &'static str,
    fast: &'static str,
    auto: &'static str,
    deep: &'static str,
}

/// Defaults from config.py, indexed by [`CliProvider::index`].
const PROVIDER_DEFAULTS: [ProviderDefaults; PROVIDER_COUNT] = [
    ProviderDefaults {
        bin: "agy",
        fast: "gemini-4-neon-low",
        auto: "gemini-4-neon-medium",
        deep: "gemini-4-neon-high",
    },
    ProviderDefaults {
        bin: "gemini",
        fast: "gemini-2.5-flash",
        auto: "gemini-2.5-pro",
        deep: "gemini-2.5-pro",
    },
    ProviderDefaults {
        bin: "codex",
        fast: "",
        auto: "",
        deep: "",
    },
    ProviderDefaults {
        bin: "claude",
        fast: "haiku",
        auto: "sonnet",
        deep: "opus",
    },
    ProviderDefaults {
        bin: "opencode",
        fast: "",
        auto: "",
        deep: "",
    },
    ProviderDefaults {
        bin: "agent",
        fast: "",
        auto: "",
        deep: "",
    },
    ProviderDefaults {
        bin: "copilot",
        fast: "",
        auto: "",
        deep: "",
    },
    ProviderDefaults {
        bin: "qwen",
        fast: "",
        auto: "",
        deep: "",
    },
    ProviderDefaults {
        bin: "amp",
        fast: "",
        auto: "",
        deep: "",
    },
    ProviderDefaults {
        bin: "goose",
        fast: "",
        auto: "",
        deep: "",
    },
];

impl ProviderSettings {
    fn from_defaults(index: usize) -> ProviderSettings {
        assert!(
            index < PROVIDER_COUNT,
            "provider index within defaults table"
        );
        let defaults = &PROVIDER_DEFAULTS[index];
        ProviderSettings {
            bin: defaults.bin.to_string(),
            fast_model: defaults.fast.to_string(),
            auto_model: defaults.auto.to_string(),
            deep_model: defaults.deep.to_string(),
        }
    }
}

/// Every setting from config.py plus the Rust-only data and env file paths.
#[derive(Clone, PartialEq, Eq)]
pub struct Settings {
    pub cli_provider: CliProvider,
    pub cli_timeout_seconds: u64,
    pub cli_fallback_provider: String,
    pub agy_timeout_seconds: u64,
    pub providers: [ProviderSettings; PROVIDER_COUNT],
    pub redis_url: String,
    pub tavily_api_key: String,
    pub jina_api_key: String,
    pub poe2_client_txt: String,
    pub pob2_install_dir: String,
    pub trade_price_check_enabled: bool,
    pub cache_ttl_seconds: u64,
    pub max_page_chars: usize,
    pub cors_origins: String,
    pub poa_data_dir: Option<PathBuf>,
    pub env_file: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            cli_provider: CliProvider::default(),
            cli_timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            cli_fallback_provider: String::new(),
            agy_timeout_seconds: DEFAULT_AGY_TIMEOUT_SECONDS,
            providers: std::array::from_fn(ProviderSettings::from_defaults),
            redis_url: String::new(),
            tavily_api_key: String::new(),
            jina_api_key: String::new(),
            poe2_client_txt: String::new(),
            pob2_install_dir: String::new(),
            trade_price_check_enabled: false,
            cache_ttl_seconds: DEFAULT_CACHE_TTL_SECONDS,
            max_page_chars: DEFAULT_MAX_PAGE_CHARS,
            cors_origins: DEFAULT_CORS_ORIGINS.to_string(),
            poa_data_dir: None,
            env_file: None,
        }
    }
}

/// Manual `Debug` keeps secrets out of logs: keys, tokens, and the Client.txt path are hidden.
impl fmt::Debug for Settings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Settings")
            .field("cli_provider", &self.cli_provider)
            .field("cli_timeout_seconds", &self.cli_timeout_seconds)
            .field("cli_fallback_provider", &self.cli_fallback_provider)
            .field("agy_timeout_seconds", &self.agy_timeout_seconds)
            .field("providers", &self.providers)
            .field("redis_url", &Secret(&self.redis_url))
            .field("tavily_api_key", &Secret(&self.tavily_api_key))
            .field("jina_api_key", &Secret(&self.jina_api_key))
            .field("poe2_client_txt", &Secret(&self.poe2_client_txt))
            .field("pob2_install_dir", &self.pob2_install_dir)
            .field("trade_price_check_enabled", &self.trade_price_check_enabled)
            .field("cache_ttl_seconds", &self.cache_ttl_seconds)
            .field("max_page_chars", &self.max_page_chars)
            .field("cors_origins", &self.cors_origins)
            .field("poa_data_dir", &self.poa_data_dir)
            .field("env_file", &self.env_file)
            .finish()
    }
}

/// Debug view of a secret: an empty value stays visible, any value is hidden.
struct Secret<'a>(&'a str);

impl fmt::Debug for Secret<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            formatter.write_str("\"\"")
        } else {
            formatter.write_str("\"[redacted]\"")
        }
    }
}

/// A settings failure. Invalid data is reported, never silently replaced.
#[derive(Debug)]
pub enum SettingsError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    FileTooLarge {
        path: PathBuf,
        limit: u64,
    },
    InvalidUtf8 {
        path: PathBuf,
    },
    InvalidProvider {
        value: String,
    },
    InvalidValue {
        key: String,
        value: String,
    },
    OutOfRange {
        key: String,
        value: String,
        min: String,
        max: String,
    },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::Io { path, source } => {
                write!(formatter, "cannot read {}: {source}", path.display())
            }
            SettingsError::FileTooLarge { path, limit } => {
                write!(formatter, "{} is larger than {limit} bytes", path.display())
            }
            SettingsError::InvalidUtf8 { path } => {
                write!(formatter, "{} is not valid UTF-8", path.display())
            }
            SettingsError::InvalidProvider { value } => {
                write!(formatter, "invalid CLI provider: {value}")
            }
            SettingsError::InvalidValue { key, value } => {
                write!(formatter, "invalid value for {key}: {value}")
            }
            SettingsError::OutOfRange {
                key,
                value,
                min,
                max,
            } => write!(formatter, "{key} is {value}, outside {min}..={max}"),
        }
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SettingsError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl Settings {
    /// Load settings from the process environment and, when given, a `.env` file.
    ///
    /// A missing file contributes no values, matching pydantic-settings.
    pub fn load(env_file: Option<&Path>) -> Result<Settings, SettingsError> {
        let env_vars = process_env();
        let file_path = match env_file {
            Some(path) => Some(path.to_path_buf()),
            None => non_empty_path(env_vars.get("POA_ENV_FILE")),
        };
        let file_vars = match &file_path {
            Some(path) => parse_env_file(path)?,
            None => BTreeMap::new(),
        };
        let mut settings = Settings::resolve(&env_vars, &file_vars)?;
        if file_path.is_some() {
            settings.env_file = file_path;
        }
        Ok(settings)
    }

    /// Load from the process environment, honoring `POA_ENV_FILE` when set.
    pub fn from_env() -> Result<Settings, SettingsError> {
        Settings::load(None)
    }

    /// Resolve settings from already collected maps. Precedence: environment, file, default.
    pub fn resolve(
        env: &BTreeMap<String, String>,
        file: &BTreeMap<String, String>,
    ) -> Result<Settings, SettingsError> {
        let resolver = Resolver { env, file };
        let providers = resolve_providers(&resolver)?;
        let settings = Settings {
            cli_provider: resolver.provider("CLI_PROVIDER", CliProvider::default())?,
            cli_timeout_seconds: resolver.bounded(
                "CLI_TIMEOUT_SECONDS",
                DEFAULT_CLI_TIMEOUT_SECONDS,
                MIN_TIMEOUT_SECONDS,
                MAX_TIMEOUT_SECONDS,
            )?,
            cli_fallback_provider: resolver.string("CLI_FALLBACK_PROVIDER", ""),
            agy_timeout_seconds: resolver.bounded(
                "AGY_TIMEOUT_SECONDS",
                DEFAULT_AGY_TIMEOUT_SECONDS,
                MIN_TIMEOUT_SECONDS,
                MAX_TIMEOUT_SECONDS,
            )?,
            providers,
            redis_url: resolver.string("REDIS_URL", ""),
            tavily_api_key: resolver.string("TAVILY_API_KEY", ""),
            jina_api_key: resolver.string("JINA_API_KEY", ""),
            poe2_client_txt: resolver.string("POE2_CLIENT_TXT", ""),
            pob2_install_dir: resolver.string("POB2_INSTALL_DIR", ""),
            trade_price_check_enabled: resolver.boolean("TRADE_PRICE_CHECK_ENABLED", false)?,
            cache_ttl_seconds: resolver.bounded(
                "CACHE_TTL_SECONDS",
                DEFAULT_CACHE_TTL_SECONDS,
                MIN_CACHE_TTL_SECONDS,
                MAX_CACHE_TTL_SECONDS,
            )?,
            max_page_chars: resolver.bounded(
                "MAX_PAGE_CHARS",
                DEFAULT_MAX_PAGE_CHARS,
                MIN_MAX_PAGE_CHARS,
                MAX_MAX_PAGE_CHARS,
            )?,
            cors_origins: resolver.string("CORS_ORIGINS", DEFAULT_CORS_ORIGINS),
            poa_data_dir: resolver.path("POA_DATA_DIR"),
            env_file: resolver.path("POA_ENV_FILE"),
        };
        debug_assert_eq!(settings.providers.len(), PROVIDER_COUNT);
        Ok(settings)
    }

    /// CORS origins split on commas, trimmed, blanks dropped.
    pub fn cors_origin_list(&self) -> Vec<String> {
        let origins: Vec<String> = self
            .cors_origins
            .split(',')
            .map(str::trim)
            .filter(|origin| !origin.is_empty())
            .map(str::to_string)
            .collect();
        debug_assert!(origins.len() <= self.cors_origins.len() + 1);
        origins
    }

    /// The configured fallback CLI, or None when unset, unknown, or the main provider.
    pub fn fallback_cli_provider(&self) -> Option<CliProvider> {
        let normalized = self.cli_fallback_provider.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return None;
        }
        let provider = CliProvider::parse(&normalized)?;
        if provider == self.cli_provider {
            return None;
        }
        Some(provider)
    }

    pub fn active_cli_bin(&self) -> &str {
        self.cli_bin_for(self.cli_provider)
    }

    pub fn cli_bin_for(&self, provider: CliProvider) -> &str {
        let index = provider.index();
        assert!(
            index < self.providers.len(),
            "provider index within settings table"
        );
        &self.providers[index].bin
    }

    /// Active models as (fast, auto, deep).
    pub fn active_cli_models(&self) -> (&str, &str, &str) {
        self.cli_models_for(self.cli_provider)
    }

    /// One provider's models as (fast, auto, deep).
    pub fn cli_models_for(&self, provider: CliProvider) -> (&str, &str, &str) {
        let index = provider.index();
        assert!(
            index < self.providers.len(),
            "provider index within settings table"
        );
        let entry = &self.providers[index];
        (&entry.fast_model, &entry.auto_model, &entry.deep_model)
    }

    pub fn cli_timeout_for(&self, provider: CliProvider) -> u64 {
        match provider {
            CliProvider::Agy => self.agy_timeout_seconds,
            _ => self.cli_timeout_seconds,
        }
    }
}

fn resolve_providers(
    resolver: &Resolver<'_>,
) -> Result<[ProviderSettings; PROVIDER_COUNT], SettingsError> {
    let mut providers: [ProviderSettings; PROVIDER_COUNT] =
        std::array::from_fn(ProviderSettings::from_defaults);
    for provider in CliProvider::ALL {
        let index = provider.index();
        let prefix = provider.env_prefix();
        let base = &PROVIDER_DEFAULTS[index];
        providers[index] = ProviderSettings {
            bin: resolver.string(&format!("{prefix}_BIN"), base.bin),
            fast_model: resolver.string(&format!("{prefix}_FAST_MODEL"), base.fast),
            auto_model: resolver.string(&format!("{prefix}_AUTO_MODEL"), base.auto),
            deep_model: resolver.string(&format!("{prefix}_DEEP_MODEL"), base.deep),
        };
    }
    debug_assert_eq!(providers.len(), PROVIDER_COUNT);
    Ok(providers)
}

/// Read a `.env` file with a hard size cap. Missing files yield no values.
pub fn parse_env_file(path: &Path) -> Result<BTreeMap<String, String>, SettingsError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(source) => {
            return Err(SettingsError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut bytes = Vec::new();
    let mut reader = file.take(MAX_ENV_FILE_BYTES + 1);
    reader
        .read_to_end(&mut bytes)
        .map_err(|source| SettingsError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() as u64 > MAX_ENV_FILE_BYTES {
        return Err(SettingsError::FileTooLarge {
            path: path.to_path_buf(),
            limit: MAX_ENV_FILE_BYTES,
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| SettingsError::InvalidUtf8 {
        path: path.to_path_buf(),
    })?;
    let vars = parse_env_text(&text);
    debug_assert!(vars.len() <= text.len());
    Ok(vars)
}

/// Parse dotenv text: comments, blank lines, `KEY=VALUE`, optional surrounding quotes.
pub fn parse_env_text(text: &str) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        vars.insert(key.to_string(), unquote(value.trim()).to_string());
    }
    debug_assert!(vars.len() <= text.len());
    vars
}

fn unquote(value: &str) -> &str {
    let bytes = value.as_bytes();
    if bytes.len() < 2 {
        return value;
    }
    let first = bytes[0];
    let last = bytes[bytes.len() - 1];
    let quoted = (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'');
    if !quoted {
        return value;
    }
    let inner = &value[1..value.len() - 1];
    debug_assert_eq!(inner.len() + 2, value.len());
    inner
}

fn process_env() -> BTreeMap<String, String> {
    std::env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .collect()
}

fn non_empty_path(value: Option<&String>) -> Option<PathBuf> {
    value
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .map(PathBuf::from)
}

struct Resolver<'a> {
    env: &'a BTreeMap<String, String>,
    file: &'a BTreeMap<String, String>,
}

impl<'a> Resolver<'a> {
    fn raw(&self, key: &str) -> Option<&'a str> {
        assert!(!key.is_empty(), "environment key is not empty");
        self.env
            .get(key)
            .or_else(|| self.file.get(key))
            .map(String::as_str)
    }

    fn non_empty(&self, key: &str) -> Option<&'a str> {
        let from_env = self
            .env
            .get(key)
            .map(String::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        from_env.or_else(|| {
            self.file
                .get(key)
                .map(String::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
    }

    /// A string value. An explicitly empty value is kept: empty models mean the CLI default.
    fn string(&self, key: &str, default: &str) -> String {
        self.raw(key).unwrap_or(default).to_string()
    }

    fn parsed<T>(&self, key: &str, default: T) -> Result<T, SettingsError>
    where
        T: FromStr,
    {
        match self.non_empty(key) {
            Some(value) => value.parse().map_err(|_| SettingsError::InvalidValue {
                key: key.to_string(),
                value: value.to_string(),
            }),
            None => Ok(default),
        }
    }

    /// A parsed value inside an inclusive range. Out-of-range data is an error, not clamped.
    fn bounded<T>(&self, key: &str, default: T, min: T, max: T) -> Result<T, SettingsError>
    where
        T: FromStr + PartialOrd + fmt::Display,
    {
        assert!(min <= max, "range bounds are ordered");
        let value = self.parsed(key, default)?;
        if value < min || value > max {
            return Err(SettingsError::OutOfRange {
                key: key.to_string(),
                value: value.to_string(),
                min: min.to_string(),
                max: max.to_string(),
            });
        }
        debug_assert!(value >= min);
        debug_assert!(value <= max);
        Ok(value)
    }

    fn boolean(&self, key: &str, default: bool) -> Result<bool, SettingsError> {
        let Some(value) = self.non_empty(key) else {
            return Ok(default);
        };
        match value.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" => Ok(false),
            _ => Err(SettingsError::InvalidValue {
                key: key.to_string(),
                value: value.to_string(),
            }),
        }
    }

    fn provider(&self, key: &str, default: CliProvider) -> Result<CliProvider, SettingsError> {
        let Some(value) = self.non_empty(key) else {
            return Ok(default);
        };
        CliProvider::parse(value).ok_or_else(|| SettingsError::InvalidProvider {
            value: value.to_string(),
        })
    }

    fn path(&self, key: &str) -> Option<PathBuf> {
        self.non_empty(key).map(PathBuf::from)
    }
}
