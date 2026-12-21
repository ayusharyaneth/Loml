//! Application state, event loop and the main window frame.

use crate::platform;
use crate::theme::{self, Palette, ThemeMode};
use crate::updater::{self, DownloadEvent};
use crate::widgets::{self, Icon, Tone};
use crate::worker::{self, AppEvent, RuntimeConfig, WorkerCmd};
use chrono::Utc;
use deryxen_core::battery::{
    build_chart, compute_stats, BatterySample, BatterySnapshot, BatteryStats, ChartPoint,
    HistoryRange,
};
use deryxen_core::battery_win::{read_battery_snapshot, BatteryDetails};
use deryxen_core::dock::{self, RunningApp};
use deryxen_core::drive_cleaner::{CleanResult, ScanResult, SpaceNode};
use deryxen_core::format;
use deryxen_core::history::{ChargingSession, CleanEventRow, HistoryStore, WirelessSample};
use deryxen_core::memory::{is_elevated, memory_stats, CleanReport, MemoryStats};
use deryxen_core::network::format_rate;
use deryxen_core::process::ProcessInfo;
use deryxen_core::settings::{AppPaths, HotkeySpec, PinnedApp, Settings};
use deryxen_core::startup::apply_autostart;
use deryxen_core::update::ReleaseInfo;
use deryxen_core::wireless::{AlertTracker, HistoryPoint, WirelessDevice};
use eframe::egui::{
    self, Align, Align2, CornerRadius, Frame, Layout, Margin, RichText, Stroke, TextureHandle,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn now_ts() -> i64 {
    Utc::now().timestamp()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    Dock,
    Memory,
    Battery,
    Wireless,
    DriveCleaner,
    Settings,
}

impl Screen {
    pub fn label(self) -> &'static str {
        match self {
            Screen::Dashboard => "Overview",
            Screen::Dock => "Dock",
            Screen::Memory => "Memory Cleaner",
            Screen::Battery => "Battery Monitor",
            Screen::Wireless => "Wireless Devices",
            Screen::DriveCleaner => "Drive Cleaner",
            Screen::Settings => "Settings",
        }
    }

    pub fn nav_label(self) -> &'static str {
        match self {
            Screen::Dashboard => "Overview",
            Screen::Dock => "Dock",
            Screen::Memory => "Memory Cleaner",
            Screen::Battery => "Battery Monitor",
            Screen::Wireless => "Wireless Devices",
            Screen::DriveCleaner => "Drive Cleaner",
            Screen::Settings => "Settings",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Screen::Dashboard => Icon::Dashboard,
            Screen::Dock => Icon::Dock,
            Screen::Memory => Icon::Memory,
            Screen::Battery => Icon::Battery,
            Screen::Wireless => Icon::Wireless,
            Screen::DriveCleaner => Icon::Folder,
            Screen::Settings => Icon::Settings,
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Screen::Dashboard => "A calm overview of memory, battery and the dock.",
            Screen::Dock => "Pin your apps and keep the ones you use within reach.",
            Screen::Memory => "Release cached and unused pages with native Windows APIs.",
            Screen::Battery => "Live battery status, health details and recorded history.",
            Screen::Wireless => {
                "Battery levels for wireless mice, keyboards, headsets and controllers."
            }
            Screen::DriveCleaner => "Scan and clean disk space safely.",
            Screen::Settings => "Appearance, startup, battery, data and updates.",
        }
    }
}

/// Sections of the Settings screen, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    Appearance,
    Startup,
    Hotkey,
    Battery,
    Wireless,
    Data,
    About,
}

impl SettingsSection {
    pub fn icon(self) -> Icon {
        match self {
            SettingsSection::Appearance => Icon::Settings,
            SettingsSection::Startup => Icon::Restart,
            SettingsSection::Hotkey => Icon::Settings,
            SettingsSection::Battery => Icon::Battery,
            SettingsSection::Wireless => Icon::Wireless,
            SettingsSection::Data => Icon::Folder,
            SettingsSection::About => Icon::Info,
        }
    }
    pub const ALL: [(SettingsSection, &'static str); 7] = [
        (SettingsSection::Appearance, "Appearance"),
        (SettingsSection::Startup, "Startup & window"),
        (SettingsSection::Hotkey, "Global hotkey"),
        (SettingsSection::Battery, "Battery & history"),
        (SettingsSection::Wireless, "Wireless devices"),
        (SettingsSection::Data, "Data"),
        (SettingsSection::About, "About"),
    ];

    pub fn title(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(s, _)| *s == self)
            .map(|(_, label)| *label)
            .unwrap_or("Settings")
    }

    pub fn description(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "How Deryxen looks on this PC.",
            SettingsSection::Startup => "How Deryxen starts and behaves when you close its window.",
            SettingsSection::Hotkey => {
                "Start Optimize Memory from any app, even when Deryxen is hidden."
            }
            SettingsSection::Battery => {
                "Live status refresh, history recording and low battery alerts."
            }
            SettingsSection::Wireless => {
                "Battery monitoring for wireless mice, keyboards, headsets and controllers."
            }
            SettingsSection::Data => "Everything stays on this PC. Deryxen sends no telemetry.",
            SettingsSection::About => {
                "Application information, project links and software updates."
            }
        }
    }
}

/// State of the software update panel in Settings -> About.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    CheckFailed(String),
    Downloading { received: u64, total: u64 },
    Verifying,
    DownloadFailed(String),
    InstallFailed(String),
    Installing,
}

/// The notification shown when a memory optimization finishes.
#[derive(Clone)]
pub struct OptimizeNotice {
    pub ok: bool,
    pub headline: &'static str,
    pub reason: String,
    pub freed_bytes: u64,
    pub detail: String,
    pub shown_at: Instant,
    pub expires_at: Instant,
    pub closing_at: Option<Instant>,
    pub hovered: bool,
}

/// The notification shown when a wireless device battery is low.
#[derive(Clone)]
pub struct WirelessNotice {
    pub headline: String,
    pub line: String,
    pub shown_at: Instant,
    pub expires_at: Instant,
    pub closing_at: Option<Instant>,
    pub hovered: bool,
}

/// Human reason text for the notification, based on the real run trigger.
fn notice_reason(trigger: &str) -> String {
    match trigger {
        "Hotkey" => "Hotkey".to_string(),
        "Tray" => "Tray".to_string(),
        "Dock" => "Dock".to_string(),
        other if other.starts_with("Auto") => other.to_string(),
        _ => "Manual".to_string(),
    }
}

#[derive(Clone)]
pub struct Toast {
    pub text: String,
    pub tone: Tone,
    pub created: Instant,
    pub ttl: f32,
}

#[derive(Clone, Debug)]
pub struct PinPopup {
    pub name: String,
    pub pinned_path: String,
    pub hwnds: Vec<isize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinAction {
    Cancel,
    Unpin,
    Close,
}

pub const PINNED_POPUP_TEXT: &str = "App is pinned. Unpin it first to close the app.";

pub struct DeryxenApp {
    pub(crate) paths: AppPaths,
    pub(crate) settings: Settings,
    pub(crate) runtime: Arc<Mutex<RuntimeConfig>>,
    pub(crate) db: Arc<Mutex<HistoryStore>>,
    pub(crate) screen: Screen,
    pub(crate) screen_started: Instant,
    pub(crate) dark: bool,
    pub(crate) palette: Palette,

    pub(crate) memory: MemoryStats,
    /// Brief flash window used by the dock memory ring to show a fresh reading.
    pub(crate) memory_flash_until: Option<Instant>,
    pub(crate) battery: BatterySnapshot,
    pub(crate) network: deryxen_core::network::NetworkSpeed,
    pub(crate) processes: Vec<ProcessInfo>,
    pub(crate) running: Vec<RunningApp>,
    pub(crate) running_refreshed: Instant,
    pub(crate) elevated: bool,

    pub(crate) tx: Sender<WorkerCmd>,
    pub(crate) rx: Receiver<AppEvent>,
    pub(crate) last_report: Option<CleanReport>,
    pub(crate) last_clean_event: Option<CleanEventRow>,
    pub(crate) clean_events: Vec<CleanEventRow>,
    pub(crate) chart_samples: Vec<BatterySample>,
    pub(crate) chart_points: Vec<ChartPoint>,
    pub(crate) chart_stats: BatteryStats,
    pub(crate) chart_range: HistoryRange,
    pub(crate) monitoring_started_at: Option<i64>,
    pub(crate) sample_count: i64,
    pub(crate) cleaning: bool,
    pub(crate) cleaning_started: Option<Instant>,

