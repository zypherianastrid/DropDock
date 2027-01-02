//! DropDock core download engine crate.
//!
//! Kept strictly free of Tauri dependencies so it compiles and tests fast.

pub mod checkpoint;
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
pub mod host_limits;
pub mod http_auth;
pub mod huggingface;
pub mod image_gallery;
pub mod integrity;
pub mod limiter;
pub mod manager;
pub mod mcp;
pub mod media;
pub mod models;
pub mod motw;
pub mod openapi;
pub mod post_actions;
pub mod power;
pub mod probe;
pub mod queue;
pub mod release;
pub mod remote_server;
pub mod retry;
pub mod routing;
pub mod rpc;
pub mod rss;
pub mod scheduler;
pub mod segment;
pub mod settings;
pub mod sources;
pub mod storage;
pub mod streaming;
pub mod torrent;
pub mod webhooks;
pub mod worker;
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
    DeviceRegistry, DiscoveredDevice, HandoverRecord, LOCALSEND_PORT, LOCALSEND_PROTOCOL_VERSION,
    LocalSendFileMeta, LocalSendInfo, LocalSendPrepareUploadRequest,
    LocalSendPrepareUploadResponse, PairedDevice, PairingChallenge, build_localsend_info,
    discover_lan_devices, discover_localsend_devices, handover_file_to_device,
    handover_file_to_device_auto, parse_localsend_announcement, save_received_handover,
    send_file_via_localsend, send_url_to_device, send_url_to_device_auto,
};
pub use error::EngineError;
pub use filename::{deduplicate_path, sanitize_windows_filename};
pub use grabber::{GrabPageResult, GrabbedLinkItem, GrabbedLinkSource, extract_links_from_html};
pub use helpers::{
    HelperToolsReport, ensure_all_helpers_ready, ensure_ffmpeg_ready, ensure_ytdlp_ready,
};
pub use history_export::{HistoryExportFormat, export_history_items, export_urls_txt};
pub use host_limits::{DEFAULT_HOST_LIMIT_TTL, HostLimits};
pub use http_auth::{
    AuthChallengeKind, build_digest_authorization, build_ntlm_type1_header,
    build_ntlm_type3_header, parse_www_authenticate, request_uri_for_url, split_domain_username,
};
pub use huggingface::{
    DEFAULT_HF_BASE_URL, HF_MIRROR_BASE_URL, HuggingFaceFileEntry, HuggingFaceModelPlan,
    HuggingFaceModelSummary, default_lm_studio_models_dir, detect_gguf_quantization,
    list_huggingface_model_files, normalize_hf_mirror, parse_hf_repo_id, parse_hf_search_json,
    parse_hf_tree_json, search_huggingface_models,
};
pub use queue::{DEFAULT_MAIN_QUEUE_ID, DEFAULT_NIGHT_QUEUE_ID, DownloadQueue, builtin_queues};
pub use streaming::{
    NativeStreamKind, StreamDownloadReport, StreamPlan, StreamSegment,
    detect_native_stream_kind, detect_stream_kind_from_content_type, download_native_stream,
    is_native_stream_url, parse_dash_manifest, parse_hls_media_playlist,
    select_hls_master_variant,
};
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
    MediaAudioFormat, MediaConvertFormat, MediaDownloadInput, MediaFormatOption,
    MediaPlaylistEntry, MediaProbeResult, MediaToolResult, MediaToolsStatus,
    build_ffmpeg_convert_args, build_ffmpeg_shrink_args, compute_target_video_bitrate_kbps,
    detect_media_tools, is_video_page_url, normalize_video_filename_hint,
    parse_ffmpeg_duration_secs, probe_media_url, run_ffmpeg_convert, run_ffmpeg_shrink,
};
pub use models::{
    Category, DownloadHistoryItem, DownloadItem, DownloadStatus, EngineSnapshot, IntegrityStatus,
    Library, RoutingRule, RuleConditionType, SegmentItem, SegmentStatus, TorrentFileEntry,
    TorrentLiveStats, TransferSourceKind,
};
pub use motw::write_zone_identifier;
pub use openapi::build_openapi_spec;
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
    extract_bep19_url_list_from_torrent, extract_web_seeds_from_magnet, is_magnet_uri,
    is_torrent_source, merge_web_seeds_into_magnet, parse_torrent_bytes_metadata,
};
pub use webhooks::{WebhookEvent, WebhookPayload, dispatch_webhook, sign_webhook_payload};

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
