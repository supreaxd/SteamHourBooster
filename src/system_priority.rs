/// Sistem düzeyinde işlem önceliği ve uyku engelleme yönetimi.
/// Sadece Windows'ta etkindir.

use std::sync::atomic::{AtomicBool, Ordering};

/// Gece düşük performans modu aktif mi?
static LOW_PERF_ACTIVE: AtomicBool = AtomicBool::new(false);

/// İşlem önceliğini ayarlar: "Normal", "BelowNormal", "Idle".
/// Gece düşük performans modu açıkken bu ayar yok sayılır; mod kapandığında
/// kaydedilmiş öncelik yeniden uygulanır.
#[cfg(target_os = "windows")]
pub fn set_process_priority(priority: &str) {
    use std::ffi::c_void;

    if is_low_performance_active() {
        return;
    }

    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn SetPriorityClass(process: *mut c_void, priority_class: u32) -> u32;
    }

    const NORMAL_PRIORITY_CLASS: u32 = 0x00000020;
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x00004000;
    const IDLE_PRIORITY_CLASS: u32 = 0x00000040;

    let class = match priority {
        "BelowNormal" => BELOW_NORMAL_PRIORITY_CLASS,
        "Idle" => IDLE_PRIORITY_CLASS,
        _ => NORMAL_PRIORITY_CLASS,
    };

    unsafe {
        let h = GetCurrentProcess();
        if h.is_null() {
            return;
        }
        let _ = SetPriorityClass(h, class);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_process_priority(_priority: &str) {}

/// Gece düşük performans modu şu anda aktif mi?
pub fn is_low_performance_active() -> bool {
    LOW_PERF_ACTIVE.load(Ordering::SeqCst)
}

/// Sistem geneli düşük performans için Windows güç planı yönetimi.
///
/// Mod açılınca "SupBoost Night Mode" adlı özel bir güç planı oluşturulur
/// (CPU üst sınırı %30) ve etkinleştirilir. Mod kapanınca veya uygulama
/// kapanınca önceki plan geri yüklenir. Uygulama zorla sonlandırılırsa bir
/// sonraki açılışta geri yükleme dosyası okunarak eski plan geri getirilir.
#[cfg(target_os = "windows")]
mod power_scheme {
    use std::path::PathBuf;

    const NIGHT_SCHEME_NAME: &str = "SupBoost Night Mode";
    const NIGHT_CPU_MAX: u32 = 30;
    const NIGHT_CPU_MIN: u32 = 5;
    const POWER_SAVER_GUID: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
    const BALANCED_GUID: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    fn run_powercfg(args: &[&str]) -> Option<String> {
        use std::os::windows::process::CommandExt;

        let output = std::process::Command::new("powercfg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        if text.trim().is_empty() {
            text = String::from_utf8_lossy(&output.stderr).into_owned();
        }
        Some(text)
    }

    fn find_guid(text: &str) -> Option<String> {
        let bytes = text.as_bytes();
        if bytes.len() < 36 {
            return None;
        }
        for start in 0..=bytes.len() - 36 {
            let candidate = &bytes[start..start + 36];
            let looks_like_guid = candidate.iter().enumerate().all(|(i, b)| {
                if i == 8 || i == 13 || i == 18 || i == 23 {
                    *b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            });
            if looks_like_guid {
                return std::str::from_utf8(candidate)
                    .ok()
                    .map(|s| s.to_ascii_lowercase());
            }
        }
        None
    }

    fn valid_guid(text: &str) -> bool {
        text.len() == 36
            && find_guid(text)
                .map(|g| g.eq_ignore_ascii_case(text))
                .unwrap_or(false)
    }

    fn active_guid() -> Option<String> {
        run_powercfg(&["/getactivescheme"]).and_then(|s| find_guid(&s))
    }

    fn scheme_by_name(name: &str) -> Option<String> {
        let list = run_powercfg(&["/list"])?;
        list.lines()
            .find(|line| line.to_ascii_lowercase().contains(&name.to_ascii_lowercase()))
            .and_then(find_guid)
    }

    fn ensure_night_scheme() -> Option<String> {
        if let Some(existing) = scheme_by_name(NIGHT_SCHEME_NAME) {
            return Some(existing);
        }

        let current = active_guid()?;
        let duplicated = run_powercfg(&["/duplicatescheme", &current])?;
        let guid = find_guid(&duplicated)?;
        let _ = run_powercfg(&[
            "/changename",
            &guid,
            NIGHT_SCHEME_NAME,
            "Lowest system performance for overnight boosting",
        ]);

        let cpu_max = NIGHT_CPU_MAX.to_string();
        let cpu_min = NIGHT_CPU_MIN.to_string();
        for (command, value) in [
            ("/setacvalueindex", cpu_max.as_str()),
            ("/setdcvalueindex", cpu_max.as_str()),
        ] {
            let _ = run_powercfg(&[command, &guid, "SUB_PROCESSOR", "PROCTHROTTLEMAX", value]);
        }
        for (command, value) in [
            ("/setacvalueindex", cpu_min.as_str()),
            ("/setdcvalueindex", cpu_min.as_str()),
        ] {
            let _ = run_powercfg(&[command, &guid, "SUB_PROCESSOR", "PROCTHROTTLEMIN", value]);
        }
        // Turbo/boost kapalı (destekleyen sistemlerde); hata olursa yok sayılır.
        let _ = run_powercfg(&[
            "/setacvalueindex",
            &guid,
            "SUB_PROCESSOR",
            "PERFBOOSTMODE",
            "0",
        ]);
        let _ = run_powercfg(&[
            "/setdcvalueindex",
            &guid,
            "SUB_PROCESSOR",
            "PERFBOOSTMODE",
            "0",
        ]);

        Some(guid)
    }

    fn restore_file_path() -> Option<PathBuf> {
        let base = if let Some(appdata) = std::env::var_os("APPDATA") {
            PathBuf::from(appdata).join("SteamBooster")
        } else if let Some(home) = std::env::var_os("USERPROFILE") {
            PathBuf::from(home).join(".steambooster")
        } else {
            return None;
        };
        let _ = std::fs::create_dir_all(&base);
        Some(base.join("low_perf_power_restore.txt"))
    }

    fn write_restore(previous: &str, target: &str) -> bool {
        if !valid_guid(previous) || !valid_guid(target) {
            return false;
        }
        let Some(path) = restore_file_path() else {
            return false;
        };
        std::fs::write(path, format!("{}\n{}\n", previous, target)).is_ok()
    }

    fn read_restore() -> Option<(String, String)> {
        let path = restore_file_path()?;
        let content = std::fs::read_to_string(path).ok()?;
        let mut lines = content.lines();
        let previous = lines.next()?.trim().to_ascii_lowercase();
        let target = lines.next()?.trim().to_ascii_lowercase();
        if valid_guid(&previous) && valid_guid(&target) {
            Some((previous, target))
        } else {
            None
        }
    }

    fn clear_restore() {
        if let Some(path) = restore_file_path() {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Önceki planı kaydedip sistem genelinde gece planını etkinleştirir.
    pub fn activate() {
        let current = active_guid();
        let target = ensure_night_scheme().unwrap_or_else(|| POWER_SAVER_GUID.to_string());

        if current
            .as_deref()
            .map(|c| c.eq_ignore_ascii_case(&target))
            .unwrap_or(false)
        {
            return;
        }

        if let Some(ref previous) = current {
            if !write_restore(previous, &target) {
                crate::logger::log_warn(
                    "⚠ Night mode: could not write power-plan restore file; previous plan may not be restored automatically.",
                );
            }
        }

        let mut activated = run_powercfg(&["/setactive", &target]).is_some();
        if !activated && !target.eq_ignore_ascii_case(POWER_SAVER_GUID) {
            // Özel plan oluşturulamadı/etkinleştirilemediyse yerleşik Güç
            // Tasarrufu planına düş. Bu da sistem genelinde etkilidir.
            if let Some(ref previous) = current {
                let _ = write_restore(previous, POWER_SAVER_GUID);
            }
            activated = run_powercfg(&["/setactive", POWER_SAVER_GUID]).is_some();
        }

        if activated {
            crate::logger::log_info(&format!(
                "🌙 System power plan set to night low-performance mode (CPU max {}%).",
                NIGHT_CPU_MAX
            ));
        } else {
            clear_restore();
            crate::logger::log_warn(
                "⚠ Night mode: could not change the Windows power plan; app-level throttling is still active.",
            );
        }
    }

    /// Etkinleştirme sırasında kaydedilen önceki güç planını geri yükler.
    pub fn restore() {
        let Some((previous, target)) = read_restore() else {
            // Kayıt yoksa yalnızca bizim gece planı etkinse makul bir plana dön.
            if let (Some(cur), Some(night)) = (active_guid(), scheme_by_name(NIGHT_SCHEME_NAME)) {
                if cur.eq_ignore_ascii_case(&night) {
                    let _ = run_powercfg(&["/setactive", BALANCED_GUID]);
                    crate::logger::log_info(
                        "☀ Night mode ended without a restore record; switched back to Balanced plan.",
                    );
                }
            }
            return;
        };

        let Some(current) = active_guid() else {
            // Sorgu başarısız olduysa yine de doğrudan geri yüklemeyi dene;
            // başarısız olursa kaydı bir sonraki açılış için koru.
            if run_powercfg(&["/setactive", &previous]).is_some() {
                clear_restore();
                crate::logger::log_info("☀ Previous Windows power plan restored.");
            }
            return;
        };

        let still_on_target = current.eq_ignore_ascii_case(&target);
        let already_restored = current.eq_ignore_ascii_case(&previous);

        if already_restored {
            clear_restore();
            return;
        }
        if !still_on_target {
            // Kullanıcı bu arada kendi planını seçmiş; ona dokunma.
            clear_restore();
            return;
        }

        if run_powercfg(&["/setactive", &previous]).is_some() {
            clear_restore();
            crate::logger::log_info("☀ Previous Windows power plan restored.");
        } else {
            crate::logger::log_warn(
                "⚠ Night mode: could not restore the previous power plan; will retry on next launch.",
            );
        }
    }

    /// Uygulama çökmüş/zorla kapatılmışsa bir sonraki açılışta eski planı döndürür.
    pub fn recover_on_startup() {
        let Some((previous, target)) = read_restore() else {
            return;
        };
        match active_guid() {
            Some(current) if current.eq_ignore_ascii_case(&target) => {
                if run_powercfg(&["/setactive", &previous]).is_none() {
                    // Bir sonraki açılışta tekrar denemek için kaydı koru.
                    return;
                }
                crate::logger::log_info(
                    "☀ Night mode: previous power plan restored after an unclean shutdown.",
                );
            }
            Some(_) => {
                // Kullanıcı kendi planını seçmiş; kayıt artık geçersiz.
            }
            None => {
                if run_powercfg(&["/setactive", &previous]).is_none() {
                    return;
                }
                crate::logger::log_info(
                    "☀ Night mode: previous power plan restored after an unclean shutdown.",
                );
            }
        }
        clear_restore();
    }
}

#[cfg(target_os = "windows")]
pub fn recover_power_scheme_on_startup() {
    power_scheme::recover_on_startup();
}

#[cfg(not(target_os = "windows"))]
pub fn recover_power_scheme_on_startup() {}

/// Uygulamayı sistem için en düşük önceliğe alır:
/// - Windows "background mode" (Idle CPU + çok düşük disk I/O önceliği)
/// - EcoQoS / güç tasarrufu kısıtlaması (verimlilik çekirdeklerine yönlendirme)
/// - Tüm sistem için Windows güç planını "SupBoost Night Mode"a geçirir
///
/// Süreç ayarları yalnızca bu uygulamaya aittir; sistem güç planı ise mod
/// kapanınca veya uygulama kapanınca eski haline getirilir.
#[cfg(target_os = "windows")]
pub fn set_low_performance_mode(enable: bool) {
    use std::ffi::c_void;

    if enable == is_low_performance_active() {
        if !enable {
            // Süreç düzeyi zaten kapalı olsa bile yarım kalmış bir güç planı
            // geri yüklemesi varsa tamamla.
            power_scheme::restore();
        }
        return;
    }

    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn SetPriorityClass(process: *mut c_void, priority_class: u32) -> u32;
        fn SetProcessInformation(
            process: *mut c_void,
            process_information_class: i32,
            process_information: *mut c_void,
            process_information_size: u32,
        ) -> i32;
    }

    const IDLE_PRIORITY_CLASS: u32 = 0x00000040;
    const PROCESS_MODE_BACKGROUND_BEGIN: u32 = 0x00100000;
    const PROCESS_MODE_BACKGROUND_END: u32 = 0x00200000;
    const PROCESS_POWER_THROTTLING_CLASS: i32 = 4;
    const PROCESS_POWER_THROTTLING_EXECUTION_SPEED: u32 = 0x1;

    #[repr(C)]
    struct ProcessPowerThrottlingState {
        version: u32,
        control_mask: u32,
        state_mask: u32,
    }

    unsafe {
        let h = GetCurrentProcess();
        if h.is_null() {
            return;
        }

        if enable {
            // CPU + I/O önceliğini en alta indir. Başarısız olursa en azından
            // Idle önceliğine düşür.
            if SetPriorityClass(h, PROCESS_MODE_BACKGROUND_BEGIN) == 0 {
                let _ = SetPriorityClass(h, IDLE_PRIORITY_CLASS);
            }
            // EcoQoS: Windows 10 1709+ üzerinde çalışma hızını kısıtlar.
            let mut state = ProcessPowerThrottlingState {
                version: 1,
                control_mask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                state_mask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            };
            let _ = SetProcessInformation(
                h,
                PROCESS_POWER_THROTTLING_CLASS,
                &mut state as *mut _ as *mut c_void,
                std::mem::size_of::<ProcessPowerThrottlingState>() as u32,
            );
        } else {
            // EcoQoS kısıtlamasını kaldır.
            let mut state = ProcessPowerThrottlingState {
                version: 1,
                control_mask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                state_mask: 0,
            };
            let _ = SetProcessInformation(
                h,
                PROCESS_POWER_THROTTLING_CLASS,
                &mut state as *mut _ as *mut c_void,
                std::mem::size_of::<ProcessPowerThrottlingState>() as u32,
            );
            // Background mode'dan çık; ardından çağıran taraf kaydedilmiş
            // normal önceliği yeniden uygular.
            let _ = SetPriorityClass(h, PROCESS_MODE_BACKGROUND_END);
        }
    }

    LOW_PERF_ACTIVE.store(enable, Ordering::SeqCst);

    if enable {
        power_scheme::activate();
        crate::logger::log_info(
            "🌙 Night low-performance mode ON — Idle CPU priority, low disk I/O, EcoQoS and system power saving enabled.",
        );
    } else {
        power_scheme::restore();
        crate::logger::log_info(
            "☀️ Night low-performance mode OFF — previous power plan and process priorities restored.",
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_low_performance_mode(_enable: bool) {}

/// [start_min, end_min) aralığında mı? Gece yarısını aşan aralıkları destekler.
/// `start_min == end_min` ise tüm gün aktif sayılır.
pub fn is_within_time_window(start_min: u32, end_min: u32, now_min: u32) -> bool {
    let s = start_min % 1440;
    let e = end_min % 1440;
    let n = now_min % 1440;
    if s == e {
        true
    } else if s < e {
        n >= s && n < e
    } else {
        n >= s || n < e
    }
}

/// Uyku modunu engeller veya engellemeyi kaldırır.
/// `enable = true` → bilgisayar uyumaya geçmez.
/// `enable = false` → normal davranışa döner.
#[cfg(target_os = "windows")]
pub fn set_sleep_prevention(enable: bool) {
    extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }

    const ES_CONTINUOUS: u32 = 0x80000000;
    const ES_SYSTEM_REQUIRED: u32 = 0x00000001;
    const ES_AWAYMODE_REQUIRED: u32 = 0x00000040;

    let flags = if enable {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_AWAYMODE_REQUIRED
    } else {
        ES_CONTINUOUS
    };

    unsafe {
        let _ = SetThreadExecutionState(flags);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_sleep_prevention(_enable: bool) {}

/// Mevcut kaç boosting işlemi çalışıyorğunu takip eder ve
/// uyku engellemesini ona göre açar/kapar.
static ACTIVE_BOOST_COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn boost_started() {
    let prev = ACTIVE_BOOST_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if prev == 0 {
        // İlk boosting başladığında uyku engellemesini etkinleştir
        let settings = crate::data::get_global_settings();
        if settings.prevent_sleep {
            set_sleep_prevention(true);
        }
    }
}

pub fn boost_stopped() {
    let prev = ACTIVE_BOOST_COUNT.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    if prev == 1 {
        // Son boosting durduğunda uyku engellemesini kaldır
        set_sleep_prevention(false);
    }
}

pub fn active_boost_count() -> u32 {
    ACTIVE_BOOST_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::is_within_time_window;

    #[cfg(target_os = "windows")]
    static POWER_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(target_os = "windows")]
    fn lock_power_tests() -> std::sync::MutexGuard<'static, ()> {
        POWER_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn night_window_wraps_midnight() {
        assert!(is_within_time_window(23 * 60, 8 * 60, 23 * 60));
        assert!(is_within_time_window(23 * 60, 8 * 60, 3 * 60));
        assert!(!is_within_time_window(23 * 60, 8 * 60, 12 * 60));
        assert!(!is_within_time_window(23 * 60, 8 * 60, 8 * 60));
    }

    #[test]
    fn same_start_and_end_means_all_day() {
        assert!(is_within_time_window(10 * 60, 10 * 60, 0));
        assert!(is_within_time_window(10 * 60, 10 * 60, 1439));
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "changes the real system power plan; run manually"]
    fn night_mode_switches_and_restores_system_power_plan() {
        use super::{is_low_performance_active, set_low_performance_mode};
        use std::process::Command;

        let _guard = lock_power_tests();

        fn active_guid() -> String {
            let out = Command::new("powercfg")
                .arg("/getactivescheme")
                .output()
                .expect("powercfg /getactivescheme");
            String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .find(|token| token.len() == 36 && token.matches('-').count() == 4)
                .unwrap_or("")
                .to_ascii_lowercase()
        }

        let before = active_guid();
        assert!(!before.is_empty());

        set_low_performance_mode(true);
        assert!(is_low_performance_active());

        let during = active_guid();
        assert_ne!(during, before, "night mode must switch the whole system power plan");

        let query = Command::new("powercfg")
            .args(["/q", &during, "SUB_PROCESSOR", "PROCTHROTTLEMAX"])
            .output()
            .expect("powercfg /q");
        let text = String::from_utf8_lossy(&query.stdout).to_ascii_lowercase();
        assert!(
            text.contains("0x0000001e"),
            "night power plan must cap the CPU at 30%"
        );

        set_low_performance_mode(false);
        assert!(!is_low_performance_active());
        assert_eq!(active_guid(), before, "previous power plan must be restored");
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "changes the real system power plan; run manually"]
    fn night_mode_recovers_power_plan_after_unclean_shutdown() {
        use super::{
            is_low_performance_active, recover_power_scheme_on_startup, set_low_performance_mode,
        };
        use std::process::Command;

        let _guard = lock_power_tests();

        fn active_guid() -> String {
            let out = Command::new("powercfg")
                .arg("/getactivescheme")
                .output()
                .expect("powercfg /getactivescheme");
            String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .find(|token| token.len() == 36 && token.matches('-').count() == 4)
                .unwrap_or("")
                .to_ascii_lowercase()
        }

        let before = active_guid();
        assert!(!before.is_empty());

        set_low_performance_mode(true);
        assert!(is_low_performance_active());
        assert_ne!(active_guid(), before);

        // Uygulama kapanış kodu çalışmadan öldü; yeni açılışta kurtarma.
        recover_power_scheme_on_startup();
        assert_eq!(active_guid(), before);

        set_low_performance_mode(false);
        assert!(!is_low_performance_active());
        assert_eq!(active_guid(), before);
    }
}