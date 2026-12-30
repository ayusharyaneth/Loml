//! Overview screen: customizable system dashboard laid out in the design grid.

use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use chrono::{Local, TimeZone};
use deryxen_core::battery::PowerSource;
use deryxen_core::disk_lookup::{self, DriveInfo};
use deryxen_core::format;
use deryxen_core::settings;
use deryxen_core::system_facts;
use eframe::egui::{self, Align, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Ui, Vec2};
use std::time::{Duration, Instant};

/// Horizontal space between cards in the Overview grid.
const GRID_GAP: f32 = 16.0;
/// Vertical space between card rows in the Overview grid.
const GRID_GAP_Y: f32 = 18.0;
/// Inner padding of every Overview card.
const CARD_PAD: f32 = 20.0;
/// Corner radius of every Overview card.
const CARD_RADIUS: u8 = 10;

impl DeryxenApp {
    pub(crate) fn dashboard_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        self.sample_cpu_history();

        // Page header: title, subtitle and action buttons, like the reference.
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                widgets::label(ui, "Overview", font_bold(32.0), p.text);
                widgets::label(
                    ui,
                    Screen::Dashboard.subtitle(),
                    font_regular(14.5),
                    p.text_muted,
                );
            });
            // The action buttons sit lower than the title, level with the
            // subtitle, like the design reference.
            ui.vertical(|ui| {
                ui.add_space(27.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 36.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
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
                            "Edit dashboard",
                            Some(Icon::Pencil),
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
                    },
                );
            });
        });

        ui.add_space(26.0);

        if !self.elevated {
            if super::admin_banner(ui, &p) {
                self.elevate_and_restart(ui.ctx());
            }
            ui.add_space(12.0);
        }

        if self.dashboard_edit {
            self.dashboard_edit_ui(ui, &p);
        } else {
            self.dashboard_grid_ui(ui, &p);
        }
    }

    /// Keep the recent CPU readings that feed the Overview sparkline.
    fn sample_cpu_history(&mut self) {
        let due = self
            .cpu_history_last
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
        if !due {
            return;
        }
        let Some(cpu) = crate::watcher::latest_cpu() else {
            return;
        };
        let Some(pct) = cpu.total_percent else {
            return;
        };
        if self.cpu_history.len() >= 60 {
            self.cpu_history.remove(0);
        }
        self.cpu_history.push(pct.clamp(0.0, 100.0));
        self.cpu_history_last = Some(Instant::now());
    }

    // ------------------------------------------------------------------
    // Design grid (view mode)
    // ------------------------------------------------------------------

    fn dashboard_grid_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let blocks: Vec<String> = self
            .settings
            .dashboard
            .blocks
            .iter()
            .filter(|id| !(id.as_str() == "battery" && !self.battery.present))
            .cloned()
            .collect();
        if blocks.is_empty() {
            widgets::empty_state(
                ui,
                "No dashboard blocks",
                "Click Edit dashboard to add blocks.",
                p,
            );
            return;
        }

        let avail = ui.available_width();
        let stacked = avail < 760.0;
        let has_quick = blocks.iter().any(|b| b == "quick_actions");
        let span = |id: &str| -> u32 {
            match id {
                "system_overview" => 3,
                "storage" if has_quick => 2,
                "storage" => 3,
                _ => 1,
            }
        };

        let mut i = 0;
        while i < blocks.len() {
            let units = if stacked { 1 } else { span(&blocks[i]) };
            let mut row: Vec<(String, u32)> = vec![(blocks[i].clone(), units)];
            let mut total = units;
            let mut next = i + 1;
            while !stacked && total < 3 && next < blocks.len() {
                let s = span(&blocks[next]);
                if total + s > 3 {
                    break;
                }
                total += s;
                row.push((blocks[next].clone(), s));
                next += 1;
            }

            let min_h = row
                .iter()
                .map(|(id, _)| block_min_height(id))
                .fold(0.0_f32, f32::max);
            let gaps = GRID_GAP * (row.len() as f32 - 1.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GRID_GAP;
                for (id, s) in &row {
                    let w = ((avail - gaps) * (*s as f32 / total as f32)).floor();
                    ui.allocate_ui_with_layout(
                        Vec2::new(w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(w);
                            self.render_grid_block(ui, p, id, w, min_h);
                        },
                    );
                }
            });
            ui.add_space(GRID_GAP_Y);
            i = next;
        }
    }

    fn render_grid_block(&mut self, ui: &mut Ui, p: &Palette, id: &str, w: f32, min_h: f32) {
        dash_card(p).show(ui, |ui| {
            ui.set_min_width((w - CARD_PAD * 2.0).max(0.0));
            if min_h > 0.0 {
                ui.set_min_height((min_h - CARD_PAD * 2.0).max(0.0));
            }
            self.render_dashboard_block(ui, p, id);
        });
    }

    // ------------------------------------------------------------------
    // Edit mode (vertical list with drag, remove and add)
    // ------------------------------------------------------------------

    fn dashboard_edit_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let blocks = self.dashboard_draft.clone();
        let mut remove_idx: Option<usize> = None;

        for (i, block_id) in blocks.iter().enumerate() {
            let id = block_id.clone();
            if id == "battery" && !self.battery.present {
                continue;
            }
            let frame_resp = dash_card(p).show(ui, |ui| {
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
                            p,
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
                hairline(ui, p);
                ui.add_space(8.0);
                self.render_dashboard_block(ui, p, &id);
            });

            let rect = frame_resp.response.rect;
            let drag_id = ui.id().with(("dashdrag", i));
            let resp = ui.interact(rect, drag_id, egui::Sense::drag());
            if resp.drag_started() {
                resp.dnd_set_drag_payload(i);
            }
            if let Some(from) = resp.dnd_hover_payload::<usize>() {
                let from = *from;
                if from != i {
                    ui.painter().rect_stroke(
                        rect,
                        egui::CornerRadius::same(CARD_RADIUS),
                        egui::Stroke::new(2.0_f32, p.accent),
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

            ui.add_space(GRID_GAP);
        }

        if let Some(i) = remove_idx {
            if i < self.dashboard_draft.len() {
                self.dashboard_draft.remove(i);
            }
        }

        ui.add_space(4.0);
        let add_label = if self.dashboard_add_open {
            "Hide available blocks"
        } else {
            "Add Block"
        };
        if widgets::button_ex(ui, add_label, None, BtnKind::Secondary, p, true, 0.0).clicked() {
            self.dashboard_add_open = !self.dashboard_add_open;
        }

        if self.dashboard_add_open {
            ui.add_space(10.0);
            dash_card(p).show(ui, |ui| {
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
                                if widgets::button(ui, "Add", BtnKind::Secondary, p, true).clicked()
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

        if blocks.is_empty() {
            widgets::empty_state(
                ui,
                "No dashboard blocks",
                "Click Add Block to add blocks.",
                p,
            );
        }
    }

    // ------------------------------------------------------------------
    // Blocks
    // ------------------------------------------------------------------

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
        card_header(ui, p, Icon::Monitor, "System overview", "", None);
        ui.add_space(14.0);
        let device = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "This PC".to_string());
        let os = system_facts::os_name();
        let arch = match std::env::consts::ARCH {
            "x86_64" => "x86_64".to_string(),
            "aarch64" => "arm64".to_string(),
            other => other.to_string(),
        };
        let ram = if self.memory.total_bytes > 0 {
            format::bytes(self.memory.total_bytes)
        } else {
            "Unavailable".to_string()
        };
        let drives = disk_lookup::list_drives();
        let items = [
            ("Device name", device),
            ("Operating system", os),
            ("Architecture", arch),
            ("Installed RAM", ram),
            ("Drives", format!("{} available", drives.len())),
        ];
        let inner = ui.available_width();
        let sep = 33.0_f32;
        let col_w = ((inner - sep * 4.0) / 5.0).max(60.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (i, (key, value)) in items.into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(16.0);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 38.0), Sense::hover());
                    ui.painter().rect_filled(r, 0.0, p.divider);
                    ui.add_space(16.0);
                }
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(col_w);
                        widgets::label(ui, key, font_regular(12.0), p.text_muted);
                        ui.add_space(3.0);
                        widgets::label(ui, value, font_semibold(15.0), p.text);
                    },
                );
            }
        });
    }

    fn block_memory(&mut self, ui: &mut Ui, p: &Palette) {
        let mem = self.memory;
        let badge = if self.elevated {
            Some(("Elevated", Tone::Warning, Icon::Pulse))
        } else {
            None
        };
        card_header(ui, p, Icon::Memory, "Memory usage", "", badge);
        ui.add_space(12.0);
        if mem.total_bytes == 0 {
            widgets::label(ui, "Unavailable", font_semibold(22.0), p.text);
            widgets::label(
                ui,
                "Memory data could not be read.",
                font_regular(12.0),
                p.text_muted,
            );
            return;
        }
        let pct = mem.used_percent.clamp(0.0, 100.0);
        let detail = format!(
            "{} of {} used",
            format::bytes(mem.used_bytes),
            format::bytes(mem.total_bytes)
        );
        big_stat_row(ui, &format!("{pct:.0}%"), &detail, p);
        ui.add_space(10.0);
        let color = if pct >= 90.0 { p.danger } else { p.warning };
        widgets::progress_bar(ui, pct / 100.0, color, p, 8.0, 0.0);
        ui.add_space(14.0);
        hairline(ui, p);
        ui.add_space(12.0);
        let col_w = ((ui.available_width() - GRID_GAP) / 2.0).max(60.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GRID_GAP;
            mini_stat(
                ui,
                p,
                "Available",
                &format::bytes(mem.available_bytes),
                col_w,
            );
            mini_stat(
                ui,
                p,
                "Commit charge",
                &format!(
                    "{} / {}",
                    format::bytes(mem.commit_used_bytes),
                    format::bytes(mem.commit_limit_bytes)
                ),
                col_w,
            );
        });
    }

    fn block_cpu(&mut self, ui: &mut Ui, p: &Palette) {
        let facts = system_facts::cpu_facts();
        let mut parts: Vec<String> = Vec::new();
        if let Some(ghz) = facts.ghz {
            parts.push(format!("{ghz:.1} GHz"));
        }
        if let Some(cores) = facts.cores {
            parts.push(format!("{cores} cores"));
        }
        let detail = if parts.is_empty() {
            "Live utilization".to_string()
        } else {
            parts.join(" · ")
        };
        card_header(
            ui,
            p,
            Icon::Cpu,
            "CPU usage",
            "",
            Some(("Live", Tone::Accent, Icon::Pulse)),
        );
        ui.add_space(12.0);
        let cpu = crate::watcher::latest_cpu().unwrap_or_default();
        match cpu.cpu_rounded() {
            Some(pct) => {
                big_stat_row(ui, &format!("{pct}%"), &detail, p);
                ui.add_space(10.0);
                let color = if pct >= 90 { p.danger } else { p.accent };
                widgets::progress_bar(ui, pct as f32 / 100.0, color, p, 8.0, 0.0);
                ui.add_space(12.0);
                cpu_sparkline(ui, &self.cpu_history, p, 36.0);
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    widgets::label(ui, "Last 60 seconds", font_regular(11.5), p.text_muted);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let peak = self.cpu_history.iter().cloned().fold(0.0_f32, f32::max);
                        widgets::label(
                            ui,
                            format!("Peak {peak:.0}%"),
                            font_regular(11.5),
                            p.text_muted,
                        );
                    });
                });
            }
            None => {
                widgets::label(ui, "Measuring…", font_semibold(20.0), p.text);
                ui.add_space(4.0);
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
        let drives = disk_lookup::list_drives();
        card_header(
            ui,
            p,
            Icon::Drive,
            "Storage",
            &format!("{} drives detected", drives.len()),
            None,
        );
        ui.add_space(20.0);
        if drives.is_empty() {
            widgets::empty_state(ui, "No drives", "No storage devices were reported.", p);
            return;
        }
        let shown: Vec<&DriveInfo> = drives.iter().take(6).collect();
        let count = shown.len();
        for (idx, drive) in shown.into_iter().enumerate() {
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
                p.accent
            };
            ui.horizontal(|ui| {
                widgets::label(ui, drive_display_name(drive), font_semibold(15.0), p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::label(
                        ui,
                        format!(
                            "{} of {} used",
                            format::bytes(drive.used_bytes),
                            format::bytes(drive.total_bytes)
                        ),
                        font_regular(13.5),
                        p.text_muted,
                    );
                });
            });
            ui.add_space(8.0);
            widgets::progress_bar(ui, pct, color, p, 8.0, 0.0);
            if idx + 1 < count {
                ui.add_space(14.0);
                hairline(ui, p);
                ui.add_space(14.0);
            }
        }
    }

    fn block_battery(&mut self, ui: &mut Ui, p: &Palette) {
        let bat = self.battery.clone();
        if !bat.present {
            card_header(ui, p, Icon::Battery, "Battery", "", None);
            ui.add_space(12.0);
            widgets::label(ui, "No battery detected", font_semibold(17.0), p.text);
            widgets::label(
                ui,
                "Windows did not report a system battery.",
                font_regular(12.0),
                p.text_muted,
            );
            return;
        }
        let badge = if bat.charging {
            Some(("Charging", Tone::Success, Icon::Battery))
        } else if bat.full {
            Some(("Full", Tone::Success, Icon::Battery))
        } else if bat.power_source == PowerSource::Battery {
            Some(("On battery", Tone::Info, Icon::Battery))
        } else {
            None
        };
        card_header(ui, p, Icon::Battery, "Battery", "", badge);
        ui.add_space(12.0);
        let pct_text = match bat.percent {
            Some(v) => format!("{v}%"),
            None => "Unavailable".to_string(),
        };
        let eta = battery_eta_label(&bat);
        big_stat_row(ui, &pct_text, &eta, p);
        ui.add_space(10.0);
        if let Some(v) = bat.percent {
            let color = if bat.charging || bat.full {
                p.success
            } else if v <= 20 && bat.power_source == PowerSource::Battery {
                p.danger
            } else {
                p.info
            };
            widgets::progress_bar(ui, v as f32 / 100.0, color, p, 8.0, 0.0);
        }
        ui.add_space(14.0);
        hairline(ui, p);
        ui.add_space(12.0);
        let col_w = ((ui.available_width() - GRID_GAP) / 2.0).max(60.0);
        let health = match bat.health_percent {
            Some(h) => format!("{h:.0}% of design capacity"),
            None => "Unavailable".to_string(),
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GRID_GAP;
            power_source_stat(ui, p, bat.power_source.label(), col_w);
            mini_stat(ui, p, "Battery health", &health, col_w);
        });
    }

    fn block_quick_actions(&mut self, ui: &mut Ui, p: &Palette) {
        card_header(
            ui,
            p,
            Icon::Bolt,
            "Quick actions",
            "Frequently used tools",
            None,
        );
        ui.add_space(14.0);
        if widgets::quick_button(
            ui,
            "Optimize memory",
            Icon::Bolt,
            BtnKind::Primary,
            p,
            !self.cleaning,
        )
        .clicked()
        {
            self.request_clean("Overview");
        }
        ui.add_space(12.0);
        if widgets::quick_button(
            ui,
            "Memory Cleaner",
            Icon::Memory,
            BtnKind::Secondary,
            p,
            true,
        )
        .clicked()
        {
            self.screen = Screen::Memory;
        }
        ui.add_space(9.0);
        if widgets::quick_button(
            ui,
            "Drive Cleaner",
            Icon::Drive,
            BtnKind::Secondary,
            p,
            true,
        )
        .clicked()
        {
            self.screen = Screen::DriveCleaner;
        }
        ui.add_space(9.0);
        if widgets::quick_button(ui, "Settings", Icon::Settings, BtnKind::Secondary, p, true)
            .clicked()
        {
            self.screen = Screen::Settings;
        }
    }

    fn block_memory_cleaner(&mut self, ui: &mut Ui, p: &Palette) {
        let auto = self.settings.cleaner.auto_optimize;
        let detail = match self.last_clean_event.clone() {
            Some(event) => {
                let ago = (crate::app::now_ts() - event.timestamp).max(0);
                let mins = ago / 60;
                let when = if mins < 1 {
                    "just now".to_string()
                } else if mins < 60 {
                    format!("{mins} min ago")
                } else {
                    format!("{} h ago", mins / 60)
                };
                format!(
                    "Last run {when}, freed {}",
                    format::bytes(event.freed_bytes)
                )
            }
            None => "No runs yet".to_string(),
        };
        card_header(
            ui,
            p,
            Icon::Memory,
            "Memory Cleaner",
            "Shortcut and status",
            None,
        );
        ui.add_space(16.0);
        cleaner_inset(
            ui,
            p,
            "Auto optimize",
            &detail,
            Icon::Pulse,
            if auto { "On" } else { "Off" },
            if auto { Tone::Success } else { Tone::Neutral },
        );
        ui.add_space(16.0);
        if widgets::button_wide(
            ui,
            "Open Memory Cleaner",
            Some(Icon::Memory),
            BtnKind::Secondary,
            p,
            true,
        )
        .clicked()
        {
            self.screen = Screen::Memory;
        }
    }

    fn block_drive_cleaner(&mut self, ui: &mut Ui, p: &Palette) {
        let scan = self.drive_scan.clone();
        let scan_at = self.drive_scan_at;
        card_header(
            ui,
            p,
            Icon::Drive,
            "Drive Cleaner",
            "Temporary files and caches",
            None,
        );
        ui.add_space(16.0);
        let (title, sub) = if let Some(scan) = &scan {
            (
                format!("{} can be cleaned", format::bytes(scan.total_size)),
                drive_scan_time_label(scan_at),
            )
        } else {
            (
                "Not scanned yet".to_string(),
                "Run a scan to see cleanable files".to_string(),
            )
        };
        let (pill_text, pill_tone) = if scan.is_some() {
            ("Ready", Tone::Neutral)
        } else {
            ("Not scanned", Tone::Neutral)
        };
        cleaner_inset(ui, p, &title, &sub, Icon::Drive, pill_text, pill_tone);
        ui.add_space(16.0);
        if widgets::button_wide(
            ui,
            "Open Drive Cleaner",
            Some(Icon::Drive),
            BtnKind::Secondary,
            p,
            true,
        )
        .clicked()
        {
            self.screen = Screen::DriveCleaner;
        }
    }

    fn block_system_info(&mut self, ui: &mut Ui, p: &Palette) {
        card_header(
            ui,
            p,
            Icon::Shield,
            "System information",
            "Runtime and app details",
            None,
        );
        ui.add_space(30.0);
        let (elevation, elevation_color) = if self.elevated {
            ("Administrator", p.success)
        } else {
            ("Standard user", p.warning)
        };
        info_row(ui, "Elevation", elevation, elevation_color, p, false);
        info_row(
            ui,
            "Active processes",
            &self.processes.len().to_string(),
            p.text,
            p,
            true,
        );
        if self.memory.total_bytes > 0 {
            info_row(
                ui,
                "Process count",
                &self.memory.process_count.to_string(),
                p.text,
                p,
                true,
            );
        }
        info_row(ui, "App version", deryxen_core::VERSION, p.text, p, true);
    }
}

