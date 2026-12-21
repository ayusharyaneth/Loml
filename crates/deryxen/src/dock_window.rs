//! The floating dock: an immediate egui viewport with a transparent, borderless
//! window anchored above the taskbar of the primary screen.
//!
//! The dock is Windows-only. On other platforms `dock_supported` is false.

use crate::app::{DeryxenApp, PinAction, PinPopup, PINNED_POPUP_TEXT};
use crate::dock_widgets;
use crate::theme::{self, Palette};
use crate::widgets::{self, BtnKind};
use chrono::Timelike;
use deryxen_core::clock::{self, ClockText};
use deryxen_core::dock;
use deryxen_core::format;
use deryxen_core::memory::MemoryStats;
use deryxen_core::settings::{DockComponent, DockSettings};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};
use std::collections::HashMap;
use std::time::{Duration, Instant};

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

/// Local date and time for the dock, formatted from the user's preferences.
/// Date and time can be hidden and formatted independently.
pub(crate) fn clock_texts(
    now: &chrono::DateTime<chrono::Local>,
    dock_settings: &DockSettings,
) -> ClockText {
    clock::format_clock(
        now.naive_local(),
        dock_settings.date_format,
        dock_settings.time_format,
        dock::system_uses_24_hour_time(),
        dock_settings.show_date,
        dock_settings.show_clock,
        dock_settings.show_seconds,
    )
}

fn draw_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    frac: f32,
    stroke_w: f32,
    color: Color32,
) {
    let frac = frac.clamp(0.0, 1.0);
    let steps = ((frac * 64.0).ceil() as usize).max(2);
    let start_angle = -std::f32::consts::FRAC_PI_2;
    let sweep = frac * std::f32::consts::TAU;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start_angle + sweep * (i as f32 / steps as f32);
        pts.push(center + Vec2::new(a.cos(), a.sin()) * radius);
    }
    if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
        painter.circle_filled(first, stroke_w * 0.5, color);
        if frac < 0.999 {
            painter.circle_filled(last, stroke_w * 0.5, color);
        }
    }
    painter.add(egui::Shape::line(pts, Stroke::new(stroke_w, color)));
}

