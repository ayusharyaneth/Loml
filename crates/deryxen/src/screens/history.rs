//! Activity History screen: stored battery samples and cleanup events.

use super::{page_header, shorten};
use crate::app::{now_ts, DeryxenApp, HistoryTab, Screen};
use crate::theme::*;
use crate::widgets::{self, Icon, Tone};
use deryxen_core::battery::{HistoryRange, PowerSource};
use deryxen_core::format;
use eframe::egui::{self, Align, Layout, RichText, Ui};

fn cell(ui: &mut Ui, text: &str, font: egui::FontId, color: egui::Color32) {
    ui.add(
        egui::Label::new(RichText::new(text.to_string()).font(font).color(color)).selectable(false),
    );
}

impl DeryxenApp {
    pub(crate) fn history_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let tab = self.history_tab;
        let sample_count = self.sample_count;
        let monitoring_start = self.monitoring_started_at;

        page_header(
            ui,
            "Activity History",
            Screen::History.subtitle(),
            &p,
            |ui| {
                let mut new_tab = tab;
                if widgets::segmented(
                    ui,
                    &[
                        (HistoryTab::Battery, "Battery"),
                        (HistoryTab::Cleanup, "Cleanup"),
                    ],
                    &mut new_tab,
                    &p,
                ) {
                    self.history_tab = new_tab;
                    self.refresh_history();
                }
            },
        );
        ui.add_space(14.0);

