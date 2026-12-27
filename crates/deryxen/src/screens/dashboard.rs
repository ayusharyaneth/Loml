//! Overview screen: customizable system dashboard.

use super::page_header;
use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use deryxen_core::disk_lookup;
use deryxen_core::format;
use deryxen_core::settings;
use eframe::egui::{self, Align, Layout, Stroke, Ui};

impl DeryxenApp {
    pub(crate) fn dashboard_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();

        page_header(ui, "Overview", Screen::Dashboard.subtitle(), &p, |ui| {
            if self.dashboard_edit {
                if widgets::button_ex(
                    ui,
                    "Done",
                    Some(Icon::Check),
                    BtnKind::Primary,
                    &p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    self.settings.dashboard.blocks = self.dashboard_draft.clone();
                    self.dashboard_edit = false;
                    self.dashboard_add_open = false;
                    self.save_settings();
                }
                if widgets::button_ex(
                    ui,
                    "Cancel",
                    Some(Icon::Close),
                    BtnKind::Secondary,
                    &p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    self.dashboard_edit = false;
                    self.dashboard_draft.clear();
                    self.dashboard_add_open = false;
                }
                if widgets::button_ex(
                    ui,
                    "Restore default",
                    Some(Icon::Restart),
                    BtnKind::Ghost,
                    &p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    self.dashboard_draft = settings::default_dashboard_blocks();
                }
            } else if widgets::button_ex(
                ui,
                "Edit Dashboard",
                Some(Icon::Settings),
                BtnKind::Secondary,
                &p,
                true,
                0.0,
            )
            .clicked()
            {
                self.dashboard_edit = true;
                self.dashboard_draft = self.settings.dashboard.blocks.clone();
                self.dashboard_add_open = false;
            }
        });

        ui.add_space(16.0);

        if !self.elevated {
            if super::admin_banner(ui, &p) {
                self.elevate_and_restart(ui.ctx());
            }
            ui.add_space(12.0);
        }

        let blocks: Vec<String> = if self.dashboard_edit {
            self.dashboard_draft.clone()
        } else {
            self.settings.dashboard.blocks.clone()
        };

