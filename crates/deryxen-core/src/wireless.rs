//! Wireless peripheral battery monitoring.
//!
//! The pure logic in this module (protocol decoders, device classification,
//! identity, state tracking, alerts and history estimates) is platform-neutral
//! and covered by tests. Real device reads happen through Windows HID,
//! SetupAPI, battery IOCTL and Bluetooth device-property APIs in
//! `wireless_win.rs`; on other platforms `poll_devices` returns an empty list.
//!
//! Protocol facts were derived from studying the source of three GPL-3.0
//! projects: krisgfx9/Wireless-Device-Battery-Monitor (original BatteryHub),
//! ferloom/Wireless-Device-Battery-Monitor (Rust port) and
//! HeyOkay/HaloBattery. No code was copied; the implementation below is
//! Deryxen's own Rust design.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A device category, used for the dock icon and the dashboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WirelessKind {
    Mouse,
    Keyboard,
    Headset,
    Headphones,
    Earbuds,
    Gamepad,
    Speaker,
    #[default]
    Other,
}

impl WirelessKind {
    pub fn label(self) -> &'static str {
        match self {
            WirelessKind::Mouse => "Mouse",
            WirelessKind::Keyboard => "Keyboard",
            WirelessKind::Headset => "Headset",
            WirelessKind::Headphones => "Headphones",
            WirelessKind::Earbuds => "Earbuds",
            WirelessKind::Gamepad => "Controller",
            WirelessKind::Speaker => "Speaker",
            WirelessKind::Other => "Wireless device",
        }
    }
}

/// How the device is connected to the PC right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionType {
    Bluetooth,
    WirelessReceiver,
    UsbCable,
    #[default]
    Unknown,
}

impl ConnectionType {
    pub fn label(self) -> &'static str {
        match self {
            ConnectionType::Bluetooth => "Bluetooth",
            ConnectionType::WirelessReceiver => "2.4 GHz receiver",
            ConnectionType::UsbCable => "USB",
            ConnectionType::Unknown => "Wireless",
        }
    }
}

/// Which layered reader produced the battery level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingSource {
    /// Logitech HID++ 2.0 / 1.0 feature queries.
    LogitechHidpp,
    /// Razer 90-byte feature report protocol.
    Razer,
    /// Shared 373E feature report protocol (DriverCore family).
    DriverCore,
    /// Standard HID battery usage (Generic Device Controls 0x06 / 0x20).
    GenericHid,
    /// Windows battery device interface (HidBatt IOCTLs).
    HidBattery,
    /// Windows Bluetooth battery device property (HFP / GATT Battery Service).
    BluetoothProperty,
    /// Detected, but this device exposes no readable battery channel.
    Unsupported,
    #[default]
    Unknown,
}

impl ReadingSource {
    pub fn label(self) -> &'static str {
        match self {
            ReadingSource::LogitechHidpp => "Logitech HID++",
            ReadingSource::Razer => "Razer protocol",
            ReadingSource::DriverCore => "Vendor HID report",
            ReadingSource::GenericHid => "Standard HID battery",
            ReadingSource::HidBattery => "Windows battery device",
            ReadingSource::BluetoothProperty => "Windows Bluetooth",
            ReadingSource::Unsupported => "Unsupported",
            ReadingSource::Unknown => "Unknown",
        }
    }
}

/// Display state derived from a reading and its freshness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceState {
    Normal,
    Low,
    Charging,
    Full,
    Sleeping,
    Disconnected,
    Unavailable,
    Unsupported,
}

impl DeviceState {
    pub fn label(self) -> &'static str {
        match self {
            DeviceState::Normal => "On battery",
            DeviceState::Low => "Low battery",
            DeviceState::Charging => "Charging",
            DeviceState::Full => "Fully charged",
            DeviceState::Sleeping => "Sleeping",
            DeviceState::Disconnected => "Disconnected",
            DeviceState::Unavailable => "Battery unavailable",
            DeviceState::Unsupported => "Unsupported device",
        }
    }
}

/// One battery reading decoded from a device reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatteryReading {
    pub percent: u8,
    pub charging: bool,
    pub full: bool,
}

/// A wireless device discovered during a poll.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WirelessDevice {
    /// Stable identity across polls and restarts.
    pub id: String,
    pub name: String,
    pub manufacturer: Option<String>,
    pub kind: WirelessKind,
    /// `None` when the device does not expose a battery reading.
    pub percent: Option<u8>,
    pub charging: bool,
    pub full: bool,
    pub connection: ConnectionType,
    pub connected: bool,
    pub sleeping: bool,
    pub stale: bool,
    /// Unix seconds of the last real battery reading.
    pub last_reading_ts: Option<i64>,
    /// Unix seconds when the device was last present.
    pub last_seen_ts: i64,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub source: ReadingSource,
    /// Optional breakdown such as earbud levels.
    pub detail: String,
}

impl Default for WirelessDevice {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Wireless device".to_string(),
            manufacturer: None,
            kind: WirelessKind::Other,
            percent: None,
            charging: false,
            full: false,
            connection: ConnectionType::Unknown,
            connected: true,
            sleeping: false,
            stale: false,
            last_reading_ts: None,
            last_seen_ts: 0,
            vid: None,
            pid: None,
            source: ReadingSource::Unknown,
            detail: String::new(),
        }
    }
}

impl WirelessDevice {
    /// A reading older than this is treated as stale (shown dimmed, no alerts).
    pub const STALE_AFTER_SECS: i64 = 300;

    /// True when the battery level can be trusted for alerts and estimates.
    pub fn is_fresh(&self, now: i64) -> bool {
        self.connected
            && !self.sleeping
            && self.percent.is_some()
            && self
                .last_reading_ts
                .is_some_and(|ts| now.saturating_sub(ts) <= Self::STALE_AFTER_SECS)
    }

    /// Current state for the given low-battery threshold and time.
    pub fn state(&self, low_threshold: u8, now: i64) -> DeviceState {
        if !self.connected {
            return DeviceState::Disconnected;
        }
        if self.sleeping || self.stale || (self.percent.is_some() && !self.is_fresh(now)) {
            return DeviceState::Sleeping;
        }
        if self.source == ReadingSource::Unsupported {
            return DeviceState::Unsupported;
        }
        let Some(pct) = self.percent else {
            return DeviceState::Unavailable;
        };
        if self.full || (self.charging && pct >= 100) {
            return DeviceState::Full;
        }
        if self.charging {
            return DeviceState::Charging;
        }
        if pct <= low_threshold {
            return DeviceState::Low;
        }
        DeviceState::Normal
    }

