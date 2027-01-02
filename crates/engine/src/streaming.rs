use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use aes::Aes128;
use cbc::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
use reqwest::Client;
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::EngineError;
use crate::limiter::SpeedLimitCoordinator;
use crate::probe::{RequestHeaders, apply_request_headers};

type Aes128CbcDec = cbc::Decryptor<Aes128>;

/// Detected native streaming manifest format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeStreamKind {
    Hls,
    Dash,
}

/// Returns `Some(NativeStreamKind::Hls)` for `.m3u8` URLs or `Some(NativeStreamKind::Dash)` for `.mpd` URLs.
pub fn detect_native_stream_kind(raw_url: &str) -> Option<NativeStreamKind> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let path = parsed.path().to_ascii_lowercase();
    if path.ends_with(".m3u8") || path.ends_with(".m3u") {
        Some(NativeStreamKind::Hls)
    } else if path.ends_with(".mpd") {
        Some(NativeStreamKind::Dash)
    } else {
        None
    }
}

/// Returns true if `raw_url` points directly to a native HLS or DASH manifest.
pub fn is_native_stream_url(raw_url: &str) -> bool {
    detect_native_stream_kind(raw_url).is_some()
}

/// Returns true when a Content-Type header identifies an HLS or DASH manifest.
pub fn detect_stream_kind_from_content_type(content_type: Option<&str>) -> Option<NativeStreamKind> {
    let ct = content_type?.to_ascii_lowercase();
    if ct.contains("application/vnd.apple.mpegurl")
        || ct.contains("application/x-mpegurl")
        || ct.contains("audio/mpegurl")
    {
        Some(NativeStreamKind::Hls)
    } else if ct.contains("application/dash+xml") {
        Some(NativeStreamKind::Dash)
    } else {
        None
    }
}

/// Encryption metadata for an HLS media segment (`#EXT-X-KEY:METHOD=AES-128`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsKeySpec {
    pub key_url: String,
    pub iv: Option<[u8; 16]>,
}

/// A single ordered media segment in a resolved HLS or DASH stream plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamSegment {
    pub index: u64,
    pub url: String,
    pub key: Option<HlsKeySpec>,
    pub media_sequence: u64,
}

/// Resolved playlist/manifest ready for parallel segmented download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamPlan {
    pub kind: NativeStreamKind,
    pub init_url: Option<String>,
    pub segments: Vec<StreamSegment>,
}

/// Summary returned after completing a native HLS or DASH transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamDownloadReport {
    pub kind: NativeStreamKind,
    pub segments_downloaded: usize,
    pub bytes_written: u64,
}

fn parse_attr_list(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut rest = raw.trim();
    while !rest.is_empty() {
        let Some(eq_idx) = rest.find('=') else {
            break;
        };
        let key = rest[..eq_idx].trim().to_ascii_uppercase();
        rest = rest[eq_idx + 1..].trim_start();
        let val = if let Some(after_quote) = rest.strip_prefix('"') {
            if let Some(end_q) = after_quote.find('"') {
                let v = after_quote[..end_q].to_owned();
                rest = after_quote[end_q + 1..].trim_start();
                if let Some(after_comma) = rest.strip_prefix(',') {
                    rest = after_comma.trim_start();
                }
                v
            } else {
                let v = after_quote.to_owned();
                rest = "";
                v
            }
        } else if let Some(comma) = rest.find(',') {
            let v = rest[..comma].trim().to_owned();
            rest = rest[comma + 1..].trim_start();
            v
        } else {
            let v = rest.trim().to_owned();
            rest = "";
            v
        };
        map.insert(key, val);
    }
    map
}

fn resolve_url(base: &Url, reference: &str) -> Result<String, EngineError> {
    let trimmed = reference.trim();
    if let Ok(abs) = Url::parse(trimmed) {
        return Ok(abs.to_string());
    }
    base.join(trimmed)
        .map(|u| u.to_string())
        .map_err(|e| EngineError::InvalidInput(format!("invalid stream URL '{trimmed}': {e}")))
}

fn parse_hex_iv(raw: &str) -> Option<[u8; 16]> {
    let stripped = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))?;
    if stripped.len() > 32 {
        return None;
    }
    let padded = format!("{stripped:0>32}");
    let decoded = hex::decode(padded).ok()?;
    decoded.try_into().ok()
}

