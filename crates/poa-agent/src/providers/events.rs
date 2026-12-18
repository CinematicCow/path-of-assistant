//! Common stream events, usage counters, and tool labels.

use serde_json::Value;

/// Token counters reported by a CLI, all zero when absent.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
}

impl Usage {
    /// Build a usage record.
    pub const fn new(input_tokens: u64, output_tokens: u64, cache_read_tokens: u64) -> Self {
        Self {
            input_tokens,
            output_tokens,
            cache_read_tokens,
        }
    }

    /// Add another record, saturating instead of wrapping.
    pub fn add(&mut self, other: Self) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.cache_read_tokens = self
            .cache_read_tokens
            .saturating_add(other.cache_read_tokens);
    }

    /// Read a usage object with the given key names. Non-numbers count as zero.
    pub fn from_json(value: Option<&Value>, keys: UsageKeys) -> Self {
        let Some(value) = value else {
            return Self::default();
        };
        Self {
            input_tokens: int_field(value, keys.input),
            output_tokens: int_field(value, keys.output),
            cache_read_tokens: int_field(value, keys.cache_read),
        }
    }
}

/// The JSON key names each CLI uses for the three token counters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UsageKeys {
    pub input: &'static str,
    pub output: &'static str,
    pub cache_read: &'static str,
}

impl UsageKeys {
    /// `agy` and any CLI that already uses the common names.
    pub const AGY: Self = Self {
        input: "input_tokens",
        output: "output_tokens",
        cache_read: "cache_read_tokens",
    };
    /// Gemini CLI reports cached input as `cached`.
    pub const GEMINI: Self = Self {
        input: "input_tokens",
        output: "output_tokens",
        cache_read: "cached",
    };
    /// Codex reports cached input as `cached_input_tokens`.
    pub const CODEX: Self = Self {
        input: "input_tokens",
        output: "output_tokens",
        cache_read: "cached_input_tokens",
    };
    /// Claude, Cursor, and Amp report cached input as `cache_read_input_tokens`.
    pub const CACHE_READ_INPUT: Self = Self {
        input: "input_tokens",
        output: "output_tokens",
        cache_read: "cache_read_input_tokens",
    };
}

/// One event from a provider stream.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StreamEvent {
    /// A text delta to append to the answer.
    Token { text: String },
    /// A tool started; `label` is the user-facing description.
    Status { tool: String, label: String },
    /// The turn finished. `response` is the full answer when the CLI returns one.
    TurnResult {
        conversation_id: String,
        response: String,
        usage: Usage,
        streamed_any_delta: bool,
    },
    /// The turn failed. `streamed_any_delta` says whether text already reached the user.
    Error {
        message: String,
        streamed_any_delta: bool,
    },
}

impl StreamEvent {
    /// A token event for non-empty text.
    pub fn token(text: impl Into<String>) -> Self {
        let text = text.into();
        debug_assert!(!text.is_empty(), "empty tokens are never emitted");
        Self::Token { text }
    }

    /// A status event with its display label.
    pub fn status(tool: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Status {
            tool: tool.into(),
            label: label.into(),
        }
    }

    /// An error event carrying the stream state at the failure.
    pub fn error(message: impl Into<String>, streamed_any_delta: bool) -> Self {
        Self::Error {
            message: message.into(),
            streamed_any_delta,
        }
    }

    /// True for the events that end a turn.
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::TurnResult { .. } | Self::Error { .. })
    }
}

/// The maximum number of content blocks one event may contribute.
///
/// A 16 MB line bounds the real count; this cap keeps one event from flooding
/// the UI even inside that bound.
pub const MAX_BLOCKS_PER_EVENT: usize = 1024;

/// The maximum text a parser keeps for its final response fallback.
///
/// Streamed tokens are never truncated; only the copy kept for `TurnResult`.
pub const MAX_COLLECTED_TEXT_BYTES: usize = 16 * 1024 * 1024;

/// A bounded text accumulator.
#[derive(Clone, Debug, Default)]
pub struct TextCollector {
    text: String,
}

