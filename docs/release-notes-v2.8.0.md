# Deryxen v2.8.0

Release date: 23 December 2026

Deryxen is a native Windows 11 desktop utility with a memory cleaner, a battery
monitor, a drive cleaner and local Digital Wellbeing screen-time tracking.

This release adds more tray display modes for the live memory watcher, a live
preview in the Memory Watcher settings, and a fix for hidden-window memory
events.

## What's new

### Tray display modes

- Choose one of seven display modes for the notification-area icon:
  - **Deryxen Logo:** the Deryxen icon with live memory in the tooltip.
  - **Live Memory Usage:** shows used memory as text, for example `5.5 GB`.
  - **Percentage:** shows used memory as a percentage, for example `69%`.
  - **Simple Memory Bar:** shows a vertical level bar.
  - **Logo + Memory Usage:** the Deryxen logo with the used memory value.
  - **Logo + Percentage:** the Deryxen logo with the used memory percentage.
  - **Hidden:** keeps monitoring on and turns off the tray indicator. The
    normal Deryxen icon and tooltip return while this mode is active.
- The icon is rebuilt only when the display mode or the shown value changes.
- Existing settings from v2.7.0 are migrated: `gauge` becomes Simple Memory Bar
  and `ring` becomes Percentage.

### Settings

- The Memory Watcher section shows a live preview of the selected tray icon.
- The tray icon style selector lists all seven display modes with descriptions.
- Tray click behavior is shown as read-only: a left click opens Deryxen
  Optimizer.
- All preferences are stored in `settings.json` and restored across restarts.

### Fixes

- A left click on the tray icon now always opens, restores and focuses the
  single Deryxen Optimizer window, also while the main window is hidden or
  minimized. The Optimizer keeps its always-on-top setting when restored.
- The memory watcher no longer sends memory update events to the main window
  while that window is hidden. Status and tray icon updates continue, and the
  event channel does not fill up in the background.

## Installers

| Asset | Architecture | Notes |
| --- | --- | --- |
| `Deryxen-v2.8.0-x64.exe` | x64 | Installer with wizard, shortcuts and uninstaller |
| `Deryxen-v2.8.0-ARM64.exe` | ARM64 | Native ARM64 installer with the same wizard, shortcuts and uninstaller |

- SHA-256 checksums are published as `SHA256SUMS-x64.txt` and
  `SHA256SUMS-arm64.txt`.
- The installers are not code-signed. Windows SmartScreen may show a warning
  on first run.
- The uninstaller keeps user data in `%APPDATA%\Deryxen` and
  `%LOCALAPPDATA%\Deryxen` by default.

## Upgrading

- You can install v2.8.0 over v2.7.0. Existing settings, battery history,
  Digital Wellbeing history and other preferences are kept.
- The old `tray_style` setting is mapped to the new display mode. The old tray
  click setting is ignored because a left click now always opens the Optimizer.
- Auto-update checks GitHub Releases for this tag and verifies the installer
  with SHA-256 before it runs.

## Notes

- The native Windows x64 and ARM64 binaries and installers are compiled by the
  GitHub Actions workflow.
- The tray display modes, tray click behavior and Windows memory optimization
  were type-checked for Windows and reviewed in the build sandbox, but they were
  not run interactively on Windows hardware there.
