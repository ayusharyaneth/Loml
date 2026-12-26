//! Screen implementations, split by page.

mod battery;
mod dashboard;
pub mod disk_lookup;
mod drive_cleaner;
mod memory;
mod settings;
mod wellbeing;

use crate::theme::*;
use crate::widgets::*;
use deryxen_core::battery::{BatterySnapshot, PowerSource};
use deryxen_core::format;
use eframe::egui::{self, Align, Layout, Margin, Stroke, Ui};

/// Page title, subtitle and right-aligned actions.
pub(crate) fn page_header(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    p: &Palette,
    right: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            heading(ui, title, p);
            label(ui, subtitle, font_regular(13.5), p.text_muted);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right(ui);
        });
    });
}

/// Small table cell helper.
pub(crate) fn cell(ui: &mut Ui, text: &str, font: egui::FontId, color: egui::Color32) {
    ui.add(
        egui::Label::new(
            eframe::egui::RichText::new(text.to_string())
                .font(font)
                .color(color),
        )
        .selectable(false),
    );
}

/// Shorten a string to at most `max_chars` characters, ending with an ellipsis.
pub(crate) fn shorten(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Human text for the estimated battery time. Never invents a value.
pub(crate) fn battery_time_text(bat: &BatterySnapshot) -> String {
    if !bat.present {
        return "Unavailable".to_string();
    }
    if bat.charging {
        return match bat.estimated_full_seconds {
            Some(secs) => format!("Full in {}", format::duration(secs as u64)),
            None => "Unavailable".to_string(),
        };
    }
    if bat.power_source == PowerSource::Battery {
        return match bat.remaining_seconds {
            Some(secs) => format!("{} left", format::duration(secs as u64)),
            None => "Unavailable".to_string(),
        };
    }
    if bat.full {
        "Plugged in, full".to_string()
    } else {
        "Unavailable".to_string()
    }
}

/// Warning banner shown when Deryxen is not elevated. Returns true when the user
/// asks to restart as administrator.
pub(crate) fn admin_banner(ui: &mut Ui, p: &Palette) -> bool {
    let mut restart = false;
    egui::Frame::new()
        .fill(p.warning_soft)
        .stroke(Stroke::new(1.0_f32, alpha(p.warning, 110)))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 9.0;
                let (icon_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover());
                paint_icon(ui, icon_rect, Icon::Info, p.warning);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    label(ui, "Administrator rights required", font_semibold(13.5), p.warning);
                    label(
                        ui,
                        "Windows memory cleaning needs elevation. Restart Deryxen as administrator to use it.",
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_ex(
                        ui,
                        "Restart as administrator",
                        Some(Icon::Restart),
                        BtnKind::Secondary,
                        p,
                        true,
                        0.0,
                    )
                    .clicked()
                    {
                        restart = true;
                    }
                });
            });
        });
    restart
}

/// Standard single-line text input.
pub(crate) fn text_edit(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .font(font_regular(13.5))
            .desired_width(width),
    )
}
