//! The floating dock: an immediate egui viewport with a transparent, borderless
//! window anchored above the taskbar of the primary screen.
//!
//! The dock is Windows-only. On other platforms `dock_supported` is false.

use crate::app::{DeryxenApp, PinAction, PinPopup, PINNED_POPUP_TEXT};
use crate::theme::{self, Palette};
use crate::widgets::{self, BtnKind};
use deryxen_core::dock;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};

#[derive(Clone)]
struct DockItem {
    name: String,
    path: String,
    args: Vec<String>,
    icon: Option<TextureHandle>,
    pinned_index: Option<usize>,
    running_index: Option<usize>,
    hwnds: Vec<isize>,
}

#[derive(Clone, Copy, Debug)]
enum DockMenu {
    Open,
    Close,
    Pin,
    Unpin,
}

#[derive(Clone, Copy, Debug)]
enum DockChoice {
    Activate(usize),
    Menu(usize, DockMenu),
    OpenMain,
}

/// Body of the "pinned app" popup. Used by both the dock viewport and the main window.
pub fn pin_popup_body(ui: &mut Ui, p: &Palette, popup: &PinPopup) -> Option<PinAction> {
    let mut action = None;
    widgets::label(ui, "Pinned app", theme::font_semibold(15.0), p.text);
    ui.add_space(6.0);
    widgets::label(ui, PINNED_POPUP_TEXT, theme::font_regular(14.0), p.text);
    ui.add_space(4.0);
    widgets::label(
        ui,
        format!(
            "{} is running in {} window{}. \"Close\" unpins it and asks it to close.",
            popup.name,
            popup.hwnds.len(),
            if popup.hwnds.len() == 1 { "" } else { "s" }
        ),
        theme::font_regular(12.0),
        p.text_muted,
    );
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if widgets::button_ex(ui, "Cancel", None, BtnKind::Secondary, p, true, 98.0).clicked() {
            action = Some(PinAction::Cancel);
        }
        if widgets::button_ex(ui, "Unpin", None, BtnKind::Soft, p, true, 98.0).clicked() {
            action = Some(PinAction::Unpin);
        }
        if widgets::button_ex(ui, "Close", None, BtnKind::Danger, p, true, 98.0).clicked() {
            action = Some(PinAction::Close);
        }
    });
    action
}

impl DeryxenApp {
    pub fn dock_supported(&self) -> bool {
        cfg!(windows)
    }

    fn build_dock_items(&mut self, ctx: &egui::Context) -> Vec<DockItem> {
        let pinned = self.settings.dock.pinned.clone();
        let running = self.running.clone();
        let show_running = self.settings.dock.show_running;
        let mut items = Vec::new();

        for (index, pin) in pinned.iter().enumerate() {
            let running_index = running
                .iter()
                .position(|r| dock::paths_match(&r.process_path, &pin.path));
            let icon = self.icon_for_path(ctx, &pin.path, pin.icon_path.as_deref());
            let hwnds = running_index
                .and_then(|ri| running.get(ri))
                .map(|r| r.windows.iter().map(|w| w.hwnd).collect())
                .unwrap_or_default();
            items.push(DockItem {
                name: pin.name.clone(),
                path: pin.path.clone(),
                args: pin.args.clone(),
                icon,
                pinned_index: Some(index),
                running_index,
                hwnds,
            });
        }

        if show_running {
            for (ri, app) in running.iter().enumerate() {
                if pinned
                    .iter()
                    .any(|p| dock::paths_match(&app.process_path, &p.path))
                {
                    continue;
                }
                let icon = self.icon_for_path(ctx, &app.process_path, None);
                items.push(DockItem {
                    name: app.display_name.clone(),
                    path: app.process_path.clone(),
                    args: Vec::new(),
                    icon,
                    pinned_index: None,
                    running_index: Some(ri),
                    hwnds: app.windows.iter().map(|w| w.hwnd).collect(),
                });
            }
        }
        items
    }

    fn activate_dock_item(&mut self, item: &DockItem) {
        if item.running_index.is_some() {
            if let Some(app) = dock::find_running(&self.running, &item.path) {
                if let Some(hwnd) = app.primary_hwnd() {
                    if let Err(err) = dock::focus_window(hwnd) {
                        self.toast(err, crate::widgets::Tone::Warning);
                    }
                    return;
                }
            }
        }
        if let Err(err) = dock::launch_app(&item.path, &item.args) {
            self.toast(err, crate::widgets::Tone::Danger);
        }
    }

