use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use bytes::Bytes;
use chrono::Utc;
use librqbit::api::TorrentIdOrHash;
use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig, ListenerMode,
    ListenerOptions, Magnet, ManagedTorrent, Session, SessionOptions, SessionPersistenceConfig,
    TorrentStatsState, torrent_from_bytes,
};
type ManagedTorrentHandle = Arc<ManagedTorrent>;
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::sync::{Mutex as AsyncMutex, OnceCell};
use tracing::{info, warn};
use url::Url;
use uuid::Uuid;

use crate::db::DbHandle;
use crate::error::EngineError;
use crate::filename::sanitize_windows_filename;
use crate::models::{
    Category, DownloadHistoryItem, DownloadItem, DownloadStatus, IntegrityStatus, TorrentFileEntry,
    TorrentLiveStats, TransferSourceKind,
};
use crate::routing::default_category_for;
use crate::settings::AppSettings;

/// Request payload for inspecting a magnet URI or `.torrent` file/URL prior to queuing.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProbeTorrentInput {
    pub source: String,
    pub torrent_bytes_base64: Option<String>,
}

/// Extracted BitTorrent metadata used to preview and select files before starting.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TorrentProbeMetadata {
    pub name: String,
    pub info_hash: String,
    pub total_bytes: u64,
    pub files: Vec<TorrentFileEntry>,
    pub suggested_category: Category,
    pub is_magnet: bool,
    #[serde(default)]
    pub web_seeds: Vec<String>,
}

/// Input payload for starting or queuing a BitTorrent / Magnet download.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueTorrentInput {
    pub library_id: String,
    pub source: String,
    pub torrent_bytes_base64: Option<String>,
    pub save_dir: String,
    pub selected_file_indices: Option<Vec<u32>>,
    pub initial_peers: Option<Vec<String>>,
    pub priority: Option<i32>,
    pub start_paused: bool,
    #[serde(default)]
    #[specta(optional)]
    pub sequential: Option<bool>,
}

/// Curated public BitTorrent trackers appended when `torrentUsePublicTrackers` is enabled.
pub const PUBLIC_TRACKERS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://exodus.desync.com:6969/announce",
    "https://tracker.tamersunion.org:443/announce",
];

/// Appends custom and optional public trackers to a `magnet:?` URI without duplicating existing trackers.
pub fn merge_trackers_into_magnet(
    raw_url: &str,
    custom_trackers: &[String],
    use_public_trackers: bool,
) -> String {
    if !is_magnet_uri(raw_url) {
        return raw_url.to_owned();
    }
    let mut out = raw_url.trim().to_owned();
    let lower = out.to_ascii_lowercase();
    let mut candidates: Vec<&str> = custom_trackers
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if use_public_trackers {
        candidates.extend_from_slice(PUBLIC_TRACKERS);
    }
    for tr in candidates {
        let encoded = url::form_urlencoded::byte_serialize(tr.as_bytes()).collect::<String>();
        if !lower.contains(&encoded.to_ascii_lowercase()) && !out.contains(tr) {
            out.push_str("&tr=");
            out.push_str(&encoded);
        }
    }
    out
}

/// Extracts BEP 19 HTTP/FTP Web Seed URLs (`ws=` and `as=` parameters) from a magnet URI.
pub fn extract_web_seeds_from_magnet(raw_url: &str) -> Vec<String> {
    if !is_magnet_uri(raw_url) {
        return Vec::new();
    }
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return Vec::new();
    };
    let mut seeds = Vec::new();
    for (k, v) in parsed.query_pairs() {
        if (k.eq_ignore_ascii_case("ws") || k.eq_ignore_ascii_case("as"))
            && (v.starts_with("http://") || v.starts_with("https://") || v.starts_with("ftp://"))
        {
            let s = v.trim().to_owned();
            if !seeds.contains(&s) {
                seeds.push(s);
            }
        }
    }
    seeds
}

/// Appends unique BEP 19 HTTP/FTP Web Seed URLs (`&ws=...`) to a magnet URI.
pub fn merge_web_seeds_into_magnet(raw_url: &str, web_seeds: &[String]) -> String {
    if !is_magnet_uri(raw_url) {
        return raw_url.to_owned();
    }
    let existing = extract_web_seeds_from_magnet(raw_url);
    let mut out = raw_url.trim().to_owned();
    for raw in web_seeds {
        let s = raw.trim();
        if !(s.starts_with("http://") || s.starts_with("https://") || s.starts_with("ftp://")) {
            continue;
        }
        if existing.iter().any(|e| e == s) {
            continue;
        }
        let encoded = url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
        out.push_str("&ws=");
        out.push_str(&encoded);
    }
    out
}

fn bencode_read_string(data: &[u8], pos: &mut usize) -> Option<Vec<u8>> {
    let colon = data[*pos..].iter().position(|&b| b == b':')?;
    let len_str = std::str::from_utf8(&data[*pos..*pos + colon]).ok()?;
    let len = len_str.parse::<usize>().ok()?;
    let start = *pos + colon + 1;
    let end = start.checked_add(len)?;
    if end > data.len() {
        return None;
    }
    *pos = end;
    Some(data[start..end].to_vec())
}

fn bencode_skip_value(data: &[u8], pos: &mut usize) -> Option<()> {
    let &b = data.get(*pos)?;
    match b {
        b'i' => {
            *pos += 1;
            let rel_end = data[*pos..].iter().position(|&x| x == b'e')?;
            *pos += rel_end + 1;
            Some(())
        }
        b'l' | b'd' => {
            *pos += 1;
            while data.get(*pos).copied() != Some(b'e') {
                bencode_skip_value(data, pos)?;
            }
            *pos += 1;
            Some(())
        }
        b'0'..=b'9' => {
            let _ = bencode_read_string(data, pos)?;
            Some(())
        }
        _ => None,
    }
}

