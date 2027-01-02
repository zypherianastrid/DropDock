use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::error::EngineError;

const DIRECT_MEDIA_EXTENSIONS: &[&str] = &[
    ".mp4", ".webm", ".mkv", ".mov", ".m4v", ".avi", ".flv", ".wmv", ".ts",
    ".m4a", ".mp3", ".opus", ".flac", ".wav", ".ogg", ".aac",
];

/// Returns `true` when `raw_url` (or `source == Some("floating-video-button")`) represents a
/// video-hosting webpage (e.g. YouTube, Vimeo, TikTok, Twitch) rather than a direct media binary,
/// so DropDock routes it through `yt-dlp` instead of downloading raw HTML.
pub fn is_video_page_url(raw_url: &str, source: Option<&str>) -> bool {
    let Ok(parsed) = url::Url::parse(raw_url.trim()) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let path_lower = parsed.path().to_ascii_lowercase();
    if DIRECT_MEDIA_EXTENSIONS
        .iter()
        .any(|ext| path_lower.ends_with(ext))
    {
        return false;
    }
    if source == Some("floating-video-button") {
        return true;
    }
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    let host = host.trim_start_matches("www.");
    if matches!(
        host,
        "youtube.com"
            | "m.youtube.com"
            | "music.youtube.com"
            | "youtu.be"
            | "youtube-nocookie.com"
            | "vimeo.com"
            | "player.vimeo.com"
            | "dailymotion.com"
            | "dai.ly"
            | "twitch.tv"
            | "clips.twitch.tv"
            | "tiktok.com"
            | "bilibili.com"
            | "b23.tv"
            | "fb.watch"
            | "rumble.com"
            | "odysee.com"
    ) {
        return true;
    }
    if (host.ends_with(".youtube.com") || host.ends_with(".tiktok.com"))
        && !path_lower.is_empty()
    {
        return true;
    }
    if (host == "facebook.com" || host == "m.facebook.com")
        && (path_lower.contains("/watch")
            || path_lower.contains("/reel")
            || path_lower.contains("/videos"))
    {
        return true;
    }
    if host == "instagram.com"
        && (path_lower.starts_with("/reel/")
            || path_lower.starts_with("/p/")
            || path_lower.starts_with("/tv/"))
    {
        return true;
    }
    if (host == "x.com" || host == "twitter.com") && path_lower.contains("/status/") {
        return true;
    }
    false
}

/// Cleans a page title into a safe `.mp4` filename hint for video downloads.
pub fn normalize_video_filename_hint(raw_title: Option<&str>) -> String {
    let stripped = raw_title
        .unwrap_or("")
        .trim()
        .trim_end_matches(" - YouTube")
        .trim_end_matches(" | YouTube")
        .trim();
    let cleaned = crate::filename::sanitize_windows_filename(stripped);
    if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("download.bin") {
        return "video.mp4".to_owned();
    }
    let lower = cleaned.to_ascii_lowercase();
    if lower.ends_with(".mp4")
        || lower.ends_with(".mkv")
        || lower.ends_with(".webm")
        || lower.ends_with(".m4a")
        || lower.ends_with(".mp3")
    {
        cleaned
    } else {
        format!("{cleaned}.mp4")
    }
}

/// Audio conversion target when downloading audio-only media via yt-dlp + FFmpeg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MediaAudioFormat {
    #[default]
    Original,
    Mp3,
    Opus,
    Flac,
}

impl MediaAudioFormat {
    pub fn yt_dlp_arg(self) -> Option<&'static str> {
        match self {
            Self::Original => None,
            Self::Mp3 => Some("mp3"),
            Self::Opus => Some("opus"),
            Self::Flac => Some("flac"),
        }
    }
}

/// Availability of external `yt-dlp` and `ffmpeg` binaries on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MediaToolsStatus {
    pub yt_dlp_available: bool,
    pub yt_dlp_path: Option<String>,
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
}

/// Selectable video/audio quality format discovered by `yt-dlp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormatOption {
    pub format_id: String,
    pub label: String,
    pub ext: String,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub has_video: bool,
    pub has_audio: bool,
    pub filesize_bytes: Option<u64>,
}

/// Individual video entry inside a YouTube playlist or channel probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MediaPlaylistEntry {
    pub index: u32,
    pub id: String,
    pub title: String,
    pub url: String,
    pub duration_secs: Option<u64>,
}

/// Probed media metadata for a single webpage video, playlist, or channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MediaProbeResult {
    pub url: String,
    pub title: String,
    pub extractor: Option<String>,
    pub is_playlist: bool,
    pub is_channel: bool,
    pub duration_secs: Option<u64>,
    pub thumbnail: Option<String>,
    pub formats: Vec<MediaFormatOption>,
    pub subtitle_langs: Vec<String>,
    pub entries: Vec<MediaPlaylistEntry>,
}

/// Options for enqueuing a `yt-dlp` + `FFmpeg` media/playlist/channel download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MediaDownloadInput {
    pub library_id: String,
    pub url: String,
    pub save_dir: String,
    pub title_override: Option<String>,
    pub format_id: Option<String>,
    pub selected_indices: Option<Vec<u32>>,
    pub download_subtitles: bool,
    pub subtitle_langs: Option<String>,
    pub embed_subtitles: bool,
    pub audio_only: bool,
    pub audio_format: MediaAudioFormat,
    pub cookies_from_browser: Option<String>,
    pub cookies_header: Option<String>,
    pub start_paused: bool,
    #[serde(default)]
    #[specta(optional)]
    pub sponsorblock_remove: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub sponsorblock_mark: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub embed_chapters: Option<bool>,
}

