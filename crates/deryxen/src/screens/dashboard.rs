//! Overview screen: the at-a-glance instrument panel.

use super::{admin_banner, battery_time_text, page_header, shorten};
use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, GaugeText, Icon, Tone};
use deryxen_core::battery::PowerSource;
use deryxen_core::format;
use eframe::egui::{self, Align, Layout, Ui};

impl DeryxenApp {
    pub(crate) fn dashboard_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let mem = self.memory;
        let bat = self.battery.clone();
        let cleaning = self.cleaning;
        let running_count = self.running.len();
        let pinned_count = self.settings.dock.pinned.len();
        let dock_enabled = self.settings.dock.enabled;
        let auto_optimize = self.settings.cleaner.auto_optimize;
        let auto_mode = self.settings.cleaner.auto_mode;
        let interval = self.settings.cleaner.interval_minutes;
        let threshold = self.settings.cleaner.free_threshold_percent;
        let sample_count = self.sample_count;
        let monitoring_start = self.monitoring_started_at;
        let clean_events = self.clean_events.clone();
        let processes = self.processes.clone();

        page_header(ui, "Overview", Screen::Dashboard.subtitle(), &p, |ui| {
            let label_text = if cleaning {
                "Optimizing…"
            } else {
                "Optimize memory"
            };
            if widgets::button_ex(
                ui,
                label_text,
                Some(Icon::Bolt),
                BtnKind::Primary,
                &p,
                !cleaning,
                0.0,
            )
            .clicked()
            {
                self.request_clean("Overview");
            }
        });
        ui.add_space(16.0);

        if !self.elevated {
            if admin_banner(ui, &p) {
                self.elevate_and_restart(ui.ctx());
            }
            ui.add_space(12.0);
        }

        let avail = ui.available_width();
        let hero_w = (avail * 0.585).clamp(430.0, 640.0);
        let side_w = (avail - hero_w - 14.0).max(270.0);
        let gauge_fraction = (mem.used_percent / 100.0).clamp(0.0, 1.0);
        let gauge_color = if mem.total_bytes == 0 {
            p.text_faint
        } else if mem.used_percent >= 90.0 {
            p.danger
        } else if mem.used_percent >= 75.0 {
            p.warning
        } else {
            p.accent
        };
        let gauge_value = if mem.total_bytes > 0 {
            format!("{:.0}%", mem.used_percent)
        } else {
            "—".to_string()
        };
        let gauge_sub = if mem.total_bytes > 0 {
            format!(
                "{} of {}",
                format::bytes(mem.used_bytes),
                format::bytes(mem.total_bytes)
            )
        } else {
            "Memory data unavailable".to_string()
        };

