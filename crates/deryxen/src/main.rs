//! Deryxen entry point.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod optimizer;
mod platform;
mod screens;
mod theme;
mod updater;
mod watcher;
mod widgets;
mod worker;

use app::DeryxenApp;
use deryxen_core::settings::{AppPaths, Settings};
use eframe::egui;
use std::sync::Arc;

/// Create the per-session single-instance mutex. Returns false when Deryxen is
/// already running. The handle is kept for the life of the process on purpose.
#[cfg(windows)]
fn acquire_single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name: Vec<u16> = "Local\\Deryxen.SingleInstance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if handle.is_null() {
            // If the mutex cannot be created, do not block startup.
            return true;
        }
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    let args: Vec<String> = std::env::args().collect();

    // Update helper mode: no window, no single-instance mutex. The helper waits
    // for the main Deryxen process, runs the verified installer, and starts
    // Deryxen again with or without an error message.
    if let Some(index) = args.iter().position(|a| a == "--apply-update") {
        let parent_pid = args
            .get(index + 1)
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        let installer = args.get(index + 2).cloned().unwrap_or_default();
        let version = args.get(index + 3).cloned().unwrap_or_default();
        let app_exe = args.get(index + 4).cloned().unwrap_or_default();
        updater::run_update_helper(
            parent_pid,
            std::path::Path::new(&installer),
            &version,
            std::path::Path::new(&app_exe),
        );
        return Ok(());
    }

    let force_minimized = args.iter().any(|a| a == "--minimized");
    let start_optimizer = args.iter().any(|a| a == "--optimizer");
    let update_failed = args
        .iter()
        .position(|a| a == "--update-failed")
        .and_then(|index| args.get(index + 1).cloned());

    #[cfg(windows)]
    {
        if !acquire_single_instance() {
            // Ask the running instance to show and focus its existing window.
            if !platform::signal_restore_event() {
                let _ = platform::restore_existing_instance_window();
            }
            return Ok(());
        }
        platform::create_restore_event();
    }

    // Read start_minimized before creating the window so it can start hidden.
    let (settings, _) = Settings::load(&AppPaths::discover().settings_file);
    // A failed update always shows the window so the error is visible.
    let start_hidden = (force_minimized || settings.start_minimized) && update_failed.is_none();

    let viewport = egui::ViewportBuilder::default()
        .with_title("Deryxen")
        .with_app_id("Deryxen")
        .with_inner_size([1220.0, 800.0])
        .with_min_inner_size([1080.0, 680.0])
        .with_icon(Arc::new(platform::window_icon()))
        .with_visible(!start_hidden);

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Deryxen",
        options,
        Box::new(move |cc| {
            let app = DeryxenApp::new(cc, start_hidden, update_failed.clone(), start_optimizer);
            if start_hidden {
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            Ok(Box::new(app))
        }),
    )
}
