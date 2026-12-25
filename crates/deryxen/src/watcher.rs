//! Dedicated live memory watcher. One thread per process, independent of the
//! main window lifecycle. It reads real Windows physical-memory statistics and
//! updates the single Deryxen notification-area icon and shared status.

use crate::platform::{self, TrayStatus};
use crate::worker::AppEvent;
use deryxen_core::memory::memory_stats;
use deryxen_core::settings::MemoryWatcherSettings;
use deryxen_core::settings::TrayDisplayMode;
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct WatcherConfig {
    /// True when the watcher should read memory and update the tray icon.
    pub active: bool,
    pub interval: Duration,
    pub display_mode: TrayDisplayMode,
}

impl WatcherConfig {
    /// Build the runtime configuration from persisted settings and the
    /// session's start state.
    pub fn from_settings(settings: &MemoryWatcherSettings, session_active: bool) -> Self {
        Self {
            active: settings.enabled && (settings.auto_start || session_active),
            interval: Duration::from_secs(settings.refresh_seconds.clamp(1, 30) as u64),
            display_mode: settings.display_mode,
        }
    }
}

/// Handle to the single memory watcher thread. Dropping the app calls
/// `shutdown`, which stops and joins the thread.
pub struct MemoryWatcher {
    shared: Arc<WatcherShared>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

struct WatcherShared {
    config: Mutex<WatcherConfig>,
    wake: Condvar,
    stop: AtomicBool,
}

impl MemoryWatcher {
    pub fn spawn(
        status: Arc<Mutex<TrayStatus>>,
        events: Sender<AppEvent>,
        ctx: egui::Context,
        config: WatcherConfig,
    ) -> Self {
        Self::spawn_with_visibility(status, events, ctx, config, platform::main_window_shown)
    }

