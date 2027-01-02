//! Native battery reading.
//!
//! Layered sources (real data only):
//! 1. `GetSystemPowerStatus` for charge, AC state, charging flag and time left.
//! 2. `CallNtPowerInformation(SystemBatteryState)` for present/charging/discharging,
//!    capacities and rate.
//! 3. SetupAPI battery device interface with `IOCTL_BATTERY_QUERY_INFORMATION` for
//!    design capacity, full-charge capacity, cycle count, chemistry and names.
//! 4. PowerShell `Get-CimInstance Win32_Battery` only to fill fields that are still
//!    missing after steps 1-3.
//!
//! Any unknown value stays `None`. A non-Windows build reports no battery, which the
//! UI displays as "Unavailable".

use super::battery::BatterySnapshot;
use chrono::Utc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatteryDetails {
    pub design_capacity_mwh: Option<u32>,
    pub full_charge_capacity_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
    pub chemistry: Option<String>,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    /// True when a real battery device was found.
    pub battery_found: bool,
    /// True when at least one field came from the WMI fallback.
    pub used_wmi: bool,
}

/// Cached device details. Call once at monitor start, then pass to `read_battery_snapshot`.
pub fn read_battery_details() -> BatteryDetails {
    #[cfg(windows)]
    {
        imp::read_details()
    }
    #[cfg(not(windows))]
    {
        BatteryDetails::default()
    }
}

