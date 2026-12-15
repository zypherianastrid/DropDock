use std::collections::HashMap;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use crate::db::DbHandle;
use crate::manager::{DownloadManager, EnqueueDownloadInput};
use crate::models::{DownloadItem, DownloadStatus};

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// JSON-RPC 2.0 request envelope compatible with aria2 and DropDock RPC clients.
#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

/// JSON-RPC 2.0 error payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
}

/// JSON-RPC 2.0 response envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    pub fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Value, code: i64, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0".to_owned(),
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

fn map_status_to_aria2(status: DownloadStatus) -> &'static str {
    match status {
        DownloadStatus::Downloading
        | DownloadStatus::Probing
        | DownloadStatus::Finalizing
        | DownloadStatus::Verifying => "active",
        DownloadStatus::Queued | DownloadStatus::Scheduled => "waiting",
        DownloadStatus::Paused => "paused",
        DownloadStatus::Completed => "complete",
        DownloadStatus::Failed => "error",
    }
}

/// Formats a `DownloadItem` into an aria2-compatible status object.
pub fn download_to_aria2_status(item: &DownloadItem) -> Value {
    let dir = std::path::Path::new(&item.save_path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| ".".to_owned());
    json!({
        "gid": item.id,
        "status": map_status_to_aria2(item.status),
        "totalLength": item.total_bytes.unwrap_or(0).to_string(),
        "completedLength": item.downloaded_bytes.to_string(),
        "uploadLength": "0",
        "downloadSpeed": item.speed_bytes_per_sec.to_string(),
        "uploadSpeed": "0",
        "dir": dir,
        "files": [
            {
                "index": "1",
                "path": item.save_path,
                "length": item.total_bytes.unwrap_or(0).to_string(),
                "completedLength": item.downloaded_bytes.to_string(),
                "selected": "true",
                "uris": [{ "uri": item.url, "status": "used" }]
            }
        ],
        "errorMessage": item.error_message,
        "dropdock": {
            "filename": item.filename,
            "category": item.category,
            "status": item.status,
            "sourceKind": item.source_kind,
            "expectedSha256": item.expected_sha256,
        }
    })
}

fn strip_aria2_token<'a>(
    params: &'a [Value],
    expected_token: Option<&str>,
) -> Result<&'a [Value], (i64, String)> {
    let mut slice = params;
    let mut provided_token: Option<&str> = None;
    if let Some(first) = params.first().and_then(|v| v.as_str())
        && let Some(tok) = first.strip_prefix("token:")
    {
        provided_token = Some(tok);
        slice = &params[1..];
    }
    if let Some(expected) = expected_token.filter(|s| !s.is_empty())
        && provided_token != Some(expected)
    {
        return Err((-32001, "Unauthorized: invalid or missing aria2 token".to_owned()));
    }
    Ok(slice)
}