    pub(crate) toasts: Vec<Toast>,
    pub(crate) pin_popup: Option<PinPopup>,
    pub(crate) new_exclusion: String,
    pub(crate) new_pin_name: String,
    pub(crate) new_pin_path: String,
    pub(crate) hotkey_error: Option<String>,
    /// True while the shortcut recorder listens for a key combination.
    pub(crate) hotkey_recording: bool,
    /// A recorded combination that waits for Apply.
    pub(crate) hotkey_pending: Option<HotkeySpec>,
    /// Live hint while a recorded press is not valid yet (for example, no modifier).
    pub(crate) hotkey_capture_hint: Option<String>,
    pub(crate) settings_jump: Option<SettingsSection>,
    pub(crate) settings_section: SettingsSection,
    pub(crate) settings_section_started: Instant,
    pub(crate) notice: Option<OptimizeNotice>,
    pub(crate) wireless: Vec<WirelessDevice>,
    pub(crate) wireless_alerts: AlertTracker,
    pub(crate) wireless_history: HashMap<String, Vec<WirelessSample>>,
    pub(crate) wireless_sessions: HashMap<String, Vec<ChargingSession>>,
    /// Device id whose dock hover card is open (kept across frames).
    pub(crate) wireless_hover: Option<String>,
    /// True while the in-dock Deryxen tray menu is open.
    pub(crate) dock_app_menu_open: bool,
    pub(crate) wireless_notice: Option<WirelessNotice>,
    pub(crate) wireless_edit_id: Option<String>,
    pub(crate) wireless_edit_name: String,
    pub(crate) wireless_selected: Option<String>,
    pub(crate) update_phase: UpdatePhase,
    /// Release found by the last successful check.
    pub(crate) update_release: Option<ReleaseInfo>,
    update_check_rx: Option<Receiver<Result<ReleaseInfo, String>>>,
    update_download_rx: Option<Receiver<DownloadEvent>>,
    /// Last automatic check attempt in this session, to avoid request loops after failures.
    pub(crate) update_last_auto_attempt: Option<Instant>,
    pub(crate) quit_requested: bool,
    // Drive Cleaner state
    pub(crate) drive_scan: Option<ScanResult>,
    pub(crate) drive_scanning: bool,
    pub(crate) drive_scan_rx: Option<Receiver<ScanResult>>,
    pub(crate) drive_scan_cancel: Option<Arc<AtomicBool>>,
    pub(crate) drive_cleaning: bool,
    pub(crate) drive_clean_rx: Option<Receiver<CleanResult>>,
    pub(crate) drive_clean_result: Option<CleanResult>,
    pub(crate) drive_to_recycle: bool,
    pub(crate) drive_space_node: Option<SpaceNode>,
    pub(crate) drive_space_scanning: bool,
    pub(crate) drive_space_rx: Option<Receiver<SpaceNode>>,
    pub(crate) icons: HashMap<String, Option<TextureHandle>>,
    pub(crate) started: Instant,

    #[cfg(windows)]
    tray: Option<platform::TrayState>,
    #[cfg(windows)]
    pub(crate) hotkey_state: Option<platform::HotkeyState>,
    /// Live data shared with the tray menu, worker and tray callback.
    pub(crate) tray_status: Arc<Mutex<platform::TrayStatus>>,
    /// Worker sender, join handle and status for tray actions.
    pub(crate) tray_control: Arc<platform::TrayControl>,
    /// True while a tray-started update check needs a result toast.
    pub(crate) update_notified_from_tray: bool,
}

impl DeryxenApp {
    /// `update_failed` carries the message from the update helper when a silent
    /// installer failed and Deryxen was reopened to show the error.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        force_minimized: bool,
        update_failed: Option<String>,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        let paths = AppPaths::discover();
        let (settings, settings_warning) = Settings::load(&paths.settings_file);
        let system_dark = platform::system_prefers_dark();
        let palette = Palette::for_mode(settings.theme, system_dark);
        theme::install_fonts(ctx);
        theme::apply_style(ctx, &palette);

        let (db, db_error) = match HistoryStore::open(&paths.database_file) {
            Ok(db) => (db, None),
            Err(err) => match HistoryStore::open_in_memory() {
                Ok(db) => (
                    db,
                    Some(format!(
                        "Battery history file could not be opened ({err}). History is kept in memory for this session."
                    )),
                ),
                Err(_) => (
                    HistoryStore::open_in_memory().expect("in-memory SQLite must open"),
                    Some("Battery history is unavailable for this session.".to_string()),
                ),
            },
        };
        let db = Arc::new(Mutex::new(db));

        let runtime = Arc::new(Mutex::new(RuntimeConfig::from(&settings)));
        let memory = memory_stats();
        let battery = read_battery_snapshot(&BatteryDetails::default());
        let elevated = is_elevated();
        let tray_status = Arc::new(Mutex::new(platform::TrayStatus {
            memory,
            battery: battery.clone(),
            elevated,
            areas: settings.cleaner.areas,
            exclusions: settings.cleaner.exclusions.clone(),
            network_unit: settings.network.unit,
            ..Default::default()
        }));
        let (tx, rx, worker_handle) = worker::spawn_worker(
            ctx.clone(),
            db.clone(),
            runtime.clone(),
            tray_status.clone(),
        );
        let worker_slot = Arc::new(Mutex::new(Some(worker_handle)));
        let tray_control = Arc::new(platform::TrayControl {
            status: tray_status.clone(),
            clean_tx: tx.clone(),
            worker: worker_slot,
        });

        let mut app = Self {
            paths,
            settings,
            runtime,
            db,
            screen: Screen::Dashboard,
            screen_started: Instant::now(),
            dark: palette.is_dark,
            palette,
            memory,
            memory_flash_until: None,
            battery,
            network: deryxen_core::network::NetworkSpeed::unavailable(),
            processes: Vec::new(),
            running: Vec::new(),
            running_refreshed: Instant::now() - Duration::from_secs(10),
            elevated,
            tx,
            rx,
            last_report: None,
            last_clean_event: None,
            clean_events: Vec::new(),
            chart_samples: Vec::new(),
            chart_points: Vec::new(),
            chart_stats: BatteryStats::default(),
            chart_range: HistoryRange::Day,
            monitoring_started_at: None,
            sample_count: 0,
            cleaning: false,
            cleaning_started: None,
            toasts: Vec::new(),
            pin_popup: None,
            new_exclusion: String::new(),
            new_pin_name: String::new(),
            new_pin_path: String::new(),
            hotkey_error: None,
            hotkey_recording: false,
            hotkey_pending: None,
            hotkey_capture_hint: None,
            settings_jump: None,
            settings_section: SettingsSection::Appearance,
            settings_section_started: Instant::now(),
            notice: None,
            wireless: Vec::new(),
            wireless_alerts: AlertTracker::default(),
            wireless_history: HashMap::new(),
            wireless_sessions: HashMap::new(),
            wireless_hover: None,
            dock_app_menu_open: false,
            wireless_notice: None,
            wireless_edit_id: None,
            wireless_edit_name: String::new(),
            wireless_selected: None,
            update_phase: UpdatePhase::Idle,
            update_release: None,
            update_check_rx: None,
            update_download_rx: None,
            update_last_auto_attempt: None,
            quit_requested: false,
            icons: HashMap::new(),
            drive_scan: None,
            drive_scanning: false,
            drive_scan_rx: None,
            drive_scan_cancel: None,
            drive_cleaning: false,
            drive_clean_rx: None,
            drive_clean_result: None,
            drive_to_recycle: false,
            drive_space_node: None,
            drive_space_scanning: false,
            drive_space_rx: None,
            started: Instant::now(),
            #[cfg(windows)]
            tray: None,
            #[cfg(windows)]
            hotkey_state: None,
            tray_status,
            tray_control,
            update_notified_from_tray: false,
        };

        if let Some(warning) = settings_warning {
            app.toast(warning, Tone::Warning);
        }
        if let Some(err) = db_error {
            app.toast(err, Tone::Warning);
        }

        #[cfg(windows)]
        {
            platform::spawn_restore_listener(ctx.clone());
            match platform::init_tray(ctx.clone(), app.tray_control.clone()) {
                Some(tray) => app.tray = Some(tray),
                None => app.toast(
                    "The notification-area icon could not be created. Deryxen still runs normally.",
                    Tone::Warning,
                ),
            }
            if let Some(spec) = deryxen_core::settings::parse_hotkey(&app.settings.hotkey) {
                match platform::register_hotkey(&spec) {
                    Ok(state) => app.hotkey_state = Some(state),
                    Err(err) => {
                        app.hotkey_error = Some(err.clone());
                        app.toast(format!("Global hotkey is not active: {err}"), Tone::Warning);
                    }
                }
            }
        }

        if app.settings.run_at_startup {
            if let Ok(exe) = std::env::current_exe() {
                if let Err(err) = apply_autostart(true, &exe) {
                    app.toast(err, Tone::Warning);
                }
            }
        }

        if force_minimized {
            // The window starts hidden via NativeOptions; nothing else to do.
        }

        if let Some(message) = update_failed {
            // The helper reopened Deryxen after a failed update: open Settings
            // directly on the About section so the error and the current
            // installation state are visible right away.
            app.update_phase = UpdatePhase::InstallFailed(message);
            app.screen = Screen::Settings;
            app.settings_jump = Some(SettingsSection::About);
        }

