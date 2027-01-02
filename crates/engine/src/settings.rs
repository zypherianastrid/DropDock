use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;

use crate::debrid::DebridProvider;
use crate::error::EngineError;

/// Default start behavior when adding a new download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum DefaultDownloadBehavior {
    StartImmediately,
    AddPaused,
    AskEachTime,
}

/// Application color theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

/// Network proxy configuration mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    System,
    Http,
    Socks5,
    Direct,
}

/// Optional proxy configuration override used per download or per site rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProxyOverride {
    pub mode: ProxyMode,
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_proxy_port")]
    pub port: u16,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
}

fn default_proxy_port() -> u16 {
    8080
}

impl ProxyOverride {
    pub fn validate(&self) -> Result<(), EngineError> {
        if matches!(self.mode, ProxyMode::Http | ProxyMode::Socks5) {
            let host = self.host.trim();
            if host.is_empty() || host.chars().any(char::is_whitespace) {
                return Err(EngineError::InvalidInput(
                    "proxy host is required and cannot contain whitespace for manual proxy mode"
                        .to_owned(),
                ));
            }
            if self.port == 0 {
                return Err(EngineError::InvalidInput(
                    "proxy port must be between 1 and 65535".to_owned(),
                ));
            }
        }
        Ok(())
    }
}

/// Domain-scoped network configuration override applied automatically to matching URLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SiteNetworkRule {
    pub id: String,
    pub domain_pattern: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub max_connections: Option<u8>,
    #[serde(default)]
    pub speed_limit_kbps: Option<u64>,
    #[serde(default)]
    pub browser_mode: Option<bool>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub referrer: Option<String>,
    #[serde(default)]
    pub cookie_header: Option<String>,
    #[serde(default)]
    pub proxy_override: Option<ProxyOverride>,
}

fn default_true() -> bool {
    true
}

/// Matches a URL's host against enabled `SiteNetworkRule` entries (exact or `*.domain` wildcard).
pub fn match_site_rule<'a>(raw_url: &str, rules: &'a [SiteNetworkRule]) -> Option<&'a SiteNetworkRule> {
    let parsed = url::Url::parse(raw_url.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    rules.iter().find(|rule| {
        if !rule.enabled {
            return false;
        }
        let pat = rule.domain_pattern.trim().to_ascii_lowercase();
        if pat.is_empty() {
            return false;
        }
        if let Some(suffix) = pat.strip_prefix("*.") {
            host == suffix || host.ends_with(&format!(".{suffix}"))
        } else {
            host == pat || host.ends_with(&format!(".{pat}"))
        }
    })
}

/// Post-queue power action executed once all queued transfers finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum QueueCompletionAction {
    DoNothing,
    Sleep,
    Hibernate,
    ShutDown,
    CloseApp,
}

/// Persistent RSS/Atom torrent feed subscription with regex and size filters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TorrentRssFeed {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub auto_download: bool,
    #[serde(default)]
    pub include_regex: Option<String>,
    #[serde(default)]
    pub exclude_regex: Option<String>,
    #[serde(default)]
    pub min_size_bytes: Option<u64>,
    #[serde(default)]
    pub max_size_bytes: Option<u64>,
    #[serde(default)]
    pub last_checked_at: Option<i64>,
    #[serde(default)]
    pub seen_guids: Vec<String>,
}

