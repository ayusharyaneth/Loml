//! Digital Wellbeing screen: local screen-time dashboard and tracking settings.
//!
//! The dashboard is painted in screen-local coordinates to match the Deryxen
//! Subframe design: a header with tracking state, four summary cards, a
//! seven-day bar chart with selectable days, a stacked app breakdown, a ranked
//! application table and a summary / help column. Every value comes from the
//! local screen-time database; days without data are shown honestly.

use super::settings::{card, setting_row, setting_toggle, value_text};
use crate::app::{monday_of, DeryxenApp, Screen, SettingsSection};
use crate::platform;
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate};
use deryxen_core::format;
use deryxen_core::history::AppUsageRow;
use deryxen_core::settings::process_key;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Id, Key, Layout, Painter, Pos2, Rect, Sense,
    Shape, Stroke, StrokeKind, Ui, Vec2,
};
use std::sync::Arc;
use std::time::Instant;

const CARD_PAD_X: f32 = 20.0;
const CARD_PAD_Y: f32 = 16.0;
const CARD_GAP: f32 = 16.0;
/// Rows shown in the Top applications table before expanding.
const TOP_APPS_COLLAPSED: usize = 6;

/// Soft ink used for secondary icons and labels in the dark design.
const SOFT_INK: Color32 = Color32::from_rgb(197, 202, 208);
/// Neutral grey used for "no data" bars.
const ZERO_BAR: Color32 = Color32::from_rgb(92, 100, 108);
/// Dashed outline for days that have not happened yet.
const FUTURE_BAR: Color32 = Color32::from_rgb(61, 67, 74);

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

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

/// Subtle white (dark theme) or black (light theme) tint over the card surface.
/// Returns an opaque colour so overlays never accumulate alpha banding.
fn ink(p: &Palette, a: u8) -> Color32 {
    let t = a as f32 / 255.0;
    if p.is_dark {
        widgets::blend(p.surface, Color32::WHITE, t)
    } else {
        widgets::blend(p.surface, Color32::BLACK, t)
    }
}

fn soft_ink(p: &Palette) -> Color32 {
    if p.is_dark {
        SOFT_INK
    } else {
        p.text_muted
    }
}

fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    if day == today {
        format!("Today · {}", day.format("%a %d %b"))
    } else {
        day.format("%a %d %b").to_string()
    }
}

fn percent_text(part: i64, total: i64) -> String {
    if total <= 0 {
        return "0%".to_string();
    }
    let pct = (part.max(0) as f64 / total as f64 * 100.0).clamp(0.0, 100.0);
    if pct >= 10.0 {
        format!("{pct:.0}%")
    } else {
        format!("{pct:.1}%")
    }
}

fn week_range_text(start: NaiveDate) -> String {
    let end = start + ChronoDuration::days(6);
    if start.year() != end.year() {
        format!(
            "{} {} {} – {} {} {}",
            start.day(),
            start.format("%b"),
            start.year(),
            end.day(),
            end.format("%b"),
            end.year()
        )
    } else if start.month() != end.month() {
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
            "{} – {} {} {}",
            start.day(),
            end.day(),
            end.format("%b"),
            end.year()
        )
    }
}

fn stat_week_text(start: NaiveDate) -> String {
    let end = start + ChronoDuration::days(6);
    format!(
        "{} {} – {} {}",
        start.day(),
        start.format("%b"),
        end.day(),
        end.format("%b")
    )
}

fn week_of_text(start: NaiveDate) -> String {
    let end = start + ChronoDuration::days(6);
    if start.month() != end.month() {
        format!(
            "Week of {} {} – {} {}",
            start.day(),
            start.format("%b"),
            end.day(),
            end.format("%b")
        )
    } else {
        format!(
            "Week of {} – {} {}",
            start.day(),
            end.day(),
            end.format("%b")
        )
    }
}

fn legend_color(index: usize, p: &Palette) -> Color32 {
    match index % 7 {
        0 => p.accent,
        1 => p.info,
        2 => p.success,
        3 => p.warning,
        4 => p.danger,
        5 => p.text_faint,
        _ => p.accent_hover,
    }
}

fn app_tile(index: usize, p: &Palette) -> Color32 {
    if p.is_dark {
        match index {
            0 => Color32::from_rgb(14, 53, 64),
            1 => Color32::from_rgb(26, 45, 74),
            2 => Color32::from_rgb(20, 53, 36),
            3 => Color32::from_rgb(61, 46, 16),
            4 => Color32::from_rgb(67, 26, 28),
            _ => p.surface_alt,
        }
    } else {
        match index {
            0 => p.accent_soft,
            1 => p.info_soft,
            2 => p.success_soft,
            3 => p.warning_soft,
            4 => p.danger_soft,
            _ => p.surface_alt,
        }
    }
}

// ---------------------------------------------------------------------------
// Interaction primitives
// ---------------------------------------------------------------------------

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
        ctx.animate_bool_with_time(id, on, MOTION_FAST)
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

fn paint_card_box(painter: &Painter, p: &Palette, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), p.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
}

fn dashed_hline(painter: &Painter, y: f32, x0: f32, x1: f32, color: Color32) {
    let mut x = x0;
    while x < x1 {
        let end = (x + 4.0).min(x1);
        painter.line_segment(
            [Pos2::new(x, y), Pos2::new(end, y)],
            Stroke::new(1.0_f32, color),
        );
        x += 8.0;
    }
}

fn dashed_path(
    painter: &Painter,
    points: &[Pos2],
    color: Color32,
    dash: f32,
    gap: f32,
    width: f32,
) {
    let mut drawing = true;
    let mut left = dash;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let seg = (b - a).length();
        if seg <= f32::EPSILON {
            continue;
        }
        let dir = (b - a) / seg;
        let mut travelled = 0.0f32;
        while travelled < seg {
            let step = left.min(seg - travelled);
            if drawing {
                painter.line_segment(
                    [
                        Pos2::new(a.x + dir.x * travelled, a.y + dir.y * travelled),
                        Pos2::new(
                            a.x + dir.x * (travelled + step),
                            a.y + dir.y * (travelled + step),
                        ),
                    ],
                    Stroke::new(width, color),
                );
            }
            travelled += step;
            left -= step;
            if left <= 0.0001 {
                drawing = !drawing;
                left = if drawing { dash } else { gap };
            }
        }
    }
}

/// Vertical gradient with rounded top corners.
fn vgrad_rounded_top(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    if rect.height() <= 0.5 || rect.width() <= 0.5 {
        return;
    }
    let radius = 6.0f32.min(rect.width() / 2.0).min(rect.height());
    let steps = (rect.height() / 2.0).ceil().max(1.0) as i32;
    let h = rect.height() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let y0 = rect.top() + i as f32 * h;
        let dy = y0 + h - rect.top();
        let inset = if dy < radius {
            radius - (radius * radius - (radius - dy).max(0.0).powi(2)).sqrt()
        } else {
            0.0
        };
        let color = lerp(top, bottom, t);
        let strip = Rect::from_min_max(
            Pos2::new(rect.left() + inset, y0),
            Pos2::new(rect.right() - inset, y0 + h + 0.4),
        );
        painter.rect_filled(strip, CornerRadius::same(0), color);
    }
}

/// Horizontal gradient with rounded corners.
fn hgrad_rounded(painter: &Painter, rect: Rect, left: Color32, right: Color32, radius: f32) {
    if rect.height() <= 0.5 || rect.width() <= 0.5 {
        return;
    }
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let steps = (rect.width() / 4.0).ceil().max(1.0) as i32;
    let w = rect.width() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let x0 = rect.left() + i as f32 * w;
        let dl = (x0 + w - rect.left()).min(radius);
        let dr = (rect.right() - x0).min(radius);
        let inset = |d: f32| {
            if d < radius {
                radius - (radius * radius - (radius - d).max(0.0).powi(2)).sqrt()
            } else {
                0.0
            }
        };
        let inset_y = inset(dl).max(inset(dr));
        let strip = Rect::from_min_max(
            Pos2::new(x0, rect.top() + inset_y),
            Pos2::new(x0 + w + 0.4, rect.bottom() - inset_y),
        );
        painter.rect_filled(strip, CornerRadius::same(0), lerp(left, right, t));
    }
}

// ---------------------------------------------------------------------------
// View snapshot
// ---------------------------------------------------------------------------

struct WbView<'a> {
    p: &'a Palette,
    today: NaiveDate,
    selected: NaiveDate,
    week_start: NaiveDate,
    tracking: bool,
    week: &'a [(NaiveDate, i64)],
    apps: &'a [AppUsageRow],
    icons: &'a [Option<egui::TextureHandle>],
}

impl WbView<'_> {
    fn week_total(&self) -> i64 {
        self.week.iter().map(|(_, ms)| *ms).sum()
    }

    fn active_days(&self) -> usize {
        self.week.iter().filter(|(_, ms)| *ms > 0).count()
    }

    fn selected_total(&self) -> i64 {
        self.apps.iter().map(|a| a.duration_ms).sum()
    }

    fn average(&self) -> Option<i64> {
        let days = self.active_days();
        (days > 0).then(|| self.week_total() / days as i64)
    }

    fn max_day(&self) -> i64 {
        self.week.iter().map(|(_, ms)| *ms).max().unwrap_or(0)
    }

    fn best_day(&self) -> Option<(NaiveDate, i64)> {
        self.week
            .iter()
            .copied()
            .max_by_key(|(_, ms)| *ms)
            .filter(|(_, ms)| *ms > 0)
    }
}

// ---------------------------------------------------------------------------
// Painted controls
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn paint_secondary_button(
    painter: &Painter,
    p: &Palette,
    rect: Rect,
    text: &str,
    icon: Icon,
    hovered: bool,
    focused: bool,
    enabled: bool,
) {
    let radius = CornerRadius::same(RADIUS_SM);
    let fill = if !enabled {
        alpha(p.surface_alt, 128)
    } else if hovered {
        p.surface_hover
    } else {
        p.surface_alt
    };
    let border = if enabled {
        p.border_strong
    } else {
        alpha(p.border_strong, 120)
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let text_color = if enabled { p.text } else { alpha(p.text, 96) };
    let icon_color = if enabled {
        soft_ink(p)
    } else {
        alpha(soft_ink(p), 96)
    };
    let g = t_line(painter, text, font_medium(14.0), text_color, 20.0, 0.0);
    let content_w = 14.0 + 8.0 + g.size().x;
    let start_x = rect.center().x - content_w / 2.0;
    let icon_rect =
        Rect::from_min_size(Pos2::new(start_x, rect.center().y - 7.0), Vec2::splat(14.0));
    widgets::paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, icon_color);
    painter.galley(
        Pos2::new(start_x + 22.0, rect.center().y - g.size().y / 2.0),
        g,
        text_color,
    );
    if focused && enabled {
        focus_ring(painter, rect, p, RADIUS_SM);
    }
}

