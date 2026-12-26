//! Live monitoring watchers that appear as Windows system tray icons.
//!
//! There are two independent indicators, each with its own tray icon:
//! - Live Memory Watcher: overall physical RAM usage.
//! - Live CPU Usage Watcher: overall system CPU utilization.
//!
//! Both use the same compact dark rounded-square icon with bright green
//! whole-number percentage text. The existing background worker supplies the
//! readings, so no extra monitoring threads run. Icons are created and removed
//! on the main thread when the user changes the settings.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::platform::{AppControl, SharedStatus};
#[cfg(windows)]
use crate::worker::WorkerCmd;
use deryxen_core::cpu::CpuStats;
use deryxen_core::memory::MemoryStats;
use deryxen_core::settings::{
    MemoryWatcherClickAction, MemoryWatcherSettings, Settings, TrayMonitoringSettings,
};
use eframe::egui;
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Native tray bitmap size. Windows scales it to the current tray icon size.
pub const ICON_SIZE: u32 = 32;

/// One kind of monitoring indicator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatcherKind {
    Memory,
    Cpu,
}

impl WatcherKind {
    pub const ALL: [WatcherKind; 2] = [WatcherKind::Memory, WatcherKind::Cpu];

    pub fn label(self) -> &'static str {
        match self {
            WatcherKind::Memory => "Live Memory Watcher",
            WatcherKind::Cpu => "Live CPU Usage Watcher",
        }
    }
}

/// Stable tray icon ids so a click can be routed to the watcher that owns it.
pub fn tray_id(kind: WatcherKind) -> &'static str {
    match kind {
        WatcherKind::Memory => "deryxen-memory-watcher",
        WatcherKind::Cpu => "deryxen-cpu-watcher",
    }
}

/// Resolve a tray event id back to its watcher.
pub fn kind_for_tray_id(id: &str) -> Option<WatcherKind> {
    WatcherKind::ALL
        .into_iter()
        .find(|kind| tray_id(*kind) == id)
}

/// What a left click on one watcher icon does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum WatcherClickAction {
    /// Live Memory Watcher: compact Memory Cleaner (Deryxen Optimizer) only.
    OpenMemoryCleaner,
    /// Live CPU Usage Watcher: the main Deryxen window.
    OpenMainWindow,
    /// Do not open any window.
    DoNothing,
}

/// What a left click on one watcher icon does.
///
/// The Live Memory Watcher follows the user's saved preference. The CPU
/// watcher always opens the main window.
#[allow(dead_code)]
pub fn click_action(kind: WatcherKind, settings: &Settings) -> WatcherClickAction {
    match kind {
        WatcherKind::Memory => match settings.memory_watcher.click_action {
            MemoryWatcherClickAction::OpenOptimizer => WatcherClickAction::OpenMemoryCleaner,
            MemoryWatcherClickAction::OpenMainWindow => WatcherClickAction::OpenMainWindow,
            MemoryWatcherClickAction::DoNothing => WatcherClickAction::DoNothing,
        },
        WatcherKind::Cpu => WatcherClickAction::OpenMainWindow,
    }
}

/// Click action for the Live Memory Watcher from its own settings.
#[allow(dead_code)]
pub fn click_action_for_memory(settings: &MemoryWatcherSettings) -> WatcherClickAction {
    match settings.click_action {
        MemoryWatcherClickAction::OpenOptimizer => WatcherClickAction::OpenMemoryCleaner,
        MemoryWatcherClickAction::OpenMainWindow => WatcherClickAction::OpenMainWindow,
        MemoryWatcherClickAction::DoNothing => WatcherClickAction::DoNothing,
    }
}

/// Default click action when no saved settings are available.
#[allow(dead_code)]
pub fn default_click_action(kind: WatcherKind) -> WatcherClickAction {
    click_action(kind, &Settings::default())
}

static MEMORY_CLICK_ACTION: Mutex<MemoryWatcherClickAction> =
    Mutex::new(MemoryWatcherClickAction::OpenOptimizer);

/// Store the selected Live Memory Watcher click behaviour for tray events.
pub fn set_memory_click_action(action: MemoryWatcherClickAction) {
    if let Ok(mut current) = MEMORY_CLICK_ACTION.lock() {
        *current = action;
    }
}

/// Read the selected Live Memory Watcher click behaviour for tray events.
pub fn memory_click_action() -> MemoryWatcherClickAction {
    MEMORY_CLICK_ACTION
        .lock()
        .map(|action| *action)
        .unwrap_or(MemoryWatcherClickAction::OpenOptimizer)
}

