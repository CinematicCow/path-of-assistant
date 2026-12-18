//! The ten local CLI providers, their binaries, model defaults, and timeouts.

use core::fmt;

/// Providers the app can drive, in the order of the original settings literal.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CliProvider {
    Agy,
    Gemini,
    Codex,
    Claude,
    OpenCode,
    Cursor,
    Copilot,
    Qwen,
    Amp,
    Goose,
}

/// Every provider, in settings order.
pub const ALL_PROVIDERS: [CliProvider; 10] = [
    CliProvider::Agy,
    CliProvider::Gemini,
    CliProvider::Codex,
    CliProvider::Claude,
    CliProvider::OpenCode,
    CliProvider::Cursor,
    CliProvider::Copilot,
    CliProvider::Qwen,
    CliProvider::Amp,
    CliProvider::Goose,
];

/// Default timeout for every provider that has no timeout of its own, in seconds.
pub const DEFAULT_CLI_TIMEOUT_SECONDS: u64 = 120;

/// A pasted-message item count that turns `Auto` into the deep model.
pub const AUTO_DEEP_PASTED_ITEMS: usize = 2;

/// Model names configured for one provider, one per routing tier.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProviderModels {
    pub fast: String,
    pub auto: String,
    pub deep: String,
}

impl ProviderModels {
    /// Build a model set from the three tier names.
    pub fn new(fast: impl Into<String>, auto: impl Into<String>, deep: impl Into<String>) -> Self {
        Self {
            fast: fast.into(),
            auto: auto.into(),
            deep: deep.into(),
        }
    }

    /// The model for one routing tier.
    pub fn for_mode(&self, mode: ModelMode) -> &str {
        match mode {
            ModelMode::Fast => &self.fast,
            ModelMode::Auto => &self.auto,
            ModelMode::Deep => &self.deep,
        }
    }

    /// True when no tier names a model, so every CLI flag is omitted.
    pub fn is_empty(&self) -> bool {
        self.fast.is_empty() && self.auto.is_empty() && self.deep.is_empty()
    }
}

/// Static defaults from the original configuration: binary, models, timeout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderDefaults {
    pub bin: &'static str,
    pub fast_model: &'static str,
    pub auto_model: &'static str,
    pub deep_model: &'static str,
    pub timeout_seconds: u64,
}

impl ProviderDefaults {
    /// The default models as an owned model set.
    pub fn models(&self) -> ProviderModels {
        ProviderModels::new(self.fast_model, self.auto_model, self.deep_model)
    }
}

