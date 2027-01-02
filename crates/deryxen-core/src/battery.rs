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
    /// Battery voltage in millivolts, when Windows reports it.
    pub voltage_mv: Option<u32>,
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
            voltage_mv: None,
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
            voltage_mv: self.voltage_mv,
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
    /// Battery voltage in millivolts, when reported.
    pub voltage_mv: Option<u32>,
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

/// One calendar day of recorded battery activity, computed from real samples.
/// Empty days keep every value as `None` so the UI can show "no data yet".
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DaySummary {
    pub has_data: bool,
    pub sample_count: u32,
    /// Total charge gained during the day, as percentage points.
    pub charged_percent: Option<u32>,
    /// Total charge lost while on battery during the day, as percentage points.
    pub used_percent: Option<u32>,
    pub charge_sessions: u32,
    pub discharge_sessions: u32,
    pub charging_secs: u64,
    pub on_battery_secs: u64,
    /// Measured seconds between samples inside the day (gaps excluded).
    pub recorded_secs: u64,
    pub energy_charged_mwh: f64,
    pub energy_discharged_mwh: f64,
    /// Average reported charging power while charging, mW.
    pub avg_charge_rate_mw: Option<f64>,
    pub avg_voltage_mv: Option<u32>,
    pub min_voltage_mv: Option<u32>,
    pub max_voltage_mv: Option<u32>,
}

/// Default maximum spacing between samples treated as continuous recording.
pub const DAY_GAP_SECS: i64 = 900;

fn signed_rate_mw(sample: &BatterySample) -> Option<i32> {
    let rate = sample.rate_mw?;
    if sample.charging {
        Some(rate.abs())
    } else if sample.discharging || sample.power_source == PowerSource::Battery {
        Some(-rate.abs())
    } else {
        Some(rate)
    }
}

/// Compute one day's real totals. Samples outside `[day_start, day_end)` are ignored.
pub fn compute_day_summary(
    samples: &[BatterySample],
    day_start: i64,
    day_end: i64,
    max_gap_secs: i64,
) -> DaySummary {
    let mut ordered: Vec<&BatterySample> = samples
        .iter()
        .filter(|s| s.timestamp >= day_start && s.timestamp < day_end)
        .collect();
    ordered.sort_by_key(|s| s.timestamp);
    let mut out = DaySummary::default();
    if ordered.is_empty() {
        return out;
    }
    out.has_data = true;
    out.sample_count = ordered.len() as u32;
    let max_gap = max_gap_secs.max(1);
    let mut charge_gain = 0.0f64;
    let mut use_loss = 0.0f64;
    let mut volt_sum = 0u64;
    let mut volt_count = 0u32;
    let mut rate_energy = 0.0f64;

    for (idx, s) in ordered.iter().enumerate() {
        if let Some(v) = s.voltage_mv {
            volt_sum += v as u64;
            volt_count += 1;
            out.min_voltage_mv = Some(out.min_voltage_mv.map_or(v, |m| m.min(v)));
            out.max_voltage_mv = Some(out.max_voltage_mv.map_or(v, |m| m.max(v)));
        }
        let prev = idx.checked_sub(1).map(|i| ordered[i]);
        let prev_charging = prev.is_some_and(|p| p.charging);
        let prev_discharging = prev.is_some_and(|p| p.discharging);
        if s.charging && (idx == 0 || !prev_charging) {
            out.charge_sessions += 1;
        }
        if s.discharging && (idx == 0 || !prev_discharging) {
            out.discharge_sessions += 1;
        }
        let Some(a) = prev else { continue };
        let gap = s.timestamp - a.timestamp;
        if gap <= 0 || gap > max_gap {
            continue;
        }
        let overlap = (s.timestamp.min(day_end) - a.timestamp.max(day_start)).max(0);
        if overlap <= 0 {
            continue;
        }
        let dt = overlap as f64;
        let frac = dt / gap as f64;
        out.recorded_secs += overlap as u64;
        if a.charging {
            out.charging_secs += overlap as u64;
            if let Some(rate) = signed_rate_mw(a) {
                let energy = rate.abs() as f64 * dt / 3600.0; // mW * s / 3600 = mWh
                out.energy_charged_mwh += energy;
                rate_energy += rate.abs() as f64 * dt;
            }
        }
        if a.power_source == PowerSource::Battery {
            out.on_battery_secs += overlap as u64;
            if let Some(rate) = signed_rate_mw(a) {
                out.energy_discharged_mwh += rate.abs() as f64 * dt / 3600.0;
            }
        }
        if let (Some(p0), Some(p1)) = (a.percent, s.percent) {
            if a.charging && p1 > p0 {
                charge_gain += (p1 - p0) as f64 * frac;
            } else if a.power_source == PowerSource::Battery && p1 < p0 {
                use_loss += (p0 - p1) as f64 * frac;
            }
        }
    }
    // Include the tail up to midnight when the next day's first sample is
    // close enough to keep the recording continuous.
    if let Some(last) = ordered.last() {
        let next_ts = samples
            .iter()
            .filter(|s| s.timestamp >= day_end)
            .map(|s| s.timestamp)
            .min();
        if let Some(next_ts) = next_ts {
            let gap = next_ts - last.timestamp;
            let overlap = (next_ts.min(day_end) - last.timestamp.max(day_start)).max(0);
            if gap > 0 && gap <= max_gap && overlap > 0 {
                let dt = overlap as f64;
                out.recorded_secs += overlap as u64;
                if last.charging {
                    out.charging_secs += overlap as u64;
                    if let Some(rate) = signed_rate_mw(last) {
                        let energy = rate.abs() as f64 * dt / 3600.0;
                        out.energy_charged_mwh += energy;
                        rate_energy += rate.abs() as f64 * dt;
                    }
                }
                if last.power_source == PowerSource::Battery {
                    out.on_battery_secs += overlap as u64;
                    if let Some(rate) = signed_rate_mw(last) {
                        out.energy_discharged_mwh += rate.abs() as f64 * dt / 3600.0;
                    }
                }
            }
        }
    }
    out.charged_percent = Some(charge_gain.round() as u32);
    out.used_percent = Some(use_loss.round() as u32);
    if out.charging_secs > 0 && rate_energy > 0.0 {
        out.avg_charge_rate_mw = Some(rate_energy / out.charging_secs as f64);
    }
    if volt_count > 0 {
        out.avg_voltage_mv = Some((volt_sum / volt_count as u64) as u32);
    }
    out
}

