//! Disk Lookup screen: drive cards, scan controls and the Overview, Treemap,
//! Files, Cleanup, Duplicates, History and Search views.

use super::page_header;
use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, blend, BtnKind, Icon, Tone};
use chrono::{Local, TimeZone};
use deryxen_core::disk_lookup::*;
use deryxen_core::format;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// One treemap tile: path, byte size, whether it is a folder, and the folder's
/// `(files, folders)` counts when it is one.
type TreeItem = (String, u64, bool, Option<(u64, u64)>);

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

impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::Overview,
        Tab::Treemap,
        Tab::Files,
        Tab::Cleanup,
        Tab::Duplicates,
        Tab::History,
        Tab::Search,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Treemap => "Treemap",
            Tab::Files => "Files",
            Tab::Cleanup => "Cleanup",
            Tab::Duplicates => "Duplicates",
            Tab::History => "History",
            Tab::Search => "Search",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Tab::Overview => Icon::Grid,
            Tab::Treemap => Icon::Dashboard,
            Tab::Files => Icon::File,
            Tab::Cleanup => Icon::Trash,
            Tab::Duplicates => Icon::Copy,
            Tab::History => Icon::Clock,
            Tab::Search => Icon::Search,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FileSort {
    #[default]
    LargestFirst,
    SmallestFirst,
    NameAsc,
    NewestFirst,
    OldestFirst,
}

impl FileSort {
    pub const ALL: [FileSort; 5] = [
        FileSort::LargestFirst,
        FileSort::SmallestFirst,
        FileSort::NameAsc,
        FileSort::NewestFirst,
        FileSort::OldestFirst,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FileSort::LargestFirst => "Largest first",
            FileSort::SmallestFirst => "Smallest first",
            FileSort::NameAsc => "Name A–Z",
            FileSort::NewestFirst => "Newest first",
            FileSort::OldestFirst => "Oldest first",
        }
    }
}

/// Info about the most recent completed scan, kept so the empty state can
/// offer "Repeat last scan".
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LastScan {
    pub root: String,
    pub bytes: u64,
    pub finished: i64,
}

/// A pending delete that waits for the confirmation dialog.
#[derive(Clone, Debug)]
struct Confirm {
    kind: String,
    target: String,
    entries: Vec<(String, u64)>,
    total_bytes: u64,
}

#[derive(Clone, Debug)]
struct CleanContext {
    kind: String,
    target: String,
}

#[derive(Default)]
pub struct DiskLookupState {
    pub drives: Vec<DriveInfo>,
    drives_refreshed: Option<Instant>,
    pub selected_root: String,
    pub scanning: bool,
    scan_started: Option<Instant>,
    pub scan_rx: Option<mpsc::Receiver<ScanResult>>,
    pub progress: Arc<Mutex<ScanProgress>>,
    pub cancel: Option<Arc<AtomicBool>>,
    pub scan: Option<ScanResult>,
    pub current_path: String,
    pub hidden: bool,
    pub max_depth: Option<usize>,
    pub tab: Tab,
    pub files_category: Option<FileCategory>,
    pub files_sort: FileSort,
    pub cleanup: Vec<CleanupCandidate>,
    pub cleanup_selected: Vec<bool>,
    pub cleaning: bool,
    pub clean_rx: Option<mpsc::Receiver<CleanResult>>,
    clean_context: Option<CleanContext>,
    pub duplicates: Vec<DuplicateGroup>,
    pub dup_selected: Vec<Vec<bool>>,
    dup_expanded: Vec<bool>,
    pub dup_scanning: bool,
    dup_scanned: bool,
    dup_unreadable: usize,
    pub dup_rx: Option<mpsc::Receiver<(Vec<DuplicateGroup>, usize)>>,
    pub dup_cancel: Option<Arc<AtomicBool>>,
    pub dup_progress: Arc<Mutex<String>>,
    pub search_query: String,
    search_applied: String,
    search_attempted: bool,
    pub search_category: Option<FileCategory>,
    pub search_sort: FileSort,
    pub history: Vec<HistoryEntry>,
    history_expanded: Vec<bool>,
    pub history_path: Option<PathBuf>,
    last_scan_path: Option<PathBuf>,
    last_scan: Option<LastScan>,
    confirm: Option<Confirm>,
}

impl DiskLookupState {
    pub fn ensure_drives(&mut self) {
        let stale = self
            .drives_refreshed
            .map(|t| t.elapsed().as_secs() >= 4)
            .unwrap_or(true);
        if stale && !self.scanning {
            self.drives = list_all_drives();
            self.drives_refreshed = Some(Instant::now());
            if self.selected_root.is_empty() {
                if let Some(d) = self.drives.iter().find(|d| d.ready) {
                    self.selected_root = d.root.clone();
                }
            }
        }
        if self.history_path.is_none() {
            if let Some(base) = dirs::data_local_dir() {
                let dir = base.join("Deryxen").join("disk_lookup");
                let _ = std::fs::create_dir_all(&dir);
                self.history_path = Some(dir.join("history.json"));
                self.last_scan_path = Some(dir.join("last_scan.json"));
                self.load_history();
                self.load_last_scan();
            }
        }
    }

    fn load_history(&mut self) {
        if let Some(p) = &self.history_path {
            if let Ok(data) = std::fs::read_to_string(p) {
                if let Ok(h) = serde_json::from_str::<Vec<HistoryEntry>>(&data) {
                    self.history = h;
                }
            }
        }
    }

