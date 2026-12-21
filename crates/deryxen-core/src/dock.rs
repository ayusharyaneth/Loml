//! Dock support: enumerate titled top-level windows, group them by executable,
//! extract real icons, and launch, focus or close those apps through Win32.
//!
//! On non-Windows targets these functions return empty results. The real dock
//! window is only shown on Windows.

use crate::settings::expand_env_vars;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub process_path: String,
    pub process_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningApp {
    /// Full executable path as reported by Windows.
    pub process_path: String,
    /// File name, for example `notepad.exe`.
    pub process_name: String,
    /// Friendly display name, for example `Notepad`.
    pub display_name: String,
    pub windows: Vec<WindowInfo>,
}

impl RunningApp {
    pub fn primary_hwnd(&self) -> Option<isize> {
        self.windows.first().map(|w| w.hwnd)
    }

    pub fn window_count(&self) -> usize {
        self.windows.len()
    }
}

/// RGBA pixels for a real application icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconRgba {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Screen work area in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WorkArea {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }
    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

/// Friendly names for common executables. Other apps use a tidied file stem.
pub fn friendly_name(process_name: &str) -> String {
    let lower = process_name.to_ascii_lowercase();
    let known = match lower.as_str() {
        "explorer.exe" => Some("File Explorer"),
        "chrome.exe" => Some("Google Chrome"),
        "msedge.exe" => Some("Microsoft Edge"),
        "firefox.exe" => Some("Firefox"),
        "brave.exe" => Some("Brave"),
        "code.exe" => Some("Visual Studio Code"),
        "notepad.exe" => Some("Notepad"),
        "mspaint.exe" => Some("Paint"),
        "calc.exe" | "calculatorapp.exe" => Some("Calculator"),
        "taskmgr.exe" => Some("Task Manager"),
        "spotify.exe" => Some("Spotify"),
        "discord.exe" => Some("Discord"),
        "slack.exe" => Some("Slack"),
        "teams.exe" | "ms-teams.exe" => Some("Microsoft Teams"),
        "windowsterminal.exe" | "wt.exe" => Some("Windows Terminal"),
        "powershell.exe" | "pwsh.exe" => Some("PowerShell"),
        "cmd.exe" => Some("Command Prompt"),
        "systemsettings.exe" => Some("Settings"),
        "applicationframehost.exe" => Some("Windows app"),
        "devenv.exe" => Some("Visual Studio"),
        "idea64.exe" => Some("IntelliJ IDEA"),
        "steam.exe" => Some("Steam"),
        "vlc.exe" => Some("VLC"),
        "obs64.exe" => Some("OBS Studio"),
        "word.exe" => Some("Word"),
        "winword.exe" => Some("Word"),
        "excel.exe" => Some("Excel"),
        "powerpnt.exe" => Some("PowerPoint"),
        "outlook.exe" => Some("Outlook"),
        "photoshop.exe" => Some("Photoshop"),
        "telegram.exe" => Some("Telegram"),
        "whatsapp.exe" => Some("WhatsApp"),
        _ => None,
    };
    if let Some(name) = known {
        return name.to_string();
    }
    let stem = process_name
        .strip_suffix(".exe")
        .or_else(|| process_name.strip_suffix(".EXE"))
        .unwrap_or(process_name);
    let mut out = String::new();
    for (i, part) in stem
        .split(['_', '-', ' '])
        .filter(|p| !p.is_empty())
        .enumerate()
    {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        "App".to_string()
    } else {
        out
    }
}

/// True when a running executable matches a pinned entry.
pub fn paths_match(running_path: &str, pinned_path: &str) -> bool {
    let running = expand_env_vars(running_path)
        .replace('/', "\\")
        .to_ascii_lowercase();
    let pinned = expand_env_vars(pinned_path)
        .replace('/', "\\")
        .to_ascii_lowercase();
    if running == pinned {
        return true;
    }
    // A pinned entry may be a bare command (for example `notepad.exe`).
    if !pinned.contains('\\') {
        let running_name = running.rsplit('\\').next().unwrap_or(&running);
        return running_name == pinned;
    }
    false
}

/// Find the running app that matches a pinned path.
pub fn find_running<'a>(apps: &'a [RunningApp], pinned_path: &str) -> Option<&'a RunningApp> {
    apps.iter()
        .find(|a| paths_match(&a.process_path, pinned_path))
}

/// Quote one argument for ShellExecute's parameter string.
pub fn quote_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    if arg.chars().any(|c| c.is_whitespace() || c == '"') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

