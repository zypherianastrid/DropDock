use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};

use chrono::Utc;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};
use tracing::{debug, info, warn};
use uuid::Uuid;

use super::migrations::migrations;
use super::{CreateLibraryInput, DbConfig, DbOpenReport, ProgressBatchUpdate, UpdateLibraryInput};
use crate::error::EngineError;
use crate::models::{
    Category, DownloadHistoryItem, DownloadItem, DownloadStatus, EngineSnapshot, IntegrityStatus,
    Library, RoutingRule, RuleConditionType, SegmentItem, SegmentStatus, TransferSourceKind,
};
use crate::queue::{DownloadQueue, builtin_queues};
use crate::routing::default_builtin_routing_rules;
use crate::settings::{
    AppSettings, DefaultDownloadBehavior, default_settings_with_cache, export_settings_json,
    import_settings_json,
};

const SETTINGS_KEY: &str = "app_settings";
const BUILTIN_RULES_SEEDED_KEY: &str = "builtin_rules_seeded";
const ASK_CONFIRM_MIGRATED_KEY: &str = "ask_confirm_migrated_v1";
const DEFAULT_LIBRARY_ID: &str = "default";

pub(super) enum WriteCommand {
    CreateLibrary(
        CreateLibraryInput,
        mpsc::SyncSender<Result<Library, EngineError>>,
    ),
    UpdateLibrary(
        UpdateLibraryInput,
        mpsc::SyncSender<Result<Library, EngineError>>,
    ),
    DeleteLibrary(String, mpsc::SyncSender<Result<(), EngineError>>),
    SetActiveLibrary(
        String,
        PathBuf,
        mpsc::SyncSender<Result<AppSettings, EngineError>>,
    ),
    UpdateSettings(
        Box<AppSettings>,
        mpsc::SyncSender<Result<AppSettings, EngineError>>,
    ),
    ResetSettings(PathBuf, mpsc::SyncSender<Result<AppSettings, EngineError>>),
    UpsertDownload(
        Box<DownloadItem>,
        mpsc::SyncSender<Result<DownloadItem, EngineError>>,
    ),
    UpdateDownloadStatus(
        String,
        DownloadStatus,
        Option<String>,
        mpsc::SyncSender<Result<(), EngineError>>,
    ),
    UpdateDownloadDestination(
        String,
        Category,
        String,
        mpsc::SyncSender<Result<(), EngineError>>,
    ),
    ScheduleDownload(
        String,
        Option<i64>,
        mpsc::SyncSender<Result<(), EngineError>>,
    ),
    UpdateDownloadPriority(
        Vec<(String, i32)>,
        mpsc::SyncSender<Result<(), EngineError>>,
    ),
    DeleteDownload(String, mpsc::SyncSender<Result<(), EngineError>>),
    UpsertSegments(
        String,
        Vec<SegmentItem>,
        mpsc::SyncSender<Result<(), EngineError>>,
    ),
    ProgressBatch(Vec<ProgressBatchUpdate>),
    UpsertRule(
        Box<RoutingRule>,
        mpsc::SyncSender<Result<RoutingRule, EngineError>>,
    ),
    ReorderRules(
        Vec<String>,
        mpsc::SyncSender<Result<Vec<RoutingRule>, EngineError>>,
    ),
    ReplaceRules(
        Vec<RoutingRule>,
        mpsc::SyncSender<Result<Vec<RoutingRule>, EngineError>>,
    ),
    RestoreBuiltinRules(mpsc::SyncSender<Result<Vec<RoutingRule>, EngineError>>),
    DeleteRule(String, mpsc::SyncSender<Result<(), EngineError>>),
    UpsertQueue(
        DownloadQueue,
        mpsc::SyncSender<Result<DownloadQueue, EngineError>>,
    ),
    DeleteQueue(String, mpsc::SyncSender<Result<(), EngineError>>),
    AssignDownloadQueue(
        String,
        String,
        mpsc::SyncSender<Result<(), EngineError>>,
    ),
    RecordHistory(
        Box<DownloadHistoryItem>,
        mpsc::SyncSender<Result<DownloadHistoryItem, EngineError>>,
    ),
    ClearHistory(Option<String>, mpsc::SyncSender<Result<(), EngineError>>),
    Flush(mpsc::SyncSender<Result<(), EngineError>>),
    Shutdown(mpsc::SyncSender<Result<(), EngineError>>),
}

pub(super) struct DbInner {
    write_tx: mpsc::SyncSender<WriteCommand>,
    read_conn: Mutex<Connection>,
    writer_thread: Mutex<Option<JoinHandle<()>>>,
    default_cache_dir: PathBuf,
}

impl Drop for DbInner {
    fn drop(&mut self) {
        let _ = shutdown_inner(self);
    }
}

/// Thread-safe handle to the SQLite engine repository backed by a dedicated writer thread.
#[derive(Clone)]
pub struct DbHandle {
    inner: Arc<DbInner>,
}

fn now_millis() -> i64 {
    Utc::now().timestamp_millis()
}

fn map_sqlite(err: rusqlite::Error) -> EngineError {
    EngineError::Database(err.to_string())
}

fn validate_library_fields(name: &str, root_dir: &str) -> Result<(String, String), EngineError> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(EngineError::InvalidInput(
            "library name cannot be empty".to_owned(),
        ));
    }
    let trimmed_dir = root_dir.trim();
    if trimmed_dir.is_empty() {
        return Err(EngineError::InvalidInput(
            "library root directory cannot be empty".to_owned(),
        ));
    }
    let path = Path::new(trimmed_dir);
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(EngineError::InvalidInput(
            "library root directory cannot contain parent traversal ('..')".to_owned(),
        ));
    }
    Ok((trimmed_name.to_owned(), trimmed_dir.to_owned()))
}

fn configure_writer_connection(conn: &Connection) -> Result<(), EngineError> {
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA busy_timeout = 5000;
        ",
    )
    .map_err(map_sqlite)
}

fn configure_reader_connection(conn: &Connection) -> Result<(), EngineError> {
    conn.execute_batch(
        "
        PRAGMA foreign_keys = ON;
        PRAGMA busy_timeout = 5000;
        ",
    )
    .map_err(map_sqlite)
}

