use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use specta::Type;
use url::Url;

use crate::clipboard::{infer_filename_from_url, looks_like_direct_file_url};
use crate::error::EngineError;
use crate::models::Category;
use crate::routing::default_category_for;
use crate::validate_http_url;

const MAX_HTML_BYTES: usize = 4 * 1024 * 1024;

/// Origin HTML attribute category for a grabbed URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum GrabbedLinkSource {
    Link,
    Media,
    Image,
}

/// Discovered resource extracted from a scanned webpage for interactive batch selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GrabbedLinkItem {
    pub url: String,
    pub filename: String,
    pub extension: Option<String>,
    pub category: Category,
    pub source_kind: GrabbedLinkSource,
    pub label: Option<String>,
    pub page_url: String,
    pub is_direct_file: bool,
    #[serde(default)]
    #[specta(optional)]
    pub relative_path: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub package_name: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub expected_sha256: Option<String>,
}

/// Crawl summary and deduplicated links extracted by the IDM-style Link Grabber.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GrabPageResult {
    pub root_url: String,
    pub page_title: Option<String>,
    pub pages_scanned: u32,
    pub links: Vec<GrabbedLinkItem>,
    pub warnings: Vec<String>,
}

fn decode_basic_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn strip_tags_and_whitespace(raw: &str) -> String {
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"(?s)<[^>]*>").expect("valid tag regex"));
    let stripped = tag_re.replace_all(raw, " ");
    let decoded = decode_basic_entities(&stripped);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn title_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<title\b[^>]*>(.*?)</title>").expect("valid title regex"))
}

fn base_href_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<base\b[^>]*?\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#)
            .expect("valid base regex")
    })
}

fn anchor_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<a\b[^>]*?\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>(.*?)</a>"#)
            .expect("valid anchor regex")
    })
}

fn media_tag_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?is)<(img|video|audio|source)\b([^>]*)>").expect("valid media tag regex")
    })
}

fn media_src_attr_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)(?:^|\s)(src|poster)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#)
            .expect("valid media attr regex")
    })
}

fn capture_attr_value<'a>(caps: &regex::Captures<'a>, first_idx: usize) -> Option<&'a str> {
    caps.get(first_idx)
        .or_else(|| caps.get(first_idx + 1))
        .or_else(|| caps.get(first_idx + 2))
        .map(|m| m.as_str())
}

fn resolve_candidate_url(base_url: &Url, raw_href: &str) -> Option<String> {
    let decoded = decode_basic_entities(raw_href);
    let trimmed = decoded.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("data:")
    {
        return None;
    }

    let mut resolved = base_url.join(trimmed).ok()?;
    if resolved.scheme() != "http" && resolved.scheme() != "https" {
        return None;
    }
    resolved.set_fragment(None);
    Some(resolved.to_string())
}

fn extract_extension(filename: &str) -> Option<String> {
    Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 16)
}

fn looks_like_crawlable_html_page(link: &GrabbedLinkItem, root_origin: &str) -> bool {
    let Ok(parsed) = Url::parse(&link.url) else {
        return false;
    };
    let origin = parsed.origin().ascii_serialization();
    if origin != root_origin {
        return false;
    }
    if link.source_kind != GrabbedLinkSource::Link || link.is_direct_file {
        return false;
    }
    match link.extension.as_deref() {
        None | Some("html" | "htm" | "php" | "asp" | "aspx" | "jsp") => true,
        Some(_) => false,
    }
}

