//! Application state, event loop and the main window frame.

use crate::optimizer::{self, OptimizerShared};
use crate::platform;
use crate::theme::{self, Palette, ThemeMode};
use crate::updater::{self, DownloadEvent};
use crate::widgets::{self, Icon, Tone};
use crate::worker::{self, AppEvent, RuntimeConfig, WorkerCmd};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate, TimeZone, Utc};
use deryxen_core::battery::{
    build_chart, compute_stats, BatterySample, BatterySnapshot, BatteryStats, ChartPoint,
    HistoryRange,
};
use deryxen_core::battery_win::{read_battery_snapshot, BatteryDetails};
use deryxen_core::drive_cleaner::{CleanResult, ScanProgress, ScanResult, SpaceNode};
use deryxen_core::format;
use deryxen_core::history::{AppUsageRow, CleanEventRow, HistoryStore};
use deryxen_core::memory::{
    is_elevated, memory_stats, AreaResult, CleanArea, CleanReport, MemoryStats,
};
use deryxen_core::process::ProcessInfo;
use deryxen_core::settings::MemoryWatcherSettings;
use deryxen_core::settings::{AppPaths, HotkeySpec, IntervalUnit, Settings};
use deryxen_core::startup::apply_autostart;
use deryxen_core::update::ReleaseInfo;
use eframe::egui::{
    self, Align, Align2, CornerRadius, Frame, Layout, Margin, RichText, Stroke, TextureHandle,
};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn now_ts() -> i64 {
    Utc::now().timestamp()
}

/// Unix timestamp of local midnight at the start of `day`.
pub(crate) fn local_day_start_ts(day: NaiveDate) -> i64 {
    let Some(naive) = day.and_hms_opt(0, 0, 0) else {
        return day
            .and_hms_opt(0, 0, 0)
            .map(|d| d.and_utc().timestamp())
            .unwrap_or(0);
    };
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|d| d.timestamp())
        .unwrap_or_else(|| naive.and_utc().timestamp())
}

/// Rows shown per page in the Memory Cleaner history table.
pub(crate) const CLEAN_HISTORY_PAGE: u32 = 10;

/// Sidebar brand block (design: 60 px tall, 32 px mark, 14/12 type).
fn sidebar_brand(ui: &mut egui::Ui, p: &Palette, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 60.0), egui::Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    let logo = egui::Rect::from_min_size(
        rect.left_top() + egui::vec2(8.0, 4.0),
        egui::Vec2::splat(32.0),
    );
    painter.rect_filled(logo, CornerRadius::same(theme::RADIUS_MD), p.accent);
    let mark_rect = egui::Rect::from_center_size(logo.center(), egui::Vec2::splat(20.0));
    widgets::paint_deryxen_mark(painter.clone(), mark_rect, p.on_accent);

    let tx = logo.right() + 12.0;
    let title = widgets::layout_tracked(&painter, "Deryxen", theme::font_medium(14.0), p.text, 0.0);
    painter.galley(
        egui::Pos2::new(tx, rect.top() + 14.0 - title.size().y / 2.0),
        title,
        p.text,
    );
    let sub = painter.layout(
        "Crafted for Seamless Efficiency.".to_owned(),
        theme::font_regular(12.0),
        p.text_faint,
        (width - 52.0).max(80.0),
    );
    painter.galley(egui::Pos2::new(tx, rect.top() + 24.0), sub, p.text_faint);
}

/// Small stat chip inside the sidebar version card (design: 48 px tall, 6 px
/// radius, centred column of a 14 px icon, 4 px gap and 12 px medium/mono label).
#[allow(clippy::too_many_arguments)]
fn sidebar_chip(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: Icon,
    text: &str,
    fill: egui::Color32,
    border: egui::Color32,
    icon_color: egui::Color32,
    text_color: egui::Color32,
    mono: bool,
) {
    let radius = CornerRadius::same(theme::RADIUS_SM);
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let font = if mono {
        theme::font_mono_medium(12.0)
    } else {
        theme::font_medium(12.0)
    };
    let galley = widgets::layout_tracked(painter, text, font, text_color, 0.0);
    // Column: 14 + 4 + 16 = 34 px centred in the 48 px chip, so the icon centre
    // sits at center - 10 and the label top at center + 1 (design y = 7 / 25).
    let icon_rect = egui::Rect::from_center_size(
        egui::Pos2::new(rect.center().x, rect.center().y - 10.0),
        egui::Vec2::splat(14.0),
    );
    widgets::paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, icon_color);
    painter.galley(
        egui::Pos2::new(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y + 1.0,
        ),
        galley,
        text_color,
    );
}

/// Sidebar version card: 168 px tall, 8 px corners, brand-tinted diagonal gradient,
/// 44 px logo with verification badge, version, three chips and the Windows build.
fn sidebar_version_card(ui: &mut egui::Ui, p: &Palette, width: f32, build: &str) {
    const H: f32 = 168.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, H), egui::Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    let radius = CornerRadius::same(theme::RADIUS_MD);
    painter.rect_filled(rect, radius, p.bg);

    // Diagonal gradient bg-gradient-to-br from-brand-100 via-neutral-50 to-neutral-50:
    // brand at the top-left corner, reaching the base color halfway to the
    // bottom-right corner. A small vertex grid keeps the diagonal band smooth.
    const N: usize = 4;
    let mut mesh = egui::Mesh::default();
    for iy in 0..=N {
        for ix in 0..=N {
            let u = ix as f32 / N as f32;
            let v = iy as f32 / N as f32;
            let t = (u + v) * 0.5;
            let col = if t < 0.5 {
                widgets::blend(p.accent_soft, p.bg, t * 2.0)
            } else {
                p.bg
            };
            mesh.colored_vertex(
                egui::Pos2::new(
                    rect.left() + u * rect.width(),
                    rect.top() + v * rect.height(),
                ),
                col,
            );
        }
    }
    for iy in 0..N {
        for ix in 0..N {
            let a = (iy * (N + 1) + ix) as u32;
            let b = a + 1;
            let c = a + (N + 1) as u32;
            let d = c + 1;
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(b, d, c);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, p.brand_border),
        egui::StrokeKind::Inside,
    );

    let soft_icon = if p.is_dark {
        widgets::blend(p.text_muted, p.text, 0.5)
    } else {
        p.text_muted
    };
    let content = rect.shrink(12.0);

    // Logo tile with verification badge.
    let logo = egui::Rect::from_min_size(content.left_top(), egui::Vec2::splat(44.0));
    painter.rect_filled(logo, CornerRadius::same(theme::RADIUS_MD), p.accent);
    let mark_rect = egui::Rect::from_center_size(logo.center(), egui::Vec2::splat(24.0));
    widgets::paint_deryxen_mark(painter.clone(), mark_rect, p.on_accent);
    // 18 px success badge with a 2 px ring in the card base, 4 px inside the corner.
    let badge = egui::Pos2::new(logo.right() - 4.0, logo.bottom() - 4.0);
    painter.circle_filled(badge, 11.0, p.bg);
    painter.circle_filled(badge, 9.0, p.success);
    let check_rect = egui::Rect::from_center_size(badge, egui::Vec2::splat(11.0));
    widgets::paint_icon_painter(
        painter.with_clip_rect(check_rect),
        check_rect,
        Icon::ShieldCheck,
        p.on_accent,
    );

    // Name and version, aligned to the logo.
    let tx = logo.right() + 12.0;
    let name = widgets::layout_tracked(
        &painter,
        "Deryxen",
        theme::font_regular(12.0),
        p.text_muted,
        0.0,
    );
    painter.galley(egui::Pos2::new(tx, content.top() + 1.0), name, p.text_muted);
    let v_prefix = widgets::layout_tracked(
        &painter,
        "v",
        theme::font_mono_medium(11.0),
        p.text_faint,
        0.0,
    );
    let version = widgets::layout_tracked(
        &painter,
        deryxen_core::VERSION,
        theme::font_mono_medium(22.0),
        p.text,
        -0.55,
    );
    let row_bottom = content.top() + 44.0;
    let version_x = tx + v_prefix.size().x + 3.0;
    painter.galley(
        egui::Pos2::new(tx, row_bottom - v_prefix.size().y),
        v_prefix,
        p.text_faint,
    );
    painter.galley(
        egui::Pos2::new(version_x, row_bottom - version.size().y),
        version,
        p.text,
    );

    // Admin / x64 / Win 11 chips: three equal columns with 6 px gaps.
    let gap = 6.0_f32;
    let chip_w = (content.width() - gap * 2.0) / 3.0;
    let chip_y = content.top() + 44.0 + 12.0;
    let (success_fill, success_text) = widgets::tone_colors(Tone::Success, p);
    let chips: [(
        Icon,
        &str,
        egui::Color32,
        egui::Color32,
        egui::Color32,
        egui::Color32,
        bool,
    ); 3] = [
        (
            Icon::ShieldCheck,
            "Admin",
            success_fill,
            widgets::tone_border(Tone::Success, p),
            p.success,
            success_text,
            false,
        ),
        (
            Icon::Cpu,
            "x64",
            p.accent_soft,
            p.brand_border_strong,
            p.accent_text,
            p.accent_text,
            true,
        ),
        (
            Icon::Grid,
            "Win 11",
            p.surface,
            p.border,
            soft_icon,
            p.text,
            false,
        ),
    ];
    for (i, (icon, text, fill, border, icon_color, text_color, mono)) in chips.iter().enumerate() {
        let chip = egui::Rect::from_min_size(
            egui::Pos2::new(content.left() + i as f32 * (chip_w + gap), chip_y),
            egui::vec2(chip_w, 48.0),
        );
        sidebar_chip(
            &painter,
            chip,
            *icon,
            text,
            *fill,
            *border,
            *icon_color,
            *text_color,
            *mono,
        );
    }

    // Build row: hairline, 10 px, then label and mono value.
    let line_y = chip_y + 48.0 + 12.0;
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::Pos2::new(content.left(), line_y),
            egui::vec2(content.width(), 1.0),
        ),
        0.0,
        p.border,
    );
    let row_cy = line_y + 1.0 + 10.0 + 8.0;
    let label = widgets::layout_tracked(
        &painter,
        "Windows build",
        theme::font_regular(12.0),
        p.text_faint,
        0.0,
    );
    painter.galley(
        egui::Pos2::new(content.left(), row_cy - label.size().y / 2.0),
        label,
        p.text_faint,
    );
    let value = widgets::layout_tracked(
        &painter,
        build,
        theme::font_mono_medium(11.0),
        soft_icon,
        0.0,
    );
    painter.galley(
        egui::Pos2::new(
            content.right() - value.size().x,
            row_cy - value.size().y / 2.0,
        ),
        value,
        soft_icon,
    );
}