    fn load_last_scan(&mut self) {
        if let Some(p) = &self.last_scan_path {
            if let Ok(data) = std::fs::read_to_string(p) {
                self.last_scan = serde_json::from_str::<LastScan>(&data).ok();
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

    fn save_last_scan(&self) {
        if let Some(p) = &self.last_scan_path {
            if let Some(last) = &self.last_scan {
                if let Ok(data) = serde_json::to_string_pretty(last) {
                    let _ = std::fs::write(p, data);
                }
            }
        }
    }

    fn start_scan(&mut self, root: String) {
        if root.trim().is_empty() {
            return;
        }
        self.selected_root = root.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        self.scanning = true;
        self.scan_started = Some(Instant::now());
        self.scan = None;
        self.cleanup.clear();
        self.cleanup_selected.clear();
        self.duplicates.clear();
        self.dup_selected.clear();
        self.dup_expanded.clear();
        self.dup_scanned = false;
        self.dup_unreadable = 0;
        self.current_path = root.clone();
        self.tab = Tab::Overview;
        let max_depth = self.max_depth;
        let hidden = self.hidden;
        let progress = self.progress.clone();
        *progress.lock().unwrap() = ScanProgress::default();
        std::thread::spawn(move || {
            let (ptx, prx) = mpsc::channel();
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

    fn start_duplicates(&mut self) {
        let Some(scan) = self.scan.clone() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.dup_cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.dup_rx = Some(rx);
        self.dup_scanning = true;
        self.duplicates.clear();
        self.dup_selected.clear();
        self.dup_expanded.clear();
        let progress = self.dup_progress.clone();
        *progress.lock().unwrap() = "Comparing files of the same size…".to_string();
        std::thread::spawn(move || {
            let prog = progress.clone();
            let report = move |done: usize, total: usize| {
                let pct = done * 100 / total.max(1);
                if let Ok(mut slot) = prog.lock() {
                    *slot = format!("Comparing {} files of the same size… {}%", total, pct);
                }
            };
            let res = find_duplicates_with(&scan, &cancel, &report);
            let _ = tx.send((res.groups, res.unreadable));
        });
    }

    fn start_delete(&mut self, paths: Vec<String>, context: CleanContext) {
        if paths.is_empty() {
            return;
        }
        self.cleaning = true;
        self.clean_context = Some(context);
        let (tx, rx) = mpsc::channel();
        self.clean_rx = Some(rx);
        std::thread::spawn(move || {
            let res = delete_to_recycle(&paths);
            let _ = tx.send(res);
        });
    }
}

impl DeryxenApp {
    pub(crate) fn disk_lookup_screen_ui(&mut self, ui: &mut Ui) {
        self.disk_lookup.ensure_drives();
        let p = self.palette.clone();

        self.disk_lookup_poll();

        let mut refresh = false;
        page_header(ui, "Disk Lookup", Screen::DiskLookup.subtitle(), &p, |ui| {
            refresh = widgets::button_ex(
                ui,
                "Refresh drives",
                Some(Icon::Restart),
                BtnKind::Secondary,
                &p,
                !self.disk_lookup.scanning,
                0.0,
            )
            .clicked();
        });
        if refresh {
            self.disk_lookup.drives = list_all_drives();
            self.disk_lookup.drives_refreshed = Some(Instant::now());
            self.toast("Drives refreshed".to_string(), Tone::Neutral);
        }

        ui.add_space(14.0);
        self.disk_lookup_drive_cards(ui, &p);
        ui.add_space(14.0);
        self.disk_lookup_scan_card(ui, &p);
        ui.add_space(10.0);

        if self.disk_lookup.scanning || self.disk_lookup.scan.is_some() {
            self.disk_lookup_tabs_ui(ui, &p);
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
        } else {
            ui.add_space(4.0);
            self.disk_lookup_start_ui(ui, &p);
        }

        self.disk_lookup_confirm_modal(ui.ctx(), &p);
    }

    fn disk_lookup_poll(&mut self) {
        let mut dl = std::mem::take(&mut self.disk_lookup);
        if dl.scanning {
            if let Some(rx) = &dl.scan_rx {
                match rx.try_recv() {
                    Ok(res) => {
                        let finished = res.finished;
                        let root = res.root.clone();
                        let bytes = res.total_bytes;
                        dl.scan = Some(res.clone());
                        dl.scanning = false;
                        dl.scan_rx = None;
                        dl.cleanup = analyze_cleanup(&res);
                        dl.cleanup_selected = dl.cleanup.iter().map(|c| c.selected).collect();
                        if dl.current_path.is_empty() {
                            dl.current_path = root.clone();
                        }
                        if res.cancelled {
                            self.toast("Scan cancelled".to_string(), Tone::Warning);
                        } else {
                            dl.last_scan = Some(LastScan {
                                root: root.clone(),
                                bytes,
                                finished,
                            });
                            dl.save_last_scan();
                            self.toast(
                                format!("Scan complete: {}", format::bytes(bytes)),
                                Tone::Success,
                            );
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        dl.scanning = false;
                        dl.scan_rx = None;
                        self.toast(
                            "Scan stopped unexpectedly. Check the path and try again.".to_string(),
                            Tone::Danger,
                        );
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }
        if dl.cleaning {
            if let Some(rx) = &dl.clean_rx {
                match rx.try_recv() {
                    Ok(res) => {
                        dl.cleaning = false;
                        dl.clean_rx = None;
                        let context = dl.clean_context.take().unwrap_or(CleanContext {
                            kind: "Cleanup".to_string(),
                            target: String::new(),
                        });
                        let removed: Vec<String> = res
                            .items
                            .iter()
                            .filter(|i| i.removed)
                            .map(|i| i.path.clone())
                            .collect();
                        let status = clean_status(&res);
                        let details = res
                            .items
                            .iter()
                            .map(|i| HistoryItem {
                                path: i.path.clone(),
                                size: i.size,
                                status: if i.removed {
                                    "Deleted".to_string()
                                } else {
                                    skipped_status(i.error.as_deref().unwrap_or(""))
                                },
                            })
                            .collect();
                        let entry = HistoryEntry {
                            timestamp: chrono::Utc::now().timestamp(),
                            items: res.moved,
                            freed_bytes: res.freed_bytes,
                            status,
                            failed: res.failed,
                            kind: context.kind,
                            target: context.target,
                            details,
                        };
                        dl.history.push(entry);
                        dl.history_expanded.push(false);
                        dl.save_history();
                        // Drop deleted paths from the candidate lists.
                        let mut keep = Vec::new();
                        for (i, c) in dl.cleanup.iter().enumerate() {
                            if !removed.contains(&c.path) {
                                keep.push((
                                    c.clone(),
                                    dl.cleanup_selected.get(i).copied().unwrap_or(false),
                                ));
                            }
                        }
                        dl.cleanup = keep.iter().map(|(c, _)| c.clone()).collect();
                        dl.cleanup_selected = keep.iter().map(|(_, s)| *s).collect();
                        for (gi, g) in dl.duplicates.iter_mut().enumerate() {
                            let before = g.paths.len();
                            if before > 0 && g.paths.iter().any(|p| removed.contains(p)) {
                                let selected = dl.dup_selected.get(gi).cloned().unwrap_or_default();
                                let mut paths = Vec::new();
                                let mut modified = Vec::new();
                                let mut sel = Vec::new();
                                for (pi, path) in g.paths.iter().enumerate() {
                                    if !removed.contains(path) {
                                        paths.push(path.clone());
                                        modified.push(g.modified.get(pi).copied().flatten());
                                        sel.push(selected.get(pi).copied().unwrap_or(false));
                                    }
                                }
                                g.paths = paths;
                                g.modified = modified;
                                if gi < dl.dup_selected.len() {
                                    dl.dup_selected[gi] = sel;
                                }
                            }
                        }
                        dl.duplicates.retain(|g| g.paths.len() > 1);
                        if res.failed == 0 {
                            self.toast(
                                format!(
                                    "Moved {} items, freed {}",
                                    res.moved,
                                    format::bytes(res.freed_bytes)
                                ),
                                Tone::Success,
                            );
                        } else {
                            self.toast(
                                format!("{} items removed, {} skipped", res.moved, res.failed),
                                Tone::Warning,
                            );
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        dl.cleaning = false;
                        dl.clean_rx = None;
                        self.toast("Cleanup stopped unexpectedly.".to_string(), Tone::Danger);
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }
        if dl.dup_scanning {
            if let Some(rx) = &dl.dup_rx {
                match rx.try_recv() {
                    Ok((groups, unreadable)) => {
                        dl.dup_selected = groups
                            .iter()
                            .map(|g| {
                                let mut v = vec![false; g.paths.len()];
                                let original = oldest_index(&g.modified);
                                for (i, slot) in v.iter_mut().enumerate() {
                                    if Some(i) != original && i != 0 {
                                        *slot = false;
                                    }
                                }
                                v
                            })
                            .collect();
                        dl.dup_expanded = vec![false; groups.len()];
                        if let Some(first) = dl.dup_expanded.first_mut() {
                            *first = true;
                        }
                        dl.dup_unreadable = unreadable;
                        dl.dup_scanned = true;
                        dl.duplicates = groups;
                        dl.dup_scanning = false;
                        dl.dup_rx = None;
                        self.toast(
                            format!("Found {} duplicate groups", dl.duplicates.len()),
                            Tone::Success,
                        );
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        dl.dup_scanning = false;
                        dl.dup_rx = None;
                        self.toast(
                            "Duplicate scan stopped unexpectedly.".to_string(),
                            Tone::Danger,
                        );
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }
        self.disk_lookup = dl;
    }
    fn disk_lookup_drive_cards(&mut self, ui: &mut Ui, p: &Palette) {
        let drives = self.disk_lookup.drives.clone();
        if drives.is_empty() {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(
                    ui,
                    "No drives were found. Connect a drive or refresh.",
                    font_regular(13.0),
                    p.text_muted,
                );
            });
            return;
        }
        let gap = 12.0;
        let n = drives.len() as f32;
        let card_w = ((ui.available_width() - gap * (n - 1.0)) / n).max(150.0);
        let mut pick: Option<String> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for d in &drives {
                let selected = self.disk_lookup.selected_root.eq_ignore_ascii_case(&d.root);
                let resp = drive_card(ui, p, d, selected, card_w);
                if resp.clicked() && d.ready {
                    pick = Some(d.root.clone());
                }
            }
        });
        if let Some(root) = pick {
            self.disk_lookup.selected_root = root;
        }
    }

    fn disk_lookup_scan_card(&mut self, ui: &mut Ui, p: &Palette) {
        let dl = &mut self.disk_lookup;
        widgets::card_frame(p).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            let scanning = dl.scanning;
            ui.horizontal(|ui| {
                let total = ui.available_width();
                let browse_w = 88.0;
                let depth_w = 150.0;
                let include_w = 178.0;
                let scan_w = 86.0;
                let path_w = (total - browse_w - depth_w - include_w - scan_w - 4.0 * 10.0).max(160.0);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    widgets::label(ui, "Scan location", font_medium(12.5), p.text_muted);
                    let edit = egui::TextEdit::singleline(&mut dl.selected_root)
                        .font(font_regular(13.5))
                        .desired_width(path_w)
                        .margin(Margin::symmetric(10, 8));
                    ui.add_enabled(!scanning, edit);
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.add_space(18.0);
                    if widgets::button_ex(
                        ui,
                        "Browse",
                        Some(Icon::Folder),
                        BtnKind::Secondary,
                        p,
                        !scanning,
                        browse_w,
                    )
                    .clicked()
                    {
                        if let Some(folder) = pick_folder(&dl.selected_root) {
                            dl.selected_root = folder;
                        }
                    }
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    widgets::label(ui, "Max depth", font_medium(12.5), p.text_muted);
                    let current = dl
                        .max_depth
                        .map(|d| d.to_string())
                        .unwrap_or_else(|| "Unlimited".to_string());
                    ui.add_enabled_ui(!scanning, |ui| {
                        egui::ComboBox::from_id_salt("disk_max_depth")
                            .selected_text(current)
                            .width(depth_w)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut dl.max_depth, None, "Unlimited");
                                for d in [1usize, 2, 3, 4, 5, 6, 8, 10] {
                                    ui.selectable_value(&mut dl.max_depth, Some(d), d.to_string());
                                }
                            });
                    });
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    widgets::label(ui, "Files to include", font_medium(12.5), p.text_muted);
                    let current = if dl.hidden {
                        "Include hidden files"
                    } else {
                        "Visible files only"
                    };
                    ui.add_enabled_ui(!scanning, |ui| {
                        egui::ComboBox::from_id_salt("disk_files_include")
                            .selected_text(current)
                            .width(include_w)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut dl.hidden, false, "Visible files only");
                                ui.selectable_value(&mut dl.hidden, true, "Include hidden files");
                            });
                    });
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.add_space(18.0);
                    if scanning {
                        if widgets::button_ex(
                            ui,
                            "Cancel scan",
                            Some(Icon::Close),
                            BtnKind::Secondary,
                            p,
                            true,
                            0.0,
                        )
                        .clicked()
                        {
                            if let Some(c) = &dl.cancel {
                                c.store(true, Ordering::Relaxed);
                            }
                        }
                    } else if widgets::button_ex(
                        ui,
                        "Scan",
                        Some(Icon::FolderSearch),
                        BtnKind::Primary,
                        p,
                        !dl.selected_root.trim().is_empty(),
                        0.0,
                    )
                    .clicked()
                    {
                        let root = dl.selected_root.clone();
                        dl.start_scan(root);
                    }
                });
            });

            if dl.scanning {
                let prog = dl.progress.lock().unwrap().clone();
                let elapsed = dl
                    .scan_started
                    .map(|t| t.elapsed().as_secs())
                    .unwrap_or(0);
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    widgets::paint_icon(ui, icon_rect, Icon::Restart, p.accent_text);
                    let stats = format!(
                        "{} files · {} so far · {}:{:02} elapsed",
                        format::count(prog.scanned_files),
                        format::bytes(prog.bytes),
                        elapsed / 60,
                        elapsed % 60
                    );
                    let stats_w = ui
                        .painter()
                        .layout_no_wrap(stats.clone(), font_regular(12.0), p.text_muted)
                        .size()
                        .x;
                    // The scan path can be arbitrarily long: it is the text that shrinks,
                    // never the progress block that follows it.
                    let path_w = (ui.available_width() - stats_w - 16.0).max(60.0);
                    let fits = (path_w / 6.6).max(8.0) as usize;
                    widgets::label(
                        ui,
                        shorten_str(&format!("Scanning {}…", prog.current), fits),
                        font_medium(12.5),
                        p.text,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::label(ui, stats.clone(), font_regular(12.0), p.text_muted);
                    });
                });
                // Indeterminate progress track.
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 4.0),
                    Sense::hover(),
                );
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(2), p.gauge_track);
                let t = (ui.input(|i| i.time) as f32 * 0.35).fract();
                let bar_w = (rect.width() * 0.28).max(40.0);
                let x = rect.left() + (rect.width() - bar_w) * t;
                ui.painter().rect_filled(
                    Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(bar_w, rect.height())),
                    CornerRadius::same(2),
                    p.accent,
                );
            } else if let Some(scan) = &dl.scan {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    widgets::paint_icon(ui, icon_rect, Icon::CircleCheck, p.success);
                    widgets::label(
                        ui,
                        if scan.cancelled {
                            "Scan cancelled"
                        } else {
                            "Scan complete"
                        },
                        font_medium(12.5),
                        p.text,
                    );
                    let detail = format!(
                        "{} · {} at {} · took {} · {} folders skipped (access denied)",
                        scan.root,
                        day_word(scan.finished),
                        time_hm(scan.finished),
                        took_label(scan.finished - scan.started),
                        scan.errors.len()
                    );
                    widgets::label(ui, detail, font_regular(12.0), p.text_muted);
                });
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    widgets::paint_icon(ui, icon_rect, Icon::ShieldCheck, p.success);
                    widgets::label(
                        ui,
                        "Pick a drive above or type a folder. Scanning only reads your files; nothing is moved or deleted.",
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
            }
        });
    }

    fn disk_lookup_tabs_ui(&mut self, ui: &mut Ui, p: &Palette) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for tab in Tab::ALL {
                let selected = self.disk_lookup.tab == tab;
                if tab_button(ui, tab.label(), tab.icon(), selected, p).clicked() {
                    self.disk_lookup.tab = tab;
                }
            }
        });
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(rect, 0, p.divider);
    }

    // ------------------------------------------------------------------
    // Empty state (no scan yet)
    // ------------------------------------------------------------------

    fn disk_lookup_start_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let mut start: Option<String> = None;
        widgets::card_frame(p).show(ui, |ui| {
            widgets::label(ui, "Where is your space going?", font_semibold(15.0), p.text);
            ui.add_space(2.0);
            widgets::label(
                ui,
                "Start with one of these, or scan any folder. Overview, Treemap, Files and the other views open once the scan finishes.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(12.0);
            let user = user_profile_dir();
            let downloads = user.as_ref().map(|u| u.join("Downloads"));
            let c_root = self
                .disk_lookup
                .drives
                .iter()
                .find(|d| d.ready)
                .map(|d| d.root.clone())
                .unwrap_or_else(|| "C:\\".to_string());
            let last = self.disk_lookup.last_scan.clone();

            let mut tiles: Vec<(Icon, String, String, Option<String>)> = vec![
                (
                    Icon::Drive,
                    format!("Whole {}", drive_label_for(&c_root, &self.disk_lookup.drives)),
                    "Everything on your main drive. Takes a few minutes.".to_string(),
                    Some(c_root.clone()),
                ),
                (
                    Icon::Folder,
                    "Your user folder".to_string(),
                    user.as_ref()
                        .map(|u| u.display().to_string())
                        .unwrap_or_else(|| "Unavailable".to_string()),
                    user.as_ref().map(|u| format!("{}\\", u.display())),
                ),
                (
                    Icon::Folder,
                    "Downloads".to_string(),
                    downloads
                        .as_ref()
                        .map(|u| u.display().to_string())
                        .unwrap_or_else(|| "Unavailable".to_string()),
                    downloads.as_ref().map(|u| format!("{}\\", u.display())),
                ),
            ];
            if let Some(l) = &last {
                tiles.push((
                    Icon::Clock,
                    "Repeat last scan".to_string(),
                    format!(
                        "{} · {} · {}",
                        l.root,
                        format::bytes(l.bytes),
                        age_label(l.finished)
                    ),
                    Some(l.root.clone()),
                ));
            }
            let gap = 12.0;
            let n = tiles.len() as f32;
            let w = ((ui.available_width() - gap * (n - 1.0)) / n).max(140.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (icon, title, sub, root) in &tiles {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 92.0), Sense::click());
                    let hovered = resp.hovered() && root.is_some();
                    let fill = if hovered { p.surface_hover } else { p.surface_alt };
                    let stroke = if hovered { p.border_strong } else { p.border };
                    let painter = ui.painter().clone();
                    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), fill);
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(RADIUS_MD),
                        Stroke::new(1.0_f32, stroke),
                        StrokeKind::Inside,
                    );
                    let ix = rect.left() + 12.0;
                    let icon_rect = Rect::from_min_size(
                        Pos2::new(ix, rect.top() + 12.0),
                        Vec2::splat(14.0),
                    );
                    widgets::paint_icon_painter(painter.clone(), icon_rect, *icon, p.accent_text);
                    painter.text(
                        Pos2::new(ix, rect.top() + 32.0),
                        Align2::LEFT_TOP,
                        title,
                        font_medium(13.5),
                        p.text,
                    );
                    let sub_galley = painter.layout(
                        sub.clone(),
                        font_regular(11.5),
                        p.text_muted,
                        (rect.width() - 24.0).max(60.0),
                    );
                    painter.galley(
                        Pos2::new(ix, rect.top() + 53.0),
                        sub_galley,
                        p.text_muted,
                    );
                    if resp.clicked() {
                        if let Some(r) = root {
                            start = Some(r.clone());
                        }
                    }
                }
            });
        });
        if let Some(root) = start {
            self.disk_lookup.start_scan(root);
        }
    }

    // ------------------------------------------------------------------
    // Overview
    // ------------------------------------------------------------------

    fn disk_lookup_overview_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.scanning {
            scan_in_progress(ui, p);
            return;
        }
        let Some(scan) = self.disk_lookup.scan.clone() else {
            return;
        };
        if scan.files.is_empty() && scan.folders.is_empty() {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(
                    ui,
                    "No files were found for this scan. Check the path and permissions.",
                    font_regular(13.0),
                    p.text_muted,
                );
            });
            return;
        }
        let total_bytes = scan.total_bytes;
        let finished = scan.finished;
        let root = scan.root.clone();
        let files = scan.total_files;
        let dirs = scan.total_dirs;

        // Stat strip
        stats_strip(
            ui,
            p,
            &[
                ("Total scanned", format::bytes(total_bytes), None),
                ("Files", format::count(files), None),
                ("Folders", format::count(dirs), None),
                (
                    "Location",
                    root.clone(),
                    Some(format!(
                        "Finished {} at {}",
                        day_word(finished),
                        time_hm(finished)
                    )),
                ),
            ],
        );
        ui.add_space(12.0);

        // Category totals
        let mut by_cat: Vec<(FileCategory, u64, u64)> = Vec::new();
        for f in &scan.files {
            if let Some(slot) = by_cat.iter_mut().find(|(c, _, _)| *c == f.category) {
                slot.1 += f.size;
                slot.2 += 1;
            } else {
                by_cat.push((f.category.clone(), f.size, 1));
            }
        }
        by_cat.sort_by_key(|c| std::cmp::Reverse(c.1));

        let mut jump: Option<String> = None;
        let full = ui.available_width();
        let gap = 12.0;
        let left_w = ((full - gap) * 0.62).floor();
        let right_w = full - gap - left_w;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            // File types card
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(left_w);
                    widgets::card_frame(p).show(ui, |ui| {
                        ui.set_width(left_w - 32.0);
                        ui.horizontal(|ui| {
                            widgets::label(ui, "File types", font_semibold(15.0), p.text);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                widgets::label(
                                    ui,
                                    format!("Share of {}", format::bytes(total_bytes)),
                                    font_regular(12.0),
                                    p.text_muted,
                                );
                            });
                        });
                        ui.add_space(10.0);
                        let w = ui.available_width();
                        let head = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover()).0;
                        let painter = ui.painter().clone();
                        paint_text_left(
                            &painter,
                            head,
                            head.left(),
                            "Category",
                            font_regular(11.5),
                            p.text_faint,
                        );
                        let share_right = head.right();
                        let files_right = share_right - 62.0;
                        let size_right = files_right - 70.0;
                        paint_text_right(
                            &painter,
                            head,
                            share_right,
                            "Share",
                            font_regular(11.5),
                            p.text_faint,
                        );
                        paint_text_right(
                            &painter,
                            head,
                            files_right,
                            "Files",
                            font_regular(11.5),
                            p.text_faint,
                        );
                        paint_text_right(
                            &painter,
                            head,
                            size_right,
                            "Size",
                            font_regular(11.5),
                            p.text_faint,
                        );
                        for (cat, size, count) in &by_cat {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(w, 33.0), Sense::hover());
                            let painter = ui.painter().clone();
                            let share = if total_bytes > 0 {
                                *size as f32 / total_bytes as f32
                            } else {
                                0.0
                            };
                            painter.rect_filled(
                                rect.shrink2(Vec2::new(0.0, 1.0)),
                                CornerRadius::same(4),
                                p.surface_alt,
                            );
                            let bar_w = (w * share.max(0.04)).min(w);
                            painter.rect_filled(
                                Rect::from_min_size(
                                    rect.min + Vec2::new(0.0, 1.0),
                                    Vec2::new(bar_w, rect.height() - 2.0),
                                ),
                                CornerRadius::same(4),
                                p.accent_soft,
                            );
                            let icon_rect = Rect::from_center_size(
                                Pos2::new(rect.left() + 16.0, rect.center().y),
                                Vec2::splat(13.0),
                            );
                            widgets::paint_icon_painter(
                                painter.clone(),
                                icon_rect,
                                category_icon(cat),
                                p.accent_text,
                            );
                            let name_galley = painter.layout_no_wrap(
                                cat.label().to_string(),
                                font_medium(13.0),
                                p.text,
                            );
                            painter.galley(
                                Pos2::new(
                                    rect.left() + 30.0,
                                    rect.center().y - name_galley.size().y / 2.0,
                                ),
                                name_galley,
                                p.text,
                            );
                            paint_text_right(
                                &painter,
                                rect,
                                size_right,
                                &format::bytes(*size),
                                font_mono_medium(12.5),
                                p.text,
                            );
                            paint_text_right(
                                &painter,
                                rect,
                                files_right,
                                &format::count(*count),
                                font_mono(12.0),
                                p.text_muted,
                            );
                            paint_text_right(
                                &painter,
                                rect,
                                share_right,
                                &format!("{:.1}%", share * 100.0),
                                font_mono(12.0),
                                p.text_muted,
                            );
                            ui.add_space(3.0);
                        }
                    });
                },
            );
            // Largest folders card
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(right_w);
                    widgets::card_frame(p).show(ui, |ui| {
                        ui.set_width(right_w - 32.0);
                        ui.horizontal(|ui| {
                            widgets::label(ui, "Largest folders", font_semibold(15.0), p.text);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                widgets::label(
                                    ui,
                                    "Click to open in Treemap",
                                    font_regular(12.0),
                                    p.text_muted,
                                );
                            });
                        });
                        ui.add_space(10.0);
                        let mut folders = scan.folders.clone();
                        folders.sort_by_key(|f| std::cmp::Reverse(f.size));
                        for f in folders.iter().take(8) {
                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 30.0),
                                Sense::click(),
                            );
                            let hovered = resp.hovered();
                            if hovered {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(4),
                                    p.surface_alt,
                                );
                            }
                            let painter = ui.painter().clone();
                            let icon_rect = Rect::from_center_size(
                                Pos2::new(rect.left() + 10.0, rect.center().y),
                                Vec2::splat(14.0),
                            );
                            widgets::paint_icon_painter(
                                painter.clone(),
                                icon_rect,
                                Icon::Folder,
                                p.accent_text,
                            );
                            let max_w = (rect.width() - 110.0).max(80.0);
                            let galley = painter.layout(
                                super::shorten(&f.path, 60),
                                font_regular(12.5),
                                if hovered {
                                    p.text
                                } else {
                                    blend(p.text_muted, p.text, 0.45)
                                },
                                max_w,
                            );
                            painter.with_clip_rect(rect).galley(
                                Pos2::new(
                                    rect.left() + 24.0,
                                    rect.center().y - galley.size().y / 2.0,
                                ),
                                galley,
                                p.text,
                            );
                            paint_text_right(
                                &painter,
                                rect,
                                rect.right(),
                                &format::bytes(f.size),
                                font_mono_medium(12.0),
                                p.text,
                            );
                            if resp.clicked() {
                                jump = Some(f.path.clone());
                            }
                            ui.add_space(2.0);
                        }
                    });
                },
            );
        });

        if let Some(path) = jump {
            self.disk_lookup.current_path = path;
            self.disk_lookup.tab = Tab::Treemap;
        }

        if !scan.errors.is_empty() {
            ui.add_space(12.0);
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(
                    ui,
                    format!(
                        "{} folders were skipped (access denied). Run Deryxen as administrator to include them.",
                        scan.errors.len()
                    ),
                    font_regular(12.5),
                    p.text_muted,
                );
            });
        }
    }

    // ------------------------------------------------------------------
    // Treemap
    // ------------------------------------------------------------------

    fn disk_lookup_treemap_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.scanning {
            scan_in_progress(ui, p);
            return;
        }
        let Some(scan) = self.disk_lookup.scan.clone() else {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(ui, "Treemap unavailable", font_semibold(14.0), p.text);
                ui.add_space(2.0);
                widgets::label(
                    ui,
                    "Run a scan first — the treemap is drawn from the last scan's folder sizes.",
                    font_regular(12.5),
                    p.text_muted,
                );
            });
            return;
        };
        let mut current = self.disk_lookup.current_path.clone();
        if current.is_empty()
            || (!scan.root.eq_ignore_ascii_case(&current)
                && !scan
                    .folders
                    .iter()
                    .any(|f| f.path.eq_ignore_ascii_case(&current)))
        {
            current = scan.root.clone();
        }

        // Breadcrumb from the scan root down to the current folder.
        let mut crumbs: Vec<(String, String)> = vec![(scan.root.clone(), scan.root.clone())];
        if current.len() > scan.root.len() {
            let rest = current[scan.root.len()..].trim_start_matches(['\\', '/']);
            let mut acc = scan.root.trim_end_matches(['\\', '/']).to_string();
            for seg in rest.split(['\\', '/']).filter(|s| !s.is_empty()) {
                acc = format!("{}\\{}", acc, seg);
                crumbs.push((seg.to_string(), acc.clone()));
            }
        }

        // Immediate children of the current folder, largest first.
        let mut items: Vec<TreeItem> = Vec::new();
        for f in &scan.folders {
            if f.parent
                .as_deref()
                .map(|x| x.eq_ignore_ascii_case(&current))
                .unwrap_or(false)
            {
                items.push((
                    f.path.clone(),
                    f.size,
                    true,
                    Some((f.file_count, f.dir_count)),
                ));
            }
        }
        for f in &scan.files {
            let parent = std::path::Path::new(&f.path)
                .parent()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            if parent.eq_ignore_ascii_case(&current) {
                items.push((f.path.clone(), f.size, false, None));
            }
        }
        items.sort_by_key(|i| std::cmp::Reverse(i.1));
        let total: u64 = items.iter().map(|i| i.1).sum();
        let dir_total = items.iter().filter(|i| i.2).count();
        const MAX_TILES: usize = 12;
        let mut shown: Vec<TreeItem> = items.iter().take(MAX_TILES).cloned().collect();
        let grouped = items.len().saturating_sub(shown.len());
        if grouped > 0 {
            let grouped_bytes: u64 = items.iter().skip(shown.len()).map(|i| i.1).sum();
            shown.push((format!("+{}", grouped), grouped_bytes, false, None));
        }

        let mut go_up = false;
        let mut navigate: Option<String> = None;
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::button_ex(
                    ui,
                    "Up",
                    Some(Icon::ArrowUp),
                    BtnKind::Secondary,
                    p,
                    crumbs.len() > 1,
                    0.0,
                )
                .clicked()
                {
                    go_up = true;
                }
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                widgets::paint_icon(ui, ir, Icon::Home, p.text_muted);
                for (i, (name, full)) in crumbs.iter().enumerate() {
                    if i > 0 {
                        widgets::label(ui, "›", font_regular(12.5), p.text_faint);
                    }
                    let last = i == crumbs.len() - 1;
                    let color = if last { p.text } else { p.text_muted };
                    let resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new(name.clone())
                                .font(font_mono(12.5))
                                .color(color),
                        )
                        .frame(false)
                        .sense(Sense::click()),
                    );
                    if resp.clicked() && !last {
                        navigate = Some(full.clone());
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::label(
                        ui,
                        format!(
                            "{} · {} folders{}",
                            format::bytes(total),
                            dir_total,
                            if grouped > 0 {
                                format!(" · {} small items grouped", grouped)
                            } else {
                                String::new()
                            }
                        ),
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
            });
            ui.add_space(10.0);

            if shown.is_empty() {
                state_block(
                    ui,
                    p,
                    Icon::FolderSearch,
                    "Nothing to map",
                    "This folder has no readable items in the scan.",
                );
                return;
            }

            let w = ui.available_width();
            let (rect, _canvas) = ui.allocate_exact_size(Vec2::new(w, 430.0), Sense::hover());
            let sizes: Vec<u64> = shown.iter().map(|i| i.1.max(1)).collect();
            let rects: Vec<Rect> = squarify(&sizes, rect.width(), rect.height())
                .iter()
                .map(|(x, y, w, h)| {
                    Rect::from_min_size(
                        Pos2::new(rect.left() + x, rect.top() + y),
                        Vec2::new(*w, *h),
                    )
                })
                .collect();
            let max_size = shown.iter().map(|i| i.1).max().unwrap_or(1).max(1) as f32;

            let hover_pos = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|pos| rect.contains(*pos));
            let hovered =
                hover_pos.and_then(|pos| rects.iter().position(|r| r.shrink(1.5).contains(pos)));
            let click_pos = ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .filter(|_| i.pointer.primary_clicked())
            });

            let painter = ui.painter();
            for (i, r) in rects.iter().enumerate() {
                let r = r.shrink(1.5);
                if r.width() < 2.0 || r.height() < 2.0 {
                    continue;
                }
                let share = shown[i].1 as f32 / total.max(1) as f32;
                let weight = (shown[i].1 as f32 / max_size).sqrt().clamp(0.0, 1.0);
                let fill = blend(p.accent_soft, p.brand_border_strong, weight * 0.85);
                let is_hover = hovered == Some(i);
                painter.rect_filled(r, CornerRadius::same(RADIUS_SM), fill);
                painter.rect_stroke(
                    r,
                    CornerRadius::same(RADIUS_SM),
                    Stroke::new(
                        if is_hover { 1.5_f32 } else { 1.0_f32 },
                        if is_hover { p.accent } else { p.border },
                    ),
                    StrokeKind::Inside,
                );
                let name = if shown[i].0.starts_with('+') {
                    format!("{} more", shown[i].0)
                } else {
                    std::path::Path::new(&shown[i].0)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| shown[i].0.clone())
                };
                let pad = 10.0;
                if r.width() > 96.0 && r.height() > 44.0 {
                    let fits = ((r.width() - pad * 2.0) / 7.0).max(4.0) as usize;
                    text_at(
                        painter,
                        Pos2::new(r.left() + pad, r.top() + pad - 2.0),
                        &shorten_str(&name, fits),
                        font_medium(13.0),
                        p.text,
                    );
                    text_at(
                        painter,
                        Pos2::new(r.left() + pad, r.top() + pad + 17.0),
                        &format!("{} · {:.1}%", format::bytes(shown[i].1), share * 100.0),
                        font_mono(11.0),
                        p.text_muted,
                    );
                } else if r.width() > 54.0 && r.height() > 20.0 {
                    let fits = ((r.width() - pad) / 7.0).max(3.0) as usize;
                    text_at(
                        painter,
                        Pos2::new(r.left() + 6.0, r.top() + 5.0),
                        &shorten_str(&name, fits),
                        font_medium(11.5),
                        p.text,
                    );
                }
                if shown[i].2 && r.width() > 30.0 && r.height() > 34.0 {
                    let ic = Rect::from_min_size(
                        Pos2::new(r.left() + pad, r.bottom() - 22.0),
                        Vec2::splat(13.0),
                    );
                    widgets::paint_icon_painter(painter.clone(), ic, Icon::Folder, p.accent_text);
                }
            }
            if let (Some(i), Some(pos)) = (hovered, click_pos) {
                if rects[i].contains(pos) && shown[i].2 && !shown[i].0.starts_with('+') {
                    navigate = Some(shown[i].0.clone());
                }
            }
            if let Some(i) = hovered {
                if let Some(pos) = hover_pos {
                    let name = if shown[i].0.starts_with('+') {
                        format!("{} small items", shown[i].0.trim_start_matches('+'))
                    } else {
                        std::path::Path::new(&shown[i].0)
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| shown[i].0.clone())
                    };
                    let area = egui::Area::new(egui::Id::new("dl_treemap_tip"))
                        .order(egui::Order::Tooltip)
                        .fixed_pos(pos + Vec2::new(14.0, 14.0))
                        .interactable(false);
                    area.show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(p.surface)
                            .stroke(Stroke::new(1.0_f32, p.border_strong))
                            .corner_radius(CornerRadius::same(RADIUS_MD))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_max_width(320.0);
                                widgets::label(ui, name.clone(), font_medium(13.0), p.text);
                                if !shown[i].0.starts_with('+') {
                                    widgets::label(
                                        ui,
                                        shorten_str(&shown[i].0, 48),
                                        font_mono(11.0),
                                        p.text_muted,
                                    );
                                }
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    let line = match shown[i].3 {
                                        Some((files, _)) => format!(
                                            "{} · {} files",
                                            format::bytes(shown[i].1),
                                            format::count(files)
                                        ),
                                        None => format::bytes(shown[i].1),
                                    };
                                    widgets::label(ui, line, font_medium(12.0), p.text);
                                    if shown[i].2 {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                widgets::label(
                                                    ui,
                                                    "Click to open",
                                                    font_regular(11.5),
                                                    p.accent_text,
                                                );
                                            },
                                        );
                                    }
                                });
                            });
                    });
                }
            }
        });

        if let Some(path) = navigate {
            self.disk_lookup.current_path = path;
        } else if go_up {
            if let Some(parent) = std::path::Path::new(&current).parent() {
                let parent = parent.to_string_lossy().to_string();
                if parent.to_lowercase().starts_with(&scan.root.to_lowercase()) {
                    self.disk_lookup.current_path = parent;
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Files
    // ------------------------------------------------------------------

    fn disk_lookup_files_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.scanning {
            scan_in_progress(ui, p);
            return;
        }
        let Some(scan) = self.disk_lookup.scan.clone() else {
            return;
        };
        let total_files = scan.total_files.max(scan.files.len() as u64);
        let mut files: Vec<FileEntry> = scan.files.clone();
        if let Some(cat) = &self.disk_lookup.files_category {
            files.retain(|f| &f.category == cat);
        }
        sort_files(&mut files, self.disk_lookup.files_sort);
        files.truncate(200);

        let mut open: Option<String> = None;
        let mut copy: Option<String> = None;
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    widgets::label(ui, "Largest files", font_semibold(15.0), p.text);
                    widgets::label(
                        ui,
                        format!(
                            "Showing {} largest of {} files",
                            files.len(),
                            format::count(total_files)
                        ),
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    egui::ComboBox::from_id_salt("dl_files_sort")
                        .selected_text(self.disk_lookup.files_sort.label())
                        .width(132.0)
                        .show_ui(ui, |ui| {
                            for s in FileSort::ALL {
                                ui.selectable_value(&mut self.disk_lookup.files_sort, s, s.label());
                            }
                        });
                    let current = self
                        .disk_lookup
                        .files_category
                        .as_ref()
                        .map(|c| c.label())
                        .unwrap_or("All categories");
                    egui::ComboBox::from_id_salt("dl_files_cat")
                        .selected_text(current)
                        .width(140.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.disk_lookup.files_category,
                                None,
                                "All categories",
                            );
                            for cat in all_categories() {
                                ui.selectable_value(
                                    &mut self.disk_lookup.files_category,
                                    Some(cat.clone()),
                                    cat.label(),
                                );
                            }
                        });
                });
            });
            ui.add_space(10.0);
            file_table_header(ui, p);
            if files.is_empty() {
                ui.add_space(12.0);
                widgets::label(
                    ui,
                    "No files match this category.",
                    font_regular(13.0),
                    p.text_muted,
                );
                return;
            }
            for (fi, f) in files.iter().enumerate() {
                let (o, c) = file_row(ui, p, f, fi);
                if o {
                    open = Some(f.path.clone());
                }
                if c {
                    copy = Some(f.path.clone());
                }
            }
        });
        if let Some(path) = open {
            open_location(&path);
        }
        if let Some(path) = copy {
            ui.ctx().copy_text(path);
            self.toast("Path copied".to_string(), Tone::Neutral);
        }
    }

    // ------------------------------------------------------------------
    // Cleanup
    // ------------------------------------------------------------------

    fn disk_lookup_cleanup_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.scanning {
            scan_in_progress(ui, p);
            return;
        }
        if self.disk_lookup.scan.is_none() {
            return;
        }
        let total_count = self.disk_lookup.cleanup.len();
        let total_bytes: u64 = self.disk_lookup.cleanup.iter().map(|c| c.size).sum();
        let selected_count = self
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
            .count();
        let selected_bytes: u64 = self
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

        let mut clear = false;
        let mut ask_confirm = false;
        let cleaning = self.disk_lookup.cleaning;
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    widgets::label(
                        ui,
                        format!(
                            "{} cleanup candidates · {}",
                            total_count,
                            format::bytes(total_bytes)
                        ),
                        font_semibold(15.0),
                        p.text,
                    );
                    widgets::label(
                        ui,
                        format!(
                            "{} selected · {}",
                            selected_count,
                            format::bytes(selected_bytes)
                        ),
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if cleaning {
                        ui.spinner();
                    } else if widgets::button_ex(
                        ui,
                        "Clean selected",
                        Some(Icon::Trash),
                        BtnKind::Danger,
                        p,
                        selected_count > 0,
                        0.0,
                    )
                    .clicked()
                    {
                        ask_confirm = true;
                    }
                    if widgets::button_ex(
                        ui,
                        "Clear selection",
                        Some(Icon::Close),
                        BtnKind::Ghost,
                        p,
                        selected_count > 0,
                        0.0,
                    )
                    .clicked()
                    {
                        clear = true;
                    }
                });
            });
        });

        if clear {
            for s in self.disk_lookup.cleanup_selected.iter_mut() {
                *s = false;
            }
        }
        if ask_confirm {
            let mut entries = Vec::new();
            for (i, c) in self.disk_lookup.cleanup.iter().enumerate() {
                if self
                    .disk_lookup
                    .cleanup_selected
                    .get(i)
                    .copied()
                    .unwrap_or(false)
                {
                    entries.push((c.path.clone(), c.size));
                }
            }
            if !entries.is_empty() {
                self.disk_lookup.confirm = Some(Confirm {
                    kind: "Cleanup".to_string(),
                    target: cleanup_target(&entries),
                    total_bytes: entries.iter().map(|(_, s)| *s).sum(),
                    entries,
                });
            }
        }

        ui.add_space(8.0);
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                widgets::paint_icon(ui, r, Icon::ShieldCheck, p.text_muted);
                widgets::label(
                    ui,
                    "Deryxen only lists items that pass its cleanup checks. Nothing is deleted until you confirm, and every path is checked again right before deletion.",
                    font_regular(12.0),
                    p.text_muted,
                );
            });
        });
        ui.add_space(8.0);

        if total_count == 0 {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(ui, "No cleanup candidates", font_semibold(14.0), p.text);
                ui.add_space(2.0);
                widgets::label(
                    ui,
                    "Nothing in this scan looks safe to clean up automatically.",
                    font_regular(12.5),
                    p.text_muted,
                );
            });
            return;
        }

        let mut toggles: Vec<(usize, bool)> = Vec::new();
        let mut copies: Option<String> = None;
        for (title, note, safe) in [
            ("Safe to remove", "temporary files and caches", true),
            (
                "Review before removing",
                "Your own files. Large or old, but Deryxen can't tell whether you still need them.",
                false,
            ),
        ] {
            let idxs: Vec<usize> = self
                .disk_lookup
                .cleanup
                .iter()
                .enumerate()
                .filter(|(_, c)| (c.risk == RiskLevel::Safe) == safe)
                .map(|(i, _)| i)
                .collect();
            if idxs.is_empty() {
                continue;
            }
            let count = idxs.len();
            let bytes: u64 = idxs.iter().map(|i| self.disk_lookup.cleanup[*i].size).sum();
            widgets::card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                    widgets::paint_icon(
                        ui,
                        r,
                        if safe {
                            Icon::ShieldCheck
                        } else {
                            Icon::CircleAlert
                        },
                        if safe { p.success } else { p.warning },
                    );
                    widgets::label(ui, title, font_semibold(13.5), p.text);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::label(
                            ui,
                            format!("{} items · {} · {}", count, format::bytes(bytes), note),
                            font_regular(12.0),
                            p.text_muted,
                        );
                    });
                });
                ui.add_space(6.0);
                for i in idxs {
                    let c = self.disk_lookup.cleanup[i].clone();
                    let selected = self
                        .disk_lookup
                        .cleanup_selected
                        .get(i)
                        .copied()
                        .unwrap_or(false);
                    let (sel, copy) = cleanup_row(ui, p, &c, selected, i);
                    if sel != selected {
                        toggles.push((i, sel));
                    }
                    if copy {
                        copies = Some(c.path.clone());
                    }
                }
            });
            ui.add_space(8.0);
        }
        for (i, sel) in toggles {
            if i < self.disk_lookup.cleanup_selected.len() {
                self.disk_lookup.cleanup_selected[i] = sel;
            }
        }
        if let Some(path) = copies {
            ui.ctx().copy_text(path);
            self.toast("Path copied".to_string(), Tone::Neutral);
        }
    }

    // ------------------------------------------------------------------
    // Duplicates
    // ------------------------------------------------------------------

    fn disk_lookup_duplicates_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.scanning {
            scan_in_progress(ui, p);
            return;
        }
        let group_count = self.disk_lookup.duplicates.len();
        let extra: usize = self
            .disk_lookup
            .duplicates
            .iter()
            .map(|g| g.paths.len().saturating_sub(1))
            .sum();
        let could_free: u64 = self
            .disk_lookup
            .duplicates
            .iter()
            .map(|g| g.size * (g.paths.len() as u64).saturating_sub(1))
            .sum();

        let mut start = false;
        let scanning = self.disk_lookup.dup_scanning;
        let has_scan = self.disk_lookup.scan.is_some();
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    widgets::label(
                        ui,
                        if group_count > 0 {
                            format!(
                                "{} duplicate groups · {} extra copies · {} could be freed",
                                group_count,
                                extra,
                                format::bytes(could_free)
                            )
                        } else {
                            "Find duplicate files".to_string()
                        },
                        font_semibold(15.0),
                        p.text,
                    );
                    widgets::label(
                        ui,
                        "Files are matched by size, then by content hash.",
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if scanning {
                        ui.spinner();
                    } else if widgets::button_ex(
                        ui,
                        "Find duplicates",
                        Some(Icon::Search),
                        BtnKind::Primary,
                        p,
                        has_scan,
                        0.0,
                    )
                    .clicked()
                    {
                        start = true;
                    }
                });
            });
        });
        if start {
            self.disk_lookup.start_duplicates();
        }
        ui.add_space(10.0);

        if self.disk_lookup.dup_scanning {
            let msg = self
                .disk_lookup
                .dup_progress
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default();
            widgets::card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    widgets::label(ui, msg, font_regular(12.5), p.text_muted);
                });
            });
            return;
        }
        if !self.disk_lookup.dup_scanned {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(ui, "No duplicate groups yet", font_semibold(14.0), p.text);
                ui.add_space(2.0);
                widgets::label(
                    ui,
                    "Click Find duplicates to compare files in this scan by size and content.",
                    font_regular(12.5),
                    p.text_muted,
                );
            });
            return;
        }
        if self.disk_lookup.duplicates.is_empty() {
            widgets::card_frame(p).show(ui, |ui| {
                widgets::label(ui, "No duplicates", font_semibold(14.0), p.text);
                ui.add_space(2.0);
                widgets::label(
                    ui,
                    "No duplicate files found in this scan.",
                    font_regular(12.5),
                    p.text_muted,
                );
            });
        }

        let mut toggles: Vec<usize> = Vec::new();
        let mut sel_changes: Vec<(usize, usize, bool)> = Vec::new();
        let mut open: Option<String> = None;
        let mut copy: Option<String> = None;
        for (gi, g) in self.disk_lookup.duplicates.clone().iter().enumerate() {
            let expanded = self
                .disk_lookup
                .dup_expanded
                .get(gi)
                .copied()
                .unwrap_or(false);
            let original = oldest_index(&g.modified);
            let name = g
                .paths
                .first()
                .and_then(|p| {
                    std::path::Path::new(p)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                })
                .unwrap_or_else(|| "Duplicate group".to_string());
            let extra_bytes = g.size * (g.paths.len() as u64).saturating_sub(1);
            widgets::card_frame(p).show(ui, |ui| {
                let w = ui.available_width();
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::click());
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(6), p.surface_hover);
                }
                let painter = ui.painter();
                let cx = rect.left() + 14.0;
                let chev =
                    Rect::from_center_size(Pos2::new(cx, rect.center().y), Vec2::splat(13.0));
                widgets::paint_icon_painter(
                    painter.clone(),
                    chev,
                    if expanded {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    p.text_muted,
                );
                let ic = Rect::from_center_size(
                    Pos2::new(cx + 24.0, rect.center().y),
                    Vec2::splat(14.0),
                );
                widgets::paint_icon_painter(painter.clone(), ic, Icon::Copy, p.accent_text);
                text_at(
                    painter,
                    Pos2::new(cx + 42.0, rect.top() + 8.0),
                    &shorten_str(&name, 46),
                    font_medium(13.0),
                    p.text,
                );
                text_at(
                    painter,
                    Pos2::new(cx + 42.0, rect.top() + 26.0),
                    &format!("{} copies · {} each", g.paths.len(), format::bytes(g.size)),
                    font_regular(11.5),
                    p.text_muted,
                );
                paint_text_right(
                    painter,
                    rect,
                    rect.right() - 12.0,
                    &format!("{} in extra copies", format::bytes(extra_bytes)),
                    font_medium(12.0),
                    p.text,
                );
                if resp.clicked() {
                    toggles.push(gi);
                }
                if expanded {
                    ui.add_space(4.0);
                    for (pi, path) in g.paths.iter().enumerate() {
                        let is_original = Some(pi) == original;
                        let selected = self
                            .disk_lookup
                            .dup_selected
                            .get(gi)
                            .and_then(|v| v.get(pi))
                            .copied()
                            .unwrap_or(false);
                        let (new_sel, o, c) = duplicate_row(ui, p, g, pi, selected, gi * 1000 + pi);
                        if !is_original && new_sel != selected {
                            sel_changes.push((gi, pi, new_sel));
                        }
                        if o {
                            open = Some(path.clone());
                        }
                        if c {
                            copy = Some(path.clone());
                        }
                    }
                }
            });
            ui.add_space(8.0);
        }
        for gi in toggles {
            if gi < self.disk_lookup.dup_expanded.len() {
                self.disk_lookup.dup_expanded[gi] = !self.disk_lookup.dup_expanded[gi];
            }
        }
        for (gi, pi, sel) in sel_changes {
            if gi < self.disk_lookup.dup_selected.len()
                && pi < self.disk_lookup.dup_selected[gi].len()
            {
                self.disk_lookup.dup_selected[gi][pi] = sel;
            }
        }
        if let Some(path) = open {
            open_location(&path);
        }
        if let Some(path) = copy {
            ui.ctx().copy_text(path);
            self.toast("Path copied".to_string(), Tone::Neutral);
        }

        if self.disk_lookup.dup_unreadable > 0 {
            widgets::card_frame(p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                    widgets::paint_icon(ui, r, Icon::CircleAlert, p.warning);
                    widgets::label(ui, "Some files unreadable", font_medium(13.0), p.text);
                    widgets::label(
                        ui,
                        format!(
                            "Couldn't read {} files. They were skipped.",
                            self.disk_lookup.dup_unreadable
                        ),
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
            });
            ui.add_space(8.0);
        }

        let mut sel_entries: Vec<(String, u64)> = Vec::new();
        let mut sel_groups = 0usize;
        for (gi, g) in self.disk_lookup.duplicates.iter().enumerate() {
            let mut any = false;
            for (pi, path) in g.paths.iter().enumerate() {
                if self
                    .disk_lookup
                    .dup_selected
                    .get(gi)
                    .and_then(|v| v.get(pi))
                    .copied()
                    .unwrap_or(false)
                {
                    sel_entries.push((path.clone(), g.size));
                    any = true;
                }
            }
            if any {
                sel_groups += 1;
            }
        }
        let sel_bytes: u64 = sel_entries.iter().map(|(_, s)| *s).sum();
        let mut clean = false;
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::label(
                    ui,
                    "Deryxen never deletes duplicates automatically. Selected copies go through the same confirmation as Cleanup.",
                    font_regular(12.0),
                    p.text_muted,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::button_ex(
                        ui,
                        "Clean selected",
                        Some(Icon::Trash),
                        BtnKind::Danger,
                        p,
                        !sel_entries.is_empty(),
                        0.0,
                    )
                    .clicked()
                    {
                        clean = true;
                    }
                    widgets::label(
                        ui,
                        format!("{} selected · {}", sel_entries.len(), format::bytes(sel_bytes)),
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
            });
        });
        if clean && !sel_entries.is_empty() {
            self.disk_lookup.confirm = Some(Confirm {
                kind: "Duplicates".to_string(),
                target: format!("Extra copies in {} groups", sel_groups),
                total_bytes: sel_bytes,
                entries: sel_entries,
            });
        }
    }

    // ------------------------------------------------------------------
    // History
    // ------------------------------------------------------------------

    fn disk_lookup_history_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.scanning {
            scan_in_progress(ui, p);
            return;
        }
        let now = chrono::Utc::now().timestamp();
        let cutoff = now - 30 * 86_400;
        let recent: Vec<&HistoryEntry> = self
            .disk_lookup
            .history
            .iter()
            .filter(|h| h.timestamp >= cutoff)
            .collect();
        let reclaimed: u64 = recent.iter().map(|h| h.freed_bytes).sum();
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                widgets::paint_icon(ui, r, Icon::CircleCheck, p.success);
                widgets::label(
                    ui,
                    format!(
                        "Reclaimed in the last 30 days: {} · {} cleanups",
                        format::bytes(reclaimed),
                        recent.len()
                    ),
                    font_semibold(13.5),
                    p.text,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::label(ui, "Newest first", font_regular(12.0), p.text_muted);
                });
            });
        });
        ui.add_space(10.0);
        if self.disk_lookup.history.is_empty() {
            state_block(
                ui,
                p,
                Icon::Clock,
                "No cleanups yet",
                "When you clean items from the Cleanup or Duplicates tab, they're recorded here.",
            );
            return;
        }

        let mut toggles: Vec<usize> = Vec::new();
        let mut last_day = String::new();
        for idx in (0..self.disk_lookup.history.len()).rev() {
            let h = self.disk_lookup.history[idx].clone();
            let day = date_word(h.timestamp);
            if day != last_day {
                widgets::label(ui, day.clone(), font_medium(12.0), p.text_muted);
                ui.add_space(4.0);
                last_day = day;
            }
            let expanded = self
                .disk_lookup
                .history_expanded
                .get(idx)
                .copied()
                .unwrap_or(false);
            let kind = if h.kind.is_empty() {
                "Cleanup".to_string()
            } else {
                h.kind.clone()
            };
            let status_tone = if h.status.starts_with("Completed") {
                (p.success_soft, p.success)
            } else if h.status.starts_with("Partly") {
                (p.warning_soft, p.warning)
            } else {
                (p.danger_soft, p.danger)
            };
            widgets::card_frame(p).show(ui, |ui| {
                let w = ui.available_width();
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 58.0), Sense::click());
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(6), p.surface_hover);
                }
                let painter = ui.painter();
                let chev = Rect::from_center_size(
                    Pos2::new(rect.left() + 14.0, rect.center().y),
                    Vec2::splat(13.0),
                );
                widgets::paint_icon_painter(
                    painter.clone(),
                    chev,
                    if expanded {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    p.text_muted,
                );
                text_at(
                    painter,
                    Pos2::new(rect.left() + 36.0, rect.top() + 10.0),
                    &time_hm(h.timestamp),
                    font_mono_medium(12.5),
                    p.text,
                );
                text_at(
                    painter,
                    Pos2::new(rect.left() + 90.0, rect.top() + 9.0),
                    &kind,
                    font_medium(13.5),
                    p.text,
                );
                let target = if h.target.is_empty() {
                    "—"
                } else {
                    h.target.as_str()
                };
                text_at(
                    painter,
                    Pos2::new(rect.left() + 90.0, rect.top() + 28.0),
                    &shorten_str(target, 66),
                    font_regular(11.5),
                    p.text_muted,
                );
                // Right side: pill, bytes, item count.
                let pill_left = paint_pill_at(
                    painter,
                    rect.right() - 12.0,
                    rect.center().y,
                    &shorten_str(&h.status, 34),
                    status_tone.0,
                    status_tone.1,
                );
                paint_text_right(
                    painter,
                    rect,
                    pill_left - 20.0,
                    &format::bytes(h.freed_bytes),
                    font_mono_medium(12.5),
                    p.text,
                );
                paint_text_right(
                    painter,
                    rect,
                    pill_left - 86.0,
                    &format!(
                        "{} {}",
                        h.items,
                        if h.items == 1 { "item" } else { "items" }
                    ),
                    font_regular(12.0),
                    p.text_muted,
                );
                if resp.clicked() {
                    toggles.push(idx);
                }
                if expanded && !h.details.is_empty() {
                    ui.add_space(4.0);
                    for d in &h.details {
                        let w = ui.available_width();
                        let (drect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
                        let dp = ui.painter();
                        let ok = d.status.starts_with("Deleted");
                        let ic = Rect::from_center_size(
                            Pos2::new(drect.left() + 14.0, drect.center().y),
                            Vec2::splat(13.0),
                        );
                        widgets::paint_icon_painter(
                            dp.clone(),
                            ic,
                            if ok { Icon::Check } else { Icon::CircleAlert },
                            if ok { p.success } else { p.warning },
                        );
                        text_at(
                            &dp.clone().with_clip_rect(drect),
                            Pos2::new(drect.left() + 30.0, drect.center().y - 8.0),
                            &shorten_str(&d.path, 84),
                            font_mono(11.5),
                            p.text,
                        );
                        let status_right = drect.right() - 96.0;
                        paint_text_right(
                            dp,
                            drect,
                            status_right,
                            &d.status,
                            font_regular(11.5),
                            if ok { p.text_muted } else { p.warning },
                        );
                        let size_text = if ok {
                            format::bytes(d.size)
                        } else {
                            "—".to_string()
                        };
                        paint_text_right(
                            dp,
                            drect,
                            drect.right() - 12.0,
                            &size_text,
                            font_mono_medium(11.5),
                            p.text,
                        );
                    }
                }
            });
            ui.add_space(8.0);
        }
        for idx in toggles {
            if idx < self.disk_lookup.history_expanded.len() {
                self.disk_lookup.history_expanded[idx] = !self.disk_lookup.history_expanded[idx];
            }
        }
    }

    // ------------------------------------------------------------------
    // Search
    // ------------------------------------------------------------------

    fn disk_lookup_search_ui(&mut self, ui: &mut Ui, p: &Palette) {
        if self.disk_lookup.scanning {
            scan_in_progress(ui, p);
            return;
        }
        let mut run = false;
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (ir, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                widgets::paint_icon(ui, ir, Icon::Search, p.text_muted);
                // The trailing controls are laid out right-to-left first so the input
                // takes exactly the space they leave and can never push them out.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::button_ex(
                        ui,
                        "Search",
                        Some(Icon::Search),
                        BtnKind::Primary,
                        p,
                        !self.disk_lookup.search_query.trim().is_empty(),
                        0.0,
                    )
                    .clicked()
                    {
                        run = true;
                    }
                    let current = self
                        .disk_lookup
                        .search_category
                        .as_ref()
                        .map(|c| c.label())
                        .unwrap_or("All categories");
                    egui::ComboBox::from_id_salt("dl_search_cat")
                        .selected_text(current)
                        .width(132.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.disk_lookup.search_category,
                                None,
                                "All categories",
                            );
                            for cat in all_categories() {
                                ui.selectable_value(
                                    &mut self.disk_lookup.search_category,
                                    Some(cat.clone()),
                                    cat.label(),
                                );
                            }
                        });
                    if !self.disk_lookup.search_query.is_empty()
                        && widgets::button_ex(
                            ui,
                            "Clear",
                            Some(Icon::Close),
                            BtnKind::Ghost,
                            p,
                            true,
                            0.0,
                        )
                        .clicked()
                    {
                        self.disk_lookup.search_query.clear();
                        self.disk_lookup.search_applied.clear();
                        self.disk_lookup.search_attempted = false;
                    }
                    let field_w = ui.available_width().max(80.0);
                    let edit = egui::TextEdit::singleline(&mut self.disk_lookup.search_query)
                        .font(font_regular(13.5))
                        .desired_width(field_w)
                        .clip_text(true)
                        .margin(Margin::symmetric(10, 8))
                        .hint_text("Search file names");
                    let resp = ui.add_sized([field_w, 34.0], edit);
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        run = true;
                    }
                });
            });
            ui.add_space(6.0);
            widgets::label(
                ui,
                "Searches the last scan's results — no rescan needed. Matches file names.",
                font_regular(12.0),
                p.text_muted,
            );
        });
        if run {
            self.disk_lookup.search_applied = self.disk_lookup.search_query.trim().to_string();
            self.disk_lookup.search_attempted = true;
        }
        ui.add_space(10.0);

        let Some(scan) = self.disk_lookup.scan.clone() else {
            state_card(
                ui,
                p,
                true,
                Icon::CircleAlert,
                "Error",
                "Search failed: the scan results are no longer available. Run the scan again.",
            );
            return;
        };
        if self.disk_lookup.search_applied.is_empty() {
            state_card(
                ui,
                p,
                true,
                Icon::Search,
                "Empty query",
                "Type a file name to search the last scan.",
            );
            return;
        }
        let query = self.disk_lookup.search_applied.clone();
        let mut results: Vec<FileEntry> = search_scan(&scan, &query).into_iter().cloned().collect();
        if let Some(cat) = &self.disk_lookup.search_category {
            results.retain(|f| &f.category == cat);
        }
        sort_files(&mut results, self.disk_lookup.search_sort);
        let total = results.len();
        results.truncate(200);
        if total == 0 {
            state_card(
                ui,
                p,
                true,
                Icon::CircleAlert,
                "No results",
                &format!(
                    "No files match \"{}\". Check the spelling or try part of the name.",
                    query
                ),
            );
            return;
        }
        let mut open: Option<String> = None;
        let mut copy: Option<String> = None;
        widgets::card_frame(p).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::label(
                    ui,
                    format!(
                        "{} files match \"{}\"",
                        format::count(total as u64),
                        shorten_str(&query, 40)
                    ),
                    font_semibold(15.0),
                    p.text,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("dl_search_sort")
                        .selected_text(self.disk_lookup.search_sort.label())
                        .width(132.0)
                        .show_ui(ui, |ui| {
                            for s in FileSort::ALL {
                                ui.selectable_value(
                                    &mut self.disk_lookup.search_sort,
                                    s,
                                    s.label(),
                                );
                            }
                        });
                });
            });
            ui.add_space(10.0);
            file_table_header(ui, p);
            for (fi, f) in results.iter().enumerate() {
                let (o, c) = file_row(ui, p, f, fi);
                if o {
                    open = Some(f.path.clone());
                }
                if c {
                    copy = Some(f.path.clone());
                }
            }
            if total > results.len() {
                ui.add_space(6.0);
                widgets::label(
                    ui,
                    format!("Showing {} of {} matches.", results.len(), total),
                    font_regular(11.5),
                    p.text_muted,
                );
            }
        });
        if let Some(path) = open {
            open_location(&path);
        }
        if let Some(path) = copy {
            ui.ctx().copy_text(path);
            self.toast("Path copied".to_string(), Tone::Neutral);
        }
    }

    // ------------------------------------------------------------------
    // Delete confirmation
    // ------------------------------------------------------------------

    fn disk_lookup_confirm_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(confirm) = self.disk_lookup.confirm.clone() else {
            return;
        };
        let mut cancel = false;
        let mut accept = false;
        let modal = egui::Modal::new(egui::Id::new("disk_lookup_confirm")).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                ui.painter()
                    .rect_filled(r, CornerRadius::same(17), p.danger_soft);
                let ic = Rect::from_center_size(r.center(), Vec2::splat(16.0));
                widgets::paint_icon_painter(ui.painter().clone(), ic, Icon::Trash, p.danger);
                ui.add_space(8.0);
                widgets::label(
                    ui,
                    format!(
                        "Delete {} {} ({})?",
                        confirm.entries.len(),
                        if confirm.entries.len() == 1 { "item" } else { "items" },
                        format::bytes(confirm.total_bytes)
                    ),
                    font_semibold(16.0),
                    p.text,
                );
            });
            ui.add_space(10.0);
            widgets::label(
                ui,
                "These items will be permanently deleted. Deryxen checks each path again before deleting and skips anything that changed or is in use. Results are added to History.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(12.0);
            egui::Frame::new()
                .fill(p.surface_alt)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    for (path, size) in confirm.entries.iter().take(6) {
                        ui.horizontal(|ui| {
                            widgets::label(ui, shorten_str(path, 46), font_mono(12.0), p.text);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                widgets::label(ui, format::bytes(*size), font_mono_medium(12.0), p.text);
                            });
                        });
                    }
                    if confirm.entries.len() > 6 {
                        widgets::label(
                            ui,
                            format!("and {} more", confirm.entries.len() - 6),
                            font_regular(11.5),
                            p.text_muted,
                        );
                    }
                });
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::button_ex(
                    ui,
                    &format!(
                        "Delete {} {}",
                        confirm.entries.len(),
                        if confirm.entries.len() == 1 { "item" } else { "items" }
                    ),
                    Some(Icon::Trash),
                    BtnKind::Danger,
                    p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    accept = true;
                }
                if widgets::button(ui, "Cancel", BtnKind::Secondary, p, true).clicked() {
                    cancel = true;
                }
            });
        });
        if modal.should_close() {
            cancel = true;
        }
        if accept {
            let paths: Vec<String> = confirm.entries.iter().map(|(p, _)| p.clone()).collect();
            self.disk_lookup.confirm = None;
            self.disk_lookup.start_delete(
                paths,
                CleanContext {
                    kind: confirm.kind.clone(),
                    target: confirm.target.clone(),
                },
            );
        } else if cancel {
            self.disk_lookup.confirm = None;
        }
    }
}

