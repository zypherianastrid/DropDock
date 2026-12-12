use std::collections::HashSet;
use std::path::Path;

use chrono::Utc;
use url::Url;
use uuid::Uuid;

use crate::db::DbHandle;
use crate::error::EngineError;
use crate::filename::sanitize_windows_filename;
use crate::models::{Category, RoutingRule, RuleConditionType};
use crate::validate_http_url;

const DIRECT_FILE_EXTENSIONS: &[&str] = &[
    "7z", "aac", "apk", "appimage", "avi", "bin", "bz2", "cab", "csv", "deb", "dmg", "doc", "docx",
    "epub", "exe", "flac", "flv", "gz", "img", "iso", "m4a", "mkv", "mov", "mp3", "mp4", "msi",
    "msix", "ods", "odt", "ogg", "pdf", "pkg", "ppt", "pptx", "rar", "rpm", "rtf", "tar", "tgz",
    "torrent", "txt", "wav", "webm", "wmv", "xls", "xlsx", "xz", "zip", "zst",
];

/// Extracts valid deduplicated `http://`, `https://`, and `magnet:?` links from raw clipboard or dropped text.
pub fn extract_downloadable_urls(raw_text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut urls = Vec::new();

    for token in raw_text.split_whitespace() {
        let trimmed = token
            .trim_start_matches(['<', '"', '\'', '(', '['])
            .trim_end_matches(['>', '"', '\'', ')', ']', ',', ';']);
        if crate::is_magnet_uri(trimmed) {
            let owned = trimmed.to_owned();
            if seen.insert(owned.clone()) {
                urls.push(owned);
            }
            continue;
        }
        let Ok(normalized) = validate_http_url(trimmed) else {
            continue;
        };
        let Ok(parsed) = Url::parse(&normalized) else {
            continue;
        };
        if parsed.host_str().is_none_or(str::is_empty) {
            continue;
        }
        let canonical = parsed.to_string();
        if seen.insert(canonical.clone()) {
            urls.push(canonical);
        }
    }

    urls
}

/// Derives a clean candidate filename from a URL path segment for instant UI feedback prior to HTTP probe.
pub fn infer_filename_from_url(raw_url: &str) -> String {
    if let Ok(parsed) = Url::parse(raw_url.trim())
        && let Some(mut segments) = parsed.path_segments()
        && let Some(last) = segments.next_back()
    {
        let decoded = percent_encoding::percent_decode_str(last)
            .decode_utf8_lossy()
            .into_owned();
        let clean = sanitize_windows_filename(&decoded);
        if !clean.is_empty() && clean != "." && clean != ".." {
            return clean;
        }
    }
    "download.bin".to_owned()
}

/// Returns `true` when an HTTP(S) URL likely points directly to a downloadable binary/archive/file,
/// avoiding intrusive popups when the user copies ordinary webpage links.
pub fn looks_like_direct_file_url(raw_url: &str) -> bool {
    if crate::is_magnet_uri(raw_url) {
        return true;
    }
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return false;
    };
    let path_lower = parsed.path().to_ascii_lowercase();

    if let Some(ext) = Path::new(&path_lower)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        && DIRECT_FILE_EXTENSIONS.contains(&ext.as_str())
    {
        return true;
    }

    if path_lower.contains("/releases/download/") {
        return true;
    }

    if let Some(query) = parsed.query() {
        let query_lower = query.to_ascii_lowercase();
        if query_lower.contains("response-content-disposition=")
            || query_lower.contains("download=1")
            || query_lower.contains("download=true")
        {
            return true;
        }
    }

    false
}