fn seed_defaults(
    conn: &mut Connection,
    default_downloads_dir: &Path,
    default_cache_dir: &Path,
) -> Result<(), EngineError> {
    let now = now_millis();
    let tx = conn.transaction().map_err(map_sqlite)?;

    let library_count: i64 = tx
        .query_row("SELECT COUNT(*) FROM libraries", [], |row| row.get(0))
        .map_err(map_sqlite)?;

    if library_count == 0 {
        tx.execute(
            "INSERT INTO libraries (id, name, root_dir, is_default, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4, ?5)",
            params![
                DEFAULT_LIBRARY_ID,
                "Personal Downloads",
                default_downloads_dir.to_string_lossy().into_owned(),
                now,
                now
            ],
        )
        .map_err(map_sqlite)?;
    }

    let existing_settings: Option<String> = tx
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![SETTINGS_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_sqlite)?;

    if existing_settings.is_none() {
        let defaults = default_settings_with_cache(default_cache_dir);
        let serialized = serde_json::to_string(&defaults)
            .map_err(|err| EngineError::Serialization(err.to_string()))?;
        tx.execute(
            "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)",
            params![SETTINGS_KEY, serialized, now],
        )
        .map_err(map_sqlite)?;
    }

    let ask_confirm_migrated: Option<String> = tx
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![ASK_CONFIRM_MIGRATED_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_sqlite)?;

    if ask_confirm_migrated.is_none() {
        if let Some(ref json) = existing_settings
            && let Ok(mut parsed) = serde_json::from_str::<AppSettings>(json)
            && parsed.default_download_behavior == DefaultDownloadBehavior::StartImmediately
            && !parsed.ask_where_to_save
        {
            parsed.default_download_behavior = DefaultDownloadBehavior::AskEachTime;
            if let Ok(migrated_json) = serde_json::to_string(&parsed) {
                tx.execute(
                    "UPDATE settings SET value_json = ?1, updated_at = ?2 WHERE key = ?3",
                    params![migrated_json, now, SETTINGS_KEY],
                )
                .map_err(map_sqlite)?;
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)",
            params![ASK_CONFIRM_MIGRATED_KEY, "1", now],
        )
        .map_err(map_sqlite)?;
    }

    let builtin_seeded: Option<String> = tx
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![BUILTIN_RULES_SEEDED_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_sqlite)?;

    if builtin_seeded.is_none() {
        let rule_count: i64 = tx
            .query_row("SELECT COUNT(*) FROM rules", [], |row| row.get(0))
            .map_err(map_sqlite)?;
        if rule_count == 0 {
            for rule in default_builtin_routing_rules() {
                tx.execute(
                    "INSERT OR IGNORE INTO rules (
                        id, name, enabled, priority, condition_type, pattern,
                        min_size_bytes, max_size_bytes, target_category, target_dir,
                        created_at, updated_at
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        rule.id,
                        rule.name.trim(),
                        i64::from(rule.enabled),
                        rule.priority,
                        rule.condition_type.as_str(),
                        rule.pattern,
                        rule.min_size_bytes
                            .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                        rule.max_size_bytes
                            .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                        rule.target_category.as_str(),
                        rule.target_dir,
                        rule.created_at,
                        rule.updated_at
                    ],
                )
                .map_err(map_sqlite)?;
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)",
            params![BUILTIN_RULES_SEEDED_KEY, "1", now],
        )
        .map_err(map_sqlite)?;
    }

    let queue_count: i64 = tx
        .query_row("SELECT COUNT(*) FROM queues", [], |row| row.get(0))
        .map_err(map_sqlite)?;
    if queue_count == 0 {
        for q in builtin_queues(now) {
            tx.execute(
                "INSERT OR IGNORE INTO queues (
                    id, name, max_concurrent, speed_limit_kbps, position, is_builtin, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    q.id,
                    q.name,
                    q.max_concurrent,
                    q.speed_limit_kbps.map(|v| v as i64),
                    q.position,
                    if q.is_builtin { 1 } else { 0 },
                    q.created_at,
                    q.updated_at
                ],
            )
            .map_err(map_sqlite)?;
        }
    }

    tx.commit().map_err(map_sqlite)
}

fn recover_interrupted_transfers(conn: &mut Connection) -> Result<usize, EngineError> {
    let now = now_millis();
    let tx = conn.transaction().map_err(map_sqlite)?;

    let recovered = tx
        .execute(
            "UPDATE downloads
             SET status = 'paused', speed_bytes_per_sec = 0, updated_at = ?1
             WHERE status IN ('probing', 'downloading', 'finalizing', 'verifying')",
            params![now],
        )
        .map_err(map_sqlite)?;

    tx.execute(
        "UPDATE segments
         SET status = 'paused', speed_bytes_per_sec = 0
         WHERE status = 'active'",
        [],
    )
    .map_err(map_sqlite)?;

    tx.commit().map_err(map_sqlite)?;
    Ok(recovered)
}

fn shutdown_inner(inner: &DbInner) -> Result<(), EngineError> {
    let handle_opt = inner
        .writer_thread
        .lock()
        .map_err(|_| EngineError::Database("writer thread mutex poisoned".to_owned()))?
        .take();

    let Some(handle) = handle_opt else {
        return Ok(());
    };

    let (ack_tx, ack_rx) = mpsc::sync_channel(1);
    inner
        .write_tx
        .send(WriteCommand::Shutdown(ack_tx))
        .map_err(|_| EngineError::Database("database writer thread disconnected".to_owned()))?;

    let result = ack_rx
        .recv()
        .map_err(|_| EngineError::Database("database shutdown ack failed".to_owned()))?;

    let _ = handle.join();
    result
}

impl DbHandle {
    /// Opens the SQLite database in WAL mode, runs migrations, seeds defaults, and recovers interrupted transfers.
    pub fn open(config: DbConfig) -> Result<(Self, DbOpenReport), EngineError> {
        if let Some(parent) = config.db_path.parent() {
            fs::create_dir_all(parent).map_err(|err| EngineError::Io(err.to_string()))?;
        }

        let mut writer_conn = Connection::open(&config.db_path).map_err(map_sqlite)?;
        configure_writer_connection(&writer_conn)?;
        migrations()
            .to_latest(&mut writer_conn)
            .map_err(|err| EngineError::Database(format!("migration failed: {err}")))?;

        seed_defaults(
            &mut writer_conn,
            &config.default_downloads_dir,
            &config.default_cache_dir,
        )?;

        let recovered_downloads = recover_interrupted_transfers(&mut writer_conn)?;
        if recovered_downloads > 0 {
            info!(
                recovered_downloads,
                "Recovered interrupted transfers to paused state after unclean shutdown"
            );
        }

        let read_conn = Connection::open_with_flags(
            &config.db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(map_sqlite)?;
        configure_reader_connection(&read_conn)?;

        let (write_tx, write_rx) = mpsc::sync_channel::<WriteCommand>(256);
        let handle = thread::Builder::new()
            .name("dropdock-db-writer".to_owned())
            .spawn(move || writer_loop(writer_conn, write_rx))
            .map_err(|err| EngineError::Io(format!("failed to spawn db writer thread: {err}")))?;

        let db = Self {
            inner: Arc::new(DbInner {
                write_tx,
                read_conn: Mutex::new(read_conn),
                writer_thread: Mutex::new(Some(handle)),
                default_cache_dir: config.default_cache_dir,
            }),
        };

        Ok((
            db,
            DbOpenReport {
                recovered_downloads,
            },
        ))
    }

    fn send_sync<T>(
        &self,
        build: impl FnOnce(mpsc::SyncSender<Result<T, EngineError>>) -> WriteCommand,
    ) -> Result<T, EngineError> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.inner
            .write_tx
            .send(build(tx))
            .map_err(|_| EngineError::Database("database writer thread disconnected".to_owned()))?;
        rx.recv()
            .map_err(|_| EngineError::Database("database writer thread dropped reply".to_owned()))?
    }

    /// Ensures all queued asynchronous writes are committed to SQLite.
    pub fn flush(&self) -> Result<(), EngineError> {
        self.send_sync(WriteCommand::Flush)
    }

    /// Returns the resolved default cache directory configured for this DB instance.
    pub fn default_cache_dir(&self) -> &Path {
        &self.inner.default_cache_dir
    }

    /// Gracefully flushes pending writes, checkpoints WAL, and stops the writer thread.
    pub fn shutdown(&self) -> Result<(), EngineError> {
        shutdown_inner(&self.inner)
    }

