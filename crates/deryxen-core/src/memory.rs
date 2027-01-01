//! Physical memory statistics and the native memory cleaner.
//!
//! On Windows the cleaner uses documented and well-known native APIs:
//! - `NtSetSystemInformation(SystemMemoryListInformation=80, cmd)` for
//!   modified page list, standby list and low-priority standby list.
//! - `NtSetSystemInformation(SystemCombinePhysicalMemoryInformation=130)` for
//!   page combining.
//! - `SetSystemFileCacheSize(-1, -1, 0)` for the system file cache working set.
//! - `EmptyWorkingSet` for each non-excluded user process.
//!
//! Cleaning needs administrator rights (SeProfileSingleProcessPrivilege and
//! SeIncreaseQuotaPrivilege). On other platforms every function is a safe stub.

use crate::settings::CleanAreas;
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanArea {
    CombinedPageList,
    ModifiedPageList,
    ProcessesWorkingSet,
    SystemWorkingSet,
    StandbyList,
    StandbyListLowPriority,
}

impl CleanArea {
    pub const ALL: [CleanArea; 6] = [
        CleanArea::CombinedPageList,
        CleanArea::ModifiedPageList,
        CleanArea::ProcessesWorkingSet,
        CleanArea::SystemWorkingSet,
        CleanArea::StandbyList,
        CleanArea::StandbyListLowPriority,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CleanArea::CombinedPageList => "Combined Page List",
            CleanArea::ModifiedPageList => "Modified Page List",
            CleanArea::ProcessesWorkingSet => "Processes Working Set",
            CleanArea::SystemWorkingSet => "System File Cache",
            CleanArea::StandbyList => "Standby List",
            CleanArea::StandbyListLowPriority => "Standby List (Low Priority)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            CleanArea::CombinedPageList => {
                "Asks Windows to combine identical physical pages. Uses memory combining, class 130."
            }
            CleanArea::ModifiedPageList => {
                "Writes unsaved pages to disk so they can move to the standby list."
            }
            CleanArea::ProcessesWorkingSet => {
                "Trims unused pages from user processes. Excluded processes are skipped."
            }
            CleanArea::SystemWorkingSet => {
                "Flushes the system file cache working set back to the standby list."
            }
            CleanArea::StandbyList => {
                "Purges the whole standby list. Aggressive: apps must read cached data again."
            }
            CleanArea::StandbyListLowPriority => {
                "Purges only priority-0 standby pages. The gentlest cache trim."
            }
        }
    }

    pub fn risk(self) -> &'static str {
        match self {
            CleanArea::CombinedPageList => "Safe",
            CleanArea::ModifiedPageList => "Safe",
            CleanArea::ProcessesWorkingSet => "Moderate",
            CleanArea::SystemWorkingSet => "Moderate",
            CleanArea::StandbyList => "Aggressive",
            CleanArea::StandbyListLowPriority => "Gentle",
        }
    }

    pub fn is_enabled(self, areas: &CleanAreas) -> bool {
        match self {
            CleanArea::CombinedPageList => areas.combined_page_list,
            CleanArea::ModifiedPageList => areas.modified_page_list,
            CleanArea::ProcessesWorkingSet => areas.processes_working_set,
            CleanArea::SystemWorkingSet => areas.system_working_set,
            CleanArea::StandbyList => areas.standby_list,
            CleanArea::StandbyListLowPriority => areas.standby_list_low_priority,
        }
    }

    pub fn enabled_list(areas: &CleanAreas) -> Vec<CleanArea> {
        CleanArea::ALL
            .iter()
            .copied()
            .filter(|a| a.is_enabled(areas))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryStats {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub used_percent: f32,
    /// Commit charge in use.
    pub commit_used_bytes: u64,
    /// Commit limit (RAM plus page file).
    pub commit_limit_bytes: u64,
    pub system_cache_bytes: u64,
    pub process_count: u32,
}

impl MemoryStats {
    pub fn free_percent(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.available_bytes as f64 / self.total_bytes as f64 * 100.0) as f32
        }
    }

    /// Used physical memory as a whole percentage. Used memory is always
    /// total minus available physical memory.
    pub fn used_percent_rounded(&self) -> u8 {
        if self.total_bytes == 0 {
            0
        } else {
            self.used_percent.clamp(0.0, 100.0).round() as u8
        }
    }

    /// Available physical memory as a whole percentage, derived from the used
    /// percentage so that both values always add up to 100%.
    pub fn available_percent_rounded(&self) -> u8 {
        if self.total_bytes == 0 {
            0
        } else {
            100u8.saturating_sub(self.used_percent_rounded())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AreaResult {
    pub area: CleanArea,
    pub ok: bool,
    /// True when the area had nothing to do (for example, no priority-0 pages
    /// were present when the low-priority standby purge ran).
    #[serde(default)]
    pub skipped: bool,
    pub freed_bytes: u64,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CleanReport {
    pub requested_at: i64,
    pub duration_ms: u64,
    pub before: MemoryStats,
    pub after: MemoryStats,
    /// Available physical memory gained by the operation. Never negative.
    pub freed_bytes: u64,
    pub areas: Vec<AreaResult>,
    pub trigger: String,
    pub elevated: bool,
    pub ok: bool,
    pub summary: String,
}

impl CleanReport {
    /// Text for the `areas` column in history.
    pub fn areas_label(&self) -> String {
        self.areas
            .iter()
            .map(|a| a.area.label().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Areas that completed.
    pub fn succeeded_count(&self) -> usize {
        self.areas.iter().filter(|a| a.ok).count()
    }

    /// Areas that were skipped because there was nothing to clean.
    pub fn skipped_count(&self) -> usize {
        self.areas.iter().filter(|a| a.skipped).count()
    }

    /// Areas that failed. A skipped area is not a failure.
    pub fn failed_count(&self) -> usize {
        self.areas.iter().filter(|a| !a.ok && !a.skipped).count()
    }
}

/// Live updates emitted while an optimization is running.
#[derive(Clone, Debug, PartialEq)]
pub enum CleanUpdate {
    Started {
        before: MemoryStats,
        elevated: bool,
        areas: Vec<CleanArea>,
    },
    Area(AreaResult),
}

/// Read real physical memory from `/proc/meminfo` on Linux. Used memory is
/// total minus `MemAvailable`, the same definition as Windows available
/// physical memory (it includes reclaimable cache, not only free pages).
#[cfg(target_os = "linux")]
pub fn memory_stats() -> MemoryStats {
    let Ok(text) = std::fs::read_to_string("/proc/meminfo") else {
        return MemoryStats::default();
    };
    parse_meminfo(&text)
}

/// Parse `MemTotal` and `MemAvailable` (in kB) from `/proc/meminfo` text.
#[cfg(target_os = "linux")]
fn parse_meminfo(text: &str) -> MemoryStats {
    let field = |name: &str| -> Option<u64> {
        text.lines().find_map(|line| {
            let mut parts = line.split_whitespace();
            if parts.next()? != name {
                return None;
            }
            parts.next()?.parse::<u64>().ok()
        })
    };
    let total = field("MemTotal:").unwrap_or(0) * 1024;
    let available = field("MemAvailable:")
        .or_else(|| field("MemFree:"))
        .unwrap_or(0)
        * 1024;
    if total == 0 {
        return MemoryStats::default();
    }
    let available = available.min(total);
    let used = total.saturating_sub(available);
    MemoryStats {
        total_bytes: total,
        available_bytes: available,
        used_bytes: used,
        used_percent: (used as f64 / total as f64 * 100.0) as f32,
        ..Default::default()
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn memory_stats() -> MemoryStats {
    MemoryStats::default()
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}

#[cfg(not(windows))]
pub fn clean_memory(areas: &CleanAreas, exclusions: &[String], trigger: &str) -> CleanReport {
    clean_memory_with_progress(areas, exclusions, trigger, |_| {})
}

#[cfg(not(windows))]
pub fn clean_memory_with_progress(
    areas: &CleanAreas,
    _exclusions: &[String],
    trigger: &str,
    mut progress: impl FnMut(CleanUpdate),
) -> CleanReport {
    let now = Utc::now().timestamp();
    let list = CleanArea::enabled_list(areas);
    progress(CleanUpdate::Started {
        before: MemoryStats::default(),
        elevated: false,
        areas: list.clone(),
    });
    let results: Vec<AreaResult> = if list.is_empty() {
        Vec::new()
    } else {
        let result = AreaResult {
            area: list[0],
            ok: false,
            skipped: false,
            freed_bytes: 0,
            detail: "Memory cleaning is only available on Windows.".to_string(),
        };
        progress(CleanUpdate::Area(result.clone()));
        vec![result]
    };
    CleanReport {
        requested_at: now,
        duration_ms: 0,
        before: MemoryStats::default(),
        after: MemoryStats::default(),
        freed_bytes: 0,
        areas: results,
        trigger: trigger.to_string(),
        elevated: false,
        ok: false,
        summary: "Memory cleaning is only available on Windows.".to_string(),
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::settings::is_excluded;
    use std::ffi::c_void;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_NOT_ALL_ASSIGNED, HANDLE, LUID,
    };
    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, GetTokenInformation, LookupPrivilegeValueW, TokenElevation,
        LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION,
        TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LoadLibraryW,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        EmptyWorkingSet, EnumProcesses, GetPerformanceInfo, PERFORMANCE_INFORMATION,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
        QueryFullProcessImageNameW, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA,
    };

    const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;
    const SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION: u32 = 130;
    const MEMORY_FLUSH_MODIFIED_LIST: u32 = 3;
    const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
    const MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST: u32 = 5;

    #[repr(C)]
    struct MemoryCombineInformationEx {
        event_handle: HANDLE,
        pages_combined: usize,
        flags: u32,
    }

    /// SYSTEM_MEMORY_LIST_INFORMATION (SystemMemoryListInformation = 80).
    /// The page counts tell us whether a purge has anything to release before
    /// asking Windows to do it.
    #[repr(C)]
    #[allow(dead_code)]
    struct SystemMemoryListInformation {
        zero_page_count: usize,
        free_page_count: usize,
        modified_page_count: usize,
        modified_no_write_page_count: usize,
        bad_page_count: usize,
        page_count_by_priority: [usize; 8],
        repurposed_pages_by_priority: [usize; 8],
        modified_page_count_page_file: usize,
    }

    unsafe fn wide(name: &str) -> Vec<u16> {
        name.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn enable_privilege(name: &str) -> bool {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return false;
        }
        let wname = wide(name);
        let mut luid = LUID {
            LowPart: 0,
            HighPart: 0,
        };
        let mut ok = false;
        if LookupPrivilegeValueW(std::ptr::null(), wname.as_ptr(), &mut luid) != 0 {
            let tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            let adjusted =
                AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
            ok = adjusted != 0 && GetLastError() != ERROR_NOT_ALL_ASSIGNED;
        }
        CloseHandle(token);
        ok
    }

    unsafe fn enable_cleaner_privileges() -> bool {
        let a = enable_privilege("SeProfileSingleProcessPrivilege");
        let b = enable_privilege("SeIncreaseQuotaPrivilege");
        let _ = enable_privilege("SeDebugPrivilege");
        a || b
    }

    unsafe fn nt_set_system_information(class: u32, buffer: *const c_void, len: u32) -> i32 {
        let module = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        if module.is_null() {
            return i32::MIN;
        }
        let Some(proc) = GetProcAddress(module, c"NtSetSystemInformation".as_ptr() as *const u8)
        else {
            return i32::MIN;
        };
        let func: unsafe extern "system" fn(u32, *const c_void, u32) -> i32 =
            std::mem::transmute(proc);
        func(class, buffer, len)
    }

    unsafe fn memory_list_command(command: u32) -> i32 {
        nt_set_system_information(
            SYSTEM_MEMORY_LIST_INFORMATION,
            &command as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        )
    }

    /// Read current memory list page counts. Returns None when the query is
    /// unavailable so callers can fall back to asking Windows directly.
    unsafe fn memory_list_counts() -> Option<SystemMemoryListInformation> {
        let module = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        if module.is_null() {
            return None;
        }
        let proc = GetProcAddress(module, c"NtQuerySystemInformation".as_ptr() as *const u8)?;
        let func: unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32 =
            std::mem::transmute(proc);
        let mut info: SystemMemoryListInformation = std::mem::zeroed();
        let mut returned = 0u32;
        let status = func(
            SYSTEM_MEMORY_LIST_INFORMATION,
            &mut info as *mut _ as *mut c_void,
            std::mem::size_of::<SystemMemoryListInformation>() as u32,
            &mut returned,
        );
        (status >= 0).then_some(info)
    }

    /// Ask the kernel to combine identical physical pages. Returns the number of pages combined.
    unsafe fn combine_pages() -> (i32, usize) {
        let info = MemoryCombineInformationEx {
            event_handle: std::ptr::null_mut(),
            pages_combined: 0,
            flags: 0,
        };
        let status = nt_set_system_information(
            SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION,
            &info as *const _ as *const c_void,
            std::mem::size_of::<MemoryCombineInformationEx>() as u32,
        );
        (status, info.pages_combined)
    }

    unsafe fn trim_system_file_cache() -> (bool, u32) {
        let module = LoadLibraryW(wide("kernel32.dll").as_ptr());
        if module.is_null() {
            return (false, 0);
        }
        let Some(proc) = GetProcAddress(module, c"SetSystemFileCacheSize".as_ptr() as *const u8)
        else {
            return (false, 0);
        };
        let func: unsafe extern "system" fn(usize, usize, u32) -> i32 = std::mem::transmute(proc);
        // (SIZE_T)-1 for both limits flushes the cache working set.
        let ok = func(usize::MAX, usize::MAX, 0);
        (ok != 0, GetLastError())
    }

    fn nt_failure(status: i32) -> String {
        if status as u32 == 0xC000_0022 {
            "Windows refused the request (0xC0000022)".to_string()
        } else {
            format!("Windows returned NTSTATUS 0x{:08X}", status as u32)
        }
    }

    /// Trim working sets of all accessible, non-excluded processes.
    /// Returns (trimmed, skipped, failed).
    unsafe fn trim_process_working_sets(exclusions: &[String]) -> (u32, u32, u32) {
        let mut trimmed = 0u32;
        let mut skipped = 0u32;
        let mut failed = 0u32;
        let me = GetCurrentProcessId();

        let mut capacity = 2048usize;
        let mut pids: Vec<u32> = Vec::new();
        for _ in 0..6 {
            pids.resize(capacity, 0);
            let mut needed = 0u32;
            let bytes = capacity * std::mem::size_of::<u32>();
            if EnumProcesses(pids.as_mut_ptr(), bytes as u32, &mut needed) == 0 {
                break;
            }
            let count = (needed as usize / std::mem::size_of::<u32>()).min(capacity);
            if count < capacity {
                pids.truncate(count);
                break;
            }
            capacity *= 2;
        }
        if pids.is_empty() {
            return (0, 0, 0);
        }

        let mut name_buf = [0u16; 1024];
        for pid in pids {
            if pid == 0 || pid == me {
                continue;
            }
            let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, 0, pid);
            if handle.is_null() {
                failed += 1;
                continue;
            }
            let mut len = name_buf.len() as u32;
            let have_name =
                QueryFullProcessImageNameW(handle, 0, name_buf.as_mut_ptr(), &mut len) != 0;
            if have_name {
                let full = String::from_utf16_lossy(&name_buf[..len as usize]);
                let file = full.rsplit(['\\', '/']).next().unwrap_or(&full);
                if is_excluded(file, exclusions) {
                    skipped += 1;
                    CloseHandle(handle);
                    continue;
                }
            }
            if EmptyWorkingSet(handle) != 0 {
                trimmed += 1;
            } else {
                failed += 1;
            }
            CloseHandle(handle);
        }
        (trimmed, skipped, failed)
    }

    fn completed(area: CleanArea, detail: String) -> AreaResult {
        AreaResult {
            area,
            ok: true,
            skipped: false,
            freed_bytes: 0,
            detail,
        }
    }

    fn skipped(area: CleanArea, detail: &str) -> AreaResult {
        AreaResult {
            area,
            ok: false,
            skipped: true,
            freed_bytes: 0,
            detail: detail.to_string(),
        }
    }

    fn failed(area: CleanArea, detail: String) -> AreaResult {
        AreaResult {
            area,
            ok: false,
            skipped: false,
            freed_bytes: 0,
            detail,
        }
    }

    fn run_area(area: CleanArea, exclusions: &[String]) -> AreaResult {
        unsafe {
            match area {
                CleanArea::CombinedPageList => {
                    let (status, _pages) = combine_pages();
                    if status >= 0 {
                        completed(area, "Memory combining requested, class 130".to_string())
                    } else {
                        failed(area, nt_failure(status))
                    }
                }
                CleanArea::ModifiedPageList => {
                    let modified_pages = memory_list_counts().map(|c| {
                        c.modified_page_count
                            .saturating_add(c.modified_no_write_page_count)
                    });
                    if modified_pages == Some(0) {
                        return skipped(area, "No modified pages to flush");
                    }
                    let status = memory_list_command(MEMORY_FLUSH_MODIFIED_LIST);
                    if status >= 0 {
                        let detail = match modified_pages {
                            Some(pages) => format!("Flushed {pages} modified pages to disk"),
                            None => "Modified page list flush requested".to_string(),
                        };
                        completed(area, detail)
                    } else {
                        failed(area, nt_failure(status))
                    }
                }
                CleanArea::ProcessesWorkingSet => {
                    let (trimmed, skipped_count, failed_count) =
                        trim_process_working_sets(exclusions);
                    if trimmed == 0 && failed_count == 0 {
                        let detail = if skipped_count > 0 {
                            format!(
                                "No accessible processes to trim, skipped {skipped_count} excluded"
                            )
                        } else {
                            "No running processes to trim".to_string()
                        };
                        return skipped(area, &detail);
                    }
                    if trimmed == 0 {
                        return failed(
                            area,
                            format!(
                                "Could not trim any process ({failed_count} inaccessible, {skipped_count} excluded)"
                            ),
                        );
                    }
                    let mut detail =
                        format!("Trimmed {trimmed} processes, skipped {skipped_count} excluded");
                    if failed_count > 0 {
                        detail.push_str(&format!(", {failed_count} inaccessible"));
                    }
                    completed(area, detail)
                }
                CleanArea::SystemWorkingSet => {
                    let (ok, err) = trim_system_file_cache();
                    if ok {
                        completed(area, "System file cache working set flushed".to_string())
                    } else if err == 5 {
                        failed(area, "Windows refused the request (0xC0000022)".to_string())
                    } else {
                        failed(
                            area,
                            format!("Could not flush the system file cache (Windows error {err})"),
                        )
                    }
                }
                CleanArea::StandbyList => {
                    let pages = memory_list_counts().map(|c| {
                        c.page_count_by_priority
                            .iter()
                            .fold(0usize, |sum, pages| sum.saturating_add(*pages))
                    });
                    if pages == Some(0) {
                        return skipped(area, "No standby pages to purge");
                    }
                    let status = memory_list_command(MEMORY_PURGE_STANDBY_LIST);
                    if status >= 0 {
                        let detail = match pages {
                            Some(pages) => format!("Purged {pages} standby pages"),
                            None => "Standby list purge requested".to_string(),
                        };
                        completed(area, detail)
                    } else {
                        failed(area, nt_failure(status))
                    }
                }
                CleanArea::StandbyListLowPriority => {
                    let pages = memory_list_counts().map(|c| c.page_count_by_priority[0]);
                    if pages == Some(0) {
                        return skipped(area, "No priority-0 pages to purge");
                    }
                    let status = memory_list_command(MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST);
                    if status >= 0 {
                        let detail = match pages {
                            Some(pages) => format!("Purged {pages} low-priority standby pages"),
                            None => "Low-priority standby purge requested".to_string(),
                        };
                        completed(area, detail)
                    } else {
                        failed(area, nt_failure(status))
                    }
                }
            }
        }
    }

    pub fn memory_stats() -> MemoryStats {
        unsafe {
            let mut ms = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..std::mem::zeroed()
            };
            let have_mem = GlobalMemoryStatusEx(&mut ms) != 0;
            let mut perf: PERFORMANCE_INFORMATION = std::mem::zeroed();
            perf.cb = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
            let have_perf = GetPerformanceInfo(&mut perf, perf.cb) != 0;
            let page = if have_perf && perf.PageSize > 0 {
                perf.PageSize as u64
            } else {
                4096
            };
            let total = if have_mem { ms.ullTotalPhys } else { 0 };
            let available = if have_mem { ms.ullAvailPhys } else { 0 };
            let used = total.saturating_sub(available);
            let (commit_used, commit_limit, cache, processes) = if have_perf {
                (
                    perf.CommitTotal as u64 * page,
                    perf.CommitLimit as u64 * page,
                    perf.SystemCache as u64 * page,
                    perf.ProcessCount,
                )
            } else if have_mem {
                (
                    ms.ullTotalPageFile.saturating_sub(ms.ullAvailPageFile),
                    ms.ullTotalPageFile,
                    0,
                    perf.ProcessCount,
                )
            } else {
                (0, 0, 0, 0)
            };
            MemoryStats {
                total_bytes: total,
                available_bytes: available,
                used_bytes: used,
                used_percent: if total > 0 {
                    (used as f64 / total as f64 * 100.0) as f32
                } else {
                    0.0
                },
                commit_used_bytes: commit_used,
                commit_limit_bytes: commit_limit,
                system_cache_bytes: cache,
                process_count: processes,
            }
        }
    }

    pub fn is_elevated() -> bool {
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut returned = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut _ as *mut c_void,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut returned,
            );
            CloseHandle(token);
            ok != 0 && elevation.TokenIsElevated != 0
        }
    }

    pub fn clean_memory(areas: &CleanAreas, exclusions: &[String], trigger: &str) -> CleanReport {
        clean_memory_with_progress(areas, exclusions, trigger, |_| {})
    }

    pub fn clean_memory_with_progress(
        areas: &CleanAreas,
        exclusions: &[String],
        trigger: &str,
        mut progress: impl FnMut(CleanUpdate),
    ) -> CleanReport {
        let started = Instant::now();
        let requested_at = Utc::now().timestamp();
        let before = memory_stats();
        let elevated = is_elevated();
        let list = CleanArea::enabled_list(areas);
        progress(CleanUpdate::Started {
            before,
            elevated,
            areas: list.clone(),
        });

        if list.is_empty() {
            return CleanReport {
                requested_at,
                duration_ms: started.elapsed().as_millis() as u64,
                before,
                after: before,
                freed_bytes: 0,
                areas: Vec::new(),
                trigger: trigger.to_string(),
                elevated,
                ok: false,
                summary:
                    "No memory areas are selected. Select at least one area in Memory Cleaner."
                        .to_string(),
            };
        }

        unsafe {
            enable_cleaner_privileges();
        }

        let mut results = Vec::with_capacity(list.len());
        for area in list {
            let available_before = memory_stats().available_bytes;
            let mut result = run_area(area, exclusions);
            // Give the memory manager a moment to move pages before measuring.
            std::thread::sleep(std::time::Duration::from_millis(180));
            let available_after = memory_stats().available_bytes;
            result.freed_bytes = available_after.saturating_sub(available_before);
            progress(CleanUpdate::Area(result.clone()));
            results.push(result);
        }

        let after = memory_stats();
        let freed = after.available_bytes.saturating_sub(before.available_bytes);
        let succeeded = results.iter().filter(|r| r.ok).count();
        let skipped = results.iter().filter(|r| r.skipped).count();
        let failed = results.iter().filter(|r| !r.ok && !r.skipped).count();
        let ok = succeeded > 0 || failed == 0;
        let summary = if !elevated && !ok {
            "Administrator rights are required. Restart Deryxen as administrator and try again."
                .to_string()
        } else if ok {
            if succeeded == 0 {
                format!(
                    "Nothing to release: {skipped} of {} areas had nothing to clean. Available memory stayed at {}.",
                    results.len(),
                    crate::format::bytes(before.available_bytes)
                )
            } else {
                let mut text = format!("{} of {} areas completed", succeeded, results.len());
                if failed > 0 {
                    text.push_str(&format!(", {failed} failed"));
                }
                if skipped > 0 {
                    text.push_str(&format!(", {skipped} skipped"));
                }
                text.push_str(&format!(
                    ". Available memory changed from {} to {}.",
                    crate::format::bytes(before.available_bytes),
                    crate::format::bytes(after.available_bytes)
                ));
                text
            }
        } else {
            "No area completed. Check the result details below.".to_string()
        };

        CleanReport {
            requested_at,
            duration_ms: started.elapsed().as_millis() as u64,
            before,
            after,
            freed_bytes: freed,
            areas: results,
            trigger: trigger.to_string(),
            elevated,
            ok,
            summary,
        }
    }
}

#[cfg(windows)]
pub use win::{clean_memory, clean_memory_with_progress, is_elevated, memory_stats};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_lists_follow_toggles() {
        let areas = CleanAreas::default();
        let list = CleanArea::enabled_list(&areas);
        assert!(list.contains(&CleanArea::CombinedPageList));
        assert!(list.contains(&CleanArea::StandbyListLowPriority));
        assert!(list.contains(&CleanArea::SystemWorkingSet));
        assert!(list.contains(&CleanArea::ProcessesWorkingSet));
        assert!(!list.contains(&CleanArea::StandbyList));
        assert_eq!(list.len(), areas.count());

        let none = CleanAreas {
            combined_page_list: false,
            modified_page_list: false,
            processes_working_set: false,
            system_working_set: false,
            standby_list: false,
            standby_list_low_priority: false,
        };
        assert!(!none.any());
        assert!(CleanArea::enabled_list(&none).is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_clean_is_a_honest_stub() {
        let report = clean_memory(&CleanAreas::default(), &[], "Manual");
        assert!(!report.ok);
        assert!(!report.elevated);
        assert_eq!(report.freed_bytes, 0);
        assert!(report.summary.contains("only available on Windows"));
    }

    #[test]
    fn free_percent_handles_zero_total() {
        let s = MemoryStats::default();
        assert_eq!(s.free_percent(), 0.0);
        let s = MemoryStats {
            total_bytes: 1000,
            available_bytes: 250,
            ..Default::default()
        };
        assert!((s.free_percent() - 25.0).abs() < 0.01);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn meminfo_uses_available_not_free() {
        let text = "MemTotal:        8192000 kB\nMemFree:         1024000 kB\nMemAvailable:    2516582 kB\n";
        let s = parse_meminfo(text);
        assert_eq!(s.total_bytes, 8192000 * 1024);
        assert_eq!(s.available_bytes, 2516582 * 1024);
        assert_eq!(s.used_bytes, s.total_bytes - s.available_bytes);
        assert!(s.used_percent > 69.0 && s.used_percent < 70.0);
    }
}
