//! Shared drawing helpers for wireless device battery indicators: dock glyphs,
//! hover card, sparkline and small layout helpers (with pure layout tests).

use crate::theme::*;
use crate::widgets::{self, Icon};
use deryxen_core::history::{ChargingSession, WirelessSample};
use deryxen_core::settings::WirelessSettings;
use deryxen_core::wireless::{DeviceState, WirelessDevice, WirelessKind};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2,
};

/// Device categories that are allowed in the dock list. Hidden, unsupported
/// (when configured) and disconnected devices never appear there.
pub fn dock_devices<'a>(
    devices: &'a [WirelessDevice],
    settings: &'a WirelessSettings,
) -> Vec<&'a WirelessDevice> {
    if !settings.enabled || !settings.show_in_dock {
        return Vec::new();
    }
    devices
        .iter()
        .filter(|d| {
            if !d.connected {
                return false;
            }
            if d.source == deryxen_core::wireless::ReadingSource::Unsupported
                && settings.hide_unsupported
            {
                return false;
            }
            if d.percent.is_none()
                && d.source == deryxen_core::wireless::ReadingSource::Unsupported
                && !settings.show_device_labels
            {
                // Unsupported devices take dock space without giving a level;
                // keep them out of the dock unless the user asked for labels.
                return false;
            }
            !settings.hidden_devices.iter().any(|id| id == &d.id)
                && !settings.dock_hidden_devices.iter().any(|id| id == &d.id)
        })
        .collect()
}

/// Result of fitting device indicators into a pixel budget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitResult {
    pub shown: usize,
    pub overflow: usize,
    pub overflow_shown: bool,
    pub total_width: f32,
}

/// Fit indicator widths into `budget`. When some do not fit, a compact `+N`
/// chip is shown instead of the remaining indicators, but only if the chip
/// itself fits.
pub fn fit_indicators(budget: f32, widths: &[f32], gap: f32, overflow_w: f32) -> FitResult {
    if widths.is_empty() || budget <= 0.0 {
        return FitResult {
            shown: 0,
            overflow: widths.len(),
            overflow_shown: false,
            total_width: 0.0,
        };
    }
    let all: f32 = widths.iter().sum::<f32>() + gap * (widths.len().saturating_sub(1)) as f32;
    if all <= budget {
        return FitResult {
            shown: widths.len(),
            overflow: 0,
            overflow_shown: false,
            total_width: all,
        };
    }
    // Leave room for the +N chip while trying to show indicators.
    let mut shown = 0usize;
    let mut used = 0.0f32;
    for (i, w) in widths.iter().enumerate() {
        let extra_gap = if i == 0 { 0.0 } else { gap };
        let remaining = widths.len() - i - 1;
        let chip = if remaining > 0 { gap + overflow_w } else { 0.0 };
        if used + extra_gap + w + chip <= budget {
            used += extra_gap + w;
            shown += 1;
        } else {
            break;
        }
    }
    let overflow = widths.len() - shown;
    let chip = if overflow > 0 { gap + overflow_w } else { 0.0 };
    if shown == 0 || used + chip > budget {
        // Not even the chip plus one indicator fits: show only the chip if it fits.
        if overflow_w <= budget {
            return FitResult {
                shown: 0,
                overflow: widths.len(),
                overflow_shown: true,
                total_width: overflow_w,
            };
        }
        return FitResult {
            shown: 0,
            overflow: widths.len(),
            overflow_shown: false,
            total_width: 0.0,
        };
    }
    FitResult {
        shown,
        overflow,
        overflow_shown: overflow > 0,
        total_width: used + chip,
    }
}

/// Short "time ago" text for last-updated rows.
pub fn format_ago(ts: i64, now: i64) -> String {
    let secs = now.saturating_sub(ts);
    if secs < 5 {
        "just now".to_string()
    } else if secs < 60 {
        format!("{secs} s ago")
    } else if secs < 3600 {
        format!("{} min ago", secs / 60)
    } else if secs < 86_400 {
        format!("{} h ago", secs / 3600)
    } else {
        format!("{} d ago", secs / 86_400)
    }
}

