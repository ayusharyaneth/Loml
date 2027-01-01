//! Background worker: polls live memory/battery/process data, records battery
//! history, runs optimizations and auto-optimization, and posts events to the UI.

use crate::platform::{CleanOutcome, SharedStatus};
use chrono::{Local, TimeZone, Utc};
use deryxen_core::battery::{BatterySnapshot, PowerSource};
use deryxen_core::battery_win::read_battery_snapshot;
use deryxen_core::battery_win::{read_battery_details, BatteryDetails};
use deryxen_core::cpu::CpuSampler;
use deryxen_core::history::HistoryStore;
use deryxen_core::memory::{
    clean_memory_with_progress, memory_stats, AreaResult, CleanArea, CleanReport, CleanUpdate,
    MemoryStats,
};
use deryxen_core::network::{self, NetworkSpeed, SpeedTracker};
use deryxen_core::process::{top_processes, ProcessInfo};
use deryxen_core::settings::CleanAreas;
use deryxen_core::settings::{AutoMode, Settings};
use deryxen_core::wellbeing::{self, ForegroundState, TrackerConfig, UsageSegment, UsageTracker};
use eframe::egui;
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
    pub network_enabled: bool,
    pub network_poll_ms: u64,
    pub wellbeing_enabled: bool,
    pub wellbeing_idle_ms: u32,
    pub wellbeing_exclusions: Vec<String>,
    /// True while the Live CPU Usage Watcher is enabled.
    pub cpu_watcher_enabled: bool,
    /// True while automatic scheduled memory optimization is enabled.
    pub scheduled_optimize: bool,
    /// Recurring interval for scheduled optimization, in seconds.
    pub scheduled_interval_secs: i64,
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
            network_enabled: s.network.enabled,
            network_poll_ms: s.network.interval_ms.clamp(500, 5000) as u64,
            wellbeing_enabled: s.wellbeing.enabled,
            wellbeing_idle_ms: s.wellbeing.idle_seconds.saturating_mul(1000),
            wellbeing_exclusions: s.wellbeing.exclusions.clone(),
            cpu_watcher_enabled: s.tray_monitoring.cpu,
            scheduled_optimize: s.auto_memory.enabled && s.auto_memory.validate().is_ok(),
            scheduled_interval_secs: s.auto_memory.interval_seconds().max(5 * 60) as i64,
        }
    }
}

pub enum WorkerCmd {
    Clean {
        areas: CleanAreas,
        exclusions: Vec<String>,
        trigger: String,
    },
    /// Stop the worker at application exit.
    Shutdown,
}

pub enum AppEvent {
    Memory(MemoryStats),
    Battery(BatterySnapshot),
    Processes(Vec<ProcessInfo>),
    CleanStarted {
        trigger: String,
        before: MemoryStats,
        areas: Vec<CleanArea>,
    },
    CleanProgress(AreaResult),
    CleanFinished(CleanReport),
    HistoryUpdated,
    LowBattery(BatterySnapshot),
    /// Fresh live network throughput reading.
    Network(NetworkSpeed),
    /// New screen-time rows were stored; refresh the Digital Wellbeing view.
    WellbeingUpdated,
}

pub fn spawn_worker(
    ctx: egui::Context,
    db: Arc<Mutex<HistoryStore>>,
    config: Arc<Mutex<RuntimeConfig>>,
    status: Arc<Mutex<SharedStatus>>,
    evt_tx: Sender<AppEvent>,
) -> (Sender<WorkerCmd>, JoinHandle<()>) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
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
                network_tracker: SpeedTracker::default(),
                network_was_enabled: true,
                wellbeing: WellbeingRecorder::new(),
                cpu_sampler: CpuSampler::new(),
                schedule: ScheduleState::new(),
                next_schedule_check: Instant::now(),
                last_clean_at: None,
            };
            worker.run();
        }) {
        Ok(handle) => handle,
        Err(err) => {
            eprintln!("Deryxen worker thread could not start: {err}");
            return (cmd_tx, std::thread::spawn(|| {}));
        }
    };
    (cmd_tx, handle)
}

struct Worker {
    ctx: egui::Context,
    db: Arc<Mutex<HistoryStore>>,
    config: Arc<Mutex<RuntimeConfig>>,
    status: Arc<Mutex<SharedStatus>>,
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
    network_tracker: SpeedTracker,
    network_was_enabled: bool,
    wellbeing: WellbeingRecorder,
    cpu_sampler: CpuSampler,
    schedule: ScheduleState,
    next_schedule_check: Instant,
    last_clean_at: Option<Instant>,
}

