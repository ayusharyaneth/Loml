//! User settings: JSON file in `%APPDATA%\Deryxen\settings.json`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "Dark",
            ThemeMode::Light => "Light",
            ThemeMode::System => "Follow Windows",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AutoMode {
    #[default]
    Interval,
    Threshold,
}

/// Memory areas that the cleaner can act on. Defaults are the safer areas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanAreas {
    /// Combine identical physical pages (NtSetSystemInformation class 130).
    pub combined_page_list: bool,
    /// Write modified pages to disk (SystemMemoryListInformation, cmd 3).
    pub modified_page_list: bool,
    /// Trim user-mode process working sets with EmptyWorkingSet.
    pub processes_working_set: bool,
    /// Flush the system file cache working set.
    pub system_working_set: bool,
    /// Purge the whole standby list (aggressive).
    pub standby_list: bool,
    /// Purge only priority-0 standby pages (gentle).
    pub standby_list_low_priority: bool,
}

impl Default for CleanAreas {
    fn default() -> Self {
        Self {
            combined_page_list: true,
            modified_page_list: false,
            processes_working_set: true,
            system_working_set: true,
            standby_list: false,
            standby_list_low_priority: true,
        }
    }
}

impl CleanAreas {
    /// Every area enabled.
    pub fn all() -> Self {
        Self {
            combined_page_list: true,
            modified_page_list: true,
            processes_working_set: true,
            system_working_set: true,
            standby_list: true,
            standby_list_low_priority: true,
        }
    }

    pub fn any(&self) -> bool {
        self.combined_page_list
            || self.modified_page_list
            || self.processes_working_set
            || self.system_working_set
            || self.standby_list
            || self.standby_list_low_priority
    }

    pub fn count(&self) -> usize {
        [
            self.combined_page_list,
            self.modified_page_list,
            self.processes_working_set,
            self.system_working_set,
            self.standby_list,
            self.standby_list_low_priority,
        ]
        .iter()
        .filter(|v| **v)
        .count()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanerSettings {
    pub areas: CleanAreas,
    pub auto_optimize: bool,
    pub auto_mode: AutoMode,
    /// Interval for auto optimization, in minutes.
    pub interval_minutes: u32,
    /// Trigger auto optimization when free physical memory falls below this percent.
    pub free_threshold_percent: u8,
    pub close_after_optimize: bool,
    pub run_on_low_priority: bool,
    pub notifications: bool,
    /// Process names (for example `chrome.exe`) that are never trimmed.
    pub exclusions: Vec<String>,
}

impl Default for CleanerSettings {
    fn default() -> Self {
        Self {
            areas: CleanAreas::default(),
            auto_optimize: false,
            auto_mode: AutoMode::Interval,
            interval_minutes: 60,
            free_threshold_percent: 20,
            close_after_optimize: false,
            run_on_low_priority: false,
            notifications: true,
            exclusions: default_exclusions(),
        }
    }
}

pub fn default_exclusions() -> Vec<String> {
    [
        "Deryxen.exe",
        "csrss.exe",
        "wininit.exe",
        "winlogon.exe",
        "smss.exe",
        "System",
        "Registry",
        "MemCompression",
        "MsMpEng.exe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Units for the live network speed monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpeedUnit {
    /// Bytes per second below 1 KB/s, then KB/s, then MB/s.
    #[default]
    Auto,
    /// Always show KB/s.
    KbPerSec,
    /// Always show MB/s.
    MbPerSec,
}

impl SpeedUnit {
    pub fn label(self) -> &'static str {
        match self {
            SpeedUnit::Auto => "Auto",
            SpeedUnit::KbPerSec => "KB/s",
            SpeedUnit::MbPerSec => "MB/s",
        }
    }
}

/// Live network throughput preferences. Values come from real interface
/// counters, never from repeated external speed tests.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    /// Master switch for measuring network throughput.
    pub enabled: bool,
    pub show_download: bool,
    pub show_upload: bool,
    pub unit: SpeedUnit,
    /// Poll interval in milliseconds (500 to 5000).
    pub interval_ms: u32,
    /// Show text labels (Down/Up) instead of arrows.
    pub show_labels: bool,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_download: true,
            show_upload: true,
            unit: SpeedUnit::Auto,
            interval_ms: 1000,
            show_labels: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BatterySettings {
    pub monitor: bool,
    /// How often live status is read, in seconds.
    pub poll_seconds: u32,
    /// How often a sample is stored in history, in seconds.
    pub sample_seconds: u32,
    /// Keep battery samples for this many days.
    pub retention_days: u32,
    pub low_battery_notifications: bool,
    pub low_battery_percent: u8,
    /// Design capacity entered by the user when the battery does not report it, mWh.
    pub design_capacity_mwh: Option<u32>,
    /// Unix time when the design capacity was saved, for "Saved on this PC on ...".
    pub design_capacity_saved_at: Option<i64>,
}

impl Default for BatterySettings {
    fn default() -> Self {
        Self {
            monitor: true,
            poll_seconds: 5,
            sample_seconds: 60,
            retention_days: 365,
            low_battery_notifications: true,
            low_battery_percent: 20,
            design_capacity_mwh: None,
            design_capacity_saved_at: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DriveCleanerSettings {
    pub notifications: bool,
    pub low_disk_alerts: bool,
    pub threshold_gb: u32,
    pub check_interval_minutes: u32,
    pub weekly_cache_checks: bool,
}

impl Default for DriveCleanerSettings {
    fn default() -> Self {
        Self {
            notifications: true,
            low_disk_alerts: true,
            threshold_gb: 10,
            check_interval_minutes: 60,
            weekly_cache_checks: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Check GitHub Releases at startup and about once a day.
    pub auto_check: bool,
    /// Unix timestamp of the last successful update check.
    pub last_checked: Option<i64>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            last_checked: None,
        }
    }
}

/// Digital Wellbeing: local screen-time tracking preferences.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WellbeingSettings {
    /// Count the foreground application while the user is active.
    pub enabled: bool,
    /// Input inactivity after which tracking pauses, in seconds.
    pub idle_seconds: u32,
    /// Process names (for example `chrome.exe`) that are never counted.
    pub exclusions: Vec<String>,
}

impl Default for WellbeingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            idle_seconds: 60,
            exclusions: Vec::new(),
        }
    }
}

/// What a click on the Live Memory Watcher tray icon does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MemoryWatcherClickAction {
    /// Open only the compact Memory Cleaner (Deryxen Optimizer).
    #[default]
    OpenOptimizer,
    /// Open only the full Deryxen main window.
    OpenMainWindow,
    /// Do not open any window.
    DoNothing,
}

