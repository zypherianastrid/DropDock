use std::collections::HashSet;
use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::process::Command;
use url::Url;

use crate::clipboard::infer_filename_from_url;
use crate::error::EngineError;

const MAX_GALLERY_HTML_BYTES: usize = 4 * 1024 * 1024;

/// Availability of external `gallery-dl` binary for Flickr, Imgur, DeviantArt, and 300+ gallery sites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GalleryToolsStatus {
    pub gallery_dl_available: bool,
    pub gallery_dl_path: Option<String>,
}

/// Discovered image candidate from a webpage or `gallery-dl` gallery probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GalleryImageItem {
    pub url: String,
    pub filename: String,
    pub image_type: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<u64>,
    pub title: Option<String>,
    pub source: String,
}

/// Probe result for an image gallery or webpage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GalleryProbeResult {
    pub root_url: String,
    pub provider: String,
    pub used_gallery_dl: bool,
    pub images: Vec<GalleryImageItem>,
    pub warnings: Vec<String>,
}

fn managed_gallery_dl_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local").join("share")))?;
    #[cfg(windows)]
    let bin_name = "gallery-dl.exe";
    #[cfg(not(windows))]
    let bin_name = "gallery-dl";
    Some(base.join("DropDock").join("tools").join(bin_name))
}