/// Local display name: user rename, then device name.
pub fn display_name(settings: &WirelessSettings, device: &WirelessDevice) -> String {
    settings
        .custom_name(&device.id)
        .map(str::to_string)
        .unwrap_or_else(|| device.name.clone())
}

/// Device category glyph, drawn inside `rect`.
pub fn paint_device_glyph(
    painter: &egui::Painter,
    rect: Rect,
    kind: WirelessKind,
    color: Color32,
    bold: bool,
) {
    let w = rect.width().min(rect.height());
    let stroke = Stroke::new(
        if bold {
            (w * 0.11).clamp(1.3, 2.2)
        } else {
            (w * 0.095).clamp(1.2, 2.0)
        },
        color,
    );
    let pt = |x: f32, y: f32| -> Pos2 {
        Pos2::new(
            rect.center().x - w / 2.0 + x * w,
            rect.center().y - w / 2.0 + y * w,
        )
    };
    let rr = |x1: f32, y1: f32, x2: f32, y2: f32, _rad: f32| -> Rect {
        Rect::from_min_max(pt(x1, y1), pt(x2, y2))
    };
    match kind {
        WirelessKind::Mouse => {
            let body = rr(0.30, 0.12, 0.70, 0.88, 0.22);
            painter.rect_stroke(
                body,
                CornerRadius::same((w * 0.16) as u8),
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([pt(0.50, 0.13), pt(0.50, 0.38)], stroke);
            painter.line_segment([pt(0.31, 0.40), pt(0.69, 0.40)], stroke);
            painter.circle_filled(pt(0.50, 0.28), w * 0.045, color);
        }
        WirelessKind::Keyboard => {
            let body = rr(0.08, 0.30, 0.92, 0.76, 0.15);
            painter.rect_stroke(
                body,
                CornerRadius::same((w * 0.10) as u8),
                stroke,
                StrokeKind::Inside,
            );
            for row in 0..2 {
                let y = 0.43 + row as f32 * 0.14;
                for col in 0..4 {
                    let x = 0.22 + col as f32 * 0.17;
                    let dot = Rect::from_center_size(pt(x, y), Vec2::splat((w * 0.055).max(1.2)));
                    painter.rect_filled(dot, CornerRadius::same(1), color);
                }
            }
            painter.line_segment([pt(0.30, 0.67), pt(0.70, 0.67)], stroke);
        }
        WirelessKind::Headset | WirelessKind::Headphones => {
            // Headband arc and two ear cups; a mic boom for a headset.
            let center = pt(0.5, 0.46);
            let r = w * 0.31;
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let deg = 200.0 + 140.0 * i as f32 / 20.0;
                    let rad = deg.to_radians();
                    Pos2::new(center.x + r * rad.cos(), center.y + r * rad.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            let left = rr(0.17, 0.42, 0.33, 0.80, 0.16);
            let right = rr(0.67, 0.42, 0.83, 0.80, 0.16);
            painter.rect_filled(left, CornerRadius::same((w * 0.08) as u8), color);
            painter.rect_filled(right, CornerRadius::same((w * 0.08) as u8), color);
            if kind == WirelessKind::Headset {
                painter.line_segment([pt(0.28, 0.80), pt(0.42, 0.88)], stroke);
                painter.circle_filled(pt(0.44, 0.88), w * 0.05, color);
            }
        }
        WirelessKind::Earbuds => {
            for (cx, flip) in [(0.33f32, false), (0.67f32, true)] {
                painter.circle_filled(pt(cx, 0.36), w * 0.115, color);
                let stem_x = if flip { cx - 0.045 } else { cx + 0.045 };
                painter.line_segment([pt(stem_x, 0.44), pt(stem_x, 0.82)], stroke);
            }
        }
        WirelessKind::Gamepad => {
            let body = rr(0.08, 0.32, 0.92, 0.76, 0.30);
            painter.rect_stroke(
                body,
                CornerRadius::same((w * 0.22) as u8),
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([pt(0.25, 0.50), pt(0.39, 0.50)], stroke);
            painter.line_segment([pt(0.32, 0.43), pt(0.32, 0.57)], stroke);
            painter.circle_filled(pt(0.68, 0.45), w * 0.045, color);
            painter.circle_filled(pt(0.76, 0.53), w * 0.045, color);
        }
        WirelessKind::Speaker => {
            let body = rr(0.26, 0.14, 0.74, 0.86, 0.18);
            painter.rect_stroke(
                body,
                CornerRadius::same((w * 0.12) as u8),
                stroke,
                StrokeKind::Inside,
            );
            painter.circle_stroke(pt(0.50, 0.36), w * 0.09, stroke);
            painter.circle_stroke(pt(0.50, 0.66), w * 0.13, stroke);
        }
        WirelessKind::Other => {
            // Battery outline for unknown wireless devices.
            let body = rr(0.10, 0.30, 0.80, 0.70, 0.15);
            painter.rect_stroke(
                body,
                CornerRadius::same((w * 0.08) as u8),
                stroke,
                StrokeKind::Inside,
            );
            painter.rect_filled(
                rr(0.84, 0.41, 0.94, 0.59, 0.2),
                CornerRadius::same(1),
                color,
            );
            painter.rect_filled(
                rr(0.19, 0.39, 0.45, 0.61, 0.1),
                CornerRadius::same(1),
                color,
            );
        }
    }
}

/// Text pieces drawn inside one dock indicator.
pub struct IndicatorText {
    pub percent: String,
    pub label: Option<String>,
    #[allow(dead_code)]
    pub icon_only: bool,
    pub bolt: bool,
    pub dim: bool,
    pub low: bool,
    pub charging: bool,
    pub full: bool,
}

/// Compute what a dock indicator shows from the device state and settings.
pub fn indicator_text(
    device: &WirelessDevice,
    settings: &WirelessSettings,
    now: i64,
) -> IndicatorText {
    let low_threshold = settings.low_battery_percent;
    let state = device.state(low_threshold, now);
    let icon_only = !settings.show_percentages;
    let bolt = settings.show_charging && state == DeviceState::Charging && device.percent.is_some();
    let dim = matches!(
        state,
        DeviceState::Sleeping
            | DeviceState::Disconnected
            | DeviceState::Unavailable
            | DeviceState::Unsupported
    );
    let low = state == DeviceState::Low;
    let charging = state == DeviceState::Charging;
    let full = state == DeviceState::Full;
    let percent = if icon_only {
        String::new()
    } else {
        match state {
            DeviceState::Unsupported | DeviceState::Unavailable => "--".to_string(),
            _ => device.dock_text(low_threshold, now),
        }
    };
    let label = if settings.show_device_labels {
        Some(crate::screens::shorten(&display_name(settings, device), 14))
    } else {
        None
    };
    IndicatorText {
        percent,
        label,
        icon_only,
        bolt,
        dim,
        low,
        charging,
        full,
    }
}

const IND_PAD: f32 = 7.0;
const IND_GAP: f32 = 4.0;

fn text_width(ctx: &egui::Context, text: &str, font: &FontId) -> f32 {
    ctx.fonts(|f| {
        f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    })
}

const PCT_FONT_SIZE: f32 = 12.0;
const LABEL_FONT_SIZE: f32 = 11.0;
const OVERFLOW_W: f32 = 30.0;

/// Width one dock indicator needs, including inner padding.
pub fn indicator_width(
    ctx: &egui::Context,
    device: &WirelessDevice,
    settings: &WirelessSettings,
    now: i64,
    icon_d: f32,
) -> f32 {
    let parts = indicator_text(device, settings, now);
    let mut w = IND_PAD * 2.0 + icon_d;
    if parts.bolt {
        w += 9.0;
    }
    if !parts.percent.is_empty() {
        w += IND_GAP + text_width(ctx, &parts.percent, &font_semibold(PCT_FONT_SIZE));
    }
    if let Some(label) = &parts.label {
        w += IND_GAP + text_width(ctx, label, &font_regular(LABEL_FONT_SIZE));
    }
    w
}

/// Width of the `+N` overflow chip.
pub fn overflow_width(ctx: &egui::Context, count: usize) -> f32 {
    let text = format!("+{count}");
    let _ = ctx;
    (OVERFLOW_W).max(text.len() as f32 * 6.8 + 14.0)
}

pub const INDICATOR_GAP: f32 = 4.0;

/// Paint one dock indicator inside `rect` (which already includes padding).
#[allow(clippy::too_many_arguments)]
pub fn paint_indicator(
    painter: &egui::Painter,
    rect: Rect,
    device: &WirelessDevice,
    settings: &WirelessSettings,
    now: i64,
    icon_d: f32,
    p: &Palette,
    hovered: bool,
) {
    let parts = indicator_text(device, settings, now);
    let radius = CornerRadius::same((icon_d * 0.28).round().clamp(5.0, 10.0) as u8);
    if hovered {
        painter.rect_filled(rect, radius, p.dock_tile_hover);
    }
    let base_color = if parts.low {
        p.danger
    } else if parts.charging || parts.full {
        p.success
    } else {
        p.text
    };
    let color = if parts.dim {
        alpha(base_color, 115)
    } else {
        base_color
    };
    let mut x = rect.left() + IND_PAD;
    let glyph_rect = Rect::from_center_size(
        Pos2::new(x + icon_d / 2.0, rect.center().y),
        Vec2::splat(icon_d),
    );
    paint_device_glyph(painter, glyph_rect, device.kind, color, !parts.dim);
    x += icon_d;
    if parts.bolt {
        let bolt_rect = Rect::from_center_size(
            Pos2::new(x + 5.0, rect.center().y - icon_d * 0.30),
            Vec2::splat(9.0),
        );
        painter.rect_filled(bolt_rect.expand(1.5), CornerRadius::same(4), p.dock_bar);
        widgets::paint_icon_painter(
            painter.clone().with_clip_rect(rect),
            bolt_rect,
            Icon::Bolt,
            p.success,
        );
        x += 9.0;
    }
    if !parts.percent.is_empty() {
        x += IND_GAP;
        painter.text(
            Pos2::new(x, rect.center().y),
            Align2::LEFT_CENTER,
            &parts.percent,
            font_semibold(PCT_FONT_SIZE),
            color,
        );
        x += painter
            .layout_no_wrap(parts.percent.clone(), font_semibold(PCT_FONT_SIZE), color)
            .size()
            .x;
    }
    if let Some(label) = &parts.label {
        x += IND_GAP;
        painter.text(
            Pos2::new(x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font_regular(LABEL_FONT_SIZE),
            if parts.dim {
                p.text_faint
            } else {
                p.text_muted
            },
        );
    }
}

/// Paint the tiny `+N` overflow chip.
pub fn paint_overflow_chip(painter: &egui::Painter, rect: Rect, count: usize, p: &Palette) {
    painter.rect_filled(rect, CornerRadius::same(8), p.dock_tile);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("+{count}"),
        font_medium(11.0),
        p.text_muted,
    );
}

/// Sparkline of stored history samples. Missing values leave gaps.
pub fn paint_sparkline(
    painter: &egui::Painter,
    rect: Rect,
    samples: &[WirelessSample],
    color: Color32,
    track: Color32,
) {
    painter.rect_filled(rect, CornerRadius::same(6), track);
    let inner = rect.shrink2(Vec2::new(5.0, 5.0));
    let points: Vec<(i64, f32)> = samples
        .iter()
        .filter_map(|s| s.percent.map(|p| (s.ts, p as f32)))
        .collect();
    if points.len() < 2 {
        painter.text(
            inner.center(),
            Align2::CENTER_CENTER,
            "No history yet",
            font_regular(9.5),
            alpha(color, 150),
        );
        return;
    }
    let t0 = points.first().unwrap().0;
    let t1 = points.last().unwrap().0;
    let span = (t1 - t0).max(1) as f32;
    let stroke = Stroke::new(1.6_f32, color);
    let mut current: Vec<Pos2> = Vec::new();
    let mut prev_ts: Option<i64> = None;
    for (ts, pct) in points {
        // A gap of more than 6 hours starts a new line segment.
        if prev_ts.is_some_and(|p| ts - p > 6 * 3600) && current.len() >= 2 {
            painter.add(egui::Shape::line(std::mem::take(&mut current), stroke));
        } else if prev_ts.is_some_and(|p| ts - p > 6 * 3600) {
            current.clear();
        }
        let x = inner.left() + inner.width() * ((ts - t0) as f32 / span);
        let y = inner.bottom() - inner.height() * (pct.clamp(0.0, 100.0) / 100.0);
        current.push(Pos2::new(x, y));
        prev_ts = Some(ts);
    }
    if current.len() == 1 {
        painter.circle_filled(current[0], 1.8, color);
    } else if current.len() >= 2 {
        painter.add(egui::Shape::line(current, stroke));
    }
}

/// Battery bar for the dashboard, using the same geometry as other Deryxen bars.
pub fn paint_battery_bar(ui: &egui::Ui, rect: Rect, percent: u8, color: Color32, p: &Palette) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), p.gauge_track);
    let w = rect.width() * (percent.min(100) as f32 / 100.0);
    if w > 0.5 {
        painter.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(w, rect.height())),
            CornerRadius::same(4),
            color,
        );
    }
}

