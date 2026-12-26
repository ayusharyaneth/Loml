//! Update network access for the desktop binary: GitHub release check, verified
//! installer download and running the Inno Setup installer.
//!
//! On Windows, HTTPS uses WinHTTP from the Windows SDK. On other hosts the
//! functions return an honest error so the UI and tests still build.

use deryxen_core::update::ReleaseInfo;
use std::path::{Path, PathBuf};

/// Progress events sent from the download thread to the UI.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum DownloadEvent {
    Progress { received: u64, total: u64 },
    Verifying,
    Done(Result<PathBuf, String>),
}

/// Architecture key used to choose the installer asset for this build.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn arch_key() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

/// Largest installer Deryxen will download (the current installer is about 5 MB).
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_INSTALLER_BYTES: usize = 256 * 1024 * 1024;
/// Largest release or checksum answer Deryxen will read.
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;

/// Ask GitHub for the latest stable release and pick the files for this PC.
pub fn check_latest() -> Result<ReleaseInfo, String> {
    #[cfg(windows)]
    {
        let body = http_get(deryxen_core::update::LATEST_RELEASE_API, MAX_TEXT_BYTES, 30)?;
        let text = String::from_utf8(body)
            .map_err(|_| "The release information was not valid text.".to_string())?;
        deryxen_core::update::parse_release(&text, arch_key())
    }
    #[cfg(not(windows))]
    {
        Err("Update checks work in the Windows build. This build cannot reach GitHub.".to_string())
    }
}

/// Download the architecture-specific installer, verify its SHA-256 checksum,
/// and return the path of the verified file. The file is never run here.
pub fn download_update(
    release: &ReleaseInfo,
    progress: &mut dyn FnMut(DownloadEvent),
) -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        download_update_windows(release, progress)
    }
    #[cfg(not(windows))]
    {
        let _ = (release, progress);
        Err("Updates can only be downloaded and installed in the Windows build.".to_string())
    }
}

/// Start the update handoff. Deryxen copies itself to a small helper in the
/// temp folder, starts that helper elevated, and then the main app closes.
/// The helper waits for the app to exit, runs the verified installer, and
/// starts Deryxen again: the new version on success, or the installed version
/// with a clear error message when the installer fails.
pub fn start_update_handoff(installer: &Path, version: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
        if !installer.is_file() {
            return Err("The verified update file is missing. Download it again.".to_string());
        }
        let exe = std::env::current_exe()
            .map_err(|e| format!("Deryxen could not find its own executable ({e})."))?;
        let dir = updates_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("The update helper could not be prepared ({e})."))?;
        let helper = dir.join("Deryxen-update-helper.exe");
        // Copy instead of running in place: the helper must not lock the
        // installed Deryxen.exe while the installer replaces that file.
        if std::fs::copy(&exe, &helper).is_err() {
            let _ = std::fs::remove_file(&helper);
            std::fs::copy(&exe, &helper)
                .map_err(|e| format!("The update helper could not be created ({e})."))?;
        }
        let params = format!(
            "--apply-update {} \"{}\" \"{}\" \"{}\"",
            std::process::id(),
            installer.display(),
            version,
            exe.display()
        );
        let verb = wide("runas");
        let file = wide(&helper.to_string_lossy());
        let params_w = wide(&params);
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params_w.as_ptr(),
                std::ptr::null(),
                SW_HIDE,
            )
        };
        if result as isize > 32 {
            Ok(())
        } else {
            let _ = std::fs::remove_file(&helper);
            Err(format!(
                "Windows did not start the update helper (code {}). The update was cancelled and your current installation is unchanged.",
                result as isize
            ))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (installer, version);
        Err("Updates can only be installed in the Windows build.".to_string())
    }
}

