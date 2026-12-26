//! Digital Wellbeing screen: local screen-time dashboard and tracking settings.

use super::page_header;
use super::settings::{card, setting_row, setting_toggle, value_text};
use crate::app::{monday_of, DeryxenApp, Screen, SettingsSection};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate};
use deryxen_core::format;
use deryxen_core::settings::process_key;
use eframe::egui::{self, Align, Align2, CornerRadius, Layout, Sense, Ui, Vec2};
use std::time::Instant;

fn app_color(index: usize, p: &Palette) -> egui::Color32 {
    match index % 7 {
        0 => p.accent,
        1 => p.info,
        2 => p.success,
        3 => p.warning,
        4 => p.danger,
        5 => p.accent_hover,
        _ => p.text_faint,
    }
}

fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    if day == today {
        format!("Today · {}", day.format("%a %d %b"))
    } else {
        day.format("%a %d %b").to_string()
    }
}

fn percent_text(part: i64, total: i64) -> String {
    if total <= 0 {
        return "0%".to_string();
    }
    let pct = (part.max(0) as f64 / total as f64 * 100.0).clamp(0.0, 100.0);
    if pct >= 10.0 {
        format!("{pct:.0}%")
    } else {
        format!("{pct:.1}%")
    }
}

#[allow(clippy::too_many_arguments)]
fn stat_card(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    title: &str,
    value: &str,
    sub: &str,
    value_color: egui::Color32,
    mono: bool,
) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        widgets::card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            widgets::label(ui, title, font_medium(11.5), p.text_muted);
            ui.add_space(2.0);
            widgets::label(
                ui,
                value,
                if mono {
                    font_mono_medium(19.0)
                } else {
                    font_semibold(18.0)
                },
                value_color,
            );
            ui.add_space(1.0);
            widgets::label(ui, sub, font_regular(11.5), p.text_faint);
        });
    });
}

impl DeryxenApp {
    pub(crate) fn wellbeing_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let today = Local::now().date_naive();
        let selected = self.wellbeing_selected;
        let week_start = self.wellbeing_week_start;
        let tracking = self.settings.wellbeing.enabled;
        let week = self.wellbeing_week.clone();
        let apps = self.wellbeing_apps.clone();
        let expanded = self.wellbeing_apps_expanded;

        let week_total: i64 = week.iter().map(|(_, ms)| *ms).sum();
        let active_days = week.iter().filter(|(_, ms)| *ms > 0).count();
        let selected_total: i64 = apps.iter().map(|a| a.duration_ms).sum();
        let avg = if active_days > 0 {
            week_total / active_days as i64
        } else {
            0
        };
        let avg_text = if active_days > 0 {
            format::screen_time(avg)
        } else {
            "—".to_string()
        };
        let top_app_name = apps
            .first()
            .map(|a| crate::screens::shorten(&a.app_name, 15))
            .unwrap_or_else(|| "—".to_string());
        let top_app_sub = apps
            .first()
            .map(|a| {
                format!(
                    "{} · {}",
                    format::screen_time(a.duration_ms),
                    percent_text(a.duration_ms, selected_total)
                )
            })
            .unwrap_or_else(|| "No usage recorded".to_string());
        let best_day = week
            .iter()
            .max_by_key(|(_, ms)| *ms)
            .filter(|(_, ms)| *ms > 0)
            .map(|(day, ms)| format!("{} · {}", day.format("%a %d %b"), format::screen_time(*ms)))
            .unwrap_or_else(|| "—".to_string());

        page_header(
            ui,
            "Digital Wellbeing",
            Screen::Wellbeing.subtitle(),
            &p,
            |ui| {
                if tracking {
                    widgets::status_pill(ui, "Tracking on", Tone::Accent, &p);
                } else {
                    widgets::status_pill(ui, "Tracking paused", Tone::Neutral, &p);
                }
                if widgets::button_ex(
                    ui,
                    "Tracking settings",
                    Some(Icon::Settings),
                    BtnKind::Secondary,
                    &p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    self.screen = Screen::Settings;
                    self.settings_section = SettingsSection::Wellbeing;
                    self.settings_jump = Some(SettingsSection::Wellbeing);
                    self.settings_section_started = Instant::now();
                }
            },
        );
        ui.add_space(16.0);

