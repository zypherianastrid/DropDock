use std::sync::Arc;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::db::DbHandle;
use crate::devices::{DeviceRegistry, send_url_to_device};
use crate::integrity::ChecksumAlgorithm;
use crate::manager::{DownloadManager, EnqueueDownloadInput};
use crate::models::DownloadStatus;
use std::time::{Duration, Instant};

/// MCP JSON-RPC 2.0 request payload.
#[derive(Debug, Clone, Deserialize)]
pub struct McpRequest {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

/// MCP JSON-RPC 2.0 response payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<McpError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpError {
    pub code: i64,
    pub message: String,
}

impl McpResponse {
    fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id,
            result: Some(result),
            error: None,
        }
    }

    fn err(id: Value, code: i64, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id,
            result: None,
            error: Some(McpError {
                code,
                message: message.into(),
            }),
        }
    }
}

/// Returns the list of MCP tools exposed to AI assistants for controlling DropDock.
pub fn mcp_tool_definitions() -> Value {
    json!([
        {
            "name": "add_download",
            "description": "Enqueue a new HTTP/HTTPS/FTP/FTPS download in DropDock.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Download URL" },
                    "saveDir": { "type": "string", "description": "Optional destination directory" },
                    "filename": { "type": "string", "description": "Optional filename override" },
                    "connections": { "type": "integer", "description": "Optional max concurrent segments (1-32)" },
                    "expectedSha256": { "type": "string", "description": "Optional expected SHA-256 hex digest" }
                },
                "required": ["url"]
            }
        },
        {
            "name": "pause_download",
            "description": "Pause an active or queued download by ID.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }
        },
        {
            "name": "resume_download",
            "description": "Resume a paused or failed download by ID.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }
        },
        {
            "name": "list_downloads",
            "description": "List downloads managed by DropDock.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string", "description": "Optional status filter (downloading, paused, completed, failed, queued)" }
                }
            }
        },
        {
            "name": "get_download_status",
            "description": "Get detailed progress and status for a single download ID.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }
        },
        {
            "name": "grab_links",
            "description": "Scan a webpage, FTP directory, HTTP Index of, GitHub Release, or Hugging Face repo for downloadable links.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "depth": { "type": "integer", "description": "Crawl depth (1 or 2)" }
                },
                "required": ["url"]
            }
        },
        {
            "name": "send_to_device",
            "description": "Send a download URL to a paired DropDock peer device.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "deviceId": { "type": "string" },
                    "url": { "type": "string" },
                    "filename": { "type": "string" }
                },
                "required": ["deviceId", "url"]
            }
        },
        {
            "name": "wait_for_download",
            "description": "Wait until a download finishes, fails, or is paused (up to 1800 seconds).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Download ID" },
                    "timeoutSecs": { "type": "integer", "description": "Maximum seconds to wait (default 60, max 1800)" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "remove_downloads",
            "description": "Remove one or more downloads from DropDock's list (keeps files on disk unless deleteFiles is true).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Download IDs to remove"
                    },
                    "deleteFiles": { "type": "boolean", "description": "Whether to delete downloaded files from disk (default false)" }
                },
                "required": ["ids"]
            }
        },
        {
            "name": "set_speed_limit",
            "description": "Set or clear the global download speed limit in KB/s (0 or null lifts the limit).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kbps": { "type": ["integer", "null"], "description": "Global speed limit in KB/s (0 or null for uncapped)" }
                }
            }
        },
        {
            "name": "list_queues",
            "description": "Return queue summary counts, active global speed limit, and schedule window status.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "verify_download",
            "description": "Verify a completed download against an expected hash (sha256, sha1, md5, or crc32).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Download ID" },
                    "algorithm": { "type": "string", "description": "Hash algorithm: sha256 (default), sha1, md5, crc32" },
                    "expectedHash": { "type": "string", "description": "Expected hex digest" }
                },
                "required": ["id", "expectedHash"]
            }
        }
    ])
}