fn managed_tools_dir() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local").join("share")))?;
    Some(base.join("DropDock").join("tools"))
}

fn find_binary(candidates: &[&str], env_override: &str) -> Option<String> {
    if let Ok(explicit) = std::env::var(env_override) {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() && Path::new(trimmed).exists() {
            return Some(trimmed.to_owned());
        }
    }
    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
    {
        for name in candidates {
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
    if let Some(tools_dir) = managed_tools_dir() {
        for name in candidates {
            let managed = tools_dir.join(name);
            if managed.is_file() {
                return Some(managed.to_string_lossy().into_owned());
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in candidates {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate.to_string_lossy().into_owned());
                }
            }
        }
    }
    // Check common Windows WinGet / Scoop / Chocolatey locations
    let mut extra_dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Some(local_app) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from) {
        extra_dirs.push(local_app.join("Microsoft").join("WinGet").join("Links"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from) {
        extra_dirs.push(profile.join("scoop").join("shims"));
    }
    extra_dirs.push(std::path::PathBuf::from(r"C:\ProgramData\chocolatey\bin"));
    for dir in extra_dirs {
        for name in candidates {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    None
}

fn is_unified_tools_binary(path: &str) -> bool {
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("dropdock-tools.exe"))
}

async fn ensure_ytdlp_installed() -> Result<String, EngineError> {
    crate::helpers::ensure_ytdlp_ready().await
}

/// Detects whether `yt-dlp` and `ffmpeg` are available for video & audio processing.
pub fn detect_media_tools() -> MediaToolsStatus {
    let yt_dlp_path = find_binary(
        &["yt-dlp.exe", "yt-dlp", "dropdock-tools.exe"],
        "DROPDOCK_YTDLP_PATH",
    );
    let ffmpeg_path = find_binary(&["ffmpeg.exe", "ffmpeg"], "DROPDOCK_FFMPEG_PATH");
    MediaToolsStatus {
        yt_dlp_available: yt_dlp_path.is_some(),
        yt_dlp_path,
        ffmpeg_available: ffmpeg_path.is_some(),
        ffmpeg_path,
    }
}

/// Parses `yt-dlp --dump-single-json` output into a structured `MediaProbeResult`.
pub fn parse_ytdlp_probe_json(raw_url: &str, json_str: &str) -> Result<MediaProbeResult, EngineError> {
    let val: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|err| EngineError::Serialization(format!("invalid yt-dlp JSON: {err}")))?;

    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Untitled Media")
        .to_owned();
    let extractor = val
        .get("extractor_key")
        .or_else(|| val.get("extractor"))
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let kind = val.get("_type").and_then(|v| v.as_str()).unwrap_or("video");
    let is_playlist = kind == "playlist" || val.get("entries").is_some();
    let is_channel = is_playlist
        && (raw_url.contains("/@")
            || raw_url.contains("/channel/")
            || raw_url.contains("/c/")
            || raw_url.contains("/user/")
            || val
                .get("webpage_url_basename")
                .and_then(|v| v.as_str())
                .is_some_and(|b| b == "videos" || b == "streams"));

    let duration_secs = val.get("duration").and_then(|v| v.as_f64()).map(|d| d.max(0.0) as u64);
    let thumbnail = val.get("thumbnail").and_then(|v| v.as_str()).map(str::to_owned);

    let mut formats = Vec::new();
    if let Some(arr) = val.get("formats").and_then(|v| v.as_array()) {
        for f in arr {
            let Some(format_id) = f.get("format_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let ext = f.get("ext").and_then(|v| v.as_str()).unwrap_or("mp4").to_owned();
            let vcodec = f.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
            let acodec = f.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            let has_video = vcodec != "none";
            let has_audio = acodec != "none";
            if !has_video && !has_audio {
                continue;
            }
            let height = f.get("height").and_then(|v| v.as_u64()).and_then(|h| u32::try_from(h).ok());
            let fps = f.get("fps").and_then(|v| v.as_f64()).map(|x| x.round() as u32);
            let filesize_bytes = f
                .get("filesize")
                .or_else(|| f.get("filesize_approx"))
                .and_then(|v| v.as_u64());
            let quality_note = if let Some(h) = height {
                if let Some(rate) = fps.filter(|&r| r > 30) {
                    format!("{h}p{rate}")
                } else {
                    format!("{h}p")
                }
            } else if has_video {
                "Video".to_owned()
            } else {
                let abr = f.get("abr").and_then(|v| v.as_f64()).map(|a| format!("{}kbps", a.round() as u32));
                abr.unwrap_or_else(|| "Audio".to_owned())
            };
            let kind_tag = match (has_video, has_audio) {
                (true, true) => "Video+Audio",
                (true, false) => "Video",
                (false, true) => "Audio",
                (false, false) => "",
            };
            let label = format!("{quality_note} · {} ({kind_tag})", ext.to_ascii_uppercase());
            formats.push(MediaFormatOption {
                format_id: format_id.to_owned(),
                label,
                ext,
                height,
                fps,
                has_video,
                has_audio,
                filesize_bytes,
            });
        }
    }
    formats.sort_by(|a, b| b.height.cmp(&a.height).then_with(|| b.has_audio.cmp(&a.has_audio)));

    let mut subtitle_langs = Vec::new();
    for key in ["subtitles", "automatic_captions"] {
        if let Some(obj) = val.get(key).and_then(|v| v.as_object()) {
            for lang in obj.keys() {
                if !subtitle_langs.contains(lang) {
                    subtitle_langs.push(lang.clone());
                }
            }
        }
    }
    subtitle_langs.sort();

    let mut entries = Vec::new();
    if let Some(arr) = val.get("entries").and_then(|v| v.as_array()) {
        for (idx, entry) in arr.iter().enumerate() {
            let entry_title = entry
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Untitled")
                .to_owned();
            let entry_id = entry
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let entry_url = entry
                .get("webpage_url")
                .or_else(|| entry.get("url"))
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if !entry_id.is_empty() {
                        format!("https://www.youtube.com/watch?v={entry_id}")
                    } else {
                        raw_url.to_owned()
                    }
                });
            let entry_dur = entry
                .get("duration")
                .and_then(|v| v.as_f64())
                .map(|d| d.max(0.0) as u64);
            entries.push(MediaPlaylistEntry {
                index: u32::try_from(idx + 1).unwrap_or(u32::MAX),
                id: entry_id,
                title: entry_title,
                url: entry_url,
                duration_secs: entry_dur,
            });
        }
    }

    Ok(MediaProbeResult {
        url: raw_url.trim().to_owned(),
        title,
        extractor,
        is_playlist,
        is_channel,
        duration_secs,
        thumbnail,
        formats,
        subtitle_langs,
        entries,
    })
}

/// Probes a webpage video, YouTube playlist, or channel via `yt-dlp`.
pub async fn probe_media_url(
    raw_url: &str,
    cookies_from_browser: Option<&str>,
) -> Result<MediaProbeResult, EngineError> {
    let valid_url = crate::validate_http_url(raw_url)?;
    let ytdlp = ensure_ytdlp_installed().await?;

    let mut cmd = Command::new(&ytdlp);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if is_unified_tools_binary(&ytdlp) {
        cmd.arg("yt-dlp");
    }
    cmd.args(["--dump-single-json", "--flat-playlist", "--no-warnings"]);
    if let Some(browser) = cookies_from_browser.map(str::trim).filter(|b| !b.is_empty()) {
        cmd.args(["--cookies-from-browser", browser]);
    }
    cmd.arg(&valid_url);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let output = cmd
        .output()
        .await
        .map_err(|err| EngineError::Io(format!("failed to invoke yt-dlp: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(EngineError::Io(if stderr.is_empty() {
            "yt-dlp failed to probe URL".to_owned()
        } else {
            stderr
        }));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_ytdlp_probe_json(&valid_url, &stdout)
}

/// Structured live telemetry emitted by `run_ytdlp_download`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MediaProgressUpdate {
    pub percent: f64,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub speed_bps: Option<u64>,
}