// ----------------------------------------------------------------------
// Layout helpers
// ----------------------------------------------------------------------

/// Overview card surface: flat fill, hairline border, 10 px corners, roomy padding.
fn dash_card(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(egui::Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin::same(CARD_PAD as i8))
}

/// Darker inset box used inside the Memory Cleaner and Drive Cleaner cards.
fn inset_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(if p.is_dark { p.bg } else { p.surface_alt })
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 12))
}

/// Status inset box shared by Memory Cleaner and Drive Cleaner. A fixed inner
/// height keeps both cards and their Open buttons aligned, like the reference.
#[allow(clippy::too_many_arguments)]
fn cleaner_inset(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    detail: &str,
    pill_icon: Icon,
    pill_text: &str,
    pill_tone: Tone,
) {
    inset_frame(p).show(ui, |ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 76.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let pill_w = pill_text.chars().count() as f32 * 7.2 + 44.0;
                let text_w = (ui.available_width() - pill_w - 12.0).max(90.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(text_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(text_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(title).font(font_semibold(15.0)).color(p.text),
                            )
                            .wrap(),
                        );
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(detail)
                                    .font(font_regular(12.5))
                                    .color(p.text_muted),
                            )
                            .wrap(),
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::icon_pill(ui, pill_icon, pill_text, pill_tone, p);
                });
            },
        );
    });
}

