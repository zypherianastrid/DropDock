use std::time::Duration;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::EngineError;
use crate::settings::TorrentRssFeed;

/// Parsed entry from an RSS 2.0 or Atom torrent feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RssFeedEntry {
    pub guid: String,
    pub title: String,
    pub link: String,
    pub torrent_url: String,
    pub size_bytes: Option<u64>,
    pub published_at: Option<String>,
    pub matched_filter: bool,
}

fn extract_tag_text(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start_idx = block.find(&open)?;
    let after_open = &block[start_idx + open.len()..];
    let gt_offset = after_open.find('>')?;
    let content_start = start_idx + open.len() + gt_offset + 1;
    let end_idx = block[content_start..].find(&close)?;
    let raw = block[content_start..content_start + end_idx].trim();
    let cleaned = raw
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(raw)
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .trim()
        .to_owned();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn extract_attr(block: &str, tag: &str, attr: &str) -> Option<String> {
    let re = Regex::new(&format!(
        r#"(?is)<{tag}\b[^>]*?\b{attr}\s*=\s*(?:"([^"]*)"|'([^']*)')"#
    ))
    .ok()?;
    let caps = re.captures(block)?;
    caps.get(1)
        .or_else(|| caps.get(2))
        .map(|m| m.as_str().replace("&amp;", "&").trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Evaluates whether an RSS entry passes a feed's include/exclude regex and min/max size filters.
pub fn matches_rss_filter(entry: &RssFeedEntry, feed: &TorrentRssFeed) -> bool {
    if let Some(inc) = feed
        .include_regex
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Ok(re) = Regex::new(&format!("(?i){inc}"))
        && !re.is_match(&entry.title)
    {
        return false;
    }
    if let Some(exc) = feed
        .exclude_regex
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Ok(re) = Regex::new(&format!("(?i){exc}"))
        && re.is_match(&entry.title)
    {
        return false;
    }
    if let Some(min_b) = feed.min_size_bytes
        && let Some(sz) = entry.size_bytes
        && sz < min_b
    {
        return false;
    }
    if let Some(max_b) = feed.max_size_bytes
        && let Some(sz) = entry.size_bytes
        && sz > max_b
    {
        return false;
    }
    true
}

/// Parses RSS 2.0 `<item>` or Atom `<entry>` XML into `RssFeedEntry` records.
pub fn parse_rss_feed_xml(xml: &str, feed: &TorrentRssFeed) -> Vec<RssFeedEntry> {
    let item_re = Regex::new(r"(?is)<(item|entry)\b[^>]*>(.*?)</(?:item|entry)>").expect("valid rss regex");
    let mut out = Vec::new();
    for caps in item_re.captures_iter(xml) {
        let block = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let title = extract_tag_text(block, "title").unwrap_or_else(|| "Untitled Torrent".to_owned());
        let link = extract_tag_text(block, "link")
            .or_else(|| extract_attr(block, "link", "href"))
            .unwrap_or_default();
        let enclosure_url = extract_attr(block, "enclosure", "url");
        let enclosure_len = extract_attr(block, "enclosure", "length").and_then(|s| s.parse::<u64>().ok());
        let torrent_url = enclosure_url.unwrap_or_else(|| link.clone());
        if torrent_url.is_empty() {
            continue;
        }
        let guid = extract_tag_text(block, "guid")
            .or_else(|| extract_tag_text(block, "id"))
            .unwrap_or_else(|| torrent_url.clone());
        let published_at = extract_tag_text(block, "pubDate")
            .or_else(|| extract_tag_text(block, "published"))
            .or_else(|| extract_tag_text(block, "updated"));

        let mut entry = RssFeedEntry {
            guid,
            title,
            link,
            torrent_url,
            size_bytes: enclosure_len,
            published_at,
            matched_filter: false,
        };
        entry.matched_filter = matches_rss_filter(&entry, feed);
        out.push(entry);
    }
    out
}

/// Fetches and parses a torrent RSS/Atom feed URL and evaluates its filtering rules.
pub async fn fetch_rss_feed(feed: &TorrentRssFeed) -> Result<Vec<RssFeedEntry>, EngineError> {
    let valid_url = crate::validate_http_url(&feed.url)?;
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("DropDock/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|err| EngineError::Io(err.to_string()))?;

    let resp = client
        .get(&valid_url)
        .send()
        .await
        .map_err(|err| EngineError::Io(format!("RSS fetch failed: {err}")))?;
    if !resp.status().is_success() {
        return Err(EngineError::Io(format!(
            "RSS feed returned HTTP {}",
            resp.status().as_u16()
        )));
    }
    let body = resp
        .text()
        .await
        .map_err(|err| EngineError::Io(format!("RSS read failed: {err}")))?;
    Ok(parse_rss_feed_xml(&body, feed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rss_xml_and_applies_include_exclude_and_size_filters() {
        let feed = TorrentRssFeed {
            id: "rss-1".to_owned(),
            name: "Linux ISOs".to_owned(),
            url: "https://tracker.example.org/rss.xml".to_owned(),
            enabled: true,
            auto_download: true,
            include_regex: Some("1080p|Ubuntu".to_owned()),
            exclude_regex: Some("CAM|Beta".to_owned()),
            min_size_bytes: Some(1_000_000),
            max_size_bytes: None,
            last_checked_at: None,
            seen_guids: Vec::new(),
        };
        let xml = r#"
        <rss version="2.0"><channel>
          <item>
            <title>Ubuntu 24.04 LTS x64</title>
            <guid>g1</guid>
            <enclosure url="magnet:?xt=urn:btih:1111111111111111111111111111111111111111" length="2500000" type="application/x-bittorrent" />
          </item>
          <item>
            <title>Ubuntu 24.04 Beta</title>
            <guid>g2</guid>
            <enclosure url="magnet:?xt=urn:btih:2222222222222222222222222222222222222222" length="2500000" type="application/x-bittorrent" />
          </item>
          <item>
            <title>Tiny 1080p Sample</title>
            <guid>g3</guid>
            <enclosure url="https://tracker.example.org/sample.torrent" length="50000" type="application/x-bittorrent" />
          </item>
        </channel></rss>
        "#;
        let entries = parse_rss_feed_xml(xml, &feed);
        assert_eq!(entries.len(), 3);
        assert!(entries[0].matched_filter);
        assert!(!entries[1].matched_filter);
        assert!(!entries[2].matched_filter);
    }
}