fn secondary_button_width(painter: &Painter, text: &str) -> f32 {
    let g = t_line(painter, text, font_medium(14.0), Color32::WHITE, 20.0, 0.0);
    32.0 + 14.0 + 8.0 + g.size().x
}

fn paint_chevron(painter: &Painter, rect: Rect, color: Color32, direction: ChevronDir) {
    let w = rect.width();
    let stroke = Stroke::new(1.4_f32, color);
    let pts = match direction {
        ChevronDir::Left => vec![
            Pos2::new(rect.left() + w * 0.62, rect.top() + w * 0.22),
            Pos2::new(rect.left() + w * 0.36, rect.center().y),
            Pos2::new(rect.left() + w * 0.62, rect.bottom() - w * 0.22),
        ],
        ChevronDir::Right => vec![
            Pos2::new(rect.left() + w * 0.38, rect.top() + w * 0.22),
            Pos2::new(rect.left() + w * 0.64, rect.center().y),
            Pos2::new(rect.left() + w * 0.38, rect.bottom() - w * 0.22),
        ],
    };
    painter.add(Shape::line(pts, stroke));
}

#[derive(Clone, Copy)]
enum ChevronDir {
    Left,
    Right,
}

fn paint_nav_icon_button(
    ui: &Ui,
    painter: &Painter,
    p: &Palette,
    rect: Rect,
    id: Id,
    dir: ChevronDir,
    enabled: bool,
) -> bool {
    let (response, activated) = interactive(ui, rect, id, enabled);
    let hover = anim_bool(ui.ctx(), id.with("hover"), enabled && response.hovered());
    let radius = CornerRadius::same(RADIUS_SM);
    let fill = if !enabled {
        alpha(p.surface_alt, 110)
    } else if hover > 0.5 {
        p.surface_hover
    } else {
        p.surface_alt
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(
            1.0_f32,
            alpha(p.border_strong, if enabled { 255 } else { 110 }),
        ),
        StrokeKind::Inside,
    );
    let color = if enabled {
        soft_ink(p)
    } else {
        alpha(soft_ink(p), 90)
    };
    paint_chevron(
        painter,
        Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
        color,
        dir,
    );
    if response.has_focus() && enabled {
        focus_ring(painter, rect, p, RADIUS_SM);
    }
    activated
}

fn paint_chip(painter: &Painter, p: &Palette, rect: Rect, text: &str, icon: Icon, color: Color32) {
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    painter.rect_filled(rect, radius, p.surface);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, p.border_strong),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.center().y - 6.0),
        Vec2::splat(12.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, icon, p.text_muted);
    let g = t_line(painter, text, font_medium(12.0), color, 16.0, 0.0);
    painter.galley(
        Pos2::new(rect.left() + 28.0, rect.center().y - g.size().y / 2.0),
        g,
        color,
    );
}

fn chip_width(painter: &Painter, text: &str) -> f32 {
    let g = t_line(painter, text, font_medium(12.0), Color32::WHITE, 16.0, 0.0);
    20.0 + 12.0 + 6.0 + g.size().x
}

fn paint_tracking_pill(painter: &Painter, p: &Palette, rect: Rect, tracking: bool) {
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    let (fill, border, icon_color, text_color, text) = if tracking {
        (
            p.accent_soft,
            p.brand_border,
            p.accent,
            p.accent_hover,
            "Tracking on",
        )
    } else {
        (
            p.surface_alt,
            p.border_strong,
            p.text_faint,
            p.text_muted,
            "Tracking paused",
        )
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.center().y - 6.0),
        Vec2::splat(12.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Activity, icon_color);
    let g = t_line(painter, text, font_medium(12.0), text_color, 16.0, 0.0);
    painter.galley(
        Pos2::new(rect.left() + 28.0, rect.center().y - g.size().y / 2.0),
        g,
        text_color,
    );
}

fn tracking_pill_width(painter: &Painter, tracking: bool) -> f32 {
    let text = if tracking {
        "Tracking on"
    } else {
        "Tracking paused"
    };
    let g = t_line(painter, text, font_medium(12.0), Color32::WHITE, 16.0, 0.0);
    28.0 + 6.0 + g.size().x + 10.0
}

fn paint_section_header(
    painter: &Painter,
    p: &Palette,
    rect: Rect,
    icon: Icon,
    title: &str,
    subtitle: Option<&str>,
    right_w: f32,
) {
    let icon_rect =
        Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, icon, p.text_faint);
    let text_w = (rect.width() - 28.0 - right_w - 12.0).max(40.0);
    let title_g = t_ellipsis(
        painter,
        title,
        font_semibold(15.0),
        p.text,
        text_w,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(rect.left() + 28.0, rect.top()), title_g, p.text);
    if let Some(sub) = subtitle {
        let sub_g = t_ellipsis(
            painter,
            sub,
            font_regular(12.0),
            p.text_muted,
            text_w,
            16.0,
            0.0,
        );
        painter.galley(
            Pos2::new(rect.left() + 28.0, rect.top() + 20.0),
            sub_g,
            p.text_muted,
        );
    }
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum WbAction {
    Day(NaiveDate),
    Week(NaiveDate),
    Today,
    OpenAllApps,
    OpenSettings,
    EnableTracking,
}

// ---------------------------------------------------------------------------
// Header
// ---------------------------------------------------------------------------

fn paint_header(ui: &Ui, view: &WbView, rect: Rect) -> Option<WbAction> {
    let p = view.p;
    let painter = ui.painter();
    let block_bottom = rect.top() + 56.0;

    let settings_text = "Tracking settings";
    let settings_w = secondary_button_width(painter, settings_text);
    let settings_rect = Rect::from_min_size(
        Pos2::new(rect.right() - settings_w, block_bottom - 36.0),
        Vec2::new(settings_w, 36.0),
    );
    let pill_w = tracking_pill_width(painter, view.tracking);
    let pill_rect = Rect::from_min_size(
        Pos2::new(
            settings_rect.left() - 8.0 - pill_w,
            block_bottom - 36.0 + (36.0 - 28.0) / 2.0,
        ),
        Vec2::new(pill_w, 28.0),
    );

    let actions_left = pill_rect.left();
    let text_w = (actions_left - rect.left() - 24.0).max(80.0);

    let title = t_ellipsis(
        painter,
        "Digital Wellbeing",
        font_semibold(24.0),
        p.text,
        text_w,
        32.0,
        -0.48,
    );
    painter.galley(rect.min, title, p.text);
    let sub = t_ellipsis(
        painter,
        Screen::Wellbeing.subtitle(),
        font_regular(14.0),
        p.text_muted,
        text_w,
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(rect.left(), rect.top() + 36.0), sub, p.text_muted);

    paint_tracking_pill(painter, p, pill_rect, view.tracking);

    let (response, activated) = interactive(ui, settings_rect, Id::new("wb-header-settings"), true);
    paint_secondary_button(
        painter,
        p,
        settings_rect,
        settings_text,
        Icon::Gear,
        response.hovered(),
        response.has_focus(),
        true,
    );
    if activated {
        return Some(WbAction::OpenSettings);
    }
    None
}

// ---------------------------------------------------------------------------
// Summary cards
// ---------------------------------------------------------------------------

fn paint_stat_card(
    painter: &Painter,
    p: &Palette,
    rect: Rect,
    title: &str,
    value: &str,
    sub: &str,
    value_color: Color32,
) {
    paint_card_box(painter, p, rect);
    let left = rect.left() + CARD_PAD_X;
    let top = rect.top() + CARD_PAD_Y;
    let max_w = (rect.width() - CARD_PAD_X * 2.0).max(50.0);
    let title_g = t_line(painter, title, font_regular(12.0), p.text_muted, 16.0, 0.0);
    painter.galley(Pos2::new(left, top), title_g, p.text_muted);
    let value_g = t_ellipsis(
        painter,
        value,
        font_semibold(34.0),
        value_color,
        max_w,
        40.0,
        -1.02,
    );
    painter.galley(Pos2::new(left, top + 20.0), value_g, value_color);
    let sub_g = t_ellipsis(
        painter,
        sub,
        font_regular(12.0),
        p.text_muted,
        max_w,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(left, top + 64.0), sub_g, p.text_muted);
}

fn paint_stats(painter: &Painter, view: &WbView, rect: Rect) {
    let gap = 16.0;
    let card_w = ((rect.width() - gap * 3.0) / 4.0).max(120.0);
    let selected_total = view.selected_total();
    let week_total = view.week_total();
    let active = view.active_days();
    let avg = view.average();
    let top_app = view.apps.first();
    let top_name = top_app
        .map(|a| a.app_name.clone())
        .unwrap_or_else(|| "—".to_string());
    let top_sub = top_app
        .map(|a| {
            format!(
                "{} · {} of {}",
                format::screen_time(a.duration_ms),
                percent_text(a.duration_ms, selected_total),
                if view.selected == view.today {
                    "today"
                } else {
                    "the day"
                }
            )
        })
        .unwrap_or_else(|| "No usage recorded".to_string());
    let avg_sub = if active > 0 {
        format!(
            "{} active day{} this week",
            active,
            if active == 1 { "" } else { "s" }
        )
    } else {
        "No active days this week".to_string()
    };

    let cards = [
        (
            "Screen time",
            format::screen_time(selected_total),
            day_label(view.selected, view.today),
            view.p.text,
        ),
        (
            "Daily average",
            avg.map(format::screen_time)
                .unwrap_or_else(|| "—".to_string()),
            avg_sub,
            view.p.text,
        ),
        (
            "This week",
            format::screen_time(week_total),
            stat_week_text(view.week_start),
            view.p.text,
        ),
        (
            "Most used app",
            top_name,
            top_sub,
            if top_app.is_some() {
                view.p.accent
            } else {
                view.p.text
            },
        ),
    ];

    for (i, (title, value, sub, color)) in cards.iter().enumerate() {
        let card = Rect::from_min_size(
            Pos2::new(rect.left() + i as f32 * (card_w + gap), rect.top()),
            Vec2::new(card_w, rect.height()),
        );
        paint_stat_card(painter, view.p, card, title, value, sub, *color);
    }
}

// ---------------------------------------------------------------------------
// Paused notice
// ---------------------------------------------------------------------------

