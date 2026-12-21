//! Battery types, history analytics, and native Windows battery reading.
//!
//! Rules:
//! - Never invent data. Before the monitor stores a sample, history is empty.
//! - An unknown value is `None` (shown as "Unavailable"), never zero.
//! - 0% is a valid percentage when the battery reports it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    Ac,
    Battery,
    Unknown,
}

impl PowerSource {
    pub fn as_str(self) -> &'static str {
        match self {
            PowerSource::Ac => "ac",
            PowerSource::Battery => "battery",
            PowerSource::Unknown => "unknown",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match s {
            "ac" => PowerSource::Ac,
            "battery" => PowerSource::Battery,
            _ => PowerSource::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PowerSource::Ac => "Plugged in",
            PowerSource::Battery => "On battery",
            PowerSource::Unknown => "Unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BatterySource {
    /// GetSystemPowerStatus plus CallNtPowerInformation.
    #[default]
    WindowsPowerApi,
    /// SetupAPI battery device interface (IOCTL_BATTERY_QUERY_INFORMATION).
    BatteryDevice,
    /// WMI Win32_Battery fallback.
    Wmi,
    /// No battery, or all sources failed.
    Unavailable,
}

impl BatterySource {
    pub fn label(self) -> &'static str {
        match self {
            BatterySource::WindowsPowerApi => "Windows power API",
            BatterySource::BatteryDevice => "Battery device interface",
            BatterySource::Wmi => "WMI fallback",
            BatterySource::Unavailable => "Unavailable",
        }
    }
}

/// A live battery reading. Every optional field is `None` when Windows does not report it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BatterySnapshot {
    /// True when Windows reports a battery in the system.
    pub present: bool,
    /// 0-100, or `None` when unknown.
    pub percent: Option<u8>,
    pub power_source: PowerSource,
    pub charging: bool,
    pub discharging: bool,
    /// Battery is full while plugged in.
    pub full: bool,
    /// Remaining charge in mWh.
    pub remaining_capacity_mwh: Option<u32>,
    /// Last full charge capacity in mWh (reported by the battery).
    pub full_capacity_mwh: Option<u32>,
    /// Design capacity in mWh.
    pub designed_capacity_mwh: Option<u32>,
    /// Positive while charging, negative while discharging, mW.
    pub rate_mw: Option<i32>,
    /// Estimated time left, seconds.
    pub remaining_seconds: Option<u32>,
    /// Estimated time to full while charging, seconds.
    pub estimated_full_seconds: Option<u32>,
    /// full_capacity / designed_capacity * 100.
    pub health_percent: Option<f32>,
    pub cycle_count: Option<u32>,
    /// `LiP` style chemistry from BATTERY_INFORMATION.
    pub chemistry: Option<String>,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub source: BatterySource,
    /// When the snapshot was taken (epoch seconds).
    pub captured_at: i64,
}

impl Default for BatterySnapshot {
    fn default() -> Self {
        Self {
            present: false,
            percent: None,
            power_source: PowerSource::Unknown,
            charging: false,
            discharging: false,
            full: false,
            remaining_capacity_mwh: None,
            full_capacity_mwh: None,
            designed_capacity_mwh: None,
            rate_mw: None,
            remaining_seconds: None,
            estimated_full_seconds: None,
            health_percent: None,
            cycle_count: None,
            chemistry: None,
            manufacturer: None,
            model: None,
            source: BatterySource::Unavailable,
            captured_at: 0,
        }
    }
}

impl BatterySnapshot {
    /// True when there is a battery but no reliable percentage.
    pub fn percent_unavailable(&self) -> bool {
        self.present && self.percent.is_none()
    }