/// Derives the AES-128-CBC initialization vector for an HLS segment per RFC 8216 §5.2.
pub fn hls_segment_iv(key: &HlsKeySpec, media_sequence: u64) -> [u8; 16] {
    if let Some(explicit) = key.iv {
        return explicit;
    }
    let mut iv = [0u8; 16];
    iv[8..16].copy_from_slice(&media_sequence.to_be_bytes());
    iv
}

/// Decrypts an AES-128-CBC PKCS7-padded HLS segment buffer in memory.
pub fn decrypt_aes128_cbc(
    ciphertext: &[u8],
    key: &[u8; 16],
    iv: &[u8; 16],
) -> Result<Vec<u8>, EngineError> {
    if ciphertext.is_empty() {
        return Ok(Vec::new());
    }
    let mut buf = ciphertext.to_vec();
    let plain = Aes128CbcDec::new(key.into(), iv.into())
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|e| EngineError::Io(format!("HLS AES-128 decryption failed: {e}")))?;
    Ok(plain.to_vec())
}

/// Picks the highest-bandwidth variant URL from an HLS master playlist, if `manifest` is a master playlist.
pub fn select_hls_master_variant(base_url: &str, manifest: &str) -> Result<Option<String>, EngineError> {
    if !manifest.contains("#EXT-X-STREAM-INF") {
        return Ok(None);
    }
    let base = Url::parse(base_url)
        .map_err(|e| EngineError::InvalidInput(format!("invalid HLS URL: {e}")))?;
    let mut best_bw: u64 = 0;
    let mut best_url: Option<String> = None;
    let mut pending_bw: Option<u64> = None;

    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(attrs_raw) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let attrs = parse_attr_list(attrs_raw);
            let bw = attrs
                .get("AVERAGE-BANDWIDTH")
                .or_else(|| attrs.get("BANDWIDTH"))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            pending_bw = Some(bw);
        } else if !line.starts_with('#')
            && let Some(bw) = pending_bw.take()
        {
            let resolved = resolve_url(&base, line)?;
            if best_url.is_none() || bw >= best_bw {
                best_bw = bw;
                best_url = Some(resolved);
            }
        }
    }
    Ok(best_url)
}

/// Parses an HLS media playlist (`.m3u8`) into a `StreamPlan` supporting `#EXT-X-MAP` and `AES-128`.
pub fn parse_hls_media_playlist(base_url: &str, manifest: &str) -> Result<StreamPlan, EngineError> {
    let base = Url::parse(base_url)
        .map_err(|e| EngineError::InvalidInput(format!("invalid HLS URL: {e}")))?;
    let mut init_url: Option<String> = None;
    let mut current_key: Option<HlsKeySpec> = None;
    let mut media_seq: u64 = 0;
    let mut next_index: u64 = 0;
    let mut segments = Vec::new();

    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(seq_str) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            if let Ok(parsed) = seq_str.trim().parse::<u64>() {
                media_seq = parsed;
            }
        } else if let Some(map_raw) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_attr_list(map_raw);
            if let Some(uri) = attrs.get("URI") {
                init_url = Some(resolve_url(&base, uri)?);
            }
        } else if let Some(key_raw) = line.strip_prefix("#EXT-X-KEY:") {
            let attrs = parse_attr_list(key_raw);
            let method = attrs
                .get("METHOD")
                .map(|m| m.to_ascii_uppercase())
                .unwrap_or_default();
            match method.as_str() {
                "NONE" => current_key = None,
                "AES-128" => {
                    let uri = attrs.get("URI").ok_or_else(|| {
                        EngineError::Io("HLS AES-128 key tag missing URI attribute".to_owned())
                    })?;
                    let key_url = resolve_url(&base, uri)?;
                    let iv = attrs.get("IV").and_then(|v| parse_hex_iv(v));
                    current_key = Some(HlsKeySpec { key_url, iv });
                }
                other => {
                    return Err(EngineError::Io(format!(
                        "Unsupported HLS encryption method '{other}' (supported: NONE, AES-128)"
                    )));
                }
            }
        } else if !line.starts_with('#') {
            let url = resolve_url(&base, line)?;
            segments.push(StreamSegment {
                index: next_index,
                url,
                key: current_key.clone(),
                media_sequence: media_seq,
            });
            next_index += 1;
            media_seq += 1;
        }
    }

    if segments.is_empty() {
        return Err(EngineError::Io(
            "HLS playlist contains no downloadable media segments".to_owned(),
        ));
    }

    Ok(StreamPlan {
        kind: NativeStreamKind::Hls,
        init_url,
        segments,
    })
}

