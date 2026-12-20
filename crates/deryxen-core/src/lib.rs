//! Deryxen core: platform logic with no UI dependencies.
//!
//! Windows APIs are used through `windows-sys`. On other platforms the modules
//! compile to honest stubs so that logic and tests can run on Linux.

pub mod battery;
pub mod battery_win;
pub mod dock;
pub mod format;
pub mod history;
pub mod memory;
pub mod process;
pub mod settings;
pub mod startup;

/// App version, taken from the workspace package.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Product name used in UI and notifications.
pub const PRODUCT: &str = "Deryxen";
