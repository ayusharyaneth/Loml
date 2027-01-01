//! Battery Monitor screen: live status, health details, charge history and
//! recent samples, painted to the Deryxen design reference.

use super::battery_time_text;
use crate::app::{DeryxenApp, Screen};
use crate::platform;
use crate::theme::*;
use crate::widgets::{self, Icon};
use deryxen_core::battery::{
    BatterySample, BatterySnapshot, BatterySource, BatteryStats, HistoryRange, PowerSource,
};
use deryxen_core::format;
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Id, Key, Painter, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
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

#[allow(clippy::too_many_arguments)]
fn paint_ring_arc(
    painter: &Painter,
    cx: f32,
    cy: f32,
    r: f32,
    from: f32,
    to: f32,
    color: Color32,
    width: f32,
) {
    let steps = 96usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = from + (to - from) * (i as f32 / steps as f32);
        pts.push(Pos2::new(cx + r * a.cos(), cy + r * a.sin()));
    }
    painter.add(Shape::line(pts, Stroke::new(width, color)));
    let cap = width / 2.0;
    painter.circle_filled(
        Pos2::new(cx + r * from.cos(), cy + r * from.sin()),
        cap,
        color,
    );
    painter.circle_filled(Pos2::new(cx + r * to.cos(), cy + r * to.sin()), cap, color);
}

/// Diagonal hatch clipped to a rectangle. Used for empty chart regions and the legend.
fn paint_hatch(painter: &Painter, rect: Rect, fill: Color32, line: Color32, spacing: f32) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    if fill.a() > 0 {
        painter.rect_filled(rect, CornerRadius::same(0), fill);
    }
    let clip = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let h = rect.height();
    let mut x = rect.left() - h;
    while x < rect.right() {
        clip.line_segment(
            [Pos2::new(x, rect.bottom()), Pos2::new(x + h, rect.top())],
            Stroke::new(1.0_f32, line),
        );
        x += spacing;
    }
}

fn paint_legend_swatch(painter: &Painter, p: &Palette, rect: Rect) {
    let radius = CornerRadius::same(2);
    painter.rect_filled(rect, radius, ink(p, 8));
    let inner = rect.shrink(1.0);
    let clip = painter.with_clip_rect(inner.intersect(painter.clip_rect()));
    let h = inner.height();
    let mut x = inner.left() - h;
    while x < inner.right() {
        clip.line_segment(
            [Pos2::new(x, inner.bottom()), Pos2::new(x + h, inner.top())],
            Stroke::new(1.0_f32, ink(p, 64)),
        );
        x += 4.0;
    }
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, ink(p, 46)),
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
    sample_seconds: i64,
    samples: &'a [BatterySample],
    stats: &'a BatteryStats,
    range: HistoryRange,
    page: u32,
    sample_count: i64,
    monitoring_started_at: Option<i64>,
    from_ts: i64,
    to_ts: i64,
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

fn power_spec(bat: &BatterySnapshot) -> PillSpec {
    let (text, tone, icon) = if !bat.present {
        ("Unavailable", PillTone::Neutral, Icon::Battery)
    } else {
        match bat.power_source {
            PowerSource::Ac => ("Plugged in", PillTone::Info, Icon::Plug),
            PowerSource::Battery => ("On battery", PillTone::Info, Icon::Battery),
            PowerSource::Unknown => ("Unavailable", PillTone::Neutral, Icon::Battery),
        }
    };
    PillSpec {
        text: text.to_string(),
        tone,
        icon,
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
    } else if bat.power_source == PowerSource::Battery && bat.percent.is_some_and(|v| v <= 20) {
        p.danger
    } else if bat.power_source == PowerSource::Battery {
        p.info
    } else {
        p.text_muted
    }
}