/// Extracts BEP 19 `url-list` HTTP/FTP web seed URLs directly from a bencoded `.torrent` payload.
pub fn extract_bep19_url_list_from_torrent(bytes: &[u8]) -> Vec<String> {
    if bytes.first().copied() != Some(b'd') {
        return Vec::new();
    }
    let mut pos = 1;
    let mut seeds = Vec::new();
    while bytes.get(pos).copied() != Some(b'e') {
        let Some(key_bytes) = bencode_read_string(bytes, &mut pos) else {
            break;
        };
        if key_bytes.as_slice() == b"url-list" {
            match bytes.get(pos).copied() {
                Some(b'l') => {
                    pos += 1;
                    while bytes.get(pos).copied() != Some(b'e') {
                        if let Some(item) = bencode_read_string(bytes, &mut pos)
                            && let Ok(s) = String::from_utf8(item)
                        {
                            let trimmed = s.trim().to_owned();
                            if (trimmed.starts_with("http://")
                                || trimmed.starts_with("https://")
                                || trimmed.starts_with("ftp://"))
                                && !seeds.contains(&trimmed)
                            {
                                seeds.push(trimmed);
                            }
                        } else {
                            break;
                        }
                    }
                    pos += 1;
                }
                Some(b'0'..=b'9') => {
                    if let Some(item) = bencode_read_string(bytes, &mut pos)
                        && let Ok(s) = String::from_utf8(item)
                    {
                        let trimmed = s.trim().to_owned();
                        if trimmed.starts_with("http://")
                            || trimmed.starts_with("https://")
                            || trimmed.starts_with("ftp://")
                        {
                            seeds.push(trimmed);
                        }
                    }
                }
                _ => {
                    if bencode_skip_value(bytes, &mut pos).is_none() {
                        break;
                    }
                }
            }
        } else if bencode_skip_value(bytes, &mut pos).is_none() {
            break;
        }
    }
    seeds
}

/// Evaluates whether `ip` matches any rule in `blocklist` (single IP, `CIDR`, or `start-end` IPv4 range).
pub fn is_ip_blocked(ip: std::net::IpAddr, blocklist: &[String]) -> bool {
    let std::net::IpAddr::V4(v4) = ip else {
        return false;
    };
    let target = u32::from(v4);
    for raw in blocklist {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((net_str, prefix_str)) = trimmed.split_once('/')
            && let (Ok(net_ip), Ok(prefix)) = (
                net_str.trim().parse::<std::net::Ipv4Addr>(),
                prefix_str.trim().parse::<u32>(),
            )
            && prefix <= 32
        {
            let mask = if prefix == 0 {
                0
            } else {
                !0_u32 << (32 - prefix)
            };
            if (target & mask) == (u32::from(net_ip) & mask) {
                return true;
            }
        } else if let Some((start_str, end_str)) = trimmed.split_once('-')
            && let (Ok(start_ip), Ok(end_ip)) = (
                start_str.trim().parse::<std::net::Ipv4Addr>(),
                end_str.trim().parse::<std::net::Ipv4Addr>(),
            )
        {
            if target >= u32::from(start_ip) && target <= u32::from(end_ip) {
                return true;
            }
        } else if let Ok(exact) = trimmed.parse::<std::net::Ipv4Addr>()
            && u32::from(exact) == target
        {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone)]
pub struct TorrentSessionConfig {
    pub session_dir: PathBuf,
    pub default_downloads_dir: PathBuf,
    pub enable_dht: bool,
    pub enable_trackers: bool,
    pub enable_lsd: bool,
}

#[derive(Clone)]
struct ActiveTorrentEntry {
    torrent_id: usize,
    handle: ManagedTorrentHandle,
    files: Vec<TorrentFileEntry>,
    completed_recorded: bool,
}

/// Returns `true` when a URI uses the BitTorrent `magnet:` scheme.
pub fn is_magnet_uri(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.to_ascii_lowercase().starts_with("magnet:?")
}

/// Returns `true` when `raw` points to a magnet URI or `.torrent` URL/path.
pub fn is_torrent_source(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    if is_magnet_uri(trimmed) {
        return true;
    }
    if let Ok(parsed) = Url::parse(trimmed)
        && (parsed.protocol_scheme_eq("http") || parsed.protocol_scheme_eq("https"))
    {
        return parsed.path().to_ascii_lowercase().ends_with(".torrent");
    }
    Path::new(trimmed)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("torrent"))
}

trait ProtocolEqExt {
    fn protocol_scheme_eq(&self, scheme: &str) -> bool;
}

impl ProtocolEqExt for Url {
    fn protocol_scheme_eq(&self, scheme: &str) -> bool {
        self.scheme().eq_ignore_ascii_case(scheme)
    }
}

fn infer_magnet_fallback_meta(raw: &str) -> Result<TorrentProbeMetadata, EngineError> {
    let parsed = Magnet::parse(raw.trim())
        .map_err(|err| EngineError::InvalidInput(format!("invalid magnet link: {err}")))?;
    let info_hash = parsed
        .as_id20()
        .map(|id| id.as_string())
        .or_else(|| parsed.as_id32().map(|id| id.as_string()))
        .unwrap_or_else(|| "unknown".to_owned());
    let name = parsed
        .name
        .as_deref()
        .map(sanitize_windows_filename)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("torrent-{info_hash}"));
    Ok(TorrentProbeMetadata {
        name,
        info_hash,
        total_bytes: 0,
        files: Vec::new(),
        suggested_category: Category::Others,
        is_magnet: true,
        web_seeds: extract_web_seeds_from_magnet(raw),
    })
}

