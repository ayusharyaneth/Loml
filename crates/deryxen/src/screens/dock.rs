//! Dock settings screen: live preview, behaviour, pinned apps and running apps.

use super::{page_header, shorten, text_edit};
use crate::app::{DeryxenApp, PinPopup, Screen};
use crate::dock_window::{clock_texts, draw_memory_ring, ClockMode};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use deryxen_core::dock;
use deryxen_core::settings::expand_env_vars;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};
use std::time::Instant;

enum PinRowAction {
    Up,
    Down,
    Remove,
}

enum RunAction {
    Pin,
    Unpin(usize),
    Close,
}

fn paint_app_tile(ui: &Ui, rect: Rect, p: &Palette, icon: Option<&TextureHandle>, name: &str) {
    let painter = ui.painter().with_clip_rect(rect);
    let radius = CornerRadius::same(9);
    painter.rect_filled(rect, radius, p.dock_tile);
    if let Some(texture) = icon {
        painter.image(
            texture.id(),
            rect.shrink(4.0),
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let tone = p.info;
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            name.chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string(),
            font_semibold(16.0),
            tone,
        );
    }
}

impl DeryxenApp {
    pub(crate) fn dock_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let supported = self.dock_supported();
        let dock_enabled = self.settings.dock.enabled;
        let show_running = self.settings.dock.show_running;
        let pinned_count = self.settings.dock.pinned.len();
        let running_count = self.running.len();

        page_header(ui, "Dock", Screen::Dock.subtitle(), &p, |ui| {
            if dock_enabled && supported {
                widgets::status_pill(ui, "Dock active", Tone::Success, &p);
            } else if dock_enabled {
                widgets::status_pill(ui, "Windows only", Tone::Warning, &p);
            } else {
                widgets::status_pill(ui, "Dock off", Tone::Neutral, &p);
            }
        });
        ui.add_space(16.0);