    pub fn list_libraries(&self) -> Result<Vec<Library>, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read connection mutex poisoned".to_owned()))?;
        read_libraries(&conn)
    }

    pub fn create_library(&self, input: CreateLibraryInput) -> Result<Library, EngineError> {
        self.send_sync(|tx| WriteCommand::CreateLibrary(input, tx))
    }

    pub fn update_library(&self, input: UpdateLibraryInput) -> Result<Library, EngineError> {
        self.send_sync(|tx| WriteCommand::UpdateLibrary(input, tx))
    }

    pub fn delete_library(&self, id: &str) -> Result<(), EngineError> {
        self.send_sync(|tx| WriteCommand::DeleteLibrary(id.to_owned(), tx))
    }

    pub fn set_active_library(&self, id: &str) -> Result<AppSettings, EngineError> {
        let cache = self.inner.default_cache_dir.clone();
        self.send_sync(|tx| WriteCommand::SetActiveLibrary(id.to_owned(), cache, tx))
    }

    pub fn get_settings(&self) -> Result<AppSettings, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read connection mutex poisoned".to_owned()))?;
        read_settings(&conn, &self.inner.default_cache_dir)
    }

    pub fn update_settings(&self, settings: AppSettings) -> Result<AppSettings, EngineError> {
        settings.validate()?;
        self.send_sync(|tx| WriteCommand::UpdateSettings(Box::new(settings), tx))
    }

    pub fn export_settings(&self) -> Result<String, EngineError> {
        let current = self.get_settings()?;
        export_settings_json(&current)
    }

    pub fn import_settings(&self, raw_json: &str) -> Result<AppSettings, EngineError> {
        let parsed = import_settings_json(raw_json, &self.inner.default_cache_dir)?;
        let libs = self.list_libraries()?;
        if !libs.iter().any(|lib| lib.id == parsed.active_library_id) {
            let mut adjusted = parsed;
            adjusted.active_library_id = libs
                .first()
                .map(|l| l.id.clone())
                .unwrap_or_else(|| DEFAULT_LIBRARY_ID.to_owned());
            return self.update_settings(adjusted);
        }
        self.update_settings(parsed)
    }

    pub fn reset_settings(&self) -> Result<AppSettings, EngineError> {
        let cache = self.inner.default_cache_dir.clone();
        self.send_sync(|tx| WriteCommand::ResetSettings(cache, tx))
    }

    pub fn upsert_download(&self, item: DownloadItem) -> Result<DownloadItem, EngineError> {
        self.send_sync(|tx| WriteCommand::UpsertDownload(Box::new(item), tx))
    }

    pub fn get_download(&self, id: &str) -> Result<Option<DownloadItem>, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read connection mutex poisoned".to_owned()))?;
        read_download(&conn, id)
    }

    pub fn list_downloads(
        &self,
        library_id: Option<&str>,
        status: Option<DownloadStatus>,
        category: Option<Category>,
    ) -> Result<Vec<DownloadItem>, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read connection mutex poisoned".to_owned()))?;
        read_downloads(&conn, library_id, status, category)
    }

    pub fn update_download_status(
        &self,
        id: &str,
        status: DownloadStatus,
        error_message: Option<String>,
    ) -> Result<(), EngineError> {
        self.send_sync(|tx| {
            WriteCommand::UpdateDownloadStatus(id.to_owned(), status, error_message, tx)
        })
    }

    pub fn update_download_destination(
        &self,
        id: &str,
        category: Category,
        save_path: &str,
    ) -> Result<(), EngineError> {
        self.send_sync(|tx| {
            WriteCommand::UpdateDownloadDestination(
                id.to_owned(),
                category,
                save_path.to_owned(),
                tx,
            )
        })
    }

    pub fn schedule_download(&self, id: &str, scheduled_for: Option<i64>) -> Result<(), EngineError> {
        self.send_sync(|tx| WriteCommand::ScheduleDownload(id.to_owned(), scheduled_for, tx))
    }

    pub fn update_download_priorities(
        &self,
        updates: Vec<(String, i32)>,
    ) -> Result<(), EngineError> {
        self.send_sync(|tx| WriteCommand::UpdateDownloadPriority(updates, tx))
    }

    pub fn delete_download(&self, id: &str) -> Result<(), EngineError> {
        self.send_sync(|tx| WriteCommand::DeleteDownload(id.to_owned(), tx))
    }

    pub fn upsert_segments(
        &self,
        download_id: &str,
        segments: Vec<SegmentItem>,
    ) -> Result<(), EngineError> {
        self.send_sync(|tx| WriteCommand::UpsertSegments(download_id.to_owned(), segments, tx))
    }

    pub fn list_segments(&self, download_id: &str) -> Result<Vec<SegmentItem>, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read connection mutex poisoned".to_owned()))?;
        read_segments(&conn, download_id)
    }

    pub fn flush_progress_batch_async(
        &self,
        updates: Vec<ProgressBatchUpdate>,
    ) -> Result<(), EngineError> {
        if updates.is_empty() {
            return Ok(());
        }
        self.inner
            .write_tx
            .send(WriteCommand::ProgressBatch(updates))
            .map_err(|_| EngineError::Database("database writer thread disconnected".to_owned()))
    }

    pub fn list_rules(&self) -> Result<Vec<RoutingRule>, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read connection mutex poisoned".to_owned()))?;
        read_rules(&conn)
    }

    pub fn upsert_rule(&self, rule: RoutingRule) -> Result<RoutingRule, EngineError> {
        self.send_sync(|tx| WriteCommand::UpsertRule(Box::new(rule), tx))
    }

    pub fn reorder_rules(&self, ordered_ids: Vec<String>) -> Result<Vec<RoutingRule>, EngineError> {
        self.send_sync(|tx| WriteCommand::ReorderRules(ordered_ids, tx))
    }

    pub fn replace_rules(&self, rules: Vec<RoutingRule>) -> Result<Vec<RoutingRule>, EngineError> {
        self.send_sync(|tx| WriteCommand::ReplaceRules(rules, tx))
    }

    pub fn restore_builtin_rules(&self) -> Result<Vec<RoutingRule>, EngineError> {
        self.send_sync(WriteCommand::RestoreBuiltinRules)
    }

    pub fn delete_rule(&self, id: &str) -> Result<(), EngineError> {
        self.send_sync(|tx| WriteCommand::DeleteRule(id.to_owned(), tx))
    }

    pub fn list_queues(&self) -> Result<Vec<DownloadQueue>, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read lock poisoned".to_owned()))?;
        read_queues(&conn)
    }

    pub fn upsert_queue(&self, queue: DownloadQueue) -> Result<DownloadQueue, EngineError> {
        queue.validate()?;
        self.send_sync(|tx| WriteCommand::UpsertQueue(queue, tx))
    }

    pub fn delete_queue(&self, id: &str) -> Result<(), EngineError> {
        self.send_sync(|tx| WriteCommand::DeleteQueue(id.to_owned(), tx))
    }

    pub fn assign_download_queue(
        &self,
        download_id: &str,
        queue_id: &str,
    ) -> Result<(), EngineError> {
        self.send_sync(|tx| {
            WriteCommand::AssignDownloadQueue(download_id.to_owned(), queue_id.to_owned(), tx)
        })
    }

    pub fn list_download_queue_map(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read lock poisoned".to_owned()))?;
        let mut stmt = conn
            .prepare("SELECT id, queue_id FROM downloads")
            .map_err(map_sqlite)?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(map_sqlite)?;
        let mut map = std::collections::HashMap::new();
        for pair in rows {
            let (id, qid) = pair.map_err(map_sqlite)?;
            map.insert(id, qid);
        }
        Ok(map)
    }

    pub fn record_history(
        &self,
        entry: DownloadHistoryItem,
    ) -> Result<DownloadHistoryItem, EngineError> {
        self.send_sync(|tx| WriteCommand::RecordHistory(Box::new(entry), tx))
    }

    pub fn list_history(
        &self,
        library_id: Option<&str>,
    ) -> Result<Vec<DownloadHistoryItem>, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read connection mutex poisoned".to_owned()))?;
        read_history(&conn, library_id)
    }

    pub fn clear_history(&self, library_id: Option<&str>) -> Result<(), EngineError> {
        self.send_sync(|tx| WriteCommand::ClearHistory(library_id.map(str::to_owned), tx))
    }

    pub fn build_snapshot(&self) -> Result<EngineSnapshot, EngineError> {
        let conn = self
            .inner
            .read_conn
            .lock()
            .map_err(|_| EngineError::Database("read connection mutex poisoned".to_owned()))?;
        let libraries = read_libraries(&conn)?;
        let settings = read_settings(&conn, &self.inner.default_cache_dir)?;
        let active_library_id = if libraries
            .iter()
            .any(|lib| lib.id == settings.active_library_id)
        {
            settings.active_library_id
        } else {
            libraries
                .first()
                .map(|l| l.id.clone())
                .unwrap_or_else(|| DEFAULT_LIBRARY_ID.to_owned())
        };

        let downloads = read_downloads(&conn, Some(&active_library_id), None, None)?;
        let mut aggregate_speed_bytes_per_sec: u64 = 0;
        let mut active_count: u32 = 0;

        for dl in &downloads {
            if matches!(
                dl.status,
                DownloadStatus::Queued
                    | DownloadStatus::Probing
                    | DownloadStatus::Downloading
                    | DownloadStatus::Finalizing
                    | DownloadStatus::Verifying
            ) {
                active_count = active_count.saturating_add(1);
                aggregate_speed_bytes_per_sec =
                    aggregate_speed_bytes_per_sec.saturating_add(dl.speed_bytes_per_sec);
            }
        }

        let active_connections: u32 = conn
            .query_row(
                "SELECT COUNT(*)
                 FROM segments s
                 JOIN downloads d ON d.id = s.download_id
                 WHERE d.library_id = ?1 AND s.status = 'active'",
                params![active_library_id],
                |row| row.get::<_, i64>(0),
            )
            .map(|c| u32::try_from(c).unwrap_or(0))
            .map_err(map_sqlite)?;

        Ok(EngineSnapshot {
            libraries,
            active_library_id,
            downloads,
            aggregate_speed_bytes_per_sec,
            active_connections,
            active_count,
            adaptive_throttle_active: false,
            power_countdown: None,
            torrent_stats: std::collections::HashMap::new(),
        })
    }
}