impl CliProvider {
    /// Map a settings provider string to a provider. Unknown strings give `None`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "agy" => Some(Self::Agy),
            "gemini" => Some(Self::Gemini),
            "codex" => Some(Self::Codex),
            "claude" => Some(Self::Claude),
            "opencode" => Some(Self::OpenCode),
            "cursor" => Some(Self::Cursor),
            "copilot" => Some(Self::Copilot),
            "qwen" => Some(Self::Qwen),
            "amp" => Some(Self::Amp),
            "goose" => Some(Self::Goose),
            _ => None,
        }
    }

    /// The settings string for this provider.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Agy => "agy",
            Self::Gemini => "gemini",
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor",
            Self::Copilot => "copilot",
            Self::Qwen => "qwen",
            Self::Amp => "amp",
            Self::Goose => "goose",
        }
    }

    /// Providers whose CLI keeps a conversation that a later turn can resume.
    pub const fn is_resumable(self) -> bool {
        matches!(
            self,
            Self::Agy | Self::Gemini | Self::Claude | Self::OpenCode | Self::Cursor | Self::Qwen
        )
    }

    /// Defaults from the original configuration.
    pub const fn defaults(self) -> ProviderDefaults {
        match self {
            Self::Agy => ProviderDefaults {
                bin: "agy",
                fast_model: "gemini-4-neon-low",
                auto_model: "gemini-4-neon-medium",
                deep_model: "gemini-4-neon-high",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::Gemini => ProviderDefaults {
                bin: "gemini",
                fast_model: "gemini-2.5-flash",
                auto_model: "gemini-2.5-pro",
                deep_model: "gemini-2.5-pro",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::Codex => ProviderDefaults {
                bin: "codex",
                fast_model: "",
                auto_model: "",
                deep_model: "",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::Claude => ProviderDefaults {
                bin: "claude",
                fast_model: "haiku",
                auto_model: "sonnet",
                deep_model: "opus",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::OpenCode => ProviderDefaults {
                bin: "opencode",
                fast_model: "",
                auto_model: "",
                deep_model: "",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::Cursor => ProviderDefaults {
                bin: "agent",
                fast_model: "",
                auto_model: "",
                deep_model: "",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::Copilot => ProviderDefaults {
                bin: "copilot",
                fast_model: "",
                auto_model: "",
                deep_model: "",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::Qwen => ProviderDefaults {
                bin: "qwen",
                fast_model: "",
                auto_model: "",
                deep_model: "",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::Amp => ProviderDefaults {
                bin: "amp",
                fast_model: "",
                auto_model: "",
                deep_model: "",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
            Self::Goose => ProviderDefaults {
                bin: "goose",
                fast_model: "",
                auto_model: "",
                deep_model: "",
                timeout_seconds: DEFAULT_CLI_TIMEOUT_SECONDS,
            },
        }
    }

    /// The default models as an owned model set.
    pub fn models(self) -> ProviderModels {
        self.defaults().models()
    }

    /// The default timeout, in seconds.
    pub const fn timeout_seconds(self) -> u64 {
        self.defaults().timeout_seconds
    }

    /// The timeout error text the original runner uses for this provider.
    pub const fn timeout_message(self) -> &'static str {
        match self {
            Self::Agy | Self::Gemini | Self::Codex | Self::Claude | Self::OpenCode | Self::Qwen => {
                "Request timed out. Try again or shorten the query."
            }
            Self::Cursor | Self::Copilot | Self::Amp | Self::Goose => {
                "Request timed out. Try again or start a new chat."
            }
        }
    }
}

impl fmt::Display for CliProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// How a request is routed across the fast, balanced, and deep models.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ModelMode {
    Fast,
    #[default]
    Auto,
    Deep,
}

impl ModelMode {
    /// Map a settings mode string. Unknown values mean `Auto`, as in the original.
    pub fn parse(value: &str) -> Self {
        match value {
            "fast" => Self::Fast,
            "deep" => Self::Deep,
            _ => Self::Auto,
        }
    }

    /// The settings string for this mode.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Auto => "auto",
            Self::Deep => "deep",
        }
    }
}

/// The chosen model and the short reason shown in the UI.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelSelection {
    pub model: String,
    pub route_reason: String,
}

/// Pick the model for one turn.
///
/// `pasted_item_count` is the number of PoE items parsed from the message.
/// `Auto` becomes deep when full sources are enabled or two items are pasted.
pub fn select_model(
    mode: ModelMode,
    sources_mode: &str,
    pasted_item_count: usize,
    models: &ProviderModels,
) -> ModelSelection {
    let (model, route_reason) = match mode {
        ModelMode::Fast => (models.fast.clone(), "Fast"),
        ModelMode::Deep => (models.deep.clone(), "Deep"),
        ModelMode::Auto => {
            if sources_mode == "full" || pasted_item_count >= AUTO_DEEP_PASTED_ITEMS {
                (models.deep.clone(), "Auto (Deep)")
            } else {
                (models.auto.clone(), "Auto (Balanced)")
            }
        }
    };
    let selection = ModelSelection {
        model,
        route_reason: route_reason.to_string(),
    };
    debug_assert!(!selection.route_reason.is_empty());
    selection
}

/// The model name shown in the UI, with a default marker when the CLI decides.
pub fn display_model(provider: CliProvider, model: &str) -> String {
    if model.is_empty() {
        format!("{} (default)", provider.as_str())
    } else {
        model.to_string()
    }
}

/// The fallback provider from a settings string.
///
/// Empty, unknown, and same-provider values give `None`.
pub fn fallback_cli_provider(primary: CliProvider, raw: &str) -> Option<CliProvider> {
    let candidate = raw.trim().to_lowercase();
    if candidate.is_empty() {
        return None;
    }
    let provider = CliProvider::parse(&candidate)?;
    if provider == primary {
        return None;
    }
    debug_assert_ne!(provider, primary);
    Some(provider)
}