        // Top row: memory hero + battery card.
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.allocate_ui_with_layout(
                egui::vec2(hero_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(hero_w);
                    widgets::card_frame(&p).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 18.0;
                            widgets::arc_gauge(
                                ui,
                                186.0,
                                gauge_fraction,
                                gauge_color,
                                &p,
                                GaugeText {
                                    eyebrow: "MEMORY IN USE",
                                    value: &gauge_value,
                                    sub: &gauge_sub,
                                },
                            );
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                widgets::label(ui, "Physical memory", font_medium(13.5), p.text_muted);
                                ui.add_space(2.0);
                                if mem.total_bytes > 0 {
                                    widgets::label(
                                        ui,
                                        format!("{} in use", format::bytes(mem.used_bytes)),
                                        font_semibold(25.0),
                                        p.text,
                                    );
                                    widgets::label(
                                        ui,
                                        format!(
                                            "{} available · {} total",
                                            format::bytes(mem.available_bytes),
                                            format::bytes(mem.total_bytes)
                                        ),
                                        font_regular(12.5),
                                        p.text_muted,
                                    );
                                } else {
                                    widgets::label(ui, "Unavailable", font_semibold(25.0), p.text);
                                    widgets::label(
                                        ui,
                                        "Windows memory data could not be read.",
                                        font_regular(12.5),
                                        p.text_muted,
                                    );
                                }
                                ui.add_space(12.0);
                                widgets::label(ui, "Commit charge", font_medium(11.5), p.text_muted);
                                ui.add_space(4.0);
                                let commit_frac = if mem.commit_limit_bytes > 0 {
                                    mem.commit_used_bytes as f32 / mem.commit_limit_bytes as f32
                                } else {
                                    0.0
                                };
                                widgets::progress_bar(ui, commit_frac, p.info, &p, 7.0, 0.0);
                                ui.add_space(4.0);
                                widgets::label(
                                    ui,
                                    format!(
                                        "{} of {}",
                                        format::bytes(mem.commit_used_bytes),
                                        format::bytes(mem.commit_limit_bytes)
                                    ),
                                    font_mono(11.0),
                                    p.text_muted,
                                );
                                ui.add_space(8.0);
                                widgets::label(
                                    ui,
                                    format!("{} processes running", mem.process_count),
                                    font_regular(12.0),
                                    p.text_faint,
                                );
                            });
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if widgets::button_ex(
                                ui,
                                if cleaning { "Optimizing…" } else { "Optimize memory" },
                                Some(Icon::Bolt),
                                BtnKind::Primary,
                                &p,
                                !cleaning,
                                0.0,
                            )
                            .clicked()
                            {
                                self.request_clean("Overview");
                            }
                            if widgets::button(ui, "Open cleaner", BtnKind::Secondary, &p, true).clicked() {
                                self.screen = Screen::Memory;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                widgets::label(
                                    ui,
                                    format!("{} areas selected", self.settings.cleaner.areas.count()),
                                    font_regular(12.0),
                                    p.text_faint,
                                );
                            });
                        });
                    });
                },
            );

            ui.allocate_ui_with_layout(
                egui::vec2(side_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(side_w);
                    widgets::card_frame(&p).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (tile, _) = ui.allocate_exact_size(egui::Vec2::splat(34.0), egui::Sense::hover());
                            ui.painter().rect_filled(tile, egui::CornerRadius::same(10), p.info_soft);
                            widgets::paint_icon(ui, tile.shrink(8.0), Icon::Battery, p.info);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                widgets::label(ui, "Battery", font_semibold(15.0), p.text);
                                widgets::label(ui, bat.source.label(), font_regular(11.5), p.text_faint);
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if !bat.present {
                                    widgets::status_pill(ui, "No battery", Tone::Neutral, &p);
                                } else if bat.charging {
                                    widgets::status_pill(ui, "Charging", Tone::Success, &p);
                                } else if bat.power_source == PowerSource::Battery {
                                    let low = bat.percent.is_some_and(|v| v <= 20);
                                    widgets::status_pill(
                                        ui,
                                        if low { "Low" } else { "On battery" },
                                        if low { Tone::Danger } else { Tone::Info },
                                        &p,
                                    );
                                } else if bat.full {
                                    widgets::status_pill(ui, "Full", Tone::Success, &p);
                                } else {
                                    widgets::status_pill(ui, "Plugged in", Tone::Accent, &p);
                                }
                            });
                        });
                        ui.add_space(10.0);
                        if !bat.present {
                            widgets::label(ui, "No battery detected", font_semibold(21.0), p.text);
                            ui.add_space(2.0);
                            widgets::label(
                                ui,
                                "Windows did not report a system battery. Desktops and some virtual machines show this.",
                                font_regular(12.5),
                                p.text_muted,
                            );
                            ui.add_space(8.0);
                            widgets::kv_row(ui, "Battery level", "Unavailable", &p);
                            widgets::kv_row(ui, "Power source", if bat.power_source == PowerSource::Ac { "Plugged in" } else { "Unavailable" }, &p);
                        } else {
                            let pct_text = match bat.percent {
                                Some(v) => format!("{v}%"),
                                None => "Unavailable".to_string(),
                            };
                            ui.horizontal(|ui| {
                                widgets::label(
                                    ui,
                                    pct_text,
                                    if bat.percent.is_some() { font_bold(38.0) } else { font_semibold(25.0) },
                                    p.text,
                                );
                                ui.vertical(|ui| {
                                    ui.add_space(4.0);
                                    widgets::label(ui, bat.status_label(), font_medium(13.5), p.text);
                                    widgets::label(
                                        ui,
                                        if bat.percent.is_none() {
                                            "Windows did not report a percentage".to_string()
                                        } else {
                                            "Current charge level".to_string()
                                        },
                                        font_regular(11.5),
                                        p.text_faint,
                                    );
                                });
                            });
                            ui.add_space(6.0);
                            if let Some(v) = bat.percent {
                                let color = if bat.charging {
                                    p.accent
                                } else if v <= 20 && bat.power_source == PowerSource::Battery {
                                    p.danger
                                } else {
                                    p.info
                                };
                                widgets::progress_bar(ui, v as f32 / 100.0, color, &p, 8.0, 0.0);
                            } else {
                                widgets::progress_bar(ui, 0.0, p.info, &p, 8.0, 0.0);
                            }
                            ui.add_space(8.0);
                            widgets::kv_row(ui, "Power source", bat.power_source.label(), &p);
                            widgets::kv_row(ui, "Charge rate", &format::power_rate(bat.rate_mw), &p);
                            widgets::kv_row(ui, "Estimated time", &battery_time_text(&bat), &p);
                            widgets::kv_row(
                                ui,
                                "Battery health",
                                &bat.health_percent.map(|h| format!("{h:.0}%")).unwrap_or_else(|| "Unavailable".to_string()),
                                &p,
                            );
                        }
                        ui.add_space(10.0);
                        if widgets::button_ex(ui, "Battery monitor", Some(Icon::ChevronRight), BtnKind::Ghost, &p, true, 0.0).clicked() {
                            self.screen = Screen::Battery;
                        }
                    });
                },
            );
        });

        ui.add_space(16.0);

        // Three small live cards.
        let card_w = ((avail - 28.0) / 3.0).max(180.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.allocate_ui_with_layout(egui::vec2(card_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(card_w);
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::icon_label(ui, Icon::Dock, "DOCK", p.text_muted, font_medium(11.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::status_pill(ui, if dock_enabled { "Visible" } else { "Hidden" }, if dock_enabled { Tone::Accent } else { Tone::Neutral }, &p);
                        });
                    });
                    ui.add_space(6.0);
                    widgets::label(ui, format!("{pinned_count} pinned"), font_semibold(20.0), p.text);
                    widgets::label(ui, format!("{running_count} running app{}", if running_count == 1 { "" } else { "s" }), font_regular(12.5), p.text_muted);
                    ui.add_space(6.0);
                    if widgets::button(ui, "Configure dock", BtnKind::Ghost, &p, true).clicked() {
                        self.screen = Screen::Dock;
                    }
                });
            });
            ui.allocate_ui_with_layout(egui::vec2(card_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(card_w);
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::icon_label(ui, Icon::Bolt, "AUTOMATION", p.text_muted, font_medium(11.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::status_pill(ui, if auto_optimize { "On" } else { "Off" }, if auto_optimize { Tone::Success } else { Tone::Neutral }, &p);
                        });
                    });
                    ui.add_space(6.0);
                    widgets::label(ui, if auto_optimize { "Auto optimize is on" } else { "Auto optimize is off" }, font_semibold(17.0), p.text);
                    let desc = match auto_mode {
                        deryxen_core::settings::AutoMode::Interval => format!("Runs every {interval} minutes."),
                        deryxen_core::settings::AutoMode::Threshold => format!("Runs when free RAM drops below {threshold}%."),
                    };
                    widgets::label(ui, if auto_optimize { desc } else { "Optimize manually or set a schedule in Memory Cleaner.".to_string() }, font_regular(12.5), p.text_muted);
                    ui.add_space(6.0);
                    if widgets::button(ui, "Open automation", BtnKind::Ghost, &p, true).clicked() {
                        self.screen = Screen::Memory;
                    }
                });
            });
            ui.allocate_ui_with_layout(egui::vec2(card_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(card_w);
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::icon_label(ui, Icon::History, "HISTORY", p.text_muted, font_medium(11.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::status_pill(ui, if self.settings.battery.monitor { "Recording" } else { "Paused" }, if self.settings.battery.monitor { Tone::Accent } else { Tone::Neutral }, &p);
                        });
                    });
                    ui.add_space(6.0);
                    widgets::label(ui, format!("{sample_count} sample{}", if sample_count == 1 { "" } else { "s" }), font_semibold(20.0), p.text);
                    let sub = match monitoring_start {
                        Some(ts) => format!("Battery samples recorded since {}.", format::date_time(ts)),
                        None => "No battery samples stored yet. Recording starts with the first real sample.".to_string(),
                    };
                    widgets::label(ui, sub, font_regular(12.5), p.text_muted);
                    ui.add_space(6.0);
                    if widgets::button(ui, "Battery history", BtnKind::Ghost, &p, true).clicked() {
                        self.screen = Screen::Battery;
                        self.refresh_history();
                    }
                });
            });
        });

        ui.add_space(16.0);

        // Bottom row: top processes and recent activity.
        let proc_w = (avail * 0.57).clamp(380.0, 700.0);
        let activity_w = (avail - proc_w - 14.0).max(270.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.allocate_ui_with_layout(egui::vec2(proc_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(proc_w);
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::card_title(ui, "Top processes", Some("Largest working sets reported by Windows"), &p);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::status_pill(ui, &format!("{} listed", processes.len()), Tone::Neutral, &p);
                        });
                    });
                    ui.add_space(10.0);
                    if processes.is_empty() {
                        widgets::empty_state(
                            ui,
                            "No process data yet",
                            "Windows process memory appears after the first refresh. This panel stays empty on non-Windows builds.",
                            &p,
                        );
                    } else {
                        let max_ws = processes
                            .iter()
                            .map(|pr| pr.working_set_bytes)
                            .max()
                            .unwrap_or(1)
                            .max(1);
                        for (i, proc) in processes.iter().take(6).enumerate() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                widgets::label(ui, format!("{:02}", i + 1), font_mono(10.5), p.text_faint);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(132.0, 0.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.set_width(132.0);
                                        widgets::label(ui, shorten(&proc.name, 19), font_medium(12.5), p.text);
                                    },
                                );
                                let bar_w = (ui.available_width() - 78.0).max(50.0);
                                let frac = proc.working_set_bytes as f32 / max_ws as f32;
                                widgets::progress_bar(
                                    ui,
                                    frac,
                                    if i == 0 { p.accent } else { p.info },
                                    &p,
                                    6.0,
                                    bar_w,
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    widgets::label(
                                        ui,
                                        format::bytes(proc.working_set_bytes),
                                        font_mono(11.0),
                                        p.text_muted,
                                    );
                                });
                            });
                            if i < 5 {
                                ui.add_space(1.0);
                            }
                        }
                    }
                });
            });

            ui.allocate_ui_with_layout(egui::vec2(activity_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(activity_w);
                widgets::card_frame(&p).show(ui, |ui| {
                    widgets::card_title(ui, "Recent activity", Some("Latest optimizations on this PC"), &p);
                    ui.add_space(10.0);
                    if clean_events.is_empty() {
                        widgets::empty_state(
                            ui,
                            "No optimizations yet",
                            "Use Optimize memory to create the first entry. Results and free memory are recorded here.",
                            &p,
                        );
                    } else {
                        for (i, ev) in clean_events.iter().take(4).enumerate() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 9.0;
                                let (dot_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(10.0), egui::Sense::hover());
                                let color = if ev.ok { p.success } else { p.warning };
                                ui.painter().circle_filled(dot_rect.center(), 3.5, color);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    widgets::label(
                                        ui,
                                        format!("{} · {}", ev.trigger, format::relative(ev.timestamp, super::super::app::now_ts())),
                                        font_medium(12.5),
                                        p.text,
                                    );
                                    widgets::label(
                                        ui,
                                        shorten(&ev.areas, 34),
                                        font_regular(11.5),
                                        p.text_faint,
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    widgets::label(
                                        ui,
                                        if ev.ok {
                                            if ev.freed_bytes > 0 {
                                                format!("+{}", format::bytes(ev.freed_bytes))
                                            } else {
                                                "No change".to_string()
                                            }
                                        } else {
                                            "Failed".to_string()
                                        },
                                        font_mono(11.0),
                                        if ev.ok { p.success } else { p.warning },
                                    );
                                });
                            });
                            if i < 3 {
                                ui.add_space(3.0);
                            }
                        }
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    widgets::label(ui, "BATTERY MONITORING", font_medium(11.0), p.text_faint);
                    let note = match monitoring_start {
                        Some(ts) => format!(
                            "Recording since {}. Samples are stored locally every {} seconds while Deryxen runs.",
                            format::date_time(ts),
                            self.settings.battery.sample_seconds
                        ),
                        None => format!(
                            "Not started yet. Deryxen stores the first real sample within {} seconds of startup when a battery is present.",
                            self.settings.battery.poll_seconds
                        ),
                    };
                    widgets::label(ui, note, font_regular(12.0), p.text_muted);
                });
            });
        });
    }
}
