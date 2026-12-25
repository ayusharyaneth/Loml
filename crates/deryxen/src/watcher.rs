//! Live monitoring watchers that appear as Windows system tray icons.
//!
//! There are three independent indicators, each with its own tray icon:
//! - Live Memory Watcher: overall physical RAM usage.
//! - Live CPU Usage Watcher: overall system CPU utilization.
//! - Live Processor Usage Monitor: average utilization across logical
//!   processors from per-processor counters.
//!
//! All three use the same compact dark rounded-square icon with bright green
//! whole-number percentage text. The existing background worker supplies the
//! readings, so no extra monitoring threads run. Icons are created and removed
//! on the main thread when the user changes the settings.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::platform::{AppControl, SharedStatus};
#[cfg(windows)]
use crate::worker::WorkerCmd;
use deryxen_core::cpu::CpuStats;
use deryxen_core::memory::MemoryStats;
use deryxen_core::settings::TrayMonitoringSettings;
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
    Processor,
}

impl WatcherKind {
    pub const ALL: [WatcherKind; 3] = [
        WatcherKind::Memory,
        WatcherKind::Cpu,
        WatcherKind::Processor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WatcherKind::Memory => "Live Memory Watcher",
            WatcherKind::Cpu => "Live CPU Usage Watcher",
            WatcherKind::Processor => "Live Processor Usage Monitor",
        }
    }
}

/// Independent on/off selection for the three tray watchers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraySelection {
    pub memory: bool,
    pub cpu: bool,
    pub processor: bool,
}

impl TraySelection {
    pub fn from_settings(settings: &TrayMonitoringSettings) -> Self {
        Self {
            memory: settings.memory,
            cpu: settings.cpu,
            processor: settings.processor,
        }
    }

    pub fn enabled(&self, kind: WatcherKind) -> bool {
        match kind {
            WatcherKind::Memory => self.memory,
            WatcherKind::Cpu => self.cpu,
            WatcherKind::Processor => self.processor,
        }
    }

    #[allow(dead_code)]
    pub fn any(&self) -> bool {
        self.memory || self.cpu || self.processor
    }

    #[allow(dead_code)]
    pub fn count(&self) -> usize {
        usize::from(self.memory) + usize::from(self.cpu) + usize::from(self.processor)
    }
}

/// Menu actions that must run on the main UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    OpenOptimizer,
    Settings,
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

pub fn memory_tooltip(stats: &MemoryStats) -> String {
    match memory_value(stats) {
        Some(percent) => format!("Deryxen Live Memory Watcher: {percent}% RAM used"),
        None => "Deryxen Live Memory Watcher: memory usage unavailable".to_string(),
    }
}

pub fn cpu_tooltip(stats: &CpuStats) -> String {
    match stats.cpu_rounded() {
        Some(percent) => format!("Deryxen Live CPU Usage Watcher: {percent}% CPU used"),
        None => "Deryxen Live CPU Usage Watcher: CPU usage unavailable".to_string(),
    }
}