fn writer_loop(mut conn: Connection, rx: mpsc::Receiver<WriteCommand>) {
    debug!("DropDock DB writer thread started");
    for cmd in rx {
        match cmd {
            WriteCommand::CreateLibrary(input, ack) => {
                let _ = ack.send(write_create_library(&mut conn, input));
            }
            WriteCommand::UpdateLibrary(input, ack) => {
                let _ = ack.send(write_update_library(&mut conn, input));
            }
            WriteCommand::DeleteLibrary(id, ack) => {
                let _ = ack.send(write_delete_library(&mut conn, &id));
            }
            WriteCommand::SetActiveLibrary(id, cache_dir, ack) => {
                let _ = ack.send(write_set_active_library(&mut conn, &id, &cache_dir));
            }
            WriteCommand::UpdateSettings(settings, ack) => {
                let _ = ack.send(write_settings(&mut conn, &settings).map(|()| *settings));
            }
            WriteCommand::ResetSettings(cache_dir, ack) => {
                let _ = ack.send(write_reset_settings(&mut conn, &cache_dir));
            }
            WriteCommand::UpsertDownload(item, ack) => {
                let _ = ack.send(write_upsert_download(&mut conn, *item));
            }
            WriteCommand::UpdateDownloadStatus(id, status, error_msg, ack) => {
                let _ = ack.send(write_update_download_status(
                    &mut conn,
                    &id,
                    status,
                    error_msg.as_deref(),
                ));
            }
            WriteCommand::UpdateDownloadDestination(id, category, save_path, ack) => {
                let _ = ack.send(write_update_download_destination(
                    &mut conn,
                    &id,
                    category,
                    &save_path,
                ));
            }
            WriteCommand::ScheduleDownload(id, scheduled_for, ack) => {
                let _ = ack.send(write_schedule_download(&mut conn, &id, scheduled_for));
            }
            WriteCommand::UpdateDownloadPriority(updates, ack) => {
                let _ = ack.send(write_update_download_priorities(&mut conn, &updates));
            }
            WriteCommand::DeleteDownload(id, ack) => {
                let _ = ack.send(write_delete_download(&mut conn, &id));
            }
            WriteCommand::UpsertSegments(download_id, segments, ack) => {
                let _ = ack.send(write_upsert_segments(&mut conn, &download_id, &segments));
            }
            WriteCommand::ProgressBatch(updates) => {
                if let Err(err) = write_progress_batch(&mut conn, &updates) {
                    warn!(error = %err, "Failed to flush segment progress batch");
                }
            }
            WriteCommand::UpsertRule(rule, ack) => {
                let _ = ack.send(write_upsert_rule(&mut conn, *rule));
            }
            WriteCommand::ReorderRules(ids, ack) => {
                let _ = ack.send(write_reorder_rules(&mut conn, &ids));
            }
            WriteCommand::ReplaceRules(rules, ack) => {
                let _ = ack.send(write_replace_rules(&mut conn, &rules));
            }
            WriteCommand::RestoreBuiltinRules(ack) => {
                let _ = ack.send(write_restore_builtin_rules(&mut conn));
            }
            WriteCommand::DeleteRule(id, ack) => {
                let _ = ack.send(write_delete_rule(&mut conn, &id));
            }
            WriteCommand::UpsertQueue(queue, ack) => {
                let _ = ack.send(write_upsert_queue(&mut conn, queue));
            }
            WriteCommand::DeleteQueue(id, ack) => {
                let _ = ack.send(write_delete_queue(&mut conn, &id));
            }
            WriteCommand::AssignDownloadQueue(dl_id, q_id, ack) => {
                let _ = ack.send(write_assign_download_queue(&mut conn, &dl_id, &q_id));
            }
            WriteCommand::RecordHistory(entry, ack) => {
                let _ = ack.send(write_record_history(&mut conn, *entry));
            }
            WriteCommand::ClearHistory(library_id, ack) => {
                let _ = ack.send(write_clear_history(&mut conn, library_id.as_deref()));
            }
            WriteCommand::Flush(ack) => {
                let _ = ack.send(Ok(()));
            }
            WriteCommand::Shutdown(ack) => {
                let res = conn
                    .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                    .map_err(map_sqlite);
                let _ = ack.send(res);
                debug!("DropDock DB writer thread stopped cleanly");
                break;
            }
        }
    }
}

fn write_create_library(
    conn: &mut Connection,
    input: CreateLibraryInput,
) -> Result<Library, EngineError> {
    let (name, root_dir) = validate_library_fields(&input.name, &input.root_dir)?;
    let now = now_millis();
    let library = Library {
        id: Uuid::new_v4().to_string(),
        name,
        root_dir,
        is_default: false,
        created_at: now,
        updated_at: now,
    };

    conn.execute(
        "INSERT INTO libraries (id, name, root_dir, is_default, created_at, updated_at)
         VALUES (?1, ?2, ?3, 0, ?4, ?5)",
        params![
            library.id,
            library.name,
            library.root_dir,
            library.created_at,
            library.updated_at
        ],
    )
    .map_err(map_sqlite)?;

    Ok(library)
}

fn write_update_library(
    conn: &mut Connection,
    input: UpdateLibraryInput,
) -> Result<Library, EngineError> {
    let (name, root_dir) = validate_library_fields(&input.name, &input.root_dir)?;
    let now = now_millis();

    let updated = conn
        .execute(
            "UPDATE libraries SET name = ?1, root_dir = ?2, updated_at = ?3 WHERE id = ?4",
            params![name, root_dir, now, input.id],
        )
        .map_err(map_sqlite)?;

    if updated == 0 {
        return Err(EngineError::NotFound(format!(
            "library '{}' does not exist",
            input.id
        )));
    }

    conn.query_row(
        "SELECT id, name, root_dir, is_default, created_at, updated_at
         FROM libraries WHERE id = ?1",
        params![input.id],
        map_library_row,
    )
    .map_err(map_sqlite)
}