/// Centralized memory optimization lifecycle. The Live Memory Watcher shows
/// grey digits while the state is not Idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryOptimizationState {
    Idle,
    Optimizing,
    Refreshing,
}

static MEMORY_OPTIMIZATION_STATE: Mutex<MemoryOptimizationState> =
    Mutex::new(MemoryOptimizationState::Idle);

pub fn memory_optimization_state() -> MemoryOptimizationState {
    MEMORY_OPTIMIZATION_STATE
        .lock()
        .map(|state| *state)
        .unwrap_or(MemoryOptimizationState::Idle)
}

fn set_memory_optimization_state(state: MemoryOptimizationState) {
    if let Ok(mut current) = MEMORY_OPTIMIZATION_STATE.lock() {
        *current = state;
    }
}

/// Optimization started: show the grey refreshing state immediately.
pub fn begin_memory_optimization() {
    set_memory_optimization_state(MemoryOptimizationState::Optimizing);
}

/// Optimization finished and the memory measurement is being refreshed.
pub fn mark_memory_refreshing() {
    set_memory_optimization_state(MemoryOptimizationState::Refreshing);
}

/// Refreshed measurement stored: return the icon to its normal green state.
pub fn finish_memory_optimization() {
    set_memory_optimization_state(MemoryOptimizationState::Idle);
}

/// True while optimization or the following measurement refresh is active.
pub fn memory_is_refreshing() -> bool {
    memory_optimization_state() != MemoryOptimizationState::Idle
}

/// Independent on/off selection for the two tray watchers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraySelection {
    pub memory: bool,
    pub cpu: bool,
}

impl TraySelection {
    pub fn from_settings(settings: &TrayMonitoringSettings) -> Self {
        Self {
            memory: settings.memory,
            cpu: settings.cpu,
        }
    }

    pub fn enabled(&self, kind: WatcherKind) -> bool {
        match kind {
            WatcherKind::Memory => self.memory,
            WatcherKind::Cpu => self.cpu,
        }
    }

    #[allow(dead_code)]
    pub fn any(&self) -> bool {
        self.memory || self.cpu
    }

    pub fn count(&self) -> usize {
        usize::from(self.memory) + usize::from(self.cpu)
    }
}

/// Menu actions that must run on the main UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    OpenOptimizer,
    Settings,
    Exit,
}

static PENDING_ACTIONS: Mutex<Vec<TrayAction>> = Mutex::new(Vec::new());
static HANDLERS_SET: AtomicBool = AtomicBool::new(false);

/// Take the queued tray menu actions. Called by the main app each frame.
pub fn poll_tray_actions() -> Vec<TrayAction> {
    PENDING_ACTIONS
        .lock()
        .map(|mut queue| std::mem::take(&mut *queue))
        .unwrap_or_default()
}

fn key_for(value: Option<u8>) -> String {
    match value {
        Some(percent) => percent.min(100).to_string(),
        None => "unavailable".to_string(),
    }
}

pub fn memory_value(stats: &MemoryStats) -> Option<u8> {
    if stats.total_bytes == 0 {
        None
    } else {
        Some(stats.used_percent_rounded().min(100))
    }
}

/// Key for the memory icon. It changes only when the displayed value or the
/// unavailable state changes.
#[allow(dead_code)]
pub fn memory_icon_key(stats: &MemoryStats) -> String {
    key_for(memory_value(stats))
}

/// Compact hover tooltip for the Live Memory Watcher. It uses the same value
/// as the icon digits.
pub fn memory_tooltip(stats: &MemoryStats) -> String {
    match memory_value(stats) {
        Some(percent) => format!("Physical Memory : {percent}%"),
        None => "Physical Memory : N/A".to_string(),
    }
}

/// Compact hover tooltip for the Live CPU Usage Watcher. It uses the same
/// value as the icon digits.
pub fn cpu_tooltip(stats: &CpuStats) -> String {
    match stats.cpu_rounded() {
        Some(percent) => format!("CPU : {percent}%"),
        None => "CPU : N/A".to_string(),
    }
}

