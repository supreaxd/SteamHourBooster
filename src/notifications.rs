/// Windows toast bildirimi gösterir (PowerShell üzerinden, ekstra dependency yok).
/// `title` başlık, `msg` bildirim metni.
#[cfg(target_os = "windows")]
pub fn show_toast(title: &str, msg: &str) {
    use std::process::Command;

    // PowerShell ile Windows bildirimi (balloon tip)
    let ps_script = format!(
        "$wshell = New-Object -ComObject WScript.Shell; $wshell.Popup('{}', 5, '{}', 0x40)",
        msg.replace("'", "''"),
        title.replace("'", "''")
    );

    let _ = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_script])
        .spawn();
}

/// Windows toast bildirimi (non-Windows'ta no-op)
#[cfg(not(target_os = "windows"))]
pub fn show_toast(_title: &str, _msg: &str) {}
