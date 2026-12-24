//! Windows integration for the binary: tray icon, global hotkey, UAC restart,
//! theme detection, data folder opening and icon decoding.

use crate::worker::WorkerCmd;
use deryxen_core::battery::BatterySnapshot;
use deryxen_core::format;
use deryxen_core::memory::{memory_usage_parts, MemoryStats};
use deryxen_core::network::{format_rate, NetworkSpeed};
use deryxen_core::settings::{CleanAreas, SpeedUnit, TrayClickAction, TrayDisplayMode};
use eframe::egui;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg(windows)]
static TRAY_ACTIONS: Mutex<Vec<TrayAction>> = Mutex::new(Vec::new());

static HIDE_MAIN_AFTER_OPTIMIZER: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static TRAY_MENU_HMENU: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
#[cfg(windows)]
static PENDING_SINGLE_CLICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RESTORE_LISTENER_STOP: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static RESTORE_EVENT_HANDLE: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);

/// Decode a PNG/JPEG/ICO memory buffer to RGBA.
pub fn decode_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory(bytes).ok()?;
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

/// Extract the native shell icon for an executable as top-down RGBA.
/// Returns `None` when the file has no icon or the shell cannot read it.
pub fn extract_file_icon(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    #[cfg(windows)]
    {
        icon_imp::extract_file_icon(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

#[cfg(windows)]
mod icon_imp {
    use std::ffi::c_void;
    use std::path::Path;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC,
        BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    pub fn extract_file_icon(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
        let wide: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let mut info: SHFILEINFOW = std::mem::zeroed();
            let ok = SHGetFileInfoW(
                wide.as_ptr(),
                0,
                &mut info,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if ok == 0 || info.hIcon.is_null() {
                return None;
            }
            let icon = info.hIcon;
            let mut icon_info: ICONINFO = std::mem::zeroed();
            if GetIconInfo(icon, &mut icon_info) == 0 {
                DestroyIcon(icon);
                return None;
            }
            let result = icon_to_rgba(&icon_info);
            if !icon_info.hbmColor.is_null() {
                DeleteObject(icon_info.hbmColor);
            }
            if !icon_info.hbmMask.is_null() {
                DeleteObject(icon_info.hbmMask);
            }
            DestroyIcon(icon);
            result
        }
    }

    #[allow(clippy::chunks_exact_to_as_chunks)]
    unsafe fn icon_to_rgba(icon_info: &ICONINFO) -> Option<(u32, u32, Vec<u8>)> {
        if icon_info.hbmColor.is_null() {
            // Monochrome icons have no colour bitmap; skip them safely.
            return None;
        }
        let mut bmp: BITMAP = std::mem::zeroed();
        if GetObjectW(
            icon_info.hbmColor,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bmp as *mut _ as *mut c_void,
        ) == 0
        {
            return None;
        }
        let w = bmp.bmWidth;
        let h = bmp.bmHeight.abs();
        if w <= 0 || h <= 0 || w > 512 || h > 512 {
            return None;
        }
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        if mem.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        // Negative height asks for a top-down bitmap.
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            mem,
            icon_info.hbmColor,
            0,
            h as u32,
            buf.as_mut_ptr() as *mut c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        );
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        if lines == 0 {
            return None;
        }
        let mut any_alpha = false;
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
            if px[3] != 0 {
                any_alpha = true;
            }
        }
        // Some icons have no alpha channel in the colour bitmap.
        if !any_alpha {
            for px in buf.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        Some((w as u32, h as u32, buf))
    }
}

/// Window icon for the main viewport.
pub fn window_icon() -> egui::IconData {
    match decode_rgba(include_bytes!("../assets/icon-64.png")) {
        Some((width, height, rgba)) => egui::IconData {
            rgba,
            width,
            height,
        },
        None => egui::IconData {
            rgba: vec![0; 64 * 64 * 4],
            width: 64,
            height: 64,
        },
    }
}

/// True when Windows is set to dark app mode. Defaults to dark when unknown.
pub fn system_prefers_dark() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
        };
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let value: Vec<u16> = "AppsUseLightTheme"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut data as *mut u32 as *mut std::ffi::c_void,
                &mut size,
            )
        };
        if result == 0 {
            // 0 means dark, 1 means light.
            data == 0
        } else {
            true
        }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Open a folder in File Explorer. Returns true when Windows accepted the request.
pub fn open_in_explorer(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let file: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// Open an http(s) link in the default browser. Returns true when Windows accepted it.
pub fn open_url(url: &str) -> bool {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let file: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        false
    }
}

#[allow(clippy::all)]
/// True when Windows has UI animations enabled (respects reduced motion).
pub fn animations_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW;
        let mut value: u32 = 0;
        let ok = unsafe {
            SystemParametersInfoW(
                0x1042,
                0,
                &mut value as *mut u32 as *mut std::ffi::c_void,
                0,
            )
        };
        if ok != 0 {
            value != 0
        } else {
            true
        }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Start a new elevated copy of Deryxen through the UAC prompt.
pub fn restart_as_admin() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let verb: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
        let file: Vec<u16> = exe
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    OpenOptimizer,
    Optimize,
    MemoryStatus,
    BatteryStatus,
    NetworkStatus,
    Settings,
    CheckUpdates,
    About,
    Quit,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl TrayAction {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "open" => Some(Self::Open),
            "open_optimizer" => Some(Self::OpenOptimizer),
            "optimize" => Some(Self::Optimize),
            "memory_status" => Some(Self::MemoryStatus),
            "battery_status" => Some(Self::BatteryStatus),
            "network_status" => Some(Self::NetworkStatus),
            "settings" => Some(Self::Settings),
            "check_updates" => Some(Self::CheckUpdates),
            "about" => Some(Self::About),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

/// Result of the latest memory optimization, shared with the compact
/// Deryxen Optimizer window so it can show real before and after values even
/// while the main window is hidden.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
pub struct TrayCleanResult {
    pub requested_at: i64,
    pub ok: bool,
    pub freed_bytes: u64,
    pub before: MemoryStats,
    pub after: MemoryStats,
    pub summary: String,
    pub trigger: String,
    pub areas_ok: usize,
    pub areas_total: usize,
}

/// Latest system data and app state read by the tray menu. The watcher and
/// worker update the live values even while the main window is hidden.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone)]
pub struct TrayStatus {
    pub memory: MemoryStats,
    pub battery: BatterySnapshot,
    pub network: NetworkSpeed,
    pub network_unit: SpeedUnit,
    pub elevated: bool,
    pub areas: CleanAreas,
    pub exclusions: Vec<String>,
    pub cleaning: bool,
    pub update_busy: bool,
    pub tray_id: u32,
    /// True while the dedicated memory watcher is polling in the tray.
    pub watcher_active: bool,
    /// Always-on-top preference for the compact Optimizer window.
    pub optimizer_always_on_top: bool,
    /// True while the compact Optimizer window is visible on screen.
    pub optimizer_visible: bool,
    /// Configured single left click action for the tray icon.
    pub tray_single_click: TrayClickAction,
    /// Configured double left click action for the tray icon.
    pub tray_double_click: TrayClickAction,
    /// Configured right click action for the tray icon.
    pub tray_right_click: TrayClickAction,
    /// Latest finished optimization, used by the Optimizer window.
    pub last_clean: Option<TrayCleanResult>,
}

impl Default for TrayStatus {
    fn default() -> Self {
        Self {
            memory: MemoryStats::default(),
            battery: BatterySnapshot::default(),
            network: NetworkSpeed::unavailable(),
            network_unit: SpeedUnit::Auto,
            elevated: false,
            areas: CleanAreas::default(),
            exclusions: Vec::new(),
            cleaning: false,
            update_busy: false,
            tray_id: 0,
            watcher_active: false,
            optimizer_always_on_top: false,
            optimizer_visible: false,
            tray_single_click: TrayClickAction::OpenOptimizer,
            tray_double_click: TrayClickAction::DoNothing,
            tray_right_click: TrayClickAction::ShowContextMenu,
            last_clean: None,
        }
    }
}

/// Shared tray bridge. It works from the tray callback thread, the worker and
/// the UI thread without access to the eframe window.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct TrayControl {
    pub status: Arc<Mutex<TrayStatus>>,
    pub clean_tx: Sender<WorkerCmd>,
    pub worker: Arc<Mutex<Option<JoinHandle<()>>>>,
    /// Compact Optimizer state, filled once at startup.
    pub optimizer: std::sync::OnceLock<Arc<crate::optimizer::OptimizerShared>>,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayMenuPresentation {
    pub optimize_label: String,
    pub optimize_enabled: bool,
    pub memory_label: String,
    pub memory_enabled: bool,
    pub battery_label: String,
    pub battery_enabled: bool,
    pub network_label: String,
    pub network_enabled: bool,
    pub updates_label: String,
    pub updates_enabled: bool,
}

/// Text and enabled state for the dynamic tray menu items. Pure and testable.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn tray_menu_presentation(status: &TrayStatus) -> TrayMenuPresentation {
    let (optimize_label, optimize_enabled) = if status.cleaning {
        ("Optimizing Memory…".to_string(), false)
    } else if !status.elevated {
        ("Optimize Memory (needs administrator)".to_string(), false)
    } else if !status.areas.any() {
        ("Optimize Memory (no areas selected)".to_string(), false)
    } else {
        ("Optimize Memory".to_string(), true)
    };

    let (memory_label, memory_enabled) = if status.memory.total_bytes > 0 {
        (
            format!(
                "Memory Status: {:.0}% used · {} available",
                status.memory.used_percent.clamp(0.0, 100.0),
                format::bytes(status.memory.available_bytes)
            ),
            true,
        )
    } else {
        ("Memory Status: Unavailable".to_string(), false)
    };

    let (battery_label, battery_enabled) = if status.battery.present {
        let label = match status.battery.percent {
            Some(percent) => format!(
                "Battery Status: {}% · {}",
                percent,
                status.battery.status_label()
            ),
            None => format!("Battery Status: {}", status.battery.status_label()),
        };
        (label, true)
    } else {
        ("Battery Status: No battery".to_string(), false)
    };

    let (network_label, network_enabled) = if status.network.available && status.network.connected {
        (
            format!(
                "Network Status: ↓ {}  ↑ {}",
                format_rate(status.network.download_bps, status.network_unit),
                format_rate(status.network.upload_bps, status.network_unit)
            ),
            true,
        )
    } else if status.network.available {
        ("Network Status: Disconnected".to_string(), false)
    } else {
        ("Network Status: Unavailable".to_string(), false)
    };

    let (updates_label, updates_enabled) = if status.update_busy {
        ("Checking for Updates…".to_string(), false)
    } else {
        ("Check for Updates".to_string(), true)
    };

    TrayMenuPresentation {
        optimize_label,
        optimize_enabled,
        memory_label,
        memory_enabled,
        battery_label,
        battery_enabled,
        network_label,
        network_enabled,
        updates_label,
        updates_enabled,
    }
}

