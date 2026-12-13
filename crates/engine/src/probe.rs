use std::collections::HashMap;
use std::time::Duration;

use backon::{ExponentialBuilder, Retryable};
use reqwest::header::{
    ACCEPT_ENCODING, ACCEPT_RANGES, AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_LENGTH,
    CONTENT_RANGE, CONTENT_TYPE, ETAG, HeaderMap, HeaderName, HeaderValue, LAST_MODIFIED, RANGE,
    REFERER, RETRY_AFTER, USER_AGENT,
};
use reqwest::{Client, Proxy, StatusCode, redirect};
use serde::{Deserialize, Serialize};
use specta::Type;
use url::Url;

use crate::error::EngineError;
use crate::filename::{parse_content_disposition_filename, resolve_download_filename};
use crate::integrity::extract_expected_sha256_from_headers;
use crate::settings::{AppSettings, ProxyMode, ProxyOverride, SiteNetworkRule};

const DEFAULT_USER_AGENT: &str = concat!("DropDock/", env!("CARGO_PKG_VERSION"));
const BROWSER_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const BINARY_ARCHIVE_EXTENSIONS: &[&str] = &[
    "7z", "zip", "rar", "tar", "gz", "tgz", "bz2", "xz", "zst", "exe", "msi", "msix", "iso", "img",
    "bin", "apk", "dmg", "pkg", "deb", "rpm", "mp4", "mkv", "avi", "mov", "mp3", "flac", "wav",
    "pdf",
];

/// Authentication and custom HTTP request headers attached to a download.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RequestHeaders {
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub basic_auth_username: Option<String>,
    pub basic_auth_password: Option<String>,
    pub custom_headers: HashMap<String, String>,
    #[serde(default)]
    #[specta(optional)]
    pub browser_mode: bool,
}

/// Metadata extracted during URL probing (`HEAD` or `GET Range: bytes=0-0`).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProbeMetadata {
    pub final_url: String,
    pub filename: String,
    pub total_bytes: Option<u64>,
    pub resumable: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub content_type: Option<String>,
    pub header_sha256: Option<String>,
    pub warning: Option<String>,
}

/// Internal transfer error classification separating transient retryable failures from fatal ones.
#[derive(Debug)]
pub enum TransferFailure {
    Retryable {
        retry_after: Option<Duration>,
        message: String,
    },
    ConcurrencyLimited {
        retry_after: Option<Duration>,
        message: String,
    },
    Fatal(EngineError),
    RestartFromZero(String),
    Cancelled,
}

impl TransferFailure {
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::Retryable { .. })
    }

    pub fn into_engine_error(self) -> EngineError {
        match self {
            Self::Retryable { message, .. } | Self::ConcurrencyLimited { message, .. } => {
                EngineError::Io(message)
            }
            Self::Fatal(err) => err,
            Self::RestartFromZero(msg) => EngineError::Conflict(msg),
            Self::Cancelled => EngineError::Conflict("transfer cancelled".to_owned()),
        }
    }
}

/// Resolves effective proxy config in precedence order:
/// 1) per-download override, 2) matching site-specific network rule, 3) global settings.
pub fn resolve_effective_proxy(
    settings: &AppSettings,
    site_rule: Option<&SiteNetworkRule>,
    download_override: Option<&ProxyOverride>,
) -> ProxyOverride {
    if let Some(ov) = download_override {
        return ov.clone();
    }
    if let Some(rule) = site_rule
        && let Some(ov) = &rule.proxy_override
    {
        return ov.clone();
    }
    ProxyOverride {
        mode: settings.proxy_mode,
        host: settings.proxy_host.clone(),
        port: settings.proxy_port,
        username: settings.proxy_username.clone(),
        password: settings.proxy_password.clone(),
    }
}

/// Builds a configured `reqwest::Client` honoring proxy settings, timeouts, and strict TLS verification.
pub fn build_http_client(settings: &AppSettings) -> Result<Client, EngineError> {
    build_http_client_with_proxy(settings, None)
}