pub fn processor_tooltip(stats: &CpuStats) -> String {
    match stats.processor_rounded() {
        Some(percent) => {
            let cores = stats.logical_processors();
            if cores > 0 {
                format!(
                    "Deryxen Live Processor Usage Monitor: average {percent}% across {cores} logical processors"
                )
            } else {
                format!("Deryxen Live Processor Usage Monitor: average {percent}%")
            }
        }
        None => "Deryxen Live Processor Usage Monitor: processor usage unavailable".to_string(),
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
/// The design is fixed for all three indicators: a dark, near-black rounded
/// square with bright green digits, centered and free of extra symbols. One,
/// two and three digit values use a scale that keeps every glyph inside the
/// square.
pub fn percent_icon_rgba(value: Option<u8>) -> (u32, u32, Vec<u8>) {
    const N: i32 = ICON_SIZE as i32;
    const SS: i32 = 4;
    const BG: [f32; 3] = [18.0, 20.0, 23.0];
    const EDGE: [f32; 3] = [44.0, 49.0, 55.0];
    const GREEN: [u8; 3] = [78, 232, 112];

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
                            out[idx] = GREEN[0];
                            out[idx + 1] = GREEN[1];
                            out[idx + 2] = GREEN[2];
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

/// Render the Live Processor Usage Monitor icon as top-down RGBA.
#[allow(dead_code)]
pub fn processor_icon_rgba(stats: &CpuStats) -> (u32, u32, Vec<u8>) {
    percent_icon_rgba(stats.processor_rounded())
}

#[cfg(windows)]
struct TrayRuntime {
    hwnd: isize,
    tray_id: u32,
    key: String,
    tooltip: String,
    hicon: isize,
}

#[cfg(windows)]
#[derive(Default)]
struct TrayRuntimes {
    memory: Option<TrayRuntime>,
    cpu: Option<TrayRuntime>,
    processor: Option<TrayRuntime>,
}

#[cfg(windows)]
impl TrayRuntimes {
    fn slot_mut(&mut self, kind: WatcherKind) -> &mut Option<TrayRuntime> {
        match kind {
            WatcherKind::Memory => &mut self.memory,
            WatcherKind::Cpu => &mut self.cpu,
            WatcherKind::Processor => &mut self.processor,
        }
    }
}

#[cfg(windows)]
static TRAY_RUNTIMES: Mutex<Option<TrayRuntimes>> = Mutex::new(None);
static LATEST_CPU: Mutex<Option<CpuStats>> = Mutex::new(None);

#[cfg(windows)]
fn copy_wide(dst: &mut [u16], text: &str) {
    let wide: Vec<u16> = text
        .encode_utf16()
        .take(dst.len().saturating_sub(1))
        .collect();
    let n = wide.len();
    dst[..n].copy_from_slice(&wide);
    dst[n] = 0;
}

#[cfg(windows)]
fn rgba_to_hicon(width: u32, height: u32, rgba: &[u8]) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::CreateIconFromResourceEx;
    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    let hicon = unsafe {
        CreateIconFromResourceEx(
            png.as_ptr(),
            png.len() as u32,
            1,
            0x0003_0000,
            width as i32,
            height as i32,
            0,
        )
    };
    if hicon.is_null() {
        None
    } else {
        Some(hicon as isize)
    }
}

/// Remove one runtime entry: delete its icon and free the tracked HICON.
#[cfg(windows)]
fn remove_runtime(kind: WatcherKind) {
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;
    let runtime = TRAY_RUNTIMES
        .lock()
        .ok()
        .and_then(|mut guard| guard.as_mut().and_then(|all| all.slot_mut(kind).take()));
    let Some(runtime) = runtime else {
        return;
    };
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = runtime.hwnd as *mut std::ffi::c_void;
        nid.uID = runtime.tray_id;
        Shell_NotifyIconW(NIM_DELETE, &nid);
        if runtime.hicon != 0 {
            DestroyIcon(runtime.hicon as *mut std::ffi::c_void);
        }
    }
}

#[cfg(windows)]
fn remove_all_runtimes() {
    for kind in WatcherKind::ALL {
        remove_runtime(kind);
    }
}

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
    // The compact Optimizer viewport is registered by the main eframe loop.
    // Wake a hidden window for one frame, then let the app hide it again.
    if !crate::platform::main_window_shown() {
        crate::platform::restore_main_window();
        crate::platform::request_hide_main_after_optimizer();
    }
    match control.optimizer.get() {
        Some(optimizer) => optimizer.request_open(ctx),
        None => {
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
fn quit_from_tray(control: &Arc<AppControl>) {
    remove_all_runtimes();
    crate::platform::shutdown_worker(control);
    std::process::exit(0);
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
            "quit" => quit_from_tray(&control_menu),
            _ => {}
        }
    })));

    let control_click = control.clone();
    let ctx_click = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            open_optimizer_from_tray(&control_click, &ctx_click);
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
            let stats = status
                .lock()
                .map(|status| status.memory)
                .unwrap_or_else(|_| deryxen_core::memory::memory_stats());
            (memory_value(&stats), memory_tooltip(&stats))
        }
        WatcherKind::Cpu => {
            let latest = LATEST_CPU.lock().ok().and_then(|guard| guard.clone());
            match latest {
                Some(stats) => (stats.cpu_rounded(), cpu_tooltip(&stats)),
                None => (None, cpu_tooltip(&CpuStats::default())),
            }
        }
        WatcherKind::Processor => {
            let latest = LATEST_CPU.lock().ok().and_then(|guard| guard.clone());
            match latest {
                Some(stats) => (stats.processor_rounded(), processor_tooltip(&stats)),
                None => (None, processor_tooltip(&CpuStats::default())),
            }
        }
    }
}