fn write_delete_library(conn: &mut Connection, id: &str) -> Result<(), EngineError> {
    let tx = conn.transaction().map_err(map_sqlite)?;

    let total_libs: i64 = tx
        .query_row("SELECT COUNT(*) FROM libraries", [], |row| row.get(0))
        .map_err(map_sqlite)?;
    if total_libs <= 1 {
        return Err(EngineError::Conflict(
            "cannot delete the last remaining library".to_owned(),
        ));
    }

    let exists: Option<i64> = tx
        .query_row(
            "SELECT is_default FROM libraries WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_sqlite)?;
    if exists.is_none() {
        return Err(EngineError::NotFound(format!(
            "library '{id}' does not exist"
        )));
    }

    let unfinished_count: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM downloads
             WHERE library_id = ?1 AND status != 'completed'",
            params![id],
            |row| row.get(0),
        )
        .map_err(map_sqlite)?;
    if unfinished_count > 0 {
        return Err(EngineError::Conflict(
            "active or paused transfers in this library must be completed or removed first"
                .to_owned(),
        ));
    }

    tx.execute(
        "DELETE FROM downloads WHERE library_id = ?1 AND status = 'completed'",
        params![id],
    )
    .map_err(map_sqlite)?;
    tx.execute("DELETE FROM libraries WHERE id = ?1", params![id])
        .map_err(map_sqlite)?;

    // Ensure active_library_id still points at a valid remaining library
    let fallback_id: String = tx
        .query_row(
            "SELECT id FROM libraries ORDER BY is_default DESC, created_at ASC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .map_err(map_sqlite)?;

    if let Some(raw_settings) = tx
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![SETTINGS_KEY],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(map_sqlite)?
        && let Ok(mut settings) = serde_json::from_str::<AppSettings>(&raw_settings)
        && settings.active_library_id == id
    {
        settings.active_library_id = fallback_id;
        save_settings_in_tx(&tx, &settings)?;
    }

    tx.commit().map_err(map_sqlite)
}

fn write_set_active_library(
    conn: &mut Connection,
    id: &str,
    default_cache_dir: &Path,
) -> Result<AppSettings, EngineError> {
    let tx = conn.transaction().map_err(map_sqlite)?;
    let exists: Option<String> = tx
        .query_row(
            "SELECT id FROM libraries WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_sqlite)?;
    if exists.is_none() {
        return Err(EngineError::NotFound(format!(
            "library '{id}' does not exist"
        )));
    }

    let mut current = read_settings(&tx, default_cache_dir)?;
    current.active_library_id = id.to_owned();
    save_settings_in_tx(&tx, &current)?;
    tx.commit().map_err(map_sqlite)?;
    Ok(current)
}

fn save_settings_in_tx(tx: &Transaction<'_>, settings: &AppSettings) -> Result<(), EngineError> {
    settings.validate()?;
    let now = now_millis();
    let json = serde_json::to_string(settings)
        .map_err(|err| EngineError::Serialization(err.to_string()))?;
    tx.execute(
        "INSERT INTO settings (key, value_json, updated_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        params![SETTINGS_KEY, json, now],
    )
    .map_err(map_sqlite)?;
    Ok(())
}

fn write_settings(conn: &mut Connection, settings: &AppSettings) -> Result<(), EngineError> {
    let tx = conn.transaction().map_err(map_sqlite)?;
    save_settings_in_tx(&tx, settings)?;
    tx.commit().map_err(map_sqlite)
}

fn write_reset_settings(
    conn: &mut Connection,
    default_cache_dir: &Path,
) -> Result<AppSettings, EngineError> {
    let tx = conn.transaction().map_err(map_sqlite)?;
    let current = read_settings(&tx, default_cache_dir)?;
    let mut reset = default_settings_with_cache(default_cache_dir);
    reset.active_library_id = current.active_library_id;
    save_settings_in_tx(&tx, &reset)?;
    tx.commit().map_err(map_sqlite)?;
    Ok(reset)
}

fn write_upsert_download(
    conn: &mut Connection,
    item: DownloadItem,
) -> Result<DownloadItem, EngineError> {
    conn.execute(
        "INSERT INTO downloads (
            id, library_id, url, final_url, filename, save_path, temp_path,
            category, status, total_bytes, downloaded_bytes, speed_bytes_per_sec,
            resumable, etag, last_modified, mime_type, referrer, user_agent,
            headers_json, expected_sha256, verified_hash, integrity_status,
            error_message, priority, max_connections, scheduled_for, completed_at,
            created_at, updated_at, source_kind, torrent_info_hash, torrent_files_json,
            mirror_urls_json, proxy_override_json, browser_mode
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7,
            ?8, ?9, ?10, ?11, ?12,
            ?13, ?14, ?15, ?16, ?17, ?18,
            ?19, ?20, ?21, ?22,
            ?23, ?24, ?25, ?26, ?27,
            ?28, ?29, ?30, ?31, ?32,
            ?33, ?34, ?35
        )
        ON CONFLICT(id) DO UPDATE SET
            library_id = excluded.library_id,
            url = excluded.url,
            final_url = excluded.final_url,
            filename = excluded.filename,
            save_path = excluded.save_path,
            temp_path = excluded.temp_path,
            category = excluded.category,
            status = excluded.status,
            total_bytes = excluded.total_bytes,
            downloaded_bytes = excluded.downloaded_bytes,
            speed_bytes_per_sec = excluded.speed_bytes_per_sec,
            resumable = excluded.resumable,
            etag = excluded.etag,
            last_modified = excluded.last_modified,
            mime_type = excluded.mime_type,
            referrer = excluded.referrer,
            user_agent = excluded.user_agent,
            headers_json = excluded.headers_json,
            expected_sha256 = excluded.expected_sha256,
            verified_hash = excluded.verified_hash,
            integrity_status = excluded.integrity_status,
            error_message = excluded.error_message,
            priority = excluded.priority,
            max_connections = excluded.max_connections,
            scheduled_for = excluded.scheduled_for,
            completed_at = excluded.completed_at,
            updated_at = excluded.updated_at,
            source_kind = excluded.source_kind,
            torrent_info_hash = excluded.torrent_info_hash,
            torrent_files_json = excluded.torrent_files_json,
            mirror_urls_json = excluded.mirror_urls_json,
            proxy_override_json = excluded.proxy_override_json,
            browser_mode = excluded.browser_mode",
        params![
            item.id,
            item.library_id,
            item.url,
            item.final_url,
            item.filename,
            item.save_path,
            item.temp_path,
            item.category.as_str(),
            item.status.as_str(),
            item.total_bytes
                .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
            i64::try_from(item.downloaded_bytes).unwrap_or(i64::MAX),
            i64::try_from(item.speed_bytes_per_sec).unwrap_or(i64::MAX),
            i64::from(item.resumable),
            item.etag,
            item.last_modified,
            item.mime_type,
            item.referrer,
            item.user_agent,
            item.headers_json,
            item.expected_sha256,
            item.verified_hash,
            item.integrity_status.as_str(),
            item.error_message,
            item.priority,
            i64::from(item.max_connections),
            item.scheduled_for,
            item.completed_at,
            item.created_at,
            item.updated_at,
            item.source_kind.as_str(),
            item.torrent_info_hash,
            item.torrent_files_json,
            serde_json::to_string(&item.mirror_urls).unwrap_or_else(|_| "[]".to_owned()),
            item.proxy_override
                .as_ref()
                .and_then(|p| serde_json::to_string(p).ok()),
            i64::from(item.browser_mode),
        ],
    )
    .map_err(map_sqlite)?;
    Ok(item)
}

fn write_update_download_status(
    conn: &mut Connection,
    id: &str,
    status: DownloadStatus,
    error_message: Option<&str>,
) -> Result<(), EngineError> {
    let now = now_millis();
    let updated = conn
        .execute(
            "UPDATE downloads
             SET status = ?1, error_message = ?2, speed_bytes_per_sec = CASE WHEN ?3 = 1 THEN speed_bytes_per_sec ELSE 0 END, updated_at = ?4
             WHERE id = ?5",
            params![
                status.as_str(),
                error_message,
                i64::from(status == DownloadStatus::Downloading),
                now,
                id
            ],
        )
        .map_err(map_sqlite)?;
    if updated == 0 {
        return Err(EngineError::NotFound(format!(
            "download '{id}' does not exist"
        )));
    }
    Ok(())
}

fn write_update_download_destination(
    conn: &mut Connection,
    id: &str,
    category: Category,
    save_path: &str,
) -> Result<(), EngineError> {
    let now = now_millis();
    let updated = conn
        .execute(
            "UPDATE downloads
             SET category = ?1, save_path = ?2, updated_at = ?3
             WHERE id = ?4",
            params![category.as_str(), save_path, now, id],
        )
        .map_err(map_sqlite)?;
    if updated == 0 {
        return Err(EngineError::NotFound(format!(
            "download '{id}' does not exist"
        )));
    }
    Ok(())
}

fn write_schedule_download(
    conn: &mut Connection,
    id: &str,
    scheduled_for: Option<i64>,
) -> Result<(), EngineError> {
    let now = now_millis();
    let updated = conn
        .execute(
            "UPDATE downloads
             SET status = 'scheduled', scheduled_for = ?1, speed_bytes_per_sec = 0, error_message = NULL, updated_at = ?2
             WHERE id = ?3",
            params![scheduled_for, now, id],
        )
        .map_err(map_sqlite)?;
    if updated == 0 {
        return Err(EngineError::NotFound(format!(
            "download '{id}' does not exist"
        )));
    }
    Ok(())
}

fn write_update_download_priorities(
    conn: &mut Connection,
    updates: &[(String, i32)],
) -> Result<(), EngineError> {
    let now = now_millis();
    let tx = conn.transaction().map_err(map_sqlite)?;
    for (id, priority) in updates {
        tx.execute(
            "UPDATE downloads SET priority = ?1, updated_at = ?2 WHERE id = ?3",
            params![priority, now, id],
        )
        .map_err(map_sqlite)?;
    }
    tx.commit().map_err(map_sqlite)
}

fn write_delete_download(conn: &mut Connection, id: &str) -> Result<(), EngineError> {
    let deleted = conn
        .execute("DELETE FROM downloads WHERE id = ?1", params![id])
        .map_err(map_sqlite)?;
    if deleted == 0 {
        return Err(EngineError::NotFound(format!(
            "download '{id}' does not exist"
        )));
    }
    Ok(())
}

fn write_upsert_segments(
    conn: &mut Connection,
    download_id: &str,
    segments: &[SegmentItem],
) -> Result<(), EngineError> {
    let tx = conn.transaction().map_err(map_sqlite)?;
    tx.execute(
        "DELETE FROM segments WHERE download_id = ?1",
        params![download_id],
    )
    .map_err(map_sqlite)?;

    for seg in segments {
        tx.execute(
            "INSERT INTO segments (
                download_id, segment_index, start_byte, end_byte,
                downloaded_bytes, status, speed_bytes_per_sec, error_message
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                download_id,
                i64::from(seg.segment_index),
                i64::try_from(seg.start_byte).unwrap_or(i64::MAX),
                i64::try_from(seg.end_byte).unwrap_or(i64::MAX),
                i64::try_from(seg.downloaded_bytes).unwrap_or(i64::MAX),
                seg.status.as_str(),
                i64::try_from(seg.speed_bytes_per_sec).unwrap_or(i64::MAX),
                seg.error_message
            ],
        )
        .map_err(map_sqlite)?;
    }

    tx.commit().map_err(map_sqlite)
}