/// Parses `DROPDOCK_PROG|<downloaded>|<total>|<speed>|<pct>` or standard `yt-dlp --newline` progress lines.
pub fn parse_ytdlp_progress_update(line: &str) -> Option<MediaProgressUpdate> {
    if let Some(rest) = line.strip_prefix("DROPDOCK_PROG|") {
        let mut parts = rest.split('|');
        let dl = parts.next().and_then(|s| s.trim().parse::<u64>().ok());
        let total = parts
            .next()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .map(|v| v.max(0.0) as u64)
            .filter(|&v| v > 0);
        let speed = parts
            .next()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .map(|v| v.max(0.0) as u64);
        let pct_raw = parts
            .next()
            .and_then(|s| s.trim().trim_end_matches('%').trim().parse::<f64>().ok());
        let percent = pct_raw
            .or_else(|| {
                dl.zip(total)
                    .map(|(d, t)| ((d as f64) / (t as f64) * 100.0).clamp(0.0, 100.0))
            })
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        return Some(MediaProgressUpdate {
            percent,
            downloaded_bytes: dl,
            total_bytes: total,
            speed_bps: speed,
        });
    }
    let (pct, speed) = parse_ytdlp_progress_line(line)?;
    Some(MediaProgressUpdate {
        percent: pct,
        downloaded_bytes: None,
        total_bytes: None,
        speed_bps: speed,
    })
}

/// Builds `yt-dlp` CLI arguments for downloading video/playlist/channel with FFmpeg subtitles and audio conversion.
pub fn build_ytdlp_download_args(
    opts: &MediaDownloadInput,
    output_template: &Path,
    ffmpeg_path: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "--newline".to_owned(),
        "--progress".to_owned(),
        "--progress-template".to_owned(),
        "download:DROPDOCK_PROG|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s|%(progress.speed)s|%(progress._percent_str)s".to_owned(),
        "--concurrent-fragments".to_owned(),
        "4".to_owned(),
        "--no-warnings".to_owned(),
        "-o".to_owned(),
        output_template.to_string_lossy().into_owned(),
    ];

    if let Some(ffmpeg) = ffmpeg_path {
        args.push("--ffmpeg-location".to_owned());
        args.push(ffmpeg.to_owned());
    }

    if let Some(browser) = opts
        .cookies_from_browser
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--cookies-from-browser".to_owned());
        args.push(browser.to_owned());
    }

    let is_youtube = opts.url.to_ascii_lowercase().contains("youtube.com")
        || opts.url.to_ascii_lowercase().contains("youtu.be");
    if !is_youtube
        && let Some(cookie_hdr) = opts
            .cookies_header
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        args.push("--add-header".to_owned());
        args.push(format!("Cookie:{cookie_hdr}"));
    }

    if let Some(indices) = opts.selected_indices.as_ref().filter(|v| !v.is_empty()) {
        let joined = indices
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        args.push("--playlist-items".to_owned());
        args.push(joined);
    }

    if opts.audio_only {
        args.push("-x".to_owned());
        if let Some(fmt) = opts.audio_format.yt_dlp_arg() {
            args.push("--audio-format".to_owned());
            args.push(fmt.to_owned());
        }
    } else {
        if ffmpeg_path.is_some() {
            args.push("--merge-output-format".to_owned());
            args.push("mp4".to_owned());
        }
        args.push("-f".to_owned());
        args.push(format_selector_for_options(opts, ffmpeg_path.is_some()));
    }

    if opts.download_subtitles {
        args.push("--write-subs".to_owned());
        args.push("--write-auto-subs".to_owned());
        let langs = opts
            .subtitle_langs
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("en.*,id.*");
        args.push("--sub-langs".to_owned());
        args.push(langs.to_owned());
        if opts.embed_subtitles && !opts.audio_only {
            args.push("--embed-subs".to_owned());
        }
    }

    if let Some(sb_remove) = opts
        .sponsorblock_remove
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--sponsorblock-remove".to_owned());
        args.push(sb_remove.to_owned());
    }
    if let Some(sb_mark) = opts
        .sponsorblock_mark
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--sponsorblock-mark".to_owned());
        args.push(sb_mark.to_owned());
    }
    if opts.embed_chapters.unwrap_or(false) && ffmpeg_path.is_some() {
        args.push("--embed-chapters".to_owned());
    }

    args.push(opts.url.trim().to_owned());
    args
}

