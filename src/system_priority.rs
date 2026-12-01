/// Sistem düzeyinde işlem önceliği ve uyku engelleme yönetimi.
/// Sadece Windows'ta etkindir.

#[cfg(target_os = "windows")]
use std::ffi::c_void;

/// İşlem önceliğini ayarlar: "Normal", "BelowNormal", "Idle".
#[cfg(target_os = "windows")]
pub fn set_process_priority(priority: &str) {
    use std::ffi::c_void;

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

/// Uyku modunu engeller veya engellemeyi kaldırır.
/// `enable = true` → bilgisayar uyumaya geçmez.
/// `enable = false` → normal davranışa döner.
#[cfg(target_os = "windows")]
pub fn set_sleep_prevention(enable: bool) {
    use std::ffi::c_void;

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