use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use backon::Retryable;
use bytes::Bytes;
use chrono::{Local, Utc};
use futures_util::StreamExt;
use reqwest::header::{IF_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use tokio::sync::{Mutex as AsyncMutex, Notify, watch};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::db::{DbHandle, ProgressBatchUpdate, SegmentProgressUpdate};
use crate::error::EngineError;
use crate::filename::{deduplicate_path, sanitize_windows_filename, to_windows_long_path};
use crate::integrity::{
    ArchiveVerifyReport, ChecksumAlgorithm, ChecksumReport, verify_file_checksum,
    verify_zip_archive,
};
use crate::limiter::SpeedLimitCoordinator;
use crate::models::{
    Category, DownloadHistoryItem, DownloadItem, DownloadStatus, IntegrityStatus, SegmentItem,
    SegmentStatus, TorrentFileEntry, TorrentLiveStats, TransferSourceKind,
};
use crate::motw::write_zone_identifier;
use crate::post_actions::{DefenderScanOutcome, execute_post_download_actions};
use crate::power::{
    PowerCountdownState, execute_system_power_action, is_microphone_in_use, is_on_battery_power,
};
use crate::probe::{
    ProbeMetadata, RequestHeaders, TransferFailure, apply_request_headers, build_http_client,
    classify_http_status, classify_http_status_with_body, classify_reqwest_error, probe_url,
    transfer_backoff,
};
use crate::routing::resolve_routing_target;
use crate::scheduler::is_scheduled_download_due;
use crate::segment::{SegmentProgressWindow, plan_initial_segments, steal_segment_range};
use crate::settings::{AppSettings, QueueCompletionAction};
use crate::storage::{storage_stats, trash_or_delete_file};
use crate::torrent::{
    EnqueueTorrentInput, ProbeTorrentInput, TorrentCoordinator, TorrentProbeMetadata,
    TorrentSessionConfig,
};
use crate::writer::WriterHandle;

/// Input request for enqueuing a download into `DownloadManager`.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueDownloadInput {
    pub library_id: String,
    pub url: String,
    pub filename_override: Option<String>,
    pub save_dir: String,
    pub category: Option<Category>,
    pub apply_routing: Option<bool>,
    pub referrer: Option<String>,
    pub user_agent: Option<String>,
    pub basic_auth_username: Option<String>,
    pub basic_auth_password: Option<String>,
    pub expected_sha256: Option<String>,
    pub max_connections: Option<u8>,
    pub priority: Option<i32>,
    pub start_paused: bool,
    pub schedule_for_next_window: Option<bool>,
    pub scheduled_for: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredHeadersPayload {
    basic_auth_username: Option<String>,
    basic_auth_password: Option<String>,
    custom_headers: HashMap<String, String>,
}

struct ActiveTransfer {
    cancel: CancellationToken,
    done_rx: watch::Receiver<bool>,
    allocated_connections: u16,
}

#[derive(Debug, Clone)]
struct CountdownInternal {
    action: QueueCompletionAction,
    deadline: Instant,
    execute_system_call: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedProxyKey {
    proxy_mode: crate::settings::ProxyMode,
    proxy_host: String,
    proxy_port: u16,
    proxy_username: Option<String>,
    proxy_password: Option<String>,
}

impl CachedProxyKey {
    fn from_settings(settings: &AppSettings) -> Self {
        Self {
            proxy_mode: settings.proxy_mode,
            proxy_host: settings.proxy_host.clone(),
            proxy_port: settings.proxy_port,
            proxy_username: settings.proxy_username.clone(),
            proxy_password: settings.proxy_password.clone(),
        }
    }
}

struct ManagerInner {
    db: DbHandle,
    runtime: tokio::runtime::Handle,
    speed_limiter: SpeedLimitCoordinator,
    http_client: AsyncMutex<Option<(CachedProxyKey, Client)>>,
    active: AsyncMutex<HashMap<String, ActiveTransfer>>,
    torrent: TorrentCoordinator,
    reconcile_lock: AsyncMutex<()>,
    reconcile_notify: Notify,
    on_snapshot: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    on_force_snapshot: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    on_close_app: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    min_free_bytes_override: Mutex<Option<u64>>,
    adaptive_active: AtomicBool,
    battery_paused_ids: AsyncMutex<HashSet<String>>,
    had_active_work: AtomicBool,
    countdown: Mutex<Option<CountdownInternal>>,
    shutdown_supervisor: CancellationToken,
}

/// Core async multi-segment HTTP & BitTorrent download coordinator backed by `DbHandle`.
#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<ManagerInner>,
}

impl DownloadManager {
    /// Creates a new `DownloadManager` operating on the given Tokio runtime and SQLite `DbHandle`.
    pub fn new(db: DbHandle, runtime: tokio::runtime::Handle) -> Self {
        let session_dir = db.default_cache_dir().join("torrent_session");
        let default_downloads_dir = db
            .list_libraries()
            .ok()
            .and_then(|mut libs| libs.drain(..).next())
            .map(|lib| PathBuf::from(lib.root_dir))
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new_with_torrent_config(
            db,
            runtime,
            TorrentSessionConfig {
                session_dir,
                default_downloads_dir,
                enable_dht: true,
                enable_trackers: true,
                enable_lsd: true,
            },
        )
    }

    /// Creates a `DownloadManager` with custom BitTorrent session options (for offline swarm integration tests).
    pub fn new_with_torrent_config(
        db: DbHandle,
        runtime: tokio::runtime::Handle,
        torrent_config: TorrentSessionConfig,
    ) -> Self {
        let initial_limit = db.get_settings().ok().and_then(|s| s.speed_limit_kbps);
        let manager = Self {
            inner: Arc::new(ManagerInner {
                db,
                runtime: runtime.clone(),
                speed_limiter: SpeedLimitCoordinator::new(initial_limit),
                http_client: AsyncMutex::new(None),
                active: AsyncMutex::new(HashMap::new()),
                torrent: TorrentCoordinator::new(torrent_config),
                reconcile_lock: AsyncMutex::new(()),
                reconcile_notify: Notify::new(),
                on_snapshot: Mutex::new(None),
                on_force_snapshot: Mutex::new(None),
                on_close_app: Mutex::new(None),
                min_free_bytes_override: Mutex::new(None),
                adaptive_active: AtomicBool::new(false),
                battery_paused_ids: AsyncMutex::new(HashSet::new()),
                had_active_work: AtomicBool::new(false),
                countdown: Mutex::new(None),
                shutdown_supervisor: CancellationToken::new(),
            }),
        };
        manager.spawn_supervisor(&runtime);
        manager
    }

    /// Registers a lightweight callback invoked whenever persisted download state changes.
    pub fn set_snapshot_callback(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.inner.on_snapshot.lock() {
            *guard = Some(cb);
        }
    }

    /// Registers an unthrottled snapshot callback invoked on terminal download state transitions.
    pub fn set_force_snapshot_callback(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.inner.on_force_snapshot.lock() {
            *guard = Some(cb);
        }
    }

    /// Registers a callback invoked when the post-queue countdown selects `CloseApp`.
    pub fn set_close_app_callback(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.inner.on_close_app.lock() {
            *guard = Some(cb);
        }
    }

    /// Overrides reported free disk space (for deterministic disk-full integration testing).
    pub fn set_simulated_free_bytes(&self, bytes: Option<u64>) {
        if let Ok(mut guard) = self.inner.min_free_bytes_override.lock() {
            *guard = bytes;
        }
    }

    /// Updates live speed limits, adaptive throttling, and queue concurrency budgets without restarting active downloads.
    pub async fn apply_live_settings(&self, settings: &AppSettings) {
        self.inner
            .speed_limiter
            .set_global_limit_kbps(settings.speed_limit_kbps);
        if !settings.adaptive_throttling {
            self.inner.adaptive_active.store(false, Ordering::Release);
            self.inner.speed_limiter.set_adaptive_percent(100);
        } else if self.inner.adaptive_active.load(Ordering::Acquire) {
            self.inner
                .speed_limiter
                .set_adaptive_percent(settings.adaptive_throttle_percent);
        }
        self.inner.torrent.apply_live_settings(settings);
        self.reconcile_queue().await;
    }

    /// Sets or clears a live per-download speed cap (KiB/s) without restarting the transfer.
    pub fn set_download_speed_limit(&self, id: &str, limit_kbps: Option<u64>) {
        self.inner
            .speed_limiter
            .set_download_limit_kbps(id, limit_kbps);
    }

    pub fn is_adaptive_throttle_active(&self) -> bool {
        self.inner.adaptive_active.load(Ordering::Acquire)
    }

    pub fn get_power_countdown(&self) -> Option<PowerCountdownState> {
        let guard = self.inner.countdown.lock().ok()?;
        let cd = guard.as_ref()?;
        let remaining = cd
            .deadline
            .saturating_duration_since(Instant::now())
            .as_secs();
        Some(PowerCountdownState {
            action: cd.action,
            remaining_seconds: u32::try_from(remaining).unwrap_or(0),
        })
    }

    pub fn cancel_power_countdown(&self) -> bool {
        if let Ok(mut guard) = self.inner.countdown.lock()
            && guard.take().is_some()
        {
            self.notify_snapshot();
            return true;
        }
        false
    }

    fn start_power_countdown(&self, action: QueueCompletionAction) {
        if action == QueueCompletionAction::DoNothing {
            return;
        }
        if let Ok(mut guard) = self.inner.countdown.lock() {
            *guard = Some(CountdownInternal {
                action,
                deadline: Instant::now() + Duration::from_secs(30),
                execute_system_call: true,
            });
        }
        self.notify_snapshot();
    }

    fn spawn_supervisor(&self, runtime: &tokio::runtime::Handle) {
        let manager = self.clone();
        runtime.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            loop {
                tokio::select! {
                    _ = manager.inner.shutdown_supervisor.cancelled() => break,
                    _ = manager.inner.reconcile_notify.notified() => {
                        manager.reconcile_queue().await;
                    }
                    _ = interval.tick() => {
                        manager.supervisor_tick().await;
                    }
                }
            }
        });
    }

    async fn supervisor_tick(&self) {
        // 1. Check post-queue countdown expiry
        let (due_power_action, countdown_still_active) = {
            if let Ok(mut guard) = self.inner.countdown.lock()
                && let Some(ref cd) = *guard
            {
                if Instant::now() >= cd.deadline {
                    let taken = guard.take();
                    (
                        taken.filter(|c| c.execute_system_call).map(|c| c.action),
                        false,
                    )
                } else {
                    (None, true)
                }
            } else {
                (None, false)
            }
        };
        if countdown_still_active {
            self.notify_snapshot();
        }
        if let Some(action) = due_power_action {
            self.notify_snapshot();
            if action == QueueCompletionAction::CloseApp {
                let close_cb = self
                    .inner
                    .on_close_app
                    .lock()
                    .ok()
                    .and_then(|guard| guard.clone());
                if let Some(cb) = close_cb {
                    cb();
                }
            } else {
                let _ = execute_system_power_action(action);
            }
        }

        let Ok(settings) = self.inner.db.get_settings() else {
            return;
        };

        // 2. Wall-clock scheduler check (survives sleep/resume & DST)
        if let Ok(scheduled) =
            self.inner
                .db
                .list_downloads(None, Some(DownloadStatus::Scheduled), None)
            && !scheduled.is_empty()
        {
            let now = Local::now();
            let mut woke_any = false;
            for item in scheduled {
                if is_scheduled_download_due(&item, &settings, now) {
                    let _ = self.inner.db.update_download_status(
                        &item.id,
                        DownloadStatus::Queued,
                        None,
                    );
                    woke_any = true;
                }
            }
            if woke_any {
                self.reconcile_queue().await;
            }
        }

        let (torrents_changed, completed_torrent_ids) = self
            .inner
            .torrent
            .poll_torrents(&self.inner.db, &settings)
            .await;
        if !completed_torrent_ids.is_empty() {
            for done_id in &completed_torrent_ids {
                if let Ok(Some(mut done_item)) = self.inner.db.get_download(done_id) {
                    let post =
                        execute_post_download_actions(Path::new(&done_item.save_path), &settings)
                            .await;
                    if matches!(
                        post.defender_outcome,
                        Some(DefenderScanOutcome::ThreatDetected)
                    ) {
                        done_item.integrity_status = IntegrityStatus::HashMismatch;
                        done_item.error_message = Some(
                            "Windows Defender flagged a potential threat in this download"
                                .to_owned(),
                        );
                        let _ = self.inner.db.upsert_download(done_item);
                    } else if let Some(err_msg) = post.extract_error {
                        done_item.error_message = Some(err_msg);
                        let _ = self.inner.db.upsert_download(done_item);
                    }
                }
            }
            let _ = self.inner.db.flush();
            self.notify_snapshot_force();
        } else if torrents_changed {
            self.notify_snapshot();
        }

        let has_active = !self.inner.active.lock().await.is_empty()
            || !self.inner.torrent.snapshot_stats().is_empty();

        // 3. Adaptive microphone throttling (only polled when transfers are active -> 0% idle CPU)
        if has_active && settings.adaptive_throttling {
            let mic_busy = is_microphone_in_use();
            let prev = self.inner.adaptive_active.swap(mic_busy, Ordering::AcqRel);
            if mic_busy {
                self.inner
                    .speed_limiter
                    .set_adaptive_percent(settings.adaptive_throttle_percent);
            } else if prev {
                self.inner.speed_limiter.set_adaptive_percent(100);
            }
            if mic_busy != prev {
                self.notify_snapshot();
            }
        } else if self.inner.adaptive_active.swap(false, Ordering::AcqRel) {
            self.inner.speed_limiter.set_adaptive_percent(100);
        }

        // 4. Pause on battery power / resume on AC return
        if settings.pause_on_battery_power {
            let on_battery = is_on_battery_power();
            if on_battery && has_active {
                let ids: Vec<String> = self.inner.active.lock().await.keys().cloned().collect();
                for id in ids {
                    let _ = self
                        .pause_with_reason(&id, Some("Paused on battery power".to_owned()))
                        .await;
                    self.inner.battery_paused_ids.lock().await.insert(id);
                }
            } else if !on_battery {
                let to_resume: Vec<String> =
                    self.inner.battery_paused_ids.lock().await.drain().collect();
                for id in to_resume {
                    let _ = self.resume_download(&id).await;
                }
            }
        }
    }

    fn notify_snapshot(&self) {
        let cb = self
            .inner
            .on_snapshot
            .lock()
            .ok()
            .and_then(|guard| guard.clone());
        if let Some(callback) = cb {
            callback();
        }
    }

    fn notify_snapshot_force(&self) {
        let cb = self
            .inner
            .on_force_snapshot
            .lock()
            .ok()
            .and_then(|guard| guard.clone());
        if let Some(callback) = cb {
            callback();
        } else {
            self.notify_snapshot();
        }
    }

    fn check_available_space(&self, dir: &Path) -> Result<u64, EngineError> {
        if let Ok(guard) = self.inner.min_free_bytes_override.lock()
            && let Some(simulated) = *guard
        {
            return Ok(simulated);
        }
        Ok(storage_stats(dir)?.available_bytes)
    }

    async fn get_http_client(&self, settings: &AppSettings) -> Result<Client, EngineError> {
        let key = CachedProxyKey::from_settings(settings);
        let mut guard = self.inner.http_client.lock().await;
        if let Some((cached_key, client)) = guard.as_ref()
            && *cached_key == key
        {
            return Ok(client.clone());
        }
        let client = build_http_client(settings)?;
        *guard = Some((key, client.clone()));
        Ok(client)
    }

    /// Probes metadata (`HEAD` / `GET Range: bytes=0-0`) using current proxy settings.
    pub async fn probe_url(
        &self,
        url: &str,
        headers: RequestHeaders,
    ) -> Result<ProbeMetadata, EngineError> {
        let settings = self.inner.db.get_settings()?;
        let client = self.get_http_client(&settings).await?;
        probe_url(&client, url, &headers).await
    }

    pub async fn grab_page_links(
        &self,
        url: &str,
        depth: u8,
        max_pages: Option<u8>,
    ) -> Result<crate::grabber::GrabPageResult, EngineError> {
        let settings = self.inner.db.get_settings()?;
        let client = self.get_http_client(&settings).await?;
        crate::grabber::grab_links_from_url(&client, url, depth, max_pages.unwrap_or(10)).await
    }

    /// Probes a `magnet:?` URI or `.torrent` file/URL to discover file tree metadata before enqueuing.
    pub async fn probe_torrent(
        &self,
        input: ProbeTorrentInput,
    ) -> Result<TorrentProbeMetadata, EngineError> {
        let settings = self.inner.db.get_settings()?;
        self.inner.torrent.probe_torrent(&input, &settings).await
    }

    /// Enqueues and starts (or adds paused) a BitTorrent / Magnet download in the unified queue.
    pub async fn start_torrent(
        &self,
        input: EnqueueTorrentInput,
    ) -> Result<DownloadItem, EngineError> {
        let settings = self.inner.db.get_settings()?;
        let item = self
            .inner
            .torrent
            .start_torrent(&self.inner.db, &settings, input)
            .await?;
        self.notify_snapshot_force();
        Ok(item)
    }

    /// Updates the selected files inside an active or paused torrent download.
    pub async fn update_torrent_files(
        &self,
        id: &str,
        selected_indices: Vec<u32>,
    ) -> Result<Vec<TorrentFileEntry>, EngineError> {
        let files = self
            .inner
            .torrent
            .update_selected_files(&self.inner.db, id, selected_indices)
            .await?;
        self.notify_snapshot();
        Ok(files)
    }

    /// Returns a point-in-time map of live BitTorrent peer/seeding metrics keyed by download ID.
    pub fn torrent_stats_snapshot(&self) -> HashMap<String, TorrentLiveStats> {
        self.inner.torrent.snapshot_stats()
    }

    /// Enqueues a transfer into SQLite and immediately reconciles queue limits/priorities.
    pub async fn start_download(
        &self,
        input: EnqueueDownloadInput,
    ) -> Result<DownloadItem, EngineError> {
        self.start_download_with_headers(input, HashMap::new())
            .await
    }

    /// Enqueues a transfer with additional custom HTTP request headers (such as forwarded browser `Cookie` headers).
    pub async fn start_download_with_headers(
        &self,
        input: EnqueueDownloadInput,
        custom_headers: HashMap<String, String>,
    ) -> Result<DownloadItem, EngineError> {
        let valid_url = crate::validate_http_url(&input.url)?;
        let save_dir_trimmed = input.save_dir.trim();
        if save_dir_trimmed.is_empty() {
            return Err(EngineError::InvalidInput(
                "save directory cannot be empty".to_owned(),
            ));
        }

        let settings = self.inner.db.get_settings()?;
        let now = Utc::now().timestamp_millis();
        let initial_name = input
            .filename_override
            .as_deref()
            .map(sanitize_windows_filename)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "pending_download".to_owned());

        let mut target_category = input.category.unwrap_or(Category::Others);
        let mut target_dir = PathBuf::from(save_dir_trimmed);

        if input.apply_routing.unwrap_or(false) && initial_name != "pending_download" {
            let libs = self.inner.db.list_libraries().unwrap_or_default();
            let lib_root = libs
                .iter()
                .find(|l| l.id == input.library_id)
                .map(|l| PathBuf::from(&l.root_dir))
                .unwrap_or_else(|| PathBuf::from(save_dir_trimmed));
            let rules = self.inner.db.list_rules().unwrap_or_default();
            let decision =
                resolve_routing_target(&rules, &lib_root, &valid_url, &initial_name, None, None);
            target_category = input.category.unwrap_or(decision.category);
            target_dir = PathBuf::from(decision.target_dir);
        }

        let initial_path = target_dir
            .join(&initial_name)
            .to_string_lossy()
            .into_owned();

        let headers_payload = StoredHeadersPayload {
            basic_auth_username: input.basic_auth_username,
            basic_auth_password: input.basic_auth_password,
            custom_headers,
        };
        let headers_json = serde_json::to_string(&headers_payload)
            .map_err(|err| EngineError::Serialization(err.to_string()))?;

        let max_connections = input
            .max_connections
            .unwrap_or(settings.connections_per_download)
            .clamp(1, 32);

        let is_scheduled =
            input.scheduled_for.is_some() || input.schedule_for_next_window.unwrap_or(false);
        let effective_scheduled_for = input.scheduled_for.or_else(|| {
            if is_scheduled {
                crate::scheduler::next_schedule_start_after(&settings, Local::now())
            } else {
                None
            }
        });
        let initial_status = if input.start_paused {
            DownloadStatus::Paused
        } else if is_scheduled {
            DownloadStatus::Scheduled
        } else {
            DownloadStatus::Queued
        };

        let item = DownloadItem {
            id: Uuid::new_v4().to_string(),
            library_id: input.library_id,
            url: valid_url,
            final_url: None,
            filename: initial_name,
            save_path: initial_path,
            temp_path: None,
            category: target_category,
            status: initial_status,
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bytes_per_sec: 0,
            resumable: false,
            etag: None,
            last_modified: None,
            mime_type: None,
            referrer: input.referrer,
            user_agent: input.user_agent,
            headers_json,
            expected_sha256: input.expected_sha256.map(|s| s.trim().to_ascii_lowercase()),
            verified_hash: None,
            integrity_status: IntegrityStatus::None,
            error_message: None,
            priority: input.priority.unwrap_or(0),
            max_connections,
            scheduled_for: effective_scheduled_for,
            completed_at: None,
            created_at: now,
            updated_at: now,
            source_kind: TransferSourceKind::Http,
            torrent_info_hash: None,
            torrent_files_json: None,
        };

        let stored = self.inner.db.upsert_download(item)?;
        self.notify_snapshot();

        if initial_status == DownloadStatus::Queued {
            self.reconcile_queue().await;
        }

        Ok(stored)
    }

    /// Reconciles `Queued` transfers against `simultaneous_downloads` and global `total_connections`.
    pub async fn reconcile_queue(&self) {
        let _guard = self.inner.reconcile_lock.lock().await;
        let Ok(settings) = self.inner.db.get_settings() else {
            return;
        };
        let Ok(mut queued) = self
            .inner
            .db
            .list_downloads(None, Some(DownloadStatus::Queued), None)
        else {
            return;
        };

        // Highest priority runs first; older timestamps break ties
        queued.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then(a.created_at.cmp(&b.created_at))
        });

        let max_simultaneous = usize::from(settings.simultaneous_downloads.max(1));
        let max_total_conns = settings.total_connections.max(1);

        let (mut running_count, mut used_conns) = {
            let active = self.inner.active.lock().await;
            let count = active.len();
            let used: u16 = active.values().map(|t| t.allocated_connections).sum();
            (count, used)
        };

        for item in queued {
            if running_count >= max_simultaneous || used_conns >= max_total_conns {
                break;
            }
            let already_active = self.inner.active.lock().await.contains_key(&item.id);
            if already_active {
                continue;
            }
            let remaining_conns = max_total_conns.saturating_sub(used_conns);
            let alloc = u16::from(item.max_connections.max(1))
                .min(remaining_conns)
                .max(1);
            used_conns = used_conns.saturating_add(alloc);
            running_count += 1;
            self.inner.had_active_work.store(true, Ordering::Release);
            self.cancel_power_countdown();
            self.spawn_transfer_task(item.id, u8::try_from(alloc).unwrap_or(32))
                .await;
        }

        // If nothing active and nothing queued remains after previous active work, evaluate completion power action
        let now_active = self.inner.active.lock().await.len();
        let remaining_queued = self
            .inner
            .db
            .list_downloads(None, Some(DownloadStatus::Queued), None)
            .map_or(0, |q| q.len());

        if now_active == 0
            && remaining_queued == 0
            && self.inner.had_active_work.swap(false, Ordering::AcqRel)
            && settings.on_queue_completion != QueueCompletionAction::DoNothing
        {
            self.start_power_countdown(settings.on_queue_completion);
        }
    }

    async fn pause_with_reason(&self, id: &str, reason: Option<String>) -> Result<(), EngineError> {
        if let Some(existing) = self.inner.db.get_download(id)?
            && existing.source_kind == TransferSourceKind::Torrent
        {
            let _ = self.inner.torrent.pause_torrent(&self.inner.db, id).await?;
            if existing.status != DownloadStatus::Completed {
                self.inner
                    .db
                    .update_download_status(id, DownloadStatus::Paused, reason)?;
            }
            self.notify_snapshot();
            return Ok(());
        }

        let done_rx = {
            let active = self.inner.active.lock().await;
            if let Some(entry) = active.get(id) {
                entry.cancel.cancel();
                Some(entry.done_rx.clone())
            } else {
                None
            }
        };

        if let Some(mut rx) = done_rx {
            while !*rx.borrow() {
                if rx.changed().await.is_err() {
                    break;
                }
            }
        }

        if let Some(item) = self.inner.db.get_download(id)? {
            if item.status != DownloadStatus::Completed {
                self.inner
                    .db
                    .update_download_status(id, DownloadStatus::Paused, reason)?;
                self.notify_snapshot();
            }
        } else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        }

        self.reconcile_queue().await;
        Ok(())
    }

    /// Pauses an active transfer cleanly, flushing all partial segment offsets to disk and SQLite.
    pub async fn pause_download(&self, id: &str) -> Result<(), EngineError> {
        self.pause_with_reason(id, None).await
    }

    /// Cancels any active transfer and places the download cleanly into the `Scheduled` queue.
    pub async fn schedule_download(
        &self,
        id: &str,
        scheduled_for: Option<i64>,
    ) -> Result<DownloadItem, EngineError> {
        let Some(existing) = self.inner.db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        if existing.status == DownloadStatus::Completed {
            return Err(EngineError::Conflict(
                "cannot schedule an already completed download".to_owned(),
            ));
        }

        if existing.source_kind == TransferSourceKind::Torrent {
            let _ = self.inner.torrent.pause_torrent(&self.inner.db, id).await?;
        } else {
            let done_rx = {
                let active = self.inner.active.lock().await;
                if let Some(entry) = active.get(id) {
                    entry.cancel.cancel();
                    Some(entry.done_rx.clone())
                } else {
                    None
                }
            };
            if let Some(mut rx) = done_rx {
                while !*rx.borrow() {
                    if rx.changed().await.is_err() {
                        break;
                    }
                }
            }
        }

        let settings = self.inner.db.get_settings()?;
        let effective_scheduled_for = scheduled_for
            .or_else(|| crate::scheduler::next_schedule_start_after(&settings, Local::now()));
        self.inner
            .db
            .schedule_download(id, effective_scheduled_for)?;
        self.notify_snapshot();
        self.reconcile_queue().await;
        self.inner
            .db
            .get_download(id)?
            .ok_or_else(|| EngineError::NotFound(format!("download '{id}' not found")))
    }

    /// Pauses all active and queued transfers cleanly.
    pub async fn pause_all(&self) -> Result<(), EngineError> {
        if let Ok(queued) = self
            .inner
            .db
            .list_downloads(None, Some(DownloadStatus::Queued), None)
        {
            for item in queued {
                let _ =
                    self.inner
                        .db
                        .update_download_status(&item.id, DownloadStatus::Paused, None);
            }
        }
        let active_ids: Vec<String> = self.inner.active.lock().await.keys().cloned().collect();
        for id in active_ids {
            let _ = self.pause_download(&id).await;
        }
        if let Ok(downloading) =
            self.inner
                .db
                .list_downloads(None, Some(DownloadStatus::Downloading), None)
        {
            for item in downloading {
                if item.source_kind == TransferSourceKind::Torrent {
                    let _ = self.pause_download(&item.id).await;
                }
            }
        }
        self.cancel_power_countdown();
        self.notify_snapshot();
        Ok(())
    }

    /// Resumes all paused transfers in the queue.
    pub async fn resume_all(&self) -> Result<(), EngineError> {
        let paused = self
            .inner
            .db
            .list_downloads(None, Some(DownloadStatus::Paused), None)?;
        let settings = self.inner.db.get_settings()?;
        for item in paused {
            if item.source_kind == TransferSourceKind::Torrent {
                let _ = self
                    .inner
                    .torrent
                    .activate_torrent_handle(&self.inner.db, &settings, &item, None, None)
                    .await;
            } else {
                let _ =
                    self.inner
                        .db
                        .update_download_status(&item.id, DownloadStatus::Queued, None);
            }
        }
        self.reconcile_queue().await;
        self.notify_snapshot();
        Ok(())
    }

    /// Immediately promotes all `Scheduled` transfers into `Queued` and begins dispatching them.
    pub async fn start_queue_now(&self) -> Result<(), EngineError> {
        let scheduled =
            self.inner
                .db
                .list_downloads(None, Some(DownloadStatus::Scheduled), None)?;
        for item in scheduled {
            let _ = self
                .inner
                .db
                .update_download_status(&item.id, DownloadStatus::Queued, None);
        }
        self.reconcile_queue().await;
        self.notify_snapshot();
        Ok(())
    }

    /// Updates queue priorities according to `ordered_ids` (index 0 gets highest priority).
    pub async fn reorder_queue(&self, ordered_ids: Vec<String>) -> Result<(), EngineError> {
        let total = i32::try_from(ordered_ids.len()).unwrap_or(i32::MAX);
        let updates: Vec<(String, i32)> = ordered_ids
            .into_iter()
            .enumerate()
            .map(|(idx, id)| (id, total.saturating_sub(i32::try_from(idx).unwrap_or(0))))
            .collect();
        self.inner.db.update_download_priorities(updates)?;
        self.reconcile_queue().await;
        self.notify_snapshot();
        Ok(())
    }

    pub async fn set_download_priority(&self, id: &str, priority: i32) -> Result<(), EngineError> {
        self.inner
            .db
            .update_download_priorities(vec![(id.to_owned(), priority)])?;
        self.reconcile_queue().await;
        self.notify_snapshot();
        Ok(())
    }

    /// Resumes a paused or failed transfer from persisted segment offsets (or starts queued).
    pub async fn resume_download(&self, id: &str) -> Result<(), EngineError> {
        let Some(existing) = self.inner.db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        if existing.status == DownloadStatus::Completed {
            return Ok(());
        }
        if existing.source_kind == TransferSourceKind::Torrent {
            let settings = self.inner.db.get_settings()?;
            self.inner
                .torrent
                .activate_torrent_handle(&self.inner.db, &settings, &existing, None, None)
                .await?;
            self.notify_snapshot();
            return Ok(());
        }
        {
            let active = self.inner.active.lock().await;
            if active.contains_key(id) {
                return Ok(());
            }
        }

        self.inner
            .db
            .update_download_status(id, DownloadStatus::Queued, None)?;
        self.notify_snapshot();
        self.reconcile_queue().await;
        Ok(())
    }

    /// Cancels a transfer, stops workers, removes DB rows, and cleans up `.part` / downloaded files if requested.
    pub async fn cancel_download(&self, id: &str, delete_files: bool) -> Result<(), EngineError> {
        self.remove_downloads(vec![id.to_owned()], delete_files, false)
            .await?;
        Ok(())
    }

    /// Removes one or more downloads from the DB, stopping active workers, deleting `.part` caches,
    /// and optionally deleting or recycling final files on disk.
    pub async fn remove_downloads(
        &self,
        ids: Vec<String>,
        delete_files: bool,
        move_to_recycle_bin: bool,
    ) -> Result<u32, EngineError> {
        let mut removed = 0u32;
        for id in ids {
            let _ = self.pause_download(&id).await;
            if let Some(item) = self.inner.db.get_download(&id)? {
                if item.source_kind == TransferSourceKind::Torrent {
                    self.inner.torrent.remove_torrent(&id, delete_files).await;
                }
                if let Some(temp_path) = item.temp_path {
                    let _ =
                        tokio::fs::remove_file(to_windows_long_path(Path::new(&temp_path))).await;
                }
                if delete_files && item.source_kind != TransferSourceKind::Torrent {
                    let save_path = PathBuf::from(&item.save_path);
                    let recycle = move_to_recycle_bin;
                    tokio::task::spawn_blocking(move || trash_or_delete_file(&save_path, recycle))
                        .await
                        .map_err(|err| EngineError::Io(err.to_string()))??;
                }
                if self.inner.db.delete_download(&id).is_ok() {
                    removed += 1;
                }
            }
        }
        self.notify_snapshot();
        self.reconcile_queue().await;
        Ok(removed)
    }

    /// Pauses multiple transfers in a single batch and reconciles queue once.
    pub async fn bulk_pause_downloads(&self, ids: Vec<String>) -> Result<(), EngineError> {
        for id in ids {
            let _ = self.pause_download(&id).await;
        }
        self.notify_snapshot();
        self.reconcile_queue().await;
        Ok(())
    }

    /// Resumes multiple paused or failed transfers in a single batch and reconciles queue once.
    pub async fn bulk_resume_downloads(&self, ids: Vec<String>) -> Result<(), EngineError> {
        let settings = self.inner.db.get_settings()?;
        for id in ids {
            if let Ok(Some(existing)) = self.inner.db.get_download(&id) {
                if existing.status == DownloadStatus::Completed {
                    continue;
                }
                if existing.source_kind == TransferSourceKind::Torrent {
                    let _ = self
                        .inner
                        .torrent
                        .activate_torrent_handle(&self.inner.db, &settings, &existing, None, None)
                        .await;
                    continue;
                }
                let is_active = {
                    let active = self.inner.active.lock().await;
                    active.contains_key(&id)
                };
                if !is_active {
                    let _ = self
                        .inner
                        .db
                        .update_download_status(&id, DownloadStatus::Queued, None);
                }
            }
        }
        self.notify_snapshot();
        self.reconcile_queue().await;
        Ok(())
    }

    /// Deletes all paused transfers and their `.part` files in the given library (or all libraries).
    pub async fn clear_paused_downloads(
        &self,
        library_id: Option<&str>,
    ) -> Result<u32, EngineError> {
        let paused =
            self.inner
                .db
                .list_downloads(library_id, Some(DownloadStatus::Paused), None)?;
        let ids = paused.into_iter().map(|item| item.id).collect();
        self.remove_downloads(ids, false, false).await
    }

    /// Removes completed entries from the queue and clears history without deleting files on disk.
    pub async fn clear_completed_downloads(
        &self,
        library_id: Option<&str>,
    ) -> Result<u32, EngineError> {
        let completed =
            self.inner
                .db
                .list_downloads(library_id, Some(DownloadStatus::Completed), None)?;
        let ids: Vec<String> = completed.into_iter().map(|item| item.id).collect();
        let removed = self.remove_downloads(ids, false, false).await?;
        self.inner.db.clear_history(library_id)?;
        self.notify_snapshot();
        Ok(removed)
    }

    /// Re-enqueues a fresh download using an existing item's URL, directory, category, and auth headers.
    pub async fn redownload_item(&self, id: &str) -> Result<DownloadItem, EngineError> {
        let Some(existing) = self.inner.db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        let save_dir = Path::new(&existing.save_path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| ".".to_owned());

        if existing.source_kind == TransferSourceKind::Torrent {
            let selected_indices: Option<Vec<u32>> = existing
                .torrent_files_json
                .as_deref()
                .and_then(|raw| serde_json::from_str::<Vec<TorrentFileEntry>>(raw).ok())
                .map(|entries| {
                    entries
                        .into_iter()
                        .filter(|f| f.selected)
                        .map(|f| f.index)
                        .collect()
                });
            return self
                .start_torrent(EnqueueTorrentInput {
                    library_id: existing.library_id,
                    source: existing.url,
                    torrent_bytes_base64: None,
                    save_dir,
                    selected_file_indices: selected_indices,
                    initial_peers: None,
                    priority: Some(existing.priority),
                    start_paused: false,
                })
                .await;
        }

        let stored_headers: StoredHeadersPayload =
            serde_json::from_str(&existing.headers_json).unwrap_or_default();

        self.start_download_with_headers(
            EnqueueDownloadInput {
                library_id: existing.library_id,
                url: existing.url,
                filename_override: Some(existing.filename),
                save_dir,
                category: Some(existing.category),
                apply_routing: Some(false),
                referrer: existing.referrer,
                user_agent: existing.user_agent,
                basic_auth_username: stored_headers.basic_auth_username,
                basic_auth_password: stored_headers.basic_auth_password,
                expected_sha256: existing.expected_sha256,
                max_connections: Some(existing.max_connections),
                priority: Some(existing.priority),
                start_paused: false,
                schedule_for_next_window: Some(false),
                scheduled_for: None,
            },
            stored_headers.custom_headers,
        )
        .await
    }

    /// Replaces the source URL of an incomplete/failed download while keeping saved `.part` progress,
    /// segments, filename, and save directory intact, and optionally resumes immediately.
    pub async fn refresh_download_url(
        &self,
        id: &str,
        new_url: String,
        resume_now: bool,
    ) -> Result<DownloadItem, EngineError> {
        let valid_url = crate::validate_http_url(&new_url)?;
        let Some(existing) = self.inner.db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        if existing.status == DownloadStatus::Completed {
            return Err(EngineError::Conflict(
                "cannot refresh URL of a completed download".to_owned(),
            ));
        }

        let is_active = {
            let active = self.inner.active.lock().await;
            active.contains_key(id)
        };
        if is_active {
            let _ = self.pause_download(id).await;
        }

        let Some(mut item) = self.inner.db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        item.url = valid_url;
        item.final_url = None;
        item.error_message = None;
        item.speed_bytes_per_sec = 0;
        item.status = if resume_now {
            DownloadStatus::Queued
        } else {
            DownloadStatus::Paused
        };
        item.updated_at = Utc::now().timestamp_millis();

        let stored = self.inner.db.upsert_download(item)?;
        self.notify_snapshot();
        if resume_now {
            self.reconcile_queue().await;
        }
        Ok(stored)
    }

    /// Updates a non-completed download's category and final destination directory without interrupting streaming.
    pub async fn update_download_destination(
        &self,
        id: &str,
        category: Category,
        save_dir: &str,
    ) -> Result<DownloadItem, EngineError> {
        let trimmed_dir = save_dir.trim();
        if trimmed_dir.is_empty() {
            return Err(EngineError::InvalidInput(
                "destination directory cannot be empty".to_owned(),
            ));
        }
        let Some(existing) = self.inner.db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        if existing.status == DownloadStatus::Completed {
            return Err(EngineError::Conflict(
                "cannot relocate a completed download from active destination controls".to_owned(),
            ));
        }

        let target_dir = PathBuf::from(trimmed_dir);
        let candidate = target_dir.join(&existing.filename);
        let next_save_path = if candidate == Path::new(&existing.save_path) {
            candidate
        } else {
            deduplicate_path(&target_dir, &existing.filename)
        };
        let next_save_path_str = next_save_path.to_string_lossy().into_owned();

        self.inner
            .db
            .update_download_destination(id, category, &next_save_path_str)?;
        self.notify_snapshot();
        self.inner
            .db
            .get_download(id)?
            .ok_or_else(|| EngineError::NotFound(format!("download '{id}' not found")))
    }

    fn sync_destination_from_db(&self, item: &mut DownloadItem) {
        if let Ok(Some(latest)) = self.inner.db.get_download(&item.id) {
            item.category = latest.category;
            item.save_path = latest.save_path;
        }
    }

    /// Runs manual checksum verification (`SHA-256`, `SHA-1`, `MD5`, `CRC32`) on a completed download and updates DB state.
    pub async fn verify_download_checksum(
        &self,
        id: &str,
        algorithm: ChecksumAlgorithm,
        expected: Option<String>,
    ) -> Result<ChecksumReport, EngineError> {
        let Some(mut item) = self.inner.db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        if item.status != DownloadStatus::Completed {
            return Err(EngineError::Conflict(
                "checksum verification requires a completed download".to_owned(),
            ));
        }

        let report = verify_file_checksum(Path::new(&item.save_path), algorithm, expected).await?;
        item.verified_hash = Some(report.computed_hex.clone());
        item.integrity_status = report.integrity_status;
        item.updated_at = Utc::now().timestamp_millis();
        self.inner.db.upsert_download(item)?;
        self.notify_snapshot();
        Ok(report)
    }

    /// Runs non-extracting ZIP archive CRC integrity verification (`Archive Verified` / `Hash Mismatch`).
    pub async fn verify_download_archive(
        &self,
        id: &str,
    ) -> Result<ArchiveVerifyReport, EngineError> {
        let Some(mut item) = self.inner.db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        if item.status != DownloadStatus::Completed {
            return Err(EngineError::Conflict(
                "archive verification requires a completed download".to_owned(),
            ));
        }

        let report = verify_zip_archive(Path::new(&item.save_path)).await?;
        item.integrity_status = report.integrity_status;
        item.updated_at = Utc::now().timestamp_millis();
        self.inner.db.upsert_download(item)?;
        self.notify_snapshot();
        Ok(report)
    }

    /// Gracefully pauses all active transfers before application exit / DB checkpoint.
    pub fn pause_all_blocking(&self) {
        self.inner.shutdown_supervisor.cancel();
        let manager = self.clone();
        self.inner.runtime.block_on(async move {
            let ids: Vec<String> = {
                let active = manager.inner.active.lock().await;
                active.keys().cloned().collect()
            };
            for id in ids {
                let _ = manager.pause_download(&id).await;
            }
            if let Ok(downloading) =
                manager
                    .inner
                    .db
                    .list_downloads(None, Some(DownloadStatus::Downloading), None)
            {
                for item in downloading {
                    if item.source_kind == TransferSourceKind::Torrent {
                        let _ = manager
                            .inner
                            .torrent
                            .pause_torrent(&manager.inner.db, &item.id)
                            .await;
                    }
                }
            }
            let _ = manager.inner.db.flush();
        });
    }

    /// Waits until a download leaves active execution (helper useful for deterministic integration tests).
    pub async fn wait_until_idle(&self, id: &str) -> Result<DownloadItem, EngineError> {
        let done_rx = {
            let active = self.inner.active.lock().await;
            active.get(id).map(|entry| entry.done_rx.clone())
        };
        if let Some(mut rx) = done_rx {
            while !*rx.borrow() {
                if rx.changed().await.is_err() {
                    break;
                }
            }
        }
        self.inner
            .db
            .get_download(id)?
            .ok_or_else(|| EngineError::NotFound(format!("download '{id}' not found")))
    }

    async fn spawn_transfer_task(&self, id: String, connection_budget: u8) {
        let cancel = CancellationToken::new();
        let (done_tx, done_rx) = watch::channel(false);

        {
            let mut active = self.inner.active.lock().await;
            if active.contains_key(&id) {
                return;
            }
            active.insert(
                id.clone(),
                ActiveTransfer {
                    cancel: cancel.clone(),
                    done_rx,
                    allocated_connections: u16::from(connection_budget),
                },
            );
        }

        let manager = self.clone();
        self.inner.runtime.spawn(async move {
            manager.run_transfer(&id, connection_budget, cancel).await;
            {
                let mut active = manager.inner.active.lock().await;
                active.remove(&id);
            }
            let _ = done_tx.send(true);
            manager.notify_snapshot_force();
            manager.inner.reconcile_notify.notify_one();
        });
    }

    async fn run_transfer(&self, id: &str, connection_budget: u8, cancel: CancellationToken) {
        let Some(mut item) = self.inner.db.get_download(id).ok().flatten() else {
            return;
        };
        let settings = match self.inner.db.get_settings() {
            Ok(s) => s,
            Err(err) => {
                self.fail_transfer(&mut item, err.to_string());
                return;
            }
        };
        if item.source_kind == TransferSourceKind::Torrent {
            if let Err(err) = self
                .inner
                .torrent
                .activate_torrent_handle(&self.inner.db, &settings, &item, None, None)
                .await
            {
                self.fail_transfer(&mut item, err.to_string());
            }
            return;
        }

        let client = match self.get_http_client(&settings).await {
            Ok(c) => c,
            Err(err) => {
                self.fail_transfer(&mut item, err.to_string());
                return;
            }
        };

        let req_headers = extract_request_headers(&item);

        // Transition to Probing
        self.sync_destination_from_db(&mut item);
        item.status = DownloadStatus::Probing;
        item.error_message = None;
        item.updated_at = Utc::now().timestamp_millis();
        let _ = self.inner.db.upsert_download(item.clone());
        self.notify_snapshot();

        let probe = tokio::select! {
            _ = cancel.cancelled() => {
                self.pause_transfer_state(&mut item, None);
                return;
            }
            res = probe_url(&client, &item.url, &req_headers) => {
                match res {
                    Ok(meta) => meta,
                    Err(err) => {
                        self.fail_transfer(&mut item, err.to_string());
                        return;
                    }
                }
            }
        };

        if let Some(ref warn_msg) = probe.warning {
            self.fail_transfer(&mut item, warn_msg.clone());
            return;
        }

        // Populate server-advertised SHA-256 header when auto_verify_sha256 is active
        if item.expected_sha256.is_none()
            && settings.auto_verify_sha256
            && let Some(ref hdr_sha) = probe.header_sha256
        {
            item.expected_sha256 = Some(hdr_sha.clone());
        }

        // Re-sync destination in case the user changed Save To / Category while probing
        self.sync_destination_from_db(&mut item);

        // Resolve final save_path and .part temp_path on initial start; keep existing paths on resume
        let save_dir = Path::new(&item.save_path)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        let is_fresh = item.temp_path.is_none();
        if is_fresh {
            let desired_name = if item.filename != "pending_download" {
                sanitize_windows_filename(&item.filename)
            } else {
                probe.filename.clone()
            };
            let final_path = deduplicate_path(&save_dir, &desired_name);
            let final_name = final_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&desired_name)
                .to_owned();

            let cache_dir = if !settings.temp_cache_path.trim().is_empty() {
                PathBuf::from(&settings.temp_cache_path)
            } else {
                save_dir.clone()
            };
            let part_path = cache_dir.join(format!("{}.dropdock.part", item.id));
            item.filename = final_name;
            item.save_path = final_path.to_string_lossy().into_owned();
            item.temp_path = Some(part_path.to_string_lossy().into_owned());
        }

        let existing_segments = self.inner.db.list_segments(&item.id).unwrap_or_default();
        let etag_changed = item.downloaded_bytes > 0
            && match (&item.etag, &probe.etag) {
                (Some(prev), Some(curr)) => prev != curr,
                _ => false,
            };
        let total_changed = item.downloaded_bytes > 0
            && match (item.total_bytes, probe.total_bytes) {
                (Some(prev), Some(curr)) => prev != curr,
                _ => false,
            };

        item.final_url = Some(probe.final_url.clone());
        item.total_bytes = probe.total_bytes;
        item.resumable = probe.resumable;
        item.mime_type = probe.content_type.clone();
        if probe.etag.is_some() {
            item.etag = probe.etag.clone();
        }
        if probe.last_modified.is_some() {
            item.last_modified = probe.last_modified.clone();
        }

        // Pre-flight disk space check
        if let Some(required_bytes) = probe.total_bytes {
            let remaining_needed = required_bytes.saturating_sub(item.downloaded_bytes);
            if let Ok(avail) = self.check_available_space(&save_dir)
                && avail < remaining_needed
            {
                self.pause_transfer_state(
                    &mut item,
                    Some(format!(
                        "Insufficient disk space: need {} bytes, {} available",
                        remaining_needed, avail
                    )),
                );
                return;
            }
            if let Some(ref temp) = item.temp_path
                && let Some(temp_parent) = Path::new(temp).parent()
                && let Ok(avail) = self.check_available_space(temp_parent)
                && avail < remaining_needed
            {
                self.pause_transfer_state(
                    &mut item,
                    Some(format!(
                        "Insufficient disk space in cache directory: need {} bytes, {} available",
                        remaining_needed, avail
                    )),
                );
                return;
            }
        }

        let mut segments = if !is_fresh
            && !existing_segments.is_empty()
            && !etag_changed
            && !total_changed
            && probe.resumable
        {
            existing_segments
        } else {
            if etag_changed || total_changed || (!probe.resumable && item.downloaded_bytes > 0) {
                if let Some(ref temp) = item.temp_path {
                    let _ = tokio::fs::remove_file(to_windows_long_path(Path::new(temp))).await;
                }
                item.downloaded_bytes = 0;
            }
            let effective_conns = item.max_connections.min(connection_budget).max(1);
            let planned = plan_initial_segments(
                &item.id,
                probe.total_bytes,
                effective_conns,
                probe.resumable,
            );
            let _ = self.inner.db.upsert_segments(&item.id, planned.clone());
            planned
        };

        let mut active_probe = probe;
        loop {
            let transfer_outcome = self
                .execute_download_phase(
                    &client,
                    &mut item,
                    &active_probe,
                    &req_headers,
                    &mut segments,
                    connection_budget,
                    &cancel,
                )
                .await;

            match transfer_outcome {
                PhaseOutcome::Completed => break,
                PhaseOutcome::Paused(reason) => {
                    self.pause_transfer_state(&mut item, reason);
                    return;
                }
                PhaseOutcome::Failed(err_msg) => {
                    self.fail_transfer(&mut item, err_msg);
                    return;
                }
                PhaseOutcome::RestartFromZero => {
                    info!(download_id = %item.id, "Server asset changed on resume; re-probing and restarting from byte 0");
                    if let Some(ref temp) = item.temp_path {
                        let _ = tokio::fs::remove_file(to_windows_long_path(Path::new(temp))).await;
                    }
                    item.downloaded_bytes = 0;
                    match probe_url(&client, &item.url, &req_headers).await {
                        Ok(refreshed) => {
                            active_probe = refreshed;
                            item.final_url = Some(active_probe.final_url.clone());
                            item.etag = active_probe.etag.clone();
                            item.last_modified = active_probe.last_modified.clone();
                            item.total_bytes = active_probe.total_bytes;
                            item.resumable = active_probe.resumable;
                        }
                        Err(err) => {
                            self.fail_transfer(&mut item, err.to_string());
                            return;
                        }
                    }
                    let effective_conns = item.max_connections.min(connection_budget).max(1);
                    segments = plan_initial_segments(
                        &item.id,
                        item.total_bytes,
                        effective_conns,
                        item.resumable,
                    );
                    let _ = self.inner.db.upsert_segments(&item.id, segments.clone());
                }
            }
        }

        self.finalize_and_verify(&mut item, &segments, &active_probe.final_url)
            .await;
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_download_phase(
        &self,
        client: &Client,
        item: &mut DownloadItem,
        probe: &ProbeMetadata,
        req_headers: &RequestHeaders,
        segments: &mut [SegmentItem],
        connection_budget: u8,
        cancel: &CancellationToken,
    ) -> PhaseOutcome {
        self.sync_destination_from_db(item);
        item.status = DownloadStatus::Downloading;
        item.updated_at = Utc::now().timestamp_millis();
        let _ = self.inner.db.upsert_download(item.clone());
        self.notify_snapshot();

        let Some(ref part_str) = item.temp_path else {
            return PhaseOutcome::Failed("missing temp path".to_owned());
        };
        let part_path = PathBuf::from(part_str);

        let writer_handle = match WriterHandle::open(&part_path, item.total_bytes).await {
            Ok(handle) => handle,
            Err(err) => {
                let msg = err.to_string();
                if msg.contains("disk full") {
                    return PhaseOutcome::Paused(Some(msg));
                }
                return PhaseOutcome::Failed(msg);
            }
        };

        let windows_vec: Vec<SegmentProgressWindow> = segments
            .iter()
            .map(|seg| SegmentProgressWindow {
                segment_index: seg.segment_index,
                start_byte: seg.start_byte,
                current_offset: seg.start_byte.saturating_add(seg.downloaded_bytes),
                end_byte: seg.end_byte,
                active: false,
                completed: seg.status == SegmentStatus::Completed,
            })
            .collect();

        let total_written = Arc::new(AtomicU64::new(
            segments.iter().map(|s| s.downloaded_bytes).sum(),
        ));
        let restart_flag = Arc::new(AtomicBool::new(false));
        let phase_cancel = cancel.child_token();

        let shared_windows = Arc::new(AsyncMutex::new(windows_vec));
        let fatal_error: Arc<AsyncMutex<Option<String>>> = Arc::new(AsyncMutex::new(None));
        let segment_speeds: Arc<Mutex<HashMap<u32, u64>>> = Arc::new(Mutex::new(HashMap::new()));

        let worker_count = if !item.resumable || item.total_bytes.is_none() {
            1
        } else {
            usize::from(item.max_connections.min(connection_budget).max(1))
                .min(segments.len().max(1))
        };

        let db_ticker = self.inner.db.clone();
        let dl_id_ticker = item.id.clone();
        let total_written_ticker = total_written.clone();
        let windows_ticker = shared_windows.clone();
        let speeds_ticker = segment_speeds.clone();
        let ticker_cancel = phase_cancel.clone();
        let progress_notify = Arc::new(Notify::new());
        let ticker_notify = progress_notify.clone();
        let manager_ticker = self.clone();

        let progress_task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(300));
            let mut last_bytes = total_written_ticker.load(Ordering::Relaxed);
            let mut last_time = Instant::now();

            loop {
                tokio::select! {
                    _ = ticker_cancel.cancelled() => break,
                    _ = ticker_notify.notified() => {
                        // Brief coalesce window so simultaneous worker claims land in one batch.
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                    _ = interval.tick() => {}
                }

                let now_bytes = total_written_ticker.load(Ordering::Relaxed);
                let now_time = Instant::now();
                let dt = now_time.duration_since(last_time).as_secs_f64().max(0.05);
                let speed = ((now_bytes.saturating_sub(last_bytes)) as f64 / dt) as u64;
                last_bytes = now_bytes;
                last_time = now_time;

                let seg_updates = {
                    let guard = windows_ticker.lock().await;
                    let speed_map = speeds_ticker.lock().ok();
                    guard
                        .iter()
                        .map(|w| {
                            let s = speed_map
                                .as_ref()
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
                                speed_bytes_per_sec: if w.active { s } else { 0 },
                                status,
                            }
                        })
                        .collect::<Vec<_>>()
                };

                let _ = db_ticker.flush_progress_batch_async(vec![ProgressBatchUpdate {
                    download_id: dl_id_ticker.clone(),
                    downloaded_bytes: now_bytes,
                    speed_bytes_per_sec: speed,
                    segment_updates: seg_updates,
                }]);
                manager_ticker.notify_snapshot();
            }
        });

        let worker_ctx = Arc::new(WorkerContext {
            download_id: item.id.clone(),
            client: client.clone(),
            url: probe.final_url.clone(),
            headers: req_headers.clone(),
            etag: item.etag.clone(),
            last_modified: item.last_modified.clone(),
            resumable: item.resumable,
            known_total: item.total_bytes,
            writer: writer_handle.writer.clone(),
            speed_limiter: self.inner.speed_limiter.clone(),
            windows: shared_windows.clone(),
            total_written: total_written.clone(),
            restart_flag: restart_flag.clone(),
            fatal_error: fatal_error.clone(),
            cancel: phase_cancel.clone(),
            seg_speeds: segment_speeds.clone(),
            progress_notify,
            live_workers: Arc::new(AtomicUsize::new(worker_count.max(1))),
            connected_workers: Arc::new(AtomicUsize::new(0)),
            any_worker_connected: Arc::new(AtomicBool::new(false)),
        });

        let mut worker_handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let shared_ctx = worker_ctx.clone();
            worker_handles.push(tokio::spawn(async move {
                worker_loop(shared_ctx).await;
            }));
        }

        for handle in worker_handles {
            let _ = handle.await;
        }
        phase_cancel.cancel();
        let _ = progress_task.await;

        let final_windows = shared_windows.lock().await;
        let updated_segments: Vec<SegmentItem> = final_windows
            .iter()
            .map(|w| SegmentItem {
                id: 0,
                download_id: item.id.clone(),
                segment_index: w.segment_index,
                start_byte: w.start_byte,
                end_byte: w.end_byte,
                downloaded_bytes: w.current_offset.saturating_sub(w.start_byte),
                status: if w.completed {
                    SegmentStatus::Completed
                } else if cancel.is_cancelled() {
                    SegmentStatus::Paused
                } else {
                    SegmentStatus::Failed
                },
                speed_bytes_per_sec: 0,
                error_message: None,
            })
            .collect();
        drop(final_windows);

        let _ = self.inner.db.upsert_segments(&item.id, updated_segments);
        item.downloaded_bytes = total_written.load(Ordering::Relaxed);
        item.speed_bytes_per_sec = 0;

        if restart_flag.load(Ordering::Acquire) {
            let _ = writer_handle.finish().await;
            return PhaseOutcome::RestartFromZero;
        }

        if let Some(err_msg) = fatal_error.lock().await.clone() {
            let _ = writer_handle.finish().await;
            if err_msg.contains("disk full") {
                return PhaseOutcome::Paused(Some(err_msg));
            }
            return PhaseOutcome::Failed(err_msg);
        }

        if cancel.is_cancelled() {
            if let Err(err) = writer_handle.finish().await {
                let msg = err.to_string();
                if msg.contains("disk full") {
                    return PhaseOutcome::Paused(Some(msg));
                }
                return PhaseOutcome::Failed(msg);
            }
            return PhaseOutcome::Paused(None);
        }

        if let Err(err) = writer_handle.finish().await {
            let msg = err.to_string();
            if msg.contains("disk full") {
                return PhaseOutcome::Paused(Some(msg));
            }
            return PhaseOutcome::Failed(msg);
        }

        PhaseOutcome::Completed
    }

    async fn finalize_and_verify(
        &self,
        item: &mut DownloadItem,
        _segments: &[SegmentItem],
        final_url: &str,
    ) {
        self.sync_destination_from_db(item);
        item.status = DownloadStatus::Finalizing;
        item.speed_bytes_per_sec = 0;
        item.updated_at = Utc::now().timestamp_millis();
        let _ = self.inner.db.upsert_download(item.clone());
        self.notify_snapshot();

        let Some(ref part_str) = item.temp_path else {
            self.fail_transfer(
                item,
                "missing temporary file during finalization".to_owned(),
            );
            return;
        };
        let part_path = to_windows_long_path(Path::new(part_str));
        let save_path = to_windows_long_path(Path::new(&item.save_path));

        if let Some(expected_total) = item.total_bytes
            && item.downloaded_bytes != expected_total
        {
            self.fail_transfer(
                item,
                format!(
                    "downloaded size mismatch: expected {} bytes, got {}",
                    expected_total, item.downloaded_bytes
                ),
            );
            return;
        }

        if let Some(parent) = save_path.parent()
            && let Err(err) = tokio::fs::create_dir_all(parent).await
        {
            self.fail_transfer(item, format!("failed creating destination folder: {err}"));
            return;
        }

        if let Err(rename_err) = tokio::fs::rename(&part_path, &save_path).await {
            debug!(error = %rename_err, "Atomic rename failed; copying across volumes");
            if let Err(copy_err) = tokio::fs::copy(&part_path, &save_path).await {
                self.fail_transfer(
                    item,
                    format!("failed moving completed file to destination: {copy_err}"),
                );
                return;
            }
            let _ = tokio::fs::remove_file(&part_path).await;
        }

        let integrity = if let Some(ref expected_hex) = item.expected_sha256
            && !expected_hex.trim().is_empty()
        {
            item.status = DownloadStatus::Verifying;
            item.integrity_status = IntegrityStatus::Verifying;
            let _ = self.inner.db.upsert_download(item.clone());
            self.notify_snapshot();

            let verify_path = save_path.clone();
            let hash_res = tokio::task::spawn_blocking(move || compute_file_sha256(&verify_path))
                .await
                .map_err(|err| EngineError::Io(err.to_string()))
                .and_then(|r| r);

            match hash_res {
                Ok(actual_hex) => {
                    item.verified_hash = Some(actual_hex.clone());
                    if actual_hex.eq_ignore_ascii_case(expected_hex.trim()) {
                        IntegrityStatus::Sha256Verified
                    } else {
                        item.integrity_status = IntegrityStatus::HashMismatch;
                        self.fail_transfer(
                            item,
                            format!(
                                "SHA-256 mismatch: expected {}, got {}",
                                expected_hex.trim(),
                                actual_hex
                            ),
                        );
                        return;
                    }
                }
                Err(err) => {
                    self.fail_transfer(item, format!("checksum verification failed: {err}"));
                    return;
                }
            }
        } else {
            IntegrityStatus::Completed
        };

        if let Err(err) = write_zone_identifier(
            Path::new(&item.save_path),
            item.referrer.as_deref(),
            final_url,
        ) {
            warn!(error = %err, "Failed applying Mark-of-the-Web");
        }

        let post_summary = if let Ok(post_settings) = self.inner.db.get_settings() {
            execute_post_download_actions(Path::new(&item.save_path), &post_settings).await
        } else {
            Default::default()
        };
        let final_integrity = if matches!(
            post_summary.defender_outcome,
            Some(DefenderScanOutcome::ThreatDetected)
        ) {
            item.error_message =
                Some("Windows Defender flagged a potential threat in this download".to_owned());
            IntegrityStatus::HashMismatch
        } else {
            if let Some(extract_err) = post_summary.extract_error {
                item.error_message = Some(extract_err);
            }
            integrity
        };

        let completed_at = Utc::now().timestamp_millis();
        item.status = DownloadStatus::Completed;
        item.integrity_status = final_integrity;
        item.temp_path = None;
        // Scrub persisted Cookie / Basic Auth credentials once transfer completes.
        item.headers_json = "{}".to_owned();
        item.completed_at = Some(completed_at);
        item.updated_at = completed_at;

        if let Err(err) = self.inner.db.upsert_download(item.clone()) {
            warn!(error = %err, "Failed updating completed download row");
        }
        let _ = self.inner.db.record_history(DownloadHistoryItem {
            id: Uuid::new_v4().to_string(),
            download_id: Some(item.id.clone()),
            library_id: item.library_id.clone(),
            filename: item.filename.clone(),
            url: item.url.clone(),
            save_path: item.save_path.clone(),
            category: item.category,
            total_bytes: item.total_bytes.or(Some(item.downloaded_bytes)),
            status: DownloadStatus::Completed,
            integrity_status: final_integrity,
            completed_at,
        });
        let _ = self.inner.db.flush();
        self.notify_snapshot_force();
    }

    fn pause_transfer_state(&self, item: &mut DownloadItem, reason: Option<String>) {
        self.sync_destination_from_db(item);
        item.status = DownloadStatus::Paused;
        item.speed_bytes_per_sec = 0;
        item.error_message = reason;
        item.updated_at = Utc::now().timestamp_millis();
        let _ = self.inner.db.upsert_download(item.clone());
        let _ = self.inner.db.flush();
        self.notify_snapshot_force();
    }

    fn fail_transfer(&self, item: &mut DownloadItem, reason: String) {
        self.sync_destination_from_db(item);
        item.status = DownloadStatus::Failed;
        item.speed_bytes_per_sec = 0;
        item.error_message = Some(reason);
        item.updated_at = Utc::now().timestamp_millis();
        let _ = self.inner.db.upsert_download(item.clone());
        let _ = self.inner.db.flush();
        self.notify_snapshot_force();
    }
}

