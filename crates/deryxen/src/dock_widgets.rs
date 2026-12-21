//! Dock components added for customization: laptop battery indicator, live
//! network speed meter and the system tray access button. Painting helpers are
//! pure egui and their text/layout helpers have unit tests.

use crate::theme::*;
use crate::widgets::{self, Icon};
use deryxen_core::battery::{BatterySnapshot, PowerSource};
use deryxen_core::format;
use deryxen_core::network::{format_rate, NetworkSpeed};
use deryxen_core::settings::{DockSettings, NetworkSettings, SpeedLayout};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2,
};

/// Gap between right-side dock components.
pub const COMPONENT_GAP: f32 = 10.0;

fn text_width(ctx: &egui::Context, text: &str, font: &FontId) -> f32 {
    ctx.fonts(|f| {
        f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    })
}

// ---------------------------------------------------------------------------
// Laptop battery indicator
// ---------------------------------------------------------------------------

/// Human text for the time remaining/full estimate, or `None` when unknown.
pub fn battery_time_text(bat: &BatterySnapshot) -> Option<String> {
    if !bat.present || bat.percent.is_none() {
        return None;
    }
    if bat.charging {
        return bat
            .estimated_full_seconds
            .map(|secs| format!("Full in {}", format::duration(secs as u64)));
    }
    if bat.power_source == PowerSource::Battery {
        return bat
            .remaining_seconds
            .map(|secs| format!("{} left", format::duration(secs as u64)));
    }
    None
}

/// Status word for the dock indicator.
pub fn battery_status_text(bat: &BatterySnapshot) -> &'static str {
    if !bat.present {
        "No battery"
    } else {
        bat.status_label()
    }
}

/// Text pieces shown in the dock for the laptop battery.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BatteryDockText {
    pub percent: Option<String>,
    pub status: Option<String>,
    pub time: Option<String>,
}

pub fn effective_battery_parts(dock: &DockSettings) -> (bool, bool, bool, bool) {
    use deryxen_core::settings::BatteryIndicatorStyle;
    match dock.battery_style {
        BatteryIndicatorStyle::Standard => (
            dock.battery_show_icon,
            dock.battery_show_percent,
            dock.battery_show_status,
            dock.battery_show_time,
        ),
        BatteryIndicatorStyle::CompactPercent => (false, true, false, false),
        BatteryIndicatorStyle::PercentOnly => (false, true, false, false),
        BatteryIndicatorStyle::IconOnly => (true, false, false, false),
        BatteryIndicatorStyle::IconAndPercent => (true, true, false, false),
    }
}

pub fn battery_dock_text(bat: &BatterySnapshot, dock: &DockSettings) -> BatteryDockText {
    if !bat.present {
        return BatteryDockText::default();
    }
    let (_, show_percent, show_status, show_time) = effective_battery_parts(dock);
    let percent = show_percent.then(|| match bat.percent {
        Some(p) => format!("{p}%"),
        None => "--".to_string(),
    });
    let status = show_status.then(|| battery_status_text(bat).to_string());
    let time = if show_time {
        battery_time_text(bat)
    } else {
        None
    };
    BatteryDockText {
        percent,
        status,
        time,
    }
}

/// Width the laptop battery indicator needs, or 0 when no battery is present.
pub fn battery_indicator_width(
    ctx: &egui::Context,
    bat: &BatterySnapshot,
    dock: &DockSettings,
    icon_d: f32,
) -> f32 {
    if !bat.present || !dock.show_battery {
        return 0.0;
    }
    let parts = battery_dock_text(bat, dock);
    let mut w = 12.0;
    let (show_icon, _, _, _) = effective_battery_parts(dock);
    if show_icon {
        w += icon_d;
    }
    if let Some(pct) = &parts.percent {
        if show_icon {
            w += 4.0;
        }
        w += text_width(ctx, pct, &font_semibold(12.0));
    }
    if let Some(status) = &parts.status {
        if parts.percent.is_some() || show_icon {
            w += 5.0;
        }
        w += text_width(ctx, status, &font_regular(11.0));
    }
    if let Some(time) = &parts.time {
        if parts.percent.is_some() || parts.status.is_some() || show_icon {
            w += 5.0;
        }
        w += text_width(ctx, time, &font_regular(11.0));
    }
    w
}