/// Persists or updates a `RoutingRule` matching a file's extension (e.g. `.exe` -> target folder)
/// when the user enables "Remember path for .ext" in the Detected Mini Window.
pub fn remember_extension_rule(
    db: &DbHandle,
    filename: &str,
    category: Category,
    target_dir: &str,
) -> Result<Option<RoutingRule>, EngineError> {
    let Some(ext) = Path::new(filename.trim())
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.trim_start_matches('.').to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s.len() <= 16)
    else {
        return Ok(None);
    };

    let clean_dir = target_dir.trim();
    if clean_dir.is_empty() {
        return Err(EngineError::InvalidInput(
            "target folder cannot be empty".to_owned(),
        ));
    }

    let now = Utc::now().timestamp_millis();
    let dotted = format!(".{ext}");
    let existing = db.list_rules()?;

    for mut rule in existing {
        if rule.condition_type == RuleConditionType::Extension {
            let single_match = rule
                .pattern
                .split([',', ';', ' '])
                .map(|p| p.trim().trim_start_matches('.').to_ascii_lowercase())
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>();
            if single_match.len() == 1 && single_match[0] == ext {
                rule.enabled = true;
                rule.target_category = category;
                rule.target_dir = clean_dir.to_owned();
                rule.updated_at = now;
                let saved = db.upsert_rule(rule)?;
                return Ok(Some(saved));
            }
        }
    }

    let created = RoutingRule {
        id: Uuid::new_v4().to_string(),
        name: format!("Remember {dotted}"),
        enabled: true,
        priority: 0,
        condition_type: RuleConditionType::Extension,
        pattern: dotted,
        min_size_bytes: None,
        max_size_bytes: None,
        target_category: category,
        target_dir: clean_dir.to_owned(),
        created_at: now,
        updated_at: now,
    };
    let saved = db.upsert_rule(created)?;
    Ok(Some(saved))
}

