//! Deryxen entry point.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod dock_window;
mod platform;
mod screens;
mod theme;
mod widgets;
mod worker;

use app::DeryxenApp;
use deryxen_core::settings::{AppPaths, Settings};
use eframe::egui;
use std::sync::Arc;

/// Create the per-session single-instance mutex. Returns false when Deryxen is
/// already running, after showing a short message. The handle is kept for the
/// life of the process on purpose.
#[cfg(windows)]
fn acquire_single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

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
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let text: Vec<u16> =
                "Deryxen is already running.\r\nOpen it from the notification area."
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
            let title: Vec<u16> = "Deryxen".encode_utf16().chain(std::iter::once(0)).collect();
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
            return false;
        }
        true
    }
}

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    let args: Vec<String> = std::env::args().collect();
    let force_minimized = args.iter().any(|a| a == "--minimized");

    #[cfg(windows)]
    {
        if !acquire_single_instance() {
            return Ok(());
        }
    }

    // Read start_minimized before creating the window so it can start hidden.
    let (settings, _) = Settings::load(&AppPaths::discover().settings_file);
    let start_hidden = force_minimized || settings.start_minimized;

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
            let app = DeryxenApp::new(cc, start_hidden);
            if start_hidden {
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            Ok(Box::new(app))
        }),
    )
}