enum PhaseOutcome {
    Completed,
    Paused(Option<String>),
    Failed(String),
    RestartFromZero,
}

struct WorkerContext {
    download_id: String,
    client: Client,
    url: String,
    headers: RequestHeaders,
    etag: Option<String>,
    last_modified: Option<String>,
    resumable: bool,
    known_total: Option<u64>,
    writer: crate::writer::PositionalWriter,
    speed_limiter: SpeedLimitCoordinator,
    windows: Arc<AsyncMutex<Vec<SegmentProgressWindow>>>,
    total_written: Arc<AtomicU64>,
    restart_flag: Arc<AtomicBool>,
    fatal_error: Arc<AsyncMutex<Option<String>>>,
    cancel: CancellationToken,
    seg_speeds: Arc<Mutex<HashMap<u32, u64>>>,
    progress_notify: Arc<Notify>,
    live_workers: Arc<AtomicUsize>,
    connected_workers: Arc<AtomicUsize>,
    any_worker_connected: Arc<AtomicBool>,
}

struct ConnectedWorkerGuard {
    counter: Arc<AtomicUsize>,
}

impl Drop for ConnectedWorkerGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Atomically retires an excess worker while guaranteeing at least one worker remains alive.
fn try_retire_excess_worker(live_workers: &AtomicUsize) -> bool {
    let mut current = live_workers.load(Ordering::Acquire);
    while current > 1 {
        match live_workers.compare_exchange_weak(
            current,
            current - 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return true,
            Err(observed) => current = observed,
        }
    }
    false
}

