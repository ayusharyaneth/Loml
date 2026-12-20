# Deryxen installer notes

The installer is an Inno Setup 6 script: [`Deryxen.iss`](Deryxen.iss). It builds one
installer per architecture from the same script.

## Outputs

| Architecture | Build command | Output |
| --- | --- | --- |
| x64 | `ISCC.exe /DMyArch=x64 Deryxen.iss` | `dist\Deryxen-Setup-Windows-x64.exe` |
| ARM64 | `ISCC.exe /DMyArch=arm64 Deryxen.iss` | `dist\Deryxen-Setup-Windows-ARM64.exe` |

The script expects `target\x86_64-pc-windows-msvc\release\Deryxen.exe` and
`target\aarch64-pc-windows-msvc\release\Deryxen.exe`. Build them with:

```powershell
.\scripts\build-windows.ps1
```

## Wizard pages

1. Welcome
2. License (MIT)
3. Information (before-install notes)
4. Destination folder
5. Select tasks (desktop shortcut, launch after Setup)
6. Ready to install
7. Installing (progress)
8. Finish (launch option)

Start menu group selection is skipped because the app uses a single Start menu
shortcut. The script sets `DisableProgramGroupPage=yes`.

## Add/Remove Programs

- `AppId` is shared by both architectures, so Add/Remove Programs shows the installed
  copy (x64 or ARM64) with version, publisher, icon and uninstall command.
- `PrivilegesRequired=lowest` installs into the per-user Programs folder by default.
  The user can switch to an all-users install in the wizard; Setup then asks for
  elevation.
- `ArchitecturesAllowed` rejects the wrong architecture instead of installing under
  emulation. x64 builds allow `x64compatible`; ARM64 builds allow `arm64` only.

## Uninstall

- Removes `Deryxen.exe`, docs and licenses from `{app}`.
- Removes Start menu shortcut and desktop shortcut.
- Does not touch the optional `Deryxen` Task Scheduler logon task. Turn off
  **Run at Windows sign-in** in Settings before uninstalling, or delete the task in
  Task Scheduler. The task points to the removed executable and does nothing when
  the app is gone.
- **Keeps user data by default:** `%APPDATA%\Deryxen\settings.json` and
  `%LOCALAPPDATA%\Deryxen\battery.db` (plus the logs folder) are not deleted.
  This is documented in the pre-install notes and in the README.

## Run at sign-in

Setup does not add a startup entry. The app's Settings screen creates a Task
Scheduler logon task named `Deryxen` for the current account (`/SC ONLOGON
/RL HIGHEST /IT`). This lets the elevated app start at sign-in without a UAC
prompt. With HKCU Run or a Startup shortcut, Windows would prompt for elevation
every time.

## Signing

The executables and installers are not code-signed. Sign `Deryxen.exe` and the
installers with `signtool` before public distribution to avoid SmartScreen
warnings. The CI workflow has no signing step.

## Verification status

This repository was prepared on a Linux sandbox without Inno Setup or Windows.
The `.iss` script was reviewed but **could not be compiled or run there**. The
GitHub Actions workflow (`windows-latest`) compiles both installers and can be
used to verify them on Windows.
