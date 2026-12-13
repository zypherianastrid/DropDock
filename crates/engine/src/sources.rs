use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use specta::Type;
use url::Url;

use crate::clipboard::{infer_filename_from_url, looks_like_direct_file_url};
use crate::error::EngineError;
use crate::grabber::{GrabPageResult, GrabbedLinkItem, GrabbedLinkSource};
use crate::routing::default_category_for;

const MAX_CRAWL_HTML_BYTES: usize = 4 * 1024 * 1024;

/// Resolved Google Drive direct download metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GoogleDriveResolved {
    pub file_id: String,
    pub direct_url: String,
    pub filename: Option<String>,
}

/// Parses a `SHA256SUMS` / `sha256sums.txt` manifest body into a `filename -> hex_sha256` map.
pub fn parse_sha256_manifest(body: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let Some(hash_part) = parts.next() else {
            continue;
        };
        let Some(file_part) = parts.next() else {
            continue;
        };
        let hash = hash_part.trim().to_ascii_lowercase();
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            let fname = file_part
                .trim()
                .trim_start_matches('*')
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("")
                .trim()
                .to_owned();
            if !fname.is_empty() {
                map.insert(fname, hash);
            }
        }
    }
    map
}

/// Extracts a Google Drive file ID from common Drive sharing/view URLs and returns a direct download URL.
pub fn resolve_google_drive_url(raw_url: &str) -> Option<GoogleDriveResolved> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "drive.google.com" && host != "docs.google.com" && host != "drive.usercontent.google.com" {
        return None;
    }

    let file_re = Regex::new(r"/file/d/([a-zA-Z0-9_-]+)").ok()?;
    let file_id = if let Some(caps) = file_re.captures(parsed.path()) {
        caps.get(1)?.as_str().to_owned()
    } else if let Some((_, id_val)) = parsed.query_pairs().find(|(k, _)| k == "id") {
        let id_str = id_val.trim().to_owned();
        if id_str.is_empty() {
            return None;
        }
        id_str
    } else {
        return None;
    };

    Some(GoogleDriveResolved {
        direct_url: format!(
            "https://drive.usercontent.google.com/download?id={file_id}&export=download&confirm=t"
        ),
        file_id,
        filename: None,
    })
}

/// Returns `true` when an HTML page is an Apache/Nginx/Caddy/Python `Index of` directory listing.
pub fn is_http_index_of_html(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("<title>index of ") || lower.contains("<h1>index of ")
}

