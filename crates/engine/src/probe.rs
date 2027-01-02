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
    // Archives & split volumes
    "7z", "zip", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz4", "lzma",
    "cab", "arj", "ace", "001", "z01", "r00",
    // Installers, packages & executables
    "exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "apk", "apks", "xapk", "aab",
    "dmg", "pkg", "deb", "rpm", "appimage", "flatpak", "snap", "whl", "nupkg", "jar", "war",
    "crx", "xpi", "vsix", "unitypackage", "wasm", "dll", "so", "dylib", "sys",
    // Disk & VM images
    "iso", "img", "bin", "vmdk", "vhd", "vhdx", "qcow2", "ova", "ovf", "rom", "nsp", "xci",
    "wad", "vpk",
    // Media & creative assets
    "mp4", "mkv", "avi", "mov", "webm", "m4v", "wmv", "flv", "ts", "mpg", "mpeg", "3gp",
    "mp3", "flac", "wav", "m4a", "aac", "ogg", "opus", "wma", "aiff",
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tiff", "tif", "avif", "heic", "heif", "ico",
    "psd", "ai", "blend", "fbx", "glb", "gltf", "obj", "stl", "ttf", "otf", "woff", "woff2",
    // Documents & data
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "epub", "mobi",
    "azw3", "cbr", "cbz", "db", "sqlite", "sqlite3", "torrent",
    // ML models & weights
    "gguf", "safetensors", "onnx", "pt", "pth", "ckpt", "pb", "tflite",
];

const MULTI_TENANT_PUBLIC_SUFFIXES: &[&str] = &[
    "github.io",
    "githubusercontent.com",
    "gitlab.io",
    "bitbucket.io",
    "amazonaws.com",
    "cloudfront.net",
    "azurewebsites.net",
    "windows.net",
    "vercel.app",
    "netlify.app",
    "pages.dev",
    "workers.dev",
    "r2.dev",
    "b-cdn.net",
    "blogspot.com",
    "herokuapp.com",
    "firebaseapp.com",
    "appspot.com",
    "glitch.me",
    "replit.app",
    "onrender.com",
    "fly.dev",
    "ngrok-free.app",
    "trycloudflare.com",
];

const TWO_PART_PUBLIC_SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "ac.uk", "gov.uk", "net.uk",
    "co.id", "or.id", "web.id", "ac.id", "go.id", "sch.id", "net.id", "my.id",
    "com.au", "net.au", "org.au", "edu.au", "gov.au",
    "co.jp", "ne.jp", "or.jp", "ac.jp", "go.jp",
    "com.br", "net.br", "org.br",
    "com.mx", "co.nz", "co.za", "co.in", "net.in", "org.in",
    "com.sg", "com.hk", "com.tw", "com.my", "com.ph", "com.vn", "co.kr", "com.tr", "com.ar",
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

/// Formats a `reqwest::Error` together with its full `source()` chain so transport errors
/// wrapped inside `Kind::Decode` (`"error decoding response body"`) preserve their real cause.
pub fn format_reqwest_error_chain(err: &reqwest::Error) -> String {
    let mut out = err.to_string();
    let mut src = std::error::Error::source(err);
    while let Some(cause) = src {
        let part = cause.to_string();
        if !part.is_empty() && !out.contains(&part) {
            out.push_str(": ");
            out.push_str(&part);
        }
        src = cause.source();
    }
    out
}

