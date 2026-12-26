//! Live system CPU measurements.
//!
//! Overall CPU utilization comes from `GetSystemTimes` on Windows and
//! `/proc/stat` on Linux (all processors combined). Utilization is computed
//! from deltas between two samples, never from a single snapshot. Before the
//! first valid interval the reading is unavailable.

/// Latest CPU reading. `None` means the value is not available yet or the
/// measurement failed; no placeholder percentage is ever invented.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CpuStats {
    /// Overall system CPU utilization, 0..100.
    pub total_percent: Option<f32>,
}

impl CpuStats {
    /// Overall CPU utilization rounded to a whole percentage.
    pub fn cpu_rounded(&self) -> Option<u8> {
        self.total_percent
            .map(|p| p.clamp(0.0, 100.0).round() as u8)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct CpuTimes {
    idle: u64,
    total: u64,
}

impl CpuTimes {
    /// Utilization between two cumulative samples. `total` includes idle.
    fn usage_since(previous: CpuTimes, current: CpuTimes) -> Option<f32> {
        let total = current.total.checked_sub(previous.total)?;
        if total == 0 {
            return None;
        }
        let idle = current.idle.saturating_sub(previous.idle).min(total);
        let busy = total - idle;
        Some(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32)
    }
}

#[derive(Clone, Debug, Default)]
struct RawCpu {
    total: CpuTimes,
}

/// Stateful sampler. Keep one instance per polling task and call `sample` at a
/// steady interval. A single instance avoids duplicate system queries.
#[derive(Default)]
pub struct CpuSampler {
    previous_total: Option<CpuTimes>,
}

impl CpuSampler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Read the current counters and compute utilization since the last call.
    /// The first call returns an unavailable reading while it records the
    /// baseline. Call `reset` when monitoring stops so a later restart starts
    /// with a fresh baseline.
    pub fn sample(&mut self) -> CpuStats {
        let Some(raw) = read_raw() else {
            return CpuStats::default();
        };
        let stats = match self.previous_total {
            Some(previous) => build_stats(previous, &raw),
            None => CpuStats::default(),
        };
        self.previous_total = Some(raw.total);
        stats
    }

    /// Drop the baseline so the next sample starts a new measurement interval.
    pub fn reset(&mut self) {
        self.previous_total = None;
    }
}

fn build_stats(previous_total: CpuTimes, raw: &RawCpu) -> CpuStats {
    CpuStats {
        total_percent: CpuTimes::usage_since(previous_total, raw.total),
    }
}

#[cfg(windows)]
fn read_raw() -> Option<RawCpu> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    fn filetime_to_u64(time: FILETIME) -> u64 {
        ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
    }

    unsafe {
        let mut idle: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return None;
        }
        let total = CpuTimes {
            idle: filetime_to_u64(idle),
            total: filetime_to_u64(kernel).saturating_add(filetime_to_u64(user)),
        };
        Some(RawCpu { total })
    }
}

#[cfg(target_os = "linux")]
fn read_raw() -> Option<RawCpu> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    parse_proc_stat(&text)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn read_raw() -> Option<RawCpu> {
    None
}

#[cfg(target_os = "linux")]
fn parse_proc_stat(text: &str) -> Option<RawCpu> {
    fn parse_line(line: &str) -> Option<CpuTimes> {
        let mut parts = line.split_whitespace();
        let name = parts.next()?;
        if !name.starts_with("cpu") {
            return None;
        }
        let values: Vec<u64> = parts.take(8).filter_map(|v| v.parse().ok()).collect();
        if values.len() < 4 {
            return None;
        }
        // user nice system idle iowait irq softirq steal
        let idle = values[3] + values.get(4).copied().unwrap_or(0);
        let total: u64 = values.iter().sum();
        Some(CpuTimes { idle, total })
    }
    let total = text
        .lines()
        .find(|line| line.starts_with("cpu "))
        .and_then(parse_line)?;
    Some(RawCpu { total })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(idle: u64, total: u64) -> CpuTimes {
        CpuTimes { idle, total }
    }

    #[test]
    fn utilization_comes_from_delta_between_samples() {
        // 75 idle ticks, 25 busy ticks out of 100 = 25% used.
        assert_eq!(
            CpuTimes::usage_since(times(100, 200), times(175, 300)),
            Some(25.0)
        );
        // No time passed: no valid reading instead of a fake value.
        assert_eq!(
            CpuTimes::usage_since(times(100, 200), times(100, 200)),
            None
        );
        // Counter reset or reordering must not produce a bogus percentage.
        assert_eq!(
            CpuTimes::usage_since(times(500, 900), times(100, 200)),
            None
        );
    }

    #[test]
    fn build_stats_reads_overall_utilization() {
        let previous = RawCpu {
            total: times(100, 400),
        };
        // 60 busy of 100 ticks = 60%.
        let current = RawCpu {
            total: times(140, 500),
        };
        let stats = build_stats(previous.total, &current);
        assert_eq!(stats.total_percent, Some(60.0));
        assert_eq!(stats.cpu_rounded(), Some(60));
    }

    #[test]
    fn fresh_or_reset_sampler_reports_unavailable_until_baseline_exists() {
        let stats = CpuStats::default();
        assert_eq!(stats.cpu_rounded(), None);
        let mut sampler = CpuSampler::new();
        sampler.reset();
        assert!(sampler.previous_total.is_none());
    }

    #[test]
    fn sampler_reads_real_utilization_after_a_valid_interval() {
        let mut sampler = CpuSampler::new();
        let first = sampler.sample();
        // The first call records the baseline and must not invent a value.
        assert_eq!(first.total_percent, None);
        std::thread::sleep(std::time::Duration::from_millis(120));
        let second = sampler.sample();
        #[cfg(any(windows, target_os = "linux"))]
        {
            let total = second
                .total_percent
                .expect("real CPU reading after interval");
            assert!((0.0..=100.0).contains(&total));
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        assert_eq!(second.total_percent, None);
        sampler.reset();
        assert!(sampler.previous_total.is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn proc_stat_parses_overall_utilization() {
        let text = "cpu  10 0 5 100 10 0 0 0 0 0\n\
                    cpu0 5 0 2 50 5 0 0 0 0 0\n\
                    cpu1 5 0 3 50 5 0 0 0 0 0\n\
                    intr 100 20\n";
        let raw = parse_proc_stat(text).unwrap();
        // idle = idle + iowait = 110, total = 10+0+5+100+10 = 125.
        assert_eq!(
            raw.total,
            CpuTimes {
                idle: 110,
                total: 125
            }
        );
    }
}