// ----------------------------------------------------------------------
// Small painting and formatting helpers
// ----------------------------------------------------------------------

fn text_at(painter: &egui::Painter, pos: Pos2, text: &str, font: FontId, color: Color32) -> Vec2 {
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    let size = galley.size();
    painter.galley(pos, galley, color);
    size
}

fn paint_text_left(
    painter: &egui::Painter,
    rect: Rect,
    x: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    painter.galley(
        Pos2::new(x, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
}

fn paint_text_right(
    painter: &egui::Painter,
    rect: Rect,
    right: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    painter.galley(
        Pos2::new(
            right - galley.size().x,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
}

fn paint_text_centered(
    painter: &egui::Painter,
    cx: f32,
    y: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    painter.galley(Pos2::new(cx - galley.size().x / 2.0, y), galley, color);
}

/// Dashed outline used by the reference empty-state blocks.
fn paint_dashed_rect(painter: &egui::Painter, rect: Rect, color: Color32) {
    let dash = 4.0_f32;
    let gap = 3.0_f32;
    let stroke = Stroke::new(1.0_f32, color);
    let mut x = rect.left();
    while x < rect.right() {
        let x1 = (x + dash).min(rect.right());
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x1, rect.top())],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(x, rect.bottom()), Pos2::new(x1, rect.bottom())],
            stroke,
        );
        x += dash + gap;
    }
    let mut y = rect.top();
    while y < rect.bottom() {
        let y1 = (y + dash).min(rect.bottom());
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.left(), y1)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(rect.right(), y), Pos2::new(rect.right(), y1)],
            stroke,
        );
        y += dash + gap;
    }
}