impl MemoryWatcherClickAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenOptimizer => "Minimized Memory Optimizer",
            Self::OpenMainWindow => "Main Deryxen Window",
            Self::DoNothing => "Do Nothing",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::OpenOptimizer => "Opens only the compact memory optimizer.",
            Self::OpenMainWindow => "Opens only the full application window.",
            Self::DoNothing => "Clicking the watcher does not open any window.",
        }
    }
}

/// Compact Deryxen Optimizer preferences. The live memory reading itself is
/// kept current by the background worker.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryWatcherSettings {
    /// Keep the compact Deryxen Optimizer window on top of other windows.
    pub always_on_top: bool,
    /// What a click on the Live Memory Watcher tray icon does.
    pub click_action: MemoryWatcherClickAction,
}

/// Which live monitoring indicators appear as system tray icons. Each control
/// is independent. The defaults keep the existing Live Memory Watcher on for
/// users who upgrade from older versions. Older settings files that still
/// contain the removed `processor` field load safely: serde ignores the
/// unknown field, so the saved memory and CPU choices are kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrayMonitoringSettings {
    /// Live Memory Watcher: overall physical RAM usage percentage.
    pub memory: bool,
    /// Live CPU Usage Watcher: overall system CPU utilization percentage.
    pub cpu: bool,
}

impl Default for TrayMonitoringSettings {
    fn default() -> Self {
        Self {
            memory: true,
            cpu: false,
        }
    }
}

impl TrayMonitoringSettings {
    pub fn any_enabled(&self) -> bool {
        self.memory || self.cpu
    }

    pub fn count(&self) -> usize {
        usize::from(self.memory) + usize::from(self.cpu)
    }
}

/// Dashboard layout for the Overview tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DashboardSettings {
    /// Ordered list of enabled dashboard block identifiers.
    pub blocks: Vec<String>,
}

impl Default for DashboardSettings {
    fn default() -> Self {
        Self {
            blocks: default_dashboard_blocks(),
        }
    }
}

/// All dashboard block identifiers that Deryxen can show.
pub const DASHBOARD_BLOCKS: &[&str] = &[
    "system_overview",
    "memory",
    "cpu",
    "storage",
    "battery",
    "quick_actions",
    "memory_cleaner",
    "drive_cleaner",
    "system_info",
];

/// Default Overview layout. Matches the Overview design grid.
pub fn default_dashboard_blocks() -> Vec<String> {
    vec![
        "system_overview".to_string(),
        "memory".to_string(),
        "cpu".to_string(),
        "battery".to_string(),
        "storage".to_string(),
        "quick_actions".to_string(),
        "memory_cleaner".to_string(),
        "drive_cleaner".to_string(),
        "system_info".to_string(),
    ]
}

/// Default layout used before the Overview redesign. Settings that still hold
/// exactly this list move to the new default layout once.
const LEGACY_DEFAULT_BLOCKS: [&str; 6] = [
    "system_overview",
    "memory",
    "cpu",
    "storage",
    "battery",
    "quick_actions",
];

/// Human-readable name for a dashboard block.
pub fn dashboard_block_name(id: &str) -> &'static str {
    match id {
        "system_overview" => "System Overview",
        "memory" => "Memory Usage",
        "cpu" => "CPU Usage",
        "storage" => "Storage Overview",
        "battery" => "Battery Status",
        "quick_actions" => "Quick Actions",
        "memory_cleaner" => "Memory Cleaner",
        "drive_cleaner" => "Drive Cleaner",
        "system_info" => "System Information",
        _ => "Unknown block",
    }
}

