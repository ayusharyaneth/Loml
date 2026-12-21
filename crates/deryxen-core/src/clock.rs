//! Dock date and time formatting. Pure logic with tests; the Windows locale
//! check is passed in so the same code runs on every platform.

use chrono::{Datelike, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

/// Time format choice for the dock clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimeFormat {
    /// Follow the Windows regional 12-hour or 24-hour setting.
    #[default]
    System,
    /// 12-hour clock with AM/PM.
    Hour12,
    /// 24-hour clock.
    Hour24,
}

impl TimeFormat {
    pub fn label(self) -> &'static str {
        match self {
            TimeFormat::System => "System",
            TimeFormat::Hour12 => "12-hour",
            TimeFormat::Hour24 => "24-hour",
        }
    }
}

/// Date style shown in the dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DateFormat {
    /// Weekday, day, month and year, for example `Monday, 21 December 2026`.
    #[default]
    Long,
    /// Day, month and year, for example `21 December 2026`.
    Medium,
    /// Short day, month and year, for example `21 Dec 2026`.
    Short,
    /// ISO date, for example `2026-12-21`.
    Iso,
}

impl DateFormat {
    pub const ALL: [DateFormat; 4] = [
        DateFormat::Long,
        DateFormat::Medium,
        DateFormat::Short,
        DateFormat::Iso,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DateFormat::Long => "Long",
            DateFormat::Medium => "Medium",
            DateFormat::Short => "Short",
            DateFormat::Iso => "ISO",
        }
    }
}

/// Formatted clock pieces. `None` means the user hid that part.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ClockText {
    pub time: Option<String>,
    pub date: Option<String>,
}

impl ClockText {
    pub fn is_empty(&self) -> bool {
        self.time.is_none() && self.date.is_none()
    }
}

/// Format the date part only.
pub fn format_date(now: NaiveDateTime, format: DateFormat) -> String {
    match format {
        DateFormat::Long => format!(
            "{}, {} {}",
            now.format("%A"),
            now.day(),
            now.format("%B %Y")
        ),
        DateFormat::Medium => format!("{} {}", now.day(), now.format("%B %Y")),
        DateFormat::Short => format!("{} {}", now.day(), now.format("%b %Y")),
        DateFormat::Iso => now.format("%Y-%m-%d").to_string(),
    }
}

/// Format the time part only.
pub fn format_time(
    now: NaiveDateTime,
    format: TimeFormat,
    system_uses_24_hour: bool,
    show_seconds: bool,
) -> String {
    let use_24 = match format {
        TimeFormat::System => system_uses_24_hour,
        TimeFormat::Hour12 => false,
        TimeFormat::Hour24 => true,
    };
    if use_24 {
        if show_seconds {
            format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second())
        } else {
            format!("{:02}:{:02}", now.hour(), now.minute())
        }
    } else {
        let hour = now.hour() % 12;
        let hour = if hour == 0 { 12 } else { hour };
        let suffix = if now.hour() < 12 { "AM" } else { "PM" };
        if show_seconds {
            format!(
                "{}:{:02}:{:02} {}",
                hour,
                now.minute(),
                now.second(),
                suffix
            )
        } else {
            format!("{}:{:02} {}", hour, now.minute(), suffix)
        }
    }
}

/// Format both pieces according to the dock preferences. Date and time can be
/// hidden independently.
pub fn format_clock(
    now: NaiveDateTime,
    date_format: DateFormat,
    time_format: TimeFormat,
    system_uses_24_hour: bool,
    show_date: bool,
    show_time: bool,
    show_seconds: bool,
) -> ClockText {
    ClockText {
        time: show_time.then(|| format_time(now, time_format, system_uses_24_hour, show_seconds)),
        date: show_date.then(|| format_date(now, date_format)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn sample() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 21)
            .unwrap()
            .and_hms_opt(13, 5, 9)
            .unwrap()
    }

    #[test]
    fn date_formats_change_presentation() {
        let now = sample();
        assert_eq!(
            format_date(now, DateFormat::Long),
            "Monday, 21 December 2026"
        );
        assert_eq!(format_date(now, DateFormat::Medium), "21 December 2026");
        assert_eq!(format_date(now, DateFormat::Short), "21 Dec 2026");
        assert_eq!(format_date(now, DateFormat::Iso), "2026-12-21");
    }

    #[test]
    fn time_formats_support_12h_24h_system_and_seconds() {
        let now = sample();
        assert_eq!(format_time(now, TimeFormat::Hour24, false, false), "13:05");
        assert_eq!(format_time(now, TimeFormat::System, true, false), "13:05");
        assert_eq!(format_time(now, TimeFormat::Hour12, true, false), "1:05 PM");
        assert_eq!(
            format_time(now, TimeFormat::Hour24, false, true),
            "13:05:09"
        );
        assert_eq!(
            format_time(now, TimeFormat::Hour12, true, true),
            "1:05:09 PM"
        );

        let midnight = NaiveDate::from_ymd_opt(2026, 1, 2)
            .unwrap()
            .and_hms_opt(0, 7, 3)
            .unwrap();
        assert_eq!(
            format_time(midnight, TimeFormat::Hour12, false, false),
            "12:07 AM"
        );
        assert_eq!(
            format_time(midnight, TimeFormat::Hour24, false, false),
            "00:07"
        );
    }

    #[test]
    fn date_and_time_can_be_hidden_independently() {
        let now = sample();
        let both = format_clock(
            now,
            DateFormat::Iso,
            TimeFormat::Hour24,
            true,
            true,
            true,
            false,
        );
        assert_eq!(both.time.as_deref(), Some("13:05"));
        assert_eq!(both.date.as_deref(), Some("2026-12-21"));

        let time_only = format_clock(
            now,
            DateFormat::Iso,
            TimeFormat::Hour24,
            true,
            false,
            true,
            false,
        );
        assert!(time_only.time.is_some());
        assert!(time_only.date.is_none());

        let date_only = format_clock(
            now,
            DateFormat::Iso,
            TimeFormat::Hour24,
            true,
            true,
            false,
            false,
        );
        assert!(date_only.time.is_none());
        assert_eq!(date_only.date.as_deref(), Some("2026-12-21"));

        let hidden = format_clock(
            now,
            DateFormat::Iso,
            TimeFormat::Hour24,
            true,
            false,
            false,
            false,
        );
        assert!(hidden.is_empty());
    }
}
