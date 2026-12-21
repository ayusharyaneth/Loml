//! User settings: JSON file in `%APPDATA%\Deryxen\settings.json`.

use crate::clock::{DateFormat, TimeFormat};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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

/// An app pinned to the dock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedApp {
    pub name: String,
    /// Executable or shortcut path. `%SystemRoot%` style variables are expanded at use.
    pub path: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional PNG/JPEG/ICO icon. When empty the executable icon is used.
    #[serde(default)]
    pub icon_path: Option<String>,
}

impl PinnedApp {
    pub fn new(name: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            path: path.into(),
            args: Vec::new(),
            icon_path: None,
        }
    }
}

pub fn default_pinned() -> Vec<PinnedApp> {
    vec![
        PinnedApp::new("File Explorer", r"%SystemRoot%\explorer.exe"),
        PinnedApp::new("Notepad", r"%SystemRoot%\System32\notepad.exe"),
        PinnedApp::new("Paint", r"%SystemRoot%\System32\mspaint.exe"),
        PinnedApp::new("Calculator", r"%SystemRoot%\System32\calc.exe"),
        PinnedApp::new("Task Manager", r"%SystemRoot%\System32\Taskmgr.exe"),
    ]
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

/// How the download and upload readings are arranged in the dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpeedLayout {
    /// Both readings on one line.
    #[default]
    Inline,
    /// Download above upload.
    Stacked,
}

impl SpeedLayout {
    pub fn label(self) -> &'static str {
        match self {
            SpeedLayout::Inline => "Inline",
            SpeedLayout::Stacked => "Stacked",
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
    /// Show the live speed indicator in the dock.
    pub show_in_dock: bool,
    pub show_download: bool,
    pub show_upload: bool,
    pub unit: SpeedUnit,
    /// Poll interval in milliseconds (500 to 5000).
    pub interval_ms: u32,
    pub layout: SpeedLayout,
    /// Show text labels (Down/Up) instead of arrows.
    pub show_labels: bool,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_in_dock: true,
            show_download: true,
            show_upload: true,
            unit: SpeedUnit::Auto,
            interval_ms: 1000,
            layout: SpeedLayout::Inline,
            show_labels: false,
        }
    }
}

/// A dock component on the right side of the bar. The order is user-editable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockComponent {
    Wireless,
    Network,
    Tray,
    Memory,
    Battery,
    Clock,
}

impl DockComponent {
    /// Default left-to-right order: battery sits between the Date/Time section
    /// and the Memory Usage indicator, and the tray button sits immediately
    /// left of the Memory Cleaner ring.
    pub const ALL: [DockComponent; 6] = [
        DockComponent::Wireless,
        DockComponent::Network,
        DockComponent::Tray,
        DockComponent::Memory,
        DockComponent::Battery,
        DockComponent::Clock,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DockComponent::Wireless => "Wireless devices",
            DockComponent::Network => "Network speed",
            DockComponent::Tray => "System tray button",
            DockComponent::Memory => "Memory Cleaner",
            DockComponent::Battery => "Laptop battery",
            DockComponent::Clock => "Date & time",
        }
    }
}

pub fn default_dock_components() -> Vec<DockComponent> {
    DockComponent::ALL.to_vec()
}

/// Visual style of the dock's laptop battery indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BatteryIndicatorStyle {
    #[default]
    Standard,
    CompactPercent,
    PercentOnly,
    IconOnly,
    IconAndPercent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockSettings {
    pub enabled: bool,
    pub auto_hide: bool,
    pub always_on_top: bool,
    /// Icon tile size in logical pixels (32 to 72).
    pub icon_size: u32,
    /// Show windows that are running but not pinned.
    pub show_running: bool,
    /// Show the circular memory usage / Memory Cleaner ring on the dock.
    pub show_memory: bool,
    /// Show the local time on the dock.
    pub show_clock: bool,
    /// Show the local date on the dock.
    pub show_date: bool,
    pub time_format: TimeFormat,
    pub date_format: DateFormat,
    /// Include seconds in the clock (12-hour and 24-hour formats).
    pub show_seconds: bool,
    /// Show the laptop battery indicator in the dock.
    pub show_battery: bool,
    pub battery_show_percent: bool,
    pub battery_show_status: bool,
    pub battery_show_time: bool,
    pub battery_show_icon: bool,
    /// Visual style of the battery indicator.
    pub battery_style: BatteryIndicatorStyle,
    /// Gap between dock components in logical pixels (4 to 24).
    pub spacing: u32,
    /// Show the button that opens the Windows notification area.
    pub show_tray_button: bool,
    /// Left-to-right order of dock components on the right side of the bar.
    pub component_order: Vec<DockComponent>,
    pub pinned: Vec<PinnedApp>,
}