/// Builds a configured `reqwest::Client` using an optional resolved proxy override.
pub fn build_http_client_with_proxy(
    settings: &AppSettings,
    proxy_override: Option<&ProxyOverride>,
) -> Result<Client, EngineError> {
    let effective_proxy = resolve_effective_proxy(settings, None, proxy_override);
    let mut default_headers = HeaderMap::new();
    default_headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));

    let mut builder = Client::builder()
        .default_headers(default_headers)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 {
                return attempt.error("too many redirects");
            }
            let downgraded = attempt
                .previous()
                .last()
                .is_some_and(|prev| prev.scheme() == "https")
                && attempt.url().scheme() == "http";
            if downgraded {
                return attempt.error("blocked insecure HTTPS-to-HTTP redirect downgrade");
            }
            attempt.follow()
        }));

    match effective_proxy.mode {
        ProxyMode::Direct => {
            builder = builder.no_proxy();
        }
        ProxyMode::System => {
            // `reqwest` with `system-proxy` automatically resolves Windows proxy settings.
        }
        ProxyMode::Http | ProxyMode::Socks5 => {
            let scheme = if effective_proxy.mode == ProxyMode::Http {
                "http"
            } else {
                "socks5h"
            };
            let proxy_url = format!(
                "{scheme}://{}:{}",
                effective_proxy.host.trim(),
                effective_proxy.port
            );
            let mut proxy = Proxy::all(&proxy_url)
                .map_err(|err| EngineError::InvalidInput(format!("invalid proxy config: {err}")))?;
            if let Some(user) = effective_proxy.username.as_deref()
                && !user.is_empty()
            {
                proxy = proxy.basic_auth(user, effective_proxy.password.as_deref().unwrap_or(""));
            }
            builder = builder.proxy(proxy);
        }
    }

    builder
        .build()
        .map_err(|err| EngineError::Io(format!("failed to initialize HTTP client: {err}")))
}

/// Applies explicit headers (`Accept-Encoding: identity`, `User-Agent`, `Referer`, Basic Auth, custom headers).
pub fn apply_request_headers(
    mut req: reqwest::RequestBuilder,
    headers: &RequestHeaders,
) -> reqwest::RequestBuilder {
    req = req.header(ACCEPT_ENCODING, "identity");
    let default_ua = if headers.browser_mode {
        BROWSER_USER_AGENT
    } else {
        DEFAULT_USER_AGENT
    };
    let ua = headers
        .user_agent
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_ua);
    req = req.header(USER_AGENT, ua);

    if headers.browser_mode {
        req = req
            .header(
                "Accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
            )
            .header("Accept-Language", "en-US,en;q=0.9")
            .header("Sec-Fetch-Dest", "document")
            .header("Sec-Fetch-Mode", "navigate")
            .header("Sec-Fetch-Site", "none")
            .header("Sec-Fetch-User", "?1")
            .header("Upgrade-Insecure-Requests", "1");
    }

    if let Some(referrer) = headers
        .referrer
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Ok(val) = HeaderValue::from_str(referrer)
    {
        req = req.header(REFERER, val);
    }

    if let Some(user) = headers.basic_auth_username.as_deref()
        && !user.is_empty()
    {
        req = req.basic_auth(user, headers.basic_auth_password.as_deref());
    }

    for (name, value) in &headers.custom_headers {
        if name.eq_ignore_ascii_case("accept-encoding") {
            continue;
        }
        if let (Ok(header_name), Ok(header_val)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            req = req.header(header_name, header_val);
        }
    }

    if !headers.custom_headers.contains_key(AUTHORIZATION.as_str()) {
        // Basic auth already handled above when present
    }

    req
}

fn parse_retry_after(headers: &HeaderMap) -> Option<Duration> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(Duration::from_secs(secs.min(60)));
    }
    if let Ok(target_time) = httpdate::parse_http_date(raw) {
        let now = std::time::SystemTime::now();
        let wait = target_time.duration_since(now).unwrap_or(Duration::ZERO);
        return Some(wait.min(Duration::from_secs(60)));
    }
    None
}

/// Returns true when a server error body indicates an active concurrent-connection cap
/// (for example Pixeldrain's `max_concurrent_downloads` HTTP 403 JSON response).
pub fn is_concurrency_limit_body(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("max_concurrent_downloads")
        || lower.contains("maximum number of open download")
        || lower.contains("too many concurrent")
        || lower.contains("too many connections")
        || lower.contains("connection limit")
        || lower.contains("concurrent downloads")
        || lower.contains("concurrent connection")
}

