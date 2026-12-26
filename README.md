&#x20;\<div align="center">

# ✦ Deryxen

### A smarter way to understand, optimize, and manage Windows.

A native Windows desktop utility that brings memory optimization, battery insights, storage analysis, system monitoring, and digital wellbeing into one unified experience.

\<p>   \<img src="[https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust&logoColor=white](https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge\&logo=rust\&logoColor=white)" alt="Rust"/>   \<img src="[https://img.shields.io/badge/Platform-Windows-0078D4?style=for-the-badge&logo=windows&logoColor=white](https://img.shields.io/badge/Platform-Windows-0078D4?style=for-the-badge\&logo=windows\&logoColor=white)" alt="Windows"/>   \<img src="[https://img.shields.io/badge/Architecture-Modular-blue?style=for-the-badge](https://img.shields.io/badge/Architecture-Modular-blue?style=for-the-badge)" alt="Modular Architecture"/>   \<img src="[https://img.shields.io/badge/Version-2.20.0-informational?style=for-the-badge](https://img.shields.io/badge/Version-2.20.0-informational?style=for-the-badge)" alt="Version"/>   \<a href="LICENSE">\<img src="[https://img.shields.io/badge/License-MIT-2ea44f?style=for-the-badge](https://img.shields.io/badge/License-MIT-2ea44f?style=for-the-badge)" alt="MIT License"/>\</a> \</p>