    /// Short status line such as "Charging", "On battery", "Full", "Plugged in".
    pub fn status_label(&self) -> &'static str {
        if !self.present {
            "Unavailable"
        } else if self.charging {
            "Charging"
        } else if self.full && self.power_source == PowerSource::Ac {
            "Full"
        } else if self.power_source == PowerSource::Ac {
            "Plugged in"
        } else if self.power_source == PowerSource::Battery {
            "On battery"
        } else {
            "Unavailable"
        }
    }

    pub fn to_history_sample(&self, timestamp: i64) -> BatterySample {
        BatterySample {
            id: 0,
            timestamp,
            percent: self.percent,
            power_source: self.power_source,
            charging: self.charging,
            discharging: self.discharging,
            remaining_capacity_mwh: self.remaining_capacity_mwh,
            full_capacity_mwh: self.full_capacity_mwh,
            rate_mw: self.rate_mw,
            source: self.source,
        }
    }
}

/// One stored reading. The database id is 0 until inserted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BatterySample {
    pub id: i64,
    pub timestamp: i64,
    pub percent: Option<u8>,
    pub power_source: PowerSource,
    pub charging: bool,
    pub discharging: bool,
    pub remaining_capacity_mwh: Option<u32>,
    pub full_capacity_mwh: Option<u32>,
    pub rate_mw: Option<i32>,
    pub source: BatterySource,
}

/// One bucket of the history chart. `avg_percent` is `None` when the bucket has no samples.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartPoint {
    pub start_ts: i64,
    pub end_ts: i64,
    pub avg_percent: Option<f32>,
    pub min_percent: Option<u8>,
    pub max_percent: Option<u8>,
    pub samples: u32,
    /// Fraction of measured time in the bucket that was on battery.
    pub on_battery_fraction: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct BatteryStats {
    pub samples: u32,
    pub min_percent: Option<u8>,
    pub max_percent: Option<u8>,
    pub avg_percent: Option<f32>,
    /// Measured seconds on battery, counting gaps up to the allowed maximum.
    pub time_on_battery_secs: u64,
    /// Measured seconds on AC.
    pub time_on_ac_secs: u64,
    /// Number of transitions into charging.
    pub charge_sessions: u32,
    /// Number of transitions into discharging.
    pub discharge_sessions: u32,
    /// Energy charged, in mWh, estimated from reported rate and time.
    pub energy_charged_mwh: f64,
    /// Energy discharged, in mWh, estimated from reported rate and time.
    pub energy_discharged_mwh: f64,
}

/// Build fixed-width chart buckets between `from_ts` and `to_ts`.
/// Buckets without samples stay `None`, so the chart shows real gaps.
pub fn build_chart(
    samples: &[BatterySample],
    from_ts: i64,
    to_ts: i64,
    bucket_secs: i64,
) -> Vec<ChartPoint> {
    if bucket_secs <= 0 || to_ts <= from_ts {
        return Vec::new();
    }
    let count = ((to_ts - from_ts + bucket_secs - 1) / bucket_secs).max(1) as usize;
    let mut buckets: Vec<ChartPoint> = (0..count)
        .map(|i| {
            let start = from_ts + i as i64 * bucket_secs;
            ChartPoint {
                start_ts: start,
                end_ts: (start + bucket_secs).min(to_ts),
                avg_percent: None,
                min_percent: None,
                max_percent: None,
                samples: 0,
                on_battery_fraction: None,
            }
        })
        .collect();

    // Accumulators: sum of percent, count with percent, battery/ac weighted time.
    let mut sums = vec![0.0f64; count];
    let mut pct_counts = vec![0u32; count];
    let mut batt_time = vec![0.0f64; count];
    let mut ac_time = vec![0.0f64; count];

    let mut ordered: Vec<&BatterySample> = samples
        .iter()
        .filter(|s| s.timestamp >= from_ts && s.timestamp <= to_ts)
        .collect();
    ordered.sort_by_key(|s| s.timestamp);

    for (idx, s) in ordered.iter().enumerate() {
        let bucket = ((s.timestamp - from_ts) / bucket_secs).clamp(0, count as i64 - 1) as usize;
        if let Some(p) = s.percent {
            sums[bucket] += p as f64;
            pct_counts[bucket] += 1;
            let point = &mut buckets[bucket];
            point.min_percent = Some(point.min_percent.map_or(p, |m| m.min(p)));
            point.max_percent = Some(point.max_percent.map_or(p, |m| m.max(p)));
        }
        buckets[bucket].samples += 1;

        // Duration weighting: each sample represents the time until the next sample.
        let Some(next) = ordered.get(idx + 1) else {
            continue;
        };
        let mut dt = (next.timestamp - s.timestamp).max(0) as f64;
        // Do not spread a long gap (monitor was closed) across the chart.
        dt = dt.min(300.0);
        match s.power_source {
            PowerSource::Battery => batt_time[bucket] += dt,
            PowerSource::Ac => ac_time[bucket] += dt,
            PowerSource::Unknown => {}
        }
    }

    for i in 0..count {
        if pct_counts[i] > 0 {
            buckets[i].avg_percent = Some((sums[i] / pct_counts[i] as f64) as f32);
        }
        let total = batt_time[i] + ac_time[i];
        if total > 0.0 {
            buckets[i].on_battery_fraction = Some((batt_time[i] / total) as f32);
        }
    }
    buckets
}