fn xml_attr(tag: &str, name: &str) -> Option<String> {
    let double_pat = format!("{name}=\"");
    if let Some(idx) = tag.find(&double_pat) {
        let rest = &tag[idx + double_pat.len()..];
        if let Some(end) = rest.find('"') {
            return Some(rest[..end].to_owned());
        }
    }
    let single_pat = format!("{name}='");
    if let Some(idx) = tag.find(&single_pat) {
        let rest = &tag[idx + single_pat.len()..];
        if let Some(end) = rest.find('\'') {
            return Some(rest[..end].to_owned());
        }
    }
    None
}

fn extract_tag_body<'a>(xml: &'a str, tag_name: &str) -> Option<&'a str> {
    let open = format!("<{tag_name}");
    let start = xml.find(&open)?;
    let after_open = xml[start..].find('>')? + start + 1;
    let close = format!("</{tag_name}>");
    let end = xml[after_open..].find(&close)? + after_open;
    Some(&xml[after_open..end])
}

fn substitute_dash_template(
    template: &str,
    rep_id: &str,
    bandwidth: u64,
    number: u64,
    time: u64,
) -> String {
    let mut out = template
        .replace("$RepresentationID$", rep_id)
        .replace("$Bandwidth$", &bandwidth.to_string())
        .replace("$Time$", &time.to_string());
    // Support both `$Number$` and printf-style `$Number%04d$`
    while let Some(pos) = out.find("$Number") {
        let after = &out[pos + "$Number".len()..];
        let Some(end_dollar) = after.find('$') else {
            break;
        };
        let fmt = &after[..end_dollar];
        let replacement = if fmt.is_empty() {
            number.to_string()
        } else if let Some(inner) = fmt.strip_prefix('%').and_then(|s| s.strip_suffix('d')) {
            let width = inner.trim_start_matches('0').parse::<usize>().unwrap_or(0);
            if inner.starts_with('0') && width > 0 {
                format!("{number:0width$}")
            } else {
                number.to_string()
            }
        } else {
            number.to_string()
        };
        out.replace_range(pos..pos + "$Number".len() + end_dollar + 1, &replacement);
    }
    out
}