/// Helper mode (`--apply-update <pid> <installer> <version> <app exe>`). Runs
/// without a window, waits for the main Deryxen process, runs the silent
/// installer, then starts Deryxen again. Never leaves the user without a
/// running app on failure unless even that start fails; then it shows a
/// message box with the error.
pub fn run_update_helper(parent_pid: u32, installer: &Path, version: &str, app_exe: &Path) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
        };
        if parent_pid != 0 {
            unsafe {
                let parent = OpenProcess(PROCESS_SYNCHRONIZE, 0, parent_pid);
                if !parent.is_null() {
                    // The app closes itself right after it starts this helper.
                    let _ = WaitForSingleObject(parent, 30_000);
                    CloseHandle(parent);
                }
            }
        }
        let log = updates_dir().join("install.log");
        let result = run_installer_and_wait(installer, &log);
        // Prefer the installed app from the uninstall entry; fall back to the
        // path the running app came from.
        let target = installed_exe()
            .filter(|path| path.is_file())
            .unwrap_or_else(|| app_exe.to_path_buf());
        match result {
            Ok(0) => {
                if let Err(err) = launch_exe(&target, "") {
                    show_error(&format!(
                        "Deryxen {version} was installed, but Windows could not start it ({err}). Start Deryxen from the Start menu."
                    ));
                }
            }
            Ok(code) => {
                let text = format!(
                    "The update to Deryxen {version} did not finish (installer exit code {code}). Deryxen was opened again with the installed version. Your settings and history were not changed. Installer log: {}",
                    log.display()
                );
                reopen_with_error(&target, &text);
            }
            Err(err) => {
                let text = format!(
                    "The update to Deryxen {version} could not be installed: {err} Deryxen was opened again with the installed version. Your settings and history were not changed."
                );
                reopen_with_error(&target, &text);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (parent_pid, installer, version, app_exe);
    }
}

#[cfg(windows)]
fn updates_dir() -> PathBuf {
    std::env::temp_dir().join("Deryxen").join("updates")
}

#[cfg(windows)]
fn reopen_with_error(target: &Path, text: &str) {
    if target.is_file() {
        let arg = format!("--update-failed \"{text}\"");
        if launch_exe(target, &arg).is_err() {
            show_error(text);
        }
    } else {
        show_error(text);
    }
}

#[cfg(windows)]
fn launch_exe(exe: &Path, extra_args: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb = wide("open");
    let file = wide(&exe.to_string_lossy());
    let args = if extra_args.is_empty() {
        None
    } else {
        Some(wide(extra_args))
    };
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            args.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(format!("Windows returned code {}.", result as isize))
    }
}

/// Run the Inno Setup installer silently and wait for its exit code.
/// 0 means success. A timeout leaves the installer alone instead of killing it
/// in the middle of replacing files.
#[cfg(windows)]
fn run_installer_and_wait(installer: &Path, log: &Path) -> Result<u32, String> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, GetExitCodeProcess, WaitForSingleObject, CREATE_NO_WINDOW,
        PROCESS_INFORMATION, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
    if let Some(parent) = log.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let exe_w = wide(&installer.to_string_lossy());
    let command = format!(
        "\"{}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /FORCECLOSEAPPLICATIONS /LOG=\"{}\"",
        installer.display(),
        log.display()
    );
    let mut command_w = wide(&command);
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        lpReserved: std::ptr::null_mut(),
        lpDesktop: std::ptr::null_mut(),
        lpTitle: std::ptr::null_mut(),
        dwX: 0,
        dwY: 0,
        dwXSize: 0,
        dwYSize: 0,
        dwXCountChars: 0,
        dwYCountChars: 0,
        dwFillAttribute: 0,
        dwFlags: 0,
        wShowWindow: SW_HIDE as u16,
        cbReserved2: 0,
        lpReserved2: std::ptr::null_mut(),
        hStdInput: std::ptr::null_mut(),
        hStdOutput: std::ptr::null_mut(),
        hStdError: std::ptr::null_mut(),
    };
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        CreateProcessW(
            exe_w.as_ptr(),
            command_w.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NO_WINDOW,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        )
    };
    if ok == 0 {
        let code = unsafe { GetLastError() };
        return Err(format!(
            "Windows could not start the installer (error {code})."
        ));
    }
    let wait = unsafe { WaitForSingleObject(process.hProcess, 20 * 60 * 1000) };
    if wait == WAIT_TIMEOUT {
        unsafe {
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
        }
        return Err("The installer did not finish within 20 minutes.".to_string());
    }
    let mut exit_code: u32 = 0;
    let got = unsafe { GetExitCodeProcess(process.hProcess, &mut exit_code) };
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    if got == 0 {
        return Err("Windows could not read the installer result.".to_string());
    }
    Ok(exit_code)
}

