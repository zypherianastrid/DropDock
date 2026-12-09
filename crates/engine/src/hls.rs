//! Lightweight native HLS (`.m3u8`) playlist parser & concurrent segment fetcher for DropDock.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use reqwest::Client;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::EngineError;
use crate::filename::to_windows_long_path;
use crate::limiter::SpeedLimitCoordinator;
use crate::probe::{RequestHeaders, apply_request_headers};

/// Parsed HLS stream plan resolved from either a Master or Media playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HlsManifestKind {
    Master { best_variant_url: String },
    Media(HlsMediaPlan),
}

/// Concrete ordered segment download plan for an HLS Media playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsMediaPlan {
    pub init_segment_url: Option<String>,
    pub segment_urls: Vec<String>,
    pub is_fmp4: bool,
    pub is_live: bool,
}

/// Returns true when the URL path or MIME Content-Type identifies an HLS `.m3u8` playlist.
pub fn is_hls_playlist_target(url: &str, content_type: Option<&str>) -> bool {
    if let Ok(parsed) = Url::parse(url)
        && parsed.pathname_lowercase().ends_with(".m3u8")
    {
        return true;
    }
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("application/vnd.apple.mpegurl")
            || lower.contains("application/x-mpegurl")
        {
            return true;
        }
    }
    false
}

trait UrlPathLower {
    fn pathname_lowercase(&self) -> String;
}

impl UrlPathLower for Url {
    fn pathname_lowercase(&self) -> String {
        self.path().to_ascii_lowercase()
    }
}

/// Replaces `.m3u8` (or missing video extension) with `.ts` or `.mp4` (for fMP4 `#EXT-X-MAP`).
pub fn rewrite_hls_output_filename(filename: &str, is_fmp4: bool) -> String {
    let target_ext = if is_fmp4 { "mp4" } else { "ts" };
    let trimmed = filename.trim();
    if trimmed.is_empty() || trimmed == "pending_download" {
        return format!("stream.{target_ext}");
    }
    if let Some(stem) = trimmed.strip_suffix(".m3u8").or_else(|| {
        trimmed
            .rsplit_once('.')
            .filter(|(_, ext)| ext.eq_ignore_ascii_case("m3u8"))
            .map(|(s, _)| s)
    }) {
        return format!("{stem}.{target_ext}");
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".mp4") || lower.ends_with(".ts") || lower.ends_with(".mkv") {
        return trimmed.to_owned();
    }
    format!("{trimmed}.{target_ext}")
}

fn resolve_uri(base: &Url, rel: &str) -> Result<String, EngineError> {
    base.join(rel.trim())
        .map(|u| u.to_string())
        .map_err(|err| EngineError::InvalidInput(format!("invalid HLS URI `{rel}`: {err}")))
}

fn extract_quoted_uri_attr(line: &str) -> Option<String> {
    let idx = line.find("URI=")?;
    let rest = line[idx + 4..].trim_start();
    if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"')?;
        return Some(after_quote[..end].to_owned());
    }
    let end = rest.find(',').unwrap_or(rest.len());
    Some(rest[..end].trim().to_owned())
}

fn parse_bandwidth_attr(line: &str) -> u64 {
    let attrs = line.strip_prefix("#EXT-X-STREAM-INF:").unwrap_or(line);
    for part in attrs.split(',') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("BANDWIDTH=")
            && let Ok(bw) = val.trim().parse::<u64>()
        {
            return bw;
        }
    }
    0
}