/// 3x7 bitmap glyphs for the tray digits. Each row is one glyph row.
fn glyph(ch: char) -> Option<[&'static str; 7]> {
    Some(match ch {
        '0' => ["###", "#.#", "#.#", "#.#", "#.#", "#.#", "###"],
        '1' => [".#.", "##.", ".#.", ".#.", ".#.", ".#.", "###"],
        '2' => ["###", "..#", "..#", "###", "#..", "#..", "###"],
        '3' => ["###", "..#", "..#", "###", "..#", "..#", "###"],
        '4' => ["#.#", "#.#", "#.#", "###", "..#", "..#", "..#"],
        '5' => ["###", "#..", "#..", "###", "..#", "..#", "###"],
        '6' => ["###", "#..", "#..", "###", "#.#", "#.#", "###"],
        '7' => ["###", "..#", "..#", "..#", "..#", "..#", "..#"],
        '8' => ["###", "#.#", "#.#", "###", "#.#", "#.#", "###"],
        '9' => ["###", "#.#", "#.#", "###", "..#", "..#", "###"],
        'N' => ["#.#", "##.", "#.#", "#.#", "#.#", "#.#", "#.#"],
        'A' => ["###", "#.#", "#.#", "###", "#.#", "#.#", "#.#"],
        '/' => ["..#", "..#", ".#.", ".#.", ".#.", "#..", "#.."],
        _ => return None,
    })
}

/// Render the common watcher icon as top-down RGBA.
///
/// The design is fixed for both indicators: a dark, near-black rounded
/// square with bright green digits, centered and free of extra symbols. One,
/// two and three digit values use a scale that keeps every glyph inside the
/// square.
pub fn percent_icon_rgba(value: Option<u8>) -> (u32, u32, Vec<u8>) {
    percent_icon_rgba_colored(value, [78, 232, 112])
}

/// Grey variant shown on the Live Memory Watcher while memory optimization is
/// running. The square, size and digit layout stay the same as the normal icon.
pub fn percent_icon_rgba_refreshing(value: Option<u8>) -> (u32, u32, Vec<u8>) {
    percent_icon_rgba_colored(value, [156, 162, 172])
}

fn percent_icon_rgba_colored(value: Option<u8>, digits_color: [u8; 3]) -> (u32, u32, Vec<u8>) {
    const N: i32 = ICON_SIZE as i32;
    const SS: i32 = 4;
    const BG: [f32; 3] = [18.0, 20.0, 23.0];
    const EDGE: [f32; 3] = [44.0, 49.0, 55.0];
    let ink = digits_color;

    let mut out = vec![0u8; (ICON_SIZE * ICON_SIZE * 4) as usize];

    // Rounded-square background, supersampled for clean transparent corners.
    for py in 0..N {
        for px in 0..N {
            let mut fill = 0i32;
            let mut edge = 0i32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SS as f32;
                    let hx = 15.0_f32;
                    let r = 6.5_f32;
                    let qx = (x - 16.0).abs() - hx + r;
                    let qy = (y - 16.0).abs() - hx + r;
                    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                        + qx.max(qy).min(0.0)
                        - r;
                    if d <= 0.0 {
                        fill += 1;
                        if d > -1.1 {
                            edge += 1;
                        }
                    }
                }
            }
            if fill > 0 {
                let idx = ((py * N + px) * 4) as usize;
                let e = edge as f32 / fill as f32;
                for channel in 0..3 {
                    let c = BG[channel] + (EDGE[channel] - BG[channel]) * e;
                    out[idx + channel] = c.round().clamp(0.0, 255.0) as u8;
                }
                out[idx + 3] = ((fill as f32 / (SS * SS) as f32) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }

    let text = match value {
        Some(percent) => percent.min(100).to_string(),
        None => "N/A".to_string(),
    };
    let digits = text.chars().count();
    let (scale, gap) = match digits {
        1 => (4, 2),
        2 => (3, 3),
        _ => (2, 2),
    };
    let glyph_w = 3 * scale;
    let total_w = glyph_w * digits as i32 + gap * (digits as i32 - 1);
    let mut x = (N - total_w) / 2;
    let y = (N - 7 * scale) / 2;

    for ch in text.chars() {
        let Some(rows) = glyph(ch) else {
            continue;
        };
        for (ry, row) in rows.iter().enumerate() {
            for (cx, byte) in row.bytes().enumerate() {
                if byte != b'#' {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = x + cx as i32 * scale + sx;
                        let py = y + ry as i32 * scale + sy;
                        if (0..N).contains(&px) && (0..N).contains(&py) {
                            let idx = ((py * N + px) * 4) as usize;
                            out[idx] = ink[0];
                            out[idx + 1] = ink[1];
                            out[idx + 2] = ink[2];
                            out[idx + 3] = 255;
                        }
                    }
                }
            }
        }
        x += glyph_w + gap;
    }
    (ICON_SIZE, ICON_SIZE, out)
}