fn infer_torrent_category(name: &str, files: &[TorrentFileEntry]) -> Category {
    if let Some(largest) = files
        .iter()
        .filter(|f| f.selected)
        .max_by_key(|f| f.size_bytes)
        .or_else(|| files.iter().max_by_key(|f| f.size_bytes))
    {
        return default_category_for(&largest.path, None);
    }
    default_category_for(name, None)
}

/// Decodes raw `.torrent` file bytes locally without opening network sockets.
pub fn parse_torrent_bytes_metadata(bytes: &[u8]) -> Result<TorrentProbeMetadata, EngineError> {
    let parsed = torrent_from_bytes(bytes)
        .map_err(|err| EngineError::InvalidInput(format!("invalid .torrent metadata: {err}")))?;
    let info_hash = parsed.info_hash.as_string();
    let validated =
        parsed.info.data.validate().map_err(|err| {
            EngineError::InvalidInput(format!("invalid torrent info dict: {err}"))
        })?;

    let mut files = Vec::new();
    let mut total_bytes: u64 = 0;
    for (idx, details) in validated.iter_file_details().enumerate() {
        let path_str = details
            .filename
            .to_pathbuf()
            .to_string_lossy()
            .replace('\\', "/");
        total_bytes = total_bytes.saturating_add(details.len);
        files.push(TorrentFileEntry {
            index: u32::try_from(idx).unwrap_or(u32::MAX),
            path: path_str,
            size_bytes: details.len,
            selected: true,
        });
    }

    let raw_name = validated
        .name()
        .map(|c| c.into_owned())
        .or_else(|| files.first().map(|f| f.path.clone()))
        .unwrap_or_else(|| format!("torrent-{info_hash}"));
    let name = sanitize_windows_filename(&raw_name);
    let suggested_category = infer_torrent_category(&name, &files);

    Ok(TorrentProbeMetadata {
        name: if name.is_empty() {
            format!("torrent-{info_hash}")
        } else {
            name
        },
        info_hash,
        total_bytes,
        files,
        suggested_category,
        is_magnet: false,
        web_seeds: extract_bep19_url_list_from_torrent(bytes),
    })
}

fn decode_torrent_input_bytes(
    source: &str,
    torrent_bytes_base64: Option<&str>,
) -> Result<Option<Bytes>, EngineError> {
    if let Some(b64) = torrent_bytes_base64
        && !b64.trim().is_empty()
    {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|err| EngineError::InvalidInput(format!("invalid torrent base64: {err}")))?;
        return Ok(Some(Bytes::from(raw)));
    }

    let trimmed = source.trim();
    if !trimmed.is_empty()
        && !is_magnet_uri(trimmed)
        && !trimmed.to_ascii_lowercase().starts_with("http://")
        && !trimmed.to_ascii_lowercase().starts_with("https://")
    {
        let path = Path::new(trimmed);
        if path.exists() {
            let raw = std::fs::read(path).map_err(|err| EngineError::Io(err.to_string()))?;
            return Ok(Some(Bytes::from(raw)));
        }
        return Err(EngineError::NotFound(format!(
            "torrent file '{}' does not exist",
            path.display()
        )));
    }

    Ok(None)
}

fn kbps_to_bps(kbps: Option<u64>) -> Option<NonZeroU32> {
    let val = kbps?;
    if val == 0 {
        return None;
    }
    let bps = val.saturating_mul(1024).min(u64::from(u32::MAX)) as u32;
    NonZeroU32::new(bps)
}

/// Manages DropDock's embedded `librqbit` session and active torrent transfers.
pub struct TorrentCoordinator {
    config: Mutex<TorrentSessionConfig>,
    session: OnceCell<Arc<Session>>,
    active: AsyncMutex<HashMap<String, ActiveTorrentEntry>>,
    latest_stats: Mutex<HashMap<String, TorrentLiveStats>>,
}

