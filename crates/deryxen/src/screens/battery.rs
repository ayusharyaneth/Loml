//! Battery Monitor screen: live status, health details, weekly charging and
//! selected-day events, painted to the Deryxen design reference.

use crate::app::{local_day_start_ts, monday_of, DeryxenApp, Screen};
use crate::platform;
use crate::theme::*;
use crate::widgets::{self, Icon};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate};
use deryxen_core::battery::{
    compute_day_events, compute_day_summary, current_power_run, BatterySample, BatterySnapshot,
    BatterySource, DayEvent, DayEventKind, DaySummary, PowerSource, DAY_GAP_SECS,
};
use deryxen_core::format;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Id, Key, Layout, Margin, Painter, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use std::sync::Arc;

const RECENT_PAGE: usize = 8;

// ---------------------------------------------------------------------------
// Colour tokens
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct ToneColors {
    bg: Color32,
    bd: Color32,
    icon: Color32,
    text: Color32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PillTone {
    Info,
    Success,
    Danger,
    Neutral,
}

#[derive(Clone, Copy)]
struct BatteryColors {
    info: ToneColors,
    success: ToneColors,
    danger: ToneColors,
    warning: ToneColors,
    neutral: ToneColors,
    secondary_icon: Color32,
    pill_text_alt: Color32,
}

impl BatteryColors {
    fn new(p: &Palette) -> Self {
        if p.is_dark {
            Self {
                info: ToneColors {
                    bg: Color32::from_rgb(10, 36, 44),
                    bd: Color32::from_rgb(14, 53, 64),
                    icon: Color32::from_rgb(56, 194, 232),
                    text: Color32::from_rgb(106, 211, 240),
                },
                success: ToneColors {
                    bg: Color32::from_rgb(14, 36, 25),
                    bd: Color32::from_rgb(20, 53, 36),
                    icon: Color32::from_rgb(95, 207, 140),
                    text: Color32::from_rgb(139, 222, 172),
                },
                danger: ToneColors {
                    bg: p.danger_soft,
                    bd: widgets::blend(p.danger_soft, p.danger, 0.14),
                    icon: Color32::from_rgb(240, 106, 106),
                    text: Color32::from_rgb(245, 154, 154),
                },
                warning: ToneColors {
                    bg: p.warning_soft,
                    bd: widgets::blend(p.warning_soft, p.warning, 0.14),
                    icon: Color32::from_rgb(240, 196, 111),
                    text: Color32::from_rgb(240, 196, 111),
                },
                neutral: ToneColors {
                    bg: p.surface_alt,
                    bd: p.border_strong,
                    icon: p.text_faint,
                    text: p.text_muted,
                },
                secondary_icon: Color32::from_rgb(197, 202, 208),
                pill_text_alt: Color32::from_rgb(197, 202, 208),
            }
        } else {
            let tone = |bg: Color32, solid: Color32| ToneColors {
                bg,
                bd: widgets::blend(bg, solid, 0.18),
                icon: solid,
                text: solid,
            };
            Self {
                info: tone(p.info_soft, p.info),
                success: tone(p.success_soft, p.success),
                danger: tone(p.danger_soft, p.danger),
                warning: tone(p.warning_soft, p.warning),
                neutral: ToneColors {
                    bg: p.surface_alt,
                    bd: p.border_strong,
                    icon: p.text_muted,
                    text: p.text_muted,
                },
                secondary_icon: p.text_muted,
                pill_text_alt: p.text,
            }
        }
    }

    fn tone(self, tone: PillTone) -> ToneColors {
        match tone {
            PillTone::Info => self.info,
            PillTone::Success => self.success,
            PillTone::Danger => self.danger,
            PillTone::Neutral => self.neutral,
        }
    }
}

/// White ink at low alpha on the dark theme, dark ink on the light theme.
fn ink(p: &Palette, a: u8) -> Color32 {
    if p.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, a)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, ((a as f32) * 0.6).round() as u8)
    }
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

fn t_line(
    painter: &Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    line_h: f32,
    tracking: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = tracking;
        section.format.line_height = Some(line_h);
    }
    painter.layout_job(job)
}

fn t_wrap(
    painter: &Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
    line_h: f32,
    tracking: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, max_w.max(1.0));
    for section in &mut job.sections {
        section.format.extra_letter_spacing = tracking;
        section.format.line_height = Some(line_h);
    }
    painter.layout_job(job)
}

fn t_ellipsis(
    painter: &Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
    line_h: f32,
    tracking: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = tracking;
        section.format.line_height = Some(line_h);
    }
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(1.0),
        max_rows: 1,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

fn paint_centered(painter: &Painter, center_x: f32, y: f32, g: Arc<egui::Galley>, color: Color32) {
    painter.galley(Pos2::new(center_x - g.size().x / 2.0, y), g, color);
}

#[allow(clippy::too_many_arguments)]
fn paint_right(
    painter: &Painter,
    right_x: f32,
    y: f32,
    text: &str,
    font: egui::FontId,
    color: Color32,
    line_h: f32,
    max_w: f32,
) {
    let g = t_ellipsis(painter, text, font, color, max_w, line_h, 0.0);
    painter.galley(Pos2::new(right_x - g.size().x, y), g, color);
}

// ---------------------------------------------------------------------------
// Shared controls
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct PillSpec {
    text: String,
    tone: PillTone,
    icon: Icon,
}

fn pill_width(painter: &Painter, c: BatteryColors, spec: &PillSpec) -> f32 {
    let col = c.tone(spec.tone);
    let g = t_line(painter, &spec.text, font_medium(12.0), col.text, 16.0, 0.0);
    38.0 + g.size().x
}

fn paint_pill(painter: &Painter, c: BatteryColors, rect: Rect, spec: &PillSpec) {
    let col = c.tone(spec.tone);
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    painter.rect_filled(rect, radius, col.bg);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, col.bd),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 16.0, rect.center().y),
        Vec2::splat(12.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, spec.icon, col.icon);
    let g = t_line(painter, &spec.text, font_medium(12.0), col.text, 16.0, 0.0);
    painter.galley(
        Pos2::new(rect.left() + 28.0, rect.center().y - g.size().y / 2.0),
        g,
        col.text,
    );
}

fn interactive(ui: &Ui, rect: Rect, id: Id, enabled: bool) -> (egui::Response, bool) {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let activated = enabled
        && (response.clicked()
            || (response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space))));
    if activated {
        response.request_focus();
    }
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    (response, activated)
}

fn anim_bool(ctx: &egui::Context, id: Id, on: bool) -> f32 {
    if platform::animations_enabled() {
        ctx.animate_bool_with_time(id, on, MOTION_STANDARD)
    } else if on {
        1.0
    } else {
        0.0
    }
}

fn focus_ring(painter: &Painter, rect: Rect, p: &Palette, radius: u8) {
    painter.rect_stroke(
        rect.expand(1.5),
        CornerRadius::same(radius.saturating_add(1)),
        Stroke::new(1.5_f32, alpha(p.accent, 200)),
        StrokeKind::Outside,
    );
}

/// Secondary button with a 14 px leading icon and a 14/20 medium label.
#[allow(clippy::too_many_arguments)]
fn paint_secondary_button(
    painter: &Painter,
    p: &Palette,
    c: BatteryColors,
    rect: Rect,
    text: &str,
    icon: Icon,
    hovered: bool,
    pressed: bool,
    focused: bool,
    enabled: bool,
) {
    let radius = CornerRadius::same(RADIUS_SM);
    let fill = if !enabled {
        alpha(p.surface_alt, 128)
    } else if pressed {
        p.surface_strong
    } else if hovered {
        p.surface_hover
    } else {
        p.surface_alt
    };
    let border = if enabled {
        p.border_strong
    } else {
        alpha(p.border_strong, 128)
    };
    let text_color = if enabled { p.text } else { alpha(p.text, 96) };
    let icon_color = if enabled {
        c.secondary_icon
    } else {
        alpha(c.secondary_icon, 96)
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let body = rect.translate(Vec2::new(0.0, if pressed { 0.5 } else { 0.0 }));
    let g = t_line(painter, text, font_medium(14.0), text_color, 20.0, 0.0);
    let content_w = 14.0 + 8.0 + g.size().x;
    let start_x = body.center().x - content_w / 2.0;
    let icon_rect =
        Rect::from_min_size(Pos2::new(start_x, body.center().y - 7.0), Vec2::splat(14.0));
    widgets::paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, icon_color);
    painter.galley(
        Pos2::new(start_x + 22.0, body.center().y - g.size().y / 2.0),
        g,
        text_color,
    );
    if focused && enabled {
        focus_ring(painter, rect, p, RADIUS_SM);
    }
}

fn button_width(painter: &Painter, text: &str) -> f32 {
    let g = t_line(painter, text, font_medium(14.0), Color32::WHITE, 20.0, 0.0);
    46.0 + g.size().x
}

fn paint_card_box(painter: &Painter, p: &Palette, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), p.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
}

// ---------------------------------------------------------------------------
// View snapshot
// ---------------------------------------------------------------------------

struct BatteryView<'a> {
    p: &'a Palette,
    c: BatteryColors,
    bat: &'a BatterySnapshot,
    monitor: bool,
    samples: &'a [BatterySample],
    week_start: NaiveDate,
    selected_day: NaiveDate,
    today: NaiveDate,
    week_summaries: Vec<DaySummary>,
    selected_summary: DaySummary,
    selected_events: Vec<DayEvent>,
    day_start_pct: Option<u8>,
    day_end_pct: Option<u8>,
    effective_design_mwh: Option<u32>,
    manual_design_mwh: Option<u32>,
    design_saved_at: Option<i64>,
    full_capacity_mwh: Option<u32>,
    health_percent: Option<f32>,
    now: i64,
    run_since_ts: Option<i64>,
    run_start_pct: Option<u8>,
    hour_rates: Vec<(i64, f32)>,
    page: u32,
}