/// Installed Deryxen.exe from the Inno Setup uninstall entry, when present.
#[cfg(windows)]
fn installed_exe() -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };
    let subkey = wide(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{7E2B4A0F-2F4C-4C4E-9E57-2F0F1B8E5D21}_is1",
    );
    let value = wide("InstallLocation");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buffer = [0u16; 1024];
        let mut size = (buffer.len() * 2) as u32;
        let result = unsafe {
            RegGetValueW(
                root,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr() as *mut std::ffi::c_void,
                &mut size,
            )
        };
        if result == ERROR_SUCCESS && size > 2 {
            let len = (size as usize / 2).saturating_sub(1).min(buffer.len());
            let dir = String::from_utf16_lossy(&buffer[..len]);
            let dir = dir.trim_end_matches('\0').trim();
            if !dir.is_empty() {
                let exe = Path::new(dir).join("Deryxen.exe");
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn show_error(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let text_w = wide(text);
    let title = wide("Deryxen update");
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text_w.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn download_update_windows(
    release: &ReleaseInfo,
    progress: &mut dyn FnMut(DownloadEvent),
) -> Result<PathBuf, String> {
    use deryxen_core::update::{self, Sha256};
    use std::io::Write;

    let arch = arch_key();
    let expected_name = update::installer_asset_name(arch, &release.version.to_string())
        .ok_or_else(|| "Deryxen has no installer for this architecture.".to_string())?;
    if release.installer.name != expected_name {
        return Err(format!(
            "The release file {} does not match this PC's architecture.",
            release.installer.name
        ));
    }
    if release.installer.download_url.starts_with("http://") {
        return Err("Deryxen only downloads updates over HTTPS.".to_string());
    }

    // Read the checksum file when the release has one. A missing checksum file
    // is fine only when GitHub reports the file digest itself.
    let checksum_name = update::checksum_asset_name(arch);
    let checksum_text = match &release.checksums {
        Some(asset) => http_get(&asset.download_url, 64 * 1024, 30)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok()),
        None => None,
    };
    let expected = update::expected_sha256(
        release.installer.sha256.as_deref(),
        checksum_name.as_deref(),
        checksum_text.as_deref(),
    )?;

    let dir = std::env::temp_dir().join("Deryxen").join("updates");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("The update folder could not be created ({e})."))?;
    let dest = dir.join(&expected_name);
    let part = dir.join(format!("{expected_name}.part"));
    let _ = std::fs::remove_file(&part);
    let _ = std::fs::remove_file(&dest);

    let total = release.installer.size;
    let mut file = std::fs::File::create(&part)
        .map_err(|e| format!("The update file could not be created ({e})."))?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut last_reported: u64 = 0;
    let mut io_error: Option<String> = None;

    let stream_result = http_stream(
        &release.installer.download_url,
        MAX_INSTALLER_BYTES,
        180,
        &mut |chunk| {
            if let Err(e) = file.write_all(chunk) {
                io_error = Some(e.to_string());
                return Err("The update file could not be written to disk.".to_string());
            }
            hasher.update(chunk);
            received += chunk.len() as u64;
            // Report often enough for a smooth bar without flooding the UI.
            if received - last_reported >= 64 * 1024 || (total > 0 && received >= total) {
                last_reported = received;
                progress(DownloadEvent::Progress {
                    received,
                    total: if total > 0 { total } else { received },
                });
            }
            Ok(())
        },
    );
    drop(file);

    if let Err(err) = stream_result {
        let _ = std::fs::remove_file(&part);
        let detail = match io_error {
            Some(io) => format!("{err} ({io})"),
            None => err,
        };
        return Err(detail);
    }
    if total > 0 && received != total {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "The downloaded update file is incomplete ({received} of {total} bytes)."
        ));
    }
    progress(DownloadEvent::Verifying);
    let actual = hasher.hex();
    if !actual.eq_ignore_ascii_case(&expected) {
        let _ = std::fs::remove_file(&part);
        return Err(
            "The downloaded update file did not pass its SHA-256 integrity check, so it was deleted and will not be run."
                .to_string(),
        );
    }
    std::fs::rename(&part, &dest)
        .map_err(|e| format!("The verified update file could not be saved ({e})."))?;
    Ok(dest)
}