/// Parses a DASH manifest (`.mpd`) picking the highest-bandwidth video (or first available)
/// Representation and supporting `SegmentTemplate` (with optional `SegmentTimeline`), `SegmentList`,
/// and `BaseURL` single-segment streams.
pub fn parse_dash_manifest(base_url: &str, mpd: &str) -> Result<StreamPlan, EngineError> {
    let base = Url::parse(base_url)
        .map_err(|e| EngineError::InvalidInput(format!("invalid DASH URL: {e}")))?;

    let mpd_base = extract_tag_body(mpd, "BaseURL")
        .map(|s| resolve_url(&base, s.trim()))
        .transpose()?
        .unwrap_or_else(|| base.to_string());
    let mpd_base_url = Url::parse(&mpd_base).unwrap_or_else(|_| base.clone());

    // Find all `<Representation ...>...</Representation>` blocks and pick highest bandwidth.
    let mut best_bw: u64 = 0;
    let mut best_block: Option<(&str, &str)> = None; // (open_tag, body)
    let mut cursor = 0;
    while let Some(rel_start) = mpd[cursor..].find("<Representation") {
        let start = cursor + rel_start;
        let Some(tag_end_rel) = mpd[start..].find('>') else {
            break;
        };
        let open_tag = &mpd[start..start + tag_end_rel + 1];
        let bw = xml_attr(open_tag, "bandwidth")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let body = if open_tag.ends_with("/>") {
            ""
        } else {
            let after_open = start + tag_end_rel + 1;
            let Some(close_rel) = mpd[after_open..].find("</Representation>") else {
                break;
            };
            cursor = after_open + close_rel + "</Representation>".len();
            &mpd[after_open..after_open + close_rel]
        };
        if open_tag.ends_with("/>") {
            cursor = start + tag_end_rel + 1;
        }
        if best_block.is_none() || bw >= best_bw {
            best_bw = bw;
            best_block = Some((open_tag, body));
        }
    }

    let (rep_tag, rep_body) = best_block.ok_or_else(|| {
        EngineError::Io("DASH manifest contains no <Representation> elements".to_owned())
    })?;
    let rep_id = xml_attr(rep_tag, "id").unwrap_or_else(|| "0".to_owned());

    // Look for SegmentTemplate inside the Representation first, then fall back to manifest-level.
    let tmpl_scope = if rep_body.contains("<SegmentTemplate") {
        rep_body
    } else {
        mpd
    };

    if let Some(st_pos) = tmpl_scope.find("<SegmentTemplate") {
        let st_rest = &tmpl_scope[st_pos..];
        let st_end = st_rest.find('>').unwrap_or(st_rest.len());
        let st_tag = &st_rest[..st_end + 1];
        let init_url = xml_attr(st_tag, "initialization")
            .map(|tpl| substitute_dash_template(&tpl, &rep_id, best_bw, 0, 0))
            .map(|u| resolve_url(&mpd_base_url, &u))
            .transpose()?;
        let media_tpl = xml_attr(st_tag, "media").ok_or_else(|| {
            EngineError::Io("DASH SegmentTemplate missing media attribute".to_owned())
        })?;
        let start_number = xml_attr(st_tag, "startNumber")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1);

        let mut segments = Vec::new();
        if let Some(tl_body) = extract_tag_body(st_rest, "SegmentTimeline") {
            let mut cur_time: u64 = 0;
            let mut seg_num = start_number;
            let mut s_pos = 0;
            while let Some(s_rel) = tl_body[s_pos..].find("<S") {
                let abs = s_pos + s_rel;
                let end = tl_body[abs..].find('>').map_or(tl_body.len(), |e| abs + e + 1);
                let s_tag = &tl_body[abs..end];
                if let Some(t) = xml_attr(s_tag, "t").and_then(|v| v.parse::<u64>().ok()) {
                    cur_time = t;
                }
                let dur = xml_attr(s_tag, "d")
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0);
                let repeat = xml_attr(s_tag, "r")
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or(0)
                    .max(0) as u64;
                for _ in 0..=repeat {
                    let rel = substitute_dash_template(&media_tpl, &rep_id, best_bw, seg_num, cur_time);
                    segments.push(StreamSegment {
                        index: segments.len() as u64,
                        url: resolve_url(&mpd_base_url, &rel)?,
                        key: None,
                        media_sequence: seg_num,
                    });
                    cur_time = cur_time.saturating_add(dur);
                    seg_num += 1;
                }
                s_pos = end;
            }
        } else {
            let end_number = xml_attr(st_tag, "endNumber").and_then(|v| v.parse::<u64>().ok());
            if let Some(end_num) = end_number {
                for seg_num in start_number..=end_num {
                    let rel = substitute_dash_template(&media_tpl, &rep_id, best_bw, seg_num, 0);
                    segments.push(StreamSegment {
                        index: segments.len() as u64,
                        url: resolve_url(&mpd_base_url, &rel)?,
                        key: None,
                        media_sequence: seg_num,
                    });
                }
            }
        }

        if !segments.is_empty() {
            return Ok(StreamPlan {
                kind: NativeStreamKind::Dash,
                init_url,
                segments,
            });
        }
    }

    // Fallback: SegmentList
    if let Some(list_body) = extract_tag_body(rep_body, "SegmentList")
        .or_else(|| extract_tag_body(mpd, "SegmentList"))
    {
        let init_url = list_body
            .find("<Initialization")
            .and_then(|p| {
                let tag_end = list_body[p..].find('>')? + p + 1;
                xml_attr(&list_body[p..tag_end], "sourceURL")
            })
            .map(|u| resolve_url(&mpd_base_url, &u))
            .transpose()?;
        let mut segments = Vec::new();
        let mut pos = 0;
        while let Some(rel) = list_body[pos..].find("<SegmentURL") {
            let abs = pos + rel;
            let end = list_body[abs..].find('>').map_or(list_body.len(), |e| abs + e + 1);
            if let Some(media) = xml_attr(&list_body[abs..end], "media") {
                segments.push(StreamSegment {
                    index: segments.len() as u64,
                    url: resolve_url(&mpd_base_url, &media)?,
                    key: None,
                    media_sequence: segments.len() as u64,
                });
            }
            pos = end;
        }
        if !segments.is_empty() {
            return Ok(StreamPlan {
                kind: NativeStreamKind::Dash,
                init_url,
                segments,
            });
        }
    }

    // Fallback: BaseURL inside Representation (single-file SegmentBase)
    if let Some(rep_base) = extract_tag_body(rep_body, "BaseURL") {
        let seg_url = resolve_url(&mpd_base_url, rep_base.trim())?;
        return Ok(StreamPlan {
            kind: NativeStreamKind::Dash,
            init_url: None,
            segments: vec![StreamSegment {
                index: 0,
                url: seg_url,
                key: None,
                media_sequence: 0,
            }],
        });
    }

    Err(EngineError::Io(
        "DASH manifest contains no supported segment definitions".to_owned(),
    ))
}