impl TextCollector {
    /// Append text up to the 16 MB bound.
    pub fn push(&mut self, chunk: &str) {
        if chunk.is_empty() {
            return;
        }
        if self.text.len() < MAX_COLLECTED_TEXT_BYTES {
            let room = MAX_COLLECTED_TEXT_BYTES - self.text.len();
            let mut end = chunk.len().min(room);
            while !chunk.is_char_boundary(end) {
                end -= 1;
            }
            self.text.push_str(&chunk[..end]);
        }
        debug_assert!(self.text.len() <= MAX_COLLECTED_TEXT_BYTES);
    }

    /// The collected text.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// True when nothing was collected.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// Read a string field. Non-string scalars become their text; other values empty.
pub fn text_field(value: &Value, key: &str) -> String {
    value.get(key).map(value_text).unwrap_or_default()
}

/// Read any JSON value as text the way the original `str(...)` did for scalars.
pub fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null | Value::Array(_) | Value::Object(_) => String::new(),
    }
}

/// Read an unsigned integer field. Missing and negative values count as zero.
pub fn int_field(value: &Value, key: &str) -> u64 {
    match value.get(key) {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        Some(Value::String(text)) => text.parse().unwrap_or(0),
        _ => 0,
    }
}

/// The object at `key`, or JSON null when the field is missing or not an object.
pub fn object_field<'a>(value: &'a Value, key: &str) -> &'a Value {
    match value.get(key) {
        Some(field @ Value::Object(_)) => field,
        _ => &Value::Null,
    }
}

/// The array at `key`, empty when missing.
pub fn array_field<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Python-style truthiness for the JSON values the CLIs send.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// The first non-empty string, or `fallback`.
pub fn first_nonempty(values: &[String], fallback: &str) -> String {
    for value in values {
        if !value.is_empty() {
            return value.clone();
        }
    }
    fallback.to_string()
}

/// A string, or `fallback` when empty.
pub fn nonempty_or(value: &str, fallback: &str) -> String {
    if value.is_empty() {
        fallback.to_string()
    } else {
        value.to_string()
    }
}

/// At most `max` characters of `text`.
pub fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The user-facing label for a running tool.
pub fn describe_tool(tool_name: &str, params: &Value) -> String {
    match tool_name {
        "search_web" => {
            let query = text_field(params, "query");
            if query.is_empty() {
                "Searching live web sources...".to_string()
            } else {
                format!("Searching web: {}...", truncate_chars(&query, 70))
            }
        }
        "read_url_content" => {
            let url = text_field(params, "url");
            let host = url_hostname(&url)
                .map(|host| host.replace("www.", ""))
                .unwrap_or_default();
            if host.is_empty() {
                "Reading web page...".to_string()
            } else {
                format!("Reading page ({host})...")
            }
        }
        "run_command" => {
            let command_line = text_field(params, "CommandLine");
            let command = if command_line.is_empty() {
                text_field(params, "command")
            } else {
                command_line
            };
            describe_command(&command)
        }
        other => format!("Running tool: {other}..."),
    }
}

/// The label for a shell command, chosen by the PoE tool it runs.
fn describe_command(command: &str) -> String {
    let label = if command.contains("equip-compared") {
        "Equipping the compared item in the session build..."
    } else if command.contains("tree-path") {
        "Calculating passive tree path & point cost..."
    } else if command.contains("tree-search") || command.contains("tree-nearby") {
        "Searching PoE 2 Passive Tree (v1.0)..."
    } else if command.contains("wiki-page") || command.contains("wiki-search") {
        "Querying poe2wiki.net..."
    } else if command.contains("items") || command.contains("skills") {
        "Querying poe2wiki.net Cargo database..."
    } else {
        "Running PoE 2 data tool..."
    };
    label.to_string()
}

/// The host of a URL, without user info, port, or brackets. `None` when absent.
fn url_hostname(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        bracketed
            .split_once(']')
            .map_or(bracketed, |(inner, _)| inner)
    } else {
        host_port
            .split_once(':')
            .map_or(host_port, |(host, _)| host)
    };
    if host.is_empty() {
        None
    } else {
        Some(host.to_lowercase())
    }
}