/// Stop the background worker and wait a short, bounded time for it to finish.
pub fn shutdown_worker(control: &TrayControl) {
    RESTORE_LISTENER_STOP.store(true, Ordering::Relaxed);
    let handle = control.worker.lock().ok().and_then(|mut slot| slot.take());
    let _ = control.clean_tx.send(WorkerCmd::Shutdown);
    if let Some(handle) = handle {
        let start = Instant::now();
        while !handle.is_finished() && start.elapsed() < Duration::from_millis(1200) {
            std::thread::sleep(Duration::from_millis(10));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
    }
}

#[cfg(windows)]
struct TrayMenuUi {
    optimize: tray_icon::menu::MenuItem,
    memory: tray_icon::menu::MenuItem,
    battery: tray_icon::menu::MenuItem,
    network: tray_icon::menu::MenuItem,
    updates: tray_icon::menu::MenuItem,
}

#[cfg(windows)]
thread_local! {
    static TRAY_MENU_UI: std::cell::RefCell<Option<TrayMenuUi>> =
        const { std::cell::RefCell::new(None) };
}

/// Reserve the cleaner for a tray-started run. Returns the selected areas and
/// exclusions on success. A second call while cleaning is rejected.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn begin_tray_clean(
    status: &mut TrayStatus,
) -> Result<(CleanAreas, Vec<String>), &'static str> {
    if status.cleaning {
        return Err("already cleaning");
    }
    if !status.elevated {
        return Err("needs administrator");
    }
    if !status.areas.any() {
        return Err("no areas");
    }
    status.cleaning = true;
    Ok((status.areas, status.exclusions.clone()))
}

/// Update the menu text and enabled state from the latest status. Runs on the
/// main thread, immediately before Windows shows the popup menu.
#[cfg(windows)]
fn refresh_tray_menu(control: &TrayControl) {
    let snapshot = control.status.lock().map(|s| s.clone()).ok();
    let Some(snapshot) = snapshot else {
        return;
    };
    let p = tray_menu_presentation(&snapshot);
    TRAY_MENU_UI.with(|cell| {
        if let Some(ui) = cell.borrow().as_ref() {
            ui.optimize.set_text(&p.optimize_label);
            ui.optimize.set_enabled(p.optimize_enabled);
            ui.memory.set_text(&p.memory_label);
            ui.memory.set_enabled(p.memory_enabled);
            ui.battery.set_text(&p.battery_label);
            ui.battery.set_enabled(p.battery_enabled);
            ui.network.set_text(&p.network_label);
            ui.network.set_enabled(p.network_enabled);
            ui.updates.set_text(&p.updates_label);
            ui.updates.set_enabled(p.updates_enabled);
        }
    });
}

#[cfg(windows)]
pub struct TrayState {
    _icon: tray_icon::TrayIcon,
}

#[cfg(windows)]
fn dispatch_ui_action(ctx: &egui::Context, action: TrayAction) {
    if let Ok(mut queue) = TRAY_ACTIONS.lock() {
        queue.push(action);
    }
    // Show the real window first. A hidden window gets no paint messages, so
    // this also restarts eframe updates that drain the action queue below.
    restore_main_window();
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

/// Open the compact Optimizer window from the tray icon or tray menu. This
/// path never shows the main window and works while it is hidden.
#[cfg(windows)]
fn open_optimizer_from_tray(control: &TrayControl, ctx: &egui::Context) {
    // The deferred Optimizer viewport is only created while the eframe update
    // loop runs. A hidden main window does not pump repaints on its own, so
    // restore it temporarily to wake the loop, then hide it again once the
    // Optimizer viewport has been registered.
    if !main_window_shown() {
        restore_main_window();
        request_hide_main_after_optimizer();
    }
    match control.optimizer.get() {
        Some(optimizer) => optimizer.request_open(ctx),
        None => {
            request_hide_main_after_optimizer();
            dispatch_ui_action(ctx, TrayAction::OpenOptimizer)
        }
    }
    ctx.request_repaint();
}

#[cfg(windows)]
fn execute_tray_click_action(control: &TrayControl, ctx: &egui::Context, action: TrayClickAction) {
    // The configured actions belong to the Live Memory Watcher icon. Never run
    // them for the normal Deryxen tray icon.
    if !live_memory_icon_active() {
        return;
    }
    match action {
        TrayClickAction::OpenOptimizer => open_optimizer_from_tray(control, ctx),
        TrayClickAction::OpenMainWindow => {
            restore_main_window();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }
        TrayClickAction::ShowContextMenu | TrayClickAction::DoNothing => {}
    }
}

#[cfg(windows)]
fn schedule_single_left_click(control: Arc<TrayControl>, ctx: egui::Context) {
    let token = PENDING_SINGLE_CLICK.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        if PENDING_SINGLE_CLICK.load(Ordering::SeqCst) != token {
            return;
        }
        // The configured action belongs to the Live Memory Watcher icon. If the
        // icon has returned to the normal Deryxen icon while the click was
        // waiting, do nothing instead of applying a watcher setting.
        if !live_memory_icon_active() {
            return;
        }
        let action = control
            .status
            .lock()
            .map(|s| s.tray_single_click)
            .unwrap_or(TrayClickAction::OpenOptimizer);
        execute_tray_click_action(&control, &ctx, action);
    });
}

#[cfg(windows)]
pub fn live_memory_icon_active() -> bool {
    TRAY_MEMORY_ICON
        .lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false)
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn live_memory_icon_active() -> bool {
    false
}

#[cfg(windows)]
pub fn sync_tray_menu_visibility(control: &TrayControl) {
    // The configured right-click action belongs to the Live Memory Watcher
    // icon. The main Deryxen tray icon always keeps its context menu.
    let live_active = live_memory_icon_active();
    let enabled = if live_active {
        control
            .status
            .lock()
            .map(|s| s.tray_right_click == TrayClickAction::ShowContextMenu)
            .unwrap_or(true)
    } else {
        true
    };
    set_tray_menu_enabled(enabled);
}

