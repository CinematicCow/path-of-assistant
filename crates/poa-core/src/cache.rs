//! Port of backend/app/cache.py memory fallback: a bounded TTL cache of JSON values.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;

pub const DEFAULT_MAX_ITEMS: usize = 500;
pub const DEFAULT_TTL_SECONDS: u64 = 43_200;

type Clock = Arc<dyn Fn() -> Duration + Send + Sync>;

struct CacheEntry {
    value: Value,
    expires_at: Duration,
}

/// A TTL cache with a hard item bound.
///
/// The clock returns time since an arbitrary origin. Tests inject a clock; production uses a
/// monotonic one.
pub struct TtlCache {
    max_items: usize,
    default_ttl: Duration,
    entries: HashMap<String, CacheEntry>,
    clock: Clock,
}

impl TtlCache {
    pub fn new(max_items: usize, default_ttl: Duration) -> TtlCache {
        TtlCache::with_clock(max_items, default_ttl, monotonic_clock())
    }

    pub fn with_clock(
        max_items: usize,
        default_ttl: Duration,
        clock: impl Fn() -> Duration + Send + Sync + 'static,
    ) -> TtlCache {
        assert!(max_items > 0, "cache holds at least one item");
        TtlCache {
            max_items,
            default_ttl,
            entries: HashMap::new(),
            clock: Arc::new(clock),
        }
    }

    /// Read a live entry. Expired entries are removed on read.
    pub fn get(&mut self, key: &str) -> Option<Value> {
        let now = (self.clock)();
        let expires_at = self.entries.get(key).map(|entry| entry.expires_at)?;
        if now >= expires_at {
            self.entries.remove(key);
            debug_assert!(!self.entries.contains_key(key), "expired entry removed");
            return None;
        }
        let value = self.entries.get(key).map(|entry| entry.value.clone());
        debug_assert!(value.is_some(), "live entry returned");
        value
    }

    /// Store a value. `ttl` overrides the default for this entry.
    pub fn set(&mut self, key: &str, value: Value, ttl: Option<Duration>) {
        let ttl = ttl.unwrap_or(self.default_ttl);
        let now = (self.clock)();
        let expires_at = now.saturating_add(ttl);
        if !self.entries.contains_key(key) {
            self.evict_if_full(now);
        }
        self.entries
            .insert(key.to_string(), CacheEntry { value, expires_at });
        debug_assert!(self.entries.len() <= self.max_items, "cache stays bounded");
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let removed = self.entries.remove(key).map(|entry| entry.value);
        debug_assert!(self.entries.len() <= self.max_items, "cache stays bounded");
        removed
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        debug_assert!(self.entries.is_empty(), "cache is empty after clear");
    }

    pub fn len(&self) -> usize {
        let len = self.entries.len();
        assert!(len <= self.max_items, "cache length within bound");
        len
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Remove expired entries, then the earliest expiry. The key breaks ties, so eviction is
    /// deterministic even though HashMap order is not.
    fn evict_if_full(&mut self, now: Duration) {
        if self.entries.len() < self.max_items {
            return;
        }
        self.entries.retain(|_, entry| entry.expires_at > now);
        if self.entries.len() < self.max_items {
            return;
        }
        let victim = self
            .entries
            .iter()
            .min_by(|(key_a, entry_a), (key_b, entry_b)| {
                entry_a
                    .expires_at
                    .cmp(&entry_b.expires_at)
                    .then_with(|| key_a.cmp(key_b))
            })
            .map(|(key, _)| key.clone());
        let Some(victim) = victim else {
            return;
        };
        self.entries.remove(&victim);
        debug_assert!(self.entries.len() < self.max_items, "one entry evicted");
    }
}

impl fmt::Debug for TtlCache {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TtlCache")
            .field("max_items", &self.max_items)
            .field("default_ttl", &self.default_ttl)
            .field("entries", &self.entries.len())
            .finish()
    }
}

fn monotonic_clock() -> impl Fn() -> Duration + Send + Sync + 'static {
    let start = Instant::now();
    move || start.elapsed()
}