fn write_progress_batch(
    conn: &mut Connection,
    updates: &[ProgressBatchUpdate],
) -> Result<(), EngineError> {
    let now = now_millis();
    let tx = conn.transaction().map_err(map_sqlite)?;
    for batch in updates {
        tx.execute(
            "UPDATE downloads
             SET downloaded_bytes = ?1, speed_bytes_per_sec = ?2, updated_at = ?3
             WHERE id = ?4",
            params![
                i64::try_from(batch.downloaded_bytes).unwrap_or(i64::MAX),
                i64::try_from(batch.speed_bytes_per_sec).unwrap_or(i64::MAX),
                now,
                batch.download_id
            ],
        )
        .map_err(map_sqlite)?;

        for seg in &batch.segment_updates {
            tx.execute(
                "INSERT INTO segments (
                    download_id, segment_index, start_byte, end_byte,
                    downloaded_bytes, status, speed_bytes_per_sec, error_message
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)
                 ON CONFLICT(download_id, segment_index) DO UPDATE SET
                    start_byte = excluded.start_byte,
                    end_byte = excluded.end_byte,
                    downloaded_bytes = excluded.downloaded_bytes,
                    status = excluded.status,
                    speed_bytes_per_sec = excluded.speed_bytes_per_sec",
                params![
                    batch.download_id,
                    i64::from(seg.segment_index),
                    i64::try_from(seg.start_byte).unwrap_or(i64::MAX),
                    i64::try_from(seg.end_byte).unwrap_or(i64::MAX),
                    i64::try_from(seg.downloaded_bytes).unwrap_or(i64::MAX),
                    seg.status.as_str(),
                    i64::try_from(seg.speed_bytes_per_sec).unwrap_or(i64::MAX)
                ],
            )
            .map_err(map_sqlite)?;
        }
    }
    tx.commit().map_err(map_sqlite)
}

fn write_upsert_rule(conn: &mut Connection, rule: RoutingRule) -> Result<RoutingRule, EngineError> {
    if rule.name.trim().is_empty() {
        return Err(EngineError::InvalidInput(
            "rule name cannot be empty".to_owned(),
        ));
    }
    conn.execute(
        "INSERT INTO rules (
            id, name, enabled, priority, condition_type, pattern,
            min_size_bytes, max_size_bytes, target_category, target_dir,
            created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
        ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            enabled = excluded.enabled,
            priority = excluded.priority,
            condition_type = excluded.condition_type,
            pattern = excluded.pattern,
            min_size_bytes = excluded.min_size_bytes,
            max_size_bytes = excluded.max_size_bytes,
            target_category = excluded.target_category,
            target_dir = excluded.target_dir,
            updated_at = excluded.updated_at",
        params![
            rule.id,
            rule.name.trim(),
            i64::from(rule.enabled),
            rule.priority,
            rule.condition_type.as_str(),
            rule.pattern,
            rule.min_size_bytes
                .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
            rule.max_size_bytes
                .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
            rule.target_category.as_str(),
            rule.target_dir,
            rule.created_at,
            rule.updated_at
        ],
    )
    .map_err(map_sqlite)?;
    Ok(rule)
}

fn write_reorder_rules(
    conn: &mut Connection,
    ordered_ids: &[String],
) -> Result<Vec<RoutingRule>, EngineError> {
    let now = now_millis();
    let tx = conn.transaction().map_err(map_sqlite)?;
    for (idx, id) in ordered_ids.iter().enumerate() {
        let priority = i32::try_from(idx).unwrap_or(i32::MAX);
        tx.execute(
            "UPDATE rules SET priority = ?1, updated_at = ?2 WHERE id = ?3",
            params![priority, now, id],
        )
        .map_err(map_sqlite)?;
    }
    tx.commit().map_err(map_sqlite)?;
    read_rules(conn)
}

fn write_replace_rules(
    conn: &mut Connection,
    rules: &[RoutingRule],
) -> Result<Vec<RoutingRule>, EngineError> {
    let tx = conn.transaction().map_err(map_sqlite)?;
    tx.execute("DELETE FROM rules", []).map_err(map_sqlite)?;
    for rule in rules {
        tx.execute(
            "INSERT INTO rules (
                id, name, enabled, priority, condition_type, pattern,
                min_size_bytes, max_size_bytes, target_category, target_dir,
                created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                rule.id,
                rule.name.trim(),
                i64::from(rule.enabled),
                rule.priority,
                rule.condition_type.as_str(),
                rule.pattern,
                rule.min_size_bytes
                    .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                rule.max_size_bytes
                    .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                rule.target_category.as_str(),
                rule.target_dir,
                rule.created_at,
                rule.updated_at
            ],
        )
        .map_err(map_sqlite)?;
    }
    tx.commit().map_err(map_sqlite)?;
    read_rules(conn)
}

