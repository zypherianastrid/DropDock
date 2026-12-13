use std::io::Read;
use std::path::Path;

const MAX_ARCHIVE_VERIFY_BYTES: u64 = 20 * 1024 * 1024 * 1024;

use base64::Engine as _;
use crc32fast::Hasher as Crc32Hasher;
use md5::Md5;
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use specta::Type;

use crate::error::EngineError;
use crate::filename::to_windows_long_path;
use crate::models::IntegrityStatus;

/// Supported manual and automatic checksum verification algorithms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ChecksumAlgorithm {
    Sha256,
    Sha1,
    Md5,
    Crc32,
}

/// Result returned by checksum verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ChecksumReport {
    pub algorithm: ChecksumAlgorithm,
    pub computed_hex: String,
    pub expected_hex: Option<String>,
    pub matches: Option<bool>,
    pub integrity_status: IntegrityStatus,
}

/// Result returned by non-extracting ZIP archive CRC verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveVerifyReport {
    pub entry_count: u32,
    pub valid: bool,
    pub integrity_status: IntegrityStatus,
    pub detail: String,
}

/// Extracts an expected SHA-256 hex digest from HTTP response headers (`Content-Digest`, `Digest`, `X-Checksum-Sha256`).
pub fn extract_expected_sha256_from_headers(headers: &HeaderMap) -> Option<String> {
    if let Some(raw_cd) = headers.get("content-digest").and_then(|v| v.to_str().ok()) {
        for member in raw_cd.split(',') {
            let trimmed = member.trim();
            if let Some((algo, val)) = trimmed.split_once('=')
                && algo.trim().eq_ignore_ascii_case("sha-256")
            {
                let b64 = val.trim().trim_matches(':');
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64)
                    && bytes.len() == 32
                {
                    return Some(hex::encode(bytes));
                }
            }
        }
    }

    if let Some(raw_digest) = headers.get("digest").and_then(|v| v.to_str().ok()) {
        for member in raw_digest.split(',') {
            let trimmed = member.trim();
            if let Some((algo, val)) = trimmed.split_once('=')
                && algo.trim().eq_ignore_ascii_case("sha-256")
                && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(val.trim())
                && bytes.len() == 32
            {
                return Some(hex::encode(bytes));
            }
        }
    }

    for hdr_name in ["x-checksum-sha256", "x-sha256"] {
        if let Some(val) = headers.get(hdr_name).and_then(|v| v.to_str().ok()) {
            let trimmed = val.trim();
            if trimmed.len() == 64 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
                return Some(trimmed.to_ascii_lowercase());
            }
        }
    }

    None
}

/// Computes file checksum cleanly in streaming chunks without buffering the file in RAM.
pub async fn verify_file_checksum(
    path: &Path,
    algorithm: ChecksumAlgorithm,
    expected: Option<String>,
) -> Result<ChecksumReport, EngineError> {
    let target = to_windows_long_path(path);
    let expected_clean = expected
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    tokio::task::spawn_blocking(move || -> Result<ChecksumReport, EngineError> {
        let mut file = std::fs::File::open(&target).map_err(|err| {
            EngineError::Io(format!("unable to open file for verification: {err}"))
        })?;
        let mut buf = vec![0u8; 256 * 1024];

        let computed_hex = match algorithm {
            ChecksumAlgorithm::Sha256 => {
                let mut h = Sha256::new();
                read_into_hasher(&mut file, &mut buf, |slice| h.update(slice))?;
                hex::encode(h.finalize())
            }
            ChecksumAlgorithm::Sha1 => {
                let mut h = Sha1::new();
                read_into_hasher(&mut file, &mut buf, |slice| h.update(slice))?;
                hex::encode(h.finalize())
            }
            ChecksumAlgorithm::Md5 => {
                let mut h = Md5::new();
                read_into_hasher(&mut file, &mut buf, |slice| h.update(slice))?;
                hex::encode(h.finalize())
            }
            ChecksumAlgorithm::Crc32 => {
                let mut h = Crc32Hasher::new();
                read_into_hasher(&mut file, &mut buf, |slice| h.update(slice))?;
                format!("{:08x}", h.finalize())
            }
        };

        let matches = expected_clean.as_deref().map(|exp| exp == computed_hex);
        let integrity_status = match matches {
            Some(true) => {
                if algorithm == ChecksumAlgorithm::Sha256 {
                    IntegrityStatus::Sha256Verified
                } else {
                    IntegrityStatus::Completed
                }
            }
            Some(false) => IntegrityStatus::HashMismatch,
            None => IntegrityStatus::Completed,
        };

        Ok(ChecksumReport {
            algorithm,
            computed_hex,
            expected_hex: expected_clean,
            matches,
            integrity_status,
        })
    })
    .await
    .map_err(|err| EngineError::Io(format!("verification task panicked: {err}")))?
}

fn read_into_hasher(
    file: &mut std::fs::File,
    buf: &mut [u8],
    mut update: impl FnMut(&[u8]),
) -> Result<(), EngineError> {
    loop {
        let n = std::io::Read::read(file, buf)
            .map_err(|err| EngineError::Io(format!("read error while hashing: {err}")))?;
        if n == 0 {
            break;
        }
        update(&buf[..n]);
    }
    Ok(())
}

