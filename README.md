 <div align="center">

# ✦ Deryxen

**A smarter way to understand, optimize, and manage Windows.**

A native Windows utility for system optimization, hardware monitoring, storage analysis, and digital wellbeing.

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

**Deryxen** is a native Windows desktop application that brings essential PC maintenance and monitoring tools into one place.

Built with **Rust**, it helps you manage memory, monitor hardware, analyze storage, clean unnecessary files, and understand your application usage — all through a unified desktop interface.

## Features

| Feature | What it does |
|---|---|
| 🧠 **Memory Cleaner** | Monitor RAM, inspect memory usage, and run native Windows memory optimization. |
| ⚡ **Deryxen Optimizer** | Quickly optimize memory through a compact, dedicated interface. |
| 🔋 **Battery Monitor** | View battery health, capacity, charging rates, estimates, and history. |
| 🧹 **Drive Cleaner** | Scan drives and review potential storage cleanup. |
| 💽 **Disk Lookup** | Analyze storage, explore large folders, visualize disk usage, and detect duplicates. |
| 📊 **Memory Watcher** | Monitor live RAM utilization from the system tray. |
| 🖥️ **CPU Watcher** | Keep track of CPU usage through a compact tray indicator. |
| 🌿 **Digital Wellbeing** | Track application activity, usage duration, and daily history. |
| ⚙️ **Auto Optimization** | Configure automatic memory optimization using intervals and thresholds. |
| 🎨 **Settings** | Customize themes, startup behavior, watchers, and optimization preferences. |

*Some hardware readings depend on information exposed by Windows and the device.*

---

## Technology Stack

| Technology | Role |
|---|---|
| Rust | Core application and system logic |
| egui / eframe | Desktop user interface and runtime |
| windows-sys | Windows API integration |
| SQLite / rusqlite | Local historical data |
| Serde | Serialization and configuration |
| SHA-256 | File fingerprinting |
| WalkDir | Filesystem traversal |
| Chrono | Date and time handling |
| Inno Setup 6 | Windows installer generation |
| GitHub Actions | Automated builds |

## Project Architecture

Deryxen is organized as a Rust workspace, separating the desktop application from its core system functionality.

```text
Loml/
├── crates/
│   ├── deryxen/          # Desktop application
│   └── deryxen-core/     # Core system functionality
├── assets/               # Application assets
├── docs/                 # Project documentation
├── installer/            # Windows installer configuration
├── scripts/              # Build and utility scripts
├── Cargo.toml
├── Cargo.lock
├── LICENSE
└── README.md
```

---

## Download & Installation

**Requirements:** Windows 10 / Windows 11 · x64 or ARM64

<div align="center">

### Get Deryxen

Download the latest available installer from GitHub Releases.

<br>

[**⬇ Download Deryxen**](https://github.com/ayusharyaneth/Loml/releases)

</div>

Choose the installer matching your Windows architecture, if available.

---

## Build from Source

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install)
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) with Desktop development with C++
- [Inno Setup 6](https://jrsoftware.org/isdl.php) — optional, for installer generation

### Clone the repository

```bash
git clone https://github.com/ayusharyaneth/Loml.git
cd Loml
```

### Install Windows compilation targets

```powershell
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
```

### Run the application

```bash
cargo run -p deryxen
```

### Run tests

```bash
cargo test -p deryxen-core
```

### Build a release

```bash
cargo build --release -p deryxen
```

### Build Windows installers

```powershell
.\scripts\build-windows.ps1
```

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
- Application settings and historical information are stored on your device.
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

For manual updates, visit [GitHub Releases](https://github.com/ayusharyaneth/Loml/releases).

---

## Contributing

Contributions, bug reports, suggestions, and feature requests are welcome.

1. Fork the repository.
2. Create a feature branch.
3. Make your changes.
4. Run the relevant tests.
5. Open a pull request with a clear description.

Please maintain compatibility with the existing Rust workspace and supported Windows architectures.

[Open an issue](https://github.com/ayusharyaneth/Loml/issues) to report bugs or suggest improvements.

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
