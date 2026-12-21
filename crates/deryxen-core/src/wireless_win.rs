//! Windows backend for wireless device battery monitoring.
//!
//! Layered readers: vendor HID protocols (Logitech HID++, Razer, DriverCore),
//! Windows HID battery class IOCTLs for a small whitelist, standard HID
//! battery usages, and Bluetooth battery properties. Every read is bounded by
//! short timeouts and every failure path returns "unknown" instead of a
//! fabricated value. All handles are closed before returning.

use crate::wireless::*;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::time::{Duration, Instant};

use windows_sys::core::{GUID, PCSTR};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_ContainerId, DEVPKEY_Device_FriendlyName, DEVPROPKEY, DEVPROP_TYPE_BOOLEAN,
    DEVPROP_TYPE_BYTE, DEVPROP_TYPE_GUID, DEVPROP_TYPE_STRING, DEVPROP_TYPE_UINT32,
};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Power::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::*;

const FILE_SHARE_RW: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;
const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;
const SW_ID: u8 = 0x0D;
const HIDPP_LONG_REPORT: u8 = 0x11;
const IO_TIMEOUT_MS: u32 = 400;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_wstr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    // SAFETY: callers pass NUL-terminated buffers owned by this module.
    unsafe {
        while *ptr.add(len) != 0 && len < 1024 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

fn guid_to_string(g: &GUID) -> String {
    format!(
        "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    )
}

fn device_propkey(a: u32, b: u16, c: u16, d: [u8; 8], pid: u32) -> DEVPROPKEY {
    DEVPROPKEY {
        fmtid: GUID::from_u128(
            ((a as u128) << 96)
                | ((b as u128) << 80)
                | ((c as u128) << 64)
                | u64::from_be_bytes(d) as u128,
        ),
        pid,
    }
}

fn get_prop_bytes(
    di: HDEVINFO,
    info: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<(u32, Vec<u8>)> {
    let mut ty: u32 = 0;
    let mut size: u32 = 0;
    // First call learns the size.
    unsafe {
        SetupDiGetDevicePropertyW(
            di,
            info,
            key,
            &mut ty,
            std::ptr::null_mut(),
            0,
            &mut size,
            0,
        );
    }
    if size == 0 || size > 8192 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let ok = unsafe {
        SetupDiGetDevicePropertyW(di, info, key, &mut ty, buf.as_mut_ptr(), size, &mut size, 0)
    };
    if ok == 0 {
        return None;
    }
    buf.truncate(size as usize);
    Some((ty, buf))
}

fn prop_string(di: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<String> {
    let (ty, buf) = get_prop_bytes(di, info, key)?;
    if ty != DEVPROP_TYPE_STRING || buf.len() < 2 {
        return None;
    }
    let mut words: Vec<u16> = Vec::with_capacity(buf.len() / 2);
    for chunk in buf.as_chunks::<2>().0 {
        words.push(u16::from_le_bytes(*chunk));
    }
    let s = read_wstr(words.as_ptr()).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn prop_guid(di: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<String> {
    let (ty, buf) = get_prop_bytes(di, info, key)?;
    if ty != DEVPROP_TYPE_GUID || buf.len() < size_of::<GUID>() {
        return None;
    }
    let g: GUID = unsafe { std::ptr::read_unaligned(buf.as_ptr() as *const GUID) };
    Some(guid_to_string(&g))
}

// ---------------------------------------------------------------------------
// Handle wrappers
// ---------------------------------------------------------------------------

/// A HID collection opened with FILE_FLAG_OVERLAPPED for vendor protocols.
struct HidRaw {
    handle: HANDLE,
    in_len: usize,
    out_len: usize,
}

impl Drop for HidRaw {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

impl HidRaw {
    fn open(path: &str, in_len: usize, out_len: usize) -> Option<Self> {
        let w = wide(path);
        let handle = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_RW,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }
        Some(Self {
            handle,
            in_len: in_len.max(1),
            out_len: out_len.max(1),
        })
    }

    fn write_report(&self, data: &[u8]) -> bool {
        let mut buf = vec![0u8; self.out_len];
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        let ev = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if ev.is_null() {
            return false;
        }
        let mut ov: OVERLAPPED = unsafe { zeroed() };
        ov.hEvent = ev;
        let mut written = 0u32;
        let ok = unsafe {
            WriteFile(
                self.handle,
                buf.as_ptr(),
                buf.len() as u32,
                std::ptr::null_mut(),
                &mut ov,
            )
        };
        if ok == 0 && unsafe { GetLastError() } != ERROR_IO_PENDING {
            unsafe { CloseHandle(ev) };
            return false;
        }
        let wait = unsafe { WaitForSingleObject(ev, IO_TIMEOUT_MS) };
        if wait != WAIT_OBJECT_0 {
            unsafe {
                CancelIoEx(self.handle, &ov);
                GetOverlappedResult(self.handle, &ov, &mut written, 1);
                CloseHandle(ev);
            }
            return false;
        }
        let success =
            unsafe { GetOverlappedResult(self.handle, &ov, &mut written, 0) } != 0 && written > 0;
        unsafe { CloseHandle(ev) };
        success
    }

    /// Read one input report within the timeout. Cancels pending I/O on timeout.
    fn read_frame(&self, timeout_ms: u32) -> Option<Vec<u8>> {
        let ev = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if ev.is_null() {
            return None;
        }
        let mut buf = vec![0u8; self.in_len];
        let mut ov: OVERLAPPED = unsafe { zeroed() };
        ov.hEvent = ev;
        let ok = unsafe {
            ReadFile(
                self.handle,
                buf.as_mut_ptr(),
                buf.len() as u32,
                std::ptr::null_mut(),
                &mut ov,
            )
        };
        if ok == 0 && unsafe { GetLastError() } != ERROR_IO_PENDING {
            unsafe { CloseHandle(ev) };
            return None;
        }
        let wait = unsafe { WaitForSingleObject(ev, timeout_ms) };
        let mut got = 0u32;
        let result = if wait == WAIT_OBJECT_0 {
            let done = unsafe { GetOverlappedResult(self.handle, &ov, &mut got, 0) } != 0;
            if done && got > 0 {
                buf.truncate(got as usize);
                Some(buf)
            } else {
                None
            }
        } else {
            unsafe {
                CancelIoEx(self.handle, &ov);
                GetOverlappedResult(self.handle, &ov, &mut got, 1);
            }
            None
        };
        unsafe { CloseHandle(ev) };
        result
    }
}

// ---------------------------------------------------------------------------
// HID collection enumeration
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct HidInfo {
    path: String,
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    in_len: usize,
    out_len: usize,
    feat_len: usize,
    product: String,
    manufacturer: String,
    container: String,
}

fn hid_string(handle: HANDLE, product: bool) -> String {
    let mut buf = [0u16; 128];
    let ok = unsafe {
        if product {
            HidD_GetProductString(
                handle,
                buf.as_mut_ptr() as *mut c_void,
                (buf.len() * 2) as u32,
            )
        } else {
            HidD_GetManufacturerString(
                handle,
                buf.as_mut_ptr() as *mut c_void,
                (buf.len() * 2) as u32,
            )
        }
    };
    if ok == 0 {
        return String::new();
    }
    read_wstr(buf.as_ptr()).trim().to_string()
}

fn enumerate_hid() -> Vec<HidInfo> {
    let mut out = Vec::new();
    let mut guid: GUID = unsafe { zeroed() };
    unsafe { HidD_GetHidGuid(&mut guid) };
    let di = unsafe {
        SetupDiGetClassDevsW(
            &guid,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if di == 0 || di == -1 {
        return out;
    }
    for index in 0..512u32 {
        let mut ifd: SP_DEVICE_INTERFACE_DATA = unsafe { zeroed() };
        ifd.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
        let ok =
            unsafe { SetupDiEnumDeviceInterfaces(di, std::ptr::null(), &guid, index, &mut ifd) };
        if ok == 0 {
            break;
        }
        let mut req = 0u32;
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                di,
                &ifd,
                std::ptr::null_mut(),
                0,
                &mut req,
                std::ptr::null_mut(),
            );
        }
        if req == 0 || req > 8192 {
            continue;
        }
        let mut buf: Vec<u32> = vec![0; (req as usize).div_ceil(4)];
        let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        let mut devinfo: SP_DEVINFO_DATA = unsafe { zeroed() };
        devinfo.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        let ok = unsafe {
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            SetupDiGetDeviceInterfaceDetailW(di, &ifd, detail, req, &mut req, &mut devinfo)
        };
        if ok == 0 {
            continue;
        }
        let path = unsafe { read_wstr(std::ptr::addr_of!((*detail).DevicePath) as *const u16) };
        if path.is_empty() {
            continue;
        }
        let container = prop_guid(di, &devinfo, &DEVPKEY_Device_ContainerId).unwrap_or_default();
        let w = wide(&path);
        let handle = unsafe {
            CreateFileW(
                w.as_ptr(),
                0,
                FILE_SHARE_RW,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            continue;
        }
        let mut attrs: HIDD_ATTRIBUTES = unsafe { zeroed() };
        attrs.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
        let got_attrs = unsafe { HidD_GetAttributes(handle, &mut attrs) } != 0;
        let mut pp: PHIDP_PREPARSED_DATA = 0;
        let mut caps: HIDP_CAPS = unsafe { zeroed() };
        let got_caps = unsafe { HidD_GetPreparsedData(handle, &mut pp) } != 0
            && unsafe { HidP_GetCaps(pp, &mut caps) } == HIDP_STATUS_SUCCESS;
        if pp != 0 {
            unsafe { HidD_FreePreparsedData(pp) };
        }
        if got_attrs && got_caps && attrs.VendorID != 0 && caps.UsagePage != 0 {
            out.push(HidInfo {
                path,
                vid: attrs.VendorID,
                pid: attrs.ProductID,
                usage_page: caps.UsagePage,
                usage: caps.Usage,
                in_len: caps.InputReportByteLength as usize,
                out_len: caps.OutputReportByteLength as usize,
                feat_len: caps.FeatureReportByteLength as usize,
                product: hid_string(handle, true),
                manufacturer: hid_string(handle, false),
                container,
            });
        }
        unsafe { CloseHandle(handle) };
    }
    unsafe { SetupDiDestroyDeviceInfoList(di) };
    out
}

fn base_path(path: &str) -> String {
    let lower = path.to_ascii_lowercase();
    let cut = lower.find("&col").map(|i| i + 4).unwrap_or(lower.len());
    lower[..cut.min(lower.len())]
        .trim_end_matches('\\')
        .to_string()
}

fn is_bluetooth_path(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains("bthenum") || p.contains("bthle") || p.contains("bthledevice")
}

fn looks_like_receiver(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("receiver") || n.contains("dongle") || n.contains("lightspeed")
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        "device".to_string()
    } else {
        out.chars().take(48).collect()
    }
}

// ---------------------------------------------------------------------------
// Logitech HID++ 2.0
// ---------------------------------------------------------------------------

fn hidpp_call(
    dev: &HidRaw,
    index: u8,
    feature: u8,
    function: u8,
    params: &[u8],
    timeout_ms: u32,
) -> Option<Vec<u8>> {
    let mut msg = [0u8; 20];
    msg[0] = HIDPP_LONG_REPORT;
    msg[1] = index;
    msg[2] = feature;
    msg[3] = function;
    let n = params.len().min(16);
    msg[4..4 + n].copy_from_slice(&params[..n]);
    if !dev.write_report(&msg) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return None;
        }
        let frame = dev.read_frame(remaining.as_millis().min(400) as u32)?;
        let frame = if frame.first() == Some(&0) && frame.len() > 2 {
            &frame[1..]
        } else {
            &frame[..]
        };
        if frame.len() < 4 || (frame[0] != HIDPP_LONG_REPORT && frame[0] != 0x10) {
            continue;
        }
        if frame[1] != index {
            continue;
        }
        if frame[2] == 0xFF && frame[3] == feature {
            // HID++ error reply for this feature.
            return None;
        }
        if frame[2] == feature && frame[3] == function {
            return Some(frame[4..].to_vec());
        }
    }
}

fn hidpp_feature_index(dev: &HidRaw, index: u8, feature_id: u16) -> Option<u8> {
    let p = hidpp_call(
        dev,
        index,
        0x00,
        SW_ID,
        &[(feature_id >> 8) as u8, (feature_id & 0xFF) as u8],
        IO_TIMEOUT_MS,
    )?;
    let idx = *p.first()?;
    if idx == 0 {
        None
    } else {
        Some(idx)
    }
}

fn hidpp_read_name(dev: &HidRaw, index: u8, feature: u8) -> String {
    let mut name = Vec::new();
    let Some(len_reply) = hidpp_call(dev, index, feature, SW_ID, &[], 300) else {
        return String::new();
    };
    let len = (*len_reply.first().unwrap_or(&0) as usize).min(45);
    let mut offset = 0usize;
    while offset < len && offset < 48 {
        let Some(chunk) = hidpp_call(dev, index, feature, 0x01 | SW_ID, &[offset as u8], 300)
        else {
            break;
        };
        if chunk.is_empty() {
            break;
        }
        let take = (len - offset).min(16).min(chunk.len());
        name.extend_from_slice(&chunk[..take]);
        if chunk[0] == 0 && take <= 1 {
            break;
        }
        offset += take;
    }
    let text = String::from_utf8_lossy(&name)
        .trim_matches('\0')
        .trim()
        .to_string();
    clean_product_name(&text)
}

fn hidpp_one_device(
    path: &str,
    info: &HidInfo,
    index: u8,
    receiver: bool,
    container: &str,
) -> Option<WirelessDevice> {
    let dev = HidRaw::open(path, info.in_len.max(20), info.out_len.max(20))?;
    // Ping: HID++ 2.0 answers with protocol version >= 2.
    let ping = hidpp_call(&dev, index, 0x00, 0x10 | SW_ID, &[0, 0, 0x5A], 300)?;
    if ping.len() < 3 || ping[0] < 2 {
        return None;
    }
    let name_feature = hidpp_feature_index(&dev, index, 0x0005);
    let mut name = name_feature
        .and_then(|f| {
            let n = hidpp_read_name(&dev, index, f);
            if n.is_empty() {
                None
            } else {
                Some(n)
            }
        })
        .unwrap_or_default();
    if name.is_empty() && !info.product.is_empty() {
        name = clean_product_name(&info.product);
    }
    if name.is_empty() {
        return None;
    }
    let kind = name_feature
        .and_then(|f| hidpp_call(&dev, index, f, 0x02 | SW_ID, &[], 250))
        .and_then(|p| p.first().copied())
        .map(kind_from_hidpp_type)
        .filter(|k| *k != WirelessKind::Other)
        .unwrap_or_else(|| guess_kind(&name));

    // Stable identity from the unit id feature, if present.
    let unit = hidpp_feature_index(&dev, index, 0x0003).and_then(|f| {
        let p = hidpp_call(&dev, index, f, SW_ID, &[], 250)?;
        if p.len() >= 5 {
            Some(format!(
                "logi:unit:{:02X}{:02X}{:02X}{:02X}",
                p[1], p[2], p[3], p[4]
            ))
        } else if p.len() >= 4 {
            Some(format!(
                "logi:unit:{:02X}{:02X}{:02X}{:02X}",
                p[0], p[1], p[2], p[3]
            ))
        } else {
            None
        }
    });
    let id = unit.unwrap_or_else(|| {
        format!(
            "logi:{:04X}:{:04X}:{:02X}:{}",
            info.vid,
            info.pid,
            index,
            slug(container)
        )
    });

    // Battery: unified status first, then status, voltage, ADC.
    let mut reading: Option<BatteryReading> = None;
    if let Some(f) = hidpp_feature_index(&dev, index, 0x1004) {
        if let Some(p) = hidpp_call(&dev, index, f, 0x01 | SW_ID, &[], 300) {
            reading = parse_hidpp_unified_battery(&p);
        }
    }
    if reading.is_none() {
        if let Some(f) = hidpp_feature_index(&dev, index, 0x1000) {
            if let Some(p) = hidpp_call(&dev, index, f, SW_ID, &[], 300) {
                reading = parse_hidpp_battery_status(&p);
            }
        }
    }
    if reading.is_none() {
        if let Some(f) = hidpp_feature_index(&dev, index, 0x1001) {
            if let Some(p) = hidpp_call(&dev, index, f, SW_ID, &[], 300) {
                reading = parse_hidpp_battery_voltage(&p);
            }
        }
    }
    if reading.is_none() {
        if let Some(f) = hidpp_feature_index(&dev, index, 0x1F20) {
            if let Some(p) = hidpp_call(&dev, index, f, SW_ID, &[], 300) {
                reading = parse_hidpp_adc_measurement(info.pid, &p);
            }
        }
    }
    // HID++ 1.0 fallback for older devices that answer on index 0xFF.
    if reading.is_none() && index == 0xFF {
        for reg in [0x0Du8, 0x07u8] {
            if let Some(p) = hidpp_call(&dev, index, 0x81, SW_ID, &[reg], 300) {
                reading = parse_hidpp_battery_10(reg, &p);
                if reading.is_some() {
                    break;
                }
            }
        }
    }

    let connection = if is_bluetooth_path(path) {
        ConnectionType::Bluetooth
    } else if receiver {
        ConnectionType::WirelessReceiver
    } else {
        ConnectionType::UsbCable
    };
    let manufacturer = if info.manufacturer.is_empty() {
        Some("Logitech".to_string())
    } else {
        Some(info.manufacturer.clone())
    };
    Some(WirelessDevice {
        id,
        name,
        manufacturer,
        kind,
        percent: reading.map(|r| r.percent),
        charging: reading.is_some_and(|r| r.charging),
        full: reading.is_some_and(|r| r.full),
        connection,
        connected: true,
        sleeping: false,
        stale: false,
        last_reading_ts: None,
        last_seen_ts: 0,
        vid: Some(info.vid),
        pid: Some(info.pid),
        source: if reading.is_some() {
            ReadingSource::LogitechHidpp
        } else {
            ReadingSource::Unsupported
        },
        detail: String::new(),
    })
}

fn poll_logitech(hid: &[HidInfo]) -> (Vec<WirelessDevice>, HashSet<String>) {
    let mut devices = Vec::new();
    let mut containers = HashSet::new();
    let mut groups: HashMap<String, Vec<&HidInfo>> = HashMap::new();
    for info in hid {
        if info.vid != 0x046D {
            continue;
        }
        let hidpp_collection = (info.usage_page == 0xFF00 && (1..=6).contains(&info.usage))
            || info.usage_page == 0xFF43;
        if !hidpp_collection || info.in_len == 0 || info.out_len == 0 {
            continue;
        }
        let key = if info.container.is_empty() {
            base_path(&info.path)
        } else {
            info.container.clone()
        };
        groups.entry(key).or_default().push(info);
    }
    for (key, group) in groups {
        // Prefer the long-report collection when several are present.
        let Some(primary) = group
            .iter()
            .find(|i| i.usage == 2 && i.out_len >= 20)
            .or_else(|| group.iter().find(|i| i.usage == 2))
            .or_else(|| group.first())
            .copied()
        else {
            continue;
        };
        let product = clean_product_name(&primary.product);
        let receiver = looks_like_receiver(&product)
            || (primary.container.is_empty() && base_path(&primary.path).contains("receiver"));
        let direct = is_bluetooth_path(&primary.path) || !receiver;
        let mut indices: Vec<u8> = Vec::new();
        if receiver && !is_bluetooth_path(&primary.path) {
            indices.extend(1..=6u8);
        } else if direct {
            indices.push(0xFF);
        }
        for idx in indices {
            if let Some(dev) = hidpp_one_device(&primary.path, primary, idx, receiver, &key) {
                if dev.percent.is_some() && !primary.container.is_empty() {
                    containers.insert(primary.container.clone());
                }
                devices.push(dev);
            }
        }
    }
    (devices, containers)
}

// ---------------------------------------------------------------------------
// Razer feature report protocol
// ---------------------------------------------------------------------------

fn razer_exchange(handle: HANDLE, report: &mut [u8; 91]) -> bool {
    // SetFeature takes the report id in byte 0 (always 0 for Razer).
    let set = unsafe {
        HidD_SetFeature(
            handle,
            report.as_ptr() as *const c_void,
            report.len() as u32,
        )
    };
    if set == 0 {
        return false;
    }
    let mut resp = [0u8; 91];
    for _ in 0..3 {
        let ok =
            unsafe { HidD_GetFeature(handle, resp.as_mut_ptr() as *mut c_void, resp.len() as u32) };
        if ok == 0 {
            return false;
        }
        if resp[1 + 1] == report[1 + 1]
            && resp[1 + 6] == report[1 + 6]
            && resp[1 + 7] == report[1 + 7]
        {
            *report = resp;
            return true;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    false
}

fn poll_razer(hid: &[HidInfo]) -> (Vec<WirelessDevice>, HashSet<String>) {
    let mut devices = Vec::new();
    let mut containers = HashSet::new();
    let mut seen: HashSet<String> = HashSet::new();
    for info in hid {
        if info.vid != 0x1532 || info.feat_len < 91 {
            continue;
        }
        let product = clean_product_name(&info.product);
        if product.is_empty() {
            continue;
        }
        let key = if info.container.is_empty() {
            base_path(&info.path)
        } else {
            info.container.clone()
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        let w = wide(&info.path);
        let handle = unsafe {
            CreateFileW(
                w.as_ptr(),
                0,
                FILE_SHARE_RW,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            continue;
        }
        let mut reading: Option<BatteryReading> = None;
        let mut offline = false;
        let mut unsupported = false;
        'tids: for tid in razer_tids(info.pid) {
            for _attempt in 0..2 {
                let mut rep: [u8; 91] = build_razer_report(tid, 0x07, 0x80, 0x02, &[0, 0])
                    .try_into()
                    .unwrap();
                if !razer_exchange(handle, &mut rep) {
                    continue;
                }
                match check_razer_response(&rep, tid, 0x07, 0x80, 0x02) {
                    Some((RazerReply::Ok, args)) => {
                        if let Some(mut r) = parse_razer_battery(&args) {
                            let mut chg = [0u8; 91];
                            if let Ok(built) = <Vec<u8> as TryInto<[u8; 91]>>::try_into(
                                build_razer_report(tid, 0x07, 0x84, 0x02, &[0, 0]),
                            ) {
                                chg = built;
                            }
                            if razer_exchange(handle, &mut chg) {
                                if let Some((RazerReply::Ok, cargs)) =
                                    check_razer_response(&chg, tid, 0x07, 0x84, 0x02)
                                {
                                    if let Some(c) = parse_razer_charging(&cargs) {
                                        r.charging = c;
                                    }
                                }
                            }
                            reading = Some(r);
                        }
                        break 'tids;
                    }
                    Some((RazerReply::Offline, _)) => {
                        offline = true;
                        break 'tids;
                    }
                    Some((RazerReply::Unsupported, _)) => {
                        unsupported = true;
                        break 'tids;
                    }
                    _ => continue,
                }
            }
        }
        unsafe { CloseHandle(handle) };
        let _ = unsupported;

        // Include the device path/container so two identical models on
        // different receivers stay separate entries.
        let id = format!("razer:{:04X}:{}:{}", info.pid, slug(&product), slug(&key));
        let name = info.product.trim().to_string();
        let connection = if is_bluetooth_path(&info.path) {
            ConnectionType::Bluetooth
        } else {
            ConnectionType::WirelessReceiver
        };
        if offline {
            // Receiver answers but the peripheral is off or asleep.
            devices.push(WirelessDevice {
                id,
                name: clean_product_name(&name),
                manufacturer: Some("Razer".to_string()),
                kind: guess_kind(&name),
                percent: None,
                charging: false,
                full: false,
                connection,
                connected: false,
                sleeping: true,
                stale: false,
                last_reading_ts: None,
                last_seen_ts: 0,
                vid: Some(info.vid),
                pid: Some(info.pid),
                source: ReadingSource::Razer,
                detail: String::new(),
            });
            continue;
        }
        if reading.is_none() {
            // Only list a Razer device when the protocol gave a real answer;
            // otherwise it would just be an unsupported wired device.
            continue;
        }
        if !info.container.is_empty() {
            containers.insert(info.container.clone());
        }
        devices.push(WirelessDevice {
            id,
            name: clean_product_name(&name),
            manufacturer: Some("Razer".to_string()),
            kind: guess_kind(&name),
            percent: reading.map(|r| r.percent),
            charging: reading.is_some_and(|r| r.charging),
            full: reading.is_some_and(|r| r.full),
            connection,
            connected: true,
            sleeping: false,
            stale: false,
            last_reading_ts: None,
            last_seen_ts: 0,
            vid: Some(info.vid),
            pid: Some(info.pid),
            source: ReadingSource::Razer,
            detail: String::new(),
        });
    }
    (devices, containers)
}

// ---------------------------------------------------------------------------
// DriverCore family feature report
// ---------------------------------------------------------------------------

fn poll_drivercore(hid: &[HidInfo]) -> (Vec<WirelessDevice>, HashSet<String>) {
    let mut devices = Vec::new();
    let mut containers = HashSet::new();
    let mut seen: HashSet<String> = HashSet::new();
    for info in hid {
        if info.vid != 0x373E || info.feat_len < 65 {
            continue;
        }
        let key = if info.container.is_empty() {
            base_path(&info.path)
        } else {
            info.container.clone()
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        let w = wide(&info.path);
        let handle = unsafe {
            CreateFileW(
                w.as_ptr(),
                0,
                FILE_SHARE_RW,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            continue;
        }
        let mut query = [0u8; 65];
        query[..7].copy_from_slice(&[0x00, 0x00, 0x00, 0x02, 0x02, 0x00, 0x83]);
        let set =
            unsafe { HidD_SetFeature(handle, query.as_ptr() as *const c_void, query.len() as u32) };
        let mut parsed = None;
        if set != 0 {
            std::thread::sleep(Duration::from_millis(20));
            let mut reply = [0u8; 65];
            let ok = unsafe {
                HidD_GetFeature(
                    handle,
                    reply.as_mut_ptr() as *mut c_void,
                    reply.len() as u32,
                )
            };
            if ok != 0 {
                parsed = parse_drivercore_reply(&reply);
            }
        }
        unsafe { CloseHandle(handle) };
        let Some(parsed) = parsed else {
            continue;
        };
        let name = if info.product.trim().is_empty() {
            "DriverCore device".to_string()
        } else {
            clean_product_name(&info.product)
        };
        let id = format!(
            "drivercore:{:04X}:{:04X}:{}",
            info.vid,
            info.pid,
            slug(&key)
        );
        let offline = parsed.is_err();
        let reading = parsed.ok();
        if reading.is_some() && !info.container.is_empty() {
            containers.insert(info.container.clone());
        }
        devices.push(WirelessDevice {
            id,
            name: name.clone(),
            manufacturer: brand_name(info.vid).map(str::to_string),
            kind: guess_kind(&name),
            percent: reading.map(|r| r.percent),
            charging: reading.is_some_and(|r| r.charging),
            full: reading.is_some_and(|r| r.full),
            connection: if is_bluetooth_path(&info.path) {
                ConnectionType::Bluetooth
            } else {
                ConnectionType::WirelessReceiver
            },
            connected: !offline,
            sleeping: offline,
            stale: false,
            last_reading_ts: None,
            last_seen_ts: 0,
            vid: Some(info.vid),
            pid: Some(info.pid),
            source: ReadingSource::DriverCore,
            detail: String::new(),
        });
    }
    (devices, containers)
}

// ---------------------------------------------------------------------------
// Windows HID battery class (HidBatt) whitelist
// ---------------------------------------------------------------------------

fn poll_hid_battery() -> Vec<WirelessDevice> {
    let mut devices = Vec::new();
    let class_guid = GUID::from_u128(0x72631e54_78a4_11d0_bcf7_00aa00b7b32a);
    let di = unsafe {
        SetupDiGetClassDevsW(
            &class_guid,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if di == 0 || di == -1 {
        return devices;
    }
    let mut seen: HashSet<String> = HashSet::new();
    for index in 0..64u32 {
        let mut ifd: SP_DEVICE_INTERFACE_DATA = unsafe { zeroed() };
        ifd.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
        if unsafe {
            SetupDiEnumDeviceInterfaces(di, std::ptr::null(), &class_guid, index, &mut ifd)
        } == 0
        {
            break;
        }
        let mut req = 0u32;
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                di,
                &ifd,
                std::ptr::null_mut(),
                0,
                &mut req,
                std::ptr::null_mut(),
            );
        }
        if req == 0 || req > 4096 {
            continue;
        }
        let mut buf: Vec<u32> = vec![0; (req as usize).div_ceil(4)];
        let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        let ok = unsafe {
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            SetupDiGetDeviceInterfaceDetailW(di, &ifd, detail, req, &mut req, std::ptr::null_mut())
        };
        if ok == 0 {
            continue;
        }
        let path = unsafe { read_wstr(std::ptr::addr_of!((*detail).DevicePath) as *const u16) };
        let w = wide(&path);
        let handle = unsafe {
            CreateFileW(
                w.as_ptr(),
                0,
                FILE_SHARE_RW,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            continue;
        }
        let mut attrs: HIDD_ATTRIBUTES = unsafe { zeroed() };
        attrs.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
        let got = unsafe { HidD_GetAttributes(handle, &mut attrs) } != 0;
        if !got {
            unsafe { CloseHandle(handle) };
            continue;
        }
        let Some(&(_, _, label, kind)) = HID_BATTERY_DEVICES
            .iter()
            .find(|(v, p, _, _)| *v == attrs.VendorID && *p == attrs.ProductID)
        else {
            unsafe { CloseHandle(handle) };
            continue;
        };
        let interface_key = base_path(&path);
        if !seen.insert(interface_key.clone()) {
            unsafe { CloseHandle(handle) };
            continue;
        }
        let mut tag = 0u32;
        let mut got_bytes = 0u32;
        let ok_tag = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_BATTERY_QUERY_TAG,
                &mut tag as *mut u32 as *const c_void,
                4,
                &mut tag as *mut u32 as *mut c_void,
                4,
                &mut got_bytes,
                std::ptr::null_mut(),
            )
        };
        let mut reading: Option<BatteryReading> = None;
        if ok_tag != 0 && tag != 0 {
            let mut qi = BATTERY_QUERY_INFORMATION {
                BatteryTag: tag,
                InformationLevel: BatteryInformation,
                AtRate: 0,
            };
            let mut binfo: BATTERY_INFORMATION = unsafe { zeroed() };
            let ok_info = unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_BATTERY_QUERY_INFORMATION,
                    &mut qi as *mut _ as *const c_void,
                    size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                    &mut binfo as *mut _ as *mut c_void,
                    size_of::<BATTERY_INFORMATION>() as u32,
                    &mut got_bytes,
                    std::ptr::null_mut(),
                )
            };
            let mut ws = BATTERY_WAIT_STATUS {
                BatteryTag: tag,
                Timeout: 0,
                PowerState: 0,
                LowCapacity: 0,
                HighCapacity: 0,
            };
            let mut st: BATTERY_STATUS = unsafe { zeroed() };
            let ok_st = unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_BATTERY_QUERY_STATUS,
                    &mut ws as *mut _ as *const c_void,
                    size_of::<BATTERY_WAIT_STATUS>() as u32,
                    &mut st as *mut _ as *mut c_void,
                    size_of::<BATTERY_STATUS>() as u32,
                    &mut got_bytes,
                    std::ptr::null_mut(),
                )
            };
            if ok_info != 0 && ok_st != 0 {
                if let Some(pct) = level_from_capacities(st.Capacity, binfo.FullChargedCapacity) {
                    let charging = st.PowerState & BATTERY_CHARGING != 0;
                    reading = Some(BatteryReading {
                        percent: pct,
                        charging,
                        full: charging && pct >= 100,
                    });
                }
            }
        }
        unsafe { CloseHandle(handle) };
        if let Some(r) = reading {
            devices.push(WirelessDevice {
                id: format!(
                    "hidbatt:{:04X}:{:04X}:{}",
                    attrs.VendorID,
                    attrs.ProductID,
                    slug(&interface_key)
                ),
                name: label.to_string(),
                manufacturer: brand_name(attrs.VendorID).map(str::to_string),
                kind,
                percent: Some(r.percent),
                charging: r.charging,
                full: r.full,
                connection: ConnectionType::Bluetooth,
                connected: true,
                sleeping: false,
                stale: false,
                last_reading_ts: None,
                last_seen_ts: 0,
                vid: Some(attrs.VendorID),
                pid: Some(attrs.ProductID),
                source: ReadingSource::HidBattery,
                detail: String::new(),
            });
        }
    }
    unsafe { SetupDiDestroyDeviceInfoList(di) };
    devices
}

// ---------------------------------------------------------------------------
// Standard HID battery usages
// ---------------------------------------------------------------------------

fn read_generic_hid(info: &HidInfo) -> Option<BatteryReading> {
    let name_lower = info.product.to_ascii_lowercase();
    if name_lower.contains("ups") || name_lower.contains("uninterruptible") {
        return None;
    }
    if HID_BATTERY_DEVICES
        .iter()
        .any(|(v, p, _, _)| *v == info.vid && *p == info.pid)
    {
        return None;
    }
    // Skip vendor-specific collections that belong to other readers.
    if info.vid == 0x046D && (info.usage_page == 0xFF00 || info.usage_page == 0xFF43) {
        return None;
    }
    if info.vid == 0x1532 && info.feat_len >= 91 {
        return None;
    }
    if info.vid == 0x373E && info.feat_len >= 65 {
        return None;
    }
    let w = wide(&info.path);
    let handle = unsafe {
        CreateFileW(
            w.as_ptr(),
            0,
            FILE_SHARE_RW,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return None;
    }
    let mut pp: PHIDP_PREPARSED_DATA = 0;
    let mut caps: HIDP_CAPS = unsafe { zeroed() };
    if unsafe { HidD_GetPreparsedData(handle, &mut pp) } == 0
        || unsafe { HidP_GetCaps(pp, &mut caps) } != HIDP_STATUS_SUCCESS
    {
        if pp != 0 {
            unsafe { HidD_FreePreparsedData(pp) };
        }
        unsafe { CloseHandle(handle) };
        return None;
    }

    let try_caps = |report_type: i32,
                    n_caps: u16,
                    report_len: u16,
                    is_feature: bool|
     -> Option<BatteryReading> {
        if n_caps == 0 || report_len < 2 {
            return None;
        }
        let count = (n_caps as usize).min(64);
        let mut list: Vec<HIDP_VALUE_CAPS> = vec![unsafe { zeroed() }; count];
        let mut len = count as u16;
        let st = unsafe { HidP_GetValueCaps(report_type, list.as_mut_ptr(), &mut len, pp) };
        if st != HIDP_STATUS_SUCCESS {
            return None;
        }
        for cap in list.iter().take(len as usize) {
            if cap.UsagePage != 0x06 {
                continue;
            }
            let usage = unsafe {
                if cap.IsRange != 0 {
                    0
                } else {
                    cap.Anonymous.NotRange.Usage
                }
            };
            if usage != 0x20 {
                continue;
            }
            let report_id = cap.ReportID;
            let mut buf = vec![0u8; report_len as usize];
            buf[0] = report_id;
            let ok = unsafe {
                if is_feature {
                    HidD_GetFeature(handle, buf.as_mut_ptr() as *mut c_void, buf.len() as u32)
                } else {
                    HidD_GetInputReport(handle, buf.as_mut_ptr() as *mut c_void, buf.len() as u32)
                }
            };
            if ok == 0 {
                continue;
            }
            let mut value = 0u32;
            let st = unsafe {
                HidP_GetUsageValue(
                    report_type,
                    0x06,
                    cap.LinkCollection,
                    0x20,
                    &mut value,
                    pp,
                    buf.as_ptr() as PCSTR,
                    buf.len() as u32,
                )
            };
            if st != HIDP_STATUS_SUCCESS {
                continue;
            }
            // Value caps use 31 = absolute for the IsAbsolute bitfield.
            let absolute = cap.BitField & 0x1000 != 0 || true;
            let _ = absolute;
            if let Some(pct) = generic_hid_percent(info.vid, value, cap.LogicalMin, cap.LogicalMax)
            {
                let mut reading = BatteryReading {
                    percent: pct,
                    charging: false,
                    full: false,
                };
                // Battery System page 0x85 usage 0x44 (Charging) is optional;
                // without it charging stays unknown rather than guessed.
                if reading.percent == 100 {
                    reading.full = true;
                }
                return Some(reading);
            }
        }
        None
    };

    // Feature report values first, then input reports.
    let mut reading = try_caps(
        HidP_Feature,
        caps.NumberFeatureValueCaps,
        caps.FeatureReportByteLength,
        true,
    );
    if reading.is_none() {
        reading = try_caps(
            HidP_Input,
            caps.NumberInputValueCaps,
            caps.InputReportByteLength,
            false,
        );
    }
    unsafe {
        HidD_FreePreparsedData(pp);
        CloseHandle(handle);
    }
    reading
}

fn poll_generic_hid(hid: &[HidInfo], claimed: &HashSet<String>) -> Vec<WirelessDevice> {
    let mut devices = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut product_usages: HashMap<String, Vec<(u16, u16)>> = HashMap::new();
    for info in hid {
        let key = if info.container.is_empty() {
            base_path(&info.path)
        } else {
            info.container.clone()
        };
        product_usages
            .entry(key)
            .or_default()
            .push((info.usage_page, info.usage));
    }
    for info in hid {
        let name = clean_product_name(&info.product);
        if name.is_empty() {
            continue;
        }
        if info.vid == 0x046D && (info.usage_page == 0xFF00 || info.usage_page == 0xFF43) {
            continue;
        }
        if info.vid == 0x1532 && info.feat_len >= 91 && !is_bluetooth_path(&info.path) {
            continue;
        }
        if info.vid == 0x373E && info.feat_len >= 65 {
            continue;
        }
        if HID_BATTERY_DEVICES
            .iter()
            .any(|(v, p, _, _)| *v == info.vid && *p == info.pid)
        {
            continue;
        }
        // Only collections that can carry a generic battery value are useful.
        let battery_collection = info.usage_page == 0x01 || info.usage_page == 0x06;
        if !battery_collection {
            continue;
        }
        let key = if info.container.is_empty() {
            base_path(&info.path)
        } else {
            info.container.clone()
        };
        if !seen.insert(key.clone()) {
            continue;
        }
        if !info.container.is_empty() && claimed.contains(&info.container) {
            continue;
        }
        let reading = read_generic_hid(info);
        let connection = if is_bluetooth_path(&info.path) {
            ConnectionType::Bluetooth
        } else if looks_like_receiver(&name) {
            ConnectionType::WirelessReceiver
        } else {
            ConnectionType::Unknown
        };
        // The container (or collection path) distinguishes two devices with
        // the same product name and IDs.
        let id = format!(
            "hid:{:04X}:{:04X}:{}:{}",
            info.vid,
            info.pid,
            slug(&name),
            slug(&key)
        );
        let kind = guess_kind(&name);
        let manufacturer = if info.manufacturer.trim().is_empty() {
            brand_from_name(&name)
                .or_else(|| brand_name(info.vid))
                .map(str::to_string)
        } else {
            Some(info.manufacturer.clone())
        };
        let source = if reading.is_some() {
            ReadingSource::GenericHid
        } else if connection == ConnectionType::Bluetooth {
            // Bluetooth HID devices are usually covered by the classic
            // battery property; listing them as unsupported is noise.
            continue;
        } else {
            ReadingSource::Unsupported
        };
        devices.push(WirelessDevice {
            id,
            name,
            manufacturer,
            kind,
            percent: reading.map(|r| r.percent),
            charging: reading.is_some_and(|r| r.charging),
            full: reading.is_some_and(|r| r.full),
            connection,
            connected: true,
            sleeping: false,
            stale: false,
            last_reading_ts: None,
            last_seen_ts: 0,
            vid: Some(info.vid),
            pid: Some(info.pid),
            source,
            detail: String::new(),
        });
    }
    devices
}

// ---------------------------------------------------------------------------
// Bluetooth battery device properties
// ---------------------------------------------------------------------------

fn poll_bluetooth() -> Vec<(String, WirelessDevice)> {
    let mut found: Vec<(String, WirelessDevice)> = Vec::new();
    let bt_battery = device_propkey(
        0x104EA319,
        0x6EE2,
        0x4701,
        [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5],
        2,
    );
    let is_connected = device_propkey(
        0x83DA6326,
        0x97A6,
        0x4088,
        [0x94, 0x53, 0xA1, 0x92, 0x3F, 0x57, 0x3B, 0x29],
        15,
    );
    let class_of_device = device_propkey(
        0x2BD67D8B,
        0x8BEB,
        0x48D5,
        [0x87, 0xE0, 0x6C, 0xDA, 0x34, 0x28, 0x04, 0x0A],
        10,
    );

    for enumerator in ["BTHENUM", "BTHLE"] {
        let en = wide(enumerator);
        let di = unsafe {
            SetupDiGetClassDevsW(
                std::ptr::null(),
                en.as_ptr(),
                std::ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_ALLCLASSES,
            )
        };
        if di == 0 || di == -1 {
            continue;
        }
        for index in 0..512u32 {
            let mut info: SP_DEVINFO_DATA = unsafe { zeroed() };
            info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            if unsafe { SetupDiEnumDeviceInfo(di, index, &mut info) } == 0 {
                break;
            }
            let mut id_buf = [0u16; 512];
            let ok = unsafe {
                SetupDiGetDeviceInstanceIdW(
                    di,
                    &info,
                    id_buf.as_mut_ptr(),
                    id_buf.len() as u32,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                continue;
            }
            let instance = read_wstr(id_buf.as_ptr());
            if !instance.contains("\\DEV_") {
                continue;
            }
            // Only trust an explicit connected property. Missing values mean we
            // do not know the state, so report the device as not connected.
            let connected = match get_prop_bytes(di, &info, &is_connected) {
                Some((t, b)) if t == DEVPROP_TYPE_BOOLEAN && !b.is_empty() => b[0] != 0,
                _ => false,
            };
            let Some(friendly) = prop_string(di, &info, &DEVPKEY_Device_FriendlyName) else {
                continue;
            };
            let name = clean_product_name(&friendly);
            if name.is_empty() {
                continue;
            }
            // Battery level is optional: devices without a battery property are
            // still reported with an unavailable reading.
            let battery_percent = match get_prop_bytes(di, &info, &bt_battery) {
                Some((t, b)) if t == DEVPROP_TYPE_BYTE && !b.is_empty() => Some(b[0].min(100)),
                _ => None,
            };
            let container = prop_guid(di, &info, &DEVPKEY_Device_ContainerId).unwrap_or_default();
            let cod = match get_prop_bytes(di, &info, &class_of_device) {
                Some((t, b)) if t == DEVPROP_TYPE_UINT32 && b.len() >= 4 => {
                    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
                }
                _ => 0,
            };
            let mut kind = kind_from_class_of_device(cod);
            if kind == WirelessKind::Other {
                kind = guess_kind(&name);
            }
            // Keep only devices that are likely battery-reporting peripherals.
            // Unknown kinds without a battery reading are skipped to avoid noise.
            if kind == WirelessKind::Other && battery_percent.is_none() {
                continue;
            }
            let device = WirelessDevice {
                id: if container.is_empty() {
                    format!("bt:{}", slug(&instance))
                } else {
                    format!("bt:{container}")
                },
                name,
                manufacturer: brand_from_name(&friendly).map(str::to_string),
                kind,
                percent: battery_percent,
                charging: false,
                full: battery_percent.map(|p| p >= 100).unwrap_or(false),
                connection: ConnectionType::Bluetooth,
                connected,
                sleeping: false,
                stale: false,
                last_reading_ts: None,
                last_seen_ts: 0,
                vid: None,
                pid: None,
                source: ReadingSource::BluetoothProperty,
                detail: String::new(),
            };
            // Deduplicate by container inside the Bluetooth pass, preferring a
            // connected node over a stale service node.
            if let Some(existing) = found
                .iter_mut()
                .find(|(c, d)| !c.is_empty() && *c == container || d.id == device.id)
            {
                let replace = (!existing.1.connected && device.connected)
                    || (existing.1.percent.is_none() && device.percent.is_some());
                if replace {
                    existing.1 = device;
                }
            } else {
                found.push((container, device));
            }
        }
        unsafe { SetupDiDestroyDeviceInfoList(di) };
    }
    found
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub fn poll_devices() -> Vec<WirelessDevice> {
    let hid = enumerate_hid();
    let mut all: Vec<WirelessDevice> = Vec::new();
    let mut claimed_containers: HashSet<String> = HashSet::new();

    let (logi, logi_containers) = poll_logitech(&hid);
    all.extend(logi);
    claimed_containers.extend(logi_containers);

    let (razer, razer_containers) = poll_razer(&hid);
    all.extend(razer);
    claimed_containers.extend(razer_containers);

    let (drivercore, dc_containers) = poll_drivercore(&hid);
    all.extend(drivercore);
    claimed_containers.extend(dc_containers);

    let hidbatt = poll_hid_battery();
    for d in &hidbatt {
        if let (Some(v), Some(p)) = (d.vid, d.pid) {
            if let Some(info) = hid.iter().find(|i| i.vid == v && i.pid == p) {
                if !info.container.is_empty() {
                    claimed_containers.insert(info.container.clone());
                }
            }
        }
    }
    all.extend(hidbatt);

    let generic = poll_generic_hid(&hid, &claimed_containers);
    for d in &generic {
        if d.percent.is_some() {
            if let (Some(v), Some(p)) = (d.vid, d.pid) {
                if let Some(info) = hid
                    .iter()
                    .find(|i| i.vid == v && i.pid == p && !i.container.is_empty())
                {
                    claimed_containers.insert(info.container.clone());
                }
            }
        }
    }
    all.extend(generic);

    for (container, d) in poll_bluetooth() {
        if !container.is_empty() && claimed_containers.contains(&container) {
            continue;
        }
        all.push(d);
    }

    // Final dedupe by stable id, keeping the entry with the most information.
    let mut by_id: HashMap<String, WirelessDevice> = HashMap::new();
    for d in all {
        match by_id.get(&d.id) {
            Some(existing) if existing.percent.is_some() || d.percent.is_none() => {}
            _ => {
                by_id.insert(d.id.clone(), d);
            }
        }
    }
    let mut out: Vec<WirelessDevice> = by_id.into_values().collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}