    /// Short text for the dock indicator, e.g. `72%`, `Full`, `--`.
    pub fn dock_text(&self, low_threshold: u8, now: i64) -> String {
        match self.state(low_threshold, now) {
            DeviceState::Disconnected | DeviceState::Sleeping => match self.percent {
                Some(p) => format!("{p}%"),
                None => "--".to_string(),
            },
            DeviceState::Full => "100%".to_string(),
            DeviceState::Unsupported | DeviceState::Unavailable => "--".to_string(),
            _ => match self.percent {
                Some(p) => format!("{p}%"),
                None => "--".to_string(),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Brands and classification
// ---------------------------------------------------------------------------

/// Known USB vendor IDs and their brands.
pub fn brand_name(vid: u16) -> Option<&'static str> {
    Some(match vid {
        0x046D => "Logitech",
        0x1532 => "Razer",
        0x1038 => "SteelSeries",
        0x1B1C => "Corsair",
        0x03F0 => "HyperX",
        0x0B05 => "ASUS ROG",
        0x2B7E => "Glorious",
        0x05AC => "Apple",
        0x054C => "Sony",
        0x0F0D => "Hori",
        0x045E => "Microsoft / Xbox",
        0x057E => "Nintendo",
        0x2DC8 => "8BitDo",
        0x0E6F => "PDP",
        0x1915 => "Nordic",
        0x04D8 => "Microchip",
        0x0BDA => "Realtek",
        0x0A12 => "Cambridge Silicon Radio",
        0x8087 => "Intel",
        0x0B95 => "ASIX",
        0x3654 => "QCY",
        0x0C76 => "JBL",
        0x0474 => "Jabra",
        0x04E8 => "Samsung",
        0x0A5C => "Broadcom",
        0x093A => "PixArt",
        0x30FA => "INSTANT",
        0x373E => "DriverCore",
        0x37B0 => "LAMZU",
        0x249A => "Ajazz",
        0x258A => "SINOWEALTH",
        0x25A7 => "SINOWEALTH",
        0x04F2 => "Chicony",
        0x3434 => "Keychron",
        0x0D62 => "Darfon",
        0x1209 => "Generic HID",
        0x04D9 => "Holtek",
        0x0DB0 => "Micro-Star",
        0x0B0E => "GN Audio / Jabra",
        0x0A5D => "Zowie",
        0x1395 => "Zowie",
        _ => return None,
    })
}

/// Manufacturer styles used in device names when the brand is recognizable
/// from the product string alone but the vendor ID is a receiver chip.
pub fn brand_from_name(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    let brands: [(&str, &str); 20] = [
        ("logitech", "Logitech"),
        ("logi ", "Logitech"),
        ("razer", "Razer"),
        ("steelseries", "SteelSeries"),
        ("corsair", "Corsair"),
        ("hyperx", "HyperX"),
        ("asus", "ASUS ROG"),
        ("rog ", "ASUS ROG"),
        ("glorious", "Glorious"),
        ("keychron", "Keychron"),
        ("nuphy", "NuPhy"),
        ("jbl", "JBL"),
        ("sony", "Sony"),
        ("jabra", "Jabra"),
        ("samsung", "Samsung"),
        ("galaxy buds", "Samsung"),
        ("airpods", "Apple"),
        ("playstation", "Sony"),
        ("dualsense", "Sony"),
        ("xbox", "Microsoft / Xbox"),
    ];
    brands
        .iter()
        .find(|(needle, _)| n.contains(needle))
        .map(|(_, brand)| *brand)
}

/// Guess a device category from a product string.
pub fn guess_kind(name: &str) -> WirelessKind {
    let n = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&[
        "earbud",
        "earbuds",
        "buds",
        "airpods",
        "freebuds",
        "galaxy buds",
        "wf-",
        "buds",
    ]) {
        return WirelessKind::Earbuds;
    }
    if has(&[
        "headset",
        "headphone",
        "arctis",
        "kraken",
        "blackshark",
        "barracuda",
        "quantum",
        "g733",
        "g435",
        "g535",
        "g533",
        "g633",
        "g735",
        "cloud",
        "virtuoso",
        "void",
        "alpha",
        "turtle beach",
        "stealth",
        "astro",
    ]) {
        return WirelessKind::Headset;
    }
    if has(&[
        "keyboard",
        "keychron",
        "nuphy",
        "blackwidow",
        "huntsman",
        "deathstalker",
        "ornean",
        "k70",
        "k65",
        "k100",
        "apex",
        "airs75",
        "rainy",
    ]) {
        return WirelessKind::Keyboard;
    }
    if has(&[
        "mouse",
        "mice",
        "mx master",
        "mx anywhere",
        "g pro",
        "g502",
        "g703",
        "g903",
        "g305",
        "g304",
        "gpx",
        "viper",
        "deathadder",
        "basilisk",
        "naga",
        "orochi",
        "m650",
        "lift",
        "aerox",
        "rival",
        "superlight",
    ]) {
        return WirelessKind::Mouse;
    }
    if has(&[
        "controller",
        "gamepad",
        "dualsense",
        "dualshock",
        "xbox wireless",
        "8bitdo",
        "pro controller",
        "joy-con",
        "stratus",
        "flydigi",
        "gamesir",
    ]) {
        return WirelessKind::Gamepad;
    }
    if has(&[
        "speaker",
        "soundbar",
        "jbl go",
        "jbl flip",
        "jbl charge",
        "bose soundlink",
    ]) {
        return WirelessKind::Speaker;
    }
    WirelessKind::Other
}

/// Category from a Bluetooth Class of Device value.
pub fn kind_from_class_of_device(cod: u32) -> WirelessKind {
    let major = (cod >> 8) & 0x1F;
    let minor = (cod >> 2) & 0x3F;
    match major {
        0x04 => WirelessKind::Headset,
        0x05 if minor & 0x0F == 0x01 || minor & 0x0F == 0x02 => WirelessKind::Gamepad,
        0x05 if minor >> 4 == 1 => WirelessKind::Keyboard,
        0x05 if minor >> 4 == 2 => WirelessKind::Mouse,
        _ => WirelessKind::Other,
    }
}

/// Merge the top-level HID collection usages of one product into a category.
/// Mouse beats gamepad beats keyboard, matching the reference projects.
pub fn kind_from_usages(usages: &[(u16, u16)]) -> WirelessKind {
    let (mut mouse, mut pad, mut kbd) = (false, false, false);
    for &(page, usage) in usages {
        if page != 0x01 {
            continue;
        }
        mouse |= usage == 0x02;
        pad |= usage == 0x04 || usage == 0x05;
        kbd |= usage == 0x06;
    }
    if mouse {
        WirelessKind::Mouse
    } else if pad {
        WirelessKind::Gamepad
    } else if kbd {
        WirelessKind::Keyboard
    } else {
        WirelessKind::Other
    }
}

/// Clean a raw product string into a display name.
pub fn clean_product_name(raw: &str) -> String {
    let mut n = raw.trim().trim_end_matches('\0').trim().to_string();
    for suffix in [
        " Dongle",
        " (Wired)",
        " (Wireless)",
        " Receiver",
        " HyperSpeed Dongle",
        " Hands-Free AG",
        " Hands-Free",
        " Avrcp Transport",
        " Stereo",
        " Audio Gateway",
    ] {
        if n.len() > suffix.len() && n.ends_with(suffix) {
            n.truncate(n.len() - suffix.len());
        }
    }
    n.trim().to_string()
}

// ---------------------------------------------------------------------------
// Protocol decoders (pure, testable with synthetic frames)
// ---------------------------------------------------------------------------

/// Interpolate a percentage from a voltage table (descending millivolts and
/// descending percentages). Out-of-range values clamp to the table ends.
pub fn interpolate_voltage(mv: u16, table: &[(u16, u8)]) -> u8 {
    if table.is_empty() {
        return 0;
    }
    let mv = mv as i32;
    if mv >= table[0].0 as i32 {
        return table[0].1;
    }
    for pair in table.windows(2) {
        let (v_hi, p_hi) = (pair[0].0 as i32, pair[0].1 as i32);
        let (v_lo, p_lo) = (pair[1].0 as i32, pair[1].1 as i32);
        if mv >= v_lo {
            let span = (v_hi - v_lo).max(1);
            let pct = p_lo + (p_hi - p_lo) * (mv - v_lo) / span;
            return pct.clamp(0, 100) as u8;
        }
    }
    table[table.len() - 1].1
}

const LI_ION_TABLE: [(u16, u8); 14] = [
    (4186, 100),
    (4067, 90),
    (3989, 80),
    (3922, 70),
    (3859, 60),
    (3811, 50),
    (3778, 40),
    (3751, 30),
    (3717, 20),
    (3671, 10),
    (3646, 5),
    (3579, 2),
    (3500, 0),
    (3300, 0),
];

/// Typical Li-ion cell voltage to percentage for mice and keyboards.
pub fn li_ion_percent(mv: u16) -> u8 {
    interpolate_voltage(mv, &LI_ION_TABLE)
}

const HEADSET_DEFAULT_TABLE: [(u16, u8); 6] = [
    (4100, 100),
    (3850, 50),
    (3780, 30),
    (3730, 20),
    (3650, 5),
    (3300, 0),
];

/// Logitech G headset voltage to percentage, with model-specific curves where
/// the references document one.
pub fn logitech_headset_percent(pid: u16, mv: u16) -> u8 {
    const G533: [(u16, u8); 6] = [
        (4200, 100),
        (3850, 50),
        (3790, 30),
        (3750, 20),
        (3680, 5),
        (3330, 0),
    ];
    const G633: [(u16, u8); 8] = [
        (4100, 100),
        (3950, 80),
        (3850, 60),
        (3750, 40),
        (3650, 20),
        (3500, 10),
        (3300, 5),
        (3150, 0),
    ];
    const G733: [(u16, u8); 21] = [
        (4175, 100),
        (4127, 95),
        (4086, 90),
        (4054, 85),
        (4001, 80),
        (3968, 75),
        (3944, 70),
        (3914, 65),
        (3875, 60),
        (3840, 55),
        (3818, 50),
        (3800, 45),
        (3783, 40),
        (3771, 35),
        (3759, 30),
        (3744, 25),
        (3725, 20),
        (3695, 15),
        (3675, 10),
        (3630, 5),
        (3341, 0),
    ];
    const PRO_X: [(u16, u8); 21] = [
        (4102, 100),
        (4046, 95),
        (3993, 90),
        (3950, 85),
        (3915, 80),
        (3877, 75),
        (3838, 70),
        (3809, 65),
        (3789, 60),
        (3772, 55),
        (3758, 50),
        (3747, 45),
        (3736, 40),
        (3722, 35),
        (3707, 30),
        (3687, 25),
        (3661, 20),
        (3644, 15),
        (3548, 10),
        (3426, 5),
        (3293, 0),
    ];
    match pid {
        0x0A66 => interpolate_voltage(mv, &G533),
        0x0A5C | 0x0A89 | 0x0A5B | 0x0A87 | 0x0AFE => interpolate_voltage(mv, &G633),
        0x0AB5 => interpolate_voltage(mv, &G733),
        0x0AAA | 0x0ABA => interpolate_voltage(mv, &PRO_X),
        _ => interpolate_voltage(mv, &HEADSET_DEFAULT_TABLE),
    }
}

/// Logitech HID++ 2.0 battery status (UNIFIED_BATTERY 0x1004, function 1).
/// Params: `[soc, level, status]`.
pub fn parse_hidpp_unified_battery(params: &[u8]) -> Option<BatteryReading> {
    if params.len() < 3 {
        return None;
    }
    let (soc, level, status) = (params[0], params[1], params[2]);
    let percent = if (1..=100).contains(&soc) {
        soc
    } else {
        // Coarse fallback levels defined by the feature.
        if level & 8 != 0 {
            100
        } else if level & 4 != 0 {
            60
        } else if level & 2 != 0 {
            20
        } else if level & 1 != 0 {
            5
        } else {
            return None;
        }
    };
    let charging = matches!(status, 1..=3);
    let full = status == 3 || percent >= 100;
    Some(BatteryReading {
        percent,
        charging,
        full,
    })
}

/// Logitech HID++ 2.0 BATTERY_STATUS (0x1000, function 0).
pub fn parse_hidpp_battery_status(params: &[u8]) -> Option<BatteryReading> {
    if params.len() < 3 {
        return None;
    }
    let status = params[2];
    let mut percent = params[0];
    if percent == 0 && status == 3 {
        percent = 100;
    }
    if percent > 100 && status != 3 {
        return None;
    }
    let charging = (1..=4).contains(&status);
    let full = status == 3;
    Some(BatteryReading {
        percent: percent.min(100),
        charging,
        full,
    })
}

/// Logitech HID++ 2.0 BATTERY_VOLTAGE (0x1001, function 0).
/// Params: `[mv_hi, mv_lo, status_flags]`.
pub fn parse_hidpp_battery_voltage(params: &[u8]) -> Option<BatteryReading> {
    if params.len() < 3 {
        return None;
    }
    let mv = ((params[0] as u16) << 8) | params[1] as u16;
    if mv == 0 {
        return None;
    }
    let charging = params[2] & 0x80 != 0;
    Some(BatteryReading {
        percent: li_ion_percent(mv),
        charging,
        full: false,
    })
}

/// Logitech HID++ 2.0 ADC measurement (0x1F20, function 0) used by G headsets.
pub fn parse_hidpp_adc_measurement(pid: u16, params: &[u8]) -> Option<BatteryReading> {
    if params.len() < 3 {
        return None;
    }
    let mv = ((params[0] as u16) << 8) | params[1] as u16;
    if mv == 0 {
        return None;
    }
    Some(BatteryReading {
        percent: logitech_headset_percent(pid, mv),
        charging: params[2] == 0x03,
        full: false,
    })
}

/// Logitech HID++ 1.0 register replies (feature 0x81).
/// Register 0x0D: `[percent, ..., charging]`; register 0x07: level 1..7.
pub fn parse_hidpp_battery_10(register: u8, params: &[u8]) -> Option<BatteryReading> {
    match register {
        0x0D if params.len() >= 3 => {
            let percent = params[0];
            if percent == 0 || percent > 100 {
                return None;
            }
            let charging = (0x21..=0x26).contains(&params[2]);
            Some(BatteryReading {
                percent,
                charging,
                full: false,
            })
        }
        0x07 if params.len() >= 2 => {
            const LEVELS: [u8; 8] = [0, 5, 10, 20, 35, 50, 75, 100];
            let level = params[0];
            if level == 0 {
                return None;
            }
            let percent = LEVELS[(level as usize).min(7)];
            let charging = (0x21..=0x26).contains(&params[1]);
            Some(BatteryReading {
                percent,
                charging,
                full: percent == 100,
            })
        }
        _ => None,
    }
}

/// HID++ 2.0 device type byte (DEVICE_NAME feature function 2).
pub fn kind_from_hidpp_type(ty: u8) -> WirelessKind {
    match ty {
        0x00 | 0x02 => WirelessKind::Keyboard,
        0x03..=0x05 => WirelessKind::Mouse,
        0x08 => WirelessKind::Headset,
        0x0B | 0x0C => WirelessKind::Gamepad,
        _ => WirelessKind::Other,
    }
}

/// Razer battery reply arguments (`args[1]` is 0..255). Rounded to a percent.
pub fn parse_razer_battery(args: &[u8]) -> Option<BatteryReading> {
    if args.len() < 2 {
        return None;
    }
    let raw = args[1] as u32;
    let percent = ((raw * 100 + 127) / 255).min(100) as u8;
    Some(BatteryReading {
        percent,
        charging: false,
        full: percent >= 100,
    })
}

/// Razer charging reply (`args[1] == 1` while charging).
pub fn parse_razer_charging(args: &[u8]) -> Option<bool> {
    args.get(1).map(|&v| v == 1)
}

/// Razer transaction ids to try for a product. Keyboard models answer on a
/// fixed id; mice and other devices cycle through the known ids.
pub fn razer_keyboard_tid(pid: u16) -> Option<u8> {
    Some(match pid {
        0x025C | 0x0271 | 0x0290 | 0x0296 | 0x02BA | 0x02C9 | 0x02D2 | 0x02D5 => 0x9F,
        0x0258 | 0x0292 | 0x0298 | 0x02B9 | 0x02CD | 0x02D4 | 0x02D7 => 0x1F,
        0x025A => 0x3F,
        _ => return None,
    })
}

pub fn razer_tids(pid: u16) -> Vec<u8> {
    match razer_keyboard_tid(pid) {
        Some(tid) => vec![tid],
        None => vec![0x1F, 0x3F, 0xFF, 0x08, 0x9F],
    }
}

/// Build a 91-byte Razer feature report (report id 0 + 90-byte payload).
pub fn build_razer_report(tid: u8, class: u8, cmd: u8, size: u8, args: &[u8]) -> Vec<u8> {
    let mut rep = vec![0u8; 91];
    let r = &mut rep[1..];
    r[1] = tid;
    r[5] = size;
    r[6] = class;
    r[7] = cmd;
    let n = args.len().min(80);
    r[8..8 + n].copy_from_slice(&args[..n]);
    let crc = r[2..88].iter().fold(0u8, |a, b| a ^ b);
    r[88] = crc;
    rep
}

/// Outcome of decoding a Razer response frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RazerReply {
    /// Response payload (`args[8..88]`).
    Ok,
    Offline,
    Unsupported,
    /// Response did not match the request (mailbox shared with other software).
    Mismatch,
}

/// Validate a Razer feature report returned by the device.
pub fn check_razer_response(
    resp: &[u8],
    tid: u8,
    class: u8,
    cmd: u8,
    size: u8,
) -> Option<(RazerReply, Vec<u8>)> {
    if resp.len() < 91 {
        return None;
    }
    let a = &resp[1..];
    let crc = a[2..88].iter().fold(0u8, |x, y| x ^ y);
    if a[1] != tid
        || a[2] != 0
        || a[3] != 0
        || a[4] != 0
        || a[5] != size
        || a[6] != class
        || a[7] != cmd
        || a[88] != crc
    {
        return Some((RazerReply::Mismatch, Vec::new()));
    }
    match a[0] {
        0x02 => Some((RazerReply::Ok, a[8..88].to_vec())),
        0x04 => Some((RazerReply::Offline, Vec::new())),
        0x03 | 0x05 => Some((RazerReply::Unsupported, Vec::new())),
        _ => Some((RazerReply::Mismatch, Vec::new())),
    }
}

/// DriverCore / LAMZU family (vendor 0x373E, or LAMZU 0x37B0) feature-0
/// query: `00 00 00 02 02 00 83`. Decodes either layout of the reply.
pub fn parse_drivercore_reply(report: &[u8]) -> Option<Result<BatteryReading, ()>> {
    // `Err(())` means the receiver answered but the device is offline.
    let (st, chg, lvl) =
        if report.len() >= 9 && report[4] == 0x02 && report[6] == 0x83 && report[0] == 0x00 {
            (report[1], report[7], report[8])
        } else if report.len() >= 8 && report[3] == 0x02 && report[5] == 0x83 {
            (report[0], report[6], report[7])
        } else {
            return None;
        };
    match st {
        0xA0 => Some(Err(())),
        0xA1 | 0xA2 if lvl == 0 && chg == 0 => Some(Err(())),
        0xA1 | 0xA2 if lvl <= 100 => Some(Ok(BatteryReading {
            percent: lvl,
            charging: chg == 0x01,
            full: lvl == 100 && chg == 0x01,
        })),
        _ => None,
    }
}

/// Products whose battery Windows exposes as a HID battery device (HidBatt).
/// Only explicitly listed IDs are read, so a UPS or laptop battery is never
/// mistaken for a wireless peripheral.
pub const HID_BATTERY_DEVICES: [(u16, u16, &str, WirelessKind); 2] = [
    (0x3654, 0x4A55, "QCY H3 Pro", WirelessKind::Headset),
    (0x046D, 0x0A66, "Logitech G533", WirelessKind::Headset),
];

/// Standard HID battery level from capacity values.
pub fn level_from_capacities(capacity: u32, full: u32) -> Option<u8> {
    if full == 0 || full == u32::MAX || capacity == u32::MAX {
        return None;
    }
    let pct = ((capacity as u64 * 100 + full as u64 / 2) / full as u64).min(100) as u8;
    Some(pct)
}

/// Convert a Generic Device Controls battery value to a percentage, using the
/// report's logical range. Apple devices report plain percentages.
pub fn generic_hid_percent(vid: u16, value: u32, logical_min: i32, logical_max: i32) -> Option<u8> {
    if vid == 0x05AC && value <= 100 {
        return Some(value as u8);
    }
    if logical_max > logical_min {
        let span = (logical_max - logical_min) as i64;
        let v = value as i64 - logical_min as i64;
        Some(((v * 100 / span).clamp(0, 100)) as u8)
    } else if value <= 100 {
        Some(value as u8)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Device polling entry point
// ---------------------------------------------------------------------------

/// Poll all supported wireless devices. Blocking; call from a worker thread.
/// Returns an empty list on platforms where monitoring is unavailable.
pub fn poll_devices() -> Vec<WirelessDevice> {
    #[cfg(windows)]
    {
        crate::wireless_win::poll_devices()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// True on platforms with real device polling.
pub fn is_supported() -> bool {
    cfg!(windows)
}

// ---------------------------------------------------------------------------
// State tracking: sleep, disconnect grace, stale readings, deduplication
// ---------------------------------------------------------------------------

/// Keeps last-known devices between polls so a missed poll does not drop a
/// device, and so receiver devices show as asleep with their last reading.
#[derive(Default)]
pub struct DeviceTracker {
    devices: Vec<WirelessDevice>,
    last_poll_ts: i64,
}

impl DeviceTracker {
    pub fn devices(&self) -> &[WirelessDevice] {
        &self.devices
    }

    /// A device that is present in the list must be seen again within this
    /// many seconds before it is treated as disconnected (a single missed poll
    /// never disconnects it).
    pub const MISS_GRACE_SECS: i64 = 45;

    /// Disconnected entries are removed after this many seconds, so stale
    /// hardware does not stay in the list forever. Reconnects create a fresh
    /// connected entry with the same stable id.
    pub const DISCONNECTED_KEEP_SECS: i64 = 3600;

    /// Merge one poll result into the tracked list.
    pub fn update(&mut self, mut fresh: Vec<WirelessDevice>, now: i64) -> Vec<WirelessDevice> {
        // Drop duplicates inside one poll (same stable id), preferring a
        // connected entry with a live reading.
        let mut deduped: Vec<WirelessDevice> = Vec::with_capacity(fresh.len());
        for dev in fresh.drain(..) {
            if let Some(existing) = deduped.iter_mut().find(|d| d.id == dev.id) {
                if (!existing.connected && dev.connected)
                    || (existing.percent.is_none() && dev.percent.is_some())
                {
                    *existing = dev;
                }
            } else {
                deduped.push(dev);
            }
        }

        for dev in &mut deduped {
            dev.last_seen_ts = now;
            if dev.connected && !dev.sleeping && dev.percent.is_some() {
                dev.last_reading_ts = Some(now);
                dev.stale = false;
            } else if dev.sleeping || !dev.connected {
                // Keep the previous timestamp of the last valid reading.
                if let Some(prev) = self.devices.iter().find(|d| d.id == dev.id) {
                    dev.last_reading_ts = prev.last_reading_ts;
                    if dev.percent.is_none() {
                        dev.percent = prev.percent;
                    }
                }
                // A sleeping device is never shown as charging or full.
                if dev.sleeping {
                    dev.charging = false;
                    dev.full = false;
                }
            }
            if dev.percent.is_some() {
                dev.stale = dev
                    .last_reading_ts
                    .is_some_and(|ts| now.saturating_sub(ts) > WirelessDevice::STALE_AFTER_SECS);
            }
        }

        let mut merged = deduped.clone();
        for prev in &self.devices {
            if deduped.iter().any(|d| d.id == prev.id) {
                continue;
            }
            let mut held = prev.clone();
            let missing_for = now.saturating_sub(prev.last_seen_ts);
            if prev.connected && prev.connection != ConnectionType::Bluetooth {
                if missing_for <= Self::MISS_GRACE_SECS {
                    // Brief miss: keep the entry exactly as it was.
                    merged.push(held);
                } else {
                    // Hardware is gone: mark disconnected after the grace window.
                    held.connected = false;
                    held.sleeping = false;
                    held.stale = true;
                    merged.push(held);
                }
            } else {
                if prev.connection == ConnectionType::Bluetooth && missing_for <= 20 {
                    merged.push(held);
                } else {
                    held.connected = false;
                    held.sleeping = false;
                    held.stale = true;
                    merged.push(held);
                }
            }
        }

        merged.retain(|d| {
            d.connected || now.saturating_sub(d.last_seen_ts) <= Self::DISCONNECTED_KEEP_SECS
        });
        merged.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then_with(|| a.kind.label().cmp(b.kind.label()))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.id.cmp(&b.id))
        });
        self.devices = merged.clone();
        self.last_poll_ts = now;
        merged
    }
}

// ---------------------------------------------------------------------------
// Low-battery alerts
// ---------------------------------------------------------------------------

/// A low-battery notification request for one device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LowBatteryAlert {
    pub device_id: String,
    pub text: String,
    pub percent: u8,
}

#[derive(Default)]
struct AlertRecord {
    last_ts: i64,
    last_percent: u8,
}

/// Tracks which devices have already been announced as low, so a device is
/// not announced on every poll. Recovers (re-arms) after charging starts or
/// the level rises above the threshold, and allows a repeat after the cooldown
/// when the level has dropped clearly further.
#[derive(Default)]
pub struct AlertTracker {
    records: HashMap<String, AlertRecord>,
}

impl AlertTracker {
    /// Returns alerts for devices that need a notification now.
    pub fn evaluate(
        &mut self,
        devices: &[WirelessDevice],
        enabled: bool,
        threshold: u8,
        cooldown_secs: i64,
        now: i64,
    ) -> Vec<LowBatteryAlert> {
        let mut alerts = Vec::new();
        let mut rearmed: Vec<String> = Vec::new();
        for dev in devices {
            let Some(pct) = dev.percent else {
                continue;
            };
            if !dev.is_fresh(now) {
                continue;
            }
            let recovered = dev.charging || pct > threshold.saturating_add(5);
            if recovered {
                rearmed.push(dev.id.clone());
                continue;
            }
            if !enabled || pct > threshold {
                continue;
            }
            match self.records.get_mut(&dev.id) {
                None => {
                    self.records.insert(
                        dev.id.clone(),
                        AlertRecord {
                            last_ts: now,
                            last_percent: pct,
                        },
                    );
                    alerts.push(LowBatteryAlert {
                        device_id: dev.id.clone(),
                        text: format!("Low battery - {}\nBattery level: {}%", dev.name, pct),
                        percent: pct,
                    });
                }
                Some(rec) => {
                    let elapsed = now.saturating_sub(rec.last_ts);
                    if elapsed >= cooldown_secs && pct.saturating_add(5) <= rec.last_percent {
                        rec.last_ts = now;
                        rec.last_percent = pct;
                        alerts.push(LowBatteryAlert {
                            device_id: dev.id.clone(),
                            text: format!("Low battery - {}\nBattery level: {}%", dev.name, pct),
                            percent: pct,
                        });
                    }
                }
            }
        }
        for id in rearmed {
            self.records.remove(&id);
        }
        alerts
    }

