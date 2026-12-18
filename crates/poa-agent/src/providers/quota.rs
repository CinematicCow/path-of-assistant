//! Quota error detection, reset hints, and per-model cooldowns.

use super::provider::CliProvider;

/// Cooldown when the CLI gives no reset hint, in seconds.
pub const DEFAULT_QUOTA_COOLDOWN_SECONDS: u64 = 30 * 60;

/// Longest cooldown, seven days, in seconds.
pub const MAX_QUOTA_COOLDOWN_SECONDS: u64 = 7 * 24 * 3600;

/// The cooldown list is bounded; old entries are evicted first.
const MAX_COOLDOWN_ENTRIES: usize = 64;

/// One provider and model pair with its deadline on a monotonic clock.
#[derive(Clone, Debug)]
struct CooldownEntry {
    provider: CliProvider,
    model: String,
    deadline: f64,
}

/// Per (provider, model) quota deadlines.
#[derive(Clone, Debug, Default)]
pub struct QuotaCooldowns {
    entries: Vec<CooldownEntry>,
}

impl QuotaCooldowns {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of tracked pairs.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when nothing is tracked.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Forget every cooldown.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Record a quota failure for one model at clock time `now`.
    ///
    /// Expired entries are dropped before a live one, and the list stays
    /// capped so a hostile stream cannot grow it without bound.
    pub fn mark(&mut self, provider: CliProvider, model: &str, message: Option<&str>, now: f64) {
        assert!(now.is_finite(), "clock value must be finite");
        let deadline = now + quota_cooldown_seconds(message) as f64;
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.provider == provider && entry.model == model)
        {
            entry.deadline = deadline;
            return;
        }
        if self.entries.len() >= MAX_COOLDOWN_ENTRIES {
            self.entries.retain(|entry| entry.deadline > now);
            if self.entries.len() >= MAX_COOLDOWN_ENTRIES {
                self.evict_earliest();
            }
        }
        self.entries.push(CooldownEntry {
            provider,
            model: model.to_string(),
            deadline,
        });
        debug_assert!(self.entries.len() <= MAX_COOLDOWN_ENTRIES);
    }

    /// Seconds left for one model at clock time `now`, zero when not cooling.
    pub fn left(&self, provider: CliProvider, model: &str, now: f64) -> f64 {
        assert!(now.is_finite(), "clock value must be finite");
        let left = self
            .entries
            .iter()
            .find(|entry| entry.provider == provider && entry.model == model)
            .map_or(0.0, |entry| entry.deadline - now);
        let left = left.max(0.0);
        debug_assert!(left.is_finite() && left >= 0.0);
        left
    }

    /// Drop the entry that expires first.
    fn evict_earliest(&mut self) {
        let mut earliest: Option<usize> = None;
        for (index, entry) in self.entries.iter().enumerate() {
            let is_earlier = earliest
                .map(|best| entry.deadline < self.entries[best].deadline)
                .unwrap_or(true);
            if is_earlier {
                earliest = Some(index);
            }
        }
        if let Some(index) = earliest {
            self.entries.remove(index);
        }
        debug_assert!(self.entries.len() < MAX_COOLDOWN_ENTRIES);
    }
}

/// True when a CLI error message reports a quota or rate limit.
pub fn is_quota_error(message: Option<&str>) -> bool {
    let Some(message) = message else {
        return false;
    };
    if message.is_empty() {
        return false;
    }
    let lower = message.to_lowercase();
    lower.contains("quota")
        || contains_rate_limit(&lower)
        || lower.contains("resource_exhausted")
        || contains_word_number(&lower, "429")
        || lower.contains("usage limit")
        || lower.contains("limit reached")
        || lower.contains("too many requests")
        || lower.contains("out of credits")
}

/// Cooldown for a quota message: its reset hint, else the 30 minute default.
pub fn quota_cooldown_seconds(message: Option<&str>) -> u64 {
    let Some(message) = message else {
        return DEFAULT_QUOTA_COOLDOWN_SECONDS;
    };
    let lower = message.to_lowercase();
    let Some(rest) = reset_hint_rest(&lower) else {
        return DEFAULT_QUOTA_COOLDOWN_SECONDS;
    };
    let total = parse_reset_duration(rest);
    if total == 0 {
        DEFAULT_QUOTA_COOLDOWN_SECONDS
    } else {
        total.min(MAX_QUOTA_COOLDOWN_SECONDS)
    }
}

/// A short human duration: hours and minutes, else whole minutes.
pub fn format_duration(seconds: f64) -> String {
    assert!(seconds >= 0.0, "duration must not be negative");
    let seconds = seconds as u64;
    if seconds >= 3600 {
        format!("{}h{:02}m", seconds / 3600, (seconds % 3600) / 60)
    } else {
        format!("{}m", (seconds / 60).max(1))
    }
}

/// True when `lower` contains `rate` followed by at most one character and `limit`.
fn contains_rate_limit(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut index = 0;
    while index + 4 <= bytes.len() {
        if &bytes[index..index + 4] == b"rate" {
            let rest = &bytes[index + 4..];
            if rest.starts_with(b"limit") {
                return true;
            }
            if rest.len() > 1 && rest[1..].starts_with(b"limit") {
                return true;
            }
        }
        index += 1;
    }
    false
}

/// True when `needle` appears with no word character on either side.
fn contains_word_number(haystack: &str, needle: &str) -> bool {
    assert!(!needle.is_empty(), "needle must not be empty");
    let mut search = 0;
    while let Some(offset) = haystack[search..].find(needle) {
        let start = search + offset;
        let end = start + needle.len();
        let before_ok = haystack[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !is_word_char(c));
        let after_ok = haystack[end..]
            .chars()
            .next()
            .is_none_or(|c| !is_word_char(c));
        if before_ok && after_ok {
            return true;
        }
        search = end;
    }
    false
}

/// A Python `\b` word character.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The slice after `reset[s] in ` when present.
fn reset_hint_rest(message: &str) -> Option<&str> {
    assert!(!message.is_empty(), "message must not be empty");
    let mut search = 0;
    while let Some(offset) = message[search..].find("reset") {
        let start = search + offset;
        let mut index = start + "reset".len();
        if message[index..].starts_with('s') {
            index += 1;
        }
        let tail = &message[index..];
        let trimmed = tail.trim_start();
        let had_space = trimmed.len() < tail.len();
        if had_space && trimmed.starts_with("in") {
            let after_in = &trimmed["in".len()..];
            if after_in.starts_with(char::is_whitespace) {
                return Some(after_in);
            }
        }
        search = start + "reset".len();
        debug_assert!(search <= message.len());
    }
    None
}

/// Parse `[N h][N m][N s]` in order into seconds.
fn parse_reset_duration(text: &str) -> u64 {
    const UNITS: [(char, u64); 3] = [('h', 3600), ('m', 60), ('s', 1)];
    let mut rest = text;
    let mut total = 0_u64;
    for (unit, scale) in UNITS {
        let cursor = rest.trim_start();
        let digits_len = cursor.chars().take_while(char::is_ascii_digit).count();
        if digits_len == 0 {
            continue;
        }
        let after_digits = cursor[digits_len..].trim_start();
        if !after_digits.starts_with(unit) {
            continue;
        }
        let value = cursor[..digits_len].parse::<u64>().unwrap_or(0);
        total = total.saturating_add(value.saturating_mul(scale));
        rest = &after_digits[unit.len_utf8()..];
    }
    total
}
