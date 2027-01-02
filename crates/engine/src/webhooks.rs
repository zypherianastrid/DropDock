use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::EngineError;
use crate::models::DownloadItem;

/// Lifecycle event emitted to a configured user webhook endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebhookEvent {
    DownloadStarted,
    DownloadCompleted,
    DownloadFailed,
    QueueCompleted,
}

impl WebhookEvent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DownloadStarted => "download.started",
            Self::DownloadCompleted => "download.completed",
            Self::DownloadFailed => "download.failed",
            Self::QueueCompleted => "queue.completed",
        }
    }
}

/// JSON body delivered to a configured webhook URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookPayload {
    pub event: String,
    pub timestamp_ms: i64,
    pub download_id: Option<String>,
    pub filename: Option<String>,
    pub status: Option<String>,
    pub total_bytes: Option<u64>,
    pub save_path: Option<String>,
    pub error_message: Option<String>,
}

impl WebhookPayload {
    pub fn from_download(event: WebhookEvent, item: &DownloadItem) -> Self {
        Self {
            event: event.as_str().to_owned(),
            timestamp_ms: Utc::now().timestamp_millis(),
            download_id: Some(item.id.clone()),
            filename: Some(item.filename.clone()),
            status: Some(format!("{:?}", item.status).to_ascii_lowercase()),
            total_bytes: item.total_bytes,
            save_path: Some(item.save_path.clone()),
            error_message: item.error_message.clone(),
        }
    }
}

/// Computes RFC 2104 HMAC-SHA256 (`sha256=<hex>`) using DropDock's direct `sha2` dependency.
pub fn sign_webhook_payload(secret: &str, body: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    let raw_key = secret.as_bytes();
    if raw_key.len() > BLOCK_SIZE {
        let digest = Sha256::digest(raw_key);
        key_block[..digest.len()].copy_from_slice(&digest);
    } else {
        key_block[..raw_key.len()].copy_from_slice(raw_key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(body);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    format!("sha256={}", hex::encode(outer.finalize()))
}

/// Sends a webhook JSON event with optional HMAC-SHA256 signature (`X-DropDock-Signature`).
pub async fn dispatch_webhook(
    client: &Client,
    url: &str,
    secret: Option<&str>,
    payload: &WebhookPayload,
) -> Result<u16, EngineError> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(EngineError::InvalidInput(
            "webhook URL must start with http:// or https://".to_owned(),
        ));
    }
    let body = serde_json::to_vec(payload)
        .map_err(|e| EngineError::Serialization(format!("failed serializing webhook: {e}")))?;

    let mut req = client
        .post(trimmed)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header("X-DropDock-Event", &payload.event)
        .timeout(Duration::from_secs(10));

    if let Some(sec) = secret.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header("X-DropDock-Signature", sign_webhook_payload(sec, &body));
    }

    let resp = req
        .body(body)
        .send()
        .await
        .map_err(|e| EngineError::Io(format!("webhook delivery failed: {e}")))?;
    Ok(resp.status().as_u16())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Bytes;
    use axum::http::HeaderMap;
    use axum::routing::post;
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;

    #[test]
    fn signs_payload_with_rfc2104_hmac_sha256_vector() {
        // RFC 4231 Test Case 2: key="Jefe", data="what do ya want for nothing?"
        let sig = sign_webhook_payload("Jefe", b"what do ya want for nothing?");
        assert_eq!(
            sig,
            "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[tokio::test]
    async fn dispatches_signed_webhook_event_to_http_receiver() {
        let captured: Arc<Mutex<Option<(String, String, String)>>> = Arc::new(Mutex::new(None));
        let cap_clone = captured.clone();
        let app = Router::new().route(
            "/hook",
            post(move |headers: HeaderMap, body: Bytes| {
                let c = cap_clone.clone();
                async move {
                    let ev = headers
                        .get("x-dropdock-event")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    let sig = headers
                        .get("x-dropdock-signature")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    *c.lock().unwrap() =
                        Some((ev, sig, String::from_utf8_lossy(&body).into_owned()));
                    axum::http::StatusCode::NO_CONTENT
                }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let payload = WebhookPayload {
            event: WebhookEvent::DownloadCompleted.as_str().to_owned(),
            timestamp_ms: 1_700_000_000_000,
            download_id: Some("dl-1".to_owned()),
            filename: Some("ubuntu.iso".to_owned()),
            status: Some("completed".to_owned()),
            total_bytes: Some(1024),
            save_path: Some("/downloads/ubuntu.iso".to_owned()),
            error_message: None,
        };
        let status = dispatch_webhook(
            &Client::new(),
            &format!("http://{addr}/hook"),
            Some("topsecret"),
            &payload,
        )
        .await
        .expect("dispatch ok");
        assert_eq!(status, 204);

        let (ev, sig, raw_body) = captured.lock().unwrap().clone().expect("received");
        assert_eq!(ev, "download.completed");
        assert_eq!(sig, sign_webhook_payload("topsecret", raw_body.as_bytes()));
    }
}
