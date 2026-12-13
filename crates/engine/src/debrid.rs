use std::time::Duration;

use reqwest::Client;
use reqwest::header::CONTENT_TYPE;
use serde::{Deserialize, Serialize};
use specta::Type;
use url::Url;

use crate::error::EngineError;

/// Supported Debrid cloud torrent offloading providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum DebridProvider {
    #[default]
    None,
    RealDebrid,
    AllDebrid,
    TorBox,
}

/// Resolved direct HTTP download link produced by a Debrid service for a magnet/torrent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DebridResolvedLink {
    pub filename: String,
    pub download_url: String,
    pub filesize_bytes: Option<u64>,
}

fn encode_form(pairs: &[(&str, &str)]) -> String {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(k, v);
    }
    ser.finish()
}

async fn parse_json_response(resp: reqwest::Response) -> Result<serde_json::Value, EngineError> {
    let text = resp
        .text()
        .await
        .map_err(|e| EngineError::Io(format!("Debrid response read failed: {e}")))?;
    serde_json::from_str(&text)
        .map_err(|e| EngineError::Serialization(format!("Debrid invalid JSON: {e}")))
}

/// Resolves a magnet URI through Real-Debrid, AllDebrid, or TorBox into direct HTTPS download URLs.
pub async fn resolve_magnet_via_debrid(
    provider: DebridProvider,
    api_key: &str,
    magnet_uri: &str,
) -> Result<Vec<DebridResolvedLink>, EngineError> {
    let key = api_key.trim();
    if provider == DebridProvider::None || key.is_empty() {
        return Err(EngineError::InvalidInput(
            "Debrid provider and API key must be configured in Settings".to_owned(),
        ));
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|err| EngineError::Io(err.to_string()))?;

    match provider {
        DebridProvider::RealDebrid => resolve_real_debrid(&client, key, magnet_uri).await,
        DebridProvider::AllDebrid => resolve_all_debrid(&client, key, magnet_uri).await,
        DebridProvider::TorBox => resolve_torbox(&client, key, magnet_uri).await,
        DebridProvider::None => unreachable!(),
    }
}

async fn resolve_real_debrid(
    client: &Client,
    api_key: &str,
    magnet: &str,
) -> Result<Vec<DebridResolvedLink>, EngineError> {
    let add_http = client
        .post("https://api.real-debrid.com/rest/1.0/torrents/addMagnet")
        .bearer_auth(api_key)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(encode_form(&[("magnet", magnet)]))
        .send()
        .await
        .map_err(|e| EngineError::Io(format!("Real-Debrid addMagnet failed: {e}")))?;
    let add_resp = parse_json_response(add_http).await?;

    let torrent_id = add_resp
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| EngineError::Io(format!("Real-Debrid rejected magnet: {add_resp}")))?;

    let _ = client
        .post(format!(
            "https://api.real-debrid.com/rest/1.0/torrents/selectFiles/{torrent_id}"
        ))
        .bearer_auth(api_key)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(encode_form(&[("files", "all")]))
        .send()
        .await;

    let info_http = client
        .get(format!(
            "https://api.real-debrid.com/rest/1.0/torrents/info/{torrent_id}"
        ))
        .bearer_auth(api_key)
        .send()
        .await
        .map_err(|e| EngineError::Io(e.to_string()))?;
    let info = parse_json_response(info_http).await?;

    let links = info
        .get("links")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut resolved = Vec::new();
    for link_val in links {
        let Some(link) = link_val.as_str() else {
            continue;
        };
        let unrestrict_http = client
            .post("https://api.real-debrid.com/rest/1.0/unrestrict/link")
            .bearer_auth(api_key)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(encode_form(&[("link", link)]))
            .send()
            .await
            .map_err(|e| EngineError::Io(e.to_string()))?;
        let unrestrict = parse_json_response(unrestrict_http).await?;
        if let Some(dl_url) = unrestrict.get("download").and_then(|v| v.as_str()) {
            let filename = unrestrict
                .get("filename")
                .and_then(|v| v.as_str())
                .unwrap_or("debrid_download.bin")
                .to_owned();
            let filesize_bytes = unrestrict.get("filesize").and_then(|v| v.as_u64());
            resolved.push(DebridResolvedLink {
                filename,
                download_url: dl_url.to_owned(),
                filesize_bytes,
            });
        }
    }
    if resolved.is_empty() {
        return Err(EngineError::Conflict(
            "Real-Debrid torrent is still caching on remote servers; retry shortly".to_owned(),
        ));
    }
    Ok(resolved)
}