        match tab {
            HistoryTab::Battery => {
                let points = self.chart_points.clone();
                let stats = self.chart_stats.clone();
                let range = self.chart_range;
                let samples = self.chart_samples.clone();
                let monitor = self.settings.battery.monitor;
                let sample_seconds = self.settings.battery.sample_seconds;
                let has_data = points.iter().any(|pt| pt.avg_percent.is_some());

                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::card_title(
                            ui,
                            "Battery history",
                            Some("Charge level over time, built only from stored samples."),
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
                            "Recording since {} · {} sample{} stored in total · sample interval {} s",
                            format::date_time(ts),
                            sample_count,
                            if sample_count == 1 { "" } else { "s" },
                            sample_seconds
                        ),
                        None => format!(
                            "No samples stored yet. Deryxen records one every {} s while it runs with a battery present.",
                            sample_seconds
                        ),
                    };
                    widgets::label(ui, info, font_regular(12.0), p.text_muted);
                    if !monitor {
                        ui.add_space(4.0);
                        widgets::label(ui, "History recording is paused in Settings. Existing samples stay available.", font_regular(12.0), p.warning);
                    }
                    ui.add_space(10.0);

                    if has_data {
                        widgets::battery_chart(ui, &points, range, &p, 250.0);
                        ui.add_space(8.0);
                        let w = ((ui.available_width() - 60.0) / 7.0).max(68.0);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            widgets::mini_stat(ui, "MINIMUM", &format::percent(stats.min_percent.map(|v| v as f32)), p.text, &p, w);
                            widgets::mini_stat(ui, "MAXIMUM", &format::percent(stats.max_percent.map(|v| v as f32)), p.text, &p, w);
                            widgets::mini_stat(ui, "AVERAGE", &format::percent(stats.avg_percent), p.text, &p, w);
                            widgets::mini_stat(ui, "ON BATTERY", &format::duration(stats.time_on_battery_secs), p.text, &p, w);
                            widgets::mini_stat(ui, "ON AC", &format::duration(stats.time_on_ac_secs), p.text, &p, w);
                            widgets::mini_stat(ui, "CHARGE SESSIONS", &format!("{}", stats.charge_sessions), p.text, &p, w);
                            widgets::mini_stat(ui, "SAMPLES", &format!("{}", stats.samples), p.text, &p, w);
                        });
                        ui.add_space(4.0);
                        widgets::label(
                            ui,
                            "Blue line and fill mark time on battery; mint marks time on AC. Gaps mean no sample was recorded.",
                            font_regular(11.5),
                            p.text_faint,
                        );
                    } else if !samples.is_empty() {
                        widgets::empty_state(
                            ui,
                            "No percentage values in this window",
                            "Samples are stored, but Windows did not report a percentage for them. They stay Unavailable and cannot be drawn as a line. Try another range.",
                            &p,
                        );
                    } else if !monitor {
                        widgets::empty_state(
                            ui,
                            "No history yet",
                            "History recording is paused. Turn it on in Settings to start collecting real battery samples.",
                            &p,
                        );
                    } else {
                        widgets::empty_state(
                            ui,
                            "No history yet",
                            "Deryxen stores the first sample within a few seconds of startup when a battery is present. Nothing is shown before that.",
                            &p,
                        );
                    }
                });

                ui.add_space(14.0);

                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::card_title(ui, "Recent samples", Some("Newest first, from the selected range."), &p);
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
                                cell(ui, "TIME", font_medium(11.0), p.text_faint);
                                cell(ui, "LEVEL", font_medium(11.0), p.text_faint);
                                cell(ui, "POWER", font_medium(11.0), p.text_faint);
                                cell(ui, "STATE", font_medium(11.0), p.text_faint);
                                cell(ui, "RATE", font_medium(11.0), p.text_faint);
                                cell(ui, "SOURCE", font_medium(11.0), p.text_faint);
                                ui.end_row();

                                for sample in samples.iter().rev().take(14) {
                                    cell(ui, &format::date_time(sample.timestamp), font_mono(11.5), p.text_muted);
                                    let level = format::percent(sample.percent.map(|v| v as f32));
                                    let level_color = if sample.percent.is_none() {
                                        p.text_faint
                                    } else if sample.percent.map_or(false, |v| v <= 20) && sample.power_source == PowerSource::Battery {
                                        p.danger
                                    } else {
                                        p.text
                                    };
                                    cell(ui, &level, font_mono_medium(12.0), level_color);
                                    cell(ui, sample.power_source.label(), font_regular(12.5), p.text);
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
                                    cell(ui, state, font_regular(12.5), state_color);
                                    cell(ui, &format::power_rate(sample.rate_mw), font_mono(11.5), p.text_muted);
                                    cell(ui, sample.source.label(), font_regular(12.0), p.text_muted);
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
            HistoryTab::Cleanup => {
                let events = self.clean_events.clone();
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::card_title(
                            ui,
                            "Cleanup history",
                            Some("Every optimization, manual or automatic, with its before and after values."),
                            &p,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::status_pill(ui, &format!("{} recorded", events.len()), Tone::Neutral, &p);
                        });
                    });
                    ui.add_space(10.0);
                    if events.is_empty() {
                        widgets::empty_state(
                            ui,
                            "No cleanups recorded",
                            "Run Optimize memory from Overview or Memory Cleaner. Each run is saved here with the trigger, areas, free memory before and after, and the result.",
                            &p,
                        );
                    } else {
                        egui::Grid::new("deryxen_clean_events_grid")
                            .num_columns(6)
                            .spacing([18.0, 9.0])
                            .striped(true)
                            .show(ui, |ui| {
                                cell(ui, "TIME", font_medium(11.0), p.text_faint);
                                cell(ui, "TRIGGER", font_medium(11.0), p.text_faint);
                                cell(ui, "AREAS", font_medium(11.0), p.text_faint);
                                cell(ui, "FREE MEMORY", font_medium(11.0), p.text_faint);
                                cell(ui, "RESULT", font_medium(11.0), p.text_faint);
                                cell(ui, "FREED / TIME", font_medium(11.0), p.text_faint);
                                ui.end_row();

                                for ev in events.iter().take(30) {
                                    cell(ui, &format::date_time(ev.timestamp), font_mono(11.5), p.text_muted);
                                    cell(ui, &ev.trigger, font_medium(12.0), p.text);
                                    cell(ui, &shorten(&ev.areas, 32), font_regular(12.0), p.text_muted);
                                    cell(
                                        ui,
                                        &format!(
                                            "{} → {}",
                                            format::bytes(ev.before_available_bytes),
                                            format::bytes(ev.after_available_bytes)
                                        ),
                                        font_mono(11.0),
                                        p.text,
                                    );
                                    ui.horizontal(|ui| {
                                        widgets::status_pill(
                                            ui,
                                            if ev.ok { "OK" } else { "Failed" },
                                            if ev.ok { Tone::Success } else { Tone::Warning },
                                            &p,
                                        );
                                    });
                                    let freed = if ev.freed_bytes > 0 {
                                        format!("+{}", format::bytes(ev.freed_bytes))
                                    } else {
                                        "No change".to_string()
                                    };
                                    cell(
                                        ui,
                                        &format!("{} · {} ms", freed, ev.duration_ms),
                                        font_mono(11.0),
                                        if ev.ok && ev.freed_bytes > 0 { p.success } else { p.text_muted },
                                    );
                                    ui.end_row();
                                }
                            });
                        ui.add_space(8.0);
                        widgets::label(
                            ui,
                            &format!(
                                "Stored locally in battery.db. {} cleanup event{} recorded; showing up to 30. Times are relative to now ({}) and use local time.",
                                events.len(),
                                if events.len() == 1 { "" } else { "s" },
                                format::date_time(now_ts())
                            ),
                            font_regular(11.5),
                            p.text_faint,
                        );
                    }
                });

                ui.add_space(10.0);
                widgets::icon_label(
                    ui,
                    Icon::Info,
                    "Freed memory is the difference in available physical memory before and after the run. Windows may reuse that memory for cache again, so a later reading can be different.",
                    p.text_faint,
                    font_regular(11.5),
                );
            }
        }
    }
}