/// Read a live snapshot. Uses cached `details` for fields that do not change.
pub fn read_battery_snapshot(details: &BatteryDetails) -> BatterySnapshot {
    #[cfg(windows)]
    {
        imp::read_snapshot(details)
    }
    #[cfg(not(windows))]
    {
        let _ = details;
        BatterySnapshot {
            captured_at: Utc::now().timestamp(),
            ..BatterySnapshot::default()
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::battery::{BatterySource, PowerSource};
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    const IOCTL_BATTERY_QUERY_TAG: u32 = 0x0029_4041;
    const IOCTL_BATTERY_QUERY_INFORMATION: u32 = 0x0029_4045;
    const BATTERY_SYSTEM_BATTERY: u32 = 0x8000_0000;

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
    const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const GUID_DEVICE_BATTERY: Guid = Guid {
        data1: 0x7263_1e54,
        data2: 0x78a4,
        data3: 0x11d0,
        data4: [0xbc, 0xf7, 0x00, 0xaa, 0x00, 0xb7, 0xb3, 0x2a],
    };

    #[repr(C)]
    struct SpDeviceInterfaceData {
        cb_size: u32,
        interface_class_guid: Guid,
        flags: u32,
        reserved: usize,
    }

    #[repr(C)]
    struct BatteryQueryInformation {
        battery_tag: u32,
        information_level: u32,
        at_rate: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct BatteryInformation {
        capabilities: u32,
        technology: u8,
        reserved: [u8; 3],
        chemistry: [u8; 4],
        designed_capacity: u32,
        full_charged_capacity: u32,
        default_alert1: u32,
        default_alert2: u32,
        critical_bias: u32,
        cycle_count: u32,
    }

    /// SYSTEM_BATTERY_STATE from powrprof.h.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SystemBatteryState {
        ac_on_line: u8,
        battery_present: u8,
        charging: u8,
        discharging: u8,
        spare1: [u8; 3],
        max_capacity: u32,
        remaining_capacity: u32,
        rate: i32,
        estimated_time: u32,
        default_alert1: u32,
        default_alert2: u32,
        battery_capacity_scale: u32,
        battery_voltage: u32,
        spare2: u32,
    }

    #[link(name = "setupapi")]
    extern "system" {
        fn SetupDiGetClassDevsW(
            class_guid: *const Guid,
            enumerator: *const u16,
            hwnd_parent: *mut c_void,
            flags: u32,
        ) -> *mut c_void;
        fn SetupDiEnumDeviceInterfaces(
            hdev: *mut c_void,
            dev_info: *const c_void,
            interface_class_guid: *const Guid,
            member_index: u32,
            data: *mut SpDeviceInterfaceData,
        ) -> i32;
        fn SetupDiGetDeviceInterfaceDetailW(
            hdev: *mut c_void,
            data: *const SpDeviceInterfaceData,
            detail: *mut c_void,
            detail_size: u32,
            required_size: *mut u32,
            dev_info: *mut c_void,
        ) -> i32;
        fn SetupDiDestroyDeviceInfoList(hdev: *mut c_void) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            file_name: *const u16,
            desired_access: u32,
            share_mode: u32,
            security_attributes: *mut c_void,
            creation_disposition: u32,
            flags_and_attributes: u32,
            template_file: HANDLE,
        ) -> HANDLE;
        fn DeviceIoControl(
            device: HANDLE,
            io_control_code: u32,
            in_buffer: *const c_void,
            in_buffer_size: u32,
            out_buffer: *mut c_void,
            out_buffer_size: u32,
            bytes_returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
    }

    unsafe fn wide(name: &str) -> Vec<u16> {
        name.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn call_nt_power_information(level: i32, out: *mut c_void, out_len: u32) -> i32 {
        let module = GetModuleHandleW(wide("powrprof.dll").as_ptr());
        if module.is_null() {
            return -1;
        }
        let Some(proc) = GetProcAddress(module, c"CallNtPowerInformation".as_ptr() as *const u8)
        else {
            return -1;
        };
        let func: unsafe extern "system" fn(i32, *const c_void, u32, *mut c_void, u32) -> i32 =
            std::mem::transmute(proc);
        func(level, std::ptr::null(), 0, out, out_len)
    }

    unsafe fn read_system_battery_state() -> Option<SystemBatteryState> {
        let mut state = SystemBatteryState::default();
        let status = call_nt_power_information(
            5, // SystemBatteryState
            &mut state as *mut _ as *mut c_void,
            size_of::<SystemBatteryState>() as u32,
        );
        if status >= 0 {
            Some(state)
        } else {
            None
        }
    }

    unsafe fn query_info(handle: HANDLE, tag: u32, level: u32) -> Option<Vec<u8>> {
        let query = BatteryQueryInformation {
            battery_tag: tag,
            information_level: level,
            at_rate: 0,
        };
        let mut buffer = vec![0u8; 1024];
        let mut returned = 0u32;
        let ok = DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_INFORMATION,
            &query as *const _ as *const c_void,
            size_of::<BatteryQueryInformation>() as u32,
            buffer.as_mut_ptr() as *mut c_void,
            buffer.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        );
        if ok != 0 && returned > 0 {
            buffer.truncate(returned as usize);
            Some(buffer)
        } else {
            None
        }
    }

    fn utf16_string(bytes: &[u8]) -> Option<String> {
        if bytes.len() < 2 {
            return None;
        }
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|u| *u != 0)
            .collect();
        let text = String::from_utf16_lossy(&units).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    fn chemistry_name(bytes: [u8; 4]) -> Option<String> {
        let trimmed: Vec<u8> = bytes.iter().copied().take_while(|b| *b != 0).collect();
        if trimmed.is_empty() {
            return None;
        }
        let raw = String::from_utf8_lossy(&trimmed).trim().to_string();
        if raw.is_empty() {
            None
        } else {
            let pretty = match raw.as_str() {
                "LiP" | "LIP" => "Lithium-ion polymer",
                "LiI" | "LII" | "Li" => "Lithium-ion",
                "NiMH" => "Nickel-metal hydride",
                "NiCd" => "Nickel-cadmium",
                "PbAc" | "PbA" => "Lead-acid",
                "AlAc" => "Alkaline",
                "ZnAr" => "Zinc-air",
                other => other,
            };
            Some(pretty.to_string())
        }
    }

    unsafe fn detail_device_path(
        hdev: *mut c_void,
        interface_data: &SpDeviceInterfaceData,
    ) -> Option<Vec<u16>> {
        let mut required = 0u32;
        let _ = SetupDiGetDeviceInterfaceDetailW(
            hdev,
            interface_data,
            std::ptr::null_mut(),
            0,
            &mut required,
            std::ptr::null_mut(),
        );
        if required < 8 {
            return None;
        }
        let mut buffer = vec![0u8; required as usize];
        // cbSize is 8 on 64-bit Windows and 6 on 32-bit Windows.
        let cb_size: u32 = if size_of::<usize>() == 8 { 8 } else { 6 };
        std::ptr::copy_nonoverlapping(cb_size.to_le_bytes().as_ptr(), buffer.as_mut_ptr(), 4);
        let ok = SetupDiGetDeviceInterfaceDetailW(
            hdev,
            interface_data,
            buffer.as_mut_ptr() as *mut c_void,
            required,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if ok == 0 {
            return None;
        }
        // DevicePath is a null-terminated UTF-16 string at byte offset 4.
        let units: Vec<u16> = buffer[4..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|u| *u != 0)
            .collect();
        if units.is_empty() {
            None
        } else {
            let mut with_nul = units;
            with_nul.push(0);
            Some(with_nul)
        }
    }

    fn read_details_from_devices() -> BatteryDetails {
        let mut details = BatteryDetails::default();
        unsafe {
            let hdev = SetupDiGetClassDevsW(
                &GUID_DEVICE_BATTERY,
                std::ptr::null(),
                std::ptr::null_mut(),
                0x02 | 0x10, // DIGCF_PRESENT | DIGCF_DEVICEINTERFACE
            );
            if hdev.is_null() || hdev == INVALID_HANDLE_VALUE {
                return details;
            }
            let mut found_any = false;
            for index in 0..16u32 {
                let mut iface = SpDeviceInterfaceData {
                    cb_size: size_of::<SpDeviceInterfaceData>() as u32,
                    interface_class_guid: GUID_DEVICE_BATTERY,
                    flags: 0,
                    reserved: 0,
                };
                if SetupDiEnumDeviceInterfaces(
                    hdev,
                    std::ptr::null(),
                    &GUID_DEVICE_BATTERY,
                    index,
                    &mut iface,
                ) == 0
                {
                    break;
                }
                let Some(path) = detail_device_path(hdev, &iface) else {
                    continue;
                };
                let mut handle = CreateFileW(
                    path.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null_mut(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    std::ptr::null_mut(),
                );
                if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                    handle = CreateFileW(
                        path.as_ptr(),
                        GENERIC_READ,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        std::ptr::null_mut(),
                        OPEN_EXISTING,
                        FILE_ATTRIBUTE_NORMAL,
                        std::ptr::null_mut(),
                    );
                }
                if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                    continue;
                }

                // Ask for the battery tag first.
                let timeout: u32 = 5000;
                let mut tag: u32 = 0;
                let mut returned = 0u32;
                let tag_ok = DeviceIoControl(
                    handle,
                    IOCTL_BATTERY_QUERY_TAG,
                    &timeout as *const u32 as *const c_void,
                    size_of::<u32>() as u32,
                    &mut tag as *mut u32 as *mut c_void,
                    size_of::<u32>() as u32,
                    &mut returned,
                    std::ptr::null_mut(),
                );
                if tag_ok == 0 || tag == 0 {
                    CloseHandle(handle);
                    continue;
                }

                let mut is_system = true;
                if let Some(info_bytes) = query_info(handle, tag, 0) {
                    if info_bytes.len() >= size_of::<BatteryInformation>() {
                        let info = std::ptr::read_unaligned(
                            info_bytes.as_ptr() as *const BatteryInformation
                        );
                        is_system = info.capabilities & BATTERY_SYSTEM_BATTERY != 0;
                        if info.designed_capacity > 0 {
                            details.design_capacity_mwh = Some(info.designed_capacity);
                        }
                        if info.full_charged_capacity > 0 {
                            details.full_charge_capacity_mwh = Some(info.full_charged_capacity);
                        }
                        if info.cycle_count > 0 {
                            details.cycle_count = Some(info.cycle_count);
                        }
                        if details.chemistry.is_none() {
                            details.chemistry = chemistry_name(info.chemistry);
                        }
                        found_any = true;
                    }
                }

                if let Some(name_bytes) = query_info(handle, tag, 4) {
                    if details.model.is_none() && is_system {
                        details.model = utf16_string(&name_bytes);
                    }
                }
                if let Some(maker_bytes) = query_info(handle, tag, 6) {
                    if details.manufacturer.is_none() && is_system {
                        details.manufacturer = utf16_string(&maker_bytes);
                    }
                }

                CloseHandle(handle);
                // The first system battery is enough for the dashboard and history.
                if found_any && is_system {
                    details.battery_found = true;
                    break;
                }
            }
            SetupDiDestroyDeviceInfoList(hdev);
            if !details.battery_found && found_any {
                details.battery_found = true;
            }
            details
        }
    }

    /// Fill missing fields from WMI (Win32_Battery) through PowerShell.
    fn fill_from_wmi(details: &mut BatteryDetails) {
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;
        let script = "$b = Get-CimInstance Win32_Battery | Select-Object -First 1; \
            if ($b) { [pscustomobject]@{ Name=$b.Name; Manufacturer=$b.Manufacturer; \
            DesignCapacity=$b.DesignCapacity; FullChargeCapacity=$b.FullChargeCapacity; \
            Chemistry=$b.Chemistry } | ConvertTo-Json -Compress }";
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ]);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let Ok(output) = cmd.output() else { return };
        if !output.status.success() {
            return;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let Ok(json) = serde_json::from_str::<serde_json::Value>(text.trim()) else {
            return;
        };
        let Some(obj) = json.as_object() else { return };
        let mut used = false;
        let str_field = |key: &str| -> Option<String> {
            obj.get(key)
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let num_field = |key: &str| -> Option<u32> {
            obj.get(key).and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0)
            })
        };
        if details.model.is_none() {
            if let Some(v) = str_field("Name") {
                details.model = Some(v);
                used = true;
            }
        }
        if details.manufacturer.is_none() {
            if let Some(v) = str_field("Manufacturer") {
                details.manufacturer = Some(v);
                used = true;
            }
        }
        if details.design_capacity_mwh.is_none() {
            if let Some(v) = num_field("DesignCapacity") {
                details.design_capacity_mwh = Some(v);
                used = true;
            }
        }
        if details.full_charge_capacity_mwh.is_none() {
            if let Some(v) = num_field("FullChargeCapacity") {
                details.full_charge_capacity_mwh = Some(v);
                used = true;
            }
        }
        if details.chemistry.is_none() {
            if let Some(code) = obj.get("Chemistry").and_then(|v| v.as_u64()) {
                let name = match code {
                    3 => Some("Lead-acid"),
                    4 => Some("Nickel-cadmium"),
                    5 => Some("Nickel-metal hydride"),
                    6 => Some("Lithium-ion"),
                    7 => Some("Zinc-air"),
                    8 => Some("Lithium-ion polymer"),
                    _ => None,
                };
                if let Some(name) = name {
                    details.chemistry = Some(name.to_string());
                    used = true;
                }
            }
        }
        if used {
            details.used_wmi = true;
            details.battery_found = true;
        }
    }

    pub fn read_details() -> BatteryDetails {
        let mut details = read_details_from_devices();
        let missing_core = details.design_capacity_mwh.is_none()
            || details.full_charge_capacity_mwh.is_none()
            || details.model.is_none()
            || details.manufacturer.is_none();
        if missing_core {
            fill_from_wmi(&mut details);
        }
        details
    }

    fn clamp_percent(value: i64) -> u8 {
        value.clamp(0, 100) as u8
    }

    pub fn read_snapshot(details: &BatteryDetails) -> BatterySnapshot {
        let captured_at = Utc::now().timestamp();
        let mut snap = BatterySnapshot {
            captured_at,
            designed_capacity_mwh: details.design_capacity_mwh,
            full_capacity_mwh: details.full_charge_capacity_mwh,
            cycle_count: details.cycle_count,
            chemistry: details.chemistry.clone(),
            manufacturer: details.manufacturer.clone(),
            model: details.model.clone(),
            ..BatterySnapshot::default()
        };

        // 1. GetSystemPowerStatus.
        let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        let have_status = unsafe { GetSystemPowerStatus(&mut status) } != 0;
        let mut flag: u8 = 255;
        let mut percent_from_ps: Option<u8> = None;
        if have_status {
            flag = status.BatteryFlag;
            let no_battery = flag & 0x80 != 0;
            if !no_battery && status.BatteryLifePercent <= 100 {
                percent_from_ps = Some(status.BatteryLifePercent);
            }
            snap.power_source = match status.ACLineStatus {
                0 => PowerSource::Battery,
                1 => PowerSource::Ac,
                _ => PowerSource::Unknown,
            };
            if (flag & 0x08) != 0 {
                snap.charging = true;
            }
            if status.BatteryLifeTime != u32::MAX && status.BatteryLifeTime > 0 {
                snap.remaining_seconds = Some(status.BatteryLifeTime);
            }
        }

        // 2. CallNtPowerInformation(SystemBatteryState).
        let state = unsafe { read_system_battery_state() };
        let mut side_present = false;
        if let Some(st) = state {
            side_present = st.battery_present != 0;
            if st.ac_on_line != 0 {
                snap.power_source = PowerSource::Ac;
            } else if side_present && snap.power_source == PowerSource::Unknown {
                snap.power_source = PowerSource::Battery;
            }
            if st.charging != 0 {
                snap.charging = true;
            }
            if st.discharging != 0 {
                snap.discharging = true;
            }
            if snap.charging && snap.discharging {
                // Discharging wins only when AC is offline; otherwise trust charging.
                snap.discharging = snap.power_source != PowerSource::Ac;
                if snap.discharging {
                    snap.charging = false;
                }
            }
            if st.max_capacity > 0 && st.remaining_capacity <= st.max_capacity {
                snap.remaining_capacity_mwh = Some(st.remaining_capacity);
            }
            if st.max_capacity > 0 {
                snap.full_capacity_mwh = Some(st.max_capacity);
            } else if snap.full_capacity_mwh.is_none() && details.full_charge_capacity_mwh.is_some()
            {
                snap.full_capacity_mwh = details.full_charge_capacity_mwh;
            }
            if st.estimated_time > 0 && st.estimated_time != u32::MAX {
                if snap.charging {
                    snap.estimated_full_seconds = Some(st.estimated_time);
                } else if snap.remaining_seconds.is_none() {
                    snap.remaining_seconds = Some(st.estimated_time);
                }
            }
            if st.battery_voltage > 0 && st.battery_voltage != u32::MAX {
                snap.voltage_mv = Some(st.battery_voltage);
            }
            let signed_rate = st.rate;
            if signed_rate != 0 && signed_rate != i32::MIN {
                let magnitude = signed_rate.unsigned_abs().min(i32::MAX as u32) as i32;
                snap.rate_mw = Some(if snap.charging {
                    magnitude
                } else if snap.discharging {
                    -magnitude
                } else {
                    signed_rate
                });
            }
        }

        // Presence: SystemBatteryState is authoritative. GetSystemPowerStatus flags help
        // when the power information call is unavailable.
        let flag_says_no_battery = have_status && (flag & 0x80 != 0);
        let flag_unknown = have_status && flag == 255;
        snap.present = if state.is_some() {
            side_present
        } else if have_status {
            !flag_says_no_battery && !flag_unknown && flag != 0
        } else {
            details.battery_found
        };

        snap.percent = if !snap.present {
            None
        } else if let Some(p) = percent_from_ps {
            Some(p)
        } else if let (Some(remaining), Some(full)) =
            (snap.remaining_capacity_mwh, snap.full_capacity_mwh)
        {
            if full > 0 {
                Some(clamp_percent((remaining as i64 * 100) / full as i64))
            } else {
                None
            }
        } else {
            None
        };

        // Charging flag can lag when the battery is full on AC.
        if snap.present
            && snap.power_source == PowerSource::Ac
            && !snap.charging
            && snap.percent.is_some_and(|p| p >= 100)
        {
            snap.full = true;
        }
        if snap.charging && snap.percent == Some(100) && snap.power_source == PowerSource::Ac {
            snap.full = true;
            snap.charging = false;
        }

        if let (Some(full), Some(design)) = (snap.full_capacity_mwh, snap.designed_capacity_mwh) {
            if design > 0 && full > 0 {
                snap.health_percent = Some((full as f32 / design as f32 * 100.0).min(999.0));
            }
        }

        snap.source = if snap.present {
            if details.used_wmi && state.is_none() && !have_status {
                BatterySource::Wmi
            } else {
                BatterySource::WindowsPowerApi
            }
        } else if details.battery_found {
            BatterySource::BatteryDevice
        } else {
            BatterySource::Unavailable
        };
        snap
    }
}