fn paint_status_card(ui: &Ui, painter: &Painter, view: &BatteryView, rect: Rect) {
    let p = view.p;
    let bat = view.bat;
    paint_card_box(painter, p, rect);
    let inner_left = rect.left() + 20.0;
    let inner_w = (rect.width() - 40.0).max(80.0);
    let inner_right = inner_left + inner_w;
    let header_top = rect.top() + 16.0;

    // Header row: icon, title, subtitle and the power source pill.
    let pill = power_spec(bat);
    let pill_w = pill_width(painter, view.c, &pill);
    let pill_rect = Rect::from_min_size(
        Pos2::new(inner_right - pill_w, header_top + 4.0),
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

    // Gauge.
    let cx = rect.center().x;
    let cy = rect.top() + 213.0;
    let radius = 77.44_f32;
    let stroke_w = 10.56_f32;
    painter.circle_stroke(
        Pos2::new(cx, cy),
        radius,
        Stroke::new(stroke_w, p.gauge_track),
    );
    let pct = if bat.present { bat.percent } else { None };
    if let Some(value) = pct {
        let frac = (value as f32 / 100.0).clamp(0.0, 1.0);
        let low = bat.power_source == PowerSource::Battery && value <= 20 && !bat.charging;
        let color = if low { p.danger } else { p.accent };
        if frac >= 0.9999 {
            painter.circle_stroke(Pos2::new(cx, cy), radius, Stroke::new(stroke_w, color));
        } else if frac > 0.0 {
            let start = -std::f32::consts::FRAC_PI_2;
            let end = start + frac * std::f32::consts::TAU;
            paint_ring_arc(painter, cx, cy, radius, start, end, color, stroke_w);
        }
    }

    let label_g = t_line(
        painter,
        "Battery level",
        font_regular(12.0),
        p.text_faint,
        16.0,
        0.0,
    );
    paint_centered(painter, cx, cy - 36.0, label_g, p.text_faint);
    match pct {
        Some(value) => {
            let value_g = t_line(
                painter,
                &format!("{value}%"),
                font_semibold(34.0),
                p.text,
                40.0,
                -1.02,
            );
            paint_centered(painter, cx, cy - 20.0, value_g, p.text);
        }
        None => {
            let value_g = t_line(
                painter,
                "Unavailable",
                font_semibold(18.0),
                p.text_faint,
                24.0,
                -0.3,
            );
            paint_centered(painter, cx, cy - 12.0, value_g, p.text_faint);
        }
    }
    let status_text = if !bat.present {
        "No battery detected"
    } else {
        bat.status_label()
    };
    let scol = status_color(bat, p);
    let status_g = t_line(painter, status_text, font_medium(12.0), scol, 16.0, 0.0);
    paint_centered(painter, cx, cy + 20.0, status_g, scol);

    // Bottom strip.
    let divider_y = rect.top() + 370.0;
    painter.line_segment(
        [
            Pos2::new(rect.left() + 0.5, divider_y + 0.5),
            Pos2::new(rect.right() - 0.5, divider_y + 0.5),
        ],
        Stroke::new(1.0_f32, p.border),
    );
    let strip_top = divider_y + 1.0 + 12.0;
    let strip_h = 38.0_f32;
    let col_w = ((inner_w - 16.0) / 3.0).max(40.0);
    let x2 = inner_left + col_w + 8.0;
    let x3 = x2 + col_w + 8.0;
    for x in [x2, x3] {
        painter.line_segment(
            [Pos2::new(x, strip_top), Pos2::new(x, strip_top + strip_h)],
            Stroke::new(1.0_f32, p.border),
        );
    }

    let power_text = bat.power_source.label();
    let power_color = if bat.power_source == PowerSource::Unknown {
        p.text_faint
    } else {
        p.text
    };
    let power_font = if bat.power_source == PowerSource::Unknown {
        font_regular(14.0)
    } else {
        font_medium(14.0)
    };
    let rate_text = format::power_rate(bat.rate_mw);
    let rate_color = match bat.rate_mw {
        None => p.text_faint,
        Some(rate) if bat.charging || rate > 0 => p.accent_text,
        Some(_) => p.text,
    };
    let rate_font = if bat.rate_mw.is_none() {
        font_regular(14.0)
    } else {
        font_mono_medium(13.0)
    };
    let time_text = battery_time_text(bat);
    let time_available = time_text != "Unavailable";
    let time_font = if time_available {
        font_medium(14.0)
    } else {
        font_regular(14.0)
    };
    let time_color = if time_available { p.text } else { p.text_faint };

    let cells = [
        (
            inner_left + 4.0,
            col_w - 8.0,
            "Power",
            power_text,
            power_font,
            power_color,
        ),
        (
            x2 + 12.0,
            col_w - 24.0,
            "Rate",
            rate_text.as_str(),
            rate_font,
            rate_color,
        ),
        (
            x3 + 12.0,
            col_w - 24.0,
            "Estimated time",
            time_text.as_str(),
            time_font,
            time_color,
        ),
    ];
    for (x, w, label, value, vfont, vcolor) in cells {
        let lg = t_ellipsis(
            painter,
            label,
            font_regular(12.0),
            p.text_faint,
            w.max(20.0),
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(x, strip_top), lg, p.text_faint);
        let vg = t_ellipsis(painter, value, vfont, vcolor, w.max(20.0), 20.0, 0.0);
        painter.galley(Pos2::new(x, strip_top + 18.0), vg, vcolor);
    }

    // Keep the interaction layer consistent for screen readers and pointer hover.
    let _ = ui;
}

// ---------------------------------------------------------------------------
// Battery details card
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum ValueStyle {
    Regular,
    Mono,
}

#[allow(clippy::too_many_arguments)]
fn paint_detail_row(
    painter: &Painter,
    p: &Palette,
    inner_left: f32,
    inner_right: f32,
    y: f32,
    label: &str,
    badge: Option<&str>,
    value: Option<&str>,
    value_style: ValueStyle,
    absent_text: &str,
    draw_border: bool,
) {
    let label_g = t_line(painter, label, font_regular(14.0), p.text_muted, 20.0, 0.0);
    let mut label_w = label_g.size().x;
    painter.galley(Pos2::new(inner_left, y + 8.0), label_g, p.text_muted);
    if let Some(badge_text) = badge {
        let bg = t_line(
            painter,
            badge_text,
            font_regular(12.0),
            p.text_faint,
            16.0,
            0.0,
        );
        let badge_w = 12.0 + bg.size().x;
        let badge_rect = Rect::from_min_size(
            Pos2::new(inner_left + label_w + 8.0, y + 8.0 + 1.0),
            Vec2::new(badge_w, 18.0),
        );
        painter.rect_filled(badge_rect, CornerRadius::same(4), p.surface);
        painter.rect_stroke(
            badge_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(
                badge_rect.left() + 6.0,
                badge_rect.center().y - bg.size().y / 2.0,
            ),
            bg,
            p.text_faint,
        );
        label_w += 8.0 + badge_w;
    }
    let max_value_w = (inner_right - inner_left - label_w - 12.0).max(40.0);
    match value {
        Some(text) => {
            let font = match value_style {
                ValueStyle::Regular => font_medium(14.0),
                ValueStyle::Mono => font_mono_medium(13.0),
            };
            paint_right(
                painter,
                inner_right,
                y + 8.0,
                text,
                font,
                p.text,
                20.0,
                max_value_w,
            );
        }
        None => {
            paint_right(
                painter,
                inner_right,
                y + 8.0,
                absent_text,
                font_regular(14.0),
                p.text_faint,
                20.0,
                max_value_w,
            );
        }
    }
    if draw_border {
        painter.line_segment(
            [
                Pos2::new(inner_left, y + 36.0 - 0.5),
                Pos2::new(inner_right, y + 36.0 - 0.5),
            ],
            Stroke::new(1.0_f32, p.border),
        );
    }
}

struct DetailRow<'a> {
    label: &'a str,
    badge: Option<&'a str>,
    value: Option<&'a str>,
    style: ValueStyle,
    absent: &'a str,
    border: bool,
}