/// Classifies HTTP status codes with optional response body snippet and live-peer context so
/// excess parallel workers gracefully back down when a host caps concurrent connections.
pub fn classify_http_status_with_body(
    status: StatusCode,
    headers: &HeaderMap,
    body_snippet: Option<&str>,
    has_active_peers: bool,
) -> TransferFailure {
    if status == StatusCode::FORBIDDEN {
        let concurrency_capped =
            has_active_peers || body_snippet.is_some_and(is_concurrency_limit_body);
        if concurrency_capped {
            return TransferFailure::ConcurrencyLimited {
                retry_after: parse_retry_after(headers),
                message: "HTTP 403 Forbidden (concurrent connection limit reached)".to_owned(),
            };
        }
    }

    if (status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE)
        && has_active_peers
    {
        return TransferFailure::ConcurrencyLimited {
            retry_after: parse_retry_after(headers),
            message: format!(
                "HTTP {} {}",
                status.as_u16(),
                status.canonical_reason().unwrap_or("rate limited")
            ),
        };
    }

    classify_http_status(status, headers)
}

/// Maps HTTP status codes to retryable vs fatal failure states.
pub fn classify_http_status(status: StatusCode, headers: &HeaderMap) -> TransferFailure {
    if status == StatusCode::TOO_MANY_REQUESTS {
        return TransferFailure::Retryable {
            retry_after: parse_retry_after(headers),
            message: "HTTP 429 Too Many Requests".to_owned(),
        };
    }
    if status == StatusCode::REQUEST_TIMEOUT || status.is_server_error() {
        return TransferFailure::Retryable {
            retry_after: None,
            message: format!("HTTP {}", status.as_u16()),
        };
    }
    TransferFailure::Fatal(EngineError::Io(format!(
        "HTTP error status {}: {}",
        status.as_u16(),
        status.canonical_reason().unwrap_or("request rejected")
    )))
}

/// Maps transport-level `reqwest::Error` into retryable network resets vs fatal TLS/config errors.
pub fn classify_reqwest_error(err: &reqwest::Error) -> TransferFailure {
    let text = err.to_string();
    let lower = text.to_ascii_lowercase();
    if lower.contains("certificate")
        || lower.contains("unknown issuer")
        || lower.contains("self-signed")
        || lower.contains("schannel")
    {
        return TransferFailure::Fatal(EngineError::Io(format!(
            "TLS certificate validation failed: {text}"
        )));
    }
    if err.is_builder() {
        return TransferFailure::Fatal(EngineError::InvalidInput(text));
    }
    if err.is_timeout() || err.is_connect() || err.is_body() || err.is_request() {
        return TransferFailure::Retryable {
            retry_after: None,
            message: text,
        };
    }
    TransferFailure::Fatal(EngineError::Io(text))
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total_part) = header_val.rsplit_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        None
    } else {
        trimmed.parse::<u64>().ok()
    }
}

fn requested_binary_extension(url: &Url) -> Option<String> {
    let seg = url.path_segments()?.rfind(|s| !s.is_empty())?;
    let ext = seg.rsplit_once('.')?.1.trim().to_ascii_lowercase();
    if BINARY_ARCHIVE_EXTENSIONS.contains(&ext.as_str()) {
        Some(ext)
    } else {
        None
    }
}

/// Detects when a URL targeting a binary/archive file unexpectedly resolves to an HTML or small text/JSON error page.
pub fn detect_unexpected_webpage_response(
    requested_url: &Url,
    final_url: &Url,
    content_disposition: Option<&str>,
    content_type: Option<&str>,
    total_bytes: Option<u64>,
) -> Option<String> {
    let req_ext = requested_binary_extension(requested_url)?;
    if content_disposition
        .and_then(parse_content_disposition_filename)
        .is_some()
    {
        return None;
    }

    let mime_only = content_type?
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    let is_html = mime_only == "text/html" || mime_only == "application/xhtml+xml";
    let is_small_text_error = (mime_only == "text/plain" || mime_only == "application/json")
        && total_bytes.is_some_and(|b| b < 64 * 1024)
        && (final_url.path() != requested_url.path() || total_bytes.is_some_and(|b| b < 8 * 1024));

    if is_html || is_small_text_error {
        return Some(format!(
            "Server returned {mime_only} ({}) instead of a .{req_ext} file; browser cookies, login, or an active session token may be required",
            final_url.host_str().unwrap_or("remote host")
        ));
    }

    None
}

