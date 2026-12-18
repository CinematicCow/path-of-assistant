//! T-001 tests for settings resolution, `.env` parsing, and provider maps.

use std::collections::BTreeMap;
use std::path::PathBuf;

use poa_core::settings::{
    CliProvider, DEFAULT_CORS_ORIGINS, DEFAULT_MAX_PAGE_CHARS, PROVIDER_COUNT, Settings,
    SettingsError, parse_env_text,
};

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

fn resolve(env: &[(&str, &str)], file: &[(&str, &str)]) -> Result<Settings, SettingsError> {
    Settings::resolve(&map(env), &map(file))
}

#[test]
fn defaults_match_config_py() {
    let settings = resolve(&[], &[]).expect("defaults resolve");
    assert_eq!(settings.cli_provider, CliProvider::Agy);
    assert_eq!(settings.cli_timeout_seconds, 120);
    assert_eq!(settings.cli_fallback_provider, "");
    assert_eq!(settings.agy_timeout_seconds, 120);
    assert_eq!(settings.cache_ttl_seconds, 43_200);
    assert_eq!(settings.max_page_chars, DEFAULT_MAX_PAGE_CHARS);
    assert_eq!(settings.cors_origins, DEFAULT_CORS_ORIGINS);
    assert!(!settings.trade_price_check_enabled);
    assert_eq!(settings.redis_url, "");
    assert_eq!(settings.poe2_client_txt, "");
    assert_eq!(settings.pob2_install_dir, "");
    assert_eq!(settings.poa_data_dir, None);
    assert_eq!(settings.env_file, None);
    assert_eq!(settings.providers.len(), PROVIDER_COUNT);
}

#[test]
fn provider_defaults_match_config_py() {
    let settings = resolve(&[], &[]).expect("defaults resolve");
    let expected = [
        (
            "agy",
            "gemini-4-neon-low",
            "gemini-4-neon-medium",
            "gemini-4-neon-high",
        ),
        (
            "gemini",
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "gemini-2.5-pro",
        ),
        ("codex", "", "", ""),
        ("claude", "haiku", "sonnet", "opus"),
        ("opencode", "", "", ""),
        ("agent", "", "", ""),
        ("copilot", "", "", ""),
        ("qwen", "", "", ""),
        ("amp", "", "", ""),
        ("goose", "", "", ""),
    ];
    assert_eq!(expected.len(), PROVIDER_COUNT);
    for (index, (bin, fast, auto, deep)) in expected.iter().enumerate() {
        let provider = CliProvider::ALL[index];
        assert_eq!(settings.cli_bin_for(provider), *bin, "bin for {provider:?}");
        assert_eq!(
            settings.cli_models_for(provider),
            (*fast, *auto, *deep),
            "models for {provider:?}"
        );
    }
}

#[test]
fn provider_names_are_lowercase_strings() {
    let names: Vec<&str> = CliProvider::ALL
        .iter()
        .map(|provider| provider.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "agy", "gemini", "codex", "claude", "opencode", "cursor", "copilot", "qwen", "amp",
            "goose"
        ]
    );
    for (index, provider) in CliProvider::ALL.into_iter().enumerate() {
        assert_eq!(provider.index(), index, "index matches ALL order");
        assert_eq!(CliProvider::parse(provider.as_str()), Some(provider));
    }
    assert_eq!(CliProvider::parse(" AGY "), Some(CliProvider::Agy));
    assert_eq!(CliProvider::parse("unknown"), None);
    assert_eq!(CliProvider::parse(""), None);
}

#[test]
fn environment_overrides_defaults() {
    let settings = resolve(
        &[
            ("CLI_PROVIDER", "claude"),
            ("CLI_TIMEOUT_SECONDS", "30"),
            ("CLAUDE_BIN", "/opt/claude"),
            ("CLAUDE_FAST_MODEL", "tiny"),
            ("CACHE_TTL_SECONDS", "60"),
            ("TRADE_PRICE_CHECK_ENABLED", "true"),
        ],
        &[],
    )
    .expect("environment values resolve");
    assert_eq!(settings.cli_provider, CliProvider::Claude);
    assert_eq!(settings.cli_timeout_seconds, 30);
    assert_eq!(settings.active_cli_bin(), "/opt/claude");
    assert_eq!(settings.active_cli_models(), ("tiny", "sonnet", "opus"));
    assert_eq!(settings.cache_ttl_seconds, 60);
    assert!(settings.trade_price_check_enabled);
}