/// Short description for the Add Block dialog.
pub fn dashboard_block_description(id: &str) -> &'static str {
    match id {
        "system_overview" => "Device and operating system information.",
        "memory" => "Live physical RAM utilization.",
        "cpu" => "Live CPU utilization.",
        "storage" => "Drive capacity and utilization.",
        "battery" => "Battery percentage and charging state.",
        "quick_actions" => "Shortcuts to frequently used features.",
        "memory_cleaner" => "Memory Cleaner shortcut and status.",
        "drive_cleaner" => "Drive Cleaner shortcut and status.",
        "system_info" => "Additional hardware and system details.",
        _ => "",
    }
}

/// Time unit for the automatic memory optimization interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum IntervalUnit {
    #[default]
    Minutes,
    Hours,
}

impl IntervalUnit {
    pub fn label(self) -> &'static str {
        match self {
            IntervalUnit::Minutes => "Minutes",
            IntervalUnit::Hours => "Hours",
        }
    }
}

/// Smallest and largest accepted automatic optimization interval, in minutes.
pub const MIN_AUTO_INTERVAL_MINUTES: u32 = 5;
pub const MAX_AUTO_INTERVAL_MINUTES: u32 = 1440;

/// Automatic scheduled memory optimization settings. The scheduler runs in
/// the existing background worker while Deryxen stays open in the background.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoMemorySettings {
    pub enabled: bool,
    pub value: u32,
    pub unit: IntervalUnit,
}

impl Default for AutoMemorySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            value: 1,
            unit: IntervalUnit::Hours,
        }
    }
}

impl AutoMemorySettings {
    /// Configured interval in minutes. Callers validate before using it.
    pub fn interval_minutes(&self) -> u32 {
        match self.unit {
            IntervalUnit::Minutes => self.value,
            IntervalUnit::Hours => self.value.saturating_mul(60),
        }
    }

    pub fn interval_seconds(&self) -> u64 {
        u64::from(self.interval_minutes()) * 60
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_auto_interval(self.value, self.unit)
    }

    /// Replace an invalid stored interval with safe defaults so a hand-edited
    /// file cannot schedule excessively frequent optimizations.
    pub fn sanitize(&mut self) {
        if self.validate().is_err() {
            let defaults = Self::default();
            self.value = defaults.value;
            self.unit = defaults.unit;
        }
    }
}

/// Check a numeric interval value with its unit. Returns a clear message when
/// the interval is outside the accepted range.
pub fn validate_auto_interval(value: u32, unit: IntervalUnit) -> Result<(), String> {
    let minutes = match unit {
        IntervalUnit::Minutes => value,
        IntervalUnit::Hours => value.saturating_mul(60),
    };
    if minutes < MIN_AUTO_INTERVAL_MINUTES {
        return Err(match unit {
            IntervalUnit::Minutes => {
                format!("The interval must be at least {MIN_AUTO_INTERVAL_MINUTES} minutes.")
            }
            IntervalUnit::Hours => "The interval must be at least 1 hour (60 minutes).".to_string(),
        });
    }
    if minutes > MAX_AUTO_INTERVAL_MINUTES {
        return Err(match unit {
            IntervalUnit::Minutes => format!(
                "The interval must be at most {MAX_AUTO_INTERVAL_MINUTES} minutes (24 hours)."
            ),
            IntervalUnit::Hours => "The interval must be at most 24 hours.".to_string(),
        });
    }
    Ok(())
}

/// Parse and validate the custom interval text field. Rejects empty, zero,
/// negative, fractional and out-of-range values instead of replacing them.
pub fn parse_auto_interval(text: &str, unit: IntervalUnit) -> Result<u32, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Enter a number for the interval.".to_string());
    }
    if !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Err("Enter a whole number with no sign, spaces or decimal point.".to_string());
    }
    let value: u32 = trimmed
        .parse()
        .map_err(|_| "That number is too large. Enter a smaller whole number.".to_string())?;
    validate_auto_interval(value, unit)?;
    Ok(value)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub theme: ThemeMode,
    pub always_on_top: bool,
    pub run_at_startup: bool,
    pub hotkey: String,
    pub cleaner: CleanerSettings,
    pub battery: BatterySettings,
    pub updates: UpdateSettings,
    pub drive_cleaner: DriveCleanerSettings,
    pub network: NetworkSettings,
    pub wellbeing: WellbeingSettings,
    pub memory_watcher: MemoryWatcherSettings,
    pub tray_monitoring: TrayMonitoringSettings,
    pub auto_memory: AutoMemorySettings,
    pub dashboard: DashboardSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            theme: ThemeMode::Dark,
            always_on_top: false,
            run_at_startup: false,
            hotkey: "Ctrl+Alt+M".to_string(),
            cleaner: CleanerSettings::default(),
            battery: BatterySettings::default(),
            updates: UpdateSettings::default(),
            drive_cleaner: DriveCleanerSettings::default(),
            network: NetworkSettings::default(),
            wellbeing: WellbeingSettings::default(),
            memory_watcher: MemoryWatcherSettings::default(),
            tray_monitoring: TrayMonitoringSettings::default(),
            auto_memory: AutoMemorySettings::default(),
            dashboard: DashboardSettings::default(),
        }
    }
}