        // Render each block. In edit mode wrap with drag/remove affordances.
        let mut remove_idx: Option<usize> = None;
        for (i, block_id) in blocks.iter().enumerate() {
            let id = block_id.clone();

            // The battery block is hidden completely when no battery is present.
            if id == "battery" && !self.battery.present {
                continue;
            }
            let frame_resp = widgets::card_frame(&p).show(ui, |ui| {
                if self.dashboard_edit {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        widgets::label(ui, "⋮⋮", font_medium(16.0), p.text_faint);
                        widgets::label(
                            ui,
                            settings::dashboard_block_name(&id),
                            font_semibold(14.0),
                            p.text,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(
                                ui,
                                Icon::Close,
                                "Remove block",
                                &p,
                                true,
                                Tone::Danger,
                            )
                            .clicked()
                            {
                                remove_idx = Some(i);
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                }

                self.render_dashboard_block(ui, &p, &id);
            });

            if self.dashboard_edit {
                let rect = frame_resp.response.rect;
                let drag_id = ui.id().with(("dashdrag", i));
                let resp = ui.interact(rect, drag_id, egui::Sense::drag());
                if resp.drag_started() {
                    resp.dnd_set_drag_payload(i);
                }
                if let Some(from) = resp.dnd_hover_payload::<usize>() {
                    let from = *from;
                    if from != i {
                        let painter = ui.painter();
                        painter.rect_stroke(
                            rect,
                            egui::CornerRadius::same(RADIUS_MD),
                            Stroke::new(2.0_f32, p.accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                if let Some(from) = resp.dnd_release_payload::<usize>() {
                    let from = *from;
                    if from != i {
                        let item = self.dashboard_draft.remove(from);
                        let target = if from < i { i.saturating_sub(1) } else { i };
                        let target = target.min(self.dashboard_draft.len());
                        self.dashboard_draft.insert(target, item);
                    }
                }
            }

            ui.add_space(12.0);
        }

        if let Some(i) = remove_idx {
            if i < self.dashboard_draft.len() {
                self.dashboard_draft.remove(i);
            }
        }

        // Add Block section (edit mode only).
        if self.dashboard_edit {
            ui.add_space(4.0);
            let add_label = if self.dashboard_add_open {
                "Hide available blocks"
            } else {
                "Add Block"
            };
            if widgets::button_ex(ui, add_label, None, BtnKind::Secondary, &p, true, 0.0).clicked()
            {
                self.dashboard_add_open = !self.dashboard_add_open;
            }

            if self.dashboard_add_open {
                ui.add_space(10.0);
                widgets::card_frame(&p).show(ui, |ui| {
                    widgets::label(ui, "Available blocks", font_semibold(14.0), p.text);
                    ui.add_space(8.0);
                    let available: Vec<String> = settings::DASHBOARD_BLOCKS
                        .iter()
                        .map(|s| s.to_string())
                        .filter(|id| !(id == "battery" && !self.battery.present))
                        .filter(|id| !self.dashboard_draft.iter().any(|b| b == id))
                        .collect();
                    if available.is_empty() {
                        widgets::label(
                            ui,
                            "All blocks are already on the dashboard.",
                            font_regular(12.5),
                            p.text_muted,
                        );
                    } else {
                        for id in available {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.vertical(|ui| {
                                    widgets::label(
                                        ui,
                                        settings::dashboard_block_name(&id),
                                        font_medium(13.0),
                                        p.text,
                                    );
                                    widgets::label(
                                        ui,
                                        settings::dashboard_block_description(&id),
                                        font_regular(11.5),
                                        p.text_muted,
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if widgets::button(ui, "Add", BtnKind::Secondary, &p, true)
                                        .clicked()
                                    {
                                        self.dashboard_draft.push(id.clone());
                                    }
                                });
                            });
                            ui.add_space(6.0);
                        }
                    }
                });
            }
        }

        if blocks.is_empty() && !self.dashboard_edit {
            widgets::empty_state(
                ui,
                "No dashboard blocks",
                "Click Edit Dashboard to add blocks.",
                &p,
            );
        }
    }

    fn render_dashboard_block(&mut self, ui: &mut Ui, p: &Palette, id: &str) {
        match id {
            "system_overview" => self.block_system_overview(ui, p),
            "memory" => self.block_memory(ui, p),
            "cpu" => self.block_cpu(ui, p),
            "storage" => self.block_storage(ui, p),
            "battery" => self.block_battery(ui, p),
            "quick_actions" => self.block_quick_actions(ui, p),
            "memory_cleaner" => self.block_memory_cleaner(ui, p),
            "drive_cleaner" => self.block_drive_cleaner(ui, p),
            "system_info" => self.block_system_info(ui, p),
            _ => {
                widgets::label(ui, "Unknown block", font_regular(12.0), p.text_muted);
            }
        }
    }

    fn block_system_overview(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(
            ui,
            "System Overview",
            Some("Device and operating system"),
            p,
        );
        ui.add_space(8.0);
        let device = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "This PC".to_string());
        widgets::kv_row(ui, "Device", &device, p);
        widgets::kv_row(ui, "Operating system", std::env::consts::OS, p);
        widgets::kv_row(ui, "Architecture", std::env::consts::ARCH, p);
        if self.memory.total_bytes > 0 {
            widgets::kv_row(
                ui,
                "Installed RAM",
                &format::bytes(self.memory.total_bytes),
                p,
            );
        }
        let drives = disk_lookup::list_drives();
        if !drives.is_empty() {
            widgets::kv_row(ui, "Drives", &drives.len().to_string(), p);
        }
    }

    fn block_memory(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(ui, "Memory Usage", Some("Live physical RAM"), p);
        if self.elevated {
            widgets::label(ui, "Elevated", font_medium(11.5), p.success);
        }
        ui.add_space(8.0);
        let mem = self.memory;
        if mem.total_bytes > 0 {
            let pct = mem.used_percent;
            let color = if pct >= 90.0 {
                p.danger
            } else if pct >= 75.0 {
                p.warning
            } else {
                p.accent
            };
            widgets::label(ui, format!("{pct:.0}%"), font_bold(30.0), p.text);
            widgets::label(
                ui,
                format!(
                    "{} in use of {}",
                    format::bytes(mem.used_bytes),
                    format::bytes(mem.total_bytes)
                ),
                font_regular(12.0),
                p.text_muted,
            );
            ui.add_space(6.0);
            widgets::progress_bar(ui, (pct / 100.0).clamp(0.0, 1.0), color, p, 8.0, 0.0);
            ui.add_space(6.0);
            widgets::kv_row(ui, "Available", &format::bytes(mem.available_bytes), p);
            widgets::kv_row(
                ui,
                "Commit charge",
                &format!(
                    "{} / {}",
                    format::bytes(mem.commit_used_bytes),
                    format::bytes(mem.commit_limit_bytes)
                ),
                p,
            );
        } else {
            widgets::label(ui, "Unavailable", font_semibold(20.0), p.text);
            widgets::label(
                ui,
                "Memory data could not be read.",
                font_regular(12.0),
                p.text_muted,
            );
        }
    }

    fn block_cpu(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(ui, "CPU Usage", Some("Live utilization"), p);
        widgets::label(ui, "Live", font_medium(11.5), p.accent);
        ui.add_space(8.0);
        let cpu = crate::watcher::latest_cpu().unwrap_or_default();
        match cpu.cpu_rounded() {
            Some(pct) => {
                let color = if pct >= 90 {
                    p.danger
                } else if pct >= 75 {
                    p.warning
                } else {
                    p.accent
                };
                widgets::label(ui, format!("{pct}%"), font_bold(30.0), p.text);
                ui.add_space(6.0);
                widgets::progress_bar(ui, (pct as f32 / 100.0).clamp(0.0, 1.0), color, p, 8.0, 0.0);
            }
            None => {
                widgets::label(ui, "Measuring…", font_semibold(20.0), p.text);
                widgets::label(
                    ui,
                    "CPU data appears after the first sample.",
                    font_regular(12.0),
                    p.text_muted,
                );
            }
        }
    }

    fn block_storage(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(ui, "Storage Overview", Some("Drive capacity"), p);
        ui.add_space(8.0);
        let drives = disk_lookup::list_drives();
        if drives.is_empty() {
            widgets::empty_state(ui, "No drives", "No storage devices were reported.", p);
            return;
        }
        for drive in drives.iter().take(6) {
            let pct = if drive.total_bytes > 0 {
                drive.used_bytes as f32 / drive.total_bytes as f32
            } else {
                0.0
            };
            let color = if pct >= 0.9 {
                p.danger
            } else if pct >= 0.75 {
                p.warning
            } else {
                p.info
            };
            ui.horizontal(|ui| {
                widgets::label(ui, drive.name.clone(), font_medium(12.5), p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::label(
                        ui,
                        format!(
                            "{} / {}",
                            format::bytes(drive.used_bytes),
                            format::bytes(drive.total_bytes)
                        ),
                        font_mono(11.0),
                        p.text_muted,
                    );
                });
            });
            widgets::progress_bar(ui, pct, color, p, 6.0, 0.0);
            ui.add_space(8.0);
        }
    }

    fn block_battery(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(ui, "Battery Status", Some("Power"), p);
        ui.add_space(8.0);
        let bat = self.battery.clone();
        if !bat.present {
            widgets::label(ui, "No battery detected", font_semibold(17.0), p.text);
            widgets::label(
                ui,
                "Windows did not report a system battery.",
                font_regular(12.0),
                p.text_muted,
            );
            return;
        }
        let pct_text = match bat.percent {
            Some(v) => format!("{v}%"),
            None => "Unavailable".to_string(),
        };
        widgets::label(ui, pct_text, font_bold(28.0), p.text);
        widgets::label(ui, bat.status_label(), font_medium(12.5), p.text_muted);
        ui.add_space(6.0);
        if let Some(v) = bat.percent {
            let color = if bat.charging {
                p.accent
            } else if v <= 20 && bat.power_source == deryxen_core::battery::PowerSource::Battery {
                p.danger
            } else {
                p.info
            };
            widgets::progress_bar(ui, v as f32 / 100.0, color, p, 8.0, 0.0);
        }
        ui.add_space(6.0);
        widgets::kv_row(ui, "Power source", bat.power_source.label(), p);
        if let Some(health) = bat.health_percent {
            widgets::kv_row(
                ui,
                "Battery health",
                &format!("{health:.0}% of design capacity"),
                p,
            );
        }
    }

    fn block_quick_actions(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(ui, "Quick Actions", Some("Shortcuts"), p);
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            if widgets::button(ui, "Memory Cleaner", BtnKind::Secondary, p, true).clicked() {
                self.screen = Screen::Memory;
            }
            if widgets::button(ui, "Drive Cleaner", BtnKind::Secondary, p, true).clicked() {
                self.screen = Screen::DriveCleaner;
            }
            if widgets::button(ui, "Settings", BtnKind::Secondary, p, true).clicked() {
                self.screen = Screen::Settings;
            }
            if widgets::button(ui, "Optimize memory", BtnKind::Primary, p, !self.cleaning).clicked()
            {
                self.request_clean("Overview");
            }
        });
    }