    fn handle_dock_choice(&mut self, choice: DockChoice, items: &[DockItem], ctx: &egui::Context) {
        match choice {
            DockChoice::OpenMain => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            DockChoice::Activate(index) => {
                if let Some(item) = items.get(index) {
                    self.activate_dock_item(item);
                }
            }
            DockChoice::Menu(index, menu) => {
                let Some(item) = items.get(index).cloned() else {
                    return;
                };
                let fresh_hwnds: Vec<isize> = dock::find_running(&self.running, &item.path)
                    .map(|r| r.windows.iter().map(|w| w.hwnd).collect())
                    .unwrap_or_else(|| item.hwnds.clone());
                match menu {
                    DockMenu::Open => self.activate_dock_item(&item),
                    DockMenu::Pin => {
                        if let Some(app) = dock::find_running(&self.running, &item.path).cloned() {
                            self.pin_running(&app);
                        } else {
                            let name = item.name.clone();
                            self.settings
                                .dock
                                .pinned
                                .push(deryxen_core::settings::PinnedApp::new(
                                    name.clone(),
                                    item.path.clone(),
                                ));
                            self.save_settings();
                            self.toast(
                                format!("{name} pinned to the dock."),
                                crate::widgets::Tone::Success,
                            );
                        }
                    }
                    DockMenu::Unpin => {
                        if let Some(idx) = item.pinned_index {
                            self.unpin_by_index(idx);
                        }
                    }
                    DockMenu::Close => {
                        if item.pinned_index.is_some() {
                            if fresh_hwnds.is_empty() {
                                self.toast(
                                    "This pinned app is not running, so there is nothing to close.",
                                    crate::widgets::Tone::Info,
                                );
                            } else {
                                self.pin_popup = Some(PinPopup {
                                    name: item.name.clone(),
                                    pinned_path: item.path.clone(),
                                    hwnds: fresh_hwnds,
                                });
                            }
                        } else if fresh_hwnds.is_empty() {
                            self.toast("The app has already closed.", crate::widgets::Tone::Info);
                            self.refresh_running();
                        } else {
                            self.close_app_windows(&item.name, &fresh_hwnds);
                        }
                    }
                }
            }
        }
    }