/// Days of the week for scheduled off-peak queue execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// Full persisted DropDock configuration covering all Settings tabs (Section 7.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    // Active workspace selection
    pub active_library_id: String,

    // General
    pub start_at_login: bool,
    pub run_in_background: bool,
    pub automatic_updates: bool,
    pub clipboard_monitoring: bool,
    pub default_download_behavior: DefaultDownloadBehavior,
    pub ask_where_to_save: bool,
    pub desktop_notifications: bool,
    pub play_sound_on_complete: bool,
    pub theme: ThemeMode,
    pub language: String,
    pub show_speed_in_tray: bool,

    // Speed & Connection
    pub speed_limit_kbps: Option<u64>,
    pub adaptive_throttling: bool,
    pub adaptive_throttle_percent: u8,
    pub connections_per_download: u8,
    pub simultaneous_downloads: u8,
    pub total_connections: u16,
    pub auto_retry_failed_segments: bool,
    pub proxy_mode: ProxyMode,
    pub proxy_host: String,
    pub proxy_port: u16,
    pub proxy_username: Option<String>,
    pub proxy_password: Option<String>,
    pub browser_mode: bool,
    pub site_network_rules: Vec<SiteNetworkRule>,

    // Schedule
    pub schedule_window_enabled: bool,
    pub schedule_start_time: String,
    pub schedule_stop_time: String,
    pub schedule_active_days: Vec<Weekday>,
    pub on_queue_completion: QueueCompletionAction,
    pub pause_on_battery_power: bool,

    // Advanced
    pub intercept_browser_downloads: bool,
    pub minimum_intercept_size_kb: u64,
    pub auto_verify_sha256: bool,
    pub temp_cache_path: String,
    pub torrent_seed_after_complete: bool,
    pub torrent_upload_limit_kbps: Option<u64>,
    pub auto_extract_archives: bool,
    pub auto_scan_defender: bool,

    // Advanced Torrent, RSS, Trackers, Blocklist, Metered & Debrid
    pub torrent_rss_feeds: Vec<TorrentRssFeed>,
    pub torrent_sequential_default: bool,
    pub torrent_custom_trackers: Vec<String>,
    pub torrent_use_public_trackers: bool,
    pub torrent_ip_blocklist: Vec<String>,
    pub torrent_seed_ratio_limit_percent: Option<u32>,
    pub torrent_pause_on_metered: bool,
    pub debrid_provider: DebridProvider,
    pub debrid_api_key: Option<String>,

    // AI Agents & CLI (MCP)
    #[serde(default)]
    pub mcp_enabled: bool,

    // Rendering stability fallback
    #[serde(default)]
    pub software_rendering: bool,

    // AI Models (Hugging Face) & Media Enhancements
    #[serde(default)]
    pub huggingface_token: Option<String>,
    #[serde(default = "default_hf_mirror")]
    pub huggingface_mirror: String,
    #[serde(default)]
    pub media_sponsorblock_enabled: bool,
    #[serde(default = "default_true")]
    pub media_embed_chapters: bool,

    // Webhooks & Virtualized UI
    #[serde(default)]
    pub webhook_enabled: bool,
    #[serde(default)]
    pub webhook_url: String,
    #[serde(default)]
    pub webhook_secret: Option<String>,
    #[serde(default)]
    pub virtualized_downloads_list: bool,
}

fn default_hf_mirror() -> String {
    "https://huggingface.co".to_owned()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_library_id: "default".to_owned(),
            start_at_login: false,
            run_in_background: true,
            automatic_updates: true,
            clipboard_monitoring: true,
            default_download_behavior: DefaultDownloadBehavior::AskEachTime,
            ask_where_to_save: false,
            desktop_notifications: true,
            play_sound_on_complete: true,
            theme: ThemeMode::System,
            language: "en-US".to_owned(),
            show_speed_in_tray: true,
            speed_limit_kbps: None,
            adaptive_throttling: false,
            adaptive_throttle_percent: 25,
            connections_per_download: 8,
            simultaneous_downloads: 3,
            total_connections: 24,
            auto_retry_failed_segments: true,
            proxy_mode: ProxyMode::System,
            proxy_host: String::new(),
            proxy_port: 8080,
            proxy_username: None,
            proxy_password: None,
            browser_mode: false,
            site_network_rules: Vec::new(),
            schedule_window_enabled: true,
            schedule_start_time: "00:00".to_owned(),
            schedule_stop_time: "06:00".to_owned(),
            schedule_active_days: vec![
                Weekday::Mon,
                Weekday::Tue,
                Weekday::Wed,
                Weekday::Thu,
                Weekday::Fri,
                Weekday::Sat,
                Weekday::Sun,
            ],
            on_queue_completion: QueueCompletionAction::DoNothing,
            pause_on_battery_power: false,
            intercept_browser_downloads: true,
            minimum_intercept_size_kb: 1024,
            auto_verify_sha256: true,
            temp_cache_path: String::new(),
            torrent_seed_after_complete: false,
            torrent_upload_limit_kbps: None,
            auto_extract_archives: false,
            auto_scan_defender: false,
            torrent_rss_feeds: Vec::new(),
            torrent_sequential_default: false,
            torrent_custom_trackers: Vec::new(),
            torrent_use_public_trackers: true,
            torrent_ip_blocklist: Vec::new(),
            torrent_seed_ratio_limit_percent: None,
            torrent_pause_on_metered: true,
            debrid_provider: DebridProvider::None,
            debrid_api_key: None,
            mcp_enabled: false,
            software_rendering: false,
            huggingface_token: None,
            huggingface_mirror: default_hf_mirror(),
            media_sponsorblock_enabled: false,
            media_embed_chapters: true,
            webhook_enabled: false,
            webhook_url: String::new(),
            webhook_secret: None,
            virtualized_downloads_list: false,
        }
    }
}

/// Versioned envelope used when exporting/importing settings JSON files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsExportEnvelope {
    version: u32,
    settings: AppSettings,
}