/// Draw the dock hover card for one device. `rect` is the card body.
#[allow(clippy::too_many_arguments)]
pub fn paint_hover_card(
    painter: &egui::Painter,
    rect: Rect,
    device: &WirelessDevice,
    settings: &WirelessSettings,
    samples: &[WirelessSample],
    sessions: &[ChargingSession],
    estimate: Option<String>,
    now: i64,
    p: &Palette,
) {
    let painter = painter.with_clip_rect(rect.expand(2.0));
    // Shadow, body, hairline border, matching the Deryxen card style.
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 2.0)),
        CornerRadius::same(RADIUS_MD),
        p.shadow,
    );
    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), p.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, p.border_strong),
        StrokeKind::Inside,
    );
    let pad = 11.0;
    let left = rect.left() + pad;
    let right = rect.right() - pad;
    let state = device.state(settings.low_battery_percent, now);
    let name = display_name(settings, device);
    let name = crate::screens::shorten(&name, 30);
    painter.text(
        Pos2::new(left, rect.top() + 15.0),
        Align2::LEFT_CENTER,
        &name,
        font_semibold(13.5),
        p.text,
    );
    let kind_brand = match &device.manufacturer {
        Some(m) if !m.is_empty() && !name.to_lowercase().contains(&m.to_lowercase()) => {
            format!("{}  ·  {}", device.kind.label(), m)
        }
        _ => device.kind.label().to_string(),
    };
    painter.text(
        Pos2::new(left, rect.top() + 32.0),
        Align2::LEFT_CENTER,
        format!("{}  ·  {}", kind_brand, device.connection.label()),
        font_regular(11.0),
        p.text_muted,
    );

    // Battery value and state.
    let value_color = match state {
        DeviceState::Low => p.danger,
        DeviceState::Charging | DeviceState::Full => p.success,
        DeviceState::Sleeping | DeviceState::Disconnected => p.text_muted,
        _ => p.text,
    };
    let value_text = match device.percent {
        Some(pct) => format!("{pct}%"),
        None => "--".to_string(),
    };
    painter.text(
        Pos2::new(left, rect.top() + 56.0),
        Align2::LEFT_CENTER,
        &value_text,
        font_semibold(20.0),
        value_color,
    );
    let value_w = painter
        .layout_no_wrap(value_text, font_semibold(20.0), value_color)
        .size()
        .x;
    let state_text = match state {
        DeviceState::Sleeping => "Sleeping · last reading".to_string(),
        DeviceState::Disconnected => "Disconnected · last reading".to_string(),
        DeviceState::Full => "Fully charged".to_string(),
        _ => state.label().to_string(),
    };
    painter.text(
        Pos2::new(left + value_w + 8.0, rect.top() + 58.0),
        Align2::LEFT_CENTER,
        state_text,
        font_regular(11.5),
        value_color,
    );

    // Sparkline on the right side of the value row.
    let spark = Rect::from_min_size(
        Pos2::new(right - 92.0, rect.top() + 44.0),
        Vec2::new(92.0, 26.0),
    );
    paint_sparkline(
        &painter,
        spark,
        samples,
        if state == DeviceState::Low {
            p.danger
        } else {
            p.accent
        },
        p.surface_alt,
    );

    // Footer: last updated, reading source, estimate or charging session hint.
    let updated = match device.last_reading_ts {
        Some(ts) => format!("Updated {}", format_ago(ts, now)),
        None => "No reading yet".to_string(),
    };
    let mut footer = format!("{updated}  ·  {}", device.source.label());
    if let Some(est) = estimate {
        footer = format!("{est}  ·  {updated}");
    } else if state == DeviceState::Charging {
        if let Some(session) = sessions.first().filter(|s| s.end_ts.is_none()) {
            footer = format!(
                "Charging since {}  ·  {}",
                format_ago(session.start_ts, now),
                device.source.label()
            );
        }
    } else if let Some(session) = sessions.first() {
        if let (Some(start), Some(end)) = (session.start_percent, session.end_percent) {
            footer = format!(
                "Last charge {start}% to {end}%{}  ·  {}",
                if session.completed { " (full)" } else { "" },
                format_ago(session.end_ts.unwrap_or(session.start_ts), now)
            );
        }
    }
    painter.text(
        Pos2::new(left, rect.bottom() - 22.0),
        Align2::LEFT_CENTER,
        crate::screens::shorten(&footer, 52),
        font_regular(10.5),
        p.text_muted,
    );
    painter.text(
        Pos2::new(left, rect.bottom() - 9.0),
        Align2::LEFT_CENTER,
        "Click to open Wireless Devices",
        font_regular(9.5),
        p.text_faint,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use deryxen_core::wireless::{ConnectionType, ReadingSource};

    fn dev(id: &str, connected: bool, source: ReadingSource, pct: Option<u8>) -> WirelessDevice {
        WirelessDevice {
            id: id.to_string(),
            name: id.to_string(),
            percent: pct,
            connected,
            source,
            connection: ConnectionType::WirelessReceiver,
            ..Default::default()
        }
    }

    #[test]
    fn fit_indicators_shows_all_when_they_fit() {
        let r = fit_indicators(300.0, &[60.0, 70.0, 50.0], 4.0, 30.0);
        assert_eq!(r.shown, 3);
        assert_eq!(r.overflow, 0);
        assert!(!r.overflow_shown);
        assert_eq!(r.total_width, 188.0);
    }

    #[test]
    fn fit_indicators_collapses_extra_devices_into_overflow_chip() {
        // 3 x 60 + 2 gaps = 188 > 150 budget; two fit (124) + chip (4+30) = 158 > 150,
        // so only one fits plus the chip: 60 + 34 = 94.
        let r = fit_indicators(150.0, &[60.0, 60.0, 60.0], 4.0, 30.0);
        assert_eq!(r.shown, 1);
        assert_eq!(r.overflow, 2);
        assert!(r.overflow_shown);
        assert_eq!(r.total_width, 94.0);
        assert!(r.total_width <= 150.0);
    }

    #[test]
    fn fit_indicators_handles_tiny_and_empty_budgets() {
        assert_eq!(
            fit_indicators(0.0, &[50.0], 4.0, 30.0),
            FitResult {
                shown: 0,
                overflow: 1,
                overflow_shown: false,
                total_width: 0.0
            }
        );
        let empty = fit_indicators(100.0, &[], 4.0, 30.0);
        assert_eq!(empty.shown, 0);
        assert_eq!(empty.total_width, 0.0);
        // Budget only large enough for the chip.
        let chip = fit_indicators(32.0, &[60.0, 60.0], 4.0, 30.0);
        assert_eq!(chip.shown, 0);
        assert!(chip.overflow_shown);
        assert!(chip.total_width <= 32.0);
        // Widths exactly at the budget fit without overflow.
        let exact = fit_indicators(124.0, &[60.0, 60.0], 4.0, 30.0);
        assert_eq!(exact.shown, 2);
        assert!(!exact.overflow_shown);
    }

    #[test]
    fn dock_devices_filters_hidden_disconnected_and_unsupported() {
        let mut settings = WirelessSettings::default();
        let list = vec![
            dev("mouse", true, ReadingSource::LogitechHidpp, Some(80)),
            dev("gone", false, ReadingSource::Razer, Some(50)),
            dev("plain", true, ReadingSource::Unsupported, None),
            dev("hidden", true, ReadingSource::Razer, Some(40)),
            dev("dockless", true, ReadingSource::Razer, Some(40)),
        ];
        settings.hidden_devices = vec!["hidden".into()];
        settings.dock_hidden_devices = vec!["dockless".into()];
        let out = dock_devices(&list, &settings);
        let ids: Vec<&str> = out.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, vec!["mouse"]);

        // Unsupported devices stay hidden by default; labels setting keeps them.
        settings.show_device_labels = true;
        let out = dock_devices(&list, &settings);
        assert!(out.iter().any(|d| d.id == "plain"));

        // Dock indicators off or monitoring off removes all.
        settings.show_device_labels = false;
        settings.show_in_dock = false;
        assert!(dock_devices(&list, &settings).is_empty());
        settings.show_in_dock = true;
        settings.enabled = false;
        assert!(dock_devices(&list, &settings).is_empty());
    }

    #[test]
    fn indicator_text_respects_display_settings() {
        let now = 1000;
        let mut d = dev("mouse", true, ReadingSource::LogitechHidpp, Some(15));
        d.last_reading_ts = Some(now);
        let mut settings = WirelessSettings::default();
        let t = indicator_text(&d, &settings, now);
        assert_eq!(t.percent, "15%");
        assert!(t.low);
        assert!(!t.bolt);
        assert!(t.label.is_none());

        // Charging shows a bolt and success tone.
        d.percent = Some(40);
        d.charging = true;
        let t = indicator_text(&d, &settings, now);
        assert!(t.charging);
        assert!(t.bolt);
        assert!(!t.low);

        // Percentages hidden gives an icon-only indicator (with label if asked).
        settings.show_percentages = false;
        settings.show_device_labels = true;
        d.name = "Logitech MX Master 3S Wireless Mouse".into();
        let t = indicator_text(&d, &settings, now);
        assert!(t.icon_only);
        assert_eq!(t.percent, "");
        let label = t.label.unwrap();
        assert!(label.chars().count() <= 14);
        assert!(label.ends_with('…'));

        // Unsupported shows "--" where percentages are on.
        settings.show_percentages = true;
        settings.show_device_labels = false;
        let unsupported = dev("odd", true, ReadingSource::Unsupported, None);
        let t = indicator_text(&unsupported, &settings, now);
        assert_eq!(t.percent, "--");
        assert!(t.dim);
    }

    #[test]
    fn custom_names_override_device_names() {
        let mut settings = WirelessSettings::default();
        let d = dev("mouse", true, ReadingSource::Razer, Some(80));
        assert_eq!(display_name(&settings, &d), "mouse");
        settings
            .custom_names
            .insert("mouse".into(), "Work Mouse".into());
        assert_eq!(display_name(&settings, &d), "Work Mouse");
    }

    #[test]
    fn ago_format_is_honest() {
        assert_eq!(format_ago(1000, 1001), "just now");
        assert_eq!(format_ago(1000, 1030), "30 s ago");
        assert_eq!(format_ago(1000, 1300), "5 min ago");
        assert_eq!(format_ago(1000, 1000 + 7200), "2 h ago");
        assert_eq!(format_ago(1000, 1000 + 3 * 86_400), "3 d ago");
        // A timestamp slightly in the future never prints a negative age.
        assert_eq!(format_ago(2000, 1000), "just now");
    }
}
