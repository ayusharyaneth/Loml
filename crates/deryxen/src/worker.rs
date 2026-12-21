//! Background worker: polls live memory/battery/process data, records battery
//! history, runs optimizations and auto-optimization, and posts events to the UI.

use crate::platform::{self, TrayStatus};
use chrono::Utc;
use deryxen_core::battery::{BatterySnapshot, PowerSource};
use deryxen_core::battery_win::read_battery_snapshot;
use deryxen_core::battery_win::{read_battery_details, BatteryDetails};
use deryxen_core::format;
use deryxen_core::history::HistoryStore;
use deryxen_core::history::WirelessSample;
use deryxen_core::memory::{clean_memory, memory_stats, CleanReport, MemoryStats};
use deryxen_core::network::{self, NetworkSpeed, SpeedTracker};
use deryxen_core::process::{top_processes, ProcessInfo};
use deryxen_core::settings::CleanAreas;
use deryxen_core::settings::{AutoMode, Settings};
use deryxen_core::wireless::{self, DeviceTracker, WirelessDevice};
use eframe::egui;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct RuntimeConfig {
    pub poll_seconds: u64,
    pub sample_seconds: i64,
    pub retention_days: i64,
    pub record_history: bool,
    pub auto_optimize: bool,
    pub auto_mode: AutoMode,
    pub interval_minutes: i64,
    pub free_threshold_percent: u8,
    pub areas: CleanAreas,
    pub exclusions: Vec<String>,
    pub notifications: bool,
    pub low_battery_notifications: bool,
    pub low_battery_percent: u8,
    pub run_on_low_priority: bool,
    pub wireless_enabled: bool,
    pub wireless_poll_seconds: u64,
    pub wireless_record_history: bool,
    pub wireless_retention_days: i64,
    pub network_enabled: bool,
    pub network_poll_ms: u64,
}

impl From<&Settings> for RuntimeConfig {
    fn from(s: &Settings) -> Self {
        Self {
            poll_seconds: s.battery.poll_seconds.max(2) as u64,
            sample_seconds: s.battery.sample_seconds.max(5) as i64,
            retention_days: s.battery.retention_days.max(1) as i64,
            record_history: s.battery.monitor,
            auto_optimize: s.cleaner.auto_optimize,
            auto_mode: s.cleaner.auto_mode,
            interval_minutes: s.cleaner.interval_minutes.max(1) as i64,
            free_threshold_percent: s.cleaner.free_threshold_percent,
            areas: s.cleaner.areas,
            exclusions: s.cleaner.exclusions.clone(),
            notifications: s.cleaner.notifications,
            low_battery_notifications: s.battery.low_battery_notifications,
            low_battery_percent: s.battery.low_battery_percent,
            run_on_low_priority: s.cleaner.run_on_low_priority,
            wireless_enabled: s.wireless.enabled,
            wireless_poll_seconds: s.wireless.poll_seconds.clamp(5, 300) as u64,
            wireless_record_history: s.wireless.record_history,
            wireless_retention_days: s.wireless.history_retention_days.clamp(1, 3650) as i64,
            network_enabled: s.network.enabled,
            network_poll_ms: s.network.interval_ms.clamp(500, 5000) as u64,
        }
    }
}

pub enum WorkerCmd {
    Clean {
        areas: CleanAreas,
        exclusions: Vec<String>,
        trigger: String,
    },
    /// Poll wireless devices now (used by the Refresh button).
    RefreshWireless,
    /// Stop the worker at application exit.
    Shutdown,
}

pub enum AppEvent {
    Memory(MemoryStats),
    Battery(BatterySnapshot),
    Processes(Vec<ProcessInfo>),
    CleanStarted,
    CleanFinished(CleanReport),
    HistoryUpdated,
    LowBattery(BatterySnapshot),
    /// Fresh wireless device list (empty after monitoring is turned off).
    Wireless(Vec<WirelessDevice>),
    /// Fresh live network throughput reading.
    Network(NetworkSpeed),
}