        app.refresh_history();
        app.refresh_running();
        app
    }

    // ------------------------------------------------------------------
    // Notifications and persistence
    // ------------------------------------------------------------------

    pub(crate) fn toast(&mut self, text: impl Into<String>, tone: Tone) {
        self.toasts.push(Toast {
            text: text.into(),
            tone,
            created: Instant::now(),
            ttl: if tone == Tone::Danger || tone == Tone::Warning {
                7.5
            } else {
                5.0
            },
        });
        if self.toasts.len() > 4 {
            let overflow = self.toasts.len() - 4;
            self.toasts.drain(0..overflow);
        }
    }

    pub(crate) fn save_settings(&mut self) {
        self.settings.sanitize();
        if let Err(err) = self.settings.save(&self.paths.settings_file) {
            self.toast(format!("Settings could not be saved: {err}"), Tone::Danger);
            return;
        }
        if let Ok(mut runtime) = self.runtime.lock() {
            *runtime = RuntimeConfig::from(&self.settings);
        }
        self.sync_tray_config();
    }

    /// Copy app-owned options into the shared tray status.
    pub(crate) fn sync_tray_config(&self) {
        if let Ok(mut status) = self.tray_status.lock() {
            status.elevated = self.elevated;
            status.areas = self.settings.cleaner.areas;
            status.exclusions = self.settings.cleaner.exclusions.clone();
            status.network_unit = self.settings.network.unit;
            status.update_busy = self.update_busy();
        }
    }

    pub(crate) fn refresh_history(&mut self) {
        let now = now_ts();
        let from = self.chart_range.from_ts(now);
        let bucket = self.chart_range.bucket_seconds();
        let Ok(db) = self.db.lock() else {
            return;
        };
        let samples = db.battery_samples_since(from).unwrap_or_default();
        let count = db.battery_sample_count().unwrap_or(0);
        let started = db.monitoring_started_at().ok().flatten();
        let events = db.clean_events(60).unwrap_or_default();
        let last_event = db.last_clean_event().ok().flatten();
        drop(db);

        self.chart_stats = compute_stats(&samples, from, now, 900);
        self.chart_points = build_chart(&samples, from, now, bucket);
        self.chart_samples = samples;
        self.sample_count = count;
        self.monitoring_started_at = started;
        self.clean_events = events;
        self.last_clean_event = last_event;
    }

    pub(crate) fn refresh_running(&mut self) {
        self.running = dock::running_apps();
        self.running_refreshed = Instant::now();
    }

    /// Reload stored wireless history for the current device list.
    pub(crate) fn refresh_wireless_history(&mut self) {
        let ids: Vec<String> = self.wireless.iter().map(|d| d.id.clone()).collect();
        let mut history = HashMap::new();
        let mut sessions = HashMap::new();
        if let Ok(db) = self.db.lock() {
            for id in ids {
                if let Ok(samples) = db.recent_wireless_samples(&id, 240) {
                    history.insert(id.clone(), samples);
                }
                if let Ok(list) = db.charging_sessions(&id, 6) {
                    sessions.insert(id, list);
                }
            }
        }
        self.wireless_history = history;
        self.wireless_sessions = sessions;
    }

    /// History points for estimates of one device.
    pub(crate) fn wireless_estimate(&self, device: &WirelessDevice, now: i64) -> Option<String> {
        let samples = self.wireless_history.get(&device.id)?;
        let points: Vec<HistoryPoint> = samples
            .iter()
            .map(|s| HistoryPoint {
                ts: s.ts,
                percent: s.percent,
                charging: s.charging,
                connected: s.connected,
            })
            .collect();
        let state = device.state(self.settings.wireless.low_battery_percent, now);
        let secs = if state == deryxen_core::wireless::DeviceState::Charging {
            deryxen_core::wireless::estimate_full(&points, now)
        } else {
            deryxen_core::wireless::estimate_remaining(&points, now)
        }?;
        if state == deryxen_core::wireless::DeviceState::Charging {
            Some(format!(
                "Full {}",
                deryxen_core::wireless::estimate_text(secs)
            ))
        } else {
            Some(format!(
                "{} left",
                deryxen_core::wireless::estimate_text(secs)
            ))
        }
    }

    pub(crate) fn request_wireless_refresh(&mut self) {
        let _ = self.tx.send(WorkerCmd::RefreshWireless);
    }

    fn show_wireless_notice(&mut self, alert: &deryxen_core::wireless::LowBatteryAlert) {
        let now = Instant::now();
        let (headline, line) = alert
            .text
            .split_once('\n')
            .unwrap_or(("Low battery", alert.text.as_str()));
        self.wireless_notice = Some(WirelessNotice {
            headline: headline.to_string(),
            line: line.to_string(),
            shown_at: now,
            expires_at: now + Duration::from_secs(6),
            closing_at: None,
            hovered: false,
        });
    }

    fn tick_wireless_notice(&mut self) {
        let Some(notice) = self.wireless_notice.as_mut() else {
            return;
        };
        let now = Instant::now();
        if let Some(closing_at) = notice.closing_at {
            if now.duration_since(closing_at).as_secs_f32() >= 0.16 {
                self.wireless_notice = None;
            }
            return;
        }
        if now >= notice.expires_at && !notice.hovered {
            notice.closing_at = Some(now);
        }
    }

    pub(crate) fn set_history_range(&mut self, range: HistoryRange) {
        if self.chart_range != range {
            self.chart_range = range;
            self.refresh_history();
        }
    }

    // ------------------------------------------------------------------
    // Cleaning
    // ------------------------------------------------------------------

    pub(crate) fn request_clean(&mut self, trigger: &str) {
        let tray_cleaning = self
            .tray_status
            .lock()
            .map(|status| status.cleaning)
            .unwrap_or(false);
        if self.cleaning || tray_cleaning {
            return;
        }
        if !self.settings.cleaner.areas.any() {
            self.toast(
                "No memory areas are selected. Choose at least one in Memory Cleaner.",
                Tone::Warning,
            );
            if self.screen != Screen::Memory {
                self.screen = Screen::Memory;
            }
            return;
        }
        if !self.elevated {
            self.toast(
                "Administrator rights are required to clean memory. Restart Deryxen as administrator.",
                Tone::Warning,
            );
            return;
        }
        self.cleaning = true;
        self.cleaning_started = Some(Instant::now());
        if let Ok(mut status) = self.tray_status.lock() {
            status.cleaning = true;
        }
        if self
            .tx
            .send(WorkerCmd::Clean {
                areas: self.settings.cleaner.areas,
                exclusions: self.settings.cleaner.exclusions.clone(),
                trigger: trigger.to_string(),
            })
            .is_err()
        {
            self.cleaning = false;
            self.cleaning_started = None;
            if let Ok(mut status) = self.tray_status.lock() {
                status.cleaning = false;
            }
            self.toast(
                "Memory optimization could not start because the background worker stopped.",
                Tone::Danger,
            );
        }
    }

    /// Start the memory optimization notification from a real finished run.
    fn show_clean_notice(&mut self, report: &CleanReport) {
        let now = Instant::now();
        let reason = notice_reason(&report.trigger);
        let (headline, detail) = if report.ok {
            ("Memory optimized", String::new())
        } else {
            (
                "Optimization failed",
                crate::screens::shorten(&report.summary, 96),
            )
        };
        self.notice = Some(OptimizeNotice {
            ok: report.ok,
            headline,
            reason,
            freed_bytes: report.freed_bytes,
            detail,
            shown_at: now,
            expires_at: now + Duration::from_secs(6),
            closing_at: None,
            hovered: false,
        });
    }

    /// Advance the notification timers: auto-dismiss, hover pause, fade-out end.
    fn tick_notice(&mut self) {
        let Some(notice) = self.notice.as_mut() else {
            return;
        };
        let now = Instant::now();
        if let Some(closing_at) = notice.closing_at {
            if now.duration_since(closing_at).as_secs_f32() >= 0.16 {
                self.notice = None;
            }
            return;
        }
        if now >= notice.expires_at && !notice.hovered {
            notice.closing_at = Some(now);
        }
    }