    fn block_memory_cleaner(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(ui, "Memory Cleaner", Some("Shortcut and status"), p);
        ui.add_space(8.0);
        let auto = self.settings.cleaner.auto_optimize;
        widgets::label(
            ui,
            if auto {
                "Auto optimize is on"
            } else {
                "Auto optimize is off"
            },
            font_semibold(16.0),
            p.text,
        );
        if let Some(event) = self.last_clean_event.clone() {
            let ago = (crate::app::now_ts() - event.timestamp).max(0);
            let mins = ago / 60;
            let when = if mins < 1 {
                "just now".to_string()
            } else if mins < 60 {
                format!("{mins} min ago")
            } else {
                format!("{} h ago", mins / 60)
            };
            widgets::label(
                ui,
                format!(
                    "Last run {when}, freed {}",
                    format::bytes(event.freed_bytes)
                ),
                font_regular(12.0),
                p.text_muted,
            );
        }
        ui.add_space(6.0);
        if widgets::button(ui, "Open Memory Cleaner", BtnKind::Secondary, p, true).clicked() {
            self.screen = Screen::Memory;
        }
    }

    fn block_drive_cleaner(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(ui, "Drive Cleaner", Some("Shortcut"), p);
        ui.add_space(8.0);
        if let Some(scan) = self.drive_scan.clone() {
            widgets::label(
                ui,
                format!("{} can be cleaned", format::bytes(scan.total_size)),
                font_semibold(16.0),
                p.text,
            );
            widgets::label(
                ui,
                format!("{} items found", scan.total_count),
                font_regular(12.0),
                p.text_muted,
            );
        } else {
            widgets::label(ui, "Not scanned yet", font_semibold(16.0), p.text);
        }
        ui.add_space(6.0);
        if widgets::button(ui, "Open Drive Cleaner", BtnKind::Secondary, p, true).clicked() {
            self.screen = Screen::DriveCleaner;
        }
    }

    fn block_system_info(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_title(ui, "System Information", Some("Details"), p);
        ui.add_space(8.0);
        widgets::kv_row(ui, "Elevated", if self.elevated { "Yes" } else { "No" }, p);
        widgets::kv_row(ui, "Processes", &self.processes.len().to_string(), p);
        widgets::kv_row(ui, "Version", deryxen_core::VERSION, p);
        if self.memory.total_bytes > 0 {
            widgets::kv_row(
                ui,
                "Process count",
                &self.memory.process_count.to_string(),
                p,
            );
        }
    }
}
