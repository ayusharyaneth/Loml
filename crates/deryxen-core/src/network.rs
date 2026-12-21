//! Real-time network throughput from real interface counters.
//!
//! On Windows the totals come from `GetIfTable2` (IP Helper). No external
//! server or speed test is contacted. The tracker turns cumulative byte
//! counters into bytes per second and handles disconnects, reconnects and
//! counter resets without reporting spikes.

use crate::settings::SpeedUnit;
use serde::{Deserialize, Serialize};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Cumulative byte counters across active, non-loopback interfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkTotals {
    pub connected: bool,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// One live throughput reading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NetworkSpeed {
    /// True when Windows returned interface counters.
    pub available: bool,
    /// True when at least one active network interface exists.
    pub connected: bool,
    pub download_bps: f64,
    pub upload_bps: f64,
    /// Unix seconds when the reading was taken.
    pub captured_at: i64,
}

impl NetworkSpeed {
    pub fn unavailable() -> Self {
        Self::default()
    }
}

/// Turns cumulative counters into rates. The first sample has no elapsed
/// baseline and reports zero. A disconnect clears the baseline, so a reconnect
/// never produces a huge first reading.
#[derive(Default)]
pub struct SpeedTracker {
    last: Option<(Instant, u64, u64)>,
}

impl SpeedTracker {
    pub fn update(&mut self, totals: NetworkTotals) -> NetworkSpeed {
        self.update_at(totals, Instant::now())
    }

    pub fn update_at(&mut self, totals: NetworkTotals, now: Instant) -> NetworkSpeed {
        let captured_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if !totals.connected {
            self.last = None;
            return NetworkSpeed {
                available: true,
                connected: false,
                download_bps: 0.0,
                upload_bps: 0.0,
                captured_at,
            };
        }
        let mut download_bps = 0.0;
        let mut upload_bps = 0.0;
        if let Some((prev_at, prev_rx, prev_tx)) = self.last {
            let elapsed = now.saturating_duration_since(prev_at).as_secs_f64();
            if elapsed > 0.0 && totals.rx_bytes >= prev_rx && totals.tx_bytes >= prev_tx {
                download_bps = (totals.rx_bytes - prev_rx) as f64 / elapsed;
                upload_bps = (totals.tx_bytes - prev_tx) as f64 / elapsed;
            }
            // A counter decrease means an interface reset or changed. Keep the
            // new baseline and report zero for this interval instead of a spike.
        }
        self.last = Some((now, totals.rx_bytes, totals.tx_bytes));
        NetworkSpeed {
            available: true,
            connected: true,
            download_bps,
            upload_bps,
            captured_at,
        }
    }

    /// The counter read failed. Clear the baseline so the next success starts
    /// fresh instead of comparing against an old interface set.
    pub fn mark_unavailable(&mut self) -> NetworkSpeed {
        self.last = None;
        NetworkSpeed::unavailable()
    }
}

/// Human text for a bytes-per-second rate in the chosen unit.
pub fn format_rate(bytes_per_sec: f64, unit: SpeedUnit) -> String {
    let bps = if bytes_per_sec.is_finite() && bytes_per_sec > 0.0 {
        bytes_per_sec
    } else {
        0.0
    };
    let (value, suffix) = match unit {
        SpeedUnit::Auto => {
            if bps >= 1024.0 * 1024.0 {
                (bps / (1024.0 * 1024.0), "MB/s")
            } else if bps >= 1024.0 {
                (bps / 1024.0, "KB/s")
            } else {
                (bps, "B/s")
            }
        }
        SpeedUnit::KbPerSec => (bps / 1024.0, "KB/s"),
        SpeedUnit::MbPerSec => (bps / (1024.0 * 1024.0), "MB/s"),
    };
    if suffix == "B/s" || value >= 100.0 {
        format!("{value:.0} {suffix}")
    } else if value >= 10.0 {
        format!("{value:.1} {suffix}")
    } else {
        format!("{value:.2} {suffix}")
    }
}

