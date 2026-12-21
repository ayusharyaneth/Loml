//! Deryxen core: platform logic with no UI dependencies.
//!
//! Windows APIs are used through `windows-sys`. On other platforms the modules
//! compile to honest stubs so that logic and tests can run on Linux.

pub mod battery;
pub mod battery_win;
pub mod clock;
pub mod dock;
pub mod drive_cleaner;
pub mod format;
pub mod history;
pub mod memory;
pub mod network;
pub mod process;
pub mod settings;
pub mod startup;
pub mod update;
pub mod wireless;

#[cfg(windows)]
#[path = "wireless_win.rs"]
mod wireless_win;

/// App version, taken from the workspace package.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Product name used in UI and notifications.
pub const PRODUCT: &str = "Deryxen";

/// Author list from the workspace package.
pub const AUTHORS: &str = env!("CARGO_PKG_AUTHORS");

/// Project URL from the workspace package.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// Licence identifier from the workspace package.
pub const LICENSE: &str = env!("CARGO_PKG_LICENSE");

/// Copyright line from the LICENSE file.
pub const COPYRIGHT: &str = "© 2026 Ayush";
