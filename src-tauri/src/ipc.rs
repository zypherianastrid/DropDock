use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use engine::{
    AppSettings, ArchiveVerifyReport, CacheStats, Category, ChecksumAlgorithm, ChecksumReport,
    CreateLibraryInput, DbHandle, DeviceRegistry, DiscoveredDevice, DownloadHistoryItem,
    DownloadItem, DownloadManager, DownloadStatus, EngineSnapshot, EnqueueDownloadInput,
    EnqueueTorrentInput, GoogleDriveResolved, GrabPageResult, HandoverRecord, HistoryExportFormat,
    GalleryProbeResult, GalleryToolsStatus, HuggingFaceModelPlan, HuggingFaceModelSummary, Library,
    MediaConvertFormat, MediaDownloadInput, MediaProbeResult, MediaToolResult, MediaToolsStatus,
    PairedDevice, PairingChallenge, PowerCountdownState, ProbeMetadata,
    ProbeTorrentInput, ProxyOverride, RemoteServerConfig, RemoteServerStatus, RequestHeaders,
    RoutingDecision, RoutingRule, RssFeedEntry, SegmentItem, TorrentFileEntry, TorrentRssFeed,
    DownloadPreviewInfo, default_lm_studio_models_dir,
    detect_gallery_dl as engine_detect_gallery_dl,
    detect_media_tools as engine_detect_media_tools,
    discover_localsend_devices as engine_discover_localsend_devices,
    list_huggingface_model_files as engine_list_huggingface_model_files,
    probe_image_gallery_url as engine_probe_image_gallery_url,
    probe_media_url as engine_probe_media_url,
    run_ffmpeg_convert as engine_run_ffmpeg_convert,
    run_ffmpeg_shrink as engine_run_ffmpeg_shrink,
    search_huggingface_models as engine_search_huggingface_models,
    TorrentLiveStats, TorrentProbeMetadata, UpdateLibraryInput, category_subfolder_name,
    clear_temp_cache, export_history_items, export_rules_json, extract_downloadable_urls,
    get_cache_stats, import_rules_json, is_torrent_source, remember_extension_rule,
    remember_path_rule, resolve_google_drive_url as engine_resolve_google_drive_url,
    resolve_routing_target, start_remote_server, discover_lan_devices as engine_discover_lan_devices,
    send_url_to_device_auto as engine_send_url_to_device,
    handover_file_to_device_auto as engine_handover_file_to_device,
};
use serde::Serialize;
use specta::Type;
use tauri::ipc::Channel;
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_specta::{Builder, collect_commands};

use crate::mini_window::{
    DetectedDownloadPayload, MiniWindowState, open_mini_window_for_download,
    open_mini_window_for_url,
};

/// Metadata returned to the frontend shell on startup.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppMetadata {
    pub name: String,
    pub version: String,
}

/// Real filesystem storage capacity for the active download directory.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub path: String,
    pub available_bytes: u64,
    pub total_bytes: u64,
}

/// Download item paired with its persisted segments and optional torrent telemetry for the detail view.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DownloadDetail {
    pub item: DownloadItem,
    pub segments: Vec<SegmentItem>,
    pub torrent_stats: Option<TorrentLiveStats>,
    pub torrent_files: Vec<TorrentFileEntry>,
}

/// Sensitive browser capture headers kept strictly in backend memory (never sent to WebView).
#[derive(Debug, Clone)]
pub struct PendingDetectedHeaders {
    pub url: String,
    pub resolved_url: Option<String>,
    pub cookies: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
}

pub use engine::same_host_or_subdomain;

impl PendingDetectedHeaders {
    pub fn matches_url(&self, candidate_url: &str) -> bool {
        self.url == candidate_url || self.resolved_url.as_deref() == Some(candidate_url)
    }

    pub fn should_forward_cookies(&self, target_url: &str) -> bool {
        if self.url == target_url || same_host_or_subdomain(&self.url, target_url) {
            return true;
        }
        self.referer.as_deref().is_some_and(|ref_url| {
            same_host_or_subdomain(ref_url, &self.url)
                && same_host_or_subdomain(ref_url, target_url)
        })
    }

    pub fn to_request_headers(&self, target_url: &str) -> RequestHeaders {
        let mut custom_headers = std::collections::HashMap::new();
        if self.should_forward_cookies(target_url)
            && let Some(cookie) = self
                .cookies
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            custom_headers.insert("Cookie".to_owned(), cookie.to_owned());
        }
        RequestHeaders {
            user_agent: self
                .user_agent
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            referrer: self
                .referer
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            basic_auth_username: None,
            basic_auth_password: None,
            custom_headers,
            browser_mode: false,
        }
    }
}

/// Shared backend state accessed by Tauri commands and lifecycle events.
pub struct AppState {
    pub db: DbHandle,
    pub manager: DownloadManager,
    _engine_runtime: tokio::runtime::Runtime,
    pub default_downloads_dir: PathBuf,
    pub run_in_background: AtomicBool,
    pub clipboard_monitoring: AtomicBool,
    pub allow_exit: AtomicBool,
    pub pending_detected: Mutex<Option<DetectedDownloadPayload>>,
    pub pending_detected_headers: Mutex<Option<PendingDetectedHeaders>>,
    pub mini_state: Mutex<Option<MiniWindowState>>,
    pub last_mini_download_id: Mutex<Option<String>>,
    pub pending_cli_urls: Mutex<Vec<String>>,
    pub last_update_status: Mutex<Option<crate::updater::UpdateCheckStatus>>,
    pub devices: Arc<DeviceRegistry>,
    pub remote_status: Mutex<Option<RemoteServerStatus>>,
    snapshot_channels: Mutex<Vec<Channel<EngineSnapshot>>>,
    last_snapshot_emit_ms: AtomicI64,
    app_handle: Mutex<Option<tauri::AppHandle>>,
}

impl AppState {
    pub fn new(
        db: DbHandle,
        manager: DownloadManager,
        engine_runtime: tokio::runtime::Runtime,
        default_downloads_dir: PathBuf,
        run_in_background: bool,
        clipboard_monitoring: bool,
    ) -> Self {
        Self {
            db,
            manager,
            _engine_runtime: engine_runtime,
            default_downloads_dir,
            run_in_background: AtomicBool::new(run_in_background),
            clipboard_monitoring: AtomicBool::new(clipboard_monitoring),
            allow_exit: AtomicBool::new(false),
            pending_detected: Mutex::new(None),
            pending_detected_headers: Mutex::new(None),
            mini_state: Mutex::new(None),
            last_mini_download_id: Mutex::new(None),
            pending_cli_urls: Mutex::new(Vec::new()),
            last_update_status: Mutex::new(None),
            devices: Arc::new(DeviceRegistry::new()),
            remote_status: Mutex::new(None),
            snapshot_channels: Mutex::new(Vec::new()),
            last_snapshot_emit_ms: AtomicI64::new(0),
            app_handle: Mutex::new(None),
        }
    }

    pub fn set_app_handle(&self, handle: tauri::AppHandle) {
        if let Ok(mut guard) = self.app_handle.lock() {
            *guard = Some(handle);
        }
    }

    pub fn build_enriched_snapshot(&self) -> Result<EngineSnapshot, String> {
        let mut snap = self.db.build_snapshot().map_err(|err| err.to_string())?;
        snap.adaptive_throttle_active = self.manager.is_adaptive_throttle_active();
        snap.power_countdown = self.manager.get_power_countdown();
        snap.torrent_stats = self.manager.torrent_stats_snapshot();
        snap.active_connections = compute_enriched_active_connections(&snap);
        Ok(snap)
    }

