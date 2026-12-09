use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_updater::UpdaterExt;
use tracing::{info, warn};

/// Availability classification returned by `check_for_updates`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum UpdateAvailability {
    UpToDate,
    Available,
    Unavailable,
    Offline,
}

/// Typed update check summary exposed cleanly to Settings UI.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckStatus {
    pub status: UpdateAvailability,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub notes: Option<String>,
    pub error: Option<String>,
}

/// Maps `tauri_plugin_updater::Error` into `Unavailable` (missing release/feed) vs `Offline` (network unreachable).
pub fn classify_updater_error(err: &tauri_plugin_updater::Error) -> UpdateAvailability {
    match err {
        tauri_plugin_updater::Error::ReleaseNotFound
        | tauri_plugin_updater::Error::TargetNotFound(_)
        | tauri_plugin_updater::Error::TargetsNotFound(_)
        | tauri_plugin_updater::Error::EmptyEndpoints
        | tauri_plugin_updater::Error::InsecureTransportProtocol
        | tauri_plugin_updater::Error::UrlParse(_) => UpdateAvailability::Unavailable,
        tauri_plugin_updater::Error::Reqwest(req_err) => {
            if req_err.status().is_some() {
                UpdateAvailability::Unavailable
            } else {
                UpdateAvailability::Offline
            }
        }
        _ => UpdateAvailability::Offline,
    }
}

/// Synchronizes Windows autostart (`--minimized`) state with persisted `settings.start_at_login`.
pub fn sync_autostart_preference(app: &AppHandle, enabled: bool) {
    let autolaunch = app.autolaunch();
    let current = autolaunch.is_enabled().unwrap_or(false);
    if enabled && !current {
        if let Err(err) = autolaunch.enable() {
            warn!(error = %err, "Failed to enable autostart");
        }
    } else if !enabled
        && current
        && let Err(err) = autolaunch.disable()
    {
        warn!(error = %err, "Failed to disable autostart");
    }
}

/// Checks GitHub Releases / updater endpoint cleanly, distinguishing missing releases from offline errors.
pub async fn check_updates_internal(app: &AppHandle) -> UpdateCheckStatus {
    let current_version = app.package_info().version.to_string();
    let result = match app.updater() {
        Ok(updater) => match updater.check().await {
            Ok(Some(update)) => {
                info!(version = %update.version, "Update available for DropDock");
                UpdateCheckStatus {
                    status: UpdateAvailability::Available,
                    current_version,
                    latest_version: Some(update.version),
                    notes: update.body,
                    error: None,
                }
            }
            Ok(None) => UpdateCheckStatus {
                status: UpdateAvailability::UpToDate,
                current_version,
                latest_version: None,
                notes: None,
                error: None,
            },
            Err(err) => {
                let classification = classify_updater_error(&err);
                warn!(error = %err, status = ?classification, "Update check returned an error");
                UpdateCheckStatus {
                    status: classification,
                    current_version,
                    latest_version: None,
                    notes: None,
                    error: Some(err.to_string()),
                }
            }
        },
        Err(err) => UpdateCheckStatus {
            status: UpdateAvailability::Unavailable,
            current_version,
            latest_version: None,
            notes: None,
            error: Some(err.to_string()),
        },
    };

    if let Some(state) = app.try_state::<crate::ipc::AppState>()
        && let Ok(mut guard) = state.last_update_status.lock()
    {
        *guard = Some(result.clone());
    }
    let _ = app.emit_to("main", "dropdock://update-checked", &result);
    result
}

/// Downloads, verifies Ed25519 signature, and installs an available update.
pub async fn download_and_install_internal(app: &AppHandle) -> Result<bool, String> {
    let updater = app.updater().map_err(|err| err.to_string())?;
    let Some(update) = updater.check().await.map_err(|err| err.to_string())? else {
        return Ok(false);
    };
    update
        .download_and_install(|_chunk, _total| {}, || {})
        .await
        .map_err(|err| err.to_string())?;
    #[cfg(not(windows))]
    app.restart();
    Ok(true)
}

/// Spawns a non-blocking startup check when `automatic_updates` is enabled.
pub fn spawn_background_update_check(app: AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(6)).await;
        let status = check_updates_internal(&handle).await;
        if status.status == UpdateAvailability::Available {
            let _ = handle.emit_to("main", "dropdock://update-available", &status);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_release_not_found_as_unavailable_not_offline() {
        assert_eq!(
            classify_updater_error(&tauri_plugin_updater::Error::ReleaseNotFound),
            UpdateAvailability::Unavailable
        );
        assert_eq!(
            classify_updater_error(&tauri_plugin_updater::Error::EmptyEndpoints),
            UpdateAvailability::Unavailable
        );
        assert_eq!(
            classify_updater_error(&tauri_plugin_updater::Error::TargetNotFound(
                "windows-x86_64".to_owned()
            )),
            UpdateAvailability::Unavailable
        );
    }

    #[test]
    fn update_status_serializes_cleanly_for_all_states() {
        let up_to_date = UpdateCheckStatus {
            status: UpdateAvailability::UpToDate,
            current_version: "1.0.0".to_owned(),
            latest_version: None,
            notes: None,
            error: None,
        };
        let json = serde_json::to_string(&up_to_date).expect("serializes");
        assert!(json.contains("\"upToDate\""));

        let unavailable = UpdateCheckStatus {
            status: UpdateAvailability::Unavailable,
            current_version: "1.0.0".to_owned(),
            latest_version: None,
            notes: None,
            error: Some("Could not fetch a valid release JSON from the remote".to_owned()),
        };
        let json_unavail = serde_json::to_string(&unavailable).expect("serializes");
        assert!(json_unavail.contains("\"unavailable\""));

        let offline = UpdateCheckStatus {
            status: UpdateAvailability::Offline,
            current_version: "1.0.0".to_owned(),
            latest_version: None,
            notes: None,
            error: Some("network unreachable".to_owned()),
        };
        let json_off = serde_json::to_string(&offline).expect("serializes");
        assert!(json_off.contains("\"offline\""));
        assert!(json_off.contains("network unreachable"));
    }
}
