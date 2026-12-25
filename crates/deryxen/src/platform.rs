//! Windows integration for the binary: global hotkey, UAC restart, theme
//! detection, window restore, data folder opening and icon decoding.

use crate::worker::WorkerCmd;
use deryxen_core::memory::MemoryStats;
use deryxen_core::settings::CleanAreas;
use eframe::egui;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

static RESTORE_LISTENER_STOP: AtomicBool = AtomicBool::new(false);
static HIDE_MAIN_AFTER_OPTIMIZER: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static RESTORE_EVENT_HANDLE: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);

/// Decode a PNG/JPEG/ICO memory buffer to RGBA.
pub fn decode_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory(bytes).ok()?;
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

/// Extract the native shell icon for an executable as top-down RGBA.
/// Returns `None` when the file has no icon or the shell cannot read it.
pub fn extract_file_icon(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    #[cfg(windows)]
    {
        icon_imp::extract_file_icon(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

#[cfg(windows)]
mod icon_imp {
    use std::ffi::c_void;
    use std::path::Path;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC,
        BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    pub fn extract_file_icon(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
        let wide: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let mut info: SHFILEINFOW = std::mem::zeroed();
            let ok = SHGetFileInfoW(
                wide.as_ptr(),
                0,
                &mut info,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if ok == 0 || info.hIcon.is_null() {
                return None;
            }
            let icon = info.hIcon;
            let mut icon_info: ICONINFO = std::mem::zeroed();
            if GetIconInfo(icon, &mut icon_info) == 0 {
                DestroyIcon(icon);
                return None;
            }
            let result = icon_to_rgba(&icon_info);
            if !icon_info.hbmColor.is_null() {
                DeleteObject(icon_info.hbmColor);
            }
            if !icon_info.hbmMask.is_null() {
                DeleteObject(icon_info.hbmMask);
            }
            DestroyIcon(icon);
            result
        }
    }

    #[allow(clippy::chunks_exact_to_as_chunks)]
    unsafe fn icon_to_rgba(icon_info: &ICONINFO) -> Option<(u32, u32, Vec<u8>)> {
        if icon_info.hbmColor.is_null() {
            // Monochrome icons have no colour bitmap; skip them safely.
            return None;
        }
        let mut bmp: BITMAP = std::mem::zeroed();
        if GetObjectW(
            icon_info.hbmColor,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bmp as *mut _ as *mut c_void,
        ) == 0
        {
            return None;
        }
        let w = bmp.bmWidth;
        let h = bmp.bmHeight.abs();
        if w <= 0 || h <= 0 || w > 512 || h > 512 {
            return None;
        }
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        if mem.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        // Negative height asks for a top-down bitmap.
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            mem,
            icon_info.hbmColor,
            0,
            h as u32,
            buf.as_mut_ptr() as *mut c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        );
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        if lines == 0 {
            return None;
        }
        let mut any_alpha = false;
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
            if px[3] != 0 {
                any_alpha = true;
            }
        }
        // Some icons have no alpha channel in the colour bitmap.
        if !any_alpha {
            for px in buf.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        Some((w as u32, h as u32, buf))
    }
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

/// Result of the latest memory optimization, shared with the compact
/// Deryxen Optimizer window so it can show real before and after values.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
pub struct CleanOutcome {
    pub requested_at: i64,
    pub ok: bool,
    pub freed_bytes: u64,
    pub before: MemoryStats,
    pub after: MemoryStats,
    pub summary: String,
    pub trigger: String,
    pub areas_ok: usize,
    pub areas_total: usize,
}

/// Latest system data and app state read by the worker and the compact
/// Deryxen Optimizer window.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Default)]
pub struct SharedStatus {
    pub memory: MemoryStats,
    pub elevated: bool,
    pub areas: CleanAreas,
    pub exclusions: Vec<String>,
    pub cleaning: bool,
    /// Always-on-top preference for the compact Optimizer window.
    pub optimizer_always_on_top: bool,
    /// True while the compact Optimizer window is visible on screen.
    pub optimizer_visible: bool,
    /// Latest finished optimization, used by the Optimizer window.
    pub last_clean: Option<CleanOutcome>,
}

/// Shared app bridge. It works from the worker, the Optimizer viewport
/// callback and the UI thread without access to the eframe window.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct AppControl {
    pub clean_tx: Sender<WorkerCmd>,
    pub worker: Arc<Mutex<Option<JoinHandle<()>>>>,
    /// Compact Optimizer state, filled once at startup.
    pub optimizer: std::sync::OnceLock<Arc<crate::optimizer::OptimizerShared>>,
}

/// Stop the background worker and wait a short, bounded time for it to finish.
pub fn shutdown_worker(control: &AppControl) {
    RESTORE_LISTENER_STOP.store(true, Ordering::Relaxed);
    let handle = control.worker.lock().ok().and_then(|mut slot| slot.take());
    let _ = control.clean_tx.send(WorkerCmd::Shutdown);
    if let Some(handle) = handle {
        let start = Instant::now();
        while !handle.is_finished() && start.elapsed() < Duration::from_millis(1200) {
            std::thread::sleep(Duration::from_millis(10));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
    }
}

/// Reserve the cleaner for an Optimizer-started run. Returns the selected
/// areas and exclusions on success. A second call while cleaning is rejected.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn begin_clean(status: &mut SharedStatus) -> Result<(CleanAreas, Vec<String>), &'static str> {
    if status.cleaning {
        return Err("already cleaning");
    }
    if !status.elevated {
        return Err("needs administrator");
    }
    if !status.areas.any() {
        return Err("no areas");
    }
    status.cleaning = true;
    Ok((status.areas, status.exclusions.clone()))
}
/// Show, restore and focus the compact Deryxen Optimizer window of this
/// process. Used when the main window is hidden so no eframe pass is needed.
/// `always_on_top` keeps the window topmost when it is restored.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn show_optimizer_window(always_on_top: bool) -> bool {
    #[cfg(windows)]
    {
        let hwnd = find_window(None, Some("Deryxen Optimizer"), Some(std::process::id()));
        if hwnd.is_null() {
            log::warn!("show_optimizer_window: optimizer window not found yet");
            return false;
        }
        let ok = restore_window(hwnd, always_on_top);
        if !ok {
            log::warn!(
                "show_optimizer_window: restore_window failed for hwnd {:?}",
                hwnd
            );
        } else {
            log::info!(
                "show_optimizer_window: optimizer window shown (hwnd {:?})",
                hwnd
            );
        }
        ok
    }
    #[cfg(not(windows))]
    {
        let _ = always_on_top;
        false
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
#[cfg(windows)]
struct WindowSearch<'a> {
    class: Option<&'a str>,
    title: Option<&'a str>,
    pid: Option<u32>,
    found: windows_sys::Win32::Foundation::HWND,
}

#[cfg(windows)]
unsafe extern "system" fn search_window_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::BOOL {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetWindowTextW, GetWindowThreadProcessId,
    };
    let search = &mut *(lparam as *mut WindowSearch<'_>);
    if let Some(pid) = search.pid {
        let mut window_pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut window_pid);
        if window_pid != pid {
            return 1;
        }
    }
    if let Some(class) = search.class {
        let mut buf = [0u16; 256];
        let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return 1;
        }
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        if name != class {
            return 1;
        }
    }
    if let Some(title) = search.title {
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return 1;
        }
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        if name != title {
            return 1;
        }
    }
    search.found = hwnd;
    0
}