/// Parses a `yt-dlp --newline` progress line (`[download]  42.5% of ~  100.00MiB at  5.00MiB/s ...`).
pub fn parse_ytdlp_progress_line(line: &str) -> Option<(f64, Option<u64>)> {
    if !line.contains("[download]") || !line.contains('%') {
        return None;
    }
    let after_tag = line.split("[download]").nth(1)?;
    let pct_str = after_tag.split('%').next()?.trim();
    let pct = pct_str.parse::<f64>().ok()?.clamp(0.0, 100.0);
    Some((pct, None))
}

/// Executes a `yt-dlp` (+ `FFmpeg`) download task with cancellation and rich progress callbacks.
pub async fn run_ytdlp_download<F>(
    opts: &MediaDownloadInput,
    output_template: &Path,
    cancel: CancellationToken,
    mut on_progress: F,
) -> Result<(), EngineError>
where
    F: FnMut(MediaProgressUpdate) + Send,
{
    let ytdlp = ensure_ytdlp_installed().await?;
    let mut tools = detect_media_tools();
    if tools.ffmpeg_path.is_none()
        && let Ok(ff) = crate::helpers::ensure_ffmpeg_ready().await
    {
        tools.ffmpeg_path = Some(ff);
    }
    let args = build_ytdlp_download_args(opts, output_template, tools.ffmpeg_path.as_deref());

    let mut cmd = Command::new(&ytdlp);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if is_unified_tools_binary(&ytdlp) {
        cmd.arg("yt-dlp");
    }
    let mut child = cmd
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| EngineError::Io(format!("failed to start yt-dlp: {err}")))?;

    let stderr_handle = child.stderr.take().map(|err_pipe| {
        tokio::spawn(async move {
            let mut err_lines = Vec::new();
            let mut reader = BufReader::new(err_pipe).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if err_lines.len() < 20 {
                    err_lines.push(line);
                }
            }
            err_lines.join("\n")
        })
    });

    let stdout = child.stdout.take();
    if let Some(out) = stdout {
        let mut lines = BufReader::new(out).lines();
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    return Err(EngineError::Conflict("media download cancelled".to_owned()));
                }
                res = lines.next_line() => {
                    match res {
                        Ok(Some(line)) => {
                            if let Some(update) = parse_ytdlp_progress_update(&line) {
                                on_progress(update);
                            }
                        }
                        Ok(None) => break,
                        Err(err) => return Err(EngineError::Io(err.to_string())),
                    }
                }
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|err| EngineError::Io(format!("failed waiting for yt-dlp: {err}")))?;
    let stderr_msg = match stderr_handle {
        Some(h) => h.await.unwrap_or_default(),
        None => String::new(),
    };
    if !status.success() {
        let detail = stderr_msg.trim();
        return Err(EngineError::Io(if detail.is_empty() {
            format!("yt-dlp exited with status {}", status.code().unwrap_or(-1))
        } else {
            detail.to_owned()
        }));
    }
    Ok(())
}

/// Builds the `yt-dlp -f` format selector for resolution caps (`360`..`1080`), audio-only, or best quality.
pub fn format_selector_for_options(opts: &MediaDownloadInput, has_ffmpeg: bool) -> String {
    if opts.audio_only {
        return "bestaudio[ext=m4a]/bestaudio/best".to_owned();
    }
    if let Some(fmt) = opts
        .format_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("best"))
    {
        if fmt.chars().all(|c| c.is_ascii_digit()) {
            return if has_ffmpeg {
                format!(
                    "bestvideo[height<={fmt}][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<={fmt}]+bestaudio/best[height<={fmt}]/best"
                )
            } else {
                format!("b[height<={fmt}][ext=mp4]/b[height<={fmt}]/best")
            };
        }
        return if has_ffmpeg {
            format!("{fmt}+bestaudio/best/{fmt}")
        } else {
            format!("{fmt}/best[ext=mp4]/best")
        };
    }
    if has_ffmpeg {
        "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best".to_owned()
    } else {
        "b[ext=mp4]/b/bestvideo+bestaudio/best".to_owned()
    }
}

/// Direct HTTP/HTTPS stream resolved by `yt-dlp -j` for multi-segment downloading.
#[derive(Debug, Clone)]
pub struct ResolvedMediaStream {
    pub url: String,
    pub ext: String,
    pub total_bytes: Option<u64>,
    pub headers: Vec<(String, String)>,
}

