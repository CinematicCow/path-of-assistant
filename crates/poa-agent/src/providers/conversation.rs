//! Provider-scoped conversation IDs stored in the session database.

use super::provider::CliProvider;

/// Prefix a raw CLI conversation ID with its provider.
///
/// Empty raw IDs stay empty, so a session stores no state.
pub fn encode_provider_conv_id(provider: CliProvider, raw_id: &str) -> String {
    let raw = raw_id.trim();
    if raw.is_empty() {
        return String::new();
    }
    let encoded = format!("{}:{}", provider.as_str(), raw);
    debug_assert!(encoded.starts_with(provider.as_str()));
    encoded
}

/// Return the raw conversation ID only when it belongs to `provider`.
///
/// Legacy unprefixed IDs are accepted for `agy` only, as the original did.
pub fn decode_provider_conv_id(provider: CliProvider, stored: &str) -> String {
    let stored = stored.trim();
    if stored.is_empty() {
        return String::new();
    }
    let prefix = format!("{}:", provider.as_str());
    if let Some(rest) = stored.strip_prefix(&prefix) {
        return rest.trim().to_string();
    }
    if !stored.contains(':') && provider == CliProvider::Agy {
        return stored.to_string();
    }
    String::new()
}

/// The raw conversation ID to resume, or `None` when the provider cannot resume.
pub fn resumable_conversation_id(provider: CliProvider, stored: &str) -> Option<String> {
    if !provider.is_resumable() {
        return None;
    }
    let raw = decode_provider_conv_id(provider, stored);
    if raw.is_empty() { None } else { Some(raw) }
}
