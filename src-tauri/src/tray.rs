use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use engine::{AppSettings, DownloadItem, DownloadStatus, EngineSnapshot};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tracing::warn;

use crate::ipc::AppState;

const TRAY_ID: &str = "dropdock-tray";
const MENU_OPEN: &str = "tray-open";
const MENU_OPEN_MINI: &str = "tray-open-mini";
const MENU_PAUSE_ALL: &str = "tray-pause-all";
const MENU_RESUME_ALL: &str = "tray-resume-all";
const MENU_UPDATES: &str = "tray-check-updates";
const MENU_EXIT: &str = "tray-exit";

static KNOWN_STATUSES: std::sync::LazyLock<Mutex<HashMap<String, DownloadStatus>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static STATUS_SEEDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TRAY_CLICK_SEQ: AtomicU64 = AtomicU64::new(0);

fn begin_single_click(seq: &AtomicU64) -> u64 {
    seq.fetch_add(1, Ordering::AcqRel) + 1
}

fn should_commit_single_click(seq: &AtomicU64, token: u64) -> bool {
    seq.load(Ordering::Acquire) == token
}

fn cancel_pending_single_click(seq: &AtomicU64) {
    seq.fetch_add(1, Ordering::AcqRel);
}

pub fn format_human_speed(bytes_per_sec: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let bps = bytes_per_sec as f64;
    if bytes_per_sec == 0 {
        "0 B/s".to_owned()
    } else if bps < KB {
        format!("{bytes_per_sec} B/s")
    } else if bps < MB {
        format!("{:.1} KB/s", bps / KB)
    } else {
        format!("{:.1} MB/s", bps / MB)
    }
}

pub fn format_tray_tooltip(show_speed: bool, active_count: u32, speed_bps: u64) -> String {
    if !show_speed {
        return "DropDock".to_owned();
    }
    if active_count == 0 {
        return "DropDock — Idle".to_owned();
    }
    format!(
        "DropDock — {} active · {}",
        active_count,
        format_human_speed(speed_bps)
    )
}

pub fn compute_taskbar_progress(snapshot: &EngineSnapshot) -> (ProgressBarStatus, Option<u64>) {
    let mut active_known_total: u64 = 0;
    let mut active_known_downloaded: u64 = 0;
    let mut any_active = false;
    let mut any_paused = false;

    for item in &snapshot.downloads {
        match item.status {
            DownloadStatus::Queued
            | DownloadStatus::Probing
            | DownloadStatus::Downloading
            | DownloadStatus::Finalizing
            | DownloadStatus::Verifying => {
                any_active = true;
                if let Some(total) = item.total_bytes
                    && total > 0
                {
                    active_known_total = active_known_total.saturating_add(total);
                    active_known_downloaded =
                        active_known_downloaded.saturating_add(item.downloaded_bytes.min(total));
                }
            }
            DownloadStatus::Paused => {
                any_paused = true;
            }
            DownloadStatus::Completed | DownloadStatus::Scheduled | DownloadStatus::Failed => {}
        }
    }

    if any_active {
        if let Some(pct) = active_known_downloaded
            .saturating_mul(100)
            .checked_div(active_known_total)
        {
            return (ProgressBarStatus::Normal, Some(pct.min(100)));
        }
        return (ProgressBarStatus::Indeterminate, None);
    }

    if any_paused {
        return (ProgressBarStatus::Paused, Some(0));
    }

    (ProgressBarStatus::None, None)
}

pub fn should_open_mini_from_tray_click(
    main_visible: bool,
    mini_present: bool,
    downloads: &[DownloadItem],
) -> bool {
    if main_visible {
        return false;
    }
    mini_present
        || downloads.iter().any(|d| {
            matches!(
                d.status,
                DownloadStatus::Queued
                    | DownloadStatus::Probing
                    | DownloadStatus::Downloading
                    | DownloadStatus::Finalizing
                    | DownloadStatus::Verifying
            )
        })
}

