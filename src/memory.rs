#[cfg(target_os = "windows")]
use std::ffi::c_void;

/// Returns current process Working Set RAM usage in Megabytes.
#[cfg(target_os = "windows")]
pub fn get_process_memory_mb() -> f64 {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    unsafe {
        let mut pmc = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0 {
            pmc.working_set_size as f64 / (1024.0 * 1024.0)
        } else {
            0.0
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn get_process_memory_mb() -> f64 {
    0.0
}

/// Trims unused working-set memory pages back to the OS without affecting app state.
#[cfg(target_os = "windows")]
pub fn trim_working_set() -> bool {
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn SetProcessWorkingSetSizeEx(
            h_process: *mut c_void,
            dw_minimum_working_set_size: usize,
            dw_maximum_working_set_size: usize,
            flags: u32,
        ) -> i32;
    }

    unsafe { SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0) != 0 }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_working_set() -> bool {
    false
}

/// Runs cache pruning + OS working-set trim and returns (before_mb, after_mb).
pub fn optimize_memory_now() -> (f64, f64) {
    let before = get_process_memory_mb();
    crate::inventory::prune_caches();
    let _ = trim_working_set();
    let after = get_process_memory_mb();
    (before, after)
}
