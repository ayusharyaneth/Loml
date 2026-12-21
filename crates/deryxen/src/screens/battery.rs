//! Battery Monitor screen: live status, health details and recorded history.

use super::{battery_time_text, page_header};
use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, GaugeText, Icon, Tone};
use deryxen_core::battery::{HistoryRange, PowerSource};
use deryxen_core::format;
use eframe::egui::{self, Align, CornerRadius, Layout, Ui};

impl DeryxenApp {
    pub(crate) fn battery_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let bat = self.battery.clone();
        let monitor = self.settings.battery.monitor;
        let sample_seconds = self.settings.battery.sample_seconds;
        let sample_count = self.sample_count;
        let monitoring_start = self.monitoring_started_at;
        let points = self.chart_points.clone();
        let stats = self.chart_stats.clone();
        let range = self.chart_range;
        let has_data = points.iter().any(|pt| pt.avg_percent.is_some());
        let has_samples = !self.chart_samples.is_empty();

        page_header(
            ui,
            "Battery Monitor",
            Screen::Battery.subtitle(),
            &p,
            |ui| {
                if monitor {
                    widgets::status_pill(ui, "History recording on", Tone::Accent, &p);
                } else {
                    widgets::status_pill(ui, "History recording paused", Tone::Neutral, &p);
                }
                if bat.present {
                    let low = bat.power_source == PowerSource::Battery
                        && bat.percent.is_some_and(|v| v <= 20);
                    widgets::status_pill(
                        ui,
                        bat.status_label(),
                        if bat.charging || bat.full {
                            Tone::Success
                        } else if low {
                            Tone::Danger
                        } else {
                            Tone::Info
                        },
                        &p,
                    );
                }
            },
        );
        ui.add_space(16.0);

