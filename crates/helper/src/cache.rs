use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const DEFAULT_MAX_ENTRIES: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub dev: u64,
    pub ino: u64,
    pub mtime_ns: i64,
    pub ctime_ns: i64,
    pub size: u64,
}

#[derive(Debug)]
pub struct CleanCache {
    ttl: Duration,
    max_entries: usize,
    entries: HashMap<CacheKey, Instant>,
}

impl CleanCache {
    pub fn new(ttl_secs: u64, max_entries: usize) -> Self {
        CleanCache {
            ttl: Duration::from_secs(ttl_secs),
            max_entries,
            entries: HashMap::new(),
        }
    }

    pub fn contains(&mut self, key: &CacheKey, now: Instant) -> bool {
        let Some(timestamp) = self.entries.get(key).copied() else {
            return false;
        };
        if self.ttl.is_zero() || now.saturating_duration_since(timestamp) >= self.ttl {
            self.entries.remove(key);
            return false;
        }
        true
    }

    pub fn insert(&mut self, key: CacheKey, now: Instant) {
        if self.max_entries == 0 || self.ttl.is_zero() {
            return;
        }
        if !self.entries.contains_key(&key) && self.entries.len() >= self.max_entries {
            self.remove_expired(now);
            while self.entries.len() >= self.max_entries {
                let oldest = self
                    .entries
                    .iter()
                    .min_by_key(|(_, timestamp)| **timestamp)
                    .map(|(entry_key, _)| *entry_key);
                let Some(oldest) = oldest else {
                    break;
                };
                self.entries.remove(&oldest);
            }
        }
        self.entries.insert(key, now);
    }

    pub fn remove_expired(&mut self, now: Instant) {
        let ttl = self.ttl;
        self.entries.retain(|_, timestamp| {
            !ttl.is_zero() && now.saturating_duration_since(*timestamp) < ttl
        });
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(ino: u64) -> CacheKey {
        CacheKey {
            dev: 1,
            ino,
            mtime_ns: 100,
            ctime_ns: 200,
            size: 10,
        }
    }

    #[test]
    fn hit_within_ttl_and_expire_after() {
        let now = Instant::now();
        let mut cache = CleanCache::new(10, 100);
        assert!(!cache.contains(&key(1), now));
        cache.insert(key(1), now);
        assert!(cache.contains(&key(1), now));
        assert!(cache.contains(&key(1), now + Duration::from_secs(9)));
        assert!(!cache.contains(&key(1), now + Duration::from_secs(10)));
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn key_fields_matter() {
        let now = Instant::now();
        let mut cache = CleanCache::new(10, 100);
        cache.insert(key(1), now);
        let mut other = key(1);
        other.mtime_ns += 1;
        assert!(!cache.contains(&other, now));
        let mut bigger = key(1);
        bigger.size += 1;
        assert!(!cache.contains(&bigger, now));
        let mut ctime_changed = key(1);
        ctime_changed.ctime_ns += 1;
        assert!(!cache.contains(&ctime_changed, now));
    }

    #[test]
    fn limit_removes_expired_then_oldest() {
        let now = Instant::now();
        let mut cache = CleanCache::new(10, 2);
        cache.insert(key(1), now);
        cache.insert(key(2), now + Duration::from_secs(1));
        cache.insert(key(3), now + Duration::from_secs(2));
        assert_eq!(cache.len(), 2);
        assert!(!cache.contains(&key(1), now + Duration::from_secs(2)));
        assert!(cache.contains(&key(2), now + Duration::from_secs(2)));
        assert!(cache.contains(&key(3), now + Duration::from_secs(2)));
    }

    #[test]
    fn zero_ttl_disables_cache() {
        let now = Instant::now();
        let mut cache = CleanCache::new(0, 10);
        cache.insert(key(1), now);
        assert!(!cache.contains(&key(1), now));
    }
}
