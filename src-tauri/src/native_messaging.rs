use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use engine::{
    DefaultDownloadBehavior, EnqueueDownloadInput, MediaAudioFormat, MediaDownloadInput,
    infer_filename_from_url, is_video_page_url, normalize_video_filename_hint, validate_http_url,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tracing::{info, warn};
use uuid::Uuid;

use crate::ipc::AppState;
use crate::mini_window::{open_mini_window_for_download, open_mini_window_for_url_with_hint};

pub const NATIVE_HOST_NAME: &str = "com.dropdock.host";
/// Unpacked Chromium extension ID derived from `extension/manifests/chromium.json`'s `"key"`.
pub const CHROMIUM_EXTENSION_ID: &str = "ffdpjpdblnadfdbgdmmmlhkkjmoldegn";
/// Optional published Chrome Web Store ID (32 lowercase letters a..p). Keep `None` until published.
pub const CHROME_WEBSTORE_EXTENSION_ID: Option<&str> = None;
/// Optional published Microsoft Edge Add-ons ID (32 lowercase letters a..p). Keep `None` until published.
pub const EDGE_ADDONS_EXTENSION_ID: Option<&str> = None;
/// Optional published Firefox Add-ons (AMO) listing URL. Keep `None` until signed/listed on AMO.
pub const FIREFOX_AMO_PAGE: Option<&str> = None;
pub const FIREFOX_EXTENSION_ID: &str = "dropdock@dropdock.app";
const CHROME_WEBSTORE_UPDATE_URL: &str = "https://clients2.google.com/service/update2/crx";
const EDGE_ADDONS_UPDATE_URL: &str = "https://edge.microsoft.com/extensionwebstorebase/v1/crx";
const MAX_NATIVE_MESSAGE_BYTES: usize = 1024 * 1024;
const NM_TOKEN_FILENAME: &str = "nm-token.key";
const NM_DIR_NAME: &str = "NativeMessaging";
const EXTENSIONS_DIR_NAME: &str = "Extensions";
const SEEN_FILENAME: &str = "extension-seen.json";

/// Validates a Chromium extension ID (32 characters in `'a'..='p'`).
pub fn is_valid_chromium_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

fn chrome_webstore_id() -> Option<&'static str> {
    CHROME_WEBSTORE_EXTENSION_ID.filter(|id| is_valid_chromium_id(id))
}

fn edge_addons_id() -> Option<&'static str> {
    EDGE_ADDONS_EXTENSION_ID.filter(|id| is_valid_chromium_id(id))
}

fn chromium_ids() -> Vec<&'static str> {
    let mut ids = vec![CHROMIUM_EXTENSION_ID];
    if let Some(id) = chrome_webstore_id()
        && !ids.contains(&id)
    {
        ids.push(id);
    }
    if let Some(id) = edge_addons_id()
        && !ids.contains(&id)
    {
        ids.push(id);
    }
    ids
}

fn chromium_allowed_origins() -> Vec<String> {
    chromium_ids()
        .into_iter()
        .map(|id| format!("chrome-extension://{id}/"))
        .collect()
}

fn browser_store_url(id: BrowserId) -> Option<String> {
    match id {
        BrowserId::Firefox => FIREFOX_AMO_PAGE.map(str::to_owned),
        BrowserId::Edge => edge_addons_id()
            .map(|store_id| {
                format!("https://microsoftedge.microsoft.com/addons/detail/dropdock/{store_id}")
            })
            .or_else(|| {
                chrome_webstore_id().map(|store_id| {
                    format!(
                        "https://chromewebstore.google.com/detail/dropdock-download-manager/{store_id}"
                    )
                })
            }),
        BrowserId::Chrome
        | BrowserId::Brave
        | BrowserId::Chromium
        | BrowserId::Vivaldi
        | BrowserId::Opera => chrome_webstore_id().map(|store_id| {
            format!(
                "https://chromewebstore.google.com/detail/dropdock-download-manager/{store_id}"
            )
        }),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NativeRequest {
    #[serde(rename_all = "camelCase")]
    Ping {
        #[serde(default)]
        browser: Option<String>,
        #[serde(default)]
        extension_version: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    EnqueueBrowserDownload {
        url: String,
        filename: Option<String>,
        referer: Option<String>,
        cookies: Option<String>,
        user_agent: Option<String>,
        mime_type: Option<String>,
        file_size: Option<u64>,
        #[serde(default)]
        force: bool,
        #[serde(default = "default_browser_source")]
        source: String,
    },
}

fn default_browser_source() -> String {
    "browser".to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum NativeResponse {
    Pong {
        ok: bool,
        action: String,
        version: String,
        #[serde(rename = "interceptBrowserDownloads")]
        intercept_browser_downloads: bool,
        #[serde(rename = "minimumInterceptSizeKb")]
        minimum_intercept_size_kb: u64,
    },
    Enqueue {
        ok: bool,
        action: String,
        accepted: bool,
        #[serde(rename = "downloadId", skip_serializing_if = "Option::is_none")]
        download_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PipeEnvelope {
    token: String,
    request: NativeRequest,
}

/// Summary of native messaging manifest + Windows `HKCU` browser extension registration status.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NativeMessagingStatus {
    pub host_name: String,
    pub chromium_extension_id: String,
    pub firefox_extension_id: String,
    pub chromium_manifest_path: String,
    pub firefox_manifest_path: String,
    pub chrome_registered: bool,
    pub edge_registered: bool,
    pub brave_registered: bool,
    pub firefox_registered: bool,
    pub extension_bundle_dir: String,
    pub chromium_extension_dir: String,
    pub firefox_extension_path: String,
    pub extension_files_ready: bool,
    pub external_extension_registered: bool,
}

/// Supported desktop browser targets for automatic DropDock extension installation & discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum BrowserId {
    Chrome,
    Firefox,
    Edge,
    Brave,
    Chromium,
    Vivaldi,
    Opera,
}

/// Auto-discovered browser installation & extension readiness details on Windows.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DetectedBrowserInfo {
    pub id: BrowserId,
    pub name: String,
    pub installed: bool,
    pub executable_path: Option<String>,
    pub profile_dir: Option<String>,
    pub native_host_registered: bool,
    pub external_key_registered: bool,
    pub extension_installed_in_browser: bool,
    pub extension_connected: bool,
    pub connected_version: Option<String>,
    pub store_published: bool,
    pub store_url: Option<String>,
    pub extension_source_path: String,
    pub management_url: String,
}

/// Result returned when automatically locating a browser and adding/registering the DropDock extension.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InstallBrowserExtensionResult {
    pub browser: DetectedBrowserInfo,
    pub native_host_registered: bool,
    pub external_key_registered: bool,
    pub launched_browser: bool,
    pub opened_target: String,
    pub copied_path_to_clipboard: bool,
    pub firefox_xpi_staged: bool,
    pub status_message: String,
}

#[derive(Debug, thiserror::Error)]
pub enum NativeHostError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid native message size {0} bytes (must be 1..={MAX_NATIVE_MESSAGE_BYTES})")]
    InvalidMessageLength(usize),
}

/// Detects whether CLI arguments represent a Chromium/Edge/Firefox or explicit `--native-messaging` host call.
pub fn is_native_messaging_invocation(args: &[String]) -> bool {
    args.iter().any(|arg| {
        let trimmed = arg.trim();
        trimmed == "--native-messaging"
            || trimmed.starts_with("chrome-extension://")
            || trimmed.starts_with("extension://")
            || trimmed == FIREFOX_EXTENSION_ID
    })
}

/// Reads one 4-byte little-endian length-prefixed JSON request cleanly (`Ok(None)` on EOF at boundary).
pub fn read_framed_message<R: Read>(
    reader: &mut R,
) -> Result<Option<NativeRequest>, NativeHostError> {
    let mut len_buf = [0_u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(NativeHostError::Io(err)),
    }
    let msg_len = u32::from_le_bytes(len_buf) as usize;
    if msg_len == 0 || msg_len > MAX_NATIVE_MESSAGE_BYTES {
        return Err(NativeHostError::InvalidMessageLength(msg_len));
    }
    let mut payload = vec![0_u8; msg_len];
    reader.read_exact(&mut payload)?;
    let parsed: NativeRequest = serde_json::from_slice(&payload)?;
    Ok(Some(parsed))
}

/// Writes one 4-byte little-endian length-prefixed JSON payload and flushes.
pub fn write_framed_message<W: Write, T: Serialize>(
    writer: &mut W,
    payload: &T,
) -> Result<(), NativeHostError> {
    let encoded = serde_json::to_vec(payload)?;
    if encoded.is_empty() || encoded.len() > MAX_NATIVE_MESSAGE_BYTES {
        return Err(NativeHostError::InvalidMessageLength(encoded.len()));
    }
    let len_u32 = u32::try_from(encoded.len())
        .map_err(|_| NativeHostError::InvalidMessageLength(encoded.len()))?;
    writer.write_all(&len_u32.to_le_bytes())?;
    writer.write_all(&encoded)?;
    writer.flush()?;
    Ok(())
}

fn sanitized_username() -> String {
    let raw = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "local".to_owned());
    let clean: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
        .collect();
    if clean.is_empty() {
        "local".to_owned()
    } else {
        clean.to_lowercase()
    }
}

