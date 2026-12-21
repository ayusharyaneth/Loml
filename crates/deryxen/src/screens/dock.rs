//! Dock settings screen: live preview, behaviour, pinned apps and running apps.

use super::{page_header, shorten, text_edit};
use crate::app::{DeryxenApp, PinPopup, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use deryxen_core::dock;
use deryxen_core::settings::expand_env_vars;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};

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

        // Collect preview icons before entering the card closure.
        let pins = self.settings.dock.pinned.clone();
        let running = self.running.clone();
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
            let shown: Vec<&(String, Option<TextureHandle>, bool)> = preview.iter().take(max_items).collect();
            let content_w = if shown.is_empty() {
                230.0
            } else {
                pad * 2.0 + shown.len() as f32 * tile + (shown.len().saturating_sub(1)) as f32 * gap
            };
            let bar_w = content_w.min((strip.width() - 28.0).max(120.0));
            let bar = Rect::from_min_size(
                Pos2::new(strip.center().x - bar_w / 2.0, strip.bottom() - 12.0 - bar_h),
                Vec2::new(bar_w, bar_h),
            );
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
                painter.text(
                    bar.center(),
                    Align2::CENTER_CENTER,
                    "No pinned apps yet",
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
            ui.add_space(8.0);
            widgets::label(
                ui,
                "Click a dock icon to open or focus its app. Right-click for close, pin and unpin. The bar under an icon marks a running app.",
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