/// Duration with two-digit minutes once there is at least an hour.
fn dur_hm(secs: u64) -> String {
    if secs < 60 {
        format!("{}s", secs)
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

fn plural(n: u32, one: &str, many: &str) -> String {
    if n == 1 {
        format!("{n} {one}")
    } else {
        format!("{n} {many}")
    }
}

fn max_recent_page(total: usize) -> usize {
    if total <= RECENT_PAGE {
        0
    } else {
        (total - 1) / RECENT_PAGE
    }
}

fn recent_rows_on_page(total: usize, page: usize) -> usize {
    if total == 0 {
        0
    } else {
        let page = page.min(max_recent_page(total));
        (total - page * RECENT_PAGE).min(RECENT_PAGE)
    }
}

fn recent_card_height(view: &BatteryView) -> f32 {
    let total = view.samples.len();
    let rows = recent_rows_on_page(total, view.page as usize);
    let body_h = if total == 0 {
        176.0
    } else {
        44.0 * rows as f32
    };
    16.0 + 36.0 + 16.0 + 32.0 + body_h + 12.0 + 32.0 + 16.0
}

// ---------------------------------------------------------------------------
// Header
// ---------------------------------------------------------------------------

fn live_status_spec(bat: &BatterySnapshot) -> PillSpec {
    let (text, tone, icon) = if !bat.present {
        ("No battery", PillTone::Neutral, Icon::Battery)
    } else if bat.charging {
        ("Charging", PillTone::Info, Icon::BatteryCharging)
    } else if bat.full && bat.power_source == PowerSource::Ac {
        ("Full", PillTone::Success, Icon::CircleCheck)
    } else if bat.power_source == PowerSource::Battery && bat.percent.is_some_and(|v| v <= 20) {
        ("Low battery", PillTone::Danger, Icon::CircleAlert)
    } else if bat.power_source == PowerSource::Ac {
        ("Plugged in", PillTone::Info, Icon::Plug)
    } else if bat.power_source == PowerSource::Battery {
        ("On battery", PillTone::Info, Icon::Battery)
    } else {
        ("Unavailable", PillTone::Neutral, Icon::Battery)
    };
    PillSpec {
        text: text.to_string(),
        tone,
        icon,
    }
}

fn recording_spec(monitor: bool) -> PillSpec {
    if monitor {
        PillSpec {
            text: "Recording on".to_string(),
            tone: PillTone::Success,
            icon: Icon::Activity,
        }
    } else {
        PillSpec {
            text: "Recording paused".to_string(),
            tone: PillTone::Neutral,
            icon: Icon::Activity,
        }
    }
}

/// Page header: title and subtitle on the left, live status pills on the right.
///
/// The pills are centred on the title block, not on the band, and the band
/// reserves the designed gap down to the first card. When the window is too
/// narrow the recording pill is dropped first, then the status pill, so the
/// title never runs underneath them.
fn paint_battery_header(painter: &Painter, view: &BatteryView, rect: Rect) {
    const TITLE_LH: f32 = 32.0;
    const SUB_GAP: f32 = 2.0;
    const SUB_LH: f32 = 20.0;
    const PILL_H: f32 = 28.0;
    const PILL_GAP: f32 = 8.0;
    const MIN_TITLE_W: f32 = 160.0;

    let p = view.p;
    let block_h = TITLE_LH + SUB_GAP + SUB_LH;
    let pill_top = rect.top() + (block_h - PILL_H) / 2.0;

    let live = live_status_spec(view.bat);
    let rec = recording_spec(view.monitor);
    let live_w = pill_width(painter, view.c, &live);
    let rec_w = pill_width(painter, view.c, &rec);

    let room = rect.width() - MIN_TITLE_W - 24.0;
    let (show_live, show_rec) = if live_w + PILL_GAP + rec_w <= room {
        (true, true)
    } else if live_w <= room {
        (true, false)
    } else {
        (false, false)
    };

    let mut right = rect.right();
    if show_rec {
        let pill_rect =
            Rect::from_min_size(Pos2::new(right - rec_w, pill_top), Vec2::new(rec_w, PILL_H));
        paint_pill(painter, view.c, pill_rect, &rec);
        right = pill_rect.left() - PILL_GAP;
    }
    let mut text_right = rect.right();
    if show_live {
        let pill_rect = Rect::from_min_size(
            Pos2::new(right - live_w, pill_top),
            Vec2::new(live_w, PILL_H),
        );
        paint_pill(painter, view.c, pill_rect, &live);
        text_right = pill_rect.left() - PILL_GAP;
    } else if show_rec {
        text_right = right;
    }

    let text_w = (text_right - rect.left()).max(60.0);
    let title = t_ellipsis(
        painter,
        "Battery Monitor",
        font_semibold(24.0),
        p.text,
        text_w,
        TITLE_LH,
        -0.48,
    );
    painter.galley(rect.min, title, p.text);
    let sub = t_ellipsis(
        painter,
        Screen::Battery.subtitle(),
        font_regular(14.0),
        p.text_muted,
        text_w,
        SUB_LH,
        0.0,
    );
    painter.galley(
        Pos2::new(rect.left(), rect.top() + TITLE_LH + SUB_GAP),
        sub,
        p.text_muted,
    );
}

// ---------------------------------------------------------------------------
// Battery status card
// ---------------------------------------------------------------------------

fn status_color(bat: &BatterySnapshot, p: &Palette) -> Color32 {
    if !bat.present {
        p.text_muted
    } else if bat.charging {
        p.accent_text
    } else if bat.full && bat.power_source == PowerSource::Ac {
        p.success
    } else if bat.power_source == PowerSource::Battery && bat.percent.is_some_and(|v| v <= 20) {
        p.danger
    } else if bat.power_source == PowerSource::Battery {
        p.info
    } else {
        p.text_muted
    }
}

fn status_line(bat: &BatterySnapshot) -> String {
    if !bat.present {
        return "No battery detected".to_string();
    }
    if bat.charging {
        let suffix = match bat.percent {
            Some(v) if v >= 90 => " · almost full",
            _ => "",
        };
        format!("Charging{suffix}")
    } else if bat.full && bat.power_source == PowerSource::Ac {
        "Plugged in · fully charged".to_string()
    } else if bat.power_source == PowerSource::Ac {
        "Plugged in · not charging".to_string()
    } else if bat.power_source == PowerSource::Battery {
        "On battery".to_string()
    } else {
        "Unavailable".to_string()
    }
}

/// Human wording for the estimate beside the battery level.
fn about_duration(secs: u64) -> String {
    if secs < 60 {
        "a minute".to_string()
    } else if secs < 3600 {
        let mins = ((secs + 30) / 60).max(1);
        format!("{mins} min")
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    }
}

/// Label and value for the block on the right of the big percentage, plus
/// whether the value is a real estimate (false renders it as unavailable).
fn estimate_block(bat: &BatterySnapshot) -> Option<(&'static str, String, bool)> {
    if !bat.present {
        return None;
    }
    if bat.charging {
        let (value, known) = match bat.estimated_full_seconds {
            Some(secs) => (format!("about {}", about_duration(secs as u64)), true),
            None => ("Unavailable".to_string(), false),
        };
        Some(("Full in", value, known))
    } else if bat.full && bat.power_source == PowerSource::Ac {
        Some(("", "Fully charged".to_string(), true))
    } else if bat.power_source == PowerSource::Battery {
        let (value, known) = match bat.remaining_seconds {
            Some(secs) => (format!("about {}", about_duration(secs as u64)), true),
            None => ("Unavailable".to_string(), false),
        };
        Some(("Battery left", value, known))
    } else if bat.power_source == PowerSource::Ac {
        Some(("", "Not charging".to_string(), true))
    } else {
        Some(("", "Unavailable".to_string(), false))
    }
}

/// Segmented battery bar: ten cells plus the terminal cap.
fn paint_battery_segments(painter: &Painter, p: &Palette, bat: &BatterySnapshot, rect: Rect) {
    let pct = if bat.present {
        bat.percent.map(|v| v.min(100) as f32)
    } else {
        None
    };
    let low = bat.present
        && bat.power_source == PowerSource::Battery
        && !bat.charging
        && pct.is_some_and(|v| v <= 20.0);
    let fill_col = if low { p.danger } else { p.accent };
    let track = p.gauge_track;

    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, p.border_strong),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(6.0);
    if inner.width() > 8.0 && inner.height() > 4.0 {
        let count = 10usize;
        let gap = 2.0_f32;
        let seg_w = ((inner.width() - gap * (count as f32 - 1.0)) / count as f32).max(2.0);
        let filled = pct
            .map(|v| (v / 10.0).round().clamp(0.0, count as f32) as usize)
            .unwrap_or(0);
        for i in 0..count {
            let x = inner.left() + i as f32 * (seg_w + gap);
            let seg =
                Rect::from_min_size(Pos2::new(x, inner.top()), Vec2::new(seg_w, inner.height()));
            let color = if i < filled { fill_col } else { track };
            painter.rect_filled(seg, CornerRadius::same(6), color);
        }
    }
    let cap = Rect::from_center_size(
        Pos2::new(rect.right() + 9.0, rect.center().y),
        Vec2::new(8.0, 24.0),
    );
    painter.rect_filled(cap, CornerRadius::same(2), track);
}

/// Small chart inside the status card: reported charge rate over the last hour.
fn paint_rate_chart(painter: &Painter, view: &BatteryView, rect: Rect) {
    let p = view.p;
    painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), p.bg);
    let inner_left = rect.left() + 16.0;
    let inner_right = rect.right() - 16.0;
    let inner_w = (inner_right - inner_left).max(40.0);

    let rates = &view.hour_rates;
    let caption = if rates.len() >= 2 {
        let first = rates.first().map(|r| r.1).unwrap_or(0.0);
        let last = rates.last().map(|r| r.1).unwrap_or(0.0);
        let mut text = format!("{first:.1} W → {last:.1} W");
        if view.bat.charging && last < first * 0.82 && first - last > 0.3 {
            text.push_str(" · slows as the battery fills");
        }
        text
    } else if rates.len() == 1 {
        format!("{:.1} W now", rates[0].1)
    } else {
        String::new()
    };
    let cap_g = if caption.is_empty() {
        None
    } else {
        Some(t_ellipsis(
            painter,
            &caption,
            font_regular(12.0),
            p.text_muted,
            inner_w * 0.68,
            16.0,
            0.0,
        ))
    };
    let cap_w = cap_g.as_ref().map(|g| g.size().x + 10.0).unwrap_or(0.0);
    let title_g = t_ellipsis(
        painter,
        "Charge rate, last hour",
        font_medium(12.0),
        p.text,
        inner_w - cap_w,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(inner_left, rect.top() + 12.0), title_g, p.text);
    if let Some(g) = cap_g {
        let w = g.size().x;
        painter.galley(
            Pos2::new(inner_right - w, rect.top() + 12.0),
            g,
            p.text_muted,
        );
    }

    let plot_left = inner_left;
    let plot_right = inner_right;
    let plot_top = rect.top() + 36.0;
    let plot_bottom = rect.top() + 84.0;
    if plot_bottom - plot_top < 12.0 {
        return;
    }
    if rates.is_empty() {
        let msg = if view.monitor {
            "No charge rate recorded in the last hour"
        } else {
            "Recording is paused"
        };
        let g = t_line(painter, msg, font_regular(12.0), p.text_faint, 16.0, 0.0);
        paint_centered(
            painter,
            rect.center().x,
            (plot_top + plot_bottom) * 0.5 - 8.0,
            g,
            p.text_faint,
        );
    } else {
        let from = view.now - 3600;
        let max_w = rates.iter().map(|r| r.1).fold(0.0_f32, f32::max).max(0.5) * 1.2;
        let plot_w = (plot_right - plot_left).max(1.0);
        let plot_h = (plot_bottom - plot_top).max(1.0);
        let pts: Vec<Pos2> = rates
            .iter()
            .map(|(ts, w)| {
                let x = plot_left + (((*ts - from) as f32 / 3600.0).clamp(0.0, 1.0)) * plot_w;
                let y = plot_bottom - ((*w / max_w).clamp(0.0, 1.0)) * plot_h;
                Pos2::new(x, y)
            })
            .collect();
        for pair in pts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if (b.x - a.x).abs() < 0.01 {
                continue;
            }
            let quad = vec![
                a,
                b,
                Pos2::new(b.x, plot_bottom),
                Pos2::new(a.x, plot_bottom),
            ];
            painter.add(Shape::convex_polygon(
                quad,
                alpha(p.accent, 31),
                Stroke::NONE,
            ));
        }
        if pts.len() >= 2 {
            painter.add(Shape::line(pts, Stroke::new(2.0_f32, p.accent)));
        }
    }

    let label_y = rect.top() + 92.0;
    let start_label = format::timestamp(view.now - 3600, "%H:%M");
    let start_g = t_line(
        painter,
        &start_label,
        font_regular(12.0),
        p.text_muted,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(plot_left, label_y), start_g, p.text_muted);
    paint_right(
        painter,
        plot_right,
        label_y,
        "Now",
        font_regular(12.0),
        p.text_muted,
        16.0,
        60.0,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_stat_column(
    painter: &Painter,
    p: &Palette,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    value: &str,
    value_color: Color32,
    sub: &str,
) {
    let w = w.max(20.0);
    let lg = t_ellipsis(
        painter,
        label,
        font_regular(12.0),
        p.text_faint,
        w,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(x, y), lg, p.text_faint);
    let vg = t_ellipsis(
        painter,
        value,
        font_mono_medium(13.0),
        value_color,
        w,
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(x, y + 18.0), vg, value_color);
    let sg = t_ellipsis(painter, sub, font_regular(12.0), p.text_muted, w, 16.0, 0.0);
    painter.galley(Pos2::new(x, y + 40.0), sg, p.text_muted);
}

fn paint_status_card(painter: &Painter, view: &BatteryView, rect: Rect) {
    let p = view.p;
    let bat = view.bat;
    paint_card_box(painter, p, rect);
    let inner_left = rect.left() + 20.0;
    let inner_w = (rect.width() - 40.0).max(80.0);
    let inner_right = inner_left + inner_w;
    let header_top = rect.top() + 17.0;

    // Header: icon, title, subtitle and the power source pill.
    let (pill_text, tone, icon) = if !bat.present {
        ("Unavailable".to_string(), PillTone::Neutral, Icon::Battery)
    } else {
        match bat.power_source {
            PowerSource::Ac => {
                let since = view
                    .run_since_ts
                    .map(|ts| format!(" since {}", format::timestamp(ts, "%H:%M")));
                match since {
                    Some(suffix) => (format!("Plugged in{suffix}"), PillTone::Info, Icon::Plug),
                    None => ("Plugged in".to_string(), PillTone::Info, Icon::Plug),
                }
            }
            PowerSource::Battery => ("On battery".to_string(), PillTone::Info, Icon::Battery),
            PowerSource::Unknown => ("Unavailable".to_string(), PillTone::Neutral, Icon::Battery),
        }
    };
    let pill = PillSpec {
        text: pill_text,
        tone,
        icon,
    };
    let pill_w = pill_width(painter, view.c, &pill);
    let pill_rect = Rect::from_min_size(
        Pos2::new(inner_right - pill_w, rect.top() + 21.0),
        Vec2::new(pill_w, 28.0),
    );
    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(
        painter.clone(),
        icon_rect,
        Icon::BatteryCharging,
        p.text_faint,
    );
    let text_w = (inner_w - 28.0 - pill_w - 12.0).max(40.0);
    let title_g = t_ellipsis(
        painter,
        "Battery status",
        font_semibold(15.0),
        p.text,
        text_w,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub_g = t_ellipsis(
        painter,
        "Updated live from Windows",
        font_regular(12.0),
        p.text_muted,
        text_w,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left + 28.0, header_top + 20.0),
        sub_g,
        p.text_muted,
    );
    paint_pill(painter, view.c, pill_rect, &pill);

    // Big percentage and status line.
    let pct_text = match (bat.present, bat.percent) {
        (true, Some(v)) => format!("{}%", v.min(100)),
        _ => "Unavailable".to_string(),
    };
    let pct_color = if bat.present && bat.percent.is_some() {
        p.text
    } else {
        p.text_faint
    };
    let pct_g = t_line(
        painter,
        &pct_text,
        font_semibold(34.0),
        pct_color,
        40.0,
        -1.02,
    );
    painter.galley(Pos2::new(inner_left, rect.top() + 69.0), pct_g, pct_color);
    let line = status_line(bat);
    let scol = status_color(bat, p);
    let line_g = t_ellipsis(
        painter,
        &line,
        font_medium(14.0),
        scol,
        inner_w - 8.0,
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(inner_left, rect.top() + 111.0), line_g, scol);

    // Estimate block on the right.
    if let Some((label, value, known)) = estimate_block(bat) {
        let value_w = (inner_w * 0.42).max(80.0);
        if !label.is_empty() {
            paint_right(
                painter,
                inner_right,
                rect.top() + 89.0,
                label,
                font_regular(12.0),
                p.text_muted,
                16.0,
                value_w,
            );
        }
        let color = if known { p.text } else { p.text_faint };
        paint_right(
            painter,
            inner_right,
            rect.top() + 107.0,
            &value,
            font_semibold(18.0),
            color,
            24.0,
            value_w,
        );
    }

    // Segmented battery bar.
    let bar_rect = Rect::from_min_size(
        Pos2::new(inner_left, rect.top() + 143.0),
        Vec2::new((inner_w - 13.0).max(40.0), 56.0),
    );
    paint_battery_segments(painter, p, bat, bar_rect);

    // Four stat columns.
    let stats_top = rect.top() + 223.0;
    let col_fracs = [0.0_f32, 0.279, 0.535, 0.789];
    let col_w = inner_w * 0.25;
    let pct = if bat.present { bat.percent } else { None };

    let rate_text = if bat.rate_mw.is_some() {
        format::power_rate(bat.rate_mw)
    } else {
        "Unavailable".to_string()
    };
    let rate_color = match bat.rate_mw {
        None => p.text_faint,
        Some(rate) if bat.charging || rate > 0 => p.accent_text,
        Some(_) => p.text,
    };
    let rate_sub = if !bat.present {
        "No battery"
    } else if bat.rate_mw.is_none() {
        "Not reported"
    } else if bat.charging {
        if pct.is_some_and(|v| v >= 90) {
            "Slowing near full"
        } else {
            "Charging"
        }
    } else if bat.full && bat.power_source == PowerSource::Ac {
        "Not charging"
    } else if bat.power_source == PowerSource::Battery {
        "Discharging"
    } else {
        "Not charging"
    };

    let rem = bat.remaining_capacity_mwh.filter(|v| *v > 0);
    let full = view.full_capacity_mwh;
    let energy_text = rem
        .map(format::capacity_mwh)
        .unwrap_or_else(|| "Unavailable".to_string());
    let energy_color = if rem.is_some() { p.text } else { p.text_faint };
    let energy_sub = match (rem, full) {
        (Some(_), Some(f)) => format!("of {}", format::capacity_mwh(f)),
        (Some(_), None) => "Full capacity not reported".to_string(),
        _ => "Not reported by this battery".to_string(),
    };

    let volt = bat.voltage_mv.filter(|v| *v > 0);
    let volt_text = volt
        .map(|v| format!("{:.1} V", v as f32 / 1000.0))
        .unwrap_or_else(|| "Unavailable".to_string());
    let volt_color = if volt.is_some() { p.text } else { p.text_faint };
    let volt_sub = if volt.is_some() {
        "Reported by Windows"
    } else {
        "Not reported by Windows"
    };

    let (charger_text, charger_color, charger_sub) = if !bat.present {
        (
            "Unavailable".to_string(),
            p.text_faint,
            "No battery".to_string(),
        )
    } else if bat.power_source == PowerSource::Ac {
        match view.run_since_ts {
            Some(ts) => {
                let dur = dur_hm((view.now - ts).max(0) as u64);
                let sub = match (view.run_start_pct, bat.percent) {
                    (Some(a), Some(b)) => format!("{a}% → {}%", b.min(100)),
                    (None, Some(b)) => format!("Now {}%", b.min(100)),
                    _ => "On AC".to_string(),
                };
                (dur, p.text, sub)
            }
            None => (
                "Unavailable".to_string(),
                p.text_faint,
                "No samples yet".to_string(),
            ),
        }
    } else if bat.power_source == PowerSource::Battery {
        (
            "Unavailable".to_string(),
            p.text_faint,
            "On battery".to_string(),
        )
    } else {
        (
            "Unavailable".to_string(),
            p.text_faint,
            "Not on charger".to_string(),
        )
    };

    let stats: [(&str, &str, Color32, &str); 4] = [
        ("Charge rate", &rate_text, rate_color, rate_sub),
        ("Energy stored", &energy_text, energy_color, &energy_sub),
        ("Voltage", &volt_text, volt_color, volt_sub),
        ("On charger", &charger_text, charger_color, &charger_sub),
    ];
    for (i, (label, value, color, sub)) in stats.iter().enumerate() {
        let x = inner_left + 4.0 + inner_w * col_fracs[i];
        paint_stat_column(
            painter,
            p,
            x,
            stats_top,
            col_w - 4.0,
            label,
            value,
            *color,
            sub,
        );
    }

    // Charge rate sparkline.
    let chart_rect = Rect::from_min_max(
        Pos2::new(inner_left, rect.top() + 291.0),
        Pos2::new(inner_right, rect.bottom() - 17.0),
    );
    if chart_rect.height() > 30.0 {
        paint_rate_chart(painter, view, chart_rect);
    }
}

// ---------------------------------------------------------------------------
// Battery details card
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum HealthStatus {
    Good,
    Fair,
    Poor,
}

impl HealthStatus {
    fn from_percent(percent: f32) -> Self {
        if percent >= 80.0 {
            Self::Good
        } else if percent >= 60.0 {
            Self::Fair
        } else {
            Self::Poor
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Good => "Good",
            Self::Fair => "Fair",
            Self::Poor => "Poor",
        }
    }

    fn tone(self, c: BatteryColors) -> ToneColors {
        match self {
            Self::Good => c.success,
            Self::Fair => c.warning,
            Self::Poor => c.danger,
        }
    }
}

fn battery_chemistry_label(bat: &BatterySnapshot) -> String {
    let Some(raw) = bat
        .chemistry
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return "Chemistry not reported".to_string();
    };
    let upper = raw.to_uppercase();
    if upper.starts_with("LII") || upper.starts_with("LIP") {
        "Lithium-ion".to_string()
    } else if upper.starts_with("LIF") {
        "Lithium iron phosphate".to_string()
    } else if upper.starts_with("NIMH") {
        "Nickel-metal hydride".to_string()
    } else if upper.starts_with("NICD") {
        "Nickel-cadmium".to_string()
    } else if upper.starts_with("LI") {
        "Lithium-ion".to_string()
    } else {
        raw.to_string()
    }
}

