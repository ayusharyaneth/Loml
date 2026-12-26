# Deryxen v2.5.0

Release date: 21 December 2026

Deryxen is a native Windows 11 desktop utility with a floating dock, a memory
cleaner, a battery monitor, a drive cleaner and wireless device battery
monitoring.

This release improves Bluetooth device detection, dock lifecycle behavior,
in-dock tray access and appearance customization.

## What's new

### Bluetooth and wireless devices

- Improved detection of earbuds, headphones, headsets, mice, keyboards and
  controllers, including Bluetooth LE devices.
- Devices without an exposed battery level are still listed and shown as
  unavailable instead of being dropped or given a made-up value.
- Connected state is only reported when Windows exposes it, avoiding false
  connected status for paired or disconnected devices.

### Dock lifecycle and tray access

- The dock keeps running, updating and rendering while the main window is
  hidden to the tray.
- An in-dock Deryxen tray menu button opens actions for Open, Optimize
  Memory, Settings, Check for Updates and Exit.

### Appearance customization

- Battery indicator style can be changed: Standard, Compact, Percent only,
  Icon only, and Icon + percent.
- Component spacing can be adjusted.
- Restore defaults resets battery and spacing settings.

## Installers

| Asset | Architecture | Notes |
| --- | --- | --- |
| `Deryxen-v2.5.0-x64.exe` | x64 | Installer with wizard, shortcuts and uninstaller |
| `Deryxen-v2.5.0-ARM64.exe` | ARM64 | Native ARM64 installer with the same wizard, shortcuts and uninstaller |

- SHA-256 checksums are published as `SHA256SUMS-x64.txt` and
  `SHA256SUMS-ARM64.txt`.
- The installers are not code-signed. Windows SmartScreen may show a warning
  on first run.
- The uninstaller keeps user data in `%APPDATA%\\Deryxen` and
  `%LOCALAPPDATA%\\Deryxen` by default.

## Upgrading

- You can install v2.5.0 over v2.4.0. Settings and history are kept.
- Auto-update checks GitHub Releases for this tag and verifies the installer
  with SHA-256 before it runs.