impl Settings {
    /// Load settings. A missing or broken file gives defaults and never blocks startup.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(mut s) => {
                    s.sanitize();
                    (s, None)
                }
                Err(e) => {
                    let backup = path.with_extension("json.bak");
                    let _ = std::fs::copy(path, backup);
                    (
                        Settings::default(),
                        Some(format!(
                            "Settings file could not be read ({e}). Defaults were loaded and the old file was kept as settings.json.bak."
                        )),
                    )
                }
            },
            Err(_) => (Settings::default(), None),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    /// Clamp values so that a hand-edited or old file cannot hurt the app.
    pub fn sanitize(&mut self) {
        self.schema_version = 1;
        if self.hotkey.trim().is_empty() {
            self.hotkey = "Ctrl+Alt+M".to_string();
        }
        self.cleaner.interval_minutes = self.cleaner.interval_minutes.clamp(5, 1440);
        self.cleaner.free_threshold_percent = self.cleaner.free_threshold_percent.clamp(5, 80);
        self.network.interval_ms = self.network.interval_ms.clamp(500, 5000);
        self.battery.poll_seconds = self.battery.poll_seconds.clamp(2, 60);
        self.battery.sample_seconds = self.battery.sample_seconds.clamp(15, 3600);
        self.battery.retention_days = self.battery.retention_days.clamp(1, 3650);
        self.battery.low_battery_percent = self.battery.low_battery_percent.clamp(5, 50);
        match self.battery.design_capacity_mwh {
            Some(mwh) if (1_000..=1_000_000).contains(&mwh) => {}
            _ => {
                self.battery.design_capacity_mwh = None;
                self.battery.design_capacity_saved_at = None;
            }
        }
        self.drive_cleaner.threshold_gb = self.drive_cleaner.threshold_gb.clamp(1, 500);
        self.drive_cleaner.check_interval_minutes =
            self.drive_cleaner.check_interval_minutes.clamp(5, 1440);
        if matches!(self.updates.last_checked, Some(ts) if ts <= 0) {
            self.updates.last_checked = None;
        }
        self.auto_memory.sanitize();
        // Keep only known dashboard blocks, drop duplicates, fall back to the
        // default layout when nothing valid remains.
        let mut seen = std::collections::HashSet::new();
        let mut cleaned: Vec<String> = self
            .dashboard
            .blocks
            .iter()
            .filter(|id| DASHBOARD_BLOCKS.contains(&id.as_str()))
            .filter(|id| seen.insert((*id).clone()))
            .cloned()
            .collect();
        if cleaned.is_empty() || cleaned.iter().map(String::as_str).eq(LEGACY_DEFAULT_BLOCKS) {
            cleaned = default_dashboard_blocks();
        }
        self.dashboard.blocks = cleaned;
        self.wellbeing.idle_seconds = self.wellbeing.idle_seconds.clamp(15, 600);
        self.wellbeing.exclusions = self
            .wellbeing
            .exclusions
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self.cleaner.exclusions = self
            .cleaner
            .exclusions
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
}

/// Default global hotkey for Optimize Memory.
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+M";

/// Keys that Deryxen can register as the main key of a global hotkey.
pub const HOTKEY_KEYS: &[&str] = &[
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
    "F21",
    "F22",
    "F23",
    "F24",
    "Space",
    "Tab",
    "Enter",
    "Insert",
    "Delete",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Up",
    "Down",
    "Left",
    "Right",
    "Comma",
    "Period",
    "Slash",
    "Semicolon",
    "Quote",
    "OpenBracket",
    "CloseBracket",
    "Backslash",
    "Minus",
    "Equals",
    "Backtick",
];

/// True when `key` is a main key that Deryxen can register.
pub fn is_hotkey_key(key: &str) -> bool {
    HOTKEY_KEYS.contains(&key)
}

/// A parsed hotkey such as `Ctrl+Alt+M`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeySpec {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// One of [`HOTKEY_KEYS`], for example `M`, `F12`, `Space` or `Comma`.
    pub key: String,
}

impl HotkeySpec {
    pub fn normalized(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.win {
            parts.push("Win".to_string());
        }
        parts.push(self.key.clone());
        parts.join("+")
    }

    /// Text with spaces around the plus signs, for example `Ctrl + Alt + M`.
    pub fn display(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.win {
            parts.push("Win");
        }
        parts.push(&self.key);
        parts.join(" + ")
    }
}

/// Check a hotkey before Deryxen tries to register it.
pub fn validate_hotkey(spec: &HotkeySpec) -> Result<(), String> {
    if !spec.ctrl && !spec.alt && !spec.shift && !spec.win {
        return Err("Add at least one modifier: Ctrl, Alt, Shift or Win.".to_string());
    }
    if !is_hotkey_key(&spec.key) {
        return Err(format!(
            "Deryxen cannot use \"{}\" as a global shortcut key.",
            spec.key
        ));
    }
    Ok(())
}