fn battery_model_label(bat: &BatterySnapshot) -> String {
    let model = bat
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let maker = bat
        .manufacturer
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match (maker, model) {
        (Some(m), Some(model)) => {
            if model.to_lowercase().contains(&m.to_lowercase()) {
                model.to_string()
            } else {
                format!("{m} {model}")
            }
        }
        (None, Some(model)) => model.to_string(),
        (Some(m), None) => m.to_string(),
        (None, None) => "Battery model unavailable".to_string(),
    }
}

/// Paint a row of transparent outlined chips, optionally led by an inline
/// label. Wraps onto another line when the card is narrow.
fn paint_chips(
    painter: &Painter,
    p: &Palette,
    x: f32,
    y: f32,
    max_x: f32,
    label: Option<&str>,
    chips: &[&str],
) -> f32 {
    let mut cx = x;
    let mut cy = y;
    let line_h = 21.0_f32;
    if let Some(label) = label {
        let g = t_line(painter, label, font_regular(12.0), p.text_muted, 16.0, 0.0);
        let w = g.size().x;
        if cx + w > max_x && cx > x {
            cx = x;
            cy += line_h + 6.0;
        }
        painter.galley(
            Pos2::new(cx, cy + (line_h - g.size().y) / 2.0),
            g,
            p.text_muted,
        );
        cx += w + 8.0;
    }
    for chip in chips {
        let g = t_line(painter, chip, font_regular(12.0), p.text_muted, 16.0, 0.0);
        let w = g.size().x + 18.0;
        if cx + w > max_x && cx > x {
            cx = x;
            cy += line_h + 6.0;
        }
        let rect = Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(w, line_h));
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(cx + 9.0, cy + (line_h - g.size().y) / 2.0),
            g,
            p.text_muted,
        );
        cx += w + 8.0;
    }
    cy + line_h
}

fn paint_ghost_edit_button(ui: &Ui, painter: &Painter, p: &Palette, rect: Rect, id: Id) -> bool {
    let (resp, activated) = interactive(ui, rect, id, true);
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    if pressed {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), p.surface_strong);
    } else if hovered {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), p.surface_hover);
    }
    let g = t_line(painter, "Edit", font_medium(14.0), p.text, 20.0, 0.0);
    let content_w = 14.0 + 8.0 + g.size().x;
    let start_x = rect.center().x - content_w / 2.0;
    let icon_rect =
        Rect::from_min_size(Pos2::new(start_x, rect.center().y - 7.0), Vec2::splat(14.0));
    widgets::paint_icon_painter(
        painter.with_clip_rect(rect),
        icon_rect,
        Icon::Pencil,
        p.text_muted,
    );
    painter.galley(
        Pos2::new(start_x + 22.0, rect.center().y - g.size().y / 2.0),
        g,
        p.text,
    );
    if resp.has_focus() {
        focus_ring(painter, rect, p, RADIUS_SM);
    }
    activated
}

fn paint_details_card(ui: &Ui, painter: &Painter, view: &BatteryView, rect: Rect) -> bool {
    let p = view.p;
    let c = view.c;
    let bat = view.bat;
    let mut open_design = false;
    paint_card_box(painter, p, rect);
    let inner_left = rect.left() + 20.0;
    let inner_w = (rect.width() - 40.0).max(120.0);
    let inner_right = inner_left + inner_w;
    let header_top = rect.top() + 17.0;

    // Header.
    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Info, p.text_faint);
    let title_g = t_ellipsis(
        painter,
        "Battery details",
        font_semibold(15.0),
        p.text,
        inner_w - 28.0,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub_g = t_ellipsis(
        painter,
        "What Windows and the battery report about this battery",
        font_regular(12.0),
        p.text_muted,
        inner_w - 28.0,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left + 28.0, header_top + 20.0),
        sub_g,
        p.text_muted,
    );

    // Model tile.
    let model_top = rect.top() + 69.0;
    let tile = Rect::from_min_size(Pos2::new(inner_left, model_top), Vec2::splat(44.0));
    painter.rect_filled(tile, CornerRadius::same(RADIUS_MD), p.accent_soft);
    let tile_icon = Rect::from_center_size(tile.center(), Vec2::splat(22.0));
    widgets::paint_icon_painter(painter.clone(), tile_icon, Icon::Battery, p.accent);
    let model_left = tile.right() + 12.0;
    let model_w = (inner_right - model_left).max(60.0);
    let model_text = battery_model_label(bat);
    let model_g = t_ellipsis(
        painter,
        &model_text,
        font_mono_medium(13.0),
        p.text,
        model_w,
        18.0,
        0.0,
    );
    painter.galley(Pos2::new(model_left, model_top + 4.0), model_g, p.text);
    let chem = battery_chemistry_label(bat);
    let model_sub_text = if bat.present && bat.source == BatterySource::WindowsPowerApi {
        format!("{chem} · read from the Windows power API")
    } else if bat.present {
        format!("{chem} · Windows did not report the battery details")
    } else {
        "No battery reported by Windows".to_string()
    };
    let model_sub = t_ellipsis(
        painter,
        &model_sub_text,
        font_regular(12.0),
        p.text_muted,
        model_w,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(model_left, model_top + 24.0),
        model_sub,
        p.text_muted,
    );

    // Full charge capacity and health subcards.
    let sub_top = rect.top() + 125.0;
    let health_known = view.health_percent.is_some();
    let sub_h = if health_known { 123.0 } else { 129.0 };
    let col_gap = 12.0_f32;
    let col_w = ((inner_w - col_gap) / 2.0).max(80.0);
    let left_sub = Rect::from_min_size(Pos2::new(inner_left, sub_top), Vec2::new(col_w, sub_h));
    let right_sub = Rect::from_min_size(
        Pos2::new(inner_left + col_w + col_gap, sub_top),
        Vec2::new(col_w, sub_h),
    );

    // Left: full charge capacity.
    painter.rect_filled(left_sub, CornerRadius::same(RADIUS_SM), p.bg);
    painter.rect_stroke(
        left_sub,
        CornerRadius::same(RADIUS_SM),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let lx = left_sub.left() + 12.0;
    let lw = (left_sub.width() - 24.0).max(40.0);
    let llabel = t_ellipsis(
        painter,
        "Full charge capacity",
        font_regular(12.0),
        p.text_muted,
        lw,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(lx, left_sub.top() + 12.0), llabel, p.text_muted);
    let full = view.full_capacity_mwh;
    let (full_text, full_color, full_sub) = match full {
        Some(mwh) => {
            let sub = if health_known {
                match view.effective_design_mwh {
                    Some(d) => format!("of {} when new", format::capacity_mwh(d)),
                    None => "What it holds when full today".to_string(),
                }
            } else {
                "What it holds when full today".to_string()
            };
            (format::capacity_mwh(mwh), p.text, sub)
        }
        None => (
            "Unavailable".to_string(),
            p.text_faint,
            "Not reported by this battery".to_string(),
        ),
    };
    let full_g = t_ellipsis(
        painter,
        &full_text,
        font_semibold(18.0),
        full_color,
        lw,
        24.0,
        -0.18,
    );
    painter.galley(Pos2::new(lx, left_sub.top() + 32.0), full_g, full_color);
    let full_sub_g = t_wrap(
        painter,
        &full_sub,
        font_regular(12.0),
        p.text_muted,
        lw,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(lx, left_sub.top() + 60.0),
        full_sub_g,
        p.text_muted,
    );

    // Right: health, either calculated or explained.
    if let Some(pct) = view.health_percent {
        let status = HealthStatus::from_percent(pct);
        let tone = status.tone(c);
        painter.rect_filled(right_sub, CornerRadius::same(RADIUS_SM), tone.bg);
        painter.rect_stroke(
            right_sub,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.0_f32, tone.bd),
            StrokeKind::Inside,
        );
        let rx = right_sub.left() + 16.0;
        let rw = (right_sub.width() - 32.0).max(40.0);
        let rlabel = t_ellipsis(
            painter,
            "Health",
            font_regular(12.0),
            p.text_muted,
            rw,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(rx, right_sub.top() + 16.0), rlabel, p.text_muted);

        // Status pill on the top right.
        let label = status.label();
        let pg = t_line(painter, label, font_medium(12.0), tone.text, 16.0, 0.0);
        let pill_w = 10.0 + 12.0 + 4.0 + pg.size().x + 12.0;
        let pill_h = 24.0;
        let pill_rect = Rect::from_min_size(
            Pos2::new(right_sub.right() - 16.0 - pill_w, right_sub.top() + 12.0),
            Vec2::new(pill_w, pill_h),
        );
        painter.rect_filled(pill_rect, CornerRadius::same(12), tone.bg);
        painter.rect_stroke(
            pill_rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, tone.bd),
            StrokeKind::Inside,
        );
        let shield_rect = Rect::from_center_size(
            Pos2::new(pill_rect.left() + 10.0 + 6.0, pill_rect.center().y),
            Vec2::splat(12.0),
        );
        widgets::paint_icon_painter(painter.clone(), shield_rect, Icon::Shield, tone.icon);
        painter.galley(
            Pos2::new(
                pill_rect.left() + 10.0 + 12.0 + 4.0,
                pill_rect.center().y - pg.size().y / 2.0,
            ),
            pg,
            tone.text,
        );

        let value_text = format!("{pct:.0}%");
        let value_g = t_line(
            painter,
            &value_text,
            font_semibold(18.0),
            tone.text,
            24.0,
            -0.18,
        );
        painter.galley(Pos2::new(rx, right_sub.top() + 40.0), value_g, tone.text);

        // Progress bar.
        let bar_rect =
            Rect::from_min_size(Pos2::new(rx, right_sub.top() + 68.0), Vec2::new(rw, 6.0));
        painter.rect_filled(bar_rect, CornerRadius::same(3), p.gauge_track);
        let frac = (pct / 100.0).clamp(0.0, 1.0);
        if frac > 0.0 {
            let fill_w = (rw * frac).max(4.0);
            let fill_rect = Rect::from_min_size(
                Pos2::new(rx, right_sub.top() + 68.0),
                Vec2::new(fill_w, 6.0),
            );
            painter.rect_filled(fill_rect, CornerRadius::same(3), tone.icon);
        }

        let diff = match (view.full_capacity_mwh, view.effective_design_mwh) {
            (Some(f), Some(d)) => (f as f64 - d as f64) / 1000.0,
            _ => 0.0,
        };
        let holds = if diff.abs() < 0.05 {
            "Holds about the same as new".to_string()
        } else if diff > 0.0 {
            format!("Holds about {diff:.1} Wh less than new")
        } else {
            format!("Holds about {:.1} Wh more than new", -diff)
        };
        let holds_g = t_wrap(
            painter,
            &holds,
            font_regular(12.0),
            p.text_muted,
            rw,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(rx, right_sub.top() + 78.0), holds_g, p.text_muted);
    } else {
        painter.rect_stroke(
            right_sub,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );
        let rx = right_sub.left() + 12.0;
        let rw = (right_sub.width() - 24.0).max(40.0);
        let rlabel = t_ellipsis(
            painter,
            "Health",
            font_regular(12.0),
            p.text_muted,
            rw,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(rx, right_sub.top() + 12.0), rlabel, p.text_muted);
        let value_g = t_line(
            painter,
            "Can't calculate",
            font_semibold(18.0),
            p.text_muted,
            24.0,
            -0.18,
        );
        painter.galley(Pos2::new(rx, right_sub.top() + 32.0), value_g, p.text_muted);
        let needs_design = view.effective_design_mwh.is_none();
        let sub = if needs_design {
            "Needs the design capacity"
        } else {
            "Full charge isn't reported"
        };
        let sub_g = t_ellipsis(
            painter,
            sub,
            font_regular(12.0),
            p.text_muted,
            rw,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(rx, right_sub.top() + 60.0), sub_g, p.text_muted);

        if needs_design {
            let btn_rect = Rect::from_min_size(
                Pos2::new(rx, right_sub.top() + 84.0),
                Vec2::new(181.0_f32.min(rw), 32.0),
            );
            let id = Id::new(("deryxen_battery", "add_design_capacity"));
            let (resp, activated) = interactive(ui, btn_rect, id, true);
            if activated {
                open_design = true;
            }
            paint_secondary_button(
                painter,
                p,
                c,
                btn_rect,
                "Add design capacity",
                Icon::Plus,
                resp.hovered(),
                resp.is_pointer_button_down_on(),
                resp.has_focus(),
                true,
            );
        }
    }

    // Design capacity line, saved note, edit button and missing chips.
    let mut missing: Vec<&str> = Vec::new();
    if bat
        .manufacturer
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        missing.push("Manufacturer");
    }
    let reported_design = bat.designed_capacity_mwh.filter(|v| *v > 0);
    if reported_design.is_none() {
        missing.push("Design capacity");
    }
    if bat.cycle_count.is_none() {
        missing.push("Cycle count");
    }
    let sub_bottom = sub_top + sub_h;
    let manual = view.manual_design_mwh;
    if let Some(manual) = manual {
        let block_top = sub_bottom + 25.0;
        let edit_rect = Rect::from_min_size(
            Pos2::new(inner_right - 73.0, block_top - 4.0),
            Vec2::new(73.0, 32.0),
        );
        if paint_ghost_edit_button(
            ui,
            painter,
            p,
            edit_rect,
            Id::new(("deryxen_battery", "edit_design_capacity")),
        ) {
            open_design = true;
        }
        let line_w = (inner_w - 73.0 - 12.0).max(80.0);
        let l1 = format!(
            "Design capacity {} · entered by you",
            format::capacity_mwh(manual)
        );
        let g1 = t_ellipsis(painter, &l1, font_regular(12.0), p.text, line_w, 16.0, 0.0);
        painter.galley(Pos2::new(inner_left, block_top), g1, p.text);
        let l2 = match view.design_saved_at.filter(|ts| *ts > 0) {
            Some(ts) => format!(
                "Saved on this PC on {}. Health uses this number.",
                format::timestamp(ts, "%-d %b")
            ),
            None => "Saved on this PC. Health uses this number.".to_string(),
        };
        let g2 = t_ellipsis(
            painter,
            &l2,
            font_regular(12.0),
            p.text_muted,
            line_w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(inner_left, block_top + 16.0), g2, p.text_muted);
        if !missing.is_empty() {
            paint_chips(
                painter,
                p,
                inner_left,
                block_top + 44.0,
                inner_right,
                Some("Not reported by this battery:"),
                &missing,
            );
        }
    } else if let Some(reported) = reported_design {
        let block_top = sub_bottom + 25.0;
        let l1 = format!(
            "Design capacity {} · reported by the battery",
            format::capacity_mwh(reported)
        );
        let g1 = t_ellipsis(painter, &l1, font_regular(12.0), p.text, inner_w, 16.0, 0.0);
        painter.galley(Pos2::new(inner_left, block_top), g1, p.text);
        let g2 = t_ellipsis(
            painter,
            "Health uses this number.",
            font_regular(12.0),
            p.text_muted,
            inner_w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(inner_left, block_top + 16.0), g2, p.text_muted);
        if !missing.is_empty() {
            paint_chips(
                painter,
                p,
                inner_left,
                block_top + 44.0,
                inner_right,
                Some("Not reported by this battery:"),
                &missing,
            );
        }
    } else {
        let header_g = t_line(
            painter,
            "Not reported by this battery",
            font_medium(12.0),
            p.text,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(inner_left, sub_bottom + 25.0), header_g, p.text);
        let chips_bottom = if missing.is_empty() {
            sub_bottom + 41.0
        } else {
            paint_chips(
                painter,
                p,
                inner_left,
                sub_bottom + 49.0,
                inner_right,
                None,
                &missing,
            )
        };
        let explain = "Health is full charge capacity divided by design capacity. Many batteries don't report design capacity to Windows, so Deryxen can't work it out.";
        let explain_top = chips_bottom + 8.0;
        let info_rect =
            Rect::from_min_size(Pos2::new(inner_left, explain_top + 1.0), Vec2::splat(16.0));
        widgets::paint_icon_painter(painter.clone(), info_rect, Icon::Info, p.text_muted);
        let explain_g = t_wrap(
            painter,
            explain,
            font_regular(12.0),
            p.text_muted,
            (inner_w - 22.0).max(60.0),
            16.0,
            0.0,
        );
        painter.galley(
            Pos2::new(inner_left + 22.0, explain_top),
            explain_g,
            p.text_muted,
        );
    }

    open_design
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SampleState {
    Charging,
    Discharging,
    Idle,
    Unavailable,
}

