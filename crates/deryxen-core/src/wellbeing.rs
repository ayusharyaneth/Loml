//! Digital Wellbeing: foreground application and idle-time tracking.
//!
//! On Windows the foreground window belongs to one process. Deryxen reads the
//! process image path and the last input time, then a small state machine turns
//! those samples into usage segments. Segments never overlap, never include
//! sleep gaps and are split at local midnight before they reach the database.
//! On other platforms the reader returns no app so tests can run on Linux.

use crate::settings::is_excluded;
use chrono::TimeZone;
use serde::{Deserialize, Serialize};

/// Information about one application, taken from the real process image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    /// Lowercase executable file name, for example `chrome.exe`.
    pub key: String,
    /// Display name without the `.exe` suffix.
    pub name: String,
    /// Full executable path when Windows allows reading it.
    pub path: Option<String>,
}

/// One moment of observation: the foreground app and how long the user has
/// been away from mouse and keyboard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForegroundState {
    pub app: Option<AppInfo>,
    /// Milliseconds since the last mouse or keyboard input.
    pub idle_ms: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackerConfig {
    /// Input inactivity after which tracking stops, in milliseconds.
    pub idle_ms: u32,
    /// A tick gap longer than this is sleep, resume or a stall and is not counted.
    pub max_gap_ms: i64,
}

impl Default for TrackerConfig {
    fn default() -> Self {
        Self {
            idle_ms: 60_000,
            max_gap_ms: 5_000,
        }
    }
}

/// A continuous interval where one app was in the foreground.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageSegment {
    pub app: AppInfo,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// Processes that are part of Windows itself or the lock screen. They are never
/// counted as application usage.
const SYSTEM_APPS: &[&str] = &[
    "deryxen.exe",
    "system",
    "system idle process",
    "registry",
    "memcompression",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "winlogon.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "lockapp.exe",
    "logonui.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "textinputhost.exe",
    "backgroundtaskhost.exe",
    "msmpeng.exe",
];

/// Build an [`AppInfo`] from a full executable path.
pub fn app_from_path(path: &str) -> AppInfo {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let key = file.to_ascii_lowercase();
    let name = if key.ends_with(".exe") {
        file[..file.len() - 4].to_string()
    } else {
        file.to_string()
    };
    AppInfo {
        key,
        name,
        path: Some(path.to_string()),
    }
}

/// True when the app should be counted for this user.
pub fn is_trackable(app: &AppInfo, exclusions: &[String]) -> bool {
    if SYSTEM_APPS.contains(&app.key.as_str()) {
        return false;
    }
    !is_excluded(&app.key, exclusions)
}

/// Turn tracker samples into non-overlapping active usage segments.
#[derive(Default)]
pub struct UsageTracker {
    current: Option<ActiveApp>,
    last_tick_ms: Option<i64>,
    previous_idle: bool,
}

#[derive(Clone, Debug)]
struct ActiveApp {
    app: AppInfo,
    start_ms: i64,
    end_ms: i64,
}

