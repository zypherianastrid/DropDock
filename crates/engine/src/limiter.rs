use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Debug)]
struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

/// Live-updatable token bucket rate limiter (0 bytes/sec = uncapped).
#[derive(Debug)]
pub struct TokenBucketLimiter {
    rate_bytes_per_sec: AtomicU64,
    adaptive_percent: AtomicU8,
    state: Mutex<BucketState>,
}

impl TokenBucketLimiter {
    /// Creates a new limiter. `rate_bytes_per_sec == 0` disables throttling.
    pub fn new(rate_bytes_per_sec: u64) -> Self {
        Self {
            rate_bytes_per_sec: AtomicU64::new(rate_bytes_per_sec),
            adaptive_percent: AtomicU8::new(100),
            state: Mutex::new(BucketState {
                tokens: (rate_bytes_per_sec as f64) * 0.25,
                last_refill: Instant::now(),
            }),
        }
    }

    pub fn set_rate_bytes_per_sec(&self, bytes_per_sec: u64) {
        self.rate_bytes_per_sec
            .store(bytes_per_sec, Ordering::Release);
    }

    pub fn set_adaptive_percent(&self, percent: u8) {
        self.adaptive_percent
            .store(percent.clamp(5, 100), Ordering::Release);
    }

    pub fn effective_rate_bytes_per_sec(&self) -> u64 {
        let base = self.rate_bytes_per_sec.load(Ordering::Acquire);
        let pct = u64::from(self.adaptive_percent.load(Ordering::Acquire));
        if base == 0 {
            if pct < 100 {
                // When global cap is uncapped but adaptive throttling is active, cap to a call-friendly ceiling (default 2 MiB/s * pct/25).
                (2 * 1024 * 1024 * pct / 100).max(64 * 1024)
            } else {
                0
            }
        } else {
            (base.saturating_mul(pct) / 100).max(16 * 1024)
        }
    }

    /// Acquires quota for `bytes`, waiting cancellation-safely if token balance is exhausted.
    pub async fn acquire(&self, bytes: usize, cancel: &CancellationToken) -> bool {
        let req_bytes = bytes as f64;
        loop {
            if cancel.is_cancelled() {
                return false;
            }
            let effective = self.effective_rate_bytes_per_sec();
            if effective == 0 {
                return true;
            }
            let rate = effective as f64;
            let max_burst = (rate * 0.5).max(req_bytes);

            let wait_duration = {
                let mut guard = self.state.lock().await;
                let now = Instant::now();
                let elapsed = now.duration_since(guard.last_refill).as_secs_f64();
                guard.last_refill = now;
                guard.tokens = (guard.tokens + elapsed * rate).min(max_burst);

                if guard.tokens >= req_bytes {
                    guard.tokens -= req_bytes;
                    None
                } else {
                    let deficit = req_bytes - guard.tokens;
                    Some(Duration::from_secs_f64((deficit / rate).clamp(0.005, 0.25)))
                }
            };

            match wait_duration {
                None => return true,
                Some(dur) => {
                    tokio::select! {
                        _ = cancel.cancelled() => return false,
                        _ = tokio::time::sleep(dur) => {}
                    }
                }
            }
        }
    }
}

/// Shared coordinator managing the global speed limit and per-download limits.
#[derive(Clone)]
pub struct SpeedLimitCoordinator {
    global: Arc<TokenBucketLimiter>,
    per_download: Arc<std::sync::Mutex<HashMap<String, Arc<TokenBucketLimiter>>>>,
}

impl SpeedLimitCoordinator {
    pub fn new(global_kbps: Option<u64>) -> Self {
        Self {
            global: Arc::new(TokenBucketLimiter::new(
                global_kbps.map_or(0, |kbps| kbps.saturating_mul(1024)),
            )),
            per_download: Arc::new(std::sync::Mutex::new(HashMap::new())),
        }
    }

    pub fn set_global_limit_kbps(&self, limit_kbps: Option<u64>) {
        let bytes = limit_kbps.map_or(0, |k| k.saturating_mul(1024));
        self.global.set_rate_bytes_per_sec(bytes);
    }

    pub fn set_adaptive_percent(&self, percent: u8) {
        self.global.set_adaptive_percent(percent);
    }

    pub fn set_download_limit_kbps(&self, download_id: &str, limit_kbps: Option<u64>) {
        if let Ok(mut map) = self.per_download.lock() {
            if let Some(kbps) = limit_kbps.filter(|&k| k > 0) {
                let limiter = map.entry(download_id.to_owned()).or_insert_with(|| {
                    Arc::new(TokenBucketLimiter::new(kbps.saturating_mul(1024)))
                });
                limiter.set_rate_bytes_per_sec(kbps.saturating_mul(1024));
            } else {
                map.remove(download_id);
            }
        }
    }

    pub async fn acquire_for(
        &self,
        download_id: &str,
        bytes: usize,
        cancel: &CancellationToken,
    ) -> bool {
        if !self.global.acquire(bytes, cancel).await {
            return false;
        }
        let per = self
            .per_download
            .lock()
            .ok()
            .and_then(|map| map.get(download_id).cloned());
        if let Some(dl_limiter) = per {
            return dl_limiter.acquire(bytes, cancel).await;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn token_bucket_throttles_and_supports_live_updates() {
        let limiter = TokenBucketLimiter::new(200 * 1024); // 200 KiB/s
        assert_eq!(limiter.effective_rate_bytes_per_sec(), 200 * 1024);

        // Adaptive percent 25% reduces effective cap cleanly
        limiter.set_adaptive_percent(25);
        assert_eq!(limiter.effective_rate_bytes_per_sec(), 50 * 1024);

        limiter.set_adaptive_percent(100);
        limiter.set_rate_bytes_per_sec(500 * 1024);

        let cancel = CancellationToken::new();
        let start = Instant::now();
        // Acquire 250 KiB across chunks beyond initial 100 KiB burst
        for _ in 0..8 {
            assert!(limiter.acquire(32 * 1024, &cancel).await);
        }
        let elapsed = start.elapsed();
        assert!(
            elapsed >= Duration::from_millis(200),
            "expected throttling delay, got {elapsed:?}"
        );
    }

    #[tokio::test]
    async fn cancellation_aborts_waiting_acquire_immediately() {
        let limiter = TokenBucketLimiter::new(16 * 1024);
        let cancel = CancellationToken::new();
        assert!(limiter.acquire(64 * 1024, &cancel).await);
        cancel.cancel();
        let ok = limiter.acquire(64 * 1024, &cancel).await;
        assert!(!ok);
    }
}