async fn claim_next_window(
    windows: &AsyncMutex<Vec<SegmentProgressWindow>>,
) -> Option<SegmentProgressWindow> {
    let mut guard = windows.lock().await;
    if let Some(pending) = guard
        .iter_mut()
        .find(|w| !w.active && !w.completed && (w.end_byte == 0 || w.current_offset <= w.end_byte))
    {
        pending.active = true;
        return Some(pending.clone());
    }

    if let Some(stolen) = steal_segment_range(&mut guard) {
        return Some(stolen);
    }
    None
}

async fn worker_loop(ctx: Arc<WorkerContext>) {
    let mut sole_worker_limit_retries: u8 = 0;

    loop {
        if ctx.cancel.is_cancelled() || ctx.restart_flag.load(Ordering::Acquire) {
            let _ = try_retire_excess_worker(&ctx.live_workers);
            break;
        }

        let Some(win) = claim_next_window(&ctx.windows).await else {
            let _ = try_retire_excess_worker(&ctx.live_workers);
            break;
        };
        ctx.progress_notify.notify_one();
        let seg_idx = win.segment_index;

        let result = download_single_segment(ctx.clone(), seg_idx).await;
        match result {
            Ok(()) => {
                sole_worker_limit_retries = 0;
                let mut guard = ctx.windows.lock().await;
                if let Some(entry) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
                    entry.active = false;
                    entry.completed = true;
                }
                drop(guard);
                if let Ok(mut map) = ctx.seg_speeds.lock() {
                    map.remove(&seg_idx);
                }
                ctx.progress_notify.notify_one();
            }
            Err(TransferFailure::Cancelled) => {
                let mut guard = ctx.windows.lock().await;
                if let Some(entry) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
                    entry.active = false;
                }
                drop(guard);
                if let Ok(mut map) = ctx.seg_speeds.lock() {
                    map.remove(&seg_idx);
                }
                ctx.progress_notify.notify_one();
                let _ = try_retire_excess_worker(&ctx.live_workers);
                break;
            }
            Err(TransferFailure::ConcurrencyLimited {
                retry_after,
                message,
            }) => {
                {
                    let mut guard = ctx.windows.lock().await;
                    if let Some(entry) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
                        entry.active = false;
                    }
                }
                if let Ok(mut map) = ctx.seg_speeds.lock() {
                    map.remove(&seg_idx);
                }
                ctx.progress_notify.notify_one();

                if try_retire_excess_worker(&ctx.live_workers) {
                    debug!(
                        download_id = %ctx.download_id,
                        segment = seg_idx,
                        remaining_workers = ctx.live_workers.load(Ordering::Acquire),
                        reason = %message,
                        "Retiring excess worker after server concurrent-connection cap"
                    );
                    break;
                }

                sole_worker_limit_retries = sole_worker_limit_retries.saturating_add(1);
                if sole_worker_limit_retries <= 5 {
                    let wait = retry_after.unwrap_or(Duration::from_millis(
                        500 * u64::from(sole_worker_limit_retries),
                    ));
                    tokio::select! {
                        _ = ctx.cancel.cancelled() => break,
                        _ = tokio::time::sleep(wait) => {}
                    }
                    continue;
                }

                {
                    let mut guard = ctx.fatal_error.lock().await;
                    if guard.is_none() {
                        *guard = Some(EngineError::Io(message).to_string());
                    }
                }
                ctx.cancel.cancel();
                break;
            }
            Err(TransferFailure::RestartFromZero(_)) => {
                ctx.restart_flag.store(true, Ordering::Release);
                ctx.cancel.cancel();
                break;
            }
            Err(err) => {
                let msg = err.into_engine_error().to_string();
                {
                    let mut guard = ctx.fatal_error.lock().await;
                    if guard.is_none() {
                        *guard = Some(msg);
                    }
                }
                ctx.cancel.cancel();
                break;
            }
        }
    }
}