fn battery_color(bat: &BatterySnapshot, p: &Palette) -> Color32 {
    if !bat.present {
        return p.text_muted;
    }
    if bat.charging {
        return p.success;
    }
    if bat.power_source == PowerSource::Battery && bat.percent.is_some_and(|pct| pct <= 20) {
        return p.danger;
    }
    if bat.full && bat.power_source == PowerSource::Ac {
        return p.success;
    }
    p.text
}

fn paint_battery_glyph(
    painter: &egui::Painter,
    rect: Rect,
    bat: &BatterySnapshot,
    color: Color32,
    charging: bool,
) {
    let w = rect.width().min(rect.height());
    let stroke = Stroke::new((w * 0.10).clamp(1.3, 2.0), color);
    let px = |x: f32| rect.center().x - w / 2.0 + x * w;
    let py = |y: f32| rect.center().y - w / 2.0 + y * w;
    let body = Rect::from_min_max(Pos2::new(px(0.08), py(0.30)), Pos2::new(px(0.82), py(0.72)));
    painter.rect_stroke(
        body,
        CornerRadius::same((w * 0.14).round().clamp(2.0, 5.0) as u8),
        stroke,
        StrokeKind::Inside,
    );
    let terminal = Rect::from_min_max(Pos2::new(px(0.86), py(0.42)), Pos2::new(px(0.95), py(0.60)));
    painter.rect_filled(terminal, CornerRadius::same(1), color);
    if let Some(pct) = bat.percent {
        let inner_w = (body.width() - w * 0.14).max(0.0);
        let fill_w = inner_w * (pct.min(100) as f32 / 100.0);
        if fill_w > 0.5 {
            let fill = Rect::from_min_max(
                Pos2::new(body.left() + w * 0.07, body.top() + w * 0.09),
                Pos2::new(body.left() + w * 0.07 + fill_w, body.bottom() - w * 0.09),
            );
            painter.rect_filled(
                fill,
                CornerRadius::same((w * 0.06).round().clamp(1.0, 3.0) as u8),
                color,
            );
        }
    }
    if charging {
        let bolt = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y),
            Vec2::splat(w * 0.46),
        );
        painter.rect_filled(
            bolt.expand(w * 0.06),
            CornerRadius::same(3),
            Color32::from_black_alpha(120),
        );
        widgets::paint_icon_painter(painter.clone(), bolt, Icon::Bolt, Color32::WHITE);
    }
}