impl UsageTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one sample. `now_ms` is the local wall clock in epoch milliseconds.
    /// Returns any segment that just ended.
    pub fn update(
        &mut self,
        now_ms: i64,
        state: &ForegroundState,
        cfg: &TrackerConfig,
        exclusions: &[String],
    ) -> Vec<UsageSegment> {
        let mut out = Vec::new();
        let trackable = state.app.as_ref().filter(|a| is_trackable(a, exclusions));
        let idle = state.idle_ms >= cfg.idle_ms;
        let active = if idle { None } else { trackable };

        let Some(last) = self.last_tick_ms else {
            if let Some(app) = active {
                self.current = Some(ActiveApp {
                    app: app.clone(),
                    start_ms: now_ms,
                    end_ms: now_ms,
                });
            }
            self.last_tick_ms = Some(now_ms);
            self.previous_idle = idle;
            return out;
        };

        let gap = now_ms - last;
        if gap < 0 {
            // The wall clock moved backwards (for example a time sync). Drop the
            // anchor and start again; never count negative time.
            self.close_current(&mut out);
            if let Some(app) = active {
                self.current = Some(ActiveApp {
                    app: app.clone(),
                    start_ms: now_ms,
                    end_ms: now_ms,
                });
            }
            self.last_tick_ms = Some(now_ms);
            self.previous_idle = idle;
            return out;
        }

        if gap > cfg.max_gap_ms {
            // Sleep, hibernate, lock transition or a stalled worker: never count
            // the gap. Continue from now when the same or another app is active.
            self.close_current(&mut out);
            if let Some(app) = active {
                self.current = Some(ActiveApp {
                    app: app.clone(),
                    start_ms: now_ms,
                    end_ms: now_ms,
                });
            }
            self.last_tick_ms = Some(now_ms);
            self.previous_idle = idle;
            return out;
        }

        if gap > 0 {
            match active {
                Some(app) => {
                    let same = self
                        .current
                        .as_ref()
                        .is_some_and(|cur| cur.app.key == app.key);
                    if same {
                        if let Some(cur) = self.current.as_mut() {
                            cur.end_ms = now_ms;
                            if cur.app.path.is_none() {
                                cur.app.path = app.path.clone();
                            }
                        }
                    } else {
                        // Close the old app at the previous tick and credit the
                        // interval up to now to the newly observed app.
                        self.close_current(&mut out);
                        let start = if self.previous_idle {
                            // Coming back from idle: the last input time is known.
                            (now_ms - state.idle_ms as i64).clamp(last, now_ms)
                        } else {
                            last
                        };
                        self.current = Some(ActiveApp {
                            app: app.clone(),
                            start_ms: start,
                            end_ms: now_ms,
                        });
                    }
                }
                None => {
                    // Idle, lock screen, Deryxen, system process or exclusion.
                    self.close_current(&mut out);
                }
            }
        }

        self.last_tick_ms = Some(now_ms);
        self.previous_idle = idle;
        out
    }

    /// Emit the current in-progress segment and keep counting the same app from
    /// `now_ms`. Called periodically so a crash or power loss loses little data.
    pub fn flush(&mut self, now_ms: i64) -> Vec<UsageSegment> {
        let mut out = Vec::new();
        if let Some(cur) = self.current.take() {
            if cur.end_ms > cur.start_ms {
                out.push(UsageSegment {
                    app: cur.app.clone(),
                    start_ms: cur.start_ms,
                    end_ms: cur.end_ms,
                });
            }
            self.current = Some(ActiveApp {
                app: cur.app,
                start_ms: now_ms,
                end_ms: now_ms,
            });
            self.last_tick_ms = Some(now_ms);
        }
        out
    }

    /// Flush and clear all state, for example when tracking is turned off or
    /// Deryxen shuts down.
    pub fn stop(&mut self, now_ms: i64) -> Vec<UsageSegment> {
        let mut out = Vec::new();
        self.close_current(&mut out);
        self.last_tick_ms = None;
        self.previous_idle = false;
        let _ = now_ms;
        out
    }

    fn close_current(&mut self, out: &mut Vec<UsageSegment>) {
        if let Some(cur) = self.current.take() {
            if cur.end_ms > cur.start_ms {
                out.push(UsageSegment {
                    app: cur.app,
                    start_ms: cur.start_ms,
                    end_ms: cur.end_ms,
                });
            }
        }
    }
}

/// Split an interval at local midnight of the given time zone. The result uses
/// local dates (`YYYY-MM-DD`) so time zone changes and day transitions stay safe.
pub fn split_interval_by_day<Tz: TimeZone>(
    start_ms: i64,
    end_ms: i64,
    tz: &Tz,
) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    if end_ms <= start_ms {
        return out;
    }
    let mut cursor = start_ms;
    // Guard against a broken time zone producing an endless loop.
    for _ in 0..4096 {
        if cursor >= end_ms {
            break;
        }
        let Some(dt) = tz.timestamp_millis_opt(cursor).single() else {
            break;
        };
        let day = dt.date_naive();
        let next_day = day.succ_opt().unwrap_or(day);
        let boundary = tz
            .from_local_datetime(&next_day.and_hms_opt(0, 0, 0).expect("valid midnight"))
            .earliest()
            .map(|d| d.timestamp_millis())
            .filter(|m| *m > cursor)
            .unwrap_or(cursor + 86_400_000);
        let seg_end = boundary.min(end_ms);
        let duration = seg_end - cursor;
        if duration > 0 {
            out.push((day.format("%Y-%m-%d").to_string(), duration));
        }
        cursor = seg_end;
    }
    out
}

/// Local date string for an epoch millisecond timestamp.
pub fn local_day_string(ms: i64) -> Option<String> {
    use chrono::Local;
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.date_naive().format("%Y-%m-%d").to_string())
}