fn hairline(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.divider);
}

fn block_min_height(id: &str) -> f32 {
    match id {
        "system_overview" => 120.0,
        "memory" | "cpu" | "battery" => 240.0,
        "storage" | "quick_actions" => 287.0,
        "memory_cleaner" | "drive_cleaner" | "system_info" => 244.0,
        _ => 0.0,
    }
}

/// Card header: line icon, title, optional subtitle and optional right pill.
fn card_header(
    ui: &mut Ui,
    p: &Palette,
    icon: Icon,
    title: &str,
    subtitle: &str,
    badge: Option<(&str, Tone, Icon)>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
        widgets::paint_icon(ui, icon_rect, icon, p.text_muted);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            widgets::label(ui, title, font_semibold(15.5), p.text);
            if !subtitle.is_empty() {
                widgets::label(ui, subtitle, font_regular(12.5), p.text_muted);
            }
        });
        if let Some((text, tone, badge_icon)) = badge {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                widgets::icon_pill(ui, badge_icon, text, tone, p);
            });
        }
    });
}

/// Large headline value on the left and a muted detail line on the right.
fn big_stat_row(ui: &mut Ui, big: &str, right: &str, p: &Palette) {
    ui.horizontal(|ui| {
        widgets::label(ui, big, font_bold(44.0), p.text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !right.is_empty() {
                widgets::label(ui, right, font_regular(15.5), p.text_muted);
            }
        });
    });
}