#[test]
fn file_values_apply_when_environment_is_absent() {
    let settings = resolve(
        &[],
        &[
            ("CLI_PROVIDER", "gemini"),
            ("GEMINI_BIN", "gemini-custom"),
            ("REDIS_URL", "redis://localhost:6379"),
        ],
    )
    .expect("file values resolve");
    assert_eq!(settings.cli_provider, CliProvider::Gemini);
    assert_eq!(settings.active_cli_bin(), "gemini-custom");
    assert_eq!(settings.redis_url, "redis://localhost:6379");
}

#[test]
fn environment_wins_over_file() {
    let settings = resolve(
        &[("CLI_PROVIDER", "claude"), ("REDIS_URL", "redis://env")],
        &[("CLI_PROVIDER", "gemini"), ("REDIS_URL", "redis://file")],
    )
    .expect("precedence resolves");
    assert_eq!(settings.cli_provider, CliProvider::Claude);
    assert_eq!(settings.redis_url, "redis://env");
}

#[test]
fn empty_scalar_environment_value_falls_back() {
    let settings = resolve(
        &[("CLI_PROVIDER", ""), ("CACHE_TTL_SECONDS", "")],
        &[("CACHE_TTL_SECONDS", "77")],
    )
    .expect("empty values fall back");
    assert_eq!(settings.cli_provider, CliProvider::Agy);
    assert_eq!(settings.cache_ttl_seconds, 77);
}

#[test]
fn empty_model_value_is_kept() {
    let settings = resolve(&[("GOOSE_FAST_MODEL", "")], &[]).expect("empty model resolves");
    assert_eq!(settings.cli_models_for(CliProvider::Goose).0, "");
}

#[test]
fn invalid_provider_is_an_error() {
    let error = resolve(&[("CLI_PROVIDER", "nope")], &[]).expect_err("invalid provider fails");
    match error {
        SettingsError::InvalidProvider { value } => assert_eq!(value, "nope"),
        other => panic!("unexpected error: {other}"),
    }
}

#[test]
fn invalid_numbers_and_booleans_are_errors() {
    let error = resolve(&[("CLI_TIMEOUT_SECONDS", "soon")], &[]).expect_err("bad int fails");
    assert!(matches!(error, SettingsError::InvalidValue { .. }));
    let error =
        resolve(&[("TRADE_PRICE_CHECK_ENABLED", "maybe")], &[]).expect_err("bad bool fails");
    assert!(matches!(error, SettingsError::InvalidValue { .. }));
}

#[test]
fn booleans_accept_common_forms() {
    for value in ["true", "TRUE", "1", "yes", "on"] {
        let settings =
            resolve(&[("TRADE_PRICE_CHECK_ENABLED", value)], &[]).expect("bool resolves");
        assert!(settings.trade_price_check_enabled, "value {value}");
    }
    for value in ["false", "FALSE", "0", "no", "off"] {
        let settings =
            resolve(&[("TRADE_PRICE_CHECK_ENABLED", value)], &[]).expect("bool resolves");
        assert!(!settings.trade_price_check_enabled, "value {value}");
    }
}

#[test]
fn fallback_provider_validates() {
    let settings = resolve(&[("CLI_FALLBACK_PROVIDER", "gemini")], &[]).expect("fallback");
    assert_eq!(settings.fallback_cli_provider(), Some(CliProvider::Gemini));

    let settings = resolve(&[("CLI_FALLBACK_PROVIDER", " GEMINI ")], &[]).expect("fallback");
    assert_eq!(settings.fallback_cli_provider(), Some(CliProvider::Gemini));

    let settings = resolve(&[("CLI_FALLBACK_PROVIDER", "")], &[]).expect("blank fallback");
    assert_eq!(settings.fallback_cli_provider(), None);

    let settings = resolve(&[("CLI_FALLBACK_PROVIDER", "agy")], &[]).expect("same fallback");
    assert_eq!(settings.fallback_cli_provider(), None);

    let settings = resolve(&[("CLI_FALLBACK_PROVIDER", "bogus")], &[]).expect("unknown fallback");
    assert_eq!(settings.fallback_cli_provider(), None);
}

#[test]
fn timeout_map_uses_agy_timeout_for_agy_only() {
    let settings = resolve(
        &[("CLI_TIMEOUT_SECONDS", "30"), ("AGY_TIMEOUT_SECONDS", "45")],
        &[],
    )
    .expect("timeouts resolve");
    assert_eq!(settings.cli_timeout_for(CliProvider::Agy), 45);
    for provider in CliProvider::ALL {
        if provider != CliProvider::Agy {
            assert_eq!(settings.cli_timeout_for(provider), 30, "{provider:?}");
        }
    }
}

#[test]
fn cors_origins_split_and_trim() {
    let settings =
        resolve(&[("CORS_ORIGINS", " http://a , ,http://b, ")], &[]).expect("cors resolves");
    assert_eq!(settings.cors_origin_list(), vec!["http://a", "http://b"]);

    let settings = resolve(&[("CORS_ORIGINS", "")], &[]).expect("empty cors resolves");
    assert!(settings.cors_origin_list().is_empty());
}

