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
use eframe::egui::{self, Align, CornerRadius, Layout, Pos2, Rect, Sense, Ui, Vec2};
use std::time::{Duration, Instant};

/// Horizontal space between cards in the Overview grid.
const GRID_GAP: f32 = 16.0;
/// Vertical space between card rows in the Overview grid.
const GRID_GAP_Y: f32 = 16.0;
/// Inner padding of every Overview card (20 px sides, 16 px top and bottom).
const CARD_PAD_X: f32 = 20.0;
const CARD_PAD_Y: f32 = 16.0;
/// Corner radius of every Overview card.
const CARD_RADIUS: u8 = 8;
/// Border width of every Overview card.
const CARD_BORDER: f32 = 1.0;

impl DeryxenApp {
    pub(crate) fn dashboard_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        // The Overview uses explicit design gaps everywhere; never let egui's
        // global item spacing inflate the page or the cards.
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        self.sample_cpu_history();

        // Page header (design: 56 px tall): 24/32 semibold title, 14/20 muted
        // subtitle 4 px below, and 32 px action buttons aligned to the bottom edge.
        let (head_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
        {
            let painter = ui.painter().with_clip_rect(head_rect);
            let title =
                widgets::layout_tracked(&painter, "Overview", font_semibold(24.0), p.text, -0.48);
            painter.galley(
                Pos2::new(
                    head_rect.left(),
                    head_rect.top() + 16.0 - title.size().y / 2.0,
                ),
                title,
                p.text,
            );
            let sub = widgets::layout_tracked(
                &painter,
                Screen::Dashboard.subtitle(),
                font_regular(14.0),
                p.text_muted,
                0.0,
            );
            painter.galley(
                Pos2::new(
                    head_rect.left(),
                    head_rect.top() + 46.0 - sub.size().y / 2.0,
                ),
                sub,
                p.text_muted,
            );
        }
        let mut actions = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("dashboard_actions")
                .max_rect(Rect::from_min_max(
                    Pos2::new(
                        head_rect.left() + head_rect.width() * 0.5,
                        head_rect.top() + 24.0,
                    ),
                    head_rect.right_bottom(),
                ))
                .layout(Layout::right_to_left(Align::Center)),
        );
        actions.spacing_mut().item_spacing.x = 8.0;
        {
            let ui = &mut actions;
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
        }

        // 8 px header bottom padding + 16 px gap to the grid.
        ui.add_space(24.0);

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

        // Three equal design columns: a block spanning s columns takes
        // s * col + (s - 1) * gap, so 3 columns + 2 gaps fill the page width.
        let col_w = ((avail - GRID_GAP * 2.0) / 3.0).max(0.0);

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