pub fn restore_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        crate::ipc::ensure_initial_maximize(&win);
        if !win.is_maximized().unwrap_or(false)
            && let Ok(sz) = win.inner_size()
            && (sz.width < 960 || sz.height < 600)
        {
            let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                1232.0, 760.0,
            )));
            let _ = win.center();
        }
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn init_system_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, MENU_OPEN, "Open DropDock", true, None::<&str>)?;
    let open_mini_item =
        MenuItem::with_id(app, MENU_OPEN_MINI, "Open Mini Window", true, None::<&str>)?;
    let pause_item = MenuItem::with_id(app, MENU_PAUSE_ALL, "Pause All", true, None::<&str>)?;
    let resume_item = MenuItem::with_id(app, MENU_RESUME_ALL, "Resume All", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let update_item =
        MenuItem::with_id(app, MENU_UPDATES, "Check for Updates", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let exit_item = MenuItem::with_id(app, MENU_EXIT, "Exit DropDock", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &open_item,
            &open_mini_item,
            &pause_item,
            &resume_item,
            &sep1,
            &update_item,
            &sep2,
            &exit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("DropDock — Idle")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let state = app.state::<AppState>();
            match event.id().as_ref() {
                MENU_OPEN => restore_main_window(app),
                MENU_OPEN_MINI => {
                    if let Err(err) = crate::mini_window::restore_or_open_mini_window(app) {
                        warn!(error = %err, "Failed to restore mini window from tray menu");
                    }
                }
                MENU_PAUSE_ALL => {
                    let mgr = state.manager.clone();
                    state.runtime_handle().spawn(async move {
                        let _ = mgr.pause_all().await;
                    });
                }
                MENU_RESUME_ALL => {
                    let mgr = state.manager.clone();
                    state.runtime_handle().spawn(async move {
                        let _ = mgr.resume_all().await;
                    });
                }
                MENU_UPDATES => {
                    restore_main_window(app);
                    let _ = app.emit_to("main", "dropdock://open-settings", "general");
                }
                MENU_EXIT => {
                    state.allow_exit.store(true, Ordering::SeqCst);
                    state.run_in_background.store(false, Ordering::SeqCst);
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                cancel_pending_single_click(&TRAY_CLICK_SEQ);
                if let Err(err) = crate::mini_window::restore_or_open_mini_window(tray.app_handle())
                {
                    warn!(error = %err, "Failed to restore mini window on tray double-click");
                }
            }
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                let token = begin_single_click(&TRAY_CLICK_SEQ);
                let app = tray.app_handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(320));
                    if should_commit_single_click(&TRAY_CLICK_SEQ, token) {
                        let app_for_main = app.clone();
                        let _ = app.run_on_main_thread(move || {
                            let main_visible = app_for_main
                                .get_webview_window("main")
                                .is_some_and(|w| {
                                    w.is_visible().unwrap_or(false)
                                        && !w.is_minimized().unwrap_or(false)
                                });
                            let mini_present = app_for_main
                                .get_webview_window(crate::mini_window::MINI_WINDOW_LABEL)
                                .is_some_and(|w| {
                                    crate::mini_window::is_mini_window_present(
                                        w.is_visible().unwrap_or(false),
                                        w.is_minimized().unwrap_or(false),
                                    )
                                });
                            let state = app_for_main.state::<AppState>();
                            let active_lib = state
                                .db
                                .get_settings()
                                .map(|s| s.active_library_id)
                                .unwrap_or_else(|_| "default".to_owned());
                            let downloads = state
                                .db
                                .list_downloads(Some(&active_lib), None, None)
                                .unwrap_or_default();
                            if should_open_mini_from_tray_click(
                                main_visible,
                                mini_present,
                                &downloads,
                            ) {
                                if let Err(err) =
                                    crate::mini_window::restore_or_open_mini_window(&app_for_main)
                                {
                                    warn!(error = %err, "Failed to open mini window from tray click");
                                }
                            } else {
                                restore_main_window(&app_for_main);
                            }
                        });
                    }
                });
            }
            _ => {}
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

/// Pre-seeds known download statuses on app startup so rapid completions immediately emit alerts and sound.
pub fn seed_known_statuses(snapshot: &EngineSnapshot) {
    if let Ok(mut guard) = KNOWN_STATUSES.lock() {
        for item in &snapshot.downloads {
            guard.insert(item.id.clone(), item.status);
        }
        STATUS_SEEDED.store(true, Ordering::SeqCst);
    }
}