/// Render the Live Memory Watcher icon as top-down RGBA.
#[allow(dead_code)]
pub fn memory_icon_rgba(stats: &MemoryStats) -> (u32, u32, Vec<u8>) {
    percent_icon_rgba(memory_value(stats))
}

/// Render the Live CPU Usage Watcher icon as top-down RGBA.
#[allow(dead_code)]
pub fn cpu_icon_rgba(stats: &CpuStats) -> (u32, u32, Vec<u8>) {
    percent_icon_rgba(stats.cpu_rounded())
}

static LATEST_MEMORY: Mutex<Option<MemoryStats>> = Mutex::new(None);
static LATEST_CPU: Mutex<Option<CpuStats>> = Mutex::new(None);

#[cfg(windows)]
fn dispatch_ui_action(ctx: &egui::Context, action: TrayAction) {
    if let Ok(mut queue) = PENDING_ACTIONS.lock() {
        queue.push(action);
    }
    // A hidden or minimized window does not repaint on its own. Restore it so
    // eframe runs an update and drains the queued action.
    crate::platform::restore_main_window();
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

#[cfg(windows)]
fn open_optimizer_from_tray(control: &Arc<AppControl>, ctx: &egui::Context) {
    match control.optimizer.get() {
        Some(optimizer) => {
            // Only wake the main window when the Optimizer viewport has not
            // been created yet. An existing Optimizer opens without touching
            // the main window.
            if crate::platform::find_window(
                None,
                Some("Deryxen Optimizer"),
                Some(std::process::id()),
            )
            .is_null()
                && !crate::platform::main_window_shown()
            {
                crate::platform::restore_main_window();
                crate::platform::request_hide_main_after_optimizer();
            }
            optimizer.request_open(ctx);
        }
        None => {
            if !crate::platform::main_window_shown() {
                crate::platform::restore_main_window();
                crate::platform::request_hide_main_after_optimizer();
            }
            crate::platform::request_hide_main_after_optimizer();
            dispatch_ui_action(ctx, TrayAction::OpenOptimizer);
        }
    }
    ctx.request_repaint();
}

#[cfg(windows)]
fn run_tray_optimize(
    control: &Arc<AppControl>,
    status: &Arc<Mutex<SharedStatus>>,
    ctx: &egui::Context,
) {
    let result = match status.lock() {
        Ok(mut status) => crate::platform::begin_clean(&mut status),
        Err(_) => return,
    };
    let Ok((areas, exclusions)) = result else {
        return;
    };
    if control
        .clean_tx
        .send(WorkerCmd::Clean {
            areas,
            exclusions,
            trigger: "Tray".to_string(),
        })
        .is_err()
    {
        if let Ok(mut status) = status.lock() {
            status.cleaning = false;
        }
        return;
    }
    ctx.request_repaint();
}

#[cfg(windows)]
fn install_event_handlers(
    ctx: &egui::Context,
    control: &Arc<AppControl>,
    status: &Arc<Mutex<SharedStatus>>,
) {
    use tray_icon::menu::MenuEvent;
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

    if HANDLERS_SET.swap(true, Ordering::SeqCst) {
        return;
    }
    let control_menu = control.clone();
    let status_menu = status.clone();
    let ctx_menu = ctx.clone();
    MenuEvent::set_event_handler(Some(Box::new(move |event: MenuEvent| {
        match event.id.as_ref() {
            "open_optimizer" => open_optimizer_from_tray(&control_menu, &ctx_menu),
            "open" => dispatch_ui_action(&ctx_menu, TrayAction::Open),
            "optimize" => run_tray_optimize(&control_menu, &status_menu, &ctx_menu),
            "settings" => dispatch_ui_action(&ctx_menu, TrayAction::Settings),
            "quit" => dispatch_ui_action(&ctx_menu, TrayAction::Exit),
            _ => {}
        }
    })));

    let control_click = control.clone();
    let ctx_click = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            id,
            ..
        } = event
        {
            let Some(kind) = kind_for_tray_id(id.as_ref()) else {
                return;
            };
            match kind {
                WatcherKind::Memory => match memory_click_action() {
                    MemoryWatcherClickAction::OpenOptimizer => {
                        open_optimizer_from_tray(&control_click, &ctx_click)
                    }
                    MemoryWatcherClickAction::OpenMainWindow => {
                        dispatch_ui_action(&ctx_click, TrayAction::Open)
                    }
                    MemoryWatcherClickAction::DoNothing => {}
                },
                WatcherKind::Cpu => dispatch_ui_action(&ctx_click, TrayAction::Open),
            }
        }
    }));
}