/// Build a hotkey from a recorded key press and its modifiers.
pub fn hotkey_from_key(
    key: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
) -> Result<HotkeySpec, String> {
    let spec = HotkeySpec {
        ctrl,
        alt,
        shift,
        win,
        key: key.to_string(),
    };
    validate_hotkey(&spec)?;
    Ok(spec)
}

/// Parse a hotkey string. Requires at least one modifier and one key.
pub fn parse_hotkey(text: &str) -> Option<HotkeySpec> {
    let mut spec = HotkeySpec {
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
        key: String::new(),
    };
    let mut saw_key = false;
    for raw in text.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => spec.ctrl = true,
            "alt" => spec.alt = true,
            "shift" => spec.shift = true,
            "win" | "super" | "meta" => spec.win = true,
            other => {
                if saw_key {
                    return None;
                }
                let key = match other {
                    "space" => "Space".to_string(),
                    "tab" => "Tab".to_string(),
                    "enter" | "return" => "Enter".to_string(),
                    "insert" => "Insert".to_string(),
                    "delete" | "del" => "Delete".to_string(),
                    "home" => "Home".to_string(),
                    "end" => "End".to_string(),
                    "pageup" => "PageUp".to_string(),
                    "pagedown" => "PageDown".to_string(),
                    "up" | "arrowup" => "Up".to_string(),
                    "down" | "arrowdown" => "Down".to_string(),
                    "left" | "arrowleft" => "Left".to_string(),
                    "right" | "arrowright" => "Right".to_string(),
                    "," | "comma" => "Comma".to_string(),
                    "." | "period" => "Period".to_string(),
                    "/" | "slash" => "Slash".to_string(),
                    ";" | "semicolon" => "Semicolon".to_string(),
                    "'" | "quote" => "Quote".to_string(),
                    "[" | "openbracket" | "bracketleft" => "OpenBracket".to_string(),
                    "]" | "closebracket" | "bracketright" => "CloseBracket".to_string(),
                    "\\" | "backslash" => "Backslash".to_string(),
                    "-" | "minus" => "Minus".to_string(),
                    "=" | "equals" | "equal" => "Equals".to_string(),
                    "`" | "backtick" | "backquote" => "Backtick".to_string(),
                    s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                        s.to_ascii_uppercase()
                    }
                    s if s.starts_with('f') && s.len() <= 3 => {
                        let n: u32 = s[1..].parse().ok()?;
                        if (1..=24).contains(&n) {
                            format!("F{n}")
                        } else {
                            return None;
                        }
                    }
                    _ => return None,
                };
                spec.key = key;
                saw_key = true;
            }
        }
    }
    if !saw_key || !(spec.ctrl || spec.alt || spec.shift || spec.win) {
        return None;
    }
    Some(spec)
}

/// File name (lowercase) for an exclusion comparison. Accepts both slash styles.
pub fn process_key(path_or_name: &str) -> String {
    path_or_name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path_or_name)
        .to_ascii_lowercase()
}

/// True when `name` is in the exclusion list (case-insensitive, with or without `.exe`).
pub fn is_excluded(name: &str, exclusions: &[String]) -> bool {
    let target = process_key(name);
    let target_stem = target.strip_suffix(".exe").unwrap_or(&target);
    exclusions.iter().any(|e| {
        let key = process_key(e);
        let stem = key.strip_suffix(".exe").unwrap_or(&key);
        key == target || stem == target_stem
    })
}