/// Handles a single MCP JSON-RPC 2.0 request. Returns `None` for notifications without an `id`.
pub async fn handle_mcp_request(
    manager: &DownloadManager,
    db: &DbHandle,
    devices: &DeviceRegistry,
    req: McpRequest,
) -> Option<McpResponse> {
    if req.id.is_none() && req.method.starts_with("notifications/") {
        return None;
    }
    let id = req.id.clone().unwrap_or(Value::Null);

    let resp = match req.method.as_str() {
        "initialize" => McpResponse::ok(
            id,
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "dropdock-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        ),
        "ping" => McpResponse::ok(id, json!({})),
        "tools/list" => McpResponse::ok(id, json!({ "tools": mcp_tool_definitions() })),
        "tools/call" => {
            let mcp_enabled = db.get_settings().map(|s| s.mcp_enabled).unwrap_or(false);
            if !mcp_enabled {
                return Some(McpResponse::ok(
                    id,
                    json!({
                        "content": [{
                            "type": "text",
                            "text": "MCP & CLI access is disabled. Enable it in DropDock -> Settings -> MCP & CLI."
                        }],
                        "isError": true
                    }),
                ));
            }
            let params = req.params.unwrap_or(Value::Null);
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match dispatch_mcp_tool(manager, db, devices, name, &args).await {
                Ok(text) => McpResponse::ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": false
                    }),
                ),
                Err(err) => McpResponse::ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": err }],
                        "isError": true
                    }),
                ),
            }
        }
        other => McpResponse::err(id, -32601, format!("Unknown MCP method: {other}")),
    };
    Some(resp)
}

