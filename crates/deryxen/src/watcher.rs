//! Dedicated live memory watcher. One thread per process, independent of the
//! main window lifecycle. It reads real Windows physical-memory statistics and
//! updates the single Deryxen notification-area icon and shared status.

use crate::platform::{self, TrayStatus};
use crate::worker::AppEvent;
use deryxen_core::memory::memory_stats;
use deryxen_core::settings::MemoryWatcherSettings;
use deryxen_core::settings::TrayIndicatorStyle;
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
    pub style: TrayIndicatorStyle,
}

impl WatcherConfig {
    /// Build the runtime configuration from persisted settings and the
    /// session's start state.
    pub fn from_settings(settings: &MemoryWatcherSettings, session_active: bool) -> Self {
        Self {
            active: settings.enabled && (settings.auto_start || session_active),
            interval: Duration::from_secs(settings.refresh_seconds.clamp(1, 60) as u64),
            style: settings.tray_style,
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
        let shared = Arc::new(WatcherShared {
            config: Mutex::new(config),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let thread_shared = shared.clone();
        let handle = std::thread::Builder::new()
            .name("deryxen-memory-watcher".to_string())
            .spawn(move || run_watcher(thread_shared, status, events, ctx))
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
            let start = Instant::now();
            while !handle.is_finished() && start.elapsed() < Duration::from_millis(1200) {
                std::thread::sleep(Duration::from_millis(10));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}

fn run_watcher(
    shared: Arc<WatcherShared>,
    status: Arc<Mutex<TrayStatus>>,
    events: Sender<AppEvent>,
    ctx: egui::Context,
) {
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
            let _ = events.send(AppEvent::Memory(stats));
        }
        platform::update_tray_memory(status.as_ref(), &stats, cfg.style);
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
            Duration::from_secs(60)
        );
        settings.tray_style = TrayIndicatorStyle::Ring;
        assert_eq!(
            WatcherConfig::from_settings(&settings, true).style,
            TrayIndicatorStyle::Ring
        );
    }
}
