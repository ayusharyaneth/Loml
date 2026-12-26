\<div align="center">

# ✦ Deryxen

### Crafted for Seamless Efficiency.

**A unified toolkit for your Windows PC.**

Monitor system performance, optimize memory, manage storage, track battery health, and build better digital habits — all from one lightweight desktop application.

\<br>

[**Download Deryxen**](https://www.deryxen.ayusharyan.in/) · [Explore Features](#features) · [View Releases](https://github.com/ayusharyaneth/Loml/releases) · [Report an Issue](https://github.com/ayusharyaneth/Loml/issues)

\<br>

\<img src="[https://img.shields.io/badge/Built%20with-Rust-orange?style=flat-square&logo=rust&logoColor=white](https://img.shields.io/badge/Built%20with-Rust-orange?style=flat-square\&logo=rust\&logoColor=white)" alt="Built with Rust"> \<img src="[https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D4?style=flat-square&logo=windows&logoColor=white](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D4?style=flat-square\&logo=windows\&logoColor=white)" alt="Windows"> \<img src="[https://img.shields.io/badge/Architecture-x64%20%7C%20ARM64-blue?style=flat-square](https://img.shields.io/badge/Architecture-x64%20%7C%20ARM64-blue?style=flat-square)" alt="Architecture"> \<img src="[https://img.shields.io/badge/License-MIT-green?style=flat-square](https://img.shields.io/badge/License-MIT-green?style=flat-square)" alt="MIT License">

\</div>

---

## 📖 Overview

**Deryxen** is an all-in-one Windows utility designed to make everyday PC management effortless.

Built with **Rust**, it brings system monitoring, memory optimization, battery insights, storage management, and digital wellbeing into a single, streamlined experience.

**Less clutter. More control. Better efficiency.**

## ✨ Features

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

### 📋 Data Handling

| Category | How It's Handled |
|---|---|
| **System Monitoring** | System information is accessed locally through Windows APIs. |
| **Application Settings** | Stored in your local Windows user profile. |
| **Historical Data** | Maintained locally using SQLite. |
| **Account Requirements** | No cloud account is required for core functionality. |
| **Update Services** | Connects to GitHub Releases to check for and download updates. |

### 💾 Local Storage

| Data | Location |
|---|---|
| Settings | `%APPDATA%\Deryxen\settings.json` |
| Battery History | `%LOCALAPPDATA%\Deryxen\battery.db` |
| Application Logs | Local application data directory |

### 🌐 Network Communication

Network connectivity is used for application update checks and downloads through GitHub Releases. Core system-monitoring and management features are designed to operate locally.

**Local-first by design. Focused on transparency and control.**

---

## 🔄 Updates

### Stay Up to Date

Deryxen includes an integrated update system to help keep your application current with the latest available releases.

- **🔎 Release Checks** — Checks GitHub Releases for newer versions.
- **🖥️ Architecture Detection** — Retrieves release information for the appropriate Windows architecture.
- **🔐 Secure Verification** — Verifies downloaded installers using SHA-256 checksums.
- **📥 Guided Installation** — Uses a dedicated update helper to apply updates.

Prefer manual updates?

[**Explore Latest Releases →**](https://github.com/ayusharyaneth/Loml/releases)

---

## 🤝 Contributing

Contributions are welcome! Whether you're fixing a bug, improving existing functionality, or proposing a new feature, your input helps make Deryxen better.

### 🐛 Reporting Issues

Before opening an issue:

- Check existing issues to avoid duplicates.
- Use a clear, descriptive title.
- Explain the problem or feature request with enough context.
- For bug reports, include steps to reproduce the issue, expected behavior, and actual behavior.
- Include relevant error messages, screenshots, and your Windows version where applicable.

[**Open an Issue →**](https://github.com/ayusharyaneth/Loml/issues)

### 🔧 Submitting Pull Requests

1. Fork the repository.
2. Create a dedicated branch for your changes.
3. Make focused changes that follow the existing code style.
4. Test your changes and check for regressions.
5. Submit a pull request against the main repository.

When opening a pull request:

- Provide a descriptive title and explain what changed.
- Link related issues using GitHub's issue references (for example, `Closes #123`).
- Include screenshots for user-interface changes where relevant.
- Mention any important limitations or follow-up work.

### 📌 Contribution Guidelines

- Keep pull requests focused and easy to review.
- Maintain compatibility with supported Windows architectures.
- Document significant changes where necessary.
- Be respectful and constructive in discussions and code reviews.

**Every contribution, big or small, is appreciated.**

[**View Repository →**](https://github.com/ayusharyaneth/Loml)

---

## 📄 License

Deryxen is open-source software distributed under the [MIT License](LICENSE).

You are free to use, modify, and distribute the software in accordance with the terms of the license.

---

<div align="center">

# ✦ Deryxen

**Crafted for Seamless Efficiency.**

[🌐 Website](https://www.deryxen.ayusharyan.in/) · [💻 GitHub](https://github.com/ayusharyaneth/Loml) · [📦 Releases](https://github.com/ayusharyaneth/Loml/releases) · [🐛 Issues](https://github.com/ayusharyaneth/Loml/issues)

Made with ❤️ by [@ayusharyaneth](https://ayusharyan.in/)

</div>