fn paint_paused_notice(ui: &Ui, p: &Palette, rect: Rect) -> Option<WbAction> {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_MD), p.surface);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let painter = ui.painter();
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 16.0, rect.center().y - 9.0),
        Vec2::splat(18.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Info, p.warning);
    let button_w = 132.0;
    let button_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 16.0 - button_w, rect.center().y - 16.0),
        Vec2::new(button_w, 32.0),
    );
    let text_left = rect.left() + 44.0;
    let max_w = (button_rect.left() - text_left - 16.0).max(80.0);
    let title = t_line(
        painter,
        "Screen-time tracking is paused",
        font_medium(14.0),
        p.text,
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(text_left, rect.center().y - 14.0), title, p.text);
    let sub = t_ellipsis(
        painter,
        "Deryxen is not recording new app usage. Existing history stays available.",
        font_regular(12.0),
        p.text_muted,
        max_w,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(text_left, rect.center().y + 4.0),
        sub,
        p.text_muted,
    );

    let (response, activated) = interactive(ui, button_rect, Id::new("wb-enable"), true);
    paint_secondary_button(
        painter,
        p,
        button_rect,
        "Enable tracking",
        Icon::Activity,
        response.hovered(),
        response.has_focus(),
        true,
    );
    if activated {
        return Some(WbAction::EnableTracking);
    }
    None
}

// ---------------------------------------------------------------------------
// Weekly chart
// ---------------------------------------------------------------------------

fn axis_label(ms: i64) -> String {
    let mins = ms / 60_000;
    if mins <= 0 {
        "0m".to_string()
    } else if mins < 60 {
        format!("{mins}m")
    } else {
        let h = mins / 60;
        let m = mins % 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    }
}

/// Round the maximum day up to a calm axis maximum.
fn nice_max(max_ms: i64) -> i64 {
    let minutes = max_ms as f64 / 60_000.0;
    let target = minutes * 1.25;
    const STEPS: [f64; 10] = [
        30.0, 60.0, 90.0, 120.0, 180.0, 240.0, 360.0, 480.0, 720.0, 1440.0,
    ];
    for step in STEPS {
        if step >= target {
            return (step * 60_000.0) as i64;
        }
    }
    let hours = (target / 60.0).ceil();
    (hours * 3_600_000.0) as i64
}

fn day_date_text(day: NaiveDate, today: NaiveDate) -> String {
    let base = day.format("%d %b").to_string();
    if day > today {
        format!("{} · no data yet", base)
    } else {
        base
    }
}

fn measure_labels_h(painter: &Painter, view: &WbView, col_w: f32) -> f32 {
    let mut date_h = 16.0f32;
    for (day, _) in view.week {
        let text = day_date_text(*day, view.today);
        let g = t_wrap(
            painter,
            &text,
            font_regular(12.0),
            view.p.text_muted,
            (col_w - 4.0).max(20.0),
            16.0,
            0.0,
        );
        date_h = date_h.max(g.size().y);
    }
    16.0 + date_h
}

fn chart_card_height(labels_h: f32) -> f32 {
    16.0 + 36.0 + 16.0 + 200.0 + 12.0 + labels_h + 16.0
}

fn paint_chart(ui: &Ui, view: &WbView, card: Rect, labels_h: f32) -> Option<WbAction> {
    let p = view.p;
    let painter = ui.painter();
    paint_card_box(painter, p, card);
    let inner_left = card.left() + CARD_PAD_X;
    let inner_right = card.right() - CARD_PAD_X;
    let inner_w = (inner_right - inner_left).max(120.0);
    let header_top = card.top() + CARD_PAD_Y;

    // -- header controls ---------------------------------------------------
    let next_rect = Rect::from_min_size(
        Pos2::new(inner_right - 32.0, header_top + 2.0),
        Vec2::splat(32.0),
    );
    let can_next = view.week_start + ChronoDuration::days(7) <= monday_of(view.today);
    let range_text = week_range_text(view.week_start);
    let range_g = t_line(painter, &range_text, font_medium(14.0), p.text, 20.0, 0.0);
    let range_rect = Rect::from_min_size(
        Pos2::new(next_rect.left() - 8.0 - range_g.size().x, header_top + 8.0),
        Vec2::new(range_g.size().x, 20.0),
    );
    let prev_rect = Rect::from_min_size(
        Pos2::new(range_rect.left() - 8.0 - 32.0, header_top + 2.0),
        Vec2::splat(32.0),
    );
    let show_today = view.week_start != monday_of(view.today) && inner_w > 620.0;
    let today_w = t_line(painter, "Today", font_medium(13.0), p.text, 20.0, 0.0)
        .size()
        .x
        + 20.0;
    let today_rect = Rect::from_min_size(
        Pos2::new(prev_rect.left() - 8.0 - today_w, header_top + 4.0),
        Vec2::new(today_w, 28.0),
    );

    let text_right = if show_today {
        today_rect.left() - 12.0
    } else {
        prev_rect.left() - 12.0
    };
    let text_w = (text_right - inner_left - 28.0).max(60.0);
    let title_g = t_ellipsis(
        painter,
        "Screen time this week",
        font_semibold(15.0),
        p.text,
        text_w,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub_g = t_ellipsis(
        painter,
        "Monday to Sunday · click a day to see its apps and totals.",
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
    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Activity, p.text_faint);

    painter.galley(
        Pos2::new(range_rect.left(), range_rect.top()),
        range_g,
        p.text,
    );

    let mut action: Option<WbAction> = None;
    if paint_nav_icon_button(
        ui,
        painter,
        p,
        next_rect,
        Id::new("wb-next-week"),
        ChevronDir::Right,
        can_next,
    ) {
        action = Some(WbAction::Week(view.week_start + ChronoDuration::days(7)));
    }
    if paint_nav_icon_button(
        ui,
        painter,
        p,
        prev_rect,
        Id::new("wb-prev-week"),
        ChevronDir::Left,
        true,
    ) {
        action = Some(WbAction::Week(view.week_start - ChronoDuration::days(7)));
    }
    if show_today {
        let (response, activated) = interactive(ui, today_rect, Id::new("wb-today"), true);
        let hover = anim_bool(ui.ctx(), Id::new("wb-today-hover"), response.hovered());
        let radius = CornerRadius::same(RADIUS_SM);
        painter.rect_filled(
            today_rect,
            radius,
            alpha(p.surface_alt, (hover * 255.0) as u8),
        );
        painter.rect_stroke(
            today_rect,
            radius,
            Stroke::new(1.0_f32, alpha(p.border_strong, (hover * 255.0) as u8)),
            StrokeKind::Inside,
        );
        let label = t_line(painter, "Today", font_medium(13.0), p.text, 20.0, 0.0);
        paint_centered(
            painter,
            today_rect.center().x,
            today_rect.center().y - 10.0,
            label,
            p.text,
        );
        if response.has_focus() {
            focus_ring(painter, today_rect, p, RADIUS_SM);
        }
        if activated {
            action = Some(WbAction::Today);
        }
    }

    // -- plot --------------------------------------------------------------
    let plot_left = inner_left + 36.0 + 12.0;
    let plot_right = inner_right;
    let plot_w = (plot_right - plot_left).max(80.0);
    let plot_top = header_top + 36.0 + 16.0;
    let bars_bottom = plot_top + 192.0;
    let max_ms = nice_max(view.max_day()) as f32;
    let map_y = |v: f32| bars_bottom - (v / max_ms).clamp(0.0, 1.0) * 184.0;

    let grid_top = plot_top + 8.0;
    let grid_mid = plot_top + 100.0;
    let grid_color = ink(p, 20);
    dashed_hline(painter, grid_top, plot_left, plot_right, grid_color);
    dashed_hline(painter, grid_mid, plot_left, plot_right, grid_color);
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(plot_left, plot_top + 191.0),
            Pos2::new(plot_right, plot_top + 192.0),
        ),
        CornerRadius::same(0),
        p.border_strong,
    );

    let axis_labels = [
        (axis_label(max_ms as i64), grid_top),
        (axis_label(max_ms as i64 / 2), grid_mid),
        ("0m".to_string(), plot_top + 191.0),
    ];
    for (text, y) in axis_labels {
        let g = t_line(painter, &text, font_regular(12.0), p.text_muted, 16.0, 0.0);
        painter.galley(
            Pos2::new(plot_left - 8.0 - g.size().x, y - 8.0),
            g,
            p.text_muted,
        );
    }

    let avg = view.average().unwrap_or(0);
    if avg > 0 {
        let avg_y = map_y(avg as f32);
        dashed_hline(painter, avg_y, plot_left, plot_right, p.text_faint);
        let text = format!("Avg {}", format::screen_time(avg));
        let g = t_line(painter, &text, font_regular(12.0), soft_ink(p), 16.0, 0.0);
        let label_w = g.size().x + 8.0;
        let label_rect = Rect::from_min_size(
            Pos2::new(plot_right - label_w, avg_y - 3.0 - 16.0),
            Vec2::new(label_w, 16.0),
        );
        painter.rect_filled(label_rect, CornerRadius::same(4), p.surface);
        painter.galley(
            Pos2::new(label_rect.left() + 4.0, label_rect.top()),
            g,
            soft_ink(p),
        );
    }

    // -- day columns -------------------------------------------------------
    let gap = 12.0;
    let col_w = ((plot_w - gap * 6.0) / 7.0).max(20.0);
    let labels_top = plot_top + 200.0 + 12.0;
    let selected_total = view.selected_total();
    let mut tooltip: Option<(Rect, String, i64, usize)> = None;

    for (i, (day, ms)) in view.week.iter().enumerate() {
        let col_rect = Rect::from_min_size(
            Pos2::new(plot_left + i as f32 * (col_w + gap), plot_top),
            Vec2::new(col_w, 192.0 + 12.0 + labels_h),
        );
        let id = Id::new(("wb-day", i));
        let (response, activated) = interactive(ui, col_rect, id, true);
        let hover = anim_bool(ui.ctx(), id.with("hover"), response.hovered());
        let is_selected = *day == view.selected;
        let is_future = *day > view.today;

        if is_selected {
            painter.rect_filled(
                Rect::from_min_size(col_rect.min, Vec2::new(col_w, 192.0)),
                CornerRadius::same(RADIUS_MD),
                ink(p, 8),
            );
        } else if hover > 0.01 {
            painter.rect_filled(
                Rect::from_min_size(col_rect.min, Vec2::new(col_w, 192.0)),
                CornerRadius::same(RADIUS_MD),
                ink(p, (5.0 * hover) as u8),
            );
        }
        if response.has_focus() {
            focus_ring(
                painter,
                Rect::from_min_size(col_rect.min, Vec2::new(col_w, 192.0)),
                p,
                RADIUS_MD,
            );
        }

        let bar_w = 40.0f32.min((col_w - 8.0).max(12.0));
        let bar_x = col_rect.center().x - bar_w / 2.0;
        let value = *ms as f32;
        let bar_top = map_y(value);
        if is_future {
            let r = Rect::from_min_max(
                Pos2::new(bar_x, bars_bottom - 24.0),
                Pos2::new(bar_x + bar_w, bars_bottom),
            );
            let r = r.shrink(0.5);
            let rad = 6.0;
            let outline = vec![
                Pos2::new(r.left(), r.bottom()),
                Pos2::new(r.left(), r.top() + rad),
                Pos2::new(r.left() + rad * 0.3, r.top() + rad * 0.08),
                Pos2::new(r.left() + rad, r.top()),
                Pos2::new(r.right() - rad, r.top()),
                Pos2::new(r.right() - rad * 0.3, r.top() + rad * 0.08),
                Pos2::new(r.right(), r.top() + rad),
                Pos2::new(r.right(), r.bottom()),
            ];
            dashed_path(painter, &outline, FUTURE_BAR, 4.0, 3.0, 1.0);
        } else if *ms <= 0 {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(bar_x, bars_bottom - 2.0), Vec2::new(bar_w, 2.0)),
                CornerRadius::same(1),
                ZERO_BAR,
            );
        } else if is_selected {
            let h = (bars_bottom - bar_top).max(2.0);
            let r = Rect::from_min_size(Pos2::new(bar_x, bars_bottom - h), Vec2::new(bar_w, h));
            let bottom = widgets::blend(p.surface, Color32::from_rgb(31, 155, 191), 52.0 / 255.0);
            vgrad_rounded_top(painter, r, p.accent, bottom);
            if selected_total > 0 {
                tooltip = Some((
                    col_rect,
                    day.format("%a %d %b").to_string(),
                    selected_total,
                    view.apps.len(),
                ));
            }
        } else {
            let h = (bars_bottom - bar_top).max(2.0);
            let r = Rect::from_min_size(Pos2::new(bar_x, bars_bottom - h), Vec2::new(bar_w, h));
            let top = widgets::blend(p.surface, p.accent, 90.0 / 255.0);
            let bottom = widgets::blend(p.surface, p.accent, 20.0 / 255.0);
            vgrad_rounded_top(painter, r, top, bottom);
            let cap = Rect::from_min_max(
                Pos2::new(bar_x + 3.0, bars_bottom - h),
                Pos2::new(bar_x + bar_w - 3.0, bars_bottom - h + 2.0),
            );
            painter.rect_filled(
                cap,
                CornerRadius::same(0),
                widgets::blend(p.surface, p.accent, 150.0 / 255.0),
            );
        }

        if activated {
            action = Some(WbAction::Day(*day));
        }

        // Axis labels under the plot.
        let weekday = if *day == view.today {
            format!("{} · Today", day.format("%a"))
        } else {
            day.format("%a").to_string()
        };
        let weekday_color = if is_selected {
            p.accent
        } else if *day == view.today {
            p.accent_text
        } else if is_future {
            p.text_muted
        } else {
            soft_ink(p)
        };
        let wd_g = t_line(
            painter,
            &weekday,
            font_medium(12.0),
            weekday_color,
            16.0,
            0.0,
        );
        paint_centered(
            painter,
            col_rect.center().x,
            labels_top,
            wd_g,
            weekday_color,
        );

        let date_text = day_date_text(*day, view.today);
        let date_color = if is_selected {
            p.accent_text
        } else {
            p.text_muted
        };
        let date_g = t_wrap(
            painter,
            &date_text,
            font_regular(12.0),
            date_color,
            (col_w - 2.0).max(20.0),
            16.0,
            0.0,
        );
        paint_centered(
            painter,
            col_rect.center().x,
            labels_top + 16.0,
            date_g,
            date_color,
        );
    }

    if let Some((col_rect, date, total, apps)) = tooltip {
        let p = view.p;
        let date_g = t_line(painter, &date, font_regular(12.0), p.text_muted, 16.0, 0.0);
        let total_g = t_line(
            painter,
            &format::screen_time(total),
            font_mono_medium(13.0),
            p.text,
            20.0,
            0.0,
        );
        let apps_g = t_line(
            painter,
            &format!("{} apps", apps),
            font_regular(12.0),
            p.text_muted,
            16.0,
            0.0,
        );
        let content_w = date_g.size().x.max(total_g.size().x).max(apps_g.size().x);
        let box_w = content_w + 20.0;
        let box_h = 16.0 + 2.0 + 20.0 + 2.0 + 16.0 + 12.0;
        let mut box_left = col_rect.center().x - box_w / 2.0;
        box_left = box_left.clamp(plot_left + 2.0, plot_right - box_w - 2.0);
        let bottom = bars_bottom - 8.0;
        let box_top = (bottom - box_h).max(plot_top + 2.0);
        let tip = Rect::from_min_size(Pos2::new(box_left, box_top), Vec2::new(box_w, box_h));
        painter.rect_filled(tip, CornerRadius::same(RADIUS_MD), p.surface_alt);
        painter.rect_stroke(
            tip,
            CornerRadius::same(RADIUS_MD),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(tip.left() + 10.0, tip.top() + 6.0),
            date_g,
            p.text_muted,
        );
        painter.galley(
            Pos2::new(tip.left() + 10.0, tip.top() + 24.0),
            total_g,
            p.text,
        );
        painter.galley(
            Pos2::new(tip.left() + 10.0, tip.top() + 46.0),
            apps_g,
            p.text_muted,
        );
    }

    action
}