    /// Draw the dock viewport. Does nothing when the dock is disabled or unsupported.
    pub fn show_dock(&mut self, ctx: &egui::Context) {
        if !self.dock_supported() || !self.settings.dock.enabled {
            return;
        }
        let p = self.palette.clone();
        let icon_size = self.settings.dock.icon_size as f32;
        let pad = 10.0f32;
        let gap = 6.0f32;
        let sep_extra = 13.0f32;
        let bar_h = icon_size + 24.0;
        let popup_open = self.pin_popup.is_some();
        let popup_extra = if popup_open { 202.0 } else { 0.0 };
        let view_h = bar_h + popup_extra + 2.0;

        let ppp = ctx.pixels_per_point().max(1.0);
        let work = dock::primary_work_area();
        let (work_left, work_w, work_bottom) = match work {
            Some(w) => (
                w.left as f32 / ppp,
                (w.width() as f32 / ppp).max(200.0),
                w.bottom as f32 / ppp,
            ),
            None => (0.0, 1280.0, 1040.0),
        };
        let max_bar_w = (work_w - 32.0).max(icon_size + pad * 2.0);

        let mut items = self.build_dock_items(ctx);
        let first_unpinned = items.iter().position(|it| it.pinned_index.is_none());

        let measure = |items: &[DockItem]| -> (f32, Vec<f32>, Option<usize>) {
            let mut xs = Vec::with_capacity(items.len());
            let mut cursor = 0.0f32;
            let mut first_extra_visible = None;
            for (i, _item) in items.iter().enumerate() {
                if Some(i) == first_unpinned && i > 0 {
                    cursor += sep_extra;
                    first_extra_visible = Some(i);
                }
                xs.push(cursor);
                cursor += icon_size + gap;
            }
            let content = if items.is_empty() {
                230.0
            } else {
                pad * 2.0 + (cursor - gap)
            };
            (content, xs, first_extra_visible)
        };

        let (content_w, _, _) = measure(&items);
        if content_w > max_bar_w && !items.is_empty() {
            // Show as many items as fit on this screen.
            let mut keep = items.len();
            while keep > 0 {
                let (w, _, _) = measure(&items[..keep]);
                if w <= max_bar_w {
                    break;
                }
                keep -= 1;
            }
            items.truncate(keep.max(1));
        }
        // Recompute positions for the final item list.
        let (content_w, xs, first_extra_visible) = measure(&items);
        let bar_w = content_w.min(max_bar_w).max(120.0);

        let bar_x = work_left + ((work_w - bar_w) / 2.0).max(0.0);
        let bottom_y = work_bottom - 8.0;
        let shown_bar_top = bottom_y - bar_h;

        // Auto-hide: keep the dock revealed when the pointer is on it or at the screen edge.
        let mut auto_hidden = false;
        if self.settings.dock.auto_hide && !popup_open {
            if let (Some(w), Some((cx, cy))) = (work, dock::cursor_position()) {
                let show_zone = (cy as f32) >= w.bottom as f32 - 3.0;
                let cursor_logical = Pos2::new(cx as f32 / ppp, cy as f32 / ppp);
                let bar_rect_shown =
                    Rect::from_min_size(Pos2::new(bar_x, shown_bar_top), Vec2::new(bar_w, bar_h));
                let over_bar = bar_rect_shown.expand(5.0).contains(cursor_logical);
                if !show_zone && !over_bar {
                    auto_hidden = true;
                }
            }
        }

        let win_w = if popup_open { bar_w.max(408.0) } else { bar_w };
        let win_x = bar_x - (win_w - bar_w) / 2.0;
        let win_y = if auto_hidden {
            bottom_y - 6.0
        } else {
            bottom_y - view_h
        };

        let dock_id = egui::ViewportId::from_hash_of("deryxen_dock_viewport");
        let mut builder = egui::ViewportBuilder::default()
            .with_title("Deryxen Dock")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_inner_size([win_w, view_h])
            .with_position([win_x, win_y])
            .with_visible(true)
            .with_taskbar(false)
            .with_active(false);
        if self.settings.dock.always_on_top {
            builder = builder.with_always_on_top();
        }

        let modal = self.pin_popup.clone();
        let mut chosen: Option<DockChoice> = None;
        let mut popup_action: Option<PinAction> = None;
        let items_for_render = items.clone();

        ctx.show_viewport_immediate(dock_id, builder, |vctx, _class| {
            egui::CentralPanel::default()
                .frame(
                    Frame::new()
                        .fill(Color32::TRANSPARENT)
                        .inner_margin(Margin::same(0)),
                )
                .show(vctx, |ui| {
                    let full = ui.max_rect();
                    if let Some(popup) = &modal {
                        let popup_rect = Rect::from_min_size(
                            Pos2::new(full.left() + (full.width() - 400.0) / 2.0, full.top()),
                            Vec2::new(400.0, popup_extra - 6.0),
                        );
                        let _ = ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(popup_rect)
                                .layout(Layout::top_down(Align::Center)),
                            |ui| {
                                Frame::new()
                                    .fill(p.surface)
                                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                                    .corner_radius(CornerRadius::same(theme::RADIUS_LG))
                                    .inner_margin(Margin::same(18))
                                    .show(ui, |ui| {
                                        ui.set_width(360.0);
                                        popup_action = pin_popup_body(ui, &p, popup);
                                    });
                            },
                        );
                    }

                    let bar_rect = Rect::from_min_size(
                        Pos2::new(
                            full.left() + (full.width() - bar_w) / 2.0,
                            full.top() + popup_extra,
                        ),
                        Vec2::new(bar_w, bar_h),
                    );
                    let bar_painter = ui.painter().with_clip_rect(full);
                    // Shadow, body, border. One flat Fluent surface, no glass gloss.
                    bar_painter.rect_filled(
                        bar_rect.translate(Vec2::new(0.0, 2.0)).expand(1.0),
                        CornerRadius::same(theme::RADIUS_MD + 5),
                        p.shadow,
                    );
                    bar_painter.rect_filled(
                        bar_rect,
                        CornerRadius::same(theme::RADIUS_MD + 4),
                        p.dock_bar,
                    );
                    bar_painter.rect_stroke(
                        bar_rect,
                        CornerRadius::same(theme::RADIUS_MD + 4),
                        Stroke::new(1.0_f32, p.border_strong),
                        StrokeKind::Inside,
                    );

                    if items_for_render.is_empty() {
                        let hint = "No pinned apps. Click to open Deryxen.";
                        bar_painter.text(
                            bar_rect.center(),
                            Align2::CENTER_CENTER,
                            hint,
                            theme::font_medium(12.5),
                            p.text_muted,
                        );
                        let resp =
                            ui.interact(bar_rect, ui.id().with("dock_empty"), Sense::click());
                        if resp.clicked() {
                            chosen = Some(DockChoice::OpenMain);
                        }
                        let _ = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        return;
                    }

                    // Separator before the first running-only app.
                    if let Some(i) = first_extra_visible {
                        if i > 0 && i < items_for_render.len() {
                            let sep_x =
                                bar_rect.left() + pad + xs[i] - sep_extra / 2.0 - gap / 2.0 + 1.0;
                            bar_painter.line_segment(
                                [
                                    Pos2::new(sep_x, bar_rect.top() + 14.0),
                                    Pos2::new(sep_x, bar_rect.bottom() - 14.0),
                                ],
                                Stroke::new(1.0_f32, p.border_strong),
                            );
                        }
                    }

                    for (i, item) in items_for_render.iter().enumerate() {
                        let x = bar_rect.left() + pad + xs[i];
                        let base = Rect::from_min_size(
                            Pos2::new(x, bar_rect.top() + 9.0),
                            Vec2::splat(icon_size),
                        );
                        let id = ui.id().with(("dock_item", i));
                        let resp = ui.interact(base.expand(3.0), id, Sense::click());
                        let hovered = resp.hovered();
                        let t = ui.ctx().animate_bool_with_time(
                            id.with("hover"),
                            hovered,
                            theme::MOTION_FAST,
                        );
                        let tile = base.translate(Vec2::new(0.0, -1.5 * t));
                        let painter = ui.painter().with_clip_rect(full);
                        let radius =
                            CornerRadius::same((icon_size * 0.22).round().clamp(6.0, 14.0) as u8);
                        // Taskbar-style tiles stay quiet until hovered.
                        if hovered {
                            painter.rect_filled(tile, radius, p.dock_tile_hover);
                        } else if item.icon.is_none() {
                            painter.rect_filled(tile, radius, p.dock_tile);
                        }
                        if hovered {
                            painter.rect_stroke(
                                tile,
                                radius,
                                Stroke::new(1.0_f32, p.border_strong),
                                StrokeKind::Inside,
                            );
                        }
                        if let Some(texture) = &item.icon {
                            let inset = (icon_size * 0.14).clamp(4.0, 10.0);
                            let image_rect = tile.shrink(inset);
                            painter.image(
                                texture.id(),
                                image_rect,
                                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            // Monogram fallback: never leave an empty tile.
                            let palette_cycle = [p.accent, p.info, p.warning, p.success];
                            let hash = item
                                .path
                                .bytes()
                                .fold(0u32, |acc, b| acc.wrapping_mul(33).wrapping_add(b as u32));
                            let tone = palette_cycle[(hash as usize) % palette_cycle.len()];
                            painter.rect_filled(
                                tile,
                                radius,
                                egui::Color32::from_rgba_unmultiplied(
                                    tone.r(),
                                    tone.g(),
                                    tone.b(),
                                    36,
                                ),
                            );
                            painter.text(
                                tile.center(),
                                Align2::CENTER_CENTER,
                                item.name
                                    .chars()
                                    .next()
                                    .unwrap_or('?')
                                    .to_uppercase()
                                    .to_string(),
                                theme::font_semibold(icon_size * 0.38),
                                tone,
                            );
                        }
                        // Windows 11 taskbar style: a short pill under a running
                        // app, a small quiet dot for a pinned app that is not open.
                        if item.running_index.is_some() {
                            let pill = Rect::from_center_size(
                                Pos2::new(base.center().x, bar_rect.bottom() - 7.0),
                                Vec2::new((icon_size * 0.32).clamp(10.0, 18.0), 3.0),
                            );
                            painter.rect_filled(pill, CornerRadius::same(2), p.accent);
                        } else {
                            painter.circle_filled(
                                Pos2::new(base.center().x, bar_rect.bottom() - 7.0),
                                1.6,
                                egui::Color32::from_rgba_unmultiplied(
                                    p.text_muted.r(),
                                    p.text_muted.g(),
                                    p.text_muted.b(),
                                    150,
                                ),
                            );
                        }

                        let status =
                            match (item.pinned_index.is_some(), item.running_index.is_some()) {
                                (true, true) => "Pinned, running",
                                (true, false) => "Pinned, not running",
                                (false, true) => "Running",
                                (false, false) => "",
                            };
                        let resp = resp.on_hover_text(format!("{}\n{}", item.name, status));
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                        let mut menu_action: Option<DockMenu> = None;
                        resp.context_menu(|ui| {
                            ui.set_min_width(170.0);
                            let open_label = if item.running_index.is_some() {
                                "Bring to front"
                            } else {
                                "Open"
                            };
                            if ui.button(open_label).clicked() {
                                menu_action = Some(DockMenu::Open);
                                ui.close_menu();
                            }
                            if item.running_index.is_some() && ui.button("Close").clicked() {
                                menu_action = Some(DockMenu::Close);
                                ui.close_menu();
                            }
                            ui.separator();
                            if item.pinned_index.is_some() {
                                if ui.button("Unpin from dock").clicked() {
                                    menu_action = Some(DockMenu::Unpin);
                                    ui.close_menu();
                                }
                            } else if ui.button("Pin to dock").clicked() {
                                menu_action = Some(DockMenu::Pin);
                                ui.close_menu();
                            }
                        });

                        if let Some(menu) = menu_action {
                            chosen = Some(DockChoice::Menu(i, menu));
                        } else if resp.clicked() {
                            chosen = Some(DockChoice::Activate(i));
                        }
                    }
                });
        });

        if let Some(action) = popup_action {
            self.resolve_pin_popup(action);
            ctx.request_repaint();
        }
        if let Some(choice) = chosen {
            self.handle_dock_choice(choice, &items, ctx);
        }
    }
}