/// Read cumulative byte totals from active Windows interfaces.
/// Returns `None` when the counter API fails.
pub fn read_interface_totals() -> Option<NetworkTotals> {
    #[cfg(windows)]
    {
        imp::read_interface_totals()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// True on platforms with real network counter reads.
pub fn is_supported() -> bool {
    cfg!(windows)
}

#[cfg(windows)]
mod imp {
    use super::NetworkTotals;
    use std::ffi::c_void;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_TABLE2,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;

    pub fn read_interface_totals() -> Option<NetworkTotals> {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        let status = unsafe { GetIfTable2(&mut table) };
        if status != 0 || table.is_null() {
            return None;
        }
        let mut totals = NetworkTotals::default();
        unsafe {
            let count = (*table).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), count);
            for row in rows {
                if row.OperStatus != IfOperStatusUp || row.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }
                totals.connected = true;
                totals.rx_bytes = totals.rx_bytes.saturating_add(row.InOctets);
                totals.tx_bytes = totals.tx_bytes.saturating_add(row.OutOctets);
            }
            FreeMibTable(table as *const c_void);
        }
        Some(totals)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn totals(connected: bool, rx: u64, tx: u64) -> NetworkTotals {
        NetworkTotals {
            connected,
            rx_bytes: rx,
            tx_bytes: tx,
        }
    }

    #[test]
    fn first_sample_has_no_rate_then_rates_follow_delta() {
        let mut tracker = SpeedTracker::default();
        let t0 = Instant::now();
        let first = tracker.update_at(totals(true, 10_000, 5_000), t0);
        assert!(first.available && first.connected);
        assert_eq!(first.download_bps, 0.0);
        assert_eq!(first.upload_bps, 0.0);

        let second = tracker.update_at(
            totals(true, 10_000 + 2048, 5_000 + 1024),
            t0 + Duration::from_secs(1),
        );
        assert!((second.download_bps - 2048.0).abs() < 0.01);
        assert!((second.upload_bps - 1024.0).abs() < 0.01);
    }

    #[test]
    fn counter_reset_does_not_produce_a_spike() {
        let mut tracker = SpeedTracker::default();
        let t0 = Instant::now();
        tracker.update_at(totals(true, 1_000_000, 500_000), t0);
        // Interface reset: counters are much smaller than before.
        let reset = tracker.update_at(totals(true, 100, 50), t0 + Duration::from_secs(1));
        assert_eq!(reset.download_bps, 0.0);
        assert_eq!(reset.upload_bps, 0.0);
        // Next normal interval uses the new baseline.
        let next = tracker.update_at(
            totals(true, 100 + 500, 50 + 250),
            t0 + Duration::from_secs(2),
        );
        assert!((next.download_bps - 500.0).abs() < 0.01);
        assert!((next.upload_bps - 250.0).abs() < 0.01);
    }

    #[test]
    fn disconnect_and_reconnect_do_not_spike() {
        let mut tracker = SpeedTracker::default();
        let t0 = Instant::now();
        tracker.update_at(totals(true, 1000, 1000), t0);
        let off = tracker.update_at(totals(false, 1000, 1000), t0 + Duration::from_secs(1));
        assert!(off.available);
        assert!(!off.connected);
        assert_eq!(off.download_bps, 0.0);
        // Reconnect with much larger counters: first sample after reconnect is 0.
        let on = tracker.update_at(
            totals(true, 9_000_000, 8_000_000),
            t0 + Duration::from_secs(5),
        );
        assert!(on.connected);
        assert_eq!(on.download_bps, 0.0);
        assert_eq!(on.upload_bps, 0.0);
    }

    #[test]
    fn unavailable_read_clears_baseline() {
        let mut tracker = SpeedTracker::default();
        let t0 = Instant::now();
        tracker.update_at(totals(true, 100, 100), t0);
        let failed = tracker.mark_unavailable();
        assert!(!failed.available);
        assert_eq!(failed.download_bps, 0.0);
        let next = tracker.update_at(totals(true, 5000, 5000), t0 + Duration::from_secs(2));
        assert_eq!(next.download_bps, 0.0);
    }

    #[test]
    fn rate_formatting_uses_kb_and_mb_units() {
        assert_eq!(format_rate(0.0, SpeedUnit::Auto), "0 B/s");
        assert_eq!(format_rate(512.0, SpeedUnit::Auto), "512 B/s");
        assert_eq!(format_rate(1536.0, SpeedUnit::Auto), "1.50 KB/s");
        assert_eq!(format_rate(256.0 * 1024.0, SpeedUnit::Auto), "256 KB/s");
        assert_eq!(
            format_rate(2.5 * 1024.0 * 1024.0, SpeedUnit::Auto),
            "2.50 MB/s"
        );
        assert_eq!(
            format_rate(2.0 * 1024.0 * 1024.0, SpeedUnit::KbPerSec),
            "2048 KB/s"
        );
        assert_eq!(format_rate(1024.0, SpeedUnit::MbPerSec), "0.00 MB/s");
        assert_eq!(format_rate(-5.0, SpeedUnit::Auto), "0 B/s");
        assert_eq!(format_rate(f64::NAN, SpeedUnit::Auto), "0 B/s");
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_read_is_unavailable() {
        assert!(read_interface_totals().is_none());
        assert!(!is_supported());
    }
}
