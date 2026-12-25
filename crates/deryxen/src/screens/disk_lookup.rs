//! Disk Lookup and Cleanup screen.

use super::page_header;
use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon};
use deryxen_core::disk_lookup::*;
use deryxen_core::format;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Overview,
    Treemap,
    Files,
    Cleanup,
    Duplicates,
    History,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchSort {
    Name,
    #[default]
    Modified,
    Size,
}

impl SearchSort {
    pub fn label(&self) -> &'static str {
        match self {
            SearchSort::Name => "Name",
            SearchSort::Modified => "Modified",
            SearchSort::Size => "Size",
        }
    }
}

#[derive(Default)]
pub struct DiskLookupState {
    pub drives: Vec<DriveInfo>,
    pub selected_root: String,
    pub scanning: bool,
    pub scan_rx: Option<mpsc::Receiver<ScanResult>>,
    pub progress: Arc<Mutex<ScanProgress>>,
    pub cancel: Option<Arc<AtomicBool>>,
    pub scan: Option<ScanResult>,
    pub current_path: String,
    pub hidden: bool,
    pub max_depth: String,
    pub tab: Tab,
    pub sort_desc: bool,
    pub filter_category: Option<FileCategory>,
    pub min_size_mb: String,
    pub cleanup: Vec<CleanupCandidate>,
    pub cleanup_selected: Vec<bool>,
    pub cleaning: bool,
    pub clean_rx: Option<mpsc::Receiver<CleanResult>>,
    pub clean_result: Option<CleanResult>,
    pub duplicates: Vec<DuplicateGroup>,
    pub dup_selected: Vec<Vec<bool>>,
    pub dup_scanning: bool,
    pub dup_rx: Option<mpsc::Receiver<Vec<DuplicateGroup>>>,
    pub dup_cancel: Option<Arc<AtomicBool>>,
    pub dup_progress: Arc<Mutex<String>>,
    pub search_query: String,
    pub searching: bool,
    pub search_rx: Option<mpsc::Receiver<Vec<FileEntry>>>,
    pub search_results: Vec<FileEntry>,
    pub search_cancel: Option<Arc<AtomicBool>>,
    pub search_done: bool,
    pub search_cancelled: bool,
    pub search_sort: SearchSort,
    pub search_sort_desc: bool,
    pub search_filter_category: Option<FileCategory>,
    pub search_min_size_mb: String,
    pub history: Vec<HistoryEntry>,
    pub history_path: Option<PathBuf>,
}

impl DiskLookupState {
    pub fn ensure_drives(&mut self) {
        if self.drives.is_empty() {
            self.drives = list_drives();
            if self.selected_root.is_empty() {
                if let Some(d) = self.drives.first() {
                    self.selected_root = d.root.clone();
                }
            }
        }
        if self.history_path.is_none() {
            if let Some(base) = dirs::data_local_dir() {
                let dir = base.join("Deryxen").join("disk_lookup");
                let _ = std::fs::create_dir_all(&dir);
                self.history_path = Some(dir.join("history.json"));
                self.load_history();
            }
        }
    }

    fn load_history(&mut self) {
        if let Some(p) = &self.history_path {
            if let Ok(data) = std::fs::read_to_string(p) {
                if let Ok(h) = serde_json::from_str(&data) {
                    self.history = h;
                }
            }
        }
    }

    fn save_history(&self) {
        if let Some(p) = &self.history_path {
            if let Ok(data) = serde_json::to_string_pretty(&self.history) {
                let _ = std::fs::write(p, data);
            }
        }
    }
}

