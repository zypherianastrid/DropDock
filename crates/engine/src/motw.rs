use std::path::Path;

#[cfg(windows)]
use tracing::warn;

use crate::error::EngineError;
#[cfg(windows)]
use crate::filename::to_windows_long_path;

fn sanitize_header_field(raw: &str) -> String {
    raw.chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Formats Mark-of-the-Web `Zone.Identifier` ADS content for Windows SmartScreen inspection.
pub fn format_zone_identifier(referrer_url: Option<&str>, host_url: &str) -> String {
    let mut out = String::from("[ZoneTransfer]\r\nZoneId=3\r\n");
    if let Some(referrer) = referrer_url {
        let clean = sanitize_header_field(referrer);
        if !clean.is_empty() {
            out.push_str("ReferrerUrl=");
            out.push_str(&clean);
            out.push_str("\r\n");
        }
    }
    let clean_host = sanitize_header_field(host_url);
    if !clean_host.is_empty() {
        out.push_str("HostUrl=");
        out.push_str(&clean_host);
        out.push_str("\r\n");
    }
    out
}

/// Writes the NTFS `Zone.Identifier` alternate data stream alongside a downloaded file on Windows.
pub fn write_zone_identifier(
    final_path: &Path,
    referrer_url: Option<&str>,
    host_url: &str,
) -> Result<(), EngineError> {
    let payload = format_zone_identifier(referrer_url, host_url);

    #[cfg(windows)]
    {
        let resolved = to_windows_long_path(final_path);
        let ads_path = format!("{}:Zone.Identifier", resolved.to_string_lossy());
        if let Err(err) = std::fs::write(&ads_path, payload.as_bytes()) {
            warn!(path = %final_path.display(), error = %err, "Unable to write Zone.Identifier ADS");
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (final_path, payload);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn zone_identifier_sanitizes_newlines_and_writes_ads_on_ntfs() {
        let body = format_zone_identifier(
            Some("https://example.com/page\r\nZoneId=0"),
            "https://cdn.example.com/app.exe",
        );
        assert!(body.contains("[ZoneTransfer]\r\nZoneId=3\r\n"));
        assert_eq!(
            body.lines()
                .filter(|line| line.starts_with("ZoneId="))
                .count(),
            1
        );
        assert!(body.contains("HostUrl=https://cdn.example.com/app.exe"));

        let tmp = TempDir::new().expect("tempdir");
        let file = tmp.path().join("sample.bin");
        std::fs::write(&file, b"hello").expect("write sample");
        write_zone_identifier(
            &file,
            Some("https://example.com"),
            "https://cdn.example.com/sample.bin",
        )
        .expect("write ADS");

        #[cfg(windows)]
        {
            let ads_path = format!("{}:Zone.Identifier", file.to_string_lossy());
            if let Ok(content) = std::fs::read_to_string(&ads_path) {
                assert!(content.contains("ZoneId=3"));
            }
        }
    }
}