        if !tracking {
            let mut enable = false;
            egui::Frame::new()
                .fill(p.warning_soft)
                .stroke(egui::Stroke::new(1.0_f32, alpha(p.warning, 110)))
                .corner_radius(CornerRadius::same(RADIUS_MD))
                .inner_margin(egui::Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        widgets::paint_icon(ui, rect, Icon::Info, p.warning);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            widgets::label(
                                ui,
                                "Screen-time tracking is paused",
                                font_semibold(13.5),
                                p.warning,
                            );
                            widgets::label(
                                ui,
                                "Deryxen is not recording app usage. Your existing history stays available below.",
                                font_regular(12.0),
                                p.text_muted,
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::button(ui, "Enable tracking", BtnKind::Secondary, &p, true)
                                .clicked()
                            {
                                enable = true;
                            }
                        });
                    });
                });
            if enable {
                self.settings.wellbeing.enabled = true;
                self.save_settings();
                self.toast("Screen-time tracking is on.", Tone::Success);
            }
            ui.add_space(12.0);
        }

        // ------------------------------------------------------------
        // Summary cards
        // ------------------------------------------------------------
        let gap = 12.0;
        let card_w = ((ui.available_width() - gap * 3.0) / 4.0).max(150.0);
        let week_range = format!(
            "{} – {}",
            week_start.format("%d %b"),
            (week_start + ChronoDuration::days(6)).format("%d %b")
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            stat_card(
                ui,
                &p,
                card_w,
                "Screen time",
                &format::screen_time(selected_total),
                &day_label(selected, today),
                p.text,
                true,
            );
            stat_card(
                ui,
                &p,
                card_w,
                "Daily average",
                &avg_text,
                &format!(
                    "{} active day{} this week",
                    active_days,
                    if active_days == 1 { "" } else { "s" }
                ),
                p.text,
                true,
            );
            stat_card(
                ui,
                &p,
                card_w,
                "This week",
                &format::screen_time(week_total),
                &week_range,
                p.text,
                true,
            );
            stat_card(
                ui,
                &p,
                card_w,
                "Most used app",
                &top_app_name,
                &top_app_sub,
                p.accent_text,
                false,
            );
        });

        // ------------------------------------------------------------
        // Seven-day chart with selectable days and stacked breakdown
        // ------------------------------------------------------------
        ui.add_space(14.0);
        let mut clicked_day: Option<NaiveDate> = None;
        let mut week_nav: Option<NaiveDate> = None;
        let mut go_today = false;
        widgets::card_frame(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let can_next = week_start + ChronoDuration::days(7) <= monday_of(today);
            ui.horizontal(|ui| {
                widgets::card_title(
                    ui,
                    "Screen time this week",
                    Some("Monday to Sunday · click a day to see its apps and totals"),
                    &p,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::icon_button(
                        ui,
                        Icon::ChevronRight,
                        "Next week",
                        &p,
                        can_next,
                        Tone::Neutral,
                    )
                    .clicked()
                        && can_next
                    {
                        week_nav = Some(week_start + ChronoDuration::days(7));
                    }
                    if widgets::icon_button(
                        ui,
                        Icon::ChevronLeft,
                        "Previous week",
                        &p,
                        true,
                        Tone::Neutral,
                    )
                    .clicked()
                    {
                        week_nav = Some(week_start - ChronoDuration::days(7));
                    }
                    if (week_start != monday_of(today) || selected != today)
                        && widgets::button(ui, "Today", BtnKind::Ghost, &p, true).clicked()
                    {
                        go_today = true;
                    }
                });
            });
            ui.add_space(8.0);
            if let Some(day) = widgets::week_bar_chart(ui, &week, selected, today, &p, 212.0) {
                clicked_day = Some(day);
            }
            ui.add_space(12.0);
            if selected_total > 0 {
                let mut segments: Vec<(String, i64, egui::Color32)> = Vec::new();
                let mut legend: Vec<(String, i64, egui::Color32)> = Vec::new();
                let top_sum: i64 = apps.iter().take(5).map(|a| a.duration_ms).sum();
                for (i, app) in apps.iter().take(5).enumerate() {
                    let color = app_color(i, &p);
                    segments.push((app.app_name.clone(), app.duration_ms, color));
                    legend.push((app.app_name.clone(), app.duration_ms, color));
                }
                let rest = selected_total - top_sum;
                if rest > 0 {
                    segments.push(("Other".to_string(), rest, p.text_faint));
                    legend.push(("Other".to_string(), rest, p.text_faint));
                }
                widgets::label(
                    ui,
                    format!(
                        "{} breakdown · {}",
                        day_label(selected, today),
                        format::screen_time(selected_total)
                    ),
                    font_medium(12.0),
                    p.text_muted,
                );
                ui.add_space(6.0);
                widgets::stacked_bar(ui, &segments, &p, 14.0);
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(14.0, 4.0);
                    for (name, ms, color) in &legend {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.5, *color);
                            widgets::label(
                                ui,
                                format!(
                                    "{} · {}",
                                    crate::screens::shorten(name, 18),
                                    percent_text(*ms, selected_total)
                                ),
                                font_regular(11.5),
                                p.text_muted,
                            );
                        });
                    }
                });
            } else {
                widgets::label(
                    ui,
                    "No application usage recorded for this day yet.",
                    font_regular(12.5),
                    p.text_muted,
                );
            }
        });
        if let Some(day) = clicked_day {
            self.select_wellbeing_day(day);
        }
        if let Some(next_start) = week_nav {
            let offset = selected.weekday().num_days_from_monday() as i64;
            let mut new_selected = next_start + ChronoDuration::days(offset);
            if new_selected > today {
                new_selected = today;
            }
            self.set_wellbeing_week(next_start, new_selected);
        }
        if go_today {
            self.set_wellbeing_week(monday_of(today), today);
        }

        // ------------------------------------------------------------
        // Top applications and summary
        // ------------------------------------------------------------
        ui.add_space(14.0);
        let avail = ui.available_width();
        let apps_w = (avail * 0.62).clamp(360.0, 900.0);
        let side_w = (avail - apps_w - 14.0).max(240.0);
        let mut toggle_expand = false;
        let mut open_settings = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.allocate_ui_with_layout(
                Vec2::new(apps_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(apps_w);
                    widgets::card_frame(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            widgets::card_title(
                                ui,
                                "Top applications",
                                Some(&format!(
                                    "{} · sorted by screen time",
                                    day_label(selected, today)
                                )),
                                &p,
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if selected_total > 0 {
                                    widgets::status_pill(
                                        ui,
                                        &format!(
                                            "{} app{}",
                                            apps.len(),
                                            if apps.len() == 1 { "" } else { "s" }
                                        ),
                                        Tone::Neutral,
                                        &p,
                                    );
                                }
                            });
                        });
                        ui.add_space(10.0);
                        if apps.is_empty() {
                            if !tracking {
                                widgets::empty_state(
                                    ui,
                                    "Tracking is paused",
                                    "Turn on screen-time tracking to record the apps you use. Existing history for other days stays available.",
                                    &p,
                                );
                            } else {
                                widgets::empty_state(
                                    ui,
                                    "No usage recorded for this day",
                                    "Deryxen counts the app in the foreground while you use Windows. Data for this day appears here as you work.",
                                    &p,
                                );
                            }
                        } else {
                            let show_count = if expanded {
                                apps.len()
                            } else {
                                apps.len().min(8)
                            };
                            for (i, app) in apps.iter().take(show_count).enumerate() {
                                let texture = self.app_icon(ui.ctx(), app);
                                let color = app_color(i, &p);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 9.0;
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(20.0, 26.0),
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            ui.set_width(20.0);
                                            widgets::label(
                                                ui,
                                                format!("{}", i + 1),
                                                font_regular(11.5),
                                                p.text_faint,
                                            );
                                        },
                                    );
                                    let (icon_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                                    match &texture {
                                        Some(texture) => {
                                            ui.painter().image(
                                                texture.id(),
                                                icon_rect,
                                                egui::Rect::from_min_max(
                                                    egui::pos2(0.0, 0.0),
                                                    egui::pos2(1.0, 1.0),
                                                ),
                                                egui::Color32::WHITE,
                                            );
                                        }
                                        None => {
                                            ui.painter().rect_filled(
                                                icon_rect,
                                                CornerRadius::same(RADIUS_SM),
                                                p.surface_alt,
                                            );
                                            let initial = app
                                                .app_name
                                                .chars()
                                                .next()
                                                .and_then(|c| c.to_uppercase().next())
                                                .unwrap_or('?');
                                            ui.painter().text(
                                                icon_rect.center(),
                                                Align2::CENTER_CENTER,
                                                initial.to_string(),
                                                font_semibold(12.0),
                                                p.text_muted,
                                            );
                                        }
                                    }
                                    let name = crate::screens::shorten(&app.app_name, 26);
                                    let label_resp =
                                        widgets::label(ui, name, font_medium(13.0), p.text);
                                    if let Some(path) = &app.app_path {
                                        let _ = label_resp.on_hover_text(path);
                                    }
                                    let right_w = 128.0_f32;
                                    let bar_w = (ui.available_width() - right_w).max(60.0);
                                    let frac = if selected_total > 0 {
                                        app.duration_ms as f32 / selected_total as f32
                                    } else {
                                        0.0
                                    };
                                    widgets::progress_bar(ui, frac, color, &p, 6.0, bar_w);
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            widgets::label(
                                                ui,
                                                format::screen_time(app.duration_ms),
                                                font_mono_medium(12.0),
                                                p.text,
                                            );
                                            widgets::label(
                                                ui,
                                                percent_text(app.duration_ms, selected_total),
                                                font_mono(11.0),
                                                p.text_muted,
                                            );
                                        },
                                    );
                                });
                                if i + 1 < show_count {
                                    ui.add_space(7.0);
                                }
                            }
                            if apps.len() > 8 {
                                ui.add_space(8.0);
                                let text = if expanded {
                                    "Show fewer".to_string()
                                } else {
                                    format!("Show all {} applications", apps.len())
                                };
                                if widgets::button(ui, &text, BtnKind::Ghost, &p, true).clicked()
                                {
                                    toggle_expand = true;
                                }
                            }
                        }
                    });
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(side_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(side_w);
                    widgets::card_frame(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        widgets::card_title(ui, "Summary", Some("Selected day and this week"), &p);
                        ui.add_space(10.0);
                        widgets::kv_row(ui, "Selected day", &day_label(selected, today), &p);
                        widgets::kv_row(
                            ui,
                            "Screen time",
                            &format::screen_time(selected_total),
                            &p,
                        );
                        widgets::kv_row(
                            ui,
                            "Applications used",
                            &format!("{}", apps.len()),
                            &p,
                        );
                        widgets::kv_row(
                            ui,
                            "Top application",
                            apps.first()
                                .map(|a| crate::screens::shorten(&a.app_name, 22))
                                .as_deref()
                                .unwrap_or("—"),
                            &p,
                        );
                        widgets::kv_row(
                            ui,
                            "Top app share",
                            &if selected_total > 0 {
                                apps.first()
                                    .map(|a| percent_text(a.duration_ms, selected_total))
                                    .unwrap_or_else(|| "—".to_string())
                            } else {
                                "—".to_string()
                            },
                            &p,
                        );
                        widgets::row_divider(ui, &p);
                        widgets::kv_row(
                            ui,
                            "Weekly screen time",
                            &format::screen_time(week_total),
                            &p,
                        );
                        widgets::kv_row(ui, "Daily average", &avg_text, &p);
                        widgets::kv_row(
                            ui,
                            "Active days",
                            &format!("{} of 7", active_days),
                            &p,
                        );
                        widgets::kv_row(ui, "Most active day", &best_day, &p);
                    });
                    ui.add_space(14.0);
                    widgets::card_frame(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        widgets::icon_label(
                            ui,
                            Icon::Wellbeing,
                            "How tracking works",
                            p.text_muted,
                            font_medium(12.5),
                        );
                        ui.add_space(6.0);
                        widgets::label(
                            ui,
                            "Deryxen counts the foreground app once a second while you are active. It ignores Deryxen itself, system processes, the lock screen, sleep and idle time. No window titles or keystrokes are stored.",
                            font_regular(12.0),
                            p.text_muted,
                        );
                        ui.add_space(8.0);
                        if widgets::button_ex(
                            ui,
                            "Tracking settings",
                            Some(Icon::Settings),
                            BtnKind::Secondary,
                            &p,
                            true,
                            0.0,
                        )
                        .clicked()
                        {
                            open_settings = true;
                        }
                    });
                },
            );
        });
        if toggle_expand {
            self.wellbeing_apps_expanded = !expanded;
        }
        if open_settings {
            self.screen = Screen::Settings;
            self.settings_section = SettingsSection::Wellbeing;
            self.settings_jump = Some(SettingsSection::Wellbeing);
            self.settings_section_started = Instant::now();
        }
    }

    /// Settings -> Digital Wellbeing: tracking switch, idle limit, excluded
    /// apps and local history controls.
    pub(crate) fn wellbeing_settings_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let mut changed = false;
        let mut clear_now = false;

        card(ui, p, |ui| {
            let mut enabled = self.settings.wellbeing.enabled;
            if setting_toggle(
                ui,
                "Track screen time",
                "Record the app in the foreground while you use Windows. When off, no new screen-time data is added. Existing history stays.",
                &mut enabled,
                p,
            ) {
                self.settings.wellbeing.enabled = enabled;
                changed = true;
                self.toast(
                    if enabled {
                        "Screen-time tracking is on."
                    } else {
                        "Screen-time tracking is paused."
                    },
                    Tone::Info,
                );
            }
            widgets::row_divider(ui, p);
            let secs = self.settings.wellbeing.idle_seconds;
            setting_row(
                ui,
                "Pause after inactivity",
                "Stop counting when there has been no mouse or keyboard input for this long. Counting resumes after your next input.",
                260.0,
                p,
                |ui| {
                    value_text(ui, format!("{secs} s"), p);
                    if ui
                        .add(
                            egui::Slider::new(
                                &mut self.settings.wellbeing.idle_seconds,
                                15..=600,
                            )
                            .show_value(false),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                },
            );
            widgets::row_divider(ui, p);
            widgets::label(ui, "What Deryxen records", font_medium(13.5), p.text);
            ui.add_space(2.0);
            widgets::label(
                ui,
                "The application name, its executable name and path, and how long it stays in the foreground. Window titles, keystrokes and websites are not recorded. Deryxen itself, Windows system processes, the lock screen, sleep and idle time are not counted.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(4.0);
            widgets::label(
                ui,
                "All records stay in the local Deryxen database on this PC. Application usage is never uploaded.",
                font_regular(12.5),
                p.text_muted,
            );
        });

        ui.add_space(16.0);

        let mut add_exclusion = false;
        card(ui, p, |ui| {
            widgets::label(ui, "Excluded applications", font_medium(13.5), p.text);
            ui.add_space(2.0);
            widgets::label(
                ui,
                "Apps on this list are never counted. Enter a process name such as chrome.exe.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(10.0);
            if self.settings.wellbeing.exclusions.is_empty() {
                widgets::label(
                    ui,
                    "No applications are excluded.",
                    font_regular(12.5),
                    p.text_faint,
                );
            } else {
                let mut remove: Option<String> = None;
                for name in self.settings.wellbeing.exclusions.clone() {
                    ui.horizontal(|ui| {
                        widgets::label(ui, &name, font_medium(13.0), p.text);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(
                                ui,
                                Icon::Close,
                                "Remove from exclusions",
                                p,
                                true,
                                Tone::Danger,
                            )
                            .clicked()
                            {
                                remove = Some(name.clone());
                            }
                        });
                    });
                }
                if let Some(name) = remove {
                    self.settings.wellbeing.exclusions.retain(|e| *e != name);
                    changed = true;
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                super::text_edit(ui, &mut self.new_wellbeing_exclusion, "chrome.exe", 220.0);
                if widgets::button(ui, "Add exclusion", BtnKind::Secondary, p, true).clicked() {
                    add_exclusion = true;
                }
            });
        });
        if add_exclusion {
            let raw = self.new_wellbeing_exclusion.trim().to_string();
            if raw.is_empty() {
                self.toast("Enter a process name such as chrome.exe.", Tone::Info);
            } else if self
                .settings
                .wellbeing
                .exclusions
                .iter()
                .any(|e| process_key(e) == process_key(&raw))
            {
                self.toast(format!("{raw} is already excluded."), Tone::Info);
            } else {
                self.settings.wellbeing.exclusions.push(raw.clone());
                self.new_wellbeing_exclusion.clear();
                changed = true;
                self.toast(format!("{raw} will not be counted."), Tone::Success);
            }
        }

        ui.add_space(16.0);

        card(ui, p, |ui| {
            widgets::label(ui, "Usage history", font_medium(13.5), p.text);
            ui.add_space(2.0);
            widgets::label(
                ui,
                "Screen-time records are stored in the local Deryxen database. Clearing them removes all recorded application usage for every day. Battery history and settings are not affected.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(10.0);
            if self.wellbeing_clear_confirm {
                widgets::label(
                    ui,
                    "Clear all recorded screen-time history on this PC?",
                    font_medium(13.0),
                    p.warning,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::button_ex(
                        ui,
                        "Clear screen-time history",
                        Some(Icon::Trash),
                        BtnKind::Danger,
                        p,
                        true,
                        0.0,
                    )
                    .clicked()
                    {
                        clear_now = true;
                    }
                    if widgets::button(ui, "Cancel", BtnKind::Secondary, p, true).clicked() {
                        self.wellbeing_clear_confirm = false;
                    }
                });
            } else if widgets::button_ex(
                ui,
                "Clear screen-time history",
                Some(Icon::Trash),
                BtnKind::DangerGhost,
                p,
                true,
                0.0,
            )
            .clicked()
            {
                self.wellbeing_clear_confirm = true;
            }
        });

        if clear_now {
            let cleared = self
                .db
                .lock()
                .map(|db| db.clear_app_usage().is_ok())
                .unwrap_or(false);
            self.wellbeing_clear_confirm = false;
            self.refresh_wellbeing();
            if cleared {
                self.toast("Screen-time history was cleared.", Tone::Success);
            } else {
                self.toast("Screen-time history could not be cleared.", Tone::Danger);
            }
        }
        if changed {
            self.save_settings();
            self.refresh_wellbeing();
        }
    }
}
