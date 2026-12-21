//! Windows integration for the binary: tray icon, global hotkey, UAC restart,
//! theme detection, data folder opening and icon decoding.

use eframe::egui;
use std::path::Path;

#[cfg(windows)]
static TRAY_EVENTS: std::sync::Mutex<Vec<tray_icon::menu::MenuEvent>> =
    std::sync::Mutex::new(Vec::new());
#[cfg(windows)]
static TRAY_CTX: std::sync::OnceLock<eframe::egui::Context> = std::sync::OnceLock::new();

/// Decode a PNG/JPEG/ICO memory buffer to RGBA.
pub fn decode_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory(bytes).ok()?;
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

/// Window icon for the main viewport.
pub fn window_icon() -> egui::IconData {
    match decode_rgba(include_bytes!("../assets/icon-64.png")) {
        Some((width, height, rgba)) => egui::IconData {
            rgba,
            width,
            height,
        },
        None => egui::IconData {
            rgba: vec![0; 64 * 64 * 4],
            width: 64,
            height: 64,
        },
    }
}

/// True when Windows is set to dark app mode. Defaults to dark when unknown.
pub fn system_prefers_dark() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
        };
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let value: Vec<u16> = "AppsUseLightTheme"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut data as *mut u32 as *mut std::ffi::c_void,
                &mut size,
            )
        };
        if result == 0 {
            // 0 means dark, 1 means light.
            data == 0
        } else {
            true
        }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Open a folder in File Explorer. Returns true when Windows accepted the request.
pub fn open_in_explorer(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let file: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// Open an http(s) link in the default browser. Returns true when Windows accepted it.
pub fn open_url(url: &str) -> bool {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let file: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        false
    }
}

#[allow(clippy::all)]
/// True when Windows has UI animations enabled (respects reduced motion).
pub fn animations_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW;
        let mut value: u32 = 0;
        let ok = unsafe {
            SystemParametersInfoW(
                0x1042,
                0,
                &mut value as *mut u32 as *mut std::ffi::c_void,
                0,
            )
        };
        if ok != 0 {
            value != 0
        } else {
            true
        }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Start a new elevated copy of Deryxen through the UAC prompt.
pub fn restart_as_admin() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let verb: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
        let file: Vec<u16> = exe
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        result as isize > 32
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    Optimize,
    Quit,
}

#[cfg(windows)]
pub struct TrayState {
    _icon: tray_icon::TrayIcon,
    open_id: tray_icon::menu::MenuId,
    optimize_id: tray_icon::menu::MenuId,
    quit_id: tray_icon::menu::MenuId,
}

/// Create the notification-area icon and its menu. Returns None if Windows rejects it.
#[cfg(windows)]
#[allow(clippy::all)]
pub fn init_tray(ctx: egui::Context) -> Option<TrayState> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder};

    let menu = Menu::new();
    let open = MenuItem::with_id("open", "Open Deryxen", true, None);
    let optimize = MenuItem::with_id("optimize", "Optimize memory", true, None);
    let quit = MenuItem::with_id("quit", "Exit Deryxen", true, None);
    let sep = PredefinedMenuItem::separator();
    menu.append(&open).ok()?;
    menu.append(&optimize).ok()?;
    menu.append(&sep).ok()?;
    menu.append(&quit).ok()?;

    let (w, h, rgba) = decode_rgba(include_bytes!("../assets/icon-64.png"))?;
    // Tray icons look best at 32 px on Windows 11.
    let small = image::load_from_memory(include_bytes!("../assets/icon-32.png"))
        .ok()?
        .to_rgba8();
    let (sw, sh) = small.dimensions();
    let icon_rgba = small.into_raw();
    let _ = (w, h, rgba);
    let icon = Icon::from_rgba(icon_rgba, sw, sh).ok()?;

    let _ = TRAY_CTX.set(ctx.clone());
    let _ = tray_icon::menu::MenuEvent::set_event_handler(Some(Box::new(|event| {
        if let Ok(mut queue) = TRAY_EVENTS.lock() {
            queue.push(event);
        }
        if let Some(stored) = TRAY_CTX.get() {
            stored.request_repaint();
        }
    })));

    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Deryxen - dock, memory cleaner and battery monitor")
        .with_icon(icon)
        .build()
        .ok()?;
    Some(TrayState {
        _icon: icon,
        open_id: open.id().clone(),
        optimize_id: optimize.id().clone(),
        quit_id: quit.id().clone(),
    })
}

#[cfg(windows)]
#[allow(clippy::all)]
pub fn poll_tray_action(tray: &Option<TrayState>) -> Option<TrayAction> {
    let tray = tray.as_ref()?;
    let mut action = None;
    if let Ok(mut queue) = TRAY_EVENTS.lock() {
        for event in queue.drain(..) {
            if event.id == tray.open_id {
                action = Some(TrayAction::Open);
            } else if event.id == tray.optimize_id {
                action = Some(TrayAction::Optimize);
            } else if event.id == tray.quit_id {
                action = Some(TrayAction::Quit);
            }
        }
    }
    action
}

#[cfg(windows)]
pub struct HotkeyState {
    _manager: global_hotkey::GlobalHotKeyManager,
    hotkey: global_hotkey::hotkey::HotKey,
    spec: deryxen_core::settings::HotkeySpec,
}

/// True when `state` already holds the same combination as `spec`.
#[cfg(windows)]
pub fn hotkey_is_active(
    state: &Option<HotkeyState>,
    spec: &deryxen_core::settings::HotkeySpec,
) -> bool {
    state.as_ref().is_some_and(|s| s.spec == *spec)
}