/// Resolved direct stream set for a single media URL.
#[derive(Debug, Clone)]
pub struct ResolvedYtdlpDownload {
    pub streams: Vec<ResolvedMediaStream>,
}

fn parse_stream_entry(val: &serde_json::Value) -> Option<ResolvedMediaStream> {
    let url = val.get("url")?.as_str()?.trim().to_owned();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }
    let protocol = val
        .get("protocol")
        .and_then(|v| v.as_str())
        .unwrap_or("https")
        .to_ascii_lowercase();
    if protocol != "http" && protocol != "https" {
        return None;
    }
    let ext = val
        .get("ext")
        .and_then(|v| v.as_str())
        .unwrap_or("mp4")
        .to_owned();
    let total_bytes = val
        .get("filesize")
        .and_then(|v| v.as_u64())
        .or_else(|| val.get("filesize_approx").and_then(|v| v.as_u64()));
    let mut headers = Vec::new();
    if let Some(obj) = val.get("http_headers").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                headers.push((k.clone(), s.to_owned()));
            }
        }
    }
    Some(ResolvedMediaStream {
        url,
        ext,
        total_bytes,
        headers,
    })
}

/// Resolves direct video/audio HTTP stream URLs via `yt-dlp -j` for DropDock's multi-segment downloader.
pub async fn resolve_ytdlp_streams(
    opts: &MediaDownloadInput,
    has_ffmpeg: bool,
) -> Result<ResolvedYtdlpDownload, EngineError> {
    if opts.download_subtitles || opts.selected_indices.as_ref().is_some_and(|v| !v.is_empty()) {
        return Err(EngineError::InvalidInput(
            "multi-segment resolver applies only to single media without subtitles".to_owned(),
        ));
    }
    let ytdlp = ensure_ytdlp_installed().await?;
    let selector = format_selector_for_options(opts, has_ffmpeg);
    let mut cmd = Command::new(&ytdlp);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if is_unified_tools_binary(&ytdlp) {
        cmd.arg("yt-dlp");
    }
    cmd.arg("-j")
        .arg("--no-warnings")
        .arg("--no-playlist")
        .arg("-f")
        .arg(&selector);
    if let Some(browser) = opts
        .cookies_from_browser
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        cmd.arg("--cookies-from-browser").arg(browser);
    }
    cmd.arg(opts.url.trim());

    let output = tokio::time::timeout(std::time::Duration::from_secs(30), cmd.output())
        .await
        .map_err(|_| EngineError::Io("yt-dlp stream resolution timed out".to_owned()))?
        .map_err(|err| EngineError::Io(format!("failed to invoke yt-dlp -j: {err}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(EngineError::Io(if stderr.is_empty() {
            "yt-dlp -j failed".to_owned()
        } else {
            stderr
        }));
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|err| EngineError::Io(format!("invalid yt-dlp -j output: {err}")))?;

    let streams = if let Some(arr) = json.get("requested_formats").and_then(|v| v.as_array()) {
        if arr.is_empty() {
            return Err(EngineError::Io("empty requested_formats".to_owned()));
        }
        arr.iter()
            .map(parse_stream_entry)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| EngineError::Io("non-HTTP stream protocol in requested_formats".to_owned()))?
    } else {
        vec![
            parse_stream_entry(&json)
                .ok_or_else(|| EngineError::Io("non-HTTP stream protocol at root".to_owned()))?,
        ]
    };

    Ok(ResolvedYtdlpDownload { streams })
}

/// Merges downloaded video + audio streams into MP4, or converts a single audio stream to MP3 via FFmpeg.
pub async fn merge_media_streams_with_ffmpeg(
    ffmpeg_path: &str,
    inputs: &[PathBuf],
    output_path: &Path,
    audio_only_mp3: bool,
) -> Result<(), EngineError> {
    let mut cmd = Command::new(ffmpeg_path);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if is_unified_tools_binary(ffmpeg_path) {
        cmd.arg("ffmpeg");
    }
    cmd.arg("-y").arg("-loglevel").arg("error");
    for inp in inputs {
        cmd.arg("-i").arg(inp);
    }
    if audio_only_mp3 {
        cmd.arg("-vn")
            .arg("-codec:a")
            .arg("libmp3lame")
            .arg("-q:a")
            .arg("2");
    } else if inputs.len() >= 2 {
        cmd.arg("-c").arg("copy").arg("-movflags").arg("+faststart");
    } else {
        cmd.arg("-c").arg("copy");
    }
    cmd.arg(output_path);

    let output = cmd
        .output()
        .await
        .map_err(|err| EngineError::Io(format!("failed to invoke ffmpeg: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(EngineError::Io(if stderr.is_empty() {
            "ffmpeg merge failed".to_owned()
        } else {
            stderr
        }));
    }
    Ok(())
}

/// Target format for post-download FFmpeg conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MediaConvertFormat {
    Mp4,
    Mkv,
    Webm,
    Mp3,
    Opus,
    Flac,
}

impl MediaConvertFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
            Self::Mp3 => "mp3",
            Self::Opus => "opus",
            Self::Flac => "flac",
        }
    }
}

/// Result metadata returned by post-download FFmpeg **Convert** or **Make Smaller** tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MediaToolResult {
    pub output_path: String,
    pub size_bytes: u64,
    pub target_bytes: Option<u64>,
    pub video_bitrate_kbps: Option<u32>,
}