pub fn spawn_worker(
    ctx: egui::Context,
    db: Arc<Mutex<HistoryStore>>,
    config: Arc<Mutex<RuntimeConfig>>,
    status: Arc<Mutex<TrayStatus>>,
) -> (Sender<WorkerCmd>, Receiver<AppEvent>, JoinHandle<()>) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
    let (evt_tx, evt_rx) = mpsc::channel::<AppEvent>();
    let handle = match std::thread::Builder::new()
        .name("deryxen-worker".to_string())
        .spawn(move || {
            let mut worker = Worker {
                ctx,
                db,
                config,
                status,
                cmd_rx,
                tx: evt_tx,
                details: None,
                last_details_try: 0,
                last_sample_epoch: 0,
                last_prune_epoch: 0,
                last_auto_epoch: 0,
                last_auto_clean_epoch: 0,
                low_notified: false,
                last_memory: MemoryStats::default(),
                wireless_tracker: DeviceTracker::default(),
                last_wireless_prune_epoch: 0,
                last_wireless_saved: HashMap::new(),
                wireless_was_enabled: true,
                network_tracker: SpeedTracker::default(),
                network_was_enabled: true,
            };
            worker.run();
        }) {
        Ok(handle) => handle,
        Err(err) => {
            eprintln!("Deryxen worker thread could not start: {err}");
            return (cmd_tx, evt_rx, std::thread::spawn(|| {}));
        }
    };
    (cmd_tx, evt_rx, handle)
}

struct Worker {
    ctx: egui::Context,
    db: Arc<Mutex<HistoryStore>>,
    config: Arc<Mutex<RuntimeConfig>>,
    status: Arc<Mutex<TrayStatus>>,
    cmd_rx: Receiver<WorkerCmd>,
    tx: Sender<AppEvent>,
    details: Option<BatteryDetails>,
    last_details_try: i64,
    last_sample_epoch: i64,
    last_prune_epoch: i64,
    last_auto_epoch: i64,
    last_auto_clean_epoch: i64,
    low_notified: bool,
    last_memory: MemoryStats,
    wireless_tracker: DeviceTracker,
    last_wireless_prune_epoch: i64,
    last_wireless_saved: HashMap<String, (i64, Option<u8>, bool, bool)>,
    wireless_was_enabled: bool,
    network_tracker: SpeedTracker,
    network_was_enabled: bool,
}

impl Worker {
    fn cfg(&self) -> RuntimeConfig {
        self.config
            .lock()
            .map(|c| c.clone())
            .unwrap_or_else(|_| RuntimeConfig::from(&Settings::default()))
    }

    fn send(&self, event: AppEvent) {
        let _ = self.tx.send(event);
        self.ctx.request_repaint();
    }

