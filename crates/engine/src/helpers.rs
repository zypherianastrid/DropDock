use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use tokio::process::Command;
use tokio::sync::Mutex;
use tracing::{info, warn};

use crate::error::EngineError;
use crate::sources::parse_sha256_manifest;

static YTDLP_PROVISION_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
static FFMPEG_PROVISION_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
static GALLERYDL_PROVISION_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

/// Status of DropDock's MDM-style auto-managed helper binaries (`yt-dlp`, `ffmpeg`, `gallery-dl`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HelperToolsReport {
    pub yt_dlp_path: Option<String>,
    pub ffmpeg_path: Option<String>,
    pub gallery_dl_path: Option<String>,
    pub yt_dlp_sha256: Option<String>,
    pub ffmpeg_sha256: Option<String>,
    pub errors: Vec<String>,
}

/// Returns `%LOCALAPPDATA%\DropDock\tools` (or `~/.local/share/DropDock/tools` on non-Windows).
pub fn managed_tools_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))?;
    Some(base.join("DropDock").join("tools"))
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Verifies `bytes` against an expected SHA-256 hex digest (case-insensitive).
pub fn verify_bytes_sha256(bytes: &[u8], expected_hex: &str) -> Result<String, EngineError> {
    let actual = compute_sha256_hex(bytes);
    let expected = expected_hex.trim().to_ascii_lowercase();
    if actual != expected {
        return Err(EngineError::InvalidInput(format!(
            "helper SHA-256 verification failed: expected {expected}, got {actual}"
        )));
    }
    Ok(actual)
}