/// Monday of the week that contains `day`.
pub(crate) fn monday_of(day: NaiveDate) -> NaiveDate {
    let offset = day.weekday().num_days_from_monday() as i64;
    day - ChronoDuration::days(offset)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    Memory,
    Battery,
    DriveCleaner,
    DiskLookup,
    Wellbeing,
    Settings,
}

impl Screen {
    pub fn label(self) -> &'static str {
        match self {
            Screen::Dashboard => "Overview",
            Screen::Memory => "Memory Cleaner",
            Screen::Battery => "Battery Monitor",
            Screen::DriveCleaner => "Drive Cleaner",
            Screen::DiskLookup => "Disk Lookup",
            Screen::Wellbeing => "Digital Wellbeing",
            Screen::Settings => "Settings",
        }
    }

    pub fn nav_label(self) -> &'static str {
        match self {
            Screen::Dashboard => "Overview",
            Screen::Memory => "Memory Cleaner",
            Screen::Battery => "Battery Monitor",
            Screen::DriveCleaner => "Drive Cleaner",
            Screen::DiskLookup => "Disk Lookup",
            Screen::Wellbeing => "Digital Wellbeing",
            Screen::Settings => "Settings",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Screen::Dashboard => Icon::Dashboard,
            Screen::Memory => Icon::MemoryStick,
            Screen::Battery => Icon::BatteryCharging,
            Screen::DriveCleaner => Icon::HardDrive,
            Screen::DiskLookup => Icon::FolderSearch,
            Screen::Wellbeing => Icon::Wellbeing,
            Screen::Settings => Icon::Settings,
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Screen::Dashboard => "A calm overview of memory, battery and activity.",
            Screen::Memory => "Release cached and unused pages with native Windows APIs.",
            Screen::Battery => "Live battery status, health details and recorded history.",
            Screen::DriveCleaner => "Scan and clean disk space safely.",
            Screen::DiskLookup => "Analyze and clean disk space.",
            Screen::Wellbeing => "Screen time, app usage and daily habits on this PC.",
            Screen::Settings => "Appearance, startup, optimizer, battery, data and updates.",
        }
    }
}

/// Sections of the Settings screen, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    Appearance,
    Startup,
    Hotkey,
    Optimizer,
    AutoMemory,
    TrayMonitoring,
    Battery,
    Wellbeing,
    Data,
    About,
}

impl SettingsSection {
    pub fn icon(self) -> Icon {
        match self {
            SettingsSection::Appearance => Icon::Settings,
            SettingsSection::Startup => Icon::Restart,
            SettingsSection::Hotkey => Icon::Settings,
            SettingsSection::Optimizer => Icon::Memory,
            SettingsSection::AutoMemory => Icon::Memory,
            SettingsSection::TrayMonitoring => Icon::Dashboard,
            SettingsSection::Battery => Icon::Battery,
            SettingsSection::Wellbeing => Icon::Wellbeing,
            SettingsSection::Data => Icon::Folder,
            SettingsSection::About => Icon::Info,
        }
    }
    pub const ALL: [(SettingsSection, &'static str); 10] = [
        (SettingsSection::Appearance, "Appearance"),
        (SettingsSection::Startup, "Startup & window"),
        (SettingsSection::Hotkey, "Global hotkey"),
        (SettingsSection::Optimizer, "Deryxen Optimizer"),
        (SettingsSection::AutoMemory, "Automatic Memory Optimization"),
        (SettingsSection::TrayMonitoring, "System Tray Monitoring"),
        (SettingsSection::Battery, "Battery & history"),
        (SettingsSection::Wellbeing, "Digital Wellbeing"),
        (SettingsSection::Data, "Data"),
        (SettingsSection::About, "About"),
    ];

    pub fn title(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(s, _)| *s == self)
            .map(|(_, label)| *label)
            .unwrap_or("Settings")
    }

    pub fn description(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "How Deryxen looks on this PC.",
            SettingsSection::Startup => "How Deryxen starts and behaves when you close its window.",
            SettingsSection::Hotkey => {
                "Start Optimize Memory from any app, even when Deryxen is hidden."
            }
            SettingsSection::Optimizer => "Compact Optimizer window and live memory monitoring.",
            SettingsSection::AutoMemory => {
                "Schedule memory optimization automatically at a recurring interval."
            }
            SettingsSection::TrayMonitoring => {
                "Choose which live monitoring indicators appear in the Windows system tray."
            }
            SettingsSection::Battery => {
                "Live status refresh, history recording and low battery alerts."
            }
            SettingsSection::Wellbeing => {
                "Screen-time tracking, excluded apps and local usage history."
            }
            SettingsSection::Data => "Everything stays on this PC. Deryxen sends no telemetry.",
            SettingsSection::About => {
                "Application information, project links and software updates."
            }
        }
    }
}

/// State of the software update panel in Settings -> About.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    CheckFailed(String),
    Downloading { received: u64, total: u64 },
    Verifying,
    DownloadFailed(String),
    InstallFailed(String),
    Installing,
}

/// The notification shown when a memory optimization finishes.
#[derive(Clone)]
pub struct OptimizeNotice {
    pub ok: bool,
    pub headline: &'static str,
    pub reason: String,
    pub freed_bytes: u64,
    pub detail: String,
    pub shown_at: Instant,
    pub expires_at: Instant,
    pub closing_at: Option<Instant>,
    pub hovered: bool,
}

/// Human reason text for the notification, based on the real run trigger.
fn notice_reason(trigger: &str) -> String {
    match trigger {
        "Hotkey" => "Hotkey".to_string(),
        other if other.starts_with("Auto") => other.to_string(),
        _ => "Manual".to_string(),
    }
}

#[derive(Clone)]
pub struct Toast {
    pub text: String,
    pub tone: Tone,
    pub created: Instant,
    pub ttl: f32,
}

pub struct DeryxenApp {
    pub(crate) paths: AppPaths,
    pub(crate) settings: Settings,
    pub(crate) runtime: Arc<Mutex<RuntimeConfig>>,
    pub(crate) db: Arc<Mutex<HistoryStore>>,
    pub(crate) screen: Screen,
    pub(crate) screen_started: Instant,
    /// True while the Overview dashboard is being edited.
    pub(crate) dashboard_edit: bool,
    /// Draft block order while editing; committed on Done.
    pub(crate) dashboard_draft: Vec<String>,
    /// True while the Add Block list is expanded in edit mode.
    pub(crate) dashboard_add_open: bool,
    /// Recent CPU readings (0..100) for the Overview sparkline, oldest first.
    pub(crate) cpu_history: Vec<f32>,
    /// Time of the last sparkline sample.
    pub(crate) cpu_history_last: Option<Instant>,
    pub(crate) dark: bool,
    pub(crate) palette: Palette,

    pub(crate) memory: MemoryStats,
    pub(crate) battery: BatterySnapshot,
    pub(crate) network: deryxen_core::network::NetworkSpeed,
    pub(crate) processes: Vec<ProcessInfo>,
    pub(crate) elevated: bool,

    pub(crate) tx: Sender<WorkerCmd>,
    pub(crate) rx: Receiver<AppEvent>,
    pub(crate) last_report: Option<CleanReport>,
    pub(crate) last_clean_event: Option<CleanEventRow>,
    pub(crate) clean_events: Vec<CleanEventRow>,
    pub(crate) clean_event_count: i64,
    pub(crate) clean_history_page: u32,
    /// Open Memory Cleaner header popover: 0 none, 1 exclusions, 2 settings, 3 areas.
    pub(crate) memory_popover: u8,
    pub(crate) chart_samples: Vec<BatterySample>,
    pub(crate) chart_points: Vec<ChartPoint>,
    pub(crate) chart_stats: BatteryStats,
    pub(crate) chart_range: HistoryRange,
    pub(crate) monitoring_started_at: Option<i64>,
    pub(crate) sample_count: i64,
    /// Zero-based page of the Recent battery samples table.
    pub(crate) battery_samples_page: u32,
    /// Monday of the week shown in "Charging this week".
    pub(crate) battery_week_start: NaiveDate,
    /// Day selected in the week chart whose details are shown below it.
    pub(crate) battery_selected_day: NaiveDate,
    /// Samples loaded for the shown week.
    pub(crate) battery_week_samples: Vec<BatterySample>,
    /// True while the Add / Edit design capacity modal is open.
    pub(crate) battery_design_open: bool,
    /// Draft text in the design capacity input, in Wh.
    pub(crate) battery_design_input: String,
    pub(crate) cleaning: bool,
    pub(crate) cleaning_started: Option<Instant>,
    /// Trigger of the run that is currently executing.
    pub(crate) cleaning_trigger: String,
    /// Available/used memory captured when the run started.
    pub(crate) cleaning_before: Option<MemoryStats>,
    /// Areas the running optimization will touch, in order.
    pub(crate) cleaning_areas: Vec<CleanArea>,
    /// Per-area results reported so far for the running optimization.
    pub(crate) cleaning_results: Vec<AreaResult>,