fn mini_stat(ui: &mut Ui, p: &Palette, key: &str, value: &str, width: f32) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        widgets::label(ui, key, font_regular(12.0), p.text_muted);
        ui.add_space(3.0);
        ui.add(
            egui::Label::new(RichText::new(value).font(font_semibold(15.0)).color(p.text))
                .selectable(false)
                .wrap(),
        );
    });
}

fn power_source_stat(ui: &mut Ui, p: &Palette, value: &str, width: f32) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        widgets::label(ui, "Power source", font_regular(12.0), p.text_muted);
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            widgets::paint_icon(ui, icon_rect, Icon::Plug, p.text_muted);
            widgets::label(ui, value, font_semibold(15.0), p.text);
        });
    });
}

fn info_row(
    ui: &mut Ui,
    key: &str,
    value: &str,
    value_color: egui::Color32,
    p: &Palette,
    divider_above: bool,
) {
    if divider_above {
        ui.add_space(11.0);
        hairline(ui, p);
        ui.add_space(11.0);
    }
    ui.horizontal(|ui| {
        widgets::label(ui, key, font_regular(14.0), p.text_muted);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            widgets::label(ui, value, font_semibold(14.5), value_color);
        });
    });
}

fn battery_eta_label(bat: &deryxen_core::battery::BatterySnapshot) -> String {
    if bat.charging {
        return match bat.estimated_full_seconds {
            Some(secs) => format!("About {} to full", format::duration(secs as u64)),
            None => bat.status_label().to_string(),
        };
    }
    if bat.full {
        return "Fully charged".to_string();
    }
    if bat.power_source == PowerSource::Battery {
        return match bat.remaining_seconds {
            Some(secs) => format!("About {} left", format::duration(secs as u64)),
            None => bat.status_label().to_string(),
        };
    }
    bat.status_label().to_string()
}

