//! Compact Deryxen Optimizer window. It shows live physical memory and runs
//! Deryxen's existing Memory Cleaner engine with one click. The window is a
//! deferred egui viewport, so it stays functional while the main window is
//! hidden and never creates a second window or tray icon.

use crate::platform::{self, TrayCleanResult, TrayStatus};
use crate::theme::{font_bold, font_medium, font_mono_medium, font_regular, font_semibold};
use crate::worker::WorkerCmd;
use deryxen_core::format;
use deryxen_core::memory::{memory_stats, MemoryStats};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Frame, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const WINDOW_TITLE: &str = "Deryxen Optimizer";
const WINDOW_W: f32 = 420.0;
const WINDOW_H: f32 = 292.0;

// Fixed compact dark palette, independent of the main window theme.
const BG: Color32 = Color32::from_rgb(25, 26, 29);
const TITLE_BG: Color32 = Color32::from_rgb(19, 20, 23);
const PANEL: Color32 = Color32::from_rgb(35, 37, 42);
const PANEL_BORDER: Color32 = Color32::from_rgb(56, 60, 68);
const HAIRLINE: Color32 = Color32::from_rgb(46, 49, 55);
const TEXT: Color32 = Color32::from_rgb(255, 255, 255);
const MUTED: Color32 = Color32::from_rgb(176, 182, 192);
const FAINT: Color32 = Color32::from_rgb(124, 131, 142);
const USED: Color32 = Color32::from_rgb(255, 122, 84);
const AVAILABLE: Color32 = Color32::from_rgb(76, 195, 132);
const TRACK: Color32 = Color32::from_rgb(54, 58, 65);
const ACCENT: Color32 = Color32::from_rgb(47, 128, 237);
const ACCENT_HOVER: Color32 = Color32::from_rgb(76, 150, 245);
const ACCENT_DISABLED: Color32 = Color32::from_rgb(40, 70, 112);
const SUCCESS: Color32 = Color32::from_rgb(108, 214, 150);
const DANGER: Color32 = Color32::from_rgb(255, 112, 105);
const INFO: Color32 = Color32::from_rgb(130, 180, 255);

/// Stable viewport id. One id means there can never be two Optimizer windows.
pub fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("deryxen_optimizer_viewport")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoticeTone {
    Success,
    Info,
    Danger,
}

#[derive(Clone)]
struct OptimizerNotice {
    text: String,
    tone: NoticeTone,
}

struct OptimizerUiState {
    was_cleaning: bool,
    last_result_at: Option<i64>,
    notice: Option<OptimizerNotice>,
    icon: Option<egui::TextureHandle>,
    applied_on_top: Option<bool>,
    last_direct_read: Option<Instant>,
}

/// Shared state between the main app, the tray callback and the Optimizer
/// viewport callback.
pub struct OptimizerShared {
    pub status: Arc<Mutex<TrayStatus>>,
    pub clean_tx: Sender<WorkerCmd>,
    #[allow(dead_code)]
    pub worker: Arc<Mutex<Option<JoinHandle<()>>>>,
    open: AtomicBool,
    ui: Mutex<OptimizerUiState>,
}

