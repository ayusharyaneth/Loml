# Deryxen v2.2.0

Release date: 21 December 2026

Deryxen is a native Windows 11 desktop utility with a floating dock, a memory
cleaner, a battery monitor, a drive cleaner and a wireless device battery view.

This release is a full UI/UX redesign. Feature behaviour, stored settings and
history data stay the same.

## What's new

### New design language: Windows 11 Fluent

- The whole app now uses one design system. Surfaces are neutral layers with a
  thin border and no drop shadows. Windows 11 style corner radii are used:
  6 px for controls, 8 px for cards and 10 px for dialogs.
- One system-blue accent replaces the old mint accent. Success, warning,
  error and information colours are defined per theme.
- Light and dark themes come from the same tokens, so every screen, card and
  control works in both themes.
- All-caps headings, monospace labels and dot-joined text are gone. Barlow
  carries the interface text. JetBrains Mono is used only for aligned numbers.
- Page and section changes use a short fade. Transitions respect the Windows
  reduced-motion setting.

### Dock

- The dock bar is flat, with a quieter shadow and no glass highlight line.
- App tiles stay quiet until hover, like the Windows 11 taskbar.
- A running app shows a short pill under its icon. A pinned app that is not
  open shows a small quiet dot.
- Pinned-app tooltips and the pinned-app popup use the new spacing and type.
- The Dock settings page has a matching live preview.

### Settings

- Settings keeps its category sidebar with a new selected-item indicator.
- Rows are denser and easier to scan. Section cards match the new surfaces.
- The shortcut recorder uses small keycaps with a press edge.
- Appearance adds a theme colour preview. It shows the colors the current theme
  uses for the window, card, text and accent.
- About, Check for Updates, update progress, error states and auto-update
  controls use the same typography as the rest of the app.

### Feature screens

- **Overview**: sentence-case gauge label and card headings, normal rank
  numbers for top processes, cleaner activity rows.
- **Memory Cleaner**: flatter memory-area rows, clearer last-run and history
  wording, bottom-aligned history table.
- **Battery Monitor**: sentence-case gauge, stat labels and history table
  headings. Missing values still show as Unavailable, never as 0%.
- **Drive Cleaner**: scan categories use flat inset groups with size values
  aligned on the right. Space map and cleanup result use the new surfaces.
- **Notifications, dialogs and toasts**: new radii, shadows and copy.

### Icons

- The custom icon set now uses one stroke weight and size across navigation,
  buttons and status rows.

## Installers

| Asset | Architecture | Notes |
| --- | --- | --- |
| `Deryxen-v2.2.0-x64.exe` | x64 | Installer with wizard, shortcuts and uninstaller |
| `Deryxen-v2.2.0-ARM64.exe` | ARM64 | Native ARM64 installer with the same wizard, shortcuts and uninstaller |

- SHA-256 checksums are published as `SHA256SUMS-x64.txt` and
  `SHA256SUMS-ARM64.txt`.
- The installers are not code-signed. Windows SmartScreen may show a warning
  on first run.
- The uninstaller keeps user data in `%APPDATA%\Deryxen` and
  `%LOCALAPPDATA%\Deryxen` by default.

## Upgrading

- You can install v2.2.0 over v2.1.0. Settings and history are kept.
- Auto-update checks GitHub Releases for this tag and verifies the installer
  with SHA-256 before it runs.

## Verification

- `cargo fmt --check`, `cargo check`, `cargo clippy -p deryxen -p deryxen-core -D warnings` and `cargo test -p deryxen-core` pass on Linux.
- The Windows x64 and ARM64 builds, the Inno Setup installers and the on-screen
  appearance are compiled and checked by the GitHub Actions workflow. They could
  not be run on the Linux build sandbox.