/// Last Drive Cleaner scan time, for example `Last scan today at 09:14`.
fn drive_scan_time_label(at: Option<i64>) -> String {
    let Some(ts) = at else {
        return "No scan yet".to_string();
    };
    let Some(when) = Local.timestamp_opt(ts, 0).single() else {
        return "Last scan time unavailable".to_string();
    };
    let now = Local::now();
    let time = when.format("%H:%M");
    if when.date_naive() == now.date_naive() {
        format!("Last scan today at {time}")
    } else if when.date_naive() + chrono::Duration::days(1) == now.date_naive() {
        format!("Last scan yesterday at {time}")
    } else {
        format!("Last scan {} at {time}", when.format("%d %b"))
    }
}

fn drive_display_name(drive: &DriveInfo) -> String {
    let letter = drive
        .root
        .chars()
        .next()
        .filter(|c| c.is_ascii_alphabetic())
        .unwrap_or('?');
    let base = if drive.name.starts_with("Drive ") || drive.name == "Root" {
        format!("Local Disk ({letter}:)")
    } else {
        format!("{} ({letter}:)", drive.name)
    };
    if drive.kind == "Removable" {
        format!("{base} · USB")
    } else {
        base
    }
}

/// Bar sparkline of the last 60 CPU readings.
fn cpu_sparkline(ui: &mut Ui, samples: &[f32], p: &Palette, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if rect.width() <= 2.0 || rect.height() <= 2.0 {
        return;
    }
    const SLOTS: usize = 60;
    let slot = rect.width() / SLOTS as f32;
    let bar_w = (slot * 0.62).max(1.0);
    for i in 0..SLOTS {
        let value = samples
            .len()
            .checked_sub(SLOTS - i)
            .and_then(|idx| samples.get(idx).copied());
        let x = rect.left() + i as f32 * slot + (slot - bar_w) / 2.0;
        if let Some(v) = value {
            let h = (v / 100.0).clamp(0.0, 1.0) * rect.height();
            let h = h.max(2.0);
            let bar = Rect::from_min_max(
                Pos2::new(x, rect.bottom() - h),
                Pos2::new(x + bar_w, rect.bottom()),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(1), p.accent);
        } else {
            let base = Rect::from_min_max(
                Pos2::new(x, rect.bottom() - 1.5),
                Pos2::new(x + bar_w, rect.bottom()),
            );
            ui.painter()
                .rect_filled(base, CornerRadius::same(1), p.gauge_track);
        }
    }
}
