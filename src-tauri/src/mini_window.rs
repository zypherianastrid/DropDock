use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use engine::{
    Category, DownloadItem, DownloadStatus, RequestHeaders, SegmentItem, infer_filename_from_url,
    resolve_routing_target, validate_http_url,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Position, Size, WebviewUrl,
    WebviewWindowBuilder,
};
use tracing::warn;

use crate::ipc::AppState;

pub const MINI_WINDOW_LABEL: &str = "mini";

fn mini_dimensions_for_mode(mode: MiniWindowMode) -> (f64, f64) {
    match mode {
        MiniWindowMode::Detected => (468.0, 408.0),
        MiniWindowMode::Progress => (468.0, 512.0),
        MiniWindowMode::Completed => (448.0, 272.0),
    }
}

/// Active view mode presented inside the secondary floating mini window (`#/mini`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MiniWindowMode {
    Detected,
    Progress,
    Completed,
}

/// Full state synchronized to the floating mini window across detection, active transfer, and completion.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MiniWindowState {
    pub mode: MiniWindowMode,
    pub detected: Option<DetectedDownloadPayload>,
    pub download_id: Option<String>,
    pub download: Option<DownloadItem>,
    #[serde(default)]
    pub segments: Vec<SegmentItem>,
}

/// Metadata payload shown inside the on-demand Download Detected mini window (`#/mini`).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DetectedDownloadPayload {
    pub url: String,
    pub filename: String,
    pub total_bytes: Option<u64>,
    pub resumable: bool,
    pub content_type: Option<String>,
    pub etag: Option<String>,
    pub header_sha256: Option<String>,
    pub category: Category,
    pub save_dir: String,
    pub matched_rule_id: Option<String>,
    pub matched_rule_name: Option<String>,
    pub probing: bool,
    pub source: String,
    pub detected_at: i64,
}

fn current_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn build_initial_payload(
    state: &AppState,
    url: String,
    filename_hint: Option<String>,
    mime_hint: Option<String>,
    size_hint: Option<u64>,
    source: String,
) -> Result<DetectedDownloadPayload, String> {
    let valid_url = validate_http_url(&url).map_err(|err| err.to_string())?;
    let inferred = infer_filename_from_url(&valid_url);
    let filename = filename_hint
        .as_deref()
        .and_then(|f| {
            std::path::Path::new(f)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or(inferred);
    let settings = state.db.get_settings().map_err(|err| err.to_string())?;
    let libs = state.db.list_libraries().map_err(|err| err.to_string())?;
    let lib_root = libs
        .into_iter()
        .find(|lib| lib.id == settings.active_library_id)
        .map(|lib| PathBuf::from(lib.root_dir))
        .unwrap_or_else(|| state.default_downloads_dir.clone());
    let rules = state.db.list_rules().unwrap_or_default();
    let decision = resolve_routing_target(
        &rules,
        &lib_root,
        &valid_url,
        &filename,
        size_hint,
        mime_hint.as_deref(),
    );

    Ok(DetectedDownloadPayload {
        url: valid_url,
        filename,
        total_bytes: size_hint,
        resumable: false,
        content_type: mime_hint,
        etag: None,
        header_sha256: None,
        category: decision.category,
        save_dir: decision.target_dir,
        matched_rule_id: decision.matched_rule_id,
        matched_rule_name: decision.matched_rule_name,
        probing: true,
        source,
        detected_at: current_epoch_ms(),
    })
}

fn position_center(app: &AppHandle, win: &tauri::WebviewWindow, width: f64, height: f64) {
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let work = monitor.work_area();
        let width_px = (width * scale).round() as i32;
        let height_px = (height * scale).round() as i32;
        let work_w = i32::try_from(work.size.width).unwrap_or(width_px);
        let work_h = i32::try_from(work.size.height).unwrap_or(height_px);
        let x = work.position.x + (work_w - width_px) / 2;
        let y = work.position.y + (work_h - height_px) / 2;
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    } else {
        let _ = win.center();
    }
}

fn ensure_and_show_mini_window(
    app: &AppHandle,
    title: &str,
    mode: MiniWindowMode,
    focus: bool,
) -> Result<(), String> {
    let (width, height) = mini_dimensions_for_mode(mode);
    if let Some(existing) = app.get_webview_window(MINI_WINDOW_LABEL) {
        let _ = existing.set_title(title);
        let _ = existing.set_size(Size::Logical(LogicalSize::new(width, height)));
        position_center(app, &existing, width, height);
        let _ = existing.unminimize();
        let _ = existing.show();
        if focus {
            let _ = existing.set_focus();
        }
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(
        app,
        MINI_WINDOW_LABEL,
        WebviewUrl::App("index.html#/mini".into()),
    )
    .title(title)
    .inner_size(width, height)
    .center()
    .decorations(false)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build()
    .map_err(|err| format!("failed to spawn mini window: {err}"))?;
    position_center(app, &win, width, height);
    let _ = win.show();
    if focus {
        let _ = win.set_focus();
    }
    Ok(())
}

fn publish_mini_state(app: &AppHandle, next: &MiniWindowState) {
    let state = app.state::<AppState>();
    if let Some(ref download_id) = next.download_id
        && let Ok(mut last_id) = state.last_mini_download_id.lock()
    {
        *last_id = Some(download_id.clone());
    }
    if let Ok(mut guard) = state.mini_state.lock() {
        *guard = Some(next.clone());
    }
    if app.get_webview_window(MINI_WINDOW_LABEL).is_some() {
        let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-state", next);
    }
}

/// Selects the best download to display when the mini window is reopened from the system tray.
pub fn resolve_tray_mini_target<'a>(
    downloads: &'a [DownloadItem],
    last_mini_download_id: Option<&str>,
) -> Option<&'a DownloadItem> {
    if let Some(last_id) = last_mini_download_id
        && let Some(item) = downloads
            .iter()
            .find(|d| d.id == last_id && d.status == DownloadStatus::Downloading)
    {
        return Some(item);
    }
    if let Some(active) = downloads
        .iter()
        .find(|d| d.status == DownloadStatus::Downloading)
    {
        return Some(active);
    }
    if let Some(last_id) = last_mini_download_id
        && let Some(item) = downloads.iter().find(|d| d.id == last_id)
    {
        return Some(item);
    }
    downloads.first()
}