/// Centred, dashed empty-state block spanning the full content width.
fn state_block(ui: &mut Ui, p: &Palette, icon: Icon, title: &str, body: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 116.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), p.surface);
    paint_dashed_rect(painter, rect, p.border_strong);
    let cx = rect.center().x;
    let icon_rect = Rect::from_center_size(Pos2::new(cx, rect.top() + 34.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, icon, p.text_muted);
    paint_text_centered(
        painter,
        cx,
        rect.top() + 54.0,
        title,
        font_medium(13.5),
        p.text,
    );
    paint_text_centered(
        painter,
        cx,
        rect.top() + 76.0,
        body,
        font_regular(12.0),
        p.text_muted,
    );
}

/// Left-aligned state card sized to one column of the three-up reference row.
fn state_card(ui: &mut Ui, p: &Palette, tile: bool, icon: Icon, title: &str, body: &str) {
    let full = ui.available_width();
    let gap = 12.0;
    let w = ((full - gap * 2.0) / 3.0).max(220.0).min(full);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 86.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), p.surface);
    if tile {
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS_MD),
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );
    } else {
        paint_dashed_rect(painter, rect, p.border_strong);
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 18.0, rect.top() + 20.0),
        Vec2::splat(13.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, icon, p.text_muted);
    text_at(
        painter,
        Pos2::new(rect.left() + 32.0, rect.top() + 12.0),
        title,
        font_medium(12.5),
        p.text,
    );
    painter.with_clip_rect(rect.shrink(8.0)).galley(
        Pos2::new(rect.left() + 14.0, rect.top() + 36.0),
        painter.layout(body.to_string(), font_regular(12.0), p.text_muted, w - 28.0),
        p.text_muted,
    );
}