    /// Re-arm one device (used when the user clears or a device disconnects
    /// and reconnects at a healthy level).
    pub fn forget(&mut self, id: &str) {
        self.records.remove(id);
    }

    pub fn clear(&mut self) {
        self.records.clear();
    }
}

// ---------------------------------------------------------------------------
// Battery history estimates
// ---------------------------------------------------------------------------

/// Minimal history point used for estimates (independent of SQLite).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistoryPoint {
    pub ts: i64,
    pub percent: Option<u8>,
    pub charging: bool,
    pub connected: bool,
}

/// Estimate remaining time until empty from real discharging samples.
/// Needs at least 20 minutes of data and a 3% drop; otherwise returns `None`.
/// This is an estimate, never a guaranteed value.
pub fn estimate_remaining(history: &[HistoryPoint], now: i64) -> Option<u64> {
    let window_start = now - 6 * 3600;
    let points: Vec<(i64, u8)> = history
        .iter()
        .filter(|h| {
            h.ts >= window_start && h.connected && !h.charging && h.percent.is_some() && h.ts <= now
        })
        .map(|h| (h.ts, h.percent.unwrap_or(0)))
        .collect();
    let &(first_ts, first_pct) = points.first()?;
    let &(last_ts, last_pct) = points.last()?;
    let elapsed = last_ts - first_ts;
    if elapsed < 20 * 60 {
        return None;
    }
    let drop = first_pct.saturating_sub(last_pct) as f64;
    if drop < 3.0 {
        return None;
    }
    let pct_per_sec = drop / elapsed as f64;
    if pct_per_sec <= 0.0 || pct_per_sec > 1.0 / 30.0 {
        return None;
    }
    let remaining = (last_pct as f64 / pct_per_sec).max(0.0) as u64;
    Some(remaining.min(30 * 24 * 3600))
}