#[cfg(windows)]
fn clear_event_handlers() {
    use tray_icon::menu::MenuEvent;
    use tray_icon::TrayIconEvent;
    MenuEvent::set_event_handler(None::<fn(MenuEvent)>);
    TrayIconEvent::set_event_handler(None::<fn(TrayIconEvent)>);
    HANDLERS_SET.store(false, Ordering::SeqCst);
}

/// Build the shared context menu for one watcher icon.
#[cfg(windows)]
fn build_menu() -> Option<tray_icon::menu::Menu> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    let menu = Menu::new();
    let open_optimizer = MenuItem::with_id("open_optimizer", "Open Deryxen Optimizer", true, None);
    let open = MenuItem::with_id("open", "Open Deryxen", true, None);
    let optimize = MenuItem::with_id("optimize", "Optimize Memory", true, None);
    let settings = MenuItem::with_id("settings", "Settings", true, None);
    let sep = PredefinedMenuItem::separator();
    let quit = MenuItem::with_id("quit", "Exit Deryxen", true, None);
    menu.append(&open_optimizer).ok()?;
    menu.append(&open).ok()?;
    menu.append(&optimize).ok()?;
    menu.append(&sep).ok()?;
    menu.append(&settings).ok()?;
    menu.append(&sep).ok()?;
    menu.append(&quit).ok()?;
    Some(menu)
}

#[cfg(windows)]
fn initial_value(kind: WatcherKind, status: &Mutex<SharedStatus>) -> (Option<u8>, String) {
    match kind {
        WatcherKind::Memory => {
            let latest = LATEST_MEMORY.lock().ok().and_then(|guard| *guard);
            let stats = latest.unwrap_or_else(|| {
                status
                    .lock()
                    .map(|status| status.memory)
                    .unwrap_or_else(|_| deryxen_core::memory::memory_stats())
            });
            (memory_value(&stats), memory_tooltip(&stats))
        }
        WatcherKind::Cpu => {
            let latest = LATEST_CPU.lock().ok().and_then(|guard| guard.clone());
            match latest {
                Some(stats) => (stats.cpu_rounded(), cpu_tooltip(&stats)),
                None => (None, cpu_tooltip(&CpuStats::default())),
            }
        }
    }
}

/// One live watcher tray icon. The tray library owns the native icon handle
/// and its registration ID, so all updates and cleanup go through its API.
#[cfg(windows)]
struct TrayEntry {
    kind: WatcherKind,
    tray: tray_icon::TrayIcon,
    key: String,
    tooltip: String,
}

/// Create one watcher tray icon.
#[cfg(windows)]
fn create_icon(kind: WatcherKind, status: &Mutex<SharedStatus>) -> Option<TrayEntry> {
    use tray_icon::{Icon, TrayIconBuilder};

    let menu = build_menu()?;
    let (value, tooltip) = initial_value(kind, status);
    let (w, h, rgba) = percent_icon_rgba(value);
    let icon = match Icon::from_rgba(rgba, w, h) {
        Ok(icon) => icon,
        Err(err) => {
            log::error!("{} icon is invalid: {err}", kind.label());
            return None;
        }
    };

    let tray = match TrayIconBuilder::new()
        .with_id(tray_id(kind))
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(tooltip.clone())
        .with_icon(icon)
        .build()
    {
        Ok(tray) => tray,
        Err(err) => {
            log::error!("{} tray icon could not be created: {err}", kind.label());
            return None;
        }
    };
    log::info!("{} tray icon created", kind.label());
    Some(TrayEntry {
        kind,
        tray,
        key: key_for(value),
        tooltip,
    })
}

/// Owns the tray icons on the main thread. `sync` creates missing icons and
/// removes icons for disabled watchers, so each enabled watcher has exactly
/// one icon and no duplicate can exist.
pub struct TrayManager {
    #[cfg(windows)]
    icons: Vec<TrayEntry>,
    #[cfg(windows)]
    status: Arc<Mutex<SharedStatus>>,
}

impl TrayManager {
    pub fn new(
        ctx: egui::Context,
        control: Arc<AppControl>,
        status: Arc<Mutex<SharedStatus>>,
    ) -> Self {
        #[cfg(not(windows))]
        {
            let _ = (ctx, control, status);
            Self {}
        }
        #[cfg(windows)]
        {
            install_event_handlers(&ctx, &control, &status);
            Self {
                icons: Vec::new(),
                status,
            }
        }
    }

