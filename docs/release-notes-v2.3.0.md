# Deryxen v2.3.0

Release date: 21 December 2026

Deryxen is a native Windows 11 desktop utility with a floating dock, a memory
cleaner, a battery monitor, a drive cleaner and wireless device battery
monitoring.

This release adds wireless device battery monitoring, a live memory ring and a
clock in the dock.

## What's new

### Wireless device battery monitoring

- New **Wireless Devices** screen and sidebar entry. It lists detected wireless
  devices, their battery level, charging state, brand and last update time.
- Dock battery indicators for wireless mice, keyboards, headsets, headphones,
  earbuds and gamepads. The indicators sit left of the memory ring. A hover
  card shows the level, charging state and estimated remaining time. Click an
  indicator to open Wireless Devices.
- Layered readers try Windows battery, HID battery, Bluetooth, USB receivers,
  vendor protocols and a safe generic HID path. A device with no battery channel
  is shown as unsupported, never with a made-up value.
- Vendor protocol support includes Logitech HID++ 2.0 and 1.0, Razer and
  DriverCore devices.
- Low-battery notifications and a charging indicator.
- Battery history with samples, a sparkline, charging sessions, retention, and
  clear actions for one device or all history.
- The dashboard lets you rename a device, hide it, show or hide it in the dock,
  hide unsupported devices, view history and refresh.
- New **Wireless devices** category in Settings with General, Display,
  Notifications and History pages. These settings are stored separately from
  the cleaner settings.
- Wireless monitoring and history cannot be read or shown on non-Windows
  systems. The screen then shows a Windows only note.

### Dock memory ring and clock

- The right side of the dock shows a live memory ring and the local date and
  time.
- New **Show memory ring** and **Show clock** toggles in Dock settings. The Dock
  preview matches the real dock.
- The clock uses the 12-hour or 24-hour format from the Windows regional
  settings.
- The dock and the Dock preview share the same layout code, so indicators fit
  or collapse into an overflow chip on narrow bars.

### Under the hood

- New platform-neutral wireless module with unit-tested protocol parsers,
  device state tracking, low-battery alert tracking and runtime estimates.
- New Windows backend for device enumeration, HID communication, Bluetooth
  battery properties and the vendor protocols.
- New history tables for wireless samples and charging sessions.
- Unit tests for wireless parsers and tracking, history, settings persistence
  and sanitising, and dock indicator layout.

## Installers

| Asset | Architecture | Notes |
| --- | --- | --- |
| `Deryxen-v2.3.0-x64.exe` | x64 | Installer with wizard, shortcuts and uninstaller |
| `Deryxen-v2.3.0-ARM64.exe` | ARM64 | Native ARM64 installer with the same wizard, shortcuts and uninstaller |

- SHA-256 checksums are published as `SHA256SUMS-x64.txt` and
  `SHA256SUMS-ARM64.txt`.
- The installers are not code-signed. Windows SmartScreen may show a warning
  on first run.
- The uninstaller keeps user data in `%APPDATA%\Deryxen` and
  `%LOCALAPPDATA%\Deryxen` by default.

## Upgrading

- You can install v2.3.0 over v2.2.0. Settings and history are kept.
- Auto-update checks GitHub Releases for this tag and verifies the installer
  with SHA-256 before it runs.

## Limitations

- Wireless device reads use hardware interfaces. The code was compiled for
  Windows x64 and ARM64, but no physical wireless device was tested for this
  release. Some devices or vendors may show no battery level or stay
  unsupported.
- The Windows builds and installers are compiled by the GitHub Actions
  workflow. They could not be built or run on the Linux build sandbox.
