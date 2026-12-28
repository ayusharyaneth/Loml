//! Drive Cleaner screen.

use super::page_header;
use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use deryxen_core::drive_cleaner::{clean_items, scan_space, SpaceNode};
use deryxen_core::format;
use eframe::egui::{Align, Layout, Ui};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;

impl DeryxenApp {
    pub(crate) fn drive_cleaner_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();

        // Poll scan progress
        if self.drive_scanning {
            if let Some(rx) = &self.drive_scan_progress_rx {
                while let Ok(p) = rx.try_recv() {
                    if let Some(existing) =
                        self.drive_scan_progress.iter_mut().find(|x| x.id == p.id)
                    {
                        *existing = p;
                    } else {
                        self.drive_scan_progress.push(p);
                    }
                }
            }
        }
        // Poll scan result
        if self.drive_scanning {
            if let Some(rx) = &self.drive_scan_rx {
                match rx.try_recv() {
                    Ok(res) => {
                        self.drive_scan = Some(res);
                        self.drive_scan_at = Some(crate::app::now_ts());
                        self.drive_scanning = false;
                        self.drive_scan_rx = None;
                        self.drive_scan_progress_rx = None;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.drive_scanning = false;
                        self.drive_scan_rx = None;
                        self.drive_scan_progress_rx = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }
        // Poll clean result
        if self.drive_cleaning {
            if let Some(rx) = &self.drive_clean_rx {
                match rx.try_recv() {
                    Ok(res) => {
                        self.drive_clean_result = Some(res);
                        self.drive_cleaning = false;
                        self.drive_clean_rx = None;
                        if let Some(r) = &self.drive_clean_result {
                            if self.settings.drive_cleaner.notifications {
                                let msg = format!(
                                    "{} of storage space freed",
                                    format::bytes(r.freed_bytes)
                                );
                                self.toast(
                                    format!("Drive Cleanup Completed\n{}", msg),
                                    Tone::Success,
                                );
                            }
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.drive_cleaning = false;
                        self.drive_clean_rx = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }
        // Poll space scan
        if self.drive_space_scanning {
            if let Some(rx) = &self.drive_space_rx {
                match rx.try_recv() {
                    Ok(node) => {
                        self.drive_space_node = Some(node);
                        self.drive_space_scanning = false;
                        self.drive_space_rx = None;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.drive_space_scanning = false;
                        self.drive_space_rx = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }

        page_header(
            ui,
            "Drive Cleaner",
            Screen::DriveCleaner.subtitle(),
            &p,
            |ui| {
                if self.drive_scanning {
                    if widgets::button(ui, "Cancel", BtnKind::Secondary, &p, true).clicked() {
                        if let Some(c) = &self.drive_scan_cancel {
                            c.store(true, Ordering::Relaxed);
                        }
                    }
                } else if widgets::button_ex(
                    ui,
                    "Scan now",
                    Some(Icon::Folder),
                    BtnKind::Primary,
                    &p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    let cancel = Arc::new(AtomicBool::new(false));
                    self.drive_scan_cancel = Some(cancel.clone());
                    let (tx, rx) = mpsc::channel();
                    self.drive_scan_rx = Some(rx);
                    let (ptx, prx) = mpsc::channel();
                    self.drive_scan_progress_rx = Some(prx);
                    self.drive_scan_progress.clear();
                    self.drive_scanning = true;
                    self.drive_scan = None;
                    self.drive_scan_at = None;
                    std::thread::spawn(move || {
                        let res = deryxen_core::drive_cleaner::scan_categories_with_progress(
                            Some(cancel),
                            Some(ptx),
                        );
                        let _ = tx.send(res);
                    });
                }
            },
        );
        ui.add_space(16.0);

        if self.drive_scanning {
            widgets::card_frame(&p).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.spinner();
                    ui.add_space(8.0);
                    widgets::label(ui, "Looking around your PC...", font_bold(18.0), p.text);
                    ui.add_space(4.0);
                    let found: u64 = self
                        .drive_scan_progress
                        .iter()
                        .filter(|x| x.status == deryxen_core::drive_cleaner::ScanStatus::Completed)
                        .map(|x| x.size)
                        .sum();
                    widgets::label(
                        ui,
                        format!("Found {} you can safely clean so far", format::bytes(found)),
                        font_regular(12.5),
                        p.text_muted,
                    );
                    ui.add_space(12.0);
                });
                let progress = self.drive_scan_progress.clone();
                ui.columns(2, |cols| {
                    for (idx, item) in progress.iter().enumerate() {
                        let col = &mut cols[idx % 2];
                        col.horizontal(|ui| {
                            let (indicator, color) = match item.status {
                                deryxen_core::drive_cleaner::ScanStatus::Completed => {
                                    ("✓", p.success)
                                }
                                deryxen_core::drive_cleaner::ScanStatus::Scanning => {
                                    ("●", p.accent)
                                }
                                deryxen_core::drive_cleaner::ScanStatus::NeedsAdmin => {
                                    ("!", p.danger)
                                }
                                deryxen_core::drive_cleaner::ScanStatus::NothingFound => {
                                    ("–", p.text_faint)
                                }
                                _ => ("○", p.text_faint),
                            };
                            widgets::label(ui, indicator, font_regular(12.0), color);
                            ui.add_space(4.0);
                            widgets::label(ui, item.name.clone(), font_regular(12.0), p.text);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let txt = match item.status {
                                    deryxen_core::drive_cleaner::ScanStatus::NeedsAdmin => {
                                        "Needs Admin".to_string()
                                    }
                                    deryxen_core::drive_cleaner::ScanStatus::NothingFound => {
                                        "Nothing".to_string()
                                    }
                                    _ => format::bytes(item.size),
                                };
                                widgets::label(ui, txt, font_mono(11.0), p.text_muted);
                            });
                        });
                        col.add_space(4.0);
                    }
                });
                ui.add_space(12.0);
            });
            ui.add_space(12.0);
        }

        let has_blocked = self
            .drive_scan
            .as_ref()
            .map(|s| s.categories.iter().any(|c| c.blocked))
            .unwrap_or(false);
        if has_blocked && !self.elevated {
            widgets::card_frame(&p).show(ui, |ui| {
                widgets::label(
                    ui,
                    "Windows keeps some of the biggest leftovers locked.",
                    font_medium(13.0),
                    p.warning,
                );
                ui.add_space(4.0);
                widgets::label(
                    ui,
                    "Restart Deryxen as administrator to check Windows Update files too.",
                    font_regular(12.0),
                    p.text_muted,
                );
                ui.add_space(8.0);
                if widgets::button(ui, "Restart as Admin", BtnKind::Secondary, &p, true).clicked() {
                    self.elevate_and_restart(ui.ctx());
                }
            });
            ui.add_space(12.0);
        }

        // Results
        if let Some(scan) = &self.drive_scan {
            let safe_total: u64 = scan
                .categories
                .iter()
                .filter(|c| {
                    c.safety == deryxen_core::drive_cleaner::SafetyClass::Safe && !c.blocked
                })
                .map(|c| c.total_size)
                .sum();
            widgets::card_frame(&p).show(ui, |ui| {
                widgets::label(ui, "We found", font_regular(12.5), p.text_muted);
                ui.add_space(4.0);
                widgets::label(
                    ui,
                    format!("{} safe to clean", format::bytes(safe_total)),
                    font_bold(20.0),
                    p.text,
                );
                ui.add_space(4.0);
                widgets::label(
                    ui,
                    "That's everything we found.",
                    font_regular(12.0),
                    p.text_muted,
                );
            });
            ui.add_space(12.0);
        }

        if let Some(scan) = &mut self.drive_scan {
            let total = scan.total_size;
            widgets::card_frame(&p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::card_title(
                        ui,
                        "Scan results",
                        Some(&format!(
                            "{} items, {}",
                            scan.total_count,
                            format::bytes(total)
                        )),
                        &p,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.drive_cleaning {
                            ui.spinner();
                        } else {
                            let selected_count: usize = scan
                                .categories
                                .iter()
                                .flat_map(|c| &c.items)
                                .filter(|i| i.selected)
                                .count();
                            let selected_size: u64 = scan
                                .categories
                                .iter()
                                .flat_map(|c| &c.items)
                                .filter(|i| i.selected)
                                .map(|i| i.size)
                                .sum();
                            if widgets::button_ex(
                                ui,
                                &format!("Clean selected ({})", format::bytes(selected_size)),
                                Some(Icon::Trash),
                                BtnKind::Danger,
                                &p,
                                selected_count > 0,
                                0.0,
                            )
                            .clicked()
                            {
                                // collect
                                let mut items = Vec::new();
                                for cat in &mut scan.categories {
                                    for item in &mut cat.items {
                                        if item.selected {
                                            items.push(item.clone());
                                        }
                                    }
                                }
                                self.drive_cleaning = true;
                                self.drive_clean_result = None;
                                let recycle = self.drive_to_recycle;
                                let (tx, rx) = mpsc::channel();
                                self.drive_clean_rx = Some(rx);
                                std::thread::spawn(move || {
                                    let res = clean_items(&items, recycle, None);
                                    let _ = tx.send(res);
                                });
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                widgets::toggle_row(
                    ui,
                    "Move to Recycle Bin",
                    "Keep deleted files recoverable.",
                    &mut self.drive_to_recycle,
                    &p,
                );
                ui.add_space(8.0);

                for cat in scan.categories.iter_mut() {
                    widgets::group_frame(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let all_sel =
                                !cat.items.is_empty() && cat.items.iter().all(|i| i.selected);
                            let mut toggle = all_sel;
                            if widgets::check_box(ui, &mut toggle, &p).changed() {
                                for item in &mut cat.items {
                                    item.selected = toggle;
                                }
                            }
                            widgets::label(ui, cat.name.clone(), font_medium(13.5), p.text);
                            widgets::label(
                                ui,
                                cat.description.clone(),
                                font_regular(12.0),
                                p.text_muted,
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let safety_text = match cat.safety {
                                    deryxen_core::drive_cleaner::SafetyClass::Safe => "SAFE",
                                    deryxen_core::drive_cleaner::SafetyClass::Review => "REVIEW",
                                    deryxen_core::drive_cleaner::SafetyClass::NeedsAdmin => {
                                        "NEEDS ADMIN"
                                    }
                                };
                                let safety_color = match cat.safety {
                                    deryxen_core::drive_cleaner::SafetyClass::Safe => p.success,
                                    deryxen_core::drive_cleaner::SafetyClass::Review => p.warning,
                                    deryxen_core::drive_cleaner::SafetyClass::NeedsAdmin => {
                                        p.danger
                                    }
                                };
                                widgets::label(ui, safety_text, font_mono(11.0), safety_color);
                                ui.add_space(8.0);
                                widgets::label(
                                    ui,
                                    format::bytes(cat.total_size),
                                    font_mono_medium(12.0),
                                    p.text,
                                );
                            });
                        });
                        if !cat.items.is_empty() {
                            widgets::row_divider(ui, &p);
                        }
                        for item in &mut cat.items {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                widgets::check_box(ui, &mut item.selected, &p);
                                widgets::label(ui, item.name.clone(), font_regular(12.5), p.text);
                                if let Some(w) = &item.warning {
                                    widgets::label(ui, w.clone(), font_regular(11.5), p.warning);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    widgets::label(
                                        ui,
                                        format::bytes(item.size),
                                        font_mono(11.5),
                                        p.text_muted,
                                    );
                                });
                            });
                            ui.add_space(2.0);
                        }
                    });
                    ui.add_space(8.0);
                }
            });
            ui.add_space(12.0);
        }

        if let Some(res) = &self.drive_clean_result {
            widgets::card_frame(&p).show(ui, |ui| {
                widgets::card_title(ui, "Cleanup result", None, &p);
                ui.add_space(6.0);
                widgets::kv_row(ui, "Freed", &format::bytes(res.freed_bytes), &p);
                widgets::kv_row(ui, "Skipped", &format::bytes(res.skipped_bytes), &p);
                widgets::kv_row(ui, "Removed", &res.removed.to_string(), &p);
                widgets::kv_row(ui, "Skipped files", &res.skipped.to_string(), &p);
                if !res.errors.is_empty() {
                    for e in &res.errors {
                        widgets::label(ui, e.clone(), font_regular(11.5), p.warning);
                    }
                }
            });
            ui.add_space(12.0);
        }

        // Space Map
        widgets::card_frame(&p).show(ui, |ui| {
            widgets::card_title(ui, "Space map", Some("Read-only storage analysis."), &p);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if self.drive_space_scanning {
                    ui.spinner();
                    widgets::label(ui, "Scanning…", font_regular(12.5), p.text_muted);
                } else {
                    if widgets::button(ui, "Scan C:\\", BtnKind::Secondary, &p, true).clicked() {
                        self.drive_space_scanning = true;
                        self.drive_space_node = None;
                        let (tx, rx) = mpsc::channel();
                        self.drive_space_rx = Some(rx);
                        std::thread::spawn(move || {
                            let node = scan_space(std::path::Path::new("C:\\"), None);
                            let _ = tx.send(node);
                        });
                    }
                }
            });
            if let Some(node) = &self.drive_space_node {
                ui.add_space(8.0);
                space_node_ui(ui, node, &p, 0);
            }
        });
    }
}

fn space_node_ui(ui: &mut Ui, node: &SpaceNode, p: &Palette, depth: usize) {
    if depth > 4 {
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space((depth as f32) * 14.0);
        widgets::label(ui, node.name.clone(), font_regular(12.5), p.text);
        widgets::label(ui, format::bytes(node.size), font_mono(11.5), p.text_muted);
    });
    for child in node.children.iter().take(12) {
        space_node_ui(ui, child, p, depth + 1);
    }
}