/// Extracts directory entries (`href`, `is_dir`, `name`) from an HTTP `Index of` page.
pub fn extract_index_of_entries(base_url: &Url, html: &str) -> Vec<(String, String, bool)> {
    let re = Regex::new(r#"(?is)<a\b[^>]*?\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>(.*?)</a>"#)
        .expect("valid anchor regex");
    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    for caps in re.captures_iter(html) {
        let href = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        if href.is_empty()
            || href.starts_with('?')
            || href.starts_with('#')
            || href == "../"
            || href == ".."
            || href == "/"
        {
            continue;
        }
        let Ok(resolved) = base_url.join(href) else {
            continue;
        };
        if resolved.origin() != base_url.origin() {
            continue;
        }
        let resolved_str = resolved.to_string();
        if resolved_str.len() <= base_url.as_str().len() || !seen.insert(resolved_str.clone()) {
            continue;
        }
        let is_dir = href.ends_with('/');
        let name = infer_filename_from_url(&resolved_str);
        entries.push((resolved_str, name, is_dir));
    }
    entries
}

/// Recursively crawls an HTTP `Index of` directory listing, preserving `relative_path`,
/// grouping by folder `package_name`, and matching `SHA256SUMS` manifests when present.
pub async fn crawl_http_index_of(
    client: &Client,
    root_url: &str,
    max_depth: u8,
    max_pages: usize,
) -> Result<GrabPageResult, EngineError> {
    let root_parsed = Url::parse(root_url.trim())
        .map_err(|e| EngineError::InvalidInput(format!("invalid URL: {e}")))?;
    let root_prefix = root_parsed.path().trim_end_matches('/').to_owned();

    let mut queue = VecDeque::new();
    let mut visited = HashSet::new();
    let mut links = Vec::new();
    let mut warnings = Vec::new();
    let mut manifests: HashMap<String, String> = HashMap::new();
    let mut pages_scanned = 0_u32;

    queue.push_back((root_parsed.to_string(), 1_u8));
    visited.insert(root_parsed.to_string());

    while let Some((page_url, cur_depth)) = queue.pop_front() {
        if pages_scanned as usize >= max_pages {
            break;
        }
        let resp = match client.get(&page_url).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                warnings.push(format!("{page_url}: HTTP {}", r.status().as_u16()));
                continue;
            }
            Err(e) => {
                warnings.push(format!("{page_url}: {e}"));
                continue;
            }
        };
        let body_bytes = resp.bytes().await.unwrap_or_default();
        let html = String::from_utf8_lossy(&body_bytes[..body_bytes.len().min(MAX_CRAWL_HTML_BYTES)]);
        pages_scanned += 1;

        let Ok(page_parsed) = Url::parse(&page_url) else {
            continue;
        };
        for (item_url, name, is_dir) in extract_index_of_entries(&page_parsed, &html) {
            if is_dir {
                if cur_depth < max_depth && visited.insert(item_url.clone()) {
                    queue.push_back((item_url, cur_depth + 1));
                }
                continue;
            }
            if name.eq_ignore_ascii_case("SHA256SUMS") || name.eq_ignore_ascii_case("SHA256SUMS.txt") {
                if let Ok(m_resp) = client.get(&item_url).send().await
                    && m_resp.status().is_success()
                    && let Ok(m_text) = m_resp.text().await
                {
                    manifests.extend(parse_sha256_manifest(&m_text));
                }
            }
            let item_parsed = Url::parse(&item_url).ok();
            let rel_path = item_parsed
                .as_ref()
                .map(|u| {
                    u.path()
                        .strip_prefix(&root_prefix)
                        .unwrap_or(u.path())
                        .trim_start_matches('/')
                        .to_owned()
                })
                .filter(|s| !s.is_empty());
            let pkg = rel_path
                .as_deref()
                .and_then(|rp| rp.rsplit_once('/').map(|(dir, _)| dir.to_owned()))
                .filter(|s| !s.is_empty())
                .or_else(|| Some(root_parsed.host_str().unwrap_or("Index").to_owned()));

            let ext = std::path::Path::new(&name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            let category = default_category_for(&name, None);
            let is_direct = looks_like_direct_file_url(&item_url);

            links.push(GrabbedLinkItem {
                url: item_url,
                filename: name,
                extension: ext,
                category,
                source_kind: GrabbedLinkSource::Link,
                label: rel_path.clone(),
                page_url: page_url.clone(),
                is_direct_file: is_direct,
                relative_path: rel_path,
                package_name: pkg,
                expected_sha256: None,
            });
        }
    }

    for item in &mut links {
        if let Some(sha) = manifests.get(&item.filename) {
            item.expected_sha256 = Some(sha.clone());
        }
    }

    Ok(GrabPageResult {
        root_url: root_url.trim().to_owned(),
        page_title: Some(format!("Index of {}", root_parsed.path())),
        pages_scanned,
        links,
        warnings,
    })
}

/// Parses a single UNIX `LIST` line (`drwxr-xr-x ... name` or `-rw-r--r-- ... name`).
pub fn parse_ftp_list_line(line: &str) -> Option<(String, bool)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with("total ") {
        return None;
    }
    let is_dir = trimmed.starts_with('d');
    let parts: Vec<&str> = trimmed.splitn(9, char::is_whitespace).filter(|s| !s.is_empty()).collect();
    if parts.len() >= 9 {
        let name = parts[8].trim();
        if name == "." || name == ".." {
            return None;
        }
        return Some((name.to_owned(), is_dir));
    }
    None
}

