//! Human-readable formatting helpers. All functions are pure.

use chrono::{DateTime, Local, TimeZone};

/// Format a byte count with binary units, for example `15.6 GB`.
pub fn bytes(value: u64) -> String {
    const KIB: f64 = 1024.0;
    let v = value as f64;
    if v < KIB {
        return format!("{value} B");
    }
    let units = ["KB", "MB", "GB", "TB", "PB"];
    let mut scaled = v / KIB;
    let mut unit = 0usize;
    while scaled >= KIB && unit < units.len() - 1 {
        scaled /= KIB;
        unit += 1;
    }
    if scaled >= 100.0 {
        format!("{scaled:.0} {}", units[unit])
    } else if scaled >= 10.0 {
        format!("{scaled:.1} {}", units[unit])
    } else {
        format!("{scaled:.2} {}", units[unit])
    }
}

/// Format an integer with thousands separators, for example 212,480.
pub fn count(value: u64) -> String {
    let digits = value.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Format a percentage. `None` is shown as "Unavailable" and never as 0.
pub fn percent(value: Option<f32>) -> String {
    match value {
        Some(v) => format!("{:.0}%", v.clamp(0.0, 100.0)),
        None => "Unavailable".to_string(),
    }
}

/// Format a percentage with one decimal.
pub fn percent_precise(value: f32) -> String {
    format!("{:.1}%", value.clamp(0.0, 100.0))
}

/// Format a duration in seconds as a compact `2h 14m` style string.
/// A zero duration is valid and displayed as `0m`.
pub fn duration(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        let m = seconds / 60;
        let s = seconds % 60;
        if s == 0 {
            format!("{m}m")
        } else {
            format!("{m}m {s}s")
        }
    } else {
        let h = seconds / 3600;
        let m = (seconds % 3600) / 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    }
}

/// Format screen-time milliseconds for dashboards, for example `0m`, `14m`,
/// `2h 14m`. Seconds are shown only for durations under one minute.
pub fn screen_time(ms: i64) -> String {
    let secs = ((ms.max(0) as f64) / 1000.0).round() as u64;
    if secs < 60 {
        if secs == 0 {
            "0m".to_string()
        } else {
            format!("{secs}s")
        }
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    }
}

/// Format a storage capacity in milliwatt-hours as watt-hours.
pub fn capacity_mwh(mwh: u32) -> String {
    format!("{:.1} Wh", mwh as f64 / 1000.0)
}

/// Format a charge or discharge rate. Positive means charging.
pub fn power_rate(rate_mw: Option<i32>) -> String {
    match rate_mw {
        Some(r) if r > 0 => format!("+{:.1} W", r as f64 / 1000.0),
        Some(r) if r < 0 => format!("-{:.1} W", (-r) as f64 / 1000.0),
        Some(_) => "0.0 W".to_string(),
        None => "Unavailable".to_string(),
    }
}

/// Format an epoch timestamp in local time.
pub fn timestamp(ts: i64, fmt: &str) -> String {
    match Local.timestamp_opt(ts, 0).single() {
        Some(dt) => dt.format(fmt).to_string(),
        None => "Unavailable".to_string(),
    }
}

/// Friendly local date-time, for example `20 Dec, 14:05`.
pub fn date_time(ts: i64) -> String {
    timestamp(ts, "%d %b, %H:%M")
}

/// Relative description of a recent epoch timestamp.
pub fn relative(ts: i64, now: i64) -> String {
    let delta = now.saturating_sub(ts);
    if delta < 10 {
        "just now".to_string()
    } else if delta < 60 {
        format!("{delta}s ago")
    } else if delta < 3600 {
        format!("{}m ago", delta / 60)
    } else if delta < 86400 {
        format!("{}h ago", delta / 3600)
    } else {
        format!("{}d ago", delta / 86400)
    }
}

/// Convert an epoch timestamp to a local `DateTime`.
pub fn local_datetime(ts: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(ts, 0).single()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1024), "1.00 KB");
        assert_eq!(bytes(15_600_000_000), "14.5 GB");
        assert_eq!(bytes(512 * 1024 * 1024), "512 MB");
    }

    #[test]
    fn unavailable_is_not_zero() {
        assert_eq!(percent(None), "Unavailable");
        assert_eq!(percent(Some(0.0)), "0%");
        assert_eq!(percent(Some(47.6)), "48%");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(duration(0), "0s");
        assert_eq!(duration(59), "59s");
        assert_eq!(duration(60), "1m");
        assert_eq!(duration(134), "2m 14s");
        assert_eq!(duration(8000), "2h 13m");
    }

    #[test]
    fn formats_screen_time() {
        assert_eq!(screen_time(0), "0m");
        assert_eq!(screen_time(-500), "0m");
        assert_eq!(screen_time(20_000), "20s");
        assert_eq!(screen_time(60_000), "1m");
        assert_eq!(screen_time(840_000), "14m");
        assert_eq!(screen_time(3_600_000), "1h");
        assert_eq!(screen_time(8_040_000), "2h 14m");
    }

    #[test]
    fn formats_power() {
        assert_eq!(power_rate(None), "Unavailable");
        assert_eq!(power_rate(Some(12500)), "+12.5 W");
        assert_eq!(power_rate(Some(-8000)), "-8.0 W");
        assert_eq!(power_rate(Some(0)), "0.0 W");
        assert_eq!(capacity_mwh(54000), "54.0 Wh");
    }
}