fn paint_pill_at(
    painter: &egui::Painter,
    right: f32,
    cy: f32,
    text: &str,
    fill: Color32,
    color: Color32,
) -> f32 {
    let galley = painter.layout_no_wrap(text.to_string(), font_medium(11.0), color);
    let w = galley.size().x + 18.0;
    let rect = Rect::from_min_size(Pos2::new(right - w, cy - 10.0), Vec2::new(w, 20.0));
    painter.rect_filled(rect, CornerRadius::same(10), fill);
    painter.galley(
        Pos2::new(rect.left() + 9.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    rect.left()
}

fn draw_check(painter: &egui::Painter, rect: Rect, on: bool, hovered: bool, p: &Palette) {
    if on {
        painter.rect_filled(rect, CornerRadius::same(4), p.accent);
        let chk = Rect::from_center_size(rect.center(), Vec2::splat(12.0));
        widgets::paint_icon_painter(painter.clone(), chk, Icon::Check, p.on_accent);
    } else {
        painter.rect_filled(
            rect,
            CornerRadius::same(4),
            if hovered {
                p.surface_hover
            } else {
                p.surface_alt
            },
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );
    }
}

fn all_categories() -> Vec<FileCategory> {
    vec![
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
    ]
}

fn category_icon(cat: &FileCategory) -> Icon {
    match cat {
        FileCategory::Videos => Icon::Monitor,
        FileCategory::Applications => Icon::Grid,
        FileCategory::Audio => Icon::Pulse,
        FileCategory::Temporary => Icon::Trash,
        FileCategory::DiskImages => Icon::Drive,
        _ => Icon::File,
    }
}

fn sort_files(files: &mut [FileEntry], sort: FileSort) {
    match sort {
        FileSort::LargestFirst => files.sort_by_key(|f| std::cmp::Reverse(f.size)),
        FileSort::SmallestFirst => files.sort_by_key(|f| f.size),
        FileSort::NameAsc => {
            files.sort_by_key(|f| f.name.to_lowercase());
        }
        FileSort::NewestFirst => files.sort_by_key(|f| std::cmp::Reverse(f.modified.unwrap_or(0))),
        FileSort::OldestFirst => files.sort_by(|a, b| {
            a.modified
                .unwrap_or(i64::MAX)
                .cmp(&b.modified.unwrap_or(i64::MAX))
        }),
    }
}

fn short_date(ts: Option<i64>) -> String {
    match ts.and_then(|t| Local.timestamp_opt(t, 0).single()) {
        Some(dt) => {
            let today = Local::now().date_naive();
            if dt.date_naive() == today {
                format!("Today, {}", dt.format("%H:%M"))
            } else {
                dt.format("%d %b %Y").to_string()
            }
        }
        None => "Date unknown".to_string(),
    }
}

fn day_word(ts: i64) -> String {
    let Some(dt) = Local.timestamp_opt(ts, 0).single() else {
        return String::new();
    };
    let today = Local::now().date_naive();
    let date = dt.date_naive();
    if date == today {
        "today".to_string()
    } else if Some(date) == today.pred_opt() {
        "yesterday".to_string()
    } else {
        dt.format("%d %b %Y").to_string()
    }
}

fn date_word(ts: i64) -> String {
    let Some(dt) = Local.timestamp_opt(ts, 0).single() else {
        return String::new();
    };
    let today = Local::now().date_naive();
    let date = dt.date_naive();
    if date == today {
        "Today".to_string()
    } else if Some(date) == today.pred_opt() {
        "Yesterday".to_string()
    } else {
        dt.format("%d %b %Y").to_string()
    }
}

fn time_hm(ts: i64) -> String {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| d.format("%H:%M").to_string())
        .unwrap_or_default()
}

fn took_label(secs: i64) -> String {
    let s = secs.max(0);
    if s >= 3600 {
        format!("{} h {} min", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{} min {} s", s / 60, s % 60)
    } else {
        format!("{} s", s)
    }
}

fn age_label(ts: i64) -> String {
    let diff = (chrono::Utc::now().timestamp() - ts).max(0);
    if diff < 60 {
        "just now".to_string()
    } else if diff < 3600 {
        format!("{} min ago", diff / 60)
    } else if diff < 86_400 {
        format!("{} h ago", diff / 3600)
    } else {
        format!("{} days ago", diff / 86_400)
    }
}

fn user_profile_dir() -> Option<PathBuf> {
    dirs::home_dir()
}

fn drive_display(d: &DriveInfo) -> String {
    let letter = d.root.chars().next().unwrap_or('?');
    if d.name.starts_with("Drive ") || d.name.is_empty() {
        format!("Local Disk ({}:)", letter)
    } else {
        format!("{} ({}:)", d.name, letter)
    }
}

fn drive_label_for(root: &str, drives: &[DriveInfo]) -> String {
    drives
        .iter()
        .find(|d| d.root.eq_ignore_ascii_case(root))
        .map(drive_display)
        .unwrap_or_else(|| root.to_string())
}

fn oldest_index(modified: &[Option<i64>]) -> Option<usize> {
    modified
        .iter()
        .enumerate()
        .filter_map(|(i, m)| m.map(|t| (i, t)))
        .min_by_key(|(_, t)| *t)
        .map(|(i, _)| i)
}

fn clean_status(res: &CleanResult) -> String {
    if res.failed == 0 {
        "Completed".to_string()
    } else if res.moved > 0 {
        let reason = res.items.iter().filter(|i| !i.removed).find_map(|i| {
            let lower = i.error.clone().unwrap_or_default().to_lowercase();
            if lower.contains("in use") || lower.contains("sharing") || lower.contains("locked") {
                Some("in use")
            } else {
                None
            }
        });
        match reason {
            Some(r) => format!("Partly completed – {} skipped ({})", res.failed, r),
            None => format!("Partly completed – {} skipped", res.failed),
        }
    } else if res.items.iter().all(|i| {
        i.error
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
            .contains("denied")
    }) {
        "Failed – access denied".to_string()
    } else {
        "Failed".to_string()
    }
}

fn cleanup_target(entries: &[(String, u64)]) -> String {
    entries
        .first()
        .and_then(|(p, _)| {
            std::path::Path::new(p)
                .parent()
                .map(|x| x.to_string_lossy().to_string())
        })
        .unwrap_or_default()
}

fn scan_in_progress(ui: &mut Ui, p: &Palette) {
    widgets::card_frame(p).show(ui, |ui| {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 240.0), Sense::hover());
        let painter = ui.painter();
        let cx = rect.center().x;
        let icon_bg = Rect::from_center_size(Pos2::new(cx, rect.top() + 74.0), Vec2::splat(38.0));
        painter.rect_filled(icon_bg, CornerRadius::same(10), p.accent_soft);
        let icon = Rect::from_center_size(icon_bg.center(), Vec2::splat(18.0));
        widgets::paint_icon_painter(painter.clone(), icon, Icon::FolderSearch, p.accent_text);
        paint_text_centered(
            painter,
            cx,
            rect.top() + 112.0,
            "Scan in progress",
            font_semibold(15.0),
            p.text,
        );
        paint_text_centered(
            painter,
            cx,
            rect.top() + 136.0,
            "Results appear when the scan finishes. Switching tabs won't restart it.",
            font_regular(12.5),
            p.text_muted,
        );
    });
}