    fn run(&mut self) {
        let now = Instant::now();
        let mut next_poll = now;
        let mut next_processes = now;
        let mut next_memory = now;
        let mut next_wireless = now;
        let mut next_network = now;
        self.last_auto_epoch = Utc::now().timestamp();
        loop {
            let now = Instant::now();
            // Memory is cheap to read and feeds the dock ring, so refresh it
            // more often than the battery poll. Two seconds stays light.
            if now >= next_memory {
                let memory = memory_stats();
                if let Ok(mut status) = self.status.lock() {
                    status.memory = memory;
                }
                self.send(AppEvent::Memory(memory));
                next_memory = Instant::now() + Duration::from_secs(2);
            }
            if now >= next_poll {
                self.poll();
                let cfg = self.cfg();
                next_poll = Instant::now() + Duration::from_secs(cfg.poll_seconds.max(2));
            }
            if now >= next_processes {
                let procs = top_processes(12);
                self.send(AppEvent::Processes(procs));
                next_processes = Instant::now() + Duration::from_secs(4);
            }
            if now >= next_wireless {
                self.poll_wireless();
                let cfg = self.cfg();
                next_wireless =
                    Instant::now() + Duration::from_secs(cfg.wireless_poll_seconds.clamp(5, 300));
            }
            if now >= next_network {
                self.poll_network();
                let cfg = self.cfg();
                next_network =
                    Instant::now() + Duration::from_millis(cfg.network_poll_ms.clamp(500, 5000));
            }
            match self.cmd_rx.recv_timeout(Duration::from_millis(150)) {
                Ok(WorkerCmd::Clean {
                    areas,
                    exclusions,
                    trigger,
                }) => {
                    let low_priority = self.cfg().run_on_low_priority;
                    self.execute_clean(areas, exclusions, &trigger, low_priority);
                    // Refresh live values immediately after cleaning.
                    next_poll = Instant::now();
                    next_processes = Instant::now();
                    next_memory = Instant::now();
                    next_wireless = Instant::now();
                    next_network = Instant::now();
                }
                Ok(WorkerCmd::RefreshWireless) => {
                    self.poll_wireless();
                }
                Ok(WorkerCmd::Shutdown) => break,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn poll(&mut self) {
        let cfg = self.cfg();
        let epoch = Utc::now().timestamp();
        let memory = memory_stats();
        self.last_memory = memory;

        // Device details are slow, so load them once and retry only when nothing was found.
        let need_details = match &self.details {
            None => true,
            Some(d) => {
                !d.battery_found
                    && (d.design_capacity_mwh.is_none() || d.full_charge_capacity_mwh.is_none())
                    && epoch - self.last_details_try >= 120
            }
        };
        if need_details {
            self.last_details_try = epoch;
            self.details = Some(read_battery_details());
        }
        let details = self.details.clone().unwrap_or_default();
        let snapshot = read_battery_snapshot(&details);
        if let Ok(mut status) = self.status.lock() {
            status.battery = snapshot.clone();
        }

        if snapshot.present {
            // Record history only while monitoring is enabled. Never before.
            if cfg.record_history
                && (self.last_sample_epoch == 0
                    || epoch - self.last_sample_epoch >= cfg.sample_seconds)
            {
                let sample = snapshot.to_history_sample(epoch);
                let inserted = self
                    .db
                    .lock()
                    .map(|db| db.insert_battery_sample(&sample).is_ok())
                    .unwrap_or(false);
                if inserted {
                    self.last_sample_epoch = epoch;
                    self.send(AppEvent::HistoryUpdated);
                }
            }
            if self.last_prune_epoch == 0 || epoch - self.last_prune_epoch >= 43_200 {
                self.last_prune_epoch = epoch;
                let cutoff = epoch - cfg.retention_days * 86_400;
                if let Ok(db) = self.db.lock() {
                    let _ = db.prune_battery_samples(cutoff);
                }
            }
            if cfg.notifications && cfg.low_battery_notifications {
                let low = snapshot.power_source == PowerSource::Battery
                    && snapshot
                        .percent
                        .is_some_and(|p| p <= cfg.low_battery_percent)
                    && !snapshot.charging;
                if low && !self.low_notified {
                    self.low_notified = true;
                    self.send(AppEvent::LowBattery(snapshot.clone()));
                } else if !low {
                    let recovered = snapshot.power_source == PowerSource::Ac
                        || snapshot.charging
                        || snapshot
                            .percent
                            .is_none_or(|p| p > cfg.low_battery_percent.saturating_add(5));
                    if recovered {
                        self.low_notified = false;
                    }
                }
            } else {
                self.low_notified = false;
            }
        } else {
            self.low_notified = false;
        }
        self.send(AppEvent::Battery(snapshot));

        // Auto optimization.
        if cfg.auto_optimize && memory.total_bytes > 0 {
            let interval_due = cfg.auto_mode == AutoMode::Interval
                && epoch - self.last_auto_epoch >= cfg.interval_minutes.max(1) * 60;
            let threshold_due = cfg.auto_mode == AutoMode::Threshold
                && memory.free_percent() <= cfg.free_threshold_percent as f32;
            let cooldown = if cfg.auto_mode == AutoMode::Threshold {
                600
            } else {
                60
            };
            if (interval_due || threshold_due) && epoch - self.last_auto_clean_epoch >= cooldown {
                self.last_auto_epoch = epoch;
                self.last_auto_clean_epoch = epoch;
                let trigger = match cfg.auto_mode {
                    AutoMode::Interval => "Auto (interval)",
                    AutoMode::Threshold => "Auto (low memory)",
                };
                self.execute_clean(
                    cfg.areas,
                    cfg.exclusions.clone(),
                    trigger,
                    cfg.run_on_low_priority,
                );
            }
        }
    }

    /// Poll wireless devices, keep their state across missed polls, and store
    /// meaningful history samples plus charging sessions when history is on.
    fn poll_wireless(&mut self) {
        let cfg = self.cfg();
        if !cfg.wireless_enabled {
            if self.wireless_was_enabled {
                self.wireless_was_enabled = false;
                self.wireless_tracker = DeviceTracker::default();
                self.last_wireless_saved.clear();
                self.send(AppEvent::Wireless(Vec::new()));
            }
            return;
        }
        self.wireless_was_enabled = true;
        let epoch = Utc::now().timestamp();
        let fresh = wireless::poll_devices();
        let devices = self.wireless_tracker.update(fresh, epoch);

        if cfg.wireless_record_history && !devices.is_empty() {
            if let Ok(db) = self.db.lock() {
                for d in &devices {
                    // Only real readings are stored. Connected/sleep changes that
                    // carry the last reading are stored once when they happen.
                    let reading = d.percent.is_some();
                    let prev = self.last_wireless_saved.get(&d.id).copied();
                    let changed = match prev {
                        None => reading,
                        Some((ts, pct, charging, connected)) => {
                            pct != d.percent
                                || charging != d.charging
                                || connected != d.connected
                                || (reading && epoch - ts >= 300)
                        }
                    };
                    if changed {
                        let sample = WirelessSample {
                            device_id: d.id.clone(),
                            ts: epoch,
                            percent: d.percent,
                            charging: d.charging && d.connected && !d.sleeping,
                            connected: d.connected,
                        };
                        if db.insert_wireless_sample(&sample).is_ok() {
                            self.last_wireless_saved.insert(
                                d.id.clone(),
                                (epoch, d.percent, sample.charging, d.connected),
                            );
                        }
                    }
                    // Charging session tracking.
                    let open = db.open_charging_session(&d.id).ok().flatten();
                    let charging_now = d.charging && d.connected && !d.sleeping;
                    match (charging_now, open) {
                        (true, None) => {
                            let _ = db.start_charging_session(&d.id, epoch, d.percent);
                        }
                        (false, Some(session)) => {
                            let completed = d.connected && d.percent == Some(100);
                            let _ =
                                db.finish_charging_session(session.id, epoch, d.percent, completed);
                        }
                        _ => {}
                    }
                }
                if self.last_wireless_prune_epoch == 0
                    || epoch - self.last_wireless_prune_epoch >= 43_200
                {
                    self.last_wireless_prune_epoch = epoch;
                    let cutoff = epoch - cfg.wireless_retention_days * 86_400;
                    let _ = db.prune_wireless_samples(cutoff);
                }
            }
        } else if cfg.wireless_record_history && devices.is_empty() {
            // Keep pruning even when no device is currently visible.
        }
        self.send(AppEvent::Wireless(devices));
    }

    /// Measure real interface throughput on one shared worker thread. When the
    /// feature is off, no counters are read and the UI receives an empty value.
    fn poll_network(&mut self) {
        let cfg = self.cfg();
        if !cfg.network_enabled {
            if self.network_was_enabled {
                self.network_was_enabled = false;
                let reading = self.network_tracker.mark_unavailable();
                if let Ok(mut status) = self.status.lock() {
                    status.network = reading;
                }
                self.send(AppEvent::Network(reading));
            }
            return;
        }
        self.network_was_enabled = true;
        let reading = match network::read_interface_totals() {
            Some(totals) => self.network_tracker.update(totals),
            None => self.network_tracker.mark_unavailable(),
        };
        if let Ok(mut status) = self.status.lock() {
            status.network = reading;
        }
        self.send(AppEvent::Network(reading));
    }

    fn execute_clean(
        &mut self,
        areas: CleanAreas,
        exclusions: Vec<String>,
        trigger: &str,
        low_priority: bool,
    ) {
        if let Ok(mut status) = self.status.lock() {
            status.cleaning = true;
        }
        self.send(AppEvent::CleanStarted);
        if low_priority {
            set_priority_low(true);
        }
        let report = clean_memory(&areas, &exclusions, trigger);
        if low_priority {
            set_priority_low(false);
        }
        if let Ok(mut status) = self.status.lock() {
            status.cleaning = false;
            status.memory = report.after;
        }
        // When the main window is hidden, eframe does not repaint, so show the
        // real result through a native tray notification instead.
        if !platform::main_window_shown() {
            let (title, body, warning) = if report.ok {
                if report.freed_bytes > 0 {
                    (
                        "Memory optimized".to_string(),
                        format!(
                            "{} freed · {}% of memory in use",
                            format::bytes(report.freed_bytes),
                            report.after.used_percent.clamp(0.0, 100.0).round()
                        ),
                        false,
                    )
                } else {
                    (
                        "Memory optimized".to_string(),
                        format!(
                            "Run complete · {} available",
                            format::bytes(report.after.available_bytes)
                        ),
                        false,
                    )
                }
            } else {
                (
                    "Memory optimization failed".to_string(),
                    report.summary.clone(),
                    true,
                )
            };
            platform::notify_tray_status(self.status.as_ref(), &title, &body, warning);
        }
        let areas_label = report.areas_label();
        let inserted = self
            .db
            .lock()
            .map(|db| {
                db.insert_clean_event(
                    report.requested_at,
                    report.freed_bytes,
                    report.before.available_bytes,
                    report.after.available_bytes,
                    report.duration_ms,
                    trigger,
                    &areas_label,
                    report.ok,
                )
                .is_ok()
            })
            .unwrap_or(false);
        if inserted {
            self.send(AppEvent::HistoryUpdated);
        }
        self.send(AppEvent::CleanFinished(report));
    }
}

#[cfg(windows)]
fn set_priority_low(low: bool) {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass};
    // IDLE_PRIORITY_CLASS = 0x40, NORMAL_PRIORITY_CLASS = 0x20.
    unsafe {
        SetPriorityClass(GetCurrentProcess(), if low { 0x40 } else { 0x20 });
    }
}

#[cfg(not(windows))]
fn set_priority_low(_low: bool) {}