    pub(crate) fn handle_events(&mut self, _ctx: &egui::Context) {
        loop {
            match self.rx.try_recv() {
                Ok(AppEvent::Memory(stats)) => {
                    // Ignore zeroed readings from a temporary API failure so the
                    // dock never shows a stale or invalid value as current.
                    if stats.total_bytes > 0 {
                        if stats != self.memory {
                            self.memory_flash_until =
                                Some(Instant::now() + Duration::from_millis(450));
                        }
                        self.memory = stats;
                    }
                }
                Ok(AppEvent::Battery(snapshot)) => self.battery = snapshot,
                Ok(AppEvent::Network(speed)) => self.network = speed,
                Ok(AppEvent::Processes(list)) => self.processes = list,
                Ok(AppEvent::CleanStarted) => {
                    self.cleaning = true;
                    self.cleaning_started = Some(Instant::now());
                    if let Ok(mut status) = self.tray_status.lock() {
                        status.cleaning = true;
                    }
                }
                Ok(AppEvent::CleanFinished(report)) => {
                    self.cleaning = false;
                    self.cleaning_started = None;
                    if let Ok(mut status) = self.tray_status.lock() {
                        status.cleaning = false;
                        status.memory = report.after;
                    }
                    let completed = report.areas.iter().filter(|a| a.ok).count();
                    let total = report.areas.len();
                    let (text, tone) = if report.ok {
                        if report.freed_bytes > 0 {
                            (
                                format!(
                                    "{} freed, {completed} of {total} areas, {} ms",
                                    format::bytes(report.freed_bytes),
                                    report.duration_ms
                                ),
                                Tone::Success,
                            )
                        } else {
                            (
                                format!(
                                    "Run complete, {completed} of {total} areas, no extra free memory this time"
                                ),
                                Tone::Info,
                            )
                        }
                    } else {
                        (report.summary.clone(), Tone::Warning)
                    };
                    self.toast(text, tone);
                    self.show_clean_notice(&report);
                    self.last_report = Some(report);
                    self.refresh_running();
                    self.refresh_history();
                }
                Ok(AppEvent::HistoryUpdated) => self.refresh_history(),
                Ok(AppEvent::Wireless(devices)) => {
                    self.wireless = devices;
                    if self
                        .wireless_hover
                        .as_ref()
                        .is_some_and(|id| !self.wireless.iter().any(|d| &d.id == id))
                    {
                        self.wireless_hover = None;
                    }
                    self.refresh_wireless_history();
                    let now = now_ts();
                    let s = &self.settings.wireless;
                    let alerts = self.wireless_alerts.evaluate(
                        &self.wireless,
                        s.enabled && s.notifications,
                        s.low_battery_percent,
                        s.notify_cooldown_minutes as i64 * 60,
                        now,
                    );
                    if let Some(first) = alerts.first() {
                        self.show_wireless_notice(first);
                    }
                    for extra in alerts.iter().skip(1) {
                        let text = extra.text.replace('\n', " ");
                        self.toast(text, Tone::Warning);
                    }
                }
                Ok(AppEvent::LowBattery(snapshot)) => {
                    let text = match snapshot.percent {
                        Some(p) => format!("Battery is low at {p}%. Connect your charger."),
                        None => "Battery is low. Connect your charger.".to_string(),
                    };
                    self.toast(text, Tone::Warning);
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    // ------------------------------------------------------------------
    // Software updates
    // ------------------------------------------------------------------

    /// True while a check or download is running. Used to block repeated requests.
    pub(crate) fn update_busy(&self) -> bool {
        self.update_check_rx.is_some()
            || self.update_download_rx.is_some()
            || matches!(
                self.update_phase,
                UpdatePhase::Checking
                    | UpdatePhase::Downloading { .. }
                    | UpdatePhase::Verifying
                    | UpdatePhase::Installing
            )
    }

    /// True when the last check found a newer stable release.
    pub(crate) fn update_available(&self) -> bool {
        self.update_phase == UpdatePhase::Available && self.update_release.is_some()
    }

    /// Start one manual or automatic release check. Does nothing when a check or
    /// download is already running.
    fn start_update_check(&mut self, ctx: &egui::Context) {
        if self.update_busy() {
            return;
        }
        self.update_phase = UpdatePhase::Checking;
        self.update_release = None;
        self.sync_tray_config();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("deryxen-update-check".to_string())
            .spawn(move || {
                let result = updater::check_latest();
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        self.update_check_rx = Some(rx);
    }

    /// Called by the Check for Updates button in Settings -> About.
    pub(crate) fn request_update_check(&mut self, ctx: &egui::Context) {
        self.start_update_check(ctx);
    }

    /// Download, verify and install the release found by the last check.
    pub(crate) fn start_update_download(&mut self, ctx: &egui::Context) {
        if self.update_busy() {
            return;
        }
        let Some(release) = self.update_release.clone() else {
            return;
        };
        if release.version.is_prerelease()
            || !deryxen_core::update::is_update_available(deryxen_core::VERSION, &release)
        {
            return;
        }
        let total = release.installer.size;
        self.update_phase = UpdatePhase::Downloading { received: 0, total };
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx_worker = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("deryxen-update-download".to_string())
            .spawn(move || {
                let mut progress = |event: DownloadEvent| {
                    let _ = tx.send(event);
                    ctx_worker.request_repaint();
                };
                let result = updater::download_update(&release, &mut progress);
                let _ = tx.send(DownloadEvent::Done(result));
                ctx_worker.request_repaint();
            });
        self.update_download_rx = Some(rx);
    }

    fn handle_update_check_result(&mut self, result: Result<ReleaseInfo, String>) {
        self.update_check_rx = None;
        let from_tray = self.update_notified_from_tray;
        self.update_notified_from_tray = false;
        match result {
            Ok(release) => {
                // Only a successful check moves the stored timestamp.
                self.settings.updates.last_checked = Some(now_ts());
                self.save_settings();
                let available =
                    deryxen_core::update::is_update_available(deryxen_core::VERSION, &release);
                self.update_phase = if available {
                    UpdatePhase::Available
                } else {
                    UpdatePhase::UpToDate
                };
                if from_tray {
                    if available {
                        self.toast(
                            format!(
                                "Update v{} is available. Use Download and install in Settings > About.",
                                release.version
                            ),
                            Tone::Info,
                        );
                    } else {
                        self.toast(
                            format!("Deryxen is up to date (v{}).", deryxen_core::VERSION),
                            Tone::Success,
                        );
                    }
                }
                self.update_release = Some(release);
            }
            Err(err) => {
                if from_tray {
                    self.toast(format!("Update check failed: {err}"), Tone::Warning);
                }
                self.update_phase = UpdatePhase::CheckFailed(err);
                self.update_release = None;
            }
        }
        self.sync_tray_config();
    }

    #[allow(clippy::while_let_loop)]
    fn poll_updates(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.update_check_rx {
            match rx.try_recv() {
                Ok(result) => self.handle_update_check_result(result),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.update_check_rx = None;
                    self.update_phase = UpdatePhase::CheckFailed(
                        "The update check stopped before it finished.".to_string(),
                    );
                }
            }
        }

        // Drain download progress so the bar follows the real byte count.
        loop {
            let event = match &self.update_download_rx {
                Some(rx) => match rx.try_recv() {
                    Ok(event) => Some(event),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.update_download_rx = None;
                        self.update_phase = UpdatePhase::DownloadFailed(
                            "The update download stopped before it finished.".to_string(),
                        );
                        break;
                    }
                },
                None => break,
            };
            match event {
                Some(DownloadEvent::Progress { received, total }) => {
                    self.update_phase = UpdatePhase::Downloading { received, total };
                }
                Some(DownloadEvent::Verifying) => {
                    self.update_phase = UpdatePhase::Verifying;
                }
                Some(DownloadEvent::Done(Ok(path))) => {
                    self.update_download_rx = None;
                    let version = self
                        .update_release
                        .as_ref()
                        .map(|release| release.version.to_string())
                        .unwrap_or_default();
                    // The helper waits for this process to exit, runs the verified
                    // installer and reopens Deryxen afterwards, even on failure.
                    match updater::start_update_handoff(&path, &version) {
                        Ok(()) => {
                            self.update_phase = UpdatePhase::Installing;
                            self.quit_requested = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(err) => {
                            let _ = std::fs::remove_file(&path);
                            self.update_phase = UpdatePhase::InstallFailed(err);
                        }
                    }
                    break;
                }
                Some(DownloadEvent::Done(Err(err))) => {
                    self.update_download_rx = None;
                    self.update_phase = UpdatePhase::DownloadFailed(err);
                    break;
                }
                None => break,
            }
        }
    }

    /// One automatic check at startup (after a short delay) and then at most
    /// once per interval after the last successful check. Failed automatic
    /// checks wait six hours before another attempt, so no request loop starts.
    fn maybe_auto_update_check(&mut self, ctx: &egui::Context) {
        if !self.settings.updates.auto_check || self.update_busy() {
            return;
        }
        if let Some(last) = self.update_last_auto_attempt {
            if last.elapsed() < Duration::from_secs(6 * 3600) {
                return;
            }
        }
        let now = now_ts();
        if !deryxen_core::update::auto_check_due(
            true,
            self.settings.updates.last_checked,
            now,
            self.started.elapsed().as_secs(),
        ) {
            return;
        }
        self.update_last_auto_attempt = Some(Instant::now());
        self.start_update_check(ctx);
    }

    /// Cached About logo texture from the bundled application icon.
    pub(crate) fn about_logo(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        let key = "__about_logo".to_string();
        if let Some(cached) = self.icons.get(&key) {
            return cached.clone();
        }
        let texture = platform::decode_rgba(include_bytes!("../assets/icon-64.png")).and_then(
            |(w, h, rgba)| {
                if w == 0 || h == 0 || rgba.len() != (w * h * 4) as usize {
                    return None;
                }
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                Some(ctx.load_texture("deryxen_about_logo", image, egui::TextureOptions::LINEAR))
            },
        );
        self.icons.insert(key, texture.clone());
        texture
    }

    // ------------------------------------------------------------------
    // Theme
    // ------------------------------------------------------------------

    pub(crate) fn apply_theme(&mut self, ctx: &egui::Context) {
        let dark = match self.settings.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => platform::system_prefers_dark(),
        };
        if dark != self.dark {
            self.dark = dark;
            self.palette = if dark {
                Palette::dark()
            } else {
                Palette::light()
            };
            theme::apply_style(ctx, &self.palette);
        }
    }

    // ------------------------------------------------------------------
    // Dock data helpers
    // ------------------------------------------------------------------

    pub(crate) fn icon_for_path(
        &mut self,
        ctx: &egui::Context,
        path: &str,
        icon_path: Option<&str>,
    ) -> Option<TextureHandle> {
        let key = format!(
            "{}|{}",
            path.to_ascii_lowercase(),
            icon_path.unwrap_or("").to_ascii_lowercase()
        );
        if let Some(cached) = self.icons.get(&key) {
            return cached.clone();
        }
        let pixels: Option<(u32, u32, Vec<u8>)> = if let Some(custom) = icon_path {
            load_icon_file(custom)
        } else {
            dock::extract_icon_rgba(path).map(|i| (i.width, i.height, i.rgba))
        };
        let texture = pixels.and_then(|(w, h, rgba)| {
            if w == 0 || h == 0 || rgba.len() != (w * h * 4) as usize {
                return None;
            }
            let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            Some(ctx.load_texture(key.clone(), image, egui::TextureOptions::LINEAR))
        });
        self.icons.insert(key, texture.clone());
        texture
    }

    pub(crate) fn pin_running(&mut self, app: &RunningApp) {
        if self
            .settings
            .dock
            .pinned
            .iter()
            .any(|p| dock::paths_match(&app.process_path, &p.path))
        {
            return;
        }
        self.settings.dock.pinned.push(PinnedApp::new(
            app.display_name.clone(),
            app.process_path.clone(),
        ));
        self.save_settings();
        self.toast(
            format!("{} pinned to the dock.", app.display_name),
            Tone::Success,
        );
    }

    pub(crate) fn pin_manual(&mut self) {
        let path = self.new_pin_path.trim().to_string();
        if path.is_empty() {
            self.toast("Enter an app path first, or use Browse.", Tone::Warning);
            return;
        }
        let expanded = deryxen_core::settings::expand_env_vars(&path);
        if !Path::new(&expanded).exists() {
            self.toast(
                format!("Deryxen could not find \"{expanded}\". Check the path and try again."),
                Tone::Warning,
            );
            return;
        }
        if self
            .settings
            .dock
            .pinned
            .iter()
            .any(|p| dock::paths_match(&expanded, &p.path))
        {
            self.toast("That app is already pinned.", Tone::Info);
            return;
        }
        let name = if self.new_pin_name.trim().is_empty() {
            dock::friendly_name(
                Path::new(&expanded)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .as_deref()
                    .unwrap_or("App"),
            )
        } else {
            self.new_pin_name.trim().to_string()
        };
        self.settings
            .dock
            .pinned
            .push(PinnedApp::new(name.clone(), path));
        self.new_pin_name.clear();
        self.new_pin_path.clear();
        self.save_settings();
        self.toast(format!("{name} pinned to the dock."), Tone::Success);
    }

    pub(crate) fn remove_pinned_exact(&mut self, pinned_path: &str, name: &str) {
        self.settings
            .dock
            .pinned
            .retain(|p| !(p.path == pinned_path && p.name == name));
        self.save_settings();
    }

    pub(crate) fn unpin_by_index(&mut self, index: usize) {
        if index < self.settings.dock.pinned.len() {
            let removed = self.settings.dock.pinned.remove(index);
            self.save_settings();
            self.toast(format!("{} unpinned.", removed.name), Tone::Info);
        }
    }

    pub(crate) fn move_pinned(&mut self, index: usize, delta: isize) {
        let len = self.settings.dock.pinned.len();
        if index >= len {
            return;
        }
        let target = index as isize + delta;
        if target < 0 || target >= len as isize {
            return;
        }
        self.settings.dock.pinned.swap(index, target as usize);
        self.save_settings();
    }

    pub(crate) fn close_app_windows(&mut self, name: &str, hwnds: &[isize]) {
        let sent = dock::close_windows(hwnds);
        self.refresh_running();
        if sent > 0 {
            self.toast(
                format!("Asked {name} to close ({sent} window(s))."),
                Tone::Info,
            );
        } else {
            self.toast(
                format!("{name} did not accept a close request."),
                Tone::Warning,
            );
        }
    }

    pub(crate) fn resolve_pin_popup(&mut self, action: PinAction) {
        let Some(popup) = self.pin_popup.take() else {
            return;
        };
        match action {
            PinAction::Cancel => {}
            PinAction::Unpin => {
                self.remove_pinned_exact(&popup.pinned_path, &popup.name);
                self.toast(format!("{} was unpinned.", popup.name), Tone::Info);
            }
            PinAction::Close => {
                self.remove_pinned_exact(&popup.pinned_path, &popup.name);
                self.close_app_windows(&popup.name, &popup.hwnds);
            }
        }
    }

    pub(crate) fn elevate_and_restart(&mut self, ctx: &egui::Context) {
        if platform::restart_as_admin() {
            self.quit_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.toast(
                "Windows could not start an elevated copy. Close Deryxen and run it as administrator.",
                Tone::Danger,
            );
        }
    }

    pub(crate) fn open_data_folder(&mut self) {
        let dir = self.paths.data_dir.clone();
        if !platform::open_in_explorer(&dir) {
            self.toast(
                format!("Could not open the data folder. It is at {}", dir.display()),
                Tone::Warning,
            );
        }
    }

    // ------------------------------------------------------------------
    // Frame
    // ------------------------------------------------------------------

    fn main_ui(&mut self, ctx: &egui::Context) {
        let p = self.palette.clone();
        egui::SidePanel::left("deryxen_sidebar")
            .exact_width(212.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(Margin::symmetric(14, 16)),
            )
            .show(ctx, |ui| self.sidebar_ui(ui));

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(26, 14)),
            )
            .show(ctx, |ui| {
                self.topbar_ui(ui);
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt("deryxen_page_scroll")
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // Calm fade-in for section changes, instant when motion is disabled.
                        let fade = if platform::animations_enabled() {
                            (self.screen_started.elapsed().as_secs_f32() / theme::MOTION_PAGE)
                                .clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        let fade = 1.0 - (1.0 - fade).powi(2);
                        if fade < 1.0 {
                            ctx.request_repaint();
                        }
                        ui.multiply_opacity(fade);
                        match self.screen {
                            Screen::Dashboard => self.dashboard_ui(ui),
                            Screen::Dock => self.dock_screen_ui(ui),
                            Screen::Memory => self.memory_screen_ui(ui),
                            Screen::Battery => self.battery_screen_ui(ui),
                            Screen::Wireless => self.wireless_screen_ui(ui),
                            Screen::DriveCleaner => self.drive_cleaner_screen_ui(ui),
                            Screen::Settings => self.settings_screen_ui(ui),
                        }
                        ui.add_space(18.0);
                    });
            });
    }

    fn sidebar_ui(&mut self, ui: &mut egui::Ui) {
        let p = self.palette.clone();
        // Brand mark.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(36.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(10), p.accent);
            ui.painter().text(
                rect.center() + egui::vec2(0.0, -1.0),
                Align2::CENTER_CENTER,
                "D",
                theme::font_bold(22.0),
                p.on_accent,
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                widgets::label(ui, "Deryxen", theme::font_semibold(19.0), p.text);
                widgets::label(
                    ui,
                    "Windows companion",
                    theme::font_regular(11.5),
                    p.text_faint,
                );
            });
        });
        ui.add_space(22.0);

        let mut navigate_to: Option<Screen> = None;
        let groups: [(&str, &[Screen]); 3] = [
            ("Workspace", &[Screen::Dashboard, Screen::Dock]),
            (
                "Monitor",
                &[
                    Screen::Memory,
                    Screen::Battery,
                    Screen::Wireless,
                    Screen::DriveCleaner,
                ],
            ),
            ("System", &[Screen::Settings]),
        ];
        for (label, screens) in groups {
            widgets::label(ui, label, theme::font_regular(11.5), p.text_faint);
            ui.add_space(4.0);
            for screen in screens {
                if widgets::nav_item(
                    ui,
                    screen.nav_label(),
                    screen.icon(),
                    self.screen == *screen,
                    &p,
                )
                .clicked()
                {
                    navigate_to = Some(*screen);
                }
                ui.add_space(2.0);
            }
            ui.add_space(8.0);
        }
        if let Some(target) = navigate_to {
            if self.screen != target {
                self.screen_started = Instant::now();
            }
            self.screen = target;
            match target {
                Screen::Dock => self.refresh_running(),
                Screen::Battery => self.refresh_history(),
                Screen::Wireless => self.refresh_wireless_history(),
                _ => {}
            }
        }

        // Bottom block.
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            widgets::label(
                ui,
                format!("Version {}", deryxen_core::VERSION),
                theme::font_regular(11.5),
                p.text_muted,
            );
            ui.add_space(2.0);
            widgets::label(
                ui,
                "Native Windows 11 build",
                theme::font_regular(11.5),
                p.text_faint,
            );
            ui.add_space(10.0);
            let (fill, color, text) = if self.elevated {
                (p.success_soft, p.success, "Administrator")
            } else {
                (p.warning_soft, p.warning, "Standard user")
            };
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(egui::Vec2::splat(8.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.5, color);
                widgets::label(ui, text, theme::font_medium(12.0), color);
            });
            let _ = fill;
            ui.add_space(6.0);
            ui.separator();
            // Unobtrusive update hint. A click opens Settings -> About.
            if self.update_available() {
                if let Some(release) = &self.update_release {
                    let label = format!("Update v{} available", release.version);
                    ui.add_space(8.0);
                    let response = ui.add(
                        egui::Button::new(
                            RichText::new(label)
                                .font(theme::font_medium(12.0))
                                .color(p.accent_text),
                        )
                        .fill(p.accent_soft)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(9))
                        .min_size(egui::vec2(ui.available_width(), 32.0)),
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(
                            "Open Settings > About for release notes and the update action",
                        )
                        .clicked()
                    {
                        self.screen = Screen::Settings;
                        self.settings_jump = Some(SettingsSection::About);
                    }
                }
            }
        });
    }

    fn topbar_ui(&mut self, ui: &mut egui::Ui) {
        let p = self.palette.clone();
        let mem_pct = self.memory.used_percent;
        let mem_tone = if mem_pct >= 90.0 {
            Tone::Danger
        } else if mem_pct >= 75.0 {
            Tone::Warning
        } else {
            Tone::Accent
        };
        let (_, ram_color) = widgets::tone_colors(mem_tone, &p);
        let ram_text = if self.memory.total_bytes > 0 {
            format!(
                "RAM {:.0}%, {} free",
                mem_pct,
                format::bytes(self.memory.available_bytes)
            )
        } else {
            "RAM Unavailable".to_string()
        };

        let (bat_tone, bat_text) = if !self.battery.present {
            (Tone::Neutral, "Battery Unavailable".to_string())
        } else {
            let text = match self.battery.percent {
                Some(pct) => format!("Battery {pct}%, {}", self.battery.status_label()),
                None => "Battery Unavailable".to_string(),
            };
            let tone = if self.battery.charging {
                Tone::Success
            } else if self.battery.power_source == deryxen_core::battery::PowerSource::Battery
                && self.battery.percent.is_some_and(|v| v <= 20)
            {
                Tone::Danger
            } else {
                Tone::Info
            };
            (tone, text)
        };

        ui.horizontal(|ui| {
            widgets::label(
                ui,
                format!("Deryxen  /  {}", self.screen.label()),
                theme::font_medium(12.0),
                p.text_muted,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::status_pill(ui, &bat_text, bat_tone, &p);
                widgets::status_pill(ui, &ram_text, mem_tone, &p);
                if self.elevated {
                    widgets::status_pill(ui, "Admin", Tone::Success, &p);
                }
                if self.cleaning {
                    ui.spinner();
                    widgets::label(ui, "Optimizing", theme::font_medium(12.0), p.accent_text);
                }
                let _ = ram_color;
            });
        });
        ui.add_space(6.0);
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 0.0, p.divider);
    }

    fn show_toasts(&mut self, ctx: &egui::Context) {
        let p = self.palette.clone();
        let now = Instant::now();
        self.toasts
            .retain(|t| now.duration_since(t.created).as_secs_f32() < t.ttl);
        if self.toasts.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::new("deryxen_toasts"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, [-18.0, -18.0])
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_width(370.0);
                ui.with_layout(Layout::bottom_up(Align::RIGHT), |ui| {
                    for toast in self.toasts.iter().rev() {
                        let (dot_bg, dot_fg) = widgets::tone_colors(toast.tone, &p);
                        let _ = dot_bg;
                        ui.allocate_ui_with_layout(
                            egui::vec2(370.0, 0.0),
                            Layout::top_down(Align::Max),
                            |ui| {
                                Frame::new()
                                    .fill(p.surface)
                                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                                    .corner_radius(CornerRadius::same(theme::RADIUS_MD))
                                    .inner_margin(Margin::symmetric(14, 11))
                                    .shadow(egui::Shadow {
                                        offset: [0, 2],
                                        blur: 10,
                                        spread: 0,
                                        color: theme::alpha(
                                            p.shadow,
                                            if p.is_dark { 50 } else { 22 },
                                        ),
                                    })
                                    .show(ui, |ui| {
                                        ui.set_max_width(340.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 10.0;
                                            let toast_icon = match toast.tone {
                                                Tone::Success => Icon::Check,
                                                Tone::Danger => Icon::Close,
                                                Tone::Warning => Icon::Info,
                                                _ => Icon::Info,
                                            };
                                            let (r, _) = ui.allocate_exact_size(
                                                egui::Vec2::splat(26.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                r,
                                                egui::CornerRadius::same(theme::RADIUS_SM),
                                                dot_bg,
                                            );
                                            widgets::paint_icon(
                                                ui,
                                                r.shrink(6.0),
                                                toast_icon,
                                                dot_fg,
                                            );
                                            widgets::label(
                                                ui,
                                                toast.text.clone(),
                                                theme::font_regular(13.0),
                                                p.text,
                                            );
                                        });
                                    });
                            },
                        );
                        ui.add_space(6.0);
                    }
                });
            });
    }

    fn show_optimize_notice(&mut self, ctx: &egui::Context) {
        let Some(notice) = self.notice.clone() else {
            return;
        };
        let p = self.palette.clone();
        const W: f32 = 336.0;
        // Successful runs have no detail line, so their notice is shorter.
        let height = if notice.detail.is_empty() {
            112.0
        } else {
            140.0
        };
        let ppp = ctx.pixels_per_point().max(1.0);
        let (x, y) = match deryxen_core::dock::primary_work_area() {
            Some(w) => (
                w.right as f32 / ppp - W - 16.0,
                w.bottom as f32 / ppp - height - 12.0,
            ),
            None => (64.0, 64.0),
        };
        let builder = egui::ViewportBuilder::default()
            .with_title("Deryxen Notification")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_inner_size([W, height])
            .with_position([x, y])
            .with_taskbar(false)
            .with_active(false)
            .with_always_on_top();
        let id = egui::ViewportId::from_hash_of("deryxen_optimize_notice");
        let palette = p.clone();
        let outcome = ctx.show_viewport_immediate(id, builder, |vctx, class| {
            if matches!(class, egui::ViewportClass::Embedded) {
                return NoticeOutcome::default();
            }
            render_optimize_notice(vctx, &palette, &notice)
        });

        if let Some(n) = self.notice.as_mut() {
            n.hovered = outcome.hovered;
            if outcome.dismiss && n.closing_at.is_none() {
                n.closing_at = Some(Instant::now());
            }
        }
        if outcome.open_main && !self.quit_requested {
            // The "..." button opens the main window on the Memory Cleaner screen.
            self.screen = Screen::Memory;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    fn show_wireless_notice_overlay(&mut self, ctx: &egui::Context) {
        let Some(notice) = self.wireless_notice.clone() else {
            return;
        };
        let p = self.palette.clone();
        const W: f32 = 336.0;
        const H: f32 = 112.0;
        let ppp = ctx.pixels_per_point().max(1.0);
        let (x, y) = match deryxen_core::dock::primary_work_area() {
            Some(w) => (
                w.right as f32 / ppp - W - 16.0,
                w.bottom as f32 / ppp - H - 12.0,
            ),
            None => (64.0, 64.0),
        };
        let builder = egui::ViewportBuilder::default()
            .with_title("Deryxen Notification")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_inner_size([W, H])
            .with_position([x, y])
            .with_taskbar(false)
            .with_active(false)
            .with_always_on_top();
        let id = egui::ViewportId::from_hash_of("deryxen_wireless_notice");
        let palette = p.clone();
        let outcome = ctx.show_viewport_immediate(id, builder, |vctx, class| {
            if matches!(class, egui::ViewportClass::Embedded) {
                return NoticeOutcome::default();
            }
            render_wireless_notice(vctx, &palette, &notice)
        });
        if let Some(n) = self.wireless_notice.as_mut() {
            n.hovered = outcome.hovered;
            if outcome.dismiss && n.closing_at.is_none() {
                n.closing_at = Some(Instant::now());
            }
        }
        if outcome.open_main && !self.quit_requested {
            self.screen = Screen::Wireless;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    fn show_pin_popup_modal(&mut self, ctx: &egui::Context) {
        let Some(popup) = self.pin_popup.clone() else {
            return;
        };
        let p = self.palette.clone();
        let mut action = None;
        egui::Area::new(egui::Id::new("deryxen_pin_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                Frame::new()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(CornerRadius::same(theme::RADIUS_LG))
                    .inner_margin(Margin::same(20))
                    .shadow(egui::Shadow {
                        offset: [0, 4],
                        blur: 16,
                        spread: 0,
                        color: theme::alpha(p.shadow, if p.is_dark { 70 } else { 32 }),
                    })
                    .show(ui, |ui| {
                        ui.set_width(360.0);
                        action = crate::dock_window::pin_popup_body(ui, &p, &popup);
                    });
            });
        if let Some(a) = action {
            self.resolve_pin_popup(a);
        }
    }

    fn handle_window_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && self.settings.close_to_tray
            && !self.quit_requested
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    /// Bring the main window to the foreground, restoring it from minimized or
    /// hidden state. Uses Win32 directly so hidden windows wake up immediately.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn bring_main_forward(&mut self, ctx: &egui::Context) {
        platform::restore_main_window();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    /// Run a tray menu action in the app. Direct actions (Optimize and Exit)
    /// already run in the tray callback; this path handles window and screen actions.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn handle_tray_action(&mut self, ctx: &egui::Context, action: platform::TrayAction) {
        match action {
            platform::TrayAction::Open => self.bring_main_forward(ctx),
            platform::TrayAction::Optimize | platform::TrayAction::Quit => {}
            platform::TrayAction::MemoryStatus => {
                self.bring_main_forward(ctx);
                self.screen = Screen::Memory;
                self.screen_started = Instant::now();
                let text = if self.memory.total_bytes > 0 {
                    format!(
                        "Memory: {:.0}% used · {} available of {}",
                        self.memory.used_percent.clamp(0.0, 100.0),
                        format::bytes(self.memory.available_bytes),
                        format::bytes(self.memory.total_bytes)
                    )
                } else {
                    "Memory statistics are not available right now.".to_string()
                };
                self.toast(text, Tone::Info);
            }
            platform::TrayAction::BatteryStatus => {
                self.bring_main_forward(ctx);
                self.screen = Screen::Battery;
                self.screen_started = Instant::now();
                self.refresh_history();
                let text = if self.battery.present {
                    format!(
                        "Battery: {} · {}",
                        format::percent(self.battery.percent.map(|p| p as f32)),
                        self.battery.status_label()
                    )
                } else {
                    "No battery is detected on this PC.".to_string()
                };
                self.toast(text, Tone::Info);
            }
            platform::TrayAction::NetworkStatus => {
                self.bring_main_forward(ctx);
                self.screen = Screen::Dashboard;
                self.screen_started = Instant::now();
                let text = if self.network.available && self.network.connected {
                    format!(
                        "Network: ↓ {}  ↑ {}",
                        format_rate(self.network.download_bps, self.settings.network.unit),
                        format_rate(self.network.upload_bps, self.settings.network.unit)
                    )
                } else if self.network.available {
                    "Network: disconnected.".to_string()
                } else {
                    "Network throughput is not available right now.".to_string()
                };
                self.toast(text, Tone::Info);
            }
            platform::TrayAction::Settings => {
                self.bring_main_forward(ctx);
                self.screen = Screen::Settings;
                self.screen_started = Instant::now();
                self.settings_section = SettingsSection::Appearance;
                self.settings_jump = Some(SettingsSection::Appearance);
                self.settings_section_started = Instant::now();
            }
            platform::TrayAction::CheckUpdates => {
                self.bring_main_forward(ctx);
                self.screen = Screen::Settings;
                self.screen_started = Instant::now();
                self.settings_section = SettingsSection::About;
                self.settings_jump = Some(SettingsSection::About);
                self.settings_section_started = Instant::now();
                if self.update_busy() {
                    self.toast(
                        "An update check or download is already running.",
                        Tone::Info,
                    );
                } else {
                    self.update_notified_from_tray = true;
                    self.start_update_check(ctx);
                    self.toast("Checking GitHub for a newer stable version…", Tone::Info);
                }
            }
            platform::TrayAction::About => {
                self.bring_main_forward(ctx);
                self.screen = Screen::Settings;
                self.screen_started = Instant::now();
                self.settings_section = SettingsSection::About;
                self.settings_jump = Some(SettingsSection::About);
                self.settings_section_started = Instant::now();
            }
        }
    }
}

impl Drop for DeryxenApp {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            self.tray = None;
        }
        platform::shutdown_worker(&self.tray_control);
    }
}

