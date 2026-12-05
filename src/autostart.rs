use std::path::PathBuf;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_NAME: &str = "SteamBooster";
const TASK_NAME: &str = "SteamBoosterBackground";

/// `schtasks` is a console application; suppress its window so autostart sync
/// does not flash a console at logon.
fn schtasks() -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new("schtasks");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn get_exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("SteamBooster.exe"))
}

pub fn is_registry_autostart_enabled() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_READ) {
        let val: Result<String, _> = key.get_value(APP_NAME);
        val.is_ok()
    } else {
        false
    }
}

pub fn set_registry_autostart(enable: bool, start_minimized: bool) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY).map_err(|e| e.to_string())?;

    if enable {
        let exe = get_exe_path();
        let cmd = if start_minimized {
            format!("\"{}\" --minimized", exe.display())
        } else {
            format!("\"{}\"", exe.display())
        };
        key.set_value(APP_NAME, &cmd).map_err(|e| e.to_string())?;
    } else {
        let _ = key.delete_value(APP_NAME);
    }
    Ok(())
}

pub fn is_task_scheduler_enabled() -> bool {
    let output = schtasks()
        .args(["/Query", "/TN", TASK_NAME])
        .output();
    if let Ok(out) = output {
        out.status.success()
    } else {
        false
    }
}

pub fn register_task_scheduler(start_minimized: bool) -> Result<(), String> {
    let exe = get_exe_path();
    let tr_arg = if start_minimized {
        format!("\"{}\" --minimized", exe.display())
    } else {
        format!("\"{}\"", exe.display())
    };

    let output = schtasks()
        .args([
            "/Create",
            "/TN", TASK_NAME,
            "/TR", &tr_arg,
            "/SC", "ONLOGON",
            "/RL", "HIGHEST",
            "/F",
        ])
        .output()
        .map_err(|e| e.to_string())?;

    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).to_string())
    }
}

pub fn unregister_task_scheduler() -> Result<(), String> {
    let output = schtasks()
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .output()
        .map_err(|e| e.to_string())?;

    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).to_string())
    }
}

/// Keeps the Windows autostart registration in sync with the executable that is
/// actually running. This fixes stale registry paths after the exe is moved or
/// renamed, and removes the legacy Task Scheduler entry when the registry entry
/// is active so Windows does not launch two instances at logon.
pub fn sync_autostart_on_startup(start_minimized: bool) {
    let registry_enabled = is_registry_autostart_enabled();

    if registry_enabled {
        match set_registry_autostart(true, start_minimized) {
            Ok(()) => crate::logger::log_info(&format!(
                "Autostart: registry entry synced to {}.",
                get_exe_path().display()
            )),
            Err(e) => crate::logger::log_warn(&format!(
                "Autostart: could not sync the registry entry: {}",
                e
            )),
        }
    }

    // Two autostart mechanisms (registry + Task Scheduler) launch two copies of
    // the app at logon; the Task Scheduler copy starts elevated before the
    // desktop is fully ready. Prefer the registry entry and drop the duplicate.
    if registry_enabled && is_task_scheduler_enabled() {
        match unregister_task_scheduler() {
            Ok(()) => crate::logger::log_info(
                "Autostart: duplicate Task Scheduler entry removed; registry autostart is active.",
            ),
            Err(e) => crate::logger::log_warn(&format!(
                "Autostart: could not remove the duplicate Task Scheduler entry: {}",
                e
            )),
        }
    }
}