fn write_restore_builtin_rules(conn: &mut Connection) -> Result<Vec<RoutingRule>, EngineError> {
    let max_priority: i32 = conn
        .query_row("SELECT COALESCE(MAX(priority), -1) FROM rules", [], |row| {
            row.get::<_, i32>(0)
        })
        .unwrap_or(-1);
    let mut next_prio = max_priority.saturating_add(1);
    let now = now_millis();
    let tx = conn.transaction().map_err(map_sqlite)?;
    for rule in default_builtin_routing_rules() {
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO rules (
                    id, name, enabled, priority, condition_type, pattern,
                    min_size_bytes, max_size_bytes, target_category, target_dir,
                    created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    rule.id,
                    rule.name.trim(),
                    i64::from(rule.enabled),
                    next_prio,
                    rule.condition_type.as_str(),
                    rule.pattern,
                    rule.min_size_bytes
                        .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                    rule.max_size_bytes
                        .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
                    rule.target_category.as_str(),
                    rule.target_dir,
                    now,
                    now
                ],
            )
            .map_err(map_sqlite)?;
        if inserted > 0 {
            next_prio = next_prio.saturating_add(1);
        }
    }
    tx.commit().map_err(map_sqlite)?;
    read_rules(conn)
}

fn write_delete_rule(conn: &mut Connection, id: &str) -> Result<(), EngineError> {
    let deleted = conn
        .execute("DELETE FROM rules WHERE id = ?1", params![id])
        .map_err(map_sqlite)?;
    if deleted == 0 {
        return Err(EngineError::NotFound(format!("rule '{id}' does not exist")));
    }
    Ok(())
}

fn read_queues(conn: &Connection) -> Result<Vec<DownloadQueue>, EngineError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, max_concurrent, speed_limit_kbps, position, is_builtin, created_at, updated_at
             FROM queues
             ORDER BY position ASC, created_at ASC",
        )
        .map_err(map_sqlite)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(DownloadQueue {
                id: row.get(0)?,
                name: row.get(1)?,
                max_concurrent: u8::try_from(row.get::<_, i64>(2)?).unwrap_or(3),
                speed_limit_kbps: row
                    .get::<_, Option<i64>>(3)?
                    .map(|v| u64::try_from(v).unwrap_or(0))
                    .filter(|&v| v > 0),
                position: row.get(4)?,
                is_builtin: row.get::<_, i64>(5)? != 0,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })
        .map_err(map_sqlite)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(map_sqlite)
}

fn write_upsert_queue(
    conn: &mut Connection,
    mut queue: DownloadQueue,
) -> Result<DownloadQueue, EngineError> {
    queue.validate()?;
    let now = now_millis();
    if queue.created_at == 0 {
        queue.created_at = now;
    }
    queue.updated_at = now;
    conn.execute(
        "INSERT INTO queues (id, name, max_concurrent, speed_limit_kbps, position, is_builtin, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name,
           max_concurrent = excluded.max_concurrent,
           speed_limit_kbps = excluded.speed_limit_kbps,
           position = excluded.position,
           updated_at = excluded.updated_at",
        params![
            queue.id,
            queue.name.trim(),
            i64::from(queue.max_concurrent),
            queue.speed_limit_kbps.map(|v| v as i64),
            queue.position,
            if queue.is_builtin { 1 } else { 0 },
            queue.created_at,
            queue.updated_at,
        ],
    )
    .map_err(map_sqlite)?;
    queue.name = queue.name.trim().to_owned();
    Ok(queue)
}

fn write_delete_queue(conn: &mut Connection, id: &str) -> Result<(), EngineError> {
    let is_builtin: Option<i64> = conn
        .query_row(
            "SELECT is_builtin FROM queues WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_sqlite)?;
    match is_builtin {
        None => return Err(EngineError::NotFound(format!("queue '{id}' does not exist"))),
        Some(1) => {
            return Err(EngineError::InvalidInput(
                "built-in queues cannot be deleted".to_owned(),
            ));
        }
        Some(_) => {}
    }
    let tx = conn.transaction().map_err(map_sqlite)?;
    tx.execute(
        "UPDATE downloads SET queue_id = 'main' WHERE queue_id = ?1",
        params![id],
    )
    .map_err(map_sqlite)?;
    tx.execute("DELETE FROM queues WHERE id = ?1", params![id])
        .map_err(map_sqlite)?;
    tx.commit().map_err(map_sqlite)
}

fn write_assign_download_queue(
    conn: &mut Connection,
    download_id: &str,
    queue_id: &str,
) -> Result<(), EngineError> {
    let exists: Option<String> = conn
        .query_row(
            "SELECT id FROM queues WHERE id = ?1",
            params![queue_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_sqlite)?;
    if exists.is_none() {
        return Err(EngineError::NotFound(format!(
            "queue '{queue_id}' does not exist"
        )));
    }
    conn.execute(
        "UPDATE downloads SET queue_id = ?1, updated_at = ?2 WHERE id = ?3",
        params![queue_id, now_millis(), download_id],
    )
    .map_err(map_sqlite)?;
    Ok(())
}

fn write_record_history(
    conn: &mut Connection,
    entry: DownloadHistoryItem,
) -> Result<DownloadHistoryItem, EngineError> {
    conn.execute(
        "INSERT INTO history (
            id, download_id, library_id, filename, url, save_path,
            category, total_bytes, status, integrity_status, completed_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        ON CONFLICT(id) DO UPDATE SET
            status = excluded.status,
            integrity_status = excluded.integrity_status,
            completed_at = excluded.completed_at",
        params![
            entry.id,
            entry.download_id,
            entry.library_id,
            entry.filename,
            entry.url,
            entry.save_path,
            entry.category.as_str(),
            entry
                .total_bytes
                .map(|v| i64::try_from(v).unwrap_or(i64::MAX)),
            entry.status.as_str(),
            entry.integrity_status.as_str(),
            entry.completed_at,
        ],
    )
    .map_err(map_sqlite)?;
    Ok(entry)
}

fn write_clear_history(conn: &mut Connection, library_id: Option<&str>) -> Result<(), EngineError> {
    if let Some(lib_id) = library_id {
        conn.execute("DELETE FROM history WHERE library_id = ?1", params![lib_id])
            .map_err(map_sqlite)?;
    } else {
        conn.execute("DELETE FROM history", [])
            .map_err(map_sqlite)?;
    }
    Ok(())
}

fn map_library_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Library> {
    Ok(Library {
        id: row.get(0)?,
        name: row.get(1)?,
        root_dir: row.get(2)?,
        is_default: row.get::<_, i64>(3)? != 0,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

fn read_libraries(conn: &Connection) -> Result<Vec<Library>, EngineError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, root_dir, is_default, created_at, updated_at
             FROM libraries
             ORDER BY is_default DESC, created_at ASC",
        )
        .map_err(map_sqlite)?;
    let rows = stmt.query_map([], map_library_row).map_err(map_sqlite)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(map_sqlite)
}

fn read_settings(conn: &Connection, default_cache_dir: &Path) -> Result<AppSettings, EngineError> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![SETTINGS_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_sqlite)?;

    match raw {
        Some(json) => {
            let mut parsed: AppSettings = serde_json::from_str(&json)
                .map_err(|err| EngineError::Serialization(err.to_string()))?;
            if parsed.temp_cache_path.trim().is_empty() {
                parsed.temp_cache_path = default_cache_dir.to_string_lossy().into_owned();
            }
            Ok(parsed)
        }
        None => Ok(default_settings_with_cache(default_cache_dir)),
    }
}

fn map_download_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadItem> {
    let category_str: String = row.get(7)?;
    let status_str: String = row.get(8)?;
    let integrity_str: String = row.get(21)?;
    let source_kind_str: String = row.get(29)?;

    Ok(DownloadItem {
        id: row.get(0)?,
        library_id: row.get(1)?,
        url: row.get(2)?,
        final_url: row.get(3)?,
        filename: row.get(4)?,
        save_path: row.get(5)?,
        temp_path: row.get(6)?,
        category: Category::from_db(&category_str).unwrap_or(Category::Others),
        status: DownloadStatus::from_db(&status_str).unwrap_or(DownloadStatus::Queued),
        total_bytes: row
            .get::<_, Option<i64>>(9)?
            .map(|v| u64::try_from(v).unwrap_or(0)),
        downloaded_bytes: u64::try_from(row.get::<_, i64>(10)?).unwrap_or(0),
        speed_bytes_per_sec: u64::try_from(row.get::<_, i64>(11)?).unwrap_or(0),
        resumable: row.get::<_, i64>(12)? != 0,
        etag: row.get(13)?,
        last_modified: row.get(14)?,
        mime_type: row.get(15)?,
        referrer: row.get(16)?,
        user_agent: row.get(17)?,
        headers_json: row.get(18)?,
        expected_sha256: row.get(19)?,
        verified_hash: row.get(20)?,
        integrity_status: IntegrityStatus::from_db(&integrity_str).unwrap_or(IntegrityStatus::None),
        error_message: row.get(22)?,
        priority: row.get(23)?,
        max_connections: u8::try_from(row.get::<_, i64>(24)?).unwrap_or(8),
        scheduled_for: row.get(25)?,
        completed_at: row.get(26)?,
        created_at: row.get(27)?,
        updated_at: row.get(28)?,
        source_kind: TransferSourceKind::from_db(&source_kind_str),
        torrent_info_hash: row.get(30)?,
        torrent_files_json: row.get(31)?,
        mirror_urls: row
            .get::<_, String>(32)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .unwrap_or_default(),
        proxy_override: row
            .get::<_, Option<String>>(33)
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str(&raw).ok()),
        browser_mode: row.get::<_, i64>(34).unwrap_or(0) != 0,
    })
}

fn read_download(conn: &Connection, id: &str) -> Result<Option<DownloadItem>, EngineError> {
    conn.query_row(
        "SELECT id, library_id, url, final_url, filename, save_path, temp_path,
                category, status, total_bytes, downloaded_bytes, speed_bytes_per_sec,
                resumable, etag, last_modified, mime_type, referrer, user_agent,
                headers_json, expected_sha256, verified_hash, integrity_status,
                error_message, priority, max_connections, scheduled_for, completed_at,
                created_at, updated_at, source_kind, torrent_info_hash, torrent_files_json,
                mirror_urls_json, proxy_override_json, browser_mode
         FROM downloads WHERE id = ?1",
        params![id],
        map_download_row,
    )
    .optional()
    .map_err(map_sqlite)
}

fn read_downloads(
    conn: &Connection,
    library_id: Option<&str>,
    status: Option<DownloadStatus>,
    category: Option<Category>,
) -> Result<Vec<DownloadItem>, EngineError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, library_id, url, final_url, filename, save_path, temp_path,
                    category, status, total_bytes, downloaded_bytes, speed_bytes_per_sec,
                    resumable, etag, last_modified, mime_type, referrer, user_agent,
                    headers_json, expected_sha256, verified_hash, integrity_status,
                    error_message, priority, max_connections, scheduled_for, completed_at,
                    created_at, updated_at, source_kind, torrent_info_hash, torrent_files_json,
                    mirror_urls_json, proxy_override_json, browser_mode
             FROM downloads
             WHERE (?1 IS NULL OR library_id = ?1)
               AND (?2 IS NULL OR status = ?2)
               AND (?3 IS NULL OR category = ?3)
             ORDER BY priority DESC, created_at DESC",
        )
        .map_err(map_sqlite)?;
    let rows = stmt
        .query_map(
            params![
                library_id,
                status.map(DownloadStatus::as_str),
                category.map(Category::as_str)
            ],
            map_download_row,
        )
        .map_err(map_sqlite)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(map_sqlite)
}

