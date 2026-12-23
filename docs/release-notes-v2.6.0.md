# Deryxen v2.6.0

Release date: 23 December 2026

Deryxen is a native Windows 11 desktop utility with a memory cleaner, a battery
monitor, a drive cleaner and local Digital Wellbeing screen-time tracking.

This release adds Digital Wellbeing and removes the floating dock and the
wireless device battery tracker.

## What's new

### Digital Wellbeing

- Dedicated Digital Wellbeing screen with total screen time for the selected
  day, daily average, weekly total and most-used app.
- Interactive Monday–Sunday screen-time graph. Click a day to update its
  application breakdown and totals, and move between weeks to view history.
- Stacked daily usage breakdown with per-app duration, percentage of total
  usage and progress bars, ranked by screen time.
- Top applications list with native Windows icons and a Show all view for
  longer lists.
- Daily and weekly summaries, plus empty states when a day has no data.

### Accurate local tracking

- Records the foreground application from real Windows process information
  while you are active.
- Stops counting during idle time, the lock screen, sleep gaps and missing
  foreground windows.
- Excludes Deryxen itself, Windows system processes and apps you choose.
- Splits usage at local midnight and keeps history in the existing local
  SQLite database across restarts.
- Tracking runs on the background worker and is independent of the UI.

### Privacy and settings

- New Settings > Digital Wellbeing section: tracking on/off, inactivity limit,
  excluded app list and a confirmed clear-history action.
- All screen-time records stay on this PC. Application usage is never uploaded.

### Removed

- Floating dock window, widgets, lifecycle, settings and customization
  controls.
- Wireless device battery tracker, device discovery, indicators, history and
  settings.
- Dock-only network layout and styling fields. Network speed monitoring and
  the Windows system tray are kept.

## Installers

| Asset | Architecture | Notes |
| --- | --- | --- |
| `Deryxen-v2.6.0-x64.exe` | x64 | Installer with wizard, shortcuts and uninstaller |
| `Deryxen-v2.6.0-ARM64.exe` | ARM64 | Native ARM64 installer with the same wizard, shortcuts and uninstaller |

- SHA-256 checksums are published as `SHA256SUMS-x64.txt` and
  `SHA256SUMS-arm64.txt`.
- The installers are not code-signed. Windows SmartScreen may show a warning
  on first run.
- The uninstaller keeps user data in `%APPDATA%\\Deryxen` and
  `%LOCALAPPDATA%\\Deryxen` by default.

## Upgrading

- You can install v2.6.0 over v2.5.0. Unrelated settings and battery history
  are kept. Old dock and wireless entries in `settings.json` are ignored safely.
- Auto-update checks GitHub Releases for this tag and verifies the installer
  with SHA-256 before it runs.

## Notes

- The native Windows x64 and ARM64 binaries and installers are compiled by the
  GitHub Actions workflow.
- Screen-time tracking uses Windows foreground-window and input-idle APIs. It
  was type-checked for Windows, but the tracking behavior could not be run on
  the Linux build sandbox.
