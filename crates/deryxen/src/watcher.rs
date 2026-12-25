//! Live Memory Watcher: the single system tray icon of Deryxen.
//!
//! The icon is a compact near-black rounded square with bright green digits
//! that show whole-number physical RAM usage. It is rendered dynamically and
//! updated only when the displayed percentage changes. Memory readings come
//! from the existing background worker, so no second monitoring service runs.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::platform::{AppControl, SharedStatus};
#[cfg(windows)]
use crate::worker::WorkerCmd;
use deryxen_core::memory::MemoryStats;
use eframe::egui;
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Native tray bitmap size. Windows scales it to the current tray icon size.
pub const ICON_SIZE: u32 = 32;

/// Menu actions that must run on the main UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    OpenOptimizer,
    Settings,
}

static PENDING_ACTIONS: Mutex<Vec<TrayAction>> = Mutex::new(Vec::new());
static INITIALIZED: AtomicBool = AtomicBool::new(false);

/// Take the queued tray menu actions. Called by the main app each frame.
pub fn poll_tray_actions() -> Vec<TrayAction> {
    PENDING_ACTIONS
        .lock()
        .map(|mut queue| std::mem::take(&mut *queue))
        .unwrap_or_default()
}

/// Key for the rendered icon. It changes only when the displayed value or
/// the unavailable state changes, so the tray icon is not rebuilt needlessly.
pub fn memory_icon_key(stats: &MemoryStats) -> String {
    if stats.total_bytes == 0 {
        "unavailable".to_string()
    } else {
        stats.used_percent_rounded().to_string()
    }
}

