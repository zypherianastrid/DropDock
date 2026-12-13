use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone, Timelike, Weekday as ChronoWeekday};

use crate::models::{DownloadItem, DownloadStatus};
use crate::settings::{AppSettings, Weekday};

fn to_chrono_weekday(day: Weekday) -> ChronoWeekday {
    match day {
        Weekday::Mon => ChronoWeekday::Mon,
        Weekday::Tue => ChronoWeekday::Tue,
        Weekday::Wed => ChronoWeekday::Wed,
        Weekday::Thu => ChronoWeekday::Thu,
        Weekday::Fri => ChronoWeekday::Fri,
        Weekday::Sat => ChronoWeekday::Sat,
        Weekday::Sun => ChronoWeekday::Sun,
    }
}

fn parse_hhmm(raw: &str) -> Option<NaiveTime> {
    let (h, m) = raw.split_once(':')?;
    let hour: u32 = h.parse().ok()?;
    let minute: u32 = m.parse().ok()?;
    NaiveTime::from_hms_opt(hour, minute, 0)
}

/// Evaluates whether local wall-clock time `now` falls inside the configured off-peak schedule window.
/// Resilient to system sleep/resume and DST changes because it checks actual wall clock rather than elapsed timers.
pub fn is_within_schedule_window(settings: &AppSettings, now: DateTime<Local>) -> bool {
    let today = now.weekday();
    if !settings
        .schedule_active_days
        .iter()
        .any(|&d| to_chrono_weekday(d) == today)
    {
        return false;
    }

    let Some(start) = parse_hhmm(&settings.schedule_start_time) else {
        return false;
    };
    let Some(stop) = parse_hhmm(&settings.schedule_stop_time) else {
        return false;
    };

    let now_time =
        NaiveTime::from_hms_opt(now.hour(), now.minute(), now.second()).unwrap_or(NaiveTime::MIN);

    if start == stop {
        return true;
    }
    if start < stop {
        now_time >= start && now_time < stop
    } else {
        // Overnight wrap (e.g. 22:00 .. 06:00)
        now_time >= start || now_time < stop
    }
}

/// Returns `true` if a `Scheduled` transfer is due to enter `Queued` state at wall-clock `now`.
pub fn is_scheduled_download_due(
    item: &DownloadItem,
    settings: &AppSettings,
    now: DateTime<Local>,
) -> bool {
    if item.status != DownloadStatus::Scheduled {
        return false;
    }

    if let Some(target_ms) = item.scheduled_for {
        return now.timestamp_millis() >= target_ms;
    }

    settings.schedule_window_enabled && is_within_schedule_window(settings, now)
}

/// Computes the next upcoming schedule window start timestamp when currently inside an active window.
/// Ensures clicking "Schedule" during an active off-peak window keeps the transfer in `Scheduled` until the next window.
pub fn next_schedule_start_after(settings: &AppSettings, now: DateTime<Local>) -> Option<i64> {
    if !settings.schedule_window_enabled || !is_within_schedule_window(settings, now) {
        return None;
    }
    let start_time = parse_hhmm(&settings.schedule_start_time)?;
    let today = now.date_naive();
    for offset in 1..=8 {
        let candidate_date = today + Duration::days(offset);
        let weekday_ok = settings.schedule_active_days.is_empty()
            || settings
                .schedule_active_days
                .iter()
                .any(|&d| to_chrono_weekday(d) == candidate_date.weekday());
        if weekday_ok {
            let naive_dt = candidate_date.and_time(start_time);
            if let Some(local_dt) = Local.from_local_datetime(&naive_dt).earliest() {
                return Some(local_dt.timestamp_millis());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    use crate::models::{Category, IntegrityStatus};

    fn local_dt(year: i32, month: u32, day: u32, hour: u32, min: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(year, month, day, hour, min, 0)
            .earliest()
            .expect("valid local datetime")
    }

    fn scheduled_item(scheduled_for: Option<i64>) -> DownloadItem {
        DownloadItem {
            id: "sched-1".to_owned(),
            library_id: "default".to_owned(),
            url: "https://example.com/a.iso".to_owned(),
            final_url: None,
            filename: "a.iso".to_owned(),
            save_path: "C:\\Downloads\\a.iso".to_owned(),
            temp_path: None,
            category: Category::Compressed,
            status: DownloadStatus::Scheduled,
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bytes_per_sec: 0,
            resumable: true,
            etag: None,
            last_modified: None,
            mime_type: None,
            referrer: None,
            user_agent: None,
            headers_json: "{}".to_owned(),
            expected_sha256: None,
            verified_hash: None,
            integrity_status: IntegrityStatus::None,
            error_message: None,
            priority: 0,
            max_connections: 8,
            scheduled_for,
            completed_at: None,
            created_at: 0,
            updated_at: 0,
            source_kind: crate::models::TransferSourceKind::Http,
            torrent_info_hash: None,
            torrent_files_json: None,
            mirror_urls: Vec::new(),
            proxy_override: None,
            browser_mode: false,
        }
    }

    #[test]
    fn handles_same_day_overnight_wrap_and_weekday_filters() {
        let overnight = AppSettings {
            schedule_window_enabled: true,
            schedule_start_time: "22:00".to_owned(),
            schedule_stop_time: "06:00".to_owned(),
            schedule_active_days: vec![Weekday::Mon, Weekday::Tue],
            ..Default::default()
        };

        // Monday 2026-12-07 23:15 -> inside overnight window
        assert!(is_within_schedule_window(
            &overnight,
            local_dt(2026, 12, 7, 23, 15)
        ));
        // Tuesday 2026-12-08 04:30 -> inside overnight window
        assert!(is_within_schedule_window(
            &overnight,
            local_dt(2026, 12, 8, 4, 30)
        ));
        // Tuesday 2026-12-08 10:00 -> outside window
        assert!(!is_within_schedule_window(
            &overnight,
            local_dt(2026, 12, 8, 10, 0)
        ));
        // Wednesday 2026-12-09 02:00 -> inactive weekday
        assert!(!is_within_schedule_window(
            &overnight,
            local_dt(2026, 12, 9, 2, 0)
        ));
    }

    #[test]
    fn due_check_respects_specific_timestamp_even_across_sleep_jump() {
        let settings = AppSettings::default();
        let target = local_dt(2026, 12, 9, 14, 0);
        let item = scheduled_item(Some(target.timestamp_millis()));

        assert!(!is_scheduled_download_due(
            &item,
            &settings,
            local_dt(2026, 12, 9, 13, 59)
        ));
        // Simulated OS sleep jump 3 hours later -> immediately due via wall-clock comparison
        assert!(is_scheduled_download_due(
            &item,
            &settings,
            local_dt(2026, 12, 9, 17, 0)
        ));
    }
}
