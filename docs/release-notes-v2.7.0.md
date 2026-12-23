# Deryxen v2.7.0

Release date: 23 December 2026

Deryxen is a native Windows 11 desktop utility with a memory cleaner, a battery
monitor, a drive cleaner and local Digital Wellbeing screen-time tracking.

This release adds a live memory watcher in the Windows notification area and the
compact Deryxen Optimizer window.

## What's new

### Live Memory Watcher

- Live RAM usage indicator in the Windows notification area, based on real
  physical-memory statistics from Windows (`GlobalMemoryStatusEx`).
- Tooltip shows total, used and available physical memory with percentages.
- Used memory is total minus available physical memory. Cached pages are not
  counted as used.
- Configurable refresh interval from 1 to 30 seconds.
- Tray icon style options: Gauge (vertical level bar) and Ring (circular
  utilization arc). Used memory is orange or red; available memory is green.
- The icon image is rebuilt only when the whole percentage or style changes.
  The tooltip changes only when its text changes.
- Monitoring runs on its own background thread and keeps working while the main
  window is minimized, hidden or closed to the tray.

### Deryxen Optimizer

- Click the tray icon to open the compact Deryxen Optimizer window.
- Dark charcoal layout with the Deryxen icon and title, minimize and close
  controls, physical-memory heading with total RAM, and a rounded memory panel.
- Horizontal utilization bar with separate used and available segments, plus
  used and available memory values in GB or MB with percentages.
- Values refresh continuously and read the same physical-memory source as the
  tray watcher.
- Blue Optimize button runs Deryxen's existing Memory Cleaner engine. It does
  not use a simulated routine and never terminates applications.
- Shows a processing state while optimization runs, blocks repeated clicks,
  refreshes the values after completion, and reports real before and after
  numbers or an honest failure or no-reclaim message.
- Clicking the tray icon again brings the existing Optimizer window to the
  front. A second Optimizer window is never created.
- Closing the compact window hides it to the tray and keeps Deryxen running.
- Reopen it from the tray icon, the tray menu, the Overview or Memory Cleaner
  screen, or Settings > Memory Watcher.

### Settings

- New Settings > Memory Watcher section:
  - Enable or disable the memory watcher.
  - Start monitoring automatically with Deryxen.
  - Configure the refresh interval.
  - Choose the tray indicator style.
  - Choose what a left click on the tray icon opens: Optimizer or main window.
  - Keep Deryxen Optimizer on top of other windows.
  - Open Deryxen Optimizer.
  - Restore default settings.
- All preferences are stored in `settings.json` and restored across restarts.

## Installers

| Asset | Architecture | Notes |
| --- | --- | --- |
| `Deryxen-v2.7.0-x64.exe` | x64 | Installer with wizard, shortcuts and uninstaller |
| `Deryxen-v2.7.0-ARM64.exe` | ARM64 | Native ARM64 installer with the same wizard, shortcuts and uninstaller |

- SHA-256 checksums are published as `SHA256SUMS-x64.txt` and
  `SHA256SUMS-arm64.txt`.
- The installers are not code-signed. Windows SmartScreen may show a warning
  on first run.
- The uninstaller keeps user data in `%APPDATA%\\Deryxen` and
  `%LOCALAPPDATA%\\Deryxen` by default.

## Upgrading

- You can install v2.7.0 over v2.6.0. Existing settings, battery history,
  Digital Wellbeing history and other preferences are kept.
- New Memory Watcher settings use safe defaults when they are missing from an
  older settings file.
- Auto-update checks GitHub Releases for this tag and verifies the installer
  with SHA-256 before it runs.

## Notes

- The native Windows x64 and ARM64 binaries and installers are compiled by the
  GitHub Actions workflow.
- The Memory Watcher tray integration, tray click behavior and Windows memory
  optimization were type-checked for Windows and reviewed in the build
  sandbox, but they were not run interactively on Windows hardware there.