fn sample_state(sample: &BatterySample) -> SampleState {
    if sample.charging {
        SampleState::Charging
    } else if sample.discharging {
        SampleState::Discharging
    } else if sample.power_source == PowerSource::Unknown {
        SampleState::Unavailable
    } else {
        SampleState::Idle
    }
}

fn state_label(state: SampleState) -> &'static str {
    match state {
        SampleState::Charging => "Charging",
        SampleState::Discharging => "Discharging",
        SampleState::Idle => "Idle",
        SampleState::Unavailable => "Unavailable",
    }
}

fn state_color(state: SampleState, p: &Palette) -> Color32 {
    match state {
        SampleState::Charging => p.accent_text,
        SampleState::Discharging => p.info,
        SampleState::Idle => p.text_muted,
        SampleState::Unavailable => p.text_faint,
    }
}

fn rate_color(sample: &BatterySample, p: &Palette) -> Color32 {
    match sample.rate_mw {
        None => p.text_faint,
        Some(rate) if sample.charging || rate > 0 => p.accent_text,
        Some(_) => p.text,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatteryAction {
    SelectDay(NaiveDate),
    PrevWeek,
    NextWeek,
}

fn week_range_label(start: NaiveDate) -> String {
    let end = start + ChronoDuration::days(6);
    if start.year() == end.year() && start.month() == end.month() {
        format!(
            "{} – {} {} {}",
            start.day(),
            end.day(),
            end.format("%b"),
            end.year()
        )
    } else if start.year() == end.year() {
        format!(
            "{} {} – {} {} {}",
            start.day(),
            start.format("%b"),
            end.day(),
            end.format("%b"),
            end.year()
        )
    } else {
        format!(
            "{} {} {} – {} {} {}",
            start.day(),
            start.format("%b"),
            start.year(),
            end.day(),
            end.format("%b"),
            end.year()
        )
    }
}

fn day_heading(date: NaiveDate) -> String {
    format!("{} {} {}", date.format("%a"), date.day(), date.format("%b"))
}

fn day_date_short(date: NaiveDate) -> String {
    format!("{} {}", date.day(), date.format("%b"))
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

#[allow(clippy::too_many_arguments)]
fn paint_icon_button(
    painter: &Painter,
    p: &Palette,
    c: BatteryColors,
    rect: Rect,
    icon: Icon,
    hovered: bool,
    pressed: bool,
    focused: bool,
    enabled: bool,
) {
    let radius = CornerRadius::same(RADIUS_SM);
    let fill = if !enabled {
        alpha(p.surface_alt, 128)
    } else if pressed {
        p.surface_strong
    } else if hovered {
        p.surface_hover
    } else {
        p.surface_alt
    };
    let border = if enabled {
        p.border_strong
    } else {
        alpha(p.border_strong, 128)
    };
    let icon_color = if enabled {
        c.secondary_icon
    } else {
        alpha(c.secondary_icon, 96)
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(14.0));
    widgets::paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, icon_color);
    if focused && enabled {
        focus_ring(painter, rect, p, RADIUS_SM);
    }
}

fn paint_dashed_rect(painter: &Painter, rect: Rect, color: Color32) {
    let dash = 4.0_f32;
    let gap = 3.0_f32;
    let stroke = Stroke::new(1.0_f32, color);
    let mut x = rect.left();
    while x < rect.right() {
        let x1 = (x + dash).min(rect.right());
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x1, rect.top())],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(x, rect.bottom()), Pos2::new(x1, rect.bottom())],
            stroke,
        );
        x += dash + gap;
    }
    let mut y = rect.top();
    while y < rect.bottom() {
        let y1 = (y + dash).min(rect.bottom());
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.left(), y1)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(rect.right(), y), Pos2::new(rect.right(), y1)],
            stroke,
        );
        y += dash + gap;
    }
}

fn paint_dashed_hline(painter: &Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    let dash = 3.0_f32;
    let gap = 4.0_f32;
    let stroke = Stroke::new(1.0_f32, color);
    let mut x = x0;
    while x < x1 {
        let x2 = (x + dash).min(x1);
        painter.line_segment([Pos2::new(x, y), Pos2::new(x2, y)], stroke);
        x += dash + gap;
    }
}

fn paint_gradient_bar(painter: &Painter, rect: Rect, p: &Palette, selected: bool) {
    let (top, bottom) = if selected {
        (p.accent, Color32::from_rgba_unmultiplied(31, 155, 191, 51))
    } else {
        (alpha(p.accent, 89), alpha(p.accent, 20))
    };
    let strips = 14;
    for j in 0..strips {
        let t0 = j as f32 / strips as f32;
        let t1 = (j + 1) as f32 / strips as f32;
        let y0 = rect.top() + rect.height() * t0;
        let y1 = rect.top() + rect.height() * t1 + 0.5;
        let strip = Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1));
        let radius = if j == 0 {
            CornerRadius {
                nw: 6,
                ne: 6,
                sw: 0,
                se: 0,
            }
        } else if j == strips - 1 {
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 6,
                se: 6,
            }
        } else {
            CornerRadius::same(0)
        };
        painter.rect_filled(strip, radius, lerp_color(top, bottom, (t0 + t1) * 0.5));
    }
    if !selected {
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(2.0_f32, alpha(p.accent, 153)),
            StrokeKind::Inside,
        );
    }
}

