use serde::Serialize;
use specta::Type;

use crate::error::EngineError;
use crate::settings::QueueCompletionAction;

/// State of the post-queue completion countdown (30 seconds before system Sleep/Hibernate/Shutdown).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PowerCountdownState {
    pub action: QueueCompletionAction,
    pub remaining_seconds: u32,
}

/// Checks if a Windows `CapabilityAccessManager\ConsentStore\microphone` entry indicates active mic usage (`LastUsedTimeStop == 0`).
pub fn consent_store_stop_time_is_active(last_used_time_stop: Option<u64>) -> bool {
    last_used_time_stop == Some(0)
}

/// Detects whether any application is currently using the Windows microphone (video call / meeting detection).
pub fn is_microphone_in_use() -> bool {
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let base_path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
        let Ok(base_key) = hkcu.open_subkey(base_path) else {
            return false;
        };

        if check_consent_subkeys(&base_key) {
            return true;
        }
        if let Ok(non_packaged) = base_key.open_subkey("NonPackaged")
            && check_consent_subkeys(&non_packaged)
        {
            return true;
        }
        false
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let p = entry.path();
                let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
                if kind.trim().eq_ignore_ascii_case("Mains")
                    && let Ok(online) = std::fs::read_to_string(p.join("online"))
                {
                    return online.trim() == "0";
                }
            }
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output();
        if let Ok(o) = out {
            let txt = String::from_utf8_lossy(&o.stdout);
            return txt.contains("Battery Power");
        }
        false
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

#[cfg(windows)]
fn check_consent_subkeys(parent: &winreg::RegKey) -> bool {
    for sub_name in parent.enum_keys().flatten() {
        if sub_name.eq_ignore_ascii_case("NonPackaged") {
            continue;
        }
        if let Ok(subkey) = parent.open_subkey(&sub_name)
            && let Ok(stop_val) = subkey.get_value::<u64, _>("LastUsedTimeStop")
            && consent_store_stop_time_is_active(Some(stop_val))
        {
            return true;
        }
    }
    false
}

/// Queries Windows power status to determine if the device is currently running on battery (`ACLineStatus == 0`).
pub fn is_on_battery_power() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is a valid initialized `SYSTEM_POWER_STATUS` out-pointer.
        let res = unsafe { GetSystemPowerStatus(&mut status) };
        if res.is_ok() {
            return status.ACLineStatus == 0;
        }
        false
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let p = entry.path();
                let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
                if kind.trim().eq_ignore_ascii_case("Mains")
                    && let Ok(online) = std::fs::read_to_string(p.join("online"))
                {
                    return online.trim() == "0";
                }
            }
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output();
        if let Ok(o) = out {
            let txt = String::from_utf8_lossy(&o.stdout);
            return txt.contains("Battery Power");
        }
        false
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

/// Checks whether Windows currently flags the active network connection as metered
/// (`DefaultMediaCost` / `UserCost` == 2 for 3G/4G/metered Wi-Fi).
pub fn is_on_metered_connection() -> bool {
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::HKEY_LOCAL_MACHINE;

        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let path = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\NetworkList\DefaultMediaCost";
        if let Ok(key) = hklm.open_subkey(path) {
            for val_name in ["WiFi", "Ethernet", "3G", "4G"] {
                if let Ok(cost) = key.get_value::<u32, _>(val_name)
                    && cost >= 2
                {
                    return true;
                }
            }
        }
        false
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let p = entry.path();
                let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
                if kind.trim().eq_ignore_ascii_case("Mains")
                    && let Ok(online) = std::fs::read_to_string(p.join("online"))
                {
                    return online.trim() == "0";
                }
            }
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output();
        if let Ok(o) = out {
            let txt = String::from_utf8_lossy(&o.stdout);
            return txt.contains("Battery Power");
        }
        false
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