/// Dispatches an aria2-compatible or DropDock JSON-RPC 2.0 request.
pub async fn handle_json_rpc_request(
    manager: &DownloadManager,
    db: &DbHandle,
    req: JsonRpcRequest,
    expected_token: Option<&str>,
    header_authorized: bool,
) -> JsonRpcResponse {
    let id = req.id.clone().unwrap_or(Value::Null);
    let raw_params = match &req.params {
        Some(Value::Array(arr)) => arr.as_slice(),
        Some(Value::Null) | None => &[],
        Some(_) => {
            return JsonRpcResponse::err(id, -32602, "params must be an array");
        }
    };

    let token_check = if header_authorized { None } else { expected_token };
    let params = match strip_aria2_token(raw_params, token_check) {
        Ok(p) => p,
        Err((code, msg)) => return JsonRpcResponse::err(id, code, msg),
    };

    match req.method.as_str() {
        "aria2.getVersion" | "dropdock.getVersion" => JsonRpcResponse::ok(
            id,
            json!({
                "version": concat!("1.37.0-dropdock-", env!("CARGO_PKG_VERSION")),
                "enabledFeatures": ["Async DNS", "BitTorrent", "HTTPS", "Message Digest", "FTP", "MCP"]
            }),
        ),
        "aria2.getGlobalStat" | "dropdock.getGlobalStat" => {
            let items = match db.list_downloads(None, None, None) {
                Ok(v) => v,
                Err(e) => return JsonRpcResponse::err(id, -32000, e.to_string()),
            };
            let mut active = 0usize;
            let mut waiting = 0usize;
            let mut stopped = 0usize;
            let mut speed = 0u64;
            for item in items {
                match item.status {
                    DownloadStatus::Downloading
                    | DownloadStatus::Probing
                    | DownloadStatus::Finalizing
                    | DownloadStatus::Verifying => {
                        active += 1;
                        speed = speed.saturating_add(item.speed_bytes_per_sec);
                    }
                    DownloadStatus::Queued | DownloadStatus::Scheduled => waiting += 1,
                    DownloadStatus::Paused
                    | DownloadStatus::Completed
                    | DownloadStatus::Failed => {
                        stopped += 1;
                    }
                }
            }
            JsonRpcResponse::ok(
                id,
                json!({
                    "downloadSpeed": speed.to_string(),
                    "uploadSpeed": "0",
                    "numActive": active.to_string(),
                    "numWaiting": waiting.to_string(),
                    "numStopped": stopped.to_string(),
                    "numStoppedTotal": stopped.to_string(),
                }),
            )
        }
        "aria2.addUri" | "dropdock.addUri" => {
            let uris: Vec<String> = match params.first() {
                Some(Value::Array(arr)) => arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect(),
                Some(Value::String(s)) => vec![s.clone()],
                _ => return JsonRpcResponse::err(id, -32602, "expected URIs array as first parameter"),
            };
            let Some(primary_url) = uris.first().cloned() else {
                return JsonRpcResponse::err(id, -32602, "URIs array must not be empty");
            };
            let opts = params.get(1).and_then(|v| v.as_object()).cloned().unwrap_or_default();
            let settings = db.get_settings().unwrap_or_default();
            let default_dir = db
                .list_libraries()
                .ok()
                .and_then(|libs| libs.into_iter().find(|l| l.id == settings.active_library_id))
                .map(|l| l.root_dir)
                .unwrap_or_else(|| ".".to_owned());

            let save_dir = opts
                .get("dir")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .unwrap_or(default_dir);
            let filename_override = opts.get("out").and_then(|v| v.as_str()).map(str::to_owned);
            let max_connections = opts
                .get("max-connection-per-server")
                .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                .map(|n| n.clamp(1, 32) as u8);
            let expected_sha256 = opts
                .get("checksum")
                .and_then(|v| v.as_str())
                .and_then(|c| c.strip_prefix("sha-256=").or(Some(c)))
                .map(str::to_owned);
            let start_paused = opts
                .get("pause")
                .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "true")))
                .unwrap_or(false);
            let mirror_urls = if uris.len() > 1 {
                Some(uris[1..].to_vec())
            } else {
                None
            };

            let input = EnqueueDownloadInput {
                library_id: settings.active_library_id,
                url: primary_url,
                filename_override,
                save_dir,
                category: None,
                apply_routing: Some(true),
                referrer: None,
                user_agent: None,
                basic_auth_username: None,
                basic_auth_password: None,
                expected_sha256,
                max_connections,
                priority: None,
                start_paused,
                schedule_for_next_window: None,
                scheduled_for: None,
                mirror_urls,
                proxy_override: None,
                browser_mode: None,
                media_quality: None,
            };

            match manager.start_download(input).await {
                Ok(created) => JsonRpcResponse::ok(id, Value::String(created.id)),
                Err(e) => JsonRpcResponse::err(id, -32000, e.to_string()),
            }
        }
        "aria2.pause" | "aria2.forcePause" | "dropdock.pause" => {
            let Some(gid) = params.first().and_then(|v| v.as_str()) else {
                return JsonRpcResponse::err(id, -32602, "missing gid parameter");
            };
            match manager.pause_download(gid).await {
                Ok(()) => JsonRpcResponse::ok(id, Value::String(gid.to_owned())),
                Err(e) => JsonRpcResponse::err(id, -32000, e.to_string()),
            }
        }
        "aria2.unpause" | "dropdock.resume" => {
            let Some(gid) = params.first().and_then(|v| v.as_str()) else {
                return JsonRpcResponse::err(id, -32602, "missing gid parameter");
            };
            match manager.resume_download(gid).await {
                Ok(()) => JsonRpcResponse::ok(id, Value::String(gid.to_owned())),
                Err(e) => JsonRpcResponse::err(id, -32000, e.to_string()),
            }
        }
        "aria2.remove" | "aria2.forceRemove" | "dropdock.remove" => {
            let Some(gid) = params.first().and_then(|v| v.as_str()) else {
                return JsonRpcResponse::err(id, -32602, "missing gid parameter");
            };
            match manager.cancel_download(gid, false).await {
                Ok(()) => JsonRpcResponse::ok(id, Value::String(gid.to_owned())),
                Err(e) => JsonRpcResponse::err(id, -32000, e.to_string()),
            }
        }
        "aria2.tellStatus" | "dropdock.tellStatus" => {
            let Some(gid) = params.first().and_then(|v| v.as_str()) else {
                return JsonRpcResponse::err(id, -32602, "missing gid parameter");
            };
            match db.list_downloads(None, None, None) {
                Ok(items) => {
                    if let Some(item) = items.into_iter().find(|i| i.id == gid) {
                        JsonRpcResponse::ok(id, download_to_aria2_status(&item))
                    } else {
                        JsonRpcResponse::err(id, -32004, format!("GID {gid} not found"))
                    }
                }
                Err(e) => JsonRpcResponse::err(id, -32000, e.to_string()),
            }
        }
        "aria2.tellActive" => {
            let items = db.list_downloads(None, None, None).unwrap_or_default();
            let filtered: Vec<Value> = items
                .iter()
                .filter(|i| matches!(i.status, DownloadStatus::Downloading | DownloadStatus::Probing | DownloadStatus::Verifying))
                .map(download_to_aria2_status)
                .collect();
            JsonRpcResponse::ok(id, Value::Array(filtered))
        }
        "aria2.tellWaiting" => {
            let items = db.list_downloads(None, None, None).unwrap_or_default();
            let filtered: Vec<Value> = items
                .iter()
                .filter(|i| matches!(i.status, DownloadStatus::Queued | DownloadStatus::Scheduled | DownloadStatus::Paused))
                .map(download_to_aria2_status)
                .collect();
            JsonRpcResponse::ok(id, Value::Array(filtered))
        }
        "aria2.tellStopped" => {
            let items = db.list_downloads(None, None, None).unwrap_or_default();
            let filtered: Vec<Value> = items
                .iter()
                .filter(|i| matches!(i.status, DownloadStatus::Completed | DownloadStatus::Failed))
                .map(download_to_aria2_status)
                .collect();
            JsonRpcResponse::ok(id, Value::Array(filtered))
        }
        "dropdock.listDownloads" => {
            let items = db.list_downloads(None, None, None).unwrap_or_default();
            JsonRpcResponse::ok(id, serde_json::to_value(items).unwrap_or(Value::Array(vec![])))
        }
        "dropdock.grabLinks" => {
            let Some(url) = params.first().and_then(|v| v.as_str()) else {
                return JsonRpcResponse::err(id, -32602, "missing url parameter");
            };
            let depth = params.get(1).and_then(|v| v.as_u64()).unwrap_or(1) as u8;
            match manager.grab_page_links(url, depth, None).await {
                Ok(res) => JsonRpcResponse::ok(id, serde_json::to_value(res).unwrap_or(Value::Null)),
                Err(e) => JsonRpcResponse::err(id, -32000, e.to_string()),
            }
        }
        "system.multicall" => {
            let Some(calls) = params.first().and_then(|v| v.as_array()) else {
                return JsonRpcResponse::err(id, -32602, "expected array of call objects");
            };
            let mut results = Vec::with_capacity(calls.len());
            for call in calls {
                let method = call.get("methodName").and_then(|v| v.as_str()).unwrap_or("");
                let sub_params = call.get("params").cloned();
                let sub_req = JsonRpcRequest {
                    jsonrpc: Some("2.0".to_owned()),
                    id: Some(Value::Null),
                    method: method.to_owned(),
                    params: sub_params,
                };
                let sub_resp = Box::pin(handle_json_rpc_request(
                    manager,
                    db,
                    sub_req,
                    expected_token,
                    header_authorized,
                ))
                .await;
                if let Some(err) = sub_resp.error {
                    results.push(json!({ "faultCode": err.code, "faultString": err.message }));
                } else {
                    results.push(Value::Array(vec![sub_resp.result.unwrap_or(Value::Null)]));
                }
            }
            JsonRpcResponse::ok(id, Value::Array(results))
        }
        other => JsonRpcResponse::err(id, -32601, format!("Method not found: {other}")),
    }
}

