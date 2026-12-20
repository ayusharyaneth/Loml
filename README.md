# Deryxen

**A native Windows 11 desktop utility: a focused dock, a transparent memory cleaner, and a battery monitor with real history.**

Deryxen is a Rust desktop app. It combines three tools that usually live in three different
utilities, with one calm interface and one small local data store:

| Part | What it does |
| --- | --- |
| **Dock** | Pins your apps and shows running apps in a floating dock above the taskbar. Left-click opens or focuses, right-click closes, pins and unpins. |
| **Memory Cleaner** | Releases cached and unused memory through Windows memory-manager APIs. Six selectable areas, process exclusions, auto optimization, global hotkey and tray actions. |
| **Battery Monitor** | Reads live battery state from Windows power APIs and the battery device interface, shows health details, and records a local history you can chart over 24 hours, 7 days or 30 days. |

Everything stays on your PC. Deryxen has no telemetry, no online account and no auto-updater.

> This repository is `ayusharyaneth/Loml`. It contains the Deryxen application; the GitHub
> repository name was kept as-is.

---

## Features

### Overview
- Memory ring gauge with used, available, total, commit charge, system file cache and process count.
- Battery card with real percentage, charging state, rate and health. Unknown values are shown as
  **Unavailable**, never as 0.
- Live status pills for RAM, battery and administrator mode.
- Top processes by working set and the latest optimization runs.

### Dock
- Floating, borderless, transparent dock window anchored at the bottom of the primary screen.
- Pinned apps keep their order. Running apps with visible titled windows appear after a divider.
- Real icons are extracted from each executable with `SHGetFileInfoW` and `DrawIconEx`. If an icon
  cannot be read, a tidy monogram tile is drawn instead.
- Left-click: bring the app to the front, or launch it when it is not running.
- Right-click menu: **Open / Bring to front**, **Close**, **Pin to dock / Unpin from dock**.
- Closing a pinned app opens a popup with the exact text:

  > **App is pinned. Unpin it first to close the app.**

  The buttons are **Cancel**, **Unpin** and **Close**:
  - **Cancel** dismisses the popup.
  - **Unpin** removes the app from the dock and leaves it running.
  - **Close** unpins the app, then asks its windows to close (`WM_CLOSE`).
- Options: show/hide dock, auto-hide, always on top, show running apps, icon size (32-72 px).
- Auto-hide reveals the dock when the pointer reaches the bottom edge of the work area.

### Memory Cleaner
| Area | Windows mechanism | Default |
| --- | --- | --- |
| Combined Page List | `NtSetSystemInformation(SystemCombinePhysicalMemoryInformation = 130)` with `MEMORY_COMBINE_INFORMATION_EX` | On |
| Modified Page List | `NtSetSystemInformation(SystemMemoryListInformation = 80, MemoryFlushModifiedList = 3)` | Off |
| Processes Working Set | `EmptyWorkingSet` on each accessible, non-excluded process | On |
| System File Cache (System Working Set) | `SetSystemFileCacheSize(-1, -1, 0)` | On |
| Standby List | `NtSetSystemInformation(80, MemoryPurgeStandbyList = 4)` — aggressive | Off |
| Standby List (Low Priority) | `NtSetSystemInformation(80, MemoryPurgeLowPriorityStandbyList = 5)` | On |

- Requires administrator rights. The app manifest requests elevation; if a development binary is
  started without elevation, the UI explains how to restart as administrator and does not pretend
  the run succeeded.
- Enables `SeProfileSingleProcessPrivilege`, `SeIncreaseQuotaPrivilege` and (when available)
  `SeDebugPrivilege` before cleaning.
- Measures available physical memory before and after, and per area. Results are honest: if no extra
  memory is freed, the UI says so.
- Process exclusions are matched against the process file name, ignoring case. Deryxen never trims
  its own process.
- Auto optimization: on a schedule (every 5-480 minutes) or when free physical memory falls below a
  threshold (5-50%). Low-memory runs wait at least 10 minutes; scheduled runs wait at least one minute.
- Optional idle priority during a run, in-app result notifications, and tray actions (**Open**,
  **Optimize memory**, **Quit**).
- Every finished run also shows a desktop notification in a separate top-most overlay: headline,
  reason (Manual, Hotkey, Tray or Auto), and the real freed amount (`CleanReport.freed_bytes`).
  It slides in, closes by itself after 6 seconds (paused while hovered), and closes on click or X.
  One notification is shown per finished run, whichever trigger started it.