#[cfg(windows)]
fn set_tray_menu_enabled(enabled: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    let hwnd = find_window(Some("tray_icon_app"), None, Some(std::process::id()));
    if hwnd.is_null() {
        return;
    }
    let hmenu = if enabled {
        TRAY_MENU_HMENU.load(Ordering::Relaxed)
    } else {
        0
    };
    let boxed = Box::into_raw(Box::new(if hmenu != 0 { Some(hmenu) } else { None }));
    unsafe {
        SendMessageW(hwnd, WM_USER_UPDATE_TRAYMENU, boxed as usize, 0);
    }
}

// WM_USER_UPDATE_TRAYMENU is a private constant in the tray-icon crate.
#[cfg(windows)]
const WM_USER_UPDATE_TRAYMENU: u32 = 6003;

#[cfg(windows)]
fn run_tray_optimize(control: &TrayControl, ctx: &egui::Context) {
    let result = match control.status.lock() {
        Ok(mut status) => begin_tray_clean(&mut status),
        Err(_) => return,
    };
    let (areas, exclusions) = match result {
        Ok(values) => values,
        Err("needs administrator") => {
            notify_tray_status(
                control.status.as_ref(),
                "Memory optimization needs administrator rights",
                "Restart Deryxen as administrator, then try again.",
                true,
            );
            return;
        }
        Err("no areas") => {
            notify_tray_status(
                control.status.as_ref(),
                "No memory areas are selected",
                "Open Deryxen and choose at least one area in Memory Cleaner.",
                true,
            );
            return;
        }
        Err(_) => return,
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
        if let Ok(mut status) = control.status.lock() {
            status.cleaning = false;
        }
        notify_tray_status(
            control.status.as_ref(),
            "Memory optimization failed",
            "The background worker is not available.",
            true,
        );
        return;
    }
    ctx.request_repaint();
    if !main_window_shown() {
        notify_tray_status(
            control.status.as_ref(),
            "Optimizing memory",
            &format!("Freeing memory with {} selected area(s)…", areas.count()),
            false,
        );
    }
}

/// Create the notification-area icon and its menu. Returns None if Windows rejects it.
#[cfg(windows)]
#[allow(clippy::all)]
pub fn init_tray(ctx: egui::Context, control: Arc<TrayControl>) -> Option<TrayState> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};

    let menu = Menu::new();
    let open_optimizer = MenuItem::with_id("open_optimizer", "Open Deryxen Optimizer", true, None);
    let open = MenuItem::with_id("open", "Open Deryxen", true, None);
    let optimize = MenuItem::with_id("optimize", "Optimize Memory", true, None);
    let memory_status = MenuItem::with_id("memory_status", "Memory Status", false, None);
    let battery_status = MenuItem::with_id("battery_status", "Battery Status", false, None);
    let network_status = MenuItem::with_id("network_status", "Network Status", false, None);
    let settings = MenuItem::with_id("settings", "Settings", true, None);
    let updates = MenuItem::with_id("check_updates", "Check for Updates", true, None);
    let about = MenuItem::with_id("about", "About Deryxen", true, None);
    let quit = MenuItem::with_id("quit", "Exit Deryxen", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let sep2 = PredefinedMenuItem::separator();
    let sep3 = PredefinedMenuItem::separator();
    menu.append(&open_optimizer).ok()?;
    menu.append(&open).ok()?;
    menu.append(&optimize).ok()?;
    menu.append(&sep1).ok()?;
    menu.append(&memory_status).ok()?;
    menu.append(&battery_status).ok()?;
    menu.append(&network_status).ok()?;
    menu.append(&sep2).ok()?;
    menu.append(&settings).ok()?;
    menu.append(&updates).ok()?;
    menu.append(&about).ok()?;
    menu.append(&sep3).ok()?;
    menu.append(&quit).ok()?;

    let small = image::load_from_memory(include_bytes!("../assets/icon-32.png"))
        .ok()?
        .to_rgba8();
    let (sw, sh) = small.dimensions();
    let icon_rgba = small.into_raw();
    let icon = Icon::from_rgba(icon_rgba, sw, sh).ok()?;

    let control_menu = control.clone();
    let ctx_menu = ctx.clone();
    let _ = tray_icon::menu::MenuEvent::set_event_handler(Some(Box::new(
        move |event: tray_icon::menu::MenuEvent| {
            let Some(action) = TrayAction::from_id(event.id.as_ref()) else {
                return;
            };
            match action {
                TrayAction::Optimize => run_tray_optimize(&control_menu, &ctx_menu),
                TrayAction::Quit => quit_from_tray(&control_menu),
                TrayAction::OpenOptimizer => open_optimizer_from_tray(&control_menu, &ctx_menu),
                other => dispatch_ui_action(&ctx_menu, other),
            }
        },
    )));

    // Store the popup menu handle so right-click behaviour can be enabled or
    // disabled without rebuilding the tray icon.
    #[cfg(windows)]
    {
        use tray_icon::menu::ContextMenu;
        TRAY_MENU_HMENU.store(menu.hpopupmenu(), Ordering::Relaxed);
    }

    let control_events = control.clone();
    let ctx_events = ctx.clone();
    let _ = TrayIconEvent::set_event_handler(Some(move |event| match event {
        TrayIconEvent::Click {
            button: tray_icon::MouseButton::Left,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        } => {
            if live_memory_icon_active() {
                // Delay the single click so a following double click can cancel it.
                schedule_single_left_click(control_events.clone(), ctx_events.clone());
            } else {
                // The normal Deryxen tray icon keeps its own application-level
                // behaviour: a left click opens the main window.
                dispatch_ui_action(&ctx_events, TrayAction::Open);
            }
        }
        TrayIconEvent::DoubleClick {
            button: tray_icon::MouseButton::Left,
            ..
        } => {
            if live_memory_icon_active() {
                // Cancel any pending single click, then run the double-click action.
                PENDING_SINGLE_CLICK.fetch_add(1, Ordering::SeqCst);
                let action = control_events
                    .status
                    .lock()
                    .map(|s| s.tray_double_click)
                    .unwrap_or(TrayClickAction::DoNothing);
                if !live_memory_icon_active() {
                    return;
                }
                execute_tray_click_action(&control_events, &ctx_events, action);
            } else {
                // The normal Deryxen tray icon opens the main window.
                dispatch_ui_action(&ctx_events, TrayAction::Open);
            }
        }
        TrayIconEvent::Click {
            button: tray_icon::MouseButton::Right,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        } => {
            if live_memory_icon_active() {
                let action = control_events
                    .status
                    .lock()
                    .map(|s| s.tray_right_click)
                    .unwrap_or(TrayClickAction::ShowContextMenu);
                if action != TrayClickAction::ShowContextMenu {
                    execute_tray_click_action(&control_events, &ctx_events, action);
                }
            } else {
                // The normal Deryxen tray icon keeps its context menu.
                refresh_tray_menu(&control_events);
            }
        }
        TrayIconEvent::DoubleClick {
            button: tray_icon::MouseButton::Right,
            ..
        } => refresh_tray_menu(&control_events),
        _ => {}
    }));

    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("Deryxen - memory cleaner and battery monitor")
        .with_icon(icon)
        .build()
        .ok()?;
    let tray_id = icon.id().as_ref().parse::<u32>().unwrap_or(1);
    if let Ok(mut status) = control.status.lock() {
        status.tray_id = tray_id;
    }
    TRAY_MENU_UI.with(|cell| {
        *cell.borrow_mut() = Some(TrayMenuUi {
            optimize,
            memory: memory_status,
            battery: battery_status,
            network: network_status,
            updates,
        });
    });
    refresh_tray_menu(&control);
    Some(TrayState { _icon: icon })
}

/// Drain queued UI actions. Direct tray actions (Optimize, Exit, Open) are
/// handled in the tray callback so they work while the window is hidden.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn poll_tray_actions() -> Vec<TrayAction> {
    #[cfg(windows)]
    {
        if let Ok(mut queue) = TRAY_ACTIONS.lock() {
            return queue.drain(..).collect();
        }
    }
    Vec::new()
}

// ---------------------------------------------------------------------------
// Live memory tray icon
// ---------------------------------------------------------------------------

const TRAY_ICON_SIZE: usize = 32;

/// Cached 32x32 RGBA application logo used for the Logo display modes.
fn tray_logo_rgba() -> &'static [u8] {
    static LOGO: OnceLock<Vec<u8>> = OnceLock::new();
    LOGO.get_or_init(|| {
        let bytes = include_bytes!("../assets/icon-32.png");
        match image::load_from_memory(bytes) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                if rgba.width() == TRAY_ICON_SIZE as u32 && rgba.height() == TRAY_ICON_SIZE as u32 {
                    rgba.into_raw()
                } else {
                    image::imageops::resize(
                        &rgba,
                        TRAY_ICON_SIZE as u32,
                        TRAY_ICON_SIZE as u32,
                        image::imageops::FilterType::Lanczos3,
                    )
                    .into_raw()
                }
            }
            Err(_) => Vec::new(),
        }
    })
    .as_slice()
}