    pub(crate) toasts: Vec<Toast>,
    pub(crate) new_exclusion: String,
    pub(crate) hotkey_error: Option<String>,
    /// True while the shortcut recorder listens for a key combination.
    pub(crate) hotkey_recording: bool,
    /// A recorded combination that waits for Apply.
    pub(crate) hotkey_pending: Option<HotkeySpec>,
    /// Draft text in the custom automatic memory optimization interval field.
    pub(crate) auto_interval_input: String,
    /// Draft unit for the custom interval, applied only when the input is valid.
    pub(crate) auto_unit: IntervalUnit,
    /// Live hint while a recorded press is not valid yet (for example, no modifier).
    pub(crate) hotkey_capture_hint: Option<String>,
    pub(crate) settings_jump: Option<SettingsSection>,
    pub(crate) settings_section: SettingsSection,
    pub(crate) settings_section_started: Instant,
    pub(crate) notice: Option<OptimizeNotice>,
    pub(crate) update_phase: UpdatePhase,
    /// Release found by the last successful check.
    pub(crate) update_release: Option<ReleaseInfo>,
    update_check_rx: Option<Receiver<Result<ReleaseInfo, String>>>,
    update_download_rx: Option<Receiver<DownloadEvent>>,
    /// Last automatic check attempt in this session, to avoid request loops after failures.
    pub(crate) update_last_auto_attempt: Option<Instant>,
    pub(crate) quit_requested: bool,
    // Drive Cleaner state
    pub(crate) drive_scan: Option<ScanResult>,
    /// Unix time of the last finished Drive Cleaner scan, shown on the Overview.
    pub(crate) drive_scan_at: Option<i64>,
    pub(crate) drive_scan_progress: Vec<ScanProgress>,
    pub(crate) drive_scan_progress_rx: Option<Receiver<ScanProgress>>,
    // Disk Lookup state
    pub(crate) disk_lookup: crate::screens::disk_lookup::DiskLookupState,
    pub(crate) drive_scanning: bool,
    pub(crate) drive_scan_rx: Option<Receiver<ScanResult>>,
    pub(crate) drive_scan_cancel: Option<Arc<AtomicBool>>,
    pub(crate) drive_cleaning: bool,
    pub(crate) drive_clean_rx: Option<Receiver<CleanResult>>,
    pub(crate) drive_clean_result: Option<CleanResult>,
    pub(crate) drive_to_recycle: bool,
    pub(crate) drive_space_node: Option<SpaceNode>,
    pub(crate) drive_space_scanning: bool,
    pub(crate) drive_space_rx: Option<Receiver<SpaceNode>>,
    // Compact Optimizer
    pub(crate) optimizer: Arc<OptimizerShared>,
    // Digital Wellbeing state
    pub(crate) wellbeing_week_start: NaiveDate,
    pub(crate) wellbeing_selected: NaiveDate,
    pub(crate) wellbeing_week: Vec<(NaiveDate, i64)>,
    pub(crate) wellbeing_apps: Vec<AppUsageRow>,
    pub(crate) wellbeing_all_apps_open: bool,
    pub(crate) wellbeing_all_apps_scroll: f32,
    pub(crate) wellbeing_clear_confirm: bool,
    pub(crate) new_wellbeing_exclusion: String,
    pub(crate) icons: HashMap<String, Option<TextureHandle>>,
    pub(crate) started: Instant,
    /// Startup frames counted for the one-time fit-to-screen zoom pass.
    pub(crate) fit_frames: u8,

    #[cfg(windows)]
    pub(crate) hotkey_state: Option<platform::HotkeyState>,
    /// Live data shared with the worker and the Optimizer window.
    pub(crate) shared_status: Arc<Mutex<platform::SharedStatus>>,
    /// Worker sender, join handle and shared Optimizer state.
    pub(crate) app_control: Arc<platform::AppControl>,
    /// Owns the enabled watcher tray icons on the main thread.
    _tray: Option<crate::watcher::TrayManager>,
}

impl DeryxenApp {
    /// `update_failed` carries the message from the update helper when a silent
    /// installer failed and Deryxen was reopened to show the error.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        update_failed: Option<String>,
        start_optimizer: bool,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        let paths = AppPaths::discover();
        let (settings, settings_warning) = Settings::load(&paths.settings_file);
        let system_dark = platform::system_prefers_dark();
        let palette = Palette::for_mode(settings.theme, system_dark);
        theme::install_fonts(ctx);
        theme::apply_style(ctx, &palette);

        let (db, db_error) = match HistoryStore::open(&paths.database_file) {
            Ok(db) => (db, None),
            Err(err) => match HistoryStore::open_in_memory() {
                Ok(db) => (
                    db,
                    Some(format!(
                        "Battery history file could not be opened ({err}). History is kept in memory for this session."
                    )),
                ),
                Err(_) => (
                    HistoryStore::open_in_memory().expect("in-memory SQLite must open"),
                    Some("Battery history is unavailable for this session.".to_string()),
                ),
            },
        };
        let db = Arc::new(Mutex::new(db));

        let runtime = Arc::new(Mutex::new(RuntimeConfig::from(&settings)));
        let memory = memory_stats();
        let battery = read_battery_snapshot(&BatteryDetails::default());
        let elevated = is_elevated();
        let shared_status = Arc::new(Mutex::new(platform::SharedStatus {
            memory,
            elevated,
            areas: settings.cleaner.areas,
            exclusions: settings.cleaner.exclusions.clone(),
            optimizer_always_on_top: settings.memory_watcher.always_on_top,
            ..Default::default()
        }));
        let (evt_tx, rx) = std::sync::mpsc::channel::<AppEvent>();
        let (tx, worker_handle) = worker::spawn_worker(
            ctx.clone(),
            db.clone(),
            runtime.clone(),
            shared_status.clone(),
            evt_tx,
        );
        let worker_slot = Arc::new(Mutex::new(Some(worker_handle)));
        let app_control = Arc::new(platform::AppControl {
            clean_tx: tx.clone(),
            worker: worker_slot.clone(),
            optimizer: std::sync::OnceLock::new(),
        });
        let optimizer = Arc::new(OptimizerShared::new(
            shared_status.clone(),
            tx.clone(),
            worker_slot,
            start_optimizer,
        ));
        let _ = app_control.optimizer.set(optimizer.clone());

        let today = Local::now().date_naive();
        let week_start = monday_of(today);
        let auto_interval_input = settings.auto_memory.value.to_string();
        let auto_unit = settings.auto_memory.unit;
        let mut app = Self {
            paths,
            settings,
            runtime,
            db,
            screen: Screen::Dashboard,
            screen_started: Instant::now(),
            dashboard_edit: false,
            dashboard_draft: Vec::new(),
            dashboard_add_open: false,
            cpu_history: Vec::new(),
            cpu_history_last: None,
            dark: palette.is_dark,
            palette,
            memory,
            battery,
            network: deryxen_core::network::NetworkSpeed::unavailable(),
            processes: Vec::new(),
            elevated,
            tx,
            rx,
            last_report: None,
            last_clean_event: None,
            clean_events: Vec::new(),
            clean_event_count: 0,
            clean_history_page: 0,
            memory_popover: 0,
            chart_samples: Vec::new(),
            chart_points: Vec::new(),
            chart_stats: BatteryStats::default(),
            chart_range: HistoryRange::Day,
            monitoring_started_at: None,
            sample_count: 0,
            battery_samples_page: 0,
            battery_week_start: week_start,
            battery_selected_day: today,
            battery_week_samples: Vec::new(),
            battery_design_open: false,
            battery_design_input: String::new(),
            cleaning: false,
            cleaning_started: None,
            cleaning_trigger: String::new(),
            cleaning_before: None,
            cleaning_areas: Vec::new(),
            cleaning_results: Vec::new(),
            toasts: Vec::new(),
            new_exclusion: String::new(),
            hotkey_error: None,
            hotkey_recording: false,
            hotkey_pending: None,
            hotkey_capture_hint: None,
            auto_interval_input,
            auto_unit,
            settings_jump: None,
            settings_section: SettingsSection::Appearance,
            settings_section_started: Instant::now(),
            notice: None,
            update_phase: UpdatePhase::Idle,
            update_release: None,
            update_check_rx: None,
            update_download_rx: None,
            update_last_auto_attempt: None,
            quit_requested: false,
            wellbeing_week_start: week_start,
            wellbeing_selected: today,
            wellbeing_week: Vec::new(),
            wellbeing_apps: Vec::new(),
            wellbeing_all_apps_open: false,
            wellbeing_all_apps_scroll: 0.0,
            wellbeing_clear_confirm: false,
            new_wellbeing_exclusion: String::new(),
            icons: HashMap::new(),
            drive_scan: None,
            drive_scan_at: None,
            drive_scan_progress: Vec::new(),
            drive_scan_progress_rx: None,
            disk_lookup: crate::screens::disk_lookup::DiskLookupState::default(),
            drive_scanning: false,
            drive_scan_rx: None,
            drive_scan_cancel: None,
            drive_cleaning: false,
            drive_clean_rx: None,
            drive_clean_result: None,
            drive_to_recycle: false,
            drive_space_node: None,
            drive_space_scanning: false,
            drive_space_rx: None,
            started: Instant::now(),
            fit_frames: 0,
            #[cfg(windows)]
            hotkey_state: None,
            shared_status,
            app_control,
            optimizer,
            _tray: None,
        };

        if let Some(warning) = settings_warning {
            app.toast(warning, Tone::Warning);
        }
        if let Some(err) = db_error {
            app.toast(err, Tone::Warning);
        }

        #[cfg(windows)]
        {
            platform::spawn_restore_listener(ctx.clone());
            if let Some(spec) = deryxen_core::settings::parse_hotkey(&app.settings.hotkey) {
                match platform::register_hotkey(&spec) {
                    Ok(state) => app.hotkey_state = Some(state),
                    Err(err) => {
                        app.hotkey_error = Some(err.clone());
                        app.toast(format!("Global hotkey is not active: {err}"), Tone::Warning);
                    }
                }
            }
        }

