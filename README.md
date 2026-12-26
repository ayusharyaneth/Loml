<div align="center">

# ✦ Deryxen

### Crafted for Seamless Efficiency.

A native Windows utility built with Rust for system monitoring,<br>
PC maintenance, and screen-time tracking.

<br>

<img src="https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
<img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows">
<img src="https://img.shields.io/badge/Architecture-x64%20%7C%20ARM64-blue?style=for-the-badge" alt="Architecture">
<img src="https://img.shields.io/badge/License-MIT-green?style=for-the-badge" alt="MIT License">

<br><br>

<a href="https://www.deryxen.ayusharyan.in/">
  <img src="https://img.shields.io/badge/⬇_DOWNLOAD-Deryxen-2563EB?style=for-the-badge" alt="Download Deryxen">
</a>
&nbsp;
<a href="#features">
  <img src="https://img.shields.io/badge/EXPLORE-Features-30363D?style=for-the-badge" alt="Explore Features">
</a>
&nbsp;
<a href="https://github.com/ayusharyaneth/Loml/issues">
  <img src="https://img.shields.io/badge/SUPPORT-Report_a_Bug-30363D?style=for-the-badge" alt="Report a Bug">
</a>

</div>

---

## Overview

**Deryxen** is an all-in-one Windows utility designed to make everyday PC management effortless.

Built with **Rust**, it brings system monitoring, memory optimization, battery insights, storage management, and digital wellbeing into a single, streamlined experience.

**Less clutter. More control. Better efficiency.**

## Features

| Feature | Description |
|---|---|
| 🧠 **Memory Cleaner** | Monitor RAM usage and perform native Windows memory optimization. |
| ⚡ **Deryxen Optimizer** | Optimize memory through a compact, dedicated interface. |
| 🔋 **Battery Monitor** | View battery health, capacity, charging rates, estimates, and history. |
| 🧹 **Drive Cleaner** | Scan drives and review potential storage cleanup. |
| 💽 **Disk Lookup** | Analyze storage, visualize disk usage, explore large folders, and detect duplicates. |
| 📊 **Memory Watcher** | Monitor live RAM utilization from the system tray. |
| 🖥️ **CPU Watcher** | Keep track of CPU usage through a compact tray indicator. |
| 🌿 **Digital Wellbeing** | Track application activity, usage duration, and daily history. |
| ⚙️ **Auto Optimization** | Configure automatic memory optimization using intervals and thresholds. |
| 🎨 **Settings** | Customize themes, startup behavior, watchers, and optimization preferences. |

*Hardware readings depend on the information exposed by Windows and the device.*

---

## Technology Stack

| Technology | Purpose |
|---|---|
| **Rust** | Core application and system logic |
| **egui / eframe** | Desktop user interface |
| **windows-sys** | Windows API integration |
| **SQLite / rusqlite** | Local data storage |
| **Serde** | Serialization and configuration |
| **SHA-256** | File fingerprinting and verification |
| **WalkDir** | Filesystem traversal |
| **Chrono** | Date and time handling |
| **Inno Setup 6** | Windows installer generation |
| **GitHub Actions** | Automated builds |

---

## Download & Installation

**Requirements:** Windows 10 / Windows 11

**Supported architectures:** x64 and ARM64

<div align="center">

### Get Deryxen

Discover Deryxen and get the latest available download from the official website.

<br>

[**⬇ Download Deryxen**](https://www.deryxen.ayusharyan.in/)

</div>

Choose the installer matching your Windows architecture, if available.

---

## Privacy & Data

Deryxen is designed with a local-first approach to system management.

- Core system-management features operate locally.
- Application settings and historical information are stored on your device.
- No cloud account is required for core functionality.
- Update checks and downloads communicate with GitHub Releases.

### Local Data Locations

| Data | Location |
|---|---|
| Application settings | `%APPDATA%\Deryxen\settings.json` |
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

[**Report a Bug or Request a Feature →**](https://github.com/ayusharyaneth/Loml/issues)

---

## License

Deryxen is distributed under the [MIT License](LICENSE).

---

<div align="center">

# ✦ Deryxen

**Crafted for Seamless Efficiency.**

[Website](https://www.deryxen.ayusharyan.in/) · [GitHub](https://github.com/ayusharyaneth/Loml) · [Releases](https://github.com/ayusharyaneth/Loml/releases) · [Issues](https://github.com/ayusharyaneth/Loml/issues)

Made with ❤️ by [@ayusharyaneth](https://github.com/ayusharyaneth)

</div>