impl TorrentCoordinator {
    pub fn new(config: TorrentSessionConfig) -> Self {
        Self {
            config: Mutex::new(config),
            session: OnceCell::new(),
            active: AsyncMutex::new(HashMap::new()),
            latest_stats: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_network_features_for_tests(
        &self,
        enable_dht: bool,
        enable_trackers: bool,
        enable_lsd: bool,
    ) {
        if let Ok(mut cfg) = self.config.lock() {
            cfg.enable_dht = enable_dht;
            cfg.enable_trackers = enable_trackers;
            cfg.enable_lsd = enable_lsd;
        }
    }

    async fn get_or_init_session(
        &self,
        settings: &AppSettings,
    ) -> Result<Arc<Session>, EngineError> {
        let cfg = self
            .config
            .lock()
            .map_err(|_| EngineError::Io("torrent config lock poisoned".to_owned()))?
            .clone();
        let down_bps = kbps_to_bps(settings.speed_limit_kbps);
        let up_bps = kbps_to_bps(settings.torrent_upload_limit_kbps);

        let session = self
            .session
            .get_or_try_init(|| async move {
                std::fs::create_dir_all(&cfg.session_dir)
                    .map_err(|err| EngineError::Io(err.to_string()))?;
                std::fs::create_dir_all(&cfg.default_downloads_dir)
                    .map_err(|err| EngineError::Io(err.to_string()))?;

                let opts = SessionOptions {
                    dht: if cfg.enable_dht {
                        Some(DhtSessionConfig {
                            persistence: None,
                            ..Default::default()
                        })
                    } else {
                        None
                    },
                    disable_trackers: !cfg.enable_trackers,
                    disable_local_service_discovery: !cfg.enable_lsd,
                    listen: Some(ListenerOptions {
                        mode: ListenerMode::TcpOnly,
                        ..Default::default()
                    }),
                    fastresume: true,
                    persistence: Some(SessionPersistenceConfig::Json {
                        folder: Some(cfg.session_dir.clone()),
                    }),
                    ratelimits: LimitsConfig {
                        download_bps: down_bps,
                        upload_bps: up_bps,
                    },
                    concurrent_init_limit: Some(usize::from(
                        settings.simultaneous_downloads.max(1),
                    )),
                    client_name_and_version: Some("DropDock 1.0".to_owned()),
                    ..Default::default()
                };

                Session::new_with_opts(cfg.default_downloads_dir, opts)
                    .await
                    .map_err(|err| {
                        EngineError::Io(format!("failed starting torrent session: {err}"))
                    })
            })
            .await?;

        session.ratelimits.set_download_bps(down_bps);
        session.ratelimits.set_upload_bps(up_bps);
        Ok(session.clone())
    }

    pub fn apply_live_settings(&self, settings: &AppSettings) {
        if let Some(session) = self.session.get() {
            session
                .ratelimits
                .set_download_bps(kbps_to_bps(settings.speed_limit_kbps));
            session
                .ratelimits
                .set_upload_bps(kbps_to_bps(settings.torrent_upload_limit_kbps));
        }
    }

    pub async fn probe_torrent(
        &self,
        input: &ProbeTorrentInput,
        settings: &AppSettings,
    ) -> Result<TorrentProbeMetadata, EngineError> {
        if let Some(bytes) =
            decode_torrent_input_bytes(&input.source, input.torrent_bytes_base64.as_deref())?
        {
            return parse_torrent_bytes_metadata(&bytes);
        }

        let trimmed = input.source.trim();
        if trimmed.is_empty() {
            return Err(EngineError::InvalidInput(
                "torrent source cannot be empty".to_owned(),
            ));
        }

        let is_magnet = is_magnet_uri(trimmed);
        if is_magnet {
            let fallback = infer_magnet_fallback_meta(trimmed)?;
            let session = self.get_or_init_session(settings).await?;
            let probe_fut = session.add_torrent(
                AddTorrent::from_url(trimmed),
                Some(AddTorrentOptions {
                    list_only: true,
                    ..Default::default()
                }),
            );
            match tokio::time::timeout(Duration::from_secs(8), probe_fut).await {
                Ok(Ok(AddTorrentResponse::ListOnly(resp))) => {
                    let info_hash = resp.info_hash.as_string();
                    let mut files = Vec::new();
                    let mut total_bytes: u64 = 0;
                    for (idx, d) in resp.info.iter_file_details().enumerate() {
                        total_bytes = total_bytes.saturating_add(d.len);
                        files.push(TorrentFileEntry {
                            index: u32::try_from(idx).unwrap_or(u32::MAX),
                            path: d.filename.to_pathbuf().to_string_lossy().replace('\\', "/"),
                            size_bytes: d.len,
                            selected: true,
                        });
                    }
                    let raw_name = resp
                        .info
                        .name()
                        .map(|n| n.into_owned())
                        .unwrap_or_else(|| fallback.name.clone());
                    let name = sanitize_windows_filename(&raw_name);
                    let suggested_category = infer_torrent_category(&name, &files);
                    Ok(TorrentProbeMetadata {
                        name: if name.is_empty() { fallback.name } else { name },
                        info_hash,
                        total_bytes,
                        files,
                        suggested_category,
                        is_magnet: true,
                        web_seeds: fallback.web_seeds,
                    })
                }
                _ => Ok(fallback),
            }
        } else if trimmed.to_ascii_lowercase().starts_with("http://")
            || trimmed.to_ascii_lowercase().starts_with("https://")
        {
            let client = crate::probe::build_http_client(settings)?;
            let resp =
                client.get(trimmed).send().await.map_err(|err| {
                    EngineError::Io(format!("failed fetching .torrent URL: {err}"))
                })?;
            if !resp.status().is_success() {
                return Err(EngineError::Io(format!(
                    ".torrent URL returned HTTP {}",
                    resp.status()
                )));
            }
            let bytes = resp
                .bytes()
                .await
                .map_err(|err| EngineError::Io(err.to_string()))?;
            parse_torrent_bytes_metadata(&bytes)
        } else {
            Err(EngineError::InvalidInput(
                "unsupported torrent source".to_owned(),
            ))
        }
    }

    pub async fn start_torrent(
        &self,
        db: &DbHandle,
        settings: &AppSettings,
        input: EnqueueTorrentInput,
    ) -> Result<DownloadItem, EngineError> {
        let save_dir_trimmed = input.save_dir.trim();
        if save_dir_trimmed.is_empty() {
            return Err(EngineError::InvalidInput(
                "save directory cannot be empty".to_owned(),
            ));
        }

        let decoded_bytes =
            decode_torrent_input_bytes(&input.source, input.torrent_bytes_base64.as_deref())?;

        let probe = if let Some(ref bytes) = decoded_bytes {
            parse_torrent_bytes_metadata(bytes)?
        } else if is_magnet_uri(&input.source) {
            infer_magnet_fallback_meta(&input.source)?
        } else {
            self.probe_torrent(
                &ProbeTorrentInput {
                    source: input.source.clone(),
                    torrent_bytes_base64: None,
                },
                settings,
            )
            .await?
        };

        let mut files = probe.files.clone();
        if let Some(ref selected) = input.selected_file_indices
            && !files.is_empty()
        {
            let selected_set: HashSet<u32> = selected.iter().copied().collect();
            for entry in &mut files {
                entry.selected = selected_set.contains(&entry.index);
            }
        }

        let selected_total_bytes: Option<u64> = if files.is_empty() {
            (probe.total_bytes > 0).then_some(probe.total_bytes)
        } else {
            Some(
                files
                    .iter()
                    .filter(|f| f.selected)
                    .map(|f| f.size_bytes)
                    .sum(),
            )
        };

        let category = infer_torrent_category(&probe.name, &files);
        let save_path = PathBuf::from(save_dir_trimmed)
            .join(&probe.name)
            .to_string_lossy()
            .into_owned();

        let id = Uuid::new_v4().to_string();
        let now = Utc::now().timestamp_millis();

        // Persist raw .torrent bytes beside session dir so Pause/Resume works even after app restart
        let persisted_source = if let Some(ref bytes) = decoded_bytes {
            let cfg = self
                .config
                .lock()
                .map_err(|_| EngineError::Io("config lock poisoned".to_owned()))?
                .clone();
            let metainfo_dir = cfg.session_dir.join("metainfo");
            std::fs::create_dir_all(&metainfo_dir)
                .map_err(|err| EngineError::Io(err.to_string()))?;
            let meta_path = metainfo_dir.join(format!("{id}.torrent"));
            std::fs::write(&meta_path, bytes).map_err(|err| EngineError::Io(err.to_string()))?;
            meta_path.to_string_lossy().into_owned()
        } else {
            merge_trackers_into_magnet(
                input.source.trim(),
                &settings.torrent_custom_trackers,
                settings.torrent_use_public_trackers,
            )
        };

        let initial_status = if input.start_paused {
            DownloadStatus::Paused
        } else {
            DownloadStatus::Queued
        };

        let files_json = serde_json::to_string(&files).ok();
        let item = DownloadItem {
            id: id.clone(),
            library_id: input.library_id,
            url: persisted_source.clone(),
            final_url: None,
            filename: probe.name.clone(),
            save_path,
            temp_path: None,
            category,
            status: initial_status,
            total_bytes: selected_total_bytes,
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
            priority: input.priority.unwrap_or(0),
            max_connections: settings.connections_per_download,
            scheduled_for: None,
            completed_at: None,
            created_at: now,
            updated_at: now,
            source_kind: TransferSourceKind::Torrent,
            torrent_info_hash: Some(probe.info_hash.clone()),
            torrent_files_json: files_json,
            mirror_urls: Vec::new(),
            proxy_override: None,
            browser_mode: false,
        };

        let stored = db.upsert_download(item.clone())?;
        if !input.start_paused {
            self.activate_torrent_handle(db, settings, &stored, decoded_bytes, input.initial_peers)
                .await?;
        }
        Ok(db.get_download(&stored.id)?.unwrap_or(stored))
    }

    pub async fn activate_torrent_handle(
        &self,
        db: &DbHandle,
        settings: &AppSettings,
        item: &DownloadItem,
        raw_bytes: Option<Bytes>,
        initial_peers: Option<Vec<String>>,
    ) -> Result<(), EngineError> {
        // Re-check if already tracked and just paused
        let existing_handle = {
            let guard = self.active.lock().await;
            guard.get(&item.id).map(|e| e.handle.clone())
        };
        let session = self.get_or_init_session(settings).await?;

        if let Some(handle) = existing_handle {
            let state = handle.stats().state;
            if matches!(state, TorrentStatsState::Paused) {
                session
                    .unpause(&handle)
                    .await
                    .map_err(|err| EngineError::Io(format!("failed resuming torrent: {err}")))?;
            }
            let _ = db.update_download_status(&item.id, DownloadStatus::Downloading, None);
            return Ok(());
        }

        let files: Vec<TorrentFileEntry> = item
            .torrent_files_json
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok())
            .unwrap_or_default();

        let only_files: Option<Vec<usize>> = if files.is_empty() {
            None
        } else {
            let selected: Vec<usize> = files
                .iter()
                .filter(|f| f.selected)
                .map(|f| f.index as usize)
                .collect();
            if selected.is_empty() {
                None
            } else {
                Some(selected)
            }
        };

        let output_dir = if files.len() == 1 {
            Path::new(&item.save_path)
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.to_string_lossy().into_owned())
        } else {
            Some(item.save_path.clone())
        };

        let parsed_peers: Option<Vec<SocketAddr>> = initial_peers.map(|list| {
            list.into_iter()
                .filter_map(|p| p.trim().parse::<SocketAddr>().ok())
                .collect()
        });

        let add_torrent = if let Some(bytes) = raw_bytes {
            AddTorrent::from_bytes(bytes)
        } else if !is_magnet_uri(&item.url)
            && !item.url.to_ascii_lowercase().starts_with("http://")
            && !item.url.to_ascii_lowercase().starts_with("https://")
            && Path::new(&item.url).exists()
        {
            let disk_bytes =
                std::fs::read(&item.url).map_err(|err| EngineError::Io(err.to_string()))?;
            AddTorrent::from_bytes(Bytes::from(disk_bytes))
        } else {
            AddTorrent::from_url(item.url.clone())
        };

        let resp = session
            .add_torrent(
                add_torrent,
                Some(AddTorrentOptions {
                    paused: false,
                    only_files,
                    overwrite: true,
                    output_folder: output_dir,
                    initial_peers: parsed_peers,
                    ..Default::default()
                }),
            )
            .await
            .map_err(|err| EngineError::Io(format!("failed starting torrent: {err}")))?;

        let (torrent_id, handle) = match resp {
            AddTorrentResponse::Added(id, h) | AddTorrentResponse::AlreadyManaged(id, h) => (id, h),
            AddTorrentResponse::ListOnly(_) => {
                return Err(EngineError::Io("unexpected list-only response".to_owned()));
            }
        };

        // Wait briefly for metadata if it wasn't populated (e.g. magnet link)
        let mut resolved_files = files;
        if resolved_files.is_empty()
            && let Some(meta_files) = handle
                .with_metadata(|m| {
                    m.info
                        .iter_file_details()
                        .enumerate()
                        .map(|(idx, d)| TorrentFileEntry {
                            index: u32::try_from(idx).unwrap_or(u32::MAX),
                            path: d.filename.to_pathbuf().to_string_lossy().replace('\\', "/"),
                            size_bytes: d.len,
                            selected: true,
                        })
                        .collect::<Vec<_>>()
                })
                .ok()
        {
            resolved_files = meta_files;
        }

        let _ = db.update_download_status(&item.id, DownloadStatus::Downloading, None);
        if !resolved_files.is_empty()
            && let Ok(mut updated) = db
                .get_download(&item.id)
                .map(|o| o.unwrap_or_else(|| item.clone()))
        {
            updated.status = DownloadStatus::Downloading;
            updated.torrent_files_json = serde_json::to_string(&resolved_files).ok();
            let _ = db.upsert_download(updated);
        }

        let mut guard = self.active.lock().await;
        guard.insert(
            item.id.clone(),
            ActiveTorrentEntry {
                torrent_id,
                handle,
                files: resolved_files,
                completed_recorded: item.status == DownloadStatus::Completed,
            },
        );
        Ok(())
    }