    pub fn runtime_handle(&self) -> tokio::runtime::Handle {
        self._engine_runtime.handle().clone()
    }

    pub fn publish_snapshot(&self) {
        self.publish_snapshot_internal(true);
    }

    pub fn publish_snapshot_throttled(&self) {
        self.publish_snapshot_internal(false);
    }

    fn publish_snapshot_internal(&self, force: bool) {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0);

        if !force {
            let prev = self.last_snapshot_emit_ms.load(Ordering::Relaxed);
            if now_ms.saturating_sub(prev) < 220 {
                return;
            }
        }
        self.last_snapshot_emit_ms.store(now_ms, Ordering::Relaxed);

        let Ok(snapshot) = self.build_enriched_snapshot() else {
            return;
        };
        if let Ok(mut channels) = self.snapshot_channels.lock() {
            channels.retain(|ch| ch.send(snapshot.clone()).is_ok());
        }
        let maybe_handle = self.app_handle.lock().ok().and_then(|g| g.clone());
        if let Some(handle) = maybe_handle
            && let Ok(settings) = self.db.get_settings()
        {
            crate::tray::sync_tray_and_notifications(&handle, &snapshot, &settings);
        }
    }
}

#[tauri::command]
pub fn resize_mini_window_height(app: tauri::AppHandle, height: f64) {
    crate::mini_window::resize_mini_window_to_content_height(&app, height);
}

#[tauri::command]
pub fn get_app_metadata() -> AppMetadata {
    let info = engine::engine_info();
    AppMetadata {
        name: "DropDock".to_owned(),
        version: info.version.to_owned(),
    }
}

#[tauri::command]
pub fn get_default_downloads_dir(state: tauri::State<'_, AppState>) -> String {
    state.default_downloads_dir.to_string_lossy().into_owned()
}

#[tauri::command]
pub fn get_storage_info(
    state: tauri::State<'_, AppState>,
    path: Option<String>,
) -> Result<StorageInfo, String> {
    let target = path
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.default_downloads_dir.clone());

    let stats = engine::storage_stats(&target).map_err(|err| err.to_string())?;
    Ok(StorageInfo {
        path: stats.path,
        available_bytes: stats.available_bytes,
        total_bytes: stats.total_bytes,
    })
}

#[tauri::command]
pub fn set_run_in_background(state: tauri::State<'_, AppState>, enabled: bool) {
    state.run_in_background.store(enabled, Ordering::Relaxed);
}

static SUPPRESS_INITIAL_SHOW: AtomicBool = AtomicBool::new(false);
static INITIAL_MAXIMIZE_PENDING: AtomicBool = AtomicBool::new(true);

/// Enables suppression of the first automatic React mount `show_main_window` when launched with `--minimized`.
pub fn suppress_initial_window_show() {
    SUPPRESS_INITIAL_SHOW.store(true, Ordering::SeqCst);
}

/// Maximizes the main window the first time it is presented to the user.
pub fn ensure_initial_maximize(window: &tauri::WebviewWindow) {
    if INITIAL_MAXIMIZE_PENDING.swap(false, Ordering::SeqCst) {
        let _ = window.maximize();
    }
}

#[tauri::command]
pub fn show_main_window(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Ok(());
    }
    if SUPPRESS_INITIAL_SHOW.swap(false, Ordering::SeqCst) {
        return Ok(());
    }
    ensure_initial_maximize(&window);
    window.show().map_err(|err| err.to_string())?;
    window.set_focus().map_err(|err| err.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn focus_main_window(app: tauri::AppHandle) {
    crate::tray::restore_main_window(&app);
}

#[tauri::command]
pub fn consume_pending_cli_urls(state: tauri::State<'_, AppState>) -> Vec<String> {
    if let Ok(mut pending) = state.pending_cli_urls.lock() {
        std::mem::take(&mut *pending)
    } else {
        Vec::new()
    }
}

#[tauri::command]
pub async fn pick_folder(
    app: tauri::AppHandle,
    initial_dir: Option<String>,
) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file();
    if let Some(dir) = initial_dir {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            let candidate = PathBuf::from(trimmed);
            if candidate.exists() {
                dialog = dialog.set_directory(candidate);
            }
        }
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    dialog.pick_folder(move |selected| {
        let _ = tx.send(selected.map(|path| path.to_string()));
    });
    rx.await.map_err(|err| err.to_string())
}

#[tauri::command]
pub fn parse_urls_batch(raw_text: String) -> Vec<String> {
    extract_downloadable_urls(&raw_text)
}

#[tauri::command]
pub fn save_extension_rule(
    state: tauri::State<'_, AppState>,
    filename: String,
    category: Category,
    target_dir: String,
) -> Result<Option<RoutingRule>, String> {
    remember_extension_rule(&state.db, &filename, category, &target_dir)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_pending_detected_download(
    state: tauri::State<'_, AppState>,
) -> Option<DetectedDownloadPayload> {
    state
        .pending_detected
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

#[tauri::command]
pub fn get_mini_window_state(state: tauri::State<'_, AppState>) -> Option<MiniWindowState> {
    let mut mini = state
        .mini_state
        .lock()
        .ok()
        .and_then(|guard| guard.clone())?;
    if let Some(ref dl_id) = mini.download_id {
        if let Ok(Some(fresh_dl)) = state.db.get_download(dl_id) {
            mini.download = Some(fresh_dl);
        }
        mini.segments = state.db.list_segments(dl_id).unwrap_or_default();
    }
    Some(mini)
}

#[tauri::command]
pub fn open_detected_mini_window(app: tauri::AppHandle, url: String) -> Result<(), String> {
    open_mini_window_for_url(&app, url, "manual")
}

#[tauri::command]
pub fn open_download_in_main(app: tauri::AppHandle, id: Option<String>) -> Result<(), String> {
    crate::tray::restore_main_window(&app);
    if let Some(download_id) = id {
        let _ = app.emit_to("main", "dropdock://open-download", download_id);
    }
    crate::mini_window::hide_mini_window_smooth(&app)
}

#[tauri::command]
pub fn dismiss_mini_window(
    app: tauri::AppHandle,
    _window: tauri::WebviewWindow,
) -> Result<(), String> {
    crate::mini_window::hide_mini_window_smooth(&app)
}

#[tauri::command]
pub fn minimize_mini_window(
    _app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    let _ = window.minimize();
    Ok(())
}

#[tauri::command]
pub async fn accept_detected_download(
    app: tauri::AppHandle,
    _window: tauri::WebviewWindow,
    input: EnqueueDownloadInput,
    remember_extension: bool,
) -> Result<DownloadItem, String> {
    let state = app.state::<AppState>();
    let should_open_progress = !input.start_paused
        && !input.schedule_for_next_window.unwrap_or(false)
        && input.scheduled_for.is_none();

    if remember_extension {
        let filename_hint = input
            .filename_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| engine::infer_filename_from_url(&input.url));
        let target_category = input.category.unwrap_or(Category::Others);
        let _ = remember_path_rule(
            &state.db,
            &input.url,
            &filename_hint,
            target_category,
            &input.save_dir,
        );
    }

    let captured_headers = state
        .pending_detected_headers
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    let mut input = input;
    let mut custom_headers = std::collections::HashMap::new();
    if let Some(hdrs) = captured_headers
        && hdrs.matches_url(&input.url)
    {
        if input.referrer.as_deref().map(str::trim).unwrap_or("").is_empty() {
            input.referrer = hdrs.referer.clone().filter(|s| !s.trim().is_empty());
        }
        if input.user_agent.as_deref().map(str::trim).unwrap_or("").is_empty() {
            input.user_agent = hdrs.user_agent.clone().filter(|s| !s.trim().is_empty());
        }
        if hdrs.should_forward_cookies(&input.url)
            && let Some(cookie) = hdrs.cookies.filter(|s| !s.trim().is_empty())
        {
            custom_headers.insert("Cookie".to_owned(), cookie);
        }
    }

    let detected_source = state
        .pending_detected
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|p| p.source.clone()));

    let is_mp3 = input
        .media_quality
        .as_deref()
        .is_some_and(|q| q.eq_ignore_ascii_case("mp3"));
    let item = if engine::is_video_page_url(&input.url, detected_source.as_deref()) {
        let title_hint = input
            .filename_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| engine::normalize_video_filename_hint(Some(s)));
        state
            .manager
            .start_media_download(MediaDownloadInput {
                library_id: input.library_id.clone(),
                url: input.url.clone(),
                save_dir: input.save_dir.clone(),
                title_override: title_hint,
                format_id: if is_mp3 {
                    None
                } else {
                    input.media_quality.clone().or_else(|| Some("best".to_owned()))
                },
                selected_indices: None,
                download_subtitles: false,
                subtitle_langs: None,
                embed_subtitles: false,
                audio_only: is_mp3,
                audio_format: if is_mp3 {
                    engine::MediaAudioFormat::Mp3
                } else {
                    engine::MediaAudioFormat::Original
                },
                cookies_from_browser: None,
                cookies_header: custom_headers.get("Cookie").cloned(),
                start_paused: input.start_paused,
                sponsorblock_remove: None,
                sponsorblock_mark: None,
                embed_chapters: None,
            })
            .await
            .map_err(|err| err.to_string())?
    } else {
        state
            .manager
            .start_download_with_headers(input, custom_headers)
            .await
            .map_err(|err| err.to_string())?
    };
    state.publish_snapshot();
    if let Ok(mut pending) = state.pending_detected.lock() {
        *pending = None;
    }
    let _ = app.emit("dropdock://download-added", &item.id);
    if should_open_progress {
        let _ = open_mini_window_for_download(&app, item.id.clone());
    } else {
        let _ = crate::mini_window::hide_mini_window_smooth(&app);
    }
    Ok(item)
}