/// Paint the laptop battery indicator inside `rect`.
pub fn paint_battery_indicator(
    painter: &egui::Painter,
    rect: Rect,
    bat: &BatterySnapshot,
    dock: &DockSettings,
    p: &Palette,
    hovered: bool,
) {
    let parts = battery_dock_text(bat, dock);
    // Battery style can override which pieces are drawn.
    let (show_icon, _, _, _) = match dock.battery_style {
        deryxen_core::settings::BatteryIndicatorStyle::Standard => (
            dock.battery_show_icon,
            dock.battery_show_percent,
            dock.battery_show_status,
            dock.battery_show_time,
        ),
        deryxen_core::settings::BatteryIndicatorStyle::CompactPercent => {
            (false, true, false, false)
        }
        deryxen_core::settings::BatteryIndicatorStyle::PercentOnly => (false, true, false, false),
        deryxen_core::settings::BatteryIndicatorStyle::IconOnly => (true, false, false, false),
        deryxen_core::settings::BatteryIndicatorStyle::IconAndPercent => (true, true, false, false),
    };
    let radius = CornerRadius::same(8);
    if hovered {
        painter.rect_filled(rect, radius, p.dock_tile_hover);
    }
    let color = battery_color(bat, p);
    let icon_d = (rect.height() * 0.62).clamp(16.0, 26.0);
    let mut x = rect.left() + 6.0;
    if show_icon {
        let glyph = Rect::from_center_size(
            Pos2::new(x + icon_d / 2.0, rect.center().y),
            Vec2::splat(icon_d),
        );
        paint_battery_glyph(painter, glyph, bat, color, bat.charging);
        x += icon_d;
        if parts.percent.is_some() {
            x += 4.0;
        }
    }
    if let Some(pct) = &parts.percent {
        painter.text(
            Pos2::new(x, rect.center().y),
            Align2::LEFT_CENTER,
            pct,
            font_semibold(12.0),
            color,
        );
        x += text_width(painter.ctx(), pct, &font_semibold(12.0));
    }
    if let Some(status) = &parts.status {
        if parts.percent.is_some() || show_icon {
            x += 5.0;
        }
        painter.text(
            Pos2::new(x, rect.center().y),
            Align2::LEFT_CENTER,
            status,
            font_regular(11.0),
            if bat.charging {
                p.success
            } else {
                p.text_muted
            },
        );
        x += text_width(painter.ctx(), status, &font_regular(11.0));
    }
    if let Some(time) = &parts.time {
        if parts.percent.is_some() || parts.status.is_some() || show_icon {
            x += 5.0;
        }
        painter.text(
            Pos2::new(x, rect.center().y),
            Align2::LEFT_CENTER,
            time,
            font_regular(11.0),
            p.text_muted,
        );
    }
}

/// Detailed hover text for the laptop battery indicator.
pub fn battery_hover_text(bat: &BatterySnapshot) -> String {
    if !bat.present {
        return "Laptop battery\nNo battery detected on this PC.\nDesktop systems do not show this indicator.".to_string();
    }
    let mut lines = vec!["Laptop battery".to_string()];
    lines.push(format!(
        "Level: {}",
        bat.percent
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "Unavailable".to_string())
    ));
    lines.push(format!("Status: {}", bat.status_label()));
    if let Some(time) = battery_time_text(bat) {
        lines.push(format!("Estimate: {time}"));
    }
    if let Some(rate) = bat.rate_mw {
        if rate != 0 {
            lines.push(format!(
                "Power rate: {:.1} W",
                (rate.unsigned_abs() as f64) / 1000.0
            ));
        }
    }
    if let (Some(rem), Some(full)) = (bat.remaining_capacity_mwh, bat.full_capacity_mwh) {
        lines.push(format!(
            "Charge: {:.1} Wh of {:.1} Wh",
            rem as f64 / 1000.0,
            full as f64 / 1000.0
        ));
    }
    if let Some(health) = bat.health_percent {
        lines.push(format!("Health: {:.0}%", health));
    }
    if let Some(model) = &bat.model {
        if !model.trim().is_empty() {
            lines.push(format!("Battery: {model}"));
        }
    }
    lines.push("Click to open Battery Monitor".to_string());
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Network speed monitor
// ---------------------------------------------------------------------------

fn speed_value(available: bool, connected: bool, bps: f64, net: &NetworkSettings) -> String {
    if !available || !connected {
        "--".to_string()
    } else {
        format_rate(bps, net.unit)
    }
}

/// Text lines for the dock network indicator. Never contacts the internet.
pub fn network_lines(speed: &NetworkSpeed, net: &NetworkSettings) -> Vec<String> {
    if !net.show_download && !net.show_upload {
        return Vec::new();
    }
    let down = speed_value(speed.available, speed.connected, speed.download_bps, net);
    let up = speed_value(speed.available, speed.connected, speed.upload_bps, net);
    let (down_label, up_label) = if net.show_labels {
        ("Down", "Up")
    } else {
        ("↓", "↑")
    };
    let down_text = format!("{down_label} {down}");
    let up_text = format!("{up_label} {up}");
    match net.layout {
        SpeedLayout::Inline => match (net.show_download, net.show_upload) {
            (true, true) => vec![format!("{down_text}  {up_text}")],
            (true, false) => vec![down_text],
            (false, true) => vec![up_text],
            (false, false) => Vec::new(),
        },
        SpeedLayout::Stacked => {
            let mut lines = Vec::new();
            if net.show_download {
                lines.push(down_text);
            }
            if net.show_upload {
                lines.push(up_text);
            }
            lines
        }
    }
}

