//! Native Win32 CPU and memory utilization sampler (zero external processes).

use std::mem::size_of;

use akita_core::state::SystemStats;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

/// Samples CPU utilization via `GetSystemTimes` deltas and RAM usage via `GlobalMemoryStatusEx`.
#[derive(Debug, Default)]
pub struct SystemStatsSampler {
    idle: Option<u64>,
    kernel: Option<u64>,
    user: Option<u64>,
}

impl SystemStatsSampler {
    /// Creates a new [`SystemStatsSampler`] and records an initial CPU baseline.
    pub fn new() -> Self {
        let mut sampler = Self::default();
        let _ = sampler.sample_cpu_percent();
        sampler
    }

    /// Samples current CPU % and physical RAM usage.
    pub fn sample(&mut self) -> SystemStats {
        let cpu_percent = self.sample_cpu_percent();
        let (ram_used_gb, ram_total_gb) = sample_memory_gb();
        SystemStats {
            cpu_percent,
            ram_used_gb,
            ram_total_gb,
            gpu_percent: None,
        }
    }

    fn sample_cpu_percent(&mut self) -> f32 {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();

        // SAFETY: All three pointers are valid stack `FILETIME` out-parameters.
        let ok = unsafe {
            GetSystemTimes(
                Some(&raw mut idle),
                Some(&raw mut kernel),
                Some(&raw mut user),
            )
        };
        if ok.is_err() {
            return 0.0;
        }

        let cur_idle = filetime_to_u64(idle);
        let cur_kernel = filetime_to_u64(kernel);
        let cur_user = filetime_to_u64(user);

        let pct = match (self.idle, self.kernel, self.user) {
            (Some(pi), Some(pk), Some(pu)) => {
                let d_idle = cur_idle.saturating_sub(pi);
                let d_kernel = cur_kernel.saturating_sub(pk);
                let d_user = cur_user.saturating_sub(pu);
                // `GetSystemTimes` includes idle time inside `kernel_time`.
                let total = d_kernel.saturating_add(d_user);
                if total == 0 {
                    0.0
                } else {
                    let busy = total.saturating_sub(d_idle);
                    ((busy as f32 / total as f32) * 100.0).clamp(0.0, 100.0)
                }
            }
            _ => 0.0,
        };

        self.idle = Some(cur_idle);
        self.kernel = Some(cur_kernel);
        self.user = Some(cur_user);
        pct
    }
}

const fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn sample_memory_gb() -> (f32, f32) {
    const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };

    // SAFETY: `mem.dwLength` is initialized to `size_of::<MEMORYSTATUSEX>()`.
    if unsafe { GlobalMemoryStatusEx(&raw mut mem) }.is_err() {
        return (0.0, 0.0);
    }

    let total_gb = (mem.ullTotalPhys as f64 / BYTES_PER_GIB) as f32;
    let avail_gb = (mem.ullAvailPhys as f64 / BYTES_PER_GIB) as f32;
    let used_gb = (total_gb - avail_gb).max(0.0);
    (used_gb, total_gb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampler_reports_positive_physical_ram() {
        let mut sampler = SystemStatsSampler::new();
        let stats = sampler.sample();
        assert!(stats.ram_total_gb > 0.0, "expected total RAM > 0 GB");
        assert!(stats.ram_used_gb >= 0.0);
        assert!(stats.ram_used_gb <= stats.ram_total_gb);
        assert!((0.0..=100.0).contains(&stats.cpu_percent));
    }
}
