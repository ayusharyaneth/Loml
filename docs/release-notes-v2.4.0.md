# Deryxen v2.4.0

Release date: 21 December 2026

Deryxen is a native Windows 11 desktop utility with a floating dock, a memory
cleaner, a battery monitor, a drive cleaner and wireless device battery
monitoring.

This release improves the dock, wireless device monitoring, system tray access
and customization.

## What's new

### Wireless device battery monitoring

- Multiple supported wireless devices are detected and shown at the same time.
- Each device keeps its own battery level, charging state, icon, name and
  connection type where available.
- Devices that do not expose battery data are shown as unsupported instead of
  receiving a made-up value.
- Connect, disconnect, reconnect and battery changes are handled without
  restarting Deryxen.

### Dock date, time and status

- Date and time can be shown or hidden independently.
- Date and time formats can be changed, including 12-hour and 24-hour time.
- A real-time network speed monitor shows download and upload throughput
  separately.
- A laptop battery indicator shows percentage and charging or discharging
  state.

### System tray and customization

- A system tray button opens the real Windows notification area.
- The tray menu can restore Deryxen, run memory optimization, show status,
  open settings, check for updates, show about information and exit.
- Dock components can be enabled, disabled, reordered and previewed.
- Settings are saved and restored across restarts.

## Installers

| Asset | Architecture | Notes |
| --- | --- | --- |
| `Deryxen-v2.4.0-x64.exe` | x64 | Installer with wizard, shortcuts and uninstaller |
| `Deryxen-v2.4.0-ARM64.exe` | ARM64 | Native ARM64 installer with the same wizard, shortcuts and uninstaller |

- SHA-256 checksums are published as `SHA256SUMS-x64.txt` and
  `SHA256SUMS-ARM64.txt`.
- The installers are not code-signed. Windows SmartScreen may show a warning
  on first run.
- The uninstaller keeps user data in `%APPDATA%\\Deryxen` and
  `%LOCALAPPDATA%\\Deryxen` by default.

## Upgrading

- You can install v2.4.0 over v2.3.0. Settings and history are kept.
- Auto-update checks GitHub Releases for this tag and verifies the installer
  with SHA-256 before it runs.

## Limitations

- Wireless device reads use hardware interfaces. The code was compiled for
  Windows x64 and ARM64, but no physical wireless device was tested for this
  release. Some devices or vendors may show no battery level or stay
  unsupported.
- The Windows builds and installers are compiled by the GitHub Actions
  workflow. They could not be built or run on the Linux build sandbox.