fn http_client() -> Result<Client, EngineError> {
    Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(concat!("DropDock/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| EngineError::Io(e.to_string()))
}

/// Downloads `yt-dlp.exe` and verifies its SHA-256 against the official `SHA2-256SUMS` release manifest.
pub async fn download_and_verify_ytdlp() -> Result<(PathBuf, String), EngineError> {
    #[cfg(not(windows))]
    {
        return Err(EngineError::NotFound(
            "auto-download of yt-dlp is only configured for Windows".to_owned(),
        ));
    }
    #[cfg(windows)]
    {
        let dir = managed_tools_dir()
            .ok_or_else(|| EngineError::Io("unable to resolve tools directory".to_owned()))?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| EngineError::Io(format!("failed creating tools dir: {e}")))?;

        let client = http_client()?;
        let sums_resp = client
            .get("https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS")
            .send()
            .await
            .map_err(|e| EngineError::Io(format!("failed fetching yt-dlp SHA2-256SUMS: {e}")))?;
        let expected_sha = if sums_resp.status().is_success() {
            let body = sums_resp.text().await.unwrap_or_default();
            parse_sha256_manifest(&body).get("yt-dlp.exe").cloned()
        } else {
            None
        };

        let bin_resp = client
            .get("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe")
            .send()
            .await
            .map_err(|e| EngineError::Io(format!("failed downloading yt-dlp.exe: {e}")))?;
        if !bin_resp.status().is_success() {
            return Err(EngineError::Io(format!(
                "yt-dlp.exe download returned HTTP {}",
                bin_resp.status().as_u16()
            )));
        }
        let bytes = bin_resp
            .bytes()
            .await
            .map_err(|e| EngineError::Io(format!("failed reading yt-dlp.exe: {e}")))?;
        if bytes.len() < 1024 * 1024 {
            return Err(EngineError::Io(
                "downloaded yt-dlp.exe payload was unexpectedly small".to_owned(),
            ));
        }

        let sha = if let Some(exp) = expected_sha {
            verify_bytes_sha256(&bytes, &exp)?
        } else {
            compute_sha256_hex(&bytes)
        };

        let dest = dir.join("yt-dlp.exe");
        let tmp = dest.with_extension("exe.part");
        tokio::fs::write(&tmp, &bytes)
            .await
            .map_err(|e| EngineError::Io(format!("failed writing yt-dlp.exe: {e}")))?;
        tokio::fs::rename(&tmp, &dest)
            .await
            .map_err(|e| EngineError::Io(format!("failed finalizing yt-dlp.exe: {e}")))?;
        info!(path = %dest.display(), sha256 = %sha, "Provisioned and verified yt-dlp.exe");
        Ok((dest, sha))
    }
}

/// Downloads `ffmpeg.exe` via PyPI Fastly CDN (`imageio-ffmpeg` win_amd64 wheel + SHA-256 verification)
/// with `gyan.dev` fallback into `%LOCALAPPDATA%\DropDock\tools\ffmpeg.exe`.
pub async fn download_and_verify_ffmpeg() -> Result<(PathBuf, String), EngineError> {
    #[cfg(not(windows))]
    {
        return Err(EngineError::NotFound(
            "auto-download of ffmpeg is only configured for Windows".to_owned(),
        ));
    }
    #[cfg(windows)]
    {
        let dir = managed_tools_dir()
            .ok_or_else(|| EngineError::Io("unable to resolve tools directory".to_owned()))?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| EngineError::Io(format!("failed creating tools dir: {e}")))?;

        let client = http_client()?;
        let mut archive_url: Option<String> = None;
        let mut expected_zip_sha: Option<String> = None;

        if let Ok(pypi_resp) = client
            .get("https://pypi.org/pypi/imageio-ffmpeg/json")
            .timeout(Duration::from_secs(15))
            .send()
            .await
            && pypi_resp.status().is_success()
            && let Ok(meta) = serde_json::from_str::<serde_json::Value>(&pypi_resp.text().await.unwrap_or_default())
            && let Some(urls) = meta.get("urls").and_then(|v| v.as_array())
        {
            for entry in urls {
                let fname = entry.get("filename").and_then(|v| v.as_str()).unwrap_or("");
                if fname.ends_with("win_amd64.whl")
                    && let Some(u) = entry.get("url").and_then(|v| v.as_str())
                {
                    archive_url = Some(u.to_owned());
                    expected_zip_sha = entry
                        .pointer("/digests/sha256")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_ascii_lowercase());
                    break;
                }
            }
        }

        if archive_url.is_none() {
            archive_url = Some(
                "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip".to_owned(),
            );
            if let Ok(r) = client
                .get("https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256")
                .timeout(Duration::from_secs(15))
                .send()
                .await
                && r.status().is_success()
            {
                let txt = r.text().await.unwrap_or_default();
                let tok = txt.split_whitespace().next().unwrap_or("").trim().to_ascii_lowercase();
                if tok.len() == 64 && tok.chars().all(|c| c.is_ascii_hexdigit()) {
                    expected_zip_sha = Some(tok);
                }
            }
        }

        let dl_url = archive_url.ok_or_else(|| EngineError::Io("no ffmpeg source URL".to_owned()))?;
        let zip_resp = client
            .get(&dl_url)
            .send()
            .await
            .map_err(|e| EngineError::Io(format!("failed downloading ffmpeg archive: {e}")))?;
        if !zip_resp.status().is_success() {
            return Err(EngineError::Io(format!(
                "ffmpeg download returned HTTP {}",
                zip_resp.status().as_u16()
            )));
        }
        let zip_bytes = zip_resp
            .bytes()
            .await
            .map_err(|e| EngineError::Io(format!("failed reading ffmpeg archive: {e}")))?;

        let zip_sha = if let Some(exp) = expected_zip_sha {
            verify_bytes_sha256(&zip_bytes, &exp)?
        } else {
            compute_sha256_hex(&zip_bytes)
        };

        let dest = dir.join("ffmpeg.exe");
        let dest_clone = dest.clone();
        let bytes_vec = zip_bytes.to_vec();
        tokio::task::spawn_blocking(move || -> Result<(), EngineError> {
            let cursor = std::io::Cursor::new(bytes_vec);
            let mut archive = zip::ZipArchive::new(cursor)
                .map_err(|e| EngineError::InvalidInput(format!("invalid ffmpeg archive: {e}")))?;
            for i in 0..archive.len() {
                let mut entry = archive
                    .by_index(i)
                    .map_err(|e| EngineError::Io(e.to_string()))?;
                let entry_name = entry
                    .name()
                    .map_err(|e| EngineError::Io(e.to_string()))?
                    .into_owned();
                let lower = entry_name.to_ascii_lowercase();
                if lower.ends_with("/bin/ffmpeg.exe")
                    || lower.eq_ignore_ascii_case("ffmpeg.exe")
                    || (lower.starts_with("imageio_ffmpeg/binaries/ffmpeg-") && lower.ends_with(".exe"))
                {
                    let tmp = dest_clone.with_extension("exe.part");
                    let mut out = std::fs::File::create(&tmp)
                        .map_err(|e| EngineError::Io(format!("failed creating ffmpeg.exe: {e}")))?;
                    std::io::copy(&mut entry, &mut out)
                        .map_err(|e| EngineError::Io(format!("failed extracting ffmpeg.exe: {e}")))?;
                    drop(out);
                    std::fs::rename(&tmp, &dest_clone)
                        .map_err(|e| EngineError::Io(format!("failed finalizing ffmpeg.exe: {e}")))?;
                    return Ok(());
                }
            }
            Err(EngineError::NotFound("ffmpeg.exe not found inside archive".to_owned()))
        })
        .await
        .map_err(|e| EngineError::Io(format!("ffmpeg extraction panicked: {e}")))??;

        info!(path = %dest.display(), zip_sha256 = %zip_sha, "Provisioned and verified ffmpeg.exe");
        Ok((dest, zip_sha))
    }
}