/// Render the 32x32 live memory tray icon as RGBA for the selected display
/// mode. Windows scales the HICON to the current notification-area size. The
/// icon is transparent outside its rounded badge so it stays readable on dark
/// and light taskbars. Missing readings show a neutral indicator or `N/A`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn tray_icon_rgba(stats: &MemoryStats, mode: TrayDisplayMode) -> (u32, u32, Vec<u8>) {
    let out = match mode {
        TrayDisplayMode::Logo | TrayDisplayMode::Hidden => {
            let logo = tray_logo_rgba();
            if logo.len() == TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4 {
                logo.to_vec()
            } else {
                let mut fallback = vec![0u8; TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4];
                tray_badge(&mut fallback, 0.4);
                fallback
            }
        }
        TrayDisplayMode::MemoryBar => tray_bar_icon(stats),
        other => tray_text_icon(stats, other),
    };
    (TRAY_ICON_SIZE as u32, TRAY_ICON_SIZE as u32, out)
}

/// Stable key for the icon image of a display mode. The watcher recreates the
/// HICON only when this key changes, never on every poll.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn tray_icon_key(stats: &MemoryStats, mode: TrayDisplayMode) -> String {
    let unavailable = stats.total_bytes == 0;
    match mode {
        TrayDisplayMode::Logo => "logo".to_string(),
        TrayDisplayMode::Hidden => "hidden".to_string(),
        TrayDisplayMode::MemoryBar => format!(
            "bar:{}",
            if unavailable {
                "unavailable".to_string()
            } else {
                stats.used_percent_rounded().to_string()
            }
        ),
        TrayDisplayMode::Percentage => format!(
            "pct:{}",
            if unavailable {
                "unavailable".to_string()
            } else {
                stats.used_percent_rounded().to_string()
            }
        ),
        TrayDisplayMode::MemoryUsage => format!(
            "usage:{}",
            memory_usage_parts(stats)
                .map(|(value, unit)| format!("{value} {unit}"))
                .unwrap_or_else(|| "unavailable".to_string())
        ),
    }
}