/// Returns the per-user Windows Named Pipe endpoint shared with `--native-messaging`.
pub fn native_pipe_name() -> String {
    format!(r"\\.\pipe\dropdock-nm-{}", sanitized_username())
}

fn ensure_pipe_token(data_root: &Path) -> Result<String, NativeHostError> {
    fs::create_dir_all(data_root)?;
    let token_path = data_root.join(NM_TOKEN_FILENAME);
    if let Ok(existing) = fs::read_to_string(&token_path) {
        let trimmed = existing.trim();
        if trimmed.len() >= 32 {
            return Ok(trimmed.to_owned());
        }
    }
    let generated = format!(
        "{:x}{:x}",
        Uuid::new_v4().as_u128(),
        Uuid::new_v4().as_u128()
    );
    fs::write(&token_path, &generated)?;
    Ok(generated)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() != b_bytes.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (x, y) in a_bytes.iter().zip(b_bytes.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn chromium_manifest_value(exe_path: &Path) -> serde_json::Value {
    serde_json::json!({
        "name": NATIVE_HOST_NAME,
        "description": "DropDock Download Manager Native Messaging Host",
        "path": exe_path.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": chromium_allowed_origins(),
    })
}

fn firefox_manifest_value(exe_path: &Path) -> serde_json::Value {
    serde_json::json!({
        "name": NATIVE_HOST_NAME,
        "description": "DropDock Download Manager Native Messaging Host",
        "path": exe_path.to_string_lossy(),
        "type": "stdio",
        "allowed_extensions": [FIREFOX_EXTENSION_ID]
    })
}

#[cfg(windows)]
fn write_hkcu_string_value(
    subkey_path: &str,
    value_name: &str,
    value: &str,
) -> Result<(), std::io::Error> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(subkey_path)?;
    key.set_value(value_name, &value)?;
    Ok(())
}

#[cfg(windows)]
fn read_hkcu_string_matches(subkey_path: &str, value_name: &str, expected: &str) -> bool {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey_with_flags(subkey_path, KEY_READ) else {
        return false;
    };
    let Ok(val) = key.get_value::<String, _>(value_name) else {
        return false;
    };
    val == expected
}

#[cfg(windows)]
fn write_hkcu_default_value(subkey_path: &str, value: &Path) -> Result<(), std::io::Error> {
    write_hkcu_string_value(subkey_path, "", &value.to_string_lossy())
}

#[cfg(windows)]
fn read_hkcu_default_matches(subkey_path: &str, expected_path: &Path) -> bool {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey_with_flags(subkey_path, KEY_READ) else {
        return false;
    };
    let Ok(val) = key.get_value::<String, _>("") else {
        return false;
    };
    Path::new(&val) == expected_path
}

#[cfg(windows)]
fn delete_hkcu_subkey(subkey_path: &str) {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(subkey_path);
}

#[cfg(windows)]
fn delete_hkcu_value(subkey_path: &str, value_name: &str) {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(subkey_path, KEY_WRITE) {
        let _ = key.delete_value(value_name);
    }
}

#[cfg(not(windows))]
fn write_hkcu_string_value(
    _subkey_path: &str,
    _value_name: &str,
    _value: &str,
) -> Result<(), std::io::Error> {
    Ok(())
}

#[cfg(not(windows))]
fn read_hkcu_string_matches(_subkey_path: &str, _value_name: &str, _expected: &str) -> bool {
    false
}

#[cfg(not(windows))]
fn write_hkcu_default_value(_subkey_path: &str, _value: &Path) -> Result<(), std::io::Error> {
    Ok(())
}

#[cfg(not(windows))]
fn read_hkcu_default_matches(_subkey_path: &str, _expected_path: &Path) -> bool {
    false
}

#[cfg(not(windows))]
fn delete_hkcu_subkey(_subkey_path: &str) {}

#[cfg(not(windows))]
fn delete_hkcu_value(_subkey_path: &str, _value_name: &str) {}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if file_type.is_file() {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn resolve_extension_source_dir(resource_dir: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(res) = resource_dir {
        candidates.push(res.join("extensions"));
        candidates.push(res.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        candidates.push(exe_dir.join("extensions"));
    }
    let workspace_dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../extension/dist");
    candidates.push(workspace_dist);

    candidates.into_iter().find(|dir| {
        dir.join("chromium").join("manifest.json").exists()
            && dir.join("firefox").join("manifest.json").exists()
    })
}

/// Copies bundled Chromium/Firefox extension files to `%LOCALAPPDATA%\DropDock\Extensions` when available.
pub fn sync_extension_bundle(data_root: &Path, resource_dir: Option<&Path>) -> PathBuf {
    let dest_root = data_root.join(EXTENSIONS_DIR_NAME);
    if let Some(source_root) = resolve_extension_source_dir(resource_dir) {
        for target in ["chromium", "firefox"] {
            let src_dir = source_root.join(target);
            let dst_dir = dest_root.join(target);
            if src_dir.exists()
                && let Err(err) = copy_dir_recursive(&src_dir, &dst_dir)
            {
                warn!(error = %err, target = target, "Failed to sync bundled extension assets");
            }
        }
    }
    dest_root
}

fn extension_paths(data_root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let bundle_dir = data_root.join(EXTENSIONS_DIR_NAME);
    let chromium_dir = bundle_dir.join("chromium");
    let firefox_dir = bundle_dir.join("firefox");
    let firefox_xpi = firefox_dir.join(format!("{FIREFOX_EXTENSION_ID}.xpi"));
    let firefox_target = if firefox_xpi.exists() {
        firefox_xpi
    } else {
        firefox_dir
    };
    (bundle_dir, chromium_dir, firefox_target)
}

/// Writes Chrome/Edge/Brave/Opera/Vivaldi/Firefox native messaging manifests, stages bundled extensions, and registers `HKCU` auto-discovery keys.
pub fn register_native_messaging_hosts_with_resources(
    data_root: &Path,
    resource_dir: Option<&Path>,
) -> Result<NativeMessagingStatus, std::io::Error> {
    let exe_path = std::env::current_exe()?;
    let nm_dir = data_root.join(NM_DIR_NAME);
    fs::create_dir_all(&nm_dir)?;

    let chromium_manifest_path = nm_dir.join(format!("{NATIVE_HOST_NAME}.chromium.json"));
    let firefox_manifest_path = nm_dir.join(format!("{NATIVE_HOST_NAME}.firefox.json"));

    let chromium_bytes = serde_json::to_vec_pretty(&chromium_manifest_value(&exe_path))
        .map_err(std::io::Error::other)?;
    let firefox_bytes = serde_json::to_vec_pretty(&firefox_manifest_value(&exe_path))
        .map_err(std::io::Error::other)?;
    fs::write(&chromium_manifest_path, chromium_bytes)?;
    fs::write(&firefox_manifest_path, firefox_bytes)?;

    let _ = sync_extension_bundle(data_root, resource_dir);
    let (_, _, firefox_target) = extension_paths(data_root);

    let chromium_nm_keys = [
        format!(r"Software\Google\Chrome\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
        format!(r"Software\Microsoft\Edge\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
        format!(r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
        format!(r"Software\Chromium\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
        format!(r"Software\Vivaldi\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
        format!(r"Software\Opera Software\Opera Stable\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
    ];
    for key in &chromium_nm_keys {
        write_hkcu_default_value(key, &chromium_manifest_path)?;
    }

    let firefox_nm_key = format!(r"Software\Mozilla\NativeMessagingHosts\{NATIVE_HOST_NAME}");
    write_hkcu_default_value(&firefox_nm_key, &firefox_manifest_path)?;

    // External Extension auto-detection keys: register ONLY when a genuine Web Store / Edge Add-ons / AMO ID exists.
    // Clean up any stale unpublished unpacked IDs so browsers do not wastefully query Web Store for unuploaded items.
    let chrome_ext_prefixes = [
        r"Software\Google\Chrome\Extensions",
        r"Software\BraveSoftware\Brave-Browser\Extensions",
        r"Software\Chromium\Extensions",
        r"Software\Vivaldi\Extensions",
        r"Software\Opera Software\Opera Stable\Extensions",
    ];
    if let Some(store_id) = chrome_webstore_id() {
        for prefix in &chrome_ext_prefixes {
            write_hkcu_string_value(
                &format!(r"{prefix}\{store_id}"),
                "update_url",
                CHROME_WEBSTORE_UPDATE_URL,
            )?;
        }
    } else {
        for prefix in &chrome_ext_prefixes {
            delete_hkcu_subkey(&format!(r"{prefix}\{CHROMIUM_EXTENSION_ID}"));
        }
    }

    if let Some(edge_id) = edge_addons_id() {
        write_hkcu_string_value(
            &format!(r"Software\Microsoft\Edge\Extensions\{edge_id}"),
            "update_url",
            EDGE_ADDONS_UPDATE_URL,
        )?;
    } else if let Some(store_id) = chrome_webstore_id() {
        write_hkcu_string_value(
            &format!(r"Software\Microsoft\Edge\Extensions\{store_id}"),
            "update_url",
            CHROME_WEBSTORE_UPDATE_URL,
        )?;
    } else {
        delete_hkcu_subkey(&format!(
            r"Software\Microsoft\Edge\Extensions\{CHROMIUM_EXTENSION_ID}"
        ));
    }

    if FIREFOX_AMO_PAGE.is_some() {
        let firefox_ext_key = r"Software\Mozilla\Firefox\Extensions";
        write_hkcu_string_value(
            firefox_ext_key,
            FIREFOX_EXTENSION_ID,
            &firefox_target.to_string_lossy(),
        )?;
    } else {
        delete_hkcu_value(r"Software\Mozilla\Firefox\Extensions", FIREFOX_EXTENSION_ID);
    }

    Ok(inspect_native_messaging_status(data_root))
}

/// Inspects current native messaging manifest, bundled extension assets, & registry registration status.
pub fn inspect_native_messaging_status(data_root: &Path) -> NativeMessagingStatus {
    let nm_dir = data_root.join(NM_DIR_NAME);
    let chromium_manifest_path = nm_dir.join(format!("{NATIVE_HOST_NAME}.chromium.json"));
    let firefox_manifest_path = nm_dir.join(format!("{NATIVE_HOST_NAME}.firefox.json"));

    let chrome_key = format!(r"Software\Google\Chrome\NativeMessagingHosts\{NATIVE_HOST_NAME}");
    let edge_key = format!(r"Software\Microsoft\Edge\NativeMessagingHosts\{NATIVE_HOST_NAME}");
    let brave_key =
        format!(r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\{NATIVE_HOST_NAME}");
    let firefox_key = format!(r"Software\Mozilla\NativeMessagingHosts\{NATIVE_HOST_NAME}");

    let (bundle_dir, chromium_dir, firefox_target) = extension_paths(data_root);
    let extension_files_ready =
        chromium_dir.join("manifest.json").exists() && firefox_target.exists();

    let chrome_store_ok = chrome_webstore_id().is_some_and(|id| {
        read_hkcu_string_matches(
            &format!(r"Software\Google\Chrome\Extensions\{id}"),
            "update_url",
            CHROME_WEBSTORE_UPDATE_URL,
        )
    });
    let edge_store_ok = edge_addons_id()
        .map(|id| {
            read_hkcu_string_matches(
                &format!(r"Software\Microsoft\Edge\Extensions\{id}"),
                "update_url",
                EDGE_ADDONS_UPDATE_URL,
            )
        })
        .unwrap_or_else(|| {
            chrome_webstore_id().is_some_and(|id| {
                read_hkcu_string_matches(
                    &format!(r"Software\Microsoft\Edge\Extensions\{id}"),
                    "update_url",
                    CHROME_WEBSTORE_UPDATE_URL,
                )
            })
        });
    let external_extension_registered = chrome_store_ok && edge_store_ok;

    NativeMessagingStatus {
        host_name: NATIVE_HOST_NAME.to_owned(),
        chromium_extension_id: CHROMIUM_EXTENSION_ID.to_owned(),
        firefox_extension_id: FIREFOX_EXTENSION_ID.to_owned(),
        chromium_manifest_path: chromium_manifest_path.to_string_lossy().into_owned(),
        firefox_manifest_path: firefox_manifest_path.to_string_lossy().into_owned(),
        chrome_registered: chromium_manifest_path.exists()
            && read_hkcu_default_matches(&chrome_key, &chromium_manifest_path),
        edge_registered: chromium_manifest_path.exists()
            && read_hkcu_default_matches(&edge_key, &chromium_manifest_path),
        brave_registered: chromium_manifest_path.exists()
            && read_hkcu_default_matches(&brave_key, &chromium_manifest_path),
        firefox_registered: firefox_manifest_path.exists()
            && read_hkcu_default_matches(&firefox_key, &firefox_manifest_path),
        extension_bundle_dir: bundle_dir.to_string_lossy().into_owned(),
        chromium_extension_dir: chromium_dir.to_string_lossy().into_owned(),
        firefox_extension_path: firefox_target.to_string_lossy().into_owned(),
        extension_files_ready,
        external_extension_registered,
    }
}

#[cfg(windows)]
fn copy_text_to_clipboard(text: &str) -> bool {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT_ID: u32 = 13;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len().saturating_mul(std::mem::size_of::<u16>());

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(hmem): Result<HGLOBAL, _> = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr.cast::<u16>(), wide.len());
        let _ = GlobalUnlock(hmem);
        let ok = SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(hmem.0))).is_ok();
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(not(windows))]
fn copy_text_to_clipboard(_text: &str) -> bool {
    false
}

#[cfg(windows)]
fn find_app_path_in_registry(exe_name: &str) -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};

    let subkeys = [
        format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"),
        format!(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"),
    ];
    for root_hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let hive = RegKey::predef(root_hive);
        for sub in &subkeys {
            if let Ok(key) = hive.open_subkey_with_flags(sub, KEY_READ)
                && let Ok(val) = key.get_value::<String, _>("")
            {
                let trimmed = val.trim().trim_matches('"');
                if !trimmed.is_empty() {
                    let candidate = PathBuf::from(trimmed);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn find_app_path_in_registry(_exe_name: &str) -> Option<PathBuf> {
    None
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn browser_spec(
    id: BrowserId,
) -> (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
) {
    match id {
        BrowserId::Chrome => (
            "Google Chrome",
            &["chrome.exe"],
            &[r"Google\Chrome\Application\chrome.exe"],
            "chrome://extensions",
        ),
        BrowserId::Firefox => (
            "Mozilla Firefox",
            &["firefox.exe"],
            &[
                r"Mozilla Firefox\firefox.exe",
                r"Firefox Developer Edition\firefox.exe",
                r"Firefox Nightly\firefox.exe",
            ],
            "about:debugging#/runtime/this-firefox",
        ),
        BrowserId::Edge => (
            "Microsoft Edge",
            &["msedge.exe"],
            &[r"Microsoft\Edge\Application\msedge.exe"],
            "edge://extensions",
        ),
        BrowserId::Brave => (
            "Brave Browser",
            &["brave.exe"],
            &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
            "brave://extensions",
        ),
        BrowserId::Chromium => (
            "Chromium",
            &["chrome.exe"],
            &[r"Chromium\Application\chrome.exe"],
            "chrome://extensions",
        ),
        BrowserId::Vivaldi => (
            "Vivaldi",
            &["vivaldi.exe"],
            &[r"Vivaldi\Application\vivaldi.exe"],
            "vivaldi://extensions",
        ),
        BrowserId::Opera => (
            "Opera",
            &["opera.exe", "launcher.exe"],
            &[
                r"Opera\opera.exe",
                r"Programs\Opera\opera.exe",
                r"Programs\Opera GX\opera.exe",
            ],
            "opera://extensions",
        ),
    }
}

fn locate_browser_executable(id: BrowserId) -> Option<PathBuf> {
    let (_name, exe_names, rel_paths, _) = browser_spec(id);

    // Check explicit filesystem roots first (especially accurate to distinguish Chrome vs Chromium)
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(env_dir)
        .collect();
    for root in &roots {
        for rel in rel_paths {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    if id != BrowserId::Chromium {
        for exe in exe_names {
            if let Some(found) = find_app_path_in_registry(exe) {
                return Some(found);
            }
        }
    }

    None
}

fn locate_browser_profile_dir(id: BrowserId) -> Option<PathBuf> {
    let candidate = match id {
        BrowserId::Chrome => env_dir("LOCALAPPDATA").map(|d| d.join(r"Google\Chrome\User Data")),
        BrowserId::Firefox => env_dir("APPDATA").map(|d| d.join(r"Mozilla\Firefox\Profiles")),
        BrowserId::Edge => env_dir("LOCALAPPDATA").map(|d| d.join(r"Microsoft\Edge\User Data")),
        BrowserId::Brave => {
            env_dir("LOCALAPPDATA").map(|d| d.join(r"BraveSoftware\Brave-Browser\User Data"))
        }
        BrowserId::Chromium => env_dir("LOCALAPPDATA").map(|d| d.join(r"Chromium\User Data")),
        BrowserId::Vivaldi => env_dir("LOCALAPPDATA").map(|d| d.join(r"Vivaldi\User Data")),
        BrowserId::Opera => env_dir("APPDATA").map(|d| d.join(r"Opera Software\Opera Stable")),
    };
    candidate.filter(|p| p.exists())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct SeenExtensionEntry {
    browser: String,
    version: Option<String>,
    last_seen_unix_ms: i64,
}

fn normalize_seen_browser_name(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.contains("edge") || lower == "msedge" {
        "Microsoft Edge".to_owned()
    } else if lower.contains("brave") {
        "Brave Browser".to_owned()
    } else if lower.contains("vivaldi") {
        "Vivaldi".to_owned()
    } else if lower.contains("opera") {
        "Opera".to_owned()
    } else if lower.contains("firefox") || lower.contains("gecko") {
        "Mozilla Firefox".to_owned()
    } else if lower.contains("chromium") {
        "Chromium".to_owned()
    } else if lower.contains("chrome") {
        "Google Chrome".to_owned()
    } else {
        raw.trim().to_owned()
    }
}

fn seen_file_path(data_root: &Path) -> PathBuf {
    data_root.join(NM_DIR_NAME).join(SEEN_FILENAME)
}

fn load_extension_seen(data_root: &Path) -> Vec<SeenExtensionEntry> {
    let path = seen_file_path(data_root);
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<SeenExtensionEntry>>(&raw).unwrap_or_default()
}

fn record_extension_seen(data_root: &Path, browser: Option<&str>, version: Option<&str>) {
    let Some(raw_browser) = browser.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    let canonical = normalize_seen_browser_name(raw_browser);
    let clean_ver = version
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let mut list = load_extension_seen(data_root);
    if let Some(existing) = list.iter_mut().find(|item| item.browser == canonical) {
        if clean_ver.is_some() {
            existing.version = clean_ver;
        }
        existing.last_seen_unix_ms = now_ms;
    } else {
        list.push(SeenExtensionEntry {
            browser: canonical,
            version: clean_ver,
            last_seen_unix_ms: now_ms,
        });
    }

    let path = seen_file_path(data_root);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(encoded) = serde_json::to_vec_pretty(&list) {
        let _ = fs::write(path, encoded);
    }
}

fn seen_entry_for_browser(
    seen_list: &[SeenExtensionEntry],
    browser_name: &str,
) -> Option<(bool, Option<String>)> {
    let target = normalize_seen_browser_name(browser_name);
    seen_list
        .iter()
        .find(|entry| entry.browser == target)
        .map(|entry| (true, entry.version.clone()))
}

fn check_chromium_extension_installed(profile_root: &Path) -> bool {
    let Ok(entries) = fs::read_dir(profile_root) else {
        return false;
    };
    let ids = chromium_ids();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if ids
            .iter()
            .any(|id| path.join("Extensions").join(id).exists())
        {
            return true;
        }
        let prefs = path.join("Preferences");
        if prefs.is_file()
            && let Ok(raw) = fs::read_to_string(&prefs)
            && (ids.iter().any(|id| raw.contains(id)) || raw.contains("DropDock Download Manager"))
        {
            return true;
        }
    }
    false
}

fn check_firefox_extension_installed(profiles_root: &Path) -> bool {
    let Ok(entries) = fs::read_dir(profiles_root) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if path
            .join("extensions")
            .join(format!("{FIREFOX_EXTENSION_ID}.xpi"))
            .exists()
        {
            return true;
        }
        let ext_json = path.join("extensions.json");
        if ext_json.is_file()
            && let Ok(raw) = fs::read_to_string(&ext_json)
            && raw.contains(FIREFOX_EXTENSION_ID)
        {
            return true;
        }
    }
    false
}

fn browser_registration_flags(id: BrowserId, data_root: &Path) -> (bool, bool) {
    let nm_dir = data_root.join(NM_DIR_NAME);
    let chromium_manifest_path = nm_dir.join(format!("{NATIVE_HOST_NAME}.chromium.json"));
    let firefox_manifest_path = nm_dir.join(format!("{NATIVE_HOST_NAME}.firefox.json"));

    match id {
        BrowserId::Firefox => {
            let (_bundle, _cr, firefox_target) = extension_paths(data_root);
            let nm_ok = firefox_manifest_path.exists()
                && read_hkcu_default_matches(
                    &format!(r"Software\Mozilla\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
                    &firefox_manifest_path,
                );
            let ext_ok = FIREFOX_AMO_PAGE.is_some()
                && read_hkcu_string_matches(
                    r"Software\Mozilla\Firefox\Extensions",
                    FIREFOX_EXTENSION_ID,
                    &firefox_target.to_string_lossy(),
                );
            (nm_ok, ext_ok)
        }
        BrowserId::Edge => {
            let nm_ok = chromium_manifest_path.exists()
                && read_hkcu_default_matches(
                    &format!(r"Software\Microsoft\Edge\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
                    &chromium_manifest_path,
                );
            let ext_ok = edge_addons_id()
                .map(|store_id| {
                    read_hkcu_string_matches(
                        &format!(r"Software\Microsoft\Edge\Extensions\{store_id}"),
                        "update_url",
                        EDGE_ADDONS_UPDATE_URL,
                    )
                })
                .unwrap_or_else(|| {
                    chrome_webstore_id().is_some_and(|store_id| {
                        read_hkcu_string_matches(
                            &format!(r"Software\Microsoft\Edge\Extensions\{store_id}"),
                            "update_url",
                            CHROME_WEBSTORE_UPDATE_URL,
                        )
                    })
                });
            (nm_ok, ext_ok)
        }
        BrowserId::Chrome
        | BrowserId::Brave
        | BrowserId::Chromium
        | BrowserId::Vivaldi
        | BrowserId::Opera => {
            let (nm_prefix, ext_prefix) = match id {
                BrowserId::Chrome => (
                    r"Software\Google\Chrome\NativeMessagingHosts",
                    r"Software\Google\Chrome\Extensions",
                ),
                BrowserId::Brave => (
                    r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
                    r"Software\BraveSoftware\Brave-Browser\Extensions",
                ),
                BrowserId::Chromium => (
                    r"Software\Chromium\NativeMessagingHosts",
                    r"Software\Chromium\Extensions",
                ),
                BrowserId::Vivaldi => (
                    r"Software\Vivaldi\NativeMessagingHosts",
                    r"Software\Vivaldi\Extensions",
                ),
                BrowserId::Opera => (
                    r"Software\Opera Software\Opera Stable\NativeMessagingHosts",
                    r"Software\Opera Software\Opera Stable\Extensions",
                ),
                BrowserId::Firefox | BrowserId::Edge => unreachable!(),
            };
            let nm_ok = chromium_manifest_path.exists()
                && read_hkcu_default_matches(
                    &format!(r"{nm_prefix}\{NATIVE_HOST_NAME}"),
                    &chromium_manifest_path,
                );
            let ext_ok = chrome_webstore_id().is_some_and(|store_id| {
                read_hkcu_string_matches(
                    &format!(r"{ext_prefix}\{store_id}"),
                    "update_url",
                    CHROME_WEBSTORE_UPDATE_URL,
                )
            });
            (nm_ok, ext_ok)
        }
    }
}

/// Scans installed desktop browsers on Windows, locates their paths, and checks extension state.
pub fn detect_installed_browsers(data_root: &Path) -> Vec<DetectedBrowserInfo> {
    let (bundle_dir, chromium_dir, _firefox_target) = extension_paths(data_root);
    let firefox_unpacked_dir = bundle_dir.join("firefox");
    let seen_list = load_extension_seen(data_root);
    let browsers = [
        BrowserId::Chrome,
        BrowserId::Firefox,
        BrowserId::Edge,
        BrowserId::Brave,
        BrowserId::Chromium,
        BrowserId::Vivaldi,
        BrowserId::Opera,
    ];

    browsers
        .into_iter()
        .map(|id| {
            let (name, _exes, _rel, mgmt_url) = browser_spec(id);
            let exe = locate_browser_executable(id);
            let profile = locate_browser_profile_dir(id);
            let (nm_ok, ext_ok) = browser_registration_flags(id, data_root);
            let installed_in_profile = profile.as_ref().is_some_and(|prof| match id {
                BrowserId::Firefox => check_firefox_extension_installed(prof),
                _ => check_chromium_extension_installed(prof),
            });
            let (extension_connected, connected_version) =
                seen_entry_for_browser(&seen_list, name).unwrap_or((false, None));
            let store_url = browser_store_url(id);
            let store_published = store_url.is_some();
            let ext_src = match id {
                BrowserId::Firefox => firefox_unpacked_dir.to_string_lossy().into_owned(),
                _ => chromium_dir.to_string_lossy().into_owned(),
            };
            DetectedBrowserInfo {
                id,
                name: name.to_owned(),
                installed: exe.is_some(),
                executable_path: exe.map(|p| p.to_string_lossy().into_owned()),
                profile_dir: profile.map(|p| p.to_string_lossy().into_owned()),
                native_host_registered: nm_ok,
                external_key_registered: ext_ok,
                extension_installed_in_browser: installed_in_profile || extension_connected,
                extension_connected,
                connected_version,
                store_published,
                store_url,
                extension_source_path: ext_src,
                management_url: mgmt_url.to_owned(),
            }
        })
        .collect()
}

/// Auto-locates the selected browser on Windows, registers native messaging + optional Web Store
/// keys, copies the unpacked extension path to clipboard, and opens the Web Store listing (if
/// published) or the browser's extensions management page for Developer Mode Load Unpacked.
pub fn install_extension_for_browser(
    data_root: &Path,
    resource_dir: Option<&Path>,
    browser: BrowserId,
) -> Result<InstallBrowserExtensionResult, String> {
    register_native_messaging_hosts_with_resources(data_root, resource_dir)
        .map_err(|err| format!("Failed to register browser native messaging hosts: {err}"))?;

    let detected_list = detect_installed_browsers(data_root);
    let info = detected_list
        .into_iter()
        .find(|b| b.id == browser)
        .ok_or_else(|| "Unsupported browser selected".to_owned())?;

    let Some(ref exe_path) = info.executable_path else {
        return Err(format!("{} could not be found on this computer", info.name));
    };

    let mut firefox_xpi_staged = false;
    if browser == BrowserId::Firefox {
        let (_bundle_dir, _cr_dir, firefox_target) = extension_paths(data_root);
        firefox_xpi_staged = firefox_target.exists();
    }

    let clipboard_source = info.extension_source_path.clone();
    let copied_path_to_clipboard = copy_text_to_clipboard(&clipboard_source);

    // Follow MDM's architecture: if published on Chrome Web Store / Edge Add-ons / AMO, open the
    // store listing directly in that browser; otherwise open the local extensions / debugging page.
    let opened_target = info
        .store_url
        .clone()
        .unwrap_or_else(|| info.management_url.clone());

    let launched_browser = Command::new(exe_path).arg(&opened_target).spawn().is_ok();

    let updated = detect_installed_browsers(data_root)
        .into_iter()
        .find(|b| b.id == browser)
        .unwrap_or(info.clone());

    let status_message = if updated.store_published {
        format!(
            "Registered native host and opened the official store listing ({}) in {}.",
            opened_target, updated.name
        )
    } else if updated.extension_installed_in_browser {
        format!(
            "Native messaging host registered and extension detected in {}.",
            updated.name
        )
    } else {
        format!(
            "Native host registered for {}. Opened {} and copied extension folder path ({}) to clipboard.",
            updated.name, updated.management_url, clipboard_source
        )
    };

    Ok(InstallBrowserExtensionResult {
        native_host_registered: updated.native_host_registered,
        external_key_registered: updated.external_key_registered,
        browser: updated,
        launched_browser,
        opened_target,
        copied_path_to_clipboard,
        firefox_xpi_staged,
        status_message,
    })
}

async fn process_pipe_request(
    app_handle: &AppHandle,
    data_root: &Path,
    request: NativeRequest,
) -> NativeResponse {
    let state = app_handle.state::<AppState>();
    let settings = match state.db.get_settings() {
        Ok(s) => s,
        Err(err) => {
            return NativeResponse::Enqueue {
                ok: false,
                action: "enqueue".to_owned(),
                accepted: false,
                download_id: None,
                reason: Some("settings_unavailable".to_owned()),
                error: Some(err.to_string()),
            };
        }
    };

    match request {
        NativeRequest::Ping {
            browser,
            extension_version,
        } => {
            record_extension_seen(data_root, browser.as_deref(), extension_version.as_deref());
            NativeResponse::Pong {
                ok: true,
                action: "pong".to_owned(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                intercept_browser_downloads: settings.intercept_browser_downloads,
                minimum_intercept_size_kb: settings.minimum_intercept_size_kb,
            }
        }
        NativeRequest::EnqueueBrowserDownload {
            url,
            filename,
            referer,
            cookies,
            user_agent,
            mime_type,
            file_size,
            force,
            source,
        } => {
            let valid_url = match validate_http_url(&url) {
                Ok(u) => u,
                Err(err) => {
                    return NativeResponse::Enqueue {
                        ok: false,
                        action: "enqueue".to_owned(),
                        accepted: false,
                        download_id: None,
                        reason: Some("invalid_url".to_owned()),
                        error: Some(err.to_string()),
                    };
                }
            };

            if !force && !settings.intercept_browser_downloads {
                return NativeResponse::Enqueue {
                    ok: false,
                    action: "enqueue".to_owned(),
                    accepted: false,
                    download_id: None,
                    reason: Some("interception_disabled".to_owned()),
                    error: None,
                };
            }

            if !force
                && let Some(size) = file_size
                && size > 0
                && size < settings.minimum_intercept_size_kb.saturating_mul(1024)
            {
                return NativeResponse::Enqueue {
                    ok: false,
                    action: "enqueue".to_owned(),
                    accepted: false,
                    download_id: None,
                    reason: Some("below_minimum_size".to_owned()),
                    error: None,
                };
            }

            let is_video_page = is_video_page_url(&valid_url, Some(&source));
            let filename = if is_video_page {
                Some(normalize_video_filename_hint(filename.as_deref()))
            } else {
                filename
            };

            if settings.ask_where_to_save
                || settings.default_download_behavior == DefaultDownloadBehavior::AskEachTime
            {
                if let Ok(mut guard) = state.pending_detected_headers.lock() {
                    *guard = Some(crate::ipc::PendingDetectedHeaders {
                        url: valid_url.clone(),
                        resolved_url: None,
                        cookies,
                        referer,
                        user_agent,
                    });
                }
                match open_mini_window_for_url_with_hint(
                    app_handle, valid_url, filename, mime_type, file_size, &source,
                ) {
                    Ok(()) => {
                        return NativeResponse::Enqueue {
                            ok: true,
                            action: "enqueue".to_owned(),
                            accepted: true,
                            download_id: None,
                            reason: Some("prompt_opened".to_owned()),
                            error: None,
                        };
                    }
                    Err(err) => {
                        return NativeResponse::Enqueue {
                            ok: false,
                            action: "enqueue".to_owned(),
                            accepted: false,
                            download_id: None,
                            reason: Some("prompt_failed".to_owned()),
                            error: Some(err),
                        };
                    }
                }
            }

            let lib_root = state
                .db
                .list_libraries()
                .ok()
                .and_then(|libs| {
                    libs.into_iter()
                        .find(|l| l.id == settings.active_library_id)
                        .map(|l| l.root_dir)
                })
                .filter(|dir| !dir.trim().is_empty())
                .unwrap_or_else(|| state.default_downloads_dir.to_string_lossy().into_owned());

            let resolved_name = filename
                .and_then(|f| {
                    Path::new(&f)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| infer_filename_from_url(&valid_url));

            let mut custom_headers = HashMap::new();
            if let Some(cookie_header) = cookies
                && !cookie_header.trim().is_empty()
            {
                custom_headers.insert("Cookie".to_owned(), cookie_header);
            }

            let start_paused =
                settings.default_download_behavior == DefaultDownloadBehavior::AddPaused;

            if is_video_page {
                let media_res = state
                    .manager
                    .start_media_download(MediaDownloadInput {
                        library_id: settings.active_library_id.clone(),
                        url: valid_url,
                        save_dir: lib_root,
                        title_override: Some(resolved_name),
                        format_id: Some("best".to_owned()),
                        selected_indices: None,
                        download_subtitles: false,
                        subtitle_langs: None,
                        embed_subtitles: false,
                        audio_only: false,
                        audio_format: MediaAudioFormat::Original,
                        cookies_from_browser: None,
                        cookies_header: custom_headers.get("Cookie").cloned(),
                        start_paused,
                        sponsorblock_remove: settings
                            .media_sponsorblock_enabled
                            .then(|| "sponsor,selfpromo,interaction".to_owned()),
                        sponsorblock_mark: None,
                        embed_chapters: Some(settings.media_embed_chapters),
                    })
                    .await;
                return match media_res {
                    Ok(item) => {
                        state.publish_snapshot();
                        if !start_paused {
                            let _ = open_mini_window_for_download(app_handle, item.id.clone());
                        }
                        NativeResponse::Enqueue {
                            ok: true,
                            action: "enqueue".to_owned(),
                            accepted: true,
                            download_id: Some(item.id),
                            reason: None,
                            error: None,
                        }
                    }
                    Err(err) => NativeResponse::Enqueue {
                        ok: false,
                        action: "enqueue".to_owned(),
                        accepted: false,
                        download_id: None,
                        reason: Some("enqueue_failed".to_owned()),
                        error: Some(err.to_string()),
                    },
                };
            }

            match state
                .manager
                .start_download_with_headers(
                    EnqueueDownloadInput {
                        library_id: settings.active_library_id.clone(),
                        url: valid_url,
                        filename_override: Some(resolved_name),
                        save_dir: lib_root,
                        category: None,
                        apply_routing: Some(true),
                        referrer: referer.filter(|s| !s.trim().is_empty()),
                        user_agent: user_agent.filter(|s| !s.trim().is_empty()),
                        basic_auth_username: None,
                        basic_auth_password: None,
                        expected_sha256: None,
                        max_connections: None,
                        priority: None,
                        start_paused,
                        schedule_for_next_window: None,
                        scheduled_for: None,
                        mirror_urls: None,
                        proxy_override: None,
                        browser_mode: None,
                        media_quality: None,
                    },
                    custom_headers,
                )
                .await
            {
                Ok(item) => {
                    state.publish_snapshot();
                    if !start_paused {
                        let _ = open_mini_window_for_download(app_handle, item.id.clone());
                    }
                    NativeResponse::Enqueue {
                        ok: true,
                        action: "enqueue".to_owned(),
                        accepted: true,
                        download_id: Some(item.id),
                        reason: None,
                        error: None,
                    }
                }
                Err(err) => NativeResponse::Enqueue {
                    ok: false,
                    action: "enqueue".to_owned(),
                    accepted: false,
                    download_id: None,
                    reason: Some("enqueue_failed".to_owned()),
                    error: Some(err.to_string()),
                },
            }
        }
    }
}

/// Starts the per-user authenticated Windows Named Pipe listener in the background engine runtime.
#[cfg(windows)]
pub fn spawn_native_pipe_server(app_handle: AppHandle, data_root: PathBuf) {
    let state = app_handle.state::<AppState>();
    let token = match ensure_pipe_token(&data_root) {
        Ok(t) => t,
        Err(err) => {
            warn!(error = %err, "Failed to initialize native messaging pipe token");
            return;
        }
    };
    let pipe_name = native_pipe_name();

    state.runtime_handle().spawn(async move {
        use tokio::net::windows::named_pipe::ServerOptions;

        let mut is_first = true;
        loop {
            let server = match ServerOptions::new()
                .first_pipe_instance(is_first)
                .reject_remote_clients(true)
                .create(&pipe_name)
            {
                Ok(srv) => {
                    is_first = false;
                    srv
                }
                Err(err) => {
                    warn!(error = %err, pipe = %pipe_name, "Named pipe bind failed");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            };

            if let Err(err) = server.connect().await {
                warn!(error = %err, "Named pipe accept failed");
                continue;
            }

            let handle = app_handle.clone();
            let pipe_data_root = data_root.clone();
            let expected_token = token.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(server);
                let mut line = String::new();
                if reader.read_line(&mut line).await.is_err() || line.trim().is_empty() {
                    return;
                }
                let mut stream = reader.into_inner();
                let response = match serde_json::from_str::<PipeEnvelope>(&line) {
                    Ok(env) if constant_time_eq(env.token.trim(), &expected_token) => {
                        process_pipe_request(&handle, &pipe_data_root, env.request).await
                    }
                    Ok(_) => NativeResponse::Enqueue {
                        ok: false,
                        action: "enqueue".to_owned(),
                        accepted: false,
                        download_id: None,
                        reason: Some("unauthorized".to_owned()),
                        error: Some("invalid pipe token".to_owned()),
                    },
                    Err(err) => NativeResponse::Enqueue {
                        ok: false,
                        action: "enqueue".to_owned(),
                        accepted: false,
                        download_id: None,
                        reason: Some("invalid_request".to_owned()),
                        error: Some(err.to_string()),
                    },
                };
                if let Ok(mut encoded) = serde_json::to_vec(&response) {
                    encoded.push(b'\n');
                    let _ = stream.write_all(&encoded).await;
                    let _ = stream.flush().await;
                }
            });
        }
    });
    info!("Native messaging Named Pipe server active");
}

#[cfg(not(windows))]
pub fn spawn_native_pipe_server(_app_handle: AppHandle, _data_root: PathBuf) {}

#[cfg(windows)]
fn spawn_minimized_main_app() {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe)
            .arg("--minimized")
            .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
            .spawn();
    }
}

#[cfg(windows)]
async fn forward_to_pipe_with_autolaunch(
    pipe_name: &str,
    token: &str,
    request: NativeRequest,
) -> NativeResponse {
    use tokio::net::windows::named_pipe::ClientOptions;

    let mut launched = false;
    for attempt in 0..25 {
        match ClientOptions::new().open(pipe_name) {
            Ok(client) => {
                let envelope = PipeEnvelope {
                    token: token.to_owned(),
                    request: request.clone(),
                };
                let Ok(mut payload) = serde_json::to_vec(&envelope) else {
                    return NativeResponse::Enqueue {
                        ok: false,
                        action: "enqueue".to_owned(),
                        accepted: false,
                        download_id: None,
                        reason: Some("serialize_error".to_owned()),
                        error: None,
                    };
                };
                payload.push(b'\n');

                let (read_half, mut write_half) = tokio::io::split(client);
                if write_half.write_all(&payload).await.is_err()
                    || write_half.flush().await.is_err()
                {
                    return NativeResponse::Enqueue {
                        ok: false,
                        action: "enqueue".to_owned(),
                        accepted: false,
                        download_id: None,
                        reason: Some("pipe_write_failed".to_owned()),
                        error: None,
                    };
                }
                let mut buf_reader = BufReader::new(read_half);
                let mut reply = String::new();
                if buf_reader.read_line(&mut reply).await.is_ok()
                    && let Ok(parsed) = serde_json::from_str::<NativeResponse>(&reply)
                {
                    return parsed;
                }
                return NativeResponse::Enqueue {
                    ok: false,
                    action: "enqueue".to_owned(),
                    accepted: false,
                    download_id: None,
                    reason: Some("pipe_read_failed".to_owned()),
                    error: None,
                };
            }
            Err(_) if attempt == 0 && !launched => {
                spawn_minimized_main_app();
                launched = true;
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }

    NativeResponse::Enqueue {
        ok: false,
        action: "enqueue".to_owned(),
        accepted: false,
        download_id: None,
        reason: Some("app_unavailable".to_owned()),
        error: Some("DropDock main instance did not respond".to_owned()),
    }
}

/// Runs headless `--native-messaging` host stdio loop without initializing Tauri or WebView2.
pub fn run_native_messaging_stdio(data_root: &Path) -> Result<(), NativeHostError> {
    let token = ensure_pipe_token(data_root)?;
    let pipe_name = native_pipe_name();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;

    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();

    loop {
        match read_framed_message(&mut stdin) {
            Ok(Some(request)) => {
                #[cfg(windows)]
                let response =
                    rt.block_on(forward_to_pipe_with_autolaunch(&pipe_name, &token, request));
                #[cfg(not(windows))]
                let response = {
                    let _ = (&rt, &pipe_name, &token, request);
                    NativeResponse::Enqueue {
                        ok: false,
                        action: "enqueue".to_owned(),
                        accepted: false,
                        download_id: None,
                        reason: Some("unsupported_os".to_owned()),
                        error: None,
                    }
                };
                write_framed_message(&mut stdout, &response)?;
            }
            Ok(None) => break,
            Err(err) => {
                let error_reply = NativeResponse::Enqueue {
                    ok: false,
                    action: "enqueue".to_owned(),
                    accepted: false,
                    download_id: None,
                    reason: Some("malformed_message".to_owned()),
                    error: Some(err.to_string()),
                };
                let _ = write_framed_message(&mut stdout, &error_reply);
                break;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn framing_round_trip_and_rejects_oversize_or_zero_length() {
        let req = NativeRequest::EnqueueBrowserDownload {
            url: "https://example.com/archive.zip".to_owned(),
            filename: Some("archive.zip".to_owned()),
            referer: Some("https://example.com/".to_owned()),
            cookies: Some("session=abc123".to_owned()),
            user_agent: Some("DropDockTest/1.0".to_owned()),
            mime_type: Some("application/zip".to_owned()),
            file_size: Some(4_194_304),
            force: false,
            source: "browser".to_owned(),
        };
        let mut wire = Vec::new();
        write_framed_message(&mut wire, &req).expect("frame writes cleanly");
        let mut cursor = Cursor::new(wire);
        let decoded = read_framed_message(&mut cursor)
            .expect("frame reads cleanly")
            .expect("message present");
        assert_eq!(decoded, req);
        assert!(
            read_framed_message(&mut cursor)
                .expect("EOF cleanly returns None")
                .is_none()
        );

        // Zero-length message rejected
        let mut zero = Cursor::new(0_u32.to_le_bytes().to_vec());
        assert!(matches!(
            read_framed_message(&mut zero),
            Err(NativeHostError::InvalidMessageLength(0))
        ));

        // Oversized (> 1 MiB) header rejected without allocating giant buffer
        let oversized = (MAX_NATIVE_MESSAGE_BYTES as u32 + 1).to_le_bytes().to_vec();
        let mut big = Cursor::new(oversized);
        assert!(matches!(
            read_framed_message(&mut big),
            Err(NativeHostError::InvalidMessageLength(_))
        ));
    }

    #[test]
    fn detects_cli_and_browser_native_messaging_invocations() {
        assert!(is_native_messaging_invocation(&[
            "DropDock.exe".to_owned(),
            "--native-messaging".to_owned(),
        ]));
        assert!(is_native_messaging_invocation(&[
            "DropDock.exe".to_owned(),
            format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/"),
        ]));
        assert!(is_native_messaging_invocation(&[
            "DropDock.exe".to_owned(),
            "C:\\manifest.json".to_owned(),
            FIREFOX_EXTENSION_ID.to_owned(),
        ]));
        assert!(!is_native_messaging_invocation(&[
            "DropDock.exe".to_owned(),
            "https://example.com/file.iso".to_owned(),
        ]));
    }

    #[cfg(windows)]
    #[test]
    fn named_pipe_validates_token_and_hkcu_registry_cleanup() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime builds");

        let pipe = format!(r"\\.\pipe\dropdock-nm-test-{}", Uuid::new_v4());
        let expected_token = "a".repeat(64);
        let pipe_srv = pipe.clone();
        let tok_srv = expected_token.clone();

        let srv_handle = rt.spawn(async move {
            let server = ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .create(&pipe_srv)
                .expect("create pipe");
            server.connect().await.expect("accept pipe");
            let mut reader = BufReader::new(server);
            let mut line = String::new();
            reader.read_line(&mut line).await.expect("read envelope");
            let env: PipeEnvelope = serde_json::from_str(&line).expect("parse env");
            let mut stream = reader.into_inner();
            let resp = if constant_time_eq(env.token.trim(), &tok_srv) {
                NativeResponse::Pong {
                    ok: true,
                    action: "pong".to_owned(),
                    version: "1.0.0".to_owned(),
                    intercept_browser_downloads: true,
                    minimum_intercept_size_kb: 1024,
                }
            } else {
                NativeResponse::Enqueue {
                    ok: false,
                    action: "enqueue".to_owned(),
                    accepted: false,
                    download_id: None,
                    reason: Some("unauthorized".to_owned()),
                    error: Some("invalid pipe token".to_owned()),
                }
            };
            let mut out = serde_json::to_vec(&resp).expect("serialize");
            out.push(b'\n');
            stream.write_all(&out).await.expect("write reply");
        });

        let resp = rt.block_on(async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let client = ClientOptions::new().open(&pipe).expect("open pipe");
            let (r, mut w) = tokio::io::split(client);
            let bad_env = PipeEnvelope {
                token: "wrong-token".to_owned(),
                request: NativeRequest::Ping {
                    browser: Some("Google Chrome".to_owned()),
                    extension_version: Some("1.0.0".to_owned()),
                },
            };
            let mut bytes = serde_json::to_vec(&bad_env).expect("ser");
            bytes.push(b'\n');
            w.write_all(&bytes).await.expect("write");
            let mut br = BufReader::new(r);
            let mut reply = String::new();
            br.read_line(&mut reply).await.expect("read");
            serde_json::from_str::<NativeResponse>(&reply).expect("decode")
        });
        rt.block_on(srv_handle).expect("server task clean");
        assert!(matches!(
            resp,
            NativeResponse::Enqueue {
                ok: false,
                accepted: false,
                reason: Some(ref r),
                ..
            } if r == "unauthorized"
        ));

        // Verify HKCU test key write, read match, and cleanup
        let temp_dir = std::env::temp_dir().join(format!("dropdock-nm-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("mkdir temp");
        let manifest_path = temp_dir.join("com.dropdock.host.chromium.json");
        fs::write(&manifest_path, "{}").expect("manifest write");
        let test_subkey = format!(r"Software\DropDockTest\NM_{}", Uuid::new_v4());
        write_hkcu_default_value(&test_subkey, &manifest_path).expect("hkcu write");
        assert!(read_hkcu_default_matches(&test_subkey, &manifest_path));
        write_hkcu_string_value(&test_subkey, "update_url", CHROME_WEBSTORE_UPDATE_URL)
            .expect("hkcu string write");
        assert!(read_hkcu_string_matches(
            &test_subkey,
            "update_url",
            CHROME_WEBSTORE_UPDATE_URL
        ));
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(r"Software\DropDockTest");

        let synced_dir = sync_extension_bundle(&temp_dir, None);
        assert!(synced_dir.join("chromium").join("manifest.json").exists());
        assert!(
            synced_dir
                .join("firefox")
                .join(format!("{FIREFOX_EXTENSION_ID}.xpi"))
                .exists()
        );

        // Verify Chromium ID validation & dual-ID origins + extension-seen persistence
        assert!(is_valid_chromium_id(CHROMIUM_EXTENSION_ID));
        assert!(!is_valid_chromium_id("INVALID_PLACEHOLDER"));
        assert_eq!(
            chromium_allowed_origins(),
            vec![format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/")]
        );
        let legacy_ping: NativeRequest = serde_json::from_str(r#"{"type":"ping"}"#).unwrap();
        assert_eq!(
            legacy_ping,
            NativeRequest::Ping {
                browser: None,
                extension_version: None
            }
        );
        record_extension_seen(&temp_dir, Some("chrome"), Some("1.0.0"));
        let seen = load_extension_seen(&temp_dir);
        assert_eq!(
            seen_entry_for_browser(&seen, "Google Chrome"),
            Some((true, Some("1.0.0".to_owned())))
        );
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
