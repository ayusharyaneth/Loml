//! Wireless Devices dashboard: detected devices, local preferences, history,
//! charging sessions and estimates.

use super::{page_header, shorten, text_edit};
use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use crate::wireless_ui;
use deryxen_core::wireless::{self, DeviceState, ReadingSource, WirelessDevice};
use eframe::egui::{
    self, Align, Align2, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};
use std::time::Instant;

enum DeviceAction {
    StartRename(String, String),
    SaveRename(String, String),
    CancelRename,
    Hide(String),
    ToggleDock(String),
    Select(String),
    ClearHistory(String),
}

fn state_tone(state: DeviceState) -> Tone {
    match state {
        DeviceState::Normal => Tone::Accent,
        DeviceState::Low => Tone::Danger,
        DeviceState::Charging | DeviceState::Full => Tone::Success,
        DeviceState::Sleeping | DeviceState::Unavailable => Tone::Warning,
        DeviceState::Disconnected | DeviceState::Unsupported => Tone::Neutral,
    }
}

fn board_card(ui: &mut Ui, p: &Palette, body: impl FnOnce(&mut Ui)) -> egui::Rect {
    widgets::card_frame(p)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        })
        .response
        .rect
}

impl DeryxenApp {
    pub(crate) fn wireless_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let now = crate::app::now_ts();
        let supported = wireless::is_supported();
        let enabled = self.settings.wireless.enabled;
        let low_threshold = self.settings.wireless.low_battery_percent;
        let hide_unsupported = self.settings.wireless.hide_unsupported;
        let hidden_ids: Vec<String> = self.settings.wireless.hidden_devices.clone();
        let dock_hidden: Vec<String> = self.settings.wireless.dock_hidden_devices.clone();

        // Visible list: hidden devices stay in the dashboard's hidden group.
        let visible: Vec<WirelessDevice> = self
            .wireless
            .iter()
            .filter(|d| !hidden_ids.iter().any(|id| id == &d.id))
            .filter(|d| !(hide_unsupported && d.source == ReadingSource::Unsupported))
            .cloned()
            .collect();
        let hidden: Vec<WirelessDevice> = self
            .wireless
            .iter()
            .filter(|d| hidden_ids.iter().any(|id| id == &d.id))
            .cloned()
            .collect();
        let unsupported_hidden = self
            .wireless
            .iter()
            .filter(|d| {
                hide_unsupported
                    && d.source == ReadingSource::Unsupported
                    && !hidden_ids.iter().any(|id| id == &d.id)
            })
            .count();

        let mut refresh_clicked = false;
        let mut open_settings = false;
        page_header(
            ui,
            "Wireless Devices",
            Screen::Wireless.subtitle(),
            &p,
            |ui| {
                if !supported {
                    widgets::status_pill(ui, "Windows only", Tone::Warning, &p);
                } else if !enabled {
                    widgets::status_pill(ui, "Monitoring off", Tone::Neutral, &p);
                } else {
                    let count = visible
                        .iter()
                        .filter(|d| d.percent.is_some() || d.source != ReadingSource::Unsupported)
                        .count();
                    widgets::status_pill(
                        ui,
                        &format!("{count} device{}", if count == 1 { "" } else { "s" }),
                        if count > 0 { Tone::Success } else { Tone::Info },
                        &p,
                    );
                }
                if widgets::button_ex(
                    ui,
                    "Refresh",
                    Some(Icon::Restart),
                    BtnKind::Secondary,
                    &p,
                    supported && enabled,
                    0.0,
                )
                .clicked()
                {
                    refresh_clicked = true;
                }
                if widgets::button(ui, "Wireless settings", BtnKind::Ghost, &p, true).clicked() {
                    open_settings = true;
                }
            },
        );
        ui.add_space(16.0);
        if refresh_clicked {
            self.request_wireless_refresh();
            self.toast("Checking wireless devices…", Tone::Info);
        }
        if open_settings {
            self.screen = Screen::Settings;
            self.settings_jump = Some(crate::app::SettingsSection::Wireless);
        }