// ---------------------------------------------------------------------------
// Breakdown
// ---------------------------------------------------------------------------

fn legend_items(view: &WbView) -> Vec<(String, i64, Color32)> {
    let total = view.selected_total();
    let mut items: Vec<(String, i64, Color32)> = Vec::new();
    if total <= 0 {
        return items;
    }
    for (i, app) in view.apps.iter().take(5).enumerate() {
        items.push((
            app.app_name.clone(),
            app.duration_ms,
            legend_color(i, view.p),
        ));
    }
    let top_sum: i64 = view.apps.iter().take(5).map(|a| a.duration_ms).sum();
    let rest = total - top_sum;
    if rest > 0 {
        let rest_count = view.apps.len().saturating_sub(5);
        let name = if rest_count > 0 {
            format!("Other ({} apps)", rest_count)
        } else {
            "Other".to_string()
        };
        items.push((name, rest, view.p.text_faint));
    }
    items
}

fn legend_rows(painter: &Painter, view: &WbView, inner_w: f32) -> usize {
    let items = legend_items(view);
    if items.is_empty() {
        return 0;
    }
    let mut rows = 1usize;
    let mut x = 0.0f32;
    for (name, ms, _) in items {
        let name_w = t_line(
            painter,
            &name,
            font_regular(14.0),
            Color32::WHITE,
            20.0,
            0.0,
        )
        .size()
        .x;
        let pct_w = t_line(
            painter,
            &percent_text(ms, view.selected_total()),
            font_mono(13.0),
            Color32::WHITE,
            20.0,
            0.0,
        )
        .size()
        .x;
        let item_w = 10.0 + 8.0 + name_w + 8.0 + pct_w;
        if x > 0.0 && x + 24.0 + item_w > inner_w {
            rows += 1;
            x = 0.0;
        }
        x += item_w + 24.0;
    }
    rows
}

fn breakdown_card_height(rows: usize) -> f32 {
    if rows == 0 {
        16.0 + 36.0 + 16.0 + 44.0 + 16.0
    } else {
        16.0 + 36.0 + 16.0 + 12.0 + 12.0 + rows as f32 * 20.0 + (rows as f32 - 1.0) * 8.0 + 16.0
    }
}

