//! Port of backend/app/cache.py memory fallback: a bounded TTL cache of JSON values.
//!
//! Three bounds apply together: item count, total bytes, and one entry's bytes. An entry
//! that alone exceeds the entry cap is rejected, never stored.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;

pub const DEFAULT_MAX_ITEMS: usize = 500;
pub const DEFAULT_TTL_SECONDS: u64 = 43_200;

/// Total byte budget. 16 MiB is small next to the game and the model processes.
pub const DEFAULT_MAX_BYTES: usize = 16 * 1024 * 1024;

/// One entry cap. A single large entry must not evict the whole cache.
pub const DEFAULT_MAX_ENTRY_BYTES: usize = 1024 * 1024;

/// Charged per entry for the map node, key string, and entry struct.
const ENTRY_OVERHEAD_BYTES: usize = 64;

/// Charged per JSON container element for its slot in an array or object.
const CONTAINER_OVERHEAD_BYTES: usize = 8;

/// Charged per JSON number: its binary form is at most eight bytes.
const NUMBER_BYTES: usize = 8;

/// Charged per JSON boolean.
const BOOLEAN_BYTES: usize = 1;

/// Charged per JSON null, so a tree of nulls still reaches the stop condition.
const NULL_BYTES: usize = 1;

type Clock = Arc<dyn Fn() -> Duration + Send + Sync>;

struct CacheEntry {
    value: Value,
    expires_at: Duration,
    bytes: usize,
}

/// Hard bounds for a [`TtlCache`]. Use [`CacheLimits::new`] to validate a custom set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheLimits {
    pub max_items: usize,
    pub max_bytes: usize,
    pub max_entry_bytes: usize,
}

impl Default for CacheLimits {
    fn default() -> CacheLimits {
        CacheLimits {
            max_items: DEFAULT_MAX_ITEMS,
            max_bytes: DEFAULT_MAX_BYTES,
            max_entry_bytes: DEFAULT_MAX_ENTRY_BYTES,
        }
    }
}

impl CacheLimits {
    pub fn new(max_items: usize, max_bytes: usize, max_entry_bytes: usize) -> CacheLimits {
        let limits = CacheLimits {
            max_items,
            max_bytes,
            max_entry_bytes,
        };
        limits.validate();
        limits
    }

    fn validate(&self) {
        assert!(self.max_items > 0, "cache holds at least one item");
        assert!(self.max_bytes > 0, "cache has a positive byte budget");
        assert!(self.max_entry_bytes > 0, "cache entry cap is positive");
        assert!(
            self.max_entry_bytes <= self.max_bytes,
            "entry cap fits the total budget"
        );
    }
}

/// A TTL cache with hard item and byte bounds.
///
/// The clock returns time since an arbitrary origin. Tests inject a clock; production uses a
/// monotonic one.
pub struct TtlCache {
    limits: CacheLimits,
    default_ttl: Duration,
    entries: HashMap<String, CacheEntry>,
    total_bytes: usize,
    clock: Clock,
}

impl TtlCache {
    /// A cache with `max_items` and the default byte budgets.
    pub fn new(max_items: usize, default_ttl: Duration) -> TtlCache {
        let limits = CacheLimits {
            max_items,
            ..CacheLimits::default()
        };
        TtlCache::with_limits(limits, default_ttl)
    }

    /// A cache with an injected clock and the default byte budgets.
    pub fn with_clock(
        max_items: usize,
        default_ttl: Duration,
        clock: impl Fn() -> Duration + Send + Sync + 'static,
    ) -> TtlCache {
        let limits = CacheLimits {
            max_items,
            ..CacheLimits::default()
        };
        TtlCache::with_clock_and_limits(limits, default_ttl, clock)
    }

    /// A cache with explicit item and byte bounds.
    pub fn with_limits(limits: CacheLimits, default_ttl: Duration) -> TtlCache {
        TtlCache::with_clock_and_limits(limits, default_ttl, monotonic_clock())
    }

    /// A cache with explicit bounds and an injected clock.
    pub fn with_clock_and_limits(
        limits: CacheLimits,
        default_ttl: Duration,
        clock: impl Fn() -> Duration + Send + Sync + 'static,
    ) -> TtlCache {
        limits.validate();
        TtlCache {
            limits,
            default_ttl,
            entries: HashMap::new(),
            total_bytes: 0,
            clock: Arc::new(clock),
        }
    }

    /// Read a live entry. Expired entries are removed on read.
    pub fn get(&mut self, key: &str) -> Option<Value> {
        let now = (self.clock)();
        let expires_at = self.entries.get(key).map(|entry| entry.expires_at)?;
        if now >= expires_at {
            let removed = self.entries.remove(key);
            if let Some(entry) = removed {
                self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
            }
            debug_assert!(!self.entries.contains_key(key), "expired entry removed");
            return None;
        }
        let value = self.entries.get(key).map(|entry| entry.value.clone());
        debug_assert!(value.is_some(), "live entry returned");
        value
    }