        if !supported {
            Frame::new()
                .fill(p.info_soft)
                .stroke(Stroke::new(1.0_f32, alpha(p.info, 100)))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    widgets::label(
                        ui,
                        "Wireless battery monitoring reads Windows HID and Bluetooth device data, so it is available in the Windows build only. Detection and history are shown here on Windows.",
                        font_regular(13.0),
                        p.text,
                    );
                });
            ui.add_space(12.0);
        } else if !enabled {
            board_card(ui, &p, |ui| {
                widgets::label(
                    ui,
                    "Wireless monitoring is off",
                    font_semibold(15.0),
                    p.text,
                );
                ui.add_space(2.0);
                widgets::label(
                    ui,
                    "No devices are polled and no wireless history is recorded. Turn monitoring on to find supported devices.",
                    font_regular(12.5),
                    p.text_muted,
                );
                ui.add_space(10.0);
                if widgets::button_ex(
                    ui,
                    "Turn on monitoring",
                    Some(Icon::Check),
                    BtnKind::Primary,
                    &p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    self.settings.wireless.enabled = true;
                    self.save_settings();
                    self.request_wireless_refresh();
                }
            });
            ui.add_space(16.0);
        }

        let mut action: Option<DeviceAction> = None;

        // ------------------------------------------------------------
        // Detected devices
        // ------------------------------------------------------------
        board_card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                widgets::card_title(
                    ui,
                    "Detected devices",
                    Some("Battery levels read through vendor HID protocols, standard HID battery data and Windows Bluetooth."),
                    &p,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if enabled && supported {
                        widgets::status_pill(
                            ui,
                            &format!("polls every {} s", self.settings.wireless.poll_seconds),
                            Tone::Neutral,
                            &p,
                        );
                    }
                });
            });
            ui.add_space(10.0);

            if visible.is_empty() {
                let body = if !supported {
                    "Wireless battery monitoring is available in the Windows build."
                } else if !enabled {
                    "Turn monitoring on to detect wireless devices."
                } else {
                    "No supported wireless devices are connected right now. Supported devices include Logitech HID++ mice, keyboards and headsets, Razer wireless devices, DriverCore family devices, devices with standard HID battery reports and Bluetooth devices that expose a battery level."
                };
                widgets::empty_state(ui, "No wireless devices found", body, &p);
                if unsupported_hidden > 0 {
                    widgets::label(
                        ui,
                        format!(
                            "{unsupported_hidden} unsupported device(s) are hidden by your settings."
                        ),
                        font_regular(12.0),
                        p.text_muted,
                    );
                }
                return;
            }

            for dev in &visible {
                let name = wireless_ui::display_name(&self.settings.wireless, dev);
                let state = dev.state(low_threshold, now);
                let (fill, state_color) = widgets::tone_colors(state_tone(state), &p);
                let editing = self.wireless_edit_id.as_deref() == Some(dev.id.as_str());
                let is_selected = self.wireless_selected.as_deref() == Some(dev.id.as_str());
                let in_dock = !dock_hidden.iter().any(|id| id == &dev.id);

                Frame::new()
                    .fill(if is_selected {
                        p.surface_alt
                    } else {
                        p.surface
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if is_selected {
                            p.border_strong
                        } else {
                            p.border
                        },
                    ))
                    .corner_radius(CornerRadius::same(RADIUS_SM))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 11.0;
                            let (tile, _) =
                                ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                            ui.painter()
                                .rect_filled(tile, CornerRadius::same(9), p.dock_tile);
                            let glyph_color = match state {
                                DeviceState::Low => p.danger,
                                DeviceState::Charging | DeviceState::Full => p.success,
                                DeviceState::Sleeping | DeviceState::Disconnected => p.text_muted,
                                _ => p.text,
                            };
                            wireless_ui::paint_device_glyph(
                                ui.painter(),
                                tile.shrink(8.0),
                                dev.kind,
                                glyph_color,
                                true,
                            );

                            let right_w = 190.0;
                            let text_w = (ui.available_width() - right_w).max(180.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(text_w, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(text_w);
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    if editing {
                                        ui.horizontal(|ui| {
                                            text_edit(
                                                ui,
                                                &mut self.wireless_edit_name,
                                                "Device name",
                                                (text_w - 130.0).max(90.0),
                                            );
                                            if widgets::button(
                                                ui,
                                                "Save",
                                                BtnKind::Primary,
                                                &p,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                action = Some(DeviceAction::SaveRename(
                                                    dev.id.clone(),
                                                    self.wireless_edit_name.clone(),
                                                ));
                                            }
                                            if widgets::button(
                                                ui,
                                                "Cancel",
                                                BtnKind::Ghost,
                                                &p,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                action = Some(DeviceAction::CancelRename);
                                            }
                                        });
                                    } else {
                                        widgets::label(ui, &name, font_semibold(14.5), p.text);
                                    }
                                    let brand = dev
                                        .manufacturer
                                        .clone()
                                        .filter(|m| !m.is_empty())
                                        .unwrap_or_else(|| "Unknown brand".to_string());
                                    widgets::label(
                                        ui,
                                        format!(
                                            "{}  ·  {}  ·  {}  ·  {}",
                                            dev.kind.label(),
                                            brand,
                                            dev.connection.label(),
                                            dev.source.label()
                                        ),
                                        font_regular(11.5),
                                        p.text_muted,
                                    );
                                    if !dev.detail.is_empty() {
                                        widgets::label(
                                            ui,
                                            &dev.detail,
                                            font_regular(11.0),
                                            p.text_faint,
                                        );
                                    }
                                    let updated = match dev.last_reading_ts {
                                        Some(ts) => {
                                            format!("Updated {}", wireless_ui::format_ago(ts, now))
                                        }
                                        None => "No battery reading yet".to_string(),
                                    };
                                    let estimate = self
                                        .wireless_estimate(dev, now)
                                        .map(|e| format!("  ·  {e}"))
                                        .unwrap_or_default();
                                    widgets::label(
                                        ui,
                                        format!("{updated}{estimate}"),
                                        font_regular(11.0),
                                        p.text_faint,
                                    );
                                },
                            );

                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(172.0);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let value = match dev.percent {
                                            Some(pct) => format!("{pct}%"),
                                            None => "--".to_string(),
                                        };
                                        widgets::label(ui, value, font_semibold(21.0), state_color);
                                        widgets::pill(ui, state.label(), fill, state_color);
                                    });
                                    ui.add_space(5.0);
                                    if let Some(pct) = dev.percent {
                                        let (bar, _) = ui.allocate_exact_size(
                                            Vec2::new(172.0, 6.0),
                                            Sense::hover(),
                                        );
                                        wireless_ui::paint_battery_bar(
                                            ui,
                                            bar,
                                            if dev.sleeping || !dev.connected {
                                                0
                                            } else {
                                                pct
                                            },
                                            state_color,
                                            &p,
                                        );
                                    } else {
                                        widgets::label(
                                            ui,
                                            "Battery level not available",
                                            font_regular(11.0),
                                            p.text_faint,
                                        );
                                    }
                                });
                            });
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if widgets::button(
                                ui,
                                if is_selected {
                                    "History shown"
                                } else {
                                    "View history"
                                },
                                BtnKind::Ghost,
                                &p,
                                true,
                            )
                            .clicked()
                            {
                                action = Some(DeviceAction::Select(dev.id.clone()));
                            }
                            if widgets::button(ui, "Rename", BtnKind::Ghost, &p, true).clicked() {
                                action =
                                    Some(DeviceAction::StartRename(dev.id.clone(), name.clone()));
                            }
                            if widgets::button(
                                ui,
                                if in_dock {
                                    "Hide from dock"
                                } else {
                                    "Show in dock"
                                },
                                BtnKind::Ghost,
                                &p,
                                true,
                            )
                            .clicked()
                            {
                                action = Some(DeviceAction::ToggleDock(dev.id.clone()));
                            }
                            if widgets::button(ui, "Hide device", BtnKind::Ghost, &p, true)
                                .clicked()
                            {
                                action = Some(DeviceAction::Hide(dev.id.clone()));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::button(
                                    ui,
                                    "Clear history",
                                    BtnKind::DangerGhost,
                                    &p,
                                    true,
                                )
                                .clicked()
                                {
                                    action = Some(DeviceAction::ClearHistory(dev.id.clone()));
                                }
                            });
                        });
                    });
                ui.add_space(8.0);
            }

            if unsupported_hidden > 0 {
                ui.add_space(2.0);
                widgets::label(
                    ui,
                    format!(
                        "{unsupported_hidden} unsupported device(s) are hidden. Change \"Hide unsupported devices\" in Wireless settings.",
                    ),
                    font_regular(11.5),
                    p.text_faint,
                );
            }
        });

        // Apply the single click action from the device list.
        if let Some(act) = action.take() {
            match act {
                DeviceAction::StartRename(id, name) => {
                    self.wireless_edit_id = Some(id);
                    self.wireless_edit_name = name;
                }
                DeviceAction::CancelRename => {
                    self.wireless_edit_id = None;
                    self.wireless_edit_name.clear();
                }
                DeviceAction::SaveRename(id, name) => {
                    let trimmed = name.trim().to_string();
                    let original = self
                        .wireless
                        .iter()
                        .find(|d| d.id == id)
                        .map(|d| d.name.clone())
                        .unwrap_or_default();
                    if trimmed.is_empty() || trimmed == original {
                        self.settings.wireless.custom_names.remove(&id);
                    } else {
                        self.settings.wireless.custom_names.insert(id, trimmed);
                    }
                    self.wireless_edit_id = None;
                    self.wireless_edit_name.clear();
                    self.save_settings();
                }
                DeviceAction::Hide(id) => {
                    if !self.settings.wireless.hidden_devices.contains(&id) {
                        self.settings.wireless.hidden_devices.push(id.clone());
                    }
                    if self.wireless_selected.as_deref() == Some(id.as_str()) {
                        self.wireless_selected = None;
                    }
                    self.save_settings();
                }
                DeviceAction::ToggleDock(id) => {
                    if let Some(pos) = self
                        .settings
                        .wireless
                        .dock_hidden_devices
                        .iter()
                        .position(|x| x == &id)
                    {
                        self.settings.wireless.dock_hidden_devices.remove(pos);
                    } else {
                        self.settings.wireless.dock_hidden_devices.push(id);
                    }
                    self.save_settings();
                }
                DeviceAction::Select(id) => {
                    self.wireless_selected = Some(id);
                }
                DeviceAction::ClearHistory(id) => {
                    if let Ok(db) = self.db.lock() {
                        let _ = db.clear_wireless_device(&id);
                    }
                    self.wireless_alerts.forget(&id);
                    self.refresh_wireless_history();
                    self.toast("Wireless device history cleared.", Tone::Info);
                }
            }
        }

        ui.add_space(16.0);

        // ------------------------------------------------------------
        // History, charging sessions and estimates for one device
        // ------------------------------------------------------------
        if !visible.is_empty() && supported {
            let selected = self
                .wireless_selected
                .as_ref()
                .and_then(|id| visible.iter().find(|d| &d.id == id))
                .or_else(|| visible.first())
                .cloned();
            if let Some(dev) = selected {
                let name = wireless_ui::display_name(&self.settings.wireless, &dev);
                let samples = self
                    .wireless_history
                    .get(&dev.id)
                    .cloned()
                    .unwrap_or_default();
                let sessions = self
                    .wireless_sessions
                    .get(&dev.id)
                    .cloned()
                    .unwrap_or_default();
                let estimate = self.wireless_estimate(&dev, now);
                let state = dev.state(low_threshold, now);
                let mut clear_clicked = false;
                let mut select_action: Option<DeviceAction> = None;
                board_card(ui, &p, |ui| {
                    ui.horizontal(|ui| {
                        widgets::card_title(
                            ui,
                            &format!("Battery history - {}", shorten(&name, 30)),
                            Some("Recorded samples, estimates and charging sessions. Estimates appear only after enough real data."),
                            &p,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::button(
                                ui,
                                "Clear history",
                                BtnKind::DangerGhost,
                                &p,
                                !samples.is_empty(),
                            )
                            .clicked()
                            {
                                clear_clicked = true;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    let (chart, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 78.0), Sense::hover());
                    wireless_ui::paint_sparkline(
                        ui.painter(),
                        chart,
                        &samples,
                        if state == DeviceState::Low {
                            p.danger
                        } else {
                            p.accent
                        },
                        p.surface_alt,
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        widgets::status_pill(
                            ui,
                            &format!("{} stored sample{}", samples.len(), if samples.len() == 1 { "" } else { "s" }),
                            Tone::Neutral,
                            &p,
                        );
                        if let Some(est) = &estimate {
                            widgets::status_pill(ui, est, Tone::Info, &p);
                        } else {
                            widgets::status_pill(ui, "No estimate yet", Tone::Neutral, &p);
                        }
                        if widgets::label(
                            ui,
                            "History starts with the first real reading. Levels are stored as sampled.",
                            font_regular(11.0),
                            p.text_faint,
                        )
                        .hovered()
                        {}
                    });

                    widgets::row_divider(ui, &p);
                    widgets::label(ui, "Charging sessions", font_medium(13.5), p.text);
                    ui.add_space(4.0);
                    if sessions.is_empty() {
                        widgets::label(
                            ui,
                            "No charging sessions recorded yet.",
                            font_regular(12.0),
                            p.text_muted,
                        );
                    } else {
                        for session in &sessions {
                            let start = if session.start_ts > 0 {
                                chrono::DateTime::from_timestamp(session.start_ts, 0)
                                    .map(|dt| {
                                        dt.with_timezone(&chrono::Local)
                                            .format("%d %b, %H:%M")
                                            .to_string()
                                    })
                                    .unwrap_or_else(|| "unknown time".to_string())
                            } else {
                                "unknown time".to_string()
                            };
                            let duration = session
                                .end_ts
                                .map(|end| {
                                    let mins = (end - session.start_ts).max(0) / 60;
                                    if mins < 60 {
                                        format!("{mins} min")
                                    } else {
                                        format!("{} h {} min", mins / 60, mins % 60)
                                    }
                                })
                                .unwrap_or_else(|| "in progress".to_string());
                            let range = match (session.start_percent, session.end_percent) {
                                (Some(a), Some(b)) => format!("{a}% to {b}%"),
                                (Some(a), None) => format!("from {a}%"),
                                _ => String::new(),
                            };
                            let status = if session.end_ts.is_none() {
                                "Charging now"
                            } else if session.completed {
                                "Reached 100%"
                            } else {
                                "Ended before full"
                            };
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                widgets::label(ui, start, font_medium(12.5), p.text);
                                widgets::label(
                                    ui,
                                    format!("· {duration}"),
                                    font_regular(12.0),
                                    p.text_muted,
                                );
                                if !range.is_empty() {
                                    widgets::label(
                                        ui,
                                        format!("· {range}"),
                                        font_regular(12.0),
                                        p.text_muted,
                                    );
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    widgets::pill(
                                        ui,
                                        status,
                                        p.surface_alt,
                                        if session.completed {
                                            p.success
                                        } else if session.end_ts.is_none() {
                                            p.accent
                                        } else {
                                            p.text_muted
                                        },
                                    );
                                });
                            });
                            ui.add_space(4.0);
                        }
                    }
                });
                if clear_clicked {
                    select_action = Some(DeviceAction::ClearHistory(dev.id.clone()));
                }
                if let Some(DeviceAction::ClearHistory(id)) = select_action {
                    if let Ok(db) = self.db.lock() {
                        let _ = db.clear_wireless_device(&id);
                    }
                    self.wireless_alerts.forget(&id);
                    self.refresh_wireless_history();
                    self.toast("Wireless device history cleared.", Tone::Info);
                }
            }
            ui.add_space(16.0);
        }

        // ------------------------------------------------------------
        // Hidden devices
        // ------------------------------------------------------------
        if supported && enabled && !hidden.is_empty() {
            let mut unhide: Option<String> = None;
            board_card(ui, &p, |ui| {
                widgets::card_title(
                    ui,
                    "Hidden devices",
                    Some("Hidden devices are kept out of the dashboard and the dock. Their stored history is kept until you clear it."),
                    &p,
                );
                ui.add_space(8.0);
                for dev in &hidden {
                    ui.horizontal(|ui| {
                        widgets::label(
                            ui,
                            wireless_ui::display_name(&self.settings.wireless, dev),
                            font_medium(13.0),
                            p.text,
                        );
                        widgets::label(
                            ui,
                            format!("· {} · {}", dev.kind.label(), dev.connection.label()),
                            font_regular(12.0),
                            p.text_muted,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::button(ui, "Show again", BtnKind::Secondary, &p, true)
                                .clicked()
                            {
                                unhide = Some(dev.id.clone());
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
            });
            if let Some(id) = unhide {
                self.settings.wireless.hidden_devices.retain(|x| x != &id);
                self.save_settings();
            }
            ui.add_space(16.0);
        }
    }
}

// Keep egui imports that are only used for layout constants meaningful.
#[allow(dead_code)]
fn _unused(_: Pos2, _: Rect, _: Align2, _: Instant) {}