    pub async fn is_active(&self, id: &str) -> bool {
        self.active.lock().await.contains_key(id)
    }

    pub async fn pause_torrent(&self, db: &DbHandle, id: &str) -> Result<bool, EngineError> {
        let entry = {
            let guard = self.active.lock().await;
            guard.get(id).cloned()
        };
        let Some(entry) = entry else {
            return Ok(false);
        };
        if let Some(session) = self.session.get() {
            if matches!(
                entry.handle.stats().state,
                TorrentStatsState::Initializing { .. }
            ) {
                let _ = tokio::time::timeout(
                    Duration::from_secs(2),
                    entry.handle.wait_until_initialized(),
                )
                .await;
            }
            if let Err(err) = session.pause(&entry.handle).await {
                warn!(error = %err, id = %id, "session.pause returned notice");
            }
        }
        let _ = db.update_download_status(id, DownloadStatus::Paused, None);
        Ok(true)
    }

    pub async fn update_selected_files(
        &self,
        db: &DbHandle,
        id: &str,
        selected_indices: Vec<u32>,
    ) -> Result<Vec<TorrentFileEntry>, EngineError> {
        let selected_set: HashSet<u32> = selected_indices.iter().copied().collect();
        let Some(mut item) = db.get_download(id)? else {
            return Err(EngineError::NotFound(format!("download '{id}' not found")));
        };
        if item.source_kind != TransferSourceKind::Torrent {
            return Err(EngineError::Conflict(
                "file selection is only supported for torrent downloads".to_owned(),
            ));
        }

        let mut files: Vec<TorrentFileEntry> = item
            .torrent_files_json
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok())
            .unwrap_or_default();
        for entry in &mut files {
            entry.selected = selected_set.contains(&entry.index);
        }