fn extract_probe_from_response(requested_url: &Url, resp: &reqwest::Response) -> ProbeMetadata {
    let headers = resp.headers();
    let final_url = resp.url().clone();
    let status = resp.status();

    let content_range_total = headers
        .get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_range_total);

    let content_length = headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok());

    let total_bytes = if status == StatusCode::PARTIAL_CONTENT {
        content_range_total.or(content_length)
    } else {
        content_length
    };

    let accept_ranges_header = headers
        .get(ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase());

    let resumable =
        status == StatusCode::PARTIAL_CONTENT || accept_ranges_header.as_deref() == Some("bytes");

    let etag = headers
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let last_modified = headers
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let content_disposition = headers
        .get(CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok());

    let warning = detect_unexpected_webpage_response(
        requested_url,
        &final_url,
        content_disposition,
        content_type.as_deref(),
        total_bytes,
    );

    let filename =
        resolve_download_filename(&final_url, content_disposition, content_type.as_deref());
    let header_sha256 = extract_expected_sha256_from_headers(headers);

    ProbeMetadata {
        final_url: final_url.to_string(),
        filename,
        total_bytes,
        resumable,
        etag,
        last_modified,
        content_type,
        header_sha256,
        warning,
    }
}

/// Builds our standard exponential backoff with jitter up to 5 retry attempts.
pub fn transfer_backoff() -> ExponentialBuilder {
    ExponentialBuilder::default()
        .with_min_delay(Duration::from_millis(120))
        .with_max_delay(Duration::from_secs(12))
        .with_max_times(5)
        .with_jitter()
}

/// Fast backoff for initial URL probing so transfers do not stall for long before starting.
fn probe_backoff() -> ExponentialBuilder {
    ExponentialBuilder::default()
        .with_min_delay(Duration::from_millis(120))
        .with_max_delay(Duration::from_secs(1))
        .with_max_times(2)
        .with_jitter()
}

/// Probes either an HTTP/HTTPS or FTP/FTPS download URL.
pub async fn probe_download_url(
    client: &Client,
    raw_url: &str,
    headers: &RequestHeaders,
) -> Result<ProbeMetadata, EngineError> {
    if crate::ftp::is_ftp_url(raw_url) {
        return crate::ftp::probe_ftp_url(raw_url).await;
    }
    probe_url(client, raw_url, headers).await
}

/// Probes target URL using `HEAD` and falls back to `GET Range: bytes=0-0` when needed.
pub async fn probe_url(
    client: &Client,
    raw_url: &str,
    headers: &RequestHeaders,
) -> Result<ProbeMetadata, EngineError> {
    let valid_url = crate::validate_http_url(raw_url)?;
    let parsed_url = Url::parse(&valid_url)
        .map_err(|err| EngineError::InvalidInput(format!("invalid URL: {err}")))?;

    let probe_once = || async {
        let head_req = apply_request_headers(
            client
                .head(parsed_url.clone())
                .timeout(Duration::from_secs(10)),
            headers,
        );
        match head_req.send().await {
            Ok(resp) => {
                if resp.status().is_success() {
                    let meta = extract_probe_from_response(&parsed_url, &resp);
                    if meta.warning.is_some() || (meta.total_bytes.is_some() && meta.resumable) {
                        return Ok(meta);
                    }
                    // Fall through to GET Range: bytes=0-0 to verify range support & exact size
                    return probe_via_range_get(client, &parsed_url, headers)
                        .await
                        .or(Ok(meta));
                }
                if matches!(
                    resp.status(),
                    StatusCode::METHOD_NOT_ALLOWED
                        | StatusCode::NOT_IMPLEMENTED
                        | StatusCode::BAD_REQUEST
                        | StatusCode::FORBIDDEN
                ) {
                    return probe_via_range_get(client, &parsed_url, headers).await;
                }
                Err(classify_http_status(resp.status(), resp.headers()))
            }
            Err(err) => Err(classify_reqwest_error(&err)),
        }
    };

    probe_once
        .retry(probe_backoff())
        .when(TransferFailure::is_retryable)
        .adjust(|err, suggested| match err {
            TransferFailure::Retryable {
                retry_after: Some(explicit),
                ..
            } => Some(*explicit),
            _ => suggested,
        })
        .await
        .map_err(TransferFailure::into_engine_error)
}