/// Computes target H.264 video bitrate (kbps) to fit a video of `duration_secs` inside `target_mb`.
pub fn compute_target_video_bitrate_kbps(
    target_mb: f64,
    duration_secs: f64,
    audio_bitrate_kbps: u32,
) -> u32 {
    if !target_mb.is_finite() || target_mb <= 0.0 || !duration_secs.is_finite() || duration_secs <= 0.0 {
        return 250;
    }
    // Leave 4% container/muxing overhead margin so the output stays under the requested cap.
    let total_kbits = target_mb * 1024.0 * 8.0 * 0.96;
    let total_kbps = total_kbits / duration_secs;
    let video_kbps = (total_kbps - f64::from(audio_bitrate_kbps)).floor();
    video_kbps.clamp(128.0, 50_000.0) as u32
}

/// Parses `Duration: HH:MM:SS.xx` from `ffmpeg -i <path>` stderr output.
pub fn parse_ffmpeg_duration_secs(stderr: &str) -> Option<f64> {
    let re = regex::Regex::new(r"Duration:\s*(\d+):(\d{2}):(\d{2}(?:\.\d+)?)").ok()?;
    let caps = re.captures(stderr)?;
    let h: f64 = caps.get(1)?.as_str().parse().ok()?;
    let m: f64 = caps.get(2)?.as_str().parse().ok()?;
    let s: f64 = caps.get(3)?.as_str().parse().ok()?;
    let total = h * 3600.0 + m * 60.0 + s;
    (total > 0.0).then_some(total)
}

