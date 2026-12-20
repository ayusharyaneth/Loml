//! Top processes by working set.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
    pub working_set_bytes: u64,
}

/// Return up to `limit` processes with the largest working sets, largest first.
pub fn top_processes(limit: usize) -> Vec<ProcessInfo> {
    #[cfg(windows)]
    {
        imp::top_processes(limit)
    }
    #[cfg(not(windows))]
    {
        let _ = limit;
        Vec::new()
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::ProcessStatus::{
        EnumProcesses, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    pub fn top_processes(limit: usize) -> Vec<ProcessInfo> {
        if limit == 0 {
            return Vec::new();
        }
        let mut result = Vec::new();
        unsafe {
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
            let mut name_buf = [0u16; 1024];
            for pid in pids {
                if pid == 0 || pid == 4 {
                    continue;
                }
                let handle: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if handle.is_null() {
                    continue;
                }
                let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                let ok = GetProcessMemoryInfo(handle, &mut counters, counters.cb);
                if ok == 0 || counters.WorkingSetSize == 0 {
                    CloseHandle(handle);
                    continue;
                }
                let mut len = name_buf.len() as u32;
                let have_name =
                    QueryFullProcessImageNameW(handle, 0, name_buf.as_mut_ptr(), &mut len) != 0;
                let path = if have_name {
                    Some(String::from_utf16_lossy(&name_buf[..len as usize]))
                } else {
                    None
                };
                let name = path
                    .as_deref()
                    .and_then(|p| p.rsplit(['\\', '/']).next())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("PID {pid}"));
                result.push(ProcessInfo {
                    pid,
                    name,
                    path,
                    working_set_bytes: counters.WorkingSetSize as u64,
                });
                CloseHandle(handle);
            }
        }
        result.sort_by(|a, b| b.working_set_bytes.cmp(&a.working_set_bytes));
        result.truncate(limit);
        result
    }
}