fn paint_details_card(painter: &Painter, view: &BatteryView, rect: Rect) {
    let p = view.p;
    let bat = view.bat;
    paint_card_box(painter, p, rect);
    let inner_left = rect.left() + 20.0;
    let inner_w = (rect.width() - 40.0).max(80.0);
    let inner_right = inner_left + inner_w;
    let inner_top = rect.top() + 16.0;

    let icon_rect = Rect::from_min_size(Pos2::new(inner_left, inner_top + 10.0), Vec2::splat(16.0));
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
    painter.galley(Pos2::new(inner_left + 28.0, inner_top), title_g, p.text);
    let sub_g = t_wrap(
        painter,
        "Reported by Windows and the battery device. Missing values stay Unavailable.",
        font_regular(12.0),
        p.text_muted,
        (inner_w - 28.0).max(40.0),
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left + 28.0, inner_top + 20.0),
        sub_g.clone(),
        p.text_muted,
    );
    let header_h = 20.0 + sub_g.size().y;
    let mut y = inner_top + header_h + 16.0;

    let manufacturer = bat
        .manufacturer
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let model = bat
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let chemistry = bat
        .chemistry
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let design = bat.designed_capacity_mwh.map(format::capacity_mwh);
    let full = bat.full_capacity_mwh.map(format::capacity_mwh);
    let health = bat.health_percent.map(|h| format!("{h:.1}%"));
    let cycles = bat.cycle_count.map(|c| c.to_string());
    let source = if bat.source == BatterySource::Unavailable {
        None
    } else {
        Some(bat.source.label())
    };

    let rows: [DetailRow<'_>; 8] = [
        DetailRow {
            label: "Manufacturer",
            badge: None,
            value: manufacturer,
            style: ValueStyle::Regular,
            absent: "Unavailable",
            border: true,
        },
        DetailRow {
            label: "Model",
            badge: None,
            value: model,
            style: ValueStyle::Mono,
            absent: "Unavailable",
            border: true,
        },
        DetailRow {
            label: "Chemistry",
            badge: None,
            value: chemistry,
            style: ValueStyle::Regular,
            absent: "Unavailable",
            border: true,
        },
        DetailRow {
            label: "Design capacity",
            badge: None,
            value: design.as_deref(),
            style: ValueStyle::Mono,
            absent: "Unavailable",
            border: true,
        },
        DetailRow {
            label: "Full charge capacity",
            badge: None,
            value: full.as_deref(),
            style: ValueStyle::Mono,
            absent: "Unavailable",
            border: true,
        },
        DetailRow {
            label: "Health",
            badge: Some("Calculated"),
            value: health.as_deref(),
            style: ValueStyle::Regular,
            absent: "Unavailable, needs design capacity",
            border: true,
        },
        DetailRow {
            label: "Cycle count",
            badge: None,
            value: cycles.as_deref(),
            style: ValueStyle::Regular,
            absent: "Unavailable",
            border: true,
        },
        DetailRow {
            label: "Data source",
            badge: None,
            value: source,
            style: ValueStyle::Regular,
            absent: "Unavailable",
            border: false,
        },
    ];
    for row in rows {
        paint_detail_row(
            painter,
            p,
            inner_left,
            inner_right,
            y,
            row.label,
            row.badge,
            row.value,
            row.style,
            row.absent,
            row.border,
        );
        y += 36.0;
    }

    // Pinned note at the bottom of the card.
    let note = "Health is full charge capacity divided by design capacity. Some batteries report capacity in coarse steps or not at all.";
    let note_w = (inner_w - 22.0).max(60.0);
    let note_g = t_wrap(
        painter,
        note,
        font_regular(12.0),
        p.text_muted,
        note_w,
        16.0,
        0.0,
    );
    let note_h = note_g.size().y;
    let note_top = rect.bottom() - 16.0 - note_h;
    let note_icon = Rect::from_min_size(Pos2::new(inner_left, note_top + 1.0), Vec2::splat(14.0));
    widgets::paint_icon_painter(painter.clone(), note_icon, Icon::Info, p.text_faint);
    painter.galley(Pos2::new(inner_left + 22.0, note_top), note_g, p.text_muted);
}