fn stats_strip(ui: &mut Ui, p: &Palette, items: &[(&str, String, Option<String>)]) {
    widgets::card_frame(p).show(ui, |ui| {
        let total_w = ui.available_width();
        let n = items.len().max(1) as f32;
        let col_w = total_w / n;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, 84.0), Sense::hover());
        let painter = ui.painter();
        for (i, (label, value, sub)) in items.iter().enumerate() {
            let x = rect.left() + col_w * i as f32;
            if i > 0 {
                painter.line_segment(
                    [
                        Pos2::new(x, rect.top() + 14.0),
                        Pos2::new(x, rect.bottom() - 14.0),
                    ],
                    Stroke::new(1.0_f32, p.divider),
                );
            }
            let tx = x + 16.0;
            text_at(
                painter,
                Pos2::new(tx, rect.top() + 14.0),
                label,
                font_regular(12.0),
                p.text_muted,
            );
            text_at(
                painter,
                Pos2::new(tx, rect.top() + 32.0),
                value,
                font_semibold(17.0),
                p.text,
            );
            if let Some(s) = sub {
                text_at(
                    painter,
                    Pos2::new(tx, rect.top() + 60.0),
                    s,
                    font_regular(11.5),
                    p.text_muted,
                );
            }
        }
    });
}