            // Every card in a row gets the same fixed outer height. The row
            // takes the tallest design height of its members.
            let row_h = row
                .iter()
                .map(|(id, _)| overview_block_height(id))
                .fold(0.0_f32, f32::max);
            let (_, row_rect) = ui.allocate_space(Vec2::new(avail, row_h));
            let mut x = row_rect.left();
            for (id, s) in &row {
                let w = if stacked {
                    avail
                } else {
                    col_w * *s as f32 + GRID_GAP * (*s as f32 - 1.0)
                };
                let rect = Rect::from_min_size(Pos2::new(x, row_rect.top()), Vec2::new(w, row_h));
                self.render_grid_card(ui, p, id, rect);
                x += w + GRID_GAP;
            }
            if next < blocks.len() {
                ui.add_space(GRID_GAP_Y);
            }
            i = next;
        }
    }

    /// Draw one fixed-size Overview card and run its block inside the exact
    /// content box (1 px border + 20/16 padding). The card rect decides the
    /// outer size; content flows top-down and never changes it.
    fn render_grid_card(&mut self, ui: &mut Ui, p: &Palette, id: &str, rect: Rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(CARD_RADIUS), p.surface);
        painter.rect_stroke(
            rect,
            CornerRadius::same(CARD_RADIUS),
            egui::Stroke::new(CARD_BORDER, p.border),
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(CARD_BORDER);
        let content_rect = Rect::from_min_max(
            Pos2::new(inner.left() + CARD_PAD_X, inner.top() + CARD_PAD_Y),
            Pos2::new(inner.right() - CARD_PAD_X, inner.bottom()),
        );
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("dash_card", id))
                .max_rect(content_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        content.set_clip_rect(inner.intersect(ui.clip_rect()));
        content.set_width(content_rect.width());
        content.spacing_mut().item_spacing = Vec2::ZERO;
        self.render_dashboard_block(&mut content, p, id);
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
        ui.add_space(16.0);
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
        // Five equal columns, 24 px apart, a 1 px rule on the right of columns
        // 1-4, 12/16 labels 4 px above 14/20 medium values (design row: 40 px).
        let inner = ui.available_width();
        let gap = 24.0_f32;
        let col_w = ((inner - gap * 4.0) / 5.0).max(40.0);
        let (row_rect, _) = ui.allocate_exact_size(Vec2::new(inner, 40.0), Sense::hover());
        let painter = ui.painter();
        for (i, (key, value)) in items.into_iter().enumerate() {
            let col = Rect::from_min_size(
                Pos2::new(row_rect.left() + i as f32 * (col_w + gap), row_rect.top()),
                Vec2::new(col_w, 40.0),
            );
            let cp = painter.with_clip_rect(col);
            let k = layout_text_line(&cp, key, font_regular(12.0), p.text_faint, 0.0, 16.0);
            cp.galley(
                Pos2::new(col.left(), col.top() + 8.0 - k.size().y / 2.0),
                k,
                p.text_faint,
            );
            let v = layout_text_line(&cp, &value, font_medium(14.0), p.text, 0.0, 20.0);
            cp.galley(
                Pos2::new(col.left(), col.top() + 30.0 - v.size().y / 2.0),
                v,
                p.text,
            );
            if i < 4 {
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(col.right(), col.top()),
                        Vec2::new(1.0, col.height()),
                    ),
                    0.0,
                    p.border,
                );
            }
        }
    }

    fn block_memory(&mut self, ui: &mut Ui, p: &Palette) {
        let mem = self.memory;
        let badge = if self.elevated {
            Some(("Elevated", Tone::Warning, Icon::Pulse))
        } else {
            None
        };
        card_header(ui, p, Icon::Memory, "Memory usage", "", badge);
        ui.add_space(16.0);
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
        ui.add_space(12.0);
        let color = if pct >= 90.0 { p.danger } else { p.warning };
        widgets::progress_bar(ui, pct / 100.0, color, p, 6.0, 0.0);
        ui.add_space(12.0);
        hairline(ui, p);
        ui.add_space(12.0);
        let col_w = ((ui.available_width() - 24.0) / 2.0).max(60.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(24.0, 0.0);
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
        ui.add_space(16.0);
        let cpu = crate::watcher::latest_cpu().unwrap_or_default();
        match cpu.cpu_rounded() {
            Some(pct) => {
                big_stat_row(ui, &format!("{pct}%"), &detail, p);
                ui.add_space(12.0);
                let color = if pct >= 90 { p.danger } else { p.accent };
                widgets::progress_bar(ui, pct as f32 / 100.0, color, p, 6.0, 0.0);
                ui.add_space(12.0);
                hairline(ui, p);
                ui.add_space(12.0);
                cpu_sparkline(ui, &self.cpu_history, p, 32.0);
                ui.add_space(6.0);
                let peak = self.cpu_history.iter().cloned().fold(0.0_f32, f32::max);
                cpu_caption_row(ui, p, peak);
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
        ui.add_space(16.0);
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
                p.accent_dim
            };
            drive_row(
                ui,
                p,
                &drive_display_name(drive),
                &format!(
                    "{} of {} used",
                    format::bytes(drive.used_bytes),
                    format::bytes(drive.total_bytes)
                ),
            );
            ui.add_space(6.0);
            widgets::progress_bar(ui, pct, color, p, 6.0, 0.0);
            if idx + 1 < count {
                ui.add_space(12.0);
                hairline(ui, p);
                ui.add_space(12.0);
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
        ui.add_space(16.0);
        let pct_text = match bat.percent {
            Some(v) => format!("{v}%"),
            None => "Unavailable".to_string(),
        };
        let eta = battery_eta_label(&bat);
        big_stat_row(ui, &pct_text, &eta, p);
        ui.add_space(12.0);
        if let Some(v) = bat.percent {
            let color = if bat.charging || bat.full {
                p.success
            } else if v <= 20 && bat.power_source == PowerSource::Battery {
                p.danger
            } else {
                p.info
            };
            widgets::progress_bar(ui, v as f32 / 100.0, color, p, 6.0, 0.0);
        }
        ui.add_space(12.0);
        hairline(ui, p);
        ui.add_space(12.0);
        let col_w = ((ui.available_width() - 24.0) / 2.0).max(60.0);
        let health = match bat.health_percent {
            Some(h) => format!("{h:.0}% of design capacity"),
            None => "Unavailable".to_string(),
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(24.0, 0.0);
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
        ui.add_space(16.0);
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
        ui.add_space(8.0);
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
        ui.add_space(8.0);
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
        ui.add_space(12.0);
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
        ui.add_space(12.0);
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
        ui.add_space(16.0);
        let (elevation, elevation_color) = if self.elevated {
            ("Administrator", widgets::tone_colors(Tone::Success, p).1)
        } else {
            ("Standard user", widgets::tone_colors(Tone::Warning, p).1)
        };
        info_row(ui, "Elevation", elevation, elevation_color, p, true);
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
        info_row(ui, "App version", deryxen_core::VERSION, p.text, p, false);
    }
}

// ----------------------------------------------------------------------
// Layout helpers
// ----------------------------------------------------------------------

/// Overview card surface: flat fill, hairline border, 8 px corners, 20/16 padding.
fn dash_card(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(egui::Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin {
            left: CARD_PAD_X as i8,
            right: CARD_PAD_X as i8,
            top: CARD_PAD_Y as i8,
            bottom: CARD_PAD_Y as i8,
        })
}

/// One line of text with explicit design tracking and line height so the
/// vertical rhythm matches the CSS line boxes exactly.
fn layout_text_line(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    tracking: f32,
    line_height: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = tracking;
        section.format.line_height = Some(line_height);
    }
    painter.layout_job(job)
}

/// Wrapping text with an explicit design line height.
fn layout_block_text(
    painter: &egui::Painter,
    text: String,
    font: egui::FontId,
    color: egui::Color32,
    wrap_width: f32,
    line_height: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text, font, color, wrap_width);
    for section in &mut job.sections {
        section.format.line_height = Some(line_height);
    }
    painter.layout_job(job)
}

/// Status inset box shared by Memory Cleaner and Drive Cleaner: 94 px outer
/// height, 6 px corners, 12/10 padding, 14/20 title + 2 gap + 12/16 detail,
/// and a 28 px pill right-aligned and vertically centred.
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
    let outer_w = ui.available_width();
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(outer_w, 94.0), Sense::hover());
    ui.painter().rect_filled(
        outer_rect,
        CornerRadius::same(6),
        if p.is_dark { p.bg } else { p.surface_alt },
    );
    let inner = outer_rect.shrink2(Vec2::new(12.0, 10.0));
    let mut pill_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::right_to_left(Align::Center)),
    );
    pill_ui.spacing_mut().item_spacing = Vec2::ZERO;
    let pill_resp = widgets::icon_pill(&mut pill_ui, pill_icon, pill_text, pill_tone, p);
    let pill_w = pill_resp.rect.width();
    let text_w = (inner.width() - pill_w - 16.0).max(40.0);
    let painter = ui.painter().with_clip_rect(inner);
    let title_g = layout_block_text(
        &painter,
        title.to_owned(),
        font_medium(14.0),
        p.text,
        text_w,
        20.0,
    );
    let detail_g = layout_block_text(
        &painter,
        detail.to_owned(),
        font_regular(12.0),
        p.text_faint,
        text_w,
        16.0,
    );
    let title_h = title_g.size().y;
    let block_h = title_h + 2.0 + detail_g.size().y;
    let top = inner.center().y - block_h / 2.0;
    painter.galley(Pos2::new(inner.left(), top), title_g, p.text);
    painter.galley(
        Pos2::new(inner.left(), top + title_h + 2.0),
        detail_g,
        p.text_faint,
    );
}