/// Maps transport-level `reqwest::Error` into retryable network resets vs fatal TLS/config errors.
pub fn classify_reqwest_error(err: &reqwest::Error) -> TransferFailure {
    let text = format_reqwest_error_chain(err);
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
    // In reqwest 0.13 with Accept-Encoding: identity and no decompression features enabled,
    // `bytes_stream()` / `chunk()` wrap ALL body-stream I/O errors (EOF, TCP reset, HTTP/2
    // stream reset, read timeout, mid-stream proxy close) as `Kind::Decode`.
    if err.is_timeout()
        || err.is_connect()
        || err.is_body()
        || err.is_request()
        || err.is_decode()
    {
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

fn binary_extension_from_name(name: &str) -> Option<String> {
    let ext = name.rsplit_once('.')?.1.trim().to_ascii_lowercase();
    if BINARY_ARCHIVE_EXTENSIONS.contains(&ext.as_str()) {
        Some(ext)
    } else {
        None
    }
}

fn requested_binary_extension(url: &Url) -> Option<String> {
    let seg = url.path_segments()?.rfind(|s| !s.is_empty())?;
    binary_extension_from_name(seg)
}

fn registrable_domain(host: &str) -> Option<String> {
    let clean = host.trim_end_matches('.').to_ascii_lowercase();
    if clean.is_empty() || clean == "localhost" || clean.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    if MULTI_TENANT_PUBLIC_SUFFIXES
        .iter()
        .any(|suf| clean == *suf || clean.ends_with(&format!(".{suf}")))
    {
        return None;
    }
    let labels: Vec<&str> = clean.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return None;
    }
    let last_two = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
    if TWO_PART_PUBLIC_SUFFIXES.contains(&last_two.as_str()) {
        if labels.len() < 3 {
            return None;
        }
        return Some(format!(
            "{}.{}",
            labels[labels.len() - 3],
            last_two
        ));
    }
    Some(last_two)
}

/// Returns true when two HTTP(S) URLs belong to the same site for cookie forwarding:
/// exact host, parent/child subdomain, or same registrable domain (e.g. `www.example.com` and
/// `cdn-1.example.com`), while isolating multi-tenant suffixes (`github.io`, `cloudfront.net`, etc.)
/// and lookalike hosts (`attacker-gofile.io`).
pub fn same_host_or_subdomain(a: &str, b: &str) -> bool {
    let (Ok(ua), Ok(ub)) = (Url::parse(a), Url::parse(b)) else {
        return false;
    };
    let (Some(ha), Some(hb)) = (ua.host_str(), ub.host_str()) else {
        return false;
    };
    let ha = ha.trim_end_matches('.').to_ascii_lowercase();
    let hb = hb.trim_end_matches('.').to_ascii_lowercase();
    if ha.is_empty() || hb.is_empty() {
        return false;
    }
    if ha == hb || ha.ends_with(&format!(".{hb}")) || hb.ends_with(&format!(".{ha}")) {
        return true;
    }
    match (registrable_domain(&ha), registrable_domain(&hb)) {
        (Some(da), Some(db)) => da == db,
        _ => false,
    }
}

/// Returns true when leading response bytes clearly represent an HTML/XHTML webpage
/// (even when a server mislabels `Content-Type` as `application/octet-stream` or omits it).
pub fn looks_like_html_body(bytes: &[u8]) -> bool {
    let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let trimmed = stripped
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map_or(&[][..], |idx| &stripped[idx..]);
    if trimmed.is_empty() || trimmed[0] != b'<' {
        return false;
    }
    let head = String::from_utf8_lossy(&trimmed[..trimmed.len().min(512)]).to_ascii_lowercase();
    head.starts_with("<!doctype html")
        || head.starts_with("<html")
        || head.starts_with("<head")
        || (head.starts_with("<?xml") && head.contains("<html"))
        || (head.starts_with("<!--") && (head.contains("<!doctype html") || head.contains("<html")))
}

/// Inspects a small opening chunk of a binary/archive response (HTTP 200 or mislabeled 206) for
/// error/rate-limit payloads so poisoned server messages are never written into the target file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EarlyBodyPoison {
    HtmlWebpage,
    ConcurrencyLimit,
    ErrorMessage,
}