/// Resolve app data paths: settings in roaming app data, database in local app data.
#[derive(Clone, Debug)]
pub struct AppPaths {
    pub settings_file: PathBuf,
    pub data_dir: PathBuf,
    pub database_file: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        let roaming = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        let local = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        let config_dir = roaming.join("Deryxen");
        let data_dir = local.join("Deryxen");
        Self {
            settings_file: config_dir.join("settings.json"),
            database_file: data_dir.join("battery.db"),
            log_dir: data_dir.join("logs"),
            data_dir,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_safe_and_valid() {
        let s = Settings::default();
        assert!(s.cleaner.areas.combined_page_list);
        assert!(s.cleaner.areas.processes_working_set);
        assert!(!s.cleaner.areas.standby_list);
        assert_eq!(s.hotkey, "Ctrl+Alt+M");
        assert_eq!(s.schema_version, 1);
    }

    #[test]
    fn broken_file_falls_back_to_defaults() {
        let dir = std::env::temp_dir().join(format!("deryxen-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        std::fs::write(&file, "{ not json").unwrap();
        let (s, warning) = Settings::load(&file);
        assert!(warning.is_some());
        assert_eq!(s, Settings::default());
        assert!(dir.join("settings.json.bak").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("deryxen-test-save-{}", std::process::id()));
        let file = dir.join("settings.json");
        let mut s = Settings {
            theme: ThemeMode::Light,
            ..Default::default()
        };
        s.network.interval_ms = 50; // must be clamped
        s.cleaner.areas.standby_list = true;
        s.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert_eq!(loaded.network.interval_ms, 500);
        assert!(loaded.cleaner.areas.standby_list);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn hotkey_parsing() {
        let h = parse_hotkey("Ctrl+Alt+M").unwrap();
        assert!(h.ctrl && h.alt && !h.shift && !h.win);
        assert_eq!(h.key, "M");
        assert_eq!(h.normalized(), "Ctrl+Alt+M");
        assert_eq!(parse_hotkey("shift + win + f12").unwrap().key, "F12");
        assert_eq!(parse_hotkey("ctrl+shift+space").unwrap().key, "Space");
        assert!(parse_hotkey("M").is_none());
        assert!(parse_hotkey("Ctrl+Alt").is_none());
        assert!(parse_hotkey("Ctrl+Alt+F25").is_none());
    }

    #[test]
    fn hotkey_capture_and_validation() {
        let spec = hotkey_from_key("M", true, false, true, false).unwrap();
        assert_eq!(spec.normalized(), "Ctrl+Shift+M");
        assert_eq!(spec.display(), "Ctrl + Shift + M");
        assert_eq!(parse_hotkey(&spec.normalized()).unwrap(), spec);
        assert_eq!(parse_hotkey("Ctrl+Shift+M").unwrap(), spec);

        // One and only one main key, with at least one modifier.
        assert!(hotkey_from_key("M", false, false, false, false).is_err());
        assert!(hotkey_from_key("Ctrl", true, false, false, false).is_err());
        assert!(hotkey_from_key("MediaPlayPause", true, false, false, false).is_err());

        let win_alt = hotkey_from_key("Space", false, true, false, true).unwrap();
        assert_eq!(win_alt.normalized(), "Alt+Win+Space");

        for key in HOTKEY_KEYS {
            let spec = hotkey_from_key(key, true, true, false, false).unwrap();
            assert!(validate_hotkey(&spec).is_ok());
            assert_eq!(parse_hotkey(&spec.normalized()).unwrap(), spec);
        }

        // Punctuation and arrows parse back to the canonical key names.
        assert_eq!(parse_hotkey("Ctrl+, ").unwrap().key, "Comma");
        assert_eq!(parse_hotkey("Ctrl+Shift+/ ").unwrap().key, "Slash");
        assert_eq!(parse_hotkey("Alt+Up").unwrap().key, "Up");
        assert!(parse_hotkey("Ctrl+Ctrl").is_none());
        assert!(parse_hotkey("Ctrl+Shift+M+N").is_none());
    }

    #[test]
    fn update_preferences_persist_and_old_files_get_defaults() {
        let s = Settings::default();
        assert!(s.updates.auto_check);
        assert_eq!(s.updates.last_checked, None);

        // A settings file from before the updates section loads with defaults.
        let old = r#"{"theme":"light","hotkey":"Ctrl+Alt+M"}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.theme, ThemeMode::Light);
        assert!(parsed.updates.auto_check);

        let dir = std::env::temp_dir().join(format!("deryxen-test-upd-{}", std::process::id()));
        let file = dir.join("settings.json");
        let mut saved = Settings::default();
        saved.updates.auto_check = false;
        saved.updates.last_checked = Some(1_800_000_000);
        saved.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        assert!(!loaded.updates.auto_check);
        assert_eq!(loaded.updates.last_checked, Some(1_800_000_000));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_dock_and_wireless_entries_are_ignored_without_touching_other_settings() {
        // A settings file from before the dock and wireless removal keeps its
        // unrelated values and loads without errors.
        let old = r#"{"theme":"light","cleaner":{"auto_optimize":true},"dock":{"enabled":true,"pinned":[{"name":"Notepad","path":"notepad.exe"}]},"wireless":{"enabled":true},"network":{"enabled":false,"show_in_dock":true}}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.theme, ThemeMode::Light);
        assert!(parsed.cleaner.auto_optimize);
        assert!(!parsed.network.enabled);
        assert_eq!(parsed.network.interval_ms, 1000);
        assert_eq!(parsed.network.unit, SpeedUnit::Auto);
        // Saving writes only the current fields.
        let json = serde_json::to_string(&parsed).unwrap();
        assert!(!json.contains("\"dock\""));
        assert!(!json.contains("\"wireless\""));
    }

    #[test]
    fn network_preferences_persist_and_clamp() {
        let mut s = Settings::default();
        assert!(s.network.enabled);
        assert!(s.network.show_download && s.network.show_upload);
        assert_eq!(s.network.interval_ms, 1000);
        assert_eq!(s.network.unit, SpeedUnit::Auto);

        s.network.interval_ms = 50;
        s.network.show_upload = false;
        s.network.unit = SpeedUnit::MbPerSec;
        s.network.show_labels = true;

        let dir = std::env::temp_dir().join(format!("deryxen-test-network-{}", std::process::id()));
        let file = dir.join("settings.json");
        s.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        assert_eq!(loaded.network.interval_ms, 500);
        assert!(!loaded.network.show_upload);
        assert_eq!(loaded.network.unit, SpeedUnit::MbPerSec);
        assert!(loaded.network.show_labels);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wellbeing_preferences_persist_and_clamp() {
        let mut s = Settings::default();
        assert!(s.wellbeing.enabled);
        assert_eq!(s.wellbeing.idle_seconds, 60);
        assert!(s.wellbeing.exclusions.is_empty());

        s.wellbeing.enabled = false;
        s.wellbeing.idle_seconds = 1;
        s.wellbeing.exclusions = vec!["  chrome.exe ".into(), "".into(), "steam.exe".into()];
        let dir =
            std::env::temp_dir().join(format!("deryxen-test-wellbeing-{}", std::process::id()));
        let file = dir.join("settings.json");
        s.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        assert!(!loaded.wellbeing.enabled);
        assert_eq!(loaded.wellbeing.idle_seconds, 15);
        assert_eq!(loaded.wellbeing.exclusions, vec!["chrome.exe", "steam.exe"]);
        std::fs::remove_dir_all(&dir).unwrap();

        // A settings file from before Digital Wellbeing gets safe defaults.
        let old = r#"{"theme":"dark"}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert!(parsed.wellbeing.enabled);
        assert_eq!(parsed.wellbeing.idle_seconds, 60);
    }

    #[test]
    fn memory_watcher_preferences_persist_without_tray_fields() {
        let mut s = Settings::default();
        assert!(!s.memory_watcher.always_on_top);

        let dir = std::env::temp_dir().join(format!("deryxen-test-watcher-{}", std::process::id()));
        let file = dir.join("settings.json");
        s.memory_watcher.always_on_top = true;
        s.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        assert!(loaded.memory_watcher.always_on_top);
        let json = std::fs::read_to_string(&file).unwrap();
        for removed in [
            "display_mode",
            "tray_single_click",
            "tray_double_click",
            "tray_right_click",
            "tray_style",
            "close_to_tray",
            "start_minimized",
        ] {
            assert!(!json.contains(removed), "removed field {removed} was saved");
        }
        std::fs::remove_dir_all(&dir).unwrap();

        // Older settings files get defaults and ignore the removed tray fields.
        let old = r#"{"theme":"dark"}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.memory_watcher, MemoryWatcherSettings::default());

        let old_tray = r#"{"theme":"light","close_to_tray":true,"start_minimized":true,"memory_watcher":{"enabled":true,"auto_start":true,"refresh_seconds":2,"display_mode":"percentage","tray_single_click":"open_main_window","tray_double_click":"open_optimizer","tray_right_click":"do_nothing","always_on_top":true}}"#;
        let parsed: Settings = serde_json::from_str(old_tray).unwrap();
        assert_eq!(parsed.theme, ThemeMode::Light);
        assert!(parsed.memory_watcher.always_on_top);
        let json = serde_json::to_string(&parsed).unwrap();
        assert!(!json.contains("display_mode"));
        assert!(!json.contains("tray_single_click"));
        assert!(!json.contains("close_to_tray"));
        assert!(!json.contains("start_minimized"));
    }

    #[test]
    fn tray_monitoring_defaults_and_all_four_combinations_persist() {
        // Existing users keep the Live Memory Watcher only.
        let defaults = Settings::default();
        assert!(defaults.tray_monitoring.memory);
        assert!(!defaults.tray_monitoring.cpu);
        let old = r#"{"theme":"dark"}"#;
        let migrated: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(migrated.tray_monitoring, TrayMonitoringSettings::default());

        let dir = std::env::temp_dir().join(format!("deryxen-test-tray-{}", std::process::id()));
        let file = dir.join("settings.json");
        let mut seen = 0usize;
        for memory in [false, true] {
            for cpu in [false, true] {
                let mut s = Settings::default();
                s.tray_monitoring = TrayMonitoringSettings { memory, cpu };
                assert_eq!(
                    s.tray_monitoring.count(),
                    usize::from(memory) + usize::from(cpu)
                );
                assert_eq!(s.tray_monitoring.any_enabled(), memory || cpu);
                s.save(&file).unwrap();
                let (loaded, warning) = Settings::load(&file);
                assert!(warning.is_none());
                assert_eq!(loaded.tray_monitoring.memory, memory);
                assert_eq!(loaded.tray_monitoring.cpu, cpu);
                seen += 1;
            }
        }
        assert_eq!(seen, 4);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_with_removed_processor_watcher_keep_memory_and_cpu_choices() {
        // A v2.14 settings file may contain the removed `processor` field.
        // Loading it must keep the saved Memory and CPU choices and drop the
        // obsolete field from the next save.
        let legacy = r#"{"tray_monitoring":{"memory":false,"cpu":true,"processor":true}}"#;
        let loaded: Settings = serde_json::from_str(legacy).unwrap();
        assert!(!loaded.tray_monitoring.memory);
        assert!(loaded.tray_monitoring.cpu);
        let saved = serde_json::to_string(&loaded).unwrap();
        assert!(!saved.contains("processor"));

        let legacy = r#"{"tray_monitoring":{"memory":false,"cpu":false,"processor":true}}"#;
        let loaded: Settings = serde_json::from_str(legacy).unwrap();
        assert!(!loaded.tray_monitoring.memory);
        assert!(!loaded.tray_monitoring.cpu);
        assert_eq!(loaded.tray_monitoring.count(), 0);
    }

    #[test]
    fn auto_memory_interval_presets_and_custom_values() {
        // Presets: 5 minutes, 30 minutes, 1 hour, 2 hours.
        for (value, unit, minutes) in [
            (5, IntervalUnit::Minutes, 5),
            (30, IntervalUnit::Minutes, 30),
            (1, IntervalUnit::Hours, 60),
            (2, IntervalUnit::Hours, 120),
        ] {
            assert_eq!(parse_auto_interval(&value.to_string(), unit), Ok(value));
            let settings = AutoMemorySettings {
                enabled: true,
                value,
                unit,
            };
            assert_eq!(settings.interval_minutes(), minutes);
            assert_eq!(settings.interval_seconds(), u64::from(minutes) * 60);
        }
        // Custom intervals in both units.
        assert_eq!(parse_auto_interval("15", IntervalUnit::Minutes), Ok(15));
        assert_eq!(parse_auto_interval("45", IntervalUnit::Minutes), Ok(45));
        assert_eq!(parse_auto_interval("3", IntervalUnit::Hours), Ok(3));
        assert_eq!(parse_auto_interval("6", IntervalUnit::Hours), Ok(6));
        assert_eq!(parse_auto_interval("1440", IntervalUnit::Minutes), Ok(1440));
        assert_eq!(parse_auto_interval("24", IntervalUnit::Hours), Ok(24));
        assert_eq!(parse_auto_interval(" 15 ", IntervalUnit::Minutes), Ok(15));
    }

    #[test]
    fn auto_memory_rejects_empty_zero_negative_and_out_of_range_values() {
        for text in ["", "   ", "0", "-5", "-1", "1.5", "abc", "1e3", "0x10"] {
            assert!(
                parse_auto_interval(text, IntervalUnit::Minutes).is_err(),
                "minutes input {text:?} must be rejected"
            );
            assert!(
                parse_auto_interval(text, IntervalUnit::Hours).is_err(),
                "hours input {text:?} must be rejected"
            );
        }
        // Minimum and maximum boundaries.
        assert!(parse_auto_interval("4", IntervalUnit::Minutes).is_err());
        assert!(parse_auto_interval("1441", IntervalUnit::Minutes).is_err());
        assert!(parse_auto_interval("25", IntervalUnit::Hours).is_err());
        assert!(parse_auto_interval("999999999999", IntervalUnit::Minutes).is_err());
        // Messages are clear and name the real limit.
        let err = parse_auto_interval("3", IntervalUnit::Minutes).unwrap_err();
        assert!(err.contains("at least 5 minutes"));
        let err = parse_auto_interval("48", IntervalUnit::Hours).unwrap_err();
        assert!(err.contains("at most 24 hours"));
        let err = parse_auto_interval("", IntervalUnit::Minutes).unwrap_err();
        assert!(err.contains("Enter a number"));
    }

    #[test]
    fn auto_memory_settings_persist_and_migrate_safely() {
        let defaults = Settings::default();
        assert!(!defaults.auto_memory.enabled);
        assert_eq!(defaults.auto_memory.interval_minutes(), 60);
        // Older settings files get the safe defaults.
        let old = r#"{"theme":"dark"}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.auto_memory, AutoMemorySettings::default());

        let dir = std::env::temp_dir().join(format!("deryxen-test-auto-{}", std::process::id()));
        let file = dir.join("settings.json");
        let mut s = Settings::default();
        s.auto_memory = AutoMemorySettings {
            enabled: true,
            value: 15,
            unit: IntervalUnit::Minutes,
        };
        s.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        assert!(loaded.auto_memory.enabled);
        assert_eq!(loaded.auto_memory.value, 15);
        assert_eq!(loaded.auto_memory.unit, IntervalUnit::Minutes);
        assert_eq!(loaded.auto_memory.interval_seconds(), 900);

        // Invalid stored values are replaced with safe defaults on load.
        s.auto_memory.value = 0;
        s.save(&file).unwrap();
        let (loaded, _) = Settings::load(&file);
        assert_eq!(loaded.auto_memory.value, 1);
        assert_eq!(loaded.auto_memory.unit, IntervalUnit::Hours);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exclusions_match_names() {
        let list = default_exclusions();
        assert!(is_excluded("chrome.exe", &["Chrome.exe".into()]));
        assert!(is_excluded(
            r"C:\Program Files\Chrome\chrome.exe",
            &["chrome".into()]
        ));
        assert!(!is_excluded("notepad.exe", &list));
        assert!(is_excluded(r"C:\Windows\System32\csrss.exe", &list));
    }
}
