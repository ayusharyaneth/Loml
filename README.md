# Deryxen

<p align="center">
  <strong>A smarter way to understand, optimize, and manage Windows.</strong>
</p>

<p align="center">
  A native Windows system optimization and management application built with Rust.
</p>

<p align="center">
  <img src="assets/icon-256.png" alt="Deryxen Logo" width="112" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2021-orange?logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/Platform-Windows-0078D4?logo=windows" alt="Windows" />
  <img src="https://img.shields.io/badge/Architecture-Modular-blue" alt="Modular Architecture" />
  <img src="https://img.shields.io/badge/License-MIT-green" alt="MIT License" />
  <img src="https://img.shields.io/badge/Version-2.20.0-informational" alt="Version" />
</p>

---

## Overview

**Deryxen** is a native Windows utility designed to bring essential system monitoring, memory optimization, battery insights, storage analysis, and digital wellbeing into one unified desktop experience.

Built entirely with Rust, Deryxen combines native Windows system capabilities with a modular architecture to provide a focused and practical approach to everyday PC management.

Rather than relying on multiple independent utilities, Deryxen brings essential system-management capabilities together in one application.

## Features

### 01. Memory Cleaner

Understand memory consumption and manage system memory through native Windows optimization capabilities.

- Live physical RAM monitoring.
- Memory usage statistics.
- Process memory information.
- Configurable memory-cleaning operations.
- Multiple memory optimization strategies.
- Administrator-aware operation and permission handling.

### 02. Battery Monitor

Understand your laptop's battery condition and power behavior.

- Live battery percentage.
- Charging and discharging status.
- Battery health information.
- Design and full-charge capacity.
- Battery cycle count when available.
- Estimated remaining battery time.
- Historical battery tracking and analytics.

*Battery information depends on the data exposed by the device and Windows.*

### 03. Drive Cleaner

Identify unnecessary files and understand potential opportunities to reclaim storage.

- Drive and directory scanning.
- Categorized cleanup findings.
- File-size and storage information.
- Safety classification for discovered items.
- Protected-path handling.
- Scan progress and cancellation.
- Review-oriented cleanup workflow.

### 04. Disk Lookup

Explore storage usage and understand where your disk space is being consumed.

- Drive information and storage statistics.
- File-type categorization.
- Largest-folder analysis.
- Visual storage treemap.
- Searchable file listings.
- Duplicate-file detection.
- File fingerprinting and byte-level verification.
- Configurable scan depth and exclusions.
- Cleanup suggestions and local history.

### 05. Live Memory Watcher

Keep an eye on RAM usage without constantly opening the main application.

- Native Windows system-tray integration.
- Live memory utilization.
- Compact percentage-based monitoring.
- Quick access to relevant application functionality.
- Configurable tray interaction.
- Lightweight updates through the existing background monitoring system.

### 06. Digital Wellbeing

Gain insight into how you use your Windows PC.

- Foreground application tracking.
- Application usage duration.
- Activity history.
- Idle-time awareness.
- Daily usage insights.
- Exclusion controls for applications.
- Locally stored activity history.

Deryxen distinguishes active application usage from idle periods and avoids counting sleep gaps as active usage.

---

## Technology Stack

Deryxen is developed with a native Rust architecture.

| Technology | Purpose |
|---|---|
| Rust | Core application development |
| egui | Native desktop interface |
| eframe | Desktop application runtime |
| windows-sys | Native Windows API integration |
| rusqlite | Local database and historical data |
| serde | Configuration and data serialization |
| walkdir | Filesystem traversal and scanning |
| SHA-256 | File fingerprinting and verification |
| Inno Setup 6 | Windows installer generation |

### Architecture

The project uses a modular Rust workspace with a separation between system functionality and the desktop interface.

```text
Loml/
│
├── .claude/
│   └── skills/
│
├── .github/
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
│   │       ├── history.rs
│   │       ├── memory.rs
│   │       ├── network.rs
│   │       ├── process.rs
│   │       ├── settings.rs
│   │       ├── startup.rs
│   │       ├── update.rs
│   │       └── wellbeing.rs
│   │
│   └── deryxen/
│       ├── assets/
│       └── src/
│           ├── screens/
│           │   ├── battery.rs
│           │   ├── dashboard.rs
│           │   ├── disk_lookup.rs
│           │   ├── drive_cleaner.rs
│           │   ├── memory.rs
│           │   ├── settings.rs
│           │   └── wellbeing.rs
│           │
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

*The structure above highlights the main project modules; consult the repository for the complete file tree.*

---

## Installation

### System Requirements

- Windows 10 or Windows 11.
- A supported Windows x64 or ARM64 processor.
- Administrator privileges for memory-cleaning operations.
- A compatible Windows environment for native system functionality.

### Download

Visit the repository's releases page to check for available builds:

**[Download Deryxen from GitHub Releases](https://github.com/ayusharyaneth/Loml/releases)**

Choose the installer matching your Windows architecture.

---

## Build from Source

Deryxen is built using Cargo and the Rust toolchain.

### Prerequisites

Install:

- [Rust](https://www.rust-lang.org/tools/install)
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/)
- Desktop development with C++ workload.

For installer generation, install [Inno Setup 6](https://jrsoftware.org/isdl.php).

### Clone the Repository

```bash
git clone https://github.com/ayusharyaneth/Loml.git
cd Loml
```

### Run in Development Mode

```bash
cargo run -p deryxen
```

### Run Tests

```bash
cargo test -p deryxen-core
```

### Build Release

```bash
cargo build --release -p deryxen
```

### Build Windows x64 and ARM64 Installers

From PowerShell on a properly configured Windows development environment:

```powershell
.\scripts\build-windows.ps1
```

The build script prepares both architectures, runs core tests, builds release binaries and generates installers when the required tools are available.

Generated artifacts are placed in the `dist/` directory.

---

## Privacy and Data Handling

Deryxen is designed around local Windows system management.

- System information is collected through local system interfaces.
- Battery and activity history are stored locally.
- Application settings are maintained in local configuration files.
- Filesystem analysis operates on the selected drives and directories.
- No cloud account is required for the core application experience.

Deryxen aims to keep system-management functionality local rather than requiring a remote service.

---

## Project Status

Deryxen is actively developed.

Its modular architecture allows individual system-management capabilities to evolve independently while sharing common application infrastructure.

For current implementation details, bug fixes, and release-specific changes, refer to the repository and release notes.

- **Repository:** [ayusharyaneth/Loml](https://github.com/ayusharyaneth/Loml)
- **Releases:** [GitHub Releases](https://github.com/ayusharyaneth/Loml/releases)
- **Issues:** [Report a Bug or Request a Feature](https://github.com/ayusharyaneth/Loml/issues)
- **License:** MIT

---

## Contributing

Contributions, suggestions, and bug reports are welcome.

If you would like to contribute:

1. Fork the repository.
2. Create a feature branch.
3. Implement your changes.
4. Run the available tests.
5. Submit a pull request with a clear description.

Please keep contributions consistent with the existing Rust workspace architecture and Windows compatibility requirements.

---

## License

Deryxen is distributed under the **MIT License**.

See [LICENSE](LICENSE) for the complete license text.

---

<p align="center">
  <strong>Deryxen</strong>
  <br />
  Built with Rust. Designed for Windows.
  <br /><br />
  <a href="https://github.com/ayusharyaneth/Loml">GitHub Repository</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/ayusharyaneth/Loml/releases">Releases</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/ayusharyaneth/Loml/issues">Support</a>
</p>