    /// Apply the selected watcher configuration immediately.
    pub fn sync(&mut self, selection: TraySelection) {
        #[cfg(not(windows))]
        {
            let _ = selection;
        }
        #[cfg(windows)]
        {
            let mut kept = Vec::new();
            for entry in self.icons.drain(..) {
                if selection.enabled(entry.kind) {
                    kept.push(entry);
                } else {
                    log::info!("{} tray icon removed", entry.kind.label());
                    drop(entry);
                }
            }
            self.icons = kept;

            for kind in WatcherKind::ALL {
                if !selection.enabled(kind) || self.icons.iter().any(|entry| entry.kind == kind) {
                    continue;
                }
                if let Some(entry) = create_icon(kind, &self.status) {
                    self.icons.push(entry);
                }
            }
            debug_assert_eq!(self.icons.len(), selection.count());
        }
    }

    /// Update the existing icons in place from the latest worker readings.
    /// The icon image is rebuilt only when the displayed value changes.
    pub fn refresh(&mut self) {
        #[cfg(not(windows))]
        {}
        #[cfg(windows)]
        {
            use tray_icon::Icon;

            for entry in &mut self.icons {
                let (value, tooltip, refreshing) = match entry.kind {
                    WatcherKind::Memory => {
                        let stats = LATEST_MEMORY
                            .lock()
                            .ok()
                            .and_then(|guard| *guard)
                            .or_else(|| self.status.lock().ok().map(|status| status.memory))
                            .unwrap_or_default();
                        (
                            memory_value(&stats),
                            memory_tooltip(&stats),
                            memory_is_refreshing(),
                        )
                    }
                    WatcherKind::Cpu => {
                        let stats = LATEST_CPU
                            .lock()
                            .ok()
                            .and_then(|guard| guard.clone())
                            .unwrap_or_default();
                        (stats.cpu_rounded(), cpu_tooltip(&stats), false)
                    }
                };
                let key = if refreshing {
                    format!("{}-refreshing", key_for(value))
                } else {
                    key_for(value)
                };
                if key != entry.key {
                    let (w, h, rgba) = if refreshing {
                        percent_icon_rgba_refreshing(value)
                    } else {
                        percent_icon_rgba(value)
                    };
                    match Icon::from_rgba(rgba, w, h) {
                        Ok(icon) => match entry.tray.set_icon(Some(icon)) {
                            Ok(()) => entry.key = key,
                            Err(err) => {
                                log::warn!("{} tray icon update failed: {err}", entry.kind.label())
                            }
                        },
                        Err(err) => {
                            log::warn!("{} tray icon is invalid: {err}", entry.kind.label())
                        }
                    }
                }
                if tooltip != entry.tooltip {
                    match entry.tray.set_tooltip(Some(tooltip.clone())) {
                        Ok(()) => entry.tooltip = tooltip,
                        Err(err) => {
                            log::warn!("{} tray tooltip update failed: {err}", entry.kind.label())
                        }
                    }
                }
            }
        }
    }

    /// Remove every watcher icon and event handler. Dropping each icon asks
    /// the tray library to delete its native registration.
    pub fn shutdown(&mut self) {
        #[cfg(windows)]
        {
            for entry in self.icons.drain(..) {
                log::info!("{} tray icon removed", entry.kind.label());
                drop(entry);
            }
            clear_event_handlers();
        }
    }
}

/// Store the worker's latest memory reading for the main-thread tray update.
pub fn update_memory(stats: &MemoryStats) {
    if let Ok(mut latest) = LATEST_MEMORY.lock() {
        *latest = Some(*stats);
    }
}

/// Read the latest CPU reading cached for the Live CPU Usage Watcher.
pub fn latest_cpu() -> Option<CpuStats> {
    LATEST_CPU.lock().ok().and_then(|guard| guard.clone())
}

/// Store the latest CPU reading for the Live CPU Usage Watcher.
pub fn update_cpu(stats: &CpuStats) {
    if let Ok(mut latest) = LATEST_CPU.lock() {
        *latest = Some(stats.clone());
    }
}

