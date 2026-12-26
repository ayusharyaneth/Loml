 <div align="center">

# ✦ Deryxen

**A smarter way to understand, optimize, and manage Windows.**

A native Windows utility that brings system optimization, hardware monitoring, storage analysis, and digital wellbeing together.

<br>

<img src="https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust">
<img src="https://img.shields.io/badge/Platform-Windows-0078D4?style=flat-square&logo=windows&logoColor=white" alt="Windows">
<img src="https://img.shields.io/badge/Architecture-x64%20%7C%20ARM64-blue?style=flat-square" alt="Architecture">
<img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="MIT License">

<br><br>

[**Download**](https://github.com/ayusharyaneth/Loml/releases) · [**Features**](#-features) · [**Build from Source**](#-build-from-source) · [**Report a Bug**](https://github.com/ayusharyaneth/Loml/issues)

</div>

---

## Overview

**Deryxen** is a Windows desktop application built to make PC maintenance and system monitoring simpler.

It brings several everyday system utilities into one application, allowing you to monitor memory and CPU usage, inspect battery health, understand disk consumption, clean up storage, and track application activity.

Built with **Rust** and native Windows capabilities, Deryxen focuses on a modular architecture, practical tools, and a clean desktop experience.

## Features

### 🧠 Memory Cleaner
Monitor physical memory and manage memory optimization.

- Live RAM usage and availability.
- Process memory information.
- Native Windows memory optimization.
- Configurable cleaning options.
- Optimization history.

### ⚡ Deryxen Optimizer
A compact interface for quick memory optimization.

- Dedicated optimizer window.
- Live memory information.
- One-click optimization.
- Quick access from the memory watcher.

### 🔋 Battery Monitor
Get a better understanding of your laptop's battery.

- Battery percentage and charging status.
- Battery health and capacity information.
- Charging and discharging rates.
- Estimated remaining battery time.
- Cycle count when available.
- Historical battery information.

*Available readings depend on the battery hardware and information exposed by Windows.*

### 🧹 Drive Cleaner
Find unnecessary files and review potential storage cleanup.

- Drive and directory scanning.
- Categorized scan results.
- File-size information.
- Protected-path handling.
- Scan progress and cancellation.
- Review-oriented cleanup workflow.

### 💽 Disk Lookup
Explore your drives and identify what is consuming storage.

- Drive usage statistics.
- File-type categorization.
- Largest-folder analysis.
- Visual storage treemap.
- Searchable file listings.
- Duplicate-file detection.
- SHA-256 fingerprinting and byte-level verification.
- Scan exclusions and hidden-file handling.

### 📊 Live Memory Watcher
Keep track of RAM usage from the Windows system tray.

- Live memory utilization.
- Compact tray indicator.
- Configurable display behavior.
- Quick access to the optimizer.

### 🖥️ Live CPU Usage Watcher
Monitor CPU utilization without opening the main window.

- Live overall CPU usage.
- System-tray indicator.
- Independent monitoring controls.

### 🌿 Digital Wellbeing
Understand how you spend time on your PC.

- Foreground application tracking.
- Application usage duration.
- Daily activity history.
- Idle-time awareness.
- Application exclusions.
- Locally stored usage history.

### ⚙️ Automatic Memory Optimization
Configure memory optimization to suit your preferences.

- Automatic optimization controls.
- Configurable intervals and thresholds.
- Custom optimization settings.
- Background operation while Deryxen is running.
- Optimization notifications and history.

### 🎨 Personalization & Settings
Configure how Deryxen works.

- Dark, light, and system themes.
- Windows startup configuration.
- System-tray preferences.
- Watcher and optimization settings.
- Application exclusions.
- Update management.

---

## Technology Stack

| Technology | Role |
|---|---|
| Rust | Core application and system logic |
| egui | Desktop user interface |
| eframe | Native desktop application runtime |
| windows-sys | Windows API integration |
| SQLite | Local historical data |
| rusqlite | SQLite database access |
| Serde | Serialization and configuration |
| SHA-256 | File fingerprinting |
| WalkDir | Filesystem traversal |
| Chrono | Date and time handling |
| Inno Setup 6 | Windows installer generation |
| GitHub Actions | Automated builds |

## Project Architecture

Deryxen is organized as a Rust workspace with separate crates for the desktop application and core functionality.

```text
Loml/
├── crates/
│   ├── deryxen/          # Desktop application
│   └── deryxen-core/     # Core system functionality
│
├── assets/               # Application assets
├── docs/                 # Project documentation
├── installer/            # Windows installer configuration
├── scripts/              # Build and utility scripts
│
├── Cargo.toml
├── Cargo.lock
├── LICENSE
└── README.md
```

This separation keeps the application interface independent from much of the underlying system-management logic.

---

## Download & Installation

**Operating System:** Windows 10 / Windows 11  
**Supported architectures:** x64 and ARM64

<div align="center">

### Get Deryxen

Download the latest available installer from GitHub Releases.

<br>

[**⬇ Download Deryxen**](https://github.com/ayusharyaneth/Loml/releases)

</div>

Choose the installer that matches your Windows architecture, if available.

For manual installation or older versions, visit the [Releases page](https://github.com/ayusharyaneth/Loml/releases).

---

## Build from Source

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install)
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/)
- Desktop development with C++ workload
- [Inno Setup 6](https://jrsoftware.org/isdl.php) — optional, for installer generation

### Clone the repository

```bash
git clone https://github.com/ayusharyaneth/Loml.git
cd Loml
```

### Install Windows compilation targets

Run in PowerShell:

```powershell
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
```

### Run the application

```bash
cargo run -p deryxen
```

### Run core tests

```bash
cargo test -p deryxen-core
```

### Build a release

```bash
cargo build --release -p deryxen
```

### Build Windows installers

The repository includes a PowerShell build script:

```powershell
.\scripts\build-windows.ps1
```

The script handles the Windows build process, including tests, architecture-specific builds, and installer generation when Inno Setup is available.

Optional arguments:

```powershell
# Skip tests
.\scripts\build-windows.ps1 -SkipTests

# Skip installer generation
.\scripts\build-windows.ps1 -SkipInstallers
```

Build artifacts are generated in the `dist/` directory.

---

## Privacy & Data

Deryxen is designed for local-first system management.

- Core system-management features operate locally.
- Application settings and historical information are stored on the device.
- No cloud account is required for core functionality.
- Update checks and downloads communicate with GitHub Releases.

### Local data locations

| Data | Location |
|---|---|
| Settings | `%APPDATA%\Deryxen\settings.json` |
| Battery history | `%LOCALAPPDATA%\Deryxen\battery.db` |
| Application logs | Local application data directory |

---

## Updates

Deryxen includes an integrated update mechanism.

- Checks GitHub Releases for newer versions.
- Retrieves architecture-specific release information.
- Downloads the appropriate installer.
- Verifies installer integrity using SHA-256 checksums.
- Uses a separate update helper to apply updates.

You can also download updates manually from [GitHub Releases](https://github.com/ayusharyaneth/Loml/releases).

---

## Contributing

Contributions, bug reports, suggestions, and feature requests are welcome.

1. Fork the repository.
2. Create a feature branch.
3. Make your changes.
4. Run the relevant tests.
5. Open a pull request with a clear description.

Please maintain compatibility with the existing Rust workspace and supported Windows architectures.

For bugs or suggestions, [open an issue](https://github.com/ayusharyaneth/Loml/issues).

---

## License

Deryxen is licensed under the [MIT License](LICENSE).

---

<div align="center">

### ✦ Deryxen

**Built with Rust. Designed for Windows.**

[GitHub](https://github.com/ayusharyaneth/Loml) · [Releases](https://github.com/ayusharyaneth/Loml/releases) · [Issues](https://github.com/ayusharyaneth/Loml/issues)

Made with ❤️ by [@ayusharyaneth](https://github.com/ayusharyaneth)

</div>