/// Drive block row: 20 px tall, 14/20 medium name on the left and 14/20 muted
/// "used of total" right-aligned.
fn drive_row(ui: &mut Ui, p: &Palette, name: &str, detail: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    let name_g = layout_text_line(&painter, name, font_medium(14.0), p.text, 0.0, 20.0);
    painter.galley(
        Pos2::new(rect.left(), rect.center().y - name_g.size().y / 2.0),
        name_g,
        p.text,
    );
    let detail_g = layout_text_line(
        &painter,
        detail,
        font_regular(14.0),
        p.text_muted,
        0.0,
        20.0,
    );
    painter.galley(
        Pos2::new(
            rect.right() - detail_g.size().x,
            rect.center().y - detail_g.size().y / 2.0,
        ),
        detail_g,
        p.text_muted,
    );
}

/// CPU sparkline caption: 16 px tall, 12/16 faint labels on both edges.
fn cpu_caption_row(ui: &mut Ui, p: &Palette, peak: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    let left = layout_text_line(
        &painter,
        "Last 60 seconds",
        font_regular(12.0),
        p.text_faint,
        0.0,
        16.0,
    );
    let right = layout_text_line(
        &painter,
        &format!("Peak {peak:.0}%"),
        font_regular(12.0),
        p.text_faint,
        0.0,
        16.0,
    );
    painter.galley(
        Pos2::new(rect.left(), rect.center().y - left.size().y / 2.0),
        left,
        p.text_faint,
    );
    painter.galley(
        Pos2::new(
            rect.right() - right.size().x,
            rect.center().y - right.size().y / 2.0,
        ),
        right,
        p.text_faint,
    );
}