/// Tooltip text that matches the displayed value.
pub fn memory_tooltip(stats: &MemoryStats) -> String {
    if stats.total_bytes == 0 {
        "Deryxen Live Memory Watcher: memory usage unavailable".to_string()
    } else {
        format!(
            "Deryxen Live Memory Watcher: {}% RAM used",
            stats.used_percent_rounded()
        )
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

/// Render the Live Memory Watcher icon as top-down RGBA.
///
/// The design is fixed: a dark, near-black rounded square with bright green
/// digits, centered and free of extra symbols. One, two and three digit values
/// use a scale that keeps every glyph inside the square.
pub fn memory_icon_rgba(stats: &MemoryStats) -> (u32, u32, Vec<u8>) {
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

    let text = if stats.total_bytes == 0 {
        "N/A".to_string()
    } else {
        stats.used_percent_rounded().to_string()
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

/// Keep the tray icon handle alive on the main thread. Dropping it removes the
/// icon, so exactly one icon exists for the whole application lifetime.
pub struct TrayHandle {
    #[cfg(windows)]
    _icon: tray_icon::TrayIcon,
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
static TRAY_RUNTIME: Mutex<Option<TrayRuntime>> = Mutex::new(None);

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

#[cfg(windows)]
fn remove_runtime() {
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;
    let runtime = TRAY_RUNTIME.lock().ok().and_then(|mut guard| guard.take());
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
    remove_runtime();
    crate::platform::shutdown_worker(control);
    std::process::exit(0);
}

/// Create the single Live Memory Watcher tray icon. Returns None on non-Windows
/// systems or when the icon already exists. The returned handle keeps the icon
/// alive; dropping it removes the icon.
pub fn init(
    ctx: egui::Context,
    control: Arc<AppControl>,
    status: Arc<Mutex<SharedStatus>>,
) -> Option<TrayHandle> {
    #[cfg(not(windows))]
    {
        let _ = (ctx, control, status);
        None
    }
    #[cfg(windows)]
    {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
        use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        if INITIALIZED.swap(true, Ordering::SeqCst) {
            log::warn!("Live Memory Watcher tray icon already exists; skipping duplicate init");
            return None;
        }

        let menu = Menu::new();
        let open_optimizer =
            MenuItem::with_id("open_optimizer", "Open Deryxen Optimizer", true, None);
        let open = MenuItem::with_id("open", "Open Deryxen", true, None);
        let optimize = MenuItem::with_id("optimize", "Optimize Memory", true, None);
        let settings = MenuItem::with_id("settings", "Settings", true, None);
        let sep = PredefinedMenuItem::separator();
        let quit = MenuItem::with_id("quit", "Exit Deryxen", true, None);
        let built = menu
            .append(&open_optimizer)
            .and_then(|_| menu.append(&open))
            .and_then(|_| menu.append(&optimize))
            .and_then(|_| menu.append(&sep))
            .and_then(|_| menu.append(&settings))
            .and_then(|_| menu.append(&sep))
            .and_then(|_| menu.append(&quit));
        if let Err(err) = built {
            log::error!("Live Memory Watcher menu could not be built: {err}");
            INITIALIZED.store(false, Ordering::SeqCst);
            return None;
        }

        let stats = status
            .lock()
            .map(|status| status.memory)
            .unwrap_or_else(|_| deryxen_core::memory::memory_stats());
        let (w, h, rgba) = memory_icon_rgba(&stats);
        let icon = match Icon::from_rgba(rgba, w, h) {
            Ok(icon) => icon,
            Err(err) => {
                log::error!("Live Memory Watcher icon is invalid: {err}");
                INITIALIZED.store(false, Ordering::SeqCst);
                return None;
            }
        };
        let tooltip = memory_tooltip(&stats);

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

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(tooltip.clone())
            .with_icon(icon)
            .build();
        let tray = match tray {
            Ok(tray) => tray,
            Err(err) => {
                log::error!("Live Memory Watcher tray icon could not be created: {err}");
                INITIALIZED.store(false, Ordering::SeqCst);
                return None;
            }
        };

        let hwnd =
            crate::platform::find_window(Some("tray_icon_app"), None, Some(std::process::id()));
        if hwnd.is_null() {
            log::error!("Live Memory Watcher tray window was not found after creation");
            drop(tray);
            INITIALIZED.store(false, Ordering::SeqCst);
            return None;
        }
        let tray_id = tray.id().as_ref().parse::<u32>().unwrap_or(1);
        if let Ok(mut runtime) = TRAY_RUNTIME.lock() {
            *runtime = Some(TrayRuntime {
                hwnd: hwnd as isize,
                tray_id,
                key: memory_icon_key(&stats),
                tooltip,
                hicon: 0,
            });
        }
        log::info!("Live Memory Watcher tray icon created (id {tray_id})");
        Some(TrayHandle { _icon: tray })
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
        use windows_sys::Win32::UI::Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_TIP, NIM_MODIFY, NOTIFYICONDATAW,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

        let key = memory_icon_key(stats);
        let tooltip = memory_tooltip(stats);
        let Ok(mut guard) = TRAY_RUNTIME.lock() else {
            return;
        };
        let Some(runtime) = guard.as_ref() else {
            return;
        };
        if runtime.key == key && runtime.tooltip == tooltip {
            return;
        }
        let hwnd = runtime.hwnd as *mut std::ffi::c_void;
        let tray_id = runtime.tray_id;
        let need_icon = runtime.key != key;
        let new_hicon = if need_icon {
            let (w, h, rgba) = memory_icon_rgba(stats);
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
        if let Some(runtime) = guard.as_mut() {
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
}

/// Remove the tray icon and release its resources. Safe to call more than once.
pub fn shutdown() {
    #[cfg(windows)]
    {
        remove_runtime();
        INITIALIZED.store(false, Ordering::SeqCst);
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
    }

    #[test]
    fn key_changes_only_when_displayed_percentage_changes() {
        assert_eq!(memory_icon_key(&stats(73.1)), "73");
        assert_eq!(memory_icon_key(&stats(73.4)), "73");
        assert_ne!(memory_icon_key(&stats(73.4)), memory_icon_key(&stats(74.0)));
        assert!(memory_tooltip(&stats(73.0)).contains("73% RAM used"));
    }

    #[test]
    fn tray_actions_queue_is_drained() {
        // No actions are queued in tests on non-Windows targets.
        let actions = poll_tray_actions();
        assert!(actions.is_empty());
    }
}