    /// Spawn the watcher with an explicit check for whether the main window can
    /// drain UI events. Tests use this to simulate a hidden main window.
    fn spawn_with_visibility<F>(
        status: Arc<Mutex<TrayStatus>>,
        events: Sender<AppEvent>,
        ctx: egui::Context,
        config: WatcherConfig,
        visible: F,
    ) -> Self
    where
        F: Fn() -> bool + Send + 'static,
    {
        let shared = Arc::new(WatcherShared {
            config: Mutex::new(config),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let thread_shared = shared.clone();
        let handle = std::thread::Builder::new()
            .name("deryxen-memory-watcher".to_string())
            .spawn(move || run_watcher(thread_shared, status, events, ctx, visible))
            .ok();
        Self {
            shared,
            handle: Mutex::new(handle),
        }
    }

    /// Apply new settings and wake the watcher so changes take effect at once.
    pub fn update(&self, config: WatcherConfig) {
        if let Ok(mut guard) = self.shared.config.lock() {
            *guard = config;
        }
        self.shared.wake.notify_all();
    }

    /// Stop the watcher thread. It waits on a condition variable, so this
    /// returns quickly.
    pub fn shutdown(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.shared.config.lock() {
            guard.active = false;
        }
        self.shared.wake.notify_all();
        let handle = self.handle.lock().ok().and_then(|mut slot| slot.take());
        if let Some(handle) = handle {
            std::thread::spawn(move || {
                let start = Instant::now();
                while !handle.is_finished() && start.elapsed() < Duration::from_millis(1200) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if handle.is_finished() {
                    let _ = handle.join();
                }
            });
        }
    }
}

fn run_watcher<F>(
    shared: Arc<WatcherShared>,
    status: Arc<Mutex<TrayStatus>>,
    events: Sender<AppEvent>,
    ctx: egui::Context,
    main_window_visible: F,
) where
    F: Fn() -> bool,
{
    let mut tray_applied = false;
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let cfg = match shared.config.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => break,
        };
        if !cfg.active {
            if tray_applied {
                platform::restore_tray_icon(status.as_ref());
                tray_applied = false;
            }
            // Wait until settings change or shutdown. A timeout is a safety net.
            let guard = match shared.config.lock() {
                Ok(guard) => guard,
                Err(_) => break,
            };
            let _ = shared.wake.wait_timeout(guard, Duration::from_millis(500));
            continue;
        }
        tray_applied = true;
        let stats = memory_stats();
        if stats.total_bytes > 0 {
            if let Ok(mut status) = status.lock() {
                status.memory = stats;
            }
            // A hidden main window does not run eframe updates, so nothing
            // drains the event channel. Keep the shared status and tray icon
            // live, but skip UI events until the window is visible again.
            if main_window_visible() {
                let _ = events.send(AppEvent::Memory(stats));
            }
        }
        platform::update_tray_memory(status.as_ref(), &stats, cfg.display_mode);
        ctx.request_repaint();
        let guard = match shared.config.lock() {
            Ok(guard) => guard,
            Err(_) => break,
        };
        let _ = shared.wake.wait_timeout(guard, cfg.interval);
    }
    if tray_applied {
        platform::restore_tray_icon(status.as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_config_follows_enable_autostart_and_clamps_interval() {
        let mut settings = MemoryWatcherSettings::default();
        let cfg = WatcherConfig::from_settings(&settings, false);
        assert!(cfg.active);
        assert_eq!(cfg.interval, Duration::from_secs(2));

        settings.auto_start = false;
        assert!(!WatcherConfig::from_settings(&settings, false).active);
        assert!(WatcherConfig::from_settings(&settings, true).active);

        settings.enabled = false;
        assert!(!WatcherConfig::from_settings(&settings, true).active);

        settings.enabled = true;
        settings.refresh_seconds = 0;
        assert_eq!(
            WatcherConfig::from_settings(&settings, true).interval,
            Duration::from_secs(1)
        );
        settings.refresh_seconds = 999;
        assert_eq!(
            WatcherConfig::from_settings(&settings, true).interval,
            Duration::from_secs(30)
        );
        settings.display_mode = TrayDisplayMode::Percentage;
        assert_eq!(
            WatcherConfig::from_settings(&settings, true).display_mode,
            TrayDisplayMode::Percentage
        );
    }

    fn test_config() -> WatcherConfig {
        WatcherConfig {
            active: true,
            interval: Duration::from_millis(10),
            display_mode: TrayDisplayMode::MemoryBar,
        }
    }

    #[test]
    fn hidden_main_window_does_not_pile_up_memory_events() {
        let status = Arc::new(Mutex::new(TrayStatus::default()));
        let (events, rx) = std::sync::mpsc::channel();
        let watcher = MemoryWatcher::spawn_with_visibility(
            status.clone(),
            events,
            egui::Context::default(),
            test_config(),
            || false,
        );
        // Let the watcher poll several times while the main window is hidden.
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            let read_memory = status
                .lock()
                .map(|s| s.memory.total_bytes > 0)
                .unwrap_or(false);
            if read_memory {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(120));
        // The shared status still updates, but no UI event is queued.
        assert!(status.lock().unwrap().memory.total_bytes > 0);
        for _ in 0..10 {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                Ok(_) => panic!("hidden window must not queue memory events"),
            }
        }
        watcher.shutdown();
        assert!(matches!(
            rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
                | Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn visible_main_window_receives_memory_events() {
        let status = Arc::new(Mutex::new(TrayStatus::default()));
        let (events, rx) = std::sync::mpsc::channel();
        let watcher = MemoryWatcher::spawn_with_visibility(
            status,
            events,
            egui::Context::default(),
            test_config(),
            || true,
        );
        let received = rx.recv_timeout(Duration::from_secs(2));
        watcher.shutdown();
        assert!(
            matches!(received, Ok(AppEvent::Memory(stats)) if stats.total_bytes > 0),
            "visible window should receive live memory events"
        );
    }
}