async fn resolve_all_debrid(
    client: &Client,
    api_key: &str,
    magnet: &str,
) -> Result<Vec<DebridResolvedLink>, EngineError> {
    let upload_url = Url::parse_with_params(
        "https://api.alldebrid.com/v4/magnet/upload",
        &[("agent", "DropDock"), ("apikey", api_key), ("magnets[]", magnet)],
    )
    .map_err(|e| EngineError::InvalidInput(e.to_string()))?;
    let resp_http = client
        .get(upload_url)
        .send()
        .await
        .map_err(|e| EngineError::Io(format!("AllDebrid upload failed: {e}")))?;
    let resp = parse_json_response(resp_http).await?;

    let magnets = resp
        .pointer("/data/magnets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| EngineError::Io(format!("AllDebrid unexpected response: {resp}")))?;
    let mut resolved = Vec::new();
    if let Some(first) = magnets.first()
        && let Some(links) = first.get("links").and_then(|v| v.as_array())
    {
        for item in links {
            if let Some(raw_link) = item.get("link").and_then(|v| v.as_str()) {
                let unlock_url = Url::parse_with_params(
                    "https://api.alldebrid.com/v4/link/unlock",
                    &[("agent", "DropDock"), ("apikey", api_key), ("link", raw_link)],
                )
                .map_err(|e| EngineError::InvalidInput(e.to_string()))?;
                let unlocked_http = client
                    .get(unlock_url)
                    .send()
                    .await
                    .map_err(|e| EngineError::Io(e.to_string()))?;
                let unlocked = parse_json_response(unlocked_http).await?;
                if let Some(dl_url) = unlocked.pointer("/data/link").and_then(|v| v.as_str()) {
                    let filename = unlocked
                        .pointer("/data/filename")
                        .and_then(|v| v.as_str())
                        .unwrap_or("debrid_download.bin")
                        .to_owned();
                    let filesize_bytes = unlocked.pointer("/data/filesize").and_then(|v| v.as_u64());
                    resolved.push(DebridResolvedLink {
                        filename,
                        download_url: dl_url.to_owned(),
                        filesize_bytes,
                    });
                }
            }
        }
    }
    if resolved.is_empty() {
        return Err(EngineError::Conflict(
            "AllDebrid magnet queued on cloud; retry once cached".to_owned(),
        ));
    }
    Ok(resolved)
}

async fn resolve_torbox(
    client: &Client,
    api_key: &str,
    magnet: &str,
) -> Result<Vec<DebridResolvedLink>, EngineError> {
    let created_http = client
        .post("https://api.torbox.app/v1/api/torrents/createtorrent")
        .bearer_auth(api_key)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(encode_form(&[("magnet", magnet)]))
        .send()
        .await
        .map_err(|e| EngineError::Io(format!("TorBox createtorrent failed: {e}")))?;
    let created = parse_json_response(created_http).await?;

    let torrent_id = created
        .pointer("/data/torrent_id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| EngineError::Io(format!("TorBox rejected magnet: {created}")))?;

    let dl_url = Url::parse_with_params(
        "https://api.torbox.app/v1/api/torrents/requestdl",
        &[
            ("token", api_key),
            ("torrent_id", &torrent_id.to_string()),
            ("zip_link", "true"),
        ],
    )
    .map_err(|e| EngineError::InvalidInput(e.to_string()))?;
    let dl_http = client
        .get(dl_url)
        .send()
        .await
        .map_err(|e| EngineError::Io(e.to_string()))?;
    let dl_resp = parse_json_response(dl_http).await?;

    if let Some(dl_url_str) = dl_resp.get("data").and_then(|v| v.as_str()) {
        return Ok(vec![DebridResolvedLink {
            filename: format!("torbox_{torrent_id}.zip"),
            download_url: dl_url_str.to_owned(),
            filesize_bytes: None,
        }]);
    }

    Err(EngineError::Conflict(
        "TorBox torrent queued on cloud; retry once cached".to_owned(),
    ))
}