/// Create one watcher tray icon and its runtime tracker.
#[cfg(windows)]
fn create_icon(
    kind: WatcherKind,
    status: &Mutex<SharedStatus>,
) -> Option<(tray_icon::TrayIcon, TrayRuntime)> {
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

    let pid = std::process::id();
    let before = crate::platform::list_windows(Some("tray_icon_app"), Some(pid));
    let tray = match TrayIconBuilder::new()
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
    let after = crate::platform::list_windows(Some("tray_icon_app"), Some(pid));
    let Some(hwnd) = after.into_iter().find(|hwnd| !before.contains(hwnd)) else {
        log::error!("{} tray window was not found after creation", kind.label());
        drop(tray);
        return None;
    };
    let tray_id = tray.id().as_ref().parse::<u32>().unwrap_or(1);
    log::info!("{} tray icon created (id {tray_id})", kind.label());
    let runtime = TrayRuntime {
        hwnd,
        tray_id,
        key: key_for(value),
        tooltip,
        hicon: 0,
    };
    Some((tray, runtime))
}

/// Owns the tray icons on the main thread. `sync` creates missing icons and
/// removes icons for disabled watchers, so each enabled watcher has exactly
/// one icon and no duplicate can exist.
pub struct TrayManager {
    #[cfg(windows)]
    icons: Vec<(WatcherKind, tray_icon::TrayIcon)>,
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
            for (kind, icon) in self.icons.drain(..) {
                if selection.enabled(kind) {
                    kept.push((kind, icon));
                } else {
                    remove_runtime(kind);
                    drop(icon);
                }
            }
            self.icons = kept;

            if let Ok(mut runtimes) = TRAY_RUNTIMES.lock() {
                if runtimes.is_none() {
                    *runtimes = Some(TrayRuntimes::default());
                }
                for kind in WatcherKind::ALL {
                    if !selection.enabled(kind) || self.icons.iter().any(|(k, _)| *k == kind) {
                        continue;
                    }
                    if let Some((icon, runtime)) = create_icon(kind, &self.status) {
                        if let Some(all) = runtimes.as_mut() {
                            *all.slot_mut(kind) = Some(runtime);
                        }
                        self.icons.push((kind, icon));
                    }
                }
            }
        }
    }

    /// Remove every watcher icon and event handler.
    pub fn shutdown(&mut self) {
        #[cfg(windows)]
        {
            for (kind, icon) in self.icons.drain(..) {
                remove_runtime(kind);
                drop(icon);
            }
            remove_all_runtimes();
            clear_event_handlers();
        }
    }
}

/// Update the tray icon from the worker's memory reading. The icon is rebuilt
/// and sent to Windows only when the displayed percentage changes.
pub fn update_memory(stats: &MemoryStats) {
    #[cfg(not(windows))]
    {
        let _ = stats;
    }
    #[cfg(windows)]
    {
        update_kind(
            WatcherKind::Memory,
            memory_value(stats),
            memory_tooltip(stats),
        );
    }
}

/// Update the CPU and Processor tray icons from one CPU reading. Both icons
/// share the sampler result but show their own metric and key.
pub fn update_cpu(stats: &CpuStats) {
    if let Ok(mut latest) = LATEST_CPU.lock() {
        *latest = Some(stats.clone());
    }
    #[cfg(not(windows))]
    {
        let _ = stats;
    }
    #[cfg(windows)]
    {
        update_kind(WatcherKind::Cpu, stats.cpu_rounded(), cpu_tooltip(stats));
        update_kind(
            WatcherKind::Processor,
            stats.processor_rounded(),
            processor_tooltip(stats),
        );
    }
}

/// Forget cached CPU readings when both CPU-based watchers are disabled.
pub fn reset_cpu() {
    if let Ok(mut latest) = LATEST_CPU.lock() {
        *latest = None;
    }
}