fn tab_button(ui: &mut Ui, label: &str, icon: Icon, selected: bool, p: &Palette) -> egui::Response {
    let font = if selected {
        font_medium(13.0)
    } else {
        font_regular(13.0)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), p.text);
    let w = 12.0 + 14.0 + 7.0 + galley.size().x + 12.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
    let color = if selected {
        p.accent_text
    } else if resp.hovered() {
        p.text
    } else {
        p.text_muted
    };
    let painter = ui.painter();
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 12.0 + 7.0, rect.center().y),
        Vec2::splat(14.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, icon, color);
    let g = painter.layout_no_wrap(label.to_string(), font, color);
    painter.galley(
        Pos2::new(
            rect.left() + 12.0 + 14.0 + 7.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        color,
    );
    if selected {
        let underline = Rect::from_min_size(
            Pos2::new(rect.left() + 4.0, rect.bottom() - 2.0),
            Vec2::new(rect.width() - 8.0, 2.0),
        );
        painter.rect_filled(underline, CornerRadius::same(1), p.accent);
    }
    resp
}

fn drive_card(ui: &mut Ui, p: &Palette, d: &DriveInfo, selected: bool, w: f32) -> egui::Response {
    let h = if d.ready { 118.0 } else { 124.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let painter = ui.painter();
    let fill = if selected {
        blend(p.surface, p.accent_soft, 0.55)
    } else {
        p.surface
    };
    painter.rect_filled(rect, CornerRadius::same(RADIUS_LG), fill);
    let stroke_color = if selected {
        p.accent
    } else if resp.hovered() && d.ready {
        p.border_strong
    } else {
        p.border
    };
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_LG),
        Stroke::new(1.0_f32, stroke_color),
        StrokeKind::Inside,
    );
    let left = rect.left() + 14.0;
    let top = rect.top() + 12.0;
    let icon_rect = Rect::from_min_size(Pos2::new(left, top + 2.0), Vec2::splat(14.0));
    widgets::paint_icon_painter(
        painter.clone(),
        icon_rect,
        Icon::Drive,
        if d.ready { p.accent_text } else { p.text_muted },
    );
    text_at(
        painter,
        Pos2::new(left + 20.0, top),
        &drive_display(d),
        font_medium(13.0),
        if d.ready { p.text } else { p.text_muted },
    );
    if selected {
        let chk = Rect::from_min_size(Pos2::new(rect.right() - 26.0, top + 2.0), Vec2::splat(14.0));
        widgets::paint_icon_painter(painter.clone(), chk, Icon::CircleCheck, p.accent);
    }
    if !d.ready {
        paint_pill_at(
            painter,
            rect.right() - 12.0,
            top + 9.0,
            "Not ready",
            p.surface_alt,
            p.text_muted,
        );
        text_at(
            painter,
            Pos2::new(left, top + 30.0),
            &format!("{} · file system unknown", d.kind),
            font_regular(11.5),
            p.text_muted,
        );
        let msg = "Windows can't read this drive. Insert or reconnect it, then refresh drives.";
        let galley = painter.layout(
            msg.to_string(),
            font_regular(11.5),
            p.text_muted,
            (w - 28.0).max(80.0),
        );
        painter.galley(Pos2::new(left, top + 52.0), galley, p.text_muted);
        return resp;
    }
    text_at(
        painter,
        Pos2::new(left, top + 24.0),
        &format!("{} · {}", d.kind, d.filesystem),
        font_regular(11.5),
        p.text_muted,
    );
    // Usage bar.
    let pct = if d.total_bytes > 0 {
        (d.used_bytes as f64 / d.total_bytes as f64) as f32
    } else {
        0.0
    };
    let bar = Rect::from_min_size(
        Pos2::new(left, top + 47.0),
        Vec2::new((w - 28.0).max(40.0), 4.0),
    );
    painter.rect_filled(bar, CornerRadius::same(2), p.gauge_track);
    let fill_w = (bar.width() * pct.clamp(0.0, 1.0)).max(0.0);
    if fill_w > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(fill_w, bar.height())),
            CornerRadius::same(2),
            p.accent,
        );
    }
    let used_line = format!(
        "{} used · {} free",
        format::bytes(d.used_bytes),
        format::bytes(d.free_bytes)
    );
    text_at(
        painter,
        Pos2::new(left, top + 59.0),
        &used_line,
        font_regular(11.5),
        p.text_muted,
    );
    paint_text_right(
        painter,
        Rect::from_min_size(Pos2::new(left, top + 56.0), Vec2::new(w - 28.0, 18.0)),
        rect.right() - 14.0,
        &format!("{:.0}%", pct * 100.0),
        font_medium(12.5),
        p.text,
    );
    text_at(
        painter,
        Pos2::new(left, top + 80.0),
        &format!("{} total", format::bytes(d.total_bytes)),
        font_regular(11.5),
        p.text_faint,
    );
    resp
}