/// Restores the mini window (or opens it with the active / most recent download) when double-clicking the tray icon.
pub fn restore_or_open_mini_window(app: &AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(MINI_WINDOW_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let state = app.state::<AppState>();
    if let Ok(pending) = state.pending_detected.lock()
        && let Some(detected) = pending.clone()
    {
        let next_state = MiniWindowState {
            mode: MiniWindowMode::Detected,
            detected: Some(detected.clone()),
            download_id: None,
            download: None,
            segments: Vec::new(),
        };
        drop(pending);
        ensure_and_show_mini_window(
            app,
            "DropDock — File Detected",
            MiniWindowMode::Detected,
            true,
        )?;
        publish_mini_state(app, &next_state);
        return Ok(());
    }

    let active_library_id = state
        .db
        .get_settings()
        .map(|s| s.active_library_id)
        .unwrap_or_else(|_| "default".to_owned());
    let downloads = state
        .db
        .list_downloads(Some(&active_library_id), None, None)
        .unwrap_or_default();
    let last_mini_id = state
        .last_mini_download_id
        .lock()
        .ok()
        .and_then(|g| g.clone());

    if let Some(target) = resolve_tray_mini_target(&downloads, last_mini_id.as_deref()) {
        if target.status == DownloadStatus::Completed {
            open_mini_window_for_completion(app, target.clone());
            return Ok(());
        }
        return open_mini_window_for_download(app, target.id.clone());
    }

    let empty_state = MiniWindowState {
        mode: MiniWindowMode::Progress,
        detected: None,
        download_id: None,
        download: None,
        segments: Vec::new(),
    };
    ensure_and_show_mini_window(app, "DropDock — Mini", MiniWindowMode::Progress, true)?;
    publish_mini_state(app, &empty_state);
    Ok(())
}

/// Opens or refreshes the mini window showing live download progress once a transfer begins.
pub fn open_mini_window_for_download(app: &AppHandle, download_id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let item = state.db.get_download(&download_id).ok().flatten();
    let segments = state.db.list_segments(&download_id).unwrap_or_default();
    let next_state = MiniWindowState {
        mode: MiniWindowMode::Progress,
        detected: None,
        download_id: Some(download_id),
        download: item,
        segments,
    };
    ensure_and_show_mini_window(
        app,
        "DropDock — Downloading",
        MiniWindowMode::Progress,
        false,
    )?;
    publish_mini_state(app, &next_state);
    Ok(())
}

/// Opens or refreshes the mini window showing the completion dialog once a download finishes.
pub fn open_mini_window_for_completion(app: &AppHandle, item: DownloadItem) {
    let state = app.state::<AppState>();
    let segments = state.db.list_segments(&item.id).unwrap_or_default();
    let next_state = MiniWindowState {
        mode: MiniWindowMode::Completed,
        detected: None,
        download_id: Some(item.id.clone()),
        download: Some(item),
        segments,
    };
    if let Err(err) = ensure_and_show_mini_window(
        app,
        "DropDock — Download Complete",
        MiniWindowMode::Completed,
        true,
    ) {
        warn!(error = %err, "Failed to open completion mini window");
        return;
    }
    publish_mini_state(app, &next_state);
}

/// Pushes an updated snapshot of the currently tracked download to the open mini window if in progress mode.
pub fn sync_mini_window_progress(app: &AppHandle, downloads: &[DownloadItem]) {
    if app.get_webview_window(MINI_WINDOW_LABEL).is_none() {
        return;
    }
    let state = app.state::<AppState>();
    let updated_state = {
        let Ok(mut guard) = state.mini_state.lock() else {
            return;
        };
        let Some(ref mut current) = *guard else {
            return;
        };
        if current.mode != MiniWindowMode::Progress {
            return;
        }
        let Some(ref target_id) = current.download_id else {
            return;
        };
        let Some(found) = downloads.iter().find(|d| &d.id == target_id) else {
            return;
        };
        current.download = Some(found.clone());
        current.segments = state.db.list_segments(target_id).unwrap_or_default();
        current.clone()
    };
    let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://mini-state", &updated_state);
}

/// Immediately opens (or refreshes) the on-demand secondary Mini Window (`#/mini`) centered
/// in the primary work area and asynchronously enriches it via HTTP probe.
pub fn open_mini_window_for_url(app: &AppHandle, url: String, source: &str) -> Result<(), String> {
    open_mini_window_for_url_with_hint(app, url, None, None, None, source)
}

/// Opens the detected mini window with optional browser-supplied filename, MIME, and byte size hints.
pub fn open_mini_window_for_url_with_hint(
    app: &AppHandle,
    url: String,
    filename_hint: Option<String>,
    mime_hint: Option<String>,
    size_hint: Option<u64>,
    source: &str,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let preferred_name = filename_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let initial = build_initial_payload(
        &state,
        url,
        preferred_name.clone(),
        mime_hint,
        size_hint,
        source.to_owned(),
    )?;
    let probe_url = initial.url.clone();
    let detected_at = initial.detected_at;

    {
        if let Ok(mut pending) = state.pending_detected.lock() {
            *pending = Some(initial.clone());
        }
    }

    ensure_and_show_mini_window(
        app,
        "DropDock — File Detected",
        MiniWindowMode::Detected,
        true,
    )?;
    let initial_mini = MiniWindowState {
        mode: MiniWindowMode::Detected,
        detected: Some(initial.clone()),
        download_id: None,
        download: None,
        segments: Vec::new(),
    };
    publish_mini_state(app, &initial_mini);
    if app.get_webview_window(MINI_WINDOW_LABEL).is_some() {
        let _ = app.emit_to(MINI_WINDOW_LABEL, "dropdock://detected-download", &initial);
    }

    // Asynchronously probe HTTP metadata so window appears < 500ms while metadata resolves live
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app_handle.state::<AppState>();
        let probe_res = state
            .manager
            .probe_url(&probe_url, RequestHeaders::default())
            .await;

        let mut updated = match probe_res {
            Ok(meta) => {
                let effective_filename = preferred_name
                    .as_deref()
                    .filter(|hint| {
                        meta.filename == "download.bin"
                            || meta.filename.eq_ignore_ascii_case("videoplayback")
                            || !hint.is_empty()
                    })
                    .map(str::to_owned)
                    .unwrap_or_else(|| meta.filename.clone());
                let effective_total = meta.total_bytes.or(initial.total_bytes);
                let effective_mime = meta
                    .content_type
                    .clone()
                    .or_else(|| initial.content_type.clone());
                let settings = state.db.get_settings().ok();
                let libs = state.db.list_libraries().unwrap_or_default();
                let lib_root = settings
                    .and_then(|s| libs.into_iter().find(|l| l.id == s.active_library_id))
                    .map(|l| PathBuf::from(l.root_dir))
                    .unwrap_or_else(|| state.default_downloads_dir.clone());
                let rules = state.db.list_rules().unwrap_or_default();
                let decision = resolve_routing_target(
                    &rules,
                    &lib_root,
                    &meta.final_url,
                    &effective_filename,
                    effective_total,
                    effective_mime.as_deref(),
                );
                DetectedDownloadPayload {
                    url: meta.final_url,
                    filename: effective_filename,
                    total_bytes: effective_total,
                    resumable: meta.resumable,
                    content_type: effective_mime,
                    etag: meta.etag,
                    header_sha256: meta.header_sha256,
                    category: decision.category,
                    save_dir: decision.target_dir,
                    matched_rule_id: decision.matched_rule_id,
                    matched_rule_name: decision.matched_rule_name,
                    probing: false,
                    source: initial.source.clone(),
                    detected_at,
                }
            }
            Err(err) => {
                warn!(error = %err, url = %probe_url, "Mini window background probe fell back to URL filename");
                let mut fallback = initial;
                fallback.probing = false;
                fallback
            }
        };

        // Preserve newer detection if user copied another URL before probe finished
        let mut should_emit = true;
        if let Ok(mut pending) = state.pending_detected.lock() {
            if pending
                .as_ref()
                .is_some_and(|cur| cur.detected_at > detected_at)
            {
                should_emit = false;
            } else {
                updated.detected_at = detected_at;
                *pending = Some(updated.clone());
            }
        }

        if should_emit && app_handle.get_webview_window(MINI_WINDOW_LABEL).is_some() {
            let next_mini = MiniWindowState {
                mode: MiniWindowMode::Detected,
                detected: Some(updated.clone()),
                download_id: None,
                download: None,
                segments: Vec::new(),
            };
            publish_mini_state(&app_handle, &next_mini);
            let _ = app_handle.emit_to(MINI_WINDOW_LABEL, "dropdock://detected-download", &updated);
        }
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::IntegrityStatus;

    fn sample_download(id: &str, status: DownloadStatus) -> DownloadItem {
        DownloadItem {
            id: id.to_owned(),
            library_id: "default".to_owned(),
            url: "https://example.com/archive.zip".to_owned(),
            final_url: None,
            filename: format!("{id}.zip"),
            save_path: format!("C:\\Downloads\\{id}.zip"),
            temp_path: None,
            category: Category::Compressed,
            status,
            total_bytes: Some(1024),
            downloaded_bytes: 512,
            speed_bytes_per_sec: 100,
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
            max_connections: 32,
            scheduled_for: None,
            completed_at: None,
            created_at: 0,
            updated_at: 0,
            source_kind: engine::TransferSourceKind::Http,
            torrent_info_hash: None,
            torrent_files_json: None,
        }
    }

    #[test]
    fn tray_mini_target_prefers_active_then_last_tracked_then_latest() {
        let downloads = vec![
            sample_download("dl-recent", DownloadStatus::Completed),
            sample_download("dl-active", DownloadStatus::Downloading),
            sample_download("dl-last", DownloadStatus::Paused),
        ];
        // Active downloading item wins over non-active last_id
        assert_eq!(
            resolve_tray_mini_target(&downloads, Some("dl-last")).map(|d| d.id.as_str()),
            Some("dl-active")
        );
        // When no download is active, the previously tracked mini download is restored
        let idle_downloads = vec![
            sample_download("dl-recent", DownloadStatus::Completed),
            sample_download("dl-last", DownloadStatus::Completed),
        ];
        assert_eq!(
            resolve_tray_mini_target(&idle_downloads, Some("dl-last")).map(|d| d.id.as_str()),
            Some("dl-last")
        );
        assert_eq!(
            resolve_tray_mini_target(&idle_downloads, None).map(|d| d.id.as_str()),
            Some("dl-recent")
        );
    }
}
