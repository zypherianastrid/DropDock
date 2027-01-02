use std::collections::HashMap;

use crate::db::SegmentProgressUpdate;
use crate::models::{SegmentItem, SegmentStatus};
use crate::segment::SegmentProgressWindow;

/// Builds lightweight DB checkpoint updates from live segment progress windows.
pub fn build_segment_progress_updates(
    windows: &[SegmentProgressWindow],
    speeds: Option<&HashMap<u32, u64>>,
) -> Vec<SegmentProgressUpdate> {
    windows
        .iter()
        .map(|w| {
            let speed = speeds
                .and_then(|m| m.get(&w.segment_index).copied())
                .unwrap_or(0);
            let status = if w.completed {
                SegmentStatus::Completed
            } else if w.active {
                SegmentStatus::Active
            } else {
                SegmentStatus::Pending
            };
            SegmentProgressUpdate {
                segment_index: w.segment_index,
                start_byte: w.start_byte,
                end_byte: w.end_byte,
                downloaded_bytes: w.current_offset.saturating_sub(w.start_byte),
                speed_bytes_per_sec: if w.active { speed } else { 0 },
                status,
            }
        })
        .collect()
}

/// Converts final live segment windows into persistent `SegmentItem` records on pause/fail/complete.
pub fn build_final_segment_records(
    download_id: &str,
    windows: &[SegmentProgressWindow],
    was_cancelled: bool,
) -> Vec<SegmentItem> {
    windows
        .iter()
        .map(|w| SegmentItem {
            id: 0,
            download_id: download_id.to_owned(),
            segment_index: w.segment_index,
            start_byte: w.start_byte,
            end_byte: w.end_byte,
            downloaded_bytes: w.current_offset.saturating_sub(w.start_byte),
            status: if w.completed {
                SegmentStatus::Completed
            } else if was_cancelled {
                SegmentStatus::Paused
            } else {
                SegmentStatus::Failed
            },
            speed_bytes_per_sec: 0,
            error_message: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_live_and_final_segment_records_accurately() {
        let windows = vec![
            SegmentProgressWindow {
                segment_index: 0,
                start_byte: 0,
                current_offset: 1024,
                end_byte: 1023,
                active: false,
                completed: true,
            },
            SegmentProgressWindow {
                segment_index: 1,
                start_byte: 1024,
                current_offset: 1500,
                end_byte: 2047,
                active: true,
                completed: false,
            },
        ];
        let mut speeds = HashMap::new();
        speeds.insert(1, 50_000);

        let updates = build_segment_progress_updates(&windows, Some(&speeds));
        assert_eq!(updates[0].status, SegmentStatus::Completed);
        assert_eq!(updates[0].speed_bytes_per_sec, 0);
        assert_eq!(updates[1].status, SegmentStatus::Active);
        assert_eq!(updates[1].downloaded_bytes, 476);
        assert_eq!(updates[1].speed_bytes_per_sec, 50_000);

        let paused = build_final_segment_records("dl-1", &windows, true);
        assert_eq!(paused[0].status, SegmentStatus::Completed);
        assert_eq!(paused[1].status, SegmentStatus::Paused);

        let failed = build_final_segment_records("dl-1", &windows, false);
        assert_eq!(failed[1].status, SegmentStatus::Failed);
    }
}