        let new_total: u64 = files
            .iter()
            .filter(|f| f.selected)
            .map(|f| f.size_bytes)
            .sum();
        item.total_bytes = if files.is_empty() {
            item.total_bytes
        } else {
            Some(new_total)
        };
        item.torrent_files_json = serde_json::to_string(&files).ok();
        item.updated_at = Utc::now().timestamp_millis();
        db.upsert_download(item)?;

        let handle_opt = {
            let mut guard = self.active.lock().await;
            guard.get_mut(id).map(|entry| {
                entry.files = files.clone();
                entry.handle.clone()
            })
        };

        if let Some(handle) = handle_opt
            && let Some(session) = self.session.get()
        {
            let only: HashSet<usize> = selected_set.into_iter().map(|i| i as usize).collect();
            session
                .update_only_files(&handle, &only)
                .await
                .map_err(|err| EngineError::Io(format!("failed updating torrent files: {err}")))?;
        }

        Ok(files)
    }

    pub async fn remove_torrent(&self, id: &str, delete_files: bool) {
        let entry = {
            let mut guard = self.active.lock().await;
            guard.remove(id)
        };
        if let Ok(mut stats_guard) = self.latest_stats.lock() {
            stats_guard.remove(id);
        }
        if let Some(entry) = entry
            && let Some(session) = self.session.get()
        {
            let _ = session
                .delete(TorrentIdOrHash::Id(entry.torrent_id), delete_files)
                .await;
        }
    }

    pub fn snapshot_stats(&self) -> HashMap<String, TorrentLiveStats> {
        self.latest_stats
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Synchronizes all active/seeding torrent handles with SQLite and returns newly completed download IDs.
    pub async fn poll_torrents(
        &self,
        db: &DbHandle,
        settings: &AppSettings,
    ) -> (bool, Vec<String>) {
        let entries: Vec<(String, ActiveTorrentEntry)> = {
            let guard = self.active.lock().await;
            guard.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        if entries.is_empty() {
            return (false, Vec::new());
        }

        let mut changed = false;
        let mut newly_completed = Vec::new();
        let mut next_live_stats = HashMap::new();

        for (id, mut entry) in entries {
            let stats = entry.handle.stats();
            let (down_bps, up_bps, peers_connected, seeders) = match &stats.live {
                Some(live) => (
                    live.download_speed.as_bytes(),
                    live.upload_speed.as_bytes(),
                    live.snapshot.peer_stats.live,
                    live.snapshot.peer_stats.live_seeders,
                ),
                None => (0, 0, 0, 0),
            };

            let is_live = matches!(stats.state, TorrentStatsState::Live);
            let is_seeding = stats.finished && is_live;

            let info_hash = entry.handle.info_hash().as_string();

            // Refresh files if discovered lazily via magnet metadata
            if entry.files.is_empty()
                && let Ok(meta_files) = entry.handle.with_metadata(|m| {
                    m.info
                        .iter_file_details()
                        .enumerate()
                        .map(|(idx, d)| TorrentFileEntry {
                            index: u32::try_from(idx).unwrap_or(u32::MAX),
                            path: d.filename.to_pathbuf().to_string_lossy().replace('\\', "/"),
                            size_bytes: d.len,
                            selected: true,
                        })
                        .collect::<Vec<_>>()
                })
                && !meta_files.is_empty()
            {
                entry.files = meta_files;
                changed = true;
            }

            next_live_stats.insert(
                id.clone(),
                TorrentLiveStats {
                    info_hash: info_hash.clone(),
                    peers_connected,
                    seeders,
                    upload_speed_bytes_per_sec: up_bps,
                    uploaded_bytes: stats.uploaded_bytes,
                    seeding: is_seeding,
                    files: entry.files.clone(),
                },
            );

            if let Ok(Some(mut item)) = db.get_download(&id) {
                if let Some(err_text) = stats.error.clone()
                    && item.status != DownloadStatus::Failed
                {
                    item.status = DownloadStatus::Failed;
                    item.speed_bytes_per_sec = 0;
                    item.error_message = Some(err_text);
                    item.updated_at = Utc::now().timestamp_millis();
                    let _ = db.upsert_download(item);
                    changed = true;
                    continue;
                }

                let total_bytes = if stats.total_bytes > 0 {
                    Some(stats.total_bytes)
                } else {
                    item.total_bytes
                };

                if is_seeding
                    && stats.progress_bytes > 0
                    && let Some(ratio_pct) = settings.torrent_seed_ratio_limit_percent
                    && stats.uploaded_bytes.saturating_mul(100)
                        >= stats.progress_bytes.saturating_mul(u64::from(ratio_pct))
                {
                    if let Some(session) = self.session.get() {
                        let _ = session.pause(&entry.handle).await;
                    }
                    changed = true;
                }

                if stats.finished && !entry.completed_recorded {
                    let completed_at = Utc::now().timestamp_millis();
                    item.status = DownloadStatus::Completed;
                    item.downloaded_bytes = stats.progress_bytes;
                    item.total_bytes = total_bytes;
                    item.speed_bytes_per_sec = 0;
                    item.integrity_status = IntegrityStatus::Completed;
                    item.completed_at = Some(completed_at);
                    item.updated_at = completed_at;
                    item.torrent_info_hash = Some(info_hash);
                    if !entry.files.is_empty() {
                        item.torrent_files_json = serde_json::to_string(&entry.files).ok();
                    }
                    let _ = db.upsert_download(item.clone());
                    let _ = db.record_history(DownloadHistoryItem {
                        id: Uuid::new_v4().to_string(),
                        download_id: Some(item.id.clone()),
                        library_id: item.library_id.clone(),
                        filename: item.filename.clone(),
                        url: item.url.clone(),
                        save_path: item.save_path.clone(),
                        category: item.category,
                        total_bytes: total_bytes.or(Some(stats.progress_bytes)),
                        status: DownloadStatus::Completed,
                        integrity_status: IntegrityStatus::Completed,
                        completed_at,
                    });

                    // Stop seeding automatically after completion unless user opted into seeding
                    if !settings.torrent_seed_after_complete
                        && let Some(session) = self.session.get()
                    {
                        match session.pause(&entry.handle).await {
                            Ok(()) => {
                                if let Some(stat_entry) = next_live_stats.get_mut(&id) {
                                    stat_entry.seeding = false;
                                    stat_entry.upload_speed_bytes_per_sec = 0;
                                }
                            }
                            Err(err) => {
                                warn!(error = %err, "Failed auto-pausing completed torrent seeding");
                            }
                        }
                    } else if settings.torrent_seed_after_complete {
                        info!(id = %item.id, "Keeping completed torrent live for seeding");
                    }

                    entry.completed_recorded = true;
                    let mut guard = self.active.lock().await;
                    if let Some(slot) = guard.get_mut(&id) {
                        slot.completed_recorded = true;
                        slot.files = entry.files.clone();
                    }
                    newly_completed.push(id.clone());
                    changed = true;
                } else if !stats.finished && item.status == DownloadStatus::Downloading {
                    let progress_changed = item.downloaded_bytes != stats.progress_bytes
                        || item.speed_bytes_per_sec != down_bps
                        || item.total_bytes != total_bytes;
                    if progress_changed {
                        item.downloaded_bytes = stats.progress_bytes;
                        item.total_bytes = total_bytes;
                        item.speed_bytes_per_sec = down_bps;
                        item.updated_at = Utc::now().timestamp_millis();
                        if !entry.files.is_empty() {
                            item.torrent_files_json = serde_json::to_string(&entry.files).ok();
                        }
                        let _ = db.upsert_download(item);
                        changed = true;
                    }
                }
            }
        }

        if let Ok(mut guard) = self.latest_stats.lock() {
            *guard = next_live_stats;
        }
        (changed, newly_completed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::DbConfig;
    use librqbit::create_torrent;
    use librqbit::spawn_utils::BlockingSpawner;
    use sha2::{Digest, Sha256};
    use tempfile::TempDir;

    #[test]
    fn recognizes_magnet_and_torrent_sources() {
        assert!(is_magnet_uri(
            "magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862&dn=ubuntu"
        ));
        assert!(is_torrent_source(
            "https://releases.ubuntu.com/24.04/ubuntu.torrent?v=1"
        ));
        assert!(is_torrent_source(r"C:\Users\Downloads\fedora.torrent"));
        assert!(!is_torrent_source(
            "https://releases.ubuntu.com/24.04/ubuntu.iso"
        ));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn local_p2p_swarm_downloads_selected_file_and_stops_seeding() {
        let tmp = TempDir::new().expect("tempdir");
        let seed_dir = tmp.path().join("seed_root").join("bundle");
        std::fs::create_dir_all(&seed_dir).expect("seed dir");

        let payload_a = vec![0xA5u8; 256 * 1024];
        let payload_b = vec![0x5Au8; 128 * 1024];
        std::fs::write(seed_dir.join("alpha.bin"), &payload_a).expect("write alpha");
        std::fs::write(seed_dir.join("beta.bin"), &payload_b).expect("write beta");

        let created = create_torrent(&seed_dir, Default::default(), &BlockingSpawner::new(1))
            .await
            .expect("create torrent");
        let torrent_bytes = created.as_bytes().expect("torrent bytes");
        let parsed = parse_torrent_bytes_metadata(&torrent_bytes).expect("parse bytes");
        assert_eq!(parsed.files.len(), 2);
        assert_eq!(parsed.total_bytes, 384 * 1024);

        let seeder_session = Session::new_with_opts(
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
        .expect("seeder session");

        let _seed_handle = seeder_session
            .add_torrent(
                AddTorrent::from_bytes(torrent_bytes.clone()),
                Some(AddTorrentOptions {
                    overwrite: true,
                    ..Default::default()
                }),
            )
            .await
            .expect("add to seeder");

        let listen_port = seeder_session
            .listen_addr()
            .expect("seeder listen addr")
            .port();
        let peer_addr = format!("127.0.0.1:{listen_port}");

        let cfg = DbConfig {
            db_path: tmp.path().join("dropdock.db"),
            default_downloads_dir: tmp.path().join("Downloads"),
            default_cache_dir: tmp.path().join("Cache"),
        };
        let (db, _) = DbHandle::open(cfg.clone()).expect("open db");
        let settings = db.get_settings().expect("settings");
        assert!(!settings.torrent_seed_after_complete);

        let coord = TorrentCoordinator::new(TorrentSessionConfig {
            session_dir: tmp.path().join("Cache").join("torrent_session"),
            default_downloads_dir: tmp.path().join("Downloads"),
            enable_dht: false,
            enable_trackers: false,
            enable_lsd: false,
        });

        let alpha_idx = parsed
            .files
            .iter()
            .find(|f| f.path.ends_with("alpha.bin"))
            .expect("alpha index")
            .index;

        let b64 = base64::engine::general_purpose::STANDARD.encode(&torrent_bytes);
        let item = coord
            .start_torrent(
                &db,
                &settings,
                EnqueueTorrentInput {
                    library_id: "default".to_owned(),
                    source: "bundle.torrent".to_owned(),
                    torrent_bytes_base64: Some(b64),
                    save_dir: tmp.path().join("Downloads").to_string_lossy().into_owned(),
                    selected_file_indices: Some(vec![alpha_idx]),
                    initial_peers: Some(vec![peer_addr]),
                    priority: None,
                    start_paused: false,
                    sequential: None,
                },
            )
            .await
            .expect("start torrent");

        let mut finished = false;
        for _ in 0..80 {
            let (_, completed_ids) = coord.poll_torrents(&db, &settings).await;
            if completed_ids.contains(&item.id) {
                finished = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(finished, "local P2P torrent must complete cleanly");

        let final_row = db
            .get_download(&item.id)
            .expect("db get")
            .expect("row exists");
        assert_eq!(final_row.status, DownloadStatus::Completed);
        assert_eq!(final_row.source_kind, TransferSourceKind::Torrent);

        // Verify downloaded file SHA-256 matches alpha.bin cleanly
        let downloaded_alpha = std::fs::read(
            tmp.path()
                .join("Downloads")
                .join("bundle")
                .join("alpha.bin"),
        )
        .expect("read alpha");
        assert_eq!(
            Sha256::digest(&downloaded_alpha),
            Sha256::digest(&payload_a)
        );

        // Ensure seeding was auto-stopped per default policy
        let live_after = coord.snapshot_stats();
        let entry_stats = live_after.get(&item.id).expect("stats recorded");
        assert!(
            !entry_stats.seeding,
            "completed torrent must stop seeding automatically by default"
        );

        db.shutdown().expect("shutdown");
    }

    #[test]
    fn merges_custom_and_public_trackers_and_matches_ip_blocklist() {
        let merged = merge_trackers_into_magnet(
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
            &["udp://custom.tracker:8080/announce".to_owned()],
            true,
        );
        assert!(merged.contains("custom.tracker"));
        assert!(merged.contains("opentrackr.org"));

        let rules = vec![
            "10.0.0.0/8".to_owned(),
            "192.168.1.50".to_owned(),
            "203.0.113.10-203.0.113.20".to_owned(),
        ];
        assert!(is_ip_blocked("10.42.1.5".parse().unwrap(), &rules));
        assert!(is_ip_blocked("192.168.1.50".parse().unwrap(), &rules));
        assert!(is_ip_blocked("203.0.113.15".parse().unwrap(), &rules));
        assert!(!is_ip_blocked("8.8.8.8".parse().unwrap(), &rules));
    }

    #[test]
    fn extracts_and_merges_bep19_web_seeds() {
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&ws=https%3A%2F%2Fmirror1.example.com%2Fiso";
        let found = extract_web_seeds_from_magnet(magnet);
        assert_eq!(found, vec!["https://mirror1.example.com/iso"]);

        let merged = merge_web_seeds_into_magnet(
            magnet,
            &[
                "https://mirror1.example.com/iso".to_owned(),
                "https://mirror2.example.org/iso".to_owned(),
            ],
        );
        let merged_seeds = extract_web_seeds_from_magnet(&merged);
        assert_eq!(
            merged_seeds,
            vec![
                "https://mirror1.example.com/iso",
                "https://mirror2.example.org/iso"
            ]
        );

        let bencode = b"d8:announce17:http://t/announce8:url-listl22:https://a.example/file22:https://b.example/fileee";
        assert_eq!(
            extract_bep19_url_list_from_torrent(bencode),
            vec!["https://a.example/file", "https://b.example/file"]
        );
        let single_bencode = b"d8:url-list22:https://s.example/filee";
        assert_eq!(
            extract_bep19_url_list_from_torrent(single_bencode),
            vec!["https://s.example/file"]
        );
    }
}
