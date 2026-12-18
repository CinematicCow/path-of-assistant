//! T-001 tests for the bounded TTL cache.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use poa_core::cache::{DEFAULT_MAX_ITEMS, DEFAULT_TTL_SECONDS, TtlCache};
use serde_json::{Value, json};

struct TestClock {
    seconds: Arc<AtomicU64>,
}

impl TestClock {
    fn new() -> TestClock {
        TestClock {
            seconds: Arc::new(AtomicU64::new(0)),
        }
    }

    fn advance(&self, seconds: u64) {
        self.seconds.fetch_add(seconds, Ordering::SeqCst);
    }

    fn cache(&self, max_items: usize, default_ttl: Duration) -> TtlCache {
        let seconds = Arc::clone(&self.seconds);
        TtlCache::with_clock(max_items, default_ttl, move || {
            Duration::from_secs(seconds.load(Ordering::SeqCst))
        })
    }
}

fn value(text: &str) -> Value {
    json!({ "text": text })
}

#[test]
fn set_then_get_hits() {
    let clock = TestClock::new();
    let mut cache = clock.cache(4, Duration::from_secs(60));
    cache.set("key", value("hello"), None);
    assert_eq!(cache.get("key"), Some(value("hello")));
    assert_eq!(cache.get("other"), None);
    assert_eq!(cache.get(""), None);
}

#[test]
fn empty_key_is_a_normal_key() {
    let clock = TestClock::new();
    let mut cache = clock.cache(2, Duration::from_secs(60));
    cache.set("", value("empty"), None);
    assert_eq!(cache.get(""), Some(value("empty")));
    assert_eq!(cache.remove(""), Some(value("empty")));
    assert_eq!(cache.remove(""), None);
}

#[test]
fn entry_expires_at_the_ttl_boundary() {
    let clock = TestClock::new();
    let mut cache = clock.cache(4, Duration::from_secs(10));
    cache.set("key", value("v"), None);
    clock.advance(9);
    assert_eq!(cache.get("key"), Some(value("v")));
    clock.advance(1);
    assert_eq!(cache.get("key"), None, "expiry at exactly the ttl");
    assert_eq!(cache.len(), 0, "read removes the expired entry");
}

#[test]
fn per_entry_ttl_overrides_the_default() {
    let clock = TestClock::new();
    let mut cache = clock.cache(4, Duration::from_secs(100));
    cache.set("short", value("s"), Some(Duration::from_secs(5)));
    cache.set("long", value("l"), None);
    clock.advance(5);
    assert_eq!(cache.get("short"), None);
    assert_eq!(cache.get("long"), Some(value("l")));
}

#[test]
fn zero_ttl_expires_immediately() {
    let clock = TestClock::new();
    let mut cache = clock.cache(4, Duration::from_secs(100));
    cache.set("key", value("v"), Some(Duration::ZERO));
    assert_eq!(cache.get("key"), None);
}

#[test]
fn eviction_removes_the_earliest_expiry() {
    let clock = TestClock::new();
    let mut cache = clock.cache(2, Duration::from_secs(100));
    cache.set("a", value("a"), Some(Duration::from_secs(10)));
    cache.set("b", value("b"), Some(Duration::from_secs(5)));
    cache.set("c", value("c"), Some(Duration::from_secs(20)));
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.get("b"), None, "earliest expiry was evicted");
    assert_eq!(cache.get("a"), Some(value("a")));
    assert_eq!(cache.get("c"), Some(value("c")));
}

#[test]
fn eviction_tie_breaks_on_the_key() {
    let clock = TestClock::new();
    let mut cache = clock.cache(2, Duration::from_secs(100));
    cache.set("b", value("b"), Some(Duration::from_secs(5)));
    cache.set("a", value("a"), Some(Duration::from_secs(5)));
    cache.set("c", value("c"), Some(Duration::from_secs(5)));
    assert_eq!(cache.get("a"), None, "smallest key loses the tie");
    assert_eq!(cache.get("b"), Some(value("b")));
    assert_eq!(cache.get("c"), Some(value("c")));
}

#[test]
fn expired_entries_are_dropped_before_eviction() {
    let clock = TestClock::new();
    let mut cache = clock.cache(2, Duration::from_secs(100));
    cache.set("expired", value("x"), Some(Duration::from_secs(1)));
    cache.set("kept", value("k"), Some(Duration::from_secs(100)));
    clock.advance(2);
    cache.set("new", value("n"), Some(Duration::from_secs(100)));
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.get("expired"), None);
    assert_eq!(cache.get("kept"), Some(value("k")));
    assert_eq!(cache.get("new"), Some(value("n")));
}

#[test]
fn overwriting_a_key_does_not_evict() {
    let clock = TestClock::new();
    let mut cache = clock.cache(2, Duration::from_secs(100));
    cache.set("a", value("one"), Some(Duration::from_secs(10)));
    cache.set("b", value("two"), Some(Duration::from_secs(20)));
    cache.set("a", value("three"), Some(Duration::from_secs(30)));
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.get("a"), Some(value("three")));
    assert_eq!(cache.get("b"), Some(value("two")));
}

#[test]
fn size_stays_bounded_under_many_inserts() {
    let clock = TestClock::new();
    let mut cache = clock.cache(10, Duration::from_secs(100));
    for index in 0..100_u64 {
        cache.set(&format!("k{index}"), json!(index), None);
        assert!(cache.len() <= 10, "bound holds after insert {index}");
    }
    assert_eq!(cache.len(), 10);
    assert_eq!(cache.get("k0"), None, "oldest key was evicted");
    assert_eq!(cache.get("k99"), Some(json!(99)));
}

#[test]
fn remove_and_clear() {
    let clock = TestClock::new();
    let mut cache = clock.cache(4, Duration::from_secs(100));
    assert!(cache.is_empty());
    cache.set("a", value("a"), None);
    cache.set("b", value("b"), None);
    assert!(!cache.is_empty());
    assert_eq!(cache.remove("a"), Some(value("a")));
    assert_eq!(cache.remove("a"), None);
    cache.clear();
    assert!(cache.is_empty());
    assert_eq!(cache.len(), 0);
    assert_eq!(cache.get("b"), None);
}

#[test]
fn new_uses_a_monotonic_clock() {
    assert_eq!(DEFAULT_MAX_ITEMS, 500);
    assert_eq!(DEFAULT_TTL_SECONDS, 43_200);
    let mut cache = TtlCache::new(DEFAULT_MAX_ITEMS, Duration::from_secs(DEFAULT_TTL_SECONDS));
    cache.set("key", value("v"), None);
    assert_eq!(cache.get("key"), Some(value("v")));
    assert!(format!("{cache:?}").contains("max_items"));
}