impl OptimizerShared {
    pub fn new(
        status: Arc<Mutex<TrayStatus>>,
        clean_tx: Sender<WorkerCmd>,
        worker: Arc<Mutex<Option<JoinHandle<()>>>>,
        initially_open: bool,
    ) -> Self {
        let last_result_at = status
            .lock()
            .ok()
            .and_then(|s| s.last_clean.as_ref().map(|r| r.requested_at));
        Self {
            status,
            clean_tx,
            worker,
            open: AtomicBool::new(initially_open),
            ui: Mutex::new(OptimizerUiState {
                was_cleaning: false,
                last_result_at,
                notice: None,
                icon: None,
                applied_on_top: None,
                last_direct_read: None,
            }),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    pub fn close(&self) {
        self.open.store(false, Ordering::SeqCst);
        if let Ok(mut status) = self.status.lock() {
            status.optimizer_visible = false;
        }
    }

    /// Open (or bring to the front) the Optimizer from the tray or any thread.
    /// The native show wakes the hidden window without showing the main one.
    pub fn request_open(&self, ctx: &egui::Context) {
        self.open.store(true, Ordering::SeqCst);
        let topmost = self
            .status
            .lock()
            .map(|status| status.optimizer_always_on_top)
            .unwrap_or(false);
        if !platform::show_optimizer_window(topmost) {
            log::warn!("Optimizer window not found on first try; scheduling retry");
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                for _ in 0..20 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if platform::show_optimizer_window(topmost) {
                        ctx.request_repaint();
                        return;
                    }
                    ctx.request_repaint();
                }
                log::error!("Optimizer window could not be shown after retry");
            });
        }
        let id = viewport_id();
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
        ctx.request_repaint_of(id);
        ctx.request_repaint();
    }

    /// Viewport builder shared by the root frame and initial creation. The
    /// visible flag follows the open flag so egui sends the right command.
    pub fn builder(&self, always_on_top: bool) -> egui::ViewportBuilder {
        let level = if always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_app_id("DeryxenOptimizer")
            .with_inner_size([WINDOW_W, WINDOW_H])
            .with_min_inner_size([WINDOW_W, WINDOW_H])
            .with_max_inner_size([WINDOW_W, WINDOW_H])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(false)
            .with_visible(self.is_open())
            .with_window_level(level)
            .with_icon(Arc::new(platform::window_icon()))
    }
}

/// Draw the Optimizer window for one frame for the given viewport context.
pub fn render(ctx: &egui::Context, shared: &OptimizerShared) {
    let Ok(mut ui_state) = shared.ui.lock() else {
        return;
    };

    // Closing the compact window hides it to the tray. Alt+F4 takes the same path.
    if ctx.input(|i| i.viewport().close_requested()) {
        shared.close();
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        return;
    }

    let mut snapshot = match shared.status.lock() {
        Ok(status) => status.clone(),
        Err(_) => TrayStatus::default(),
    };

    // When the tray watcher is disabled, this window still reads real memory
    // itself once a second so the values stay live and honest.
    if !snapshot.watcher_active {
        let due = ui_state
            .last_direct_read
            .is_none_or(|last| last.elapsed() >= Duration::from_secs(1));
        if due {
            ui_state.last_direct_read = Some(Instant::now());
            let stats = memory_stats();
            if stats.total_bytes > 0 {
                snapshot.memory = stats;
                if let Ok(mut status) = shared.status.lock() {
                    status.memory = stats;
                }
            }
        }
    }

    // Track the Always-on-top setting live.
    if ui_state.applied_on_top != Some(snapshot.optimizer_always_on_top) {
        ui_state.applied_on_top = Some(snapshot.optimizer_always_on_top);
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
            if snapshot.optimizer_always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            },
        ));
    }

    // React to a finished optimization with a real before/after notice.
    if let Some(result) = snapshot.last_clean.as_ref() {
        if ui_state.last_result_at != Some(result.requested_at) {
            ui_state.last_result_at = Some(result.requested_at);
            ui_state.notice = Some(result_notice(result));
        }
    }
    if snapshot.cleaning && !ui_state.was_cleaning {
        ui_state.notice = None;
    }
    ui_state.was_cleaning = snapshot.cleaning;

    if let Ok(mut status) = shared.status.lock() {
        status.optimizer_visible = true;
    }

    let icon = title_icon(ctx, &mut ui_state);
    let state = Snapshot {
        memory: snapshot.memory,
        cleaning: snapshot.cleaning,
    };
    let mut action = CompactAction::default();

    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(BG)
                .inner_margin(Margin::same(0))
                .stroke(Stroke::new(1.0_f32, HAIRLINE)),
        )
        .show(ctx, |ui| {
            action = draw_compact_window(ui, &state, icon.as_ref(), ui_state.notice.as_ref(), ctx);
        });

    if action.minimize {
        if let Ok(mut status) = shared.status.lock() {
            status.optimizer_visible = false;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    } else if action.close {
        shared.close();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    } else if action.optimize {
        match begin_optimize(shared) {
            Ok(()) => {
                ui_state.notice = None;
            }
            Err(notice) => {
                ui_state.notice = Some(notice);
            }
        }
    }

    ctx.request_repaint_after(Duration::from_millis(if state.cleaning {
        120
    } else {
        250
    }));
}

