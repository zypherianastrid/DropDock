use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_native_tls::TlsAcceptor;
use tracing::{info, warn};

use crate::db::DbHandle;
use crate::devices::{
    DeviceRegistry, LocalSendPrepareUploadRequest, build_localsend_info, discover_lan_devices,
    handover_file_to_device, save_received_handover, send_url_to_device,
    spawn_discovery_responder,
};
use crate::manager::{DownloadManager, EnqueueDownloadInput};
use crate::mcp::{McpRequest, handle_mcp_request};
use crate::rpc::{
    JsonRpcRequest, compute_ws_accept_key, decode_ws_frame, encode_ws_frame, encode_ws_text_frame,
    handle_json_rpc_request, parse_http_headers_block,
};

/// Configuration for the DropDock Automation, JSON-RPC, MCP, and Phone-to-PC Remote server.
#[derive(Debug, Clone)]
pub struct RemoteServerConfig {
    pub bind_addr: String,
    pub port: u16,
    pub auth_token: Option<String>,
    pub use_https: bool,
    pub pkcs12_path: Option<PathBuf>,
    pub pkcs12_password: Option<String>,
    pub device_name: String,
    pub handover_dir: PathBuf,
    pub ws_port: Option<u16>,
}

/// Live status summary for the DropDock Remote & Automation Server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RemoteServerStatus {
    pub running: bool,
    pub bind_addr: String,
    pub port: u16,
    pub ws_port: u16,
    pub use_https: bool,
    pub device_name: String,
    pub remote_ui_url: String,
    pub json_rpc_url: String,
    pub ws_rpc_url: String,
    pub mcp_url: String,
}

#[derive(Clone)]
struct RemoteState {
    manager: Arc<DownloadManager>,
    db: DbHandle,
    devices: Arc<DeviceRegistry>,
    auth_token: Option<String>,
    handover_dir: PathBuf,
    device_name: String,
    port: u16,
    use_https: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddDownloadApiBody {
    url: String,
    save_dir: Option<String>,
    filename: Option<String>,
    connections: Option<u8>,
    expected_sha256: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairRequestBody {
    code: String,
    device_name: String,
    host: String,
    port: u16,
    #[serde(default)]
    use_https: bool,
    #[serde(default = "default_platform")]
    platform: String,
}

fn default_platform() -> String {
    "remote".to_owned()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SendDeviceBody {
    device_id: String,
    url: String,
    filename: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HandoverSendBody {
    device_id: String,
    file_path: String,
}

async fn is_authorized(state: &RemoteState, headers: &HeaderMap) -> bool {
    let bearer = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim);

    if let Some(tok) = bearer
        && state.devices.is_valid_device_token(tok).await
    {
        return true;
    }

    match state.auth_token.as_deref().filter(|s| !s.is_empty()) {
        None => true,
        Some(expected) => bearer == Some(expected),
    }
}

fn json_response(status: StatusCode, value: Value) -> Response {
    (
        status,
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}

async fn api_health(State(state): State<RemoteState>) -> Response {
    json_response(
        StatusCode::OK,
        json!({
            "status": "ok",
            "service": "dropdock-remote",
            "version": env!("CARGO_PKG_VERSION"),
            "deviceName": state.device_name,
            "https": state.use_https,
            "port": state.port,
        }),
    )
}

async fn api_openapi_spec(State(state): State<RemoteState>) -> Response {
    let spec = crate::openapi::build_openapi_spec(
        env!("CARGO_PKG_VERSION"),
        state.port,
        state.use_https,
    );
    json_response(StatusCode::OK, spec)
}

async fn api_list_downloads(State(state): State<RemoteState>, headers: HeaderMap) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    match state.db.list_downloads(None, None, None) {
        Ok(items) => json_response(StatusCode::OK, serde_json::to_value(items).unwrap_or(json!([]))),
        Err(e) => json_response(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": e.to_string() })),
    }
}

async fn api_add_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    let Ok(req) = serde_json::from_slice::<AddDownloadApiBody>(&body) else {
        return json_response(StatusCode::BAD_REQUEST, json!({ "error": "Invalid JSON body" }));
    };
    let settings = state.db.get_settings().unwrap_or_default();
    let default_dir = state
        .db
        .list_libraries()
        .ok()
        .and_then(|libs| libs.into_iter().find(|l| l.id == settings.active_library_id))
        .map(|l| l.root_dir)
        .unwrap_or_else(|| ".".to_owned());
    let input = EnqueueDownloadInput {
        library_id: settings.active_library_id,
        url: req.url,
        filename_override: req.filename,
        save_dir: req.save_dir.unwrap_or(default_dir),
        category: None,
        apply_routing: Some(true),
        referrer: None,
        user_agent: None,
        basic_auth_username: None,
        basic_auth_password: None,
        expected_sha256: req.expected_sha256,
        max_connections: req.connections,
        priority: None,
        start_paused: false,
        schedule_for_next_window: None,
        scheduled_for: None,
        mirror_urls: None,
        proxy_override: None,
        browser_mode: None,
        media_quality: None,
    };
    match state.manager.start_download(input).await {
        Ok(created) => json_response(
            StatusCode::CREATED,
            serde_json::to_value(created).unwrap_or(Value::Null),
        ),
        Err(e) => json_response(StatusCode::BAD_REQUEST, json!({ "error": e.to_string() })),
    }
}

async fn api_pause_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    match state.manager.pause_download(&id).await {
        Ok(()) => json_response(StatusCode::OK, json!({ "paused": id })),
        Err(e) => json_response(StatusCode::BAD_REQUEST, json!({ "error": e.to_string() })),
    }
}

async fn api_resume_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    match state.manager.resume_download(&id).await {
        Ok(()) => json_response(StatusCode::OK, json!({ "resumed": id })),
        Err(e) => json_response(StatusCode::BAD_REQUEST, json!({ "error": e.to_string() })),
    }
}

async fn api_delete_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    match state.manager.cancel_download(&id, false).await {
        Ok(()) => json_response(StatusCode::OK, json!({ "removed": id })),
        Err(e) => json_response(StatusCode::BAD_REQUEST, json!({ "error": e.to_string() })),
    }
}