/// Persists a path routing rule for "Remember this path": uses `.ext` when present,
/// or falls back to the URL hostname when the file has no extension.
pub fn remember_path_rule(
    db: &DbHandle,
    url: &str,
    filename: &str,
    category: Category,
    target_dir: &str,
) -> Result<Option<RoutingRule>, EngineError> {
    if let Some(ext_rule) = remember_extension_rule(db, filename, category, target_dir)? {
        return Ok(Some(ext_rule));
    }

    let clean_dir = target_dir.trim();
    if clean_dir.is_empty() {
        return Err(EngineError::InvalidInput(
            "target folder cannot be empty".to_owned(),
        ));
    }

    let Ok(parsed) = Url::parse(url.trim()) else {
        return Ok(None);
    };
    let Some(host) = parsed
        .host_str()
        .map(str::to_ascii_lowercase)
        .filter(|h| !h.is_empty())
    else {
        return Ok(None);
    };

    let now = Utc::now().timestamp_millis();
    let existing = db.list_rules()?;
    for mut rule in existing {
        if rule.condition_type == RuleConditionType::Domain {
            let single_match = rule
                .pattern
                .split([',', ';', ' '])
                .map(|p| p.trim().to_ascii_lowercase())
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>();
            if single_match.len() == 1 && single_match[0] == host {
                rule.enabled = true;
                rule.target_category = category;
                rule.target_dir = clean_dir.to_owned();
                rule.updated_at = now;
                let saved = db.upsert_rule(rule)?;
                return Ok(Some(saved));
            }
        }
    }

    let created = RoutingRule {
        id: Uuid::new_v4().to_string(),
        name: format!("Remember {host}"),
        enabled: true,
        priority: 0,
        condition_type: RuleConditionType::Domain,
        pattern: host,
        min_size_bytes: None,
        max_size_bytes: None,
        target_category: category,
        target_dir: clean_dir.to_owned(),
        created_at: now,
        updated_at: now,
    };
    let saved = db.upsert_rule(created)?;
    Ok(Some(saved))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{DbConfig, DbHandle};
    use crate::routing::resolve_routing_target;
    use tempfile::TempDir;

    #[test]
    fn extract_downloadable_urls_parses_batch_and_deduplicates() {
        let input = r#"
            https://releases.ubuntu.com/24.04/ubuntu.iso
            <https://example.org/file.zip>,
            not-a-url
            ftp://legacy.example.org/ignored.bin
            https://releases.ubuntu.com/24.04/ubuntu.iso
            ("https://cdn.example.net/setup.exe")
        "#;
        let urls = extract_downloadable_urls(input);
        assert_eq!(
            urls,
            vec![
                "https://releases.ubuntu.com/24.04/ubuntu.iso".to_owned(),
                "https://example.org/file.zip".to_owned(),
                "https://cdn.example.net/setup.exe".to_owned(),
            ]
        );
    }

    #[test]
    fn direct_file_url_detector_distinguishes_installers_from_webpages() {
        assert!(looks_like_direct_file_url(
            "https://desktop.figma.com/win/x64/figma-desktop-win-x64-124.5.2.exe"
        ));
        assert!(looks_like_direct_file_url(
            "https://github.com/org/repo/releases/download/v1.0/app-bundle"
        ));
        assert!(looks_like_direct_file_url(
            "https://files.example.org/asset?response-content-disposition=attachment"
        ));
        assert!(!looks_like_direct_file_url("https://github.com/org/repo"));
        assert!(!looks_like_direct_file_url("https://example.com/about"));
    }

    #[test]
    fn remember_extension_rule_persists_and_updates_in_sqlite() {
        let tmp = TempDir::new().expect("tempdir");
        let (db, _) = DbHandle::open(DbConfig {
            db_path: tmp.path().join("dropdock.db"),
            default_downloads_dir: tmp.path().join("Downloads"),
            default_cache_dir: tmp.path().join("Cache"),
        })
        .expect("open db");

        let initial_rules_count = db.list_rules().expect("initial rules").len();
        assert!(
            initial_rules_count >= 14,
            "built-in rules should seed on first open"
        );

        let custom_dir = tmp.path().join("Installers").to_string_lossy().into_owned();
        let saved =
            remember_extension_rule(&db, "figma-setup.exe", Category::Applications, &custom_dir)
                .expect("save rule")
                .expect("rule created");

        assert_eq!(saved.pattern, ".exe");
        assert_eq!(saved.target_dir, custom_dir);

        let rules = db.list_rules().expect("list rules");
        let decision = resolve_routing_target(
            &rules,
            tmp.path(),
            "https://example.com/other.exe",
            "other.exe",
            None,
            None,
        );
        assert_eq!(decision.target_dir, custom_dir);
        assert_eq!(decision.category, Category::Applications);

        // Updating the same extension updates existing rule rather than duplicating
        let second_dir = tmp.path().join("Tools").to_string_lossy().into_owned();
        let updated =
            remember_extension_rule(&db, "another.EXE", Category::Applications, &second_dir)
                .expect("update rule")
                .expect("rule updated");
        assert_eq!(updated.id, saved.id);
        assert_eq!(
            db.list_rules().expect("rules count").len(),
            initial_rules_count + 1
        );

        db.shutdown().expect("shutdown");
    }

    #[test]
    fn remember_path_rule_falls_back_to_domain_when_filename_has_no_extension() {
        let tmp = TempDir::new().expect("tempdir");
        let (db, _) = DbHandle::open(DbConfig {
            db_path: tmp.path().join("dropdock.db"),
            default_downloads_dir: tmp.path().join("Downloads"),
            default_cache_dir: tmp.path().join("Cache"),
        })
        .expect("open db");

        let custom_dir = tmp.path().join("NoExtFolder").to_string_lossy().into_owned();
        let saved = remember_path_rule(
            &db,
            "https://cdn.example.org/download?id=99",
            "download",
            Category::Others,
            &custom_dir,
        )
        .expect("remember path rule")
        .expect("rule created");

        assert_eq!(saved.condition_type, RuleConditionType::Domain);
        assert_eq!(saved.pattern, "cdn.example.org");
        assert_eq!(saved.target_dir, custom_dir);

        db.shutdown().expect("shutdown");
    }
}