/// Crawls an FTP/FTPS directory recursively using `LIST`, preserving `relative_path` & `package_name`.
pub async fn crawl_ftp_directory(
    raw_url: &str,
    max_depth: u8,
    max_pages: usize,
) -> Result<GrabPageResult, EngineError> {
    let parsed_root = Url::parse(raw_url.trim())
        .map_err(|e| EngineError::InvalidInput(format!("invalid FTP URL: {e}")))?;
    let root_path = parsed_root.path().trim_end_matches('/').to_owned();

    let mut queue = VecDeque::new();
    let mut links = Vec::new();
    let mut warnings = Vec::new();
    let mut pages_scanned = 0_u32;

    queue.push_back((raw_url.trim().to_owned(), 1_u8));

    while let Some((dir_url, cur_depth)) = queue.pop_front() {
        if pages_scanned as usize >= max_pages {
            break;
        }
        match crate::ftp::list_ftp_directory(&dir_url).await {
            Ok(lines) => {
                pages_scanned += 1;
                let base_dir = dir_url.trim_end_matches('/');
                for line in lines {
                    let Some((name, is_dir)) = parse_ftp_list_line(&line) else {
                        continue;
                    };
                    let child_url = format!("{base_dir}/{name}");
                    if is_dir {
                        if cur_depth < max_depth {
                            queue.push_back((format!("{child_url}/"), cur_depth + 1));
                        }
                        continue;
                    }
                    let child_parsed = Url::parse(&child_url).ok();
                    let rel_path = child_parsed.as_ref().map(|u| {
                        u.path()
                            .strip_prefix(&root_path)
                            .unwrap_or(u.path())
                            .trim_start_matches('/')
                            .to_owned()
                    });
                    let pkg = rel_path
                        .as_deref()
                        .and_then(|rp| rp.rsplit_once('/').map(|(d, _)| d.to_owned()))
                        .filter(|s| !s.is_empty())
                        .or_else(|| parsed_root.host_str().map(str::to_owned));
                    let ext = std::path::Path::new(&name)
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|s| s.to_ascii_lowercase());
                    let category = default_category_for(&name, None);
                    links.push(GrabbedLinkItem {
                        url: child_url,
                        filename: name,
                        extension: ext,
                        category,
                        source_kind: GrabbedLinkSource::Link,
                        label: rel_path.clone(),
                        page_url: dir_url.clone(),
                        is_direct_file: true,
                        relative_path: rel_path,
                        package_name: pkg,
                        expected_sha256: None,
                    });
                }
            }
            Err(err) => warnings.push(format!("{dir_url}: {err}")),
        }
    }

    Ok(GrabPageResult {
        root_url: raw_url.trim().to_owned(),
        page_title: Some(format!("FTP: {}", parsed_root.path())),
        pages_scanned,
        links,
        warnings,
    })
}

/// Fetches GitHub Release assets and SHA-256 digests for `github.com/<owner>/<repo>/releases...`.
pub async fn grab_github_release_assets(client: &Client, raw_url: &str) -> Result<Option<GrabPageResult>, EngineError> {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return Ok(None);
    };
    if parsed.host_str().map(|h| h.to_ascii_lowercase()).as_deref() != Some("github.com") {
        return Ok(None);
    }
    let segs: Vec<&str> = parsed.path_segments().map(|s| s.collect()).unwrap_or_default();
    if segs.len() < 3 || segs[2] != "releases" {
        return Ok(None);
    }
    let owner = segs[0];
    let repo = segs[1];
    let api_url = if segs.len() >= 5 && segs[3] == "tag" {
        format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{}", segs[4])
    } else {
        format!("https://api.github.com/repos/{owner}/{repo}/releases/latest")
    };

    let resp = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", concat!("DropDock/", env!("CARGO_PKG_VERSION")))
        .send()
        .await
        .map_err(|e| EngineError::Io(e.to_string()))?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let json: serde_json::Value = serde_json::from_str(&resp.text().await.unwrap_or_default())
        .map_err(|e| EngineError::Serialization(e.to_string()))?;

    let tag_name = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("release")
        .to_owned();
    let mut manifests = HashMap::new();
    let mut links = Vec::new();

    if let Some(assets) = json.get("assets").and_then(|v| v.as_array()) {
        for asset in assets {
            let Some(name) = asset.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(dl_url) = asset.get("browser_download_url").and_then(|v| v.as_str()) else {
                continue;
            };
            let digest = asset
                .get("digest")
                .and_then(|v| v.as_str())
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(str::to_owned);

            if name.to_ascii_uppercase().contains("SHA256SUMS")
                && let Ok(m_resp) = client.get(dl_url).send().await
                && m_resp.status().is_success()
                && let Ok(m_text) = m_resp.text().await
            {
                manifests.extend(parse_sha256_manifest(&m_text));
            }

            let ext = std::path::Path::new(name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            let category = default_category_for(name, None);
            links.push(GrabbedLinkItem {
                url: dl_url.to_owned(),
                filename: name.to_owned(),
                extension: ext,
                category,
                source_kind: GrabbedLinkSource::Link,
                label: Some(tag_name.clone()),
                page_url: raw_url.trim().to_owned(),
                is_direct_file: true,
                relative_path: Some(format!("{tag_name}/{name}")),
                package_name: Some(format!("{owner}/{repo} ({tag_name})")),
                expected_sha256: digest,
            });
        }
    }

    for item in &mut links {
        if item.expected_sha256.is_none()
            && let Some(sha) = manifests.get(&item.filename)
        {
            item.expected_sha256 = Some(sha.clone());
        }
    }

    Ok(Some(GrabPageResult {
        root_url: raw_url.trim().to_owned(),
        page_title: Some(format!("{owner}/{repo} — {tag_name}")),
        pages_scanned: 1,
        links,
        warnings: Vec::new(),
    }))
}

