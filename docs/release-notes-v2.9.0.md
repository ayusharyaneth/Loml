# Deryxen v2.9.0

Release date: 24 December 2026

Deryxen is a native Windows 11 desktop utility with a memory cleaner, a battery
monitor, a drive cleaner and local Digital Wellbeing screen-time tracking.

This release adds Disk Lookup and Cleanup, simplifies the live memory tray
display modes, adds configurable tray click actions, and improves Optimizer
window handling.

## What's new

### Disk Lookup and Cleanup

- Scan a drive or folder and view file-type usage, largest folders, a treemap,
  and a searchable file list.
- Review cleanup suggestions for rebuildable caches, temporary files, old
  installers, old archives, and old logs. Safe items are selected by default;
  ambiguous items are left unselected.
- Find duplicate files by size, fingerprint, and byte-for-byte verification.
  Choose which copies to delete; selected items move to the Recycle Bin.
- Exclude protected and system locations from scans.
- Hidden files and folders can be included or skipped. Maximum scan depth can be
  limited.
- Cleanup history is stored locally and shown in the app.

### Tray display modes

- Choose one of five display modes for the notification-area icon:
  - **Deryxen Logo:** the Deryxen icon with live memory in the tooltip.
  - **Live Memory Usage:** shows used memory as text, for example `5.5 GB`.
  - **Percentage:** shows used memory as a percentage, for example `69%`.
  - **Simple Memory Bar:** shows a vertical level bar.
  - **Hidden:** keeps monitoring on and turns off the tray indicator.
- Existing settings from v2.8.0 are migrated to the five-mode list.

### Tray click actions

- Configure single left click, double left click, and right click separately in
  Settings.
- Available actions include opening Optimizer, opening the main window, opening
  Settings, and doing nothing.
- Preferences are saved and restored across restarts.

### Optimizer

- Opening the Optimizer restores and focuses the existing window, including when
  the main window is hidden.
- Closing the Optimizer hides it instead of exiting the app.

### Fixes

- The memory watcher no longer queues memory update events for the main window
  while that window is hidden. Status and tray icon updates continue.

## Installers

| Asset | Architecture | Notes |
| --- | --- | --- |
| `Deryxen-v2.9.0-x64.exe` | x64 | Installer with wizard, shortcuts and uninstaller |
| `Deryxen-v2.9.0-ARM64.exe` | ARM64 | Native ARM64 installer with the same wizard, shortcuts and uninstaller |

- SHA-256 checksums are published as `SHA256SUMS-x64.txt` and
  `SHA256SUMS-arm64.txt`.
- The installers are not code-signed. Windows SmartScreen may show a warning
  on first run.
- The uninstaller keeps user data in `%APPDATA%\Deryxen` and
  `%LOCALAPPDATA%\Deryxen` by default.

## Upgrading

- You can install v2.9.0 over v2.8.0. Existing settings, battery history,
  Digital Wellbeing history and other preferences are kept.
- Auto-update checks GitHub Releases for this tag and verifies the installer
  with SHA-256 before it runs.

## Notes

- The native Windows x64 and ARM64 binaries and installers are compiled by the
  GitHub Actions workflow.
- Disk Lookup, tray behavior, and Windows memory optimization were type-checked
  and reviewed in the build sandbox, but they were not run interactively on
  Windows hardware there.