/// Compute real statistics from stored samples, ignoring gaps longer than `max_gap_secs`.
pub fn compute_stats(
    samples: &[BatterySample],
    from_ts: i64,
    to_ts: i64,
    max_gap_secs: i64,
) -> BatteryStats {
    let mut ordered: Vec<&BatterySample> = samples
        .iter()
        .filter(|s| s.timestamp >= from_ts && s.timestamp <= to_ts)
        .collect();
    ordered.sort_by_key(|s| s.timestamp);
    let mut stats = BatteryStats::default();
    if ordered.is_empty() {
        return stats;
    }
    let max_gap = max_gap_secs.max(1);

    let mut pct_sum = 0.0f64;
    let mut pct_count = 0u32;
    let mut prev_charging = false;
    let mut prev_discharging = false;

    for (idx, s) in ordered.iter().enumerate() {
        stats.samples += 1;
        if let Some(p) = s.percent {
            pct_sum += p as f64;
            pct_count += 1;
            stats.min_percent = Some(stats.min_percent.map_or(p, |m| m.min(p)));
            stats.max_percent = Some(stats.max_percent.map_or(p, |m| m.max(p)));
        }
        if (idx == 0 || (s.charging && !prev_charging)) && s.charging {
            stats.charge_sessions += 1;
        }
        if (idx == 0 || (s.discharging && !prev_discharging)) && s.discharging {
            stats.discharge_sessions += 1;
        }
        prev_charging = s.charging;
        prev_discharging = s.discharging;

        let Some(next) = ordered.get(idx + 1) else {
            continue;
        };
        let gap = next.timestamp - s.timestamp;
        if gap <= 0 || gap > max_gap {
            continue;
        }
        let dt = gap as f64;
        match s.power_source {
            PowerSource::Battery => stats.time_on_battery_secs += gap as u64,
            PowerSource::Ac => stats.time_on_ac_secs += gap as u64,
            PowerSource::Unknown => {}
        }
        if let Some(rate) = s.rate_mw {
            let energy = (rate.abs() as f64) * dt / 3600.0; // mW * s / 3600 = mWh
            if s.charging || rate > 0 {
                stats.energy_charged_mwh += energy;
            } else if s.discharging || rate < 0 {
                stats.energy_discharged_mwh += energy;
            }
        }
    }
    if pct_count > 0 {
        stats.avg_percent = Some((pct_sum / pct_count as f64) as f32);
    }
    stats
}

/// Time window for the history screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryRange {
    Day,
    Week,
    Month,
}