fn find_gallery_dl_binary() -> Option<String> {
    if let Ok(explicit) = std::env::var("DROPDOCK_GALLERYDL_PATH") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() && Path::new(trimmed).exists() {
            return Some(trimmed.to_owned());
        }
    }
    if let Some(managed) = managed_gallery_dl_path()
        && managed.is_file()
    {
        return Some(managed.to_string_lossy().into_owned());
    }
    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
    {
        for name in ["gallery-dl.exe", "gallery-dl", "dropdock-tools.exe"] {
            let bundled = exe_dir.join("tools").join(name);
            if bundled.is_file() {
                return Some(bundled.to_string_lossy().into_owned());
            }
            let local = exe_dir.join(name);
            if local.exists() {
                return Some(local.to_string_lossy().into_owned());
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in ["gallery-dl.exe", "gallery-dl"] {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate.to_string_lossy().into_owned());
                }
            }
        }
    }
    // Check common Windows Python / pipx / Scoop / Chocolatey locations
    let mut extra_dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Some(profile) = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from) {
        extra_dirs.push(profile.join(".local").join("bin"));
        extra_dirs.push(profile.join("scoop").join("shims"));
    }
    if let Some(local_app) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from) {
        let py_root = local_app.join("Programs").join("Python");
        if let Ok(entries) = std::fs::read_dir(py_root) {
            for entry in entries.flatten() {
                extra_dirs.push(entry.path().join("Scripts"));
            }
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) {
        let py_root = roaming.join("Python");
        if let Ok(entries) = std::fs::read_dir(py_root) {
            for entry in entries.flatten() {
                extra_dirs.push(entry.path().join("Scripts"));
            }
        }
    }
    extra_dirs.push(std::path::PathBuf::from(r"C:\ProgramData\chocolatey\bin"));
    for dir in extra_dirs {
        for name in ["gallery-dl.exe", "gallery-dl"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// Ensures `gallery-dl` is available, attempting `python -m pip install --user gallery-dl`
/// if not already found in bundled tools, `%LOCALAPPDATA%\DropDock\tools`, or `PATH`.
pub async fn ensure_gallery_dl_installed() -> Result<String, EngineError> {
    if let Some(existing) = find_gallery_dl_binary() {
        return Ok(existing);
    }
    #[cfg(not(windows))]
    {
        return Err(EngineError::Io(
            "gallery-dl not found on PATH".to_owned(),
        ));
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        for py_cmd in ["python", "py"] {
            let mut cmd = Command::new(py_cmd);
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.args(["-m", "pip", "install", "--user", "--quiet", "gallery-dl"]);
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
            if let Ok(out) = cmd.output().await
                && out.status.success()
                && let Some(found) = find_gallery_dl_binary()
            {
                return Ok(found);
            }
        }
        Err(EngineError::Io(
            "gallery-dl not found (install Python + pip or place gallery-dl.exe in tools/)".to_owned(),
        ))
    }
}

/// Detects whether `gallery-dl` is installed on the host.
pub fn detect_gallery_dl() -> GalleryToolsStatus {
    let path = find_gallery_dl_binary();
    GalleryToolsStatus {
        gallery_dl_available: path.is_some(),
        gallery_dl_path: path,
    }
}

/// Classifies known gallery providers (`flickr`, `imgur`, `deviantart`, or `web`).
pub fn classify_gallery_provider(raw_url: &str) -> &'static str {
    let lower = raw_url.to_ascii_lowercase();
    if lower.contains("flickr.com") || lower.contains("flic.kr") {
        "flickr"
    } else if lower.contains("imgur.com") {
        "imgur"
    } else if lower.contains("deviantart.com") || lower.contains("fav.me") {
        "deviantart"
    } else {
        "web"
    }
}

fn normalize_image_ext(url: &str) -> String {
    let path = Url::parse(url)
        .ok()
        .map(|u| u.path().to_ascii_lowercase())
        .unwrap_or_else(|| url.to_ascii_lowercase());
    for ext in ["jpg", "jpeg", "png", "webp", "gif", "avif", "svg", "bmp"] {
        if path.ends_with(&format!(".{ext}")) {
            return if ext == "jpeg" {
                "jpg".to_owned()
            } else {
                ext.to_owned()
            };
        }
    }
    "jpg".to_owned()
}

fn looks_like_image_url(url: &str) -> bool {
    let lower = Url::parse(url)
        .ok()
        .map(|u| u.path().to_ascii_lowercase())
        .unwrap_or_else(|| url.to_ascii_lowercase());
    [".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".svg", ".bmp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Picks the highest-resolution URL and optional width from an HTML `srcset` attribute.
pub fn pick_largest_from_srcset(base_url: &Url, srcset: &str) -> Option<(String, Option<u32>)> {
    let mut best_url: Option<String> = None;
    let mut best_score: f64 = -1.0;
    let mut best_width: Option<u32> = None;

    for candidate in srcset.split(',') {
        let parts: Vec<&str> = candidate.split_whitespace().collect();
        let Some(raw_u) = parts.first().copied() else {
            continue;
        };
        let Ok(resolved) = base_url.join(raw_u.trim()) else {
            continue;
        };
        if resolved.scheme() != "http" && resolved.scheme() != "https" {
            continue;
        }
        let descriptor = parts.get(1).copied().unwrap_or("1x");
        let (score, width_opt) = if let Some(w_str) = descriptor.strip_suffix('w') {
            let w = w_str.parse::<u32>().unwrap_or(0);
            (f64::from(w), Some(w))
        } else if let Some(x_str) = descriptor.strip_suffix('x') {
            let x = x_str.parse::<f64>().unwrap_or(1.0);
            (x * 1000.0, None)
        } else {
            (100.0, None)
        };
        if score > best_score {
            best_score = score;
            best_url = Some(resolved.to_string());
            best_width = width_opt;
        }
    }

    best_url.map(|u| (u, best_width))
}

fn img_tag_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<(img|source)\b([^>]*)>").expect("valid img/source regex"))
}

fn attr_regex(name: &str) -> Regex {
    Regex::new(&format!(
        r#"(?is)(?:^|\s){name}\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#
    ))
    .expect("valid attr regex")
}

fn extract_attr(attrs: &str, name: &str) -> Option<String> {
    let re = attr_regex(name);
    let caps = re.captures(attrs)?;
    caps.get(1)
        .or_else(|| caps.get(2))
        .or_else(|| caps.get(3))
        .map(|m| m.as_str().trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn anchor_img_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<a\b[^>]*?\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>.*?<img\b[^>]*>.*?</a>"#)
            .expect("valid anchor-img regex")
    })
}

/// Extracts high-resolution images from HTML, preferring `data-original`, `data-full`, largest `srcset`,
/// and full-image anchor `href` targets over small thumbnails.
pub fn extract_gallery_images_from_html(base_url_str: &str, html: &str) -> Vec<GalleryImageItem> {
    let Ok(base_url) = Url::parse(base_url_str) else {
        return Vec::new();
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut images: Vec<GalleryImageItem> = Vec::new();

    // 1. Anchor tags wrapping <img> that link directly to full-res image files
    for caps in anchor_img_regex().captures_iter(html) {
        let href = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        if let Ok(resolved) = base_url.join(href)
            && (resolved.scheme() == "http" || resolved.scheme() == "https")
        {
            let url_str = resolved.to_string();
            if looks_like_image_url(&url_str) && seen.insert(url_str.clone()) {
                let filename = infer_filename_from_url(&url_str);
                let image_type = normalize_image_ext(&url_str);
                images.push(GalleryImageItem {
                    url: url_str,
                    filename,
                    image_type,
                    width: None,
                    height: None,
                    size_bytes: None,
                    title: None,
                    source: "html-anchor".to_owned(),
                });
            }
        }
    }

    // 2. <img> / <source> tags prioritizing data-original / data-full / largest srcset / src
    for caps in img_tag_regex().captures_iter(html) {
        let attrs = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let srcset_pick = extract_attr(attrs, "data-srcset")
            .or_else(|| extract_attr(attrs, "srcset"))
            .and_then(|ss| pick_largest_from_srcset(&base_url, &ss));

        let direct_pick = extract_attr(attrs, "data-original")
            .or_else(|| extract_attr(attrs, "data-full"))
            .or_else(|| extract_attr(attrs, "data-large-file"))
            .or_else(|| extract_attr(attrs, "data-src"))
            .or_else(|| extract_attr(attrs, "src"))
            .and_then(|raw| base_url.join(&raw).ok())
            .filter(|u| u.scheme() == "http" || u.scheme() == "https")
            .map(|u| u.to_string());

        let (chosen_url, srcset_width) = match (srcset_pick, direct_pick) {
            (Some((ss_url, ss_w)), _) => (ss_url, ss_w),
            (None, Some(d_url)) => (d_url, None),
            (None, None) => continue,
        };

        if !seen.insert(chosen_url.clone()) {
            continue;
        }
        let width = srcset_width.or_else(|| {
            extract_attr(attrs, "width").and_then(|v| v.parse::<u32>().ok())
        });
        let height = extract_attr(attrs, "height").and_then(|v| v.parse::<u32>().ok());
        let title = extract_attr(attrs, "alt").or_else(|| extract_attr(attrs, "title"));
        let filename = infer_filename_from_url(&chosen_url);
        let image_type = normalize_image_ext(&chosen_url);

        images.push(GalleryImageItem {
            url: chosen_url,
            filename,
            image_type,
            width,
            height,
            size_bytes: None,
            title,
            source: "html-highres".to_owned(),
        });
    }

    images
}

/// Parses `gallery-dl --dump-json` output (array or newline-delimited JSON tuples) into `GalleryImageItem`s.
pub fn parse_gallery_dl_json(stdout: &str) -> Vec<GalleryImageItem> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(stdout) {
        for entry in arr {
            if let Some(url) = entry.as_array().and_then(|a| a.get(1)).and_then(|v| v.as_str()) {
                if !seen.insert(url.to_owned()) {
                    continue;
                }
                let meta = entry.as_array().and_then(|a| a.get(2));
                let width = meta
                    .and_then(|m| m.get("width"))
                    .and_then(|v| v.as_u64())
                    .and_then(|w| u32::try_from(w).ok());
                let height = meta
                    .and_then(|m| m.get("height"))
                    .and_then(|v| v.as_u64())
                    .and_then(|h| u32::try_from(h).ok());
                let size_bytes = meta
                    .and_then(|m| m.get("filesize").or_else(|| m.get("size")))
                    .and_then(|v| v.as_u64());
                let title = meta
                    .and_then(|m| m.get("title").or_else(|| m.get("description")))
                    .and_then(|v| v.as_str())
                    .map(str::to_owned);
                let ext = meta
                    .and_then(|m| m.get("extension"))
                    .and_then(|v| v.as_str())
                    .map(|e| e.to_ascii_lowercase())
                    .unwrap_or_else(|| normalize_image_ext(url));
                let filename = meta
                    .and_then(|m| m.get("filename"))
                    .and_then(|v| v.as_str())
                    .map(|f| format!("{f}.{ext}"))
                    .unwrap_or_else(|| infer_filename_from_url(url));

                items.push(GalleryImageItem {
                    url: url.to_owned(),
                    filename,
                    image_type: ext,
                    width,
                    height,
                    size_bytes,
                    title,
                    source: "gallery-dl".to_owned(),
                });
            }
        }
    }

    items
}

/// Probes an image gallery URL using `gallery-dl` (for Flickr, Imgur, DeviantArt, etc.) or HTML high-res extraction.
pub async fn probe_image_gallery_url(
    raw_url: &str,
    use_gallery_dl: bool,
    cookies_from_browser: Option<&str>,
) -> Result<GalleryProbeResult, EngineError> {
    let valid_url = crate::validate_http_url(raw_url)?;
    let provider = classify_gallery_provider(&valid_url).to_owned();
    let mut warnings = Vec::new();

    if use_gallery_dl || provider != "web" {
        let mut gdl_path = detect_gallery_dl().gallery_dl_path;
        if gdl_path.is_none() && use_gallery_dl {
            match ensure_gallery_dl_installed().await {
                Ok(installed) => gdl_path = Some(installed),
                Err(err) => warnings.push(format!(
                    "gallery-dl auto-setup failed ({err}); using HTML fallback for {provider}"
                )),
            }
        }
        if let Some(gdl) = gdl_path {
            let mut cmd = Command::new(&gdl);
            #[cfg(windows)]
            {
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            if Path::new(&gdl)
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("dropdock-tools.exe"))
            {
                cmd.arg("gallery-dl");
            }
            cmd.arg("--dump-json");
            if let Some(browser) = cookies_from_browser.map(str::trim).filter(|b| !b.is_empty()) {
                cmd.args(["--cookies-from-browser", browser]);
            }
            cmd.arg(&valid_url);
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

            if let Ok(output) = cmd.output().await
                && output.status.success()
            {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let images = parse_gallery_dl_json(&stdout);
                if !images.is_empty() {
                    return Ok(GalleryProbeResult {
                        root_url: valid_url,
                        provider,
                        used_gallery_dl: true,
                        images,
                        warnings,
                    });
                }
            } else {
                warnings.push("gallery-dl probe did not return entries; falling back to HTML high-res extractor".to_owned());
            }
        } else if provider != "web" {
            warnings.push(format!(
                "gallery-dl not found on PATH; using HTML fallback for {provider}"
            ));
        }
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("DropDock/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|err| EngineError::Io(err.to_string()))?;

    let mut resp = client
        .get(&valid_url)
        .send()
        .await
        .map_err(|err| EngineError::Io(err.to_string()))?;
    let final_url = resp.url().to_string();

    let mut buffer = Vec::with_capacity(64 * 1024);
    while buffer.len() < MAX_GALLERY_HTML_BYTES {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                let take = chunk.len().min(MAX_GALLERY_HTML_BYTES - buffer.len());
                buffer.extend_from_slice(&chunk[..take]);
                if take < chunk.len() {
                    break;
                }
            }
            Ok(None) => break,
            Err(err) => {
                warnings.push(err.to_string());
                break;
            }
        }
    }

    let html = String::from_utf8_lossy(&buffer);
    let images = extract_gallery_images_from_html(&final_url, &html);

    Ok(GalleryProbeResult {
        root_url: valid_url,
        provider,
        used_gallery_dl: false,
        images,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_largest_srcset_and_anchor_fullres_images() {
        let html = r#"
        <html><body>
          <a href="/full/hero-4k.png"><img src="/thumbs/hero-small.jpg" width="200" height="120" /></a>
          <img srcset="/img/pic-400.webp 400w, /img/pic-1920.webp 1920w" alt="Landscape" />
        </body></html>
        "#;
        let imgs = extract_gallery_images_from_html("https://gallery.example.org/album", html);
        assert!(imgs.iter().any(|i| i.url == "https://gallery.example.org/full/hero-4k.png"));
        let webp = imgs
            .iter()
            .find(|i| i.url == "https://gallery.example.org/img/pic-1920.webp")
            .expect("should pick 1920w srcset");
        assert_eq!(webp.image_type, "webp");
        assert_eq!(webp.width, Some(1920));
    }

    #[test]
    fn parses_gallery_dl_json_for_flickr_imgur_deviantart() {
        let sample = r#"[
          [3, "https://live.staticflickr.com/1234/photo_o.jpg", {"filename": "sunset", "extension": "jpg", "width": 3840, "height": 2160, "filesize": 2450000, "title": "Sunset"}],
          [3, "https://i.imgur.com/abcdef.png", {"filename": "diagram", "extension": "png", "width": 1600, "height": 900}]
        ]"#;
        let items = parse_gallery_dl_json(sample);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].filename, "sunset.jpg");
        assert_eq!(items[0].width, Some(3840));
        assert_eq!(items[0].size_bytes, Some(2_450_000));
        assert_eq!(items[1].image_type, "png");
        assert_eq!(classify_gallery_provider("https://www.flickr.com/photos/user/albums/1"), "flickr");
        assert_eq!(classify_gallery_provider("https://imgur.com/a/xyz"), "imgur");
        assert_eq!(classify_gallery_provider("https://www.deviantart.com/artist/gallery"), "deviantart");
    }
}
