use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use url::Url;

const WINDOWS_RESERVED_STEMS: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    WINDOWS_RESERVED_STEMS
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
}

/// Sanitizes an untrusted filename for Windows NTFS/Win32 rules (reserved device names, illegal chars, trailing dots/spaces).
pub fn sanitize_windows_filename(raw: &str) -> String {
    let leaf = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();

    let cleaned: String = leaf
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'
                    ..='\u{001F}' | '\u{007F}'
            )
        })
        .collect();

    let trimmed = cleaned.trim_end_matches(['.', ' ']).trim_start();
    let candidate = if trimmed.is_empty() || trimmed.chars().all(|c| c == '.') {
        "download.bin".to_owned()
    } else if is_windows_reserved_name(trimmed) {
        format!("_{trimmed}")
    } else {
        sanitize_filename::sanitize_with_options(
            trimmed,
            sanitize_filename::Options {
                windows: true,
                truncate: true,
                replacement: "",
            },
        )
    };

    if candidate.is_empty() {
        "download.bin".to_owned()
    } else {
        candidate
    }
}

/// Extracts filename from a `Content-Disposition` HTTP header supporting RFC 6266 and RFC 5987 (`filename*`).
pub fn parse_content_disposition_filename(header_value: &str) -> Option<String> {
    let mut plain_name: Option<String> = None;

    for part in header_value.split(';') {
        let trimmed = part.trim();
        let Some((key, raw_val)) = trimmed.split_once('=') else {
            continue;
        };
        let key_lower = key.trim().to_ascii_lowercase();
        let val = raw_val.trim();

        if key_lower == "filename*" {
            // Format: charset'language'encoded_value (e.g. UTF-8''release%20notes.pdf)
            let stripped = val.trim_matches('"');
            let encoded = if let Some((_, after_first)) = stripped.split_once('\'') {
                if let Some((_, value_part)) = after_first.split_once('\'') {
                    value_part
                } else {
                    after_first
                }
            } else {
                stripped
            };
            let decoded = percent_decode_str(encoded).decode_utf8_lossy().into_owned();
            let clean = decoded.trim();
            if !clean.is_empty() {
                return Some(clean.to_owned());
            }
        } else if key_lower == "filename" {
            let unquoted = val.trim_matches('"').trim_matches('\'').trim();
            if !unquoted.is_empty() {
                plain_name = Some(unquoted.to_owned());
            }
        }
    }

    plain_name
}

/// Resolves the best safe filename from `Content-Disposition`, URL path, and `Content-Type` MIME hint.
pub fn resolve_download_filename(
    url: &Url,
    content_disposition: Option<&str>,
    content_type: Option<&str>,
) -> String {
    let raw_candidate = content_disposition
        .and_then(parse_content_disposition_filename)
        .or_else(|| {
            url.path_segments()
                .and_then(|mut segments| {
                    segments
                        .rfind(|seg| !seg.is_empty())
                        .map(|seg| percent_decode_str(seg).decode_utf8_lossy().into_owned())
                })
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| "download".to_owned());

    let mut sanitized = sanitize_windows_filename(&raw_candidate);
    let has_extension = Path::new(&sanitized)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| !ext.is_empty());

    if !has_extension && let Some(raw_mime) = content_type {
        let mime_only = raw_mime.split(';').next().unwrap_or(raw_mime).trim();
        if !mime_only.eq_ignore_ascii_case("application/octet-stream")
            && let Some(exts) = mime_guess::get_mime_extensions_str(mime_only)
            && let Some(ext) = exts.first()
        {
            let ext_str = *ext;
            let mapped = if mime_only.eq_ignore_ascii_case("application/zip") {
                "zip"
            } else {
                ext_str
            };
            sanitized = format!("{sanitized}.{mapped}");
        }
    }

    sanitized
}

/// Produces a non-colliding file path in `dir`, appending ` (1)`, ` (2)`, etc. when files already exist.
pub fn deduplicate_path(dir: &Path, filename: &str) -> PathBuf {
    let initial = dir.join(filename);
    let part_path = PathBuf::from(format!("{}.dropdock.part", initial.to_string_lossy()));
    if !initial.exists() && !part_path.exists() {
        return initial;
    }

    let path_obj = Path::new(filename);
    let stem = path_obj
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("download");
    let ext = path_obj.extension().and_then(|e| e.to_str());

    for idx in 1u32..=10_000 {
        let next_name = match ext {
            Some(ext) if !ext.is_empty() => format!("{stem} ({idx}).{ext}"),
            _ => format!("{stem} ({idx})"),
        };
        let candidate = dir.join(next_name);
        let candidate_part =
            PathBuf::from(format!("{}.dropdock.part", candidate.to_string_lossy()));
        if !candidate.exists() && !candidate_part.exists() {
            return candidate;
        }
    }

    dir.join(format!("{stem}_overflow"))
}

/// Applies the Win32 `\\?\` extended-length path prefix when needed so deep paths (> 240 UTF-16 chars) succeed on Windows.
pub fn to_windows_long_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if raw.starts_with(r"\\?\") || raw.starts_with(r"\\.\") {
            return path.to_path_buf();
        }
        let utf16_len = raw.encode_utf16().count();
        if utf16_len <= 240 {
            return path.to_path_buf();
        }
        if let Ok(abs) = std::path::absolute(path) {
            let abs_str = abs.to_string_lossy();
            if let Some(unc_tail) = abs_str.strip_prefix(r"\\") {
                return PathBuf::from(format!(r"\\?\UNC\{unc_tail}"));
            }
            return PathBuf::from(format!(r"\\?\{abs_str}"));
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn parses_rfc6266_and_rfc5987_content_disposition() {
        assert_eq!(
            parse_content_disposition_filename(r#"attachment; filename="ubuntu-24.04.iso""#),
            Some("ubuntu-24.04.iso".to_owned())
        );
        assert_eq!(
            parse_content_disposition_filename(
                "attachment; filename=\"fallback.bin\"; filename*=UTF-8''release%20notes%20(v2).pdf"
            ),
            Some("release notes (v2).pdf".to_owned())
        );
    }

    #[test]
    fn sanitizes_windows_reserved_names_and_illegal_chars() {
        assert_eq!(sanitize_windows_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_windows_filename("nul"), "_nul");
        assert_eq!(sanitize_windows_filename("LPT9.zip"), "_LPT9.zip");
        assert_eq!(
            sanitize_windows_filename("my:file*name?.tar.gz   .. "),
            "myfilename.tar.gz"
        );
        assert_eq!(
            sanitize_windows_filename("../../evil\\path.exe"),
            "path.exe"
        );
    }

    #[test]
    fn resolves_extension_from_mime_and_deduplicates_collisions() {
        let url = Url::parse("https://cdn.example.com/download/archive").expect("url");
        let name = resolve_download_filename(&url, None, Some("application/zip"));
        assert_eq!(name, "archive.zip");

        let tmp = TempDir::new().expect("tempdir");
        fs::write(tmp.path().join("file.zip"), b"one").expect("write 1");
        fs::write(tmp.path().join("file (1).zip"), b"two").expect("write 2");

        let next = deduplicate_path(tmp.path(), "file.zip");
        assert_eq!(
            next.file_name().and_then(|s| s.to_str()),
            Some("file (2).zip")
        );
    }
}