/// Updates tray tooltip, taskbar progress bar, and triggers completion notifications/chimes cleanly.
pub fn sync_tray_and_notifications(
    app: &AppHandle,
    snapshot: &EngineSnapshot,
    settings: &AppSettings,
) {
    crate::mini_window::sync_mini_window_progress(app, &snapshot.downloads);

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let tooltip = format_tray_tooltip(
            settings.show_speed_in_tray,
            snapshot.active_count,
            snapshot.aggregate_speed_bytes_per_sec,
        );
        let _ = tray.set_tooltip(Some(tooltip));
    }

    let (status, progress) = compute_taskbar_progress(snapshot);
    for label in ["main", crate::mini_window::MINI_WINDOW_LABEL] {
        if let Some(win) = app.get_webview_window(label)
            && win.is_visible().unwrap_or(false)
        {
            let _ = win.set_progress_bar(ProgressBarState {
                status: Some(status),
                progress,
            });
        }
    }

    let mut newly_completed: Vec<engine::DownloadItem> = Vec::new();
    let mut newly_failed: Vec<(String, String)> = Vec::new();
    if let Ok(mut guard) = KNOWN_STATUSES.lock() {
        let was_seeded = STATUS_SEEDED.swap(true, Ordering::SeqCst);
        for item in &snapshot.downloads {
            let prev = guard.insert(item.id.clone(), item.status);
            if !was_seeded {
                continue;
            }
            if prev != Some(item.status) {
                if item.status == DownloadStatus::Completed {
                    newly_completed.push(item.clone());
                } else if item.status == DownloadStatus::Failed {
                    let msg = item
                        .error_message
                        .clone()
                        .unwrap_or_else(|| "Download failed".to_owned());
                    newly_failed.push((item.filename.clone(), msg));
                }
            }
        }
    }

    if !newly_completed.is_empty() {
        if settings.play_sound_on_complete {
            crate::sound::play_completion_chime();
        }
        if let Some(latest_completed) = newly_completed.last() {
            crate::mini_window::open_mini_window_for_completion(app, latest_completed.clone());
        }
        if settings.desktop_notifications {
            for item in newly_completed {
                if let Err(err) = app
                    .notification()
                    .builder()
                    .title("Download Complete")
                    .body(&item.filename)
                    .show()
                {
                    warn!(error = %err, "Failed to display completion notification");
                }
            }
        }
    }

    if settings.desktop_notifications {
        for (filename, reason) in newly_failed {
            if let Err(err) = app
                .notification()
                .builder()
                .title("Download Failed")
                .body(format!("{filename} — {reason}"))
                .show()
            {
                warn!(error = %err, "Failed to display failure notification");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{Category, DownloadItem, IntegrityStatus};

    fn make_item(
        id: &str,
        status: DownloadStatus,
        downloaded: u64,
        total: Option<u64>,
    ) -> DownloadItem {
        DownloadItem {
            id: id.to_owned(),
            library_id: "default".to_owned(),
            url: "https://example.com/file.bin".to_owned(),
            final_url: None,
            filename: "file.bin".to_owned(),
            save_path: "C:\\Downloads\\file.bin".to_owned(),
            temp_path: None,
            category: Category::Others,
            status,
            total_bytes: total,
            downloaded_bytes: downloaded,
            speed_bytes_per_sec: 1024,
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
            scheduled_for: None,
            completed_at: None,
            created_at: 0,
            updated_at: 0,
            source_kind: engine::TransferSourceKind::Http,
            torrent_info_hash: None,
            torrent_files_json: None,
            mirror_urls: Vec::new(),
            proxy_override: None,
            browser_mode: false,
        }
    }

    #[test]
    fn tray_tooltip_and_taskbar_progress_reflect_state() {
        assert_eq!(format_tray_tooltip(false, 2, 5_000_000), "DropDock");
        assert_eq!(format_tray_tooltip(true, 0, 0), "DropDock — Idle");
        assert_eq!(
            format_tray_tooltip(true, 2, 2 * 1024 * 1024),
            "DropDock — 2 active · 2.0 MB/s"
        );

        let snap = EngineSnapshot {
            libraries: Vec::new(),
            active_library_id: "default".to_owned(),
            downloads: vec![make_item("1", DownloadStatus::Downloading, 500, Some(1000))],
            aggregate_speed_bytes_per_sec: 1024,
            active_connections: 4,
            active_count: 1,
            adaptive_throttle_active: false,
            power_countdown: None,
            torrent_stats: Default::default(),
        };
        assert!(matches!(
            compute_taskbar_progress(&snap),
            (ProgressBarStatus::Normal, Some(50))
        ));

        let paused_snap = EngineSnapshot {
            downloads: vec![make_item("1", DownloadStatus::Paused, 500, Some(1000))],
            active_count: 0,
            ..snap
        };
        assert!(matches!(
            compute_taskbar_progress(&paused_snap),
            (ProgressBarStatus::Paused, Some(0))
        ));
    }

    #[test]
    fn double_click_cancels_pending_single_click_restore() {
        let seq = AtomicU64::new(0);
        let single_token = begin_single_click(&seq);
        assert!(should_commit_single_click(&seq, single_token));

        cancel_pending_single_click(&seq);
        assert!(
            !should_commit_single_click(&seq, single_token),
            "Double-click must cancel the debounced single-click main-window restore"
        );
    }

    #[test]
    fn tray_click_opens_mini_window_while_downloading_after_main_closed() {
        let active_dl = make_item("dl-active", DownloadStatus::Downloading, 100, Some(1000));
        let queued_dl = make_item("dl-queued", DownloadStatus::Queued, 0, Some(1000));
        let completed_dl = make_item("dl-done", DownloadStatus::Completed, 1000, Some(1000));

        // Main closed to tray + active transfer -> opens mini window
        assert!(should_open_mini_from_tray_click(
            false,
            false,
            std::slice::from_ref(&active_dl)
        ));
        assert!(should_open_mini_from_tray_click(false, false, &[queued_dl]));
        // Main closed to tray + no active transfer and mini hidden -> opens main window
        assert!(!should_open_mini_from_tray_click(false, false, &[completed_dl]));
        // Mini window already present (e.g. minimized) -> opens mini window
        assert!(should_open_mini_from_tray_click(false, true, &[]));
        // Main window already visible -> opens/focuses main window
        assert!(!should_open_mini_from_tray_click(true, false, &[active_dl]));
    }
}