/// Width the network speed indicator needs, or 0 when hidden.
pub fn network_indicator_width(
    ctx: &egui::Context,
    speed: &NetworkSpeed,
    net: &NetworkSettings,
) -> f32 {
    if !net.enabled || !net.show_in_dock {
        return 0.0;
    }
    let lines = network_lines(speed, net);
    if lines.is_empty() {
        return 0.0;
    }
    let font = font_medium(11.5);
    let max_w = lines
        .iter()
        .map(|line| text_width(ctx, line, &font))
        .fold(0.0f32, f32::max);
    max_w + 12.0
}

/// Paint the live network throughput indicator inside `rect`.
pub fn paint_network_indicator(
    painter: &egui::Painter,
    rect: Rect,
    speed: &NetworkSpeed,
    net: &NetworkSettings,
    p: &Palette,
    hovered: bool,
) {
    let lines = network_lines(speed, net);
    if lines.is_empty() {
        return;
    }
    if hovered {
        painter.rect_filled(rect, CornerRadius::same(8), p.dock_tile_hover);
    }
    let offline = !speed.available || !speed.connected;
    let color = if offline { p.text_muted } else { p.text };
    let font = font_medium(11.5);
    let line_h = 14.0;
    let total_h = line_h * lines.len() as f32;
    let top = rect.center().y - total_h / 2.0 + line_h / 2.0;
    for (i, line) in lines.iter().enumerate() {
        painter.text(
            Pos2::new(rect.left() + 6.0, top + i as f32 * line_h),
            Align2::LEFT_CENTER,
            line,
            font.clone(),
            color,
        );
    }
}