fn is_valid_hhmm(raw: &str) -> bool {
    let Some((hh, mm)) = raw.split_once(':') else {
        return false;
    };
    if hh.len() != 2 || mm.len() != 2 {
        return false;
    }
    let Ok(hour) = hh.parse::<u8>() else {
        return false;
    };
    let Ok(minute) = mm.parse::<u8>() else {
        return false;
    };
    hour < 24 && minute < 60
}

impl AppSettings {
    /// Validates every setting constraint before persisting or applying imported JSON.
    pub fn validate(&self) -> Result<(), EngineError> {
        if self.active_library_id.trim().is_empty() {
            return Err(EngineError::InvalidInput(
                "activeLibraryId cannot be empty".to_owned(),
            ));
        }
        const SUPPORTED_LOCALES: &[&str] = &[
            "en-US", "id-ID", "es-ES", "de-DE", "fr-FR", "pt-BR", "ru-RU", "ja-JP", "zh-CN", "ar-SA",
        ];
        if !SUPPORTED_LOCALES.contains(&self.language.as_str()) {
            return Err(EngineError::InvalidInput(format!(
                "unsupported language '{}'",
                self.language
            )));
        }
        if let Some(limit) = self.speed_limit_kbps
            && limit == 0
        {
            return Err(EngineError::InvalidInput(
                "speedLimitKbps must be greater than 0 when enabled".to_owned(),
            ));
        }
        if !(5..=90).contains(&self.adaptive_throttle_percent) {
            return Err(EngineError::InvalidInput(
                "adaptiveThrottlePercent must be between 5 and 90".to_owned(),
            ));
        }
        if !(1..=32).contains(&self.connections_per_download) {
            return Err(EngineError::InvalidInput(
                "connectionsPerDownload must be between 1 and 32".to_owned(),
            ));
        }
        if !(1..=20).contains(&self.simultaneous_downloads) {
            return Err(EngineError::InvalidInput(
                "simultaneousDownloads must be between 1 and 20".to_owned(),
            ));
        }
        if !(1..=128).contains(&self.total_connections) {
            return Err(EngineError::InvalidInput(
                "totalConnections must be between 1 and 128".to_owned(),
            ));
        }
        if matches!(self.proxy_mode, ProxyMode::Http | ProxyMode::Socks5) {
            let host = self.proxy_host.trim();
            if host.is_empty() || host.chars().any(char::is_whitespace) {
                return Err(EngineError::InvalidInput(
                    "proxyHost is required and cannot contain whitespace for manual proxy mode"
                        .to_owned(),
                ));
            }
            if self.proxy_port == 0 {
                return Err(EngineError::InvalidInput(
                    "proxyPort must be between 1 and 65535".to_owned(),
                ));
            }
        }
        if !is_valid_hhmm(&self.schedule_start_time) || !is_valid_hhmm(&self.schedule_stop_time) {
            return Err(EngineError::InvalidInput(
                "scheduleStartTime and scheduleStopTime must use HH:MM 24-hour format".to_owned(),
            ));
        }
        if self.schedule_active_days.is_empty() {
            return Err(EngineError::InvalidInput(
                "at least one active schedule day must be selected".to_owned(),
            ));
        }
        if let Some(limit) = self.torrent_upload_limit_kbps
            && limit == 0
        {
            return Err(EngineError::InvalidInput(
                "torrentUploadLimitKbps must be greater than 0 when enabled".to_owned(),
            ));
        }
        for rule in &self.site_network_rules {
            if rule.domain_pattern.trim().is_empty() {
                return Err(EngineError::InvalidInput(
                    "siteNetworkRules domainPattern cannot be empty".to_owned(),
                ));
            }
            if let Some(max_conn) = rule.max_connections
                && !(1..=32).contains(&max_conn)
            {
                return Err(EngineError::InvalidInput(
                    "siteNetworkRules maxConnections must be between 1 and 32".to_owned(),
                ));
            }
            if let Some(limit) = rule.speed_limit_kbps
                && limit == 0
            {
                return Err(EngineError::InvalidInput(
                    "siteNetworkRules speedLimitKbps must be greater than 0".to_owned(),
                ));
            }
            if let Some(proxy) = &rule.proxy_override {
                proxy.validate()?;
            }
        }
        if Path::new(self.temp_cache_path.trim())
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(EngineError::InvalidInput(
                "tempCachePath cannot contain '..'".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Serializes validated settings into formatted JSON for Export Settings.
pub fn export_settings_json(settings: &AppSettings) -> Result<String, EngineError> {
    settings.validate()?;
    let mut sanitized = settings.clone();
    // Never export plaintext proxy credentials into portable JSON backups.
    sanitized.proxy_password = None;
    let envelope = SettingsExportEnvelope {
        version: 1,
        settings: sanitized,
    };
    serde_json::to_string_pretty(&envelope)
        .map_err(|err| EngineError::Serialization(err.to_string()))
}

/// Parses and validates an imported settings JSON string, rejecting malformed or out-of-range inputs.
pub fn import_settings_json(
    raw: &str,
    default_cache_dir: &Path,
) -> Result<AppSettings, EngineError> {
    let mut envelope: SettingsExportEnvelope = serde_json::from_str(raw)
        .map_err(|err| EngineError::Serialization(format!("invalid settings JSON: {err}")))?;

    if envelope.version != 1 {
        return Err(EngineError::InvalidInput(format!(
            "unsupported settings export version {}",
            envelope.version
        )));
    }
    if envelope.settings.temp_cache_path.trim().is_empty() {
        envelope.settings.temp_cache_path = default_cache_dir.to_string_lossy().into_owned();
    }
    envelope.settings.validate()?;
    Ok(envelope.settings)
}

/// Produces fresh default settings anchored to the specified default cache folder.
pub fn default_settings_with_cache(default_cache_dir: &Path) -> AppSettings {
    AppSettings {
        temp_cache_path: default_cache_dir.to_string_lossy().into_owned(),
        ..AppSettings::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn default_settings_pass_validation() {
        let settings = default_settings_with_cache(&PathBuf::from("C:/DropDock/Cache"));
        assert_eq!(settings.validate(), Ok(()));
        assert_eq!(settings.connections_per_download, 8);
        assert_eq!(settings.simultaneous_downloads, 3);
        assert_eq!(settings.total_connections, 24);
        assert_eq!(settings.minimum_intercept_size_kb, 1024);
    }

    #[test]
    fn validation_rejects_out_of_bounds_and_malformed_values() {
        let settings = AppSettings {
            connections_per_download: 0,
            ..Default::default()
        };
        assert!(matches!(
            settings.validate(),
            Err(EngineError::InvalidInput(_))
        ));

        let bad_threads = AppSettings {
            connections_per_download: 33,
            ..Default::default()
        };
        assert!(matches!(
            bad_threads.validate(),
            Err(EngineError::InvalidInput(_))
        ));

        let bad_lang = AppSettings {
            language: "xx-YY".to_owned(),
            ..Default::default()
        };
        assert!(matches!(
            bad_lang.validate(),
            Err(EngineError::InvalidInput(_))
        ));

        let bad_time = AppSettings {
            schedule_start_time: "25:99".to_owned(),
            ..Default::default()
        };
        assert!(matches!(
            bad_time.validate(),
            Err(EngineError::InvalidInput(_))
        ));

        let bad_proxy = AppSettings {
            proxy_mode: ProxyMode::Http,
            proxy_host: "  ".to_owned(),
            ..Default::default()
        };
        assert!(matches!(
            bad_proxy.validate(),
            Err(EngineError::InvalidInput(_))
        ));

        let bad_cache = AppSettings {
            temp_cache_path: "../outside".to_owned(),
            ..Default::default()
        };
        assert!(matches!(
            bad_cache.validate(),
            Err(EngineError::InvalidInput(_))
        ));

        let bad_upload = AppSettings {
            torrent_upload_limit_kbps: Some(0),
            ..Default::default()
        };
        assert!(matches!(
            bad_upload.validate(),
            Err(EngineError::InvalidInput(_))
        ));
    }

    #[test]
    fn export_and_import_round_trip_and_rejects_corrupt_json() {
        let mut settings = default_settings_with_cache(&PathBuf::from("C:/DropDock/Cache"));
        settings.theme = ThemeMode::Dark;
        settings.language = "id-ID".to_owned();
        settings.speed_limit_kbps = Some(4096);

        let exported = export_settings_json(&settings).expect("export works");
        let imported = import_settings_json(&exported, &PathBuf::from("C:/DropDock/Cache"))
            .expect("import works");
        assert_eq!(imported, settings);

        // HIGH-02: proxy_password must never leak into exported JSON
        let mut with_secret = settings.clone();
        with_secret.proxy_password = Some("s3cr3t-proxy-pass".to_owned());
        let exported_secret = export_settings_json(&with_secret).expect("export works");
        assert!(!exported_secret.contains("s3cr3t-proxy-pass"));
        let imported_secret =
            import_settings_json(&exported_secret, &PathBuf::from("C:/DropDock/Cache"))
                .expect("import works");
        assert_eq!(imported_secret.proxy_password, None);

        assert!(
            import_settings_json("{not valid json", &PathBuf::from("C:/DropDock/Cache")).is_err()
        );
        assert!(
            import_settings_json(
                r#"{"version":99,"settings":{}}"#,
                &PathBuf::from("C:/DropDock/Cache")
            )
            .is_err()
        );
    }
}
