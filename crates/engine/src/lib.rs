//! DropDock core download engine crate.
//!
//! Kept strictly free of Tauri dependencies so it compiles and tests fast.

pub mod clipboard;
pub mod db;
pub mod debrid;
pub mod devices;
pub mod error;
pub mod filename;
pub mod ftp;
pub mod grabber;
pub mod helpers;
pub mod history_export;
pub mod image_gallery;
pub mod integrity;
pub mod limiter;
pub mod manager;
pub mod mcp;
pub mod media;
pub mod models;
pub mod motw;
pub mod post_actions;
pub mod power;
pub mod probe;
pub mod release;
pub mod remote_server;
pub mod routing;
pub mod rpc;
pub mod rss;
pub mod scheduler;
pub mod segment;
pub mod settings;
pub mod sources;
pub mod storage;
pub mod torrent;
pub mod writer;

pub use clipboard::{
    extract_downloadable_urls, infer_filename_from_url, looks_like_direct_file_url,
    remember_extension_rule, remember_path_rule,
};
pub use db::{
    CreateLibraryInput, DbConfig, DbHandle, DbOpenReport, ProgressBatchUpdate,
    SegmentProgressUpdate, UpdateLibraryInput,
};
pub use debrid::{DebridProvider, DebridResolvedLink, resolve_magnet_via_debrid};
pub use devices::{
    DeviceRegistry, DiscoveredDevice, HandoverRecord, PairedDevice, PairingChallenge,
    discover_lan_devices, handover_file_to_device, handover_file_to_device_auto,
    save_received_handover, send_url_to_device, send_url_to_device_auto,
};
pub use error::EngineError;
pub use filename::{deduplicate_path, sanitize_windows_filename};
pub use grabber::{GrabPageResult, GrabbedLinkItem, GrabbedLinkSource, extract_links_from_html};
pub use helpers::{
    HelperToolsReport, ensure_all_helpers_ready, ensure_ffmpeg_ready, ensure_ytdlp_ready,
};
pub use history_export::{HistoryExportFormat, export_history_items};
pub use image_gallery::{
    GalleryImageItem, GalleryProbeResult, GalleryToolsStatus, detect_gallery_dl,
    probe_image_gallery_url,
};
pub use integrity::{
    ArchiveVerifyReport, ChecksumAlgorithm, ChecksumReport, verify_file_checksum,
    verify_zip_archive,
};
pub use limiter::SpeedLimitCoordinator;
pub use manager::{DownloadManager, DownloadPreviewInfo, EnqueueDownloadInput};
pub use media::{
    MediaAudioFormat, MediaDownloadInput, MediaFormatOption, MediaPlaylistEntry, MediaProbeResult,
    MediaToolsStatus, detect_media_tools, is_video_page_url, normalize_video_filename_hint,
    probe_media_url,
};
pub use models::{
    Category, DownloadHistoryItem, DownloadItem, DownloadStatus, EngineSnapshot, IntegrityStatus,
    Library, RoutingRule, RuleConditionType, SegmentItem, SegmentStatus, TorrentFileEntry,
    TorrentLiveStats, TransferSourceKind,
};
pub use motw::write_zone_identifier;
pub use post_actions::{
    DefenderScanOutcome, PostDownloadActionSummary, execute_post_download_actions,
    extract_archive_safely, extract_zip_safely, parse_defender_exit_code,
};
pub use power::{PowerCountdownState, is_microphone_in_use, is_on_battery_power};
pub use release::{
    GithubReleaseInfo, fetch_latest_github_release, is_newer_semver, parse_github_release_json,
};
pub use remote_server::{RemoteServerConfig, RemoteServerStatus, start_remote_server};
pub use rpc::{JsonRpcError, JsonRpcRequest, JsonRpcResponse, handle_json_rpc_request};
pub use rss::{RssFeedEntry, fetch_rss_feed, matches_rss_filter, parse_rss_feed_xml};
pub use probe::{
    ProbeMetadata, RequestHeaders, expected_binary_extension, looks_like_html_body,
    probe_has_webpage_warning, same_host_or_subdomain,
};
pub use routing::{
    RoutingDecision, category_subfolder_name, default_builtin_routing_rules, default_category_for,
    export_rules_json, import_rules_json, resolve_routing_target,
};
pub use settings::{
    AppSettings, DefaultDownloadBehavior, ProxyMode, ProxyOverride, QueueCompletionAction,
    SiteNetworkRule, ThemeMode, TorrentRssFeed, Weekday, default_settings_with_cache,
    export_settings_json, import_settings_json, match_site_rule,
};
pub use sources::{GoogleDriveResolved, parse_sha256_manifest, resolve_google_drive_url};
pub use storage::{
    CacheStats, StorageStats, clear_temp_cache, get_cache_stats, storage_stats,
    trash_or_delete_file,
};
pub use torrent::{
    EnqueueTorrentInput, ProbeTorrentInput, TorrentProbeMetadata, TorrentSessionConfig,
    is_magnet_uri, is_torrent_source, parse_torrent_bytes_metadata,
};

/// Static metadata describing the running engine instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInfo {
    pub name: &'static str,
    pub version: &'static str,
}

/// Returns basic metadata for the DropDock core engine.
pub fn engine_info() -> EngineInfo {
    EngineInfo {
        name: "DropDock Engine",
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// Validates that a candidate download URL uses `http`, `https`, `ftp`, or `ftps`.
pub fn validate_download_url(raw: &str) -> Result<String, EngineError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput("URL cannot be empty".to_owned()));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("ftps://"))
    {
        return Err(EngineError::InvalidInput(
            "only http://, https://, ftp://, and ftps:// URLs are supported".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validates that a candidate webpage/HTTP URL uses `http` or `https`.
pub fn validate_http_url(raw: &str) -> Result<String, EngineError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput("URL cannot be empty".to_owned()));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(EngineError::InvalidInput(
            "only http:// and https:// URLs are supported".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_info_reports_workspace_version() {
        let info = engine_info();
        assert_eq!(info.name, "DropDock Engine");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn validate_http_url_accepts_http_and_https() {
        assert_eq!(
            validate_http_url("  https://releases.ubuntu.com/24.04/ubuntu.iso "),
            Ok("https://releases.ubuntu.com/24.04/ubuntu.iso".to_owned())
        );
        assert_eq!(
            validate_http_url("http://localhost:8080/file.bin"),
            Ok("http://localhost:8080/file.bin".to_owned())
        );
    }

    #[test]
    fn validate_http_url_rejects_empty_and_unsafe_schemes() {
        assert_eq!(
            validate_http_url("   "),
            Err(EngineError::InvalidInput("URL cannot be empty".to_owned()))
        );
        assert_eq!(
            validate_http_url("ftp://example.com/file.zip"),
            Err(EngineError::InvalidInput(
                "only http:// and https:// URLs are supported".to_owned()
            ))
        );
        assert_eq!(
            validate_http_url("file:///C:/Windows/System32/calc.exe"),
            Err(EngineError::InvalidInput(
                "only http:// and https:// URLs are supported".to_owned()
            ))
        );
    }
}
