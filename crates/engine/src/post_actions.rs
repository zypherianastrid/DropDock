use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

const MAX_ZIP_ENTRIES: usize = 10_000;
const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 10 * 1024 * 1024 * 1024;
const MAX_ZIP_COMPRESSION_RATIO: u64 = 100;

use serde::Serialize;
use tracing::{info, warn};

use crate::error::EngineError;
use crate::filename::to_windows_long_path;
use crate::settings::AppSettings;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DefenderScanOutcome {
    Clean,
    ThreatDetected,
    Unavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PostDownloadActionSummary {
    pub extracted_dir: Option<String>,
    pub extract_error: Option<String>,
    pub defender_outcome: Option<DefenderScanOutcome>,
}

/// Maps Windows Defender `MpCmdRun.exe` exit status codes cleanly.
pub fn parse_defender_exit_code(code: Option<i32>, detail: &str) -> DefenderScanOutcome {
    match code {
        Some(0) => DefenderScanOutcome::Clean,
        Some(2) => DefenderScanOutcome::ThreatDetected,
        Some(other) => {
            let suffix = detail.trim();
            if suffix.is_empty() {
                DefenderScanOutcome::Unavailable(format!("MpCmdRun exited with code {other}"))
            } else {
                DefenderScanOutcome::Unavailable(format!(
                    "MpCmdRun exited with code {other}: {suffix}"
                ))
            }
        }
        None => {
            let suffix = detail.trim();
            if suffix.is_empty() {
                DefenderScanOutcome::Unavailable("MpCmdRun terminated without exit code".to_owned())
            } else {
                DefenderScanOutcome::Unavailable(format!("MpCmdRun terminated: {suffix}"))
            }
        }
    }
}

/// Locates Windows Defender's CLI scanner executable when available on this machine.
pub fn find_defender_cli_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        for env_key in ["ProgramFiles", "ProgramW6432"] {
            if let Ok(root) = std::env::var(env_key) {
                let candidate = PathBuf::from(root)
                    .join("Windows Defender")
                    .join("MpCmdRun.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        let standard = PathBuf::from(r"C:\Program Files\Windows Defender\MpCmdRun.exe");
        if standard.is_file() {
            return Some(standard);
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Runs a Windows Defender custom file scan asynchronously without popping up a console window.
pub async fn scan_file_with_defender(path: &Path) -> DefenderScanOutcome {
    let Some(cli_path) = find_defender_cli_path() else {
        return DefenderScanOutcome::Unavailable(
            "Windows Defender MpCmdRun.exe not found".to_owned(),
        );
    };
    if !path.exists() {
        return DefenderScanOutcome::Unavailable(format!(
            "scan target does not exist: {}",
            path.display()
        ));
    }

    let target_arg = path.as_os_str().to_os_string();
    let scan_fut = tokio::task::spawn_blocking(move || {
        let mut cmd = std::process::Command::new(cli_path);
        cmd.args(["-Scan", "-ScanType", "3", "-File"])
            .arg(target_arg);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.output()
    });

    match tokio::time::timeout(Duration::from_secs(60), scan_fut).await {
        Ok(Ok(Ok(output))) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let combined = if stderr.trim().is_empty() {
                stdout.as_ref()
            } else {
                stderr.as_ref()
            };
            parse_defender_exit_code(output.status.code(), combined)
        }
        Ok(Ok(Err(err))) => {
            DefenderScanOutcome::Unavailable(format!("failed launching scan: {err}"))
        }
        Ok(Err(join_err)) => {
            DefenderScanOutcome::Unavailable(format!("scan task panicked: {join_err}"))
        }
        Err(_) => DefenderScanOutcome::Unavailable("Windows Defender scan timed out".to_owned()),
    }
}

fn validate_safe_relative_entry_path(raw_name: &str) -> Result<PathBuf, EngineError> {
    let trimmed = raw_name.trim_matches(['\0']);
    let candidate = Path::new(trimmed);
    let mut clean = PathBuf::new();

    for component in candidate.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(EngineError::InvalidInput(format!(
                    "unsafe path traversal entry in archive: {raw_name}"
                )));
            }
        }
    }

    Ok(clean)
}

/// Computes a unique sibling extraction directory for an archive, stripping compound extensions like `.tar.gz`.
fn allocate_extraction_dir(archive_path: &Path) -> PathBuf {
    let parent = archive_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("extracted");
    let lower = file_name.to_ascii_lowercase();
    let stem = [
        ".tar.gz",
        ".tar.xz",
        ".tar.bz2",
        ".tar.zst",
        ".tgz",
        ".txz",
        ".tbz2",
        ".zip",
        ".tar",
        ".7z",
        ".rar",
    ]
    .iter()
    .find_map(|ext| lower.strip_suffix(ext).map(|prefix| &file_name[..prefix.len()]))
    .filter(|s| !s.is_empty())
    .or_else(|| archive_path.file_stem().and_then(|s| s.to_str()))
    .filter(|s| !s.is_empty())
    .unwrap_or("extracted");

    let mut dest_dir = parent.join(stem);
    if dest_dir.exists() {
        for idx in 1u32..=1_000 {
            let candidate = parent.join(format!("{stem} ({idx})"));
            if !candidate.exists() {
                dest_dir = candidate;
                break;
            }
        }
    }
    dest_dir
}

fn find_7z_executable() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("DROPDOCK_7Z_PATH") {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some(p);
        }
    }
    for candidate in [
        r"C:\Program Files\7-Zip\7z.exe",
        r"C:\Program Files (x86)\7-Zip\7z.exe",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn find_tar_executable() -> PathBuf {
    let sys_tar = PathBuf::from(r"C:\Windows\System32\tar.exe");
    if sys_tar.is_file() {
        sys_tar
    } else {
        PathBuf::from("tar")
    }
}

/// Safely extracts a `.zip` archive into a sibling `<stem>/` directory with Zip-Slip protection.
pub async fn extract_zip_safely(archive_path: &Path) -> Result<Option<PathBuf>, EngineError> {
    if !archive_path.is_file() {
        return Ok(None);
    }
    let is_zip = archive_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip {
        return Ok(None);
    }

    let dest_dir = allocate_extraction_dir(archive_path);

    let archive_long = to_windows_long_path(archive_path);
    let dest_clone = dest_dir.clone();

    tokio::task::spawn_blocking(move || -> Result<Option<PathBuf>, EngineError> {
        let file = std::fs::File::open(&archive_long)
            .map_err(|err| EngineError::Io(format!("unable to open zip archive: {err}")))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|err| EngineError::InvalidInput(format!("invalid zip archive: {err}")))?;

        if archive.len() > MAX_ZIP_ENTRIES {
            return Err(EngineError::InvalidInput(format!(
                "archive exceeds maximum allowed entry count ({MAX_ZIP_ENTRIES})"
            )));
        }

        // Pass 1: validate every archive entry (Zip-Slip, symlinks, Zip-Bomb bounds) before writing
        let mut validated_entries: Vec<(usize, PathBuf, bool)> = Vec::with_capacity(archive.len());
        let mut declared_total_bytes: u64 = 0;
        for idx in 0..archive.len() {
            let entry = archive
                .by_index(idx)
                .map_err(|err| EngineError::InvalidInput(format!("corrupt zip entry: {err}")))?;
            if entry.is_symlink() {
                return Err(EngineError::InvalidInput(
                    "unsafe symlink entry rejected in archive".to_owned(),
                ));
            }
            let raw_entry_name = entry
                .name()
                .map_err(|err| EngineError::InvalidInput(format!("corrupt zip entry name: {err}")))?
                .into_owned();
            let enclosed = entry.enclosed_name().ok_or_else(|| {
                EngineError::InvalidInput(format!(
                    "unsafe path traversal entry in archive: {raw_entry_name}"
                ))
            })?;
            let safe_rel = validate_safe_relative_entry_path(&raw_entry_name)?;
            if safe_rel.as_os_str().is_empty() && !entry.is_dir() {
                continue;
            }
            let uncomp = entry.size();
            let comp = entry.compressed_size();
            if uncomp > 10 * 1024 * 1024 && comp > 0 && (uncomp / comp) > MAX_ZIP_COMPRESSION_RATIO
            {
                return Err(EngineError::InvalidInput(format!(
                    "suspicious compression ratio detected in archive entry '{raw_entry_name}'"
                )));
            }
            declared_total_bytes = declared_total_bytes.saturating_add(uncomp);
            if declared_total_bytes > MAX_ZIP_UNCOMPRESSED_BYTES {
                return Err(EngineError::InvalidInput(
                    "archive uncompressed size exceeds safety limit (10 GB)".to_owned(),
                ));
            }
            let _ = enclosed;
            validated_entries.push((idx, safe_rel, entry.is_dir()));
        }

        // Pass 2: extract validated entries inside dest_clone with strict streaming byte cap
        let dest_long = to_windows_long_path(&dest_clone);
        std::fs::create_dir_all(&dest_long)
            .map_err(|err| EngineError::Io(format!("unable to create extraction folder: {err}")))?;

        let mut remaining_budget = MAX_ZIP_UNCOMPRESSED_BYTES;
        for (idx, rel_path, is_dir) in validated_entries {
            if rel_path.as_os_str().is_empty() {
                continue;
            }
            let target = to_windows_long_path(&dest_clone.join(&rel_path));
            if is_dir {
                std::fs::create_dir_all(&target).map_err(|err| EngineError::Io(err.to_string()))?;
            } else {
                if let Some(parent_dir) = target.parent() {
                    std::fs::create_dir_all(parent_dir)
                        .map_err(|err| EngineError::Io(err.to_string()))?;
                }
                let src = archive
                    .by_index(idx)
                    .map_err(|err| EngineError::Io(err.to_string()))?;
                let mut out = std::fs::File::create(&target).map_err(|err| {
                    EngineError::Io(format!("failed creating extracted file: {err}"))
                })?;
                let mut limited = src.take(remaining_budget.saturating_add(1));
                let copied = std::io::copy(&mut limited, &mut out).map_err(|err| {
                    EngineError::Io(format!("failed extracting zip entry: {err}"))
                })?;
                if copied > remaining_budget {
                    let _ = std::fs::remove_file(&target);
                    return Err(EngineError::InvalidInput(
                        "archive extraction exceeded maximum uncompressed size limit".to_owned(),
                    ));
                }
                remaining_budget = remaining_budget.saturating_sub(copied);
            }
        }

        Ok(Some(dest_clone))
    })
    .await
    .map_err(|err| EngineError::Io(format!("zip extraction task panicked: {err}")))?
}