impl eframe::App for DeryxenApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(windows)]
        {
            self.tray = None;
        }
        platform::shutdown_worker(&self.tray_control);
    }

    #[allow(clippy::all)]
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_theme(ctx);

        // Leaving Settings cancels an unfinished shortcut recording.
        if self.hotkey_recording && self.screen != Screen::Settings {
            self.hotkey_recording = false;
            self.hotkey_pending = None;
            self.hotkey_capture_hint = None;
            self.hotkey_error = None;
        }

        #[cfg(windows)]
        {
            for action in platform::poll_tray_actions() {
                self.handle_tray_action(ctx, action);
            }
            let hotkey_pressed = platform::hotkey_pressed(&self.hotkey_state);
            // Do not start an optimization while the shortcut recorder is listening.
            if hotkey_pressed && !self.hotkey_recording {
                self.request_clean("Hotkey");
            }
        }
        self.sync_tray_config();

        self.handle_events(ctx);
        self.poll_updates(ctx);
        self.maybe_auto_update_check(ctx);
        self.tick_notice();
        self.tick_wireless_notice();

        if self.running_refreshed.elapsed() >= Duration::from_secs(2) {
            self.refresh_running();
        }

        self.handle_window_close(ctx);

        self.main_ui(ctx);
        self.show_toasts(ctx);
        self.show_optimize_notice(ctx);
        self.show_wireless_notice_overlay(ctx);

        let dock_visible = self.settings.dock.enabled && self.dock_supported();
        if !dock_visible && self.pin_popup.is_some() {
            self.show_pin_popup_modal(ctx);
        }
        if self.dock_supported() {
            self.show_dock(ctx);
        }

        let repaint_ms = if self.notice.is_some() || self.wireless_notice.is_some() {
            16
        } else if self.update_busy() {
            100
        } else if self.settings.dock.enabled && self.settings.dock.auto_hide {
            70
        } else if self.cleaning || !self.toasts.is_empty() {
            100
        } else {
            350
        };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));
        let _ = (&self.started, &self.paths, RichText::new(""));
    }
}