fn paint_breakdown(painter: &Painter, view: &WbView, card: Rect) {
    let p = view.p;
    paint_card_box(painter, p, card);
    let inner_left = card.left() + CARD_PAD_X;
    let inner_right = card.right() - CARD_PAD_X;
    let inner_w = (inner_right - inner_left).max(80.0);
    let header_top = card.top() + CARD_PAD_Y;
    let items = legend_items(view);
    let selected_total = view.selected_total();

    let title = format!(
        "{} breakdown · {}",
        day_label(view.selected, view.today),
        format::screen_time(selected_total)
    );
    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Clock, p.text_faint);
    let title_g = t_ellipsis(
        painter,
        &title,
        font_semibold(15.0),
        p.text,
        inner_w - 28.0,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub_g = t_ellipsis(
        painter,
        "Share of screen time by app for the selected day.",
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

    let body_top = header_top + 36.0 + 16.0;
    if items.is_empty() {
        let g = t_line(
            painter,
            "No application usage recorded for this day yet.",
            font_regular(14.0),
            p.text_muted,
            20.0,
            0.0,
        );
        painter.galley(Pos2::new(inner_left, body_top + 8.0), g, p.text_muted);
        return;
    }

    // Stacked bar with a 2 px gap between segments.
    let bar_h = 12.0f32;
    let gap = 2.0;
    let usable = (inner_w - gap * (items.len() as f32 - 1.0)).max(10.0);
    let mut x = inner_left;
    for (i, (_, ms, color)) in items.iter().enumerate() {
        let frac = *ms as f32 / selected_total as f32;
        let seg_w = (frac * usable).max(1.0);
        let rect = Rect::from_min_size(Pos2::new(x, body_top), Vec2::new(seg_w, bar_h));
        let radius = CornerRadius {
            nw: if i == 0 { 6 } else { 0 },
            sw: if i == 0 { 6 } else { 0 },
            ne: if i + 1 == items.len() { 6 } else { 0 },
            se: if i + 1 == items.len() { 6 } else { 0 },
        };
        painter.rect_filled(rect, radius, *color);
        x += seg_w + gap;
    }

    let legend_top = body_top + bar_h + 12.0;
    let mut cx = inner_left;
    let mut cy = legend_top;
    for (i, (name, ms, color)) in items.iter().enumerate() {
        let pct = percent_text(*ms, selected_total);
        let name_font = if i == 0 {
            font_medium(14.0)
        } else {
            font_regular(14.0)
        };
        let name_w = t_line(painter, name, name_font.clone(), Color32::WHITE, 20.0, 0.0)
            .size()
            .x;
        let pct_g = t_line(painter, &pct, font_mono(13.0), p.text_muted, 20.0, 0.0);
        let item_w = 10.0 + 8.0 + name_w + 8.0 + pct_g.size().x;
        if cx > inner_left && cx + item_w > inner_right {
            cx = inner_left;
            cy += 20.0 + 8.0;
        }
        let dot = Rect::from_min_size(Pos2::new(cx, cy + 5.0), Vec2::splat(10.0));
        painter.rect_filled(dot, CornerRadius::same(4), *color);
        let name_g = t_line(painter, name, name_font.clone(), p.text, 20.0, 0.0);
        painter.galley(Pos2::new(cx + 18.0, cy), name_g, p.text);
        painter.galley(Pos2::new(cx + 18.0 + name_w + 8.0, cy), pct_g, p.text_muted);
        cx += item_w + 24.0;
    }
}

// ---------------------------------------------------------------------------
// Top applications
// ---------------------------------------------------------------------------

fn paint_layout_grid(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width();
    let stroke = Stroke::new((s * 0.095).clamp(1.4, 2.0), color);
    let gap = s * 0.16;
    let cell = (s - gap) / 2.0;
    for row in 0..2 {
        for col in 0..2 {
            let r = Rect::from_min_size(
                Pos2::new(
                    rect.left() + col as f32 * (cell + gap) + 0.5,
                    rect.top() + row as f32 * (cell + gap) + 0.5,
                ),
                Vec2::splat((cell - 1.0).max(1.0)),
            );
            painter.rect_stroke(r, CornerRadius::same(1), stroke, StrokeKind::Middle);
        }
    }
}

fn app_row_color(index: usize, p: &Palette) -> Color32 {
    match index {
        0 => p.accent,
        1 => p.info,
        2 => p.success,
        3 => p.warning,
        4 => p.danger,
        _ => p.text_faint,
    }
}

fn top_apps_height(visible: usize, has_footer: bool, empty: bool) -> f32 {
    let table_h = if empty {
        72.0
    } else {
        25.0 + 4.0 + visible as f32 * 36.0 + visible.saturating_sub(1) as f32 * 4.0
    };
    let footer_h = if has_footer { 12.0 + 32.0 } else { 0.0 };
    16.0 + 36.0 + 16.0 + table_h + footer_h + 16.0
}

/// Column geometry shared by the inline Top applications table and the
/// All applications popup so both paint identical rows.
struct AppCols {
    content_left: f32,
    content_right: f32,
    mid_left: f32,
    mid_right: f32,
    mid_w: f32,
}

fn app_cols(inner_left: f32, inner_right: f32) -> AppCols {
    let content_left = inner_left + 8.0;
    let content_right = inner_right - 8.0;
    let mid_left = content_left + 20.0 + 12.0;
    let mid_right = content_right - 48.0 - 12.0;
    let mid_w = (mid_right - mid_left).max(60.0);
    AppCols {
        content_left,
        content_right,
        mid_left,
        mid_right,
        mid_w,
    }
}

fn paint_app_table_head(
    painter: &Painter,
    p: &Palette,
    inner_left: f32,
    inner_right: f32,
    cols: &AppCols,
    table_top: f32,
) {
    let head_y = table_top + 1.0;
    let head_font = font_medium(12.0);
    let rank_h = t_line(painter, "#", head_font.clone(), p.text_muted, 16.0, 0.0);
    painter.galley(Pos2::new(cols.content_left, head_y), rank_h, p.text_muted);
    let app_h = t_line(
        painter,
        "Application",
        head_font.clone(),
        p.text_muted,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(cols.mid_left, head_y), app_h, p.text_muted);
    let time_h = t_line(painter, "Time", head_font.clone(), p.text_muted, 16.0, 0.0);
    painter.galley(
        Pos2::new(cols.mid_right - time_h.size().x, head_y),
        time_h,
        p.text_muted,
    );
    let share_h = t_line(painter, "Share", head_font, p.text_muted, 16.0, 0.0);
    painter.galley(
        Pos2::new(cols.content_right - share_h.size().x, head_y),
        share_h,
        p.text_muted,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(inner_left, table_top + 24.0),
            Pos2::new(inner_right, table_top + 25.0),
        ),
        CornerRadius::same(0),
        p.border,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_app_row(
    painter: &Painter,
    view: &WbView,
    cols: &AppCols,
    i: usize,
    row_top: f32,
    top_ms: i64,
    selected_total: i64,
) {
    let p = view.p;
    let app = &view.apps[i];
    let color = app_row_color(i, p);
    let frac = if top_ms > 0 {
        (app.duration_ms as f32 / top_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_w = (frac * cols.mid_w).max(0.0);
    if bar_w > 1.0 {
        let bar_rect =
            Rect::from_min_size(Pos2::new(cols.mid_left, row_top), Vec2::new(bar_w, 36.0));
        let (a0, a1) = if i == 0 { (38, 102) } else { (26, 64) };
        let left_c = widgets::blend(p.surface, color, a0 as f32 / 255.0);
        let right_c = widgets::blend(p.surface, color, a1 as f32 / 255.0);
        hgrad_rounded(painter, bar_rect, left_c, right_c, 6.0);
    }

    // Rank.
    let rank_color = if i == 0 { p.accent } else { p.text_muted };
    let rank = t_line(
        painter,
        &format!("{}", i + 1),
        font_mono(13.0),
        rank_color,
        20.0,
        0.0,
    );
    painter.galley(
        Pos2::new(cols.content_left, row_top + 8.0),
        rank,
        rank_color,
    );

    // App icon tile.
    let tile = Rect::from_min_size(Pos2::new(cols.mid_left, row_top + 6.0), Vec2::splat(24.0));
    let tile_bg = app_tile(i, p);
    painter.rect_filled(tile, CornerRadius::same(6), tile_bg);
    if let Some(Some(texture)) = view.icons.get(i) {
        painter.image(
            texture.id(),
            tile,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let initial = app
            .app_name
            .chars()
            .next()
            .and_then(|c| c.to_uppercase().next())
            .unwrap_or('?');
        let g = t_line(
            painter,
            &initial.to_string(),
            font_semibold(12.0),
            soft_ink(p),
            16.0,
            0.0,
        );
        paint_centered(
            painter,
            tile.center().x,
            tile.center().y - 8.0,
            g,
            soft_ink(p),
        );
    }

    // Name.
    let name_x = cols.mid_left + 24.0 + 10.0;
    let name_max = (cols.mid_right - 8.0 - name_x).max(40.0);
    let name_font = if i == 0 {
        font_medium(14.0)
    } else {
        font_regular(14.0)
    };
    let name_color = p.text;
    let name_g = t_ellipsis(
        painter,
        &app.app_name,
        name_font,
        name_color,
        name_max,
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(name_x, row_top + 8.0), name_g, name_color);

    // Time, right-aligned inside the bar region.
    paint_right(
        painter,
        cols.mid_right - 8.0,
        row_top + 8.0,
        &format::screen_time(app.duration_ms),
        font_mono_medium(13.0),
        p.text,
        20.0,
        90.0,
    );

    // Share, right-aligned in the last column.
    paint_right(
        painter,
        cols.content_right,
        row_top + 10.0,
        &percent_text(app.duration_ms, selected_total),
        font_regular(12.0),
        p.text_muted,
        16.0,
        48.0,
    );
}

fn paint_top_apps(ui: &Ui, view: &WbView, card: Rect) -> Option<WbAction> {
    let p = view.p;
    let painter = ui.painter();
    paint_card_box(painter, p, card);
    let inner_left = card.left() + CARD_PAD_X;
    let inner_right = card.right() - CARD_PAD_X;
    let inner_w = (inner_right - inner_left).max(80.0);
    let header_top = card.top() + CARD_PAD_Y;

    // Header: custom layout-grid icon, title, subtitle and count chip.
    let app_count = view.apps.len();
    let chip_text = format!("{} app{}", app_count, if app_count == 1 { "" } else { "s" });
    let chip_w = chip_width(painter, &chip_text);
    let chip_rect = Rect::from_min_size(
        Pos2::new(inner_right - chip_w, header_top + 6.0),
        Vec2::new(chip_w, 24.0),
    );
    let icon_rect =
        Rect::from_min_size(Pos2::new(inner_left, header_top + 10.0), Vec2::splat(16.0));
    paint_layout_grid(painter, icon_rect, p.text_faint);
    let title_w = (chip_rect.left() - inner_left - 28.0 - 12.0).max(60.0);
    let title_g = t_ellipsis(
        painter,
        "Top applications",
        font_semibold(15.0),
        p.text,
        title_w,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(inner_left + 28.0, header_top), title_g, p.text);
    let sub = format!(
        "{} · sorted by screen time",
        day_label(view.selected, view.today)
    );
    let sub_g = t_ellipsis(
        painter,
        &sub,
        font_regular(12.0),
        p.text_muted,
        title_w,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(inner_left + 28.0, header_top + 20.0),
        sub_g,
        p.text_muted,
    );
    paint_chip(painter, p, chip_rect, &chip_text, Icon::Grid, soft_ink(p));

    // Table header.
    let cols = app_cols(inner_left, inner_right);
    let table_top = header_top + 36.0 + 16.0;
    paint_app_table_head(painter, p, inner_left, inner_right, &cols, table_top);

    let rows_top = table_top + 25.0 + 4.0;
    if view.apps.is_empty() {
        let msg = if view.tracking {
            "No application usage recorded for this day yet."
        } else {
            "Screen-time tracking is paused. Existing history stays available."
        };
        let g = t_line(painter, msg, font_regular(14.0), p.text_muted, 20.0, 0.0);
        painter.galley(
            Pos2::new(cols.content_left, rows_top + 14.0),
            g,
            p.text_muted,
        );
        return None;
    }

    let visible = view.apps.len().min(TOP_APPS_COLLAPSED);
    let top_ms = view.apps.first().map(|a| a.duration_ms).unwrap_or(0);
    let selected_total = view.selected_total();

    for i in 0..visible {
        let row_top = rows_top + i as f32 * 40.0;
        paint_app_row(painter, view, &cols, i, row_top, top_ms, selected_total);
    }

    // Footer: opens the All applications popup when more rows exist.
    let has_footer = view.apps.len() > TOP_APPS_COLLAPSED;
    if has_footer {
        let rows_h = visible as f32 * 36.0 + visible.saturating_sub(1) as f32 * 4.0;
        let footer_rect = Rect::from_min_size(
            Pos2::new(inner_left, rows_top + rows_h + 12.0),
            Vec2::new(inner_w, 32.0),
        );
        let (response, activated) = interactive(ui, footer_rect, Id::new("wb-toggle-apps"), true);
        let hover = anim_bool(
            ui.ctx(),
            Id::new("wb-toggle-apps-hover"),
            response.hovered(),
        );
        if hover > 0.01 {
            painter.rect_filled(
                footer_rect,
                CornerRadius::same(RADIUS_SM),
                ink(p, (hover * 8.0) as u8),
            );
        }
        if response.has_focus() {
            focus_ring(painter, footer_rect, p, RADIUS_SM);
        }
        let label = format!("Show all {} applications", view.apps.len());
        let g = t_line(painter, &label, font_medium(14.0), p.text, 20.0, 0.0);
        let content_w = 14.0 + 8.0 + g.size().x;
        let start_x = footer_rect.center().x - content_w / 2.0;
        let chev_rect = Rect::from_min_size(
            Pos2::new(start_x, footer_rect.center().y - 7.0),
            Vec2::splat(14.0),
        );
        paint_chevron(painter, chev_rect, soft_ink(p), ChevronDir::Right);
        painter.galley(
            Pos2::new(start_x + 22.0, footer_rect.center().y - 10.0),
            g,
            p.text,
        );
        if activated {
            return Some(WbAction::OpenAllApps);
        }
    }

    None
}

// ---------------------------------------------------------------------------
// All applications popup
// ---------------------------------------------------------------------------

const ALL_APPS_MODAL_W: f32 = 560.0;
const ALL_APPS_RADIUS: u8 = 12;
const ALL_APPS_PAD_X: f32 = 24.0;
/// Table header top relative to the modal top.
const ALL_APPS_TABLE_TOP: f32 = 88.0;
/// First row top relative to the modal top.
const ALL_APPS_ROWS_TOP: f32 = 121.0;
const ALL_APPS_ROW_PITCH: f32 = 40.0;
const ALL_APPS_ROW_H: f32 = 36.0;
/// Footer block below the rows: 16 gap, 1 divider, 16 gap, 16 text line, 24 bottom.
const ALL_APPS_FOOTER_H: f32 = 16.0 + 1.0 + 16.0 + 16.0 + 24.0;

fn all_apps_rows_height(count: usize) -> f32 {
    if count == 0 {
        ALL_APPS_ROW_H
    } else {
        (count as f32 - 1.0) * ALL_APPS_ROW_PITCH + ALL_APPS_ROW_H
    }
}

fn paint_all_apps_modal(ctx: &egui::Context, view: &WbView, scroll: &mut f32) -> bool {
    let p = view.p;
    let win = ctx.screen_rect();
    let mut close = ctx.input(|i| i.key_pressed(Key::Escape));

    let app_count = view.apps.len();
    let rows_h = all_apps_rows_height(app_count);
    let desired_h = ALL_APPS_ROWS_TOP + rows_h + ALL_APPS_FOOTER_H;
    let max_h = (win.height() - 40.0).max(300.0);
    let modal_h = desired_h.min(max_h);
    let rows_view_h = (modal_h - ALL_APPS_ROWS_TOP - ALL_APPS_FOOTER_H).max(ALL_APPS_ROW_H);
    let max_scroll = (rows_h - rows_view_h).max(0.0);
    *scroll = scroll.clamp(0.0, max_scroll);

    let modal_w = ALL_APPS_MODAL_W.min((win.width() - 32.0).max(360.0));
    let modal_top = win.top() + ((win.height() - modal_h) * 0.5).max(20.0);
    let modal_rect = Rect::from_min_size(
        Pos2::new(win.center().x - modal_w * 0.5, modal_top),
        Vec2::new(modal_w, modal_h),
    );

    let area = egui::Area::new(Id::new("wb-all-apps-overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(win.min)
        .movable(false)
        .interactable(true)
        .constrain(false);
    area.show(ctx, |ui| {
        let painter = ui.painter().clone();
        let backdrop = ui.interact(win, Id::new("wb-all-apps-backdrop"), Sense::click());
        let _modal_resp = ui.interact(modal_rect, Id::new("wb-all-apps-modal"), Sense::click());

        // Dim the whole window, including the sidebar and top bar.
        painter.rect_filled(win, CornerRadius::same(0), Color32::from_black_alpha(140));
        painter.rect_filled(modal_rect, CornerRadius::same(ALL_APPS_RADIUS), p.surface);
        painter.rect_stroke(
            modal_rect,
            CornerRadius::same(ALL_APPS_RADIUS),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );

        let inner_left = modal_rect.left() + ALL_APPS_PAD_X;
        let inner_right = modal_rect.right() - ALL_APPS_PAD_X;
        let inner_w = (inner_right - inner_left).max(80.0);
        let top = modal_rect.top();

        // Header tile with the layout-grid icon.
        let tile = Rect::from_min_size(Pos2::new(inner_left, top + 24.0), Vec2::splat(40.0));
        painter.rect_filled(tile, CornerRadius::same(RADIUS_MD), p.accent_soft);
        paint_layout_grid(
            &painter,
            Rect::from_center_size(tile.center(), Vec2::splat(16.0)),
            p.accent,
        );

        // Close button pinned to the top-right padding.
        let close_rect =
            Rect::from_min_size(Pos2::new(inner_right - 32.0, top + 24.0), Vec2::splat(32.0));
        let (close_resp, close_activated) =
            interactive(ui, close_rect, Id::new("wb-allapps-close"), true);
        let close_hover = anim_bool(
            ui.ctx(),
            Id::new("wb-allapps-close-hover"),
            close_resp.hovered(),
        );
        if close_hover > 0.01 {
            painter.rect_filled(
                close_rect,
                CornerRadius::same(RADIUS_SM),
                ink(p, (close_hover * 10.0) as u8),
            );
        }
        if close_resp.has_focus() {
            focus_ring(&painter, close_rect, p, RADIUS_SM);
        }
        let close_icon_center = close_rect.center() + Vec2::new(-0.85, 0.95);
        widgets::paint_icon_painter(
            painter.clone(),
            Rect::from_center_size(close_icon_center, Vec2::splat(17.0)),
            Icon::Close,
            lerp(p.text_faint, p.text, close_hover),
        );
        if close_activated {
            close = true;
        }

        // Title and subtitle.
        let text_left = tile.right() + 12.0;
        let text_w = (close_rect.left() - 12.0 - text_left).max(80.0);
        let title_g = t_ellipsis(
            &painter,
            "All applications",
            font_semibold(18.0),
            p.text,
            text_w,
            24.0,
            -0.25,
        );
        painter.galley(Pos2::new(text_left, top + 24.5), title_g, p.text);
        let total = view.selected_total();
        let subtitle = format!(
            "{} · {} across {} app{}",
            day_label(view.selected, view.today),
            format::screen_time(total),
            app_count,
            if app_count == 1 { "" } else { "s" }
        );
        let sub_g = t_ellipsis(
            &painter,
            &subtitle,
            font_regular(13.0),
            p.text_muted,
            text_w,
            18.0,
            0.15,
        );
        painter.galley(Pos2::new(text_left, top + 53.5), sub_g, p.text_muted);

        // Table header.
        let cols = app_cols(inner_left, inner_right);
        let table_top = top + ALL_APPS_TABLE_TOP;
        paint_app_table_head(&painter, p, inner_left, inner_right, &cols, table_top);

        // Scrollable rows list.
        let rows_top = top + ALL_APPS_ROWS_TOP;
        let list_rect = Rect::from_min_max(
            Pos2::new(modal_rect.left() + 8.0, rows_top),
            Pos2::new(modal_rect.right() - 8.0, rows_top + rows_view_h),
        );
        let list_painter = painter.with_clip_rect(list_rect.intersect(win));
        if view.apps.is_empty() {
            let msg = if view.tracking {
                "No application usage recorded for this day yet."
            } else {
                "Screen-time tracking is paused. Existing history stays available."
            };
            let g = t_line(
                &list_painter,
                msg,
                font_regular(14.0),
                p.text_muted,
                20.0,
                0.0,
            );
            list_painter.galley(
                Pos2::new(cols.content_left, rows_top + 8.0),
                g,
                p.text_muted,
            );
        } else {
            let top_ms = view.apps.first().map(|a| a.duration_ms).unwrap_or(0);
            for i in 0..app_count {
                let rel_y = i as f32 * ALL_APPS_ROW_PITCH - *scroll;
                if rel_y + ALL_APPS_ROW_H < 0.0 || rel_y > rows_view_h {
                    continue;
                }
                paint_app_row(
                    &list_painter,
                    view,
                    &cols,
                    i,
                    rows_top + rel_y,
                    top_ms,
                    total,
                );
            }
        }

        // Subtle scrollbar when the list overflows.
        if max_scroll > 0.0 && app_count > 0 {
            let thumb_h = (rows_view_h * rows_view_h / rows_h).clamp(24.0, rows_view_h);
            let thumb_y = rows_top + (rows_view_h - thumb_h) * (*scroll / max_scroll);
            let thumb = Rect::from_min_size(
                Pos2::new(modal_rect.right() - 16.0, thumb_y),
                Vec2::new(4.0, thumb_h),
            );
            painter.rect_filled(thumb, CornerRadius::same(2), p.surface_strong);
        }

        // Wheel scrolling while the pointer is over the modal.
        if max_scroll > 0.0 {
            let pointer_over = ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|pos| modal_rect.contains(pos));
            if pointer_over {
                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                if dy != 0.0 {
                    *scroll = (*scroll - dy).clamp(0.0, max_scroll);
                    ui.ctx().request_repaint();
                }
            }
        }

        // Footer divider and caption.
        let footer_divider_y = rows_top + rows_view_h + 16.0;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(inner_left, footer_divider_y),
                Pos2::new(inner_right, footer_divider_y + 1.0),
            ),
            CornerRadius::same(0),
            p.border,
        );
        let footer_text = format!(
            "Sorted by screen time · {} in total",
            format::screen_time(total)
        );
        let footer_g = t_ellipsis(
            &painter,
            &footer_text,
            font_regular(12.0),
            p.text_muted,
            inner_w,
            16.0,
            0.0,
        );
        painter.galley(
            Pos2::new(inner_left, footer_divider_y + 17.0),
            footer_g,
            p.text_muted,
        );

        // Click on the backdrop (outside the modal) closes the popup.
        if backdrop.clicked() {
            let inside = backdrop
                .interact_pointer_pos()
                .is_some_and(|pos| modal_rect.contains(pos));
            if !inside {
                close = true;
            }
        }
    });
    close
}

// ---------------------------------------------------------------------------
// Summary and how-tracking cards
// ---------------------------------------------------------------------------

fn summary_card_height() -> f32 {
    402.0
}

/// Grey used for the Average bar and non-selected week bars.
fn summary_grey(p: &Palette) -> Color32 {
    if p.is_dark {
        Color32::from_rgb(61, 67, 74)
    } else {
        widgets::blend(p.surface, p.text_muted, 0.30)
    }
}

fn summary_headline(selected: i64, average: Option<i64>) -> String {
    match average {
        Some(avg) => {
            if selected < avg {
                format!("{} below your average", format::screen_time(avg - selected))
            } else if selected > avg {
                format!("{} above your average", format::screen_time(selected - avg))
            } else {
                "Right at your average".to_string()
            }
        }
        None => "No average yet this week".to_string(),
    }
}

/// A comparison row: label on the left, proportional pill bar in the middle,
/// and the value right-aligned.
#[allow(clippy::too_many_arguments)]
fn paint_summary_bar_row(
    painter: &Painter,
    p: &Palette,
    inner_left: f32,
    inner_right: f32,
    inner_w: f32,
    y: f32,
    label: &str,
    value: &str,
    fraction: f32,
    color: Color32,
) {
    let label_g = t_ellipsis(
        painter,
        label,
        font_regular(13.0),
        p.text_muted,
        inner_w * 0.4,
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(inner_left, y), label_g, p.text_muted);
    paint_right(
        painter,
        inner_right,
        y,
        value,
        font_mono_medium(13.0),
        p.text,
        20.0,
        inner_w * 0.4,
    );

    let bar_x = inner_left + inner_w * 0.282;
    let track_w = (inner_w * 0.467).clamp(40.0, 160.0);
    let frac = fraction.clamp(0.0, 1.0);
    if frac > 0.0 {
        let w = (track_w * frac).max(8.0);
        let bar = Rect::from_min_size(Pos2::new(bar_x, y + 6.0), Vec2::new(w.min(track_w), 8.0));
        painter.rect_filled(bar, CornerRadius::same(4), color);
    }
}

fn paint_summary(painter: &Painter, view: &WbView, card: Rect) {
    let p = view.p;
    paint_card_box(painter, p, card);
    let inner_left = card.left() + CARD_PAD_X;
    let inner_right = card.right() - CARD_PAD_X;
    let inner_w = (inner_right - inner_left).max(80.0);
    let header_top = card.top() + CARD_PAD_Y;
    paint_section_header(
        painter,
        p,
        Rect::from_min_size(Pos2::new(inner_left, header_top), Vec2::new(inner_w, 36.0)),
        Icon::Clock,
        "Summary",
        Some("How today compares with your week"),
        0.0,
    );

    let top = card.top();
    let selected_total = view.selected_total();
    let avg = view.average();

    // Accent day label.
    let label_y = top + 68.0;
    let today_label = day_label(view.selected, view.today);
    let label_g = t_line(
        painter,
        &today_label,
        font_medium(12.0),
        p.accent_text,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(inner_left, label_y), label_g, p.accent_text);

    // Comparison headline.
    let headline_y = top + 88.0;
    let headline = summary_headline(selected_total, avg);
    let headline_g = t_ellipsis(
        painter,
        &headline,
        font_semibold(18.0),
        p.text,
        inner_w,
        24.0,
        -0.2,
    );
    painter.galley(Pos2::new(inner_left, headline_y), headline_g, p.text);

    // Today and Average bars.
    let rows_top = top + 123.0;
    let scale = selected_total.max(avg.unwrap_or(0));
    let today_frac = if scale > 0 {
        selected_total as f32 / scale as f32
    } else {
        0.0
    };
    let avg_frac = if scale > 0 {
        avg.unwrap_or(0) as f32 / scale as f32
    } else {
        0.0
    };
    paint_summary_bar_row(
        painter,
        p,
        inner_left,
        inner_right,
        inner_w,
        rows_top,
        "Today",
        &format::screen_time(selected_total),
        today_frac,
        p.accent,
    );
    paint_summary_bar_row(
        painter,
        p,
        inner_left,
        inner_right,
        inner_w,
        rows_top + 28.0,
        "Average",
        &avg.map(format::screen_time)
            .unwrap_or_else(|| "—".to_string()),
        avg_frac,
        summary_grey(p),
    );

    // Divider before the week section.
    let divider = |y: f32| {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(inner_left, y), Pos2::new(inner_right, y + 1.0)),
            CornerRadius::same(0),
            p.border,
        );
    };
    divider(top + 183.0);

    // Week header: range on the left, active days on the right.
    let week_y = top + 195.0;
    let week_g = t_ellipsis(
        painter,
        &week_of_text(view.week_start),
        font_regular(13.0),
        p.text_muted,
        inner_w * 0.55,
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(inner_left, week_y), week_g, p.text_muted);
    paint_right(
        painter,
        inner_right,
        week_y,
        &format!("Active {} of 7 days", view.active_days()),
        font_regular(13.0),
        p.text_muted,
        20.0,
        inner_w * 0.4,
    );

    // Mini week chart: one bar per day, selected day in accent.
    let mini_top = top + 223.0;
    let mini_h = 48.0;
    let baseline = mini_top + mini_h;
    let gap = 8.0_f32;
    let bar_w = ((inner_w - gap * 6.0) / 7.0).max(8.0);
    let max_ms = view.max_day();
    let grey = summary_grey(p);
    let letters = ["M", "T", "W", "T", "F", "S", "S"];
    for (i, (date, ms)) in view.week.iter().enumerate() {
        let col_x = inner_left + i as f32 * (bar_w + gap);
        let is_selected = *date == view.selected;
        let is_future = *date > view.today;
        if is_future {
            // Dashed line for days that have not happened yet.
            let dash_w = 4.0_f32;
            let dash_gap = 3.0_f32;
            let mut x = col_x;
            while x < col_x + bar_w {
                let w = dash_w.min(col_x + bar_w - x);
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x, baseline - 2.0), Vec2::new(w, 2.0)),
                    CornerRadius::same(1),
                    p.border_strong,
                );
                x += dash_w + dash_gap;
            }
        } else if *ms <= 0 || max_ms <= 0 {
            // Flat marker for a day with no recorded usage.
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(col_x, baseline - 2.0), Vec2::new(bar_w, 2.0)),
                CornerRadius::same(1),
                p.border_strong,
            );
        } else {
            let h = (mini_h * *ms as f32 / max_ms as f32).clamp(4.0, mini_h);
            let radius = (h / 2.0).min(RADIUS_SM as f32).round() as u8;
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(col_x, baseline - h), Vec2::new(bar_w, h)),
                CornerRadius::same(radius),
                if is_selected { p.accent } else { grey },
            );
        }
        let letter = letters
            .get(date.weekday().num_days_from_monday() as usize)
            .copied()
            .unwrap_or("");
        let (font, color) = if is_selected {
            (font_medium(12.0), p.accent_text)
        } else {
            (font_regular(12.0), p.text_muted)
        };
        let g = t_line(painter, letter, font, color, 16.0, 0.0);
        paint_centered(painter, col_x + bar_w / 2.0, top + 278.0, g, color);
    }

    // Busiest day of the week.
    let busiest_y = top + 307.0;
    let best = view.best_day();
    let busiest_label = match best {
        Some((day, _)) => format!("Busiest: {}", day.format("%a %d %b")),
        None => "Busiest: —".to_string(),
    };
    let busiest_g = t_ellipsis(
        painter,
        &busiest_label,
        font_regular(13.0),
        p.text_muted,
        inner_w * 0.6,
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(inner_left, busiest_y), busiest_g, p.text_muted);
    paint_right(
        painter,
        inner_right,
        busiest_y,
        &best
            .map(|(_, ms)| format::screen_time(ms))
            .unwrap_or_else(|| "—".to_string()),
        font_mono_medium(13.0),
        p.text,
        20.0,
        inner_w * 0.35,
    );

    divider(top + 337.0);

    // Top application insight row.
    let insight_top = top + 352.0;
    let tile = Rect::from_min_size(Pos2::new(inner_left, insight_top), Vec2::splat(32.0));
    let tint = widgets::blend(p.surface, p.accent, 0.15);
    painter.rect_filled(tile, CornerRadius::same(RADIUS_MD), tint);
    let top_app = view.apps.first();
    let text_left = inner_left + 32.0 + 12.0;
    let pct_w = 48.0;
    let text_max = (inner_right - pct_w - 8.0 - text_left).max(40.0);
    match top_app {
        Some(app) => {
            let top_ms = app.duration_ms;
            let name = &app.app_name;
            let mut drawn_icon = false;
            if let Some(Some(texture)) = view.icons.first() {
                painter.image(
                    texture.id(),
                    tile,
                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                drawn_icon = true;
            }
            if !drawn_icon {
                let initial = name
                    .chars()
                    .next()
                    .and_then(|c| c.to_uppercase().next())
                    .unwrap_or('?');
                let g = t_line(
                    painter,
                    &initial.to_string(),
                    font_semibold(14.0),
                    p.accent_text,
                    20.0,
                    0.0,
                );
                paint_centered(
                    painter,
                    tile.center().x,
                    tile.center().y - 10.0,
                    g,
                    p.accent_text,
                );
            }
            let when = if view.selected == view.today {
                "today"
            } else {
                "the day"
            };
            let title = format!("{name} took most of {when}");
            let title_g = t_ellipsis(
                painter,
                &title,
                font_semibold(14.0),
                p.text,
                text_max,
                20.0,
                0.0,
            );
            painter.galley(Pos2::new(text_left, insight_top), title_g, p.text);
            let sub = format!(
                "{} of {} across {} app{}",
                format::screen_time(top_ms),
                format::screen_time(selected_total),
                view.apps.len(),
                if view.apps.len() == 1 { "" } else { "s" }
            );
            let sub_g = t_ellipsis(
                painter,
                &sub,
                font_regular(12.0),
                p.text_muted,
                text_max,
                16.0,
                0.0,
            );
            painter.galley(
                Pos2::new(text_left, insight_top + 20.0),
                sub_g,
                p.text_muted,
            );
            paint_right(
                painter,
                inner_right,
                insight_top + 6.0,
                &percent_text(top_ms, selected_total),
                font_medium(14.0),
                p.accent_text,
                20.0,
                pct_w,
            );
        }
        None => {
            let initial_g = t_line(painter, "—", font_semibold(14.0), p.accent_text, 20.0, 0.0);
            paint_centered(
                painter,
                tile.center().x,
                tile.center().y - 10.0,
                initial_g,
                p.accent_text,
            );
            let title_g = t_line(
                painter,
                "No app usage yet",
                font_semibold(14.0),
                p.text,
                20.0,
                0.0,
            );
            painter.galley(Pos2::new(text_left, insight_top), title_g, p.text);
            let sub_g = t_line(
                painter,
                "Choose a day with recorded screen time",
                font_regular(12.0),
                p.text_muted,
                16.0,
                0.0,
            );
            painter.galley(
                Pos2::new(text_left, insight_top + 20.0),
                sub_g,
                p.text_muted,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Screen orchestration
// ---------------------------------------------------------------------------

impl DeryxenApp {
    pub(crate) fn wellbeing_screen_ui(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let p = self.palette.clone();
        let today = Local::now().date_naive();
        let selected = self.wellbeing_selected;
        let week_start = self.wellbeing_week_start;
        let tracking = self.settings.wellbeing.enabled;
        let week = self.wellbeing_week.clone();
        let apps = self.wellbeing_apps.clone();
        let icons: Vec<Option<egui::TextureHandle>> = apps
            .iter()
            .map(|app| self.app_icon(ui.ctx(), app))
            .collect();
        let avail = ui.available_width().max(320.0);

        let view = WbView {
            p: &p,
            today,
            selected,
            week_start,
            tracking,
            week: &week,
            apps: &apps,
            icons: &icons,
        };

        // Measure text-dependent heights before allocating space.
        let (chart_h, breakdown_h, top_h, summary_h, stacked, left_w, right_w) = {
            let painter = ui.painter();
            let inner_w = (avail - CARD_PAD_X * 2.0).max(80.0);
            let plot_w = (inner_w - 36.0 - 12.0).max(80.0);
            let col_w = ((plot_w - 12.0 * 6.0) / 7.0).max(20.0);
            let labels_h = measure_labels_h(painter, &view, col_w);
            let chart_h = chart_card_height(labels_h);
            let rows = legend_rows(painter, &view, inner_w);
            let breakdown_h = breakdown_card_height(rows);

            let visible = apps.len().min(TOP_APPS_COLLAPSED);
            let top_h = top_apps_height(visible, apps.len() > TOP_APPS_COLLAPSED, apps.is_empty());

            let stacked = avail < 720.0;
            let right_w = ((avail - CARD_GAP * 2.0) / 3.0).max(220.0);
            let left_w = (avail - CARD_GAP - right_w).max(260.0);
            let summary_h = summary_card_height();
            (
                chart_h,
                breakdown_h,
                top_h,
                summary_h,
                stacked,
                left_w,
                right_w,
            )
        };

        let grid_h = if stacked {
            top_h + CARD_GAP + summary_h
        } else {
            top_h.max(summary_h)
        };

        let mut action: Option<WbAction> = None;

        // Header band.
        let (header_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 64.0), Sense::hover());
        if let Some(a) = paint_header(ui, &view, header_rect) {
            action = Some(a);
        }

        // Optional paused notice.
        if !tracking {
            let (paused_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 62.0), Sense::hover());
            if let Some(a) = paint_paused_notice(ui, &p, paused_rect) {
                action = Some(a);
            }
            ui.add_space(CARD_GAP);
        }

        // Summary cards.
        let (stats_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 113.0), Sense::hover());
        paint_stats(ui.painter(), &view, stats_rect);
        ui.add_space(CARD_GAP);

        // Weekly chart card.
        let (chart_rect, _) = ui.allocate_exact_size(Vec2::new(avail, chart_h), Sense::hover());
        let inner_w = (avail - CARD_PAD_X * 2.0).max(80.0);
        let plot_w = (inner_w - 48.0).max(80.0);
        let col_w = ((plot_w - 72.0) / 7.0).max(20.0);
        let labels_h = measure_labels_h(ui.painter(), &view, col_w);
        if let Some(a) = paint_chart(ui, &view, chart_rect, labels_h) {
            action = Some(a);
        }
        ui.add_space(CARD_GAP);

        // Selected-day breakdown card.
        let (breakdown_rect, _) =
            ui.allocate_exact_size(Vec2::new(avail, breakdown_h), Sense::hover());
        paint_breakdown(ui.painter(), &view, breakdown_rect);
        ui.add_space(CARD_GAP);

        // Bottom grid: applications table on the left, summary column on the right.
        let (grid_rect, _) = ui.allocate_exact_size(Vec2::new(avail, grid_h), Sense::hover());
        let top_rect = Rect::from_min_size(
            grid_rect.min,
            Vec2::new(left_w, if stacked { top_h } else { grid_h }),
        );
        let summary_rect = if stacked {
            let summary_top = grid_rect.top() + top_h + CARD_GAP;
            Rect::from_min_size(
                Pos2::new(grid_rect.left(), summary_top),
                Vec2::new(grid_rect.width(), summary_h),
            )
        } else {
            let right_left = grid_rect.left() + left_w + CARD_GAP;
            Rect::from_min_size(
                Pos2::new(right_left, grid_rect.top()),
                Vec2::new(right_w, grid_h),
            )
        };

        if let Some(a) = paint_top_apps(ui, &view, top_rect) {
            action = Some(a);
        }
        paint_summary(ui.painter(), &view, summary_rect);

        // Apply the interaction after painting so borrows are done.
        if let Some(action) = action {
            self.apply_wellbeing_action(action, today);
        }

        // All applications popup sits above the whole window, including the
        // sidebar and top bar, so it is painted on the foreground layer.
        if self.wellbeing_all_apps_open {
            let mut scroll = self.wellbeing_all_apps_scroll;
            let close = paint_all_apps_modal(ui.ctx(), &view, &mut scroll);
            self.wellbeing_all_apps_scroll = scroll;
            if close {
                self.wellbeing_all_apps_open = false;
                self.wellbeing_all_apps_scroll = 0.0;
            }
        }
    }

    fn apply_wellbeing_action(&mut self, action: WbAction, today: NaiveDate) {
        match action {
            WbAction::Day(day) => {
                let clamped = day.min(today);
                self.select_wellbeing_day(clamped);
            }
            WbAction::Week(new_start) => {
                let start = monday_of(new_start).min(monday_of(today));
                let end = start + ChronoDuration::days(6);
                let selected = self.wellbeing_selected.clamp(start, end.min(today));
                self.set_wellbeing_week(start, selected);
            }
            WbAction::Today => {
                self.wellbeing_all_apps_open = false;
                self.wellbeing_all_apps_scroll = 0.0;
                self.set_wellbeing_week(monday_of(today), today);
            }
            WbAction::OpenAllApps => {
                self.wellbeing_all_apps_open = true;
                self.wellbeing_all_apps_scroll = 0.0;
            }
            WbAction::OpenSettings => {
                self.screen = Screen::Settings;
                self.settings_section = SettingsSection::Wellbeing;
                self.settings_jump = Some(SettingsSection::Wellbeing);
                self.settings_section_started = Instant::now();
            }
            WbAction::EnableTracking => {
                self.settings.wellbeing.enabled = true;
                self.save_settings();
                self.refresh_wellbeing();
                self.toast("Screen-time tracking is on.", Tone::Info);
            }
        }
    }

    /// Settings -> Digital Wellbeing: tracking switch, idle limit, excluded
    /// apps and local history controls.
    pub(crate) fn wellbeing_settings_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let mut changed = false;
        let mut clear_now = false;

        card(ui, p, |ui| {
            let mut enabled = self.settings.wellbeing.enabled;
            if setting_toggle(
                ui,
                "Track screen time",
                "Record the app in the foreground while you use Windows. When off, no new screen-time data is added. Existing history stays.",
                &mut enabled,
                p,
            ) {
                self.settings.wellbeing.enabled = enabled;
                changed = true;
                self.toast(
                    if enabled {
                        "Screen-time tracking is on."
                    } else {
                        "Screen-time tracking is paused."
                    },
                    Tone::Info,
                );
            }
            widgets::row_divider(ui, p);
            let secs = self.settings.wellbeing.idle_seconds;
            setting_row(
                ui,
                "Pause after inactivity",
                "Stop counting when there has been no mouse or keyboard input for this long. Counting resumes after your next input.",
                260.0,
                p,
                |ui| {
                    value_text(ui, format!("{secs} s"), p);
                    if ui
                        .add(
                            egui::Slider::new(
                                &mut self.settings.wellbeing.idle_seconds,
                                15..=600,
                            )
                            .show_value(false),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                },
            );
            widgets::row_divider(ui, p);
            widgets::label(ui, "What Deryxen records", font_medium(13.5), p.text);
            ui.add_space(2.0);
            widgets::label(
                ui,
                "The application name, its executable name and path, and how long it stays in the foreground. Window titles, keystrokes and websites are not recorded. Deryxen itself, Windows system processes, the lock screen, sleep and idle time are not counted.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(4.0);
            widgets::label(
                ui,
                "All records stay in the local Deryxen database on this PC. Application usage is never uploaded.",
                font_regular(12.5),
                p.text_muted,
            );
        });

        ui.add_space(16.0);

        let mut add_exclusion = false;
        card(ui, p, |ui| {
            widgets::label(ui, "Excluded applications", font_medium(13.5), p.text);
            ui.add_space(2.0);
            widgets::label(
                ui,
                "Apps on this list are never counted. Enter a process name such as chrome.exe.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(10.0);
            if self.settings.wellbeing.exclusions.is_empty() {
                widgets::label(
                    ui,
                    "No applications are excluded.",
                    font_regular(12.5),
                    p.text_faint,
                );
            } else {
                let mut remove: Option<String> = None;
                for name in self.settings.wellbeing.exclusions.clone() {
                    ui.horizontal(|ui| {
                        widgets::label(ui, &name, font_medium(13.0), p.text);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(
                                ui,
                                Icon::Close,
                                "Remove from exclusions",
                                p,
                                true,
                                Tone::Danger,
                            )
                            .clicked()
                            {
                                remove = Some(name.clone());
                            }
                        });
                    });
                }
                if let Some(name) = remove {
                    self.settings.wellbeing.exclusions.retain(|e| *e != name);
                    changed = true;
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                super::text_edit(ui, &mut self.new_wellbeing_exclusion, "chrome.exe", 220.0);
                if widgets::button(ui, "Add exclusion", BtnKind::Secondary, p, true).clicked() {
                    add_exclusion = true;
                }
            });
        });
        if add_exclusion {
            let raw = self.new_wellbeing_exclusion.trim().to_string();
            if raw.is_empty() {
                self.toast("Enter a process name such as chrome.exe.", Tone::Info);
            } else if self
                .settings
                .wellbeing
                .exclusions
                .iter()
                .any(|e| process_key(e) == process_key(&raw))
            {
                self.toast(format!("{raw} is already excluded."), Tone::Info);
            } else {
                self.settings.wellbeing.exclusions.push(raw.clone());
                self.new_wellbeing_exclusion.clear();
                changed = true;
                self.toast(format!("{raw} will not be counted."), Tone::Success);
            }
        }

        ui.add_space(16.0);

        card(ui, p, |ui| {
            widgets::label(ui, "Usage history", font_medium(13.5), p.text);
            ui.add_space(2.0);
            widgets::label(
                ui,
                "Screen-time records are stored in the local Deryxen database. Clearing them removes all recorded application usage for every day. Battery history and settings are not affected.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(10.0);
            if self.wellbeing_clear_confirm {
                widgets::label(
                    ui,
                    "Clear all recorded screen-time history on this PC?",
                    font_medium(13.0),
                    p.warning,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::button_ex(
                        ui,
                        "Clear screen-time history",
                        Some(Icon::Trash),
                        BtnKind::Danger,
                        p,
                        true,
                        0.0,
                    )
                    .clicked()
                    {
                        clear_now = true;
                    }
                    if widgets::button(ui, "Cancel", BtnKind::Secondary, p, true).clicked() {
                        self.wellbeing_clear_confirm = false;
                    }
                });
            } else if widgets::button_ex(
                ui,
                "Clear screen-time history",
                Some(Icon::Trash),
                BtnKind::DangerGhost,
                p,
                true,
                0.0,
            )
            .clicked()
            {
                self.wellbeing_clear_confirm = true;
            }
        });

        if clear_now {
            let cleared = self
                .db
                .lock()
                .map(|db| db.clear_app_usage().is_ok())
                .unwrap_or(false);
            self.wellbeing_clear_confirm = false;
            self.refresh_wellbeing();
            if cleared {
                self.toast("Screen-time history was cleared.", Tone::Success);
            } else {
                self.toast("Screen-time history could not be cleared.", Tone::Danger);
            }
        }
        if changed {
            self.save_settings();
            self.refresh_wellbeing();
        }
    }
}