async fn attempt_segment_once(
    ctx: Arc<WorkerContext>,
    seg_idx: u32,
) -> Result<(), TransferFailure> {
    let (start_byte, mut current_offset, mut end_byte) = {
        let guard = ctx.windows.lock().await;
        let Some(live) = guard.iter().find(|w| w.segment_index == seg_idx) else {
            return Ok(());
        };
        (live.start_byte, live.current_offset, live.end_byte)
    };

    if ctx.known_total.is_some() && end_byte > 0 && current_offset > end_byte {
        return Ok(());
    }
    if ctx.cancel.is_cancelled() {
        return Err(TransferFailure::Cancelled);
    }

    let mut req = apply_request_headers(ctx.client.get(&ctx.url), &ctx.headers);
    if ctx.resumable && end_byte > 0 {
        req = req.header(RANGE, format!("bytes={current_offset}-{end_byte}"));
        if current_offset > start_byte
            && let Some(validator) = ctx.etag.as_deref().or(ctx.last_modified.as_deref())
        {
            req = req.header(IF_RANGE, validator);
        }
    }

    let resp = tokio::select! {
        _ = ctx.cancel.cancelled() => return Err(TransferFailure::Cancelled),
        res = req.send() => res.map_err(|err| classify_reqwest_error(&err))?,
    };

    let status = resp.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        if let Some(total) = ctx.known_total
            && current_offset >= total
        {
            return Ok(());
        }
        return Err(TransferFailure::RestartFromZero(
            "HTTP 416 Range Not Satisfiable on segment".to_owned(),
        ));
    }

    if status == StatusCode::OK && ctx.resumable && current_offset > 0 {
        return Err(TransferFailure::RestartFromZero(
            "Server returned 200 OK instead of 206 Partial Content on resume".to_owned(),
        ));
    }

    if status == StatusCode::OK && ctx.resumable && start_byte > 0 {
        return Err(TransferFailure::RestartFromZero(
            "Server ignored Range header for non-zero offset".to_owned(),
        ));
    }

    if !(status == StatusCode::PARTIAL_CONTENT || status == StatusCode::OK) {
        if status == StatusCode::FORBIDDEN
            || status == StatusCode::TOO_MANY_REQUESTS
            || status == StatusCode::SERVICE_UNAVAILABLE
        {
            let headers = resp.headers().clone();
            let mut resp = resp;
            let body_snippet = resp
                .chunk()
                .await
                .ok()
                .flatten()
                .map(|b| String::from_utf8_lossy(&b[..b.len().min(1024)]).into_owned());
            let has_active_peers = ctx.connected_workers.load(Ordering::Acquire) > 0
                || ctx.any_worker_connected.load(Ordering::Acquire);
            return Err(classify_http_status_with_body(
                status,
                &headers,
                body_snippet.as_deref(),
                has_active_peers,
            ));
        }
        return Err(classify_http_status(status, resp.headers()));
    }

    ctx.any_worker_connected.store(true, Ordering::Release);
    ctx.connected_workers.fetch_add(1, Ordering::AcqRel);
    let _connected_guard = ConnectedWorkerGuard {
        counter: ctx.connected_workers.clone(),
    };

    let bounded = status == StatusCode::PARTIAL_CONTENT && end_byte > 0;
    let mut stream = resp.bytes_stream();
    let mut last_tick = Instant::now();
    let mut bytes_since_tick: u64 = 0;

    loop {
        let next_chunk = tokio::select! {
            _ = ctx.cancel.cancelled() => return Err(TransferFailure::Cancelled),
            chunk = stream.next() => chunk,
        };

        let Some(chunk_res) = next_chunk else {
            break;
        };

        let mut chunk: Bytes = chunk_res.map_err(|err| classify_reqwest_error(&err))?;
        if chunk.is_empty() {
            continue;
        }

        let effective_end = {
            let guard = ctx.windows.lock().await;
            guard
                .iter()
                .find(|w| w.segment_index == seg_idx)
                .map_or(end_byte, |w| w.end_byte)
        };
        end_byte = effective_end;

        if bounded && effective_end > 0 {
            if current_offset > effective_end {
                break;
            }
            let allowed = usize::try_from(effective_end - current_offset + 1).unwrap_or(usize::MAX);
            if chunk.len() > allowed {
                chunk = chunk.slice(..allowed);
            }
        }

        if !ctx
            .speed_limiter
            .acquire_for(&ctx.download_id, chunk.len(), &ctx.cancel)
            .await
        {
            return Err(TransferFailure::Cancelled);
        }

        let len = chunk.len() as u64;
        ctx.writer
            .write_at(current_offset, chunk)
            .await
            .map_err(TransferFailure::Fatal)?;

        current_offset += len;
        bytes_since_tick += len;
        ctx.total_written.fetch_add(len, Ordering::Relaxed);

        {
            let mut guard = ctx.windows.lock().await;
            if let Some(live) = guard.iter_mut().find(|w| w.segment_index == seg_idx) {
                live.current_offset = current_offset;
            }
        }

        let elapsed = last_tick.elapsed();
        if elapsed >= Duration::from_millis(250) {
            let speed = (bytes_since_tick as f64 / elapsed.as_secs_f64()) as u64;
            if let Ok(mut map) = ctx.seg_speeds.lock() {
                map.insert(seg_idx, speed);
            }
            bytes_since_tick = 0;
            last_tick = Instant::now();
        }

        if bounded && effective_end > 0 && current_offset > effective_end {
            break;
        }
    }

    if bounded && end_byte > 0 && current_offset <= end_byte {
        return Err(TransferFailure::Retryable {
            retry_after: None,
            message: format!(
                "segment {seg_idx} ended prematurely at {current_offset} (expected {end_byte})"
            ),
        });
    }

    Ok(())
}