fn hairline(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.divider);
}

/// Outer card heights from the design grid (border box, 1 px border included).
fn block_min_height(id: &str) -> f32 {
    match id {
        "system_overview" => 109.0,
        "memory" | "cpu" | "battery" => 218.0,
        "storage" | "quick_actions" => 261.0,
        "memory_cleaner" | "drive_cleaner" | "system_info" => 223.0,
        _ => 0.0,
    }
}

/// Row height needed by a block. Storage shows up to six drives; the design
/// height (261 px) fits three, and each extra drive block adds 57 px.
fn overview_block_height(id: &str) -> f32 {
    match id {
        "storage" => {
            let drives = disk_lookup::list_drives().len().min(6) as f32;
            block_min_height(id) + (drives - 3.0).max(0.0) * 57.0
        }
        _ => block_min_height(id),
    }
}

/// Card header: 16 px icon 12 px before a 15/20 semibold title (tracking -0.075)
/// and an optional 12/16 muted caption directly below. Height is 36 px with a
/// caption, 28 px when a 28 px pill is present, otherwise 20 px.
fn card_header(
    ui: &mut Ui,
    p: &Palette,
    icon: Icon,
    title: &str,
    subtitle: &str,
    badge: Option<(&str, Tone, Icon)>,
) {
    let has_sub = !subtitle.is_empty();
    let h = if has_sub {
        36.0
    } else if badge.is_some() {
        28.0
    } else {
        20.0
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    {
        let painter = ui.painter().with_clip_rect(rect);
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 8.0, rect.center().y),
            Vec2::splat(16.0),
        );
        widgets::paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, p.text_faint);
        let tx = rect.left() + 28.0;
        let title_cy = if has_sub { 10.0 } else { h / 2.0 };
        let tg = layout_text_line(&painter, title, font_semibold(15.0), p.text, -0.075, 20.0);
        painter.galley(
            Pos2::new(tx, rect.top() + title_cy - tg.size().y / 2.0),
            tg,
            p.text,
        );
        if has_sub {
            let sg = layout_text_line(
                &painter,
                subtitle,
                font_regular(12.0),
                p.text_muted,
                0.0,
                16.0,
            );
            painter.galley(
                Pos2::new(tx, rect.top() + 28.0 - sg.size().y / 2.0),
                sg,
                p.text_muted,
            );
        }
    }
    if let Some((text, tone, badge_icon)) = badge {
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("card_header_pill")
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        widgets::icon_pill(&mut right, badge_icon, text, tone, p);
    }
}

/// Large 34/40 semibold metric (tracking -1.02) on the left and a 14/20 muted
/// detail line on the right, sitting 4 px above the row's bottom edge.
fn big_stat_row(ui: &mut Ui, big: &str, right: &str, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
    let painter = ui.painter();
    let g = layout_text_line(painter, big, font_semibold(34.0), p.text, -1.02, 40.0);
    painter.galley(
        Pos2::new(rect.left(), rect.center().y - g.size().y / 2.0),
        g,
        p.text,
    );
    if !right.is_empty() {
        let r = layout_text_line(painter, right, font_regular(14.0), p.text_muted, 0.0, 20.0);
        painter.galley(
            Pos2::new(rect.right() - r.size().x, rect.bottom() - 4.0 - r.size().y),
            r,
            p.text_muted,
        );
    }
}