/// Extracts and classifies deduplicated links (`<a href>`, `<img src>`, `<video src|poster>`, `<audio src>`, `<source src>`) from HTML.
pub fn extract_links_from_html(page_url: &str, html: &str) -> (Option<String>, Vec<GrabbedLinkItem>) {
    let Ok(mut base) = Url::parse(page_url.trim()) else {
        return (None, Vec::new());
    };
    if let Some(base_caps) = base_href_regex().captures(html)
        && let Some(raw_base) = capture_attr_value(&base_caps, 1)
        && let Some(resolved_base) = resolve_candidate_url(&base, raw_base)
        && let Ok(parsed_base) = Url::parse(&resolved_base)
    {
        base = parsed_base;
    }

    let page_title = title_regex()
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| strip_tags_and_whitespace(m.as_str()))
        .filter(|s| !s.is_empty());

    let mut seen = HashSet::new();
    let mut items = Vec::new();

    let push_candidate = |seen: &mut HashSet<String>,
                          items: &mut Vec<GrabbedLinkItem>,
                          raw_url: &str,
                          source_kind: GrabbedLinkSource,
                          label: Option<String>| {
        let Some(canonical_url) = resolve_candidate_url(&base, raw_url) else {
            return;
        };
        if !seen.insert(canonical_url.clone()) {
            return;
        }
        let filename = infer_filename_from_url(&canonical_url);
        let extension = extract_extension(&filename);
        let category = if filename == "download.bin" && extension.as_deref() == Some("bin") {
            match source_kind {
                GrabbedLinkSource::Image | GrabbedLinkSource::Media => Category::Media,
                GrabbedLinkSource::Link => Category::Others,
            }
        } else {
            default_category_for(&filename, None)
        };
        let is_direct_file = looks_like_direct_file_url(&canonical_url)
            || matches!(
                source_kind,
                GrabbedLinkSource::Media | GrabbedLinkSource::Image
            )
            || (extension.is_some()
                && !matches!(
                    extension.as_deref(),
                    Some("html" | "htm" | "xhtml" | "php" | "asp" | "aspx" | "jsp")
                ));

        items.push(GrabbedLinkItem {
            url: canonical_url,
            filename,
            extension,
            category,
            source_kind,
            label: label.filter(|s| !s.is_empty()),
            page_url: page_url.to_owned(),
            is_direct_file,
            relative_path: None,
            package_name: None,
            expected_sha256: None,
        });
    };

    for caps in anchor_regex().captures_iter(html) {
        let Some(raw_href) = capture_attr_value(&caps, 1) else {
            continue;
        };
        let label = caps
            .get(4)
            .map(|m| strip_tags_and_whitespace(m.as_str()))
            .filter(|s| !s.is_empty());
        push_candidate(&mut seen, &mut items, raw_href, GrabbedLinkSource::Link, label);
    }

    for tag_caps in media_tag_regex().captures_iter(html) {
        let tag = tag_caps
            .get(1)
            .map(|m| m.as_str().to_ascii_lowercase())
            .unwrap_or_default();
        let attrs = tag_caps.get(2).map(|m| m.as_str()).unwrap_or("");
        for attr_caps in media_src_attr_regex().captures_iter(attrs) {
            let attr = attr_caps
                .get(1)
                .map(|m| m.as_str().to_ascii_lowercase())
                .unwrap_or_default();
            let Some(raw_src) = capture_attr_value(&attr_caps, 2) else {
                continue;
            };
            let source_kind = if tag == "img" || attr == "poster" {
                GrabbedLinkSource::Image
            } else {
                GrabbedLinkSource::Media
            };
            push_candidate(&mut seen, &mut items, raw_src, source_kind, None);
        }
    }

    (page_title, items)
}