        if app.settings.run_at_startup {
            if let Ok(exe) = std::env::current_exe() {
                if let Err(err) = apply_autostart(true, &exe) {
                    app.toast(err, Tone::Warning);
                }
            }
        }

        app.sync_shared_status();
        let selection = crate::watcher::TraySelection::from_settings(&app.settings.tray_monitoring);
        let mut tray = crate::watcher::TrayManager::new(
            ctx.clone(),
            app.app_control.clone(),
            app.shared_status.clone(),
        );
        tray.sync(selection);
        app._tray = Some(tray);
        crate::watcher::set_memory_click_action(app.settings.memory_watcher.click_action);

        if let Some(message) = update_failed {
            // The helper reopened Deryxen after a failed update: open Settings
            // directly on the About section so the error and the current
            // installation state are visible right away.
            app.update_phase = UpdatePhase::InstallFailed(message);
            app.screen = Screen::Settings;
            app.settings_jump = Some(SettingsSection::About);
        }

        app.refresh_history();
        app.refresh_wellbeing();
        app
    }

    // ------------------------------------------------------------------
    // Notifications and persistence
    // ------------------------------------------------------------------

    pub(crate) fn toast(&mut self, text: impl Into<String>, tone: Tone) {
        self.toasts.push(Toast {
            text: text.into(),
            tone,
            created: Instant::now(),
            ttl: if tone == Tone::Danger || tone == Tone::Warning {
                7.5
            } else {
                5.0
            },
        });
        if self.toasts.len() > 4 {
            let overflow = self.toasts.len() - 4;
            self.toasts.drain(0..overflow);
        }
    }

    pub(crate) fn save_settings(&mut self) {
        self.settings.sanitize();
        if let Err(err) = self.settings.save(&self.paths.settings_file) {
            self.toast(format!("Settings could not be saved: {err}"), Tone::Danger);
            return;
        }
        self.apply_runtime_config();
        self.sync_shared_status();
        self.sync_tray();
        crate::watcher::set_memory_click_action(self.settings.memory_watcher.click_action);
    }

    /// Apply the selected system tray watchers immediately.
    pub(crate) fn sync_tray(&mut self) {
        let selection =
            crate::watcher::TraySelection::from_settings(&self.settings.tray_monitoring);
        if let Some(tray) = self._tray.as_mut() {
            tray.sync(selection);
        }
    }

    /// Push runtime settings to the background worker.
    pub(crate) fn apply_runtime_config(&self) {
        let cfg = RuntimeConfig::from(&self.settings);
        if let Ok(mut runtime) = self.runtime.lock() {
            *runtime = cfg;
        }
        if let Ok(mut status) = self.shared_status.lock() {
            status.optimizer_always_on_top = self.settings.memory_watcher.always_on_top;
        }
    }

    /// Open the compact Optimizer window.
    pub(crate) fn open_optimizer(&mut self, ctx: &egui::Context) {
        self.optimizer.request_open(ctx);
    }

    /// Full application exit. Stops tray watchers and the background worker,
    /// closes Optimizer and asks the main window to close. This is called by
    /// the Exit Deryxen actions, never by the standard window Close button.
    pub(crate) fn request_full_exit(&mut self, ctx: &egui::Context) {
        if self.quit_requested {
            return;
        }
        self.quit_requested = true;
        self.optimizer.close();
        ctx.send_viewport_cmd_to(
            crate::optimizer::viewport_id(),
            egui::ViewportCommand::Visible(false),
        );
        if let Some(tray) = self._tray.as_mut() {
            tray.shutdown();
        }
        platform::shutdown_worker(&self.app_control);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Bring the main window to the foreground, restoring it from minimized or
    /// hidden state.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn bring_main_forward(&mut self, ctx: &egui::Context) {
        platform::restore_main_window();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    /// Run queued tray menu actions on the UI thread.
    pub(crate) fn handle_tray_actions(&mut self, ctx: &egui::Context) {
        for action in crate::watcher::poll_tray_actions() {
            match action {
                crate::watcher::TrayAction::Open => self.bring_main_forward(ctx),
                crate::watcher::TrayAction::OpenOptimizer => self.open_optimizer(ctx),
                crate::watcher::TrayAction::Settings => {
                    self.bring_main_forward(ctx);
                    self.screen = Screen::Settings;
                    self.settings_jump = Some(SettingsSection::Appearance);
                    self.screen_started = Instant::now();
                }
                crate::watcher::TrayAction::Exit => {
                    self.request_full_exit(ctx);
                    break;
                }
            }
        }
    }

    /// Restore default Optimizer preferences.
    pub(crate) fn reset_memory_watcher_defaults(&mut self) {
        self.settings.memory_watcher = MemoryWatcherSettings::default();
        self.save_settings();
    }

    /// Copy app-owned options into the shared status.
    pub(crate) fn sync_shared_status(&self) {
        if let Ok(mut status) = self.shared_status.lock() {
            status.elevated = self.elevated;
            status.areas = self.settings.cleaner.areas;
            status.exclusions = self.settings.cleaner.exclusions.clone();
            status.optimizer_always_on_top = self.settings.memory_watcher.always_on_top;
        }
    }

    pub(crate) fn refresh_history(&mut self) {
        let now = now_ts();
        let from = self.chart_range.from_ts(now);
        let bucket = self.chart_range.bucket_seconds();
        let Ok(db) = self.db.lock() else {
            return;
        };
        let samples = db.battery_samples_since(from).unwrap_or_default();
        let week_from = local_day_start_ts(self.battery_week_start);
        let week_to = local_day_start_ts(self.battery_week_start + ChronoDuration::days(8));
        let week_samples: Vec<BatterySample> = db
            .battery_samples_since(week_from)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.timestamp < week_to)
            .collect();
        let count = db.battery_sample_count().unwrap_or(0);
        let started = db.monitoring_started_at().ok().flatten();
        let battery_max_page = if samples.is_empty() {
            0
        } else {
            ((samples.len() - 1) / 8) as u32
        };
        let battery_page = self.battery_samples_page.min(battery_max_page);
        let event_count = db.clean_event_count().unwrap_or(0);
        let max_page = if event_count <= 0 {
            0
        } else {
            ((event_count as u64 - 1) / CLEAN_HISTORY_PAGE as u64) as u32
        };
        let page = self.clean_history_page.min(max_page);
        let events = db
            .clean_events_page(CLEAN_HISTORY_PAGE, page * CLEAN_HISTORY_PAGE)
            .unwrap_or_default();
        let last_event = db.last_clean_event().ok().flatten();
        drop(db);

        self.chart_stats = compute_stats(&samples, from, now, 900);
        self.chart_points = build_chart(&samples, from, now, bucket);
        self.chart_samples = samples;
        self.battery_week_samples = week_samples;
        self.sample_count = count;
        self.monitoring_started_at = started;
        self.battery_samples_page = battery_page;
        self.clean_event_count = event_count;
        self.clean_history_page = page;
        self.clean_events = events;
        self.last_clean_event = last_event;
    }

    /// Switch the Memory Cleaner history page (0-based).
    pub(crate) fn set_clean_history_page(&mut self, page: u32) {
        if self.clean_history_page != page {
            self.clean_history_page = page;
            self.refresh_history();
        }
    }

    /// Switch the Battery Monitor recent samples page (0-based).
    pub(crate) fn set_battery_samples_page(&mut self, page: u32) {
        self.battery_samples_page = page;
    }

    /// Show another week (and selected day) in the Charging this week card.
    pub(crate) fn set_battery_week(&mut self, start: NaiveDate, selected: NaiveDate) {
        let start = monday_of(start);
        if self.battery_week_start != start || self.battery_selected_day != selected {
            self.battery_week_start = start;
            self.battery_selected_day = selected;
            self.refresh_history();
        }
    }

    /// Save the user-entered design capacity (mWh) on this PC and refresh health.
    pub(crate) fn save_battery_design_capacity(&mut self, mwh: Option<u32>) {
        if let Some(value) = mwh {
            self.settings.battery.design_capacity_mwh = Some(value);
            self.settings.battery.design_capacity_saved_at = Some(now_ts());
        } else {
            self.settings.battery.design_capacity_mwh = None;
            self.settings.battery.design_capacity_saved_at = None;
        }
        self.save_settings();
    }

    /// Reload the visible week and the selected day's application breakdown.
    pub(crate) fn refresh_wellbeing(&mut self) {
        let from = self.wellbeing_week_start.format("%Y-%m-%d").to_string();
        let to = (self.wellbeing_week_start + ChronoDuration::days(6))
            .format("%Y-%m-%d")
            .to_string();
        let selected_key = self.wellbeing_selected.format("%Y-%m-%d").to_string();
        let Ok(db) = self.db.lock() else {
            return;
        };
        let totals = db.daily_usage_totals(&from, &to).unwrap_or_default();
        let apps = db.app_usage_for_day(&selected_key).unwrap_or_default();
        drop(db);
        self.wellbeing_week = (0..7)
            .map(|i| {
                let day = self.wellbeing_week_start + ChronoDuration::days(i);
                let key = day.format("%Y-%m-%d").to_string();
                let ms = totals
                    .iter()
                    .find(|(d, _)| *d == key)
                    .map(|(_, ms)| *ms)
                    .unwrap_or(0);
                (day, ms)
            })
            .collect();
        self.wellbeing_apps = apps;
    }

    /// Select one day in the current week and reload its breakdown.
    pub(crate) fn select_wellbeing_day(&mut self, day: NaiveDate) {
        if self.wellbeing_selected != day {
            self.wellbeing_selected = day;
            self.wellbeing_all_apps_open = false;
            self.wellbeing_all_apps_scroll = 0.0;
            self.refresh_wellbeing();
        }
    }

    /// Move to a week (Monday start) and select a day inside it.
    pub(crate) fn set_wellbeing_week(&mut self, week_start: NaiveDate, selected: NaiveDate) {
        self.wellbeing_week_start = monday_of(week_start);
        self.wellbeing_selected = selected;
        self.refresh_wellbeing();
    }

    /// Cached native application icon for a Digital Wellbeing row.
    pub(crate) fn app_icon(
        &mut self,
        ctx: &egui::Context,
        app: &AppUsageRow,
    ) -> Option<TextureHandle> {
        let key = format!("__app_icon:{}", app.app_key);
        if let Some(cached) = self.icons.get(&key) {
            return cached.clone();
        }
        let texture = app
            .app_path
            .as_deref()
            .and_then(|path| platform::extract_file_icon(std::path::Path::new(path)))
            .and_then(|(w, h, rgba)| {
                if w == 0 || h == 0 || rgba.len() != (w as usize * h as usize * 4) {
                    return None;
                }
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                Some(ctx.load_texture(
                    format!("deryxen_app_{}", app.app_key),
                    image,
                    egui::TextureOptions::LINEAR,
                ))
            });
        self.icons.insert(key, texture.clone());
        texture
    }

    // ------------------------------------------------------------------
    // Cleaning
    // ------------------------------------------------------------------

    pub(crate) fn request_clean(&mut self, trigger: &str) {
        let shared_cleaning = self
            .shared_status
            .lock()
            .map(|status| status.cleaning)
            .unwrap_or(false);
        if self.cleaning || shared_cleaning {
            return;
        }
        if !self.settings.cleaner.areas.any() {
            self.toast(
                "No memory areas are selected. Choose at least one in Memory Cleaner.",
                Tone::Warning,
            );
            if self.screen != Screen::Memory {
                self.screen = Screen::Memory;
            }
            return;
        }
        if !self.elevated {
            self.toast(
                "Administrator rights are required to clean memory. Restart Deryxen as administrator.",
                Tone::Warning,
            );
            return;
        }
        self.cleaning = true;
        self.cleaning_started = Some(Instant::now());
        self.cleaning_trigger = trigger.to_string();
        self.cleaning_before = None;
        self.cleaning_areas = CleanArea::enabled_list(&self.settings.cleaner.areas);
        self.cleaning_results.clear();
        self.clean_history_page = 0;
        if let Ok(mut status) = self.shared_status.lock() {
            status.cleaning = true;
        }
        if self
            .tx
            .send(WorkerCmd::Clean {
                areas: self.settings.cleaner.areas,
                exclusions: self.settings.cleaner.exclusions.clone(),
                trigger: trigger.to_string(),
            })
            .is_err()
        {
            self.cleaning = false;
            self.cleaning_started = None;
            self.cleaning_trigger.clear();
            self.cleaning_before = None;
            self.cleaning_areas.clear();
            self.cleaning_results.clear();
            if let Ok(mut status) = self.shared_status.lock() {
                status.cleaning = false;
            }
            self.toast(
                "Memory optimization could not start because the background worker stopped.",
                Tone::Danger,
            );
        }
    }

    /// Start the memory optimization notification from a real finished run.
    fn show_clean_notice(&mut self, report: &CleanReport) {
        let now = Instant::now();
        let reason = notice_reason(&report.trigger);
        let (headline, detail) = if report.ok {
            ("Memory optimized", String::new())
        } else {
            (
                "Optimization failed",
                crate::screens::shorten(&report.summary, 96),
            )
        };
        self.notice = Some(OptimizeNotice {
            ok: report.ok,
            headline,
            reason,
            freed_bytes: report.freed_bytes,
            detail,
            shown_at: now,
            expires_at: now + Duration::from_secs(6),
            closing_at: None,
            hovered: false,
        });
    }

    /// Advance the notification timers: auto-dismiss, hover pause, fade-out end.
    fn tick_notice(&mut self) {
        let Some(notice) = self.notice.as_mut() else {
            return;
        };
        let now = Instant::now();
        if let Some(closing_at) = notice.closing_at {
            if now.duration_since(closing_at).as_secs_f32() >= 0.16 {
                self.notice = None;
            }
            return;
        }
        if now >= notice.expires_at && !notice.hovered {
            notice.closing_at = Some(now);
        }
    }

    pub(crate) fn handle_events(&mut self, _ctx: &egui::Context) {
        loop {
            match self.rx.try_recv() {
                Ok(AppEvent::Memory(stats)) => {
                    // Ignore zeroed readings from a temporary API failure so the
                    // UI never shows a stale or invalid value as current.
                    if stats.total_bytes > 0 {
                        self.memory = stats;
                    }
                }
                Ok(AppEvent::Battery(snapshot)) => self.battery = snapshot,
                Ok(AppEvent::Network(speed)) => self.network = speed,
                Ok(AppEvent::Processes(list)) => self.processes = list,
                Ok(AppEvent::CleanStarted {
                    trigger,
                    before,
                    areas,
                }) => {
                    self.cleaning = true;
                    if self.cleaning_started.is_none() {
                        self.cleaning_started = Some(Instant::now());
                    }
                    self.cleaning_trigger = trigger;
                    self.cleaning_before = Some(before);
                    self.cleaning_areas = areas;
                    self.cleaning_results.clear();
                    if let Ok(mut status) = self.shared_status.lock() {
                        status.cleaning = true;
                    }
                }
                Ok(AppEvent::CleanProgress(result)) => {
                    if let Some(existing) = self
                        .cleaning_results
                        .iter_mut()
                        .find(|r| r.area == result.area)
                    {
                        *existing = result;
                    } else {
                        self.cleaning_results.push(result);
                    }
                }
                Ok(AppEvent::CleanFinished(report)) => {
                    self.cleaning = false;
                    self.cleaning_started = None;
                    self.cleaning_trigger.clear();
                    self.cleaning_before = None;
                    self.cleaning_areas.clear();
                    self.cleaning_results.clear();
                    self.clean_history_page = 0;
                    if let Ok(mut status) = self.shared_status.lock() {
                        status.cleaning = false;
                        status.memory = report.after;
                    }
                    let completed = report.areas.iter().filter(|a| a.ok).count();
                    let total = report.areas.len();
                    let (text, tone) = if report.ok {
                        if report.freed_bytes > 0 {
                            (
                                format!(
                                    "{} freed, {completed} of {total} areas, {} ms",
                                    format::bytes(report.freed_bytes),
                                    report.duration_ms
                                ),
                                Tone::Success,
                            )
                        } else {
                            (
                                format!(
                                    "Run complete, {completed} of {total} areas, no extra free memory this time"
                                ),
                                Tone::Info,
                            )
                        }
                    } else {
                        (report.summary.clone(), Tone::Warning)
                    };
                    self.toast(text, tone);
                    self.show_clean_notice(&report);
                    self.last_report = Some(report);
                    self.refresh_history();
                }
                Ok(AppEvent::HistoryUpdated) => self.refresh_history(),
                Ok(AppEvent::WellbeingUpdated) => {
                    if self.screen == Screen::Wellbeing {
                        self.refresh_wellbeing();
                    }
                }
                Ok(AppEvent::LowBattery(snapshot)) => {
                    let text = match snapshot.percent {
                        Some(p) => format!("Battery is low at {p}%. Connect your charger."),
                        None => "Battery is low. Connect your charger.".to_string(),
                    };
                    self.toast(text, Tone::Warning);
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    // ------------------------------------------------------------------
    // Software updates
    // ------------------------------------------------------------------

    /// True while a check or download is running. Used to block repeated requests.
    pub(crate) fn update_busy(&self) -> bool {
        self.update_check_rx.is_some()
            || self.update_download_rx.is_some()
            || matches!(
                self.update_phase,
                UpdatePhase::Checking
                    | UpdatePhase::Downloading { .. }
                    | UpdatePhase::Verifying
                    | UpdatePhase::Installing
            )
    }

    /// True when the last check found a newer stable release.
    pub(crate) fn update_available(&self) -> bool {
        self.update_phase == UpdatePhase::Available && self.update_release.is_some()
    }

    /// Start one manual or automatic release check. Does nothing when a check or
    /// download is already running.
    fn start_update_check(&mut self, ctx: &egui::Context) {
        if self.update_busy() {
            return;
        }
        self.update_phase = UpdatePhase::Checking;
        self.update_release = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("deryxen-update-check".to_string())
            .spawn(move || {
                let result = updater::check_latest();
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        self.update_check_rx = Some(rx);
    }

    /// Called by the Check for Updates button in Settings -> About.
    pub(crate) fn request_update_check(&mut self, ctx: &egui::Context) {
        self.start_update_check(ctx);
    }

    /// Download, verify and install the release found by the last check.
    pub(crate) fn start_update_download(&mut self, ctx: &egui::Context) {
        if self.update_busy() {
            return;
        }
        let Some(release) = self.update_release.clone() else {
            return;
        };
        if release.version.is_prerelease()
            || !deryxen_core::update::is_update_available(deryxen_core::VERSION, &release)
        {
            return;
        }
        let total = release.installer.size;
        self.update_phase = UpdatePhase::Downloading { received: 0, total };
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx_worker = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("deryxen-update-download".to_string())
            .spawn(move || {
                let mut progress = |event: DownloadEvent| {
                    let _ = tx.send(event);
                    ctx_worker.request_repaint();
                };
                let result = updater::download_update(&release, &mut progress);
                let _ = tx.send(DownloadEvent::Done(result));
                ctx_worker.request_repaint();
            });
        self.update_download_rx = Some(rx);
    }

    fn handle_update_check_result(&mut self, result: Result<ReleaseInfo, String>) {
        self.update_check_rx = None;
        match result {
            Ok(release) => {
                // Only a successful check moves the stored timestamp.
                self.settings.updates.last_checked = Some(now_ts());
                self.save_settings();
                let available =
                    deryxen_core::update::is_update_available(deryxen_core::VERSION, &release);
                self.update_phase = if available {
                    UpdatePhase::Available
                } else {
                    UpdatePhase::UpToDate
                };
                self.update_release = Some(release);
            }
            Err(err) => {
                self.update_phase = UpdatePhase::CheckFailed(err);
                self.update_release = None;
            }
        }
    }

    #[allow(clippy::while_let_loop)]
    fn poll_updates(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.update_check_rx {
            match rx.try_recv() {
                Ok(result) => self.handle_update_check_result(result),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.update_check_rx = None;
                    self.update_phase = UpdatePhase::CheckFailed(
                        "The update check stopped before it finished.".to_string(),
                    );
                }
            }
        }

        // Drain download progress so the bar follows the real byte count.
        loop {
            let event = match &self.update_download_rx {
                Some(rx) => match rx.try_recv() {
                    Ok(event) => Some(event),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.update_download_rx = None;
                        self.update_phase = UpdatePhase::DownloadFailed(
                            "The update download stopped before it finished.".to_string(),
                        );
                        break;
                    }
                },
                None => break,
            };
            match event {
                Some(DownloadEvent::Progress { received, total }) => {
                    self.update_phase = UpdatePhase::Downloading { received, total };
                }
                Some(DownloadEvent::Verifying) => {
                    self.update_phase = UpdatePhase::Verifying;
                }
                Some(DownloadEvent::Done(Ok(path))) => {
                    self.update_download_rx = None;
                    let version = self
                        .update_release
                        .as_ref()
                        .map(|release| release.version.to_string())
                        .unwrap_or_default();
                    // The helper waits for this process to exit, runs the verified
                    // installer and reopens Deryxen afterwards, even on failure.
                    match updater::start_update_handoff(&path, &version) {
                        Ok(()) => {
                            self.update_phase = UpdatePhase::Installing;
                            self.request_full_exit(ctx);
                        }
                        Err(err) => {
                            let _ = std::fs::remove_file(&path);
                            self.update_phase = UpdatePhase::InstallFailed(err);
                        }
                    }
                    break;
                }
                Some(DownloadEvent::Done(Err(err))) => {
                    self.update_download_rx = None;
                    self.update_phase = UpdatePhase::DownloadFailed(err);
                    break;
                }
                None => break,
            }
        }
    }

    /// One automatic check at startup (after a short delay) and then at most
    /// once per interval after the last successful check. Failed automatic
    /// checks wait six hours before another attempt, so no request loop starts.
    fn maybe_auto_update_check(&mut self, ctx: &egui::Context) {
        if !self.settings.updates.auto_check || self.update_busy() {
            return;
        }
        if let Some(last) = self.update_last_auto_attempt {
            if last.elapsed() < Duration::from_secs(6 * 3600) {
                return;
            }
        }
        let now = now_ts();
        if !deryxen_core::update::auto_check_due(
            true,
            self.settings.updates.last_checked,
            now,
            self.started.elapsed().as_secs(),
        ) {
            return;
        }
        self.update_last_auto_attempt = Some(Instant::now());
        self.start_update_check(ctx);
    }

    /// Cached About logo texture from the bundled application icon.
    pub(crate) fn about_logo(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        let key = "__about_logo".to_string();
        if let Some(cached) = self.icons.get(&key) {
            return cached.clone();
        }
        let texture = platform::decode_rgba(include_bytes!("../assets/icon-64.png")).and_then(
            |(w, h, rgba)| {
                if w == 0 || h == 0 || rgba.len() != (w * h * 4) as usize {
                    return None;
                }
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                Some(ctx.load_texture("deryxen_about_logo", image, egui::TextureOptions::LINEAR))
            },
        );
        self.icons.insert(key, texture.clone());
        texture
    }

    // ------------------------------------------------------------------
    // Theme
    // ------------------------------------------------------------------

    pub(crate) fn apply_theme(&mut self, ctx: &egui::Context) {
        let dark = match self.settings.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => platform::system_prefers_dark(),
        };
        if dark != self.dark {
            self.dark = dark;
            self.palette = if dark {
                Palette::dark()
            } else {
                Palette::light()
            };
            theme::apply_style(ctx, &self.palette);
        }
    }

    pub(crate) fn elevate_and_restart(&mut self, ctx: &egui::Context) {
        if platform::restart_as_admin() {
            self.request_full_exit(ctx);
        } else {
            self.toast(
                "Windows could not start an elevated copy. Close Deryxen and run it as administrator.",
                Tone::Danger,
            );
        }
    }

    pub(crate) fn open_data_folder(&mut self) {
        let dir = self.paths.data_dir.clone();
        if !platform::open_in_explorer(&dir) {
            self.toast(
                format!("Could not open the data folder. It is at {}", dir.display()),
                Tone::Warning,
            );
        }
    }

    // ------------------------------------------------------------------
    // Frame
    // ------------------------------------------------------------------

    fn main_ui(&mut self, ctx: &egui::Context) {
        let p = self.palette.clone();
        // Design shell: 240 px sidebar (12/16 inner padding) with a 1 px right edge,
        // then a 56 px top bar above a scrolling page with 32/24 padding.
        egui::SidePanel::left("deryxen_sidebar")
            .exact_width(240.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(p.sidebar)
                    .stroke(Stroke::new(1.0_f32, p.surface))
                    .inner_margin(Margin {
                        left: 12,
                        right: 12,
                        top: 16,
                        bottom: 16,
                    }),
            )
            .show(ctx, |ui| self.sidebar_ui(ui));

        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg).inner_margin(Margin::same(0)))
            .show(ctx, |ui| {
                self.topbar_ui(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt("deryxen_page_scroll")
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin {
                                left: 32,
                                right: 32,
                                top: 24,
                                bottom: 24,
                            })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                // Calm fade-in for section changes, instant when motion is disabled.
                                let fade = if platform::animations_enabled() {
                                    (self.screen_started.elapsed().as_secs_f32()
                                        / theme::MOTION_PAGE)
                                        .clamp(0.0, 1.0)
                                } else {
                                    1.0
                                };
                                let fade = 1.0 - (1.0 - fade).powi(2);
                                if fade < 1.0 {
                                    ctx.request_repaint();
                                }
                                ui.multiply_opacity(fade);
                                match self.screen {
                                    Screen::Dashboard => self.dashboard_ui(ui),
                                    Screen::Memory => self.memory_screen_ui(ui),
                                    Screen::Battery => self.battery_screen_ui(ui),
                                    Screen::DriveCleaner => self.drive_cleaner_screen_ui(ui),
                                    Screen::DiskLookup => self.disk_lookup_screen_ui(ui),
                                    Screen::Wellbeing => self.wellbeing_screen_ui(ui),
                                    Screen::Settings => self.settings_screen_ui(ui),
                                }
                                ui.add_space(18.0);
                            });
                    });
            });
    }

    fn sidebar_ui(&mut self, ui: &mut egui::Ui) {
        let p = self.palette.clone();
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        let width = ui.available_width();

        sidebar_brand(ui, &p, width);
        ui.add_space(24.0);

        let mut navigate_to: Option<Screen> = None;
        let groups: [(&str, &[Screen]); 3] = [
            ("Workspace", &[Screen::Dashboard]),
            (
                "Monitor",
                &[
                    Screen::Memory,
                    Screen::Battery,
                    Screen::DriveCleaner,
                    Screen::DiskLookup,
                    Screen::Wellbeing,
                ],
            ),
            ("System", &[Screen::Settings]),
        ];
        for (label, screens) in groups {
            // Group label: 12 px medium, 12 px left inset, 16 px line with 4 px
            // bottom padding, then the list's 4 px gap (design: 20 px row + 4).
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::hover());
            let galley = widgets::layout_tracked(
                ui.painter(),
                label,
                theme::font_medium(12.0),
                p.text_faint,
                0.0,
            );
            ui.painter().galley(
                egui::Pos2::new(rect.left() + 12.0, rect.top() + 8.0 - galley.size().y / 2.0),
                galley,
                p.text_faint,
            );
            ui.add_space(4.0);
            for screen in screens {
                if widgets::nav_item(
                    ui,
                    screen.nav_label(),
                    screen.icon(),
                    self.screen == *screen,
                    &p,
                )
                .clicked()
                {
                    navigate_to = Some(*screen);
                }
                ui.add_space(4.0);
            }
            ui.add_space(20.0);
        }
        if let Some(target) = navigate_to {
            if self.screen != target {
                self.screen_started = Instant::now();
            }
            self.screen = target;
            if target == Screen::Battery {
                self.refresh_history();
            }
            if target == Screen::Wellbeing {
                self.refresh_wellbeing();
            }
        }

        // Bottom block: exit row, version card and optional update hint.
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let w = ui.available_width();
            let soft_icon = if p.is_dark {
                widgets::blend(p.text_muted, p.text, 0.5)
            } else {
                p.text_muted
            };

            // Exit row: 32 px tall, 6 px corners, 14 px icon at 19 px, label at 34 px.
            let (exit_rect, exit_resp) =
                ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::click());
            let exit_hover = ui.ctx().animate_bool_with_time(
                exit_resp.id.with("exit_hover"),
                exit_resp.hovered(),
                theme::MOTION_FAST,
            );
            if exit_hover > 0.0 {
                ui.painter().rect_filled(
                    exit_rect,
                    CornerRadius::same(theme::RADIUS_SM),
                    theme::alpha(p.surface_alt, (exit_hover * 255.0) as u8),
                );
            }
            let power_rect = egui::Rect::from_center_size(
                egui::Pos2::new(exit_rect.left() + 19.0, exit_rect.center().y),
                egui::Vec2::splat(14.0),
            );
            widgets::paint_icon_painter(
                ui.painter().with_clip_rect(exit_rect),
                power_rect,
                Icon::Power,
                soft_icon,
            );
            let exit_galley = widgets::layout_tracked(
                ui.painter(),
                "Exit Deryxen",
                theme::font_medium(14.0),
                p.text,
                0.0,
            );
            ui.painter().galley(
                egui::Pos2::new(
                    exit_rect.left() + 34.0,
                    exit_rect.center().y - exit_galley.size().y / 2.0,
                ),
                exit_galley,
                p.text,
            );
            if exit_resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.request_full_exit(ui.ctx());
            }
            ui.add_space(12.0);

            let build = deryxen_core::system_facts::windows_build()
                .unwrap_or_else(|| "Unavailable".to_string());
            sidebar_version_card(ui, &p, w, &build);

            // Unobtrusive update hint. A click opens Settings -> About.
            if self.update_available() {
                if let Some(release) = &self.update_release {
                    let label = format!("Update v{} available", release.version);
                    ui.add_space(8.0);
                    let response = ui.add(
                        egui::Button::new(
                            RichText::new(label)
                                .font(theme::font_medium(12.0))
                                .color(p.accent_text),
                        )
                        .fill(p.accent_soft)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(9))
                        .min_size(egui::vec2(ui.available_width(), 32.0)),
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(
                            "Open Settings > About for release notes and the update action",
                        )
                        .clicked()
                    {
                        self.screen = Screen::Settings;
                        self.settings_jump = Some(SettingsSection::About);
                    }
                }
            }
        });
    }

    fn topbar_ui(&mut self, ui: &mut egui::Ui) {
        let p = self.palette.clone();
        let mem_pct = self.memory.used_percent;
        let mem_tone = if mem_pct >= 90.0 {
            Tone::Danger
        } else {
            Tone::Warning
        };
        let (_, ram_color) = widgets::tone_colors(mem_tone, &p);
        let ram_text = if self.memory.total_bytes > 0 {
            format!(
                "RAM {:.0}% · {} free",
                mem_pct,
                format::bytes(self.memory.available_bytes)
            )
        } else {
            "RAM Unavailable".to_string()
        };

        let (bat_tone, bat_text) = if !self.battery.present {
            (Tone::Neutral, "Battery Unavailable".to_string())
        } else {
            let text = match self.battery.percent {
                Some(pct) => format!("{pct}% · {}", self.battery.status_label()),
                None => "Battery Unavailable".to_string(),
            };
            let tone = if self.battery.charging {
                Tone::Success
            } else if self.battery.power_source == deryxen_core::battery::PowerSource::Battery
                && self.battery.percent.is_some_and(|v| v <= 20)
            {
                Tone::Danger
            } else {
                Tone::Info
            };
            (tone, text)
        };

        // 56 px bar with a 1 px bottom rule; content inset 32 px like the page.
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::hover());
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - 1.0),
                rect.right_bottom(),
            ),
            0.0,
            p.surface,
        );
        let inner = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 32.0, rect.top()),
            egui::pos2(rect.right() - 32.0, rect.bottom() - 1.0),
        );
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
        widgets::label_tracked(
            &mut bar,
            "Deryxen",
            theme::font_regular(14.0),
            p.text_faint,
            0.0,
        );
        let chevron_color = widgets::blend(p.text_faint, p.bg, 0.35);
        let (chev, _) = bar.allocate_exact_size(egui::Vec2::splat(14.0), egui::Sense::hover());
        widgets::paint_icon(&bar, chev, Icon::ChevronRight, chevron_color);
        widgets::label_tracked(
            &mut bar,
            self.screen.label(),
            theme::font_medium(14.0),
            p.text,
            0.0,
        );
        bar.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            widgets::icon_pill(ui, Icon::Battery, &bat_text, bat_tone, &p);
            widgets::icon_pill(ui, Icon::Memory, &ram_text, mem_tone, &p);
            if self.cleaning {
                ui.spinner();
                widgets::label(ui, "Optimizing", theme::font_medium(12.0), p.accent_text);
            }
            let _ = ram_color;
        });
    }

    fn show_toasts(&mut self, ctx: &egui::Context) {
        let p = self.palette.clone();
        let now = Instant::now();
        self.toasts
            .retain(|t| now.duration_since(t.created).as_secs_f32() < t.ttl);
        if self.toasts.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::new("deryxen_toasts"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, [-18.0, -18.0])
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_width(370.0);
                ui.with_layout(Layout::bottom_up(Align::RIGHT), |ui| {
                    for toast in self.toasts.iter().rev() {
                        let (dot_bg, dot_fg) = widgets::tone_colors(toast.tone, &p);
                        let _ = dot_bg;
                        ui.allocate_ui_with_layout(
                            egui::vec2(370.0, 0.0),
                            Layout::top_down(Align::Max),
                            |ui| {
                                Frame::new()
                                    .fill(p.surface)
                                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                                    .corner_radius(CornerRadius::same(theme::RADIUS_MD))
                                    .inner_margin(Margin::symmetric(14, 11))
                                    .shadow(egui::Shadow {
                                        offset: [0, 2],
                                        blur: 10,
                                        spread: 0,
                                        color: theme::alpha(
                                            p.shadow,
                                            if p.is_dark { 50 } else { 22 },
                                        ),
                                    })
                                    .show(ui, |ui| {
                                        ui.set_max_width(340.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 10.0;
                                            let toast_icon = match toast.tone {
                                                Tone::Success => Icon::Check,
                                                Tone::Danger => Icon::Close,
                                                Tone::Warning => Icon::Info,
                                                _ => Icon::Info,
                                            };
                                            let (r, _) = ui.allocate_exact_size(
                                                egui::Vec2::splat(26.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                r,
                                                egui::CornerRadius::same(theme::RADIUS_SM),
                                                dot_bg,
                                            );
                                            widgets::paint_icon(
                                                ui,
                                                r.shrink(6.0),
                                                toast_icon,
                                                dot_fg,
                                            );
                                            widgets::label(
                                                ui,
                                                toast.text.clone(),
                                                theme::font_regular(13.0),
                                                p.text,
                                            );
                                        });
                                    });
                            },
                        );
                        ui.add_space(6.0);
                    }
                });
            });
    }

    fn show_optimize_notice(&mut self, ctx: &egui::Context) {
        let Some(notice) = self.notice.clone() else {
            return;
        };
        let p = self.palette.clone();
        const W: f32 = 336.0;
        // Successful runs have no detail line, so their notice is shorter.
        let height = if notice.detail.is_empty() {
            112.0
        } else {
            140.0
        };
        let ppp = ctx.pixels_per_point().max(1.0);
        let (x, y) = match platform::primary_work_area() {
            Some(w) => (
                w.right as f32 / ppp - W - 16.0,
                w.bottom as f32 / ppp - height - 12.0,
            ),
            None => (64.0, 64.0),
        };
        let builder = egui::ViewportBuilder::default()
            .with_title("Deryxen Notification")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_inner_size([W, height])
            .with_position([x, y])
            .with_taskbar(false)
            .with_active(false)
            .with_always_on_top();
        let id = egui::ViewportId::from_hash_of("deryxen_optimize_notice");
        let palette = p.clone();
        let outcome = ctx.show_viewport_immediate(id, builder, |vctx, class| {
            if matches!(class, egui::ViewportClass::Embedded) {
                return NoticeOutcome::default();
            }
            render_optimize_notice(vctx, &palette, &notice)
        });

        if let Some(n) = self.notice.as_mut() {
            n.hovered = outcome.hovered;
            if outcome.dismiss && n.closing_at.is_none() {
                n.closing_at = Some(Instant::now());
            }
        }
        if outcome.open_main && !self.quit_requested {
            // The "..." button opens the main window on the Memory Cleaner screen.
            self.screen = Screen::Memory;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }
}