/// Minimum gap between any two timer checks on the worker thread.
const SCHEDULE_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// Recurring timer for automatic scheduled memory optimization. It lives on
/// the existing worker thread, so there is only one scheduler instance and it
/// keeps running while the main window is minimized or hidden.
pub(crate) struct ScheduleState {
    key: (bool, i64),
    next_due: Option<Instant>,
    initialized: bool,
}

impl ScheduleState {
    pub(crate) fn new() -> Self {
        Self {
            key: (false, 0),
            next_due: None,
            initialized: false,
        }
    }

    /// Apply the current enabled flag and interval. A change resets the next
    /// execution time so a new interval takes effect immediately.
    pub(crate) fn sync(&mut self, enabled: bool, interval_secs: i64, now: Instant) {
        let interval_secs = interval_secs.max(5 * 60);
        let key = (enabled, interval_secs);
        if !self.initialized || self.key != key {
            self.initialized = true;
            self.key = key;
            self.next_due = if enabled {
                Some(now + Duration::from_secs(interval_secs as u64))
            } else {
                None
            };
        }
    }

    /// True once the current interval elapsed. Advances the next due time so
    /// one due period triggers one optimization.
    pub(crate) fn due(&mut self, now: Instant) -> bool {
        let (enabled, interval_secs) = self.key;
        if !enabled {
            return false;
        }
        match self.next_due {
            Some(due) if now >= due => {
                self.next_due = Some(now + Duration::from_secs(interval_secs.max(1) as u64));
                true
            }
            _ => false,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn is_armed(&self) -> bool {
        self.key.0 && self.next_due.is_some()
    }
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
        let mut next_network = now;
        let mut next_wellbeing = now;
        let mut next_cpu = now;
        self.last_auto_epoch = Utc::now().timestamp();
        loop {
            let now = Instant::now();
            // Refresh live memory for the main window and the Optimizer.
            if now >= next_memory {
                let memory = memory_stats();
                if let Ok(mut status) = self.status.lock() {
                    status.memory = memory;
                }
                // Keep the Live Memory Watcher tray icon current even while
                // the main window is minimized or hidden.
                crate::watcher::update_memory(&memory);
                self.send(AppEvent::Memory(memory));
                next_memory = Instant::now() + Duration::from_secs(2);
            }
            // Sample CPU only while the Live CPU Usage Watcher is enabled.
            if now >= next_cpu {
                if self.cfg().cpu_watcher_enabled {
                    let stats = self.cpu_sampler.sample();
                    crate::watcher::update_cpu(&stats);
                } else {
                    self.cpu_sampler.reset();
                    crate::watcher::reset_cpu();
                }
                next_cpu = Instant::now() + Duration::from_secs(1);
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
            if now >= next_network {
                self.poll_network();
                let cfg = self.cfg();
                next_network =
                    Instant::now() + Duration::from_millis(cfg.network_poll_ms.clamp(500, 5000));
            }
            if now >= next_wellbeing {
                self.poll_wellbeing();
                next_wellbeing = Instant::now() + Duration::from_secs(1);
            }
            // Automatic scheduled memory optimization. Checked at most once a
            // second on this worker thread and only while enabled.
            if Instant::now() >= self.next_schedule_check {
                let check_now = Instant::now();
                self.next_schedule_check = check_now + SCHEDULE_CHECK_INTERVAL;
                let cfg = self.cfg();
                self.schedule.sync(
                    cfg.scheduled_optimize,
                    cfg.scheduled_interval_secs,
                    check_now,
                );
                if self.schedule.due(check_now) {
                    let cleaning = self.status.lock().map(|s| s.cleaning).unwrap_or(true);
                    let recently_cleaned = self
                        .last_clean_at
                        .is_some_and(|at| check_now.duration_since(at) < Duration::from_secs(60));
                    // Never overlap another optimization or run back-to-back.
                    if !cleaning && !recently_cleaned {
                        self.execute_clean(
                            cfg.areas,
                            cfg.exclusions.clone(),
                            "Auto (scheduled)",
                            cfg.run_on_low_priority,
                        );
                        let refresh = Instant::now();
                        next_poll = refresh;
                        next_processes = refresh;
                        next_memory = refresh;
                        next_network = refresh;
                    }
                }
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
                    next_network = Instant::now();
                }
                Ok(WorkerCmd::Shutdown) => {
                    crate::watcher::finish_memory_optimization();
                    self.finish_wellbeing();
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    crate::watcher::finish_memory_optimization();
                    self.finish_wellbeing();
                    break;
                }
            }
        }
    }

    fn poll(&mut self) {
        let cfg = self.cfg();
        let epoch = Utc::now().timestamp();
        // The run loop refreshes live memory every two seconds into the
        // shared status, so the optimizer and auto optimization stay current.
        let memory = self
            .status
            .lock()
            .map(|status| status.memory)
            .unwrap_or_else(|_| memory_stats());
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
            // The dedicated Automatic Memory Optimization scheduler owns the
            // interval mode when it is enabled, so do not schedule twice.
            let interval_due = cfg.auto_mode == AutoMode::Interval
                && !cfg.scheduled_optimize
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

    /// Measure real interface throughput on one shared worker thread. When the
    /// feature is off, no counters are read and the UI receives an empty value.
    fn poll_network(&mut self) {
        let cfg = self.cfg();
        if !cfg.network_enabled {
            if self.network_was_enabled {
                self.network_was_enabled = false;
                let reading = self.network_tracker.mark_unavailable();
                self.send(AppEvent::Network(reading));
            }
            return;
        }
        self.network_was_enabled = true;
        let reading = match network::read_interface_totals() {
            Some(totals) => self.network_tracker.update(totals),
            None => self.network_tracker.mark_unavailable(),
        };
        self.send(AppEvent::Network(reading));
    }

    /// Track the foreground app once a second. This is cheap: one window
    /// lookup, one process query and one last-input query. It does not touch
    /// the UI thread. Segments are written at app switches and every 15 s.
    fn poll_wellbeing(&mut self) {
        let cfg = self.cfg();
        let epoch_ms = Utc::now().timestamp_millis();
        let state = if cfg.wellbeing_enabled {
            wellbeing::read_foreground_state()
        } else {
            // No Windows query while tracking is off.
            ForegroundState::default()
        };
        let tracker_cfg = TrackerConfig {
            idle_ms: cfg.wellbeing_idle_ms.max(5_000),
            max_gap_ms: 5_000,
        };
        let wrote = match self.db.lock() {
            Ok(db) => process_wellbeing_tick(
                &mut self.wellbeing,
                &db,
                epoch_ms,
                &state,
                &tracker_cfg,
                &cfg.wellbeing_exclusions,
                cfg.wellbeing_enabled,
                &Local,
            ),
            Err(_) => false,
        };
        if wrote {
            self.send(AppEvent::WellbeingUpdated);
        }
    }

    /// Store the current in-progress app segment on shutdown.
    fn finish_wellbeing(&mut self) {
        let epoch_ms = Utc::now().timestamp_millis();
        let wrote = match self.db.lock() {
            Ok(db) => finish_wellbeing_tracking(&mut self.wellbeing, &db, epoch_ms, &Local),
            Err(_) => false,
        };
        if wrote {
            self.send(AppEvent::WellbeingUpdated);
        }
    }

    fn execute_clean(
        &mut self,
        areas: CleanAreas,
        exclusions: Vec<String>,
        trigger: &str,
        low_priority: bool,
    ) {
        // One lifecycle for manual, hotkey, Optimizer, tray and scheduled runs:
        // Idle -> Optimizing -> Refreshing -> Idle. The Live Memory Watcher is
        // grey from here until the refreshed measurement is stored.
        crate::watcher::begin_memory_optimization();
        if let Ok(mut status) = self.status.lock() {
            status.cleaning = true;
        }
        if low_priority {
            set_priority_low(true);
        }
        let tx = &self.tx;
        let ctx = &self.ctx;
        let report = clean_memory_with_progress(&areas, &exclusions, trigger, |update| {
            let event = match update {
                CleanUpdate::Started {
                    before,
                    elevated: _,
                    areas,
                } => AppEvent::CleanStarted {
                    trigger: trigger.to_string(),
                    before,
                    areas,
                },
                CleanUpdate::Area(result) => AppEvent::CleanProgress(result),
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
        if low_priority {
            set_priority_low(false);
        }
        // Refresh the live memory measurement before returning to green.
        crate::watcher::mark_memory_refreshing();
        let refreshed = memory_stats();
        let final_memory = if refreshed.total_bytes > 0 {
            refreshed
        } else {
            report.after
        };
        crate::watcher::update_memory(&final_memory);
        crate::watcher::finish_memory_optimization();
        let areas_ok = report.areas.iter().filter(|a| a.ok).count();
        let areas_total = report.areas.len();
        if let Ok(mut status) = self.status.lock() {
            status.cleaning = false;
            status.memory = final_memory;
            status.last_clean = Some(CleanOutcome {
                requested_at: report.requested_at,
                ok: report.ok,
                freed_bytes: report.freed_bytes,
                before: report.before,
                after: report.after,
                summary: report.summary.clone(),
                trigger: report.trigger.clone(),
                areas_ok,
                areas_total,
            });
        }
        self.last_clean_at = Some(Instant::now());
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
                    report.failed_count() as u32,
                    report.skipped_count() as u32,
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

/// Flush interval for an in-progress app segment, in milliseconds.
const WELLBEING_FLUSH_MS: i64 = 15_000;

/// Tracking state kept between worker ticks. It is separate from the worker
/// thread so the worker-to-database path can be tested without Windows APIs.
pub(crate) struct WellbeingRecorder {
    tracker: UsageTracker,
    was_enabled: bool,
    last_flush_ms: i64,
}

impl WellbeingRecorder {
    pub(crate) fn new() -> Self {
        Self {
            tracker: UsageTracker::new(),
            was_enabled: false,
            last_flush_ms: 0,
        }
    }

    /// Feed one observation and return the segments that are ready to store.
    /// Handles enable/disable transitions and the periodic flush.
    pub(crate) fn tick(
        &mut self,
        now_ms: i64,
        state: &ForegroundState,
        cfg: &TrackerConfig,
        exclusions: &[String],
        enabled: bool,
    ) -> Vec<UsageSegment> {
        if !enabled {
            if self.was_enabled {
                self.was_enabled = false;
                return self.tracker.stop(now_ms);
            }
            return Vec::new();
        }
        if !self.was_enabled {
            self.was_enabled = true;
            let _ = self.tracker.stop(now_ms);
        }
        let mut segments = self.tracker.update(now_ms, state, cfg, exclusions);
        if now_ms - self.last_flush_ms >= WELLBEING_FLUSH_MS {
            self.last_flush_ms = now_ms;
            segments.extend(self.tracker.flush(now_ms));
        }
        segments
    }

    /// Flush and clear all state on shutdown.
    pub(crate) fn finish(&mut self, now_ms: i64) -> Vec<UsageSegment> {
        self.tracker.stop(now_ms)
    }
}

/// Store finished segments in the local database, split at local midnight of
/// the given time zone. Returns true when at least one row was written.
pub(crate) fn store_usage<Tz: TimeZone>(
    db: &HistoryStore,
    segments: &[UsageSegment],
    tz: &Tz,
) -> bool {
    let mut wrote = false;
    for segment in segments {
        for (day, ms) in wellbeing::split_interval_by_day(segment.start_ms, segment.end_ms, tz) {
            if ms <= 0 {
                continue;
            }
            if db
                .add_app_usage(
                    &day,
                    &segment.app.key,
                    &segment.app.name,
                    segment.app.path.as_deref(),
                    ms,
                )
                .is_ok()
            {
                wrote = true;
            }
        }
    }
    wrote
}

/// One worker tracking step: feed the sample, then write finished segments.
#[allow(clippy::too_many_arguments)]
pub(crate) fn process_wellbeing_tick<Tz: TimeZone>(
    recorder: &mut WellbeingRecorder,
    db: &HistoryStore,
    now_ms: i64,
    state: &ForegroundState,
    cfg: &TrackerConfig,
    exclusions: &[String],
    enabled: bool,
    tz: &Tz,
) -> bool {
    let segments = recorder.tick(now_ms, state, cfg, exclusions, enabled);
    store_usage(db, &segments, tz)
}

/// Shutdown step: flush the in-progress segment into the database.
pub(crate) fn finish_wellbeing_tracking<Tz: TimeZone>(
    recorder: &mut WellbeingRecorder,
    db: &HistoryStore,
    now_ms: i64,
    tz: &Tz,
) -> bool {
    let segments = recorder.finish(now_ms);
    store_usage(db, &segments, tz)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use deryxen_core::wellbeing::app_from_path;

    /// Fixed epoch milliseconds for the tests. With UTC this is 16:00 in the
    /// afternoon, far from midnight.
    const T0: i64 = 1_800_000_000_000;

    fn cfg() -> TrackerConfig {
        TrackerConfig::default()
    }

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    fn day_of(ms: i64, tz: &FixedOffset) -> String {
        tz.timestamp_millis_opt(ms)
            .single()
            .unwrap()
            .date_naive()
            .format("%Y-%m-%d")
            .to_string()
    }

    fn active(name: &str) -> ForegroundState {
        ForegroundState {
            app: Some(app_from_path(&format!(r"C:\Apps\{name}"))),
            idle_ms: 0,
        }
    }

    fn idle(name: &str, idle_ms: u32) -> ForegroundState {
        ForegroundState {
            app: Some(app_from_path(&format!(r"C:\Apps\{name}"))),
            idle_ms,
        }
    }

    fn step_cfg(
        recorder: &mut WellbeingRecorder,
        db: &HistoryStore,
        now_ms: i64,
        state: &ForegroundState,
        cfg: &TrackerConfig,
        exclusions: &[String],
        enabled: bool,
    ) -> bool {
        process_wellbeing_tick(
            recorder,
            db,
            now_ms,
            state,
            cfg,
            exclusions,
            enabled,
            &utc(),
        )
    }

    fn step(
        recorder: &mut WellbeingRecorder,
        db: &HistoryStore,
        now_ms: i64,
        state: &ForegroundState,
        exclusions: &[String],
        enabled: bool,
    ) -> bool {
        step_cfg(recorder, db, now_ms, state, &cfg(), exclusions, enabled)
    }

    fn day_total(db: &HistoryStore, day: &str) -> i64 {
        db.app_usage_day_total(day).unwrap()
    }

    #[test]
    fn worker_ticks_store_usage_at_flush_and_app_switch() {
        let db = HistoryStore::open_in_memory().unwrap();
        let mut recorder = WellbeingRecorder::new();
        let exclusions: Vec<String> = Vec::new();
        let day = day_of(T0, &utc());

        // Five seconds in Notepad stay in memory until the 15 second flush.
        for sec in 0..=4 {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &active("notepad.exe"),
                &exclusions,
                true
            ));
        }
        assert!(db.app_usage_for_day(&day).unwrap().is_empty());

        // One tick per second until the flush interval. No row is written yet.
        for sec in 5..=14 {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &active("notepad.exe"),
                &exclusions,
                true
            ));
        }
        assert!(db.app_usage_for_day(&day).unwrap().is_empty());

        // The flush stores the in-progress segment once.
        assert!(step(
            &mut recorder,
            &db,
            T0 + 15_000,
            &active("notepad.exe"),
            &exclusions,
            true
        ));
        let rows = db.app_usage_for_day(&day).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].app_key, "notepad.exe");
        assert_eq!(rows[0].app_name, "notepad");
        assert_eq!(rows[0].app_path.as_deref(), Some(r"C:\Apps\notepad.exe"));
        assert_eq!(rows[0].duration_ms, 15_000);

        // The switch after the flush starts Code at the flush time. The
        // in-progress Code segment is written only on the next switch, flush
        // or shutdown, so this tick adds no row.
        assert!(!step(
            &mut recorder,
            &db,
            T0 + 16_000,
            &active("code.exe"),
            &exclusions,
            true
        ));
        for sec in 17..=20 {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &active("code.exe"),
                &exclusions,
                true
            ));
        }
        assert_eq!(day_total(&db, &day), 15_000);

