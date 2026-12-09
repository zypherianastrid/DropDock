use crate::models::{SegmentItem, SegmentStatus};

/// Minimum segment size (1 MiB) before splitting across additional HTTP Range connections.
pub const MIN_SEGMENT_SIZE: u64 = 1024 * 1024;
const SPLIT_ALIGN_BYTES: u64 = 4096;

/// Live mutable byte window tracked per active worker for dynamic work stealing.
#[derive(Debug, Clone)]
pub struct SegmentProgressWindow {
    pub segment_index: u32,
    pub start_byte: u64,
    pub current_offset: u64,
    pub end_byte: u64,
    pub active: bool,
    pub completed: bool,
}

/// Plans initial multi-range or single-stream segments for a probed transfer.
pub fn plan_initial_segments(
    download_id: &str,
    total_bytes: Option<u64>,
    max_connections: u8,
    resumable: bool,
) -> Vec<SegmentItem> {
    let Some(total) = total_bytes else {
        return vec![SegmentItem {
            id: 0,
            download_id: download_id.to_owned(),
            segment_index: 0,
            start_byte: 0,
            end_byte: 0,
            downloaded_bytes: 0,
            status: SegmentStatus::Pending,
            speed_bytes_per_sec: 0,
            error_message: None,
        }];
    };

    if total == 0 {
        return vec![SegmentItem {
            id: 0,
            download_id: download_id.to_owned(),
            segment_index: 0,
            start_byte: 0,
            end_byte: 0,
            downloaded_bytes: 0,
            status: SegmentStatus::Completed,
            speed_bytes_per_sec: 0,
            error_message: None,
        }];
    }

    if !resumable || total <= MIN_SEGMENT_SIZE || max_connections <= 1 {
        return vec![SegmentItem {
            id: 0,
            download_id: download_id.to_owned(),
            segment_index: 0,
            start_byte: 0,
            end_byte: total - 1,
            downloaded_bytes: 0,
            status: SegmentStatus::Pending,
            speed_bytes_per_sec: 0,
            error_message: None,
        }];
    }

    let max_by_size = total.div_ceil(MIN_SEGMENT_SIZE);
    let count = u64::from(max_connections.clamp(1, 32))
        .min(max_by_size)
        .max(1);
    let base_len = total / count;
    let remainder = total % count;

    let mut segments = Vec::with_capacity(usize::try_from(count).unwrap_or(1));
    let mut cursor: u64 = 0;

    for idx in 0..count {
        let extra = u64::from(idx < remainder);
        let len = base_len + extra;
        let start = cursor;
        let end = cursor + len - 1;
        cursor = end + 1;

        segments.push(SegmentItem {
            id: 0,
            download_id: download_id.to_owned(),
            segment_index: u32::try_from(idx).unwrap_or(u32::MAX),
            start_byte: start,
            end_byte: end,
            downloaded_bytes: 0,
            status: SegmentStatus::Pending,
            speed_bytes_per_sec: 0,
            error_message: None,
        });
    }

    segments
}

/// Attempts to split the largest active/pending segment (>= 2 MiB remaining) to keep idle connections utilized.
pub fn steal_segment_range(
    windows: &mut Vec<SegmentProgressWindow>,
) -> Option<SegmentProgressWindow> {
    let mut best_idx: Option<usize> = None;
    let mut best_remaining: u64 = 0;

    for (idx, win) in windows.iter().enumerate() {
        if win.completed || win.current_offset > win.end_byte {
            continue;
        }
        let remaining = win.end_byte - win.current_offset + 1;
        if remaining >= MIN_SEGMENT_SIZE * 2 && remaining > best_remaining {
            best_remaining = remaining;
            best_idx = Some(idx);
        }
    }

    let donor_idx = best_idx?;
    let donor = &mut windows[donor_idx];
    let raw_mid = donor.current_offset + (donor.end_byte - donor.current_offset) / 2;
    let aligned_mid = (raw_mid / SPLIT_ALIGN_BYTES) * SPLIT_ALIGN_BYTES;
    let split_after = aligned_mid.max(donor.current_offset + MIN_SEGMENT_SIZE - 1);

    if split_after >= donor.end_byte
        || donor.end_byte - split_after < MIN_SEGMENT_SIZE
        || split_after - donor.current_offset + 1 < MIN_SEGMENT_SIZE
    {
        return None;
    }

    let old_end = donor.end_byte;
    donor.end_byte = split_after;

    let next_index = windows
        .iter()
        .map(|w| w.segment_index)
        .max()
        .map_or(0, |m| m + 1);

    let new_start = split_after + 1;
    let stolen = SegmentProgressWindow {
        segment_index: next_index,
        start_byte: new_start,
        current_offset: new_start,
        end_byte: old_end,
        active: true,
        completed: false,
    };
    windows.push(stolen.clone());
    Some(stolen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_multi_segment_and_single_stream_fallbacks() {
        let multi = plan_initial_segments("dl-1", Some(10 * MIN_SEGMENT_SIZE), 8, true);
        assert_eq!(multi.len(), 8);
        assert_eq!(multi[0].start_byte, 0);
        assert_eq!(multi[7].end_byte, 10 * MIN_SEGMENT_SIZE - 1);
        for pair in multi.windows(2) {
            assert_eq!(pair[0].end_byte + 1, pair[1].start_byte);
        }

        let single = plan_initial_segments("dl-2", Some(10 * MIN_SEGMENT_SIZE), 8, false);
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].start_byte, 0);
        assert_eq!(single[0].end_byte, 10 * MIN_SEGMENT_SIZE - 1);
    }

    #[test]
    fn dynamic_splitter_halves_largest_remaining_window() {
        let mut windows = vec![
            SegmentProgressWindow {
                segment_index: 0,
                start_byte: 0,
                current_offset: MIN_SEGMENT_SIZE,
                end_byte: MIN_SEGMENT_SIZE - 1,
                active: false,
                completed: true,
            },
            SegmentProgressWindow {
                segment_index: 1,
                start_byte: MIN_SEGMENT_SIZE,
                current_offset: MIN_SEGMENT_SIZE,
                end_byte: 5 * MIN_SEGMENT_SIZE - 1,
                active: true,
                completed: false,
            },
        ];

        let stolen = steal_segment_range(&mut windows).expect("must split 4 MiB remaining window");
        assert!(stolen.start_byte > windows[1].current_offset);
        assert_eq!(windows[1].end_byte + 1, stolen.start_byte);
        assert_eq!(stolen.end_byte, 5 * MIN_SEGMENT_SIZE - 1);
    }
}