/// Stat column: 12/16 faint label, 2 px gap, 14/20 medium value (wraps).
fn mini_stat(ui: &mut Ui, p: &Palette, key: &str, value: &str, width: f32) {
    let key_g = layout_text_line(
        ui.painter(),
        key,
        font_regular(12.0),
        p.text_faint,
        0.0,
        16.0,
    );
    let val_g = layout_block_text(
        ui.painter(),
        value.to_owned(),
        font_medium(14.0),
        p.text,
        width,
        20.0,
    );
    let key_h = key_g.size().y;
    let h = key_h + 2.0 + val_g.size().y;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let painter = ui.painter();
    painter.galley(rect.left_top(), key_g, p.text_faint);
    painter.galley(
        Pos2::new(rect.left(), rect.top() + key_h + 2.0),
        val_g,
        p.text,
    );
}

/// Power source column: 12/16 faint label, 2 px gap, then a 14 px plug icon
/// 6 px before a 14/20 medium value on a 20 px line.
fn power_source_stat(ui: &mut Ui, p: &Palette, value: &str, width: f32) {
    let key_g = layout_text_line(
        ui.painter(),
        "Power source",
        font_regular(12.0),
        p.text_faint,
        0.0,
        16.0,
    );
    let val_g = layout_text_line(ui.painter(), value, font_medium(14.0), p.text, 0.0, 20.0);
    let key_h = key_g.size().y;
    let line_h = 20.0_f32;
    let h = key_h + 2.0 + line_h;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let painter = ui.painter();
    painter.galley(rect.left_top(), key_g, p.text_faint);
    let line_top = rect.top() + key_h + 2.0;
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 7.0, line_top + line_h / 2.0),
        Vec2::splat(14.0),
    );
    widgets::paint_icon_painter(
        painter.with_clip_rect(rect),
        icon_rect,
        Icon::Plug,
        p.text_muted,
    );
    painter.galley(
        Pos2::new(
            rect.left() + 20.0,
            line_top + (line_h - val_g.size().y) / 2.0,
        ),
        val_g,
        p.text,
    );
}

/// System information row: 14/20 muted key on the left, 14/20 medium value on
/// the right, 8 px vertical padding and a 1 px bottom rule (37 px row) unless
/// this is the last row (28 px).
fn info_row(
    ui: &mut Ui,
    key: &str,
    value: &str,
    value_color: egui::Color32,
    p: &Palette,
    divider_below: bool,
) {
    let h = if divider_below { 37.0 } else { 28.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let painter = ui.painter();
    let kg = layout_text_line(painter, key, font_regular(14.0), p.text_muted, 0.0, 20.0);
    let vg = layout_text_line(painter, value, font_medium(14.0), value_color, 0.0, 20.0);
    let cy = rect.top() + 18.0;
    painter.galley(
        Pos2::new(rect.left(), cy - kg.size().y / 2.0),
        kg,
        p.text_muted,
    );
    painter.galley(
        Pos2::new(rect.right() - vg.size().x, cy - vg.size().y / 2.0),
        vg,
        value_color,
    );
    if divider_below {
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left(), rect.bottom() - 1.0),
                Vec2::new(rect.width(), 1.0),
            ),
            0.0,
            p.border,
        );
    }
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

/// Bar sparkline of the last 60 CPU readings, drawn like the design: 30 bars
/// (every second sample) 6 px wide, spread across the full width with their
/// starts at i * (w - 6) / 29 and bottom-aligned inside the given height.
fn cpu_sparkline(ui: &mut Ui, samples: &[f32], p: &Palette, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if rect.width() <= 6.0 || rect.height() <= 2.0 {
        return;
    }
    const BARS: usize = 30;
    const BAR_W: f32 = 6.0;
    let step = (rect.width() - BAR_W) / (BARS - 1) as f32;
    let painter = ui.painter();
    for i in 0..BARS {
        let value = samples
            .len()
            .checked_sub((BARS - i) * 2)
            .and_then(|idx| samples.get(idx).copied());
        let x = rect.left() + i as f32 * step;
        let (h, color) = match value {
            Some(v) => (
                ((v / 100.0).clamp(0.0, 1.0) * rect.height()).max(2.0),
                p.accent_dim,
            ),
            None => (2.0, p.gauge_track),
        };
        let bar = Rect::from_min_max(
            Pos2::new(x, rect.bottom() - h),
            Pos2::new(x + BAR_W, rect.bottom()),
        );
        painter.rect_filled(bar, CornerRadius::same(1), color);
    }
}