/// Forget the cached CPU reading when the CPU watcher is disabled.
pub fn reset_cpu() {
    if let Ok(mut latest) = LATEST_CPU.lock() {
        *latest = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(percent: f32) -> MemoryStats {
        let total = 16 * 1024 * 1024 * 1024u64;
        let used = (total as f64 * percent as f64 / 100.0) as u64;
        MemoryStats {
            total_bytes: total,
            available_bytes: total - used,
            used_bytes: used,
            used_percent: percent,
            ..Default::default()
        }
    }

    fn cpu(overall: Option<f32>) -> CpuStats {
        CpuStats {
            total_percent: overall,
        }
    }

    fn green_pixels(rgba: &[u8]) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let idx = ((y * ICON_SIZE + x) * 4) as usize;
                let (r, g, b, a) = (rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]);
                if a > 0 && g > 180 && g > r.saturating_add(60) && g > b.saturating_add(40) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    #[test]
    fn icon_has_dark_badge_and_green_digits() {
        let (w, h, rgba) = memory_icon_rgba(&stats(73.0));
        assert_eq!((w, h), (ICON_SIZE, ICON_SIZE));
        assert_eq!(rgba.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        let green = green_pixels(&rgba);
        assert!(!green.is_empty(), "73% must draw bright green digits");
        // Corners stay transparent so the icon reads on light and dark taskbars.
        assert_eq!(rgba[3], 0);
        // Background centre-left is near black.
        let bg = ((16 * ICON_SIZE + 2) * 4) as usize;
        assert!(rgba[bg] < 40 && rgba[bg + 1] < 40 && rgba[bg + 2] < 44);
    }

    #[test]
    fn one_two_and_three_digit_values_fit_without_clipping() {
        for value in [5.0_f32, 73.0, 100.0] {
            let (_, _, rgba) = memory_icon_rgba(&stats(value));
            let green = green_pixels(&rgba);
            assert!(!green.is_empty(), "value {value} must render digits");
            let min_x = green.iter().map(|p| p.0).min().unwrap();
            let max_x = green.iter().map(|p| p.0).max().unwrap();
            let min_y = green.iter().map(|p| p.1).min().unwrap();
            let max_y = green.iter().map(|p| p.1).max().unwrap();
            assert!(
                min_x >= 1 && max_x <= ICON_SIZE - 2,
                "{value} clips horizontally"
            );
            assert!(
                min_y >= 1 && max_y <= ICON_SIZE - 2,
                "{value} clips vertically"
            );
            // The digits stay roughly centered.
            let mid_x = (min_x + max_x) as f32 / 2.0;
            assert!((mid_x - 15.5).abs() <= 3.0, "{value} is not centered");
        }
    }

    #[test]
    fn unavailable_reading_draws_fallback_and_changes_key() {
        let (_, _, rgba) = memory_icon_rgba(&MemoryStats::default());
        assert!(!green_pixels(&rgba).is_empty(), "N/A must be visible");
        assert_eq!(memory_icon_key(&MemoryStats::default()), "unavailable");
        assert_eq!(
            memory_tooltip(&MemoryStats::default()),
            "Physical Memory : N/A"
        );
        let (_, _, cpu_rgba) = cpu_icon_rgba(&CpuStats::default());
        assert!(
            !green_pixels(&cpu_rgba).is_empty(),
            "CPU N/A must be visible"
        );
    }

    #[test]
    fn key_changes_only_when_displayed_percentage_changes() {
        assert_eq!(memory_icon_key(&stats(73.1)), "73");
        assert_eq!(memory_icon_key(&stats(73.4)), "73");
        assert_ne!(memory_icon_key(&stats(73.4)), memory_icon_key(&stats(74.0)));
        assert_eq!(memory_tooltip(&stats(73.0)), "Physical Memory : 73%");
    }

    #[test]
    fn cpu_watcher_uses_official_name_and_tooltip() {
        let reading = cpu(Some(24.2));
        assert_eq!(reading.cpu_rounded(), Some(24));
        assert_eq!(WatcherKind::Cpu.label(), "Live CPU Usage Watcher");
        assert_eq!(WatcherKind::Memory.label(), "Live Memory Watcher");
        assert_eq!(cpu_tooltip(&reading), "CPU : 24%");
        assert_eq!(cpu_tooltip(&CpuStats::default()), "CPU : N/A");
    }

    #[test]
    fn tooltips_are_compact_and_match_the_icon_digits() {
        for percent in [7.0_f32, 24.0, 73.0, 100.0] {
            let mem = stats(percent);
            let mem_tip = memory_tooltip(&mem);
            assert_eq!(
                mem_tip,
                format!("Physical Memory : {}%", memory_value(&mem).unwrap())
            );
            assert!(!mem_tip.contains("Watcher") && !mem_tip.contains("RAM used"));
            let cpu_reading = cpu(Some(percent));
            let cpu_tip = cpu_tooltip(&cpu_reading);
            assert_eq!(
                cpu_tip,
                format!("CPU : {}%", cpu_reading.cpu_rounded().unwrap())
            );
            assert!(!cpu_tip.contains("Watcher") && !cpu_tip.contains("CPU used"));
        }
        // A displayed change updates the tooltip through the same value function.
        assert_ne!(memory_tooltip(&stats(73.0)), memory_tooltip(&stats(74.0)));
        assert_ne!(cpu_tooltip(&cpu(Some(24.0))), cpu_tooltip(&cpu(Some(25.0))));
    }

    #[test]
    fn each_watcher_has_its_own_click_action_and_tray_id() {
        let settings = deryxen_core::settings::Settings::default();
        assert_eq!(
            click_action(WatcherKind::Memory, &settings),
            WatcherClickAction::OpenMemoryCleaner
        );
        assert_eq!(
            click_action(WatcherKind::Cpu, &settings),
            WatcherClickAction::OpenMainWindow
        );
        assert_ne!(
            click_action(WatcherKind::Memory, &settings),
            click_action(WatcherKind::Cpu, &settings)
        );
        assert_eq!(
            kind_for_tray_id(tray_id(WatcherKind::Memory)),
            Some(WatcherKind::Memory)
        );
        assert_eq!(
            kind_for_tray_id(tray_id(WatcherKind::Cpu)),
            Some(WatcherKind::Cpu)
        );
        assert_eq!(kind_for_tray_id("unknown"), None);
        assert_ne!(tray_id(WatcherKind::Memory), tray_id(WatcherKind::Cpu));
    }

    #[test]
    fn grey_refreshing_icon_keeps_layout_and_differs_from_green() {
        let (w, h, green) = percent_icon_rgba(Some(73));
        let (gw, gh, grey) = percent_icon_rgba_refreshing(Some(73));
        assert_eq!((w, h), (gw, gh));
        assert_eq!(green.len(), grey.len());
        assert!(
            !green_pixels(&green).is_empty(),
            "normal icon uses bright green digits"
        );
        assert!(
            green_pixels(&grey).is_empty(),
            "refreshing icon must not use green digits"
        );
        // The grey digits are visible and distinct from the dark background.
        let mut grey_pixels = 0usize;
        for px in grey.chunks_exact(4) {
            if px[3] > 0 && px[0] > 110 && px[0] < 230 && px[1] >= px[0] && px[2] >= px[1] {
                grey_pixels += 1;
            }
        }
        assert!(grey_pixels > 20, "grey digits must be clearly visible");
        // Corners stay transparent in both states.
        assert_eq!(grey[3], 0);
    }

    #[test]
    fn memory_optimization_state_lifecycle_returns_to_idle_on_errors() {
        // Reset first so the test is deterministic.
        finish_memory_optimization();
        assert_eq!(memory_optimization_state(), MemoryOptimizationState::Idle);
        assert!(!memory_is_refreshing());

        begin_memory_optimization();
        assert_eq!(
            memory_optimization_state(),
            MemoryOptimizationState::Optimizing
        );
        assert!(memory_is_refreshing());

        mark_memory_refreshing();
        assert_eq!(
            memory_optimization_state(),
            MemoryOptimizationState::Refreshing
        );
        assert!(memory_is_refreshing());

        // The same finish path runs for success and failure.
        finish_memory_optimization();
        assert_eq!(memory_optimization_state(), MemoryOptimizationState::Idle);
        assert!(!memory_is_refreshing());

        // A failed or cancelled optimization still returns to normal green.
        begin_memory_optimization();
        finish_memory_optimization();
        assert_eq!(memory_optimization_state(), MemoryOptimizationState::Idle);
    }

    #[test]
    fn all_four_watcher_combinations_are_independent() {
        for memory in [false, true] {
            for cpu_on in [false, true] {
                let selection = TraySelection {
                    memory,
                    cpu: cpu_on,
                };
                assert_eq!(selection.enabled(WatcherKind::Memory), memory);
                assert_eq!(selection.enabled(WatcherKind::Cpu), cpu_on);
                assert_eq!(selection.count(), usize::from(memory) + usize::from(cpu_on));
                assert_eq!(selection.any(), memory || cpu_on);
            }
        }
    }

    #[test]
    fn tray_selection_matches_settings_defaults() {
        let settings = TrayMonitoringSettings::default();
        let selection = TraySelection::from_settings(&settings);
        assert!(selection.memory);
        assert!(!selection.cpu);
        assert_eq!(selection.count(), 1);
    }

    #[test]
    fn tray_actions_queue_is_drained() {
        // No actions are queued in tests on non-Windows targets.
        let actions = poll_tray_actions();
        assert!(actions.is_empty());
    }
}