/// Crawls a webpage (`depth` 1 or 2 within the same origin, bounded by `max_pages`) and collects downloadable links.
pub async fn grab_links_from_url(
    client: &Client,
    url: &str,
    depth: u8,
    max_pages: u8,
) -> Result<GrabPageResult, EngineError> {
    if crate::ftp::is_ftp_url(url) {
        return crate::sources::crawl_ftp_directory(url, depth, usize::from(max_pages)).await;
    }
    if let Some(res) = crate::sources::grab_github_release_assets(client, url).await? {
        return Ok(res);
    }
    if let Some(res) = crate::sources::grab_huggingface_repo(client, url).await? {
        return Ok(res);
    }

    let normalized_root = validate_http_url(url)?;
    let root_parsed = Url::parse(&normalized_root)
        .map_err(|err| EngineError::InvalidInput(format!("invalid URL: {err}")))?;
    let root_origin = root_parsed.origin().ascii_serialization();
    let max_depth = depth.clamp(1, 2);
    let page_limit = usize::from(max_pages.clamp(1, 16));

    let mut queue: VecDeque<(String, u8)> = VecDeque::new();
    let mut visited_pages: HashSet<String> = HashSet::new();
    let mut seen_links: HashSet<String> = HashSet::new();
    let mut all_links: Vec<GrabbedLinkItem> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut root_title: Option<String> = None;
    let mut pages_scanned: u32 = 0;

    queue.push_back((normalized_root.clone(), 1));
    visited_pages.insert(normalized_root.clone());

    while let Some((page_url, cur_depth)) = queue.pop_front() {
        if pages_scanned as usize >= page_limit {
            break;
        }
        let mut resp = match client
            .get(&page_url)
            .header(
                reqwest::header::USER_AGENT,
                concat!("DropDock/", env!("CARGO_PKG_VERSION")),
            )
            .timeout(Duration::from_secs(20))
            .send()
            .await
        {
            Ok(r) => r,
            Err(err) => {
                warnings.push(format!("{page_url}: {err}"));
                continue;
            }
        };
        if !resp.status().is_success() {
            warnings.push(format!("{page_url}: HTTP {}", resp.status().as_u16()));
            continue;
        }
        let final_page_url = resp.url().to_string();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !content_type.is_empty()
            && !content_type.contains("text/html")
            && !content_type.contains("application/xhtml")
            && !content_type.contains("text/plain")
        {
            warnings.push(format!(
                "{final_page_url}: skipped non-HTML content ({content_type})"
            ));
            continue;
        }

        let mut buffer: Vec<u8> = Vec::with_capacity(64 * 1024);
        let mut read_failed = false;
        while buffer.len() < MAX_HTML_BYTES {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    let remaining = MAX_HTML_BYTES - buffer.len();
                    let take = chunk.len().min(remaining);
                    buffer.extend_from_slice(&chunk[..take]);
                    if take < chunk.len() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    warnings.push(format!("{final_page_url}: {err}"));
                    read_failed = true;
                    break;
                }
            }
        }
        if read_failed && buffer.is_empty() {
            continue;
        }
        let html = String::from_utf8_lossy(&buffer);
        if pages_scanned == 0 && crate::sources::is_http_index_of_html(&html) {
            return crate::sources::crawl_http_index_of(
                client,
                &final_page_url,
                depth,
                usize::from(max_pages),
            )
            .await;
        }
        pages_scanned += 1;

        let (title, extracted) = extract_links_from_html(&final_page_url, &html);
        if pages_scanned == 1 {
            root_title = title;
        }
        for item in extracted {
            if cur_depth < max_depth
                && looks_like_crawlable_html_page(&item, &root_origin)
                && visited_pages.len() < page_limit
                && visited_pages.insert(item.url.clone())
            {
                queue.push_back((item.url.clone(), cur_depth + 1));
            }
            if seen_links.insert(item.url.clone()) {
                all_links.push(item);
            }
        }
    }

    Ok(GrabPageResult {
        root_url: normalized_root,
        page_title: root_title,
        pages_scanned,
        links: all_links,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use axum::{Router, response::Html, routing::get};
    use tokio::net::TcpListener;

    use super::*;

    #[test]
    fn extracts_and_classifies_links_from_html_respecting_base_href_and_entities() {
        let html = r##"
          <html>
            <head>
              <title>Nightly Builds &amp; Releases</title>
              <base href="https://cdn.example.org/files/">
            </head>
            <body>
              <a href="dropdock-1.2.2-setup.exe">Windows Installer</a>
              <a href="/archives/source-bundle.tar.gz?token=a&amp;v=2">Source Tarball</a>
              <a href="javascript:void(0)">Ignore JS</a>
              <a href="#section">Ignore Anchor</a>
              <video src="../media/demo.mp4" poster="thumb.png"></video>
              <a href="dropdock-1.2.2-setup.exe">Duplicate</a>
            </body>
          </html>
        "##;

        let (title, links) =
            extract_links_from_html("https://example.org/downloads/index.html", html);
        assert_eq!(title.as_deref(), Some("Nightly Builds & Releases"));
        assert_eq!(links.len(), 4);

        let exe = links
            .iter()
            .find(|l| l.filename == "dropdock-1.2.2-setup.exe")
            .expect("exe");
        assert_eq!(
            exe.url,
            "https://cdn.example.org/files/dropdock-1.2.2-setup.exe"
        );
        assert_eq!(exe.category, Category::Applications);
        assert_eq!(exe.extension.as_deref(), Some("exe"));
        assert!(exe.is_direct_file);

        let tar = links
            .iter()
            .find(|l| l.filename == "source-bundle.tar.gz")
            .expect("tar");
        assert_eq!(
            tar.url,
            "https://cdn.example.org/archives/source-bundle.tar.gz?token=a&v=2"
        );
        assert_eq!(tar.category, Category::Compressed);
        assert!(tar.is_direct_file);

        let mp4 = links
            .iter()
            .find(|l| l.filename == "demo.mp4")
            .expect("mp4");
        assert_eq!(mp4.url, "https://cdn.example.org/media/demo.mp4");
        assert_eq!(mp4.source_kind, GrabbedLinkSource::Media);
        assert_eq!(mp4.category, Category::Media);
    }

    #[tokio::test]
    async fn crawls_depth_1_and_depth_2_same_origin_pages_over_http() {
        let app = Router::new()
            .route(
                "/",
                get(|| async {
                    Html(
                        r#"<html><head><title>Mirror Root</title></head><body>
                        <a href="/subpage">Subpage</a>
                        <a href="/top-archive.zip">Top Archive</a>
                        </body></html>"#,
                    )
                }),
            )
            .route(
                "/subpage",
                get(|| async {
                    Html(
                        r#"<html><head><title>Mirror Sub</title></head><body>
                        <a href="/nested-installer.msi">Installer MSI</a>
                        </body></html>"#,
                    )
                }),
            );

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server_handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let root_url = format!("http://{addr}/");

        let depth1 = grab_links_from_url(&client, &root_url, 1, 8)
            .await
            .expect("depth 1");
        assert_eq!(depth1.pages_scanned, 1);
        assert!(depth1.links.iter().any(|l| l.filename == "top-archive.zip"));
        assert!(
            !depth1
                .links
                .iter()
                .any(|l| l.filename == "nested-installer.msi")
        );

        let depth2 = grab_links_from_url(&client, &root_url, 2, 8)
            .await
            .expect("depth 2");
        assert_eq!(depth2.pages_scanned, 2);
        assert!(
            depth2
                .links
                .iter()
                .any(|l| l.filename == "nested-installer.msi")
        );

        server_handle.abort();
    }
}