async fn dispatch_mcp_tool(
    manager: &DownloadManager,
    db: &DbHandle,
    devices: &DeviceRegistry,
    name: &str,
    args: &Value,
) -> Result<String, String> {
    match name {
        "add_download" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing url".to_owned())?
                .to_owned();
            let settings = db.get_settings().unwrap_or_default();
            let default_dir = db
                .list_libraries()
                .ok()
                .and_then(|libs| libs.into_iter().find(|l| l.id == settings.active_library_id))
                .map(|l| l.root_dir)
                .unwrap_or_else(|| ".".to_owned());
            let save_dir = args
                .get("saveDir")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .unwrap_or(default_dir);
            let input = EnqueueDownloadInput {
                library_id: settings.active_library_id,
                url,
                filename_override: args
                    .get("filename")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
                save_dir,
                category: None,
                apply_routing: Some(true),
                referrer: None,
                user_agent: None,
                basic_auth_username: None,
                basic_auth_password: None,
                expected_sha256: args
                    .get("expectedSha256")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
                max_connections: args
                    .get("connections")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.clamp(1, 32) as u8),
                priority: None,
                start_paused: false,
                schedule_for_next_window: None,
                scheduled_for: None,
                mirror_urls: None,
                proxy_override: None,
                browser_mode: None,
                media_quality: None,
            };
            let created = manager
                .start_download(input)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&created).map_err(|e| e.to_string())
        }
        "pause_download" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing id".to_owned())?;
            manager
                .pause_download(id)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("Paused download {id}"))
        }
        "resume_download" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing id".to_owned())?;
            manager
                .resume_download(id)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("Resumed download {id}"))
        }
        "list_downloads" => {
            let filter = args.get("status").and_then(|v| v.as_str());
            let mut items = db
                .list_downloads(None, None, None)
                .map_err(|e| e.to_string())?;
            if let Some(status_str) = filter {
                let target = status_str.to_ascii_lowercase();
                items.retain(|i| {
                    serde_json::to_string(&i.status)
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .contains(&target)
                });
            }
            serde_json::to_string_pretty(&items).map_err(|e| e.to_string())
        }
        "get_download_status" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing id".to_owned())?;
            let items = db
                .list_downloads(None, None, None)
                .map_err(|e| e.to_string())?;
            let found = items
                .into_iter()
                .find(|i| i.id == id)
                .ok_or_else(|| format!("Download {id} not found"))?;
            serde_json::to_string_pretty(&found).map_err(|e| e.to_string())
        }
        "grab_links" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing url".to_owned())?;
            let depth = args.get("depth").and_then(|v| v.as_u64()).unwrap_or(1) as u8;
            let res = manager
                .grab_page_links(url, depth, None)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())
        }
        "send_to_device" => {
            let device_id = args
                .get("deviceId")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing deviceId".to_owned())?;
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing url".to_owned())?;
            let filename = args.get("filename").and_then(|v| v.as_str());
            let dev = devices
                .get_paired_device(device_id)
                .await
                .ok_or_else(|| format!("Paired device {device_id} not found"))?;
            let client = Client::new();
            send_url_to_device(&client, &dev, url, filename)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("Sent {url} to device {}", dev.name))
        }
        "wait_for_download" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing id".to_owned())?;
            let timeout_secs = args
                .get("timeoutSecs")
                .and_then(|v| v.as_u64())
                .unwrap_or(60)
                .clamp(1, 1800);
            let deadline = Instant::now() + Duration::from_secs(timeout_secs);
            loop {
                let item = db
                    .get_download(id)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("Download {id} not found"))?;
                if matches!(
                    item.status,
                    DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Paused
                ) {
                    return serde_json::to_string_pretty(&item).map_err(|e| e.to_string());
                }
                if Instant::now() >= deadline {
                    return Err(format!(
                        "Timed out waiting for download {id} after {timeout_secs}s (status: {:?})",
                        item.status
                    ));
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
        "remove_downloads" => {
            let ids: Vec<String> = args
                .get("ids")
                .and_then(|v| v.as_array())
                .ok_or_else(|| "missing ids array".to_owned())?
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            if ids.is_empty() {
                return Err("ids array cannot be empty".to_owned());
            }
            let delete_files = args
                .get("deleteFiles")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let count = ids.len();
            manager
                .remove_downloads(ids, delete_files, true)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "Removed {count} download(s) (deleteFiles={delete_files})"
            ))
        }
        "set_speed_limit" => {
            let raw = args.get("kbps").and_then(|v| v.as_u64());
            let limit = raw.filter(|&n| n > 0);
            let mut settings = db.get_settings().map_err(|e| e.to_string())?;
            settings.speed_limit_kbps = limit;
            db.update_settings(settings.clone())
                .map_err(|e| e.to_string())?;
            manager.apply_live_settings(&settings).await;
            match limit {
                Some(v) => Ok(format!("Global speed limit set to {v} KB/s")),
                None => Ok("Global speed limit cleared (uncapped)".to_owned()),
            }
        }
        "list_queues" => {
            let settings = db.get_settings().map_err(|e| e.to_string())?;
            let items = db
                .list_downloads(None, None, None)
                .map_err(|e| e.to_string())?;
            let mut downloading = 0usize;
            let mut queued = 0usize;
            let mut paused = 0usize;
            let mut completed = 0usize;
            let mut failed = 0usize;
            let mut scheduled = 0usize;
            for item in &items {
                match item.status {
                    DownloadStatus::Downloading
                    | DownloadStatus::Probing
                    | DownloadStatus::Finalizing
                    | DownloadStatus::Verifying => {
                        downloading += 1;
                    }
                    DownloadStatus::Queued => queued += 1,
                    DownloadStatus::Paused => paused += 1,
                    DownloadStatus::Completed => completed += 1,
                    DownloadStatus::Failed => failed += 1,
                    DownloadStatus::Scheduled => scheduled += 1,
                }
            }
            serde_json::to_string_pretty(&json!({
                "total": items.len(),
                "downloading": downloading,
                "queued": queued,
                "paused": paused,
                "scheduled": scheduled,
                "completed": completed,
                "failed": failed,
                "speedLimitKbps": settings.speed_limit_kbps,
                "simultaneousDownloads": settings.simultaneous_downloads,
                "connectionsPerDownload": settings.connections_per_download,
                "scheduleWindowEnabled": settings.schedule_window_enabled,
                "scheduleStartTime": settings.schedule_start_time,
                "scheduleStopTime": settings.schedule_stop_time,
            }))
            .map_err(|e| e.to_string())
        }
        "verify_download" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing id".to_owned())?;
            let expected = args
                .get("expectedHash")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing expectedHash".to_owned())?;
            let alg = match args
                .get("algorithm")
                .and_then(|v| v.as_str())
                .unwrap_or("sha256")
                .to_ascii_lowercase()
                .as_str()
            {
                "sha256" | "sha-256" => ChecksumAlgorithm::Sha256,
                "sha1" | "sha-1" => ChecksumAlgorithm::Sha1,
                "md5" => ChecksumAlgorithm::Md5,
                "crc32" | "crc-32" => ChecksumAlgorithm::Crc32,
                other => return Err(format!("Unsupported algorithm: {other}")),
            };
            let report = manager
                .verify_download_checksum(id, alg, Some(expected.to_owned()))
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
        }
        other => Err(format!("Unknown MCP tool: {other}")),
    }
}