/// Minimal HTTPS GET. Returns an error with a readable reason on failure.
#[cfg(windows)]
fn http_get(url: &str, max_bytes: usize, timeout_secs: u32) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    http_stream(url, max_bytes, timeout_secs, &mut |chunk| {
        out.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(out)
}

/// Minimal HTTPS streamed GET using WinHTTP. Redirects are followed by WinHTTP
/// (HTTPS to HTTP downgrades are refused). Only port 443 and https URLs work.
#[cfg(windows)]
fn http_stream(
    url: &str,
    max_bytes: usize,
    timeout_secs: u32,
    on_chunk: &mut dyn FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Deryxen only downloads updates over HTTPS.".to_string())?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains('\\') || host.contains(' ') {
        return Err("The update address was not valid.".to_string());
    }

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    fn last_error(prefix: &str) -> String {
        unsafe { format!("{prefix} (error {}).", GetLastError()) }
    }

    unsafe {
        let agent = wide(&format!("Deryxen/{}", deryxen_core::VERSION));
        let mut raw_session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if raw_session.is_null() {
            raw_session = WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            );
        }
        if raw_session.is_null() {
            return Err(last_error("Windows could not start an HTTPS connection"));
        }
        let session = Handle(raw_session);
        let t = (timeout_secs.min(600) as i32) * 1000;
        let _ = WinHttpSetTimeouts(session.0, t / 2, t / 2, t, t);

        let host_w = wide(host);
        let raw_connect =
            WinHttpConnect(session.0, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0);
        if raw_connect.is_null() {
            return Err(last_error("Deryxen could not connect to the update server"));
        }
        let connect = Handle(raw_connect);

        let verb = wide("GET");
        let path_w = wide(path);
        let raw_request = WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if raw_request.is_null() {
            return Err(last_error("Windows could not create the update request"));
        }
        let request = Handle(raw_request);

        let headers = "Accept: application/vnd.github+json\r\nAccept: application/octet-stream\r\nUser-Agent: Deryxen\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
        let headers_w = wide(headers);
        if WinHttpSendRequest(
            request.0,
            headers_w.as_ptr(),
            (headers_w.len() - 1) as u32,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
        {
            return Err(last_error("Deryxen could not send the update request"));
        }
        if WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0 {
            return Err(last_error("The update server did not answer"));
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut u32 as *mut c_void,
            &mut status_len,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(last_error("The update server answer could not be read"));
        }
        match status {
            200 => {}
            404 => return Err("No stable release is published for this project yet.".to_string()),
            403 | 429 => {
                return Err(
                    "GitHub refused the request for now (rate limit). Try again later.".to_string(),
                )
            }
            other => return Err(format!("The update server answered with HTTP {other}.")),
        }

        let mut total: usize = 0;
        loop {
            let mut available: u32 = 0;
            if WinHttpQueryDataAvailable(request.0, &mut available) == 0 {
                return Err(last_error("The update download stopped"));
            }
            if available == 0 {
                break;
            }
            let to_read = available.min(64 * 1024);
            let mut buffer = vec![0u8; to_read as usize];
            let mut read: u32 = 0;
            if WinHttpReadData(
                request.0,
                buffer.as_mut_ptr() as *mut c_void,
                to_read,
                &mut read,
            ) == 0
            {
                return Err(last_error("The update download stopped"));
            }
            if read == 0 {
                break;
            }
            total += read as usize;
            if total > max_bytes {
                return Err("The download was larger than expected and was stopped.".to_string());
            }
            on_chunk(&buffer[..read as usize])?;
        }
    }
    Ok(())
}