impl Default for DockSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_hide: false,
            always_on_top: true,
            icon_size: 46,
            show_running: true,
            show_memory: true,
            show_clock: true,
            show_date: true,
            time_format: TimeFormat::System,
            date_format: DateFormat::Long,
            show_seconds: false,
            show_battery: true,
            battery_show_percent: true,
            battery_show_status: true,
            battery_show_time: false,
            battery_show_icon: true,
            battery_style: BatteryIndicatorStyle::Standard,
            spacing: 10,
            show_tray_button: true,
            component_order: default_dock_components(),
            pinned: default_pinned(),
        }
    }
}

impl DockSettings {
    /// True when the component is enabled by its own visibility preference.
    /// The wireless and network components also depend on their master switches.
    pub fn component_enabled(
        &self,
        component: DockComponent,
        wireless: &WirelessSettings,
        network: &NetworkSettings,
    ) -> bool {
        match component {
            DockComponent::Wireless => wireless.enabled && wireless.show_in_dock,
            DockComponent::Network => network.enabled && network.show_in_dock,
            DockComponent::Tray => self.show_tray_button,
            DockComponent::Memory => self.show_memory,
            DockComponent::Battery => self.show_battery,
            DockComponent::Clock => self.show_clock || self.show_date,
        }
    }

    /// Reset the visibility, order, clock, battery and network options of the
    /// dock components. Pinned apps and dock behavior stay untouched.
    pub fn reset_components(&mut self) {
        let defaults = DockSettings::default();
        self.show_memory = defaults.show_memory;
        self.show_clock = defaults.show_clock;
        self.show_date = defaults.show_date;
        self.time_format = defaults.time_format;
        self.date_format = defaults.date_format;
        self.show_seconds = defaults.show_seconds;
        self.show_battery = defaults.show_battery;
        self.battery_show_percent = defaults.battery_show_percent;
        self.battery_show_status = defaults.battery_show_status;
        self.battery_show_time = defaults.battery_show_time;
        self.battery_show_icon = defaults.battery_show_icon;
        self.battery_style = defaults.battery_style;
        self.spacing = defaults.spacing;
        self.show_tray_button = defaults.show_tray_button;
        self.component_order = defaults.component_order;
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
        }
    }
}

/// Wireless device battery monitoring preferences. Stored separately from the
/// cleaner settings so the two features never share state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WirelessSettings {
    /// Master switch for wireless device monitoring.
    pub enabled: bool,
    /// Show device battery indicators in the dock, left of the memory ring.
    pub show_in_dock: bool,
    /// Device polling interval, in seconds.
    pub poll_seconds: u32,
    pub show_percentages: bool,
    pub show_charging: bool,
    /// Show the device name next to the icon when space allows.
    pub show_device_labels: bool,
    /// Hide devices that expose no battery channel.
    pub hide_unsupported: bool,
    pub notifications: bool,
    pub low_battery_percent: u8,
    /// Minimum time between repeated low-battery alerts for one device, in minutes.
    pub notify_cooldown_minutes: u32,
    pub record_history: bool,
    /// Keep wireless history for this many days.
    pub history_retention_days: u32,
    /// Devices hidden everywhere (dashboard and dock).
    pub hidden_devices: Vec<String>,
    /// Devices shown in the dashboard but hidden in the dock.
    pub dock_hidden_devices: Vec<String>,
    /// Per-device local display names (device id to name).
    pub custom_names: BTreeMap<String, String>,
}