impl DeryxenApp {
    pub(crate) fn disk_lookup_screen_ui(&mut self, ui: &mut Ui) {
        self.disk_lookup.ensure_drives();
        let p = self.palette.clone();

        // Poll scan
        if self.disk_lookup.scanning {
            if let Some(rx) = &self.disk_lookup.scan_rx {
                match rx.try_recv() {
                    Ok(res) => {
                        self.disk_lookup.scan = Some(res.clone());
                        self.disk_lookup.scanning = false;
                        self.disk_lookup.scan_rx = None;
                        self.disk_lookup.cleanup = analyze_cleanup(&res);
                        self.disk_lookup.cleanup_selected = self
                            .disk_lookup
                            .cleanup
                            .iter()
                            .map(|c| c.selected)
                            .collect();
                        if res.cancelled {
                            self.toast("Scan cancelled".to_string(), crate::widgets::Tone::Warning);
                        } else {
                            self.toast(
                                format!("Scan complete: {}", format::bytes(res.total_bytes)),
                                crate::widgets::Tone::Success,
                            );
                        }
                        if self.disk_lookup.current_path.is_empty() {
                            self.disk_lookup.current_path = res.root.clone();
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.disk_lookup.scanning = false;
                        self.disk_lookup.scan_rx = None;
                        self.toast(
                            "Scan stopped unexpectedly. Check the path and try again.".to_string(),
                            crate::widgets::Tone::Danger,
                        );
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }
        // Poll clean
        if self.disk_lookup.cleaning {
            if let Some(rx) = &self.disk_lookup.clean_rx {
                match rx.try_recv() {
                    Ok(res) => {
                        self.disk_lookup.clean_result = Some(res.clone());
                        self.disk_lookup.cleaning = false;
                        self.disk_lookup.clean_rx = None;
                        let entry = HistoryEntry {
                            timestamp: chrono::Utc::now().timestamp(),
                            items: res.moved,
                            freed_bytes: res.freed_bytes,
                            status: if res.failed == 0 {
                                "Success".to_string()
                            } else {
                                "Partial".to_string()
                            },
                            failed: res.failed,
                        };
                        self.disk_lookup.history.push(entry);
                        self.disk_lookup.save_history();
                        self.toast(
                            format!(
                                "Moved {} items, freed {}",
                                res.moved,
                                format::bytes(res.freed_bytes)
                            ),
                            crate::widgets::Tone::Success,
                        );
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.disk_lookup.cleaning = false;
                        self.disk_lookup.clean_rx = None;
                        self.toast(
                            "Cleanup stopped unexpectedly.".to_string(),
                            crate::widgets::Tone::Danger,
                        );
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }
        // Poll search
        if self.disk_lookup.searching {
            if let Some(rx) = &self.disk_lookup.search_rx {
                match rx.try_recv() {
                    Ok(batch) => {
                        self.disk_lookup.search_results.extend(batch);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.disk_lookup.searching = false;
                        self.disk_lookup.search_rx = None;
                        if self
                            .disk_lookup
                            .search_cancel
                            .as_ref()
                            .map(|c| c.load(Ordering::Relaxed))
                            .unwrap_or(false)
                        {
                            self.disk_lookup.search_cancelled = true;
                            self.toast(
                                "Search cancelled".to_string(),
                                crate::widgets::Tone::Warning,
                            );
                        } else {
                            self.disk_lookup.search_cancelled = false;
                            self.toast(
                                format!(
                                    "Search complete: {} matches",
                                    self.disk_lookup.search_results.len()
                                ),
                                crate::widgets::Tone::Success,
                            );
                        }
                        self.disk_lookup.search_done = true;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }

        // Poll duplicates
        if self.disk_lookup.dup_scanning {
            if let Some(rx) = &self.disk_lookup.dup_rx {
                match rx.try_recv() {
                    Ok(res) => {
                        self.disk_lookup.dup_selected = res
                            .iter()
                            .map(|g| {
                                let mut v = vec![false; g.paths.len()];
                                // Keep the first copy, mark the rest for deletion.
                                for (i, slot) in v.iter_mut().enumerate() {
                                    if i > 0 {
                                        *slot = true;
                                    }
                                }
                                v
                            })
                            .collect();
                        self.disk_lookup.duplicates = res;
                        self.disk_lookup.dup_scanning = false;
                        self.disk_lookup.dup_rx = None;
                        self.toast(
                            format!(
                                "Found {} duplicate groups",
                                self.disk_lookup.duplicates.len()
                            ),
                            crate::widgets::Tone::Success,
                        );
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.disk_lookup.dup_scanning = false;
                        self.disk_lookup.dup_rx = None;
                        self.toast(
                            "Duplicate scan stopped unexpectedly.".to_string(),
                            crate::widgets::Tone::Danger,
                        );
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }

        page_header(ui, "Disk Lookup", Screen::DiskLookup.subtitle(), &p, |ui| {
            if self.disk_lookup.scanning {
                if widgets::button(ui, "Cancel", BtnKind::Secondary, &p, true).clicked() {
                    if let Some(c) = &self.disk_lookup.cancel {
                        c.store(true, Ordering::Relaxed);
                    }
                }
            } else {
                // scan button handled below
            }
        });
        ui.add_space(12.0);

        // Drive cards
        widgets::card_frame(&p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::card_title(ui, "Drives", Some("Select a drive or folder"), &p);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::button(ui, "Refresh", BtnKind::Secondary, &p, true).clicked() {
                        self.disk_lookup.drives = list_drives();
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for d in &self.disk_lookup.drives.clone() {
                    let selected = self.disk_lookup.selected_root == d.root;
                    widgets::group_frame(&p).show(ui, |ui| {
                        ui.set_width(260.0);
                        widgets::label(ui, d.name.clone(), font_medium(13.5), p.text);
                        widgets::label(
                            ui,
                            format!("{} • {}", d.kind, d.filesystem),
                            font_regular(11.5),
                            p.text_muted,
                        );
                        let pct = if d.total_bytes > 0 {
                            d.used_bytes as f64 / d.total_bytes as f64 * 100.0
                        } else {
                            0.0
                        };
                        widgets::label(
                            ui,
                            format!(
                                "{} / {} ({:.1}%)",
                                format::bytes(d.used_bytes),
                                format::bytes(d.total_bytes),
                                pct
                            ),
                            font_mono(11.5),
                            p.text,
                        );
                        if widgets::button_ex(
                            ui,
                            if selected { "Selected" } else { "Select" },
                            None,
                            if selected {
                                BtnKind::Primary
                            } else {
                                BtnKind::Secondary
                            },
                            &p,
                            true,
                            0.0,
                        )
                        .clicked()
                        {
                            self.disk_lookup.selected_root = d.root.clone();
                        }
                    });
                    ui.add_space(8.0);
                }
            });
        });
        ui.add_space(12.0);

        // Folder input + scan
        widgets::card_frame(&p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::label(ui, "Path", font_medium(13.0), p.text);
                ui.text_edit_singleline(&mut self.disk_lookup.selected_root);
                ui.checkbox(&mut self.disk_lookup.hidden, "Hidden");
                widgets::label(ui, "Max depth", font_regular(12.0), p.text_muted);
                ui.text_edit_singleline(&mut self.disk_lookup.max_depth);
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if self.disk_lookup.scanning {
                    ui.spinner();
                    let prog = self.disk_lookup.progress.lock().unwrap().clone();
                    widgets::label(
                        ui,
                        format!(
                            "Scanning {} files, {} dirs, {}…",
                            prog.scanned_files,
                            prog.scanned_dirs,
                            format::bytes(prog.bytes)
                        ),
                        font_regular(12.5),
                        p.text,
                    );
                } else if widgets::button_ex(
                    ui,
                    "Scan",
                    Some(Icon::Folder),
                    BtnKind::Primary,
                    &p,
                    !self.disk_lookup.selected_root.is_empty(),
                    0.0,
                )
                .clicked()
                {
                    let cancel = Arc::new(AtomicBool::new(false));
                    self.disk_lookup.cancel = Some(cancel.clone());
                    let (tx, rx) = mpsc::channel();
                    self.disk_lookup.scan_rx = Some(rx);
                    self.disk_lookup.scanning = true;
                    self.disk_lookup.scan = None;
                    self.disk_lookup.cleanup.clear();
                    self.disk_lookup.current_path = self.disk_lookup.selected_root.clone();
                    let root = self.disk_lookup.selected_root.clone();
                    let hidden = self.disk_lookup.hidden;
                    let max_depth = self.disk_lookup.max_depth.trim().parse::<usize>().ok();
                    let progress = self.disk_lookup.progress.clone();
                    *progress.lock().unwrap() = ScanProgress::default();
                    std::thread::spawn(move || {
                        let (ptx, prx) = mpsc::channel();
                        // forward progress
                        let prog_clone = progress.clone();
                        std::thread::spawn(move || {
                            while let Ok(p) = prx.recv() {
                                *prog_clone.lock().unwrap() = p;
                            }
                        });
                        let res = scan_path(&root, max_depth, hidden, &cancel, ptx);
                        let _ = tx.send(res);
                    });
                }
            });
        });
        ui.add_space(12.0);

        // Tabs
        ui.horizontal(|ui| {
            for (label, tab) in [
                ("Overview", Tab::Overview),
                ("Treemap", Tab::Treemap),
                ("Files", Tab::Files),
                ("Cleanup", Tab::Cleanup),
                ("Duplicates", Tab::Duplicates),
                ("History", Tab::History),
                ("Search", Tab::Search),
            ] {
                if widgets::button_ex(
                    ui,
                    label,
                    None,
                    if self.disk_lookup.tab == tab {
                        BtnKind::Primary
                    } else {
                        BtnKind::Secondary
                    },
                    &p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    self.disk_lookup.tab = tab;
                }
            }
        });
        ui.add_space(12.0);

        match self.disk_lookup.tab {
            Tab::Overview => self.disk_lookup_overview_ui(ui, &p),
            Tab::Treemap => self.disk_lookup_treemap_ui(ui, &p),
            Tab::Files => self.disk_lookup_files_ui(ui, &p),
            Tab::Cleanup => self.disk_lookup_cleanup_ui(ui, &p),
            Tab::Duplicates => self.disk_lookup_duplicates_ui(ui, &p),
            Tab::History => self.disk_lookup_history_ui(ui, &p),
            Tab::Search => self.disk_lookup_search_ui(ui, &p),
        }
    }

    fn disk_lookup_overview_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if let Some(scan) = &self.disk_lookup.scan {
            if !scan.errors.is_empty() {
                widgets::card_frame(p).show(ui, |ui| {
                    widgets::card_title(
                        ui,
                        "Scan warnings",
                        Some(&format!("{}", scan.errors.len())),
                        p,
                    );
                    ui.add_space(6.0);
                    for e in scan.errors.iter().take(8) {
                        widgets::label(ui, e.clone(), font_regular(11.5), p.text_muted);
                    }
                });
                ui.add_space(12.0);
            }
            let mut by_cat: std::collections::BTreeMap<String, (u64, u64)> =
                std::collections::BTreeMap::new();
            for f in &scan.files {
                let e = by_cat
                    .entry(f.category.label().to_string())
                    .or_insert((0, 0));
                e.0 += f.size;
                e.1 += 1;
            }
            widgets::card_frame(p).show(ui, |ui| {
                widgets::card_title(
                    ui,
                    "File types",
                    Some(&format!(
                        "{} files, {}",
                        scan.total_files,
                        format::bytes(scan.total_bytes)
                    )),
                    p,
                );
                ui.add_space(8.0);
                for (cat, (size, count)) in &by_cat {
                    let pct = if scan.total_bytes > 0 {
                        *size as f64 / scan.total_bytes as f64 * 100.0
                    } else {
                        0.0
                    };
                    ui.horizontal(|ui| {
                        widgets::label(ui, cat.clone(), font_regular(12.5), p.text);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::label(
                                ui,
                                format!("{} • {} files • {:.1}%", format::bytes(*size), count, pct),
                                font_mono(11.5),
                                p.text_muted,
                            );
                        });
                    });
                    ui.add_space(2.0);
                }
            });
            ui.add_space(12.0);
            if scan.files.is_empty() {
                widgets::card_frame(p).show(ui, |ui| {
                    widgets::label(
                        ui,
                        "No files were found for this scan. Check the path and permissions.",
                        font_regular(13.0),
                        p.text_muted,
                    );
                });
                ui.add_space(12.0);
            }
            widgets::card_frame(p).show(ui, |ui| {
                widgets::card_title(ui, "Largest folders", None, p);
                ui.add_space(8.0);
                let mut folders = scan.folders.clone();
                folders.sort_by_key(|f| std::cmp::Reverse(f.size));
                for f in folders.iter().take(20) {
                    ui.horizontal(|ui| {
                        widgets::label(ui, f.path.clone(), font_regular(12.0), p.text);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::label(
                                ui,
                                format::bytes(f.size),
                                font_mono(11.5),
                                p.text_muted,
                            );
                        });
                    });
                }
            });
        } else {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(
                    ui,
                    "No scan yet. Select a drive and scan.",
                    font_regular(13.0),
                    p.text_muted,
                );
            });
        }
    }

    fn disk_lookup_treemap_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.scan.is_none() {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(ui, "No scan yet.", font_regular(13.0), p.text_muted);
            });
            return;
        }
        let scan = self.disk_lookup.scan.as_ref().unwrap();
        // Back button
        ui.horizontal(|ui| {
            if ui.button("Up").clicked() {
                if let Some(parent) = std::path::Path::new(&self.disk_lookup.current_path).parent()
                {
                    self.disk_lookup.current_path = parent.to_string_lossy().to_string();
                }
            }
            widgets::label(
                ui,
                self.disk_lookup.current_path.clone(),
                font_regular(12.0),
                p.text_muted,
            );
        });
        ui.add_space(8.0);

        // Build children
        let mut items: Vec<(String, u64, bool)> = Vec::new(); // path, size, is_dir
        for f in &scan.folders {
            if f.parent.as_deref() == Some(self.disk_lookup.current_path.as_str()) {
                items.push((f.path.clone(), f.size, true));
            }
        }
        for f in &scan.files {
            let parent = std::path::Path::new(&f.path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            if parent == self.disk_lookup.current_path {
                items.push((f.path.clone(), f.size, false));
            }
        }
        items.sort_by_key(|i| std::cmp::Reverse(i.1));
        items.truncate(80);

        let total: u64 = items.iter().map(|i| i.1).sum();
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 420.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8.0, p.surface_alt);
        let colors = [
            Color32::from_rgb(90, 160, 220),
            Color32::from_rgb(220, 140, 90),
            Color32::from_rgb(120, 200, 140),
            Color32::from_rgb(200, 120, 200),
            Color32::from_rgb(200, 200, 100),
        ];
        let rects = layout_treemap(&items, rect);
        for (i, r) in rects.iter().enumerate() {
            let color = colors[i % colors.len()];
            painter.rect_filled(*r, 4.0, color);
            painter.rect_stroke(
                *r,
                4.0,
                Stroke::new(1.0_f32, Color32::from_black_alpha(40)),
                egui::StrokeKind::Inside,
            );
            let name = std::path::Path::new(&items[i].0)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| items[i].0.clone());
            if r.width() > 40.0 && r.height() > 20.0 {
                painter.text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    shorten_str(&name, 18),
                    egui::FontId::proportional(11.0),
                    Color32::WHITE,
                );
            }
        }
        // click handling
        if ui.input(|i| i.pointer.primary_clicked()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                if rect.contains(pos) {
                    for (i, r) in rects.iter().enumerate() {
                        if r.contains(pos) {
                            if items[i].2 {
                                self.disk_lookup.current_path = items[i].0.clone();
                            }
                            break;
                        }
                    }
                }
            }
        }
        // legend
        ui.add_space(8.0);
        widgets::label(
            ui,
            format!("{} items, {}", items.len(), format::bytes(total)),
            font_regular(12.0),
            p.text_muted,
        );
    }

    fn disk_lookup_files_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if let Some(scan) = &self.disk_lookup.scan {
            let mut files = scan.files.clone();
            // filter category
            if let Some(cat) = &self.disk_lookup.filter_category {
                files.retain(|f| f.category == *cat);
            }
            if !self.disk_lookup.min_size_mb.is_empty() {
                if let Ok(mb) = self.disk_lookup.min_size_mb.parse::<f64>() {
                    files.retain(|f| f.size >= (mb * 1024.0 * 1024.0) as u64);
                }
            }
            if self.disk_lookup.sort_desc {
                files.sort_by_key(|f| std::cmp::Reverse(f.size));
            } else {
                files.sort_by_key(|f| f.size);
            }
            files.truncate(500);
            widgets::card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::card_title(ui, "Files", Some(&format!("{}", files.len())), p);
                    ui.checkbox(&mut self.disk_lookup.sort_desc, "Largest first");
                });
                ui.add_space(8.0);
                for f in &files {
                    ui.horizontal(|ui| {
                        widgets::label(ui, f.name.clone(), font_regular(12.0), p.text);
                        widgets::label(
                            ui,
                            f.category.label().to_string(),
                            font_regular(11.0),
                            p.text_muted,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::button(ui, "Copy path", BtnKind::Secondary, p, true)
                                .clicked()
                            {
                                ui.ctx().copy_text(f.path.clone());
                            }
                            if widgets::button(ui, "Open", BtnKind::Secondary, p, true).clicked() {
                                open_location(&f.path);
                            }
                            widgets::label(
                                ui,
                                format::bytes(f.size),
                                font_mono(11.0),
                                p.text_muted,
                            );
                        });
                    });
                    ui.add_space(2.0);
                }
            });
        } else {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(ui, "No scan yet.", font_regular(13.0), p.text_muted);
            });
        }
    }

    fn disk_lookup_cleanup_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.cleanup.is_empty() {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(
                    ui,
                    "No cleanup candidates. Run a scan first.",
                    font_regular(13.0),
                    p.text_muted,
                );
            });
            return;
        }
        let total_selected: u64 = self
            .disk_lookup
            .cleanup
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                self.disk_lookup
                    .cleanup_selected
                    .get(*i)
                    .copied()
                    .unwrap_or(false)
            })
            .map(|(_, c)| c.size)
            .sum();
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::card_title(
                    ui,
                    "Cleanup suggestions",
                    Some(&format!("{} candidates", self.disk_lookup.cleanup.len())),
                    p,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.disk_lookup.cleaning {
                        ui.spinner();
                    } else if widgets::button_ex(
                        ui,
                        &format!("Clean selected ({})", format::bytes(total_selected)),
                        None,
                        BtnKind::Danger,
                        p,
                        total_selected > 0,
                        0.0,
                    )
                    .clicked()
                    {
                        let mut paths = Vec::new();
                        for (i, c) in self.disk_lookup.cleanup.iter().enumerate() {
                            if self
                                .disk_lookup
                                .cleanup_selected
                                .get(i)
                                .copied()
                                .unwrap_or(false)
                            {
                                paths.push(c.path.clone());
                            }
                        }
                        self.disk_lookup.cleaning = true;
                        self.disk_lookup.clean_result = None;
                        let (tx, rx) = mpsc::channel();
                        self.disk_lookup.clean_rx = Some(rx);
                        std::thread::spawn(move || {
                            let res = delete_to_recycle(&paths);
                            let _ = tx.send(res);
                        });
                    }
                });
            });
            ui.add_space(8.0);
            for (i, c) in self.disk_lookup.cleanup.clone().iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut sel = self
                        .disk_lookup
                        .cleanup_selected
                        .get(i)
                        .copied()
                        .unwrap_or(false);
                    if widgets::check_box(ui, &mut sel, p).changed()
                        && i < self.disk_lookup.cleanup_selected.len()
                    {
                        self.disk_lookup.cleanup_selected[i] = sel;
                    }
                    widgets::label(ui, c.name.clone(), font_regular(12.5), p.text);
                    widgets::label(ui, c.category.clone(), font_regular(11.0), p.text_muted);
                    widgets::label(
                        ui,
                        c.risk.label().to_string(),
                        font_regular(11.0),
                        p.text_muted,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::label(ui, format::bytes(c.size), font_mono(11.0), p.text_muted);
                    });
                });
                ui.add_space(2.0);
            }
        });
    }

    fn disk_lookup_duplicates_ui(&mut self, ui: &mut Ui, p: &Palette) {
        ui.horizontal(|ui| {
            if self.disk_lookup.dup_scanning {
                ui.spinner();
                widgets::label(
                    ui,
                    self.disk_lookup.dup_progress.lock().unwrap().clone(),
                    font_regular(12.0),
                    p.text_muted,
                );
            } else if widgets::button(
                ui,
                "Find duplicates",
                BtnKind::Primary,
                p,
                self.disk_lookup.scan.is_some(),
            )
            .clicked()
            {
                if let Some(scan) = &self.disk_lookup.scan {
                    let cancel = Arc::new(AtomicBool::new(false));
                    self.disk_lookup.dup_cancel = Some(cancel.clone());
                    let (tx, rx) = mpsc::channel();
                    self.disk_lookup.dup_rx = Some(rx);
                    self.disk_lookup.dup_scanning = true;
                    self.disk_lookup.duplicates.clear();
                    self.disk_lookup.dup_selected.clear();
                    let scan = scan.clone();
                    let progress = self.disk_lookup.dup_progress.clone();
                    *progress.lock().unwrap() = "Scanning…".to_string();
                    std::thread::spawn(move || {
                        let res = find_duplicates(&scan, &cancel);
                        let _ = tx.send(res);
                    });
                }
            }
        });
        ui.add_space(8.0);
        if self.disk_lookup.duplicates.is_empty() {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(
                    ui,
                    "No duplicate groups yet.",
                    font_regular(13.0),
                    p.text_muted,
                );
            });
            return;
        }
        let mut group_to_delete: Option<usize> = None;
        for (gi, g) in self.disk_lookup.duplicates.clone().iter().enumerate() {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(
                    ui,
                    format!("{} • {} copies", format::bytes(g.size), g.paths.len()),
                    font_medium(13.0),
                    p.text,
                );
                ui.add_space(4.0);
                let mut selected_count = 0usize;
                for (pi, path) in g.paths.iter().enumerate() {
                    let mut sel = self
                        .disk_lookup
                        .dup_selected
                        .get(gi)
                        .and_then(|v| v.get(pi))
                        .copied()
                        .unwrap_or(false);
                    ui.horizontal(|ui| {
                        if widgets::check_box(ui, &mut sel, p).changed()
                            && gi < self.disk_lookup.dup_selected.len()
                            && pi < self.disk_lookup.dup_selected[gi].len()
                        {
                            self.disk_lookup.dup_selected[gi][pi] = sel;
                        }
                        if sel {
                            selected_count += 1;
                        }
                        widgets::label(ui, path.clone(), font_regular(11.5), p.text);
                        if widgets::button(ui, "Open", BtnKind::Secondary, p, true).clicked() {
                            open_location(path);
                        }
                    });
                }
                ui.add_space(4.0);
                let can_delete = selected_count > 0
                    && selected_count < g.paths.len()
                    && !self.disk_lookup.cleaning;
                let recover: u64 = g
                    .paths
                    .iter()
                    .enumerate()
                    .filter(|(pi, _)| {
                        self.disk_lookup
                            .dup_selected
                            .get(gi)
                            .and_then(|v| v.get(*pi))
                            .copied()
                            .unwrap_or(false)
                    })
                    .map(|(_, path)| std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
                    .sum();
                ui.horizontal(|ui| {
                    widgets::label(
                        ui,
                        format!(
                            "Selected {} of {} (recover {})",
                            selected_count,
                            g.paths.len(),
                            format::bytes(recover)
                        ),
                        font_regular(11.5),
                        p.text_muted,
                    );
                    if widgets::button_ex(
                        ui,
                        "Delete selected to Recycle Bin",
                        None,
                        BtnKind::Danger,
                        p,
                        can_delete,
                        0.0,
                    )
                    .clicked()
                    {
                        group_to_delete = Some(gi);
                    }
                });
            });
            ui.add_space(8.0);
        }
        if let Some(gi) = group_to_delete {
            if let Some(g) = self.disk_lookup.duplicates.get(gi).cloned() {
                let mut paths = Vec::new();
                if let Some(sel) = self.disk_lookup.dup_selected.get(gi) {
                    for (pi, path) in g.paths.iter().enumerate() {
                        if sel.get(pi).copied().unwrap_or(false) {
                            paths.push(path.clone());
                        }
                    }
                }
                if !paths.is_empty() {
                    self.disk_lookup.cleaning = true;
                    self.disk_lookup.clean_result = None;
                    let (tx, rx) = mpsc::channel();
                    self.disk_lookup.clean_rx = Some(rx);
                    std::thread::spawn(move || {
                        let res = delete_to_recycle(&paths);
                        let _ = tx.send(res);
                    });
                }
            }
        }
    }

    fn disk_lookup_search_ui(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::label(ui, "Query", font_medium(13.0), p.text);
                ui.text_edit_singleline(&mut self.disk_lookup.search_query);
                if self.disk_lookup.searching {
                    if widgets::button(ui, "Cancel", BtnKind::Secondary, p, true).clicked() {
                        if let Some(c) = &self.disk_lookup.search_cancel {
                            c.store(true, Ordering::Relaxed);
                        }
                    }
                } else if widgets::button_ex(
                    ui,
                    "Search",
                    None,
                    BtnKind::Primary,
                    p,
                    !self.disk_lookup.search_query.trim().is_empty()
                        && !self.disk_lookup.selected_root.is_empty(),
                    0.0,
                )
                .clicked()
                {
                    self.disk_lookup.search_results.clear();
                    self.disk_lookup.search_done = false;
                    self.disk_lookup.search_cancelled = false;
                    let cancel = Arc::new(AtomicBool::new(false));
                    self.disk_lookup.search_cancel = Some(cancel.clone());
                    let (tx, rx) = mpsc::channel();
                    self.disk_lookup.search_rx = Some(rx);
                    self.disk_lookup.searching = true;
                    let root = self.disk_lookup.selected_root.clone();
                    let query = self.disk_lookup.search_query.clone();
                    std::thread::spawn(move || {
                        search_files(&root, &query, &cancel, tx);
                    });
                }
            });
            if self.disk_lookup.searching {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    widgets::label(
                        ui,
                        format!(
                            "Searching… {} matches so far",
                            self.disk_lookup.search_results.len()
                        ),
                        font_regular(12.5),
                        p.text,
                    );
                });
            } else if self.disk_lookup.search_done {
                ui.add_space(6.0);
                widgets::label(
                    ui,
                    if self.disk_lookup.search_cancelled {
                        format!(
                            "Partial search: {} matches",
                            self.disk_lookup.search_results.len()
                        )
                    } else {
                        format!(
                            "Complete: {} matches",
                            self.disk_lookup.search_results.len()
                        )
                    },
                    font_regular(12.5),
                    p.text_muted,
                );
            }
        });
        ui.add_space(12.0);
        if self.disk_lookup.search_results.is_empty() {
            if !self.disk_lookup.searching {
                widgets::card_frame(p).show(ui, |ui| {
                    widgets::label(ui, "No results yet.", font_regular(13.0), p.text_muted);
                });
            }
            return;
        }
        let mut results = self.disk_lookup.search_results.clone();
        if let Some(cat) = &self.disk_lookup.search_filter_category {
            results.retain(|f| f.category == *cat);
        }
        if let Ok(mb) = self.disk_lookup.search_min_size_mb.trim().parse::<f64>() {
            results.retain(|f| f.size >= (mb.max(0.0) * 1024.0 * 1024.0) as u64);
        }
        sort_search_results(
            &mut results,
            self.disk_lookup.search_sort,
            self.disk_lookup.search_sort_desc,
        );
        let total_shown = results.len();
        results.truncate(500);
        widgets::card_frame(p).show(ui, |ui| {
            widgets::card_title(
                ui,
                "Results",
                Some(&format!(
                    "{} of {}",
                    total_shown,
                    self.disk_lookup.search_results.len()
                )),
                p,
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                widgets::label(ui, "Sort", font_regular(12.0), p.text_muted);
                egui::ComboBox::from_id_salt("search_sort")
                    .selected_text(self.disk_lookup.search_sort.label())
                    .show_ui(ui, |ui| {
                        for sort in [SearchSort::Name, SearchSort::Modified, SearchSort::Size] {
                            ui.selectable_value(
                                &mut self.disk_lookup.search_sort,
                                sort,
                                sort.label(),
                            );
                        }
                    });
                ui.checkbox(&mut self.disk_lookup.search_sort_desc, "Descending");
                widgets::label(ui, "Type", font_regular(12.0), p.text_muted);
                let current = self
                    .disk_lookup
                    .search_filter_category
                    .as_ref()
                    .map(|c| c.label())
                    .unwrap_or("All");
                egui::ComboBox::from_id_salt("search_category")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.disk_lookup.search_filter_category,
                            None,
                            "All",
                        );
                        for cat in [
                            FileCategory::Applications,
                            FileCategory::Documents,
                            FileCategory::Images,
                            FileCategory::Videos,
                            FileCategory::Audio,
                            FileCategory::Archives,
                            FileCategory::DiskImages,
                            FileCategory::Temporary,
                            FileCategory::Code,
                            FileCategory::Data,
                            FileCategory::Other,
                        ] {
                            ui.selectable_value(
                                &mut self.disk_lookup.search_filter_category,
                                Some(cat.clone()),
                                cat.label(),
                            );
                        }
                    });
                widgets::label(ui, "Min MB", font_regular(12.0), p.text_muted);
                ui.add(
                    egui::TextEdit::singleline(&mut self.disk_lookup.search_min_size_mb)
                        .desired_width(60.0),
                );
            });
            ui.add_space(8.0);
            if results.is_empty() {
                widgets::label(
                    ui,
                    "No results match the current filters.",
                    font_regular(13.0),
                    p.text_muted,
                );
            }
            for f in &results {
                ui.horizontal(|ui| {
                    widgets::label(ui, f.name.clone(), font_regular(12.0), p.text);
                    widgets::label(
                        ui,
                        f.category.label().to_string(),
                        font_regular(11.0),
                        p.text_muted,
                    );
                    widgets::label(
                        ui,
                        f.modified
                            .map(format::date_time)
                            .unwrap_or_else(|| "Date unknown".to_string()),
                        font_mono(11.0),
                        p.text_muted,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(ui, "Copy path", BtnKind::Secondary, p, true).clicked() {
                            ui.ctx().copy_text(f.path.clone());
                        }
                        if widgets::button(ui, "Open", BtnKind::Secondary, p, true).clicked() {
                            open_location(&f.path);
                        }
                        widgets::label(ui, format::bytes(f.size), font_mono(11.0), p.text_muted);
                    });
                });
                widgets::label(ui, f.path.clone(), font_regular(10.5), p.text_muted);
                ui.add_space(4.0);
            }
            if total_shown > results.len() {
                ui.add_space(4.0);
                widgets::label(
                    ui,
                    format!(
                        "Showing first {} of {} matches.",
                        results.len(),
                        total_shown
                    ),
                    font_regular(11.5),
                    p.text_muted,
                );
            }
        });
    }

    fn disk_lookup_history_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.history.is_empty() {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(
                    ui,
                    "No cleanup history yet.",
                    font_regular(13.0),
                    p.text_muted,
                );
            });
            return;
        }
        for h in self.disk_lookup.history.iter().rev() {
            widgets::card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::label(
                        ui,
                        chrono::DateTime::from_timestamp(h.timestamp, 0)
                            .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                            .unwrap_or_default(),
                        font_regular(12.0),
                        p.text,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::label(
                            ui,
                            format!(
                                "{} items • {} • {}",
                                h.items,
                                format::bytes(h.freed_bytes),
                                h.status
                            ),
                            font_mono(11.0),
                            p.text_muted,
                        );
                    });
                });
            });
            ui.add_space(6.0);
        }
        if widgets::button(ui, "Clear history", BtnKind::Secondary, p, true).clicked() {
            self.disk_lookup.history.clear();
            self.disk_lookup.save_history();
        }
    }
}