/// What happened at one point of a day. Gaps are periods with no Deryxen recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayEventKind {
    Charging,
    PluggedIn,
    Unplugged,
    OnBattery,
    Gap,
}

/// One row of the selected day's event timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct DayEvent {
    pub timestamp: i64,
    pub kind: DayEventKind,
    pub start_percent: Option<u8>,
    pub end_percent: Option<u8>,
    pub voltage_mv: Option<u32>,
    pub duration_secs: i64,
}

fn event_kind(sample: &BatterySample) -> Option<DayEventKind> {
    if sample.charging {
        Some(DayEventKind::Charging)
    } else {
        match sample.power_source {
            PowerSource::Ac => Some(DayEventKind::PluggedIn),
            PowerSource::Battery => Some(DayEventKind::OnBattery),
            PowerSource::Unknown => None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_day_event(
    events: &mut Vec<DayEvent>,
    kind: DayEventKind,
    start_ts: i64,
    end_ts: i64,
    start_percent: Option<u8>,
    end_percent: Option<u8>,
    volt_sum: u64,
    volt_count: u32,
) {
    events.push(DayEvent {
        timestamp: start_ts,
        kind,
        start_percent,
        end_percent,
        voltage_mv: if volt_count > 0 {
            Some((volt_sum / volt_count as u64) as u32)
        } else {
            None
        },
        duration_secs: (end_ts - start_ts).max(0),
    });
}

/// Build the selected day's event timeline from real samples: plug/unplug
/// transitions, battery segments, and gaps where Deryxen was not recording.
pub fn compute_day_events(
    samples: &[BatterySample],
    day_start: i64,
    day_end: i64,
    max_gap_secs: i64,
) -> Vec<DayEvent> {
    let mut ordered: Vec<&BatterySample> = samples
        .iter()
        .filter(|s| s.timestamp >= day_start && s.timestamp < day_end)
        .collect();
    ordered.sort_by_key(|s| s.timestamp);
    let max_gap = max_gap_secs.max(1);
    let mut events: Vec<DayEvent> = Vec::new();
    if ordered.is_empty() {
        return events;
    }

    let mut cur_kind: Option<DayEventKind> = None;
    let mut seg_start_ts = ordered[0].timestamp;
    let mut seg_start_pct = ordered[0].percent;
    let mut seg_end_pct = ordered[0].percent;
    let mut seg_volt_sum = 0u64;
    let mut seg_volt_count = 0u32;

    let start_segment = |kind: DayEventKind,
                         s: &BatterySample,
                         cur_kind: &mut Option<DayEventKind>,
                         seg_start_ts: &mut i64,
                         seg_start_pct: &mut Option<u8>,
                         seg_end_pct: &mut Option<u8>,
                         seg_volt_sum: &mut u64,
                         seg_volt_count: &mut u32| {
        *cur_kind = Some(kind);
        *seg_start_ts = s.timestamp;
        *seg_start_pct = s.percent;
        *seg_end_pct = s.percent;
        *seg_volt_sum = 0;
        *seg_volt_count = 0;
        if let Some(v) = s.voltage_mv {
            *seg_volt_sum += v as u64;
            *seg_volt_count += 1;
        }
    };
    let finish_segment = |events: &mut Vec<DayEvent>,
                          kind: Option<DayEventKind>,
                          start_ts: i64,
                          end_ts: i64,
                          start_pct: Option<u8>,
                          end_pct: Option<u8>,
                          volt_sum: u64,
                          volt_count: u32| {
        if let Some(kind) = kind {
            if end_ts > start_ts || events.is_empty() {
                push_day_event(
                    events, kind, start_ts, end_ts, start_pct, end_pct, volt_sum, volt_count,
                );
            }
        }
    };

    if let Some(kind) = event_kind(ordered[0]) {
        cur_kind = Some(kind);
        if let Some(v) = ordered[0].voltage_mv {
            seg_volt_sum += v as u64;
            seg_volt_count += 1;
        }
    }

    for i in 1..ordered.len() {
        let prev = ordered[i - 1];
        let s = ordered[i];
        let gap = s.timestamp - prev.timestamp;
        if gap > max_gap {
            finish_segment(
                &mut events,
                cur_kind,
                seg_start_ts,
                prev.timestamp,
                seg_start_pct,
                seg_end_pct,
                seg_volt_sum,
                seg_volt_count,
            );
            events.push(DayEvent {
                timestamp: prev.timestamp,
                kind: DayEventKind::Gap,
                start_percent: None,
                end_percent: None,
                voltage_mv: None,
                duration_secs: gap,
            });
            match event_kind(s) {
                Some(kind) => start_segment(
                    kind,
                    s,
                    &mut cur_kind,
                    &mut seg_start_ts,
                    &mut seg_start_pct,
                    &mut seg_end_pct,
                    &mut seg_volt_sum,
                    &mut seg_volt_count,
                ),
                None => cur_kind = None,
            }
            continue;
        }
        if let Some(next_kind) = event_kind(s).filter(|k| Some(*k) != cur_kind) {
            finish_segment(
                &mut events,
                cur_kind,
                seg_start_ts,
                s.timestamp,
                seg_start_pct,
                seg_end_pct,
                seg_volt_sum,
                seg_volt_count,
            );
            let was_ac = matches!(
                cur_kind,
                Some(DayEventKind::Charging | DayEventKind::PluggedIn)
            );
            let mut kind = next_kind;
            if kind == DayEventKind::OnBattery && was_ac {
                kind = DayEventKind::Unplugged;
            }
            start_segment(
                kind,
                s,
                &mut cur_kind,
                &mut seg_start_ts,
                &mut seg_start_pct,
                &mut seg_end_pct,
                &mut seg_volt_sum,
                &mut seg_volt_count,
            );
            continue;
        }
        seg_end_pct = s.percent;
        if let Some(v) = s.voltage_mv {
            seg_volt_sum += v as u64;
            seg_volt_count += 1;
        }
    }
    let mut last_ts = ordered.last().map(|s| s.timestamp).unwrap_or(seg_start_ts);
    // Let the final segment run past midnight when recording stays continuous
    // and the same state carries into the next day.
    if let (Some(kind), Some(last)) = (cur_kind, ordered.last()) {
        let mut prev_ts = last.timestamp;
        let mut next: Vec<&BatterySample> = samples
            .iter()
            .filter(|s| s.timestamp >= day_end && s.timestamp < day_end + 86_400)
            .collect();
        next.sort_by_key(|s| s.timestamp);
        for s in next {
            if s.timestamp - prev_ts > max_gap || event_kind(s) != Some(kind) {
                break;
            }
            prev_ts = s.timestamp;
            seg_end_pct = s.percent;
            if let Some(v) = s.voltage_mv {
                seg_volt_sum += v as u64;
                seg_volt_count += 1;
            }
        }
        last_ts = prev_ts;
    }
    finish_segment(
        &mut events,
        cur_kind,
        seg_start_ts,
        last_ts,
        seg_start_pct,
        seg_end_pct,
        seg_volt_sum,
        seg_volt_count,
    );
    events
}

/// Start of the current uninterrupted run on `source` and the level when it began.
/// Returns `None` when the live source differs or there are no matching samples.
pub fn current_power_run(
    samples: &[BatterySample],
    source: PowerSource,
) -> Option<(i64, Option<u8>)> {
    let mut ordered: Vec<&BatterySample> = samples.iter().collect();
    ordered.sort_by_key(|s| s.timestamp);
    let mut run_start: Option<(i64, Option<u8>)> = None;
    for s in ordered.iter().rev() {
        if s.power_source == source {
            run_start = Some((s.timestamp, s.percent));
        } else {
            break;
        }
    }
    run_start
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
            voltage_mv: None,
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

    #[test]
    fn day_energy_uses_true_milliwatt_hours() {
        let base = 2_000_000;
        let mut a = sample(base, Some(50), PowerSource::Ac, true);
        a.rate_mw = Some(3600);
        let mut b = sample(base + 3600, Some(60), PowerSource::Ac, true);
        b.rate_mw = Some(3600);
        let summary = compute_day_summary(&[a, b], base, base + 86_400, 3600);
        assert!(summary.has_data);
        assert_eq!(summary.charging_secs, 3600);
        assert!((summary.energy_charged_mwh - 3600.0).abs() < 0.01);
        assert!((summary.energy_discharged_mwh).abs() < 0.01);
    }

    #[test]
    fn day_summary_extends_tail_to_midnight() {
        let base = 3_000_000;
        let day_end = base + 86_400;
        let samples = vec![
            sample(day_end - 1200, Some(49), PowerSource::Ac, true),
            sample(day_end - 600, Some(50), PowerSource::Ac, true),
            sample(day_end + 60, Some(51), PowerSource::Ac, true),
        ];
        let summary = compute_day_summary(&samples, base, day_end, DAY_GAP_SECS);
        assert_eq!(summary.charging_secs, 1200);
        assert_eq!(summary.recorded_secs, 1200);
        assert_eq!(summary.charge_sessions, 1);
    }

    #[test]
    fn day_events_split_transitions_and_carry_past_midnight() {
        let base = 4_000_000;
        let day_end = base + 86_400;
        let samples = vec![
            sample(base + 100, Some(40), PowerSource::Ac, true),
            sample(base + 200, Some(41), PowerSource::Ac, false),
            sample(base + 300, Some(40), PowerSource::Battery, false),
            sample(base + 1000, Some(38), PowerSource::Battery, false),
            sample(day_end - 600, Some(35), PowerSource::Battery, false),
            sample(day_end + 60, Some(30), PowerSource::Battery, false),
        ];
        let events = compute_day_events(&samples, base, day_end, DAY_GAP_SECS);
        assert_eq!(events[0].kind, DayEventKind::Charging);
        assert_eq!(events[0].duration_secs, 100);
        assert_eq!(events[1].kind, DayEventKind::PluggedIn);
        assert_eq!(events[1].duration_secs, 100);
        assert_eq!(events[2].kind, DayEventKind::Unplugged);
        assert_eq!(events[2].duration_secs, 700);
        assert_eq!(events[3].kind, DayEventKind::Gap);
        let last = events.last().unwrap();
        assert_eq!(last.kind, DayEventKind::OnBattery);
        assert_eq!(last.timestamp, day_end - 600);
        assert_eq!(last.duration_secs, 660);
        assert!(last.timestamp + last.duration_secs > day_end);
    }

    #[test]
    fn current_power_run_tracks_trailing_ac_samples() {
        let base = 5_000_000;
        let samples = vec![
            sample(base, Some(80), PowerSource::Battery, false),
            sample(base + 60, Some(82), PowerSource::Ac, true),
            sample(base + 120, Some(84), PowerSource::Ac, true),
        ];
        assert_eq!(
            current_power_run(&samples, PowerSource::Ac),
            Some((base + 60, Some(82)))
        );
        assert_eq!(current_power_run(&samples, PowerSource::Battery), None);
    }
}
