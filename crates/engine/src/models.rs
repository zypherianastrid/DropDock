use serde::{Deserialize, Serialize};
use specta::Type;

/// Download destination library (named root directory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub id: String,
    pub name: String,
    pub root_dir: String,
    pub is_default: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Transfer lifecycle states aligned with Section 7.2 & Tahap 5 state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum DownloadStatus {
    Queued,
    Probing,
    Downloading,
    Paused,
    Failed,
    Finalizing,
    Verifying,
    Completed,
    Scheduled,
}

impl DownloadStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Probing => "probing",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Failed => "failed",
            Self::Finalizing => "finalizing",
            Self::Verifying => "verifying",
            Self::Completed => "completed",
            Self::Scheduled => "scheduled",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "probing" => Some(Self::Probing),
            "downloading" => Some(Self::Downloading),
            "paused" => Some(Self::Paused),
            "failed" => Some(Self::Failed),
            "finalizing" => Some(Self::Finalizing),
            "verifying" => Some(Self::Verifying),
            "completed" => Some(Self::Completed),
            "scheduled" => Some(Self::Scheduled),
            _ => None,
        }
    }

    pub fn is_in_flight(self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Probing | Self::Downloading | Self::Finalizing | Self::Verifying
        )
    }

    pub fn is_unfinished(self) -> bool {
        !matches!(self, Self::Completed)
    }
}

/// Logical file categories displayed in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Documents,
    Media,
    Applications,
    Compressed,
    Others,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Documents => "documents",
            Self::Media => "media",
            Self::Applications => "applications",
            Self::Compressed => "compressed",
            Self::Others => "others",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "documents" => Some(Self::Documents),
            "media" => Some(Self::Media),
            "applications" => Some(Self::Applications),
            "compressed" => Some(Self::Compressed),
            "others" => Some(Self::Others),
            _ => None,
        }
    }
}

/// Integrity verification state displayed after completion (no "Extracted" wording per Section 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum IntegrityStatus {
    None,
    Verifying,
    Sha256Verified,
    ArchiveVerified,
    Completed,
    HashMismatch,
}

impl IntegrityStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Verifying => "verifying",
            Self::Sha256Verified => "sha256Verified",
            Self::ArchiveVerified => "archiveVerified",
            Self::Completed => "completed",
            Self::HashMismatch => "hashMismatch",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::None),
            "verifying" => Some(Self::Verifying),
            "sha256Verified" => Some(Self::Sha256Verified),
            "archiveVerified" => Some(Self::ArchiveVerified),
            "completed" => Some(Self::Completed),
            "hashMismatch" => Some(Self::HashMismatch),
            _ => None,
        }
    }
}

/// Transfer transport backend (`http` multi-segment range, `ftp`/`ftps`, or `torrent` peer swarm).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TransferSourceKind {
    #[default]
    Http,
    Ftp,
    Torrent,
}

impl TransferSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Ftp => "ftp",
            Self::Torrent => "torrent",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "ftp" => Self::Ftp,
            "torrent" => Self::Torrent,
            _ => Self::Http,
        }
    }
}

/// Individual file descriptor inside a multi-file BitTorrent transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFileEntry {
    pub index: u32,
    pub path: String,
    pub size_bytes: u64,
    pub selected: bool,
}

/// Live runtime swarm metrics for an active or seeding torrent download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TorrentLiveStats {
    pub info_hash: String,
    pub peers_connected: u32,
    pub seeders: u32,
    pub upload_speed_bytes_per_sec: u64,
    pub uploaded_bytes: u64,
    pub seeding: bool,
    pub files: Vec<TorrentFileEntry>,
}

/// Persistent download entity managed by the engine and repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub library_id: String,
    pub url: String,
    pub final_url: Option<String>,
    pub filename: String,
    pub save_path: String,
    pub temp_path: Option<String>,
    pub category: Category,
    pub status: DownloadStatus,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub resumable: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub mime_type: Option<String>,
    pub referrer: Option<String>,
    pub user_agent: Option<String>,
    pub headers_json: String,
    pub expected_sha256: Option<String>,
    pub verified_hash: Option<String>,
    pub integrity_status: IntegrityStatus,
    pub error_message: Option<String>,
    pub priority: i32,
    pub max_connections: u8,
    pub scheduled_for: Option<i64>,
    pub completed_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    #[specta(optional)]
    pub source_kind: TransferSourceKind,
    #[serde(default)]
    #[specta(optional)]
    pub torrent_info_hash: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub torrent_files_json: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub mirror_urls: Vec<String>,
    #[serde(default)]
    #[specta(optional)]
    pub proxy_override: Option<crate::settings::ProxyOverride>,
    #[serde(default)]
    #[specta(optional)]
    pub browser_mode: bool,
}

/// Segment lifecycle state for multi-range transfers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SegmentStatus {
    Pending,
    Active,
    Paused,
    Completed,
    Failed,
}

impl SegmentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "active" => Some(Self::Active),
            "paused" => Some(Self::Paused),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// Persistent segment slice belonging to a download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SegmentItem {
    pub id: i64,
    pub download_id: String,
    pub segment_index: u32,
    pub start_byte: u64,
    pub end_byte: u64,
    pub downloaded_bytes: u64,
    pub status: SegmentStatus,
    pub speed_bytes_per_sec: u64,
    pub error_message: Option<String>,
}

/// Routing matcher condition types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RuleConditionType {
    Extension,
    Domain,
    UrlRegex,
    SizeRange,
    MimeType,
}

impl RuleConditionType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Extension => "extension",
            Self::Domain => "domain",
            Self::UrlRegex => "urlRegex",
            Self::SizeRange => "sizeRange",
            Self::MimeType => "mimeType",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "extension" => Some(Self::Extension),
            "domain" => Some(Self::Domain),
            "urlRegex" => Some(Self::UrlRegex),
            "sizeRange" => Some(Self::SizeRange),
            "mimeType" => Some(Self::MimeType),
            _ => None,
        }
    }
}

/// Persistent file routing rule entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RoutingRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub priority: i32,
    pub condition_type: RuleConditionType,
    pub pattern: String,
    pub min_size_bytes: Option<u64>,
    pub max_size_bytes: Option<u64>,
    pub target_category: Category,
    pub target_dir: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Completed or archived transfer history record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DownloadHistoryItem {
    pub id: String,
    pub download_id: Option<String>,
    pub library_id: String,
    pub filename: String,
    pub url: String,
    pub save_path: String,
    pub category: Category,
    pub total_bytes: Option<u64>,
    pub status: DownloadStatus,
    pub integrity_status: IntegrityStatus,
    pub completed_at: i64,
}

use crate::power::PowerCountdownState;

/// Aggregated state snapshot streamed to the frontend via Tauri `Channel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EngineSnapshot {
    pub libraries: Vec<Library>,
    pub active_library_id: String,
    pub downloads: Vec<DownloadItem>,
    pub aggregate_speed_bytes_per_sec: u64,
    pub active_connections: u32,
    pub active_count: u32,
    pub adaptive_throttle_active: bool,
    pub power_countdown: Option<PowerCountdownState>,
    #[serde(default)]
    #[specta(optional)]
    pub torrent_stats: std::collections::HashMap<String, TorrentLiveStats>,
}