fn paint_week_card(
    ui: &Ui,
    painter: &Painter,
    view: &BatteryView,
    rect: Rect,
) -> Option<BatteryAction> {
    let p = view.p;
    let c = view.c;
    let mut action = None;
    paint_card_box(painter, p, rect);
    let inner_left = rect.left() + 20.0;
    let inner_w = (rect.width() - 40.0).max(220.0);
    let inner_right = inner_left + inner_w;
    let header_top = rect.top() + 17.0;

    // Header.
    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Activity, p.text_faint);
    let title_g = t_ellipsis(
        painter,
        "Charging this week",
        font_semibold(15.0),
        p.text,
        inner_w - 28.0,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub_g = t_ellipsis(
        painter,
        "How much you charged each day · click a day to see its details.",
        font_regular(12.0),
        p.text_muted,
        inner_w - 28.0,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left + 28.0, header_top + 20.0),
        sub_g,
        p.text_muted,
    );

    // Week navigation on the right.
    let btn = 32.0_f32;
    let nav_top = rect.top() + 19.0;
    let next_rect = Rect::from_min_size(Pos2::new(inner_right - btn, nav_top), Vec2::splat(btn));
    let range_text = week_range_label(view.week_start);
    let range_g = t_line(painter, &range_text, font_medium(14.0), p.text, 20.0, 0.0);
    let range_w = range_g.size().x;
    let range_right = next_rect.left() - 8.0;
    let range_left = range_right - range_w;
    let prev_rect =
        Rect::from_min_size(Pos2::new(range_left - 8.0 - btn, nav_top), Vec2::splat(btn));
    painter.galley(
        Pos2::new(range_left, nav_top + (btn - range_g.size().y) / 2.0),
        range_g,
        p.text,
    );

    let can_next = view.week_start + ChronoDuration::days(7) <= monday_of(view.today);
    {
        let id = Id::new(("deryxen_battery", "week_prev"));
        let (resp, activated) = interactive(ui, prev_rect, id, true);
        if activated {
            action = Some(BatteryAction::PrevWeek);
        }
        paint_icon_button(
            painter,
            p,
            c,
            prev_rect,
            Icon::ChevronLeft,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
            true,
        );
    }
    {
        let id = Id::new(("deryxen_battery", "week_next"));
        let (resp, activated) = interactive(ui, next_rect, id, can_next);
        if activated && can_next {
            action = Some(BatteryAction::NextWeek);
        }
        paint_icon_button(
            painter,
            p,
            c,
            next_rect,
            Icon::ChevronRight,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
            can_next,
        );
    }

    // Plot geometry.
    let plot_left = inner_left + 44.0;
    let plot_right = inner_right;
    let baseline = rect.top() + 261.0;
    let plot_top = baseline - 192.0;
    let px_per_pct = 0.9_f32;
    let col_w = ((plot_right - plot_left) / 7.0).max(20.0);
    let bar_w = 40.0_f32.min((col_w - 10.0).max(8.0));
    let highlight_w = 114.0_f32.min((col_w - 4.0).max(bar_w + 8.0));

    // Selected day highlight sits behind the grid and bars.
    let selected_idx = (view.selected_day - view.week_start).num_days();
    if (0..7).contains(&selected_idx) {
        let center = plot_left + (selected_idx as f32 + 0.5) * col_w;
        let hl = Rect::from_min_size(
            Pos2::new(center - highlight_w / 2.0, baseline - 192.0),
            Vec2::new(highlight_w, 192.0),
        );
        painter.rect_filled(hl, CornerRadius::same(8), ink(p, 8));
    }

    // Grid and percentage labels.
    for (pct, label) in [(200.0_f32, "200%"), (100.0, "100%"), (0.0, "0%")] {
        let y = baseline - pct * px_per_pct;
        painter.line_segment(
            [
                Pos2::new(plot_left, y + 0.5),
                Pos2::new(plot_right, y + 0.5),
            ],
            Stroke::new(1.0_f32, p.border),
        );
        paint_right(
            painter,
            plot_left - 8.0,
            y - 10.0,
            label,
            font_regular(12.0),
            p.text_muted,
            16.0,
            38.0,
        );
    }

    // Average across recorded days and its dashed line.
    let mut avg_sum = 0.0_f32;
    let mut avg_count = 0u32;
    for (i, summary) in view.week_summaries.iter().enumerate() {
        let date = view.week_start + ChronoDuration::days(i as i64);
        if date <= view.today && summary.has_data {
            if let Some(v) = summary.charged_percent {
                avg_sum += v as f32;
                avg_count += 1;
            }
        }
    }
    if avg_count > 0 {
        let avg = avg_sum / avg_count as f32;
        let y = baseline - avg.min(200.0) * px_per_pct;
        paint_dashed_hline(painter, plot_left, plot_right, y, alpha(p.text_faint, 170));
        let text = format!("Avg {:.0}% a day", avg);
        let tg = t_line(
            painter,
            &text,
            font_regular(12.0),
            c.pill_text_alt,
            16.0,
            0.0,
        );
        let pill_w = tg.size().x + 8.0;
        let pill_rect = Rect::from_min_size(
            Pos2::new(inner_right - pill_w, y - 19.0),
            Vec2::new(pill_w, 16.0),
        );
        painter.rect_filled(pill_rect, CornerRadius::same(4), p.surface);
        painter.galley(
            Pos2::new(pill_rect.left() + 4.0, y - 19.0),
            tg,
            c.pill_text_alt,
        );
    }

    // Bars and day columns.
    for i in 0..7 {
        let date = view.week_start + ChronoDuration::days(i as i64);
        let center = plot_left + (i as f32 + 0.5) * col_w;
        let future = date > view.today;
        let selected = date == view.selected_day;
        let summary = &view.week_summaries[i];

        let hit_rect = Rect::from_min_max(
            Pos2::new(plot_left + i as f32 * col_w, plot_top - 4.0),
            Pos2::new(plot_left + (i + 1) as f32 * col_w, baseline + 54.0),
        );
        let id = Id::new(("deryxen_battery", "week_day", i));
        let (_resp, activated) = interactive(ui, hit_rect, id, !future);
        if activated && !future && !selected && action.is_none() {
            action = Some(BatteryAction::SelectDay(date));
        }

        let value = if summary.has_data {
            summary.charged_percent.unwrap_or(0)
        } else {
            0
        };
        if future {
            let r = Rect::from_min_size(
                Pos2::new(center - bar_w / 2.0, baseline - 24.0),
                Vec2::new(bar_w, 24.0),
            );
            paint_dashed_rect(painter, r, p.border_strong);
        } else if summary.has_data && value > 0 {
            let h = ((value as f32).min(200.0) * px_per_pct).max(4.0);
            let r = Rect::from_min_size(
                Pos2::new(center - bar_w / 2.0, baseline - h),
                Vec2::new(bar_w, h),
            );
            paint_gradient_bar(painter, r, p, selected);
        } else {
            let r = Rect::from_min_size(
                Pos2::new(center - bar_w / 2.0, baseline - 2.0),
                Vec2::new(bar_w, 2.0),
            );
            painter.rect_filled(r, CornerRadius::same(1), p.border_strong);
        }

        // Day labels below the baseline.
        let weekday = date.format("%a").to_string();
        let today = date == view.today;
        let first_text = if today {
            format!("{weekday} · Today")
        } else {
            weekday
        };
        let second_text = if future {
            format!("{d} · no data yet", d = day_date_short(date))
        } else {
            day_date_short(date)
        };
        let first_color = if selected {
            p.accent
        } else if future {
            p.text_muted
        } else {
            c.pill_text_alt
        };
        let second_color = if selected {
            p.accent_text
        } else {
            p.text_muted
        };
        let first_g = t_ellipsis(
            painter,
            &first_text,
            font_medium(12.0),
            first_color,
            (col_w - 4.0).max(20.0),
            16.0,
            0.0,
        );
        paint_centered(painter, center, baseline + 20.0, first_g, first_color);
        let second_g = t_ellipsis(
            painter,
            &second_text,
            font_regular(12.0),
            second_color,
            (col_w - 4.0).max(20.0),
            16.0,
            0.0,
        );
        paint_centered(painter, center, baseline + 36.0, second_g, second_color);
    }

    // Callout for the selected day.
    if (0..7).contains(&selected_idx) {
        let center = plot_left + (selected_idx as f32 + 0.5) * col_w;
        let cw = 118.0_f32;
        let ch = 69.0_f32;
        let cx = (center - cw / 2.0).clamp(
            inner_left + 2.0,
            (inner_right - cw - 2.0).max(inner_left + 2.0),
        );
        let ctop = baseline - 147.0;
        let crect = Rect::from_min_size(Pos2::new(cx, ctop), Vec2::new(cw, ch));
        painter.rect_filled(crect, CornerRadius::same(RADIUS_MD), p.surface_alt);
        painter.rect_stroke(
            crect,
            CornerRadius::same(RADIUS_MD),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );
        let head = day_heading(view.selected_day);
        let head_g = t_ellipsis(
            painter,
            &head,
            font_regular(12.0),
            p.text_muted,
            cw - 24.0,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(cx + 12.0, ctop + 7.0), head_g, p.text_muted);

        let sel = &view.selected_summary;
        let (main_text, main_color) = if sel.has_data {
            match sel.charged_percent {
                Some(v) => (format!("+{v}%"), p.text),
                None => ("No charge data".to_string(), p.text_muted),
            }
        } else {
            ("No data yet".to_string(), p.text_faint)
        };
        let main_g = t_ellipsis(
            painter,
            &main_text,
            font_mono_medium(13.0),
            main_color,
            cw - 24.0,
            20.0,
            0.0,
        );
        painter.galley(Pos2::new(cx + 12.0, ctop + 25.0), main_g, main_color);

        let detail = if sel.has_data {
            let charges = sel.charge_sessions;
            if charges > 0 || sel.charging_secs > 0 {
                format!(
                    "{} · {}",
                    plural(charges, "charge", "charges"),
                    dur_hm(sel.charging_secs)
                )
            } else {
                "No charging".to_string()
            }
        } else {
            "Nothing recorded yet".to_string()
        };
        let detail_g = t_ellipsis(
            painter,
            &detail,
            font_regular(12.0),
            p.text_muted,
            cw - 24.0,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(cx + 12.0, ctop + 47.0), detail_g, p.text_muted);
    }

    action
}

/// Height of the selected-day detail card for the current event list.
fn selected_day_card_height(view: &BatteryView) -> f32 {
    let table_h = if view.selected_events.is_empty() {
        120.0
    } else {
        35.0 + view.selected_events.len() as f32 * 39.0
    };
    186.0 + table_h + 17.0
}

fn event_level_text(event: &DayEvent) -> String {
    match (event.start_percent, event.end_percent) {
        (Some(a), Some(b)) if a != b => format!("{a}% → {b}%"),
        (Some(a), _) => format!("{a}%"),
        (None, Some(b)) => format!("{b}%"),
        (None, None) => "Unavailable".to_string(),
    }
}

fn event_title(event: &DayEvent) -> String {
    match event.kind {
        DayEventKind::Charging => "Plugged in".to_string(),
        DayEventKind::PluggedIn => {
            if event.start_percent.is_some_and(|v| v >= 100) {
                "Plugged in, already full".to_string()
            } else {
                "Plugged in".to_string()
            }
        }
        DayEventKind::Unplugged => "Unplugged".to_string(),
        DayEventKind::OnBattery => "On battery".to_string(),
        DayEventKind::Gap => {
            format!(
                "Deryxen closed · not recorded for {}",
                dur_hm(event.duration_secs.max(0) as u64)
            )
        }
    }
}

fn selection_pill_text(view: &BatteryView) -> String {
    if !view.selected_summary.has_data {
        return "Nothing recorded".to_string();
    }
    let recorded = dur_hm(view.selected_summary.recorded_secs);
    if view.selected_day == view.today {
        format!("Recorded {recorded} so far today")
    } else {
        format!("Recorded {recorded} of 24h")
    }
}