fn file_table_header(ui: &mut Ui, p: &Palette) {
    let w = ui.available_width();
    let (head, _) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
    let painter = ui.painter().clone();
    paint_text_left(
        &painter,
        head,
        head.left() + 32.0,
        "Name",
        font_regular(11.5),
        p.text_faint,
    );
    paint_text_right(
        &painter,
        head,
        head.right() - 338.0,
        "Category",
        font_regular(11.5),
        p.text_faint,
    );
    paint_text_right(
        &painter,
        head,
        head.right() - 252.0,
        "Size",
        font_regular(11.5),
        p.text_faint,
    );
    paint_text_right(
        &painter,
        head,
        head.right() - 158.0,
        "Modified",
        font_regular(11.5),
        p.text_faint,
    );
    paint_text_right(
        &painter,
        head,
        head.right() - 10.0,
        "Actions",
        font_regular(11.5),
        p.text_faint,
    );
    ui.painter().line_segment(
        [
            Pos2::new(head.left(), head.bottom()),
            Pos2::new(head.right(), head.bottom()),
        ],
        Stroke::new(1.0_f32, p.divider),
    );
}

fn file_row(ui: &mut Ui, p: &Palette, f: &FileEntry, key: usize) -> (bool, bool) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 56.0), Sense::hover());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), p.surface_alt);
    }
    let icon = Rect::from_center_size(
        Pos2::new(rect.left() + 14.0, rect.center().y),
        Vec2::splat(14.0),
    );
    widgets::paint_icon_painter(
        painter.clone(),
        icon,
        category_icon(&f.category),
        p.text_muted,
    );
    let name_x = rect.left() + 32.0;
    let name = shorten_str(&f.name, 64);
    text_at(
        painter,
        Pos2::new(name_x, rect.top() + 10.0),
        &name,
        font_medium(13.0),
        p.text,
    );
    let parent = std::path::Path::new(&f.path)
        .parent()
        .map(|x| x.to_string_lossy().to_string())
        .unwrap_or_default();
    let galley = painter.layout(
        shorten_str(&parent, 82),
        font_regular(11.0),
        p.text_muted,
        (rect.width() - 470.0).max(120.0),
    );
    painter.galley(Pos2::new(name_x, rect.top() + 29.0), galley, p.text_muted);
    paint_text_right(
        painter,
        rect,
        rect.right() - 338.0,
        f.category.label(),
        font_regular(12.5),
        p.text_muted,
    );
    paint_text_right(
        painter,
        rect,
        rect.right() - 252.0,
        &format::bytes(f.size),
        font_mono_medium(12.5),
        p.text,
    );
    paint_text_right(
        painter,
        rect,
        rect.right() - 158.0,
        &short_date(f.modified),
        font_regular(12.0),
        p.text_muted,
    );
    let open_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 86.0, rect.center().y - 12.0),
        Vec2::new(56.0, 24.0),
    );
    let copy_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 28.0, rect.center().y - 12.0),
        Vec2::splat(24.0),
    );
    let open_resp = ui.interact(open_rect, ui.id().with(("dl_open", key)), Sense::click());
    let copy_resp = ui.interact(copy_rect, ui.id().with(("dl_copy", key)), Sense::click());
    let open_color = if open_resp.hovered() {
        p.accent_text
    } else {
        p.text_muted
    };
    let oi = Rect::from_center_size(
        Pos2::new(open_rect.left() + 8.0, open_rect.center().y),
        Vec2::splat(13.0),
    );
    widgets::paint_icon_painter(painter.clone(), oi, Icon::ExternalLink, open_color);
    text_at(
        painter,
        Pos2::new(open_rect.left() + 19.0, open_rect.center().y - 8.5),
        "Open",
        font_medium(12.5),
        open_color,
    );
    let ci = Rect::from_center_size(copy_rect.center(), Vec2::splat(13.0));
    widgets::paint_icon_painter(
        painter.clone(),
        ci,
        Icon::Copy,
        if copy_resp.hovered() {
            p.accent_text
        } else {
            p.text_muted
        },
    );
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, p.divider),
    );
    (open_resp.clicked(), copy_resp.clicked())
}

fn cleanup_row(
    ui: &mut Ui,
    p: &Palette,
    c: &CleanupCandidate,
    selected: bool,
    key: usize,
) -> (bool, bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::hover());
    let painter = ui.painter();
    let mut new_sel = selected;
    let mut copy = false;
    let cb_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 6.0, rect.center().y - 9.0),
        Vec2::splat(18.0),
    );
    let cb = ui.interact(
        cb_rect.expand(4.0),
        ui.id().with(("dl_clean_cb", key)),
        Sense::click(),
    );
    draw_check(painter, cb_rect, selected, cb.hovered(), p);
    if cb.clicked() {
        new_sel = !selected;
    }
    let fi = Rect::from_center_size(
        Pos2::new(rect.left() + 44.0, rect.center().y),
        Vec2::splat(14.0),
    );
    widgets::paint_icon_painter(painter.clone(), fi, Icon::Folder, p.accent_text);
    let name_x = rect.left() + 62.0;
    let name = shorten_str(&c.name, 30);
    let name_size = text_at(
        painter,
        Pos2::new(name_x, rect.top() + 11.0),
        &name,
        font_medium(13.0),
        p.text,
    );
    text_at(
        painter,
        Pos2::new(name_x + name_size.x + 8.0, rect.top() + 12.0),
        &shorten_str(&c.category, 28),
        font_regular(11.5),
        p.text_muted,
    );
    let path_galley = painter.layout(
        shorten_str(&c.path, 72),
        font_regular(11.0),
        p.text_muted,
        (rect.width() - 260.0).max(120.0),
    );
    painter.galley(
        Pos2::new(name_x, rect.top() + 29.0),
        path_galley,
        p.text_muted,
    );
    let copy_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 96.0, rect.center().y),
        Vec2::splat(24.0),
    );
    let copy_resp = ui.interact(
        copy_rect,
        ui.id().with(("dl_clean_copy", key)),
        Sense::click(),
    );
    widgets::paint_icon_painter(
        painter.clone(),
        Rect::from_center_size(copy_rect.center(), Vec2::splat(13.0)),
        Icon::Copy,
        if copy_resp.hovered() {
            p.accent_text
        } else {
            p.text_muted
        },
    );
    if copy_resp.clicked() {
        copy = true;
    }
    paint_text_right(
        painter,
        rect,
        rect.right() - 128.0,
        &format::bytes(c.size),
        font_mono_medium(12.5),
        p.text,
    );
    let safe = c.risk == RiskLevel::Safe;
    paint_pill_at(
        painter,
        rect.right() - 8.0,
        rect.center().y,
        c.risk.label(),
        if safe { p.success_soft } else { p.warning_soft },
        if safe { p.success } else { p.warning },
    );
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, p.divider),
    );
    (new_sel, copy)
}

fn duplicate_row(
    ui: &mut Ui,
    p: &Palette,
    group: &DuplicateGroup,
    index: usize,
    selected: bool,
    key: usize,
) -> (bool, bool, bool) {
    let path = group.paths[index].as_str();
    let is_original = Some(index) == oldest_index(&group.modified);
    let modified = group.modified.get(index).copied().flatten();
    let size = group.size;
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::hover());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), p.surface_alt);
    }
    let mut new_sel = selected;
    let mut open = false;
    let mut copy = false;
    if !is_original {
        let cb_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 6.0, rect.center().y - 8.0),
            Vec2::splat(16.0),
        );
        let cb = ui.interact(
            cb_rect.expand(4.0),
            ui.id().with(("dl_dup_cb", key)),
            Sense::click(),
        );
        draw_check(painter, cb_rect, selected, cb.hovered(), p);
        if cb.clicked() {
            new_sel = !selected;
        }
    }
    let x0 = rect.left() + 34.0;
    let path_galley = painter.layout_no_wrap(shorten_str(path, 78), font_mono(11.5), p.text);
    painter.with_clip_rect(rect).galley(
        Pos2::new(x0, rect.center().y - path_galley.size().y / 2.0),
        path_galley,
        p.text,
    );
    // Tag, date, actions.
    let copy_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 26.0, rect.center().y),
        Vec2::splat(22.0),
    );
    let copy_resp = ui.interact(
        copy_rect,
        ui.id().with(("dl_dup_copy", key)),
        Sense::click(),
    );
    widgets::paint_icon_painter(
        painter.clone(),
        Rect::from_center_size(copy_rect.center(), Vec2::splat(13.0)),
        Icon::Copy,
        if copy_resp.hovered() {
            p.accent_text
        } else {
            p.text_muted
        },
    );
    if copy_resp.clicked() {
        copy = true;
    }
    let open_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 58.0, rect.center().y),
        Vec2::splat(22.0),
    );
    let open_resp = ui.interact(
        open_rect,
        ui.id().with(("dl_dup_open", key)),
        Sense::click(),
    );
    widgets::paint_icon_painter(
        painter.clone(),
        Rect::from_center_size(open_resp.rect.center(), Vec2::splat(13.0)),
        Icon::Folder,
        if open_resp.hovered() {
            p.accent_text
        } else {
            p.text_muted
        },
    );
    if open_resp.clicked() {
        open = true;
    }
    paint_text_right(
        painter,
        rect,
        rect.right() - 104.0,
        &format::bytes(size),
        font_mono_medium(12.5),
        p.text,
    );
    paint_text_right(
        painter,
        rect,
        rect.right() - 186.0,
        &short_date(modified),
        font_regular(12.0),
        p.text_muted,
    );
    if is_original {
        paint_pill_at(
            painter,
            rect.right() - 252.0,
            rect.center().y,
            "Original (oldest)",
            p.surface_alt,
            p.text_muted,
        );
    } else {
        paint_pill_at(
            painter,
            rect.right() - 252.0,
            rect.center().y,
            "Copy",
            p.accent_soft,
            p.accent_text,
        );
    }
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, p.divider),
    );
    (new_sel, open, copy)
}

fn shorten_str(s: &str, n: usize) -> String {
    super::shorten(s, n)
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

fn pick_folder(current: &str) -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let selected = current.replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if (Test-Path '{}') {{ $d.SelectedPath = '{}' }}; $d.Description = 'Choose a folder to scan'; if ($d.ShowDialog() -eq 'OK') {{ $d.SelectedPath }}",
            selected, selected
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = current;
        None
    }
}