fn load_icon_file(path: &str) -> Option<(u32, u32, Vec<u8>)> {
    let expanded = deryxen_core::settings::expand_env_vars(path);
    let image = image::open(&expanded).ok()?;
    let resized = image
        .resize(64, 64, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let (w, h) = resized.dimensions();
    Some((w, h, resized.into_raw()))
}

// ---------------------------------------------------------------------------
// Memory optimization notification (separate always-on-top overlay viewport)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct NoticeOutcome {
    hovered: bool,
    dismiss: bool,
    open_main: bool,
}

fn fade_color(c: egui::Color32, alpha: f32) -> egui::Color32 {
    let a = (c.a() as f32 * alpha.clamp(0.0, 1.0)).round() as u8;
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Draw the notification in its own borderless window. Returns what the user did.
fn render_optimize_notice(
    vctx: &egui::Context,
    p: &Palette,
    notice: &OptimizeNotice,
) -> NoticeOutcome {
    let mut outcome = NoticeOutcome::default();
    let now = Instant::now();
    // Slide and fade in over 240 ms, fade out over 160 ms.
    let enter = (now.duration_since(notice.shown_at).as_secs_f32() / 0.24).clamp(0.0, 1.0);
    let enter = 1.0 - (1.0 - enter).powi(3);
    let leave = notice
        .closing_at
        .map(|c| (now.duration_since(c).as_secs_f32() / 0.16).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let opacity = (enter * (1.0 - leave)).clamp(0.0, 1.0);
    let slide = (1.0 - enter) * 26.0;

    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(egui::Color32::TRANSPARENT)
                .inner_margin(Margin::same(0)),
        )
        .show(vctx, |ui| {
            let full = ui.max_rect();
            let toast = egui::Rect::from_min_size(
                egui::Pos2::new(full.left() + 8.0 + slide, full.top() + 7.0),
                egui::vec2(full.width() - 16.0, full.height() - 14.0),
            );
            let painter = ui.painter().with_clip_rect(full);
            let body_resp = ui.interact(toast, ui.id().with("notice_body"), egui::Sense::click());

            // Shadow, body and edge.
            painter.rect_filled(
                toast.translate(egui::vec2(0.0, 2.0)).expand(1.0),
                CornerRadius::same(theme::RADIUS_LG + 1),
                fade_color(p.shadow, opacity),
            );
            painter.rect_filled(
                toast,
                CornerRadius::same(theme::RADIUS_LG),
                fade_color(p.surface, opacity),
            );
            painter.rect_stroke(
                toast,
                CornerRadius::same(theme::RADIUS_LG),
                Stroke::new(1.0_f32, fade_color(p.border_strong, opacity)),
                egui::StrokeKind::Inside,
            );

            // App badge and name.
            let badge = egui::Rect::from_min_size(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 10.0),
                egui::Vec2::splat(18.0),
            );
            painter.rect_filled(badge, CornerRadius::same(5), fade_color(p.accent, opacity));
            painter.text(
                badge.center() + egui::vec2(0.0, -0.5),
                Align2::CENTER_CENTER,
                "D",
                theme::font_bold(11.0),
                fade_color(p.on_accent, opacity),
            );
            painter.text(
                egui::Pos2::new(badge.right() + 7.0, badge.center().y),
                Align2::LEFT_CENTER,
                "Deryxen",
                theme::font_medium(12.5),
                fade_color(p.text_muted, opacity),
            );

            // Window controls: More (three dots) and Close (X).
            let btn = 24.0_f32;
            let close_rect = egui::Rect::from_min_size(
                egui::Pos2::new(toast.right() - 8.0 - btn, toast.top() + 7.0),
                egui::Vec2::splat(btn),
            );
            let more_rect = close_rect.translate(egui::vec2(-(btn + 2.0), 0.0));
            let more_resp =
                ui.interact(more_rect, ui.id().with("notice_more"), egui::Sense::click());
            let close_resp = ui.interact(
                close_rect,
                ui.id().with("notice_close"),
                egui::Sense::click(),
            );
            if more_resp.hovered() || close_resp.hovered() {
                let hover_rect = if close_resp.hovered() {
                    close_rect
                } else {
                    more_rect
                };
                painter.rect_filled(
                    hover_rect,
                    CornerRadius::same(6),
                    fade_color(p.surface_hover, opacity),
                );
            }
            let ctrl_color = fade_color(p.text_muted, opacity);
            for dx in [-3.5_f32, 0.0, 3.5] {
                painter.circle_filled(more_rect.center() + egui::vec2(dx, 0.0), 1.15, ctrl_color);
            }
            let cc = close_rect.center();
            let arm = 3.8_f32;
            painter.line_segment(
                [cc + egui::vec2(-arm, -arm), cc + egui::vec2(arm, arm)],
                Stroke::new(1.4_f32, ctrl_color),
            );
            painter.line_segment(
                [cc + egui::vec2(-arm, arm), cc + egui::vec2(arm, -arm)],
                Stroke::new(1.4_f32, ctrl_color),
            );

            // Headline.
            let headline_color = if notice.ok { p.text } else { p.danger };
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 42.0),
                Align2::LEFT_CENTER,
                notice.headline,
                theme::font_semibold(18.5),
                fade_color(headline_color, opacity),
            );

            // Real result lines.
            let line1 = format!("Reason: {}", notice.reason);
            let line2 = format!("Physical memory: {}", format::bytes(notice.freed_bytes));
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 64.0),
                Align2::LEFT_CENTER,
                line1,
                theme::font_regular(13.0),
                fade_color(p.text, opacity),
            );
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 81.0),
                Align2::LEFT_CENTER,
                line2,
                theme::font_regular(13.0),
                fade_color(p.text, opacity),
            );
            if !notice.detail.is_empty() {
                let detail_color = fade_color(p.text_muted, opacity);
                let galley = painter.layout(
                    notice.detail.clone(),
                    theme::font_regular(10.5),
                    detail_color,
                    toast.width() - 26.0,
                );
                painter.galley(
                    egui::Pos2::new(toast.left() + 13.0, toast.top() + 90.0),
                    galley,
                    detail_color,
                );
            }

            let pointer = vctx.input(|i| i.pointer.latest_pos());
            outcome.hovered = pointer.is_some_and(|pos| toast.contains(pos));
            if close_resp.clicked() {
                outcome.dismiss = true;
            } else if more_resp.clicked() {
                outcome.dismiss = true;
                outcome.open_main = true;
            } else if body_resp.clicked() {
                outcome.dismiss = true;
            }
            let _ = more_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let _ = close_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            vctx.request_repaint_after(Duration::from_millis(16));
        });
    outcome
}