/// Runs an interactive stdio MCP Server loop reading newline-delimited JSON-RPC 2.0 messages.
pub async fn run_mcp_stdio_loop(
    manager: Arc<DownloadManager>,
    db: DbHandle,
    devices: Arc<DeviceRegistry>,
) -> std::io::Result<()> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut reader = BufReader::new(stdin).lines();

    while let Some(line) = reader.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<McpRequest>(trimmed) else {
            let err_resp = McpResponse::err(Value::Null, -32700, "Parse error");
            let out = serde_json::to_string(&err_resp).unwrap_or_default();
            stdout.write_all(out.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
            continue;
        };
        if let Some(resp) = handle_mcp_request(&manager, &db, &devices, req).await {
            let out = serde_json::to_string(&resp).unwrap_or_default();
            stdout.write_all(out.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{DbConfig, DbHandle};
    use tempfile::TempDir;

    #[tokio::test]
    async fn mcp_initialize_and_tools_list_expose_download_controls() {
        let tmp = TempDir::new().expect("tempdir");
        let (db, _) = DbHandle::open(DbConfig {
            db_path: tmp.path().join("mcp.sqlite"),
            default_downloads_dir: tmp.path().to_path_buf(),
            default_cache_dir: tmp.path().join("cache"),
        })
        .expect("open db");
        let manager = DownloadManager::new(db.clone(), tokio::runtime::Handle::current());
        let devices = DeviceRegistry::new();

        let init = handle_mcp_request(
            &manager,
            &db,
            &devices,
            McpRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(1)),
                method: "initialize".to_owned(),
                params: None,
            },
        )
        .await
        .expect("init response");
        assert_eq!(init.result.unwrap()["serverInfo"]["name"], "dropdock-mcp");

        let list = handle_mcp_request(
            &manager,
            &db,
            &devices,
            McpRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(2)),
                method: "tools/list".to_owned(),
                params: None,
            },
        )
        .await
        .expect("tools list");
        let tools = list.result.unwrap()["tools"].as_array().unwrap().len();
        assert_eq!(tools, 12);

        // Disabled by default -> tool calls must be rejected with guidance message.
        let blocked = handle_mcp_request(
            &manager,
            &db,
            &devices,
            McpRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(3)),
                method: "tools/call".to_owned(),
                params: Some(json!({ "name": "list_downloads", "arguments": {} })),
            },
        )
        .await
        .expect("blocked call");
        let blocked_res = blocked.result.unwrap();
        assert_eq!(blocked_res["isError"], true);
        assert!(
            blocked_res["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("Settings -> MCP & CLI")
        );

        // Enable MCP access in settings and verify new tools work cleanly.
        let mut settings = db.get_settings().expect("get settings");
        settings.mcp_enabled = true;
        db.update_settings(settings).expect("update settings");

        let call = handle_mcp_request(
            &manager,
            &db,
            &devices,
            McpRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(4)),
                method: "tools/call".to_owned(),
                params: Some(json!({ "name": "list_downloads", "arguments": {} })),
            },
        )
        .await
        .expect("tools call");
        assert_eq!(call.result.unwrap()["isError"], false);

        let limit_call = handle_mcp_request(
            &manager,
            &db,
            &devices,
            McpRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(5)),
                method: "tools/call".to_owned(),
                params: Some(json!({ "name": "set_speed_limit", "arguments": { "kbps": 2048 } })),
            },
        )
        .await
        .expect("speed limit call");
        assert_eq!(limit_call.result.unwrap()["isError"], false);
        assert_eq!(
            db.get_settings().expect("settings").speed_limit_kbps,
            Some(2048)
        );

        let queues_call = handle_mcp_request(
            &manager,
            &db,
            &devices,
            McpRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(6)),
                method: "tools/call".to_owned(),
                params: Some(json!({ "name": "list_queues", "arguments": {} })),
            },
        )
        .await
        .expect("list queues call");
        let queues_res = queues_call.result.unwrap();
        assert_eq!(queues_res["isError"], false);
        assert!(
            queues_res["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("\"speedLimitKbps\": 2048")
        );
    }
}