/// Detailed hover text. Clearly separates live throughput from a speed test.
pub fn network_hover_text(speed: &NetworkSpeed, net: &NetworkSettings) -> String {
    let mut lines = vec!["Network speed (live)".to_string()];
    if !speed.available {
        lines.push("Interface counters are unavailable right now.".to_string());
    } else if !speed.connected {
        lines.push("No active network interface.".to_string());
    }
    if net.show_download {
        lines.push(format!(
            "Download: {}",
            speed_value(speed.available, speed.connected, speed.download_bps, net)
        ));
    }
    if net.show_upload {
        lines.push(format!(
            "Upload: {}",
            speed_value(speed.available, speed.connected, speed.upload_bps, net)
        ));
    }
    lines.push(format!(
        "Refresh: every {} ms",
        net.interval_ms.clamp(500, 5000)
    ));
    lines.push("Measured from real network-interface counters.".to_string());
    lines.push("This is not an internet speed test.".to_string());
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// System tray access button
// ---------------------------------------------------------------------------

pub fn tray_button_size(icon_size: f32) -> f32 {
    (icon_size * 0.64).clamp(24.0, 32.0)
}

/// Paint the notification-area button. The caller handles the click.
pub fn paint_tray_button(painter: &egui::Painter, rect: Rect, p: &Palette, hovered: bool) {
    if hovered {
        painter.rect_filled(rect, CornerRadius::same(8), p.dock_tile_hover);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );
    }
    let d = (rect.width().min(rect.height()) * 0.56).clamp(14.0, 22.0);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(d));
    widgets::paint_icon_painter(
        painter.clone(),
        icon_rect,
        Icon::Tray,
        if hovered { p.text } else { p.text_muted },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use deryxen_core::battery::BatterySource;
    use deryxen_core::network::NetworkSpeed;

    fn battery(present: bool, pct: Option<u8>, charging: bool) -> BatterySnapshot {
        BatterySnapshot {
            present,
            percent: pct,
            power_source: if charging {
                PowerSource::Ac
            } else {
                PowerSource::Battery
            },
            charging,
            discharging: !charging,
            full: pct == Some(100) && charging,
            source: BatterySource::WindowsPowerApi,
            ..Default::default()
        }
    }

    fn dock() -> DockSettings {
        DockSettings::default()
    }

    #[test]
    fn battery_text_respects_visibility_choices() {
        let bat = battery(true, Some(72), false);
        let mut d = dock();
        let text = battery_dock_text(&bat, &d);
        assert_eq!(text.percent.as_deref(), Some("72%"));
        assert_eq!(text.status.as_deref(), Some("On battery"));
        assert!(text.time.is_none());

        d.battery_show_percent = false;
        d.battery_show_status = false;
        let text = battery_dock_text(&bat, &d);
        assert!(text.percent.is_none());
        assert!(text.status.is_none());
        d.battery_show_time = true;
        d.show_battery = true;
        let mut bat_with_time = bat.clone();
        bat_with_time.remaining_seconds = Some(3600);
        let text = battery_dock_text(&bat_with_time, &d);
        assert_eq!(text.time.as_deref(), Some("1h left"));
    }

    #[test]
    fn desktop_without_battery_has_no_indicator() {
        let bat = battery(false, None, false);
        let d = dock();
        assert!(battery_dock_text(&bat, &d).percent.is_none());
        assert!(battery_hover_text(&bat).contains("No battery detected"));
    }

    #[test]
    fn charging_battery_shows_charging_state() {
        let bat = battery(true, Some(45), true);
        let text = battery_dock_text(&bat, &dock());
        assert_eq!(text.percent.as_deref(), Some("45%"));
        assert_eq!(text.status.as_deref(), Some("Charging"));
    }

    #[test]
    fn network_lines_respect_layout_visibility_and_labels() {
        let speed = NetworkSpeed {
            available: true,
            connected: true,
            download_bps: 2.0 * 1024.0 * 1024.0,
            upload_bps: 128.0 * 1024.0,
            captured_at: 0,
        };
        let mut net = NetworkSettings::default();
        let inline = network_lines(&speed, &net);
        assert_eq!(inline.len(), 1);
        assert!(inline[0].contains("↓ 2.00 MB/s"));
        assert!(inline[0].contains("↑ 128 KB/s"));

        net.layout = SpeedLayout::Stacked;
        let stacked = network_lines(&speed, &net);
        assert_eq!(stacked.len(), 2);
        assert!(stacked[0].starts_with('↓'));
        assert!(stacked[1].starts_with('↑'));

        net.show_labels = true;
        let labelled = network_lines(&speed, &net);
        assert!(labelled[0].starts_with("Down "));
        assert!(labelled[1].starts_with("Up "));

        net.show_upload = false;
        net.layout = SpeedLayout::Inline;
        let down_only = network_lines(&speed, &net);
        assert_eq!(down_only.len(), 1);
        assert!(!down_only[0].contains('↑'));

        net.show_download = false;
        assert!(network_lines(&speed, &net).is_empty());
    }

    #[test]
    fn network_lines_show_offline_without_fake_numbers() {
        let offline = NetworkSpeed {
            available: true,
            connected: false,
            download_bps: 12345.0,
            upload_bps: 6789.0,
            captured_at: 0,
        };
        let net = NetworkSettings::default();
        let lines = network_lines(&offline, &net);
        assert!(lines[0].contains("--"));
        assert!(!lines[0].contains("KB/s"));
        assert!(network_hover_text(&offline, &net).contains("No active network interface"));

        let unavailable = NetworkSpeed::unavailable();
        assert!(network_lines(&unavailable, &net)[0].contains("--"));
        assert!(network_hover_text(&unavailable, &net).contains("unavailable"));
        assert!(network_hover_text(&offline, &net).contains("not an internet speed test"));
    }

    #[test]
    fn tray_button_scales_with_dock_icon_size() {
        assert_eq!(tray_button_size(32.0), 24.0);
        assert!((tray_button_size(46.0) - 29.44).abs() < 0.001);
        assert_eq!(tray_button_size(72.0), 32.0);
    }
}