impl Drop for DeryxenApp {
    fn drop(&mut self) {
        if let Some(tray) = self._tray.as_mut() {
            tray.shutdown();
        }
        platform::shutdown_worker(&self.app_control);
    }
}

impl eframe::App for DeryxenApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(tray) = self._tray.as_mut() {
            tray.shutdown();
        }
        platform::shutdown_worker(&self.app_control);
    }

    #[allow(clippy::all)]
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // The standard Close button hides the main window and keeps Deryxen
        // running with its tray watchers. Only Exit Deryxen ends the process.
        if !self.quit_requested && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if let Some(tray) = self._tray.as_mut() {
            tray.refresh();
        }
        self.apply_theme(ctx);

        // The layout is designed for a 1240 x 1040 window; the sidebar alone
        // needs about 740 logical px of height. On small displays the created
        // window can be larger than the work area (the window is sized in
        // points and the minimum size is scaled by the display DPI), which
        // cuts the bottom of the sidebar off the screen. Fit the window to the
        // work area and scale the interface down once at startup so the whole
        // sidebar is visible.
        if self.fit_frames == 4 {
            // The resize lands on the next frame; place the window in the work
            // area then so the whole fitted layout is on screen.
            let ppp = ctx.pixels_per_point().max(0.1);
            let (x, y) = match platform::primary_work_area() {
                Some(a) => (a.left as f32, a.top as f32),
                None => (0.0, 0.0),
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                x / ppp,
                y / ppp,
            )));
            self.fit_frames = 5;
            ctx.request_repaint();
        }
        if self.fit_frames < 4 {
            self.fit_frames += 1;
            let zoom = ctx.zoom_factor();
            let ppp = ctx.pixels_per_point();
            let native = (ppp / zoom.max(0.01)).max(0.1);
            let vp = ctx.input(|i| i.viewport().clone());
            // Work area in physical pixels.
            let work = platform::primary_work_area()
                .map(|a| egui::vec2((a.right - a.left) as f32, (a.bottom - a.top) as f32))
                .or_else(|| {
                    vp.monitor_size
                        .filter(|m| m.x > 1.0 && m.y > 1.0)
                        .map(|m| m * ppp)
                });
            if let Some(work) = work {
                if work.x > 1.0 && work.y > 1.0 {
                    // Window chrome (title bar and borders), in physical pixels.
                    let (chrome_w, chrome_h) = match (vp.outer_rect, vp.inner_rect) {
                        (Some(o), Some(i)) => (
                            ((o.width() - i.width()) * ppp).clamp(0.0, 80.0),
                            ((o.height() - i.height()) * ppp).clamp(0.0, 120.0),
                        ),
                        _ => (16.0, 48.0),
                    };
                    let avail_w = (work.x - chrome_w - 8.0).max(320.0);
                    let avail_h = (work.y - chrome_h - 8.0).max(240.0);
                    const MIN_W: f32 = 1090.0;
                    const MIN_H: f32 = 748.0;
                    const DESIGN_W: f32 = 1240.0;
                    const DESIGN_H: f32 = 1040.0;
                    let target = (avail_h / (native * MIN_H))
                        .min(avail_w / (native * MIN_W))
                        .min(1.0);
                    let cur_phys = ctx.screen_rect().size() * ppp;
                    let wants = egui::vec2(DESIGN_W, DESIGN_H) * (zoom * native);
                    let too_big = cur_phys.x > work.x - 1.0
                        || cur_phys.y > work.y - 1.0
                        || wants.x > work.x - 1.0
                        || wants.y > work.y - 1.0;
                    if target < 0.999 || too_big {
                        let new_zoom = (zoom * target).max(0.4);
                        let scale = new_zoom / zoom;
                        // Fit the window to the work area, keeping the design's
                        // width when there is room.
                        let inner = egui::vec2(
                            DESIGN_W.min(avail_w / (ppp * scale)),
                            DESIGN_H.min(avail_h / (ppp * scale)),
                        );
                        // Viewport commands sent this frame are applied with the
                        // current pixels-per-point (the new zoom takes effect on
                        // the next pass), so convert through the current ppp.
                        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                            MIN_W * scale,
                            MIN_H * scale,
                        )));
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                            inner.x * scale,
                            inner.y * scale,
                        )));
                        if scale < 0.999 {
                            ctx.set_zoom_factor(new_zoom);
                        }
                        ctx.request_repaint();
                        self.fit_frames = 4;
                    } else {
                        self.fit_frames = 5;
                    }
                }
            }
        }

        // Leaving Settings cancels an unfinished shortcut recording.
        if self.hotkey_recording && self.screen != Screen::Settings {
            self.hotkey_recording = false;
            self.hotkey_pending = None;
            self.hotkey_capture_hint = None;
            self.hotkey_error = None;
        }

        #[cfg(windows)]
        {
            let hotkey_pressed = platform::hotkey_pressed(&self.hotkey_state);
            // Do not start an optimization while the shortcut recorder is listening.
            if hotkey_pressed && !self.hotkey_recording {
                self.request_clean("Hotkey");
            }
        }
        self.sync_shared_status();
        self.handle_tray_actions(ctx);

        self.handle_events(ctx);
        self.poll_updates(ctx);
        self.maybe_auto_update_check(ctx);
        self.tick_notice();

        self.main_ui(ctx);
        self.show_toasts(ctx);
        self.show_optimize_notice(ctx);

        // Keep the single compact Optimizer viewport registered. It is created
        // hidden and only becomes visible when the open flag is set.
        let optimizer_shared = self.optimizer.clone();
        let optimizer_builder = self
            .optimizer
            .builder(self.settings.memory_watcher.always_on_top);
        ctx.show_viewport_deferred(
            optimizer::viewport_id(),
            optimizer_builder,
            move |octx, class| {
                if matches!(class, egui::ViewportClass::Deferred) {
                    optimizer::render(octx, &optimizer_shared);
                }
            },
        );

        // Hide the main window again once a tray-opened Optimizer has had a
        // chance to register its viewport.
        if platform::take_hide_main_after_optimizer() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        let repaint_ms = if self.notice.is_some() {
            16
        } else if self.update_busy() {
            100
        } else if self.cleaning || !self.toasts.is_empty() {
            100
        } else {
            350
        };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));
        let _ = (&self.started, &self.paths, RichText::new(""));
    }
}