fn paint_selected_day_card(painter: &Painter, view: &BatteryView, rect: Rect) {
    let p = view.p;
    let c = view.c;
    let summary = &view.selected_summary;
    let events = &view.selected_events;
    let table_top = rect.top() + 186.0;
    paint_card_box(painter, p, rect);
    let inner_left = rect.left() + 20.0;
    let inner_w = (rect.width() - 40.0).max(200.0);
    let inner_right = inner_left + inner_w;
    let header_top = rect.top() + 16.0;

    // Header.
    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 11.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Activity, p.text_faint);
    let title = day_heading(view.selected_day);
    let title_g = t_ellipsis(
        painter,
        &title,
        font_semibold(15.0),
        p.text,
        inner_w - 200.0,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub_text = if summary.has_data {
        format!(
            "Details for the selected day · {}, {}",
            plural(summary.charge_sessions, "charge", "charges"),
            plural(summary.discharge_sessions, "session", "sessions") + " on battery"
        )
    } else {
        "Details for the selected day · nothing recorded".to_string()
    };
    let sub_g = t_ellipsis(
        painter,
        &sub_text,
        font_regular(12.0),
        p.text_muted,
        inner_w - 28.0,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left + 28.0, header_top + 20.0),
        sub_g,
        p.text_muted,
    );

    // Recorded-time pill on the right.
    let pill_text = selection_pill_text(view);
    let pg = t_line(
        painter,
        &pill_text,
        font_medium(12.0),
        c.pill_text_alt,
        16.0,
        0.0,
    );
    let pill_w = 28.0 + pg.size().x + 11.0;
    let pill_rect = Rect::from_min_size(
        Pos2::new(inner_right - pill_w, header_top + 7.0),
        Vec2::new(pill_w, 24.0),
    );
    painter.rect_filled(pill_rect, CornerRadius::same(12), p.surface);
    painter.rect_stroke(
        pill_rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, p.border_strong),
        StrokeKind::Inside,
    );
    let clock_rect = Rect::from_center_size(
        Pos2::new(pill_rect.left() + 16.0, pill_rect.center().y),
        Vec2::splat(12.0),
    );
    widgets::paint_icon_painter(painter.clone(), clock_rect, Icon::Clock, p.text_faint);
    painter.galley(
        Pos2::new(
            pill_rect.left() + 28.0,
            pill_rect.center().y - pg.size().y / 2.0,
        ),
        pg,
        c.pill_text_alt,
    );

    // Five stat subcards.
    let sub_top = rect.top() + 69.0;
    let sub_h = 105.0_f32;
    let gap = 12.0_f32;
    let sub_w = ((inner_w - gap * 4.0) / 5.0).max(60.0);
    let sub_x = |i: usize| inner_left + i as f32 * (sub_w + gap);
    let paint_subcard = |i: usize| {
        let r = Rect::from_min_size(Pos2::new(sub_x(i), sub_top), Vec2::new(sub_w, sub_h));
        painter.rect_filled(r, CornerRadius::same(RADIUS_SM), p.bg);
        painter.rect_stroke(
            r,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );
        r
    };

    // Charged.
    {
        let r = paint_subcard(0);
        let x = r.left() + 16.0;
        let w = (r.width() - 32.0).max(20.0);
        let label = t_ellipsis(
            painter,
            "Charged",
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 12.0), label, p.text_muted);
        let (value, col) = if summary.has_data {
            match summary.charged_percent {
                Some(v) => (format!("+{v}%"), p.accent),
                None => ("Unavailable".to_string(), p.text_muted),
            }
        } else {
            ("Unavailable".to_string(), p.text_faint)
        };
        let vg = t_ellipsis(painter, &value, font_semibold(18.0), col, w, 24.0, -0.18);
        painter.galley(Pos2::new(x, r.top() + 31.0), vg, col);
        let sub = if summary.has_data {
            let mut parts: Vec<String> = Vec::new();
            if let (Some(a), Some(b)) = (view.day_start_pct, view.day_end_pct) {
                parts.push(format!("{a}% → {b}%"));
            }
            if summary.energy_charged_mwh > 0.0 {
                parts.push(format!("{:.1} Wh", summary.energy_charged_mwh / 1000.0));
            }
            if parts.is_empty() {
                "No charge recorded".to_string()
            } else {
                parts.join(" · ")
            }
        } else {
            "Nothing recorded on this day".to_string()
        };
        let sg = t_wrap(
            painter,
            &sub,
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 59.0), sg, p.text_muted);
    }

    // Charging time.
    {
        let r = paint_subcard(1);
        let x = r.left() + 16.0;
        let w = (r.width() - 32.0).max(20.0);
        let label = t_ellipsis(
            painter,
            "Charging time",
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 12.0), label, p.text_muted);
        let (value, col) = if summary.has_data && summary.charging_secs > 0 {
            (dur_hm(summary.charging_secs), p.text)
        } else {
            ("None".to_string(), p.text_faint)
        };
        let vg = t_ellipsis(painter, &value, font_semibold(18.0), col, w, 24.0, -0.18);
        painter.galley(Pos2::new(x, r.top() + 31.0), vg, col);
        let mut parts: Vec<String> = Vec::new();
        if let Some(rate) = summary.avg_charge_rate_mw {
            if summary.charging_secs > 0 {
                parts.push(format!("Avg +{:.1} W", rate / 1000.0));
            }
        }
        if summary.charging_secs > 0 {
            if let Some(charged) = summary.charged_percent {
                let per_hour = charged as f64 * 3600.0 / summary.charging_secs as f64;
                parts.push(format!("{}% an hour", per_hour.round() as u32));
            }
        }
        let sub = if parts.is_empty() {
            if summary.has_data {
                "No charging recorded".to_string()
            } else {
                "Nothing recorded on this day".to_string()
            }
        } else {
            parts.join(" · ")
        };
        let sg = t_wrap(
            painter,
            &sub,
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 59.0), sg, p.text_muted);
    }

    // Used on battery.
    {
        let r = paint_subcard(2);
        let x = r.left() + 16.0;
        let w = (r.width() - 32.0).max(20.0);
        let label = t_ellipsis(
            painter,
            "Used on battery",
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 12.0), label, p.text_muted);
        let (value, col) = if summary.has_data && summary.on_battery_secs > 0 {
            match summary.used_percent {
                Some(v) if v > 0 => (format!("−{v}%"), c.warning.icon),
                _ => ("0%".to_string(), p.text),
            }
        } else {
            ("None".to_string(), p.text_faint)
        };
        let vg = t_ellipsis(painter, &value, font_semibold(18.0), col, w, 24.0, -0.18);
        painter.galley(Pos2::new(x, r.top() + 31.0), vg, col);
        let sub = if summary.has_data && summary.on_battery_secs > 0 {
            let mut text = format!("{} unplugged", dur_hm(summary.on_battery_secs));
            if let Some(used) = summary.used_percent {
                let per_hour = used as f64 * 3600.0 / summary.on_battery_secs as f64;
                text.push_str(&format!(" · {}% an hour", per_hour.round() as u32));
            }
            text
        } else if summary.has_data {
            "No time on battery".to_string()
        } else {
            "Nothing recorded on this day".to_string()
        };
        let sg = t_wrap(
            painter,
            &sub,
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 59.0), sg, p.text_muted);
    }

    // Voltage.
    {
        let r = paint_subcard(3);
        let x = r.left() + 16.0;
        let w = (r.width() - 32.0).max(20.0);
        let label = t_ellipsis(
            painter,
            "Voltage",
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 12.0), label, p.text_muted);
        let (value, col) = match summary.avg_voltage_mv {
            Some(mv) => (format!("{:.1} V avg", mv as f32 / 1000.0), p.text),
            None => ("Unavailable".to_string(), p.text_faint),
        };
        let vg = t_ellipsis(painter, &value, font_semibold(18.0), col, w, 24.0, -0.18);
        painter.galley(Pos2::new(x, r.top() + 31.0), vg, col);
        let sub = match (summary.min_voltage_mv, summary.max_voltage_mv) {
            (Some(lo), Some(hi)) if summary.avg_voltage_mv.is_some() => {
                format!(
                    "Range {:.1} – {:.1} V",
                    lo as f32 / 1000.0,
                    hi as f32 / 1000.0
                )
            }
            _ => {
                if summary.has_data {
                    "Not reported by Windows".to_string()
                } else {
                    "Nothing recorded on this day".to_string()
                }
            }
        };
        let sg = t_wrap(
            painter,
            &sub,
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 59.0), sg, p.text_muted);
    }

    // Battery health.
    {
        let r = paint_subcard(4);
        let x = r.left() + 16.0;
        let w = (r.width() - 32.0).max(20.0);
        let label = t_ellipsis(
            painter,
            "Battery health",
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 12.0), label, p.text_muted);
        let (value, col, sub) = match view.health_percent {
            Some(pct) => {
                let status = HealthStatus::from_percent(pct);
                let design = view.effective_design_mwh.unwrap_or(0) as f64 / 1000.0;
                let full = view.full_capacity_mwh.unwrap_or(0) as f64 / 1000.0;
                (
                    format!("{pct:.0}%"),
                    status.tone(c).text,
                    format!("{full:.1} of {design:.1} Wh · {}", status.label()),
                )
            }
            None => {
                let sub = match (view.full_capacity_mwh, view.effective_design_mwh) {
                    (Some(f), None) => {
                        format!(
                            "Full charge {} · no design capacity",
                            format::capacity_mwh(f)
                        )
                    }
                    (None, Some(d)) => {
                        format!(
                            "Full charge not reported · design {}",
                            format::capacity_mwh(d)
                        )
                    }
                    _ => "No capacity data reported".to_string(),
                };
                ("Unavailable".to_string(), p.text_muted, sub)
            }
        };
        let vg = t_ellipsis(painter, &value, font_semibold(18.0), col, w, 24.0, -0.18);
        painter.galley(Pos2::new(x, r.top() + 31.0), vg, col);
        let sg = t_wrap(
            painter,
            &sub,
            font_regular(12.0),
            p.text_muted,
            w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, r.top() + 59.0), sg, p.text_muted);
    }

    // Event table.
    if events.is_empty() {
        let empty_rect =
            Rect::from_min_size(Pos2::new(inner_left, table_top), Vec2::new(inner_w, 120.0));
        painter.rect_stroke(
            empty_rect,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );
        let msg = if view.selected_day > view.today {
            "No data yet for this day"
        } else {
            "No battery activity recorded on this day"
        };
        let g = t_line(painter, msg, font_regular(13.0), p.text_muted, 20.0, 0.0);
        paint_centered(
            painter,
            empty_rect.center().x,
            empty_rect.center().y - g.size().y / 2.0,
            g,
            p.text_muted,
        );
        return;
    }

    let table_h = 35.0 + events.len() as f32 * 39.0;
    let table_rect = Rect::from_min_size(
        Pos2::new(inner_left, table_top),
        Vec2::new(inner_w, table_h),
    );
    painter.rect_stroke(
        table_rect,
        CornerRadius::same(RADIUS_SM),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let header_h = 34.0_f32;
    let header_rect = Rect::from_min_size(
        Pos2::new(inner_left + 1.0, table_top + 1.0),
        Vec2::new((inner_w - 2.0).max(0.0), header_h - 1.0),
    );
    painter.rect_filled(
        header_rect,
        CornerRadius {
            nw: RADIUS_SM - 1,
            ne: RADIUS_SM - 1,
            sw: 0,
            se: 0,
        },
        p.bg,
    );
    let col_what = inner_left + inner_w * 0.104;
    let level_right = inner_left + inner_w * 0.704;
    let volt_right = inner_left + inner_w * 0.808;
    let lasted_right = inner_left + inner_w * 0.982;
    let header_y = table_top + 9.0;
    let head = |text: &str, x: f32, align_right: bool, right_x: f32| {
        let g = t_line(painter, text, font_regular(12.0), p.text_muted, 16.0, 0.0);
        if align_right {
            painter.galley(Pos2::new(right_x - g.size().x, header_y), g, p.text_muted);
        } else {
            painter.galley(Pos2::new(x, header_y), g, p.text_muted);
        }
    };
    head("Time", inner_left + 16.0, false, 0.0);
    head("What happened", col_what, false, 0.0);
    head("Level", 0.0, true, level_right);
    head("Voltage", 0.0, true, volt_right);
    head("Lasted", 0.0, true, lasted_right);

    let day_end = local_day_start_ts(view.selected_day + ChronoDuration::days(1));
    let next_day = (view.selected_day + ChronoDuration::days(1))
        .format("%a")
        .to_string();
    let rows_top = table_top + 1.0 + header_h;
    for (i, event) in events.iter().enumerate() {
        let row_rect = Rect::from_min_size(
            Pos2::new(inner_left + 1.0, rows_top + i as f32 * 39.0),
            Vec2::new((inner_w - 2.0).max(0.0), 39.0),
        );
        let mid_y = row_rect.center().y;
        let is_gap = event.kind == DayEventKind::Gap;
        if is_gap {
            painter.rect_filled(row_rect, CornerRadius::same(0), p.bg);
        } else if i + 1 < events.len() {
            painter.line_segment(
                [
                    Pos2::new(row_rect.left(), row_rect.bottom() - 0.5),
                    Pos2::new(row_rect.right(), row_rect.bottom() - 0.5),
                ],
                Stroke::new(1.0_f32, p.border),
            );
        }

        // Time.
        let time_text = format::timestamp(event.timestamp, "%H:%M");
        let time_col = if is_gap { p.text_muted } else { p.text };
        let tg = t_line(painter, &time_text, font_mono(13.0), time_col, 20.0, 0.0);
        painter.galley(
            Pos2::new(inner_left + 16.0, mid_y - tg.size().y / 2.0),
            tg,
            time_col,
        );

        // What happened.
        let title_text = event_title(event);
        if is_gap {
            let g = t_ellipsis(
                painter,
                &title_text,
                font_regular(12.0),
                p.text_muted,
                (level_right - col_what - 12.0).max(40.0),
                16.0,
                0.0,
            );
            painter.galley(
                Pos2::new(col_what, mid_y - g.size().y / 2.0),
                g,
                p.text_muted,
            );
        } else {
            let (icon, icon_col) = match event.kind {
                DayEventKind::Charging | DayEventKind::PluggedIn => (Icon::Plug, p.accent),
                DayEventKind::Unplugged | DayEventKind::OnBattery => {
                    (Icon::Battery, c.warning.icon)
                }
                DayEventKind::Gap => (Icon::Info, p.text_muted),
            };
            let icon_rect =
                Rect::from_center_size(Pos2::new(col_what + 7.0, mid_y), Vec2::splat(14.0));
            widgets::paint_icon_painter(painter.clone(), icon_rect, icon, icon_col);
            let g = t_ellipsis(
                painter,
                &title_text,
                font_regular(14.0),
                p.text,
                (level_right - col_what - 26.0).max(40.0),
                20.0,
                0.0,
            );
            painter.galley(
                Pos2::new(col_what + 22.0, mid_y - g.size().y / 2.0),
                g,
                p.text,
            );
        }

        // Level.
        let level_text = event_level_text(event);
        let level_col = if event.start_percent.is_none() && event.end_percent.is_none() {
            p.text_faint
        } else if event.kind == DayEventKind::Charging {
            p.accent_text
        } else {
            p.text
        };
        let lg = t_line(painter, &level_text, font_mono(13.0), level_col, 20.0, 0.0);
        painter.galley(
            Pos2::new(level_right - lg.size().x, mid_y - lg.size().y / 2.0),
            lg,
            level_col,
        );

        // Voltage.
        let (volt_text, volt_col) = match event.voltage_mv {
            Some(mv) => (format!("{:.1} V", mv as f32 / 1000.0), p.text_muted),
            None => ("Unavailable".to_string(), p.text_faint),
        };
        let vg = t_line(painter, &volt_text, font_mono(13.0), volt_col, 20.0, 0.0);
        painter.galley(
            Pos2::new(volt_right - vg.size().x, mid_y - vg.size().y / 2.0),
            vg,
            volt_col,
        );

        // Lasted.
        if !is_gap {
            let mut lasted = dur_hm(event.duration_secs.max(0) as u64);
            match event.kind {
                DayEventKind::Unplugged | DayEventKind::OnBattery => {
                    lasted.push_str(" on battery");
                }
                _ => {}
            }
            if event.timestamp.saturating_add(event.duration_secs) > day_end {
                lasted.push_str(&format!(", into {next_day}"));
            }
            let sg = t_line(
                painter,
                &lasted,
                font_regular(12.0),
                p.text_muted,
                16.0,
                0.0,
            );
            painter.galley(
                Pos2::new(lasted_right - sg.size().x, mid_y - sg.size().y / 2.0),
                sg,
                p.text_muted,
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DesignModalResult {
    None,
    Close,
    Save(u32),
}

fn parse_design_wh(input: &str) -> Option<f64> {
    let cleaned = input.trim().replace(',', ".");
    if cleaned.is_empty() {
        return None;
    }
    let value: f64 = cleaned.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    if (1.0..=1000.0).contains(&value) {
        Some(value)
    } else {
        None
    }
}

fn wh_input(mwh: u32) -> String {
    let s = format!("{:.3}", mwh as f64 / 1000.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

fn sanitize_design_input(input: &mut String) {
    let mut out = String::new();
    let mut dot = false;
    let mut decimals = 0;
    let mut int_digits = 0;
    for ch in input.chars() {
        if ch.is_ascii_digit() {
            if dot {
                if decimals >= 3 {
                    continue;
                }
                decimals += 1;
            } else {
                if int_digits >= 4 {
                    continue;
                }
                int_digits += 1;
            }
            if out.len() < 9 {
                out.push(ch);
            }
        } else if (ch == '.' || ch == ',') && !dot {
            if out.is_empty() {
                out.push('0');
            }
            out.push('.');
            dot = true;
        }
    }
    *input = out;
}

#[allow(clippy::too_many_arguments)]
fn paint_design_modal(
    ctx: &egui::Context,
    p: &Palette,
    c: BatteryColors,
    input: &mut String,
    full_capacity_mwh: Option<u32>,
    editing: bool,
    request_focus: &mut bool,
) -> DesignModalResult {
    let win = ctx.screen_rect();
    let modal_w = 460.0_f32.min((win.width() - 32.0).max(320.0));
    let modal_h = 391.0_f32;
    let modal_rect = Rect::from_center_size(win.center(), Vec2::new(modal_w, modal_h));
    let mut result = DesignModalResult::None;
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        result = DesignModalResult::Close;
    }

    let area = egui::Area::new(Id::new("deryxen-battery-design-overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(win.min)
        .movable(false)
        .interactable(true)
        .constrain(false);
    area.show(ctx, |ui| {
        let painter = ui.painter().clone();
        let backdrop = ui.interact(
            win,
            Id::new("deryxen_battery_design_backdrop"),
            Sense::click(),
        );
        let _modal_resp = ui.interact(
            modal_rect,
            Id::new("deryxen_battery_design_modal"),
            Sense::click(),
        );
        if backdrop.clicked() {
            result = DesignModalResult::Close;
        }

        // Dim backdrop and modal shell.
        painter.rect_filled(
            win,
            CornerRadius::same(0),
            Color32::from_rgba_unmultiplied(5, 7, 9, 153),
        );
        painter.rect_filled(modal_rect, CornerRadius::same(RADIUS_MD), p.surface);
        painter.rect_stroke(
            modal_rect,
            CornerRadius::same(RADIUS_MD),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );

        let top = modal_rect.top();
        let left = modal_rect.left();
        let inner_left = left + 25.0;
        let inner_w = (modal_w - 50.0).max(200.0);
        let inner_right = inner_left + inner_w;

        // Header tile.
        let tile = Rect::from_min_size(Pos2::new(inner_left, top + 25.0), Vec2::splat(40.0));
        painter.rect_filled(tile, CornerRadius::same(20), p.accent_soft);
        widgets::paint_icon_painter(
            painter.clone(),
            Rect::from_center_size(tile.center(), Vec2::splat(20.0)),
            Icon::Battery,
            p.accent,
        );

        // Close button.
        let close_rect = Rect::from_min_size(
            Pos2::new(modal_rect.right() - 25.0 - 32.0, top + 17.0),
            Vec2::splat(32.0),
        );
        let close_id = Id::new(("deryxen_battery", "design_close"));
        let (close_resp, close_activated) = interactive(ui, close_rect, close_id, true);
        if close_resp.hovered() {
            painter.rect_filled(close_rect, CornerRadius::same(RADIUS_SM), ink(p, 10));
        }
        if close_resp.has_focus() {
            focus_ring(&painter, close_rect, p, RADIUS_SM);
        }
        widgets::paint_icon_painter(
            painter.clone(),
            Rect::from_center_size(close_rect.center(), Vec2::splat(18.0)),
            Icon::Close,
            if close_resp.hovered() {
                p.text
            } else {
                p.text_faint
            },
        );
        if close_activated {
            result = DesignModalResult::Close;
        }

        // Title and description.
        let text_left = left + 77.0;
        let text_w = (modal_w - 77.0 - 25.0).max(120.0);
        let title = if editing {
            "Edit design capacity"
        } else {
            "Add design capacity"
        };
        let title_g = t_ellipsis(
            &painter,
            title,
            font_semibold(18.0),
            p.text,
            text_w,
            24.0,
            -0.25,
        );
        painter.galley(Pos2::new(text_left, top + 25.0), title_g, p.text);
        let desc = "How much your battery held when it was new. It's printed on the battery label and listed in your laptop's specs.";
        let desc_g = t_wrap(
            &painter,
            desc,
            font_regular(14.0),
            p.text_muted,
            text_w.min(315.0),
            20.0,
            0.0,
        );
        painter.galley(Pos2::new(text_left, top + 53.0), desc_g, p.text_muted);

        // Input label and field.
        let label_g = t_line(
            &painter,
            "Design capacity",
            font_medium(12.0),
            p.text_muted,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(inner_left, top + 133.0), label_g, p.text_muted);
        let input_rect = Rect::from_min_size(
            Pos2::new(inner_left, top + 153.0),
            Vec2::new(inner_w, 40.0),
        );
        painter.rect_filled(input_rect, CornerRadius::same(RADIUS_SM), p.bg);
        let edit_id = Id::new(("deryxen_battery", "design_input"));
        let edit_resp = {
            let child_rect = Rect::from_min_max(
                Pos2::new(input_rect.left() + 13.0, input_rect.top()),
                Pos2::new(input_rect.right() - 48.0, input_rect.bottom()),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(("deryxen_battery", "design_input_ui"))
                    .max_rect(child_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            child.spacing_mut().item_spacing = Vec2::ZERO;
            let te = egui::TextEdit::singleline(input)
                .id(edit_id)
                .frame(false)
                .margin(Margin::ZERO)
                .font(font_regular(14.0))
                .text_color(p.text)
                .desired_width(f32::INFINITY);
            child.add(te)
        };
        sanitize_design_input(input);
        if *request_focus {
            edit_resp.request_focus();
            *request_focus = false;
        }
        let focused = edit_resp.has_focus();
        painter.rect_stroke(
            input_rect,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(
                1.0_f32,
                if focused { p.accent } else { p.border_strong },
            ),
            StrokeKind::Inside,
        );
        let suffix_g = t_line(&painter, "Wh", font_regular(14.0), p.text_muted, 20.0, 0.0);
        painter.galley(
            Pos2::new(
                input_rect.right() - 12.0 - suffix_g.size().x,
                input_rect.center().y - suffix_g.size().y / 2.0,
            ),
            suffix_g,
            p.text_muted,
        );

        // Helper copy.
        let helper = "Look for \"Wh\" on the label, for example 42Wh. If it only shows mAh, multiply by the voltage and divide by 1000.";
        let helper_g = t_wrap(
            &painter,
            helper,
            font_regular(12.0),
            p.text_muted,
            inner_w,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(inner_left, top + 197.0), helper_g, p.text_muted);

        // Health preview.
        let parsed = parse_design_wh(input);
        let (tone, preview_title, preview_sub) = if let Some(wh) = parsed {
            if let Some(full) = full_capacity_mwh {
                let pct = full as f32 / (wh * 1000.0) as f32 * 100.0;
                let status = HealthStatus::from_percent(pct);
                (
                    status.tone(c),
                    format!("Health would be {pct:.0}%"),
                    format!(
                        "{} today of {:.1} Wh when new",
                        format::capacity_mwh(full),
                        wh
                    ),
                )
            } else {
                (
                    c.neutral,
                    "Health can't be calculated yet".to_string(),
                    "Full charge capacity isn't reported by this battery.".to_string(),
                )
            }
        } else if input.trim().is_empty() {
            (
                c.neutral,
                "Health preview".to_string(),
                "Type the design capacity to see the health.".to_string(),
            )
        } else {
            (
                c.neutral,
                "Enter a value between 1 and 1000 Wh".to_string(),
                "For example 42 or 56.5.".to_string(),
            )
        };
        let prev_rect = Rect::from_min_size(
            Pos2::new(inner_left, top + 249.0),
            Vec2::new(inner_w, 61.0),
        );
        painter.rect_filled(prev_rect, CornerRadius::same(RADIUS_SM), tone.bg);
        painter.rect_stroke(
            prev_rect,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.0_f32, tone.bd),
            StrokeKind::Inside,
        );
        let shield_rect = Rect::from_min_size(
            Pos2::new(prev_rect.left() + 17.0, prev_rect.center().y - 9.0),
            Vec2::splat(18.0),
        );
        widgets::paint_icon_painter(painter.clone(), shield_rect, Icon::Shield, tone.icon);
        let preview_x = prev_rect.left() + 47.0;
        let preview_w = (prev_rect.right() - preview_x - 12.0).max(60.0);
        let pt_g = t_ellipsis(
            &painter,
            &preview_title,
            font_medium(14.0),
            p.text,
            preview_w,
            20.0,
            0.0,
        );
        painter.galley(Pos2::new(preview_x, prev_rect.top() + 13.0), pt_g, p.text);
        let ps_g = t_ellipsis(
            &painter,
            &preview_sub,
            font_regular(12.0),
            p.text_muted,
            preview_w,
            16.0,
            0.0,
        );
        painter.galley(
            Pos2::new(preview_x, prev_rect.top() + 33.0),
            ps_g,
            p.text_muted,
        );

        // Footer note and buttons.
        let btn_top = modal_rect.bottom() - 61.0;
        let note_g = t_line(
            &painter,
            "Saved on this PC only",
            font_regular(12.0),
            p.text_muted,
            16.0,
            0.0,
        );
        painter.galley(
            Pos2::new(inner_left, modal_rect.bottom() - 51.0),
            note_g,
            p.text_muted,
        );
        let save_rect = Rect::from_min_size(
            Pos2::new(inner_right - 88.0, btn_top),
            Vec2::new(88.0, 36.0),
        );
        let cancel_rect = Rect::from_min_size(
            Pos2::new(save_rect.left() - 8.0 - 79.0, btn_top),
            Vec2::new(79.0, 36.0),
        );
        {
            let (resp, activated) =
                interactive(ui, cancel_rect, Id::new(("deryxen_battery", "design_cancel")), true);
            if resp.is_pointer_button_down_on() {
                painter.rect_filled(cancel_rect, CornerRadius::same(RADIUS_SM), p.surface_strong);
            } else if resp.hovered() {
                painter.rect_filled(cancel_rect, CornerRadius::same(RADIUS_SM), ink(p, 10));
            }
            if resp.has_focus() {
                focus_ring(&painter, cancel_rect, p, RADIUS_SM);
            }
            let g = t_line(&painter, "Cancel", font_medium(14.0), p.text, 20.0, 0.0);
            paint_centered(
                &painter,
                cancel_rect.center().x,
                cancel_rect.center().y - g.size().y / 2.0,
                g,
                p.text,
            );
            if activated {
                result = DesignModalResult::Close;
            }
        }
        {
            let save_enabled = parsed.is_some();
            let (resp, activated) = interactive(
                ui,
                save_rect,
                Id::new(("deryxen_battery", "design_save")),
                save_enabled,
            );
            let fill = if !save_enabled {
                alpha(p.accent, 90)
            } else if resp.is_pointer_button_down_on() || resp.hovered() {
                p.accent_hover
            } else {
                p.accent
            };
            painter.rect_filled(save_rect, CornerRadius::same(RADIUS_SM), fill);
            if resp.has_focus() && save_enabled {
                focus_ring(&painter, save_rect, p, RADIUS_SM);
            }
            let text_col = if save_enabled {
                p.on_accent
            } else {
                alpha(p.on_accent, 140)
            };
            let g = t_line(&painter, "Save", font_medium(14.0), text_col, 20.0, 0.0);
            let content_w = 14.0 + 8.0 + g.size().x;
            let start_x = save_rect.center().x - content_w / 2.0;
            let icon_rect = Rect::from_min_size(
                Pos2::new(start_x, save_rect.center().y - 7.0),
                Vec2::splat(14.0),
            );
            widgets::paint_icon_painter(
                painter.with_clip_rect(save_rect),
                icon_rect,
                Icon::Check,
                text_col,
            );
            painter.galley(
                Pos2::new(start_x + 22.0, save_rect.center().y - g.size().y / 2.0),
                g,
                text_col,
            );
            let enter = focused
                && result == DesignModalResult::None
                && ui.input(|i| i.key_pressed(Key::Enter));
            if (activated || enter) && save_enabled {
                if let Some(wh) = parsed {
                    result = DesignModalResult::Save((wh * 1000.0).round() as u32);
                }
            }
        }
    });
    result
}

// ---------------------------------------------------------------------------
// Recent battery samples card
// ---------------------------------------------------------------------------

fn paint_sample_row(
    painter: &Painter,
    p: &Palette,
    row: Rect,
    col_bounds: &[f32; 6],
    inner_left: f32,
    sample: &BatterySample,
) {
    let mid_y = row.center().y;
    let bounds = [
        inner_left,
        col_bounds[0],
        col_bounds[1],
        col_bounds[2],
        col_bounds[3],
        col_bounds[4],
    ];
    let widths = [
        bounds[1] - bounds[0],
        bounds[2] - bounds[1],
        bounds[3] - bounds[2],
        bounds[4] - bounds[3],
        bounds[5] - bounds[4],
        col_bounds[5] - bounds[5],
    ];
    let cell_x = |i: usize| bounds[i] + 12.0;
    let max_w = |i: usize| (widths[i] - 24.0).max(12.0);

    // Time.
    let time_text = format::date_time(sample.timestamp);
    let g = t_ellipsis(
        painter,
        &time_text,
        font_mono(13.0),
        p.text,
        max_w(0),
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(cell_x(0), mid_y - g.size().y / 2.0), g, p.text);

    // Level.
    let level_text = format::percent(sample.percent.map(|v| v as f32));
    let level_col = if sample.percent.is_none() {
        p.text_faint
    } else if sample.percent.is_some_and(|v| v <= 20)
        && sample.power_source == PowerSource::Battery
        && !sample.charging
    {
        p.danger
    } else {
        p.text
    };
    let g = t_ellipsis(
        painter,
        &level_text,
        font_mono_medium(13.0),
        level_col,
        max_w(1),
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(cell_x(1), mid_y - g.size().y / 2.0), g, level_col);

    // Power.
    let power_text = sample.power_source.label();
    let power_col = if sample.power_source == PowerSource::Unknown {
        p.text_faint
    } else {
        p.text
    };
    let g = t_ellipsis(
        painter,
        power_text,
        font_regular(14.0),
        power_col,
        max_w(2),
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(cell_x(2), mid_y - g.size().y / 2.0), g, power_col);

    // State.
    let state = sample_state(sample);
    let state_col = state_color(state, p);
    let state_font = if state == SampleState::Unavailable {
        font_regular(14.0)
    } else {
        font_medium(14.0)
    };
    let g = t_ellipsis(
        painter,
        state_label(state),
        state_font,
        state_col,
        max_w(3),
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(cell_x(3), mid_y - g.size().y / 2.0), g, state_col);

    // Rate.
    let rate_text = format::power_rate(sample.rate_mw);
    let rate_col = rate_color(sample, p);
    let rate_font = font_mono(13.0);
    let g = t_ellipsis(
        painter,
        &rate_text,
        rate_font,
        rate_col,
        max_w(4),
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(cell_x(4), mid_y - g.size().y / 2.0), g, rate_col);

    // Source.
    let source_text = sample.source.label();
    let source_col = if sample.source == BatterySource::Unavailable {
        p.text_faint
    } else {
        p.text_muted
    };
    let g = t_ellipsis(
        painter,
        source_text,
        font_regular(14.0),
        source_col,
        max_w(5),
        20.0,
        0.0,
    );
    painter.galley(
        Pos2::new(cell_x(5), mid_y - g.size().y / 2.0),
        g,
        source_col,
    );
}

fn paint_recent_card(ui: &Ui, painter: &Painter, view: &BatteryView, rect: Rect) -> Option<u32> {
    let p = view.p;
    let c = view.c;
    paint_card_box(painter, p, rect);
    let inner_left = rect.left() + 20.0;
    let inner_w = (rect.width() - 40.0).max(120.0);
    let inner_right = inner_left + inner_w;
    let header_top = rect.top() + 16.0;

    // Header.
    let total = view.samples.len();
    let count_text = format!("{} sample{}", total, if total == 1 { "" } else { "s" });
    let cg = t_line(
        painter,
        &count_text,
        font_medium(12.0),
        c.pill_text_alt,
        16.0,
        0.0,
    );
    let pill_w = 38.0 + cg.size().x;
    let pill_rect = Rect::from_min_size(
        Pos2::new(inner_right - pill_w, header_top + 6.0),
        Vec2::new(pill_w, 24.0),
    );
    painter.rect_filled(pill_rect, CornerRadius::same(12), p.surface);
    painter.rect_stroke(
        pill_rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, p.border_strong),
        StrokeKind::Inside,
    );
    let pill_icon = Rect::from_center_size(
        Pos2::new(pill_rect.left() + 16.0, pill_rect.center().y),
        Vec2::splat(12.0),
    );
    widgets::paint_icon_painter(painter.clone(), pill_icon, Icon::Activity, p.text_faint);
    painter.galley(
        Pos2::new(
            pill_rect.left() + 28.0,
            pill_rect.center().y - cg.size().y / 2.0,
        ),
        cg,
        c.pill_text_alt,
    );

    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Clock, p.text_faint);
    let text_w = (inner_w - 28.0 - pill_w - 12.0).max(40.0);
    let title_g = t_ellipsis(
        painter,
        "Recent battery samples",
        font_semibold(15.0),
        p.text,
        text_w,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub_g = t_ellipsis(
        painter,
        "Newest first, from the selected range.",
        font_regular(12.0),
        p.text_muted,
        text_w,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left + 28.0, header_top + 20.0),
        sub_g,
        p.text_muted,
    );

    // Table.
    let table_top = header_top + 36.0 + 16.0;
    let thead_h = 32.0;
    let fracs = [0.2036f32, 0.2909, 0.4405, 0.5760, 0.7542, 1.0];
    let col_bounds: [f32; 6] = [
        inner_left + inner_w * fracs[0],
        inner_left + inner_w * fracs[1],
        inner_left + inner_w * fracs[2],
        inner_left + inner_w * fracs[3],
        inner_left + inner_w * fracs[4],
        inner_left + inner_w * fracs[5],
    ];
    let heads = ["Time", "Level", "Power", "State", "Rate", "Source"];
    let mut col_left = inner_left;
    for (i, head) in heads.iter().enumerate() {
        let g = t_line(painter, head, font_medium(12.0), p.text_faint, 16.0, 0.0);
        painter.galley(
            Pos2::new(col_left + 12.0, table_top + (thead_h - g.size().y) / 2.0),
            g,
            p.text_faint,
        );
        col_left = col_bounds[i];
    }

    let rows_top = table_top + thead_h;
    let page = (view.page as usize).min(max_recent_page(total));
    let rows_on_page = recent_rows_on_page(total, page);
    let mut page_target = None;
    let body_bottom = if total == 0 {
        // Empty range block.
        let empty_rect =
            Rect::from_min_size(Pos2::new(inner_left, rows_top), Vec2::new(inner_w, 176.0));
        let cx = empty_rect.center().x;
        let icon_rect =
            Rect::from_center_size(Pos2::new(cx, empty_rect.top() + 46.0), Vec2::splat(16.0));
        widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Info, p.text_faint);
        let title_g = t_line(
            painter,
            "Nothing recorded in this range",
            font_medium(14.0),
            p.text,
            20.0,
            0.0,
        );
        paint_centered(painter, cx, empty_rect.top() + 64.0, title_g, p.text);
        let helper = [
            "Choose a wider range, or wait for Deryxen to record its first sample",
            "while running on battery power or AC.",
        ];
        for (i, line) in helper.iter().enumerate() {
            let g = t_line(painter, line, font_regular(12.0), p.text_muted, 16.0, 0.0);
            paint_centered(
                painter,
                cx,
                empty_rect.top() + 92.0 + i as f32 * 18.0,
                g,
                p.text_muted,
            );
        }
        rows_top + 176.0
    } else {
        let page_items: Vec<&BatterySample> = view
            .samples
            .iter()
            .rev()
            .skip(page * RECENT_PAGE)
            .take(RECENT_PAGE)
            .collect();
        let mut ry = rows_top;
        for (row_i, sample) in page_items.iter().enumerate() {
            let row_rect = Rect::from_min_size(Pos2::new(inner_left, ry), Vec2::new(inner_w, 44.0));
            let id = Id::new(("deryxen_battery", "sample_row", page, row_i));
            let resp = ui.interact(row_rect, id, Sense::hover());
            let hov = anim_bool(ui.ctx(), id.with("hover"), resp.hovered());
            if hov > 0.0 {
                painter.rect_filled(
                    row_rect,
                    CornerRadius::same(0),
                    alpha(p.surface_alt, (hov * 255.0).round() as u8),
                );
            }
            painter.line_segment(
                [
                    Pos2::new(inner_left, ry + 0.5),
                    Pos2::new(inner_right, ry + 0.5),
                ],
                Stroke::new(1.0_f32, p.border),
            );
            paint_sample_row(painter, p, row_rect, &col_bounds, inner_left, sample);
            ry += 44.0;
        }
        rows_top + 44.0 * rows_on_page as f32
    };

    // Footer with pagination.
    let footer_top = body_bottom + 12.0;
    let footer_text = if total == 0 {
        "No samples in this range".to_string()
    } else if page == 0 && total <= RECENT_PAGE {
        format!(
            "Showing all {total} sample{} in this range",
            if total == 1 { "" } else { "s" }
        )
    } else if page == 0 {
        format!(
            "Showing the newest {} of {total} samples in this range",
            rows_on_page
        )
    } else {
        let start = page * RECENT_PAGE + 1;
        let end = start + rows_on_page.saturating_sub(1);
        format!("Showing samples {start}-{end} of {total} in this range")
    };

    let older_w = button_width(painter, "Older");
    let newer_w = button_width(painter, "Newer");
    let older_rect = Rect::from_min_size(
        Pos2::new(inner_right - older_w, footer_top),
        Vec2::new(older_w, 32.0),
    );
    let newer_rect = Rect::from_min_size(
        Pos2::new(older_rect.left() - 8.0 - newer_w, footer_top),
        Vec2::new(newer_w, 32.0),
    );
    let max_footer_w = (newer_rect.left() - 12.0 - inner_left).max(40.0);
    let footer_g = t_ellipsis(
        painter,
        &footer_text,
        font_regular(12.0),
        p.text_faint,
        max_footer_w,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left, footer_top + (32.0 - footer_g.size().y) / 2.0),
        footer_g,
        p.text_faint,
    );

    let newer_enabled = total > 0 && page > 0;
    let older_enabled = total > 0 && page < max_recent_page(total);
    {
        let id = Id::new(("deryxen_battery", "older"));
        let (resp, activated) = interactive(ui, older_rect, id, older_enabled);
        if activated && older_enabled {
            page_target = Some((page + 1) as u32);
        }
        paint_secondary_button(
            painter,
            p,
            c,
            older_rect,
            "Older",
            Icon::ChevronRight,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
            older_enabled,
        );
    }
    {
        let id = Id::new(("deryxen_battery", "newer"));
        let (resp, activated) = interactive(ui, newer_rect, id, newer_enabled);
        if activated && newer_enabled {
            page_target = Some((page - 1) as u32);
        }
        paint_secondary_button(
            painter,
            p,
            c,
            newer_rect,
            "Newer",
            Icon::ChevronLeft,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
            newer_enabled,
        );
    }

    page_target
}

// ---------------------------------------------------------------------------
// Screen entry point
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Screen entry point
// ---------------------------------------------------------------------------

impl DeryxenApp {
    pub(crate) fn battery_screen_ui(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let p = self.palette.clone();
        let c = BatteryColors::new(&p);
        let avail = ui.available_width();
        let now = crate::app::now_ts();
        let today = Local::now().date_naive();
        let week_start = monday_of(self.battery_week_start);
        let last_day = week_start + ChronoDuration::days(6);
        let selected_day = self
            .battery_selected_day
            .clamp(week_start, last_day)
            .min(today)
            .max(week_start);

        let reported_design = self.battery.designed_capacity_mwh.filter(|v| *v > 0);
        let manual_saved = self.settings.battery.design_capacity_mwh.filter(|v| *v > 0);
        let effective_design = reported_design.or(manual_saved);
        let manual_effective = if reported_design.is_none() {
            manual_saved
        } else {
            None
        };
        let full_capacity = self.battery.full_capacity_mwh.filter(|v| *v > 0);
        let health_percent = match (full_capacity, effective_design) {
            (Some(f), Some(d)) if d > 0 => Some(f as f32 / d as f32 * 100.0),
            _ => None,
        };

        let week_summaries: Vec<DaySummary> = (0..7)
            .map(|i| {
                let day = week_start + ChronoDuration::days(i);
                let ds = local_day_start_ts(day);
                let de = local_day_start_ts(day + ChronoDuration::days(1));
                compute_day_summary(&self.battery_week_samples, ds, de, DAY_GAP_SECS)
            })
            .collect();
        let sel_ds = local_day_start_ts(selected_day);
        let sel_de = local_day_start_ts(selected_day + ChronoDuration::days(1));
        let selected_summary =
            compute_day_summary(&self.battery_week_samples, sel_ds, sel_de, DAY_GAP_SECS);
        let selected_events =
            compute_day_events(&self.battery_week_samples, sel_ds, sel_de, DAY_GAP_SECS);

        let mut day_start_pct: Option<u8> = None;
        let mut day_end_pct: Option<u8> = None;
        let mut first_ts = i64::MAX;
        let mut last_ts = i64::MIN;
        for s in self
            .battery_week_samples
            .iter()
            .filter(|s| s.timestamp >= sel_ds && s.timestamp < sel_de)
        {
            if let Some(pct) = s.percent {
                if s.timestamp < first_ts {
                    first_ts = s.timestamp;
                    day_start_pct = Some(pct);
                }
                if s.timestamp >= last_ts {
                    last_ts = s.timestamp;
                    day_end_pct = Some(pct);
                }
            }
        }

        let (run_since_ts, run_start_pct) =
            if self.battery.present && self.battery.power_source == PowerSource::Ac {
                match current_power_run(&self.chart_samples, PowerSource::Ac) {
                    Some((ts, pct)) => (Some(ts), pct),
                    None => (None, None),
                }
            } else {
                (None, None)
            };

        let mut hour_rates: Vec<(i64, f32)> = self
            .chart_samples
            .iter()
            .filter(|s| s.timestamp >= now - 3600)
            .filter_map(|s| s.rate_mw.map(|r| (s.timestamp, r.abs() as f32 / 1000.0)))
            .collect();
        hour_rates.sort_by_key(|r| r.0);

        let (open_design, action, page_target) = {
            let view = BatteryView {
                p: &p,
                c,
                bat: &self.battery,
                monitor: self.settings.battery.monitor,
                samples: &self.chart_samples,
                week_start,
                selected_day,
                today,
                week_summaries,
                selected_summary,
                selected_events,
                day_start_pct,
                day_end_pct,
                effective_design_mwh: effective_design,
                manual_design_mwh: manual_effective,
                design_saved_at: self.settings.battery.design_capacity_saved_at,
                full_capacity_mwh: full_capacity,
                health_percent,
                now,
                run_since_ts,
                run_start_pct,
                hour_rates,
                page: self.battery_samples_page,
            };

            let (header_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 80.0), Sense::hover());
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 428.0), Sense::hover());
            ui.add_space(16.0);
            let (week_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 329.0), Sense::hover());
            ui.add_space(16.0);
            let day_h = selected_day_card_height(&view);
            let (day_rect, _) = ui.allocate_exact_size(Vec2::new(avail, day_h), Sense::hover());
            ui.add_space(16.0);
            let recent_h = recent_card_height(&view);
            let (recent_rect, _) =
                ui.allocate_exact_size(Vec2::new(avail, recent_h), Sense::hover());

            let painter = ui.painter();
            paint_battery_header(painter, &view, header_rect);

            let gap = 16.0;
            let card_w = ((avail - gap) / 2.0).max(160.0);
            let left_rect = Rect::from_min_size(row_rect.min, Vec2::new(card_w, row_rect.height()));
            let right_rect = Rect::from_min_size(
                Pos2::new(row_rect.left() + card_w + gap, row_rect.top()),
                Vec2::new((avail - card_w - gap).max(120.0), row_rect.height()),
            );
            paint_status_card(painter, &view, left_rect);
            let open_design = paint_details_card(ui, painter, &view, right_rect);
            let action = paint_week_card(ui, painter, &view, week_rect);
            paint_selected_day_card(painter, &view, day_rect);
            let page_target = paint_recent_card(ui, painter, &view, recent_rect);
            (open_design, action, page_target)
        };

        if let Some(page) = page_target {
            self.set_battery_samples_page(page);
        }
        if open_design {
            if !self.battery_design_open {
                self.battery_design_input = effective_design.map(wh_input).unwrap_or_default();
            }
            self.battery_design_open = true;
        }
        match action {
            Some(BatteryAction::SelectDay(day)) => {
                if day <= today {
                    self.battery_selected_day = day;
                }
            }
            Some(BatteryAction::PrevWeek) => {
                self.set_battery_week(
                    week_start - ChronoDuration::days(7),
                    selected_day - ChronoDuration::days(7),
                );
            }
            Some(BatteryAction::NextWeek) => {
                let next_start = week_start + ChronoDuration::days(7);
                let next_sel = (selected_day + ChronoDuration::days(7)).min(today);
                self.set_battery_week(next_start, next_sel);
            }
            None => {}
        }

        if self.battery_design_open {
            let mut focus_input = open_design;
            let editing = manual_effective.is_some();
            let res = paint_design_modal(
                ui.ctx(),
                &p,
                c,
                &mut self.battery_design_input,
                full_capacity,
                editing,
                &mut focus_input,
            );
            match res {
                DesignModalResult::Close => {
                    self.battery_design_open = false;
                }
                DesignModalResult::Save(mwh) => {
                    self.save_battery_design_capacity(Some(mwh));
                    self.battery_design_open = false;
                }
                DesignModalResult::None => {}
            }
        }
    }
}