/// Parses an HLS Master or Media playlist into either the highest-bitrate variant or ordered segment URLs.
pub fn parse_hls_manifest(
    playlist_text: &str,
    base_url_str: &str,
) -> Result<HlsManifestKind, EngineError> {
    let base_url = Url::parse(base_url_str)
        .map_err(|err| EngineError::InvalidInput(format!("invalid HLS playlist URL: {err}")))?;
    let upper = playlist_text.to_ascii_uppercase();
    if upper.contains("METHOD=SAMPLE-AES") || upper.contains("FAIRPLAY") {
        return Err(EngineError::InvalidInput(
            "HLS stream uses SAMPLE-AES / FairPlay DRM and cannot be decrypted".to_owned(),
        ));
    }
    if upper.contains("METHOD=AES-128") {
        return Err(EngineError::InvalidInput(
            "HLS stream uses AES-128 segment encryption (unsupported in native HTTP mode)"
                .to_owned(),
        ));
    }

    let lines: Vec<&str> = playlist_text.lines().map(str::trim).collect();
    if lines.iter().any(|l| l.starts_with("#EXT-X-STREAM-INF:")) {
        let mut best_bw: u64 = 0;
        let mut best_uri: Option<String> = None;
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];
            if line.starts_with("#EXT-X-STREAM-INF:") {
                let bw = parse_bandwidth_attr(line);
                let mut j = i + 1;
                while j < lines.len() {
                    let cand = lines[j];
                    if !cand.is_empty() && !cand.starts_with('#') {
                        if best_uri.is_none() || bw > best_bw {
                            best_bw = bw;
                            best_uri = Some(resolve_uri(&base_url, cand)?);
                        }
                        i = j;
                        break;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
        if let Some(variant) = best_uri {
            return Ok(HlsManifestKind::Master {
                best_variant_url: variant,
            });
        }
        return Err(EngineError::InvalidInput(
            "HLS master playlist contained no playable variant URLs".to_owned(),
        ));
    }

    let mut init_segment_url: Option<String> = None;
    let mut segment_urls = Vec::new();
    for line in &lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXT-X-MAP:") {
            if let Some(uri) = extract_quoted_uri_attr(line) {
                init_segment_url = Some(resolve_uri(&base_url, &uri)?);
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        segment_urls.push(resolve_uri(&base_url, line)?);
    }

    if segment_urls.is_empty() {
        return Err(EngineError::InvalidInput(
            "HLS playlist contained no media segments".to_owned(),
        ));
    }

    let is_fmp4 = init_segment_url.is_some();
    let is_live = !upper.contains("#EXT-X-ENDLIST");
    Ok(HlsManifestKind::Media(HlsMediaPlan {
        init_segment_url,
        segment_urls,
        is_fmp4,
        is_live,
    }))
}

/// Resolves master playlist indirection (up to 3 hops) and downloads all segments sequentially into `part_path`.
#[allow(clippy::too_many_arguments)]
pub async fn download_hls_to_part_file(
    download_id: &str,
    client: &Client,
    playlist_url: &str,
    headers: &RequestHeaders,
    part_path: &std::path::Path,
    concurrency: u8,
    limiter: &SpeedLimitCoordinator,
    cancel: &CancellationToken,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(String, u64, bool), EngineError> {
    let mut active_url = playlist_url.to_owned();
    let mut resolved_plan: Option<HlsMediaPlan> = None;

    for _hop in 0..3 {
        if cancel.is_cancelled() {
            return Err(EngineError::Conflict("transfer cancelled".to_owned()));
        }
        let resp = apply_request_headers(
            client.get(&active_url).timeout(Duration::from_secs(20)),
            headers,
        )
        .send()
        .await
        .map_err(|err| EngineError::Io(format!("failed fetching HLS playlist: {err}")))?;

        if !resp.status().is_success() {
            return Err(EngineError::Io(format!(
                "HLS playlist returned HTTP {}",
                resp.status().as_u16()
            )));
        }
        let final_url = resp.url().to_string();
        let body = resp
            .text()
            .await
            .map_err(|err| EngineError::Io(format!("failed reading HLS playlist: {err}")))?;

        match parse_hls_manifest(&body, &final_url)? {
            HlsManifestKind::Master { best_variant_url } => {
                active_url = best_variant_url;
            }
            HlsManifestKind::Media(plan) => {
                active_url = final_url;
                resolved_plan = Some(plan);
                break;
            }
        }
    }

    let plan = resolved_plan.ok_or_else(|| {
        EngineError::InvalidInput("HLS playlist exceeded maximum master redirects".to_owned())
    })?;

    let mut fetch_list = Vec::with_capacity(plan.segment_urls.len() + 1);
    if let Some(ref init_url) = plan.init_segment_url {
        fetch_list.push(init_url.clone());
    }
    fetch_list.extend(plan.segment_urls.iter().cloned());

    let total_segments = fetch_list.len();
    let max_conc = usize::from(concurrency.clamp(1, 16));
    let semaphore = Arc::new(Semaphore::new(max_conc));
    let bytes_counter = Arc::new(AtomicU64::new(0));

    let long_part = to_windows_long_path(part_path);
    if let Some(parent) = long_part.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| EngineError::Io(e.to_string()))?;
    }
    let file = tokio::fs::File::create(&long_part)
        .await
        .map_err(|e| EngineError::Io(e.to_string()))?;
    let mut writer = BufWriter::new(file);

    let mut next_write_idx: usize = 0;
    let mut ready_chunks: Vec<Option<Vec<u8>>> = vec![None; total_segments];
    let mut join_set: JoinSet<Result<(usize, Vec<u8>), EngineError>> = JoinSet::new();

    for (idx, seg_url) in fetch_list.into_iter().enumerate() {
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| EngineError::Conflict("HLS semaphore closed".to_owned()))?;
        let c = client.clone();
        let h = headers.clone();
        let lim = limiter.clone();
        let dl_id = download_id.to_owned();
        let tok = cancel.child_token();
        let counter = bytes_counter.clone();

        join_set.spawn(async move {
            let _permit = permit;
            for attempt in 0..3 {
                if tok.is_cancelled() {
                    return Err(EngineError::Conflict("transfer cancelled".to_owned()));
                }
                let res =
                    apply_request_headers(c.get(&seg_url).timeout(Duration::from_secs(30)), &h)
                        .send()
                        .await;

                match res {
                    Ok(resp) if resp.status().is_success() => {
                        let bytes = resp
                            .bytes()
                            .await
                            .map_err(|e| EngineError::Io(e.to_string()))?;
                        let len = bytes.len() as u64;
                        if len > 0 {
                            if !lim.acquire_for(&dl_id, bytes.len(), &tok).await {
                                return Err(EngineError::Conflict("transfer cancelled".to_owned()));
                            }
                            counter.fetch_add(len, Ordering::Relaxed);
                        }
                        return Ok((idx, bytes.to_vec()));
                    }
                    Ok(resp)
                        if attempt < 2
                            && (resp.status().is_server_error()
                                || resp.status().as_u16() == 429) =>
                    {
                        tokio::time::sleep(Duration::from_millis(250 * (attempt + 1))).await;
                    }
                    Ok(resp) => {
                        return Err(EngineError::Io(format!(
                            "HLS segment {idx} returned HTTP {}",
                            resp.status().as_u16()
                        )));
                    }
                    Err(err) if attempt < 2 => {
                        let _ = err;
                        tokio::time::sleep(Duration::from_millis(250 * (attempt + 1))).await;
                    }
                    Err(err) => {
                        return Err(EngineError::Io(format!("HLS segment {idx} failed: {err}")));
                    }
                }
            }
            Err(EngineError::Io(format!(
                "HLS segment {idx} exhausted retries"
            )))
        });
    }

    let started = Instant::now();
    let mut written_total: u64 = 0;

    while let Some(res) = join_set.join_next().await {
        let (idx, chunk) = res.map_err(|err| EngineError::Io(err.to_string()))??;
        if idx < ready_chunks.len() {
            ready_chunks[idx] = Some(chunk);
        }
        while next_write_idx < ready_chunks.len() {
            let Some(data) = ready_chunks[next_write_idx].take() else {
                break;
            };
            writer
                .write_all(&data)
                .await
                .map_err(|e| EngineError::Io(e.to_string()))?;
            written_total = written_total.saturating_add(data.len() as u64);
            next_write_idx += 1;
        }
        let elapsed_secs = started.elapsed().as_secs_f64().max(0.1);
        let current_downloaded = bytes_counter.load(Ordering::Relaxed).max(written_total);
        let speed = (current_downloaded as f64 / elapsed_secs) as u64;
        on_progress(current_downloaded, speed);
    }

    writer
        .flush()
        .await
        .map_err(|e| EngineError::Io(e.to_string()))?;
    drop(writer);

    Ok((active_url, written_total, plan.is_fmp4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_hls_targets_and_rewrites_filenames() {
        assert!(is_hls_playlist_target(
            "https://cdn.example.com/hls/master.m3u8?token=abc",
            None
        ));
        assert!(is_hls_playlist_target(
            "https://cdn.example.com/stream",
            Some("application/vnd.apple.mpegurl")
        ));
        assert!(!is_hls_playlist_target(
            "https://cdn.example.com/video.mp4",
            Some("video/mp4")
        ));

        assert_eq!(
            rewrite_hls_output_filename("Anime Episode 1.m3u8", false),
            "Anime Episode 1.ts"
        );
        assert_eq!(
            rewrite_hls_output_filename("Anime Episode 1.m3u8", true),
            "Anime Episode 1.mp4"
        );
    }

    #[test]
    fn parses_master_and_media_hls_playlists_cleanly() {
        let master = "\
#EXTM3U
#EXT-X-STREAM-INF:BANDWIDTH=1200000,RESOLUTION=1280x720
720p/index.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=3200000,RESOLUTION=1920x1080
1080p/index.m3u8
";
        let kind = parse_hls_manifest(master, "https://cdn.example.com/v/master.m3u8")
            .expect("master parses");
        assert_eq!(
            kind,
            HlsManifestKind::Master {
                best_variant_url: "https://cdn.example.com/v/1080p/index.m3u8".to_owned()
            }
        );

        let media = "\
#EXTM3U
#EXT-X-MAP:URI=\"init.mp4\"
#EXTINF:4.0,
seg-01.m4s
#EXTINF:4.0,
seg-02.m4s
#EXT-X-ENDLIST
";
        let mkind = parse_hls_manifest(media, "https://cdn.example.com/v/1080p/index.m3u8")
            .expect("media parses");
        assert_eq!(
            mkind,
            HlsManifestKind::Media(HlsMediaPlan {
                init_segment_url: Some("https://cdn.example.com/v/1080p/init.mp4".to_owned()),
                segment_urls: vec![
                    "https://cdn.example.com/v/1080p/seg-01.m4s".to_owned(),
                    "https://cdn.example.com/v/1080p/seg-02.m4s".to_owned(),
                ],
                is_fmp4: true,
                is_live: false,
            })
        );
    }
}