// ---------------------------------------------------------------------------
// Memory optimization notification (separate always-on-top overlay viewport)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct NoticeOutcome {
    hovered: bool,
    dismiss: bool,
    open_main: bool,
}

fn fade_color(c: egui::Color32, alpha: f32) -> egui::Color32 {
    let a = (c.a() as f32 * alpha.clamp(0.0, 1.0)).round() as u8;
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Draw the notification in its own borderless window. Returns what the user did.
fn render_optimize_notice(
    vctx: &egui::Context,
    p: &Palette,
    notice: &OptimizeNotice,
) -> NoticeOutcome {
    let mut outcome = NoticeOutcome::default();
    let now = Instant::now();
    // Slide and fade in over 240 ms, fade out over 160 ms.
    let enter = (now.duration_since(notice.shown_at).as_secs_f32() / 0.24).clamp(0.0, 1.0);
    let enter = 1.0 - (1.0 - enter).powi(3);
    let leave = notice
        .closing_at
        .map(|c| (now.duration_since(c).as_secs_f32() / 0.16).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let opacity = (enter * (1.0 - leave)).clamp(0.0, 1.0);
    let slide = (1.0 - enter) * 26.0;

    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(egui::Color32::TRANSPARENT)
                .inner_margin(Margin::same(0)),
        )
        .show(vctx, |ui| {
            let full = ui.max_rect();
            let toast = egui::Rect::from_min_size(
                egui::Pos2::new(full.left() + 8.0 + slide, full.top() + 7.0),
                egui::vec2(full.width() - 16.0, full.height() - 14.0),
            );
            let painter = ui.painter().with_clip_rect(full);
            let body_resp = ui.interact(toast, ui.id().with("notice_body"), egui::Sense::click());

            // Shadow, body and edge.
            painter.rect_filled(
                toast.translate(egui::vec2(0.0, 2.0)).expand(1.0),
                CornerRadius::same(theme::RADIUS_LG + 1),
                fade_color(p.shadow, opacity),
            );
            painter.rect_filled(
                toast,
                CornerRadius::same(theme::RADIUS_LG),
                fade_color(p.surface, opacity),
            );
            painter.rect_stroke(
                toast,
                CornerRadius::same(theme::RADIUS_LG),
                Stroke::new(1.0_f32, fade_color(p.border_strong, opacity)),
                egui::StrokeKind::Inside,
            );

            // App badge and name.
            let badge = egui::Rect::from_min_size(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 10.0),
                egui::Vec2::splat(18.0),
            );
            painter.rect_filled(badge, CornerRadius::same(5), fade_color(p.accent, opacity));
            painter.text(
                badge.center() + egui::vec2(0.0, -0.5),
                Align2::CENTER_CENTER,
                "D",
                theme::font_bold(11.0),
                fade_color(p.on_accent, opacity),
            );
            painter.text(
                egui::Pos2::new(badge.right() + 7.0, badge.center().y),
                Align2::LEFT_CENTER,
                "Deryxen",
                theme::font_medium(12.5),
                fade_color(p.text_muted, opacity),
            );

            // Window controls: More (three dots) and Close (X).
            let btn = 24.0_f32;
            let close_rect = egui::Rect::from_min_size(
                egui::Pos2::new(toast.right() - 8.0 - btn, toast.top() + 7.0),
                egui::Vec2::splat(btn),
            );
            let more_rect = close_rect.translate(egui::vec2(-(btn + 2.0), 0.0));
            let more_resp =
                ui.interact(more_rect, ui.id().with("notice_more"), egui::Sense::click());
            let close_resp = ui.interact(
                close_rect,
                ui.id().with("notice_close"),
                egui::Sense::click(),
            );
            if more_resp.hovered() || close_resp.hovered() {
                let hover_rect = if close_resp.hovered() {
                    close_rect
                } else {
                    more_rect
                };
                painter.rect_filled(
                    hover_rect,
                    CornerRadius::same(6),
                    fade_color(p.surface_hover, opacity),
                );
            }
            let ctrl_color = fade_color(p.text_muted, opacity);
            for dx in [-3.5_f32, 0.0, 3.5] {
                painter.circle_filled(more_rect.center() + egui::vec2(dx, 0.0), 1.15, ctrl_color);
            }
            let cc = close_rect.center();
            let arm = 3.8_f32;
            painter.line_segment(
                [cc + egui::vec2(-arm, -arm), cc + egui::vec2(arm, arm)],
                Stroke::new(1.4_f32, ctrl_color),
            );
            painter.line_segment(
                [cc + egui::vec2(-arm, arm), cc + egui::vec2(arm, -arm)],
                Stroke::new(1.4_f32, ctrl_color),
            );

            // Headline.
            let headline_color = if notice.ok { p.text } else { p.danger };
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 42.0),
                Align2::LEFT_CENTER,
                notice.headline,
                theme::font_semibold(18.5),
                fade_color(headline_color, opacity),
            );

            // Real result lines.
            let line1 = format!("Reason: {}", notice.reason);
            let line2 = format!("Physical memory: {}", format::bytes(notice.freed_bytes));
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 64.0),
                Align2::LEFT_CENTER,
                line1,
                theme::font_regular(13.0),
                fade_color(p.text, opacity),
            );
            painter.text(
                egui::Pos2::new(toast.left() + 13.0, toast.top() + 81.0),
                Align2::LEFT_CENTER,
                line2,
                theme::font_regular(13.0),
                fade_color(p.text, opacity),
            );
            if !notice.detail.is_empty() {
                let detail_color = fade_color(p.text_muted, opacity);
                let galley = painter.layout(
                    notice.detail.clone(),
                    theme::font_regular(10.5),
                    detail_color,
                    toast.width() - 26.0,
                );
                painter.galley(
                    egui::Pos2::new(toast.left() + 13.0, toast.top() + 90.0),
                    galley,
                    detail_color,
                );
            }

            let pointer = vctx.input(|i| i.pointer.latest_pos());
            outcome.hovered = pointer.is_some_and(|pos| toast.contains(pos));
            if close_resp.clicked() {
                outcome.dismiss = true;
            } else if more_resp.clicked() {
                outcome.dismiss = true;
                outcome.open_main = true;
            } else if body_resp.clicked() {
                outcome.dismiss = true;
            }
            let _ = more_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let _ = close_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            vctx.request_repaint_after(Duration::from_millis(16));
        });
    outcome
}