impl HistoryRange {
    pub fn label(self) -> &'static str {
        match self {
            HistoryRange::Day => "24 hours",
            HistoryRange::Week => "7 days",
            HistoryRange::Month => "30 days",
        }
    }

    pub fn seconds(self) -> i64 {
        match self {
            HistoryRange::Day => 24 * 3600,
            HistoryRange::Week => 7 * 24 * 3600,
            HistoryRange::Month => 30 * 24 * 3600,
        }
    }

    /// Bucket width that keeps the chart at about 24-30 points.
    pub fn bucket_seconds(self) -> i64 {
        match self {
            HistoryRange::Day => 3600,
            HistoryRange::Week => 6 * 3600,
            HistoryRange::Month => 24 * 3600,
        }
    }

    pub fn from_ts(self, now: i64) -> i64 {
        now - self.seconds()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(ts: i64, pct: Option<u8>, source: PowerSource, charging: bool) -> BatterySample {
        BatterySample {
            id: 0,
            timestamp: ts,
            percent: pct,
            power_source: source,
            charging,
            discharging: source == PowerSource::Battery,
            remaining_capacity_mwh: None,
            full_capacity_mwh: None,
            rate_mw: None,
            source: BatterySource::WindowsPowerApi,
        }
    }

    #[test]
    fn unknown_percent_stays_unavailable() {
        let mut s = BatterySnapshot {
            present: true,
            source: BatterySource::WindowsPowerApi,
            ..Default::default()
        };
        assert!(s.percent_unavailable());
        assert_eq!(s.status_label(), "Unavailable");
        s.percent = Some(0);
        assert!(!s.percent_unavailable());
        s.power_source = PowerSource::Battery;
        assert_eq!(s.status_label(), "On battery");
        assert_eq!(s.percent, Some(0));
    }

    #[test]
    fn empty_history_gives_empty_chart() {
        let chart = build_chart(&[], 0, 24 * 3600, 3600);
        assert_eq!(chart.len(), 24);
        assert!(chart
            .iter()
            .all(|p| p.avg_percent.is_none() && p.samples == 0));
        let stats = compute_stats(&[], 0, 24 * 3600, 300);
        assert_eq!(stats.samples, 0);
        assert_eq!(stats.avg_percent, None);
        assert_eq!(stats.min_percent, None);
    }

    #[test]
    fn chart_buckets_average_real_samples_and_keep_gaps() {
        let base = 1_000_000;
        let samples = vec![
            sample(base + 60, Some(80), PowerSource::Battery, false),
            sample(base + 120, Some(60), PowerSource::Battery, false),
            sample(base + 3 * 3600 + 30, Some(50), PowerSource::Ac, true),
        ];
        let chart = build_chart(&samples, base, base + 6 * 3600, 3600);
        assert_eq!(chart.len(), 6);
        assert_eq!(chart[0].samples, 2);
        assert_eq!(chart[0].avg_percent, Some(70.0));
        assert_eq!(chart[0].min_percent, Some(60));
        assert_eq!(chart[0].max_percent, Some(80));
        assert!(chart[1].avg_percent.is_none());
        assert_eq!(chart[3].samples, 1);
        assert_eq!(chart[3].avg_percent, Some(50.0));
    }

    #[test]
    fn stats_respect_gaps_and_transitions() {
        let base = 500_000;
        let samples = vec![
            sample(base, Some(90), PowerSource::Ac, false),
            sample(base + 60, Some(80), PowerSource::Battery, false),
            sample(base + 120, Some(50), PowerSource::Battery, false),
            // A gap of 2 hours must not be counted as battery time.
            sample(base + 7320, Some(90), PowerSource::Ac, true),
            sample(base + 7380, Some(90), PowerSource::Ac, true),
        ];
        let stats = compute_stats(&samples, base, base + 8000, 300);
        assert_eq!(stats.samples, 5);
        assert_eq!(stats.min_percent, Some(50));
        assert_eq!(stats.max_percent, Some(90));
        assert_eq!(stats.time_on_battery_secs, 60);
        assert_eq!(stats.time_on_ac_secs, 120);
        assert_eq!(stats.charge_sessions, 1);
        assert_eq!(stats.discharge_sessions, 1);
        assert!((stats.avg_percent.unwrap() - 80.0).abs() < 0.01);
    }

    #[test]
    fn range_sizes() {
        assert_eq!(HistoryRange::Day.seconds(), 86_400);
        assert_eq!(HistoryRange::Week.bucket_seconds(), 21_600);
        assert_eq!(HistoryRange::Month.bucket_seconds(), 86_400);
    }
}