/// Estimate time until full while charging. Needs at least 5 minutes of
/// charging samples and a 2% rise; otherwise returns `None`.
pub fn estimate_full(history: &[HistoryPoint], now: i64) -> Option<u64> {
    let window_start = now - 6 * 3600;
    let points: Vec<(i64, u8)> = history
        .iter()
        .filter(|h| {
            h.ts >= window_start && h.connected && h.charging && h.percent.is_some() && h.ts <= now
        })
        .map(|h| (h.ts, h.percent.unwrap_or(0)))
        .collect();
    let &(first_ts, first_pct) = points.first()?;
    let &(last_ts, last_pct) = points.last()?;
    let elapsed = last_ts - first_ts;
    if elapsed < 5 * 60 || last_pct >= 100 {
        return None;
    }
    let rise = last_pct.saturating_sub(first_pct) as f64;
    if rise < 2.0 {
        return None;
    }
    let pct_per_sec = rise / elapsed as f64;
    let remaining = ((100 - last_pct) as f64 / pct_per_sec).max(0.0) as u64;
    Some(remaining.min(12 * 3600))
}

/// Human text for a confidence-aware estimate, always marked as an estimate.
pub fn estimate_text(seconds: u64) -> String {
    let mins = seconds / 60;
    if mins < 1 {
        "in under a minute (estimate)".to_string()
    } else if mins < 60 {
        format!("~{mins} min (estimate)")
    } else {
        let h = mins / 60;
        let m = mins % 60;
        if m == 0 {
            format!("~{h} h (estimate)")
        } else {
            format!("~{h} h {m} min (estimate)")
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, name: &str, pct: Option<u8>) -> WirelessDevice {
        WirelessDevice {
            id: id.to_string(),
            name: name.to_string(),
            percent: pct,
            connected: true,
            last_reading_ts: Some(1000),
            last_seen_ts: 1000,
            ..Default::default()
        }
    }

    #[test]
    fn brand_and_kind_matching() {
        assert_eq!(brand_name(0x046D), Some("Logitech"));
        assert_eq!(brand_name(0x1532), Some("Razer"));
        assert_eq!(brand_name(0xFFFF), None);
        assert_eq!(brand_from_name("JBL Quantum 800"), Some("JBL"));
        assert_eq!(guess_kind("Logitech MX Master 3S"), WirelessKind::Mouse);
        assert_eq!(guess_kind("Keychron K3 keyboard"), WirelessKind::Keyboard);
        assert_eq!(guess_kind("Arctis Nova Pro headset"), WirelessKind::Headset);
        assert_eq!(
            guess_kind("Galaxy Buds2 Pro earbuds"),
            WirelessKind::Earbuds
        );
        assert_eq!(
            guess_kind("DualSense Wireless Controller"),
            WirelessKind::Gamepad
        );
        assert_eq!(guess_kind("JBL Go 3 Speaker"), WirelessKind::Speaker);
        assert_eq!(guess_kind("Mystery Box"), WirelessKind::Other);
    }

    #[test]
    fn kind_from_hid_usages_prefers_mouse_over_keyboard() {
        assert_eq!(
            kind_from_usages(&[(0x01, 0x06), (0x01, 0x02)]),
            WirelessKind::Mouse
        );
        assert_eq!(kind_from_usages(&[(0x01, 0x05)]), WirelessKind::Gamepad);
        assert_eq!(kind_from_usages(&[(0x01, 0x06)]), WirelessKind::Keyboard);
        assert_eq!(kind_from_usages(&[(0xFF00, 0x01)]), WirelessKind::Other);
    }

    #[test]
    fn kind_from_bluetooth_class_of_device() {
        assert_eq!(kind_from_class_of_device(0x00240414), WirelessKind::Headset);
        // Peripheral (0x05), mouse (minor 2 -> bits 4..8 = 2).
        assert_eq!(kind_from_class_of_device(0x00000580), WirelessKind::Mouse);
        // Peripheral, keyboard (minor 1 -> bits 4..8 = 1).
        assert_eq!(
            kind_from_class_of_device(0x00000540),
            WirelessKind::Keyboard
        );
    }

    #[test]
    fn product_names_are_cleaned() {
        assert_eq!(
            clean_product_name("Razer HyperSpeed Dongle"),
            "Razer HyperSpeed"
        );
        assert_eq!(
            clean_product_name("Logitech G Pro Wireless Receiver"),
            "Logitech G Pro Wireless"
        );
        assert_eq!(clean_product_name("  JBL Flip 5 Stereo "), "JBL Flip 5");
    }

    #[test]
    fn hidpp_unified_battery_decoding() {
        // 72%, charging.
        assert_eq!(
            parse_hidpp_unified_battery(&[72, 0, 1]),
            Some(BatteryReading {
                percent: 72,
                charging: true,
                full: false
            })
        );
        // 100% and status 3 = fully charged.
        assert_eq!(
            parse_hidpp_unified_battery(&[100, 0, 3]),
            Some(BatteryReading {
                percent: 100,
                charging: true,
                full: true
            })
        );
        // SOC 0 with coarse "full" bit.
        assert_eq!(
            parse_hidpp_unified_battery(&[0, 8, 0]).map(|r| r.percent),
            Some(100)
        );
        assert_eq!(parse_hidpp_unified_battery(&[0, 0, 0]), None);
        assert_eq!(parse_hidpp_unified_battery(&[50]), None);
        // Invalid SOC is rejected, not shown as 200%.
        assert_eq!(parse_hidpp_unified_battery(&[200, 0, 0]), None);
    }

    #[test]
    fn hidpp_battery_status_and_voltage_decoding() {
        let r = parse_hidpp_battery_status(&[65, 0, 1]).unwrap();
        assert_eq!(r.percent, 65);
        assert!(r.charging);
        // Status 3 with zero SOC means full.
        let full = parse_hidpp_battery_status(&[0, 0, 3]).unwrap();
        assert_eq!(full.percent, 100);
        assert!(full.full);
        // Out-of-range percentage without full status is rejected.
        assert!(parse_hidpp_battery_status(&[150, 0, 0]).is_none());

        let v = parse_hidpp_battery_voltage(&[0x0F, 0x0A, 0x80]).unwrap();
        assert!(v.charging);
        // 0x0F0A = 3850 mV, between the 50% (3811 mV) and 60% (3859 mV) points.
        assert_eq!(v.percent, 58);
        assert!(parse_hidpp_battery_voltage(&[0, 0, 0]).is_none());
    }

    #[test]
    fn hidpp_legacy_registers() {
        let r = parse_hidpp_battery_10(0x0D, &[80, 0, 0x22]).unwrap();
        assert_eq!(r.percent, 80);
        assert!(r.charging);
        let r = parse_hidpp_battery_10(0x07, &[7, 0x21]).unwrap();
        assert_eq!(r.percent, 100);
        assert!(r.charging);
        assert!(parse_hidpp_battery_10(0x0D, &[0, 0, 0x22]).is_none());
        assert!(parse_hidpp_battery_10(0x0D, &[120, 0, 0x22]).is_none());
        assert!(parse_hidpp_battery_10(0x07, &[0, 0]).is_none());
    }

    #[test]
    fn voltage_tables_clamp_and_interpolate() {
        assert_eq!(li_ion_percent(4200), 100);
        assert_eq!(li_ion_percent(3000), 0);
        let mid = li_ion_percent(3859);
        assert_eq!(mid, 60);
        assert_eq!(logitech_headset_percent(0x0AB5, 4175), 100);
        assert_eq!(logitech_headset_percent(0x0AB5, 3000), 0);
        assert!(logitech_headset_percent(0x0A66, 3800) > 0);
    }

    #[test]
    fn razer_report_build_and_response_validation() {
        let rep = build_razer_report(0x1F, 0x07, 0x80, 0x02, &[]);
        assert_eq!(rep.len(), 91);
        assert_eq!(rep[0], 0);
        assert_eq!(rep[1 + 1], 0x1F);
        assert_eq!(rep[1 + 6], 0x07);
        assert_eq!(rep[1 + 7], 0x80);
        let crc = rep[1 + 2..1 + 88].iter().fold(0u8, |a, b| a ^ b);
        assert_eq!(rep[1 + 88], crc);

        // Build a successful reply.
        let mut resp = vec![0u8; 91];
        resp[1] = 0x02;
        resp[1 + 1] = 0x1F;
        resp[1 + 5] = 0x02;
        resp[1 + 6] = 0x07;
        resp[1 + 7] = 0x80;
        resp[1 + 8 + 1] = 128; // about 50%
        let crc = resp[1 + 2..1 + 88].iter().fold(0u8, |a, b| a ^ b);
        resp[1 + 88] = crc;
        let (reply, args) = check_razer_response(&resp, 0x1F, 0x07, 0x80, 0x02).unwrap();
        assert_eq!(reply, RazerReply::Ok);
        let reading = parse_razer_battery(&args).unwrap();
        assert!((49..=51).contains(&reading.percent));

        // Wrong transaction id is a mailbox mismatch, not a reading.
        let (reply, _) = check_razer_response(&resp, 0x3F, 0x07, 0x80, 0x02).unwrap();
        assert_eq!(reply, RazerReply::Mismatch);
        // Short frame is rejected.
        assert!(check_razer_response(&resp[..50], 0x1F, 0x07, 0x80, 0x02).is_none());
        // Status 4 means the wireless device is offline.
        let mut offline = resp.clone();
        offline[1] = 0x04;
        let crc = offline[1 + 2..1 + 88].iter().fold(0u8, |a, b| a ^ b);
        offline[1 + 88] = crc;
        assert_eq!(
            check_razer_response(&offline, 0x1F, 0x07, 0x80, 0x02)
                .unwrap()
                .0,
            RazerReply::Offline
        );
        assert_eq!(razer_tids(0x0290), vec![0x9F]);
        assert!(razer_tids(0x00A4).contains(&0xFF));
        assert_eq!(parse_razer_charging(&[0, 1]), Some(true));
        assert_eq!(parse_razer_charging(&[0, 0]), Some(false));
        assert_eq!(parse_razer_battery(&[]), None);
    }

    #[test]
    fn drivercore_reply_decoding() {
        let mut frame = [0u8; 65];
        frame[..9].copy_from_slice(&[0, 0xA1, 0, 0, 2, 2, 0x83, 1, 73]);
        // Leading report id 0 -> layout with status at 1, chg 7, level 8.
        assert_eq!(
            parse_drivercore_reply(&frame),
            Some(Ok(BatteryReading {
                percent: 73,
                charging: true,
                full: false
            }))
        );
        let mut no_lead = [0u8; 64];
        no_lead[..8].copy_from_slice(&[0xA2, 0, 0, 2, 2, 0x83, 0, 56]);
        assert_eq!(
            parse_drivercore_reply(&no_lead).unwrap().unwrap().percent,
            56
        );
        let mut offline = [0u8; 9];
        offline[0] = 0;
        offline[1] = 0xA0;
        offline[4] = 2;
        offline[6] = 0x83;
        assert_eq!(parse_drivercore_reply(&offline), Some(Err(())));
        // A query echo or out-of-range level is not a reading.
        assert_eq!(parse_drivercore_reply(&[0, 0, 0, 2, 2, 0, 0x83]), None);
        let mut bad = frame;
        bad[8] = 101;
        assert_eq!(parse_drivercore_reply(&bad), None);
    }

    #[test]
    fn hid_battery_capacity_conversion() {
        assert_eq!(level_from_capacities(57, 100), Some(57));
        assert_eq!(level_from_capacities(2999, 4000), Some(75));
        assert_eq!(level_from_capacities(110, 100), Some(100));
        assert_eq!(level_from_capacities(50, 0), None);
        assert_eq!(level_from_capacities(u32::MAX, 100), None);
    }

    #[test]
    fn generic_hid_percent_uses_logical_range() {
        assert_eq!(generic_hid_percent(0x1234, 50, 0, 100), Some(50));
        assert_eq!(generic_hid_percent(0x1234, 128, 0, 255), Some(50));
        assert_eq!(generic_hid_percent(0x05AC, 80, 0, 255), Some(80));
        assert_eq!(generic_hid_percent(0x1234, 200, 0, 0), None);
    }

    // -- Device state -------------------------------------------------------

    #[test]
    fn device_states_reflect_reading_and_freshness() {
        let now = 2000;
        let mut d = dev("a", "Mouse", Some(15));
        d.last_reading_ts = Some(now - 5);
        assert_eq!(d.state(20, now), DeviceState::Low);
        assert_eq!(d.dock_text(20, now), "15%");

        d.charging = true;
        assert_eq!(d.state(20, now), DeviceState::Charging);
        d.percent = Some(100);
        d.full = true;
        assert_eq!(d.state(20, now), DeviceState::Full);

        let mut unavailable = dev("b", "Keyboard", None);
        unavailable.last_reading_ts = None;
        assert_eq!(unavailable.state(20, now), DeviceState::Unavailable);
        assert_eq!(unavailable.dock_text(20, now), "--");

        let mut unsupported = dev("c", "Speaker", None);
        unsupported.source = ReadingSource::Unsupported;
        assert_eq!(unsupported.state(20, now), DeviceState::Unsupported);

        // A reading older than the stale window is never shown as live.
        let mut stale = dev("d", "Mouse", Some(80));
        stale.last_reading_ts = Some(now - 1000);
        stale.stale = true;
        assert_eq!(stale.state(20, now), DeviceState::Sleeping);
        assert!(!stale.is_fresh(now));

        // Disconnected keeps the last reading but reports its state.
        let mut gone = dev("e", "Mouse", Some(80));
        gone.connected = false;
        assert_eq!(gone.state(20, now), DeviceState::Disconnected);
        assert!(!gone.is_fresh(now));
    }

    // -- Tracker / dedup / identity ----------------------------------------

    #[test]
    fn duplicates_in_one_poll_are_merged_preferring_live_reading() {
        let mut tracker = DeviceTracker::default();
        let offline = WirelessDevice {
            id: "razer:0290".into(),
            name: "DSV2 Pro".into(),
            connected: false,
            percent: None,
            ..Default::default()
        };
        let live = WirelessDevice {
            id: "razer:0290".into(),
            name: "DSV2 Pro".into(),
            connected: true,
            percent: Some(88),
            ..Default::default()
        };
        let out = tracker.update(vec![offline, live], 1000);
        assert_eq!(out.len(), 1);
        assert!(out[0].connected);
        assert_eq!(out[0].percent, Some(88));
        assert_eq!(out[0].last_reading_ts, Some(1000));
    }

    #[test]
    fn identity_is_stable_across_polls() {
        let mut tracker = DeviceTracker::default();
        let first = tracker.update(
            vec![WirelessDevice {
                id: "logi:unit:1234ABCD".into(),
                name: "MX Master 3S".into(),
                percent: Some(90),
                ..Default::default()
            }],
            1000,
        );
        let second = tracker.update(
            vec![WirelessDevice {
                id: "logi:unit:1234ABCD".into(),
                name: "MX Master 3S (renamed by device)".into(),
                percent: Some(89),
                ..Default::default()
            }],
            1015,
        );
        assert_eq!(first[0].id, "logi:unit:1234ABCD");
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].id, first[0].id);
        assert_eq!(second[0].last_reading_ts, Some(1015));
    }

    #[test]
    fn multiple_devices_of_the_same_kind_keep_separate_ids() {
        let mut tracker = DeviceTracker::default();
        let out = tracker.update(
            vec![
                WirelessDevice {
                    id: "logi:unit:AAAA".into(),
                    name: "Mouse".into(),
                    kind: WirelessKind::Mouse,
                    percent: Some(80),
                    ..Default::default()
                },
                WirelessDevice {
                    id: "logi:unit:BBBB".into(),
                    name: "Mouse".into(),
                    kind: WirelessKind::Mouse,
                    percent: Some(40),
                    ..Default::default()
                },
            ],
            1000,
        );
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn several_devices_update_connect_and_disconnect_independently() {
        let mut tracker = DeviceTracker::default();
        let a = WirelessDevice {
            id: "logi:unit:AAAA".into(),
            name: "Mouse".into(),
            kind: WirelessKind::Mouse,
            percent: Some(80),
            connection: ConnectionType::WirelessReceiver,
            ..Default::default()
        };
        let b = WirelessDevice {
            id: "bt:keyboard".into(),
            name: "Keyboard".into(),
            kind: WirelessKind::Keyboard,
            percent: Some(55),
            connection: ConnectionType::Bluetooth,
            ..Default::default()
        };
        let first = tracker.update(vec![a.clone(), b.clone()], 1000);
        assert_eq!(first.len(), 2);
        assert_eq!(
            first.iter().find(|d| d.id == a.id).unwrap().percent,
            Some(80)
        );
        assert_eq!(
            first.iter().find(|d| d.id == b.id).unwrap().percent,
            Some(55)
        );

        // Mouse battery changes and a third device connects.
        let mut a2 = a.clone();
        a2.percent = Some(78);
        let c = WirelessDevice {
            id: "bt:headset".into(),
            name: "Headset".into(),
            kind: WirelessKind::Headset,
            percent: Some(92),
            connection: ConnectionType::Bluetooth,
            ..Default::default()
        };
        let second = tracker.update(vec![a2, b.clone(), c.clone()], 1015);
        assert_eq!(second.len(), 3);
        assert_eq!(
            second.iter().find(|d| d.id == a.id).unwrap().percent,
            Some(78)
        );
        assert_eq!(
            second.iter().find(|d| d.id == c.id).unwrap().percent,
            Some(92)
        );

        // Keyboard disconnects after the grace window, the other two stay live.
        let third = tracker.update(vec![a.clone(), c.clone()], 1100);
        let kb = third.iter().find(|d| d.id == b.id).unwrap();
        assert!(!kb.connected);
        assert!(third.iter().find(|d| d.id == a.id).unwrap().connected);
        assert!(third.iter().find(|d| d.id == c.id).unwrap().connected);

        // The keyboard reconnects with a fresh reading and no duplicate entry.
        let b2 = WirelessDevice {
            percent: Some(54),
            last_reading_ts: None,
            ..b.clone()
        };
        let fourth = tracker.update(vec![a, b2, c], 1120);
        assert_eq!(fourth.len(), 3);
        assert_eq!(fourth.iter().filter(|d| d.id == b.id).count(), 1);
        let kb = fourth.iter().find(|d| d.id == b.id).unwrap();
        assert!(kb.connected);
        assert_eq!(kb.percent, Some(54));
    }

    #[test]
    fn long_disconnected_devices_are_pruned_then_reconnect_cleanly() {
        let mut tracker = DeviceTracker::default();
        let a = WirelessDevice {
            id: "bt:phone".into(),
            name: "Phone".into(),
            percent: Some(60),
            connection: ConnectionType::Bluetooth,
            ..Default::default()
        };
        tracker.update(vec![a.clone()], 1000);
        // Disconnected after the grace window.
        let gone = tracker.update(vec![], 1100);
        assert_eq!(gone.len(), 1);
        assert!(!gone[0].connected);
        // Removed after the retention window, so stale hardware is not kept.
        let pruned = tracker.update(vec![], 1100 + DeviceTracker::DISCONNECTED_KEEP_SECS + 1);
        assert!(pruned.is_empty());
        // Reconnecting later adds one fresh entry.
        let back = tracker.update(vec![a], 9000);
        assert_eq!(back.len(), 1);
        assert!(back[0].connected);
    }

    #[test]
    fn one_missed_poll_keeps_a_receiver_device_then_marks_it_disconnected() {
        let mut tracker = DeviceTracker::default();
        let base = WirelessDevice {
            id: "logi:0001".into(),
            name: "Logitech Mouse".into(),
            connection: ConnectionType::WirelessReceiver,
            percent: Some(70),
            ..Default::default()
        };
        tracker.update(vec![base.clone()], 1000);
        // 20 s later the poll missed it once: still connected.
        let missed = tracker.update(vec![], 1020);
        assert_eq!(missed.len(), 1);
        assert!(missed[0].connected);
        assert_eq!(missed[0].percent, Some(70));
        // After the grace window the device is disconnected, not invented.
        let gone = tracker.update(vec![], 1100);
        assert_eq!(gone.len(), 1);
        assert!(!gone[0].connected);
        assert!(gone[0].stale);
    }

    #[test]
    fn receiver_offline_device_is_asleep_with_last_reading_and_no_charging() {
        let mut tracker = DeviceTracker::default();
        let live = WirelessDevice {
            id: "logi:unit:AA".into(),
            name: "Mouse".into(),
            connection: ConnectionType::WirelessReceiver,
            percent: Some(64),
            charging: true,
            full: false,
            ..Default::default()
        };
        tracker.update(vec![live], 1000);
        let offline = WirelessDevice {
            id: "logi:unit:AA".into(),
            name: "Mouse".into(),
            connection: ConnectionType::WirelessReceiver,
            connected: false,
            sleeping: true,
            percent: None,
            ..Default::default()
        };
        let out = tracker.update(vec![offline], 1030);
        assert_eq!(out.len(), 1);
        assert!(out[0].sleeping);
        assert_eq!(out[0].percent, Some(64));
        assert_eq!(out[0].last_reading_ts, Some(1000));
        assert!(!out[0].charging);
        assert!(!out[0].full);
    }

    #[test]
    fn stale_reading_detection() {
        let mut tracker = DeviceTracker::default();
        let d = WirelessDevice {
            id: "hid:1".into(),
            name: "Device".into(),
            percent: Some(50),
            ..Default::default()
        };
        tracker.update(vec![d.clone()], 1000);
        // A receiver device that keeps reporting the same cached level is
        // re-stamped only when a fresh poll delivers a reading.
        let out = tracker.update(vec![d], 2500);
        assert_eq!(out[0].last_reading_ts, Some(2500));
        assert!(!out[0].stale);
    }

    // -- Alerts -------------------------------------------------------------

    #[test]
    fn low_battery_alerts_once_with_cooldown_and_rearm() {
        let mut alerts = AlertTracker::default();
        let mut device = dev("mouse", "Wireless Mouse", Some(15));
        device.last_reading_ts = Some(1000);
        let devices = vec![device.clone()];

        // First evaluation fires.
        let a = alerts.evaluate(&devices, true, 20, 3600, 1000);
        assert_eq!(a.len(), 1);
        assert!(a[0].text.contains("Wireless Mouse"));
        assert!(a[0].text.contains("15%"));

        // Next poll at the same level does not fire again.
        assert!(alerts.evaluate(&devices, true, 20, 3600, 1015).is_empty());

        // A clear further drop after the cooldown fires once more.
        let mut lower = device.clone();
        lower.percent = Some(9);
        lower.last_reading_ts = Some(5000);
        let a = alerts.evaluate(&[lower.clone()], true, 20, 3600, 5000);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].percent, 9);

        // Charging re-arms the alert.
        let mut charging = lower.clone();
        charging.charging = true;
        assert!(alerts
            .evaluate(&[charging], true, 20, 3600, 5100)
            .is_empty());
        let mut low_again = device.clone();
        low_again.last_reading_ts = Some(6000);
        let a = alerts.evaluate(&[low_again], true, 20, 3600, 6000);
        assert_eq!(a.len(), 1);
    }

    #[test]
    fn alerts_respect_threshold_preference_stale_and_disconnected() {
        let mut alerts = AlertTracker::default();
        let mut d = dev("kbd", "Keyboard", Some(18));
        d.last_reading_ts = Some(1000);

        // Disabled: no alert.
        assert!(alerts
            .evaluate(&[d.clone()], false, 20, 3600, 1000)
            .is_empty());
        // Threshold of 10: 18% is fine.
        assert!(alerts
            .evaluate(&[d.clone()], true, 10, 3600, 1000)
            .is_empty());
        // Stale reading: never alert.
        let mut stale = d.clone();
        stale.last_reading_ts = Some(100);
        assert!(alerts.evaluate(&[stale], true, 20, 3600, 1000).is_empty());
        // Disconnected: never alert.
        let mut gone = d.clone();
        gone.connected = false;
        assert!(alerts.evaluate(&[gone], true, 20, 3600, 1000).is_empty());
        // Two low devices alert independently.
        let other = dev("mouse", "Mouse", Some(5));
        let out = alerts.evaluate(&[d, other], true, 20, 3600, 1000);
        assert_eq!(out.len(), 2);
    }

    // -- Estimates ----------------------------------------------------------

    #[test]
    fn time_to_empty_needs_enough_real_data() {
        // Too short: no estimate.
        let short = vec![
            HistoryPoint {
                ts: 0,
                percent: Some(80),
                charging: false,
                connected: true,
            },
            HistoryPoint {
                ts: 300,
                percent: Some(70),
                charging: false,
                connected: true,
            },
        ];
        assert!(estimate_remaining(&short, 300).is_none());

        // 30 minutes, 5% drop -> 10%/hour, 75% left -> 7.5 hours.
        let points = vec![
            HistoryPoint {
                ts: 0,
                percent: Some(80),
                charging: false,
                connected: true,
            },
            HistoryPoint {
                ts: 1800,
                percent: Some(75),
                charging: false,
                connected: true,
            },
        ];
        let est = estimate_remaining(&points, 1800).unwrap();
        assert_eq!(est, 7 * 3600 + 30 * 60);
        assert!(estimate_text(est).contains("estimate"));

        // No drop: no invented estimate.
        let flat = vec![
            HistoryPoint {
                ts: 0,
                percent: Some(80),
                charging: false,
                connected: true,
            },
            HistoryPoint {
                ts: 3600,
                percent: Some(80),
                charging: false,
                connected: true,
            },
        ];
        assert!(estimate_remaining(&flat, 3600).is_none());

        // Charging samples are not used for time-to-empty.
        let charging = vec![
            HistoryPoint {
                ts: 0,
                percent: Some(80),
                charging: true,
                connected: true,
            },
            HistoryPoint {
                ts: 3600,
                percent: Some(50),
                charging: true,
                connected: true,
            },
        ];
        assert!(estimate_remaining(&charging, 3600).is_none());
    }

    #[test]
    fn time_to_full_needs_enough_charging_data() {
        let points = vec![
            HistoryPoint {
                ts: 0,
                percent: Some(50),
                charging: true,
                connected: true,
            },
            HistoryPoint {
                ts: 600,
                percent: Some(52),
                charging: true,
                connected: true,
            },
        ];
        let est = estimate_full(&points, 600).unwrap();
        assert!(est > 0);
        // Discharging samples do not count.
        let off = vec![
            HistoryPoint {
                ts: 0,
                percent: Some(50),
                charging: false,
                connected: true,
            },
            HistoryPoint {
                ts: 3600,
                percent: Some(80),
                charging: false,
                connected: true,
            },
        ];
        assert!(estimate_full(&off, 3600).is_none());
        // Already full.
        let full = vec![
            HistoryPoint {
                ts: 0,
                percent: Some(90),
                charging: true,
                connected: true,
            },
            HistoryPoint {
                ts: 3600,
                percent: Some(100),
                charging: true,
                connected: true,
            },
        ];
        assert!(estimate_full(&full, 3600).is_none());
    }
}
