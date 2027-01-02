use std::time::Duration;

/// Maximum consecutive retries allowed on a segment when zero bytes advance between attempts.
pub const MAX_CONSECUTIVE_NO_PROGRESS_RETRIES: u32 = 5;

/// Safety cap for progress-making reconnects on a single segment.
pub const MAX_PROGRESS_RECONNECTS_PER_SEGMENT: u32 = 256;

/// Computes exponential backoff with deterministic per-segment jitter when no bytes advanced.
pub fn retry_delay_for_no_progress(attempt: u32, seg_idx: u32) -> Duration {
    let exp = attempt.saturating_sub(1).min(7);
    let base_ms = 150_u64.saturating_mul(1_u64 << exp).min(12_000);
    let jitter_ms =
        (u64::from(seg_idx).wrapping_mul(37) + u64::from(attempt).wrapping_mul(53)) % 180;
    Duration::from_millis((base_ms + jitter_ms).min(12_000))
}

/// Computes a short jittered delay when reconnecting a dropped stream that made forward progress.
pub fn progress_reconnect_delay(progress_reconnects: u32, seg_idx: u32) -> Duration {
    let jitter_ms = (u64::from(seg_idx).wrapping_mul(29)
        + u64::from(progress_reconnects).wrapping_mul(17))
        % 150;
    Duration::from_millis(120 + jitter_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_scales_and_caps_cleanly() {
        let d1 = retry_delay_for_no_progress(1, 0);
        let d4 = retry_delay_for_no_progress(4, 0);
        let d9 = retry_delay_for_no_progress(9, 2);
        assert!(d1 < d4);
        assert!(d9 <= Duration::from_millis(12_000));

        let p0 = progress_reconnect_delay(1, 0);
        let p1 = progress_reconnect_delay(1, 3);
        assert!(p0 >= Duration::from_millis(120));
        assert!(p1 < Duration::from_millis(270));
        assert_ne!(p0, p1);
    }
}