async fn api_jsonrpc(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let header_ok = is_authorized(&state, &headers).await;
    let Ok(req) = serde_json::from_slice::<JsonRpcRequest>(&body) else {
        return json_response(
            StatusCode::BAD_REQUEST,
            json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }),
        );
    };
    let resp = handle_json_rpc_request(
        &state.manager,
        &state.db,
        req,
        state.auth_token.as_deref(),
        header_ok,
    )
    .await;
    json_response(
        StatusCode::OK,
        serde_json::to_value(resp).unwrap_or(Value::Null),
    )
}

async fn api_mcp(State(state): State<RemoteState>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    let Ok(req) = serde_json::from_slice::<McpRequest>(&body) else {
        return json_response(
            StatusCode::BAD_REQUEST,
            json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }),
        );
    };
    match handle_mcp_request(&state.manager, &state.db, &state.devices, req).await {
        Some(resp) => json_response(
            StatusCode::OK,
            serde_json::to_value(resp).unwrap_or(Value::Null),
        ),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

async fn api_pair_device(State(state): State<RemoteState>, body: Bytes) -> Response {
    let Ok(req) = serde_json::from_slice::<PairRequestBody>(&body) else {
        return json_response(StatusCode::BAD_REQUEST, json!({ "error": "Invalid JSON body" }));
    };
    match state
        .devices
        .verify_and_pair_device(
            &req.code,
            req.device_name,
            req.host,
            req.port,
            req.use_https,
            req.platform,
        )
        .await
    {
        Ok(paired) => json_response(
            StatusCode::OK,
            serde_json::to_value(paired).unwrap_or(Value::Null),
        ),
        Err(e) => json_response(StatusCode::UNAUTHORIZED, json!({ "error": e.to_string() })),
    }
}

async fn api_list_devices(State(state): State<RemoteState>, headers: HeaderMap) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    let list = state.devices.list_paired_devices().await;
    json_response(StatusCode::OK, serde_json::to_value(list).unwrap_or(json!([])))
}

async fn api_discover_devices(State(state): State<RemoteState>, headers: HeaderMap) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    let discovered = discover_lan_devices(500).await;
    json_response(
        StatusCode::OK,
        serde_json::to_value(discovered).unwrap_or(json!([])),
    )
}