/// Enumerate titled, visible, non-tool top-level windows and group them by executable.
pub fn running_apps() -> Vec<RunningApp> {
    #[cfg(windows)]
    {
        imp::running_apps()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Launch an executable through the Windows shell.
pub fn launch_app(path: &str, args: &[String]) -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::launch_app(path, args)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, args);
        Err("Launching apps is only available on Windows.".to_string())
    }
}

/// Bring an existing window to the foreground, restoring it when minimized.
pub fn focus_window(hwnd: isize) -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::focus_window(hwnd)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        Err("Focusing windows is only available on Windows.".to_string())
    }
}

/// Post WM_CLOSE to every window of an app.
pub fn close_windows(hwnds: &[isize]) -> usize {
    #[cfg(windows)]
    {
        imp::close_windows(hwnds)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnds;
        0
    }
}

/// Extract a real icon from an executable, DLL or shortcut.
pub fn extract_icon_rgba(path: &str) -> Option<IconRgba> {
    #[cfg(windows)]
    {
        imp::extract_icon_rgba(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Primary screen work area (the desktop minus the taskbar).
pub fn primary_work_area() -> Option<WorkArea> {
    #[cfg(windows)]
    {
        imp::primary_work_area()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Current mouse cursor position in physical screen pixels.
pub fn cursor_position() -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        imp::cursor_position()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Open the real Windows notification area (the hidden tray icons flyout).
/// Uses UI Automation on Windows 11, then older Win32 tray controls, then the
/// standard Win+B, Space keyboard path. Returns false when Windows refused.
pub fn open_system_tray() -> bool {
    #[cfg(windows)]
    {
        imp::open_system_tray()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// True when the Windows regional format uses a 24-hour clock.
pub fn system_uses_24_hour_time() -> bool {
    #[cfg(windows)]
    {
        imp::uses_24_hour_time()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Globalization::GetLocaleInfoEx;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Shell::{
        SHGetFileInfoW, ShellExecuteW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, DrawIconEx, EnumWindows, FindWindowExW, FindWindowW, GetCursorPos,
        GetIconInfo, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SendMessageW,
        SetForegroundWindow, ShowWindow, SystemParametersInfoW, GWL_EXSTYLE, ICONINFO,
        SPI_GETWORKAREA, SW_RESTORE, WM_CLOSE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const LOCALE_STIMEFORMAT: u32 = 0x0000_1003;

    pub fn uses_24_hour_time() -> bool {
        unsafe {
            let mut buf = [0u16; 80];
            let len = GetLocaleInfoEx(
                std::ptr::null(),
                LOCALE_STIMEFORMAT,
                buf.as_mut_ptr(),
                buf.len() as i32,
            );
            if len <= 0 {
                return false;
            }
            let n = (len as usize).saturating_sub(1).min(buf.len());
            let format = String::from_utf16_lossy(&buf[..n]);
            format.contains('H')
        }
    }

    unsafe fn window_title(hwnd: HWND) -> String {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    unsafe fn process_path(pid: u32) -> Option<String> {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(handle);
        if ok && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }

    struct EnumContext {
        windows: Vec<WindowInfo>,
        own_pid: u32,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
        let ctx = &mut *(lparam as *mut EnumContext);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        // Skip tool windows and no-activate overlays.
        if ex_style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 {
            return 1;
        }
        let title = window_title(hwnd);
        if title.trim().is_empty() {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == ctx.own_pid {
            return 1;
        }
        let Some(path) = process_path(pid) else {
            return 1;
        };
        let name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
        // Skip shell infrastructure that can expose titled helper windows.
        let lower = name.to_ascii_lowercase();
        if lower == "textinputhost.exe"
            || lower == "searchhost.exe"
            || lower == "startmenuexperiencehost.exe"
            || lower == "shellexperiencehost.exe"
            || lower == "lockapp.exe"
        {
            return 1;
        }
        ctx.windows.push(WindowInfo {
            hwnd: hwnd as isize,
            pid,
            title,
            process_path: path.clone(),
            process_name: name,
        });
        1
    }

    pub fn running_apps() -> Vec<RunningApp> {
        let mut ctx = EnumContext {
            windows: Vec::new(),
            own_pid: std::process::id(),
        };
        unsafe {
            EnumWindows(Some(enum_proc), &mut ctx as *mut EnumContext as LPARAM);
        }
        let mut grouped: HashMap<String, RunningApp> = HashMap::new();
        for info in ctx.windows {
            let key = info.process_path.to_ascii_lowercase();
            let entry = grouped.entry(key).or_insert_with(|| RunningApp {
                process_path: info.process_path.clone(),
                process_name: info.process_name.clone(),
                display_name: friendly_name(&info.process_name),
                windows: Vec::new(),
            });
            entry.windows.push(info);
        }
        let mut apps: Vec<RunningApp> = grouped.into_values().collect();
        apps.sort_by(|a, b| {
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
        });
        apps
    }

    pub fn launch_app(path: &str, args: &[String]) -> Result<(), String> {
        let expanded = expand_env_vars(path);
        let file = wide(&expanded);
        let verb = wide("open");
        let params_text = args
            .iter()
            .map(|a| quote_arg(a))
            .collect::<Vec<_>>()
            .join(" ");
        let params = if params_text.is_empty() {
            None
        } else {
            Some(wide(&params_text))
        };
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            )
        };
        if result as isize > 32 {
            Ok(())
        } else {
            Err(format!(
                "Windows could not open \"{expanded}\" (ShellExecute result {}).",
                result as isize
            ))
        }
    }

    pub fn focus_window(hwnd: isize) -> Result<(), String> {
        let h = hwnd as HWND;
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            } else {
                ShowWindow(h, 5); // SW_SHOW
            }
            if SetForegroundWindow(h) != 0 {
                Ok(())
            } else {
                Err("Windows did not let Deryxen bring the window to the front. Click its taskbar button instead.".to_string())
            }
        }
    }

    pub fn close_windows(hwnds: &[isize]) -> usize {
        let mut sent = 0;
        for hwnd in hwnds {
            unsafe {
                if PostMessageW(*hwnd as HWND, WM_CLOSE, 0, 0) != 0 {
                    sent += 1;
                }
            }
        }
        sent
    }

    pub fn extract_icon_rgba(path: &str) -> Option<IconRgba> {
        let expanded = expand_env_vars(path);
        let wpath = wide(&expanded);
        unsafe {
            let mut shfi: SHFILEINFOW = std::mem::zeroed();
            let ok = SHGetFileInfoW(
                wpath.as_ptr(),
                0,
                &mut shfi,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if ok == 0 || shfi.hIcon.is_null() {
                return None;
            }
            let hicon = shfi.hIcon;
            let result = icon_to_rgba(hicon);
            DestroyIcon(hicon);
            result
        }
    }

    unsafe fn icon_to_rgba(
        hicon: windows_sys::Win32::UI::WindowsAndMessaging::HICON,
    ) -> Option<IconRgba> {
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(hicon, &mut info) == 0 {
            return None;
        }
        let mut bm: BITMAP = std::mem::zeroed();
        let got = if !info.hbmColor.is_null() {
            get_object_w_compat(info.hbmColor, &mut bm)
        } else {
            0
        };
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            if !info.hbmColor.is_null() {
                DeleteObject(info.hbmColor as HGDIOBJ);
            }
            if !info.hbmMask.is_null() {
                DeleteObject(info.hbmMask as HGDIOBJ);
            }
            return None;
        }
        let w = bm.bmWidth;
        let h = bm.bmHeight;
        let screen_dc = GetDC(std::ptr::null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(
            mem_dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        let mut out: Option<IconRgba> = None;
        if !hbmp.is_null() && !bits.is_null() {
            let old = SelectObject(mem_dc, hbmp as HGDIOBJ);
            let byte_len = (w * h * 4) as usize;
            std::ptr::write_bytes(bits as *mut u8, 0, byte_len);
            DrawIconEx(mem_dc, 0, 0, hicon, w, h, 0, std::ptr::null_mut(), 3); // DI_NORMAL
            let raw = std::slice::from_raw_parts(bits as *const u8, byte_len);
            let mut rgba = vec![0u8; byte_len];
            let mut any_alpha = false;
            for px in 0..(w * h) as usize {
                let b = raw[px * 4];
                let g = raw[px * 4 + 1];
                let r = raw[px * 4 + 2];
                let a = raw[px * 4 + 3];
                if a != 0 {
                    any_alpha = true;
                }
                rgba[px * 4] = r;
                rgba[px * 4 + 1] = g;
                rgba[px * 4 + 2] = b;
                rgba[px * 4 + 3] = a;
            }
            if !any_alpha {
                // Legacy icons without an alpha channel: treat every pixel as opaque.
                for px in 0..(w * h) as usize {
                    rgba[px * 4 + 3] = 255;
                }
            }
            out = Some(IconRgba {
                width: w as u32,
                height: h as u32,
                rgba,
            });
            SelectObject(mem_dc, old);
        }
        if !hbmp.is_null() {
            DeleteObject(hbmp as HGDIOBJ);
        }
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor as HGDIOBJ);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask as HGDIOBJ);
        }
        out
    }

    unsafe fn get_object_w_compat(h: *mut c_void, bm: &mut BITMAP) -> i32 {
        windows_sys::Win32::Graphics::Gdi::GetObjectW(
            h as HGDIOBJ,
            std::mem::size_of::<BITMAP>() as i32,
            bm as *mut BITMAP as *mut c_void,
        )
    }

    pub fn primary_work_area() -> Option<WorkArea> {
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rect as *mut RECT as *mut c_void, 0)
        };
        if ok == 0 {
            None
        } else {
            Some(WorkArea {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            })
        }
    }

    pub fn cursor_position() -> Option<(i32, i32)> {
        let mut point = POINT { x: 0, y: 0 };
        let ok = unsafe { GetCursorPos(&mut point) };
        if ok == 0 {
            None
        } else {
            Some((point.x, point.y))
        }
    }

    // -- System tray access ------------------------------------------------

    /// Read one COM vtable slot from an interface pointer.
    unsafe fn vtable_fn<F: Copy>(obj: *mut c_void, index: usize) -> F {
        let table = *(obj as *const *const *const c_void);
        std::mem::transmute_copy(&*table.add(index))
    }

    unsafe fn release_com(obj: *mut c_void) {
        if !obj.is_null() {
            let release: extern "system" fn(*mut c_void) -> u32 = vtable_fn(obj, 2);
            release(obj);
        }
    }

    /// Windows 11: invoke the taskbar "Show hidden icons" button through UI
    /// Automation. This opens the same flyout as a user click, with the right
    /// position and focus. Falls back to nothing when UIA is unavailable.
    unsafe fn invoke_tray_button_uia() -> bool {
        use std::mem::zeroed;
        use windows_sys::core::GUID;
        use windows_sys::Win32::Foundation::SysAllocString;
        use windows_sys::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        };
        use windows_sys::Win32::System::Variant::{VARIANT, VT_BSTR};

        const COINIT_APARTMENTTHREADED: u32 = 0x2;
        let co_init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED);
        let should_uninit = co_init == 0 || co_init == 1; // S_OK or S_FALSE

        let clsid: GUID = GUID::from_u128(0xff48dba4_60ef_4201_aa87_54103eef594e);
        let iid: GUID = GUID::from_u128(0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee);
        let mut uia: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &clsid,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &iid,
            &mut uia,
        );
        if hr < 0 || uia.is_null() {
            if should_uninit {
                CoUninitialize();
            }
            return false;
        }

        let mut ok = false;
        let tray_class = wide("Shell_TrayWnd");
        let tray = FindWindowW(tray_class.as_ptr(), std::ptr::null());
        if !tray.is_null() {
            let element_from_handle: extern "system" fn(
                *mut c_void,
                HWND,
                *mut *mut c_void,
            ) -> i32 = vtable_fn(uia, 6);
            let create_prop: extern "system" fn(
                *mut c_void,
                i32,
                VARIANT,
                *mut *mut c_void,
            ) -> i32 = vtable_fn(uia, 23);
            let mut root: *mut c_void = std::ptr::null_mut();
            if element_from_handle(uia, tray, &mut root) >= 0 && !root.is_null() {
                // Name property is localized; AutomationId is tried as well.
                let attempts: [(i32, &str); 3] = [
                    (30005, "Show hidden icons"),
                    (30011, "ShowHiddenIconsButton"),
                    (30011, "ShowHiddenIcons"),
                ];
                for (prop_id, value) in attempts {
                    let wtext = wide(value);
                    let bstr = SysAllocString(wtext.as_ptr());
                    if bstr.is_null() {
                        continue;
                    }
                    let mut variant: VARIANT = zeroed();
                    variant.Anonymous.Anonymous.vt = VT_BSTR;
                    variant.Anonymous.Anonymous.wReserved1 = 0;
                    variant.Anonymous.Anonymous.wReserved2 = 0;
                    variant.Anonymous.Anonymous.wReserved3 = 0;
                    variant.Anonymous.Anonymous.Anonymous.bstrVal = bstr;
                    let mut cond: *mut c_void = std::ptr::null_mut();
                    let chr = create_prop(uia, prop_id, variant, &mut cond);
                    windows_sys::Win32::Foundation::SysFreeString(bstr);
                    if chr < 0 || cond.is_null() {
                        continue;
                    }
                    let find_first: extern "system" fn(
                        *mut c_void,
                        i32,
                        *mut c_void,
                        *mut *mut c_void,
                    ) -> i32 = vtable_fn(root, 5);
                    let mut button: *mut c_void = std::ptr::null_mut();
                    // TreeScope_Descendants = 4.
                    let fhr = find_first(root, 4, cond, &mut button);
                    release_com(cond);
                    if fhr < 0 || button.is_null() {
                        continue;
                    }
                    let get_pattern: extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32 =
                        vtable_fn(button, 16);
                    let mut pattern: *mut c_void = std::ptr::null_mut();
                    // UIA_InvokePatternId = 10000.
                    let phr = get_pattern(button, 10000, &mut pattern);
                    release_com(button);
                    if phr < 0 || pattern.is_null() {
                        continue;
                    }
                    let invoke: extern "system" fn(*mut c_void) -> i32 = vtable_fn(pattern, 3);
                    let ihr = invoke(pattern);
                    release_com(pattern);
                    if ihr >= 0 {
                        ok = true;
                        break;
                    }
                }
                release_com(root);
            }
        }
        release_com(uia);
        if should_uninit {
            CoUninitialize();
        }
        ok
    }

    /// Windows 10 style fallback: click the tray chevron button directly.
    unsafe fn click_tray_chevron() -> bool {
        let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
        if tray.is_null() {
            return false;
        }
        let notify = FindWindowExW(
            tray,
            std::ptr::null_mut(),
            wide("TrayNotifyWnd").as_ptr(),
            std::ptr::null(),
        );
        if notify.is_null() {
            return false;
        }
        let button = FindWindowExW(
            notify,
            std::ptr::null_mut(),
            wide("Button").as_ptr(),
            std::ptr::null(),
        );
        if button.is_null() {
            return false;
        }
        // BM_CLICK = 0x00F5.
        SendMessageW(button, 0x00F5, 0, 0);
        true
    }

    /// Keyboard fallback: Win+B focuses the notification area, then Space opens
    /// the hidden icons flyout.
    unsafe fn open_tray_with_keyboard() -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_LWIN,
            VK_SPACE,
        };
        fn key_event(vk: u16, up: bool) -> INPUT {
            let mut input: INPUT = unsafe { std::mem::zeroed() };
            input.r#type = INPUT_KEYBOARD;
            input.Anonymous = INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            };
            input
        }
        let win_b = [
            key_event(VK_LWIN, false),
            key_event(b'B' as u16, false),
            key_event(b'B' as u16, true),
            key_event(VK_LWIN, true),
        ];
        let sent = SendInput(
            win_b.len() as u32,
            win_b.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
        if sent != win_b.len() as u32 {
            return false;
        }
        std::thread::sleep(Duration::from_millis(90));
        let space = [key_event(VK_SPACE, false), key_event(VK_SPACE, true)];
        let sent = SendInput(
            space.len() as u32,
            space.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
        sent == space.len() as u32
    }

    pub fn open_system_tray() -> bool {
        unsafe {
            // Windows 11 first: the actual taskbar button via UI Automation.
            if invoke_tray_button_uia() {
                return true;
            }
            // Classic tray chevron control on older Windows builds.
            if click_tray_chevron() {
                return true;
            }
            // Universal fallback: Win+B then Space.
            open_tray_with_keyboard()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_names() {
        assert_eq!(friendly_name("notepad.exe"), "Notepad");
        assert_eq!(friendly_name("chrome.exe"), "Google Chrome");
        assert_eq!(friendly_name("my_cool-app.exe"), "My Cool App");
        assert_eq!(friendly_name("WINWORD.EXE"), "Word");
        assert_eq!(friendly_name("CustomTool.exe"), "CustomTool");
    }

    #[test]
    fn pinned_matching_is_case_insensitive_and_expands_windows_vars() {
        assert!(paths_match(
            r"C:\Windows\explorer.exe",
            r"%SystemRoot%\explorer.exe"
        ));
        assert!(paths_match(r"D:\APPS\Code.exe", r"d:\apps\code.exe"));
        assert!(paths_match(
            r"C:\Windows\System32\notepad.exe",
            "notepad.exe"
        ));
        assert!(!paths_match(
            r"C:\Windows\System32\notepad.exe",
            r"C:\Apps\notepad.exe"
        ));
    }

    #[test]
    fn quoting_arguments() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg("two words"), "\"two words\"");
        assert_eq!(quote_arg(""), "\"\"");
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_dock_stubs_are_empty() {
        assert!(running_apps().is_empty());
        assert!(extract_icon_rgba("x.exe").is_none());
        assert!(launch_app("x.exe", &[]).is_err());
        assert_eq!(close_windows(&[1, 2]), 0);
        assert!(!open_system_tray());
    }
}