async fn fetch_bytes(
    client: &Client,
    url: &str,
    headers: &RequestHeaders,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, EngineError> {
    let req = apply_request_headers(client.get(url), headers);
    let resp = tokio::select! {
        _ = cancel.cancelled() => return Err(EngineError::Io("cancelled".to_owned())),
        res = req.send() => res.map_err(|e| EngineError::Io(format!("stream fetch failed for {url}: {e}")))?,
    };
    if !resp.status().is_success() {
        return Err(EngineError::Io(format!(
            "stream fetch HTTP {} for {url}",
            resp.status().as_u16()
        )));
    }
    tokio::select! {
        _ = cancel.cancelled() => Err(EngineError::Io("cancelled".to_owned())),
        bytes = resp.bytes() => bytes
            .map(|b| b.to_vec())
            .map_err(|e| EngineError::Io(format!("stream body read failed for {url}: {e}"))),
    }
}

/// Resolves and downloads an HLS (`.m3u8`) or DASH (`.mpd`) stream natively in Rust using parallel
/// segment workers, optional AES-128-CBC decryption, and ordered assembly into `output_path`.
pub async fn download_native_stream<F>(
    download_id: &str,
    client: &Client,
    manifest_url: &str,
    headers: &RequestHeaders,
    output_path: &Path,
    max_concurrency: u8,
    limiter: Option<&SpeedLimitCoordinator>,
    cancel: &CancellationToken,
    mut on_progress: F,
) -> Result<StreamDownloadReport, EngineError>
where
    F: FnMut(u64, usize, usize) + Send,
{
    let initial_kind = detect_native_stream_kind(manifest_url)
        .ok_or_else(|| EngineError::InvalidInput(format!("not an HLS or DASH URL: {manifest_url}")))?;

    let mut active_url = manifest_url.to_owned();
    let raw_manifest_bytes = fetch_bytes(client, &active_url, headers, cancel).await?;
    let mut manifest_text = String::from_utf8_lossy(&raw_manifest_bytes).into_owned();

    let plan = match initial_kind {
        NativeStreamKind::Hls => {
            if let Some(variant_url) = select_hls_master_variant(&active_url, &manifest_text)? {
                active_url = variant_url;
                let variant_bytes = fetch_bytes(client, &active_url, headers, cancel).await?;
                manifest_text = String::from_utf8_lossy(&variant_bytes).into_owned();
            }
            parse_hls_media_playlist(&active_url, &manifest_text)?
        }
        NativeStreamKind::Dash => parse_dash_manifest(&active_url, &manifest_text)?,
    };

    let total_segments = plan.segments.len();
    let init_bytes = if let Some(ref init_url) = plan.init_url {
        Some(fetch_bytes(client, init_url, headers, cancel).await?)
    } else {
        None
    };

    // Pre-fetch unique AES-128 keys once so segments never hammer the key server.
    let mut key_cache: HashMap<String, [u8; 16]> = HashMap::new();
    for seg in &plan.segments {
        if let Some(ref key_spec) = seg.key
            && !key_cache.contains_key(&key_spec.key_url)
        {
            let raw = fetch_bytes(client, &key_spec.key_url, headers, cancel).await?;
            let key_arr: [u8; 16] = raw.try_into().map_err(|_| {
                EngineError::Io(format!(
                    "HLS AES-128 key at {} was not 16 bytes",
                    key_spec.key_url
                ))
            })?;
            key_cache.insert(key_spec.key_url.clone(), key_arr);
        }
    }
    let key_cache = Arc::new(key_cache);

    let concurrency = usize::from(max_concurrency.clamp(1, 16));
    let sem = Arc::new(Semaphore::new(concurrency));
    let fetched_bytes = Arc::new(AtomicU64::new(
        init_bytes.as_ref().map_or(0, |b| b.len() as u64),
    ));

    let mut tasks = Vec::with_capacity(total_segments);
    for seg in plan.segments {
        let sem_c = sem.clone();
        let client_c = client.clone();
        let headers_c = headers.clone();
        let keys_c = key_cache.clone();
        let cancel_c = cancel.clone();
        let limiter_c = limiter.cloned();
        let dl_id = download_id.to_owned();
        let fetched_c = fetched_bytes.clone();

        tasks.push(tokio::spawn(async move {
            let _permit = sem_c
                .acquire_owned()
                .await
                .map_err(|_| EngineError::Io("stream semaphore closed".to_owned()))?;
            let raw = fetch_bytes(&client_c, &seg.url, &headers_c, &cancel_c).await?;
            if let Some(ref lim) = limiter_c
                && !lim.acquire_for(&dl_id, raw.len(), &cancel_c).await
            {
                return Err(EngineError::Io("cancelled".to_owned()));
            }
            let data = if let Some(ref spec) = seg.key {
                let key_bytes = keys_c
                    .get(&spec.key_url)
                    .ok_or_else(|| EngineError::Io("missing cached AES-128 key".to_owned()))?;
                let iv = hls_segment_iv(spec, seg.media_sequence);
                decrypt_aes128_cbc(&raw, key_bytes, &iv)?
            } else {
                raw
            };
            fetched_c.fetch_add(data.len() as u64, Ordering::Relaxed);
            Ok::<(u64, Vec<u8>), EngineError>((seg.index, data))
        }));
    }

    let mut parts: Vec<(u64, Vec<u8>)> = Vec::with_capacity(total_segments);
    for (done_idx, handle) in tasks.into_iter().enumerate() {
        let part = handle
            .await
            .map_err(|e| EngineError::Io(format!("stream segment task panicked: {e}")))??;
        parts.push(part);
        on_progress(
            fetched_bytes.load(Ordering::Relaxed),
            done_idx + 1,
            total_segments,
        );
    }

    parts.sort_by_key(|(idx, _)| *idx);

    if let Some(parent) = output_path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let mut out = tokio::fs::File::create(output_path)
        .await
        .map_err(|e| EngineError::Io(format!("failed to create stream output file: {e}")))?;
    let mut bytes_written: u64 = 0;
    if let Some(init) = init_bytes {
        out.write_all(&init)
            .await
            .map_err(|e| EngineError::Io(e.to_string()))?;
        bytes_written += init.len() as u64;
    }
    for (_, data) in parts {
        out.write_all(&data)
            .await
            .map_err(|e| EngineError::Io(e.to_string()))?;
        bytes_written += data.len() as u64;
    }
    out.flush()
        .await
        .map_err(|e| EngineError::Io(e.to_string()))?;

    Ok(StreamDownloadReport {
        kind: plan.kind,
        segments_downloaded: total_segments,
        bytes_written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cbc::cipher::BlockEncryptMut;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    type Aes128CbcEnc = cbc::Encryptor<Aes128>;

    fn encrypt_aes128_cbc(plain: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Vec<u8> {
        let mut buf = vec![0u8; plain.len() + 16];
        buf[..plain.len()].copy_from_slice(plain);
        Aes128CbcEnc::new(key.into(), iv.into())
            .encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len())
            .expect("encrypt")
            .to_vec()
    }

    #[test]
    fn detects_hls_and_dash_urls_and_parses_manifests() {
        assert_eq!(
            detect_native_stream_kind("https://cdn.example.com/live/master.m3u8?tok=1"),
            Some(NativeStreamKind::Hls)
        );
        assert_eq!(
            detect_native_stream_kind("https://cdn.example.com/vod/manifest.mpd"),
            Some(NativeStreamKind::Dash)
        );
        assert_eq!(detect_native_stream_kind("https://cdn.example.com/file.zip"), None);

        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=4500000\nhigh/index.m3u8\n";
        let picked = select_hls_master_variant("https://cdn.example.com/stream/master.m3u8", master)
            .expect("ok")
            .expect("some");
        assert_eq!(picked, "https://cdn.example.com/stream/high/index.m3u8");

        let mpd = r#"<MPD>
          <Period>
            <AdaptationSet mimeType="video/mp4">
              <Representation id="v720" bandwidth="2000000">
                <SegmentTemplate initialization="init_$RepresentationID$.mp4" media="seg_$RepresentationID$_$Number%03d$.m4s" startNumber="1">
                  <SegmentTimeline>
                    <S t="0" d="1000" r="2"/>
                  </SegmentTimeline>
                </SegmentTemplate>
              </Representation>
            </AdaptationSet>
          </Period>
        </MPD>"#;
        let plan = parse_dash_manifest("https://cdn.example.com/vod/manifest.mpd", mpd).expect("dash");
        assert_eq!(plan.init_url.as_deref(), Some("https://cdn.example.com/vod/init_v720.mp4"));
        assert_eq!(plan.segments.len(), 3);
        assert_eq!(plan.segments[0].url, "https://cdn.example.com/vod/seg_v720_001.m4s");
        assert_eq!(plan.segments[2].url, "https://cdn.example.com/vod/seg_v720_003.m4s");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn downloads_and_decrypts_aes128_hls_stream_end_to_end() {
        let key: [u8; 16] = *b"0123456789abcdef";
        let mut iv0 = [0u8; 16];
        iv0[8..16].copy_from_slice(&10u64.to_be_bytes());
        let mut iv1 = [0u8; 16];
        iv1[8..16].copy_from_slice(&11u64.to_be_bytes());

        let init = b"INIT_HDR|".to_vec();
        let seg0_plain = b"segment-zero-payload!".to_vec();
        let seg1_plain = b"segment-one-payload!!".to_vec();
        let seg0_enc = Arc::new(encrypt_aes128_cbc(&seg0_plain, &key, &iv0));
        let seg1_enc = Arc::new(encrypt_aes128_cbc(&seg1_plain, &key, &iv1));

        let master = b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000000\nmedia.m3u8\n".to_vec();
        let media = b"#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:10\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n#EXTINF:2.0,\nseg0.ts\n#EXTINF:2.0,\nseg1.ts\n#EXT-X-ENDLIST\n".to_vec();

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let init_c = Arc::new(init.clone());
        let key_c = Arc::new(key.to_vec());
        let master_c = Arc::new(master);
        let media_c = Arc::new(media);

        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let (init_c, key_c, master_c, media_c, s0, s1) = (
                    init_c.clone(),
                    key_c.clone(),
                    master_c.clone(),
                    media_c.clone(),
                    seg0_enc.clone(),
                    seg1_enc.clone(),
                );
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 2048];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let body: &[u8] = match path {
                        "/master.m3u8" => &master_c,
                        "/media.m3u8" => &media_c,
                        "/init.mp4" => &init_c,
                        "/key.bin" => &key_c,
                        "/seg0.ts" => &s0,
                        "/seg1.ts" => &s1,
                        _ => b"",
                    };
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(body).await;
                });
            }
        });

        let tmp = TempDir::new().expect("tempdir");
        let out_file = tmp.path().join("video.ts");
        let client = Client::new();
        let cancel = CancellationToken::new();
        let report = download_native_stream(
            "hls-test",
            &client,
            &format!("http://{addr}/master.m3u8"),
            &RequestHeaders::default(),
            &out_file,
            4,
            None,
            &cancel,
            |_, _, _| {},
        )
        .await
        .expect("hls download");

        srv.abort();
        let mut expected = init;
        expected.extend_from_slice(&seg0_plain);
        expected.extend_from_slice(&seg1_plain);
        let actual = std::fs::read(&out_file).expect("read out");
        assert_eq!(report.kind, NativeStreamKind::Hls);
        assert_eq!(report.segments_downloaded, 2);
        assert_eq!(actual, expected);
    }
}