/// Executes a post-queue Windows power action (`Sleep`, `Hibernate`, `ShutDown`). `CloseApp` is handled by app shell.
pub fn execute_system_power_action(action: QueueCompletionAction) -> Result<(), EngineError> {
    match action {
        QueueCompletionAction::DoNothing | QueueCompletionAction::CloseApp => Ok(()),
        #[cfg(windows)]
        QueueCompletionAction::Sleep => {
            use windows::Win32::System::Power::SetSuspendState;
            // SAFETY: Standard Win32 sleep call (bHibernate = false).
            let ok = unsafe { SetSuspendState(false, false, false) };
            if ok {
                Ok(())
            } else {
                Err(EngineError::Io(
                    "Windows Sleep transition failed".to_owned(),
                ))
            }
        }
        #[cfg(windows)]
        QueueCompletionAction::Hibernate => {
            use windows::Win32::System::Power::SetSuspendState;
            // SAFETY: Standard Win32 hibernate call (bHibernate = true).
            let ok = unsafe { SetSuspendState(true, false, false) };
            if ok {
                Ok(())
            } else {
                Err(EngineError::Io(
                    "Windows Hibernate transition failed".to_owned(),
                ))
            }
        }
        #[cfg(windows)]
        QueueCompletionAction::ShutDown => shutdown_windows(),
        #[cfg(target_os = "linux")]
        QueueCompletionAction::Sleep => run_unix_power_cmd("systemctl", &["suspend"]),
        #[cfg(target_os = "linux")]
        QueueCompletionAction::Hibernate => run_unix_power_cmd("systemctl", &["hibernate"]),
        #[cfg(target_os = "linux")]
        QueueCompletionAction::ShutDown => run_unix_power_cmd("systemctl", &["poweroff"]),
        #[cfg(target_os = "macos")]
        QueueCompletionAction::Sleep => run_unix_power_cmd("pmset", &["sleepnow"]),
        #[cfg(target_os = "macos")]
        QueueCompletionAction::Hibernate => run_unix_power_cmd("pmset", &["sleepnow"]),
        #[cfg(target_os = "macos")]
        QueueCompletionAction::ShutDown => run_unix_power_cmd("shutdown", &["-h", "now"]),
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        QueueCompletionAction::Sleep
        | QueueCompletionAction::Hibernate
        | QueueCompletionAction::ShutDown => Ok(()),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn run_unix_power_cmd(program: &str, args: &[&str]) -> Result<(), EngineError> {
    let status = std::process::Command::new(program)
        .args(args)
        .status()
        .map_err(|err| EngineError::Io(format!("failed invoking {program}: {err}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(EngineError::Io(format!(
            "{program} exited with status {status}"
        )))
    }
}

#[cfg(windows)]
fn shutdown_windows() -> Result<(), EngineError> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
        SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Shutdown::{
        EWX_FORCEIFHUNG, EWX_SHUTDOWN, ExitWindowsEx, SHTDN_REASON_MAJOR_APPLICATION,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = HANDLE::default();
    // SAFETY: Valid Win32 privilege acquisition for current process shutdown token.
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .map_err(|err| EngineError::Io(format!("OpenProcessToken failed: {err}")))?;

        let mut luid = LUID::default();
        if let Err(err) = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid) {
            let _ = CloseHandle(token);
            return Err(EngineError::Io(format!(
                "LookupPrivilegeValueW failed: {err}"
            )));
        }

        let tkp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };

        if let Err(err) = AdjustTokenPrivileges(token, false, Some(&tkp), 0, None, None) {
            let _ = CloseHandle(token);
            return Err(EngineError::Io(format!(
                "AdjustTokenPrivileges failed: {err}"
            )));
        }
        let _ = CloseHandle(token);

        ExitWindowsEx(
            EWX_SHUTDOWN | EWX_FORCEIFHUNG,
            SHTDN_REASON_MAJOR_APPLICATION,
        )
        .map_err(|err| EngineError::Io(format!("ExitWindowsEx failed: {err}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_store_stop_time_zero_means_microphone_active() {
        assert!(consent_store_stop_time_is_active(Some(0)));
        assert!(!consent_store_stop_time_is_active(Some(133_456_789)));
        assert!(!consent_store_stop_time_is_active(None));
    }

    #[test]
    fn reading_battery_and_mic_status_never_panics_on_host() {
        let _mic = is_microphone_in_use();
        let _battery = is_on_battery_power();
    }
}