/// Builds FFmpeg CLI arguments for converting a local media file to `format`.
pub fn build_ffmpeg_convert_args(
    input: &Path,
    output: &Path,
    format: MediaConvertFormat,
) -> Vec<String> {
    let mut args = vec![
        "-y".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-i".to_owned(),
        input.to_string_lossy().into_owned(),
    ];
    match format {
        MediaConvertFormat::Mp4 => {
            args.extend([
                "-c:v".to_owned(), "libx264".to_owned(),
                "-preset".to_owned(), "veryfast".to_owned(),
                "-crf".to_owned(), "23".to_owned(),
                "-c:a".to_owned(), "aac".to_owned(),
                "-movflags".to_owned(), "+faststart".to_owned(),
            ]);
        }
        MediaConvertFormat::Mkv => {
            args.extend(["-c".to_owned(), "copy".to_owned()]);
        }
        MediaConvertFormat::Webm => {
            args.extend([
                "-c:v".to_owned(), "libvpx-vp9".to_owned(),
                "-crf".to_owned(), "32".to_owned(),
                "-b:v".to_owned(), "0".to_owned(),
                "-c:a".to_owned(), "libopus".to_owned(),
            ]);
        }
        MediaConvertFormat::Mp3 => {
            args.extend([
                "-vn".to_owned(),
                "-c:a".to_owned(), "libmp3lame".to_owned(),
                "-q:a".to_owned(), "2".to_owned(),
            ]);
        }
        MediaConvertFormat::Opus => {
            args.extend([
                "-vn".to_owned(),
                "-c:a".to_owned(), "libopus".to_owned(),
                "-b:a".to_owned(), "128k".to_owned(),
            ]);
        }
        MediaConvertFormat::Flac => {
            args.extend([
                "-vn".to_owned(),
                "-c:a".to_owned(), "flac".to_owned(),
            ]);
        }
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

/// Builds FFmpeg CLI arguments for shrinking a video to fit inside a target file size.
pub fn build_ffmpeg_shrink_args(
    input: &Path,
    output: &Path,
    target_video_kbps: u32,
    audio_kbps: u32,
) -> Vec<String> {
    let maxrate = (target_video_kbps as f64 * 1.15).round() as u32;
    let bufsize = maxrate.saturating_mul(2);
    vec![
        "-y".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-i".to_owned(),
        input.to_string_lossy().into_owned(),
        "-c:v".to_owned(),
        "libx264".to_owned(),
        "-preset".to_owned(),
        "veryfast".to_owned(),
        "-b:v".to_owned(),
        format!("{target_video_kbps}k"),
        "-maxrate".to_owned(),
        format!("{maxrate}k"),
        "-bufsize".to_owned(),
        format!("{bufsize}k"),
        "-c:a".to_owned(),
        "aac".to_owned(),
        "-b:a".to_owned(),
        format!("{audio_kbps}k"),
        "-movflags".to_owned(),
        "+faststart".to_owned(),
        output.to_string_lossy().into_owned(),
    ]
}

fn default_tool_output_path(input: &Path, suffix: &str, ext: &str) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("media");
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{stem}{suffix}.{ext}"))
}

async fn probe_duration_with_ffmpeg(ffmpeg_path: &str, input: &Path) -> Result<f64, EngineError> {
    let mut cmd = Command::new(ffmpeg_path);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if is_unified_tools_binary(ffmpeg_path) {
        cmd.arg("ffmpeg");
    }
    let out = cmd
        .arg("-hide_banner")
        .arg("-i")
        .arg(input)
        .output()
        .await
        .map_err(|e| EngineError::Io(format!("failed probing media duration: {e}")))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    parse_ffmpeg_duration_secs(&stderr)
        .ok_or_else(|| EngineError::Io("unable to detect video duration with ffmpeg".to_owned()))
}

/// Converts a local media file to another container or audio format using FFmpeg.
pub async fn run_ffmpeg_convert(
    input_path: &Path,
    output_path: Option<&Path>,
    format: MediaConvertFormat,
) -> Result<MediaToolResult, EngineError> {
    if !input_path.is_file() {
        return Err(EngineError::NotFound(format!(
            "media file '{}' does not exist",
            input_path.display()
        )));
    }
    let ffmpeg = crate::helpers::ensure_ffmpeg_ready().await?;
    let target = output_path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_tool_output_path(input_path, "-converted", format.extension()));
    let args = build_ffmpeg_convert_args(input_path, &target, format);
    let mut cmd = Command::new(&ffmpeg);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if is_unified_tools_binary(&ffmpeg) {
        cmd.arg("ffmpeg");
    }
    let out = cmd
        .args(&args)
        .output()
        .await
        .map_err(|e| EngineError::Io(format!("ffmpeg convert failed to start: {e}")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(EngineError::Io(if stderr.is_empty() {
            "ffmpeg convert failed".to_owned()
        } else {
            stderr
        }));
    }
    let size_bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    Ok(MediaToolResult {
        output_path: target.to_string_lossy().into_owned(),
        size_bytes,
        target_bytes: None,
        video_bitrate_kbps: None,
    })
}

/// Compresses a local video to fit under `target_mb` megabytes using FFmpeg.
pub async fn run_ffmpeg_shrink(
    input_path: &Path,
    output_path: Option<&Path>,
    target_mb: f64,
    duration_secs_hint: Option<f64>,
) -> Result<MediaToolResult, EngineError> {
    if !input_path.is_file() {
        return Err(EngineError::NotFound(format!(
            "media file '{}' does not exist",
            input_path.display()
        )));
    }
    if !target_mb.is_finite() || target_mb < 0.5 {
        return Err(EngineError::InvalidInput(
            "target size must be at least 0.5 MB".to_owned(),
        ));
    }
    let ffmpeg = crate::helpers::ensure_ffmpeg_ready().await?;
    let duration_secs = match duration_secs_hint {
        Some(d) if d.is_finite() && d > 0.0 => d,
        _ => probe_duration_with_ffmpeg(&ffmpeg, input_path).await?,
    };
    let audio_kbps = if target_mb <= 10.0 { 64 } else { 128 };
    let video_kbps = compute_target_video_bitrate_kbps(target_mb, duration_secs, audio_kbps);
    let suffix = format!("-{}mb", target_mb.round() as u64);
    let target = output_path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_tool_output_path(input_path, &suffix, "mp4"));
    let args = build_ffmpeg_shrink_args(input_path, &target, video_kbps, audio_kbps);
    let mut cmd = Command::new(&ffmpeg);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if is_unified_tools_binary(&ffmpeg) {
        cmd.arg("ffmpeg");
    }
    let out = cmd
        .args(&args)
        .output()
        .await
        .map_err(|e| EngineError::Io(format!("ffmpeg shrink failed to start: {e}")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(EngineError::Io(if stderr.is_empty() {
            "ffmpeg shrink failed".to_owned()
        } else {
            stderr
        }));
    }
    let size_bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    let target_bytes = (target_mb * 1024.0 * 1024.0).round() as u64;
    Ok(MediaToolResult {
        output_path: target.to_string_lossy().into_owned(),
        size_bytes,
        target_bytes: Some(target_bytes),
        video_bitrate_kbps: Some(video_kbps),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_video_and_playlist_ytdlp_json() {
        let single_json = r#"{
            "title": "Sample Video",
            "extractor_key": "Youtube",
            "duration": 125.4,
            "formats": [
                {"format_id": "137", "ext": "mp4", "vcodec": "avc1", "acodec": "none", "height": 1080, "fps": 60},
                {"format_id": "22", "ext": "mp4", "vcodec": "avc1", "acodec": "mp4a", "height": 720, "fps": 30},
                {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "abr": 160.0}
            ],
            "subtitles": {"en": [], "id": []}
        }"#;
        let parsed = parse_ytdlp_probe_json("https://youtube.com/watch?v=abc", single_json).unwrap();
        assert_eq!(parsed.title, "Sample Video");
        assert!(!parsed.is_playlist);
        assert_eq!(parsed.formats.len(), 3);
        assert_eq!(parsed.formats[0].height, Some(1080));
        assert_eq!(parsed.subtitle_langs, vec!["en", "id"]);

        let playlist_json = r#"{
            "_type": "playlist",
            "title": "Dev Channel",
            "entries": [
                {"id": "v1", "title": "Part 1", "duration": 60},
                {"id": "v2", "title": "Part 2", "duration": 90}
            ]
        }"#;
        let ch = parse_ytdlp_probe_json("https://youtube.com/@dev/videos", playlist_json).unwrap();
        assert!(ch.is_playlist);
        assert!(ch.is_channel);
        assert_eq!(ch.entries.len(), 2);
        assert_eq!(ch.entries[0].url, "https://www.youtube.com/watch?v=v1");
    }

    #[test]
    fn builds_ytdlp_args_for_audio_conversion_subtitles_and_cookies() {
        let opts = MediaDownloadInput {
            library_id: "default".to_owned(),
            url: "https://youtube.com/playlist?list=PL123".to_owned(),
            save_dir: "C:\\Downloads".to_owned(),
            title_override: None,
            format_id: None,
            selected_indices: Some(vec![1, 3]),
            download_subtitles: true,
            subtitle_langs: Some("en,id".to_owned()),
            embed_subtitles: true,
            audio_only: true,
            audio_format: MediaAudioFormat::Opus,
            cookies_from_browser: Some("chrome".to_owned()),
            cookies_header: None,
            start_paused: false,
            sponsorblock_remove: Some("sponsor,intro".to_owned()),
            sponsorblock_mark: Some("outro".to_owned()),
            embed_chapters: Some(true),
        };
        let args = build_ytdlp_download_args(
            &opts,
            Path::new("C:\\Downloads\\%(title)s.%(ext)s"),
            Some("C:\\tools\\ffmpeg.exe"),
        );
        assert!(args.contains(&"--ffmpeg-location".to_owned()));
        assert!(args.contains(&"--cookies-from-browser".to_owned()));
        assert!(args.contains(&"chrome".to_owned()));
        assert!(args.contains(&"--playlist-items".to_owned()));
        assert!(args.contains(&"1,3".to_owned()));
        assert!(args.contains(&"-x".to_owned()));
        assert!(args.contains(&"--audio-format".to_owned()));
        assert!(args.contains(&"opus".to_owned()));
        assert!(args.contains(&"--write-subs".to_owned()));
        assert!(!args.contains(&"--embed-subs".to_owned()));
        assert!(args.contains(&"--sponsorblock-remove".to_owned()));
        assert!(args.contains(&"sponsor,intro".to_owned()));
        assert!(args.contains(&"--sponsorblock-mark".to_owned()));
        assert!(args.contains(&"outro".to_owned()));
        assert!(args.contains(&"--embed-chapters".to_owned()));
    }

    #[test]
    fn parses_ytdlp_progress_percentage() {
        let (pct, _) = parse_ytdlp_progress_line("[download]  42.5% of ~  120.00MiB at    4.50MiB/s ETA 00:15").unwrap();
        assert!((pct - 42.5).abs() < 0.01);

        let rich = parse_ytdlp_progress_update("DROPDOCK_PROG|1048576|2097152|524288.0| 50.0%").unwrap();
        assert_eq!(rich.downloaded_bytes, Some(1_048_576));
        assert_eq!(rich.total_bytes, Some(2_097_152));
        assert_eq!(rich.speed_bps, Some(524_288));
        assert!((rich.percent - 50.0).abs() < 0.01);

        let fallback = parse_ytdlp_progress_update("[download]  75.0% of ~  10.00MiB at  1.00MiB/s").unwrap();
        assert!((fallback.percent - 75.0).abs() < 0.01);
        assert_eq!(fallback.downloaded_bytes, None);
    }

    #[test]
    fn builds_ytdlp_args_for_youtube_without_cookie_header_leak() {
        let opts = MediaDownloadInput {
            library_id: "default".to_owned(),
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".to_owned(),
            save_dir: "C:\\Downloads".to_owned(),
            title_override: None,
            format_id: None,
            selected_indices: None,
            download_subtitles: false,
            subtitle_langs: None,
            embed_subtitles: false,
            audio_only: false,
            audio_format: MediaAudioFormat::Original,
            cookies_from_browser: None,
            cookies_header: Some("SID=secret".to_owned()),
            start_paused: false,
            sponsorblock_remove: None,
            sponsorblock_mark: None,
            embed_chapters: None,
        };
        let args = build_ytdlp_download_args(
            &opts,
            Path::new("C:\\Downloads\\video.mp4"),
            Some("C:\\tools\\ffmpeg.exe"),
        );
        assert!(!args.iter().any(|a| a.contains("SID=secret")));
        assert!(args.contains(&"--merge-output-format".to_owned()));
        assert!(args.contains(&"mp4".to_owned()));

        let args_no_ff = build_ytdlp_download_args(
            &opts,
            Path::new("C:\\Downloads\\video.mp4"),
            None,
        );
        assert!(!args_no_ff.contains(&"--merge-output-format".to_owned()));
        assert!(args_no_ff.contains(&"b[ext=mp4]/b/bestvideo+bestaudio/best".to_owned()));

        let mut opts_720 = opts.clone();
        opts_720.format_id = Some("720".to_owned());
        let sel_720 = format_selector_for_options(&opts_720, true);
        assert!(sel_720.contains("height<=720"));
        let sel_720_no_ff = format_selector_for_options(&opts_720, false);
        assert!(sel_720_no_ff.starts_with("b[height<=720]"));
    }

    #[test]
    fn detects_video_page_urls_and_normalizes_youtube_titles() {
        assert!(is_video_page_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ", None));
        assert!(is_video_page_url("https://youtu.be/dQw4w9WgXcQ", None));
        assert!(is_video_page_url("https://example.org/player", Some("floating-video-button")));
        assert!(!is_video_page_url("https://cdn.example.org/demo.mp4", Some("floating-video-button")));
        assert!(!is_video_page_url("https://example.org/installer.exe", None));
        assert_eq!(
            normalize_video_filename_hint(Some("Rick Astley - Never Gonna Give You Up - YouTube")),
            "Rick Astley - Never Gonna Give You Up.mp4"
        );
    }

    #[test]
    fn computes_shrink_bitrate_and_ffmpeg_args() {
        let kbps = compute_target_video_bitrate_kbps(25.0, 60.0, 128);
        assert!(kbps > 3000 && kbps < 3500);
        let dur = parse_ffmpeg_duration_secs("  Duration: 00:02:15.50, start: 0.0").unwrap();
        assert!((dur - 135.5).abs() < 0.01);

        let conv = build_ffmpeg_convert_args(
            Path::new("in.mkv"),
            Path::new("out.mp3"),
            MediaConvertFormat::Mp3,
        );
        assert!(conv.contains(&"libmp3lame".to_owned()));
        assert!(conv.contains(&"-vn".to_owned()));

        let shrink = build_ffmpeg_shrink_args(Path::new("in.mp4"), Path::new("small.mp4"), 1500, 96);
        assert!(shrink.contains(&"1500k".to_owned()));
        assert!(shrink.contains(&"+faststart".to_owned()));
    }
}