    /// Store a value. `ttl` overrides the default for this entry.
    ///
    /// An entry larger than the entry cap is rejected: the cache keeps its previous state.
    pub fn set(&mut self, key: &str, value: Value, ttl: Option<Duration>) {
        let bytes = entry_bytes(key, &value, self.limits.max_entry_bytes);
        if bytes > self.limits.max_entry_bytes {
            debug_assert!(self.total_bytes <= self.limits.max_bytes, "budget holds");
            return;
        }
        let ttl = ttl.unwrap_or(self.default_ttl);
        let now = (self.clock)();
        let expires_at = now.saturating_add(ttl);
        if let Some(previous) = self.entries.remove(key) {
            self.total_bytes = self.total_bytes.saturating_sub(previous.bytes);
        }
        self.evict_for(now, bytes);
        self.entries.insert(
            key.to_string(),
            CacheEntry {
                value,
                expires_at,
                bytes,
            },
        );
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        debug_assert!(
            self.entries.len() <= self.limits.max_items,
            "cache stays bounded"
        );
        debug_assert!(
            self.total_bytes <= self.limits.max_bytes,
            "byte bound holds"
        );
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let removed = self.entries.remove(key);
        if let Some(entry) = &removed {
            self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
        }
        debug_assert!(
            self.total_bytes <= self.limits.max_bytes,
            "byte bound holds"
        );
        removed.map(|entry| entry.value)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
        debug_assert!(self.entries.is_empty(), "cache is empty after clear");
        debug_assert_eq!(self.total_bytes, 0, "bytes are zero after clear");
    }

    pub fn len(&self) -> usize {
        let len = self.entries.len();
        assert!(len <= self.limits.max_items, "cache length within bound");
        len
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Bytes charged to live entries.
    pub fn total_bytes(&self) -> usize {
        assert!(
            self.total_bytes <= self.limits.max_bytes,
            "cache bytes within bound"
        );
        self.total_bytes
    }

    /// Drop expired entries, then the earliest expiry, until the incoming entry fits.
    ///
    /// The key breaks expiry ties, so eviction is deterministic even though map order is not.
    fn evict_for(&mut self, now: Duration, incoming_bytes: usize) {
        let item_bound = self.entries.len().saturating_add(1) > self.limits.max_items;
        let byte_bound = self.total_bytes.saturating_add(incoming_bytes) > self.limits.max_bytes;
        if !item_bound && !byte_bound {
            return;
        }
        let mut expired_bytes: usize = 0;
        self.entries.retain(|_, entry| {
            if entry.expires_at > now {
                return true;
            }
            expired_bytes = expired_bytes.saturating_add(entry.bytes);
            false
        });
        self.total_bytes = self.total_bytes.saturating_sub(expired_bytes);
        let mut steps = 0;
        while self.entries.len().saturating_add(1) > self.limits.max_items
            || self.total_bytes.saturating_add(incoming_bytes) > self.limits.max_bytes
        {
            steps += 1;
            assert!(
                steps <= self.limits.max_items,
                "eviction loop is bounded by the item cap"
            );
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
                break;
            };
            let removed = self.entries.remove(&victim);
            if let Some(entry) = removed {
                self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
            }
        }
        debug_assert!(
            self.total_bytes.saturating_add(incoming_bytes) <= self.limits.max_bytes,
            "incoming entry fits the byte budget"
        );
        debug_assert!(
            self.entries.len() < self.limits.max_items || self.entries.is_empty(),
            "room for the incoming entry"
        );
    }
}

impl fmt::Debug for TtlCache {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TtlCache")
            .field("max_items", &self.limits.max_items)
            .field("max_bytes", &self.limits.max_bytes)
            .field("max_entry_bytes", &self.limits.max_entry_bytes)
            .field("default_ttl", &self.default_ttl)
            .field("entries", &self.entries.len())
            .field("total_bytes", &self.total_bytes)
            .finish()
    }
}

fn monotonic_clock() -> impl Fn() -> Duration + Send + Sync + 'static {
    let start = Instant::now();
    move || start.elapsed()
}

/// Bytes charged to one key and value. Stops early once `stop_at` is reached.
fn entry_bytes(key: &str, value: &Value, stop_at: usize) -> usize {
    key.len()
        .saturating_add(ENTRY_OVERHEAD_BYTES)
        .saturating_add(value_bytes(value, stop_at))
}

/// Approximate heap bytes of a JSON value, stopping once `stop_at` is reached.
///
/// The walk is iterative: a stack of pending nodes, never recursion. The stack holds one
/// pointer per pending node, which the caller's value already allocated.
fn value_bytes(value: &Value, stop_at: usize) -> usize {
    let mut total = 0_usize;
    let mut stack: Vec<&Value> = Vec::new();
    stack.push(value);
    while let Some(current) = stack.pop() {
        if total >= stop_at {
            break;
        }
        match current {
            Value::Null => total = total.saturating_add(NULL_BYTES),
            Value::Bool(_) => total = total.saturating_add(BOOLEAN_BYTES),
            Value::Number(_) => total = total.saturating_add(NUMBER_BYTES),
            Value::String(text) => total = total.saturating_add(text.len()),
            Value::Array(items) => {
                total = total.saturating_add(items.len().saturating_mul(CONTAINER_OVERHEAD_BYTES));
                stack.extend(items);
            }
            Value::Object(map) => {
                total = total.saturating_add(map.len().saturating_mul(CONTAINER_OVERHEAD_BYTES));
                for (key, nested) in map {
                    total = total.saturating_add(key.len());
                    stack.push(nested);
                }
            }
        }
    }
    total
}