struct Snapshot {
    memory: MemoryStats,
    cleaning: bool,
}

#[derive(Default)]
struct CompactAction {
    minimize: bool,
    close: bool,
    optimize: bool,
}

fn title_icon(ctx: &egui::Context, state: &mut OptimizerUiState) -> Option<egui::TextureHandle> {
    if let Some(icon) = &state.icon {
        return Some(icon.clone());
    }
    let (w, h, rgba) = platform::decode_rgba(include_bytes!("../assets/icon-64.png"))?;
    if w == 0 || h == 0 || rgba.len() != (w * h * 4) as usize {
        return None;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
    let texture = ctx.load_texture(
        "deryxen_optimizer_icon",
        image,
        egui::TextureOptions::LINEAR,
    );
    state.icon = Some(texture.clone());
    Some(texture)
}

fn begin_optimize(shared: &OptimizerShared) -> Result<(), OptimizerNotice> {
    let (areas, exclusions) = {
        let Ok(mut status) = shared.status.lock() else {
            return Err(notice(
                "Memory optimization could not start.",
                NoticeTone::Danger,
            ));
        };
        match platform::begin_tray_clean(&mut status) {
            Ok(values) => values,
            Err("needs administrator") => {
                return Err(notice(
                    "Administrator rights are required. Restart Deryxen as administrator.",
                    NoticeTone::Danger,
                ));
            }
            Err("no areas") => {
                return Err(notice(
                    "No memory areas are selected. Choose at least one in Memory Cleaner.",
                    NoticeTone::Danger,
                ));
            }
            Err(_) => return Ok(()),
        }
    };
    if shared
        .clean_tx
        .send(WorkerCmd::Clean {
            areas,
            exclusions,
            trigger: "Optimizer".to_string(),
        })
        .is_err()
    {
        if let Ok(mut status) = shared.status.lock() {
            status.cleaning = false;
        }
        return Err(notice(
            "Memory optimization could not start because the background worker stopped.",
            NoticeTone::Danger,
        ));
    }
    Ok(())
}

fn notice(text: impl Into<String>, tone: NoticeTone) -> OptimizerNotice {
    OptimizerNotice {
        text: text.into(),
        tone,
    }
}

fn result_notice(result: &TrayCleanResult) -> OptimizerNotice {
    if result.ok {
        if result.freed_bytes > 0 {
            notice(
                format!(
                    "Freed {}. Used memory {} to {}.",
                    format::bytes(result.freed_bytes),
                    format::bytes(result.before.used_bytes),
                    format::bytes(result.after.used_bytes)
                ),
                NoticeTone::Success,
            )
        } else {
            notice(
                format!(
                    "Run complete. Windows could not safely reclaim more memory this time ({} available).",
                    format::bytes(result.after.available_bytes)
                ),
                NoticeTone::Info,
            )
        }
    } else {
        notice(
            format!(
                "Optimization failed: {}",
                crate::screens::shorten(&result.summary, 88)
            ),
            NoticeTone::Danger,
        )
    }
}

fn draw_compact_window(
    ui: &mut Ui,
    state: &Snapshot,
    icon: Option<&egui::TextureHandle>,
    notice: Option<&OptimizerNotice>,
    ctx: &egui::Context,
) -> CompactAction {
    let mut action = CompactAction::default();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WINDOW_W, WINDOW_H));
    let painter = ui.painter().with_clip_rect(full);
    let id = ui.id();

    // ---- Title bar -----------------------------------------------------
    let title_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(WINDOW_W, 40.0));
    painter.rect_filled(title_rect, CornerRadius::same(0), TITLE_BG);
    painter.line_segment(
        [Pos2::new(0.0, 40.0), Pos2::new(WINDOW_W, 40.0)],
        Stroke::new(1.0_f32, HAIRLINE),
    );

    // App icon and title.
    let icon_rect = Rect::from_min_size(Pos2::new(14.0, 10.0), Vec2::splat(20.0));
    if let Some(texture) = icon {
        painter.image(
            texture.id(),
            icon_rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(icon_rect, CornerRadius::same(5), ACCENT);
        painter.text(
            icon_rect.center(),
            Align2::CENTER_CENTER,
            "D",
            font_bold(12.0),
            Color32::WHITE,
        );
    }
    painter.text(
        Pos2::new(42.0, 20.0),
        Align2::LEFT_CENTER,
        WINDOW_TITLE,
        font_semibold(13.5),
        TEXT,
    );

    // Drag area on the title bar (excluding the window controls).
    let drag_rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(WINDOW_W - 76.0, 40.0));
    let drag = ui.interact(drag_rect, id.with("opt_drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    // Minimize and Close controls.
    let close_rect = Rect::from_min_size(Pos2::new(WINDOW_W - 38.0, 6.0), Vec2::new(32.0, 28.0));
    let min_rect = close_rect.translate(Vec2::new(-34.0, 0.0));
    let close_resp = ui.interact(close_rect, id.with("opt_close"), Sense::click());
    let min_resp = ui.interact(min_rect, id.with("opt_min"), Sense::click());
    if close_resp.hovered() || close_resp.is_pointer_button_down_on() {
        painter.rect_filled(
            close_rect,
            CornerRadius::same(6),
            Color32::from_rgb(196, 54, 60),
        );
    } else if min_resp.hovered() || min_resp.is_pointer_button_down_on() {
        painter.rect_filled(
            min_rect,
            CornerRadius::same(6),
            Color32::from_rgb(54, 58, 66),
        );
    }
    // Minimize glyph.
    let mc = min_rect.center();
    painter.line_segment(
        [Pos2::new(mc.x - 5.0, mc.y), Pos2::new(mc.x + 5.0, mc.y)],
        Stroke::new(1.4_f32, TEXT),
    );
    // Close glyph.
    let cc = close_rect.center();
    let arm = 4.2;
    painter.line_segment(
        [
            Pos2::new(cc.x - arm, cc.y - arm),
            Pos2::new(cc.x + arm, cc.y + arm),
        ],
        Stroke::new(1.5_f32, TEXT),
    );
    painter.line_segment(
        [
            Pos2::new(cc.x - arm, cc.y + arm),
            Pos2::new(cc.x + arm, cc.y - arm),
        ],
        Stroke::new(1.5_f32, TEXT),
    );
    if close_resp.clicked() {
        action.close = true;
    } else if min_resp.clicked() {
        action.minimize = true;
    }
    let _ = close_resp.on_hover_cursor(CursorIcon::PointingHand);
    let _ = min_resp.on_hover_cursor(CursorIcon::PointingHand);

    // ---- Heading -------------------------------------------------------
    let mem = state.memory;
    let available = mem.total_bytes > 0;
    let used_pct = mem.used_percent_rounded();
    let avail_pct = mem.available_percent_rounded();
    let heading_pos = Pos2::new(22.0, 64.0);
    let heading = painter.layout_no_wrap("PHYSICAL MEMORY".to_string(), font_semibold(12.5), TEXT);
    let heading_w = heading.size().x;
    painter.galley(
        heading_pos - Vec2::new(0.0, heading.size().y / 2.0),
        heading,
        TEXT,
    );
    painter.text(
        Pos2::new(22.0 + heading_w + 7.0, 64.0),
        Align2::LEFT_CENTER,
        if available {
            format!("({})", format::bytes(mem.total_bytes))
        } else {
            "(Unavailable)".to_string()
        },
        font_regular(12.5),
        MUTED,
    );

    // ---- Memory panel --------------------------------------------------
    let panel = Rect::from_min_max(Pos2::new(18.0, 84.0), Pos2::new(WINDOW_W - 18.0, 198.0));
    painter.rect_filled(panel, CornerRadius::same(10), PANEL);
    painter.rect_stroke(
        panel,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, PANEL_BORDER),
        StrokeKind::Inside,
    );

    // Utilization bar: fixed split into used (red/orange) and available (green).
    let bar = Rect::from_min_max(
        Pos2::new(panel.left() + 16.0, panel.top() + 16.0),
        Pos2::new(panel.right() - 16.0, panel.top() + 16.0 + 18.0),
    );
    let bar_radius = CornerRadius::same(6);
    if available {
        let frac = (mem.used_percent / 100.0).clamp(0.0, 1.0);
        let gap = 3.0_f32;
        let used_w = (bar.width() * frac).clamp(0.0, bar.width());
        let show_used = used_pct > 0 && used_w > 1.0;
        let show_avail = avail_pct > 0;
        if !show_used && !show_avail {
            painter.rect_filled(bar, bar_radius, TRACK);
        } else if !show_used {
            painter.rect_filled(bar, bar_radius, AVAILABLE);
        } else if !show_avail {
            painter.rect_filled(bar, bar_radius, USED);
        } else {
            let mut used_w = used_w.max(2.0).min(bar.width());
            let avail_left = bar.left() + used_w + gap;
            let has_avail = avail_left < bar.right();
            if !has_avail {
                used_w = bar.width();
            } else {
                let avail_bar = Rect::from_min_max(
                    Pos2::new(avail_left, bar.top()),
                    Pos2::new(bar.right(), bar.bottom()),
                );
                painter.rect_filled(avail_bar, bar_radius, AVAILABLE);
            }
            let used_bar =
                Rect::from_min_max(bar.min, Pos2::new(bar.left() + used_w, bar.bottom()));
            painter.rect_filled(used_bar, bar_radius, USED);
        }
    } else {
        painter.rect_filled(bar, bar_radius, TRACK);
    }

    // Used row.
    let row1_y = panel.top() + 60.0;
    let row2_y = panel.top() + 88.0;
    let dot_x = panel.left() + 22.0;
    let label_x = dot_x + 12.0;
    let value_x = panel.right() - 16.0;
    painter.circle_filled(Pos2::new(dot_x, row1_y), 4.0, USED);
    painter.text(
        Pos2::new(label_x, row1_y),
        Align2::LEFT_CENTER,
        "Used",
        font_medium(13.0),
        MUTED,
    );
    painter.text(
        Pos2::new(value_x, row1_y),
        Align2::RIGHT_CENTER,
        if available {
            format!("{} ({}%)", format::bytes(mem.used_bytes), used_pct)
        } else {
            "Unavailable".to_string()
        },
        font_mono_medium(13.5),
        if available { TEXT } else { FAINT },
    );

    // Available row.
    painter.circle_filled(Pos2::new(dot_x, row2_y), 4.0, AVAILABLE);
    painter.text(
        Pos2::new(label_x, row2_y),
        Align2::LEFT_CENTER,
        "Available",
        font_medium(13.0),
        MUTED,
    );
    painter.text(
        Pos2::new(value_x, row2_y),
        Align2::RIGHT_CENTER,
        if available {
            format!("{} ({}%)", format::bytes(mem.available_bytes), avail_pct)
        } else {
            "Unavailable".to_string()
        },
        font_mono_medium(13.5),
        if available { TEXT } else { FAINT },
    );

    // ---- Optimize button ----------------------------------------------
    let button = Rect::from_min_max(Pos2::new(18.0, 212.0), Pos2::new(WINDOW_W - 18.0, 254.0));
    let enabled = !state.cleaning;
    let button_resp = ui.interact(button, id.with("opt_optimize"), Sense::click());
    let hovered = enabled && button_resp.hovered();
    let pressed = enabled && button_resp.is_pointer_button_down_on();
    let fill = if !enabled {
        ACCENT_DISABLED
    } else if hovered || pressed {
        ACCENT_HOVER
    } else {
        ACCENT
    };
    painter.rect_filled(button, CornerRadius::same(8), fill);
    if state.cleaning {
        let center = Pos2::new(button.center().x - 52.0, button.center().y);
        let t = ctx.input(|i| i.time) as f32;
        let start = (t * 4.2) % std::f32::consts::TAU;
        let radius = 7.5_f32;
        let steps = 18;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = start + (i as f32 / steps as f32) * (std::f32::consts::TAU * 0.72);
            pts.push(Pos2::new(
                center.x + radius * a.cos(),
                center.y + radius * a.sin(),
            ));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(2.2_f32, Color32::WHITE)));
        painter.text(
            Pos2::new(button.center().x + 4.0, button.center().y),
            Align2::CENTER_CENTER,
            "Optimizing…",
            font_semibold(14.0),
            Color32::from_rgb(222, 232, 246),
        );
    } else {
        painter.text(
            button.center(),
            Align2::CENTER_CENTER,
            "Optimize",
            font_semibold(14.5),
            Color32::WHITE,
        );
    }
    if enabled {
        if button_resp.clicked() {
            action.optimize = true;
        }
        let _ = button_resp.on_hover_cursor(CursorIcon::PointingHand);
    }

    // ---- Status / notification line ------------------------------------
    let status_y = 274.0;
    if state.cleaning {
        painter.text(
            Pos2::new(20.0, status_y),
            Align2::LEFT_CENTER,
            "Releasing cached memory with Windows memory APIs…",
            font_regular(12.0),
            MUTED,
        );
    } else if let Some(n) = notice {
        let color = match n.tone {
            NoticeTone::Success => SUCCESS,
            NoticeTone::Info => INFO,
            NoticeTone::Danger => DANGER,
        };
        painter.circle_filled(Pos2::new(24.0, status_y), 3.5, color);
        let galley = painter.layout(n.text.clone(), font_medium(12.0), color, WINDOW_W - 58.0);
        painter.galley(
            Pos2::new(34.0, status_y - galley.size().y / 2.0),
            galley,
            color,
        );
    } else {
        painter.text(
            Pos2::new(20.0, status_y),
            Align2::LEFT_CENTER,
            "Uses Deryxen's Memory Cleaner. It never closes apps.",
            font_regular(11.5),
            FAINT,
        );
    }

    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(ok: bool, freed: u64) -> TrayCleanResult {
        let before = MemoryStats {
            total_bytes: 8 * 1024 * 1024 * 1024,
            available_bytes: 2 * 1024 * 1024 * 1024,
            used_bytes: 6 * 1024 * 1024 * 1024,
            used_percent: 75.0,
            ..Default::default()
        };
        let after = MemoryStats {
            total_bytes: before.total_bytes,
            available_bytes: before.available_bytes + freed,
            used_bytes: before.used_bytes - freed,
            used_percent: 0.0,
            ..Default::default()
        };
        TrayCleanResult {
            requested_at: 1,
            ok,
            freed_bytes: freed,
            before,
            after,
            summary: "Summary".to_string(),
            trigger: "Optimizer".to_string(),
            areas_ok: 2,
            areas_total: 2,
        }
    }

    #[test]
    fn result_notices_are_honest_about_real_values() {
        let freed = result_notice(&report(true, 512 * 1024 * 1024));
        assert_eq!(freed.tone, NoticeTone::Success);
        assert!(freed.text.contains("Freed 512 MB"));
        assert!(freed.text.contains("GB"));

        let none = result_notice(&report(true, 0));
        assert_eq!(none.tone, NoticeTone::Info);
        assert!(none.text.contains("could not safely reclaim"));

        let failed = result_notice(&report(false, 0));
        assert_eq!(failed.tone, NoticeTone::Danger);
        assert!(failed.text.contains("Optimization failed"));
    }

    #[test]
    fn viewport_id_is_stable() {
        assert_eq!(viewport_id(), viewport_id());
    }

    #[test]
    fn watcher_open_reuses_one_optimizer_and_close_hides_it() {
        let status = Arc::new(Mutex::new(crate::platform::TrayStatus {
            optimizer_always_on_top: true,
            ..Default::default()
        }));
        let (tx, _rx) = std::sync::mpsc::channel();
        let shared = OptimizerShared::new(status.clone(), tx, Arc::new(Mutex::new(None)), false);
        let ctx = egui::Context::default();
        assert!(!shared.is_open());
        // Repeated watcher clicks only set the same shared open state; they do
        // not create another window.
        shared.request_open(&ctx);
        shared.request_open(&ctx);
        assert!(shared.is_open());
        shared.close();
        assert!(!shared.is_open());
        assert!(!status.lock().unwrap().optimizer_visible);
    }

    /// Visual check helper. Renders the real Optimizer UI with egui into a
    /// software-rasterized PNG, for inspecting layout on machines without a
    /// display. Run with DERYXEN_OPTIMIZER_SNAPSHOT=<path> and --ignored.
    #[test]
    #[ignore]
    #[allow(clippy::chunks_exact_to_as_chunks, clippy::needless_range_loop)]
    fn snapshot_optimizer_ui() {
        use crate::platform::TrayStatus;
        use eframe::egui::epaint::{ClippedPrimitive, ImageData, Primitive};
        use eframe::egui::{ColorImage, TextureId};
        use std::collections::HashMap;

        let Ok(path) = std::env::var("DERYXEN_OPTIMIZER_SNAPSHOT") else {
            return;
        };
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let stats = memory_stats();
        let status = Arc::new(Mutex::new(TrayStatus {
            memory: stats,
            watcher_active: true,
            elevated: true,
            ..Default::default()
        }));
        let (tx, _rx) = std::sync::mpsc::channel();
        let shared = OptimizerShared::new(status.clone(), tx, Arc::new(Mutex::new(None)), true);
        // Snapshot modes: success notice (default), cleaning, or unavailable.
        let mode = std::env::var("DERYXEN_OPTIMIZER_SNAPSHOT_MODE").unwrap_or_default();
        if let Ok(mut s) = status.lock() {
            match mode.as_str() {
                "cleaning" => s.cleaning = true,
                "unavailable" => {
                    s.memory = MemoryStats::default();
                    s.watcher_active = true;
                }
                "high" => {
                    let total = 8 * 1024 * 1024 * 1024u64;
                    let used = total * 69 / 100;
                    s.memory = MemoryStats {
                        total_bytes: total,
                        used_bytes: used,
                        available_bytes: total - used,
                        used_percent: 69.0,
                        ..Default::default()
                    };
                }
                "idle" => {}
                _ => s.last_clean = Some(report(true, 512 * 1024 * 1024)),
            }
        }
        let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
        let mut primitives: Vec<ClippedPrimitive> = Vec::new();
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(WINDOW_W, WINDOW_H),
                )),
                ..Default::default()
            };
            let out = ctx.run(raw, |octx| {
                render(octx, &shared);
            });
            for (id, delta) in &out.textures_delta.set {
                let image = match &delta.image {
                    ImageData::Color(image) => (**image).clone(),
                    ImageData::Font(font) => ColorImage {
                        size: font.size,
                        pixels: font.srgba_pixels(None).collect(),
                    },
                };
                textures.insert(*id, image);
            }
            primitives = ctx.tessellate(out.shapes, 1.0);
        }

        let width = WINDOW_W as usize;
        let height = WINDOW_H as usize;
        let mut fb = vec![[25.0f32, 26.0, 29.0]; width * height];
        let edge = |a: Pos2, b: Pos2, c: Pos2| -> f32 {
            (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
        };
        for cp in &primitives {
            let Primitive::Mesh(mesh) = &cp.primitive else {
                continue;
            };
            let Some(tex) = textures.get(&mesh.texture_id) else {
                continue;
            };
            let tw = tex.size[0] as f32;
            let th = tex.size[1] as f32;
            let clip = cp.clip_rect;
            for tri in mesh.indices.chunks_exact(3) {
                let v = [
                    mesh.vertices[tri[0] as usize],
                    mesh.vertices[tri[1] as usize],
                    mesh.vertices[tri[2] as usize],
                ];
                let area = edge(v[0].pos, v[1].pos, v[2].pos);
                if area.abs() < 1e-6 {
                    continue;
                }
                let min_x = v.iter().map(|p| p.pos.x).fold(f32::MAX, f32::min).floor() as i32;
                let max_x = v.iter().map(|p| p.pos.x).fold(f32::MIN, f32::max).ceil() as i32;
                let min_y = v.iter().map(|p| p.pos.y).fold(f32::MAX, f32::min).floor() as i32;
                let max_y = v.iter().map(|p| p.pos.y).fold(f32::MIN, f32::max).ceil() as i32;
                for y in min_y.max(0)..=max_y.min(height as i32 - 1) {
                    for x in min_x.max(0)..=max_x.min(width as i32 - 1) {
                        let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                        if !clip.contains(p) {
                            continue;
                        }
                        let w0 = edge(v[1].pos, v[2].pos, p) / area;
                        let w1 = edge(v[2].pos, v[0].pos, p) / area;
                        let w2 = edge(v[0].pos, v[1].pos, p) / area;
                        if w0 < -0.001 || w1 < -0.001 || w2 < -0.001 {
                            continue;
                        }
                        let u =
                            (w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x).clamp(0.0, 0.9999);
                        let vv =
                            (w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y).clamp(0.0, 0.9999);
                        let texel =
                            tex.pixels[((vv * th) as usize) * tex.size[0] + (u * tw) as usize];
                        let mut chan = [0.0f32; 4];
                        let cols = [v[0].color, v[1].color, v[2].color];
                        let ws = [w0, w1, w2];
                        for i in 0..4 {
                            let c = match i {
                                0 => cols
                                    .iter()
                                    .zip(ws)
                                    .map(|(c, w)| c.r() as f32 * w)
                                    .sum::<f32>(),
                                1 => cols
                                    .iter()
                                    .zip(ws)
                                    .map(|(c, w)| c.g() as f32 * w)
                                    .sum::<f32>(),
                                2 => cols
                                    .iter()
                                    .zip(ws)
                                    .map(|(c, w)| c.b() as f32 * w)
                                    .sum::<f32>(),
                                _ => cols
                                    .iter()
                                    .zip(ws)
                                    .map(|(c, w)| c.a() as f32 * w)
                                    .sum::<f32>(),
                            };
                            let t = match i {
                                0 => texel.r() as f32,
                                1 => texel.g() as f32,
                                2 => texel.b() as f32,
                                _ => texel.a() as f32,
                            };
                            chan[i] = c / 255.0 * t / 255.0;
                        }
                        let dst = &mut fb[y as usize * width + x as usize];
                        let inv = 1.0 - chan[3];
                        dst[0] = chan[0] * 255.0 + dst[0] * inv;
                        dst[1] = chan[1] * 255.0 + dst[1] * inv;
                        dst[2] = chan[2] * 255.0 + dst[2] * inv;
                    }
                }
            }
        }
        let raw: Vec<u8> = fb
            .iter()
            .flat_map(|p| {
                [
                    p[0].round().clamp(0.0, 255.0) as u8,
                    p[1].round().clamp(0.0, 255.0) as u8,
                    p[2].round().clamp(0.0, 255.0) as u8,
                    255,
                ]
            })
            .collect();
        let img = image::RgbaImage::from_raw(width as u32, height as u32, raw).unwrap();
        let big = image::imageops::resize(&img, 1260, 876, image::imageops::FilterType::Lanczos3);
        big.save(&path).unwrap();
    }
}