// ---------------------------------------------------------------------------
// Charge history card
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Plotted {
    x: f32,
    y: f32,
    sample_idx: usize,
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

fn paint_chart_tooltip(painter: &Painter, p: &Palette, rect: Rect, sample: &BatterySample) {
    let radius = CornerRadius::same(RADIUS_MD);
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 4.0)).expand(3.0),
        CornerRadius::same(RADIUS_LG),
        Color32::from_rgba_unmultiplied(0, 0, 0, if p.is_dark { 56 } else { 24 }),
    );
    painter.rect_filled(rect, radius, p.surface_alt);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, p.border_strong),
        StrokeKind::Inside,
    );
    let pad_x = 12.0;
    let head = t_line(
        painter,
        &format::date_time(sample.timestamp),
        font_medium(12.0),
        p.text,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(rect.left() + pad_x, rect.top() + 10.0),
        head,
        p.text,
    );

    let state = sample_state(sample);
    let level_text = format::percent(sample.percent.map(|v| v as f32));
    let power_text = sample.power_source.label();
    let rate_text = format::power_rate(sample.rate_mw);
    let power_color = if sample.power_source == PowerSource::Unknown {
        p.text_faint
    } else {
        p.text
    };
    let rows: [(&str, String, egui::FontId, Color32); 4] = [
        (
            "Level",
            level_text.clone(),
            font_mono_medium(12.0),
            if sample.percent.is_some() {
                p.text
            } else {
                p.text_faint
            },
        ),
        (
            "Power",
            power_text.to_string(),
            font_medium(12.0),
            power_color,
        ),
        (
            "State",
            state_label(state).to_string(),
            font_medium(12.0),
            state_color(state, p),
        ),
        (
            "Rate",
            rate_text.clone(),
            if sample.rate_mw.is_none() {
                font_mono(12.0)
            } else {
                font_mono_medium(12.0)
            },
            rate_color(sample, p),
        ),
    ];
    let mut y = rect.top() + 10.0 + 16.0 + 6.0;
    for (label, value, font, color) in rows {
        let lg = t_line(painter, label, font_regular(12.0), p.text_muted, 16.0, 0.0);
        painter.galley(Pos2::new(rect.left() + pad_x, y), lg, p.text_muted);
        let vg = t_ellipsis(
            painter,
            &value,
            font,
            color,
            rect.width() - pad_x * 2.0 - 44.0,
            16.0,
            0.0,
        );
        painter.galley(Pos2::new(rect.right() - pad_x - vg.size().x, y), vg, color);
        y += 16.0 + 5.0;
    }
}

fn chart_tooltip_height() -> f32 {
    10.0 + 16.0 + 6.0 + 4.0 * 16.0 + 3.0 * 5.0 + 10.0
}

