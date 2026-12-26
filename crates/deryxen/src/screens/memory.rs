//! Memory Cleaner screen: live memory, area selection, automation, exclusions
//! and the latest optimization report.

use super::{admin_banner, page_header, shorten, text_edit};
use crate::app::{now_ts, DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, GaugeText, Icon, Tone};
use deryxen_core::format;
use deryxen_core::memory::CleanArea;
use deryxen_core::settings::AutoMode;
use eframe::egui::{self, Align, Color32, Frame, Layout, Margin, Stroke, Ui};

fn risk_tone(area: CleanArea) -> Tone {
    match area.risk() {
        "Safe" | "Gentle" => Tone::Success,
        "Moderate" => Tone::Info,
        _ => Tone::Warning,
    }
}

fn area_row(ui: &mut Ui, area: CleanArea, enabled: &mut bool, p: &Palette) -> bool {
    let mut changed = false;
    let frame = if *enabled {
        Frame::new()
            .fill(p.surface_alt)
            .stroke(Stroke::new(1.0_f32, p.border))
    } else {
        Frame::new()
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0_f32, p.divider))
    };
    frame
        .corner_radius(egui::CornerRadius::same(RADIUS_SM))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if widgets::check_box(ui, enabled, p).changed() {
                    changed = true;
                }
                let text_w = (ui.available_width() - 6.0).max(140.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(text_w);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            widgets::label(ui, area.label(), font_medium(13.5), p.text);
                            widgets::status_pill(ui, area.risk(), risk_tone(area), p);
                        });
                        widgets::label(ui, area.description(), font_regular(12.0), p.text_muted);
                    },
                );
            });
        });
    ui.add_space(4.0);
    changed
}

impl DeryxenApp {
    pub(crate) fn memory_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let cleaning = self.cleaning;
        let mem = self.memory;