#[cfg(windows)]
pub(crate) fn find_window(
    class: Option<&str>,
    title: Option<&str>,
    pid: Option<u32>,
) -> *mut std::ffi::c_void {
    use windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows;
    let mut search = WindowSearch {
        class,
        title,
        pid,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(
            Some(search_window_proc),
            &mut search as *mut _ as windows_sys::Win32::Foundation::LPARAM,
        );
    }
    search.found
}

#[cfg(windows)]
fn restore_window(hwnd: *mut std::ffi::c_void, always_on_top: bool) -> bool {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
        SetForegroundWindow, SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW,
    };
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        let foreground = GetForegroundWindow();
        let foreground_thread = if foreground.is_null() {
            0
        } else {
            GetWindowThreadProcessId(foreground, std::ptr::null_mut())
        };
        let current_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        // A topmost Optimizer stays above other windows. The main window
        // briefly becomes topmost so Windows lets it come to the front, then
        // returns to the normal z-order.
        let after = if always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        if !always_on_top {
            SetWindowPos(
                hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
        if attached {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }
    }
    true
}

/// Show, restore and focus the Deryxen main window of this process.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn restore_main_window() -> bool {
    #[cfg(windows)]
    {
        let hwnd = find_window(None, Some("Deryxen"), Some(std::process::id()));
        restore_window(hwnd, false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Restore a Deryxen main window when a second instance starts.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn restore_existing_instance_window() -> bool {
    #[cfg(windows)]
    {
        let hwnd = find_window(None, Some("Deryxen"), None);
        restore_window(hwnd, false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Primary screen work area (the desktop minus the taskbar).
#[allow(dead_code)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub fn primary_work_area() -> Option<WorkArea> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                &mut rect as *mut RECT as *mut std::ffi::c_void,
                0,
            )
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
    #[cfg(not(windows))]
    {
        None
    }
}

/// Set when the main window had to be restored to register the Optimizer
/// viewport from the tray. The app hides it again after that frame.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn request_hide_main_after_optimizer() {
    HIDE_MAIN_AFTER_OPTIMIZER.store(true, Ordering::SeqCst);
}

/// Take the pending request to hide the main window after opening the Optimizer.
pub fn take_hide_main_after_optimizer() -> bool {
    HIDE_MAIN_AFTER_OPTIMIZER.swap(false, Ordering::SeqCst)
}

/// Enumerate windows that match the given class, title and process id. Used
/// to find each Live Memory/CPU/Processor tray icon window after creation.
#[cfg(windows)]
pub(crate) fn list_windows(class: Option<&str>, pid: Option<u32>) -> Vec<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows;
    struct WindowList<'a> {
        class: Option<&'a str>,
        pid: Option<u32>,
        found: Vec<isize>,
    }
    unsafe extern "system" fn collect_window_proc(
        hwnd: windows_sys::Win32::Foundation::HWND,
        lparam: windows_sys::Win32::Foundation::LPARAM,
    ) -> windows_sys::Win32::Foundation::BOOL {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetClassNameW, GetWindowThreadProcessId,
        };
        let list = &mut *(lparam as *mut WindowList<'_>);
        if let Some(pid) = list.pid {
            let mut window_pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut window_pid);
            if window_pid != pid {
                return 1;
            }
        }
        if let Some(class) = list.class {
            let mut buf = [0u16; 256];
            let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len <= 0 {
                return 1;
            }
            if String::from_utf16_lossy(&buf[..len as usize]) != class {
                return 1;
            }
        }
        list.found.push(hwnd as isize);
        1
    }
    let mut list = WindowList {
        class,
        pid,
        found: Vec::new(),
    };
    unsafe {
        EnumWindows(
            Some(collect_window_proc),
            &mut list as *mut _ as windows_sys::Win32::Foundation::LPARAM,
        );
    }
    list.found
}

