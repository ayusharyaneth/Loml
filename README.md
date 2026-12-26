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

## 🛠️ Technology Stack

Deryxen combines the performance of Rust with modern desktop technologies and native Windows integration.

| Technology | Purpose |
|:---|:---|
| 🦀 **Rust** | Core application and system logic |
| 🎨 **egui / eframe** | Desktop user interface |
| 🪟 **windows-sys** | Native Windows API integration |
| 🗄️ **SQLite / rusqlite** | Local data storage |
| 📦 **Serde** | Serialization and configuration |
| 🔐 **SHA-256** | File fingerprinting and verification |
| 📁 **WalkDir** | Filesystem traversal |
| 🕒 **Chrono** | Date and time handling |
| 📦 **Inno Setup 6** | Windows installer generation |
| ⚙️ **GitHub Actions** | Automated builds |

---

## 🔒 Privacy & Data

Deryxen is designed with a **local-first architecture**, keeping core system functionality and application data on your Windows device.

### Data Handling

| Category | How It's Handled |
|---|---|
| **System Monitoring** | System information is accessed locally through Windows APIs. |
| **Application Settings** | Stored in your local Windows user profile. |
| **Historical Data** | Maintained locally using SQLite. |
| **Account Requirements** | No cloud account is required for core functionality. |
| **Update Services** | Connects to GitHub Releases to check for and download updates. |

### Local Storage

| Data | Location |
|---|---|
| Settings | `%APPDATA%\Deryxen\settings.json` |
| Battery History | `%LOCALAPPDATA%\Deryxen\battery.db` |
| Application Logs | Local application data directory |

### Network Communication

Network connectivity is used for application update checks and downloads through GitHub Releases. Core system-monitoring and management features are designed to operate locally.

**Local-first by design. Focused on transparency and control.**

## 🔄 Updates

### Stay Up to Date.

Deryxen includes an integrated update system to help keep your application current with the latest available releases.

- **Release Checks** — Checks GitHub Releases for newer versions.
- **Architecture Detection** — Retrieves release information for the appropriate Windows architecture.
- **Secure Verification** — Verifies downloaded installers using SHA-256 checksums.
- **Guided Installation** — Uses a dedicated update helper to apply updates.

Prefer manual updates?

[**Explore Latest Releases →**](https://github.com/ayusharyaneth/Loml/releases)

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