/// Low-battery notification for a wireless device, same visual language as the
/// memory optimization notice.
fn render_wireless_notice(
    vctx: &egui::Context,
    p: &Palette,
    notice: &WirelessNotice,
) -> NoticeOutcome {
    let mut outcome = NoticeOutcome::default();
    let now = Instant::now();
    let enter = (now.duration_since(notice.shown_at).as_secs_f32() / 0.24).clamp(0.0, 1.0);
    let enter = 1.0 - (1.0 - enter).powi(3);
    let leave = notice
        .closing_at
        .map(|c| (now.duration_since(c).as_secs_f32() / 0.16).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let opacity = (enter * (1.0 - leave)).clamp(0.0, 1.0);
    let slide = (1.0 - enter) * 26.0;

    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(egui::Color32::TRANSPARENT)
                .inner_margin(Margin::same(0)),
        )
        .show(vctx, |ui| {
            let full = ui.max_rect();
            let toast = egui::Rect::from_min_size(
                egui::Pos2::new(full.left() + 8.0 + slide, full.top() + 7.0),
                egui::vec2(full.width() - 16.0, full.height() - 14.0),
            );
            let painter = ui.painter().with_clip_rect(full);
            let body_resp = ui.interact(toast, ui.id().with("wnotice_body"), egui::Sense::click());
            painter.rect_filled(
                toast.translate(egui::vec2(0.0, 2.0)).expand(1.0),
                CornerRadius::same(theme::RADIUS_LG + 1),
                fade_color(p.shadow, opacity),
            );
            painter.rect_filled(
                toast,
                CornerRadius::same(theme::RADIUS_LG),
                fade_color(p.surface, opacity),
            );
            painter.rect_stroke(
                toast,
                CornerRadius::same(theme::RADIUS_LG),
                Stroke::new(1.0_f32, fade_color(p.border_strong, opacity)),
                egui::StrokeKind::Inside,
            );
            let badge = egui::Rect::from_min_size(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 10.0),
                egui::Vec2::splat(18.0),
            );
            painter.rect_filled(badge, CornerRadius::same(5), fade_color(p.accent, opacity));
            painter.text(
                badge.center() + egui::vec2(0.0, -0.5),
                Align2::CENTER_CENTER,
                "D",
                theme::font_bold(11.0),
                fade_color(p.on_accent, opacity),
            );
            painter.text(
                egui::Pos2::new(badge.right() + 7.0, badge.center().y),
                Align2::LEFT_CENTER,
                "Deryxen",
                theme::font_medium(12.5),
                fade_color(p.text_muted, opacity),
            );
            let close_rect = egui::Rect::from_min_size(
                egui::Pos2::new(toast.right() - 8.0 - 24.0, toast.top() + 7.0),
                egui::Vec2::splat(24.0),
            );
            let close_resp = ui.interact(
                close_rect,
                ui.id().with("wnotice_close"),
                egui::Sense::click(),
            );
            if close_resp.hovered() {
                painter.rect_filled(
                    close_rect,
                    CornerRadius::same(6),
                    fade_color(p.surface_hover, opacity),
                );
            }
            let ctrl_color = fade_color(p.text_muted, opacity);
            let cc = close_rect.center();
            let arm = 3.8_f32;
            painter.line_segment(
                [cc + egui::vec2(-arm, -arm), cc + egui::vec2(arm, arm)],
                Stroke::new(1.4_f32, ctrl_color),
            );
            painter.line_segment(
                [cc + egui::vec2(-arm, arm), cc + egui::vec2(arm, -arm)],
                Stroke::new(1.4_f32, ctrl_color),
            );
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 42.0),
                Align2::LEFT_CENTER,
                notice.headline.as_str(),
                theme::font_semibold(18.0),
                fade_color(p.warning, opacity),
            );
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 65.0),
                Align2::LEFT_CENTER,
                notice.line.as_str(),
                theme::font_regular(13.0),
                fade_color(p.text, opacity),
            );
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 84.0),
                Align2::LEFT_CENTER,
                "Click to open Wireless Devices",
                theme::font_regular(10.5),
                fade_color(p.text_faint, opacity),
            );
            let pointer = vctx.input(|i| i.pointer.latest_pos());
            outcome.hovered = pointer.is_some_and(|pos| toast.contains(pos));
            if close_resp.clicked() {
                outcome.dismiss = true;
            } else if body_resp.clicked() {
                outcome.dismiss = true;
                outcome.open_main = true;
            }
            let _ = close_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            vctx.request_repaint_after(Duration::from_millis(16));
        });
    outcome
}