/// True when the main Deryxen window is visible and not minimized.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn main_window_shown() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        let hwnd = find_window(None, Some("Deryxen"), Some(std::process::id()));
        if hwnd.is_null() {
            return false;
        }
        unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
const RESTORE_EVENT_NAME: &str = "Local\\Deryxen.RestoreRequest";

/// Create the named event used by a second instance to restore this one.
#[cfg(windows)]
pub fn create_restore_event() {
    use windows_sys::Win32::System::Threading::CreateEventW;
    let name = wide(RESTORE_EVENT_NAME);
    unsafe {
        let handle = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if !handle.is_null() {
            RESTORE_EVENT_HANDLE.store(handle as isize, Ordering::Relaxed);
        }
    }
}

/// Wake the already running instance. Returns false when no event exists.
#[cfg(windows)]
pub fn signal_restore_event() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    let name = wide(RESTORE_EVENT_NAME);
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if handle.is_null() {
            return false;
        }
        let ok = SetEvent(handle) != 0;
        CloseHandle(handle);
        ok
    }
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn create_restore_event() {}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn signal_restore_event() -> bool {
    false
}

/// Listen for restore requests from a second Deryxen launch and bring this
/// instance's main window to the foreground.
#[cfg(windows)]
pub fn spawn_restore_listener(ctx: egui::Context) {
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    let handle = RESTORE_EVENT_HANDLE.load(Ordering::Relaxed) as *mut std::ffi::c_void;
    let handle = if handle.is_null() {
        let name = wide(RESTORE_EVENT_NAME);
        unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) }
    } else {
        handle
    };
    if handle.is_null() {
        return;
    }
    let handle_addr = handle as isize;
    let _ = std::thread::Builder::new()
        .name("deryxen-restore-listener".to_string())
        .spawn(move || loop {
            if RESTORE_LISTENER_STOP.load(Ordering::Relaxed) {
                break;
            }
            let wait = unsafe { WaitForSingleObject(handle_addr as *mut std::ffi::c_void, 250) };
            if wait == 0 {
                restore_main_window();
                ctx.request_repaint();
            }
        });
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn spawn_restore_listener(_ctx: egui::Context) {}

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

/// True when the registered global hotkey was pressed since the last call.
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

#[allow(clippy::items_after_test_module)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_cannot_start_twice_in_a_row() {
        let mut status = SharedStatus {
            elevated: true,
            ..Default::default()
        };
        let first = begin_clean(&mut status);
        assert!(first.is_ok());
        assert!(status.cleaning);
        assert_eq!(begin_clean(&mut status), Err("already cleaning"));
        status.cleaning = false;
        status.elevated = false;
        assert_eq!(begin_clean(&mut status), Err("needs administrator"));
        status.elevated = true;
        status.areas = CleanAreas {
            combined_page_list: false,
            modified_page_list: false,
            processes_working_set: false,
            system_working_set: false,
            standby_list: false,
            standby_list_low_priority: false,
        };
        assert_eq!(begin_clean(&mut status), Err("no areas"));
    }

    #[test]
    fn shutdown_worker_signals_and_joins_the_worker_thread() {
        let (tx, rx) = std::sync::mpsc::channel::<WorkerCmd>();
        let handle = std::thread::spawn(move || {
            while let Ok(command) = rx.recv() {
                if matches!(command, WorkerCmd::Shutdown) {
                    break;
                }
            }
        });
        let control = AppControl {
            clean_tx: tx,
            worker: Arc::new(Mutex::new(Some(handle))),
            optimizer: std::sync::OnceLock::new(),
        };
        shutdown_worker(&control);
        assert!(control.worker.lock().unwrap().is_none());
        // A second call is safe and does not panic.
        shutdown_worker(&control);
    }

    #[cfg(not(windows))]
    #[test]
    fn window_helpers_are_honest_off_windows() {
        assert!(!restore_main_window());
        assert!(!restore_existing_instance_window());
        assert!(!signal_restore_event());
        assert!(!show_optimizer_window(false));
    }
}