        // Shutdown flush stores the remaining Code time.
        assert!(finish_wellbeing_tracking(
            &mut recorder,
            &db,
            T0 + 20_000,
            &utc()
        ));
        let rows = db.app_usage_for_day(&day).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].app_key, "notepad.exe");
        assert_eq!(rows[0].duration_ms, 15_000);
        assert_eq!(rows[1].app_key, "code.exe");
        assert_eq!(rows[1].duration_ms, 5_000);
        assert_eq!(day_total(&db, &day), 20_000);
    }

    #[test]
    fn disable_flushes_current_app_and_enable_resumes_without_the_gap() {
        let db = HistoryStore::open_in_memory().unwrap();
        let mut recorder = WellbeingRecorder::new();
        let exclusions: Vec<String> = Vec::new();
        let day = day_of(T0, &utc());
        let state = active("notepad.exe");

        // Two seconds of tracking, then the user turns tracking off.
        for sec in 0..=2 {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &state,
                &exclusions,
                true
            ));
        }
        assert_eq!(day_total(&db, &day), 0);
        assert!(step(
            &mut recorder,
            &db,
            T0 + 3_000,
            &state,
            &exclusions,
            false
        ));
        assert_eq!(day_total(&db, &day), 2_000);

        // While disabled, active foreground samples add nothing.
        for sec in 4..=6 {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &state,
                &exclusions,
                false
            ));
        }
        assert_eq!(day_total(&db, &day), 2_000);

        // Re-enabling starts a fresh segment. The disabled minute is not counted.
        assert!(!step(
            &mut recorder,
            &db,
            T0 + 60_000,
            &state,
            &exclusions,
            true
        ));
        assert!(!step(
            &mut recorder,
            &db,
            T0 + 61_000,
            &state,
            &exclusions,
            true
        ));
        assert!(!step(
            &mut recorder,
            &db,
            T0 + 62_000,
            &state,
            &exclusions,
            true
        ));
        assert!(finish_wellbeing_tracking(
            &mut recorder,
            &db,
            T0 + 62_000,
            &utc()
        ));
        let rows = db.app_usage_for_day(&day).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].duration_ms, 4_000);
    }

    #[test]
    fn tracking_that_starts_disabled_counts_only_after_enable() {
        let db = HistoryStore::open_in_memory().unwrap();
        let mut recorder = WellbeingRecorder::new();
        let exclusions: Vec<String> = Vec::new();
        let day = day_of(T0, &utc());
        let state = active("notepad.exe");

        for sec in 0..=2 {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &state,
                &exclusions,
                false
            ));
        }
        assert_eq!(day_total(&db, &day), 0);

        for sec in 10..=12 {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &state,
                &exclusions,
                true
            ));
        }
        assert!(finish_wellbeing_tracking(
            &mut recorder,
            &db,
            T0 + 12_000,
            &utc()
        ));
        let rows = db.app_usage_for_day(&day).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].duration_ms, 2_000);
    }

    #[test]
    fn shutdown_flush_stores_the_in_progress_segment_once() {
        let db = HistoryStore::open_in_memory().unwrap();
        let mut recorder = WellbeingRecorder::new();
        let exclusions: Vec<String> = Vec::new();
        let day = day_of(T0, &utc());
        let state = active("notepad.exe");

        for sec in 0..=4 {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &state,
                &exclusions,
                true
            ));
        }
        // Nothing reached the database before shutdown.
        assert_eq!(day_total(&db, &day), 0);

        assert!(finish_wellbeing_tracking(
            &mut recorder,
            &db,
            T0 + 4_000,
            &utc()
        ));
        assert_eq!(day_total(&db, &day), 4_000);

        // A second shutdown flush has nothing left to store.
        assert!(!finish_wellbeing_tracking(
            &mut recorder,
            &db,
            T0 + 5_000,
            &utc()
        ));
        assert_eq!(day_total(&db, &day), 4_000);

        // The gap between the flush and the next sample is not counted.
        assert!(!step(
            &mut recorder,
            &db,
            T0 + 10_000,
            &state,
            &exclusions,
            true
        ));
        assert!(!step(
            &mut recorder,
            &db,
            T0 + 11_000,
            &state,
            &exclusions,
            true
        ));
        assert!(finish_wellbeing_tracking(
            &mut recorder,
            &db,
            T0 + 11_000,
            &utc()
        ));
        let rows = db.app_usage_for_day(&day).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].duration_ms, 5_000);
    }

    #[test]
    fn worker_flush_splits_usage_at_local_midnight() {
        let tz = FixedOffset::east_opt(2 * 3_600).unwrap();
        let local_start = chrono::NaiveDate::from_ymd_opt(2026, 12, 22)
            .unwrap()
            .and_hms_opt(23, 59, 50)
            .unwrap();
        // Local 23:59:50 in UTC+02:00 is 21:59:50 UTC.
        let start = local_start.and_utc().timestamp_millis() - 2 * 3_600_000;
        let state = active("notepad.exe");
        let exclusions: Vec<String> = Vec::new();

        let db = HistoryStore::open_in_memory().unwrap();
        let mut recorder = WellbeingRecorder::new();
        for sec in 0..=30 {
            process_wellbeing_tick(
                &mut recorder,
                &db,
                start + sec * 1000,
                &state,
                &cfg(),
                &exclusions,
                true,
                &tz,
            );
        }
        // The flush at +15 s crosses local midnight at +10 s.
        let before = db.app_usage_for_day("2026-12-22").unwrap();
        let after = db.app_usage_for_day("2026-12-23").unwrap();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].duration_ms, 10_000);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].app_key, "notepad.exe");
        assert_eq!(after[0].duration_ms, 20_000);
        assert_eq!(
            db.daily_usage_totals("2026-12-22", "2026-12-23").unwrap(),
            vec![
                ("2026-12-22".to_string(), 10_000),
                ("2026-12-23".to_string(), 20_000)
            ]
        );

        // The same timestamps with no offset stay on 22 December.
        let utc_db = HistoryStore::open_in_memory().unwrap();
        let mut utc_recorder = WellbeingRecorder::new();
        for sec in 0..=30 {
            process_wellbeing_tick(
                &mut utc_recorder,
                &utc_db,
                start + sec * 1000,
                &state,
                &cfg(),
                &exclusions,
                true,
                &utc(),
            );
        }
        assert_eq!(
            utc_db.app_usage_for_day("2026-12-22").unwrap()[0].duration_ms,
            30_000
        );
        assert!(utc_db.app_usage_for_day("2026-12-23").unwrap().is_empty());
    }

    #[test]
    fn exclusions_system_apps_and_missing_foreground_never_reach_the_database() {
        let db = HistoryStore::open_in_memory().unwrap();
        let mut recorder = WellbeingRecorder::new();
        let exclusions = vec!["Chrome.exe".to_string()];
        let day = day_of(T0, &utc());

        // Notepad is counted until the user switches to the excluded browser.
        // The process name matches without regard to letter case.
        assert!(!step(
            &mut recorder,
            &db,
            T0,
            &active("notepad.exe"),
            &exclusions,
            true
        ));
        assert!(!step(
            &mut recorder,
            &db,
            T0 + 1000,
            &active("NOTEPAD.exe"),
            &exclusions,
            true
        ));
        assert!(!step(
            &mut recorder,
            &db,
            T0 + 2000,
            &active("notepad.exe"),
            &exclusions,
            true
        ));
        assert!(db.app_usage_for_day(&day).unwrap().is_empty());

        // Switching to the excluded browser stores Notepad and counts no Chrome time.
        assert!(step(
            &mut recorder,
            &db,
            T0 + 3000,
            &active("chrome.exe"),
            &exclusions,
            true
        ));
        let rows = db.app_usage_for_day(&day).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].app_key, "notepad.exe");
        assert_eq!(rows[0].duration_ms, 2_000);

        // Excluded app, Windows shell, Deryxen itself and no foreground window.
        for (sec, state) in [
            (4, active("chrome.exe")),
            (5, active("explorer.exe")),
            (6, active("deryxen.exe")),
            (7, ForegroundState::default()),
        ] {
            assert!(!step(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &state,
                &exclusions,
                true
            ));
        }
        assert!(!finish_wellbeing_tracking(
            &mut recorder,
            &db,
            T0 + 7000,
            &utc()
        ));
        let rows = db.app_usage_for_day(&day).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].app_key, "notepad.exe");
        assert_eq!(rows[0].duration_ms, 2_000);
    }

    #[test]
    fn idle_time_pauses_worker_tracking_and_resumes_on_input() {
        let db = HistoryStore::open_in_memory().unwrap();
        let mut recorder = WellbeingRecorder::new();
        let exclusions: Vec<String> = Vec::new();
        let day = day_of(T0, &utc());
        let idle_cfg = TrackerConfig {
            idle_ms: 5_000,
            max_gap_ms: 5_000,
        };

        for sec in 0..=3 {
            assert!(!step_cfg(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &active("notepad.exe"),
                &idle_cfg,
                &exclusions,
                true
            ));
        }
        // Five seconds without input reaches the threshold and pauses counting.
        assert!(step_cfg(
            &mut recorder,
            &db,
            T0 + 4_000,
            &idle("notepad.exe", 5_000),
            &idle_cfg,
            &exclusions,
            true
        ));
        assert_eq!(day_total(&db, &day), 3_000);

        // Still away: no new rows.
        for (sec, idle_ms) in [(5, 6_000), (6, 7_000)] {
            assert!(!step_cfg(
                &mut recorder,
                &db,
                T0 + sec * 1000,
                &idle("notepad.exe", idle_ms),
                &idle_cfg,
                &exclusions,
                true
            ));
        }
        assert_eq!(day_total(&db, &day), 3_000);

        // Input returns: counting resumes 300 ms before this sample.
        assert!(!step_cfg(
            &mut recorder,
            &db,
            T0 + 7_000,
            &idle("notepad.exe", 300),
            &idle_cfg,
            &exclusions,
            true
        ));
        assert!(!step_cfg(
            &mut recorder,
            &db,
            T0 + 8_000,
            &active("notepad.exe"),
            &idle_cfg,
            &exclusions,
            true
        ));
        assert!(finish_wellbeing_tracking(
            &mut recorder,
            &db,
            T0 + 8_000,
            &utc()
        ));
        let rows = db.app_usage_for_day(&day).unwrap();
        assert_eq!(rows.len(), 1);
        // 3 s before idle + 1.3 s after returning (6.7 s to 8 s).
        assert_eq!(rows[0].duration_ms, 4_300);
    }

    #[test]
    fn usage_history_survives_a_recorder_restart_on_disk() {
        let path = std::env::temp_dir().join(format!(
            "deryxen-worker-usage-test-{}.db",
            std::process::id()
        ));
        let clean = |path: &std::path::Path| {
            let base = path.display().to_string();
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{base}{suffix}"));
            }
        };
        clean(&path);
        let day = day_of(T0, &utc());
        let exclusions: Vec<String> = Vec::new();

        {
            let db = HistoryStore::open(&path).unwrap();
            let mut recorder = WellbeingRecorder::new();
            for sec in 0..=3 {
                process_wellbeing_tick(
                    &mut recorder,
                    &db,
                    T0 + sec * 1000,
                    &active("notepad.exe"),
                    &cfg(),
                    &exclusions,
                    true,
                    &utc(),
                );
            }
            assert!(finish_wellbeing_tracking(
                &mut recorder,
                &db,
                T0 + 3_000,
                &utc()
            ));
        }

        // Reopen the database with a new recorder, as after an app restart.
        {
            let db = HistoryStore::open(&path).unwrap();
            assert_eq!(db.app_usage_for_day(&day).unwrap()[0].duration_ms, 3_000);
            let mut recorder = WellbeingRecorder::new();
            let restart = T0 + 3_600_000;
            for sec in 0..=2 {
                process_wellbeing_tick(
                    &mut recorder,
                    &db,
                    restart + sec * 1000,
                    &active("code.exe"),
                    &cfg(),
                    &exclusions,
                    true,
                    &utc(),
                );
            }
            assert!(finish_wellbeing_tracking(
                &mut recorder,
                &db,
                restart + 2_000,
                &utc()
            ));
            let rows = db.app_usage_for_day(&day).unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].app_key, "notepad.exe");
            assert_eq!(rows[0].duration_ms, 3_000);
            assert_eq!(rows[1].app_key, "code.exe");
            assert_eq!(rows[1].duration_ms, 2_000);
            assert_eq!(db.app_usage_day_total(&day).unwrap(), 5_000);
        }
        clean(&path);
    }

    #[test]
    fn scheduler_runs_each_preset_and_custom_interval_once_per_period() {
        let t0 = Instant::now();
        let intervals = [
            5 * 60_i64, // 5 minutes
            30 * 60,    // 30 minutes
            60 * 60,    // 1 hour
            120 * 60,   // 2 hours
            15 * 60,    // custom 15 minutes
            3 * 3600,   // custom 3 hours
        ];
        for interval in intervals {
            let mut state = ScheduleState::new();
            state.sync(true, interval, t0);
            assert!(state.is_armed());
            assert!(!state.due(t0));
            assert!(!state.due(t0 + Duration::from_secs(interval as u64 - 1)));
            let due_at = t0 + Duration::from_secs(interval as u64);
            assert!(state.due(due_at), "interval {interval}s must trigger");
            // One due period triggers exactly one run.
            assert!(!state.due(due_at));
            assert!(state.due(due_at + Duration::from_secs(interval as u64)));
        }
    }

    #[test]
    fn scheduler_stays_idle_when_disabled_and_reschedules_on_change() {
        let t0 = Instant::now();
        let mut state = ScheduleState::new();
        state.sync(false, 600, t0);
        assert!(!state.is_armed());
        assert!(!state.due(t0 + Duration::from_secs(86_400)));

        // Enabling schedules the first run one full interval from now.
        state.sync(true, 600, t0);
        assert!(state.is_armed());
        assert!(!state.due(t0 + Duration::from_secs(599)));

        // Changing the interval while active resets the next run.
        let change = t0 + Duration::from_secs(300);
        state.sync(true, 1800, change);
        assert!(!state.due(t0 + Duration::from_secs(600)));
        assert!(!state.due(change + Duration::from_secs(1799)));
        assert!(state.due(change + Duration::from_secs(1800)));

        // Disabling while waiting for the next run clears the timer.
        state.sync(false, 1800, change + Duration::from_secs(1801));
        assert!(!state.is_armed());
        assert!(!state.due(change + Duration::from_secs(90_000)));

        // Re-enabling after a restart starts a fresh interval.
        let restart = change + Duration::from_secs(100_000);
        state.sync(true, 7200, restart);
        assert!(!state.due(restart + Duration::from_secs(7199)));
        assert!(state.due(restart + Duration::from_secs(7200)));
    }

    #[test]
    fn runtime_config_carries_saved_schedule_settings() {
        use deryxen_core::settings::{AutoMemorySettings, IntervalUnit};
        let mut settings = Settings::default();
        assert!(!RuntimeConfig::from(&settings).scheduled_optimize);

        settings.auto_memory = AutoMemorySettings {
            enabled: true,
            value: 15,
            unit: IntervalUnit::Minutes,
        };
        let cfg = RuntimeConfig::from(&settings);
        assert!(cfg.scheduled_optimize);
        assert_eq!(cfg.scheduled_interval_secs, 900);

        settings.auto_memory = AutoMemorySettings {
            enabled: true,
            value: 3,
            unit: IntervalUnit::Hours,
        };
        assert_eq!(
            RuntimeConfig::from(&settings).scheduled_interval_secs,
            10_800
        );

        // Invalid stored values never become an excessive schedule.
        settings.auto_memory.value = 0;
        assert_eq!(RuntimeConfig::from(&settings).scheduled_interval_secs, 300);
    }
}