        page_header(ui, "Memory Cleaner", Screen::Memory.subtitle(), &p, |ui| {
            let text = if cleaning {
                "Optimizing…"
            } else {
                "Optimize now"
            };
            if widgets::button_ex(
                ui,
                text,
                Some(Icon::Bolt),
                BtnKind::Primary,
                &p,
                !cleaning,
                164.0,
            )
            .clicked()
            {
                self.request_clean("Memory Cleaner");
            }
            if widgets::button_ex(
                ui,
                "Optimizer",
                Some(Icon::Memory),
                BtnKind::Secondary,
                &p,
                true,
                120.0,
            )
            .clicked()
            {
                self.open_optimizer(ui.ctx());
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
        let left_w = (avail * 0.35).clamp(300.0, 360.0);
        let right_w = (avail - left_w - 14.0).max(380.0);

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
                "{} of {} used",
                format::bytes(mem.used_bytes),
                format::bytes(mem.total_bytes)
            )
        } else {
            "Unavailable on this system".to_string()
        };

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;

            // ---------------- Left column ----------------
            ui.allocate_ui_with_layout(egui::vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        widgets::arc_gauge(
                            ui,
                            204.0,
                            (mem.used_percent / 100.0).clamp(0.0, 1.0),
                            gauge_color,
                            &p,
                            GaugeText {
                                eyebrow: "Physical memory",
                                value: &gauge_value,
                                sub: &gauge_sub,
                            },
                        );
                    });
                    ui.add_space(10.0);
                    widgets::kv_row(ui, "In use", &if mem.total_bytes > 0 { format::bytes(mem.used_bytes) } else { "Unavailable".into() }, &p);
                    widgets::kv_row(ui, "Available", &if mem.total_bytes > 0 { format::bytes(mem.available_bytes) } else { "Unavailable".into() }, &p);
                    widgets::kv_row(ui, "Total", &if mem.total_bytes > 0 { format::bytes(mem.total_bytes) } else { "Unavailable".into() }, &p);
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    widgets::kv_row(
                        ui,
                        "Commit charge",
                        &format!(
                            "{} / {}",
                            shorten(&format::bytes(mem.commit_used_bytes), 10),
                            shorten(&format::bytes(mem.commit_limit_bytes), 10)
                        ),
                        &p,
                    );
                    widgets::kv_row(ui, "System file cache", &if mem.system_cache_bytes > 0 { format::bytes(mem.system_cache_bytes) } else { "Unavailable".into() }, &p);
                    widgets::kv_row(ui, "Processes", &format!("{}", mem.process_count), &p);
                });

                ui.add_space(16.0);

                // Last optimization report.
                widgets::card_frame(&p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        widgets::card_title(ui, "Last optimization", Some("This session"), &p);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cleaning {
                                ui.spinner();
                            } else if let Some(report) = &self.last_report {
                                widgets::status_pill(ui, if report.ok { "Completed" } else { "Needs attention" }, if report.ok { Tone::Success } else { Tone::Warning }, &p);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    if cleaning {
                        widgets::label(ui, "Optimizing selected areas…", font_medium(14.0), p.text);
                        ui.add_space(3.0);
                        let elapsed = self
                            .cleaning_started
                            .map(|t| t.elapsed().as_secs_f32())
                            .unwrap_or(0.0);
                        widgets::label(
                            ui,
                            format!("Windows is working through the selected areas. This usually takes a few seconds ({:.0}s).", elapsed),
                            font_regular(12.0),
                            p.text_muted,
                        );
                    } else if let Some(report) = self.last_report.clone() {
                        let freed = report.freed_bytes;
                        widgets::label(
                            ui,
                            if freed > 0 {
                                format!("{} freed", format::bytes(freed))
                            } else {
                                "No extra free memory this time".to_string()
                            },
                            font_semibold(21.0),
                            if freed > 0 { p.success } else { p.text },
                        );
                        widgets::label(
                            ui,
                            format!(
                                "Available {} to {} in {} ms",
                                format::bytes(report.before.available_bytes),
                                format::bytes(report.after.available_bytes),
                                report.duration_ms
                            ),
                            font_mono(10.5),
                            p.text_muted,
                        );
                        ui.add_space(2.0);
                        widgets::label(
                            ui,
                            format!("{}, {}", report.trigger, format::relative(report.requested_at, now_ts())),
                            font_regular(11.5),
                            p.text_faint,
                        );
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        for result in &report.areas {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let (icon_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(15.0), egui::Sense::hover());
                                if result.ok {
                                    widgets::paint_icon(ui, icon_rect, Icon::Check, p.success);
                                } else {
                                    widgets::paint_icon(ui, icon_rect, Icon::Close, p.warning);
                                }
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    widgets::label(ui, result.area.label(), font_medium(12.5), p.text);
                                    widgets::label(ui, result.detail.clone(), font_regular(11.5), p.text_muted);
                                });
                            });
                            ui.add_space(4.0);
                        }
                        if !report.ok {
                            widgets::label(ui, report.summary.clone(), font_regular(12.0), p.warning);
                        }
                    } else if let Some(event) = self.last_clean_event.clone() {
                        widgets::label(
                            ui,
                            if event.freed_bytes > 0 {
                                format!("{} freed", format::bytes(event.freed_bytes))
                            } else {
                                "No extra free memory".to_string()
                            },
                            font_semibold(21.0),
                            if event.freed_bytes > 0 { p.success } else { p.text },
                        );
                        widgets::label(
                            ui,
                            format!(
                                "Available {} to {} in {} ms",
                                format::bytes(event.before_available_bytes),
                                format::bytes(event.after_available_bytes),
                                event.duration_ms
                            ),
                            font_mono(10.5),
                            p.text_muted,
                        );
                        ui.add_space(4.0);
                        widgets::label(
                            ui,
                            format!("{}, {}", event.trigger, format::relative(event.timestamp, now_ts())),
                            font_regular(12.0),
                            p.text_muted,
                        );
                        widgets::label(ui, shorten(&event.areas, 60), font_regular(11.5), p.text_faint);
                        widgets::label(
                            ui,
                            "Run a new optimization to see per-area details.",
                            font_regular(11.5),
                            p.text_faint,
                        );
                    } else {
                        widgets::empty_state(
                            ui,
                            "No optimization run yet",
                            "Choose your areas on the right, then press Optimize now. Every run is saved to Activity History.",
                            &p,
                        );
                    }
                });
            });

            // ---------------- Right column ----------------
            ui.allocate_ui_with_layout(egui::vec2(right_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(right_w);

                // Areas.
                widgets::card_frame(&p).show(ui, |ui| {
                    widgets::card_title(
                        ui,
                        "Memory areas",
                        Some("Pick what each run should touch. The defaults are the gentler options."),
                        &p,
                    );
                    ui.add_space(10.0);
                    let mut changed = false;
                    let areas = &mut self.settings.cleaner.areas;
                    changed |= area_row(ui, CleanArea::CombinedPageList, &mut areas.combined_page_list, &p);
                    changed |= area_row(ui, CleanArea::ModifiedPageList, &mut areas.modified_page_list, &p);
                    changed |= area_row(ui, CleanArea::ProcessesWorkingSet, &mut areas.processes_working_set, &p);
                    changed |= area_row(ui, CleanArea::SystemWorkingSet, &mut areas.system_working_set, &p);
                    changed |= area_row(ui, CleanArea::StandbyList, &mut areas.standby_list, &p);
                    changed |= area_row(ui, CleanArea::StandbyListLowPriority, &mut areas.standby_list_low_priority, &p);
                    if changed {
                        self.save_settings();
                    }
                    ui.add_space(2.0);
                    widgets::label(
                        ui,
                        "Standby List purges all cached pages and is the most aggressive option. Standby List (Low Priority) is the gentler cache trim.",
                        font_regular(11.5),
                        p.text_faint,
                    );
                });

                ui.add_space(16.0);

                // Automation.
                widgets::card_frame(&p).show(ui, |ui| {
                    widgets::card_title(ui, "Automatic optimization", Some("Runs use the selected areas and exclusions."), &p);
                    ui.add_space(6.0);
                    let mut changed = false;
                    let cleaner = &mut self.settings.cleaner;
                    changed |= widgets::toggle_row(
                        ui,
                        "Optimize automatically",
                        "Let Deryxen run an optimization on a schedule or when free memory is low.",
                        &mut cleaner.auto_optimize,
                        &p,
                    );
                    if cleaner.auto_optimize {
                        ui.add_space(6.0);
                        let mut mode = cleaner.auto_mode;
                        if widgets::segmented(
                            ui,
                            &[(AutoMode::Interval, "On a schedule"), (AutoMode::Threshold, "Low free RAM")],
                            &mut mode,
                            &p,
                        ) {
                            cleaner.auto_mode = mode;
                            changed = true;
                        }
                        ui.add_space(8.0);
                        match cleaner.auto_mode {
                            AutoMode::Interval => {
                                ui.horizontal(|ui| {
                                    widgets::label(ui, "Run every", font_medium(13.5), p.text);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        widgets::label(ui, format!("{} min", cleaner.interval_minutes), font_mono_medium(12.5), p.text);
                                        if ui.add(egui::Slider::new(&mut cleaner.interval_minutes, 5..=480).show_value(false)).changed() {
                                            changed = true;
                                        }
                                    });
                                });
                                widgets::label(
                                    ui,
                                    "Runs at most once per minute. The timer starts when Deryxen opens.",
                                    font_regular(11.5),
                                    p.text_faint,
                                );
                            }
                            AutoMode::Threshold => {
                                ui.horizontal(|ui| {
                                    widgets::label(ui, "When free RAM is below", font_medium(13.5), p.text);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        widgets::label(ui, format!("{}%", cleaner.free_threshold_percent), font_mono_medium(12.5), p.text);
                                        if ui.add(egui::Slider::new(&mut cleaner.free_threshold_percent, 5..=50).show_value(false)).changed() {
                                            changed = true;
                                        }
                                    });
                                });
                                widgets::label(
                                    ui,
                                    "Runs at most once every 10 minutes, and only while free physical memory stays below the threshold.",
                                    font_regular(11.5),
                                    p.text_faint,
                                );
                            }
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);
                    }
                    changed |= widgets::toggle_row(
                        ui,
                        "Lower Deryxen priority while optimizing",
                        "Uses idle priority during the run so other apps stay responsive.",
                        &mut cleaner.run_on_low_priority,
                        &p,
                    );
                    changed |= widgets::toggle_row(
                        ui,
                        "Show notifications",
                        "In-app messages for optimization results and low battery alerts.",
                        &mut cleaner.notifications,
                        &p,
                    );
                    if changed {
                        self.save_settings();
                    }
                });

                ui.add_space(16.0);

                // Exclusions.
                widgets::card_frame(&p).show(ui, |ui| {
                    widgets::card_title(
                        ui,
                        "Process exclusions",
                        Some("These processes are never trimmed by Processes Working Set."),
                        &p,
                    );
                    ui.add_space(8.0);
                    let exclusions = self.settings.cleaner.exclusions.clone();
                    let mut remove_idx: Option<usize> = None;
                    if exclusions.is_empty() {
                        widgets::label(ui, "No exclusions. Every accessible process working set can be trimmed.", font_regular(12.5), p.text_muted);
                        ui.add_space(4.0);
                    } else {
                        // Show exclusions in a wrapping row of chips.
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            for (i, name) in exclusions.iter().enumerate() {
                                Frame::new()
                                    .fill(p.surface_alt)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(egui::CornerRadius::same(RADIUS_SM))
                                    .inner_margin(Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            widgets::label(ui, name.clone(), font_regular(12.0), p.text);
                                            if widgets::icon_button(ui, Icon::Close, "Remove exclusion", &p, true, Tone::Danger).clicked() {
                                                remove_idx = Some(i);
                                            }
                                        });
                                    });
                            }
                        });
                        ui.add_space(4.0);
                    }
                    if let Some(i) = remove_idx {
                        if i < self.settings.cleaner.exclusions.len() {
                            self.settings.cleaner.exclusions.remove(i);
                            self.save_settings();
                        }
                    }
                    ui.add_space(2.0);
                    let input_w = (ui.available_width() - 78.0).max(120.0);
                    let mut add = false;
                    ui.horizontal(|ui| {
                        let resp = text_edit(ui, &mut self.new_exclusion, "Process name, e.g. chrome.exe", input_w);
                        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if widgets::button(ui, "Add", BtnKind::Secondary, &p, true).clicked() || enter {
                            add = true;
                        }
                    });
                    if add {
                        let name = self.new_exclusion.trim().to_string();
                        if name.is_empty() {
                            self.toast("Type a process name before adding it.", Tone::Warning);
                        } else if deryxen_core::settings::is_excluded(&name, &self.settings.cleaner.exclusions) {
                            self.toast(format!("\"{name}\" is already excluded."), Tone::Info);
                            self.new_exclusion.clear();
                        } else {
                            self.settings.cleaner.exclusions.push(name.clone());
                            self.new_exclusion.clear();
                            self.save_settings();
                            self.toast(format!("{name} added to exclusions."), Tone::Success);
                        }
                    }
                    ui.add_space(4.0);
                    widgets::label(
                        ui,
                        "Exclusions match the process file name, ignoring case. Deryxen never trims its own process.",
                        font_regular(11.5),
                        p.text_faint,
                    );
                });

                ui.add_space(10.0);
                widgets::label(
                    ui,
                    "Windows already manages memory automatically. Cleaning asks it to release cached and unused pages sooner. It does not add RAM, and apps may need to reload data from disk afterwards.",
                    font_regular(11.5),
                    p.text_faint,
                );
            });
        });

        ui.add_space(16.0);

        // ------------------------------------------------------------
        // Cleanup activity history
        // ------------------------------------------------------------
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
                        super::cell(ui, "Time", font_medium(11.5), p.text_faint);
                        super::cell(ui, "Trigger", font_medium(11.5), p.text_faint);
                        super::cell(ui, "Areas", font_medium(11.5), p.text_faint);
                        super::cell(ui, "Free memory", font_medium(11.5), p.text_faint);
                        super::cell(ui, "Result", font_medium(11.5), p.text_faint);
                        super::cell(ui, "Freed / time", font_medium(11.5), p.text_faint);
                        ui.end_row();

                        for ev in events.iter().take(30) {
                            super::cell(ui, &format::date_time(ev.timestamp), font_mono(11.5), p.text_muted);
                            super::cell(ui, &ev.trigger, font_medium(12.0), p.text);
                            super::cell(ui, &shorten(&ev.areas, 32), font_regular(12.0), p.text_muted);
                            super::cell(
                                ui,
                                &format!(
                                    "{} to {}",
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
                            super::cell(
                                ui,
                                &format!("{}, {} ms", freed, ev.duration_ms),
                                font_mono(11.0),
                                if ev.ok && ev.freed_bytes > 0 { p.success } else { p.text_muted },
                            );
                            ui.end_row();
                        }
                    });
                ui.add_space(8.0);
                widgets::label(
                    ui,
                    format!(
                        "Stored locally in battery.db. {} cleanup event{} recorded; showing up to 30.",
                        events.len(),
                        if events.len() == 1 { "" } else { "s" }
                    ),
                    font_regular(11.5),
                    p.text_faint,
                );
            }
        });
    }
}