fn read_segments(conn: &Connection, download_id: &str) -> Result<Vec<SegmentItem>, EngineError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, download_id, segment_index, start_byte, end_byte,
                    downloaded_bytes, status, speed_bytes_per_sec, error_message
             FROM segments
             WHERE download_id = ?1
             ORDER BY segment_index ASC",
        )
        .map_err(map_sqlite)?;
    let rows = stmt
        .query_map(params![download_id], |row| {
            let status_str: String = row.get(6)?;
            Ok(SegmentItem {
                id: row.get(0)?,
                download_id: row.get(1)?,
                segment_index: u32::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
                start_byte: u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0),
                end_byte: u64::try_from(row.get::<_, i64>(4)?).unwrap_or(0),
                downloaded_bytes: u64::try_from(row.get::<_, i64>(5)?).unwrap_or(0),
                status: SegmentStatus::from_db(&status_str).unwrap_or(SegmentStatus::Pending),
                speed_bytes_per_sec: u64::try_from(row.get::<_, i64>(7)?).unwrap_or(0),
                error_message: row.get(8)?,
            })
        })
        .map_err(map_sqlite)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(map_sqlite)
}

fn read_rules(conn: &Connection) -> Result<Vec<RoutingRule>, EngineError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, enabled, priority, condition_type, pattern,
                    min_size_bytes, max_size_bytes, target_category, target_dir,
                    created_at, updated_at
             FROM rules
             ORDER BY priority ASC, created_at ASC",
        )
        .map_err(map_sqlite)?;
    let rows = stmt
        .query_map([], |row| {
            let cond_str: String = row.get(4)?;
            let cat_str: String = row.get(8)?;
            Ok(RoutingRule {
                id: row.get(0)?,
                name: row.get(1)?,
                enabled: row.get::<_, i64>(2)? != 0,
                priority: row.get(3)?,
                condition_type: RuleConditionType::from_db(&cond_str)
                    .unwrap_or(RuleConditionType::Extension),
                pattern: row.get(5)?,
                min_size_bytes: row
                    .get::<_, Option<i64>>(6)?
                    .map(|v| u64::try_from(v).unwrap_or(0)),
                max_size_bytes: row
                    .get::<_, Option<i64>>(7)?
                    .map(|v| u64::try_from(v).unwrap_or(0)),
                target_category: Category::from_db(&cat_str).unwrap_or(Category::Others),
                target_dir: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })
        .map_err(map_sqlite)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(map_sqlite)
}

fn read_history(
    conn: &Connection,
    library_id: Option<&str>,
) -> Result<Vec<DownloadHistoryItem>, EngineError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, download_id, library_id, filename, url, save_path,
                    category, total_bytes, status, integrity_status, completed_at
             FROM history
             WHERE (?1 IS NULL OR library_id = ?1)
             ORDER BY completed_at DESC",
        )
        .map_err(map_sqlite)?;
    let rows = stmt
        .query_map(params![library_id], |row| {
            let cat_str: String = row.get(6)?;
            let status_str: String = row.get(8)?;
            let integrity_str: String = row.get(9)?;
            Ok(DownloadHistoryItem {
                id: row.get(0)?,
                download_id: row.get(1)?,
                library_id: row.get(2)?,
                filename: row.get(3)?,
                url: row.get(4)?,
                save_path: row.get(5)?,
                category: Category::from_db(&cat_str).unwrap_or(Category::Others),
                total_bytes: row
                    .get::<_, Option<i64>>(7)?
                    .map(|v| u64::try_from(v).unwrap_or(0)),
                status: DownloadStatus::from_db(&status_str).unwrap_or(DownloadStatus::Completed),
                integrity_status: IntegrityStatus::from_db(&integrity_str)
                    .unwrap_or(IntegrityStatus::Completed),
                completed_at: row.get(10)?,
            })
        })
        .map_err(map_sqlite)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(map_sqlite)
}