/// Vertical memory bar mode. Used memory is orange (red when very full) and
/// available memory is green. Missing readings show a neutral grey indicator.
fn tray_bar_icon(stats: &MemoryStats) -> Vec<u8> {
    const OUT: usize = TRAY_ICON_SIZE;
    const SS: usize = 4;
    let unavailable = stats.total_bytes == 0;
    let frac = if unavailable {
        0.0
    } else {
        (stats.used_percent / 100.0).clamp(0.0, 1.0)
    };
    let used_color = if stats.used_percent >= 85.0 {
        (238.0, 82.0, 70.0)
    } else {
        (242.0, 153.0, 74.0)
    };
    let avail_color = (63.0, 166.0, 108.0);
    let neutral = (120.0, 128.0, 138.0);
    let mut out = vec![0u8; OUT * OUT * 4];
    for py in 0..OUT {
        for px in 0..OUT {
            let mut sum = [0.0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SS as f32;
                    let round_rect = |cx: f32, cy: f32, hx: f32, hy: f32, r: f32| -> f32 {
                        let qx = (x - cx).abs() - hx + r;
                        let qy = (y - cy).abs() - hy + r;
                        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                        outside + qx.max(qy).min(0.0) - r
                    };
                    let outer = round_rect(16.0, 16.0, 13.0, 13.0, 6.0);
                    if outer > 0.0 {
                        continue;
                    }
                    let c = if outer > -1.4 {
                        [76.0, 86.0, 100.0]
                    } else {
                        let well = round_rect(16.0, 16.0, 9.0, 10.0, 3.0);
                        if well <= 0.0 {
                            let glyph = if unavailable {
                                neutral
                            } else if y >= 26.0 - 20.0 * frac {
                                used_color
                            } else {
                                avail_color
                            };
                            [glyph.0, glyph.1, glyph.2]
                        } else {
                            [22.0, 24.0, 29.0]
                        }
                    };
                    sum[0] += c[0];
                    sum[1] += c[1];
                    sum[2] += c[2];
                    sum[3] += 1.0;
                }
            }
            if sum[3] > 0.0 {
                let n = (SS * SS) as f32;
                let idx = (py * OUT + px) * 4;
                out[idx] = (sum[0] / sum[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (sum[1] / sum[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (sum[2] / sum[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (sum[3] / n * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Fill a rounded dark badge behind the numeric and logo-combined icons.
fn tray_badge(out: &mut [u8], inset: f32) {
    const N: i32 = TRAY_ICON_SIZE as i32;
    const SS: i32 = 4;
    for py in 0..N {
        for px in 0..N {
            let mut fill = 0i32;
            let mut edge = 0i32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SS as f32;
                    let hx = 16.0 - inset;
                    let r = 6.0;
                    let qx = (x - 16.0).abs() - hx + r;
                    let qy = (y - 16.0).abs() - hx + r;
                    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                        + qx.max(qy).min(0.0)
                        - r;
                    if d <= 0.0 {
                        fill += 1;
                        if d > -1.3 {
                            edge += 1;
                        }
                    }
                }
            }
            if fill > 0 {
                let total = (SS * SS) as f32;
                let e = edge as f32 / fill as f32;
                let base = [25.0, 29.0, 36.0];
                let border = [82.0, 94.0, 112.0];
                let idx = ((py * N + px) * 4) as usize;
                for (channel, (b, e_c)) in base.iter().zip(border.iter()).enumerate() {
                    let c = b + (e_c - b) * e;
                    out[idx + channel] = c.round().clamp(0.0, 255.0) as u8;
                }
                out[idx + 3] = ((fill as f32 / total) * 245.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// 3x7 bitmap glyphs for the compact tray labels. Each row string is one
/// bitmap row; `#` is a foreground pixel. Digits and letters include a blank
/// column for spacing, so adjacent characters stay separate when scaled.
fn tray_glyph(ch: char) -> Option<[&'static str; 7]> {
    Some(match ch {
        '0' => ["###.", "#.#.", "#.#.", "#.#.", "#.#.", "#.#.", "###."],
        '1' => [".#..", "##..", ".#..", ".#..", ".#..", ".#..", "###."],
        '2' => ["###.", "..#.", "..#.", "###.", "#...", "#...", "###."],
        '3' => ["###.", "..#.", "..#.", "###.", "..#.", "..#.", "###."],
        '4' => ["#.#.", "#.#.", "#.#.", "###.", "..#.", "..#.", "..#."],
        '5' => ["###.", "#...", "#...", "###.", "..#.", "..#.", "###."],
        '6' => ["###.", "#...", "#...", "###.", "#.#.", "#.#.", "###."],
        '7' => ["###.", "..#.", "..#.", "..#.", "..#.", "..#.", "..#."],
        '8' => ["###.", "#.#.", "#.#.", "###.", "#.#.", "#.#.", "###."],
        '9' => ["###.", "#.#.", "#.#.", "###.", "..#.", "..#.", "###."],
        '%' => [
            "##..#", "##.#.", "...#.", "..#..", ".#...", ".#.##", "#..##",
        ],
        '.' => ["..", "..", "..", "..", "..", "..", "#."],
        ' ' => ["..", "..", "..", "..", "..", "..", ".."],
        '/' => ["..#.", "..#.", "..#.", ".#..", ".#..", "#...", "#..."],
        'N' => ["#..#", "##.#", "##.#", "#.##", "#.##", "#..#", "#..#"],
        'A' => ["###.", "#.#.", "#.#.", "###.", "#.#.", "#.#.", "#.#."],
        'G' => ["###.", "#...", "#...", "#.##", "#.#.", "#.#.", "###."],
        'B' => ["###.", "#.#.", "#.#.", "###.", "#.#.", "#.#.", "###."],
        'M' => ["#.#.", "###.", "###.", "###.", "#.#.", "#.#.", "#.#."],
        _ => return None,
    })
}

fn tray_text_width(text: &str, scale: i32, gap: i32) -> i32 {
    let mut width = 0;
    let mut count = 0;
    for ch in text.chars() {
        let Some(glyph) = tray_glyph(ch) else {
            continue;
        };
        if count > 0 {
            width += gap;
        }
        width += glyph[0].len() as i32 * scale;
        count += 1;
    }
    width
}

fn tray_draw_text(out: &mut [u8], text: &str, x0: i32, y0: i32, scale: i32, gap: i32) {
    const WHITE: [u8; 3] = [249, 251, 253];
    let n = TRAY_ICON_SIZE as i32;
    let mut x = x0;
    for ch in text.chars() {
        let Some(glyph) = tray_glyph(ch) else {
            continue;
        };
        let gw = glyph[0].len() as i32;
        for (ry, row) in glyph.iter().enumerate() {
            for (cx, byte) in row.bytes().enumerate() {
                if byte != b'#' {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = x + cx as i32 * scale + sx;
                        let py = y0 + ry as i32 * scale + sy;
                        if (0..n).contains(&px) && (0..n).contains(&py) {
                            let idx = ((py * n + px) * 4) as usize;
                            out[idx] = WHITE[0];
                            out[idx + 1] = WHITE[1];
                            out[idx + 2] = WHITE[2];
                            out[idx + 3] = 255;
                        }
                    }
                }
            }
        }
        x += gw * scale + gap;
    }
}

fn tray_draw_text_centered(out: &mut [u8], text: &str, center: i32, y: i32, scale: i32, gap: i32) {
    let x = center - tray_text_width(text, scale, gap) / 2;
    tray_draw_text(out, text, x, y, scale, gap);
}

/// Numeric and logo-combined display modes. Each mode draws a dark rounded
/// badge with crisp white bitmap text so the value stays readable when Windows
/// scales the icon down to the current notification-area size.
fn tray_text_icon(stats: &MemoryStats, mode: TrayDisplayMode) -> Vec<u8> {
    let mut out = vec![0u8; TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4];
    tray_badge(&mut out, 0.4);
    let text_left = 0;
    let text_right = TRAY_ICON_SIZE as i32;
    let center = (text_left + text_right) / 2;
    let unavailable = stats.total_bytes == 0;
    match mode {
        TrayDisplayMode::Percentage => {
            let text = if unavailable {
                "N/A".to_string()
            } else {
                format!("{}%", stats.used_percent_rounded())
            };
            tray_draw_text_centered(&mut out, &text, center, 9, 2, 0);
        }
        TrayDisplayMode::MemoryUsage => match memory_usage_parts(stats) {
            Some((value, unit)) if !unavailable => {
                let block_h = 14 + 2 + 7;
                let top = (TRAY_ICON_SIZE as i32 - block_h) / 2;
                tray_draw_text_centered(&mut out, &value, center, top, 2, 0);
                tray_draw_text_centered(&mut out, unit, center, top + 16, 1, 0);
            }
            _ => {
                tray_draw_text_centered(&mut out, "N/A", center, 9, 2, 0);
            }
        },
        _ => {}
    }
    out
}

#[cfg(windows)]
struct TrayMemoryIconState {
    tray_id: u32,
    key: String,
    hicon: isize,
    tooltip: String,
}

#[cfg(windows)]
static TRAY_MEMORY_ICON: Mutex<Option<TrayMemoryIconState>> = Mutex::new(None);

/// The normal Deryxen tray icon, created once and reused when monitoring stops.
#[cfg(windows)]
static RESTORED_TRAY_ICON: Mutex<isize> = Mutex::new(0);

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

/// Update the single Deryxen notification-area icon with live RAM usage for
/// the selected display mode. The icon image is recreated only when the
/// rendered value or display mode changes. The tooltip is updated only when
/// its text changes. In Hidden mode the normal Deryxen icon and tooltip are
/// restored once while monitoring continues.
#[cfg(windows)]
pub fn update_tray_memory(status: &Mutex<TrayStatus>, stats: &MemoryStats, mode: TrayDisplayMode) {
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_TIP, NIM_MODIFY, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let tray_id = status.lock().map(|s| s.tray_id).unwrap_or(0);
    if tray_id == 0 {
        return;
    }
    if mode == TrayDisplayMode::Hidden {
        let custom_active = TRAY_MEMORY_ICON
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false);
        if custom_active {
            restore_tray_icon(status);
        }
        // Hidden mode shows the normal Deryxen icon, so its context menu stays
        // available.
        set_tray_menu_enabled(true);
        return;
    }
    let hwnd = find_window(Some("tray_icon_app"), None, Some(std::process::id()));
    if hwnd.is_null() {
        return;
    }
    let tooltip = deryxen_core::memory::memory_watcher_tooltip(stats);
    let key = tray_icon_key(stats, mode);
    let Ok(mut guard) = TRAY_MEMORY_ICON.lock() else {
        return;
    };
    let need_icon = guard
        .as_ref()
        .is_none_or(|state| state.tray_id != tray_id || state.key != key || state.hicon == 0);
    let need_tip = guard
        .as_ref()
        .is_none_or(|state| state.tooltip != tooltip || state.tray_id != tray_id);
    if !need_icon && !need_tip {
        return;
    }
    let new_hicon = if need_icon {
        let (w, h, rgba) = tray_icon_rgba(stats, mode);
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
        if need_tip {
            flags |= NIF_TIP;
            copy_wide(&mut nid.szTip, &tooltip);
        }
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
    let old_hicon = guard.as_ref().map(|state| state.hicon).unwrap_or(0);
    match guard.as_mut() {
        Some(state) => {
            if need_icon {
                state.hicon = new_hicon;
                state.key = key;
            }
            state.tooltip = tooltip;
            state.tray_id = tray_id;
        }
        None => {
            *guard = Some(TrayMemoryIconState {
                tray_id,
                key,
                hicon: new_hicon,
                tooltip,
            });
        }
    }
    drop(guard);
    if need_icon && old_hicon != 0 && old_hicon != new_hicon {
        unsafe {
            DestroyIcon(old_hicon as *mut std::ffi::c_void);
        }
    }
    // The Live Memory Watcher icon now owns the notification area. Keep its
    // context-menu availability aligned with the configured right click.
    let menu_enabled = status
        .lock()
        .map(|s| s.tray_right_click == TrayClickAction::ShowContextMenu)
        .unwrap_or(true);
    set_tray_menu_enabled(menu_enabled);
}

#[cfg(not(windows))]
pub fn update_tray_memory(
    _status: &Mutex<TrayStatus>,
    _stats: &MemoryStats,
    _mode: TrayDisplayMode,
) {
}

/// Put the normal Deryxen icon and tooltip back when monitoring is disabled.
#[cfg(windows)]
pub fn restore_tray_icon(status: &Mutex<TrayStatus>) {
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_TIP, NIM_MODIFY, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon};

    let tray_id = status.lock().map(|s| s.tray_id).unwrap_or(0);
    if tray_id == 0 {
        return;
    }
    let hwnd = find_window(Some("tray_icon_app"), None, Some(std::process::id()));
    if hwnd.is_null() {
        return;
    }
    let png = include_bytes!("../assets/icon-32.png");
    let mut hicon = RESTORED_TRAY_ICON
        .lock()
        .map(|slot| *slot as *mut std::ffi::c_void)
        .unwrap_or(std::ptr::null_mut());
    if hicon.is_null() {
        hicon = unsafe {
            CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x0003_0000, 32, 32, 0)
        };
        if hicon.is_null() {
            return;
        }
        // Keep the restored icon for the life of the process to avoid leaks.
        if let Ok(mut slot) = RESTORED_TRAY_ICON.lock() {
            *slot = hicon as isize;
        }
    }
    let tooltip = "Deryxen - memory cleaner and battery monitor";
    let ok = unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = tray_id;
        nid.uFlags = NIF_ICON | NIF_TIP;
        nid.hIcon = hicon;
        copy_wide(&mut nid.szTip, tooltip);
        Shell_NotifyIconW(NIM_MODIFY, &nid) != 0
    };
    if !ok {
        unsafe {
            DestroyIcon(hicon);
        }
        return;
    }
    if let Ok(mut guard) = TRAY_MEMORY_ICON.lock() {
        if let Some(state) = guard.take() {
            if state.hicon != 0 {
                unsafe {
                    DestroyIcon(state.hicon as *mut std::ffi::c_void);
                }
            }
        }
    }
    // The icon created from PNG bytes is still owned by the shell after
    // NOTIFYICONDATAW is processed, so keep it alive until the process ends.
    // Restoring the normal Deryxen icon re-enables its context menu.
    set_tray_menu_enabled(true);
}

#[cfg(not(windows))]
pub fn restore_tray_icon(_status: &Mutex<TrayStatus>) {}

/// Show, restore and focus the compact Deryxen Optimizer window of this
/// process. Used when the main window is hidden so no eframe pass is needed.
/// `always_on_top` keeps the window topmost when it is restored.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn show_optimizer_window(always_on_top: bool) -> bool {
    #[cfg(windows)]
    {
        let hwnd = find_window(None, Some("Deryxen Optimizer"), Some(std::process::id()));
        if hwnd.is_null() {
            log::warn!("show_optimizer_window: optimizer window not found yet");
            return false;
        }
        let ok = restore_window(hwnd, always_on_top);
        if !ok {
            log::warn!(
                "show_optimizer_window: restore_window failed for hwnd {:?}",
                hwnd
            );
        } else {
            log::info!(
                "show_optimizer_window: optimizer window shown (hwnd {:?})",
                hwnd
            );
        }
        ok
    }
    #[cfg(not(windows))]
    {
        let _ = always_on_top;
        false
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn copy_wide<const N: usize>(out: &mut [u16; N], text: &str) {
    let encoded: Vec<u16> = text.encode_utf16().take(N.saturating_sub(1)).collect();
    out[..encoded.len()].copy_from_slice(&encoded);
}

#[cfg(windows)]
struct WindowSearch<'a> {
    class: Option<&'a str>,
    title: Option<&'a str>,
    pid: Option<u32>,
    found: windows_sys::Win32::Foundation::HWND,
}

#[cfg(windows)]
unsafe extern "system" fn search_window_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::BOOL {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetWindowTextW, GetWindowThreadProcessId,
    };
    let search = &mut *(lparam as *mut WindowSearch<'_>);
    if let Some(pid) = search.pid {
        let mut window_pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut window_pid);
        if window_pid != pid {
            return 1;
        }
    }
    if let Some(class) = search.class {
        let mut buf = [0u16; 256];
        let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return 1;
        }
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        if name != class {
            return 1;
        }
    }
    if let Some(title) = search.title {
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return 1;
        }
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        if name != title {
            return 1;
        }
    }
    search.found = hwnd;
    0
}

#[cfg(windows)]
fn find_window(
    class: Option<&str>,
    title: Option<&str>,
    pid: Option<u32>,
) -> *mut std::ffi::c_void {
    use windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows;
    let mut search = WindowSearch {
        class,
        title,
        pid,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(
            Some(search_window_proc),
            &mut search as *mut _ as windows_sys::Win32::Foundation::LPARAM,
        );
    }
    search.found
}

#[cfg(windows)]
fn restore_window(hwnd: *mut std::ffi::c_void, always_on_top: bool) -> bool {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
        SetForegroundWindow, SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW,
    };
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        let foreground = GetForegroundWindow();
        let foreground_thread = if foreground.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, std::ptr::null_mut())
        };
        let current_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        // A topmost Optimizer stays above other windows. The main window
        // briefly becomes topmost so Windows lets it come to the front, then
        // returns to the normal z-order.
        let after = if always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        if !always_on_top {
            SetWindowPos(
                hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
        if attached {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }
    }
    true
}

/// Show, restore and focus the Deryxen main window of this process.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn restore_main_window() -> bool {
    #[cfg(windows)]
    {
        let hwnd = find_window(None, Some("Deryxen"), Some(std::process::id()));
        restore_window(hwnd, false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Restore a Deryxen main window when a second instance starts.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn restore_existing_instance_window() -> bool {
    #[cfg(windows)]
    {
        let hwnd = find_window(None, Some("Deryxen"), None);
        restore_window(hwnd, false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Primary screen work area (the desktop minus the taskbar).
#[allow(dead_code)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub fn primary_work_area() -> Option<WorkArea> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                &mut rect as *mut RECT as *mut std::ffi::c_void,
                0,
            )
        };
        if ok == 0 {
            None
        } else {
            Some(WorkArea {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            })
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Set when the main window had to be restored to pump the optimizer open.
/// The app hides it again once the optimizer viewport has been registered.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn request_hide_main_after_optimizer() {
    HIDE_MAIN_AFTER_OPTIMIZER.store(true, Ordering::SeqCst);
}

/// Take the pending request to hide the main window after opening the optimizer.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn take_hide_main_after_optimizer() -> bool {
    HIDE_MAIN_AFTER_OPTIMIZER.swap(false, Ordering::SeqCst)
}

/// True when the main window is visible and not minimized. Used to choose
/// between the in-app result notice and a tray notification.
pub fn main_window_shown() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        let hwnd = find_window(None, Some("Deryxen"), Some(std::process::id()));
        if hwnd.is_null() {
            return true;
        }
        unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Show a real Windows notification through the existing tray icon.
#[cfg(windows)]
pub fn notify_tray_status(status: &Mutex<TrayStatus>, title: &str, body: &str, warning: bool) {
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_INFO, NIIF_INFO, NIIF_WARNING, NIM_MODIFY, NOTIFYICONDATAW,
    };
    let tray_id = status.lock().map(|s| s.tray_id).unwrap_or(0);
    let hwnd = find_window(Some("tray_icon_app"), None, Some(std::process::id()));
    if hwnd.is_null() || tray_id == 0 {
        return;
    }
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = tray_id;
        nid.uFlags = NIF_INFO;
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, body);
        nid.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

#[cfg(not(windows))]
pub fn notify_tray_status(_status: &Mutex<TrayStatus>, _title: &str, _body: &str, _warning: bool) {}

#[cfg(windows)]
fn remove_tray_icon_now(status: &Mutex<TrayStatus>) {
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};
    let tray_id = status.lock().map(|s| s.tray_id).unwrap_or(0);
    let hwnd = find_window(Some("tray_icon_app"), None, Some(std::process::id()));
    if hwnd.is_null() || tray_id == 0 {
        return;
    }
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = tray_id;
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

/// Stop the worker, remove the tray icon and end the process. This path does
/// not depend on the main window, so it works after the window is hidden.
#[cfg(windows)]
fn quit_from_tray(control: &TrayControl) {
    remove_tray_icon_now(control.status.as_ref());
    shutdown_worker(control);
    std::process::exit(0);
}

#[cfg_attr(not(windows), allow(dead_code))]
const RESTORE_EVENT_NAME: &str = "Local\\Deryxen.RestoreRequest";

/// Create the named event used by a second instance to restore this one.
#[cfg(windows)]
pub fn create_restore_event() {
    use windows_sys::Win32::System::Threading::CreateEventW;
    let name = wide(RESTORE_EVENT_NAME);
    unsafe {
        let handle = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if !handle.is_null() {
            RESTORE_EVENT_HANDLE.store(handle as isize, Ordering::Relaxed);
        }
    }
}

/// Wake the already running instance. Returns false when no event exists.
#[cfg(windows)]
pub fn signal_restore_event() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    let name = wide(RESTORE_EVENT_NAME);
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if handle.is_null() {
            return false;
        }
        let ok = SetEvent(handle) != 0;
        CloseHandle(handle);
        ok
    }
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn create_restore_event() {}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn signal_restore_event() -> bool {
    false
}

/// Listen for restore requests from a second Deryxen launch and bring this
/// instance's main window to the foreground.
#[cfg(windows)]
pub fn spawn_restore_listener(ctx: egui::Context) {
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    let handle = RESTORE_EVENT_HANDLE.load(Ordering::Relaxed) as *mut std::ffi::c_void;
    let handle = if handle.is_null() {
        let name = wide(RESTORE_EVENT_NAME);
        unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) }
    } else {
        handle
    };
    if handle.is_null() {
        return;
    }
    let handle_addr = handle as isize;
    let _ = std::thread::Builder::new()
        .name("deryxen-restore-listener".to_string())
        .spawn(move || loop {
            if RESTORE_LISTENER_STOP.load(Ordering::Relaxed) {
                break;
            }
            let wait = unsafe { WaitForSingleObject(handle_addr as *mut std::ffi::c_void, 250) };
            if wait == 0 {
                restore_main_window();
                ctx.request_repaint();
            }
        });
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn spawn_restore_listener(_ctx: egui::Context) {}

#[cfg(windows)]
pub struct HotkeyState {
    _manager: global_hotkey::GlobalHotKeyManager,
    hotkey: global_hotkey::hotkey::HotKey,
    spec: deryxen_core::settings::HotkeySpec,
}

/// True when `state` already holds the same combination as `spec`.
#[cfg(windows)]
pub fn hotkey_is_active(
    state: &Option<HotkeyState>,
    spec: &deryxen_core::settings::HotkeySpec,
) -> bool {
    state.as_ref().is_some_and(|s| s.spec == *spec)
}

/// Register `spec` and make it the active hotkey. The old hotkey stays active
/// until Windows accepts the new one, so a failed change never leaves Deryxen
/// without a shortcut.
#[cfg(windows)]
pub fn replace_hotkey(
    state: &mut Option<HotkeyState>,
    spec: &deryxen_core::settings::HotkeySpec,
) -> Result<(), String> {
    deryxen_core::settings::validate_hotkey(spec)?;
    if hotkey_is_active(state, spec) {
        return Ok(());
    }
    let new_state =
        register_hotkey(spec).map_err(|e| format!("{e} The previous shortcut stays active."))?;
    // Dropping the old state unregisters the old combination.
    *state = Some(new_state);
    Ok(())
}

/// Register a global hotkey. Returns a readable error when the key is invalid or taken.
#[cfg(windows)]
pub fn register_hotkey(spec: &deryxen_core::settings::HotkeySpec) -> Result<HotkeyState, String> {
    use global_hotkey::hotkey::{HotKey, Modifiers};
    use global_hotkey::GlobalHotKeyManager;

    let code = key_to_code(&spec.key)
        .ok_or_else(|| format!("Deryxen cannot use \"{}\" as a hotkey key.", spec.key))?;
    let mut mods = Modifiers::empty();
    if spec.ctrl {
        mods |= Modifiers::CONTROL;
    }
    if spec.alt {
        mods |= Modifiers::ALT;
    }
    if spec.shift {
        mods |= Modifiers::SHIFT;
    }
    if spec.win {
        mods |= Modifiers::SUPER;
    }
    let hotkey = HotKey::new(Some(mods), code);
    let manager = GlobalHotKeyManager::new()
        .map_err(|e| format!("Windows did not allow hotkey registration: {e}"))?;
    manager.register(hotkey).map_err(|e| {
        format!(
            "{} is already in use or blocked by Windows ({}).",
            spec.display(),
            e
        )
    })?;
    Ok(HotkeyState {
        _manager: manager,
        hotkey,
        spec: spec.clone(),
    })
}

#[allow(clippy::items_after_test_module)]
#[cfg(test)]
mod tests {
    use super::*;
    use deryxen_core::battery::PowerSource;

    #[test]
    fn tray_action_ids_map_correctly() {
        for (id, expected) in [
            ("open", TrayAction::Open),
            ("open_optimizer", TrayAction::OpenOptimizer),
            ("optimize", TrayAction::Optimize),
            ("memory_status", TrayAction::MemoryStatus),
            ("battery_status", TrayAction::BatteryStatus),
            ("network_status", TrayAction::NetworkStatus),
            ("settings", TrayAction::Settings),
            ("check_updates", TrayAction::CheckUpdates),
            ("about", TrayAction::About),
            ("quit", TrayAction::Quit),
        ] {
            assert_eq!(TrayAction::from_id(id), Some(expected));
        }
        assert_eq!(TrayAction::from_id("unknown"), None);
    }

    #[test]
    fn tray_menu_shows_real_status_and_disables_unavailable_actions() {
        let mut status = TrayStatus {
            elevated: true,
            ..Default::default()
        };
        let empty = tray_menu_presentation(&status);
        assert!(empty.optimize_enabled);
        assert!(!empty.memory_enabled);
        assert!(!empty.battery_enabled);
        assert!(!empty.network_enabled);
        assert_eq!(empty.memory_label, "Memory Status: Unavailable");
        assert_eq!(empty.battery_label, "Battery Status: No battery");
        assert_eq!(empty.network_label, "Network Status: Unavailable");
        assert!(empty.updates_enabled);

        status.memory = MemoryStats {
            total_bytes: 16 * 1024 * 1024 * 1024,
            available_bytes: 8 * 1024 * 1024 * 1024,
            used_bytes: 8 * 1024 * 1024 * 1024,
            used_percent: 50.0,
            ..Default::default()
        };
        status.battery = BatterySnapshot {
            present: true,
            percent: Some(78),
            charging: true,
            power_source: PowerSource::Ac,
            ..Default::default()
        };
        status.network = NetworkSpeed {
            available: true,
            connected: true,
            download_bps: 2.5 * 1024.0 * 1024.0,
            upload_bps: 128.0 * 1024.0,
            captured_at: 1,
        };
        let live = tray_menu_presentation(&status);
        assert!(live.memory_enabled);
        assert_eq!(
            live.memory_label,
            "Memory Status: 50% used · 8.00 GB available"
        );
        assert!(live.battery_enabled);
        assert_eq!(live.battery_label, "Battery Status: 78% · Charging");
        assert!(live.network_enabled);
        assert!(live.network_label.contains("2.50 MB/s"));
        assert!(live.network_label.contains("128 KB/s"));

        // While cleaning, the action is disabled and shows progress.
        status.cleaning = true;
        let busy = tray_menu_presentation(&status);
        assert!(!busy.optimize_enabled);
        assert_eq!(busy.optimize_label, "Optimizing Memory…");
        status.cleaning = false;

        // Offline network and missing battery show honest states.
        status.network.connected = false;
        status.battery.present = false;
        let offline = tray_menu_presentation(&status);
        assert!(!offline.network_enabled);
        assert_eq!(offline.network_label, "Network Status: Disconnected");
        assert!(!offline.battery_enabled);

        // Permission and selected-area problems disable the action clearly.
        status.elevated = false;
        let no_admin = tray_menu_presentation(&status);
        assert!(!no_admin.optimize_enabled);
        assert!(no_admin.optimize_label.contains("administrator"));
        status.elevated = true;
        status.areas = CleanAreas {
            combined_page_list: false,
            modified_page_list: false,
            processes_working_set: false,
            system_working_set: false,
            standby_list: false,
            standby_list_low_priority: false,
        };
        let no_areas = tray_menu_presentation(&status);
        assert!(!no_areas.optimize_enabled);
        assert!(no_areas.optimize_label.contains("no areas"));

        status.update_busy = true;
        let updating = tray_menu_presentation(&status);
        assert!(!updating.updates_enabled);
        assert_eq!(updating.updates_label, "Checking for Updates…");
    }

    #[test]
    fn tray_clean_cannot_start_twice_in_a_row() {
        let mut status = TrayStatus {
            elevated: true,
            ..Default::default()
        };
        let first = begin_tray_clean(&mut status);
        assert!(first.is_ok());
        assert!(status.cleaning);
        assert_eq!(begin_tray_clean(&mut status), Err("already cleaning"));
        status.cleaning = false;
        status.elevated = false;
        assert_eq!(begin_tray_clean(&mut status), Err("needs administrator"));
        status.elevated = true;
        status.areas = CleanAreas {
            combined_page_list: false,
            modified_page_list: false,
            processes_working_set: false,
            system_working_set: false,
            standby_list: false,
            standby_list_low_priority: false,
        };
        assert_eq!(begin_tray_clean(&mut status), Err("no areas"));
    }

    #[test]
    fn shutdown_worker_signals_and_joins_the_worker_thread() {
        let (tx, rx) = std::sync::mpsc::channel::<WorkerCmd>();
        let handle = std::thread::spawn(move || {
            while let Ok(command) = rx.recv() {
                if matches!(command, WorkerCmd::Shutdown) {
                    break;
                }
            }
        });
        let control = TrayControl {
            status: Arc::new(Mutex::new(TrayStatus::default())),
            clean_tx: tx,
            worker: Arc::new(Mutex::new(Some(handle))),
            optimizer: std::sync::OnceLock::new(),
        };
        shutdown_worker(&control);
        assert!(control.worker.lock().unwrap().is_none());
        // A second call is safe and does not panic.
        shutdown_worker(&control);
    }

    #[cfg(not(windows))]
    #[test]
    fn tray_window_helpers_are_honest_off_windows() {
        assert!(!restore_main_window());
        assert!(!restore_existing_instance_window());
        assert!(!signal_restore_event());
        assert!(!show_optimizer_window(false));
        assert!(main_window_shown());
        assert!(poll_tray_actions().is_empty());
    }

    /// Writes an enlarged strip of real rendered tray icons for visual review.
    /// Run with DERYXEN_TRAY_SNAPSHOT=<path> and --ignored on a machine without
    /// a Windows notification area.
    #[test]
    #[ignore]
    fn snapshot_tray_icons() {
        let Ok(path) = std::env::var("DERYXEN_TRAY_SNAPSHOT") else {
            return;
        };
        let base = MemoryStats {
            total_bytes: 8 * 1024 * 1024 * 1024,
            used_bytes: 0,
            available_bytes: 0,
            used_percent: 0.0,
            ..Default::default()
        };
        let samples = [
            (TrayDisplayMode::Logo, 69.0f32),
            (TrayDisplayMode::MemoryUsage, 69.0),
            (TrayDisplayMode::Percentage, 69.0),
            (TrayDisplayMode::MemoryBar, 69.0),
            (TrayDisplayMode::Hidden, 69.0),
            (TrayDisplayMode::MemoryBar, 91.0),
            (TrayDisplayMode::Percentage, 7.0),
            (TrayDisplayMode::MemoryUsage, 12.5),
        ];
        let scale = 6u32;
        let cell = 32 * scale;
        let gap = 12u32;
        let width = samples.len() as u32 * cell + (samples.len() as u32 + 1) * gap;
        let height = cell + 2 * gap;
        let mut canvas =
            image::RgbaImage::from_pixel(width, height, image::Rgba([42, 44, 50, 255]));
        for (i, (mode, pct)) in samples.iter().enumerate() {
            let mut stats = base;
            stats.used_percent = *pct;
            stats.used_bytes = (stats.total_bytes as f64 * (*pct as f64) / 100.0) as u64;
            stats.available_bytes = stats.total_bytes - stats.used_bytes;
            let (w, h, rgba) = tray_icon_rgba(&stats, *mode);
            let icon = image::RgbaImage::from_raw(w, h, rgba).unwrap();
            let big =
                image::imageops::resize(&icon, cell, cell, image::imageops::FilterType::Lanczos3);
            let x = gap + i as u32 * (cell + gap);
            image::imageops::overlay(&mut canvas, &big, x as i64, gap as i64);
        }
        canvas.save(&path).unwrap();
    }

    #[test]
    fn tray_icon_renders_usage_and_handles_missing_data() {
        let stats = MemoryStats {
            total_bytes: 8 * 1024 * 1024 * 1024,
            available_bytes: 2 * 1024 * 1024 * 1024,
            used_bytes: 6 * 1024 * 1024 * 1024,
            used_percent: 75.0,
            ..Default::default()
        };
        for mode in TrayDisplayMode::ALL {
            let (w, h, rgba) = tray_icon_rgba(&stats, mode);
            assert_eq!((w, h), (32, 32));
            assert_eq!(rgba.len(), 32 * 32 * 4);
            assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
            // Missing readings still give a visible icon, never a panic.
            let (_, _, missing) = tray_icon_rgba(&MemoryStats::default(), mode);
            assert!(missing.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
        }
        // A full and an empty reading produce different icon images in the
        // bar, percentage and logo-combined modes.
        let mut full = stats;
        full.used_percent = 100.0;
        full.used_bytes = full.total_bytes;
        full.available_bytes = 0;
        let mut empty = stats;
        empty.used_percent = 0.0;
        empty.used_bytes = 0;
        empty.available_bytes = empty.total_bytes;
        for mode in [TrayDisplayMode::MemoryBar, TrayDisplayMode::Percentage] {
            let (_, _, full_rgba) = tray_icon_rgba(&full, mode);
            let (_, _, empty_rgba) = tray_icon_rgba(&empty, mode);
            assert_ne!(full_rgba, empty_rgba, "mode {mode:?} must show usage");
        }
        // The numeric usage modes follow the used byte count.
        let mut more = stats;
        more.used_bytes = 7 * 1024 * 1024 * 1024;
        more.available_bytes = more.total_bytes - more.used_bytes;
        {
            let mode = TrayDisplayMode::MemoryUsage;
            let (_, _, a) = tray_icon_rgba(&stats, mode);
            let (_, _, b) = tray_icon_rgba(&more, mode);
            assert_ne!(a, b, "mode {mode:?} must follow used memory");
            assert_ne!(tray_icon_key(&stats, mode), tray_icon_key(&more, mode));
        }
        // Keys keep the same image for unchanged readings and for logo modes,
        // so the watcher does not recreate the HICON on every poll.
        assert_eq!(
            tray_icon_key(&stats, TrayDisplayMode::Percentage),
            tray_icon_key(&stats, TrayDisplayMode::Percentage)
        );
        assert_eq!("logo", tray_icon_key(&stats, TrayDisplayMode::Logo));
        assert_eq!("hidden", tray_icon_key(&stats, TrayDisplayMode::Hidden));
        let mut slightly = stats;
        slightly.used_percent = 75.2;
        assert_eq!(
            tray_icon_key(&stats, TrayDisplayMode::MemoryBar),
            tray_icon_key(&slightly, TrayDisplayMode::MemoryBar)
        );
        let mut next = stats;
        next.used_percent = 76.0;
        assert_ne!(
            tray_icon_key(&stats, TrayDisplayMode::MemoryBar),
            tray_icon_key(&next, TrayDisplayMode::MemoryBar)
        );
        let missing = MemoryStats::default();
        assert!(tray_icon_key(&missing, TrayDisplayMode::MemoryUsage).contains("unavailable"));
        // The two logo-only modes show the bundled application logo.
        let (_, _, logo) = tray_icon_rgba(&stats, TrayDisplayMode::Logo);
        let (_, _, hidden) = tray_icon_rgba(&stats, TrayDisplayMode::Hidden);
        assert_eq!(logo, hidden);
    }
}

#[cfg(windows)]
pub fn hotkey_pressed(state: &Option<HotkeyState>) -> bool {
    let Some(state) = state.as_ref() else {
        return false;
    };
    let target = state.hotkey.id();
    let mut pressed = false;
    while let Ok(event) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
        if event.id() == target && event.state() == global_hotkey::HotKeyState::Pressed {
            pressed = true;
        }
    }
    pressed
}

#[cfg(windows)]
fn key_to_code(key: &str) -> Option<global_hotkey::hotkey::Code> {
    use global_hotkey::hotkey::Code;
    let code = match key {
        "A" => Code::KeyA,
        "B" => Code::KeyB,
        "C" => Code::KeyC,
        "D" => Code::KeyD,
        "E" => Code::KeyE,
        "F" => Code::KeyF,
        "G" => Code::KeyG,
        "H" => Code::KeyH,
        "I" => Code::KeyI,
        "J" => Code::KeyJ,
        "K" => Code::KeyK,
        "L" => Code::KeyL,
        "M" => Code::KeyM,
        "N" => Code::KeyN,
        "O" => Code::KeyO,
        "P" => Code::KeyP,
        "Q" => Code::KeyQ,
        "R" => Code::KeyR,
        "S" => Code::KeyS,
        "T" => Code::KeyT,
        "U" => Code::KeyU,
        "V" => Code::KeyV,
        "W" => Code::KeyW,
        "X" => Code::KeyX,
        "Y" => Code::KeyY,
        "Z" => Code::KeyZ,
        "0" => Code::Digit0,
        "1" => Code::Digit1,
        "2" => Code::Digit2,
        "3" => Code::Digit3,
        "4" => Code::Digit4,
        "5" => Code::Digit5,
        "6" => Code::Digit6,
        "7" => Code::Digit7,
        "8" => Code::Digit8,
        "9" => Code::Digit9,
        "F1" => Code::F1,
        "F2" => Code::F2,
        "F3" => Code::F3,
        "F4" => Code::F4,
        "F5" => Code::F5,
        "F6" => Code::F6,
        "F7" => Code::F7,
        "F8" => Code::F8,
        "F9" => Code::F9,
        "F10" => Code::F10,
        "F11" => Code::F11,
        "F12" => Code::F12,
        "F13" => Code::F13,
        "F14" => Code::F14,
        "F15" => Code::F15,
        "F16" => Code::F16,
        "F17" => Code::F17,
        "F18" => Code::F18,
        "F19" => Code::F19,
        "F20" => Code::F20,
        "F21" => Code::F21,
        "F22" => Code::F22,
        "F23" => Code::F23,
        "F24" => Code::F24,
        "Space" => Code::Space,
        "Tab" => Code::Tab,
        "Enter" => Code::Enter,
        "Insert" => Code::Insert,
        "Delete" => Code::Delete,
        "Home" => Code::Home,
        "End" => Code::End,
        "PageUp" => Code::PageUp,
        "PageDown" => Code::PageDown,
        "Up" => Code::ArrowUp,
        "Down" => Code::ArrowDown,
        "Left" => Code::ArrowLeft,
        "Right" => Code::ArrowRight,
        "Comma" => Code::Comma,
        "Period" => Code::Period,
        "Slash" => Code::Slash,
        "Semicolon" => Code::Semicolon,
        "Quote" => Code::Quote,
        "OpenBracket" => Code::BracketLeft,
        "CloseBracket" => Code::BracketRight,
        "Backslash" => Code::Backslash,
        "Minus" => Code::Minus,
        "Equals" => Code::Equal,
        "Backtick" => Code::Backquote,
        _ => return None,
    };
    Some(code)
}