/// Safely extracts `.zip`, `.tar`, `.tar.gz`/`.tgz`, `.tar.xz`/`.txz`, `.tar.bz2`/`.tbz2`, `.7z`, and `.rar` archives into a sibling folder.
pub async fn extract_archive_safely(archive_path: &Path) -> Result<Option<PathBuf>, EngineError> {
    if !archive_path.is_file() {
        return Ok(None);
    }
    let lower_name = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if lower_name.ends_with(".zip") {
        return extract_zip_safely(archive_path).await;
    }

    let is_tar = [
        ".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".tar.zst",
    ]
    .iter()
    .any(|ext| lower_name.ends_with(ext));
    let is_7z_or_rar = lower_name.ends_with(".7z") || lower_name.ends_with(".rar");

    if !is_tar && !is_7z_or_rar {
        return Ok(None);
    }

    let dest_dir = allocate_extraction_dir(archive_path);
    let archive_owned = archive_path.to_path_buf();
    let dest_clone = dest_dir.clone();

    if is_7z_or_rar && let Some(seven_zip) = find_7z_executable() {
        let out = tokio::process::Command::new(&seven_zip)
            .arg("x")
            .arg("-y")
            .arg("-bd")
            .arg(format!("-o{}", dest_clone.display()))
            .arg(&archive_owned)
            .output()
            .await
            .map_err(|err| EngineError::Io(format!("failed launching 7z.exe: {err}")))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(EngineError::Io(format!(
                "7z extraction failed: {}",
                stderr.trim()
            )));
        }
        return Ok(Some(dest_clone));
    }

    if lower_name.ends_with(".rar") {
        return Err(EngineError::InvalidInput(
            "RAR extraction requires 7-Zip (7z.exe) to be installed".to_owned(),
        ));
    }

    let tar_exe = find_tar_executable();
    // Validate archive entries first via `tar -tf` to prevent path traversal
    let list_out = tokio::process::Command::new(&tar_exe)
        .arg("-tf")
        .arg(&archive_owned)
        .output()
        .await
        .map_err(|err| EngineError::Io(format!("failed launching tar.exe: {err}")))?;
    if !list_out.status.success() {
        let stderr = String::from_utf8_lossy(&list_out.stderr);
        return Err(EngineError::InvalidInput(format!(
            "failed inspecting archive entries: {}",
            stderr.trim()
        )));
    }
    let listing = String::from_utf8_lossy(&list_out.stdout);
    let mut entry_count = 0usize;
    for raw_line in listing.lines() {
        let entry = raw_line.trim();
        if entry.is_empty() {
            continue;
        }
        entry_count += 1;
        if entry_count > MAX_ZIP_ENTRIES {
            return Err(EngineError::InvalidInput(format!(
                "archive exceeds maximum allowed entry count ({MAX_ZIP_ENTRIES})"
            )));
        }
        let _ = validate_safe_relative_entry_path(entry)?;
    }

    std::fs::create_dir_all(to_windows_long_path(&dest_clone))
        .map_err(|err| EngineError::Io(format!("unable to create extraction folder: {err}")))?;

    let extract_out = tokio::process::Command::new(&tar_exe)
        .arg("-xf")
        .arg(&archive_owned)
        .arg("-C")
        .arg(&dest_clone)
        .output()
        .await
        .map_err(|err| EngineError::Io(format!("failed launching tar.exe: {err}")))?;
    if !extract_out.status.success() {
        let stderr = String::from_utf8_lossy(&extract_out.stderr);
        return Err(EngineError::Io(format!(
            "archive extraction failed: {}",
            stderr.trim()
        )));
    }

    Ok(Some(dest_clone))
}