impl Default for WirelessSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_in_dock: true,
            poll_seconds: 15,
            show_percentages: true,
            show_charging: true,
            show_device_labels: false,
            hide_unsupported: false,
            notifications: true,
            low_battery_percent: 20,
            notify_cooldown_minutes: 60,
            record_history: true,
            history_retention_days: 90,
            hidden_devices: Vec::new(),
            dock_hidden_devices: Vec::new(),
            custom_names: BTreeMap::new(),
        }
    }
}

impl WirelessSettings {
    /// Preferred display name for a device id: the user's local rename, else `None`.
    pub fn custom_name(&self, device_id: &str) -> Option<&str> {
        self.custom_names
            .get(device_id)
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub theme: ThemeMode,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub always_on_top: bool,
    pub run_at_startup: bool,
    pub hotkey: String,
    pub cleaner: CleanerSettings,
    pub dock: DockSettings,
    pub battery: BatterySettings,
    pub updates: UpdateSettings,
    pub drive_cleaner: DriveCleanerSettings,
    pub wireless: WirelessSettings,
    pub network: NetworkSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            theme: ThemeMode::Dark,
            start_minimized: false,
            close_to_tray: true,
            always_on_top: false,
            run_at_startup: false,
            hotkey: "Ctrl+Alt+M".to_string(),
            cleaner: CleanerSettings::default(),
            dock: DockSettings::default(),
            battery: BatterySettings::default(),
            updates: UpdateSettings::default(),
            drive_cleaner: DriveCleanerSettings::default(),
            wireless: WirelessSettings::default(),
            network: NetworkSettings::default(),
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
        self.dock.icon_size = self.dock.icon_size.clamp(32, 72);
        let mut order: Vec<DockComponent> = Vec::with_capacity(DockComponent::ALL.len());
        for component in &self.dock.component_order {
            if !order.contains(component) {
                order.push(*component);
            }
        }
        for component in DockComponent::ALL {
            if !order.contains(&component) {
                order.push(component);
            }
        }
        self.dock.component_order = order;
        self.network.interval_ms = self.network.interval_ms.clamp(500, 5000);
        self.battery.poll_seconds = self.battery.poll_seconds.clamp(2, 60);
        self.battery.sample_seconds = self.battery.sample_seconds.clamp(15, 3600);
        self.battery.retention_days = self.battery.retention_days.clamp(1, 3650);
        self.battery.low_battery_percent = self.battery.low_battery_percent.clamp(5, 50);
        self.drive_cleaner.threshold_gb = self.drive_cleaner.threshold_gb.clamp(1, 500);
        self.drive_cleaner.check_interval_minutes =
            self.drive_cleaner.check_interval_minutes.clamp(5, 1440);
        self.wireless.poll_seconds = self.wireless.poll_seconds.clamp(5, 300);
        self.wireless.low_battery_percent = self.wireless.low_battery_percent.clamp(5, 50);
        self.wireless.notify_cooldown_minutes =
            self.wireless.notify_cooldown_minutes.clamp(1, 1440);
        self.wireless.history_retention_days = self.wireless.history_retention_days.clamp(1, 3650);
        self.wireless.custom_names = self
            .wireless
            .custom_names
            .iter()
            .map(|(k, v)| (k.clone(), v.trim().to_string()))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        self.wireless.hidden_devices = self
            .wireless
            .hidden_devices
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self.wireless.hidden_devices.dedup();
        self.wireless.dock_hidden_devices = self
            .wireless
            .dock_hidden_devices
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self.wireless.dock_hidden_devices.dedup();
        if matches!(self.updates.last_checked, Some(ts) if ts <= 0) {
            self.updates.last_checked = None;
        }
        for app in &mut self.dock.pinned {
            app.name = app.name.trim().to_string();
            app.path = app.path.trim().to_string();
        }
        self.dock.pinned.retain(|a| !a.path.is_empty());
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

/// Expand `%VAR%` references using the process environment.
pub fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            match std::env::var(name).ok().or_else(|| default_env_var(name)) {
                Some(value) => out.push_str(&value),
                None => {
                    out.push('%');
                    out.push_str(name);
                    out.push('%');
                }
            }
            rest = &after[end + 1..];
        } else {
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Standard Windows locations used when the variable is not in the environment.
/// This keeps path handling and tests consistent on non-Windows hosts.
fn default_env_var(name: &str) -> Option<String> {
    match name.to_ascii_lowercase().as_str() {
        "systemroot" | "windir" => Some(r"C:\Windows".to_string()),
        "systemdrive" => Some(r"C:".to_string()),
        "programfiles" => Some(r"C:\Program Files".to_string()),
        "programfiles(x86)" => Some(r"C:\Program Files (x86)".to_string()),
        "programdata" => Some(r"C:\ProgramData".to_string()),
        "public" => Some(r"C:\Users\Public".to_string()),
        _ => None,
    }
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
        assert!(s.dock.enabled);
        assert_eq!(s.hotkey, "Ctrl+Alt+M");
        assert!(!s.dock.pinned.is_empty());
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
        s.dock.icon_size = 999; // must be clamped
        s.cleaner.areas.standby_list = true;
        s.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert_eq!(loaded.dock.icon_size, 72);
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
    fn wireless_preferences_persist_separately_and_old_files_get_defaults() {
        // Defaults are on, dock indicators on, and cleaner settings stay intact.
        let mut s = Settings::default();
        assert!(s.wireless.enabled);
        assert!(s.wireless.show_in_dock);
        assert_eq!(s.wireless.poll_seconds, 15);
        assert_eq!(s.wireless.low_battery_percent, 20);
        assert!(s.wireless.notifications);
        assert!(s.wireless.record_history);
        assert_eq!(s.wireless.history_retention_days, 90);

        // A settings file from before the wireless category loads with defaults.
        let old = r#"{"theme":"dark","cleaner":{"auto_optimize":true}}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert!(parsed.wireless.enabled);
        assert!(parsed.cleaner.auto_optimize);

        // Out-of-range wireless values are clamped on load.
        s.wireless.poll_seconds = 1;
        s.wireless.low_battery_percent = 99;
        s.wireless.notify_cooldown_minutes = 0;
        s.wireless.history_retention_days = 0;
        s.wireless.hidden_devices = vec![" logi:unit:AA ".into(), "".into(), "logi:unit:AA".into()];
        s.wireless.custom_names.insert("x".into(), "  ".into());
        s.wireless
            .custom_names
            .insert("logi:unit:AA".into(), " Work Mouse ".into());
        s.wireless.show_device_labels = true;
        s.wireless.dock_hidden_devices = vec!["razer:0290".into()];

        let dir =
            std::env::temp_dir().join(format!("deryxen-test-wireless-{}", std::process::id()));
        let file = dir.join("settings.json");
        s.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        assert_eq!(loaded.wireless.poll_seconds, 5);
        assert_eq!(loaded.wireless.low_battery_percent, 50);
        assert_eq!(loaded.wireless.notify_cooldown_minutes, 1);
        assert_eq!(loaded.wireless.history_retention_days, 1);
        assert_eq!(
            loaded.wireless.hidden_devices,
            vec!["logi:unit:AA".to_string()]
        );
        assert_eq!(
            loaded.wireless.custom_name("logi:unit:AA"),
            Some("Work Mouse")
        );
        assert_eq!(loaded.wireless.custom_name("x"), None);
        assert!(loaded.wireless.show_device_labels);
        assert_eq!(
            loaded.wireless.dock_hidden_devices,
            vec!["razer:0290".to_string()]
        );
        // Cleaner settings were not touched by wireless preferences.
        assert_eq!(loaded.cleaner, s.cleaner);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dock_component_and_network_preferences_persist_and_clamp() {
        use crate::clock::{DateFormat, TimeFormat};

        let mut s = Settings::default();
        assert_eq!(s.dock.component_order, DockComponent::ALL.to_vec());
        assert!(s.dock.show_clock && s.dock.show_date);
        assert!(s.dock.show_battery && s.dock.show_tray_button);
        assert!(s.dock.battery_show_percent && s.dock.battery_show_status);
        assert!(s.network.enabled && s.network.show_in_dock);
        assert!(s.network.show_download && s.network.show_upload);
        assert_eq!(s.network.interval_ms, 1000);
        assert_eq!(s.network.unit, SpeedUnit::Auto);

        // A settings file from before these sections loads with defaults.
        let old = r#"{"theme":"dark"}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.dock.component_order, DockComponent::ALL.to_vec());
        assert!(parsed.dock.show_date);
        assert!(parsed.network.enabled);

        s.dock.show_date = false;
        s.dock.show_seconds = true;
        s.dock.time_format = TimeFormat::Hour12;
        s.dock.date_format = DateFormat::Iso;
        s.dock.component_order = vec![
            DockComponent::Clock,
            DockComponent::Clock,
            DockComponent::Battery,
        ];
        s.network.interval_ms = 50;
        s.network.show_upload = false;
        s.network.unit = SpeedUnit::MbPerSec;
        s.network.layout = SpeedLayout::Stacked;
        s.network.show_labels = true;

        let dir =
            std::env::temp_dir().join(format!("deryxen-test-dockcomp-{}", std::process::id()));
        let file = dir.join("settings.json");
        s.save(&file).unwrap();
        let (loaded, warning) = Settings::load(&file);
        assert!(warning.is_none());
        // Duplicates are removed and missing components are appended.
        assert_eq!(loaded.dock.component_order[0], DockComponent::Clock);
        assert_eq!(loaded.dock.component_order[1], DockComponent::Battery);
        assert_eq!(loaded.dock.component_order.len(), DockComponent::ALL.len());
        assert_eq!(
            loaded
                .dock
                .component_order
                .iter()
                .filter(|c| **c == DockComponent::Clock)
                .count(),
            1
        );
        assert!(!loaded.dock.show_date);
        assert!(loaded.dock.show_seconds);
        assert_eq!(loaded.dock.time_format, TimeFormat::Hour12);
        assert_eq!(loaded.dock.date_format, DateFormat::Iso);
        assert_eq!(loaded.network.interval_ms, 500);
        assert!(!loaded.network.show_upload);
        assert_eq!(loaded.network.unit, SpeedUnit::MbPerSec);
        assert_eq!(loaded.network.layout, SpeedLayout::Stacked);
        assert!(loaded.network.show_labels);
        std::fs::remove_dir_all(&dir).unwrap();

        // Restore defaults resets components but keeps pinned apps and behavior.
        let pinned = s.dock.pinned.clone();
        s.dock.enabled = false;
        s.dock.icon_size = 60;
        s.dock.reset_components();
        assert_eq!(s.dock.component_order, DockComponent::ALL.to_vec());
        assert!(s.dock.show_date && s.dock.show_clock && s.dock.show_memory);
        assert!(s.dock.show_battery && s.dock.show_tray_button);
        assert_eq!(s.dock.time_format, TimeFormat::System);
        assert_eq!(s.dock.date_format, DateFormat::Long);
        assert_eq!(s.dock.pinned, pinned);
        assert!(!s.dock.enabled);
        assert_eq!(s.dock.icon_size, 60);

        // Component visibility depends on the master switches as well.
        let mut wifi = WirelessSettings::default();
        let mut net = NetworkSettings::default();
        wifi.enabled = false;
        assert!(!s
            .dock
            .component_enabled(DockComponent::Wireless, &wifi, &net));
        wifi.enabled = true;
        wifi.show_in_dock = false;
        assert!(!s
            .dock
            .component_enabled(DockComponent::Wireless, &wifi, &net));
        wifi.show_in_dock = true;
        assert!(s
            .dock
            .component_enabled(DockComponent::Wireless, &wifi, &net));
        net.enabled = false;
        assert!(!s
            .dock
            .component_enabled(DockComponent::Network, &wifi, &net));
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
