/// Sistem monitörü: CPU, RAM kullanımını izler.
#[cfg(target_os = "windows")]
use std::ffi::c_void;

/// RAM kullanımını MB cinsinden döner (Windows K32GetProcessMemoryInfo).
pub fn get_process_memory_mb() -> f64 {
    #[cfg(target_os = "windows")]
    {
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
                return pmc.working_set_size as f64 / (1024.0 * 1024.0);
            }
        }
        0.0
    }

    #[cfg(not(target_os = "windows"))]
    {
        0.0
    }
}

/// CPU kullanım yüzdesini döner (Windows GetSystemTimes ile).
pub fn get_cpu_usage_percent() -> f32 {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct FileTime {
            dw_low_date_time: u32,
            dw_high_date_time: u32,
        }

        extern "system" {
            fn GetSystemTimes(
                lpIdleTime: *mut FileTime,
                lpKernelTime: *mut FileTime,
                lpUserTime: *mut FileTime,
            ) -> i32;
        }

        unsafe {
            let mut idle = FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            };
            let mut kernel = FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            };
            let mut user = FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            };

            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                let idle_time = (idle.dw_high_date_time as u64) << 32 | idle.dw_low_date_time as u64;
                let kernel_time = (kernel.dw_high_date_time as u64) << 32 | kernel.dw_low_date_time as u64;
                let user_time = (user.dw_high_date_time as u64) << 32 | user.dw_low_date_time as u64;

                let total = kernel_time + user_time;
                if total > 0 {
                    let busy = total.saturating_sub(idle_time);
                    return (busy as f32 / total as f32) * 100.0;
                }
            }
        }
        0.0
    }

    #[cfg(not(target_os = "windows"))]
    {
        0.0
    }
}

/// Sistem bilgisi özeti döner: (CPU %, RAM MB)
pub fn get_system_summary() -> (f32, f64) {
    let cpu = get_cpu_usage_percent();
    let ram = get_process_memory_mb();
    (cpu, ram)
}