fn paint_history_card(
    ui: &Ui,
    painter: &Painter,
    view: &BatteryView,
    rect: Rect,
) -> Option<HistoryRange> {
    let p = view.p;
    paint_card_box(painter, p, rect);
    let inner_left = rect.left() + 20.0;
    let inner_w = (rect.width() - 40.0).max(120.0);
    let inner_right = inner_left + inner_w;
    let header_top = rect.top() + 16.0;

    // Header.
    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Activity, p.text_faint);
    let title_g = t_line(
        painter,
        "Charge history",
        font_semibold(15.0),
        p.text,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub_g = t_line(
        painter,
        "Real samples stored on this PC. Empty time ranges stay empty.",
        font_regular(12.0),
        p.text_muted,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left + 28.0, header_top + 20.0),
        sub_g,
        p.text_muted,
    );

    // Range selector: 30 days, 7 days, 24 hours.
    let items = [
        (HistoryRange::Month, "30 days"),
        (HistoryRange::Week, "7 days"),
        (HistoryRange::Day, "24 hours"),
    ];
    let mut btn_widths = [0.0f32; 3];
    for (i, (_, label)) in items.iter().enumerate() {
        btn_widths[i] = 24.0
            + t_line(painter, label, font_medium(12.0), p.text, 16.0, 0.0)
                .size()
                .x;
    }
    let seg_w = 4.0 + btn_widths.iter().sum::<f32>() + 4.0;
    let seg_rect = Rect::from_min_size(
        Pos2::new(inner_right - seg_w, header_top + 2.0),
        Vec2::new(seg_w, 32.0),
    );
    painter.rect_filled(seg_rect, CornerRadius::same(RADIUS_SM), p.bg);
    painter.rect_stroke(
        seg_rect,
        CornerRadius::same(RADIUS_SM),
        Stroke::new(1.0_f32, p.border_strong),
        StrokeKind::Inside,
    );
    let mut range_target = None;
    let mut bx = seg_rect.left() + 2.0;
    for (i, (range, label)) in items.iter().enumerate() {
        let br = Rect::from_min_size(
            Pos2::new(bx, seg_rect.top() + 2.0),
            Vec2::new(btn_widths[i], 28.0),
        );
        let id = Id::new(("deryxen_battery", "range", i));
        let (resp, activated) = interactive(ui, br, id, true);
        if activated && *range != view.range {
            range_target = Some(*range);
        }
        let selected = *range == view.range;
        let hov = anim_bool(ui.ctx(), id.with("hover"), resp.hovered() && !selected);
        let radius = CornerRadius::same(4);
        if selected {
            painter.rect_filled(br, radius, p.accent);
        } else if hov > 0.0 {
            painter.rect_filled(br, radius, alpha(p.text, (hov * 14.0).round() as u8));
        }
        let text_color = if selected {
            p.on_accent
        } else {
            widgets::blend(p.text_muted, p.text, hov)
        };
        let g = t_line(painter, label, font_medium(12.0), text_color, 16.0, 0.0);
        painter.galley(
            Pos2::new(
                br.center().x - g.size().x / 2.0,
                br.center().y - g.size().y / 2.0,
            ),
            g,
            text_color,
        );
        if resp.has_focus() {
            focus_ring(painter, br, p, 4);
        }
        bx += btn_widths[i] + 2.0;
    }

    // Info row with legend.
    let info_top = header_top + 36.0 + 16.0;
    let legend_l1 = t_line(
        painter,
        "Battery level",
        font_regular(12.0),
        p.text_muted,
        16.0,
        0.0,
    );
    let legend_l2 = t_line(
        painter,
        "No samples, Deryxen not running",
        font_regular(12.0),
        p.text_muted,
        16.0,
        0.0,
    );
    let legend_w = 8.0 + 6.0 + legend_l1.size().x + 16.0 + 16.0 + 6.0 + legend_l2.size().x;
    let legend_left = inner_right - legend_w;
    let info_mid = info_top + 8.0;
    painter.circle_filled(Pos2::new(legend_left + 4.0, info_mid), 4.0, p.accent);
    painter.galley(
        Pos2::new(legend_left + 14.0, info_top),
        legend_l1.clone(),
        p.text_muted,
    );
    let swatch_x = legend_left + 14.0 + legend_l1.size().x + 16.0;
    let swatch_rect =
        Rect::from_min_size(Pos2::new(swatch_x, info_mid - 6.0), Vec2::new(16.0, 12.0));
    paint_legend_swatch(painter, p, swatch_rect);
    painter.galley(
        Pos2::new(swatch_x + 16.0 + 6.0, info_top),
        legend_l2,
        p.text_muted,
    );

    let plural = if view.sample_count == 1 { "" } else { "s" };
    let info_text = match view.monitoring_started_at {
        Some(start) if view.monitor => format!(
            "Recording since {}. {} sample{} stored, one every {} seconds while Deryxen runs",
            format::date_time(start),
            view.sample_count,
            plural,
            view.sample_seconds
        ),
        Some(_) => format!(
            "Recording paused. {} sample{} stored, one every {} seconds while Deryxen runs",
            view.sample_count, plural, view.sample_seconds
        ),
        None if view.monitor => format!(
            "No samples stored yet. Recording one every {} seconds while Deryxen runs",
            view.sample_seconds
        ),
        None => "History recording is paused. Existing samples stay visible.".to_string(),
    };
    let max_info_w = (legend_left - inner_left - 16.0).max(40.0);
    let info_g = t_ellipsis(
        painter,
        &info_text,
        font_regular(12.0),
        p.text_muted,
        max_info_w,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(inner_left, info_top), info_g, p.text_muted);

    // Chart geometry.
    let chart_top = info_top + 16.0 + 12.0;
    let svg_left = inner_left + 48.0;
    let svg_w = (inner_w - 48.0).max(80.0);
    let plot_left = svg_left + (6.0 / 1546.0) * svg_w;
    let plot_right = svg_left + (1540.0 / 1546.0) * svg_w;
    let plot_top = chart_top + 10.0;
    let plot_bottom = chart_top + 210.0;
    let plot_rect = Rect::from_min_max(
        Pos2::new(plot_left, plot_top),
        Pos2::new(plot_right, plot_bottom),
    );
    let plot_w = plot_right - plot_left;
    let plot_h = plot_bottom - plot_top;

    let span = (view.to_ts - view.from_ts).max(1) as f32;
    let map_x = |ts: i64| -> f32 {
        plot_left + (((ts - view.from_ts) as f32 / span) * plot_w).clamp(0.0, 1.0)
    };
    let map_y = |pct: f32| -> f32 { plot_bottom - (pct.clamp(0.0, 100.0) / 100.0) * plot_h };

    let mut valid: Vec<Plotted> = Vec::new();
    for (i, s) in view.samples.iter().enumerate() {
        if s.timestamp < view.from_ts || s.timestamp > view.to_ts {
            continue;
        }
        if let Some(pct) = s.percent {
            valid.push(Plotted {
                x: map_x(s.timestamp),
                y: map_y(pct as f32),
                sample_idx: i,
            });
        }
    }

    let max_gap = (view.sample_seconds.saturating_mul(3)).max(120);
    let mut runs: Vec<(usize, usize)> = Vec::new();
    if !valid.is_empty() {
        let mut start = 0usize;
        for i in 1..valid.len() {
            let prev = &view.samples[valid[i - 1].sample_idx];
            let cur = &view.samples[valid[i].sample_idx];
            if cur.timestamp - prev.timestamp > max_gap {
                runs.push((start, i));
                start = i;
            }
        }
        runs.push((start, valid.len()));
    }

    // Empty regions get a subtle hatched background.
    let mut gaps: Vec<(f32, f32)> = Vec::new();
    if valid.is_empty() {
        gaps.push((plot_left, plot_right));
    } else {
        if valid[0].x - plot_left > 0.5 {
            gaps.push((plot_left, valid[0].x));
        }
        for w in runs.windows(2) {
            let a = valid[w[0].1 - 1].x;
            let b = valid[w[1].0].x;
            if b - a > 0.5 {
                gaps.push((a, b));
            }
        }
        let last_x = valid[valid.len() - 1].x;
        if plot_right - last_x > 0.5 {
            gaps.push((last_x, plot_right));
        }
    }
    for (a, b) in &gaps {
        paint_hatch(
            painter,
            Rect::from_min_max(Pos2::new(*a, plot_top), Pos2::new(*b, plot_bottom)),
            ink(p, 4),
            ink(p, 13),
            10.0,
        );
    }

    // Grid lines and baseline.
    let grid_stroke = Stroke::new(1.0_f32, ink(p, 18));
    for k in 0..4 {
        let y = plot_top + k as f32 * 50.0;
        painter.extend(Shape::dashed_line(
            &[Pos2::new(plot_left, y), Pos2::new(plot_right, y)],
            grid_stroke,
            2.0,
            5.0,
        ));
    }
    painter.line_segment(
        [
            Pos2::new(plot_left, plot_bottom),
            Pos2::new(plot_right, plot_bottom),
        ],
        Stroke::new(1.0_f32, ink(p, 36)),
    );

    // Y axis labels.
    let y_labels = [
        ("100%", plot_top),
        ("75%", plot_top + 50.0),
        ("50%", plot_top + 100.0),
        ("25%", plot_top + 150.0),
        ("0%", plot_bottom),
    ];
    for (text, y) in y_labels {
        let g = t_line(painter, text, font_regular(12.0), p.text_muted, 16.0, 0.0);
        painter.galley(
            Pos2::new(inner_left + 36.0 - g.size().x, y - g.size().y / 2.0),
            g,
            p.text_muted,
        );
    }

    // Area fill and lines for each continuous run.
    let line_stroke = Stroke::new(2.0_f32, p.accent);
    let area_color = alpha(p.accent, 33);
    for &(s, e) in &runs {
        let run = &valid[s..e];
        let max_pts = (plot_w * 2.0).max(64.0) as usize;
        let draw_pts: Vec<&Plotted> = if run.len() <= max_pts {
            run.iter().collect()
        } else {
            let stride = (run.len() as f32 / max_pts as f32).ceil() as usize;
            let mut out = Vec::new();
            let mut k = 0usize;
            while k < run.len() {
                out.push(&run[k]);
                k += stride;
            }
            if let Some(last) = run.last() {
                if out.last().map(|q| q.sample_idx) != Some(last.sample_idx) {
                    out.push(last);
                }
            }
            out
        };
        if draw_pts.len() >= 2 {
            let mut mesh = egui::Mesh::default();
            for pt in &draw_pts {
                mesh.colored_vertex(Pos2::new(pt.x, pt.y), area_color);
                mesh.colored_vertex(Pos2::new(pt.x, plot_bottom), area_color);
            }
            for i in 0..draw_pts.len() - 1 {
                let base = (i * 2) as u32;
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base + 1, base + 3, base + 2);
            }
            painter.add(Shape::mesh(mesh));
            let line_pts: Vec<Pos2> = draw_pts.iter().map(|q| Pos2::new(q.x, q.y)).collect();
            painter.add(Shape::line(line_pts, line_stroke));
        }
    }

    // Latest recorded point.
    let mut hover_sample: Option<usize> = None;
    if let Some(last) = valid.last() {
        let pos = Pos2::new(last.x, last.y);
        painter.circle_filled(pos, 9.0, alpha(p.accent, 46));
        painter.circle_filled(pos, 6.0, p.surface);
        painter.circle_filled(pos, 4.5, p.accent);
    }

    // Hover: nearest valid sample within 24 px horizontally.
    let hover_id = Id::new(("deryxen_battery", "chart_hover"));
    let resp = ui.interact(plot_rect, hover_id, Sense::hover());
    if let Some(pos) = resp.hover_pos() {
        if pos.x >= plot_left - 24.0 && pos.x <= plot_right + 24.0 && !valid.is_empty() {
            let idx = valid.partition_point(|q| q.x < pos.x);
            let mut best: Option<(f32, usize)> = None;
            for cand in [idx.saturating_sub(1), idx] {
                if cand < valid.len() {
                    let dx = (valid[cand].x - pos.x).abs();
                    if best.is_none_or(|(bd, _)| dx < bd) {
                        best = Some((dx, cand));
                    }
                }
            }
            if let Some((dx, cand)) = best {
                if dx <= 24.0 {
                    hover_sample = Some(cand);
                }
            }
        }
    }
    if let Some(cand) = hover_sample {
        let pt = valid[cand];
        let sample = &view.samples[pt.sample_idx];
        painter.extend(Shape::dashed_line(
            &[Pos2::new(pt.x, plot_top), Pos2::new(pt.x, plot_bottom)],
            Stroke::new(1.0_f32, ink(p, 71)),
            3.0,
            3.0,
        ));
        let pos = Pos2::new(pt.x, pt.y);
        painter.circle_filled(pos, 9.0, alpha(p.accent, 46));
        painter.circle_filled(pos, 6.0, p.surface);
        painter.circle_filled(pos, 4.5, p.accent);

        let tt_w = 176.0_f32;
        let tt_h = chart_tooltip_height();
        let tt_x = if pt.x + 12.0 + tt_w <= plot_right {
            pt.x + 12.0
        } else {
            pt.x - 12.0 - tt_w
        };
        let max_x = (inner_right - tt_w).max(inner_left);
        let tt_x = tt_x.clamp(inner_left, max_x);
        let tt_y = (plot_top + 12.0).min((plot_bottom - tt_h).max(plot_top));
        let tt_rect = Rect::from_min_size(Pos2::new(tt_x, tt_y), Vec2::new(tt_w, tt_h));
        paint_chart_tooltip(painter, p, tt_rect, sample);
    }

    // X axis labels.
    let x_label_top = chart_top + 228.0;
    let first = format::date_time(view.from_ts);
    let fg = t_line(painter, &first, font_regular(12.0), p.text_muted, 16.0, 0.0);
    painter.galley(Pos2::new(plot_left, x_label_top), fg, p.text_muted);
    for frac in [0.25f32, 0.5, 0.75] {
        let ts = view.from_ts + ((view.to_ts - view.from_ts) as f64 * frac as f64).round() as i64;
        let text = if view.range == HistoryRange::Day {
            format::timestamp(ts, "%H:%M")
        } else {
            format::date_time(ts)
        };
        let g = t_line(painter, &text, font_regular(12.0), p.text_muted, 16.0, 0.0);
        paint_centered(
            painter,
            plot_left + frac * plot_w,
            x_label_top,
            g,
            p.text_muted,
        );
    }
    let last = format::date_time(view.to_ts);
    let lg = t_line(painter, &last, font_regular(12.0), p.text_muted, 16.0, 0.0);
    painter.galley(
        Pos2::new(plot_right - lg.size().x, x_label_top),
        lg,
        p.text_muted,
    );

    // Stats strip.
    let stats_border_y = rect.top() + 352.0;
    painter.line_segment(
        [
            Pos2::new(rect.left() + 0.5, stats_border_y + 0.5),
            Pos2::new(rect.right() - 0.5, stats_border_y + 0.5),
        ],
        Stroke::new(1.0_f32, p.border),
    );
    let cells_top = stats_border_y + 1.0 + 16.0;
    let cell_gap = 8.0;
    let cell_w = ((inner_w - cell_gap * 5.0) / 6.0).max(40.0);
    let stats = view.stats;
    let cells: [(&str, String); 6] = [
        (
            "Minimum",
            format::percent(stats.min_percent.map(|v| v as f32)),
        ),
        (
            "Maximum",
            format::percent(stats.max_percent.map(|v| v as f32)),
        ),
        ("Average", format::percent(stats.avg_percent)),
        ("On battery", format::duration(stats.time_on_battery_secs)),
        ("On AC", format::duration(stats.time_on_ac_secs)),
        ("Samples", format!("{}", stats.samples)),
    ];
    for (i, (label, value)) in cells.iter().enumerate() {
        let cx0 = inner_left + i as f32 * (cell_w + cell_gap);
        let cell = Rect::from_min_size(Pos2::new(cx0, cells_top), Vec2::new(cell_w, 62.0));
        painter.rect_filled(cell, CornerRadius::same(RADIUS_SM), p.bg);
        let lg = t_ellipsis(
            painter,
            label,
            font_regular(12.0),
            p.text_faint,
            cell_w - 24.0,
            16.0,
            0.0,
        );
        painter.galley(
            Pos2::new(cell.left() + 12.0, cell.top() + 10.0),
            lg,
            p.text_faint,
        );
        let vg = t_ellipsis(
            painter,
            value,
            font_semibold(18.0),
            p.text,
            cell_w - 24.0,
            24.0,
            -0.18,
        );
        painter.galley(Pos2::new(cell.left() + 12.0, cell.top() + 28.0), vg, p.text);
    }

    range_target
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