/// Computes the RFC 6455 `Sec-WebSocket-Accept` header value from a client's `Sec-WebSocket-Key`.
pub fn compute_ws_accept_key(client_key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(client_key.trim().as_bytes());
    hasher.update(WS_GUID.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(hasher.finalize())
}

/// Decodes a single client-to-server RFC 6455 WebSocket frame from `buf`, returning `(opcode, payload, consumed_bytes)`.
pub fn decode_ws_frame(buf: &[u8]) -> Option<(u8, Vec<u8>, usize)> {
    if buf.len() < 2 {
        return None;
    }
    let opcode = buf[0] & 0x0f;
    let masked = (buf[1] & 0x80) != 0;
    let mut len = (buf[1] & 0x7f) as usize;
    let mut offset = 2usize;

    if len == 126 {
        if buf.len() < offset + 2 {
            return None;
        }
        len = u16::from_be_bytes([buf[offset], buf[offset + 1]]) as usize;
        offset += 2;
    } else if len == 127 {
        if buf.len() < offset + 8 {
            return None;
        }
        let raw = u64::from_be_bytes(buf[offset..offset + 8].try_into().ok()?);
        if raw > 16 * 1024 * 1024 {
            return None;
        }
        len = raw as usize;
        offset += 8;
    }

    let mask = if masked {
        if buf.len() < offset + 4 {
            return None;
        }
        let m = [buf[offset], buf[offset + 1], buf[offset + 2], buf[offset + 3]];
        offset += 4;
        Some(m)
    } else {
        None
    };

    if buf.len() < offset + len {
        return None;
    }
    let mut payload = buf[offset..offset + len].to_vec();
    if let Some(m) = mask {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= m[i % 4];
        }
    }
    Some((opcode, payload, offset + len))
}

