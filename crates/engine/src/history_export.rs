use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::EngineError;
use crate::models::DownloadHistoryItem;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum HistoryExportFormat {
    Csv,
    Json,
}

fn csv_escape_field(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        let escaped = value.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        value.to_owned()
    }
}

/// Formats RFC-4180 CSV or pretty JSON reports from persisted `DownloadHistoryItem` rows.
pub fn export_history_items(
    items: &[DownloadHistoryItem],
    format: HistoryExportFormat,
) -> Result<String, EngineError> {
    match format {
        HistoryExportFormat::Json => {
            serde_json::to_string_pretty(items).map_err(|err| EngineError::Serialization(err.to_string()))
        }
        HistoryExportFormat::Csv => {
            let mut out = String::from(
                "id,downloadId,libraryId,filename,url,savePath,category,totalBytes,status,integrityStatus,completedAt\r\n",
            );
            for item in items {
                let status_str =
                    serde_json::to_value(item.status)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_else(|| "unknown".to_owned());
                let category_str =
                    serde_json::to_value(item.category)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_else(|| "others".to_owned());
                let integrity_str =
                    serde_json::to_value(item.integrity_status)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_else(|| "none".to_owned());
                let row = [
                    csv_escape_field(&item.id),
                    csv_escape_field(item.download_id.as_deref().unwrap_or("")),
                    csv_escape_field(&item.library_id),
                    csv_escape_field(&item.filename),
                    csv_escape_field(&item.url),
                    csv_escape_field(&item.save_path),
                    csv_escape_field(&category_str),
                    item.total_bytes
                        .map(|n| n.to_string())
                        .unwrap_or_default(),
                    csv_escape_field(&status_str),
                    csv_escape_field(&integrity_str),
                    item.completed_at.to_string(),
                ]
                .join(",");
                out.push_str(&row);
                out.push_str("\r\n");
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Category, DownloadStatus, IntegrityStatus};

    fn sample_rows() -> Vec<DownloadHistoryItem> {
        vec![DownloadHistoryItem {
            id: "hist-1".to_owned(),
            download_id: Some("dl-1".to_owned()),
            library_id: "default".to_owned(),
            filename: "report, \"final\".zip".to_owned(),
            url: "https://cdn.example.org/report.zip?a=1&b=2".to_owned(),
            save_path: r#"C:\Downloads\Archives\report, "final".zip"#.to_owned(),
            category: Category::Compressed,
            total_bytes: Some(2048),
            status: DownloadStatus::Completed,
            integrity_status: IntegrityStatus::Sha256Verified,
            completed_at: 1700000000000,
        }]
    }

    #[test]
    fn export_history_csv_uses_rfc4180_escaping() {
        let csv = export_history_items(&sample_rows(), HistoryExportFormat::Csv)
            .expect("csv export succeeds");
        let lines: Vec<&str> = csv.split("\r\n").filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("id,downloadId,libraryId,filename,url,"));
        assert!(
            lines[1].contains("\"report, \"\"final\"\".zip\""),
            "CSV must RFC-4180 quote commas and double quotes: {}",
            lines[1]
        );
    }

    #[test]
    fn export_history_json_roundtrips_items() {
        let json = export_history_items(&sample_rows(), HistoryExportFormat::Json)
            .expect("json export succeeds");
        let decoded: Vec<serde_json::Value> =
            serde_json::from_str(&json).expect("valid JSON output");
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0]["id"], "hist-1");
        assert_eq!(decoded[0]["totalBytes"], 2048);
    }
}