/// Register `spec` and make it the active hotkey. The old hotkey stays active
/// until Windows accepts the new one, so a failed change never leaves Deryxen
/// without a shortcut.
#[cfg(windows)]
pub fn replace_hotkey(
    state: &mut Option<HotkeyState>,
    spec: &deryxen_core::settings::HotkeySpec,
) -> Result<(), String> {
    deryxen_core::settings::validate_hotkey(spec)?;
    if hotkey_is_active(state, spec) {
        return Ok(());
    }
    let new_state =
        register_hotkey(spec).map_err(|e| format!("{e} The previous shortcut stays active."))?;
    // Dropping the old state unregisters the old combination.
    *state = Some(new_state);
    Ok(())
}

/// Register a global hotkey. Returns a readable error when the key is invalid or taken.
#[cfg(windows)]
pub fn register_hotkey(spec: &deryxen_core::settings::HotkeySpec) -> Result<HotkeyState, String> {
    use global_hotkey::hotkey::{HotKey, Modifiers};
    use global_hotkey::GlobalHotKeyManager;

    let code = key_to_code(&spec.key)
        .ok_or_else(|| format!("Deryxen cannot use \"{}\" as a hotkey key.", spec.key))?;
    let mut mods = Modifiers::empty();
    if spec.ctrl {
        mods |= Modifiers::CONTROL;
    }
    if spec.alt {
        mods |= Modifiers::ALT;
    }
    if spec.shift {
        mods |= Modifiers::SHIFT;
    }
    if spec.win {
        mods |= Modifiers::SUPER;
    }
    let hotkey = HotKey::new(Some(mods), code);
    let manager = GlobalHotKeyManager::new()
        .map_err(|e| format!("Windows did not allow hotkey registration: {e}"))?;
    manager.register(hotkey).map_err(|e| {
        format!(
            "{} is already in use or blocked by Windows ({}).",
            spec.display(),
            e
        )
    })?;
    Ok(HotkeyState {
        _manager: manager,
        hotkey,
        spec: spec.clone(),
    })
}

#[cfg(windows)]
pub fn hotkey_pressed(state: &Option<HotkeyState>) -> bool {
    let Some(state) = state.as_ref() else {
        return false;
    };
    let target = state.hotkey.id();
    let mut pressed = false;
    while let Ok(event) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
        if event.id() == target && event.state() == global_hotkey::HotKeyState::Pressed {
            pressed = true;
        }
    }
    pressed
}

#[cfg(windows)]
fn key_to_code(key: &str) -> Option<global_hotkey::hotkey::Code> {
    use global_hotkey::hotkey::Code;
    let code = match key {
        "A" => Code::KeyA,
        "B" => Code::KeyB,
        "C" => Code::KeyC,
        "D" => Code::KeyD,
        "E" => Code::KeyE,
        "F" => Code::KeyF,
        "G" => Code::KeyG,
        "H" => Code::KeyH,
        "I" => Code::KeyI,
        "J" => Code::KeyJ,
        "K" => Code::KeyK,
        "L" => Code::KeyL,
        "M" => Code::KeyM,
        "N" => Code::KeyN,
        "O" => Code::KeyO,
        "P" => Code::KeyP,
        "Q" => Code::KeyQ,
        "R" => Code::KeyR,
        "S" => Code::KeyS,
        "T" => Code::KeyT,
        "U" => Code::KeyU,
        "V" => Code::KeyV,
        "W" => Code::KeyW,
        "X" => Code::KeyX,
        "Y" => Code::KeyY,
        "Z" => Code::KeyZ,
        "0" => Code::Digit0,
        "1" => Code::Digit1,
        "2" => Code::Digit2,
        "3" => Code::Digit3,
        "4" => Code::Digit4,
        "5" => Code::Digit5,
        "6" => Code::Digit6,
        "7" => Code::Digit7,
        "8" => Code::Digit8,
        "9" => Code::Digit9,
        "F1" => Code::F1,
        "F2" => Code::F2,
        "F3" => Code::F3,
        "F4" => Code::F4,
        "F5" => Code::F5,
        "F6" => Code::F6,
        "F7" => Code::F7,
        "F8" => Code::F8,
        "F9" => Code::F9,
        "F10" => Code::F10,
        "F11" => Code::F11,
        "F12" => Code::F12,
        "F13" => Code::F13,
        "F14" => Code::F14,
        "F15" => Code::F15,
        "F16" => Code::F16,
        "F17" => Code::F17,
        "F18" => Code::F18,
        "F19" => Code::F19,
        "F20" => Code::F20,
        "F21" => Code::F21,
        "F22" => Code::F22,
        "F23" => Code::F23,
        "F24" => Code::F24,
        "Space" => Code::Space,
        "Tab" => Code::Tab,
        "Enter" => Code::Enter,
        "Insert" => Code::Insert,
        "Delete" => Code::Delete,
        "Home" => Code::Home,
        "End" => Code::End,
        "PageUp" => Code::PageUp,
        "PageDown" => Code::PageDown,
        "Up" => Code::ArrowUp,
        "Down" => Code::ArrowDown,
        "Left" => Code::ArrowLeft,
        "Right" => Code::ArrowRight,
        "Comma" => Code::Comma,
        "Period" => Code::Period,
        "Slash" => Code::Slash,
        "Semicolon" => Code::Semicolon,
        "Quote" => Code::Quote,
        "OpenBracket" => Code::BracketLeft,
        "CloseBracket" => Code::BracketRight,
        "Backslash" => Code::Backslash,
        "Minus" => Code::Minus,
        "Equals" => Code::Equal,
        "Backtick" => Code::Backquote,
        _ => return None,
    };
    Some(code)
}
