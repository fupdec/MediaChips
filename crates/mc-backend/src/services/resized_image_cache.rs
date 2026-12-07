//! Port of `api/services/resizedImageCache.ts`.
//!
//! Memo for on-the-fly `maxEdge` resizes served by `/api/get-file`. `None` means
//! "serve the original as-is".

use std::collections::HashMap;
use std::sync::Mutex;

pub const DEFAULT_RESIZED_CACHE_MAX_ENTRIES: usize = 20_000;
pub const DEFAULT_RESIZED_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;
pub const DEFAULT_RESIZED_CACHE_MAX_ITEM_BYTES: usize = 512 * 1024;

#[derive(Clone)]
pub struct ResizedImage {
  pub bytes: Vec<u8>,
}

pub fn resized_image_cache_key(file_path: &str, size: u64, mtime_ms: i64, max_edge: u32) -> String {
  format!("{max_edge}|{size}|{mtime_ms}|{file_path}")
}

struct CacheInner {
  /// Insertion order ≈ LRU: refresh by remove+insert.
  entries: HashMap<String, Option<ResizedImage>>,
  order: Vec<String>,
  bytes: usize,
  max_entries: usize,
  max_bytes: usize,
  max_item_bytes: usize,
}

impl CacheInner {
  fn size_of(value: &Option<ResizedImage>) -> usize {
    value.as_ref().map(|v| v.bytes.len()).unwrap_or(0)
  }

  fn remove(&mut self, key: &str) {
    if let Some(value) = self.entries.remove(key) {
      self.bytes = self.bytes.saturating_sub(Self::size_of(&value));
      self.order.retain(|k| k != key);
    }
  }

  fn evict(&mut self) {
    while self.entries.len() > self.max_entries || self.bytes > self.max_bytes {
      let Some(oldest) = self.order.first().cloned() else {
        break;
      };
      self.remove(&oldest);
    }
  }

  fn store(&mut self, key: String, value: Option<ResizedImage>) {
    if Self::size_of(&value) > self.max_item_bytes {
      return;
    }
    self.remove(&key);
    self.bytes += Self::size_of(&value);
    self.order.push(key.clone());
    self.entries.insert(key, value);
    self.evict();
  }

  fn get_hit(&mut self, key: &str) -> Option<Option<ResizedImage>> {
    if !self.entries.contains_key(key) {
      return None;
    }
    let value = self.entries.get(key).cloned();
    // Refresh LRU.
    self.order.retain(|k| k != key);
    self.order.push(key.to_string());
    value
  }
}

pub struct ResizedImageCache {
  inner: Mutex<CacheInner>,
}

impl ResizedImageCache {
  pub fn new(max_entries: usize, max_bytes: usize, max_item_bytes: usize) -> Self {
    Self {
      inner: Mutex::new(CacheInner {
        entries: HashMap::new(),
        order: Vec::new(),
        bytes: 0,
        max_entries,
        max_bytes,
        max_item_bytes,
      }),
    }
  }

  pub fn global() -> &'static ResizedImageCache {
    static CACHE: std::sync::OnceLock<ResizedImageCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
      Self::new(
        DEFAULT_RESIZED_CACHE_MAX_ENTRIES,
        DEFAULT_RESIZED_CACHE_MAX_BYTES,
        DEFAULT_RESIZED_CACHE_MAX_ITEM_BYTES,
      )
    })
  }

  /// Returns a cached decision: `Some(None)` = serve original, `Some(Some(_))` =
  /// resized bytes, `None` = miss.
  pub fn lookup(&self, key: &str) -> Option<Option<ResizedImage>> {
    self.inner.lock().unwrap_or_else(|e| e.into_inner()).get_hit(key)
  }

  pub fn store(&self, key: String, value: Option<ResizedImage>) {
    self
      .inner
      .lock()
      .unwrap_or_else(|e| e.into_inner())
      .store(key, value);
  }

  #[cfg(test)]
  fn stats(&self) -> (usize, usize) {
    let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
    (g.entries.len(), g.bytes)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn reuses_resized_bytes_and_keys_by_version() {
    let cache = ResizedImageCache::new(10, 1024 * 1024, 512 * 1024);
    let key = resized_image_cache_key("/a.jpg", 100, 1, 480);
    assert!(cache.lookup(&key).is_none());
    cache.store(
      key.clone(),
      Some(ResizedImage {
        bytes: vec![1, 2, 3],
      }),
    );
    let hit = cache.lookup(&key).expect("hit");
    assert_eq!(hit.unwrap().bytes, vec![1, 2, 3]);
    // Same path, different mtime → miss.
    let other = resized_image_cache_key("/a.jpg", 100, 2, 480);
    assert!(cache.lookup(&other).is_none());
  }

  #[test]
  fn remembers_serve_original() {
    let cache = ResizedImageCache::new(10, 1024 * 1024, 512 * 1024);
    let key = resized_image_cache_key("/thumb.jpg", 50, 9, 480);
    cache.store(key.clone(), None);
    assert!(matches!(cache.lookup(&key), Some(None)));
    assert_eq!(cache.stats(), (1, 0));
  }
}