pub fn detect_early_body_poison(bytes: &[u8]) -> Option<EarlyBodyPoison> {
    if bytes.is_empty() {
        return None;
    }
    if looks_like_html_body(bytes) {
        return Some(EarlyBodyPoison::HtmlWebpage);
    }
    // Only inspect short UTF-8 textual chunks so arbitrary binary content is never misclassified.
    if bytes.len() > 2048 {
        return None;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return None;
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_concurrency_limit_body(trimmed) {
        return Some(EarlyBodyPoison::ConcurrencyLimit);
    }
    let lower = trimmed.to_ascii_lowercase();
    let looks_like_rate_or_err_json = lower.starts_with('{')
        && (lower.contains("\"error\"") || lower.contains("\"status\":\"error\""))
        && (lower.contains("rate limit")
            || lower.contains("too many requests")
            || lower.contains("forbidden")
            || lower.contains("unauthorized")
            || lower.contains("access denied")
            || lower.contains("limit exceeded")
            || lower.contains("temporarily unavailable"));
    if looks_like_rate_or_err_json {
        return Some(EarlyBodyPoison::ErrorMessage);
    }
    None
}

/// Returns the recognized binary/download extension for a URL or filename, if any.
pub fn expected_binary_extension(requested_url: &str, expected_filename: Option<&str>) -> Option<String> {
    expected_filename
        .and_then(binary_extension_from_name)
        .or_else(|| Url::parse(requested_url).ok().and_then(|u| requested_binary_extension(&u)))
}

/// Checks whether a `ProbeMetadata` result unexpectedly returned an HTML/error page for a
/// requested URL or known binary target filename.
pub fn probe_has_webpage_warning(
    requested_url: &str,
    expected_filename: &str,
    meta: &ProbeMetadata,
) -> bool {
    if meta.warning.is_some() {
        return true;
    }
    let Ok(req_url) = Url::parse(requested_url) else {
        return false;
    };
    let final_url = Url::parse(&meta.final_url).unwrap_or_else(|_| req_url.clone());
    detect_unexpected_webpage_response_with_filename(
        &req_url,
        &final_url,
        Some(expected_filename),
        None,
        meta.content_type.as_deref(),
        meta.total_bytes,
    )
    .is_some()
}

/// Detects when a URL (or known target filename) targeting a binary/archive file unexpectedly
/// resolves to an HTML or small text/JSON error page.
pub fn detect_unexpected_webpage_response_with_filename(
    requested_url: &Url,
    final_url: &Url,
    expected_filename: Option<&str>,
    content_disposition: Option<&str>,
    content_type: Option<&str>,
    total_bytes: Option<u64>,
) -> Option<String> {
    let req_ext = requested_binary_extension(requested_url)
        .or_else(|| expected_filename.and_then(binary_extension_from_name))?;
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

/// Detects when a URL targeting a binary/archive file unexpectedly resolves to an HTML or small text/JSON error page.
pub fn detect_unexpected_webpage_response(
    requested_url: &Url,
    final_url: &Url,
    content_disposition: Option<&str>,
    content_type: Option<&str>,
    total_bytes: Option<u64>,
) -> Option<String> {
    detect_unexpected_webpage_response_with_filename(
        requested_url,
        final_url,
        None,
        content_disposition,
        content_type,
        total_bytes,
    )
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
                    if meta.total_bytes.is_some() && meta.resumable && meta.warning.is_none() {
                        return Ok(meta);
                    }
                    // Fall through to GET Range: bytes=0-0 (some hosts redirect HEAD to HTML
                    // or omit Content-Length / Accept-Ranges while supporting ranged GET).
                    return probe_via_range_get(client, &parsed_url, headers)
                        .await
                        .or(Ok(meta));
                }
                if matches!(
                    resp.status(),
                    StatusCode::METHOD_NOT_ALLOWED
                        | StatusCode::NOT_IMPLEMENTED
                        | StatusCode::BAD_REQUEST
                        | StatusCode::UNAUTHORIZED
                        | StatusCode::FORBIDDEN
                        | StatusCode::NOT_ACCEPTABLE
                        | StatusCode::UNSUPPORTED_MEDIA_TYPE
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
        let mut meta = extract_probe_from_response(parsed_url, &resp);
        let should_sniff_body = meta.warning.is_none()
            && requested_binary_extension(parsed_url).is_some()
            && (meta.total_bytes.is_none_or(|b| b < 256 * 1024)
                || meta
                    .content_type
                    .as_deref()
                    .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("text/")));
        if should_sniff_body {
            let mut resp = resp;
            if let Ok(Some(first_chunk)) = resp.chunk().await
                && looks_like_html_body(&first_chunk)
            {
                let req_ext = requested_binary_extension(parsed_url).unwrap_or_else(|| "file".to_owned());
                let host = Url::parse(&meta.final_url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_else(|| "remote host".to_owned());
                meta.warning = Some(format!(
                    "Server returned an HTML webpage ({host}) instead of a .{req_ext} file; browser cookies, login, or an active session token may be required"
                ));
            }
            return Ok(meta);
        }
        drop(resp);
        return Ok(meta);
    }

    if resp.status() == StatusCode::RANGE_NOT_SATISFIABLE
        && let Some(total) = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total)
    {
        let mut meta = extract_probe_from_response(parsed_url, &resp);
        meta.total_bytes = Some(total);
        meta.resumable = false;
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

        let page_url_no_ext =
            Url::parse("https://gofile.io/d/fc54eb92-6893-4a1e-a4c3-e6cb02110d6e").expect("page url");
        assert!(
            detect_unexpected_webpage_response_with_filename(
                &page_url_no_ext,
                &page_url_no_ext,
                Some("Illstrtor.2027.31.0.1.8.kuyhAa.7z"),
                None,
                Some("text/html; charset=utf-8"),
                Some(3407),
            )
            .is_some()
        );
        assert!(
            detect_unexpected_webpage_response_with_filename(
                &page_url_no_ext,
                &page_url_no_ext,
                Some("Illstrtor.2027.31.0.1.8.kuyhAa.7z"),
                None,
                Some("application/x-7z-compressed"),
                Some(4_402_341_478),
            )
            .is_none()
        );
    }

    #[tokio::test]
    async fn probe_retries_range_get_when_head_returns_html_warning() {
        use axum::Router;
        use axum::http::StatusCode as AxumStatus;
        use axum::response::IntoResponse;
        use axum::routing::get;

        async fn head_or_get(method: axum::http::Method) -> impl IntoResponse {
            if method == axum::http::Method::HEAD {
                return (
                    AxumStatus::OK,
                    [
                        ("content-type", "text/html; charset=utf-8"),
                        ("content-length", "3407"),
                    ],
                    "",
                )
                    .into_response();
            }
            (
                AxumStatus::PARTIAL_CONTENT,
                [
                    ("content-type", "application/x-7z-compressed"),
                    ("content-range", "bytes 0-0/4402341478"),
                    ("content-length", "1"),
                    ("accept-ranges", "bytes"),
                ],
                "7",
            )
                .into_response()
        }

        let app = Router::new().route(
            "/download/web/fc54eb92/Illstrtor.2027.31.0.1.8.kuyhAa.7z",
            get(head_or_get).head(head_or_get),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = build_http_client(&AppSettings::default()).expect("client");
        let url = format!("http://{addr}/download/web/fc54eb92/Illstrtor.2027.31.0.1.8.kuyhAa.7z");
        let meta = probe_url(&client, &url, &RequestHeaders::default())
            .await
            .expect("probe ok");
        assert!(meta.warning.is_none());
        assert_eq!(meta.total_bytes, Some(4_402_341_478));
        assert!(meta.resumable);
        assert_eq!(
            meta.content_type.as_deref(),
            Some("application/x-7z-compressed")
        );

        srv.abort();
    }

    #[test]
    fn universal_same_site_and_html_magic_detection() {
        // Sibling subdomains of the same registrable site share cookies
        assert!(same_host_or_subdomain(
            "https://www.mediafire.com/file/abc",
            "https://download2345.mediafire.com/abc/archive.zip"
        ));
        assert!(same_host_or_subdomain(
            "https://file-ap-sgp-3.gofile.io/download/web/1/a.7z",
            "https://store5.gofile.io/download/web/1/a.7z"
        ));
        assert!(same_host_or_subdomain(
            "https://www.example.co.uk/downloads",
            "https://cdn.example.co.uk/file.iso"
        ));

        // Multi-tenant suffixes & lookalikes MUST stay isolated
        assert!(!same_host_or_subdomain(
            "https://user1.github.io/a",
            "https://user2.github.io/b"
        ));
        assert!(!same_host_or_subdomain(
            "https://github.com/org/repo",
            "https://release-assets.githubusercontent.com/asset"
        ));
        assert!(!same_host_or_subdomain(
            "https://a.cloudfront.net/x",
            "https://b.cloudfront.net/y"
        ));
        assert!(!same_host_or_subdomain(
            "https://site.co.uk/a",
            "https://other.co.uk/b"
        ));
        assert!(!same_host_or_subdomain(
            "https://gofile.io/d/1",
            "https://attacker-gofile.io/d/1"
        ));
        assert!(!same_host_or_subdomain(
            "http://127.0.0.1:8000/a",
            "http://127.0.0.2:8000/b"
        ));

        // Magic-byte sniffing catches disguised HTML even with application/octet-stream
        assert!(looks_like_html_body(b"<!DOCTYPE html><html><body>Login</body></html>"));
        assert!(looks_like_html_body(b"\xEF\xBB\xBF  \n<html><head></head></html>"));
        assert!(!looks_like_html_body(b"7z\xBC\xAF\x27\x1C\x00\x04"));
        assert!(!looks_like_html_body(b"PK\x03\x04\x14\x00"));
        assert!(!looks_like_html_body(b"MZ\x90\x00"));
    }

    #[tokio::test]
    async fn probe_catches_disguised_html_labeled_octet_stream() {
        use axum::Router;
        use axum::http::StatusCode as AxumStatus;
        use axum::response::IntoResponse;
        use axum::routing::get;

        async fn disguised_html() -> impl IntoResponse {
            let body = "<!doctype html><html><body>Please sign in to download</body></html>";
            (
                AxumStatus::OK,
                [
                    ("content-type", "application/octet-stream".to_owned()),
                    ("content-length", body.len().to_string()),
                ],
                body,
            )
        }

        let app = Router::new().route("/files/installer.exe", get(disguised_html));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = build_http_client(&AppSettings::default()).expect("client");
        let url = format!("http://{addr}/files/installer.exe");
        let meta = probe_url(&client, &url, &RequestHeaders::default())
            .await
            .expect("probe ok");
        assert!(meta.warning.is_some(), "expected HTML warning for disguised octet-stream");

        srv.abort();
    }

    #[tokio::test]
    async fn classifies_reqwest_decode_truncation_as_retryable_with_source_chain() {
        use futures_util::StreamExt;
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.expect("accept");
            let mut buf = [0_u8; 1024];
            let _ = tokio::io::AsyncReadExt::read(&mut sock, &mut buf).await;
            // Advertise 1000 bytes then abruptly drop after 16 bytes -> reqwest 0.13 Kind::Decode
            let resp = "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n0123456789abcdef";
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        });

        let client = build_http_client(&AppSettings::default()).expect("client");
        let resp = client
            .get(format!("http://{addr}/truncated.rar"))
            .send()
            .await
            .expect("headers ok");
        let mut stream = resp.bytes_stream();
        let mut saw_err = None;
        while let Some(item) = stream.next().await {
            if let Err(err) = item {
                saw_err = Some(err);
                break;
            }
        }
        let err = saw_err.expect("truncated body must surface reqwest stream error");
        assert!(err.is_decode(), "expected reqwest Kind::Decode, got {err:?}");

        let failure = classify_reqwest_error(&err);
        assert!(
            failure.is_retryable(),
            "Kind::Decode stream truncation must be retryable, got {failure:?}"
        );
        let msg = failure.into_engine_error().to_string();
        assert!(
            msg.contains(':') || msg.to_ascii_lowercase().contains("incomplete"),
            "expected underlying cause preserved in error chain, got: {msg}"
        );

        srv.abort();
    }
}