#[tauri::command]
pub fn subscribe_engine_snapshot(
    state: tauri::State<'_, AppState>,
    on_snapshot: Channel<EngineSnapshot>,
) -> Result<EngineSnapshot, String> {
    let snapshot = state.build_enriched_snapshot()?;
    let _ = on_snapshot.send(snapshot.clone());
    if let Ok(mut channels) = state.snapshot_channels.lock() {
        channels.push(on_snapshot);
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn get_snapshot(state: tauri::State<'_, AppState>) -> Result<EngineSnapshot, String> {
    state.build_enriched_snapshot()
}

#[tauri::command]
pub fn list_libraries(state: tauri::State<'_, AppState>) -> Result<Vec<Library>, String> {
    state.db.list_libraries().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn create_library(
    state: tauri::State<'_, AppState>,
    input: CreateLibraryInput,
) -> Result<Library, String> {
    let created = state
        .db
        .create_library(input)
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(created)
}

#[tauri::command]
pub fn update_library(
    state: tauri::State<'_, AppState>,
    input: UpdateLibraryInput,
) -> Result<Library, String> {
    let updated = state
        .db
        .update_library(input)
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(updated)
}

#[tauri::command]
pub fn delete_library(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .db
        .delete_library(&id)
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub fn set_active_library(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<AppSettings, String> {
    let settings = state
        .db
        .set_active_library(&id)
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(settings)
}

#[tauri::command]
pub fn get_settings(state: tauri::State<'_, AppState>) -> Result<AppSettings, String> {
    state.db.get_settings().map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn update_settings(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let saved = state
        .db
        .update_settings(settings)
        .map_err(|err| err.to_string())?;
    state
        .run_in_background
        .store(saved.run_in_background, Ordering::Relaxed);
    state
        .clipboard_monitoring
        .store(saved.clipboard_monitoring, Ordering::Relaxed);
    crate::updater::sync_autostart_preference(&app, saved.start_at_login);
    sync_software_rendering_flag(saved.software_rendering);
    state.manager.apply_live_settings(&saved).await;
    state.publish_snapshot();
    Ok(saved)
}

#[tauri::command]
pub fn export_settings(state: tauri::State<'_, AppState>) -> Result<String, String> {
    state.db.export_settings().map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn import_settings(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    raw_json: String,
) -> Result<AppSettings, String> {
    let imported = state
        .db
        .import_settings(&raw_json)
        .map_err(|err| err.to_string())?;
    state
        .run_in_background
        .store(imported.run_in_background, Ordering::Relaxed);
    state
        .clipboard_monitoring
        .store(imported.clipboard_monitoring, Ordering::Relaxed);
    crate::updater::sync_autostart_preference(&app, imported.start_at_login);
    state.manager.apply_live_settings(&imported).await;
    state.publish_snapshot();
    Ok(imported)
}

#[tauri::command]
pub async fn reset_settings(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<AppSettings, String> {
    let reset = state.db.reset_settings().map_err(|err| err.to_string())?;
    state
        .run_in_background
        .store(reset.run_in_background, Ordering::Relaxed);
    state
        .clipboard_monitoring
        .store(reset.clipboard_monitoring, Ordering::Relaxed);
    crate::updater::sync_autostart_preference(&app, reset.start_at_login);
    state.manager.apply_live_settings(&reset).await;
    state.publish_snapshot();
    Ok(reset)
}

#[tauri::command]
pub async fn probe_download_url(
    state: tauri::State<'_, AppState>,
    url: String,
    headers: Option<RequestHeaders>,
) -> Result<ProbeMetadata, String> {
    state
        .manager
        .probe_url(&url, headers.unwrap_or_default())
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn grab_page_links(
    state: tauri::State<'_, AppState>,
    url: String,
    depth: u8,
    max_pages: Option<u8>,
) -> Result<GrabPageResult, String> {
    state
        .manager
        .grab_page_links(&url, depth, max_pages)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn resolve_google_drive_url(url: String) -> Option<GoogleDriveResolved> {
    engine_resolve_google_drive_url(&url)
}

#[tauri::command]
pub async fn pick_torrent_file(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .add_filter("BitTorrent Files", &["torrent"])
        .blocking_pick_file();
    Ok(picked.map(|p| p.to_string()))
}

#[tauri::command]
pub async fn probe_torrent(
    state: tauri::State<'_, AppState>,
    input: ProbeTorrentInput,
) -> Result<TorrentProbeMetadata, String> {
    state
        .manager
        .probe_torrent(input)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn is_torrent_source_url(source: String) -> bool {
    is_torrent_source(&source)
}

#[tauri::command]
pub async fn start_torrent(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    input: EnqueueTorrentInput,
) -> Result<DownloadItem, String> {
    let should_open_progress = !input.start_paused;
    let item = state
        .manager
        .start_torrent(input)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    if should_open_progress {
        let _ = open_mini_window_for_download(&app, item.id.clone());
    }
    Ok(item)
}

#[tauri::command]
pub async fn update_torrent_files(
    state: tauri::State<'_, AppState>,
    id: String,
    selected_indices: Vec<u32>,
) -> Result<Vec<TorrentFileEntry>, String> {
    let files = state
        .manager
        .update_torrent_files(&id, selected_indices)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(files)
}

#[tauri::command]
pub async fn start_download(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    input: EnqueueDownloadInput,
) -> Result<DownloadItem, String> {
    let should_open_progress = !input.start_paused
        && !input.schedule_for_next_window.unwrap_or(false)
        && input.scheduled_for.is_none();
    let is_mp3 = input
        .media_quality
        .as_deref()
        .is_some_and(|q| q.eq_ignore_ascii_case("mp3"));
    let item = if engine::is_video_page_url(&input.url, None) {
        let title_hint = input
            .filename_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| engine::normalize_video_filename_hint(Some(s)));
        state
            .manager
            .start_media_download(MediaDownloadInput {
                library_id: input.library_id.clone(),
                url: input.url.clone(),
                save_dir: input.save_dir.clone(),
                title_override: title_hint,
                format_id: if is_mp3 {
                    None
                } else {
                    input.media_quality.clone().or_else(|| Some("best".to_owned()))
                },
                selected_indices: None,
                download_subtitles: false,
                subtitle_langs: None,
                embed_subtitles: false,
                audio_only: is_mp3,
                audio_format: if is_mp3 {
                    engine::MediaAudioFormat::Mp3
                } else {
                    engine::MediaAudioFormat::Original
                },
                cookies_from_browser: None,
                cookies_header: None,
                start_paused: input.start_paused,
                sponsorblock_remove: None,
                sponsorblock_mark: None,
                embed_chapters: None,
            })
            .await
            .map_err(|err| err.to_string())?
    } else {
        state
            .manager
            .start_download(input)
            .await
            .map_err(|err| err.to_string())?
    };
    state.publish_snapshot();
    if should_open_progress {
        let _ = open_mini_window_for_download(&app, item.id.clone());
    }
    Ok(item)
}

#[tauri::command]
pub async fn pause_download(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .manager
        .pause_download(&id)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn resume_download(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .manager
        .resume_download(&id)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn schedule_download(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    scheduled_for: Option<i64>,
) -> Result<DownloadItem, String> {
    let updated = state
        .manager
        .schedule_download(&id, scheduled_for)
        .await
        .map_err(|err| err.to_string())?;
    crate::mini_window::update_tracked_download_if_open(&app, &updated);
    state.publish_snapshot();
    Ok(updated)
}

#[tauri::command]
pub async fn cancel_download(
    state: tauri::State<'_, AppState>,
    id: String,
    delete_files: bool,
) -> Result<(), String> {
    state
        .manager
        .cancel_download(&id, delete_files)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn pause_all_downloads(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state
        .manager
        .pause_all()
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn resume_all_downloads(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state
        .manager
        .resume_all()
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn start_queue_now(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state
        .manager
        .start_queue_now()
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn reorder_queue(
    state: tauri::State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> Result<(), String> {
    state
        .manager
        .reorder_queue(ordered_ids)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn set_download_priority(
    state: tauri::State<'_, AppState>,
    id: String,
    priority: i32,
) -> Result<(), String> {
    state
        .manager
        .set_download_priority(&id, priority)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub fn set_download_speed_limit(
    state: tauri::State<'_, AppState>,
    id: String,
    limit_kbps: Option<u64>,
) {
    state.manager.set_download_speed_limit(&id, limit_kbps);
}

#[tauri::command]
pub async fn verify_download_checksum(
    state: tauri::State<'_, AppState>,
    id: String,
    algorithm: ChecksumAlgorithm,
    expected: Option<String>,
) -> Result<ChecksumReport, String> {
    let report = state
        .manager
        .verify_download_checksum(&id, algorithm, expected)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(report)
}

#[tauri::command]
pub async fn verify_download_archive(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<ArchiveVerifyReport, String> {
    let report = state
        .manager
        .verify_download_archive(&id)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(report)
}

#[tauri::command]
pub fn resolve_routing_preview(
    state: tauri::State<'_, AppState>,
    library_id: String,
    url: String,
    filename: String,
    total_bytes: Option<u64>,
    mime_type: Option<String>,
) -> Result<RoutingDecision, String> {
    let libs = state.db.list_libraries().map_err(|err| err.to_string())?;
    let lib_root = libs
        .into_iter()
        .find(|l| l.id == library_id)
        .map(|l| PathBuf::from(l.root_dir))
        .unwrap_or_else(|| state.default_downloads_dir.clone());
    let rules = state.db.list_rules().map_err(|err| err.to_string())?;
    Ok(resolve_routing_target(
        &rules,
        Path::new(&lib_root),
        &url,
        &filename,
        total_bytes,
        mime_type.as_deref(),
    ))
}

#[tauri::command]
pub fn export_rules(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let rules = state.db.list_rules().map_err(|err| err.to_string())?;
    export_rules_json(&rules).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn import_rules(
    state: tauri::State<'_, AppState>,
    raw_json: String,
) -> Result<Vec<RoutingRule>, String> {
    let parsed = import_rules_json(&raw_json).map_err(|err| err.to_string())?;
    state
        .db
        .replace_rules(parsed)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_power_countdown(state: tauri::State<'_, AppState>) -> Option<PowerCountdownState> {
    state.manager.get_power_countdown()
}

#[tauri::command]
pub fn cancel_power_countdown(state: tauri::State<'_, AppState>) -> bool {
    state.manager.cancel_power_countdown()
}

#[tauri::command]
pub fn list_downloads(
    state: tauri::State<'_, AppState>,
    library_id: Option<String>,
    status: Option<DownloadStatus>,
    category: Option<Category>,
) -> Result<Vec<DownloadItem>, String> {
    state
        .db
        .list_downloads(library_id.as_deref(), status, category)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_download_detail(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Option<DownloadDetail>, String> {
    let item = state.db.get_download(&id).map_err(|err| err.to_string())?;
    match item {
        Some(download) => {
            let segments = state.db.list_segments(&id).map_err(|err| err.to_string())?;
            let torrent_stats = state.manager.torrent_stats_snapshot().remove(&id);
            let torrent_files: Vec<TorrentFileEntry> = torrent_stats
                .as_ref()
                .map(|s| s.files.clone())
                .filter(|f| !f.is_empty())
                .or_else(|| {
                    download
                        .torrent_files_json
                        .as_deref()
                        .and_then(|raw| serde_json::from_str::<Vec<TorrentFileEntry>>(raw).ok())
                })
                .unwrap_or_default();
            Ok(Some(DownloadDetail {
                item: download,
                segments,
                torrent_stats,
                torrent_files,
            }))
        }
        None => Ok(None),
    }
}

#[tauri::command]
pub fn list_history(
    state: tauri::State<'_, AppState>,
    library_id: Option<String>,
) -> Result<Vec<DownloadHistoryItem>, String> {
    state
        .db
        .list_history(library_id.as_deref())
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn export_history_report(
    state: tauri::State<'_, AppState>,
    library_id: Option<String>,
    format: HistoryExportFormat,
) -> Result<String, String> {
    let items = state
        .db
        .list_history(library_id.as_deref())
        .map_err(|err| err.to_string())?;
    export_history_items(&items, format).map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn save_text_export_file(
    app: tauri::AppHandle,
    default_filename: String,
    content: String,
    extension: String,
) -> Result<Option<String>, String> {
    let clean_ext = extension.trim().trim_start_matches('.').to_owned();
    let label = match clean_ext.as_str() {
        "csv" => "CSV Spreadsheet",
        "json" => "JSON Document",
        _ => "Export File",
    };
    let mut dialog = app.dialog().file().set_file_name(&default_filename);
    if !clean_ext.is_empty() {
        dialog = dialog.add_filter(label, &[clean_ext.as_str()]);
    }
    let Some(picked) = dialog.blocking_save_file() else {
        return Ok(None);
    };
    let path_buf = picked
        .into_path()
        .map_err(|err| format!("invalid export destination path: {err}"))?;
    std::fs::write(&path_buf, content.as_bytes())
        .map_err(|err| format!("failed saving export file: {err}"))?;
    Ok(Some(path_buf.to_string_lossy().into_owned()))
}

#[tauri::command]
pub fn clear_history(
    state: tauri::State<'_, AppState>,
    library_id: Option<String>,
) -> Result<(), String> {
    state
        .db
        .clear_history(library_id.as_deref())
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn remove_downloads(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
    delete_files: bool,
    move_to_recycle_bin: bool,
) -> Result<u32, String> {
    let removed = state
        .manager
        .remove_downloads(ids, delete_files, move_to_recycle_bin)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(removed)
}

#[tauri::command]
pub async fn pause_downloads(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    state
        .manager
        .bulk_pause_downloads(ids)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn resume_downloads(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    state
        .manager
        .bulk_resume_downloads(ids)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub async fn clear_paused_downloads(
    state: tauri::State<'_, AppState>,
    library_id: Option<String>,
) -> Result<u32, String> {
    let removed = state
        .manager
        .clear_paused_downloads(library_id.as_deref())
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(removed)
}

#[tauri::command]
pub async fn clear_completed_downloads(
    state: tauri::State<'_, AppState>,
    library_id: Option<String>,
) -> Result<u32, String> {
    let removed = state
        .manager
        .clear_completed_downloads(library_id.as_deref())
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(removed)
}

#[tauri::command]
pub async fn redownload_item(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DownloadItem, String> {
    let item = state
        .manager
        .redownload_item(&id)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(item)
}

#[tauri::command]
pub async fn refresh_download_url(
    state: tauri::State<'_, AppState>,
    id: String,
    new_url: String,
    resume_now: bool,
) -> Result<DownloadItem, String> {
    let item = state
        .manager
        .refresh_download_url(&id, new_url, resume_now)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(item)
}

#[tauri::command]
pub async fn update_download_proxy(
    state: tauri::State<'_, AppState>,
    id: String,
    proxy_override: Option<ProxyOverride>,
) -> Result<DownloadItem, String> {
    let item = state
        .manager
        .update_download_proxy(&id, proxy_override)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(item)
}

#[tauri::command]
pub async fn update_download_mirrors(
    state: tauri::State<'_, AppState>,
    id: String,
    mirror_urls: Vec<String>,
) -> Result<DownloadItem, String> {
    let item = state
        .manager
        .update_download_mirrors(&id, mirror_urls)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(item)
}

#[tauri::command]
pub async fn update_download_browser_mode(
    state: tauri::State<'_, AppState>,
    id: String,
    browser_mode: bool,
) -> Result<DownloadItem, String> {
    let item = state
        .manager
        .update_download_browser_mode(&id, browser_mode)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(item)
}

#[tauri::command]
pub fn detect_gallery_dl() -> GalleryToolsStatus {
    engine_detect_gallery_dl()
}

#[tauri::command]
pub async fn probe_image_gallery_url(
    url: String,
    use_gallery_dl: bool,
    cookies_from_browser: Option<String>,
) -> Result<GalleryProbeResult, String> {
    engine_probe_image_gallery_url(&url, use_gallery_dl, cookies_from_browser.as_deref())
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn detect_media_tools() -> MediaToolsStatus {
    engine_detect_media_tools()
}

#[tauri::command]
pub async fn probe_media_url(
    url: String,
    cookies_from_browser: Option<String>,
) -> Result<MediaProbeResult, String> {
    engine_probe_media_url(&url, cookies_from_browser.as_deref())
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn start_media_download(
    state: tauri::State<'_, AppState>,
    input: MediaDownloadInput,
) -> Result<DownloadItem, String> {
    let item = state
        .manager
        .start_media_download(input)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(item)
}

#[tauri::command]
pub fn get_download_preview_info(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DownloadPreviewInfo, String> {
    state
        .manager
        .get_download_preview_info(&id)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn preview_rss_feed(
    state: tauri::State<'_, AppState>,
    feed: TorrentRssFeed,
) -> Result<Vec<RssFeedEntry>, String> {
    state
        .manager
        .preview_rss_feed(feed)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn sync_rss_feeds(state: tauri::State<'_, AppState>) -> Result<u32, String> {
    state
        .manager
        .sync_rss_feeds()
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn start_torrent_via_debrid(
    state: tauri::State<'_, AppState>,
    library_id: String,
    magnet_url: String,
    save_dir: String,
) -> Result<Vec<DownloadItem>, String> {
    let items = state
        .manager
        .start_torrent_via_debrid(library_id, magnet_url, save_dir)
        .await
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(items)
}

#[tauri::command]
pub async fn update_download_destination(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
    category: Category,
    save_dir: String,
) -> Result<DownloadItem, String> {
    let updated = state
        .manager
        .update_download_destination(&id, category, &save_dir)
        .await
        .map_err(|err| err.to_string())?;
    crate::mini_window::update_tracked_download_if_open(&app, &updated);
    state.publish_snapshot();
    Ok(updated)
}

#[tauri::command]
pub fn open_download_file(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    let item = state
        .db
        .get_download(&id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| format!("Download '{id}' not found"))?;
    if item.status != DownloadStatus::Completed {
        return Err("Only completed downloads can be opened".to_owned());
    }
    let path = Path::new(&item.save_path);
    if !path.exists() {
        return Err(format!("File no longer exists at {}", path.display()));
    }
    spawn_explorer_open(path)
}

#[tauri::command]
pub fn open_download_folder(
    state: tauri::State<'_, AppState>,
    id: Option<String>,
    category: Option<Category>,
    library_id: Option<String>,
) -> Result<(), String> {
    let mut item_category = None;
    let mut item_library_id = None;

    if let Some(download_id) = id {
        let item = state
            .db
            .get_download(&download_id)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| format!("Download '{download_id}' not found"))?;
        item_category = Some(item.category);
        item_library_id = Some(item.library_id.clone());

        let save_path = normalize_explorer_path(Path::new(&item.save_path));
        if save_path.exists() {
            return spawn_explorer_select(&save_path);
        }
        if let Some(parent) = save_path.parent()
            && parent.exists()
        {
            return spawn_explorer_open(parent);
        }
    }

    let settings = state.db.get_settings().map_err(|err| err.to_string())?;
    let target_lib_id = library_id
        .or(item_library_id)
        .unwrap_or(settings.active_library_id);
    let libs = state.db.list_libraries().map_err(|err| err.to_string())?;
    let lib_root = libs
        .into_iter()
        .find(|lib| lib.id == target_lib_id)
        .map(|lib| PathBuf::from(lib.root_dir))
        .unwrap_or_else(|| state.default_downloads_dir.clone());

    let effective_category = category.or(item_category);
    let candidate = match effective_category {
        Some(cat) => lib_root.join(category_subfolder_name(cat)),
        None => lib_root.clone(),
    };

    if candidate.exists() {
        spawn_explorer_open(&candidate)
    } else if lib_root.exists() {
        spawn_explorer_open(&lib_root)
    } else {
        Err(format!(
            "Folder does not exist yet: {}",
            candidate.display()
        ))
    }
}

fn normalize_explorer_path(target: &Path) -> PathBuf {
    let raw = target.to_string_lossy();
    #[cfg(windows)]
    {
        let without_prefix = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_owned()
        } else {
            raw.into_owned()
        };
        PathBuf::from(without_prefix.replace('/', r"\"))
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(raw.as_ref())
    }
}

fn format_explorer_select_raw_arg(file_path: &Path) -> String {
    let normalized = normalize_explorer_path(file_path);
    let sanitized = normalized.to_string_lossy().replace('"', "");
    format!("/select,\"{sanitized}\"")
}

fn spawn_explorer_open(target: &Path) -> Result<(), String> {
    let clean = normalize_explorer_path(target);
    std::process::Command::new("explorer.exe")
        .arg(&clean)
        .spawn()
        .map_err(|err| format!("Failed to open '{}': {err}", clean.display()))?;
    Ok(())
}

fn spawn_explorer_select(file_path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Pass `/select,"C:\path\with & spaces\file"` via raw_arg so Windows Explorer parses
        // `/select,` unquoted while preserving spaces and `&` inside the quoted path.
        let raw_arg = format_explorer_select_raw_arg(file_path);
        std::process::Command::new("explorer.exe")
            .raw_arg(raw_arg)
            .spawn()
            .map_err(|err| format!("Failed to reveal '{}': {err}", file_path.display()))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let arg = format_explorer_select_raw_arg(file_path);
        std::process::Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .map_err(|err| format!("Failed to reveal '{}': {err}", file_path.display()))?;
        Ok(())
    }
}

#[tauri::command]
pub fn list_rules(state: tauri::State<'_, AppState>) -> Result<Vec<RoutingRule>, String> {
    state.db.list_rules().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn upsert_rule(
    state: tauri::State<'_, AppState>,
    rule: RoutingRule,
) -> Result<RoutingRule, String> {
    state.db.upsert_rule(rule).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn delete_rule(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_rule(&id).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn reorder_rules(
    state: tauri::State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> Result<Vec<RoutingRule>, String> {
    state
        .db
        .reorder_rules(ordered_ids)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn restore_builtin_rules(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<RoutingRule>, String> {
    state
        .db
        .restore_builtin_rules()
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_temp_cache_stats(state: tauri::State<'_, AppState>) -> Result<CacheStats, String> {
    let settings = state.db.get_settings().map_err(|err| err.to_string())?;
    let protected: Vec<String> = state
        .db
        .list_downloads(None, None, None)
        .map_err(|err| err.to_string())?
        .into_iter()
        .filter(|d| d.status != DownloadStatus::Completed)
        .filter_map(|d| d.temp_path)
        .collect();
    get_cache_stats(Path::new(&settings.temp_cache_path), &protected).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn purge_temp_cache(state: tauri::State<'_, AppState>) -> Result<CacheStats, String> {
    let settings = state.db.get_settings().map_err(|err| err.to_string())?;
    let protected: Vec<String> = state
        .db
        .list_downloads(None, None, None)
        .map_err(|err| err.to_string())?
        .into_iter()
        .filter(|d| d.status != DownloadStatus::Completed)
        .filter_map(|d| d.temp_path)
        .collect();
    clear_temp_cache(Path::new(&settings.temp_cache_path), &protected)
        .map_err(|err| err.to_string())
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct McpCliInfo {
    pub cli_path: String,
    pub cli_installed: bool,
    pub db_path: String,
    pub version: String,
}

#[tauri::command]
pub fn get_mcp_cli_info(app: tauri::AppHandle) -> McpCliInfo {
    let data_root = crate::app_data_root();
    let db_path = data_root.join("dropdock.db");
    let exe_name = if cfg!(windows) {
        "dropdock-cli.exe"
    } else {
        "dropdock-cli"
    };

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cur_exe) = std::env::current_exe()
        && let Some(dir) = cur_exe.parent()
    {
        candidates.push(dir.join(exe_name));
    }
    if let Ok(res_dir) = app.path().resource_dir() {
        candidates.push(res_dir.join(exe_name));
    }
    candidates.push(data_root.join(exe_name));

    let found = candidates.iter().find(|p| p.exists()).cloned();
    let cli_installed = found.is_some();
    let cli_path = found
        .or_else(|| candidates.into_iter().next())
        .unwrap_or_else(|| PathBuf::from(exe_name))
        .to_string_lossy()
        .into_owned();

    McpCliInfo {
        cli_path,
        cli_installed,
        db_path: db_path.to_string_lossy().into_owned(),
        version: engine::engine_info().version.to_owned(),
    }
}

fn sync_software_rendering_flag(enabled: bool) {
    let flag_path = crate::app_data_root().join("software-rendering.flag");
    if enabled {
        if let Some(parent) = flag_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&flag_path, "1");
    } else {
        let _ = std::fs::remove_file(&flag_path);
    }
}

#[tauri::command]
pub fn list_queues(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<engine::DownloadQueue>, String> {
    state.db.list_queues().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn upsert_queue(
    state: tauri::State<'_, AppState>,
    queue: engine::DownloadQueue,
) -> Result<engine::DownloadQueue, String> {
    let saved = state.db.upsert_queue(queue).map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(saved)
}

#[tauri::command]
pub fn delete_queue(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_queue(&id).map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub fn assign_download_queue(
    state: tauri::State<'_, AppState>,
    download_id: String,
    queue_id: String,
) -> Result<(), String> {
    state
        .db
        .assign_download_queue(&download_id, &queue_id)
        .map_err(|err| err.to_string())?;
    state.publish_snapshot();
    Ok(())
}

#[tauri::command]
pub fn list_download_queue_map(
    state: tauri::State<'_, AppState>,
) -> Result<std::collections::HashMap<String, String>, String> {
    state
        .db
        .list_download_queue_map()
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn reload_webview(window: tauri::WebviewWindow) -> Result<(), String> {
    window
        .eval("window.location.reload()")
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_native_messaging_status() -> crate::native_messaging::NativeMessagingStatus {
    crate::native_messaging::inspect_native_messaging_status(&crate::app_data_root())
}

#[tauri::command]
pub fn repair_browser_integration(
    app: tauri::AppHandle,
) -> Result<crate::native_messaging::NativeMessagingStatus, String> {
    let resource_dir = app.path().resource_dir().ok();
    crate::native_messaging::register_native_messaging_hosts_with_resources(
        &crate::app_data_root(),
        resource_dir.as_deref(),
    )
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn detect_installed_browsers(
    app: tauri::AppHandle,
) -> Vec<crate::native_messaging::DetectedBrowserInfo> {
    let data_root = crate::app_data_root();
    let resource_dir = app.path().resource_dir().ok();
    let _ = crate::native_messaging::sync_extension_bundle(&data_root, resource_dir.as_deref());
    crate::native_messaging::detect_installed_browsers(&data_root)
}

#[tauri::command]
pub fn install_browser_extension(
    app: tauri::AppHandle,
    browser: crate::native_messaging::BrowserId,
) -> Result<crate::native_messaging::InstallBrowserExtensionResult, String> {
    let data_root = crate::app_data_root();
    let resource_dir = app.path().resource_dir().ok();
    crate::native_messaging::install_extension_for_browser(
        &data_root,
        resource_dir.as_deref(),
        browser,
    )
}

#[tauri::command]
pub fn open_extension_folder(app: tauri::AppHandle, browser: Option<String>) -> Result<(), String> {
    let data_root = crate::app_data_root();
    let resource_dir = app.path().resource_dir().ok();
    let bundle_dir =
        crate::native_messaging::sync_extension_bundle(&data_root, resource_dir.as_deref());
    let target = match browser.as_deref() {
        Some("firefox") => {
            let xpi = bundle_dir.join("firefox").join(format!(
                "{}.xpi",
                crate::native_messaging::FIREFOX_EXTENSION_ID
            ));
            if xpi.exists() {
                return spawn_explorer_select(&xpi);
            }
            bundle_dir.join("firefox")
        }
        Some("chromium") => bundle_dir.join("chromium"),
        _ => bundle_dir,
    };
    if !target.exists() {
        return Err(format!("Extension folder not found: {}", target.display()));
    }
    spawn_explorer_open(&target)
}

#[tauri::command]
pub async fn check_for_updates(app: tauri::AppHandle) -> crate::updater::UpdateCheckStatus {
    crate::updater::check_updates_internal(&app).await
}

#[tauri::command]
pub fn get_last_update_status(
    state: tauri::State<'_, AppState>,
) -> Option<crate::updater::UpdateCheckStatus> {
    state
        .last_update_status
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<bool, String> {
    crate::updater::download_and_install_internal(&app).await
}

#[tauri::command]
pub async fn start_remote_control_server(
    state: tauri::State<'_, AppState>,
    port: u16,
    use_https: bool,
    pkcs12_path: Option<String>,
    pkcs12_password: Option<String>,
    auth_token: Option<String>,
    device_name: Option<String>,
) -> Result<RemoteServerStatus, String> {
    if let Ok(guard) = state.remote_status.lock()
        && let Some(existing) = guard.as_ref()
    {
        return Ok(existing.clone());
    }
    let mgr = Arc::new(state.manager.clone());
    let db = state.db.clone();
    let devices = state.devices.clone();
    let handover_dir = state.default_downloads_dir.join("Handovers");
    let cfg = RemoteServerConfig {
        bind_addr: "0.0.0.0".to_owned(),
        port,
        ws_port: Some(port.saturating_add(1)),
        auth_token,
        use_https,
        pkcs12_path: pkcs12_path.filter(|s| !s.trim().is_empty()).map(PathBuf::from),
        pkcs12_password,
        device_name: device_name.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "DropDock-PC".to_owned()),
        handover_dir,
    };
    let status = state
        ._engine_runtime
        .spawn(async move { start_remote_server(mgr, db, devices, cfg).await })
        .await
        .map_err(|e| format!("remote server task panicked: {e}"))??;
    if let Ok(mut guard) = state.remote_status.lock() {
        *guard = Some(status.clone());
    }
    Ok(status)
}

#[tauri::command]
pub fn get_remote_server_status(state: tauri::State<'_, AppState>) -> Option<RemoteServerStatus> {
    state
        .remote_status
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

#[tauri::command]
pub async fn generate_device_pairing_code(
    state: tauri::State<'_, AppState>,
    device_name: Option<String>,
) -> Result<PairingChallenge, String> {
    let (port, use_https) = state
        .remote_status
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| (s.port, s.use_https)))
        .unwrap_or((6800, false));
    let host = device_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "DropDock-PC".to_owned());
    Ok(state
        .devices
        .generate_pairing_code(host, port, use_https)
        .await)
}

#[tauri::command]
pub async fn list_paired_devices(state: tauri::State<'_, AppState>) -> Result<Vec<PairedDevice>, String> {
    Ok(state.devices.list_paired_devices().await)
}

#[tauri::command]
pub async fn discover_lan_devices() -> Result<Vec<DiscoveredDevice>, String> {
    Ok(engine_discover_lan_devices(600).await)
}

#[tauri::command]
pub async fn send_url_to_device(
    state: tauri::State<'_, AppState>,
    device_id: String,
    url: String,
    filename: Option<String>,
) -> Result<(), String> {
    let dev = state
        .devices
        .get_paired_device(&device_id)
        .await
        .ok_or_else(|| format!("Paired device {device_id} not found"))?;
    engine_send_url_to_device(&dev, &url, filename.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn handover_file_to_device(
    state: tauri::State<'_, AppState>,
    device_id: String,
    file_path: String,
) -> Result<HandoverRecord, String> {
    let dev = state
        .devices
        .get_paired_device(&device_id)
        .await
        .ok_or_else(|| format!("Paired device {device_id} not found"))?;
    engine_handover_file_to_device(&dev, Path::new(&file_path))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn discover_localsend_devices() -> Result<Vec<DiscoveredDevice>, String> {
    Ok(engine_discover_localsend_devices(800).await)
}

#[tauri::command]
pub async fn search_huggingface_models(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<u32>,
    mirror_base: Option<String>,
) -> Result<Vec<HuggingFaceModelSummary>, String> {
    let settings = state.db.get_settings().map_err(|e| e.to_string())?;
    let client = engine::probe::build_http_client(&settings).map_err(|e| e.to_string())?;
    let effective_mirror = mirror_base
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(Some(settings.huggingface_mirror.as_str()));
    engine_search_huggingface_models(
        &client,
        &query,
        limit.unwrap_or(15),
        settings.huggingface_token.as_deref(),
        effective_mirror,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_huggingface_model_files(
    state: tauri::State<'_, AppState>,
    repo_or_url: String,
    revision: Option<String>,
    quant_filter: Option<String>,
    mirror_base: Option<String>,
) -> Result<HuggingFaceModelPlan, String> {
    let settings = state.db.get_settings().map_err(|e| e.to_string())?;
    let client = engine::probe::build_http_client(&settings).map_err(|e| e.to_string())?;
    let effective_mirror = mirror_base
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(Some(settings.huggingface_mirror.as_str()));
    engine_list_huggingface_model_files(
        &client,
        &repo_or_url,
        revision.as_deref(),
        quant_filter.as_deref(),
        settings.huggingface_token.as_deref(),
        effective_mirror,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_lm_studio_models_dir() -> Option<String> {
    default_lm_studio_models_dir().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn convert_or_shrink_media(
    input_path: String,
    output_path: Option<String>,
    format: Option<MediaConvertFormat>,
    target_mb: Option<f64>,
) -> Result<MediaToolResult, String> {
    let inp = Path::new(&input_path);
    let out = output_path.as_deref().map(Path::new);
    if let Some(mb) = target_mb {
        engine_run_ffmpeg_shrink(inp, out, mb, None)
            .await
            .map_err(|e| e.to_string())
    } else {
        engine_run_ffmpeg_convert(inp, out, format.unwrap_or(MediaConvertFormat::Mp4))
            .await
            .map_err(|e| e.to_string())
    }
}

/// Builds the typed Tauri Specta IPC builder containing all registered backend commands.
pub fn build_specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .dangerously_cast_bigints_to_number()
        .commands(collect_commands![
            get_app_metadata,
            resize_mini_window_height,
            get_default_downloads_dir,
            get_storage_info,
            set_run_in_background,
            show_main_window,
            focus_main_window,
            consume_pending_cli_urls,
            pick_folder,
            parse_urls_batch,
            save_extension_rule,
            get_pending_detected_download,
            get_mini_window_state,
            open_detected_mini_window,
            open_download_in_main,
            dismiss_mini_window,
            minimize_mini_window,
            accept_detected_download,
            update_download_destination,
            subscribe_engine_snapshot,
            get_snapshot,
            list_libraries,
            create_library,
            update_library,
            delete_library,
            set_active_library,
            get_settings,
            update_settings,
            export_settings,
            import_settings,
            reset_settings,
            probe_download_url,
            grab_page_links,
            resolve_google_drive_url,
            pick_torrent_file,
            probe_torrent,
            is_torrent_source_url,
            start_torrent,
            update_torrent_files,
            start_download,
            pause_download,
            resume_download,
            schedule_download,
            cancel_download,
            pause_all_downloads,
            resume_all_downloads,
            start_queue_now,
            reorder_queue,
            set_download_priority,
            set_download_speed_limit,
            verify_download_checksum,
            verify_download_archive,
            resolve_routing_preview,
            export_rules,
            import_rules,
            get_power_countdown,
            cancel_power_countdown,
            list_downloads,
            get_download_detail,
            list_history,
            export_history_report,
            save_text_export_file,
            clear_history,
            remove_downloads,
            pause_downloads,
            resume_downloads,
            clear_paused_downloads,
            clear_completed_downloads,
            redownload_item,
            refresh_download_url,
            update_download_proxy,
            update_download_mirrors,
            update_download_browser_mode,
            detect_gallery_dl,
            probe_image_gallery_url,
            detect_media_tools,
            probe_media_url,
            start_media_download,
            get_download_preview_info,
            preview_rss_feed,
            sync_rss_feeds,
            start_torrent_via_debrid,
            open_download_file,
            open_download_folder,
            list_rules,
            upsert_rule,
            delete_rule,
            reorder_rules,
            restore_builtin_rules,
            get_temp_cache_stats,
            purge_temp_cache,
            list_queues,
            upsert_queue,
            delete_queue,
            assign_download_queue,
            list_download_queue_map,
            reload_webview,
            get_mcp_cli_info,
            get_native_messaging_status,
            repair_browser_integration,
            detect_installed_browsers,
            install_browser_extension,
            open_extension_folder,
            check_for_updates,
            get_last_update_status,
            install_update,
            start_remote_control_server,
            get_remote_server_status,
            generate_device_pairing_code,
            list_paired_devices,
            discover_lan_devices,
            send_url_to_device,
            handover_file_to_device,
            discover_localsend_devices,
            search_huggingface_models,
            list_huggingface_model_files,
            get_lm_studio_models_dir,
            convert_or_shrink_media,
        ])
}

/// Combines active HTTP segment count from SQLite with live BitTorrent peer connections
/// in the currently selected library.
pub fn compute_enriched_active_connections(snap: &EngineSnapshot) -> u32 {
    let torrent_peers: u32 = snap
        .downloads
        .iter()
        .filter(|dl| {
            dl.library_id == snap.active_library_id
                && dl.source_kind == engine::TransferSourceKind::Torrent
                && dl.status == DownloadStatus::Downloading
        })
        .map(|dl| {
            snap.torrent_stats
                .get(&dl.id)
                .map(|stats| stats.peers_connected)
                .unwrap_or(0)
        })
        .sum();
    snap.active_connections.saturating_add(torrent_peers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use specta_typescript::Typescript;
    use std::collections::HashMap;
    use std::path::Path;

    #[test]
    fn export_typescript_bindings_succeeds() {
        let out_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/bindings.ts");
        let exporter = Typescript::default()
            .header("// This file was generated by tauri-specta. Do not edit manually.\n");
        build_specta_builder()
            .export(exporter, &out_path)
            .expect("export TypeScript bindings cleanly");
        assert!(out_path.exists(), "bindings.ts must be generated on disk");
    }

    #[cfg(windows)]
    #[test]
    fn explorer_select_raw_arg_preserves_spaces_ampersands_and_strips_unc_prefix() {
        let path = Path::new(r"\\?\C:\Users\Administrator\Downloads\Media & Video\episode 01.mkv");
        assert_eq!(
            format_explorer_select_raw_arg(path),
            r#"/select,"C:\Users\Administrator\Downloads\Media & Video\episode 01.mkv""#
        );
    }

    #[test]
    fn enriched_active_connections_includes_live_torrent_peers_for_active_library() {
        let mut torrent_stats = HashMap::new();
        torrent_stats.insert(
            "tor-1".to_owned(),
            engine::TorrentLiveStats {
                info_hash: "abc".to_owned(),
                peers_connected: 19,
                seeders: 5,
                upload_speed_bytes_per_sec: 0,
                uploaded_bytes: 0,
                seeding: false,
                files: Vec::new(),
            },
        );
        let snap = EngineSnapshot {
            libraries: Vec::new(),
            active_library_id: "default".to_owned(),
            downloads: vec![DownloadItem {
                id: "tor-1".to_owned(),
                library_id: "default".to_owned(),
                url: "magnet:?xt=urn:btih:abc".to_owned(),
                final_url: None,
                filename: "ubuntu.iso".to_owned(),
                save_path: "C:\\Downloads\\ubuntu.iso".to_owned(),
                temp_path: None,
                category: Category::Applications,
                status: DownloadStatus::Downloading,
                total_bytes: Some(1024),
                downloaded_bytes: 256,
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
                integrity_status: engine::IntegrityStatus::None,
                error_message: None,
                priority: 0,
                max_connections: 8,
                scheduled_for: None,
                completed_at: None,
                created_at: 0,
                updated_at: 0,
                source_kind: engine::TransferSourceKind::Torrent,
                torrent_info_hash: Some("abc".to_owned()),
                torrent_files_json: None,
                mirror_urls: Vec::new(),
                proxy_override: None,
                browser_mode: false,
            }],
            aggregate_speed_bytes_per_sec: 100,
            active_connections: 12,
            active_count: 1,
            adaptive_throttle_active: false,
            power_countdown: None,
            torrent_stats,
        };
        assert_eq!(compute_enriched_active_connections(&snap), 31);
    }

    #[test]
    fn pending_detected_headers_scopes_cookies_and_matches_resolved_redirects() {
        let orig = "https://file-ap-sgp-3.gofile.io/download/web/fc54eb92/file.7z";
        let same_site = "https://store5.gofile.io/download/web/fc54eb92/file.7z";
        let cross_site = "https://release-assets.githubusercontent.com/asset/file.7z";

        assert!(same_host_or_subdomain(orig, "https://gofile.io/d/fc54eb92"));
        assert!(!same_host_or_subdomain(orig, "https://attacker-gofile.io/d/fc54eb92"));
        assert!(!same_host_or_subdomain(orig, cross_site));

        let hdrs = PendingDetectedHeaders {
            url: orig.to_owned(),
            resolved_url: Some(cross_site.to_owned()),
            cookies: Some("accountToken=secret123".to_owned()),
            referer: Some("https://gofile.io/".to_owned()),
            user_agent: Some("Chrome/159".to_owned()),
        };

        assert!(hdrs.matches_url(orig));
        assert!(hdrs.matches_url(cross_site));
        assert!(!hdrs.matches_url("https://other.example/file.7z"));

        let orig_req = hdrs.to_request_headers(orig);
        assert_eq!(
            orig_req.custom_headers.get("Cookie").map(String::as_str),
            Some("accountToken=secret123")
        );
        assert_eq!(orig_req.referrer.as_deref(), Some("https://gofile.io/"));
        assert_eq!(orig_req.user_agent.as_deref(), Some("Chrome/159"));

        assert!(hdrs.should_forward_cookies(same_site));
        let same_site_req = hdrs.to_request_headers(same_site);
        assert_eq!(
            same_site_req.custom_headers.get("Cookie").map(String::as_str),
            Some("accountToken=secret123")
        );
        let cross_req = hdrs.to_request_headers(cross_site);
        assert!(!cross_req.custom_headers.contains_key("Cookie"));
        assert_eq!(cross_req.referrer.as_deref(), Some("https://gofile.io/"));
    }
}
