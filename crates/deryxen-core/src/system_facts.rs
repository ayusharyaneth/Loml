//! Small live system facts shown on the Overview dashboard: operating system
//! name and CPU details. Every value is read from the system; unknown values
//! stay `None` and are never invented.

/// CPU facts for the Overview header line, for example `3.1 GHz · 8 cores`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CpuFacts {
    /// Nominal clock speed in GHz, when the system reports it.
    pub ghz: Option<f32>,
    /// Logical processor count, when the system reports it.
    pub cores: Option<u32>,
}

/// Operating system name, for example `Windows 11 Pro 24H2`.
pub fn os_name() -> String {
    #[cfg(windows)]
    {
        const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let product = read_reg_string(KEY, "ProductName");
        let display = read_reg_string(KEY, "DisplayVersion");
        let build =
            read_reg_string(KEY, "CurrentBuildNumber").and_then(|s| s.trim().parse::<u32>().ok());
        if let Some(product) = product {
            // Windows 11 keeps the "Windows 10" product name in the registry.
            let product = if build.is_some_and(|b| b >= 22000) && product.starts_with("Windows 10")
            {
                product.replacen("Windows 10", "Windows 11", 1)
            } else {
                product
            };
            return match display {
                Some(d) if !d.trim().is_empty() => format!("{} {}", product, d.trim()),
                _ => product,
            };
        }
        "Windows".to_string()
    }
    #[cfg(not(windows))]
    {
        std::env::consts::OS.to_string()
    }
}

/// Windows build number and update revision, for example `26100.2605`.
/// Returns `None` when the value is not readable or the OS is not Windows.
pub fn windows_build() -> Option<String> {
    #[cfg(windows)]
    {
        const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let build = read_reg_string(KEY, "CurrentBuildNumber")?;
        let build = build.trim();
        if build.is_empty() {
            return None;
        }
        return match read_reg_dword(KEY, "UBR") {
            Some(ubr) => Some(format!("{build}.{ubr}")),
            None => Some(build.to_string()),
        };
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Read the current CPU speed and logical core count.
pub fn cpu_facts() -> CpuFacts {
    let cores = std::thread::available_parallelism()
        .ok()
        .map(|n| n.get() as u32);
    #[cfg(windows)]
    let ghz = read_reg_dword(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "~MHz")
        .filter(|mhz| *mhz > 0)
        .map(|mhz| mhz as f32 / 1000.0);
    #[cfg(not(windows))]
    let ghz = None;
    CpuFacts { ghz, cores }
}

#[cfg(windows)]
fn read_reg_string(subkey: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let subkey: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buffer = vec![0u16; 512];
    let mut size = (buffer.len() * 2) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr() as *mut std::ffi::c_void,
            &mut size,
        )
    };
    if result != ERROR_SUCCESS || size <= 2 {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1).min(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..len]);
    let text = text.trim_matches('\0').trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

#[cfg(windows)]
fn read_reg_dword(subkey: &str, value: &str) -> Option<u32> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD,
    };
    let subkey: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut std::ffi::c_void,
            &mut size,
        )
    };
    if result == ERROR_SUCCESS {
        Some(data)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_name_is_never_empty() {
        assert!(!os_name().trim().is_empty());
    }

    #[test]
    fn windows_build_is_formatted_when_present() {
        if let Some(build) = windows_build() {
            assert!(!build.trim().is_empty());
            assert!(build.chars().all(|c| c.is_ascii_digit() || c == '.'));
        }
    }

    #[test]
    fn cpu_facts_are_in_sane_ranges() {
        let facts = cpu_facts();
        if let Some(ghz) = facts.ghz {
            assert!((0.1..=10.0).contains(&ghz));
        }
        if let Some(cores) = facts.cores {
            assert!(cores >= 1);
        }
    }
}