/// Compact memory ring: track, animated arc and the percentage in the middle.
pub(crate) fn draw_memory_ring(
    ui: &Ui,
    painter: &egui::Painter,
    rect: &Rect,
    p: &Palette,
    mem: MemoryStats,
    flash: f32,
) -> egui::Response {
    let mem_id = ui.id().with("dock_mem_ring");
    let resp = ui.interact(rect.expand(4.0), mem_id, Sense::click());
    let hovered = resp.hovered();
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(mem_id.with("hover"), hovered, theme::MOTION_FAST);
    if hover_t > 0.0 {
        painter.circle_filled(
            rect.center(),
            rect.width() * 0.5 + 4.0,
            Color32::from_rgba_unmultiplied(
                p.dock_tile_hover.r(),
                p.dock_tile_hover.g(),
                p.dock_tile_hover.b(),
                (hover_t * 170.0) as u8,
            ),
        );
    }
    let stroke_w = (rect.width() * 0.14).clamp(2.5, 4.0);
    let radius = rect.width() * 0.5 - stroke_w * 0.5 - 0.5;
    painter.circle_stroke(rect.center(), radius, Stroke::new(stroke_w, p.gauge_track));
    let valid = mem.total_bytes > 0;
    let pct_font = theme::font_mono_medium((rect.width() * 0.34).clamp(9.0, 14.5));
    if valid {
        let percent = mem.used_percent.clamp(0.0, 100.0);
        let frac = percent / 100.0;
        let smooth = ui
            .ctx()
            .animate_value_with_time(mem_id.with("value"), frac, 0.40);
        let base = if percent >= 90.0 {
            p.danger
        } else if percent >= 80.0 {
            p.warning
        } else {
            p.success
        };
        let color = if flash > 0.0 {
            base.lerp_to_gamma(Color32::WHITE, 0.30 * flash)
        } else {
            base
        };
        if smooth > 0.002 {
            draw_arc(painter, rect.center(), radius, smooth, stroke_w, color);
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("{}", percent.round() as u32),
            pct_font,
            p.text,
        );
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "--",
            pct_font,
            p.text_muted,
        );
    }
    if flash > 0.0 {
        ui.ctx().request_repaint();
    }
    let tooltip = if valid {
        format!(
            "Memory Cleaner\nUsed: {}\nAvailable: {}\nTotal: {}\nUtilization: {:.1}%\nClick to optimize memory",
            format::bytes(mem.used_bytes),
            format::bytes(mem.available_bytes),
            format::bytes(mem.total_bytes),
            mem.used_percent
        )
    } else {
        "Memory Cleaner\nMemory statistics are not available right now.".to_string()
    };
    resp.on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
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
        let popup_extra: f32 = if popup_open { 202.0 } else { 0.0 };
        // Reserve space above the bar for the wireless hover card while one is
        // shown. The window grows only then, so it never blocks other windows.
        let hover_extra: f32 = if !popup_open
            && self.wireless_hover.is_some()
            && self.settings.wireless.enabled
            && self.settings.wireless.show_in_dock
        {
            112.0
        } else {
            0.0
        };
        let top_extra = popup_extra.max(hover_extra);
        let view_h = bar_h + top_extra + 2.0;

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

        // Dock component preferences. The right-side cluster order, visibility,
        // clock formats, battery and network options all come from settings.
        let dock_cfg = self.settings.dock.clone();
        let settings_wireless = self.settings.wireless.clone();
        let network_cfg = self.settings.network.clone();
        let battery = self.battery.clone();
        let network_speed = self.network;
        let mem = self.memory;
        let now = chrono::Local::now();
        let clock_display = clock_texts(&now, &dock_cfg);
        let time_font = theme::font_semibold(13.0);
        let date_font = theme::font_regular(11.0);
        let measure_text = |text: &str, font: &egui::FontId| -> f32 {
            ctx.fonts(|f| {
                f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
        };
        let time_w = clock_display
            .time
            .as_deref()
            .map(|text| measure_text(text, &time_font))
            .unwrap_or(0.0);
        let date_w = clock_display
            .date
            .as_deref()
            .map(|text| measure_text(text, &date_font))
            .unwrap_or(0.0);
        let clock_w = if clock_display.time.is_some() && clock_display.date.is_some() {
            time_w.max(date_w)
        } else if clock_display.time.is_some() {
            time_w
        } else {
            date_w
        };
        let flash = self
            .memory_flash_until
            .map(|until| {
                (until
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32()
                    / 0.45)
                    .clamp(0.0, 1.0)
            })
            .unwrap_or(0.0);
        let seconds_left = if dock_cfg.show_seconds {
            1
        } else {
            60u64.saturating_sub(now.second() as u64).max(1)
        };

        // Wireless device indicators: all connected devices are considered.
        let now_epoch = now.timestamp();
        let dock_devs: Vec<deryxen_core::wireless::WirelessDevice> =
            crate::wireless_ui::dock_devices(&self.wireless, &settings_wireless)
                .into_iter()
                .cloned()
                .collect();
        let wireless_icon_d = (icon_size * 0.50).clamp(16.0, 28.0);
        let wireless_gap = crate::wireless_ui::INDICATOR_GAP;
        let wireless_widths: Vec<f32> = dock_devs
            .iter()
            .map(|d| {
                crate::wireless_ui::indicator_width(
                    ctx,
                    d,
                    &settings_wireless,
                    now_epoch,
                    wireless_icon_d,
                )
            })
            .collect();
        let overflow_w = crate::wireless_ui::overflow_width(ctx, dock_devs.len().max(1));
        let hover_history = self.wireless_history.clone();
        let hover_sessions = self.wireless_sessions.clone();
        let hover_estimate: HashMap<String, String> = dock_devs
            .iter()
            .filter_map(|d| {
                self.wireless_estimate(d, now_epoch)
                    .map(|est| (d.id.clone(), est))
            })
            .collect();

        let mem_d = if dock_cfg.show_memory {
            (icon_size * 0.68).clamp(24.0, 44.0)
        } else {
            0.0
        };
        let battery_icon_d = (icon_size * 0.58).clamp(18.0, 30.0);
        let battery_w =
            dock_widgets::battery_indicator_width(ctx, &battery, &dock_cfg, battery_icon_d);
        let network_w = dock_widgets::network_indicator_width(ctx, &network_speed, &network_cfg);
        let tray_d = dock_widgets::tray_button_size(icon_size);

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

        // Which right-side components are visible this frame?
        let slots: Vec<DockComponent> = dock_cfg
            .component_order
            .iter()
            .copied()
            .filter(|component| match component {
                DockComponent::Wireless => {
                    dock_cfg.component_enabled(*component, &settings_wireless, &network_cfg)
                        && !dock_devs.is_empty()
                }
                DockComponent::Network => network_w > 0.0,
                DockComponent::Tray => dock_cfg.show_tray_button,
                DockComponent::Memory => dock_cfg.show_memory,
                DockComponent::Battery => {
                    dock_cfg.show_battery && battery.present && battery_w > 0.0
                }
                DockComponent::Clock => clock_w > 0.0,
            })
            .collect();
        let has_wireless = slots.contains(&DockComponent::Wireless);
        let component_gap = if dock_cfg.spacing > 0 {
            dock_cfg.spacing as f32
        } else {
            dock_widgets::COMPONENT_GAP
        };
        let gaps_for = |count: usize| -> f32 {
            if count > 1 {
                component_gap * (count.saturating_sub(1)) as f32
            } else {
                0.0
            }
        };
        let fixed_width_for = |component: DockComponent| -> f32 {
            match component {
                DockComponent::Wireless => 0.0,
                DockComponent::Network => network_w,
                DockComponent::Tray => tray_d * 2.0 + 6.0,
                DockComponent::Memory => mem_d,
                DockComponent::Battery => battery_w,
                DockComponent::Clock => clock_w,
            }
        };
        let fixed_width: f32 = slots
            .iter()
            .copied()
            .filter(|c| *c != DockComponent::Wireless)
            .map(fixed_width_for)
            .sum();
        let fixed_count = slots
            .iter()
            .filter(|c| **c != DockComponent::Wireless)
            .count();
        let sep_reserve = if slots.is_empty() { 0.0 } else { sep_extra };
        // Fit wireless indicators into the width left after fixed components,
        // the separator and at least one app tile. All devices show when they fit.
        let min_app_need = if items.is_empty() { 230.0 } else { icon_size };
        let other_space = fixed_width
            + gaps_for(fixed_count)
            + if has_wireless && fixed_count > 0 {
                component_gap
            } else {
                0.0
            };
        let max_dev_budget =
            (max_bar_w - pad * 2.0 - sep_reserve - other_space - min_app_need).max(0.0);
        let fit = if has_wireless {
            crate::wireless_ui::fit_indicators(
                max_dev_budget,
                &wireless_widths,
                wireless_gap,
                overflow_w,
            )
        } else {
            crate::wireless_ui::fit_indicators(0.0, &wireless_widths, wireless_gap, overflow_w)
        };
        let slot_width = |component: DockComponent| -> f32 {
            match component {
                DockComponent::Wireless => {
                    if has_wireless {
                        fit.total_width
                    } else {
                        0.0
                    }
                }
                other => fixed_width_for(other),
            }
        };
        let right_w: f32 =
            slots.iter().copied().map(slot_width).sum::<f32>() + gaps_for(slots.len());
        let items_budget = (max_bar_w - pad * 2.0 - sep_reserve - right_w).max(0.0);
        let had_items = !items.is_empty();
        if !items.is_empty() {
            // Show as many app icons as fit beside the right-side cluster.
            let mut keep = items.len();
            while keep > 0 {
                let w = measure(&items[..keep]).0 - pad * 2.0;
                if w <= items_budget {
                    break;
                }
                keep -= 1;
            }
            items.truncate(keep);
        }
        // Recompute positions for the final item list.
        let (items_content_w, xs, first_extra_visible) = measure(&items);
        let items_part_w = if items.is_empty() {
            pad * 2.0 + items_budget.clamp(0.0, 230.0)
        } else {
            items_content_w
        };
        let content_w = items_part_w + sep_reserve + right_w;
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

        let win_w = if popup_open {
            bar_w.max(408.0)
        } else if hover_extra > 0.0 {
            bar_w.max(340.0)
        } else {
            bar_w
        };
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
        let menu_open = self.dock_app_menu_open;
        let mut app_menu_action: Option<&'static str> = None;
        let mut chosen: Option<DockChoice> = None;
        let mut popup_action: Option<PinAction> = None;
        let items_for_render = items.clone();
        let mut hover_next: Option<String> = if has_wireless {
            self.wireless_hover.clone()
        } else {
            None
        };
        let mut clicked_wireless: Option<String> = None;
        let mut clicked_tray = false;
        let mut clicked_app_tray = false;
        let mut clicked_clean = false;
        let mut clicked_battery = false;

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
                            full.top() + top_extra,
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

                    // Right-side dock components, rendered in the user's order.
                    let mut paint_side_cluster = |ui: &Ui, painter: &egui::Painter| {
                        if right_w <= 0.0 {
                            return;
                        }
                        let cluster_left = bar_rect.right() - pad - right_w;
                        let sep_x = cluster_left - (gap + sep_extra) / 2.0;
                        if sep_x > bar_rect.left() + 8.0 {
                            painter.line_segment(
                                [
                                    Pos2::new(sep_x, bar_rect.top() + 14.0),
                                    Pos2::new(sep_x, bar_rect.bottom() - 14.0),
                                ],
                                Stroke::new(1.0_f32, p.border_strong),
                            );
                        }
                        let mut x = cluster_left;
                        for component in slots.iter().copied() {
                            let w = slot_width(component);
                            let slot_start = x;
                            match component {
                                DockComponent::Wireless => {
                                    let mut wx = slot_start;
                                    let mut hovered_idx: Option<usize> = None;
                                    for (i, dev) in dock_devs.iter().enumerate() {
                                        if i >= fit.shown {
                                            break;
                                        }
                                        let r = Rect::from_min_size(
                                            Pos2::new(wx, bar_rect.top() + 4.0),
                                            Vec2::new(
                                                wireless_widths[i].max(1.0),
                                                bar_rect.height() - 8.0,
                                            ),
                                        );
                                        let resp = ui
                                            .interact(
                                                r,
                                                ui.id().with(("dock_wireless", i)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if resp.hovered() || resp.clicked() {
                                            hovered_idx = Some(i);
                                        }
                                        if resp.clicked() {
                                            clicked_wireless = Some(dev.id.clone());
                                        }
                                        let hov = resp.hovered()
                                            || hover_next.as_deref() == Some(dev.id.as_str());
                                        crate::wireless_ui::paint_indicator(
                                            painter,
                                            r,
                                            dev,
                                            &settings_wireless,
                                            now_epoch,
                                            wireless_icon_d,
                                            &p,
                                            hov,
                                        );
                                        wx += wireless_widths[i] + wireless_gap;
                                    }
                                    if fit.overflow_shown {
                                        let r = Rect::from_min_size(
                                            Pos2::new(wx, bar_rect.center().y - 11.0),
                                            Vec2::new(overflow_w, 22.0),
                                        );
                                        crate::wireless_ui::paint_overflow_chip(
                                            painter,
                                            r,
                                            fit.overflow,
                                            &p,
                                        );
                                        let resp = ui.interact(
                                            r,
                                            ui.id().with("dock_wireless_more"),
                                            Sense::hover(),
                                        );
                                        let names: Vec<String> = dock_devs
                                            .iter()
                                            .skip(fit.shown)
                                            .map(|d| {
                                                crate::wireless_ui::display_name(
                                                    &settings_wireless,
                                                    d,
                                                )
                                            })
                                            .collect();
                                        let _ = resp.on_hover_text(format!(
                                            "More devices:\n{}",
                                            names.join("\n")
                                        ));
                                    }
                                    let full_rect = ui.max_rect();
                                    let card_rect = Rect::from_min_size(
                                        Pos2::new(
                                            full_rect.center().x - 150.0,
                                            full_rect.top() + 2.0,
                                        ),
                                        Vec2::new(300.0, 104.0),
                                    );
                                    let pointer = ui.ctx().input(|i| i.pointer.latest_pos());
                                    let card_hovered = hover_next.is_some()
                                        && pointer.is_some_and(|pos| card_rect.contains(pos));
                                    // Keep the hover card stable while the pointer travels
                                    // between the indicator and its popup: any position
                                    // inside the wireless cluster or the (expanded) card
                                    // keeps the current device instead of dropping it.
                                    let in_zone = pointer.is_some_and(|pos| {
                                        Rect::from_min_max(
                                            Pos2::new(slot_start, bar_rect.top()),
                                            Pos2::new(
                                                slot_start + fit.total_width.max(1.0),
                                                bar_rect.bottom(),
                                            ),
                                        )
                                        .expand(10.0)
                                        .contains(pos)
                                            || card_rect.expand(14.0).contains(pos)
                                    });
                                    let keep = hover_next
                                        .clone()
                                        .filter(|id| dock_devs.iter().any(|d| &d.id == id));
                                    hover_next = match hovered_idx {
                                        Some(i) => Some(dock_devs[i].id.clone()),
                                        None if card_hovered || in_zone => keep,
                                        None => None,
                                    };
                                    if let Some(id) = &hover_next {
                                        if let Some(dev) = dock_devs.iter().find(|d| &d.id == id) {
                                            let samples = hover_history
                                                .get(id)
                                                .map(Vec::as_slice)
                                                .unwrap_or(&[]);
                                            let sessions = hover_sessions
                                                .get(id)
                                                .map(Vec::as_slice)
                                                .unwrap_or(&[]);
                                            crate::wireless_ui::paint_hover_card(
                                                painter,
                                                card_rect,
                                                dev,
                                                &settings_wireless,
                                                samples,
                                                sessions,
                                                hover_estimate.get(id).cloned(),
                                                now_epoch,
                                                &p,
                                            );
                                        }
                                    }
                                }
                                DockComponent::Network => {
                                    let r = Rect::from_min_size(
                                        Pos2::new(x, bar_rect.top() + 4.0),
                                        Vec2::new(w.max(1.0), bar_rect.height() - 8.0),
                                    );
                                    let resp = ui.interact(
                                        r,
                                        ui.id().with("dock_network"),
                                        Sense::hover(),
                                    );
                                    dock_widgets::paint_network_indicator(
                                        painter,
                                        r,
                                        &network_speed,
                                        &network_cfg,
                                        &p,
                                        resp.hovered(),
                                    );
                                    let _ = resp.on_hover_text(dock_widgets::network_hover_text(
                                        &network_speed,
                                        &network_cfg,
                                    ));
                                }
                                DockComponent::Tray => {
                                    // Two buttons: the real Windows notification area,
                                    // then Deryxen's own tray menu.
                                    let r1 = Rect::from_center_size(
                                        Pos2::new(x + tray_d / 2.0, bar_rect.center().y),
                                        Vec2::splat(tray_d),
                                    );
                                    let resp1 = ui
                                        .interact(r1, ui.id().with("dock_tray"), Sense::click())
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    dock_widgets::paint_tray_button(
                                        painter,
                                        r1,
                                        &p,
                                        resp1.hovered(),
                                    );
                                    if resp1.clicked() {
                                        clicked_tray = true;
                                    }
                                    let _ = resp1.on_hover_text(
                                        "Notification area\nOpen Windows hidden tray icons",
                                    );
                                    let r2 = Rect::from_center_size(
                                        Pos2::new(
                                            x + tray_d + 6.0 + tray_d / 2.0,
                                            bar_rect.center().y,
                                        ),
                                        Vec2::splat(tray_d),
                                    );
                                    let resp2 = ui
                                        .interact(r2, ui.id().with("dock_app_tray"), Sense::click())
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    dock_widgets::paint_tray_button(
                                        painter,
                                        r2,
                                        &p,
                                        resp2.hovered(),
                                    );
                                    if resp2.clicked() {
                                        clicked_app_tray = true;
                                    }
                                    let _ =
                                        resp2.on_hover_text("Deryxen\nOpen Deryxen tray actions");
                                }
                                DockComponent::Memory => {
                                    let mem_rect = Rect::from_center_size(
                                        Pos2::new(x + mem_d / 2.0, bar_rect.center().y),
                                        Vec2::splat(mem_d),
                                    );
                                    let resp =
                                        draw_memory_ring(ui, painter, &mem_rect, &p, mem, flash);
                                    if resp.clicked() {
                                        clicked_clean = true;
                                    }
                                }
                                DockComponent::Battery => {
                                    let r = Rect::from_min_size(
                                        Pos2::new(x, bar_rect.top() + 4.0),
                                        Vec2::new(w.max(1.0), bar_rect.height() - 8.0),
                                    );
                                    let resp = ui
                                        .interact(r, ui.id().with("dock_battery"), Sense::click())
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    dock_widgets::paint_battery_indicator(
                                        painter,
                                        r,
                                        &battery,
                                        &dock_cfg,
                                        &p,
                                        resp.hovered(),
                                    );
                                    if resp.clicked() {
                                        clicked_battery = true;
                                    }
                                    let _ = resp
                                        .on_hover_text(dock_widgets::battery_hover_text(&battery));
                                }
                                DockComponent::Clock => {
                                    let cy = bar_rect.center().y;
                                    if let (Some(time), Some(date)) = (
                                        clock_display.time.as_deref(),
                                        clock_display.date.as_deref(),
                                    ) {
                                        painter.text(
                                            Pos2::new(x, cy - 6.5),
                                            Align2::LEFT_CENTER,
                                            time,
                                            time_font.clone(),
                                            p.text,
                                        );
                                        painter.text(
                                            Pos2::new(x, cy + 7.5),
                                            Align2::LEFT_CENTER,
                                            date,
                                            date_font.clone(),
                                            p.text_muted,
                                        );
                                    } else if let Some(time) = clock_display.time.as_deref() {
                                        painter.text(
                                            Pos2::new(x, cy),
                                            Align2::LEFT_CENTER,
                                            time,
                                            time_font.clone(),
                                            p.text,
                                        );
                                    } else if let Some(date) = clock_display.date.as_deref() {
                                        painter.text(
                                            Pos2::new(x, cy),
                                            Align2::LEFT_CENTER,
                                            date,
                                            date_font.clone(),
                                            p.text_muted,
                                        );
                                    }
                                    let r = Rect::from_min_size(
                                        Pos2::new(x, bar_rect.top() + 4.0),
                                        Vec2::new(w.max(1.0), bar_rect.height() - 8.0),
                                    );
                                    let resp =
                                        ui.interact(r, ui.id().with("dock_clock"), Sense::hover());
                                    let tip = match (
                                        clock_display.time.as_deref(),
                                        clock_display.date.as_deref(),
                                    ) {
                                        (Some(t), Some(d)) => format!("{t}\n{d}"),
                                        (Some(t), None) => t.to_string(),
                                        (None, Some(d)) => d.to_string(),
                                        (None, None) => String::new(),
                                    };
                                    if !tip.is_empty() {
                                        let _ = resp.on_hover_text(tip);
                                    }
                                    // Wake up at the next second or minute so the
                                    // clock stays accurate without polling every frame.
                                    ui.ctx().request_repaint_after(Duration::from_millis(
                                        seconds_left * 1000 + 100,
                                    ));
                                }
                            }
                            x = slot_start + w + component_gap;
                        }
                    };

                    if items_for_render.is_empty() {
                        let hint = if had_items {
                            "Click to open Deryxen."
                        } else {
                            "No pinned apps. Click to open Deryxen."
                        };
                        let hint_area = Rect::from_min_max(
                            Pos2::new(bar_rect.left() + pad, bar_rect.top()),
                            Pos2::new(
                                (bar_rect.right() - pad - sep_reserve - right_w)
                                    .max(bar_rect.left() + pad + 1.0),
                                bar_rect.bottom(),
                            ),
                        );
                        bar_painter.text(
                            hint_area.center(),
                            Align2::CENTER_CENTER,
                            hint,
                            theme::font_medium(12.5),
                            p.text_muted,
                        );
                        let resp =
                            ui.interact(hint_area, ui.id().with("dock_empty"), Sense::click());
                        if resp.clicked() {
                            chosen = Some(DockChoice::OpenMain);
                        }
                        let _ = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        paint_side_cluster(ui, &bar_painter);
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

                    paint_side_cluster(ui, &bar_painter);
                });
            if menu_open {
                egui::Window::new("deryxen_tray_menu")
                    .title_bar(false)
                    .resizable(false)
                    .collapsible(false)
                    .fixed_pos(Pos2::new(win_x + bar_w - 230.0, top_extra + bar_h + 4.0))
                    .show(vctx, |ui| {
                        ui.set_min_width(200.0);
                        if ui.button("Open Deryxen").clicked() {
                            app_menu_action = Some("open");
                        }
                        if ui.button("Optimize Memory").clicked() {
                            app_menu_action = Some("optimize");
                        }
                        if ui.button("Settings").clicked() {
                            app_menu_action = Some("settings");
                        }
                        if ui.button("Check for Updates").clicked() {
                            app_menu_action = Some("updates");
                        }
                        if ui.button("Exit Deryxen").clicked() {
                            app_menu_action = Some("exit");
                        }
                    });
            }
        });

        let hover_changed = self.wireless_hover != hover_next;
        self.wireless_hover = hover_next;
        if let Some(id) = clicked_wireless {
            self.wireless_selected = Some(id);
            self.screen = crate::app::Screen::Wireless;
            self.wireless_hover = None;
            self.refresh_wireless_history();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        } else if hover_changed {
            ctx.request_repaint();
        }
        if clicked_tray && !dock::open_system_tray() {
            self.toast(
                "Windows did not open the notification area. Use the taskbar arrow.",
                crate::widgets::Tone::Warning,
            );
        }
        if clicked_app_tray {
            self.dock_app_menu_open = !self.dock_app_menu_open;
        }
        match app_menu_action {
            Some("open") => {
                self.dock_app_menu_open = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Some("optimize") => {
                self.dock_app_menu_open = false;
                self.request_clean("Dock");
            }
            Some("settings") => {
                self.dock_app_menu_open = false;
                self.screen = crate::app::Screen::Settings;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Some("updates") => {
                self.dock_app_menu_open = false;
                self.request_update_check(ctx);
            }
            Some("exit") => {
                self.quit_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
        if clicked_clean {
            self.request_clean("Dock");
        }
        if clicked_battery {
            self.screen = crate::app::Screen::Battery;
            self.refresh_history();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        if let Some(action) = popup_action {
            self.resolve_pin_popup(action);
            ctx.request_repaint();
        }
        if let Some(choice) = chosen {
            self.handle_dock_choice(choice, &items, ctx);
        }
    }
}
