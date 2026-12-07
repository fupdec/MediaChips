//! Port of `createEventThrottle` from `electron/mpvNative.ts`.
//!
//! mpv reports `time-pos` on every frame; the UI only needs a few updates a second.
//! The latest value of a throttled property is always delivered (trailing edge).

use std::collections::HashMap;

const THROTTLED: &[(&str, u64)] = &[("time-pos", 100), ("demuxer-cache-time", 500)];

fn throttled_name(json: &str) -> Option<&'static str> {
  for (name, _) in THROTTLED {
    let needle = format!("\"name\":\"{name}\"");
    if json.contains(&needle) {
      return Some(*name);
    }
  }
  None
}

fn wait_ms(name: &str) -> u64 {
  THROTTLED
    .iter()
    .find(|(n, _)| *n == name)
    .map(|(_, w)| *w)
    .unwrap_or(0)
}

/// Stateful throttle. Call [`push`] with a clock, then [`poll`] (or use the
/// optional `schedule` callback) to flush trailing values.
pub struct EventThrottle {
  last: HashMap<String, u64>,
  pending: HashMap<String, Pending>,
}

struct Pending {
  json: String,
  due_at: u64,
}

impl Default for EventThrottle {
  fn default() -> Self {
    Self::new()
  }
}

impl EventThrottle {
  pub fn new() -> Self {
    Self {
      last: HashMap::new(),
      pending: HashMap::new(),
    }
  }

  /// Push one event JSON string. Immediately deliverable events are returned;
  /// throttled trailing values stay pending until [`poll`].
  pub fn push(&mut self, json: String, now: u64) -> Vec<String> {
    let Some(name) = throttled_name(&json) else {
      return vec![json];
    };
    let wait = wait_ms(name);
    let elapsed = now.saturating_sub(*self.last.get(name).unwrap_or(&0));
    if elapsed >= wait && !self.pending.contains_key(name) {
      self.last.insert(name.to_string(), now);
      return vec![json];
    }
    if let Some(entry) = self.pending.get_mut(name) {
      entry.json = json;
      return Vec::new();
    }
    let due_at = now + wait.saturating_sub(elapsed);
    self.pending.insert(
      name.to_string(),
      Pending {
        json,
        due_at,
      },
    );
    Vec::new()
  }

  /// Flush any pending trailing events whose `due_at <= now`.
  pub fn poll(&mut self, now: u64) -> Vec<String> {
    let ready: Vec<String> = self
      .pending
      .iter()
      .filter(|(_, p)| p.due_at <= now)
      .map(|(k, _)| k.clone())
      .collect();
    let mut out = Vec::new();
    for name in ready {
      if let Some(entry) = self.pending.remove(&name) {
        self.last.insert(name, now);
        out.push(entry.json);
      }
    }
    out
  }

  /// Next pending due time, if any (for sleeping in a host loop).
  pub fn next_due(&self) -> Option<u64> {
    self.pending.values().map(|p| p.due_at).min()
  }
}

/// Convenience wrapper mirroring the TS `createEventThrottle(send, now)` shape.
/// The returned closure sends immediately when allowed; call `drain` with the
/// same clock after advancing time to flush trailing edges.
pub struct ThrottlePump<S, N> {
  inner: EventThrottle,
  send: S,
  now: N,
}

impl<S, N> ThrottlePump<S, N>
where
  S: FnMut(String),
  N: FnMut() -> u64,
{
  pub fn new(send: S, now: N) -> Self {
    Self {
      inner: EventThrottle::new(),
      send,
      now,
    }
  }

  pub fn push(&mut self, json: String) {
    let now = (self.now)();
    for item in self.inner.push(json, now) {
      (self.send)(item);
    }
  }

  pub fn drain(&mut self) {
    let now = (self.now)();
    for item in self.inner.poll(now) {
      (self.send)(item);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn forwards_first_coalesces_bursts_delivers_latest() {
    let mut throttle = EventThrottle::new();
    let tick = |value: i32| format!(r#"{{"event":"property-change","name":"time-pos","data":{value}}}"#);

    let sent1 = throttle.push(tick(1), 1_000);
    assert_eq!(sent1, vec![tick(1)]);

    assert!(throttle.push(tick(2), 1_020).is_empty());
    assert!(throttle.push(tick(3), 1_020).is_empty());

    // First was at 1000; wait is 100 → due at 1100.
    let sent2 = throttle.poll(1_100);
    assert_eq!(sent2, vec![tick(3)]);

    let sent3 = throttle.push(r#"{"event":"file-loaded"}"#.into(), 1_100);
    assert_eq!(sent3, vec![r#"{"event":"file-loaded"}"#.to_string()]);
  }
}