async fn probe_via_range_get(
    client: &Client,
    parsed_url: &Url,
    headers: &RequestHeaders,
) -> Result<ProbeMetadata, TransferFailure> {
    let get_req = apply_request_headers(
        client
            .get(parsed_url.clone())
            .timeout(Duration::from_secs(10)),
        headers,
    )
    .header(RANGE, "bytes=0-0");
    let resp = get_req
        .send()
        .await
        .map_err(|err| classify_reqwest_error(&err))?;

    if resp.status().is_success() || resp.status() == StatusCode::PARTIAL_CONTENT {
        let meta = extract_probe_from_response(parsed_url, &resp);
        drop(resp);
        return Ok(meta);
    }

    Err(classify_http_status(resp.status(), resp.headers()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_clients_across_proxy_modes() {
        assert!(build_http_client(&AppSettings::default()).is_ok());
        let direct = AppSettings {
            proxy_mode: ProxyMode::Direct,
            ..Default::default()
        };
        assert!(build_http_client(&direct).is_ok());

        let http_proxy = AppSettings {
            proxy_mode: ProxyMode::Http,
            proxy_host: "127.0.0.1".to_owned(),
            proxy_port: 8888,
            ..Default::default()
        };
        assert!(build_http_client(&http_proxy).is_ok());
    }

    #[test]
    fn classifies_429_5xx_and_404_accurately() {
        let mut h = HeaderMap::new();
        h.insert(RETRY_AFTER, HeaderValue::from_static("3"));
        let rate_err = classify_http_status(StatusCode::TOO_MANY_REQUESTS, &h);
        assert!(matches!(
            rate_err,
            TransferFailure::Retryable {
                retry_after: Some(d),
                ..
            } if d == Duration::from_secs(3)
        ));

        let srv_err = classify_http_status(StatusCode::SERVICE_UNAVAILABLE, &HeaderMap::new());
        assert!(srv_err.is_retryable());

        let not_found = classify_http_status(StatusCode::NOT_FOUND, &HeaderMap::new());
        assert!(!not_found.is_retryable());

        let pixeldrain_body = r#"{"success":false,"value":"max_concurrent_downloads","message":"You have reached the maximum number of open download connections for free/anonymous accounts."}"#;
        let capped_403 = classify_http_status_with_body(
            StatusCode::FORBIDDEN,
            &HeaderMap::new(),
            Some(pixeldrain_body),
            false,
        );
        assert!(matches!(
            capped_403,
            TransferFailure::ConcurrencyLimited { .. }
        ));

        let peer_403 =
            classify_http_status_with_body(StatusCode::FORBIDDEN, &HeaderMap::new(), None, true);
        assert!(matches!(
            peer_403,
            TransferFailure::ConcurrencyLimited { .. }
        ));

        let real_403 = classify_http_status_with_body(
            StatusCode::FORBIDDEN,
            &HeaderMap::new(),
            Some("Access Denied"),
            false,
        );
        assert!(matches!(real_403, TransferFailure::Fatal(_)));
    }

    #[test]
    fn detects_unexpected_webpage_redirect_for_binary_url() {
        let req_url = Url::parse(
            "https://file-ap-sgp-3.gofile.io/download/web/e6d88f8a-cf4f-4a8c-9064-f7500cc473bb/Illstrator.2026.v30.8.2.7.kuyhAa.7z",
        )
        .expect("req url");
        let redirected_html =
            Url::parse("https://gofile.io/d/e6d88f8a-cf4f-4a8c-9064-f7500cc473bb").expect("final");

        let html_warning = detect_unexpected_webpage_response(
            &req_url,
            &redirected_html,
            None,
            Some("text/html; charset=utf-8"),
            Some(3407),
        );
        assert!(html_warning.is_some());

        let txt_warning = detect_unexpected_webpage_response(
            &req_url,
            &req_url,
            None,
            Some("text/plain; charset=utf-8"),
            Some(128),
        );
        assert!(txt_warning.is_some());

        let valid_archive = detect_unexpected_webpage_response(
            &req_url,
            &req_url,
            Some("attachment; filename=\"Illstrator.2026.v30.8.2.7.kuyhAa.7z\""),
            Some("application/x-7z-compressed"),
            Some(2_000_000_000),
        );
        assert!(valid_archive.is_none());

        let txt_url = Url::parse("https://example.com/notes/readme.txt").expect("txt url");
        assert!(
            detect_unexpected_webpage_response(
                &txt_url,
                &txt_url,
                None,
                Some("text/plain; charset=utf-8"),
                Some(256),
            )
            .is_none()
        );
    }
}