/// Read the current foreground app and idle time. Returns an empty state on
/// non-Windows builds and whenever Windows cannot report a process.
pub fn read_foreground_state() -> ForegroundState {
    #[cfg(windows)]
    {
        imp::read_foreground_state()
    }
    #[cfg(not(windows))]
    {
        ForegroundState::default()
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    pub fn read_foreground_state() -> ForegroundState {
        let idle_ms = unsafe {
            let mut info = LASTINPUTINFO {
                cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            if GetLastInputInfo(&mut info) != 0 {
                GetTickCount().wrapping_sub(info.dwTime)
            } else {
                0
            }
        };
        ForegroundState {
            app: foreground_app(),
            idle_ms,
        }
    }

    fn foreground_app() -> Option<AppInfo> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                // No foreground window: lock screen, secure desktop or transition.
                return None;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == GetCurrentProcessId() {
                return None;
            }
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                // Protected or inaccessible process. Skip it instead of guessing.
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(handle);
            if ok == 0 || len == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            if path.is_empty() {
                return None;
            }
            Some(app_from_path(&path))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, Utc};

    fn app(name: &str) -> AppInfo {
        app_from_path(&format!("C:\\Apps\\{name}"))
    }

    fn active(name: &str) -> ForegroundState {
        ForegroundState {
            app: Some(app(name)),
            idle_ms: 0,
        }
    }

    #[test]
    fn executable_path_becomes_app_identity() {
        let info = app_from_path(r"C:\Program Files\Google\Chrome\Application\Chrome.EXE");
        assert_eq!(info.key, "chrome.exe");
        assert_eq!(info.name, "Chrome");
        assert_eq!(
            info.path.as_deref(),
            Some(r"C:\Program Files\Google\Chrome\Application\Chrome.EXE")
        );
    }

    #[test]
    fn system_and_excluded_apps_are_not_tracked() {
        assert!(!is_trackable(&app("deryxen.exe"), &[]));
        assert!(!is_trackable(&app("explorer.exe"), &[]));
        assert!(!is_trackable(&app("LockApp.exe"), &[]));
        assert!(is_trackable(&app("notepad.exe"), &[]));
        assert!(!is_trackable(
            &app("chrome.exe"),
            &["Chrome.exe".to_string()]
        ));
    }

    #[test]
    fn same_app_accumulates_without_overlap() {
        let cfg = TrackerConfig::default();
        let mut tracker = UsageTracker::new();
        let mut out = tracker.update(1_000, &active("notepad.exe"), &cfg, &[]);
        assert!(out.is_empty());
        out = tracker.update(2_000, &active("notepad.exe"), &cfg, &[]);
        assert!(out.is_empty());
        let out = tracker.flush(2_000);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].start_ms, 1_000);
        assert_eq!(out[0].end_ms, 2_000);
        assert_eq!(out[0].app.key, "notepad.exe");
    }

    #[test]
    fn switching_apps_closes_the_old_segment() {
        let cfg = TrackerConfig::default();
        let mut tracker = UsageTracker::new();
        tracker.update(1_000, &active("notepad.exe"), &cfg, &[]);
        tracker.update(2_000, &active("notepad.exe"), &cfg, &[]);
        let out = tracker.update(3_000, &active("code.exe"), &cfg, &[]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].app.key, "notepad.exe");
        assert_eq!(out[0].start_ms, 1_000);
        assert_eq!(out[0].end_ms, 2_000);
        let out = tracker.update(4_000, &active("code.exe"), &cfg, &[]);
        assert!(out.is_empty());
        let out = tracker.stop(4_000);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].app.key, "code.exe");
        assert_eq!(out[0].start_ms, 2_000);
        assert_eq!(out[0].end_ms, 4_000);
        // No overlap: old ends where the new starts.
        assert_eq!(out[0].start_ms, 2_000);
    }

    #[test]
    fn idle_periods_are_not_counted() {
        let cfg = TrackerConfig {
            idle_ms: 60_000,
            max_gap_ms: 5_000,
        };
        let mut tracker = UsageTracker::new();
        tracker.update(1_000, &active("notepad.exe"), &cfg, &[]);
        tracker.update(2_000, &active("notepad.exe"), &cfg, &[]);
        // User is away: idle time reaches the threshold.
        let away = ForegroundState {
            app: Some(app("notepad.exe")),
            idle_ms: 61_000,
        };
        let out = tracker.update(3_000, &away, &cfg, &[]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].end_ms, 2_000);
        // Still away: nothing new is counted.
        let out = tracker.update(4_000, &away, &cfg, &[]);
        assert!(out.is_empty());
        let out = tracker.update(9_000, &away, &cfg, &[]);
        assert!(out.is_empty());
        // User returns: counting resumes from the last input time.
        let back = ForegroundState {
            app: Some(app("notepad.exe")),
            idle_ms: 200,
        };
        tracker.update(10_000, &back, &cfg, &[]);
        let out = tracker.stop(10_000);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].start_ms, 9_800);
        assert_eq!(out[0].end_ms, 10_000);
    }

    #[test]
    fn sleep_gap_is_never_counted() {
        let cfg = TrackerConfig::default();
        let mut tracker = UsageTracker::new();
        tracker.update(1_000, &active("notepad.exe"), &cfg, &[]);
        tracker.update(2_000, &active("notepad.exe"), &cfg, &[]);
        // System sleeps for an hour.
        let out = tracker.update(3_602_000, &active("notepad.exe"), &cfg, &[]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].start_ms, 1_000);
        assert_eq!(out[0].end_ms, 2_000);
        let out = tracker.flush(3_602_000);
        assert!(out.is_empty());
        let out = tracker.stop(3_603_000);
        assert!(out.is_empty());
    }

    #[test]
    fn lock_screen_and_missing_process_stop_counting() {
        let cfg = TrackerConfig::default();
        let mut tracker = UsageTracker::new();
        tracker.update(1_000, &active("notepad.exe"), &cfg, &[]);
        tracker.update(2_000, &active("notepad.exe"), &cfg, &[]);
        // Lock screen: no foreground app is reported.
        let out = tracker.update(5_000, &ForegroundState::default(), &cfg, &[]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].end_ms, 2_000);
        // Excluded app is treated the same as no app.
        tracker.update(
            10_000,
            &active("chrome.exe"),
            &cfg,
            &["chrome.exe".to_string()],
        );
        let out = tracker.update(
            11_000,
            &active("chrome.exe"),
            &cfg,
            &["chrome.exe".to_string()],
        );
        assert!(out.is_empty());
    }

    #[test]
    fn backwards_clock_change_does_not_create_negative_time() {
        let cfg = TrackerConfig::default();
        let mut tracker = UsageTracker::new();
        tracker.update(10_000, &active("notepad.exe"), &cfg, &[]);
        let out = tracker.update(5_000, &active("notepad.exe"), &cfg, &[]);
        assert!(out.is_empty());
        // Time counts again only from the new clock value, never negative.
        let out = tracker.update(6_000, &active("notepad.exe"), &cfg, &[]);
        assert!(out.is_empty());
        let out = tracker.stop(6_000);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].start_ms, 5_000);
        assert_eq!(out[0].end_ms, 6_000);
    }

    #[test]
    fn interval_split_at_local_midnight() {
        let utc = FixedOffset::east_opt(0).unwrap();
        let midnight = 86_400_000i64;
        let parts = split_interval_by_day(midnight - 10_000, midnight + 20_000, &utc);
        assert_eq!(
            parts,
            vec![
                ("1970-01-01".to_string(), 10_000),
                ("1970-01-02".to_string(), 20_000)
            ]
        );

        // A 49 hour interval touches three days and keeps the exact total.
        let start = midnight + 3_600_000;
        let end = start + 49 * 3_600_000;
        let parts = split_interval_by_day(start, end, &utc);
        assert_eq!(parts.len(), 3);
        let total: i64 = parts.iter().map(|(_, ms)| ms).sum();
        assert_eq!(total, end - start);
        assert_eq!(parts[0].0, "1970-01-02");
        assert_eq!(parts[2].0, "1970-01-04");

        // Empty and reversed intervals give nothing.
        assert!(split_interval_by_day(1_000, 1_000, &utc).is_empty());
        assert!(split_interval_by_day(2_000, 1_000, &utc).is_empty());
    }

    #[test]
    fn local_day_string_matches_local_date() {
        let ms = Utc::now().timestamp_millis();
        let expected = chrono::Local
            .timestamp_millis_opt(ms)
            .single()
            .unwrap()
            .date_naive()
            .format("%Y-%m-%d")
            .to_string();
        assert_eq!(local_day_string(ms).unwrap(), expected);
    }
}