#[test]
fn optional_paths_are_parsed_or_none() {
    let settings = resolve(
        &[
            ("POA_DATA_DIR", "/tmp/poa"),
            ("POA_ENV_FILE", "/tmp/poa.env"),
        ],
        &[],
    )
    .expect("paths resolve");
    assert_eq!(settings.poa_data_dir, Some(PathBuf::from("/tmp/poa")));
    assert_eq!(settings.env_file, Some(PathBuf::from("/tmp/poa.env")));

    let settings = resolve(&[("POA_DATA_DIR", "  ")], &[]).expect("blank path resolves");
    assert_eq!(settings.poa_data_dir, None);
}

#[test]
fn env_text_parses_comments_quotes_and_unknown_keys() {
    let text = concat!(
        "# a comment\n",
        "\n",
        "CLI_PROVIDER=claude\n",
        "  REDIS_URL = \"redis://localhost:6379\" \n",
        "TAVILY_API_KEY='single-quoted'\n",
        "UNKNOWN_KEY=ignored-by-settings\n",
        "NO_EQUALS_LINE\n",
        "=empty-key\n",
        "EMPTY_VALUE=\n",
    );
    let vars = parse_env_text(text);
    assert_eq!(vars.get("CLI_PROVIDER").map(String::as_str), Some("claude"));
    assert_eq!(
        vars.get("REDIS_URL").map(String::as_str),
        Some("redis://localhost:6379")
    );
    assert_eq!(
        vars.get("TAVILY_API_KEY").map(String::as_str),
        Some("single-quoted")
    );
    assert_eq!(
        vars.get("UNKNOWN_KEY").map(String::as_str),
        Some("ignored-by-settings")
    );
    assert_eq!(vars.get("EMPTY_VALUE").map(String::as_str), Some(""));
    assert!(!vars.contains_key("NO_EQUALS_LINE"));
    assert!(!vars.contains_key(""));
}

#[test]
fn env_text_keeps_unbalanced_quotes() {
    let vars = parse_env_text("A=\"unclosed\nB='mixed\"\n");
    assert_eq!(vars.get("A").map(String::as_str), Some("\"unclosed"));
    assert_eq!(vars.get("B").map(String::as_str), Some("'mixed\""));
}

#[test]
fn missing_env_file_contributes_nothing() {
    let missing = std::env::temp_dir().join("poa-t001-does-not-exist.env");
    assert!(!missing.exists(), "fixture path must not exist");
    let vars = poa_core::settings::parse_env_file(&missing).expect("missing file is allowed");
    assert!(vars.is_empty());
}

#[test]
fn env_file_is_read_from_disk() {
    let path = std::env::temp_dir().join(format!("poa-t001-{}.env", std::process::id()));
    std::fs::write(&path, "# comment\nCLI_PROVIDER=claude\nMAX_PAGE_CHARS=99\n")
        .expect("write env fixture");
    let vars = poa_core::settings::parse_env_file(&path).expect("env file parses");
    let _ = std::fs::remove_file(&path);
    assert_eq!(vars.get("CLI_PROVIDER").map(String::as_str), Some("claude"));
    assert_eq!(vars.get("MAX_PAGE_CHARS").map(String::as_str), Some("99"));
}

#[test]
fn env_file_rejects_invalid_utf8() {
    let path = std::env::temp_dir().join(format!("poa-t001-utf8-{}.env", std::process::id()));
    std::fs::write(&path, [0xFF_u8, 0xFE]).expect("write bad fixture");
    let error = poa_core::settings::parse_env_file(&path).expect_err("invalid UTF-8 fails");
    let _ = std::fs::remove_file(&path);
    assert!(matches!(error, SettingsError::InvalidUtf8 { .. }));
}

#[test]
fn env_file_rejects_oversized_files() {
    let path = std::env::temp_dir().join(format!("poa-t001-big-{}.env", std::process::id()));
    let oversized = vec![b'#'; (poa_core::settings::MAX_ENV_FILE_BYTES + 1) as usize];
    std::fs::write(&path, oversized).expect("write big fixture");
    let error = poa_core::settings::parse_env_file(&path).expect_err("oversized file fails");
    let _ = std::fs::remove_file(&path);
    assert!(matches!(error, SettingsError::FileTooLarge { .. }));
}

#[test]
fn env_file_reports_read_errors() {
    let directory = std::env::temp_dir();
    let error =
        poa_core::settings::parse_env_file(&directory).expect_err("a directory is not a file");
    assert!(matches!(error, SettingsError::Io { .. }));
}