/// Executes optional post-download Defender scan and archive auto-extraction based on user settings.
pub async fn execute_post_download_actions(
    save_path: &Path,
    settings: &AppSettings,
) -> PostDownloadActionSummary {
    let mut summary = PostDownloadActionSummary::default();

    if settings.auto_scan_defender {
        if save_path.is_file() {
            let outcome = scan_file_with_defender(save_path).await;
            if let DefenderScanOutcome::Unavailable(ref msg) = outcome {
                warn!(error = %msg, path = %save_path.display(), "Defender scan unavailable");
            }
            summary.defender_outcome = Some(outcome);
        } else {
            summary.defender_outcome = Some(DefenderScanOutcome::Unavailable(
                "multi-file directory scan skipped".to_owned(),
            ));
        }
    }

    if matches!(
        summary.defender_outcome,
        Some(DefenderScanOutcome::ThreatDetected)
    ) {
        summary.extract_error =
            Some("Skipped archive extraction because Windows Defender flagged a threat".to_owned());
        return summary;
    }

    if settings.auto_extract_archives {
        match extract_archive_safely(save_path).await {
            Ok(Some(dir)) => {
                info!(dest = %dir.display(), "Auto-extracted completed archive");
                summary.extracted_dir = Some(dir.to_string_lossy().into_owned());
            }
            Ok(None) => {}
            Err(err) => {
                warn!(error = %err, path = %save_path.display(), "Auto-extract archive failed");
                summary.extract_error = Some(err.to_string());
            }
        }
    }

    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    #[tokio::test]
    async fn extract_zip_safely_extracts_valid_archive_into_sibling_stem_folder() {
        let tmp = TempDir::new().expect("tempdir");
        let zip_path = tmp.path().join("sdk-bundle.zip");

        {
            let file = std::fs::File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file("nested/hello.txt", SimpleFileOptions::default())
                .expect("start file");
            writer.write_all(b"hello dropdock").expect("write");
            writer.finish().expect("finish");
        }

        let extracted = extract_zip_safely(&zip_path)
            .await
            .expect("safe extract succeeds")
            .expect("zip produces output dir");
        assert_eq!(extracted, tmp.path().join("sdk-bundle"));
        let contents = std::fs::read_to_string(extracted.join("nested").join("hello.txt"))
            .expect("read extracted");
        assert_eq!(contents, "hello dropdock");
    }

    #[tokio::test]
    async fn extract_zip_safely_rejects_zip_slip_path_traversal() {
        let tmp = TempDir::new().expect("tempdir");
        let zip_path = tmp.path().join("malicious.zip");
        let escaped_target = tmp.path().join("evil.txt");

        {
            let file = std::fs::File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file("../evil.txt", SimpleFileOptions::default())
                .expect("start file");
            writer.write_all(b"pwned").expect("write");
            writer.finish().expect("finish");
        }

        let err = extract_zip_safely(&zip_path)
            .await
            .expect_err("Zip-Slip traversal entry must be rejected");
        assert!(
            err.to_string().contains("unsafe path traversal"),
            "unexpected error: {err}"
        );
        assert!(
            !escaped_target.exists(),
            "Traversal entry must never write outside target extraction directory"
        );
    }

    #[tokio::test]
    async fn extract_archive_safely_extracts_tar_gz_into_sibling_folder() {
        let tmp = TempDir::new().expect("tempdir");
        let src_dir = tmp.path().join("payload");
        std::fs::create_dir_all(src_dir.join("sub")).expect("mkdir");
        std::fs::write(src_dir.join("sub").join("readme.txt"), b"tar gz ok").expect("write");

        let tgz_path = tmp.path().join("release-v2.tar.gz");
        let tar_exe = find_tar_executable();
        let status = tokio::process::Command::new(&tar_exe)
            .arg("-czf")
            .arg(&tgz_path)
            .arg("-C")
            .arg(&src_dir)
            .arg("sub")
            .status()
            .await
            .expect("run tar");
        assert!(status.success(), "tar -czf should succeed on Windows");

        let extracted = extract_archive_safely(&tgz_path)
            .await
            .expect("extract tar.gz")
            .expect("should return extraction dir");
        assert_eq!(extracted, tmp.path().join("release-v2"));
        let content = std::fs::read_to_string(extracted.join("sub").join("readme.txt"))
            .expect("read extracted");
        assert_eq!(content, "tar gz ok");
    }

    #[test]
    fn parses_windows_defender_exit_codes_cleanly() {
        assert_eq!(
            parse_defender_exit_code(Some(0), ""),
            DefenderScanOutcome::Clean
        );
        assert_eq!(
            parse_defender_exit_code(Some(2), "Threat found"),
            DefenderScanOutcome::ThreatDetected
        );
        assert!(matches!(
            parse_defender_exit_code(None, "timed out"),
            DefenderScanOutcome::Unavailable(_)
        ));
    }
}