/// Tests ZIP archive structure and every entry's CRC32 without extracting files to disk (`Archive Verified`).
pub async fn verify_zip_archive(path: &Path) -> Result<ArchiveVerifyReport, EngineError> {
    let target = to_windows_long_path(path);
    tokio::task::spawn_blocking(move || -> Result<ArchiveVerifyReport, EngineError> {
        let file = std::fs::File::open(&target)
            .map_err(|err| EngineError::Io(format!("unable to open archive: {err}")))?;
        let mut archive = match zip::ZipArchive::new(file) {
            Ok(arch) => arch,
            Err(err) => {
                return Ok(ArchiveVerifyReport {
                    entry_count: 0,
                    valid: false,
                    integrity_status: IntegrityStatus::HashMismatch,
                    detail: format!("Invalid ZIP archive: {err}"),
                });
            }
        };

        let total_entries = archive.len();
        let mut remaining_budget = MAX_ARCHIVE_VERIFY_BYTES;
        for idx in 0..total_entries {
            match archive.by_index(idx) {
                Ok(entry) => {
                    let entry_name = entry
                        .name()
                        .map(std::borrow::Cow::into_owned)
                        .unwrap_or_else(|_| format!("entry #{idx}"));
                    let mut limited = entry.take(remaining_budget.saturating_add(1));
                    match std::io::copy(&mut limited, &mut std::io::sink()) {
                        Ok(copied) if copied > remaining_budget => {
                            return Ok(ArchiveVerifyReport {
                                entry_count: u32::try_from(total_entries).unwrap_or(u32::MAX),
                                valid: false,
                                integrity_status: IntegrityStatus::HashMismatch,
                                detail: format!(
                                    "Archive verification aborted on '{entry_name}': uncompressed size exceeds safety limit"
                                ),
                            });
                        }
                        Ok(copied) => {
                            remaining_budget = remaining_budget.saturating_sub(copied);
                        }
                        Err(err) => {
                            return Ok(ArchiveVerifyReport {
                                entry_count: u32::try_from(total_entries).unwrap_or(u32::MAX),
                                valid: false,
                                integrity_status: IntegrityStatus::HashMismatch,
                                detail: format!(
                                    "CRC verification failed on entry '{entry_name}': {err}"
                                ),
                            });
                        }
                    }
                }
                Err(err) => {
                    return Ok(ArchiveVerifyReport {
                        entry_count: u32::try_from(total_entries).unwrap_or(u32::MAX),
                        valid: false,
                        integrity_status: IntegrityStatus::HashMismatch,
                        detail: format!("Failed reading entry index {idx}: {err}"),
                    });
                }
            }
        }

        Ok(ArchiveVerifyReport {
            entry_count: u32::try_from(total_entries).unwrap_or(u32::MAX),
            valid: true,
            integrity_status: IntegrityStatus::ArchiveVerified,
            detail: format!("Verified {total_entries} archive entries cleanly"),
        })
    })
    .await
    .map_err(|err| EngineError::Io(format!("archive verification task failed: {err}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn parses_rfc9530_content_digest_and_hex_headers() {
        let raw_bytes = b"dropdock-integrity";
        let sha_bytes = Sha256::digest(raw_bytes);
        let expected_hex = hex::encode(sha_bytes);
        let b64 = base64::engine::general_purpose::STANDARD.encode(sha_bytes);

        let mut h1 = HeaderMap::new();
        h1.insert(
            "content-digest",
            format!("sha-256=:{b64}:").parse().expect("hdr"),
        );
        assert_eq!(
            extract_expected_sha256_from_headers(&h1),
            Some(expected_hex.clone())
        );

        let mut h2 = HeaderMap::new();
        h2.insert("x-checksum-sha256", expected_hex.parse().expect("hdr"));
        assert_eq!(
            extract_expected_sha256_from_headers(&h2),
            Some(expected_hex)
        );
    }

    #[tokio::test]
    async fn verifies_multi_hashes_and_zip_crc_without_extraction() {
        let tmp = TempDir::new().expect("tempdir");
        let bin_path = tmp.path().join("payload.bin");
        std::fs::write(&bin_path, b"hello dropdock").expect("write bin");

        let sha256_rep = verify_file_checksum(
            &bin_path,
            ChecksumAlgorithm::Sha256,
            Some("b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9".to_owned()),
        )
        .await
        .expect("sha256");
        assert_eq!(sha256_rep.matches, Some(false));
        assert_eq!(sha256_rep.integrity_status, IntegrityStatus::HashMismatch);

        let exact = verify_file_checksum(&bin_path, ChecksumAlgorithm::Crc32, None)
            .await
            .expect("crc32");
        assert_eq!(exact.computed_hex.len(), 8);

        let zip_path = tmp.path().join("bundle.zip");
        {
            let file = std::fs::File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file("readme.txt", SimpleFileOptions::default())
                .expect("start file");
            writer
                .write_all(b"Archive CRC payload")
                .expect("write entry");
            writer.finish().expect("finish zip");
        }

        let valid_report = verify_zip_archive(&zip_path).await.expect("verify zip");
        assert!(valid_report.valid);
        assert_eq!(
            valid_report.integrity_status,
            IntegrityStatus::ArchiveVerified
        );
        assert_eq!(valid_report.entry_count, 1);

        // Corrupt a byte inside the zip stream -> CRC/structure verification fails cleanly
        let mut bytes = std::fs::read(&zip_path).expect("read zip");
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        std::fs::write(&zip_path, bytes).expect("corrupt zip");
        let corrupt_report = verify_zip_archive(&zip_path).await.expect("verify corrupt");
        assert!(!corrupt_report.valid);
        assert_eq!(
            corrupt_report.integrity_status,
            IntegrityStatus::HashMismatch
        );
    }
}