/// Encodes an unmasked server-to-client RFC 6455 WebSocket frame.
pub fn encode_ws_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 10);
    out.push(0x80 | (opcode & 0x0f));
    let len = payload.len();
    if len < 126 {
        out.push(len as u8);
    } else if len <= u16::MAX as usize {
        out.push(126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

pub fn encode_ws_text_frame(text: &str) -> Vec<u8> {
    encode_ws_frame(0x1, text.as_bytes())
}

pub fn parse_http_headers_block(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in raw.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            map.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{DbConfig, DbHandle};
    use tempfile::TempDir;

    #[test]
    fn computes_rfc6455_accept_key_and_roundtrips_masked_ws_frame() {
        // RFC 6455 Section 4.2.2 test vector
        assert_eq!(
            compute_ws_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );

        let payload = br#"{"jsonrpc":"2.0","id":1,"method":"aria2.getVersion"}"#;
        let mask = [0x12, 0x34, 0x56, 0x78];
        let mut frame = vec![0x81, 0x80 | (payload.len() as u8)];
        frame.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            frame.push(b ^ mask[i % 4]);
        }

        let (opcode, decoded, consumed) = decode_ws_frame(&frame).expect("decode ws frame");
        assert_eq!(opcode, 0x1);
        assert_eq!(consumed, frame.len());
        assert_eq!(decoded, payload);
    }

    #[tokio::test]
    async fn aria2_json_rpc_handles_version_token_and_global_stat() {
        let tmp = TempDir::new().expect("tempdir");
        let (db, _) = DbHandle::open(DbConfig {
            db_path: tmp.path().join("rpc.sqlite"),
            default_downloads_dir: tmp.path().to_path_buf(),
            default_cache_dir: tmp.path().join("cache"),
        })
        .expect("open db");
        let manager = DownloadManager::new(db.clone(), tokio::runtime::Handle::current());

        let unauth = handle_json_rpc_request(
            &manager,
            &db,
            JsonRpcRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(1)),
                method: "aria2.getVersion".to_owned(),
                params: None,
            },
            Some("secret123"),
            false,
        )
        .await;
        assert!(unauth.error.is_some());

        let ok_resp = handle_json_rpc_request(
            &manager,
            &db,
            JsonRpcRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(2)),
                method: "aria2.getVersion".to_owned(),
                params: Some(json!(["token:secret123"])),
            },
            Some("secret123"),
            false,
        )
        .await;
        assert!(ok_resp.error.is_none());
        let ver = ok_resp.result.expect("version result");
        assert!(ver["version"].as_str().unwrap_or("").contains("dropdock"));

        let stat_resp = handle_json_rpc_request(
            &manager,
            &db,
            JsonRpcRequest {
                jsonrpc: Some("2.0".to_owned()),
                id: Some(json!(3)),
                method: "aria2.getGlobalStat".to_owned(),
                params: Some(json!(["token:secret123"])),
            },
            Some("secret123"),
            false,
        )
        .await;
        assert_eq!(stat_resp.result.unwrap()["numActive"], "0");
    }
}