        if !supported {
            Frame::new()
                .fill(p.info_soft)
                .stroke(Stroke::new(1.0_f32, alpha(p.info, 100)))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    widgets::label(
                        ui,
                        "The floating dock is available in the Windows build. You can still prepare pinned apps here.",
                        font_regular(13.0),
                        p.text,
                    );
                });
            ui.add_space(12.0);
        }

        // Collect preview icons and live memory state before entering the card closure.
        let pins = self.settings.dock.pinned.clone();
        let running = self.running.clone();
        let mem = self.memory;
        let show_memory = self.settings.dock.show_memory;
        let show_clock = self.settings.dock.show_clock;
        let settings_wireless = self.settings.wireless.clone();
        let now_epoch = chrono::Local::now().timestamp();
        let preview_devs: Vec<deryxen_core::wireless::WirelessDevice> =
            crate::wireless_ui::dock_devices(&self.wireless, &settings_wireless)
                .into_iter()
                .cloned()
                .collect();
        let mem_flash = self
            .memory_flash_until
            .map(|until| {
                (until
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32()
                    / 0.45)
                    .clamp(0.0, 1.0)
            })
            .unwrap_or(0.0);
        let mut preview: Vec<(String, Option<TextureHandle>, bool)> = Vec::new();
        for pin in pins.iter().take(10) {
            let is_running = running
                .iter()
                .any(|r| dock::paths_match(&r.process_path, &pin.path));
            let icon = self.icon_for_path(ui.ctx(), &pin.path, pin.icon_path.as_deref());
            preview.push((pin.name.clone(), icon, is_running));
        }
        if show_running && preview.len() < 14 {
            for app in running
                .iter()
                .filter(|r| {
                    !pins
                        .iter()
                        .any(|pin| dock::paths_match(&r.process_path, &pin.path))
                })
                .take(14 - preview.len())
            {
                let icon = self.icon_for_path(ui.ctx(), &app.process_path, None);
                preview.push((app.display_name.clone(), icon, true));
            }
        }

        // ------------------------------------------------------------
        // Live preview
        // ------------------------------------------------------------
        widgets::card_frame(&p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::card_title(
                    ui,
                    "Dock preview",
                    Some("The live dock floats above the taskbar at the bottom of your primary screen."),
                    &p,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::button_ex(ui, "Refresh apps", Some(Icon::Restart), BtnKind::Ghost, &p, true, 0.0).clicked() {
                        self.refresh_running();
                    }
                });
            });
            ui.add_space(12.0);

            let strip_h = 136.0;
            let (strip, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), strip_h), Sense::hover());
            let painter = ui.painter().with_clip_rect(strip);
            let strip_fill = if p.is_dark {
                Color32::from_rgb(26, 26, 26)
            } else {
                Color32::from_rgb(235, 235, 235)
            };
            painter.rect_filled(strip, CornerRadius::same(RADIUS_MD), strip_fill);
            painter.rect_stroke(
                strip,
                CornerRadius::same(RADIUS_MD),
                Stroke::new(1.0_f32, p.border),
                StrokeKind::Inside,
            );
            // Faint desktop horizon and taskbar hint.
            painter.line_segment(
                [
                    Pos2::new(strip.left() + 14.0, strip.bottom() - 7.0),
                    Pos2::new(strip.right() - 14.0, strip.bottom() - 7.0),
                ],
                Stroke::new(1.0_f32, alpha(p.text, 16)),
            );
            painter.text(
                Pos2::new(strip.left() + 14.0, strip.top() + 11.0),
                Align2::LEFT_TOP,
                "Bottom of the primary screen",
                font_medium(11.5),
                p.text_faint,
            );

            let tile = 38.0f32;
            let gap = 6.0f32;
            let pad = 10.0f32;
            let bar_h = 54.0f32;
            let max_items = 14usize;
            let sep_extra = 13.0f32;
            let avail_w = (strip.width() - 28.0).max(120.0);

            // Right-side cluster: memory ring plus local date and time, matching the dock.
            let now = chrono::Local::now();
            let (time_text, date_text) = clock_texts(&now);
            let time_font = font_semibold(13.0);
            let date_font = font_regular(11.0);
            let measure_text = |text: &str, font: &egui::FontId| -> f32 {
                ui.ctx().fonts(|f| {
                    f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
                        .size()
                        .x
                })
            };
            let time_w = measure_text(&time_text, &time_font);
            let date_w = measure_text(&date_text, &date_font);
            let full_text_w = time_w.max(date_w);
            let mem_d = if show_memory {
                (tile * 0.68).clamp(24.0, 44.0)
            } else {
                0.0
            };
            let cluster_width = |text_w: f32| -> f32 {
                let mut w = 0.0f32;
                if show_memory {
                    w += mem_d;
                }
                if text_w > 0.0 {
                    if show_memory {
                        w += gap;
                    }
                    w += text_w;
                }
                w
            };
            // Wireless indicators sit between apps and the memory ring.
            let preview_icon_d = (tile * 0.50).clamp(14.0, 24.0);
            let preview_gap = crate::wireless_ui::INDICATOR_GAP;
            let preview_widths: Vec<f32> = preview_devs
                .iter()
                .map(|d| {
                    crate::wireless_ui::indicator_width(
                        ui.ctx(),
                        d,
                        &settings_wireless,
                        now_epoch,
                        preview_icon_d,
                    )
                })
                .collect();
            let preview_overflow_w =
                crate::wireless_ui::overflow_width(ui.ctx(), preview_devs.len().max(1));
            let right_full_w = cluster_width(full_text_w);
            let right_sep_full = if right_full_w > 0.0 { sep_extra } else { 0.0 };
            let max_dev_budget = (avail_w
                - pad * 2.0
                - right_sep_full
                - right_full_w
                - tile
                - sep_extra)
                .max(0.0);
            let dev_fit = crate::wireless_ui::fit_indicators(
                max_dev_budget,
                &preview_widths,
                preview_gap,
                preview_overflow_w,
            );
            let dev_cluster_w = dev_fit.total_width;
            let dev_sep = if dev_cluster_w > 0.0 { sep_extra } else { 0.0 };
            let mut clock_mode = ClockMode::None;
            if show_clock {
                for (mode, tw) in [
                    (ClockMode::Full, full_text_w),
                    (ClockMode::TimeOnly, time_w),
                    (ClockMode::None, 0.0f32),
                ] {
                    let cw = cluster_width(tw);
                    let sep = if cw > 0.0 { sep_extra } else { 0.0 };
                    let budget = avail_w - pad * 2.0 - sep - cw - dev_sep - dev_cluster_w;
                    let need = if preview.is_empty() { 230.0 } else { tile };
                    if budget >= need {
                        clock_mode = mode;
                        break;
                    }
                }
            }
            let clock_text_w = match clock_mode {
                ClockMode::Full => full_text_w,
                ClockMode::TimeOnly => time_w,
                ClockMode::None => 0.0,
            };
            let cluster_w = cluster_width(clock_text_w);
            let sep_reserve = if cluster_w > 0.0 { sep_extra } else { 0.0 };
            let items_budget =
                (avail_w - pad * 2.0 - sep_reserve - cluster_w - dev_sep - dev_cluster_w).max(0.0);
            let max_fit = if items_budget < tile {
                0
            } else {
                ((items_budget + gap) / (tile + gap)).floor() as usize
            };
            let shown: Vec<&(String, Option<TextureHandle>, bool)> =
                preview.iter().take(max_items.min(max_fit)).collect();
            let items_part_w = if shown.is_empty() {
                pad * 2.0 + items_budget.clamp(0.0, 230.0)
            } else {
                pad * 2.0
                    + shown.len() as f32 * tile
                    + (shown.len().saturating_sub(1)) as f32 * gap
            };
            let content_w = items_part_w + dev_sep + dev_cluster_w + sep_reserve + cluster_w;
            let bar_w = content_w.min(avail_w).max(120.0);
            let bar = Rect::from_min_size(
                Pos2::new(strip.center().x - bar_w / 2.0, strip.bottom() - 12.0 - bar_h),
                Vec2::new(bar_w, bar_h),
            );
            let cluster_right = bar.right() - pad;
            let cluster_left = cluster_right - cluster_w;
            painter.rect_filled(
                bar.translate(Vec2::new(0.0, 2.0)),
                CornerRadius::same(14),
                p.shadow,
            );
            painter.rect_filled(bar, CornerRadius::same(12), p.dock_bar);
            painter.rect_stroke(
                bar,
                CornerRadius::same(12),
                Stroke::new(1.0_f32, p.border_strong),
                StrokeKind::Inside,
            );

            if shown.is_empty() {
                let hint = if preview.is_empty() {
                    "No pinned apps yet"
                } else {
                    "Click to open Deryxen"
                };
                let hint_area = Rect::from_min_max(
                    Pos2::new(bar.left() + pad, bar.top()),
                    Pos2::new(
                        (cluster_left - sep_reserve).max(bar.left() + pad + 1.0),
                        bar.bottom(),
                    ),
                );
                painter.text(
                    hint_area.center(),
                    Align2::CENTER_CENTER,
                    hint,
                    font_medium(12.0),
                    p.text_muted,
                );
            } else {
                for (i, (name, texture, is_running)) in shown.iter().enumerate() {
                    let x = bar.left() + pad + i as f32 * (tile + gap);
                    let tile_rect = Rect::from_min_size(Pos2::new(x, bar.top() + 8.0), Vec2::splat(tile));
                    painter.rect_filled(tile_rect, CornerRadius::same(RADIUS_MD), p.dock_tile);
                    if let Some(texture) = texture {
                        painter.image(
                            texture.id(),
                            tile_rect.shrink(6.0),
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        let tone = if p.is_dark { p.accent } else { p.accent_text };
                        painter.text(
                            tile_rect.center(),
                            Align2::CENTER_CENTER,
                            name.chars().next().unwrap_or('?').to_uppercase().to_string(),
                            font_semibold(16.0),
                            tone,
                        );
                    }
                    if *is_running {
                        // Windows 11 style running pill under the tile.
                        let pill = Rect::from_center_size(
                            Pos2::new(tile_rect.center().x, bar.bottom() - 6.5),
                            Vec2::new(12.0, 3.0),
                        );
                        painter.rect_filled(pill, CornerRadius::same(2), p.accent);
                    } else {
                        painter.circle_filled(
                            Pos2::new(tile_rect.center().x, bar.bottom() - 6.5),
                            1.6,
                            alpha(p.text_muted, 150),
                        );
                    }
                }
            }

            // Wireless battery indicators, left of the memory ring.
            if dev_cluster_w > 0.0 {
                let dev_left = cluster_left - sep_reserve - dev_cluster_w;
                let mut x = dev_left;
                for (i, dev) in preview_devs.iter().enumerate() {
                    if i >= dev_fit.shown {
                        break;
                    }
                    let r = Rect::from_min_size(
                        Pos2::new(x, bar.top() + 8.0),
                        Vec2::new(preview_widths[i].max(1.0), bar_h - 16.0),
                    );
                    crate::wireless_ui::paint_indicator(
                        &painter,
                        r,
                        dev,
                        &settings_wireless,
                        now_epoch,
                        preview_icon_d,
                        &p,
                        false,
                    );
                    x += preview_widths[i] + preview_gap;
                }
                if dev_fit.overflow_shown {
                    let r = Rect::from_min_size(
                        Pos2::new(x, bar.center().y - 10.0),
                        Vec2::new(preview_overflow_w, 20.0),
                    );
                    crate::wireless_ui::paint_overflow_chip(&painter, r, dev_fit.overflow, &p);
                }
                let sep_x = dev_left - (gap + sep_extra) / 2.0;
                if sep_x > bar.left() + 8.0 {
                    painter.line_segment(
                        [
                            Pos2::new(sep_x, bar.top() + 11.0),
                            Pos2::new(sep_x, bar.bottom() - 11.0),
                        ],
                        Stroke::new(1.0_f32, p.border_strong),
                    );
                }
            }

            // Separator, memory ring and clock on the right side of the preview bar.
            if cluster_w > 0.0 {
                let sep_x = cluster_left - (gap + sep_extra) / 2.0;
                if sep_x > bar.left() + 8.0 {
                    painter.line_segment(
                        [
                            Pos2::new(sep_x, bar.top() + 11.0),
                            Pos2::new(sep_x, bar.bottom() - 11.0),
                        ],
                        Stroke::new(1.0_f32, p.border_strong),
                    );
                }
            }
            if show_memory {
                let mem_rect = Rect::from_center_size(
                    Pos2::new(cluster_left + mem_d / 2.0, bar.center().y),
                    Vec2::splat(mem_d),
                );
                draw_memory_ring(ui, &painter, &mem_rect, &p, mem, mem_flash);
            }
            if clock_text_w > 0.0 {
                let cy = bar.center().y;
                if clock_mode == ClockMode::Full {
                    painter.text(
                        Pos2::new(cluster_right, cy - 6.5),
                        Align2::RIGHT_CENTER,
                        &time_text,
                        time_font.clone(),
                        p.text,
                    );
                    painter.text(
                        Pos2::new(cluster_right, cy + 7.5),
                        Align2::RIGHT_CENTER,
                        &date_text,
                        date_font.clone(),
                        p.text_muted,
                    );
                } else {
                    painter.text(
                        Pos2::new(cluster_right, cy),
                        Align2::RIGHT_CENTER,
                        &time_text,
                        time_font.clone(),
                        p.text,
                    );
                }
            }
            ui.add_space(8.0);
            widgets::label(
                ui,
                "Click a dock icon to open or focus its app. Right-click for close, pin and unpin. The bar under an icon marks a running app. Wireless device battery indicators sit between the apps and the memory ring, and the clock is on the far right.",
                font_regular(12.0),
                p.text_muted,
            );
        });

        ui.add_space(16.0);

        // ------------------------------------------------------------
        // Behaviour
        // ------------------------------------------------------------
        widgets::card_frame(&p).show(ui, |ui| {
            widgets::card_title(ui, "Dock behavior", Some("How the dock behaves on screen."), &p);
            ui.add_space(4.0);
            let mut changed = false;
            changed |= widgets::toggle_row(
                ui,
                "Show the dock",
                "Keep the floating dock on screen while Deryxen runs.",
                &mut self.settings.dock.enabled,
                &p,
            );
            changed |= widgets::toggle_row(
                ui,
                "Auto-hide",
                "Hide the dock below the desktop edge and reveal it when the pointer reaches the bottom edge.",
                &mut self.settings.dock.auto_hide,
                &p,
            );
            changed |= widgets::toggle_row(
                ui,
                "Always on top",
                "Keep the dock above normal windows.",
                &mut self.settings.dock.always_on_top,
                &p,
            );
            changed |= widgets::toggle_row(
                ui,
                "Show running apps",
                "Add apps with open windows that are not pinned, after your pinned apps.",
                &mut self.settings.dock.show_running,
                &p,
            );
            changed |= widgets::toggle_row(
                ui,
                "Show memory usage",
                "Show the memory usage ring on the right side of the dock. Hover it for details.",
                &mut self.settings.dock.show_memory,
                &p,
            );
            changed |= widgets::toggle_row(
                ui,
                "Show clock",
                "Show the local time and date on the right side of the dock.",
                &mut self.settings.dock.show_clock,
                &p,
            );
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                widgets::label(ui, "Icon size", font_medium(14.0), p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::label(
                        ui,
                        format!("{} px", self.settings.dock.icon_size),
                        font_mono_medium(12.5),
                        p.text,
                    );
                    let slider = egui::Slider::new(&mut self.settings.dock.icon_size, 32..=72)
                        .show_value(false);
                    if ui.add(slider).changed() {
                        changed = true;
                    }
                });
            });
            if changed {
                self.save_settings();
            }
        });

        ui.add_space(16.0);

        // ------------------------------------------------------------
        // Pinned apps + running apps
        // ------------------------------------------------------------
        let avail = ui.available_width();
        let left_w = (avail * 0.55 - 7.0).max(360.0);
        let right_w = (avail - left_w - 14.0).max(280.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;

            // Pinned apps card.
            ui.allocate_ui_with_layout(Vec2::new(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::card_title(ui, "Pinned apps", Some("Always shown on the dock, in this order."), &p);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::status_pill(ui, &format!("{pinned_count} pinned"), Tone::Accent, &p);
                        });
                    });
                    ui.add_space(10.0);

                    let len = self.settings.dock.pinned.len();
                    if len == 0 {
                        widgets::empty_state(
                            ui,
                            "No pinned apps",
                            "Add an app below, or pin a running app from the list on the right.",
                            &p,
                        );
                    }
                    for idx in 0..len {
                        let pin = self.settings.dock.pinned[idx].clone();
                        let icon = self.icon_for_path(ui.ctx(), &pin.path, pin.icon_path.as_deref());
                        let expanded = expand_env_vars(&pin.path);
                        let mut action: Option<PinRowAction> = None;
                        Frame::new()
                            .fill(p.surface_alt)
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .corner_radius(CornerRadius::same(RADIUS_SM))
                            .inner_margin(Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    let (tile_rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                                    paint_app_tile(ui, tile_rect, &p, icon.as_ref(), &pin.name);
                                    let text_w = (ui.available_width() - 108.0).max(80.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(text_w, 0.0),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(text_w);
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            widgets::label(ui, shorten(&pin.name, 26), font_medium(13.5), p.text);
                                            widgets::label(ui, shorten(&expanded, 38), font_regular(11.0), p.text_faint);
                                        },
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        if widgets::icon_button(ui, Icon::Trash, "Unpin and remove", &p, true, Tone::Danger).clicked() {
                                            action = Some(PinRowAction::Remove);
                                        }
                                        if widgets::icon_button(ui, Icon::ArrowDown, "Move down", &p, idx + 1 < len, Tone::Neutral).clicked() {
                                            action = Some(PinRowAction::Down);
                                        }
                                        if widgets::icon_button(ui, Icon::ArrowUp, "Move up", &p, idx > 0, Tone::Neutral).clicked() {
                                            action = Some(PinRowAction::Up);
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                        match action {
                            Some(PinRowAction::Up) => self.move_pinned(idx, -1),
                            Some(PinRowAction::Down) => self.move_pinned(idx, 1),
                            Some(PinRowAction::Remove) => self.unpin_by_index(idx),
                            None => {}
                        }
                    }

                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(8.0);
                    widgets::label(ui, "Add an app", font_medium(13.5), p.text);
                    let avail_inner = ui.available_width();
                    let browse_w = 86.0;
                    let path_w = (avail_inner - 118.0 - browse_w - 24.0).max(100.0);
                    let mut browse = false;
                    ui.horizontal(|ui| {
                        text_edit(ui, &mut self.new_pin_name, "Name (optional)", 118.0);
                        text_edit(ui, &mut self.new_pin_path, r"C:\Path\To\App.exe", path_w);
                        if widgets::button(ui, "Browse…", BtnKind::Secondary, &p, true).clicked() {
                            browse = true;
                        }
                    });
                    if browse {
                        if let Some(file) = rfd::FileDialog::new()
                            .set_title("Choose an app to pin")
                            .add_filter("Applications", &["exe", "com", "bat", "cmd"])
                            .pick_file()
                        {
                            self.new_pin_path = file.to_string_lossy().to_string();
                            if self.new_pin_name.trim().is_empty() {
                                let file_name = file
                                    .file_name()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                self.new_pin_name = dock::friendly_name(&file_name);
                            }
                        }
                    }
                    ui.add_space(4.0);
                    if widgets::button_ex(ui, "Pin app", Some(Icon::Plus), BtnKind::Primary, &p, true, 0.0).clicked() {
                        self.pin_manual();
                    }
                    widgets::label(
                        ui,
                        "Use an .exe path for the best results. Pinned apps can be reordered with the arrow buttons.",
                        font_regular(11.5),
                        p.text_faint,
                    );
                });
            });

            // Running apps card.
            ui.allocate_ui_with_layout(Vec2::new(right_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(right_w);
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::card_title(ui, "Running now", Some("Windows with a visible title bar."), &p);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::status_pill(ui, &format!("{running_count} apps"), Tone::Info, &p);
                        });
                    });
                    ui.add_space(10.0);

                    if running.is_empty() {
                        widgets::empty_state(
                            ui,
                            "No running apps found",
                            "Open an app with a normal window and it will appear here. Tool windows and Deryxen itself are excluded.",
                            &p,
                        );
                    } else {
                        for app in running.iter().take(9) {
                            let pinned_idx = self
                                .settings
                                .dock
                                .pinned
                                .iter()
                                .position(|pin| dock::paths_match(&app.process_path, &pin.path));
                            let icon = self.icon_for_path(ui.ctx(), &app.process_path, None);
                            let hwnds: Vec<isize> = app.windows.iter().map(|w| w.hwnd).collect();
                            let mut action: Option<RunAction> = None;
                            Frame::new()
                                .fill(p.surface_alt)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .corner_radius(CornerRadius::same(RADIUS_SM))
                                .inner_margin(Margin::symmetric(9, 6))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        let (tile_rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                                        paint_app_tile(ui, tile_rect, &p, icon.as_ref(), &app.display_name);
                                        let text_w = (ui.available_width() - 128.0).max(64.0);
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(text_w, 0.0),
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                ui.set_width(text_w);
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                widgets::label(ui, shorten(&app.display_name, 20), font_medium(12.5), p.text);
                                                widgets::label(
                                                    ui,
                                                    format!("{} ({} window{})", shorten(&app.process_name, 16), app.window_count(), if app.window_count() == 1 { "" } else { "s" }),
                                                    font_regular(10.5),
                                                    p.text_faint,
                                                );
                                            },
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            if widgets::button(ui, "Close", BtnKind::DangerGhost, &p, true).clicked() {
                                                action = Some(RunAction::Close);
                                            }
                                            if let Some(idx) = pinned_idx {
                                                if widgets::button(ui, "Unpin", BtnKind::Secondary, &p, true).clicked() {
                                                    action = Some(RunAction::Unpin(idx));
                                                }
                                            } else if widgets::button(ui, "Pin", BtnKind::Soft, &p, true).clicked() {
                                                action = Some(RunAction::Pin);
                                            }
                                        });
                                    });
                                });
                            ui.add_space(6.0);
                            match action {
                                Some(RunAction::Pin) => self.pin_running(app),
                                Some(RunAction::Unpin(idx)) => self.unpin_by_index(idx),
                                Some(RunAction::Close) => {
                                    if let Some(idx) = pinned_idx {
                                        let pin = self.settings.dock.pinned[idx].clone();
                                        self.pin_popup = Some(PinPopup {
                                            name: app.display_name.clone(),
                                            pinned_path: pin.path,
                                            hwnds,
                                        });
                                    } else {
                                        self.close_app_windows(&app.display_name, &hwnds);
                                    }
                                }
                                None => {}
                            }
                        }
                        if running.len() > 9 {
                            widgets::label(
                                ui,
                                format!("+ {} more running app(s) are on the dock.", running.len() - 9),
                                font_regular(12.0),
                                p.text_muted,
                            );
                        }
                    }
                });
            });
        });
    }
}