impl DeryxenApp {
    pub(crate) fn battery_screen_ui(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let p = self.palette.clone();
        let c = BatteryColors::new(&p);
        let avail = ui.available_width();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let (from_ts, to_ts) = match (self.chart_points.first(), self.chart_points.last()) {
            (Some(first), Some(last)) => (first.start_ts, last.end_ts),
            _ => {
                let from = self.chart_range.from_ts(now);
                (from, now)
            }
        };

        let (range_target, page_target) = {
            let view = BatteryView {
                p: &p,
                c,
                bat: &self.battery,
                monitor: self.settings.battery.monitor,
                sample_seconds: self.settings.battery.sample_seconds as i64,
                samples: &self.chart_samples,
                stats: &self.chart_stats,
                range: self.chart_range,
                page: self.battery_samples_page,
                sample_count: self.sample_count,
                monitoring_started_at: self.monitoring_started_at,
                from_ts,
                to_ts,
            };

            let (header_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 80.0), Sense::hover());
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 437.0), Sense::hover());
            ui.add_space(16.0);
            let (hist_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 447.0), Sense::hover());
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
            paint_status_card(ui, painter, &view, left_rect);
            paint_details_card(painter, &view, right_rect);

            let range_target = paint_history_card(ui, painter, &view, hist_rect);
            let page_target = paint_recent_card(ui, painter, &view, recent_rect);
            (range_target, page_target)
        };

        if let Some(range) = range_target {
            self.set_history_range(range);
        }
        if let Some(page) = page_target {
            self.set_battery_samples_page(page);
        }
    }
}
