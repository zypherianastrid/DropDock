use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use url::Url;

/// Default lifetime for a learned per-host connection cap before allowing recovery probing.
pub const DEFAULT_HOST_LIMIT_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone)]
struct HostLimitEntry {
    max_connections: u8,
    updated_at: Instant,
}

/// Thread-safe table that learns concurrent-connection caps per host (e.g. after HTTP 429/503/403
/// or mislabeled "too many connections" responses) and automatically expires stale limits so
/// downloads recover back to full parallelism after transient dropouts.
#[derive(Debug, Clone)]
pub struct HostLimits {
    inner: Arc<Mutex<HashMap<String, HostLimitEntry>>>,
    ttl: Duration,
}

impl Default for HostLimits {
    fn default() -> Self {
        Self::new(DEFAULT_HOST_LIMIT_TTL)
    }
}

impl HostLimits {
    /// Creates a new `HostLimits` table with the given TTL before learned caps decay.
    pub fn new(ttl: Duration) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            ttl,
        }
    }

    fn host_key(raw_url: &str) -> Option<String> {
        let parsed = Url::parse(raw_url.trim()).ok()?;
        let host = parsed.host_str()?.to_ascii_lowercase();
        let port = parsed.port();
        if let Some(port) = port {
            Some(format!("{host}:{port}"))
        } else {
            Some(host)
        }
    }

    /// Returns the currently active learned cap for `raw_url`, if any and not expired.
    pub fn get(&self, raw_url: &str) -> Option<u8> {
        let key = Self::host_key(raw_url)?;
        let mut guard = self.inner.lock().ok()?;
        let entry = guard.get(&key)?;
        if entry.updated_at.elapsed() >= self.ttl {
            guard.remove(&key);
            return None;
        }
        Some(entry.max_connections)
    }

    /// Returns `requested` clamped by any non-expired learned cap for `raw_url`.
    pub fn effective_limit(&self, raw_url: &str, requested: u8) -> u8 {
        let requested = requested.max(1);
        match self.get(raw_url) {
            Some(cap) => requested.min(cap).max(1),
            None => requested,
        }
    }

    /// Records a host concurrency cap only when at least one peer worker is actively connected.
    ///
    /// When `active_peers == 0` (for example after a simultaneous network dropout where every
    /// worker hit a transient refusal at once), no new cap is persisted so the host does not get
    /// permanently stuck at 1 connection.
    pub fn record_cap(&self, raw_url: &str, active_peers: usize) -> Option<u8> {
        if active_peers == 0 {
            return self.get(raw_url);
        }
        let key = Self::host_key(raw_url)?;
        let cap = active_peers.clamp(1, 32) as u8;
        let mut guard = self.inner.lock().ok()?;
        let next_cap = match guard.get(&key) {
            Some(existing) if existing.updated_at.elapsed() < self.ttl => {
                existing.max_connections.min(cap)
            }
            _ => cap,
        };
        guard.insert(
            key,
            HostLimitEntry {
                max_connections: next_cap,
                updated_at: Instant::now(),
            },
        );
        Some(next_cap)
    }

    /// Clears a learned cap for `raw_url` when a transfer completes cleanly with at least as many
    /// workers as the recorded cap (or after TTL expiry).
    pub fn record_clean_completion(&self, raw_url: &str, completed_workers: usize) {
        let Some(key) = Self::host_key(raw_url) else {
            return;
        };
        if let Ok(mut guard) = self.inner.lock() {
            let should_clear = match guard.get(&key) {
                Some(entry) => {
                    entry.updated_at.elapsed() >= self.ttl
                        || completed_workers > usize::from(entry.max_connections)
                }
                None => false,
            };
            if should_clear {
                guard.remove(&key);
            }
        }
    }

    /// Clears all learned host limits.
    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_limits_learns_cap_ignores_zero_peer_dropouts_and_expires() {
        let limits = HostLimits::new(Duration::from_millis(80));
        let url = "https://cdn.example.com/archive.zip";

        assert_eq!(limits.get(url), None);
        assert_eq!(limits.effective_limit(url, 16), 16);

        // Zero connected peers (simultaneous dropout) must NOT lock host to 1 connection.
        assert_eq!(limits.record_cap(url, 0), None);
        assert_eq!(limits.effective_limit(url, 16), 16);

        // With 4 connected peers, cap lowers to 4.
        assert_eq!(limits.record_cap(url, 4), Some(4));
        assert_eq!(limits.effective_limit(url, 16), 4);
        assert_eq!(limits.effective_limit(url, 2), 2);

        // Subsequent higher cap does not raise an active lower cap.
        assert_eq!(limits.record_cap(url, 6), Some(4));
        // Lower active cap tightens further.
        assert_eq!(limits.record_cap(url, 3), Some(3));
        assert_eq!(limits.effective_limit(url, 8), 3);

        // Clean completion with more workers clears the cap immediately.
        limits.record_clean_completion(url, 4);
        assert_eq!(limits.get(url), None);

        // Port-scoped keys stay isolated.
        assert_eq!(limits.record_cap("http://127.0.0.1:8080/a.bin", 2), Some(2));
        assert_eq!(limits.get("http://127.0.0.1:9090/a.bin"), None);

        // Stale caps expire automatically after TTL.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(limits.get("http://127.0.0.1:8080/a.bin"), None);
    }
}