async fn api_send_to_device(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    let Ok(req) = serde_json::from_slice::<SendDeviceBody>(&body) else {
        return json_response(StatusCode::BAD_REQUEST, json!({ "error": "Invalid JSON body" }));
    };
    let Some(dev) = state.devices.get_paired_device(&req.device_id).await else {
        return json_response(StatusCode::NOT_FOUND, json!({ "error": "Device not found" }));
    };
    let client = Client::new();
    match send_url_to_device(&client, &dev, &req.url, req.filename.as_deref()).await {
        Ok(()) => json_response(StatusCode::OK, json!({ "sent": true, "device": dev.name })),
        Err(e) => json_response(StatusCode::BAD_GATEWAY, json!({ "error": e.to_string() })),
    }
}

async fn api_handover_send(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    let Ok(req) = serde_json::from_slice::<HandoverSendBody>(&body) else {
        return json_response(StatusCode::BAD_REQUEST, json!({ "error": "Invalid JSON body" }));
    };
    let Some(dev) = state.devices.get_paired_device(&req.device_id).await else {
        return json_response(StatusCode::NOT_FOUND, json!({ "error": "Device not found" }));
    };
    let client = Client::new();
    match handover_file_to_device(&client, &dev, std::path::Path::new(&req.file_path)).await {
        Ok(rec) => json_response(StatusCode::OK, serde_json::to_value(rec).unwrap_or(Value::Null)),
        Err(e) => json_response(StatusCode::BAD_GATEWAY, json!({ "error": e.to_string() })),
    }
}