fn sort_search_results(results: &mut [FileEntry], sort: SearchSort, desc: bool) {
    match sort {
        SearchSort::Name => {
            results.sort_by(|a, b| {
                let ord = a.name.to_lowercase().cmp(&b.name.to_lowercase());
                if desc {
                    ord.reverse()
                } else {
                    ord
                }
            });
        }
        SearchSort::Size => {
            if desc {
                results.sort_by_key(|f| std::cmp::Reverse(f.size));
            } else {
                results.sort_by_key(|f| f.size);
            }
        }
        SearchSort::Modified => {
            results.sort_by(|a, b| {
                // Files without a date always go last.
                let ord = match (a.modified, b.modified) {
                    (Some(x), Some(y)) => {
                        let cmp = x.cmp(&y);
                        if desc {
                            cmp.reverse()
                        } else {
                            cmp
                        }
                    }
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                };
                ord.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
        }
    }
}

fn layout_treemap(items: &[(String, u64, bool)], rect: Rect) -> Vec<Rect> {
    let mut result = vec![Rect::NOTHING; items.len()];
    if items.is_empty() {
        return result;
    }
    let total: u64 = items.iter().map(|i| i.1).sum();
    if total == 0 {
        return result;
    }
    // slice and dice
    fn recurse(
        items: &[(String, u64, bool)],
        rect: Rect,
        total: u64,
        out: &mut [Rect],
        offset: usize,
    ) {
        if items.is_empty() {
            return;
        }
        if items.len() == 1 {
            out[offset] = rect;
            return;
        }
        // split around half
        let mut sum = 0u64;
        let half = total / 2;
        let mut split = 1usize;
        for (i, it) in items.iter().enumerate() {
            sum += it.1;
            if sum >= half {
                split = (i + 1).max(1).min(items.len() - 1);
                break;
            }
        }
        let left = &items[..split];
        let right = &items[split..];
        let left_total: u64 = left.iter().map(|i| i.1).sum();
        let ratio = if total > 0 {
            left_total as f32 / total as f32
        } else {
            0.5
        };
        if rect.width() >= rect.height() {
            let w = rect.width() * ratio;
            let left_rect = Rect::from_min_size(rect.min, Vec2::new(w, rect.height()));
            let right_rect = Rect::from_min_size(
                Pos2::new(rect.min.x + w, rect.min.y),
                Vec2::new(rect.width() - w, rect.height()),
            );
            recurse(left, left_rect, left_total, out, offset);
            recurse(right, right_rect, total - left_total, out, offset + split);
        } else {
            let h = rect.height() * ratio;
            let top_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), h));
            let bottom_rect = Rect::from_min_size(
                Pos2::new(rect.min.x, rect.min.y + h),
                Vec2::new(rect.width(), rect.height() - h),
            );
            recurse(left, top_rect, left_total, out, offset);
            recurse(right, bottom_rect, total - left_total, out, offset + split);
        }
    }
    recurse(items, rect, total, &mut result, 0);
    result
}

fn shorten_str(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn open_location(path: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer")
            .args(["/select,", path])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open")
            .arg(
                std::path::Path::new(path)
                    .parent()
                    .unwrap_or(std::path::Path::new(".")),
            )
            .spawn();
    }
}