#[cfg(windows)]
fn update_kind(kind: WatcherKind, value: Option<u8>, tooltip: String) {
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_TIP, NIM_MODIFY, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let key = key_for(value);
    let Ok(mut guard) = TRAY_RUNTIMES.lock() else {
        return;
    };
    let Some(all) = guard.as_mut() else {
        return;
    };
    let Some(runtime) = all.slot_mut(kind).as_ref() else {
        return;
    };
    if runtime.key == key && runtime.tooltip == tooltip {
        return;
    }
    let hwnd = runtime.hwnd as *mut std::ffi::c_void;
    let tray_id = runtime.tray_id;
    let need_icon = runtime.key != key;
    let new_hicon = if need_icon {
        let (w, h, rgba) = percent_icon_rgba(value);
        match rgba_to_hicon(w, h, &rgba) {
            Some(hicon) => hicon,
            None => return,
        }
    } else {
        0
    };
    let ok = unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = tray_id;
        let mut flags = 0u32;
        if need_icon {
            flags |= NIF_ICON;
            nid.hIcon = new_hicon as *mut std::ffi::c_void;
        }
        flags |= NIF_TIP;
        copy_wide(&mut nid.szTip, &tooltip);
        nid.uFlags = flags;
        Shell_NotifyIconW(NIM_MODIFY, &nid) != 0
    };
    if !ok {
        if new_hicon != 0 {
            unsafe {
                DestroyIcon(new_hicon as *mut std::ffi::c_void);
            }
        }
        return;
    }
    let mut old_hicon = 0;
    if let Some(runtime) = all.slot_mut(kind).as_mut() {
        if need_icon {
            old_hicon = runtime.hicon;
            runtime.hicon = new_hicon;
            runtime.key = key;
        }
        runtime.tooltip = tooltip;
    }
    if old_hicon != 0 {
        unsafe {
            DestroyIcon(old_hicon as *mut std::ffi::c_void);
        }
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

    fn cpu(overall: Option<f32>, per_core: Vec<f32>) -> CpuStats {
        let average = if per_core.is_empty() {
            None
        } else {
            Some(per_core.iter().sum::<f32>() / per_core.len() as f32)
        };
        CpuStats {
            total_percent: overall,
            processor_average_percent: average,
            per_processor_percent: per_core,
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
        assert!(memory_tooltip(&MemoryStats::default()).contains("unavailable"));
        let (_, _, cpu_rgba) = cpu_icon_rgba(&CpuStats::default());
        assert!(
            !green_pixels(&cpu_rgba).is_empty(),
            "CPU N/A must be visible"
        );
        let (_, _, proc_rgba) = processor_icon_rgba(&CpuStats::default());
        assert!(
            !green_pixels(&proc_rgba).is_empty(),
            "Processor N/A must be visible"
        );
    }

    #[test]
    fn key_changes_only_when_displayed_percentage_changes() {
        assert_eq!(memory_icon_key(&stats(73.1)), "73");
        assert_eq!(memory_icon_key(&stats(73.4)), "73");
        assert_ne!(memory_icon_key(&stats(73.4)), memory_icon_key(&stats(74.0)));
        assert!(memory_tooltip(&stats(73.0)).contains("73% RAM used"));
    }

    #[test]
    fn cpu_and_processor_use_separate_values_and_labels() {
        // Overall CPU 24%, processor average = (20 + 28) / 2 = 24%,
        // but a distinct reading keeps them independent.
        let reading = cpu(Some(24.2), vec![20.0, 28.0]);
        assert_eq!(reading.cpu_rounded(), Some(24));
        assert_eq!(reading.processor_rounded(), Some(24));
        assert!(cpu_tooltip(&reading).contains("24% CPU used"));
        assert!(processor_tooltip(&reading).contains("average 24% across 2 logical processors"));

        let different = cpu(Some(31.0), vec![10.0, 30.0]);
        assert_eq!(different.cpu_rounded(), Some(31));
        assert_eq!(different.processor_rounded(), Some(20));
        assert_eq!(key_for(different.cpu_rounded()), "31");
        assert_eq!(key_for(different.processor_rounded()), "20");
    }

    #[test]
    fn all_eight_watcher_combinations_are_independent() {
        for memory in [false, true] {
            for cpu_on in [false, true] {
                for processor in [false, true] {
                    let selection = TraySelection {
                        memory,
                        cpu: cpu_on,
                        processor,
                    };
                    assert_eq!(selection.enabled(WatcherKind::Memory), memory);
                    assert_eq!(selection.enabled(WatcherKind::Cpu), cpu_on);
                    assert_eq!(selection.enabled(WatcherKind::Processor), processor);
                    assert_eq!(
                        selection.count(),
                        usize::from(memory) + usize::from(cpu_on) + usize::from(processor)
                    );
                    assert_eq!(selection.any(), memory || cpu_on || processor);
                }
            }
        }
    }

    #[test]
    fn tray_selection_matches_settings_defaults() {
        let settings = TrayMonitoringSettings::default();
        let selection = TraySelection::from_settings(&settings);
        assert!(selection.memory);
        assert!(!selection.cpu);
        assert!(!selection.processor);
        assert_eq!(selection.count(), 1);
    }

    #[test]
    fn tray_actions_queue_is_drained() {
        // No actions are queued in tests on non-Windows targets.
        let actions = poll_tray_actions();
        assert!(actions.is_empty());
    }
}