async fn api_handover_receive(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_authorized(&state, &headers).await {
        return json_response(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
    }
    let filename = headers
        .get("x-dropdock-filename")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("handover.bin");
    let expected_sha = headers
        .get("x-dropdock-sha256")
        .and_then(|v| v.to_str().ok());
    let from_device = headers
        .get("x-dropdock-device")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("paired-device");
    match save_received_handover(&state.handover_dir, filename, expected_sha, from_device, &body).await {
        Ok(rec) => {
            state.devices.record_handover(rec.clone()).await;
            json_response(StatusCode::CREATED, serde_json::to_value(rec).unwrap_or(Value::Null))
        }
        Err(e) => json_response(StatusCode::BAD_REQUEST, json!({ "error": e.to_string() })),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalSendUploadQuery {
    session_id: String,
    file_id: String,
    token: String,
}

async fn api_localsend_info(State(state): State<RemoteState>) -> Response {
    let fingerprint = format!("dropdock-{}", state.device_name.to_ascii_lowercase());
    let info = build_localsend_info(&state.device_name, state.port, state.use_https, &fingerprint);
    json_response(
        StatusCode::OK,
        serde_json::to_value(info).unwrap_or(Value::Null),
    )
}

async fn api_localsend_prepare_upload(State(state): State<RemoteState>, body: Bytes) -> Response {
    let Ok(req) = serde_json::from_slice::<LocalSendPrepareUploadRequest>(&body) else {
        return json_response(StatusCode::BAD_REQUEST, json!({ "error": "Invalid LocalSend request" }));
    };
    if req.files.is_empty() {
        return json_response(StatusCode::BAD_REQUEST, json!({ "error": "No files supplied" }));
    }
    let resp = state
        .devices
        .register_localsend_session(req.info.alias, &req.files)
        .await;
    json_response(
        StatusCode::OK,
        serde_json::to_value(resp).unwrap_or(Value::Null),
    )
}

async fn api_localsend_upload(
    State(state): State<RemoteState>,
    Query(q): Query<LocalSendUploadQuery>,
    body: Bytes,
) -> Response {
    let Some((sender_alias, filename, expected_sha)) = state
        .devices
        .consume_localsend_upload_token(&q.session_id, &q.file_id, &q.token)
        .await
    else {
        return json_response(StatusCode::FORBIDDEN, json!({ "error": "Invalid LocalSend token" }));
    };
    match save_received_handover(
        &state.handover_dir,
        &filename,
        expected_sha.as_deref(),
        &sender_alias,
        &body,
    )
    .await
    {
        Ok(rec) => {
            state.devices.record_handover(rec).await;
            StatusCode::OK.into_response()
        }
        Err(e) => json_response(StatusCode::BAD_REQUEST, json!({ "error": e.to_string() })),
    }
}

async fn remote_mobile_ui(State(state): State<RemoteState>) -> Html<String> {
    Html(format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>DropDock Remote — {device}</title>
<style>
  :root {{ color-scheme: dark; --bg: #0f1115; --card: #171a21; --border: #262b36; --text: #eef1f6; --muted: #8f98a8; --accent: #3b82f6; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; font-family: system-ui, -apple-system, sans-serif; background: var(--bg); color: var(--text); padding: 16px; }}
  .wrap {{ max-width: 680px; margin: 0 auto; display: flex; flex-direction: column; gap: 14px; }}
  .card {{ background: var(--card); border: 1px solid var(--border); border-radius: 10px; padding: 14px; }}
  h1 {{ font-size: 18px; margin: 0 0 4px; }}
  .muted {{ color: var(--muted); font-size: 12px; }}
  form {{ display: flex; gap: 8px; margin-top: 8px; }}
  input {{ flex: 1; background: #0b0d11; border: 1px solid var(--border); border-radius: 6px; padding: 10px; color: var(--text); font-size: 14px; }}
  button {{ background: var(--accent); color: #fff; border: 0; border-radius: 6px; padding: 10px 14px; font-weight: 600; cursor: pointer; }}
  button.sec {{ background: #262b36; }}
  .item {{ display: flex; justify-content: space-between; align-items: center; gap: 8px; padding: 10px 0; border-top: 1px solid var(--border); }}
  .item:first-child {{ border-top: 0; }}
  .fname {{ font-size: 14px; font-weight: 600; word-break: break-all; }}
</style>
</head>
<body>
<div class="wrap">
  <div class="card">
    <h1>DropDock Remote</h1>
    <div class="muted">Host: {device} &middot; Phone-to-PC Control</div>
    <form id="addForm">
      <input id="urlInput" type="url" placeholder="Paste HTTP/HTTPS/FTP URL to download on PC..." required />
      <button type="submit">Download</button>
    </form>
  </div>
  <div class="card">
    <div style="display:flex;justify-content:space-between;align-items:center;">
      <strong>Downloads</strong>
      <button class="sec" onclick="refreshList()">Refresh</button>
    </div>
    <div id="list" class="muted" style="margin-top:8px;">Loading...</div>
  </div>
</div>
<script>
const tok = new URLSearchParams(location.search).get('token') || '';
const hdrs = tok ? {{ 'Authorization': 'Bearer ' + tok, 'Content-Type': 'application/json' }} : {{ 'Content-Type': 'application/json' }};
async function refreshList() {{
  const res = await fetch('/api/downloads', {{ headers: hdrs }});
  const el = document.getElementById('list');
  if (!res.ok) {{ el.textContent = 'Auth required (pass ?token=...)'; return; }}
  const items = await res.json();
  if (!items.length) {{ el.textContent = 'No downloads queued.'; return; }}
  el.innerHTML = items.map(i => `
    <div class="item">
      <div>
        <div class="fname">${{i.filename}}</div>
        <div class="muted">${{i.status}} &middot; ${{i.downloadedBytes}} / ${{i.totalBytes || '?'}} B</div>
      </div>
      <div style="display:flex;gap:6px;">
        <button class="sec" onclick="act('${{i.id}}','pause')">Pause</button>
        <button onclick="act('${{i.id}}','resume')">Resume</button>
      </div>
    </div>`).join('');
}}
async function act(id, op) {{
  await fetch('/api/downloads/' + id + '/' + op, {{ method: 'POST', headers: hdrs }});
  refreshList();
}}
document.getElementById('addForm').addEventListener('submit', async (e) => {{
  e.preventDefault();
  const url = document.getElementById('urlInput').value.trim();
  if (!url) return;
  await fetch('/api/downloads', {{ method: 'POST', headers: hdrs, body: JSON.stringify({{ url }}) }});
  document.getElementById('urlInput').value = '';
  refreshList();
}});
refreshList();
</script>
</body>
</html>"#,
        device = state.device_name
    ))
}

fn build_router(state: RemoteState) -> Router {
    Router::new()
        .route("/", get(remote_mobile_ui))
        .route("/remote", get(remote_mobile_ui))
        .route("/api/health", get(api_health))
        .route("/api/v1/openapi.json", get(api_openapi_spec))
        .route("/api/downloads", get(api_list_downloads).post(api_add_download))
        .route("/api/downloads/{id}/pause", post(api_pause_download))
        .route("/api/downloads/{id}/resume", post(api_resume_download))
        .route("/api/downloads/{id}", delete(api_delete_download))
        .route("/api/devices/pair", post(api_pair_device))
        .route("/api/devices", get(api_list_devices))
        .route("/api/devices/discover", post(api_discover_devices))
        .route("/api/devices/send", post(api_send_to_device))
        .route("/api/devices/receive-url", post(api_add_download))
        .route("/api/handover/send", post(api_handover_send))
        .route("/api/handover/receive", post(api_handover_receive))
        .route("/api/localsend/v2/info", get(api_localsend_info))
        .route("/api/localsend/v2/prepare-upload", post(api_localsend_prepare_upload))
        .route("/api/localsend/v2/upload", post(api_localsend_upload))
        .route("/jsonrpc", post(api_jsonrpc))
        .route("/mcp", post(api_mcp))
        .with_state(state)
}

async fn handle_ws_connection<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    manager: Arc<DownloadManager>,
    db: DbHandle,
    expected_token: Option<String>,
) {
    let mut header_buf = vec![0u8; 8192];
    let Ok(n) = stream.read(&mut header_buf).await else {
        return;
    };
    if n == 0 {
        return;
    }
    let req_str = String::from_utf8_lossy(&header_buf[..n]);
    let headers = parse_http_headers_block(&req_str);
    let Some(ws_key) = headers.get("sec-websocket-key") else {
        let _ = stream
            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
            .await;
        return;
    };
    let header_authorized = match expected_token.as_deref().filter(|s| !s.is_empty()) {
        None => true,
        Some(expected) => headers
            .get("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            == Some(expected),
    };
    let accept = compute_ws_accept_key(ws_key);
    let handshake = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    if stream.write_all(handshake.as_bytes()).await.is_err() {
        return;
    }

    let mut rx_buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    loop {
        match stream.read(&mut tmp).await {
            Ok(0) | Err(_) => break,
            Ok(read_n) => rx_buf.extend_from_slice(&tmp[..read_n]),
        }
        while let Some((opcode, payload, consumed)) = decode_ws_frame(&rx_buf) {
            rx_buf.drain(..consumed);
            match opcode {
                0x8 => {
                    let _ = stream.write_all(&encode_ws_frame(0x8, &[])).await;
                    return;
                }
                0x9 => {
                    let _ = stream.write_all(&encode_ws_frame(0xA, &payload)).await;
                }
                0x1 => {
                    let text = String::from_utf8_lossy(&payload);
                    let resp_json = match serde_json::from_str::<JsonRpcRequest>(&text) {
                        Ok(req) => {
                            let r = handle_json_rpc_request(
                                &manager,
                                &db,
                                req,
                                expected_token.as_deref(),
                                header_authorized,
                            )
                            .await;
                            serde_json::to_string(&r).unwrap_or_default()
                        }
                        Err(_) => r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}"#.to_owned(),
                    };
                    if stream
                        .write_all(&encode_ws_text_frame(&resp_json))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
                _ => {}
            }
        }
    }
}

/// Starts the DropDock Remote, Automation API, HTTP/WebSocket JSON-RPC, MCP, and Device Discovery servers.
pub async fn start_remote_server(
    manager: Arc<DownloadManager>,
    db: DbHandle,
    devices: Arc<DeviceRegistry>,
    config: RemoteServerConfig,
) -> Result<RemoteServerStatus, String> {
    let ws_port = config.ws_port.unwrap_or_else(|| config.port.saturating_add(1));
    let http_addr: SocketAddr = format!("{}:{}", config.bind_addr, config.port)
        .parse()
        .map_err(|e| format!("invalid bind address: {e}"))?;
    let ws_addr: SocketAddr = format!("{}:{}", config.bind_addr, ws_port)
        .parse()
        .map_err(|e| format!("invalid WebSocket bind address: {e}"))?;

    let state = RemoteState {
        manager: manager.clone(),
        db: db.clone(),
        devices: devices.clone(),
        auth_token: config.auth_token.clone(),
        handover_dir: config.handover_dir.clone(),
        device_name: config.device_name.clone(),
        port: config.port,
        use_https: config.use_https,
    };

    let router = build_router(state);
    let listener = TcpListener::bind(http_addr)
        .await
        .map_err(|e| format!("failed binding HTTP/HTTPS remote port {}: {e}", config.port))?;
    let actual_port = listener.local_addr().map(|a| a.port()).unwrap_or(config.port);

    if config.use_https {
        let p12_path = config
            .pkcs12_path
            .as_ref()
            .ok_or_else(|| "HTTPS remote mode requires a PKCS#12 (.pfx/.p12) certificate path".to_owned())?;
        let p12_bytes = tokio::fs::read(p12_path)
            .await
            .map_err(|e| format!("failed reading PKCS#12 file: {e}"))?;
        let pass = config.pkcs12_password.as_deref().unwrap_or("");
        let identity = native_tls::Identity::from_pkcs12(&p12_bytes, pass)
            .map_err(|e| format!("invalid PKCS#12 identity: {e}"))?;
        let acceptor = TlsAcceptor::from(
            native_tls::TlsAcceptor::new(identity)
                .map_err(|e| format!("failed creating TLS acceptor: {e}"))?,
        );
        let inner_listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("failed binding internal HTTPS bridge: {e}"))?;
        let inner_addr = inner_listener
            .local_addr()
            .map_err(|e| format!("failed reading internal HTTPS bridge addr: {e}"))?;
        tokio::spawn(async move {
            if let Err(e) = axum::serve(inner_listener, router).await {
                warn!(error = %e, "Internal HTTPS bridge server exited");
            }
        });
        tokio::spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    break;
                };
                let acceptor_clone = acceptor.clone();
                tokio::spawn(async move {
                    if let Ok(mut tls_stream) = acceptor_clone.accept(tcp).await
                        && let Ok(mut backend) = tokio::net::TcpStream::connect(inner_addr).await
                    {
                        let _ = tokio::io::copy_bidirectional(&mut tls_stream, &mut backend).await;
                    }
                });
            }
        });
        info!("HTTPS TLS listener active on port {actual_port}");
    } else {
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, router).await {
                warn!(error = %e, "Remote HTTP server exited");
            }
        });
    }

    let ws_listener = TcpListener::bind(ws_addr)
        .await
        .map_err(|e| format!("failed binding WebSocket JSON-RPC port {ws_port}: {e}"))?;
    let actual_ws_port = ws_listener.local_addr().map(|a| a.port()).unwrap_or(ws_port);
    let ws_token = config.auth_token.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = ws_listener.accept().await {
            let mgr = manager.clone();
            let db_c = db.clone();
            let tok = ws_token.clone();
            tokio::spawn(handle_ws_connection(stream, mgr, db_c, tok));
        }
    });

    let _ = spawn_discovery_responder(config.device_name.clone(), actual_port, config.use_https);

    let scheme = if config.use_https { "https" } else { "http" };
    let ws_scheme = if config.use_https { "wss" } else { "ws" };
    let host_display = if config.bind_addr == "0.0.0.0" {
        "127.0.0.1".to_owned()
    } else {
        config.bind_addr.clone()
    };

    info!(port = actual_port, ws_port = actual_ws_port, "DropDock Remote & JSON-RPC server started");

    Ok(RemoteServerStatus {
        running: true,
        bind_addr: config.bind_addr,
        port: actual_port,
        ws_port: actual_ws_port,
        use_https: config.use_https,
        device_name: config.device_name,
        remote_ui_url: format!("{scheme}://{host_display}:{actual_port}/remote"),
        json_rpc_url: format!("{scheme}://{host_display}:{actual_port}/jsonrpc"),
        ws_rpc_url: format!("{ws_scheme}://{host_display}:{actual_ws_port}/ws"),
        mcp_url: format!("{scheme}://{host_display}:{actual_port}/mcp"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{DbConfig, DbHandle};
    use tempfile::TempDir;

    #[tokio::test]
    async fn remote_server_serves_health_remote_ui_jsonrpc_and_ws() {
        let tmp = TempDir::new().expect("tempdir");
        let (db, _) = DbHandle::open(DbConfig {
            db_path: tmp.path().join("remote.sqlite"),
            default_downloads_dir: tmp.path().to_path_buf(),
            default_cache_dir: tmp.path().join("cache"),
        })
        .expect("open db");
        let manager = Arc::new(DownloadManager::new(
            db.clone(),
            tokio::runtime::Handle::current(),
        ));
        let devices = Arc::new(DeviceRegistry::new());

        let status = start_remote_server(
            manager,
            db,
            devices,
            RemoteServerConfig {
                bind_addr: "127.0.0.1".to_owned(),
                port: 0,
                ws_port: Some(0),
                auth_token: Some("tok123".to_owned()),
                use_https: false,
                pkcs12_path: None,
                pkcs12_password: None,
                device_name: "TestPC".to_owned(),
                handover_dir: tmp.path().join("handovers"),
            },
        )
        .await
        .expect("start remote server");

        let client = Client::new();
        let health = client
            .get(format!("http://127.0.0.1:{}/api/health", status.port))
            .send()
            .await
            .expect("health");
        assert!(health.status().is_success());

        let remote_html = client
            .get(&status.remote_ui_url)
            .send()
            .await
            .expect("remote ui")
            .text()
            .await
            .expect("text");
        assert!(remote_html.contains("DropDock Remote"));

        let rpc_res: Value = client
            .post(&status.json_rpc_url)
            .bearer_auth("tok123")
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(r#"{"jsonrpc":"2.0","id":1,"method":"aria2.getVersion","params":[]}"#)
            .send()
            .await
            .expect("jsonrpc")
            .json()
            .await
            .expect("json");
        assert!(rpc_res["result"]["version"].as_str().unwrap_or("").contains("dropdock"));

        let openapi: Value = client
            .get(format!("http://127.0.0.1:{}/api/v1/openapi.json", status.port))
            .send()
            .await
            .expect("openapi")
            .json()
            .await
            .expect("openapi json");
        assert_eq!(openapi["openapi"], "3.1.0");
        assert!(openapi["paths"]["/api/downloads"].is_object());
    }

    #[tokio::test]
    async fn remote_server_supports_localsend_v2_roundtrip() {
        let tmp = TempDir::new().expect("tempdir");
        let handover_dir = tmp.path().join("handovers");
        let (db, _) = DbHandle::open(DbConfig {
            db_path: tmp.path().join("ls.sqlite"),
            default_downloads_dir: tmp.path().to_path_buf(),
            default_cache_dir: tmp.path().join("cache"),
        })
        .expect("open db");
        let manager = Arc::new(DownloadManager::new(
            db.clone(),
            tokio::runtime::Handle::current(),
        ));
        let devices = Arc::new(DeviceRegistry::new());
        let status = start_remote_server(
            manager,
            db,
            devices.clone(),
            RemoteServerConfig {
                bind_addr: "127.0.0.1".to_owned(),
                port: 0,
                ws_port: Some(0),
                auth_token: Some("tok123".to_owned()),
                use_https: false,
                pkcs12_path: None,
                pkcs12_password: None,
                device_name: "DropDockPC".to_owned(),
                handover_dir: handover_dir.clone(),
            },
        )
        .await
        .expect("start remote server");

        let client = Client::new();
        let info_val: Value = client
            .get(format!("http://127.0.0.1:{}/api/localsend/v2/info", status.port))
            .send()
            .await
            .expect("info")
            .json()
            .await
            .expect("info json");
        assert_eq!(info_val["alias"], "DropDockPC");
        assert_eq!(info_val["version"], "2.1");

        let src_file = tmp.path().join("hello-ls.txt");
        std::fs::write(&src_file, b"hello localsend v2").expect("write src");
        let peer = crate::devices::DiscoveredDevice {
            name: "DropDockPC".to_owned(),
            host: "127.0.0.1".to_owned(),
            port: status.port,
            use_https: false,
            version: "localsend/2.1".to_owned(),
            platform: "desktop".to_owned(),
        };
        let sent = crate::devices::send_file_via_localsend(&client, &peer, "Phone", &src_file)
            .await
            .expect("send via localsend");
        assert_eq!(sent.filename, "hello-ls.txt");
        assert_eq!(
            std::fs::read(handover_dir.join("hello-ls.txt")).expect("received file"),
            b"hello localsend v2"
        );
        assert_eq!(devices.list_handovers().await.len(), 1);
    }
}