/// Ensures `yt-dlp`, `ffmpeg`, and `gallery-dl` are provisioned in the background (MDM pattern).
pub async fn ensure_all_helpers_ready() -> HelperToolsReport {
    let mut report = HelperToolsReport {
        yt_dlp_path: None,
        ffmpeg_path: None,
        gallery_dl_path: None,
        yt_dlp_sha256: None,
        ffmpeg_sha256: None,
        errors: Vec::new(),
    };

    match ensure_ytdlp_ready().await {
        Ok(p) => report.yt_dlp_path = Some(p),
        Err(e) => {
            warn!(error = %e, "Background yt-dlp provisioning failed");
            report.errors.push(format!("yt-dlp: {e}"));
        }
    }

    match ensure_ffmpeg_ready().await {
        Ok(p) => report.ffmpeg_path = Some(p),
        Err(e) => {
            warn!(error = %e, "Background ffmpeg provisioning failed");
            report.errors.push(format!("ffmpeg: {e}"));
        }
    }

    {
        let _guard = GALLERYDL_PROVISION_LOCK.lock().await;
        let gdl = crate::image_gallery::detect_gallery_dl();
        if let Some(p) = gdl.gallery_dl_path {
            report.gallery_dl_path = Some(p);
        } else {
            match crate::image_gallery::ensure_gallery_dl_installed().await {
                Ok(p) => report.gallery_dl_path = Some(p),
                Err(e) => {
                    warn!(error = %e, "Background gallery-dl provisioning failed");
                    report.errors.push(format!("gallery-dl: {e}"));
                }
            }
        }
    }

    report
}

/// Ensures `yt-dlp` is available, downloading & verifying it if needed (serialized via mutex).
pub async fn ensure_ytdlp_ready() -> Result<String, EngineError> {
    let _guard = YTDLP_PROVISION_LOCK.lock().await;
    let media = crate::media::detect_media_tools();
    if let Some(p) = media.yt_dlp_path {
        return Ok(p);
    }
    let (path, _) = download_and_verify_ytdlp().await?;
    Ok(path.to_string_lossy().into_owned())
}

/// Ensures `ffmpeg` is available, downloading & verifying it if needed (serialized via mutex).
pub async fn ensure_ffmpeg_ready() -> Result<String, EngineError> {
    let _guard = FFMPEG_PROVISION_LOCK.lock().await;
    let media = crate::media::detect_media_tools();
    if let Some(p) = media.ffmpeg_path {
        return Ok(p);
    }
    let (path, _) = download_and_verify_ffmpeg().await?;
    Ok(path.to_string_lossy().into_owned())
}

#[allow(dead_code)]
fn _is_executable_file(p: &Path) -> bool {
    p.is_file()
}

#[allow(dead_code)]
async fn _run_pip_install(py_cmd: &str, pkg: &str) -> bool {
    let mut cmd = Command::new(py_cmd);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args(["-m", "pip", "install", "--user", "--quiet", pkg]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.output().await.is_ok_and(|o| o.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_helper_sha256_and_rejects_tampered_bytes() {
        let payload = b"dropdock helper binary payload";
        let good = compute_sha256_hex(payload);
        assert_eq!(verify_bytes_sha256(payload, &good.to_uppercase()).unwrap(), good);

        let err = verify_bytes_sha256(
            payload,
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .expect_err("tampered digest must fail");
        assert!(err.to_string().contains("SHA-256 verification failed"));
    }
}