        // ------------------------------------------------------------
        // Live status
        // ------------------------------------------------------------
        if !bat.present {
            widgets::card_frame(&p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (tile, _) = ui.allocate_exact_size(egui::Vec2::splat(52.0), egui::Sense::hover());
                    ui.painter().rect_filled(tile, CornerRadius::same(14), p.surface_alt);
                    widgets::paint_icon(ui, tile.shrink(14.0), Icon::Battery, p.text_muted);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        widgets::label(ui, "No battery detected", font_semibold(21.0), p.text);
                        widgets::label(
                            ui,
                            "Windows did not report a system battery. Desktop PCs and some virtual machines show this. If this is a laptop, the battery driver may be missing or disabled in Device Manager.",
                            font_regular(13.0),
                            p.text_muted,
                        );
                    });
                });
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                widgets::kv_row(ui, "Battery level", "Unavailable", &p);
                widgets::kv_row(ui, "Power source", if bat.power_source == PowerSource::Ac { "Plugged in" } else { bat.power_source.label() }, &p);
                widgets::kv_row(ui, "Data source", bat.source.label(), &p);
                ui.add_space(4.0);
                widgets::label(
                    ui,
                    "Unavailable means Windows gave no value. Deryxen does not show 0% in its place.",
                    font_regular(11.5),
                    p.text_faint,
                );
            });
        } else {
            let avail = ui.available_width();
            let left_w = (avail * 0.42).clamp(330.0, 470.0);
            let right_w = (avail - left_w - 14.0).max(330.0);
            let pct = bat.percent;
            let low = pct.is_some_and(|v| v <= 20);
            let gauge_color = if bat.charging {
                p.accent
            } else if low && bat.power_source == PowerSource::Battery {
                p.danger
            } else if bat.power_source == PowerSource::Battery {
                p.info
            } else {
                p.accent
            };
            let pct_value = match pct {
                Some(v) => format!("{v}%"),
                None => "—".to_string(),
            };
            let sub = if pct.is_none() {
                "Percentage Unavailable"
            } else {
                bat.status_label()
            };

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;

                // Gauge card.
                ui.allocate_ui_with_layout(egui::vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(left_w);
                    widgets::card_frame(&p).show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            widgets::arc_gauge(
                                ui,
                                212.0,
                                pct.unwrap_or(0) as f32 / 100.0,
                                gauge_color,
                                &p,
                                GaugeText {
                                    eyebrow: "BATTERY LEVEL",
                                    value: &pct_value,
                                    sub,
                                },
                            );
                        });
                        if pct.is_none() {
                            ui.add_space(4.0);
                            widgets::label(
                                ui,
                                "Windows reported a battery but no percentage. It stays Unavailable, not 0%.",
                                font_regular(12.0),
                                p.warning,
                            );
                        }
                        ui.add_space(12.0);
                        let w = ((ui.available_width() - 20.0) / 3.0).max(80.0);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            widgets::mini_stat(ui, "POWER", bat.power_source.label(), p.text, &p, w);
                            widgets::mini_stat(
                                ui,
                                "RATE",
                                &format::power_rate(bat.rate_mw),
                                if bat.charging { p.accent_text } else { p.text },
                                &p,
                                w,
                            );
                            widgets::mini_stat(ui, "ESTIMATED TIME", &battery_time_text(&bat), p.text, &p, w);
                        });
                    });
                });

                // Details card.
                ui.allocate_ui_with_layout(egui::vec2(right_w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(right_w);
                    widgets::card_frame(&p).show(ui, |ui| {
                        widgets::card_title(
                            ui,
                            "Battery details",
                            Some("Reported by Windows and the battery device. Missing values stay Unavailable."),
                            &p,
                        );
                        ui.add_space(8.0);
                        widgets::kv_row(ui, "Manufacturer", bat.manufacturer.as_deref().unwrap_or("Unavailable"), &p);
                        widgets::kv_row(ui, "Model", bat.model.as_deref().unwrap_or("Unavailable"), &p);
                        widgets::kv_row(ui, "Chemistry", bat.chemistry.as_deref().unwrap_or("Unavailable"), &p);
                        widgets::kv_row(
                            ui,
                            "Design capacity",
                            &bat.designed_capacity_mwh.map(format::capacity_mwh).unwrap_or_else(|| "Unavailable".to_string()),
                            &p,
                        );
                        widgets::kv_row(
                            ui,
                            "Full charge capacity",
                            &bat.full_capacity_mwh.map(format::capacity_mwh).unwrap_or_else(|| "Unavailable".to_string()),
                            &p,
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            widgets::label(ui, "Health", font_regular(13.0), p.text_muted);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                widgets::label(
                                    ui,
                                    bat.health_percent.map(|h| format!("{h:.1}%")).unwrap_or_else(|| "Unavailable".to_string()),
                                    font_mono_medium(12.5),
                                    p.text,
                                );
                            });
                        });
                        if let Some(h) = bat.health_percent {
                            let color = if h >= 80.0 {
                                p.success
                            } else if h >= 60.0 {
                                p.warning
                            } else {
                                p.danger
                            };
                            widgets::progress_bar(ui, h / 100.0, color, &p, 7.0, 0.0);
                        }
                        ui.add_space(4.0);
                        widgets::kv_row(
                            ui,
                            "Cycle count",
                            &bat.cycle_count.map(|c| c.to_string()).unwrap_or_else(|| "Unavailable".to_string()),
                            &p,
                        );
                        widgets::kv_row(ui, "Data source", bat.source.label(), &p);
                        ui.add_space(6.0);
                        widgets::label(
                            ui,
                            "Health is full charge capacity divided by design capacity. Some batteries report capacity in coarse steps or not at all.",
                            font_regular(11.5),
                            p.text_faint,
                        );
                    });
                });
            });
        }

        ui.add_space(16.0);

        // ------------------------------------------------------------
        // Recorded history
        // ------------------------------------------------------------
        widgets::card_frame(&p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::card_title(
                    ui,
                    "Charge history",
                    Some("Real samples stored on this PC. Empty time ranges stay empty."),
                    &p,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut new_range = range;
                    if widgets::segmented(
                        ui,
                        &[
                            (HistoryRange::Day, "24 hours"),
                            (HistoryRange::Week, "7 days"),
                            (HistoryRange::Month, "30 days"),
                        ],
                        &mut new_range,
                        &p,
                    ) {
                        self.set_history_range(new_range);
                    }
                });
            });
            ui.add_space(6.0);

            let info = match monitoring_start {
                Some(ts) => format!(
                    "Recording since {} · {} sample{} stored · one sample every {} s while Deryxen runs",
                    format::date_time(ts),
                    sample_count,
                    if sample_count == 1 { "" } else { "s" },
                    sample_seconds
                ),
                None => format!(
                    "No samples stored yet. Deryxen records one every {} s while it runs and a battery is present.",
                    sample_seconds
                ),
            };
            widgets::label(ui, info, font_regular(12.0), p.text_muted);
            if !monitor {
                ui.add_space(4.0);
                widgets::label(
                    ui,
                    "History recording is paused. Turn it on in Settings to add new samples. Existing history stays visible.",
                    font_regular(12.0),
                    p.warning,
                );
            }
            ui.add_space(10.0);

            if has_data {
                widgets::battery_chart(ui, &points, range, &p, 230.0);
                ui.add_space(6.0);
                let w = ((ui.available_width() - 50.0) / 6.0).max(72.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    widgets::mini_stat(ui, "MINIMUM", &format::percent(stats.min_percent.map(|v| v as f32)), p.text, &p, w);
                    widgets::mini_stat(ui, "MAXIMUM", &format::percent(stats.max_percent.map(|v| v as f32)), p.text, &p, w);
                    widgets::mini_stat(ui, "AVERAGE", &format::percent(stats.avg_percent), p.text, &p, w);
                    widgets::mini_stat(ui, "ON BATTERY", &format::duration(stats.time_on_battery_secs), p.text, &p, w);
                    widgets::mini_stat(ui, "ON AC", &format::duration(stats.time_on_ac_secs), p.text, &p, w);
                    widgets::mini_stat(ui, "SAMPLES", &format!("{}", stats.samples), p.text, &p, w);
                });
            } else if has_samples {
                widgets::empty_state(
                    ui,
                    "No percentage values in this window",
                    "Samples exist, but Windows did not report a percentage for them. They are stored as Unavailable and cannot be drawn as a line. Try another time range.",
                    &p,
                );
            } else if !monitor {
                widgets::empty_state(
                    ui,
                    "No history yet",
                    "History recording is paused. Turn it on in Settings, and Deryxen will store the first sample while it runs with a battery present.",
                    &p,
                );
            } else {
                widgets::empty_state(
                    ui,
                    "No history yet",
                    &format!(
                        "Deryxen stores the first sample within about {} seconds of startup when a battery is present. Nothing is shown until that real sample exists.",
                        self.settings.battery.poll_seconds
                    ),
                    &p,
                );
            }
        });

        ui.add_space(16.0);

        // ------------------------------------------------------------
        // Recent samples (battery activity history)
        // ------------------------------------------------------------
        let samples = self.chart_samples.clone();
        widgets::card_frame(&p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::card_title(ui, "Recent battery samples", Some("Newest first, from the selected range."), &p);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::status_pill(ui, &format!("{} in range", samples.len()), Tone::Neutral, &p);
                });
            });
            ui.add_space(10.0);
            if samples.is_empty() {
                widgets::empty_state(
                    ui,
                    "Nothing recorded in this range",
                    "Choose a wider range, or wait for Deryxen to record its first sample while running on battery power or AC.",
                    &p,
                );
            } else {
                egui::Grid::new("deryxen_battery_samples_grid")
                    .num_columns(6)
                    .spacing([24.0, 9.0])
                    .striped(true)
                    .show(ui, |ui| {
                        super::cell(ui, "TIME", font_medium(11.0), p.text_faint);
                        super::cell(ui, "LEVEL", font_medium(11.0), p.text_faint);
                        super::cell(ui, "POWER", font_medium(11.0), p.text_faint);
                        super::cell(ui, "STATE", font_medium(11.0), p.text_faint);
                        super::cell(ui, "RATE", font_medium(11.0), p.text_faint);
                        super::cell(ui, "SOURCE", font_medium(11.0), p.text_faint);
                        ui.end_row();

                        for sample in samples.iter().rev().take(14) {
                            super::cell(ui, &format::date_time(sample.timestamp), font_mono(11.5), p.text_muted);
                            let level = format::percent(sample.percent.map(|v| v as f32));
                            let level_color = if sample.percent.is_none() {
                                p.text_faint
                            } else if sample.percent.is_some_and(|v| v <= 20)
                                && sample.power_source == PowerSource::Battery
                            {
                                p.danger
                            } else {
                                p.text
                            };
                            super::cell(ui, &level, font_mono_medium(12.0), level_color);
                            super::cell(ui, sample.power_source.label(), font_regular(12.5), p.text);
                            let state = if sample.charging {
                                "Charging"
                            } else if sample.discharging {
                                "Discharging"
                            } else if sample.power_source == PowerSource::Unknown {
                                "Unavailable"
                            } else {
                                "Idle"
                            };
                            let state_color = if sample.charging {
                                p.accent_text
                            } else if sample.power_source == PowerSource::Battery {
                                p.info
                            } else {
                                p.text_muted
                            };
                            super::cell(ui, state, font_regular(12.5), state_color);
                            super::cell(ui, &format::power_rate(sample.rate_mw), font_mono(11.5), p.text_muted);
                            super::cell(ui, sample.source.label(), font_regular(12.0), p.text_muted);
                            ui.end_row();
                        }
                    });
                if samples.len() > 14 {
                    ui.add_space(6.0);
                    widgets::label(
                        ui,
                        format!("Showing the newest 14 of {} samples in this range.", samples.len()),
                        font_regular(11.5),
                        p.text_faint,
                    );
                }
            }
        });
    }
}