/// Fetches Hugging Face model or dataset repository files (including `lfs.oid` SHA-256 digests).
pub async fn grab_huggingface_repo(client: &Client, raw_url: &str) -> Result<Option<GrabPageResult>, EngineError> {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return Ok(None);
    };
    if parsed.host_str().map(|h| h.to_ascii_lowercase()).as_deref() != Some("huggingface.co") {
        return Ok(None);
    }
    let segs: Vec<&str> = parsed.path_segments().map(|s| s.collect()).unwrap_or_default();
    if segs.len() < 2 {
        return Ok(None);
    }
    let (is_dataset, repo_id) = if segs[0] == "datasets" && segs.len() >= 3 {
        (true, format!("{}/{}", segs[1], segs[2]))
    } else {
        (false, format!("{}/{}", segs[0], segs[1]))
    };

    let api_url = if is_dataset {
        format!("https://huggingface.co/api/datasets/{repo_id}/tree/main?recursive=true")
    } else {
        format!("https://huggingface.co/api/models/{repo_id}/tree/main?recursive=true")
    };
    let resolve_prefix = if is_dataset {
        format!("https://huggingface.co/datasets/{repo_id}/resolve/main")
    } else {
        format!("https://huggingface.co/{repo_id}/resolve/main")
    };

    let resp = client
        .get(&api_url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| EngineError::Io(e.to_string()))?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let items: Vec<serde_json::Value> = serde_json::from_str(&resp.text().await.unwrap_or_default())
        .map_err(|e| EngineError::Serialization(e.to_string()))?;

    let mut links = Vec::new();
    for entry in items {
        if entry.get("type").and_then(|v| v.as_str()) != Some("file") {
            continue;
        }
        let Some(rel_path) = entry.get("path").and_then(|v| v.as_str()) else {
            continue;
        };
        let filename = rel_path.rsplit('/').next().unwrap_or(rel_path).to_owned();
        let sha256 = entry
            .pointer("/lfs/oid")
            .and_then(|v| v.as_str())
            .filter(|s| s.len() == 64)
            .map(str::to_owned);
        let ext = std::path::Path::new(&filename)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        let category = default_category_for(&filename, None);

        links.push(GrabbedLinkItem {
            url: format!("{resolve_prefix}/{rel_path}"),
            filename,
            extension: ext,
            category,
            source_kind: GrabbedLinkSource::Link,
            label: Some(if is_dataset { "HF Dataset" } else { "HF Model" }.to_owned()),
            page_url: raw_url.trim().to_owned(),
            is_direct_file: true,
            relative_path: Some(rel_path.to_owned()),
            package_name: Some(repo_id.clone()),
            expected_sha256: sha256,
        });
    }

    Ok(Some(GrabPageResult {
        root_url: raw_url.trim().to_owned(),
        page_title: Some(format!(
            "{}: {repo_id}",
            if is_dataset { "Hugging Face Dataset" } else { "Hugging Face Model" }
        )),
        pages_scanned: 1,
        links,
        warnings: Vec::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_google_drive_urls_and_sha256_manifests() {
        let g = resolve_google_drive_url("https://drive.google.com/file/d/1AbCdEfGhIjKlMnOp/view?usp=sharing")
            .expect("should resolve");
        assert_eq!(g.file_id, "1AbCdEfGhIjKlMnOp");
        assert!(g.direct_url.contains("id=1AbCdEfGhIjKlMnOp"));

        let manifest = parse_sha256_manifest(
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  ubuntu.iso\n",
        );
        assert_eq!(
            manifest.get("ubuntu.iso").map(String::as_str),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
    }

    #[test]
    fn detects_http_index_of_and_parses_ftp_list() {
        let html = "<html><head><title>Index of /releases/</title></head><body><a href=\"../\">Parent</a><a href=\"v1/\">v1/</a><a href=\"app.zip\">app.zip</a></body></html>";
        assert!(is_http_index_of_html(html));
        let base = Url::parse("https://dl.example.org/releases/").unwrap();
        let entries = extract_index_of_entries(&base, html);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].2);
        assert!(!entries[1].2);

        let dir_line = parse_ftp_list_line("drwxr-xr-x 2 ftp ftp 4096 Dec 13 10:00 pub").unwrap();
        assert_eq!(dir_line, ("pub".to_owned(), true));
        let file_line = parse_ftp_list_line("-rw-r--r-- 1 ftp ftp 1048576 Dec 13 10:00 archive.tar.gz").unwrap();
        assert_eq!(file_line, ("archive.tar.gz".to_owned(), false));
    }
}