[✨ Overview](#-overview) · [🚀 Features](#-features) · [🛠️ Technology](#️-technology-stack) · [📦 Installation](#-installation) · [🏗️ Build](#️-build-from-source) · [🔒 Privacy](#-privacy--data-handling)

\</div>

---

## ✨ Overview

**Deryxen** is a native Windows system management application designed to make everyday PC maintenance, monitoring, and optimization easier.

Instead of switching between multiple utilities to understand your computer, Deryxen brings essential system information and management tools together in one clean desktop application.

Built entirely with **Rust**, Deryxen combines native Windows capabilities with a modular architecture to deliver a practical and responsive desktop experience.

From monitoring physical memory and analyzing storage usage to understanding battery health and tracking application activity, Deryxen gives you a centralized place to manage your PC.

### Why Deryxen?

- **One unified workspace** — access essential system utilities from a single application.
- **Native Windows integration** — interact with system functionality through Windows APIs.
- **Live monitoring** — keep track of memory and CPU usage.
- **Actionable insights** — understand battery health, storage consumption, and application usage.
- **Configurable optimization** — control memory-cleaning operations and automation.
- **Local-first experience** — keep application settings and historical data on your device.

---

## 🚀 Features

Deryxen is organized into focused modules, each designed to solve a specific system-management problem.

### 01. 🧠 Memory Cleaner

Understand physical memory consumption and optimize memory through native Windows capabilities.

- Live physical RAM monitoring.
- Used and available memory statistics.
- Memory usage and system cache information.
- Process memory information.
- Configurable memory-cleaning operations.
- Multiple optimization strategies.
- Administrator-aware operation and permission handling.
- Memory optimization history.

### 02. ⚡ Deryxen Optimizer

A compact optimization interface that provides quick access to memory management.

- Dedicated compact optimizer window.
- Live RAM usage information.
- One-click access to memory optimization.
- Optimization progress and results.
- Quick access through the Live Memory Watcher.
- Independent window visibility management.

### 03. 🔋 Battery Monitor

Understand your laptop's battery condition beyond its current percentage.

- Live battery percentage.
- Charging and discharging status.
- Battery health information.
- Design and full-charge capacity.
- Remaining battery capacity.
- Charging and discharging rate.
- Estimated remaining battery time.
- Battery cycle count when available.
- Historical battery tracking and analytics.

*Battery information depends on the hardware and data exposed by Windows.*

### 04. 🧹 Drive Cleaner

Analyze unnecessary files and identify potential storage-recovery opportunities.

- Drive and directory scanning.
- Categorized cleanup findings.
- File-size and storage information.
- Safety classification for discovered items.
- Protected-path handling.
- Scan progress and cancellation.
- Review-oriented cleanup workflow.

### 05. 💽 Disk Lookup

Explore your storage and understand exactly where your disk space is being consumed.

- Drive information and storage statistics.
- File-type categorization.
- Largest-folder analysis.
- Visual storage treemap.
- Searchable file listings.
- Duplicate-file detection.
- File fingerprinting using SHA-256.
- Byte-level duplicate verification.
- Configurable scan depth and exclusions.
- Hidden-file handling.
- Cleanup suggestions and local history.

### 06. 📊 Live Memory Watcher

Monitor RAM consumption directly from the Windows system tray.

- Live physical memory utilization.
- Compact percentage-based monitoring.
- Configurable tray display behavior.
- Quick access to Deryxen Optimizer.
- Configurable click actions.
- Background monitoring while the main window is hidden.

### 07. 🖥️ Live CPU Usage Watcher

Keep an eye on system CPU utilization without opening the main application.

- Live overall CPU utilization.
- Compact system-tray indicator.
- Percentage-based CPU readings.
- Independent monitoring controls.
- Quick access to the main Deryxen window.

### 08. 🌿 Digital Wellbeing

Understand how you spend your time on your Windows PC.

- Foreground application tracking.
- Application usage duration.
- Daily activity history.
- Screen-time insights.
- Idle-time awareness.
- Application exclusion controls.
- Locally stored usage history.

Deryxen distinguishes active application usage from idle periods and avoids counting sleep gaps as active usage.

### 09. ⚙️ Automatic Memory Optimization

Configure memory optimization according to your preferences.

- Automatic optimization controls.
- Configurable interval-based optimization.
- Threshold-based optimization settings.
- Custom optimization intervals.
- Configurable memory-cleaning areas.
- Background operation while Deryxen remains running.
- Optimization notifications and history.

### 10. 🎨 Application Settings

Customize how Deryxen behaves on your computer.

- Dark, light, and system appearance modes.
- Windows sign-in startup configuration.
- System-tray monitoring preferences.
- Memory watcher behavior.
- Optimization preferences.
- Application exclusions.
- Update management.

---

## 🛠️ Technology Stack

Deryxen is built using Rust and native Windows capabilities.

| Technology         | Purpose                              |
| ------------------ | ------------------------------------ |
| **Rust**           | Core application development         |
| **egui**           | Immediate-mode desktop UI            |
| **eframe**         | Native desktop application runtime   |
| **windows-sys**    | Windows API integration              |
| **SQLite**         | Local historical data storage        |
| **rusqlite**       | SQLite database interface            |
| **Serde**          | Data serialization and configuration |
| **SHA-256**        | File fingerprinting and verification |
| **WalkDir**        | Filesystem traversal                 |
| **Chrono**         | Date and time handling               |
| **Inno Setup 6**   | Windows installer generation         |
| **GitHub Actions** | Automated Windows builds             |

### Architecture

Deryxen follows a modular Rust workspace architecture, separating the desktop application from its platform and system-management logic.

```text
Loml/
│
├── .github/
│
├── .claude/
│   └── skills/
│
├── assets/
│   ├── fonts/
│   └── icons/
│
├── crates/
│   │
│   ├── deryxen-core/
│   │   └── src/
│   │       ├── battery.rs
│   │       ├── battery_win.rs
│   │       ├── cpu.rs
│   │       ├── disk_lookup.rs
│   │       ├── drive_cleaner.rs
│   │       ├── format.rs
│   │       ├── history.rs
│   │       ├── memory.rs
│   │       ├── network.rs
│   │       ├── process.rs
│   │       ├── settings.rs
│   │       ├── startup.rs
│   │       └── wellbeing.rs
│   │
│   └── deryxen/
│       └── src/
│           ├── app.rs
│           ├── main.rs
│           ├── optimizer.rs
│           ├── platform.rs
│           ├── theme.rs
│           ├── updater.rs
│           ├── watcher.rs
│           ├── widgets.rs
│           └── worker.rs
│
├── docs/
│   └── release-notes/
│
├── installer/
│   ├── Deryxen.iss
│   └── README-installer.md
│
├── scripts/
│   ├── build-windows.ps1
│   └── make_icon.py
│
├── Cargo.toml
├── Cargo.lock
├── LICENSE
└── README.md
```

*The structure above highlights the principal modules rather than every file in the repository.*

---

## 📦 Installation

### System Requirements

| Requirement          | Details                                         |
| -------------------- | ----------------------------------------------- |
| Operating System     | Windows 10 / Windows 11                         |
| Architecture         | x64 / ARM64                                     |
| Memory               | Depends on the workloads being monitored        |
| Administrator Access | Required for Windows memory-cleaning operations |
| Internet             | Required for checking and downloading updates   |

### Download Deryxen

Visit the official GitHub Releases page to check for available installers.

\<div align="center">

### 📥 Get Deryxen

[**Download from GitHub Releases →**](https://github.com/ayusharyaneth/Loml/releases)

\</div>

Choose the installer matching your Windows architecture.

| Installer                      | Architecture  |
| ------------------------------ | ------------- |
| `Deryxen-v<version>-x64.exe`   | Windows x64   |
| `Deryxen-v<version>-ARM64.exe` | Windows ARM64 |

*Installer availability depends on published releases.*

---

## 🏗️ Build from Source

Want to compile Deryxen yourself or contribute to development?

Follow the instructions below.

### Prerequisites

Install the following tools:

- [Rust](https://www.rust-lang.org/tools/install)
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/)
- Desktop development with C++ workload.
- [Inno Setup 6](https://jrsoftware.org/isdl.php) (for installer generation).

### 1. Clone the Repository

```bash
git clone https://github.com/ayusharyaneth/Loml.git
cd Loml
```

### 2. Install Rust Targets

Run in PowerShell:

```powershell
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
```

### 3. Run in Development Mode

```bash
cargo run -p deryxen
```

### 4. Run Tests

```bash
cargo test -p deryxen-core
```

### 5. Build Release

```bash
cargo build --release -p deryxen
```

### 6. Build Windows Installers

The project includes an automated PowerShell build script.

Run from the repository root:

```powershell
.\scripts\build-windows.ps1
```

This script:

- Installs the required Rust compilation targets.
- Runs core tests.
- Builds the Windows x64 release.
- Builds the Windows ARM64 release.
- Generates architecture-specific installers when Inno Setup is available.
- Produces SHA-256 checksum information.

Generated binaries and installers are placed in the `dist/` directory.

To skip tests:

```powershell
.\scripts\build-windows.ps1 -SkipTests
```

To skip installer generation:

```powershell
.\scripts\build-windows.ps1 -SkipInstallers
```

---

## 🔒 Privacy & Data Handling

Deryxen is designed around local Windows system management.

Your system information and application history are handled locally rather than requiring a cloud account.

### Data Storage

| Data                 | Storage Location                    |
| -------------------- | ----------------------------------- |
| Application settings | `%APPDATA%\Deryxen\settings.json`   |
| Historical data      | `%LOCALAPPDATA%\Deryxen\battery.db` |
| Application logs     | Local application data directory    |

### Privacy Principles

- **Local-first operation:** Core system-management functionality operates on your device.
- **No telemetry:** Deryxen does not send telemetry data to a remote analytics service.
- **Local history:** Battery, optimization, and application usage history are stored locally.
- **No cloud account:** The core application does not require account registration.
- **User-controlled startup:** Startup behavior can be configured from application settings.
- **Update connectivity:** Update checks and downloads communicate with GitHub Releases.

Deryxen aims to keep your personal system information under your control.

---

## 🔄 Updates

Deryxen includes an integrated update mechanism.

- Checks GitHub Releases for newer stable versions.
- Retrieves architecture-specific release information.
- Downloads the appropriate installer.
- Verifies downloaded installer integrity using SHA-256 checksums.
- Uses a separate update helper to apply updates.
- Restarts the application after a successful update.

For manual updates, visit the [GitHub Releases](https://github.com/ayusharyaneth/Loml/releases) page.

---

## 🚧 Project Status

Deryxen is actively developed.

The project uses a modular architecture that allows individual system-management capabilities to evolve independently while sharing common application infrastructure.

For the latest implementation details, improvements, and release-specific changes, refer to the repository and its release notes.

| Resource    | Link                                                                    |
| ----------- | ----------------------------------------------------------------------- |
| Source Code | [GitHub Repository](https://github.com/ayusharyaneth/Loml)              |
| Downloads   | [GitHub Releases](https://github.com/ayusharyaneth/Loml/releases)       |
| Bug Reports | [GitHub Issues](https://github.com/ayusharyaneth/Loml/issues)           |
| Discussions | [GitHub Discussions](https://github.com/ayusharyaneth/Loml/discussions) |

---

## 🤝 Contributing

Contributions, suggestions, bug reports, and feature requests are welcome.

If you would like to contribute:

1. Fork the repository.
2. Create a new feature branch.
3. Implement your changes.
4. Run the available tests.
5. Submit a pull request with a clear description.

Please keep contributions consistent with the existing Rust workspace architecture and Windows compatibility requirements.

---

## 📄 License

Deryxen is distributed under the **MIT License**.

You are free to use, modify, and distribute this software in accordance with the license terms.

See the [LICENSE](LICENSE) file for the complete license text.

---

\<div align="center">

# ✦ Deryxen

**Built with Rust. Designed for Windows.**

A smarter way to understand, optimize, and manage your PC.

\<br/>

[GitHub Repository](https://github.com/ayusharyaneth/Loml) · [Releases](https://github.com/ayusharyaneth/Loml/releases) · [Report an Issue](https://github.com/ayusharyaneth/Loml/issues)

\<br/>

**Made with ❤️ by [@ayusharyaneth](https://github.com/ayusharyaneth)**

\</div>