async fn download_single_segment(
    ctx: Arc<WorkerContext>,
    seg_idx: u32,
) -> Result<(), TransferFailure> {
    let cancel_for_sleep = ctx.cancel.clone();

    (move || attempt_segment_once(ctx.clone(), seg_idx))
        .retry(transfer_backoff())
        .when(TransferFailure::is_retryable)
        .sleep(move |dur| {
            let cancel = cancel_for_sleep.clone();
            async move {
                tokio::select! {
                    _ = cancel.cancelled() => {},
                    _ = tokio::time::sleep(dur) => {},
                }
            }
        })
        .adjust(|err, suggested| match err {
            TransferFailure::Retryable {
                retry_after: Some(explicit),
                ..
            } => Some(*explicit),
            _ => suggested,
        })
        .await
}

fn extract_request_headers(item: &DownloadItem) -> RequestHeaders {
    let stored: StoredHeadersPayload = serde_json::from_str(&item.headers_json).unwrap_or_default();
    RequestHeaders {
        user_agent: item.user_agent.clone(),
        referrer: item.referrer.clone(),
        basic_auth_username: stored.basic_auth_username,
        basic_auth_password: stored.basic_auth_password,
        custom_headers: stored.custom_headers,
    }
}

fn compute_file_sha256(path: &Path) -> Result<String, EngineError> {
    let mut file = std::fs::File::open(path).map_err(|err| EngineError::Io(err.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let read = std::io::Read::read(&mut file, &mut buf)
            .map_err(|err| EngineError::Io(err.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::DbConfig;
    use tempfile::TempDir;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn close_app_power_countdown_invokes_callback_and_clears_state() {
        let tmp = TempDir::new().expect("tempdir");
        let cfg = DbConfig {
            db_path: tmp.path().join("dropdock.db"),
            default_downloads_dir: tmp.path().join("Downloads"),
            default_cache_dir: tmp.path().join("Cache"),
        };
        let (db, _) = DbHandle::open(cfg).expect("open db");
        let manager = DownloadManager::new(db.clone(), tokio::runtime::Handle::current());

        let closed = Arc::new(AtomicBool::new(false));
        let closed_clone = closed.clone();
        manager.set_close_app_callback(Arc::new(move || {
            closed_clone.store(true, Ordering::SeqCst);
        }));

        {
            let mut guard = manager.inner.countdown.lock().expect("countdown lock");
            *guard = Some(CountdownInternal {
                action: QueueCompletionAction::CloseApp,
                deadline: Instant::now() - Duration::from_secs(1),
                execute_system_call: true,
            });
        }
        assert!(manager.get_power_countdown().is_some());

        manager.supervisor_tick().await;

        assert!(closed.load(Ordering::SeqCst));
        assert!(manager.get_power_countdown().is_none());

        manager.inner.shutdown_supervisor.cancel();
        db.shutdown().expect("shutdown");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn download_manager_runs_torrent_lifecycle_pause_resume_complete_and_remove() {
        use base64::Engine as _;
        use librqbit::spawn_utils::BlockingSpawner;
        use librqbit::{
            AddTorrent, AddTorrentOptions, ListenerMode, ListenerOptions, Session, SessionOptions,
            create_torrent,
        };

        let tmp = TempDir::new().expect("tempdir");
        let seed_dir = tmp.path().join("seed_root").join("pkg");
        std::fs::create_dir_all(&seed_dir).expect("seed dir");
        std::fs::write(seed_dir.join("data.bin"), vec![0x33u8; 192 * 1024]).expect("write payload");

        let created = create_torrent(&seed_dir, Default::default(), &BlockingSpawner::new(1))
            .await
            .expect("create torrent");
        let torrent_bytes = created.as_bytes().expect("bytes");
        let b64 = base64::engine::general_purpose::STANDARD.encode(&torrent_bytes);

        let seeder = Session::new_with_opts(
            tmp.path().join("seed_root"),
            SessionOptions {
                dht: None,
                disable_trackers: true,
                disable_local_service_discovery: true,
                listen: Some(ListenerOptions {
                    mode: ListenerMode::TcpOnly,
                    listen_addr: ([127, 0, 0, 1], 0).into(),
                    ipv4_only: true,
                    ..Default::default()
                }),
                fastresume: false,
                persistence: None,
                ..Default::default()
            },
        )
        .await
        .expect("seeder");
        let seed_handle = seeder
            .add_torrent(
                AddTorrent::from_bytes(torrent_bytes),
                Some(AddTorrentOptions {
                    overwrite: true,
                    output_folder: Some(seed_dir.to_string_lossy().into_owned()),
                    ..Default::default()
                }),
            )
            .await
            .expect("seed add");
        seed_handle
            .into_handle()
            .expect("seed handle")
            .wait_until_initialized()
            .await
            .expect("seeder initialized");
        let peer_addr = format!("127.0.0.1:{}", seeder.listen_addr().expect("addr").port());

        let cfg = DbConfig {
            db_path: tmp.path().join("dropdock.db"),
            default_downloads_dir: tmp.path().join("Downloads"),
            default_cache_dir: tmp.path().join("Cache"),
        };
        let (db, _) = DbHandle::open(cfg).expect("open db");
        let manager = DownloadManager::new_with_torrent_config(
            db.clone(),
            tokio::runtime::Handle::current(),
            TorrentSessionConfig {
                session_dir: tmp.path().join("Cache").join("torrent_session"),
                default_downloads_dir: tmp.path().join("Downloads"),
                enable_dht: false,
                enable_trackers: false,
                enable_lsd: false,
            },
        );

        let enqueued = manager
            .start_torrent(EnqueueTorrentInput {
                library_id: "default".to_owned(),
                source: "pkg.torrent".to_owned(),
                torrent_bytes_base64: Some(b64),
                save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
                selected_file_indices: None,
                initial_peers: Some(vec![peer_addr]),
                priority: None,
                start_paused: false,
            })
            .await
            .expect("start torrent");

        manager.pause_download(&enqueued.id).await.expect("pause");
        let paused_row = db
            .get_download(&enqueued.id)
            .expect("get paused")
            .expect("row");
        assert_eq!(paused_row.status, DownloadStatus::Paused);

        manager.resume_download(&enqueued.id).await.expect("resume");
        let mut completed = false;
        for _ in 0..80 {
            manager.supervisor_tick().await;
            if let Some(row) = db.get_download(&enqueued.id).expect("get")
                && row.status == DownloadStatus::Completed
            {
                completed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        let final_debug = db.get_download(&enqueued.id).ok().flatten();
        let final_tstats = manager.torrent_stats_snapshot();
        assert!(
            completed,
            "DownloadManager must drive torrent to Completed; row={final_debug:?}; tstats={final_tstats:?}"
        );

        let removed = manager
            .remove_downloads(vec![enqueued.id.clone()], true, false)
            .await
            .expect("remove");
        assert_eq!(removed, 1);

        manager.inner.shutdown_supervisor.cancel();
        db.shutdown().expect("shutdown");
    }

    #[tokio::test]
    async fn update_download_destination_updates_category_and_save_path_without_resetting_progress()
    {
        let tmp = TempDir::new().expect("tempdir");
        let cfg = DbConfig {
            db_path: tmp.path().join("dropdock.db"),
            default_downloads_dir: tmp.path().join("Downloads"),
            default_cache_dir: tmp.path().join("Cache"),
        };
        let (db, _) = DbHandle::open(cfg).expect("open db");
        let manager = DownloadManager::new_with_torrent_config(
            db.clone(),
            tokio::runtime::Handle::current(),
            TorrentSessionConfig {
                session_dir: tmp.path().join("Cache").join("torrent_session"),
                default_downloads_dir: tmp.path().join("Downloads"),
                enable_dht: false,
                enable_trackers: false,
                enable_lsd: false,
            },
        );

        let initial_dir = tmp.path().join("Downloads").join("Archives");
        let target_dir = tmp.path().join("CustomMedia");
        std::fs::create_dir_all(&initial_dir).expect("init dir");
        std::fs::create_dir_all(&target_dir).expect("target dir");

        let seeded = DownloadItem {
            id: "dl-relocate-1".to_owned(),
            library_id: "default".to_owned(),
            url: "https://example.org/movie.mp4".to_owned(),
            final_url: None,
            filename: "movie.mp4".to_owned(),
            save_path: initial_dir.join("movie.mp4").to_string_lossy().into_owned(),
            temp_path: Some(
                tmp.path()
                    .join("Cache")
                    .join("dl-relocate-1.dropdock.part")
                    .to_string_lossy()
                    .into_owned(),
            ),
            category: Category::Compressed,
            status: DownloadStatus::Downloading,
            total_bytes: Some(1_000_000),
            downloaded_bytes: 250_000,
            speed_bytes_per_sec: 50_000,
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
            created_at: 1000,
            updated_at: 1000,
            source_kind: TransferSourceKind::Http,
            torrent_info_hash: None,
            torrent_files_json: None,
        };
        db.upsert_download(seeded).expect("seed download");

        let updated = manager
            .update_download_destination(
                "dl-relocate-1",
                Category::Media,
                &target_dir.to_string_lossy(),
            )
            .await
            .expect("update destination");

        assert_eq!(updated.category, Category::Media);
        assert_eq!(
            PathBuf::from(&updated.save_path),
            target_dir.join("movie.mp4")
        );
        assert_eq!(updated.downloaded_bytes, 250_000);
        assert!(updated.temp_path.is_some());

        manager.inner.shutdown_supervisor.cancel();
        db.shutdown().expect("shutdown");
    }

    #[tokio::test]
    async fn default_settings_enable_confirmation_and_schedule_download_moves_transfer_to_scheduled()
    {
        use crate::settings::DefaultDownloadBehavior;

        let tmp = TempDir::new().expect("tempdir");
        let cfg = DbConfig {
            db_path: tmp.path().join("dropdock.db"),
            default_downloads_dir: tmp.path().join("Downloads"),
            default_cache_dir: tmp.path().join("Cache"),
        };
        let (db, _) = DbHandle::open(cfg).expect("open db");
        let defaults = db.get_settings().expect("get settings");
        assert_eq!(
            defaults.default_download_behavior,
            DefaultDownloadBehavior::AskEachTime
        );

        let manager = DownloadManager::new_with_torrent_config(
            db.clone(),
            tokio::runtime::Handle::current(),
            TorrentSessionConfig {
                session_dir: tmp.path().join("Cache").join("torrent_session"),
                default_downloads_dir: tmp.path().join("Downloads"),
                enable_dht: false,
                enable_trackers: false,
                enable_lsd: false,
            },
        );

        let seeded = DownloadItem {
            id: "dl-sched-1".to_owned(),
            library_id: "default".to_owned(),
            url: "https://example.org/archive.zip".to_owned(),
            final_url: None,
            filename: "archive.zip".to_owned(),
            save_path: tmp
                .path()
                .join("Downloads")
                .join("archive.zip")
                .to_string_lossy()
                .into_owned(),
            temp_path: None,
            category: Category::Compressed,
            status: DownloadStatus::Downloading,
            total_bytes: Some(1024),
            downloaded_bytes: 128,
            speed_bytes_per_sec: 64,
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
            created_at: 1000,
            updated_at: 1000,
            source_kind: TransferSourceKind::Http,
            torrent_info_hash: None,
            torrent_files_json: None,
        };
        db.upsert_download(seeded).expect("seed");

        let scheduled = manager
            .schedule_download("dl-sched-1", None)
            .await
            .expect("schedule download");
        assert_eq!(scheduled.status, DownloadStatus::Scheduled);
        assert_eq!(scheduled.speed_bytes_per_sec, 0);

        manager.inner.shutdown_supervisor.cancel();
        db.shutdown().expect("shutdown");
    }
}
