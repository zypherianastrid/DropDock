pub mod migrations;
mod store;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::models::SegmentStatus;

pub use store::DbHandle;

/// Database initialization parameters.
#[derive(Debug, Clone)]
pub struct DbConfig {
    pub db_path: PathBuf,
    pub default_downloads_dir: PathBuf,
    pub default_cache_dir: PathBuf,
}

/// Request payload for creating a new download library.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CreateLibraryInput {
    pub name: String,
    pub root_dir: String,
}

/// Request payload for renaming or moving an existing library root folder.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateLibraryInput {
    pub id: String,
    pub name: String,
    pub root_dir: String,
}

/// Per-segment live telemetry flushed alongside download progress batches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentProgressUpdate {
    pub segment_index: u32,
    pub start_byte: u64,
    pub end_byte: u64,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub status: SegmentStatus,
}

/// Batched progress update applied by the dedicated writer thread.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressBatchUpdate {
    pub download_id: String,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub segment_updates: Vec<SegmentProgressUpdate>,
}

/// Summary returned after opening the DB and running startup crash recovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbOpenReport {
    pub recovered_downloads: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::EngineError;
    use crate::models::{
        Category, DownloadHistoryItem, DownloadItem, DownloadStatus, IntegrityStatus, RoutingRule,
        RuleConditionType, SegmentItem, SegmentStatus, TorrentFileEntry, TransferSourceKind,
    };
    use rusqlite::Connection;
    use tempfile::TempDir;

    fn test_config(dir: &TempDir) -> DbConfig {
        DbConfig {
            db_path: dir.path().join("dropdock.db"),
            default_downloads_dir: dir.path().join("Downloads"),
            default_cache_dir: dir.path().join("Cache"),
        }
    }

    #[test]
    fn migrations_validate_cleanly() {
        migrations::migrations()
            .validate()
            .expect("migrations must be valid");
    }

    #[test]
    fn library_crud_enforces_invariants_and_persists_across_reopen() {
        let tmp = TempDir::new().expect("tempdir");
        let cfg = test_config(&tmp);

        let (db, report) = DbHandle::open(cfg.clone()).expect("open db");
        assert_eq!(report.recovered_downloads, 0);

        let initial_libs = db.list_libraries().expect("list libraries");
        assert_eq!(initial_libs.len(), 1);
        assert_eq!(initial_libs[0].name, "Personal Downloads");
        assert!(initial_libs[0].is_default);

        // Cannot delete last library
        assert!(matches!(
            db.delete_library(&initial_libs[0].id),
            Err(EngineError::Conflict(_))
        ));

        // Create second library & switch active
        let work = db
            .create_library(CreateLibraryInput {
                name: "Work Assets".to_owned(),
                root_dir: tmp.path().join("Work").to_string_lossy().into_owned(),
            })
            .expect("create library");
        db.set_active_library(&work.id).expect("set active library");

        // Rename second library
        let updated = db
            .update_library(UpdateLibraryInput {
                id: work.id.clone(),
                name: "Work ISO".to_owned(),
                root_dir: work.root_dir.clone(),
            })
            .expect("rename library");
        assert_eq!(updated.name, "Work ISO");

        db.shutdown().expect("shutdown cleanly");

        // Reopen and verify persistence
        let (db2, _) = DbHandle::open(cfg).expect("reopen db");
        let libs2 = db2.list_libraries().expect("list libs");
        assert_eq!(libs2.len(), 2);
        assert!(
            libs2
                .iter()
                .any(|l| l.id == work.id && l.name == "Work ISO")
        );
        let settings2 = db2.get_settings().expect("get settings");
        assert_eq!(settings2.active_library_id, work.id);

        // Deleting a library with an active transfer must fail
        db2.upsert_download(DownloadItem {
            id: "dl-active-1".to_owned(),
            library_id: work.id.clone(),
            url: "https://example.com/archive.iso".to_owned(),
            final_url: None,
            filename: "archive.iso".to_owned(),
            save_path: tmp
                .path()
                .join("Work/archive.iso")
                .to_string_lossy()
                .into_owned(),
            temp_path: None,
            category: Category::Compressed,
            status: DownloadStatus::Downloading,
            total_bytes: Some(10_000),
            downloaded_bytes: 2_500,
            speed_bytes_per_sec: 512,
            resumable: true,
            etag: None,
            last_modified: None,
            mime_type: Some("application/octet-stream".to_owned()),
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
            mirror_urls: Vec::new(),
            proxy_override: None,
            browser_mode: false,
        })
        .expect("insert active transfer");

        assert!(matches!(
            db2.delete_library(&work.id),
            Err(EngineError::Conflict(_))
        ));

        db2.shutdown().expect("shutdown");
    }

    #[test]
    fn settings_persist_and_support_export_import_reset() {
        let tmp = TempDir::new().expect("tempdir");
        let cfg = test_config(&tmp);
        let (db, _) = DbHandle::open(cfg.clone()).expect("open db");

        let mut next = db.get_settings().expect("get defaults");
        next.speed_limit_kbps = Some(8192);
        next.connections_per_download = 16;
        next.language = "id-ID".to_owned();
        db.update_settings(next.clone()).expect("save settings");

        let exported = db.export_settings().expect("export");
        db.shutdown().expect("shutdown");

        let (db2, _) = DbHandle::open(cfg).expect("reopen");
        let loaded = db2.get_settings().expect("load");
        assert_eq!(loaded.speed_limit_kbps, Some(8192));
        assert_eq!(loaded.connections_per_download, 16);
        assert_eq!(loaded.language, "id-ID");

        let reset = db2.reset_settings().expect("reset");
        assert_eq!(reset.connections_per_download, 8);
        assert_eq!(reset.language, "en-US");

        let imported = db2.import_settings(&exported).expect("re-import");
        assert_eq!(imported.speed_limit_kbps, Some(8192));
        assert_eq!(imported.connections_per_download, 16);
        db2.shutdown().expect("shutdown");
    }

    #[test]
    fn crash_recovery_moves_interrupted_downloads_and_segments_to_paused() {
        let tmp = TempDir::new().expect("tempdir");
        let cfg = test_config(&tmp);

        {
            let (db, _) = DbHandle::open(cfg.clone()).expect("open db");
            db.upsert_download(DownloadItem {
                id: "dl-crash".to_owned(),
                library_id: "default".to_owned(),
                url: "https://example.com/big.zip".to_owned(),
                final_url: None,
                filename: "big.zip".to_owned(),
                save_path: tmp
                    .path()
                    .join("Downloads/big.zip")
                    .to_string_lossy()
                    .into_owned(),
                temp_path: Some(
                    tmp.path()
                        .join("Cache/big.zip.part")
                        .to_string_lossy()
                        .into_owned(),
                ),
                category: Category::Compressed,
                status: DownloadStatus::Downloading,
                total_bytes: Some(2000),
                downloaded_bytes: 500,
                speed_bytes_per_sec: 1024,
                resumable: true,
                etag: Some("\"v1\"".to_owned()),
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
                created_at: 100,
                updated_at: 100,
                source_kind: TransferSourceKind::Http,
                torrent_info_hash: None,
                torrent_files_json: None,
                mirror_urls: Vec::new(),
                proxy_override: None,
                browser_mode: false,
            })
            .expect("insert download");

            db.upsert_segments(
                "dl-crash",
                vec![
                    SegmentItem {
                        id: 0,
                        download_id: "dl-crash".to_owned(),
                        segment_index: 0,
                        start_byte: 0,
                        end_byte: 999,
                        downloaded_bytes: 500,
                        status: SegmentStatus::Active,
                        speed_bytes_per_sec: 1024,
                        error_message: None,
                    },
                    SegmentItem {
                        id: 0,
                        download_id: "dl-crash".to_owned(),
                        segment_index: 1,
                        start_byte: 1000,
                        end_byte: 1999,
                        downloaded_bytes: 0,
                        status: SegmentStatus::Pending,
                        speed_bytes_per_sec: 0,
                        error_message: None,
                    },
                ],
            )
            .expect("insert segments");

            db.flush_progress_batch_async(vec![ProgressBatchUpdate {
                download_id: "dl-crash".to_owned(),
                downloaded_bytes: 750,
                speed_bytes_per_sec: 2048,
                segment_updates: vec![SegmentProgressUpdate {
                    segment_index: 0,
                    start_byte: 0,
                    end_byte: 999,
                    downloaded_bytes: 750,
                    speed_bytes_per_sec: 2048,
                    status: SegmentStatus::Active,
                }],
            }])
            .expect("enqueue batch flush");
            db.flush().expect("flush batch");
            db.shutdown().expect("shutdown");
        }

        // Simulate crash while downloading even before reopening via raw SQL check
        let conn = Connection::open(&cfg.db_path).expect("raw sqlite");
        let saved_bytes: i64 = conn
            .query_row(
                "SELECT downloaded_bytes FROM downloads WHERE id = 'dl-crash'",
                [],
                |row| row.get(0),
            )
            .expect("query bytes");
        assert_eq!(saved_bytes, 750);
        drop(conn);

        // Reopen triggers startup crash recovery
        let (db2, report) = DbHandle::open(cfg).expect("reopen triggers crash recovery");
        assert_eq!(report.recovered_downloads, 1);

        let recovered = db2
            .get_download("dl-crash")
            .expect("get recovered")
            .expect("exists");
        assert_eq!(recovered.status, DownloadStatus::Paused);
        assert_eq!(recovered.speed_bytes_per_sec, 0);
        assert_eq!(recovered.downloaded_bytes, 750);

        let segs = db2.list_segments("dl-crash").expect("list segments");
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].status, SegmentStatus::Paused);
        assert_eq!(segs[0].downloaded_bytes, 750);
        assert_eq!(segs[0].speed_bytes_per_sec, 0);

        let initial_count = db2.list_rules().expect("initial seeded rules").len();
        assert!(initial_count >= 14);
        // Verify rules & history repositories work too
        db2.upsert_rule(RoutingRule {
            id: "rule-1".to_owned(),
            name: "Installers".to_owned(),
            enabled: true,
            priority: 1,
            condition_type: RuleConditionType::Extension,
            pattern: ".exe,.msi".to_owned(),
            min_size_bytes: None,
            max_size_bytes: None,
            target_category: Category::Applications,
            target_dir: tmp
                .path()
                .join("Downloads/Applications")
                .to_string_lossy()
                .into_owned(),
            created_at: 100,
            updated_at: 100,
        })
        .expect("upsert rule");
        let rules_after = db2.list_rules().expect("list rules");
        assert_eq!(rules_after.len(), initial_count + 1);
        assert!(rules_after.iter().any(|r| r.id == "rule-1"));

        db2.delete_rule("builtin-archives")
            .expect("delete builtin rule");
        assert_eq!(db2.list_rules().expect("after delete").len(), initial_count);
        let restored = db2.restore_builtin_rules().expect("restore builtin rules");
        assert!(restored.iter().any(|r| r.id == "builtin-archives"));
        assert_eq!(restored.len(), initial_count + 1);

        db2.record_history(DownloadHistoryItem {
            id: "hist-1".to_owned(),
            download_id: Some("dl-crash".to_owned()),
            library_id: "default".to_owned(),
            filename: "big.zip".to_owned(),
            url: "https://example.com/big.zip".to_owned(),
            save_path: tmp
                .path()
                .join("Downloads/big.zip")
                .to_string_lossy()
                .into_owned(),
            category: Category::Compressed,
            total_bytes: Some(2000),
            status: DownloadStatus::Completed,
            integrity_status: IntegrityStatus::Completed,
            completed_at: 200,
        })
        .expect("record history");
        assert_eq!(db2.list_history(None).expect("list history").len(), 1);
        db2.clear_history(None).expect("clear history");
        assert_eq!(
            db2.list_history(None).expect("list history cleared").len(),
            0
        );

        db2.shutdown().expect("shutdown");
    }

    #[test]
    fn migrations_v2_persists_torrent_fields_and_post_action_settings() {
        let tmp = TempDir::new().expect("tempdir");
        let cfg = test_config(&tmp);
        let (db, _) = DbHandle::open(cfg.clone()).expect("open db");

        let mut settings = db.get_settings().expect("get defaults");
        assert!(!settings.torrent_seed_after_complete);
        assert!(!settings.auto_extract_archives);
        assert!(!settings.auto_scan_defender);
        settings.torrent_seed_after_complete = true;
        settings.torrent_upload_limit_kbps = Some(512);
        settings.auto_extract_archives = true;
        settings.auto_scan_defender = true;
        db.update_settings(settings).expect("update settings");

        let files_json = serde_json::to_string(&vec![TorrentFileEntry {
            index: 0,
            path: "ubuntu-24.04.iso".to_owned(),
            size_bytes: 5_000_000,
            selected: true,
        }])
        .expect("serialize files");

        db.upsert_download(DownloadItem {
            id: "dl-torrent-1".to_owned(),
            library_id: "default".to_owned(),
            url: "magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862".to_owned(),
            final_url: None,
            filename: "Ubuntu Release".to_owned(),
            save_path: tmp
                .path()
                .join("Downloads/Applications/Ubuntu Release")
                .to_string_lossy()
                .into_owned(),
            temp_path: None,
            category: Category::Applications,
            status: DownloadStatus::Paused,
            total_bytes: Some(5_000_000),
            downloaded_bytes: 0,
            speed_bytes_per_sec: 0,
            resumable: true,
            etag: None,
            last_modified: None,
            mime_type: Some("application/x-bittorrent".to_owned()),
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
            created_at: 300,
            updated_at: 300,
            source_kind: TransferSourceKind::Torrent,
            torrent_info_hash: Some("cab507494d02ebb1178b38f2e9d7be299c86b862".to_owned()),
            torrent_files_json: Some(files_json.clone()),
            mirror_urls: Vec::new(),
            proxy_override: None,
            browser_mode: false,
        })
        .expect("upsert torrent download");

        db.shutdown().expect("shutdown");

        let (db2, _) = DbHandle::open(cfg).expect("reopen db");
        let loaded = db2
            .get_download("dl-torrent-1")
            .expect("get torrent")
            .expect("must exist");
        assert_eq!(loaded.source_kind, TransferSourceKind::Torrent);
        assert_eq!(
            loaded.torrent_info_hash.as_deref(),
            Some("cab507494d02ebb1178b38f2e9d7be299c86b862")
        );
        assert_eq!(
            loaded.torrent_files_json.as_deref(),
            Some(files_json.as_str())
        );

        let loaded_settings = db2.get_settings().expect("get settings");
        assert!(loaded_settings.torrent_seed_after_complete);
        assert_eq!(loaded_settings.torrent_upload_limit_kbps, Some(512));
        assert!(loaded_settings.auto_extract_archives);
        assert!(loaded_settings.auto_scan_defender);

        db2.shutdown().expect("shutdown");
    }
}