### Battery Monitor and Activity History
- Live status sources, in order:
  1. `GetSystemPowerStatus` for percentage, AC state, charging flag and time left.
  2. `CallNtPowerInformation(SystemBatteryState)` for present/charging/discharging, capacities and rate.
  3. SetupAPI battery interface + `IOCTL_BATTERY_QUERY_INFORMATION` for design capacity, full-charge
     capacity, cycle count, chemistry, model and manufacturer.
  4. PowerShell `Get-CimInstance Win32_Battery` only to fill fields that are still missing.
- History is stored in a local SQLite database (`%LOCALAPPDATA%\Deryxen\battery.db`).
- **No invented data.** Before the first real sample is stored, the chart and tables show an empty
  state. Time ranges without samples stay empty. A missing percentage is stored as `NULL` and shown
  as **Unavailable**.
- Charts: 24 hours (hourly buckets), 7 days (6-hour buckets), 30 days (daily buckets). Gaps are real
  gaps. Lines are mint on AC and blue on battery.
- Stats: minimum, maximum, average, time on battery, time on AC, charge/discharge sessions and
  sample count. Gaps longer than 15 minutes are not counted as elapsed time.
- Cleanup history lists each optimization with its trigger, areas, free memory before and after,
  freed bytes, duration and result.
- Low battery alerts while discharging below a configurable threshold (default 20%).

### Settings
- Theme: Dark, Light, or Follow Windows (reads `AppsUseLightTheme`).
- Run at Windows sign-in: creates a Task Scheduler logon task named `Deryxen` for the current
  account with the highest run level (`schtasks /SC ONLOGON /RL HIGHEST /IT`). Windows then starts
  Deryxen elevated at sign-in without a UAC prompt. Turn it off to delete the task.
- Global hotkey recorder: click **Edit shortcut** (or the shortcut box), press the new
  combination, then **Apply**. **Cancel** or `Esc` keeps the current shortcut. **Reset to default**
  returns to `Ctrl+Alt+M`. Deryxen checks that the combination has at least one modifier and a
  supported key, registers the new shortcut before it drops the old one, and reports a clear error
  when Windows rejects the shortcut. The active shortcut is stored in `settings.json`.
- Start minimized, close to notification area, keep main window on top.
- Battery history on/off, live refresh interval (2-30 s), sample interval (15-300 s), retention
  (30-1095 days), low battery alerts and threshold.
- Data and about: file locations, version, build target, licence.

---

## Release assets

Both installers are built natively by the GitHub Actions workflow on `windows-latest`:

| Asset | Target | Notes |
| --- | --- | --- |
| `Deryxen-Setup-Windows-x64.exe` | `x86_64-pc-windows-msvc` | x64 installer |
| `Deryxen-Setup-Windows-ARM64.exe` | `aarch64-pc-windows-msvc` | Native ARM64 installer; does not run under x64 emulation |
| `Deryxen-Windows-x64.exe` | `x86_64-pc-windows-msvc` | Standalone executable |
| `Deryxen-Windows-ARM64.exe` | `aarch64-pc-windows-msvc` | Standalone executable |

Create a tag such as `v1.0.0` on `main` to run the workflow and publish a GitHub release with these
assets and SHA-256 checksums. No release is created for ordinary branch pushes or pull requests.

### Installer wizard

The Inno Setup 6 script is [`installer/Deryxen.iss`](installer/Deryxen.iss). It provides:

1. Welcome page
2. License page (MIT)
3. Before-install notes
4. Destination folder
5. Tasks: desktop shortcut, launch after Setup
6. Ready page
7. Installing progress page
8. Finish page with launch option

It writes Add/Remove Programs entries (shared `AppId`, version, publisher, icon, uninstall command),
Start menu shortcut, optional desktop shortcut, and an uninstaller. Run at sign-in is enabled in
the app's Settings screen, which creates the Task Scheduler logon task.

**Uninstall preserves user data by default.** Program files and shortcuts are removed. These stay:

- `%APPDATA%\Deryxen\settings.json`
- `%LOCALAPPDATA%\Deryxen\battery.db` (and the `logs` folder, if present)

Delete those folders yourself for a clean removal. See
[`installer/README-installer.md`](installer/README-installer.md).

> The installers are code-signed only if you add signing steps with your own certificate. Without a
> signature, Windows SmartScreen may warn on first run.

---

## Build from source

### On Windows 11 (native build + installers)

Prerequisites:

- Rust stable with `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc` targets
- Visual Studio Build Tools with **Desktop development with C++** (MSVC linker, Windows SDK)
- Inno Setup 6 (`ISCC.exe`)

```powershell
# from the repository root
.\scripts\build-windows.ps1
```

The script runs the core tests, builds both release executables, builds both installers and prints
SHA-256 hashes. Outputs go to `dist\`.

Manual steps:

```powershell
cargo test -p deryxen-core
cargo build --release --locked -p deryxen --target x86_64-pc-windows-msvc
cargo build --release --locked -p deryxen --target aarch64-pc-windows-msvc
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" /DMyArch=x64   installer\Deryxen.iss
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" /DMyArch=arm64 installer\Deryxen.iss
```

The build embeds `assets/icon.ico`, version resources and `assets/deryxen.manifest` (Per-Monitor V2
DPI awareness, Common Controls 6, Windows 10/11 compatibility, `requireAdministrator`).

### On Linux (logic tests and cross-checks)

The platform-independent logic builds and tests without Windows:

```bash
cargo test -p deryxen-core
cargo check -p deryxen          # host UI check
```

To type-check the Windows code on Linux, install `cargo-xwin`, LLVM (`clang-cl`, `lld-link`,
`llvm-lib`, `llvm-rc`) and run:

```bash
cargo xwin check --target x86_64-pc-windows-msvc -p deryxen-core
cargo xwin check --target x86_64-pc-windows-msvc -p deryxen
cargo xwin check --target aarch64-pc-windows-msvc -p deryxen
```

Cross-building Windows release installers locally from Linux is not supported by the helper
scripts; use the CI workflow or a Windows machine.

---

## Repository layout

```
Cargo.toml                     workspace
crates/
  deryxen-core/                platform logic, no UI
    src/settings.rs            settings model, JSON load/save, paths, hotkey parsing, exclusions
    src/format.rs              byte/percent/duration/time formatting
    src/battery.rs             battery types, chart buckets, statistics (pure)
    src/battery_win.rs         Windows battery APIs and WMI fallback
    src/history.rs             SQLite store: battery_samples + clean_events
    src/memory.rs              memory statistics + cleaner
    src/process.rs             top processes by working set
    src/dock.rs                window enumeration, icons, launch/focus/close, work area, cursor
    src/startup.rs             Task Scheduler logon task (schtasks) for run at sign-in
  deryxen/                     desktop binary
    src/main.rs                entry, single instance, window setup
    src/app.rs                 app state, events, sidebar, top bar, toasts, popup
    src/worker.rs              background monitor, history sampler, auto optimize, cleaner runner
    src/dock_window.rs         floating dock viewport and pin popup
    src/screens/               Overview, Dock, Memory Cleaner, Battery Monitor, History, Settings
    src/theme.rs               design tokens and font setup
    src/widgets.rs             buttons, toggles, segmented control, arc gauge, chart, icons
    src/platform.rs            tray icon, global hotkey, theme detection, elevation, PNG decoding
    assets/                    manifest and generated icons
installer/                     Inno Setup script and notes
scripts/                       Windows build script, icon generator
assets/fonts/                  Barlow and JetBrains Mono (OFL) + licence texts
.github/workflows/ci.yml       core tests, Windows x64 + ARM64 builds, installers, tagged release
```

## Design system

- Direction: calm instrument-panel minimalism, not a generic admin dashboard.
  Every screen has an instrument (arc gauge or chart), clear actions and quiet secondary detail.
- **Dark theme:** ink background `#090F18`, layered surfaces `#101925`/`#152130`, hairline borders,
  signal-mint accent `#55E0C2`, blue for battery, amber for warnings, soft red for danger.
- **Light theme:** cool paper `#F2F6FA`, white cards, deep ink text `#0F1B2D`, teal `#0D8F7A`.
  Both themes share layout and components; text and button colors target at least 4.5:1 contrast.
- **Type:** Barlow (Regular, Medium, SemiBold, Bold) for interface text; JetBrains Mono for numbers.
  Fonts are bundled under the SIL Open Font License; licence texts are in `assets/fonts/`.
- No emoji icons. All icons are painted vector strokes in `widgets.rs`. Focus rings are drawn for
  keyboard use. Hover and toggle motion is short (about 130 ms).
- Custom-painted components: 270-degree arc gauges, segmented controls, toggles, check boxes,
  history chart, status pills, icon buttons and sidebar items.

## Data and privacy

| What | Where |
| --- | --- |
| Settings | `%APPDATA%\Deryxen\settings.json` (atomic rename on save; a broken file is backed up as `settings.json.bak` and defaults load) |
| Battery history and cleanup events | `%LOCALAPPDATA%\Deryxen\battery.db` (SQLite, WAL mode) |
| Logs | `%LOCALAPPDATA%\Deryxen\logs` (optional; the app logs warnings through `env_logger`) |

- Settings are JSON and are sanitized on load (range limits, empty paths removed).
- `battery_samples` stores `percent` as `NULL` when unavailable, so it is distinct from a real 0%.
- `clean_events` stores before/after available memory, freed bytes, duration, trigger, areas and result.
- The worker prunes samples older than the retention setting.
- No network requests are made by Deryxen.

## Known limitations

- The dock is anchored to the **primary monitor's** work area. Multi-monitor placement is not offered.
- Pinned entries match a running app by executable path. `.lnk` shortcuts are shown and launched, but
  matching them to a running process is not resolved.
- The dock header is a Windows-only feature. On other systems the binary still builds for UI checks;
  platform functions return honest stubs such as "only available on Windows".
- Notifications are in-app toasts (top-right overlay). There is no Windows Action Center toast.
- `Close` on a pinned app posts `WM_CLOSE`; apps with unsaved work may show their own save prompt.
- Memory cleaning needs administrator rights and may be refused by Windows for protected processes.
  Those processes are counted as skipped.
- `--minimized` starts the app hidden in the notification area. A single instance is enforced with a
  per-session named mutex.
- Code signing is not configured in this repository.

## Verification status

The project was implemented in a Linux sandbox without a Windows runtime. The table separates what
was actually checked from what still needs a Windows machine.

| Check | Status | Notes |
| --- | --- | --- |
| `cargo test -p deryxen-core --offline` on Linux | PASSED | 31 tests: formatting, settings round-trip and broken-file recovery, hotkey parsing, capture and validation, exclusions, chart buckets, gap-aware stats, SQLite sample/cleanup round-trips, cleaner selection logic and Task Scheduler argument building |
| `cargo check -p deryxen --offline` on Linux | PASSED | Host UI build; platform calls resolve to stubs |
| `cargo xwin check` for `x86_64-pc-windows-msvc` (core + app) | PASSED | Cross type-check only; not a runtime test |
| `cargo xwin check` for `aarch64-pc-windows-msvc` (core + app) | PASSED | Cross type-check only; not a runtime test |
| `cargo xwin build --release --locked` for both Windows targets | PASSED | Produced un-signed cross-built executables; not copied to `dist/` |
| PE headers and embedded resources (cross-built files) | PASSED | x64 PE machine `0x8664`, ARM64 `0xAA64`; both are PE32+ GUI executables and contain the manifest (`requireAdministrator`, `PerMonitorV2`, `Common-Controls`) and version info |
| Native Windows build on `windows-latest` | NOT RUN HERE | Performed by `.github/workflows/ci.yml` |
| Inno Setup installer compilation | NOT RUN HERE | No Inno Setup on the Linux sandbox; script reviewed but not compiled |
| UI visual review and click-through | NOT RUN HERE | egui app was not launched; screen appearance and dock transparency need a Windows check |
| Live memory cleaning, dock interaction, battery reads, tray, hotkey | NOT RUN HERE | Need a real Windows 11 machine (laptop for battery features) |
| Optimization notification: look, animation, hotkey/tray trigger, close and auto-dismiss | NOT RUN HERE | The overlay window was not rendered; needs a Windows 11 check |
| Hotkey recorder: real key capture, conflict error, persistence after restart, background trigger | NOT RUN HERE | Capture and validation are unit-tested; RegisterHotKey behaviour needs a Windows 11 check |
| Settings redesign visual review at several window sizes, dark and light | NOT RUN HERE | Not viewed on Windows; needs a visual check |
| Task Scheduler sign-in task (`schtasks`) | NOT RUN HERE | Commands are unit-tested as arguments only; creating, running at sign-in and deleting the task need a Windows check |
| ARM64 native runtime | NOT RUN HERE | Needs a Windows 11 ARM64 machine or VM |

A compile or cross-build is not proof that the dock, tray icon, transparency, Task Scheduler task,
cleaner or battery APIs behave correctly at runtime; those require manual verification on Windows.

## Licence

MIT. See [LICENSE](LICENSE). Bundled fonts are under the SIL Open Font License 1.1; see
`assets/fonts/OFL-Barlow.txt` and `assets/fonts/OFL-JetBrainsMono.txt`.
