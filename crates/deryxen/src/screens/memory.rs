//! Memory Cleaner screen: live memory, header popovers (automatic
//! optimization, memory areas, process exclusions) and cleanup history,
//! painted to the Deryxen design reference.

use crate::app::{DeryxenApp, Screen, CLEAN_HISTORY_PAGE};
use crate::platform;
use crate::theme::*;
use crate::widgets::{self, Icon};
use deryxen_core::format;
use deryxen_core::history::CleanEventRow;
use deryxen_core::memory::{CleanArea, MemoryStats};
use deryxen_core::settings::CleanAreas;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontId, Id, Key, Layout, Margin, Order,
    Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use std::sync::Arc;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Colour tokens
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct ToneColors {
    bg: Color32,
    bd: Color32,
    icon: Color32,
    text: Color32,
}

#[derive(Clone, Copy)]
struct CleanColors {
    success: ToneColors,
    warning: ToneColors,
    info: ToneColors,
    danger: ToneColors,
    neutral: ToneColors,
    cell_sel_bg: Color32,
    cell_sel_bd: Color32,
    done_text: Color32,
    control_border: Color32,
    chip_text: Color32,
    info_icon: Color32,
    muted_icon: Color32,
    secondary_icon: Color32,
}

impl CleanColors {
    fn new(p: &Palette) -> Self {
        if p.is_dark {
            Self {
                success: ToneColors {
                    bg: Color32::from_rgb(14, 36, 25),
                    bd: Color32::from_rgb(20, 53, 36),
                    icon: Color32::from_rgb(95, 207, 140),
                    text: Color32::from_rgb(139, 222, 172),
                },
                warning: ToneColors {
                    bg: Color32::from_rgb(42, 32, 11),
                    bd: Color32::from_rgb(61, 46, 16),
                    icon: Color32::from_rgb(229, 169, 58),
                    text: Color32::from_rgb(240, 196, 111),
                },
                info: ToneColors {
                    bg: Color32::from_rgb(15, 27, 46),
                    bd: Color32::from_rgb(26, 45, 74),
                    icon: Color32::from_rgb(107, 159, 240),
                    text: Color32::from_rgb(157, 192, 246),
                },
                danger: ToneColors {
                    bg: p.danger_soft,
                    bd: widgets::blend(p.danger_soft, p.danger, 0.14),
                    icon: Color32::from_rgb(240, 106, 106),
                    text: Color32::from_rgb(245, 154, 154),
                },
                neutral: ToneColors {
                    bg: p.surface_alt,
                    bd: p.border_strong,
                    icon: Color32::from_rgb(133, 141, 149),
                    text: Color32::from_rgb(163, 170, 177),
                },
                cell_sel_bg: Color32::from_rgb(6, 24, 29),
                cell_sel_bd: Color32::from_rgb(14, 53, 64),
                done_text: Color32::from_rgb(139, 222, 172),
                control_border: Color32::from_rgb(92, 100, 108),
                chip_text: Color32::from_rgb(226, 229, 232),
                info_icon: Color32::from_rgb(107, 159, 240),
                muted_icon: Color32::from_rgb(133, 141, 149),
                secondary_icon: Color32::from_rgb(197, 202, 208),
            }
        } else {
            let tone = |bg: Color32, solid: Color32| ToneColors {
                bg,
                bd: widgets::blend(bg, solid, 0.18),
                icon: solid,
                text: solid,
            };
            Self {
                success: tone(p.success_soft, p.success),
                warning: tone(p.warning_soft, p.warning),
                info: tone(p.info_soft, p.info),
                danger: tone(p.danger_soft, p.danger),
                neutral: ToneColors {
                    bg: p.surface_alt,
                    bd: p.border_strong,
                    icon: p.text_muted,
                    text: p.text_muted,
                },
                cell_sel_bg: p.accent_soft,
                cell_sel_bd: p.brand_border,
                done_text: p.success,
                control_border: p.border_strong,
                chip_text: p.text,
                info_icon: p.info,
                muted_icon: p.text_faint,
                secondary_icon: p.text_muted,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PillTone {
    Success,
    Warning,
    Info,
    Danger,
}

impl CleanColors {
    fn tone(self, tone: PillTone) -> ToneColors {
        match tone {
            PillTone::Success => self.success,
            PillTone::Warning => self.warning,
            PillTone::Info => self.info,
            PillTone::Danger => self.danger,
        }
    }
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

fn t_line(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    line_h: f32,
    tracking: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = tracking;
        section.format.line_height = Some(line_h);
    }
    painter.layout_job(job)
}

fn t_wrap(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
    line_h: f32,
    tracking: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, max_w.max(1.0));
    for section in &mut job.sections {
        section.format.extra_letter_spacing = tracking;
        section.format.line_height = Some(line_h);
    }
    painter.layout_job(job)
}

fn t_ellipsis(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
    line_h: f32,
    tracking: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = tracking;
        section.format.line_height = Some(line_h);
    }
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(1.0),
        max_rows: 1,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

fn paint_centered(painter: &Painter, center_x: f32, y: f32, g: Arc<egui::Galley>, color: Color32) {
    painter.galley(Pos2::new(center_x - g.size().x / 2.0, y), g, color);
}

fn display_trigger(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "—".to_string();
    }
    let lower = trimmed.to_lowercase();
    if lower == "memory cleaner" || lower == "overview" || lower == "manual" {
        "Manual".to_string()
    } else if lower.starts_with("auto")
        || lower.starts_with("automatic")
        || lower.starts_with("scheduled")
    {
        "Automatic".to_string()
    } else {
        trimmed.to_string()
    }
}

fn arrow_pair(before: u64, after: u64) -> String {
    format!("{} → {}", format::bytes(before), format::bytes(after))
}

fn bytes_trim(value: u64) -> String {
    let s = format::bytes(value);
    if let Some((num, unit)) = s.rsplit_once(' ') {
        let n = num.strip_suffix(".0").unwrap_or(num);
        format!("{n} {unit}")
    } else {
        s
    }
}

// ---------------------------------------------------------------------------
// Shared controls
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct PillSpec {
    text: String,
    tone: PillTone,
    icon: Icon,
}

fn pill_width(painter: &Painter, c: CleanColors, spec: &PillSpec) -> f32 {
    let col = c.tone(spec.tone);
    let g = t_line(painter, &spec.text, font_medium(12.0), col.text, 16.0, 0.0);
    38.0 + g.size().x
}

fn paint_pill(painter: &Painter, c: CleanColors, rect: Rect, spec: &PillSpec) {
    let col = c.tone(spec.tone);
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    painter.rect_filled(rect, radius, col.bg);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, col.bd),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 16.0, rect.center().y),
        Vec2::splat(12.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, spec.icon, col.icon);
    let g = t_line(painter, &spec.text, font_medium(12.0), col.text, 16.0, 0.0);
    painter.galley(
        Pos2::new(rect.left() + 28.0, rect.center().y - g.size().y / 2.0),
        g,
        col.text,
    );
}

fn interactive(ui: &Ui, rect: Rect, id: Id, enabled: bool) -> (egui::Response, bool) {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let activated = enabled
        && (response.clicked()
            || (response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space))));
    if activated {
        response.request_focus();
    }
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    (response, activated)
}

fn anim_bool(ctx: &egui::Context, id: Id, on: bool) -> f32 {
    if platform::animations_enabled() {
        ctx.animate_bool_with_time(id, on, MOTION_STANDARD)
    } else if on {
        1.0
    } else {
        0.0
    }
}

fn focus_ring(painter: &Painter, rect: Rect, p: &Palette, radius: u8) {
    painter.rect_stroke(
        rect.expand(1.5),
        CornerRadius::same(radius + 1),
        Stroke::new(1.5_f32, alpha(p.accent, 200)),
        StrokeKind::Outside,
    );
}

/// Secondary button with a 14 px leading icon and 14/20 medium label.
#[allow(clippy::too_many_arguments)]
fn paint_secondary_button(
    ui: &Ui,
    rect: Rect,
    painter: &Painter,
    p: &Palette,
    c: CleanColors,
    text: &str,
    icon: Icon,
    hovered: bool,
    pressed: bool,
    focused: bool,
    enabled: bool,
) {
    let radius = CornerRadius::same(RADIUS_SM);
    let fill = if !enabled {
        alpha(p.surface_alt, 128)
    } else if pressed {
        p.surface_strong
    } else if hovered {
        p.surface_hover
    } else {
        p.surface_alt
    };
    let border = if enabled {
        p.border_strong
    } else {
        alpha(p.border_strong, 128)
    };
    let text_color = if enabled { p.text } else { alpha(p.text, 128) };
    let icon_color = if enabled {
        c.secondary_icon
    } else {
        alpha(c.secondary_icon, 128)
    };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let body = rect.translate(Vec2::new(0.0, if pressed { 0.5 } else { 0.0 }));
    let g = t_line(painter, text, font_medium(14.0), text_color, 20.0, 0.0);
    let content_w = 14.0 + 8.0 + g.size().x;
    let start_x = body.center().x - content_w / 2.0;
    let icon_rect =
        Rect::from_min_size(Pos2::new(start_x, body.center().y - 7.0), Vec2::splat(14.0));
    widgets::paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, icon_color);
    painter.galley(
        Pos2::new(start_x + 22.0, body.center().y - g.size().y / 2.0),
        g,
        text_color,
    );
    if focused && enabled {
        focus_ring(painter, rect, p, RADIUS_SM);
    }
    let _ = ui;
}

fn icon_button_metrics(painter: &Painter, text: &str, color: Color32, pad: f32) -> (f32, f32) {
    let g = t_line(painter, text, font_medium(14.0), color, 20.0, 0.0);
    let w = 2.0 + 2.0 * pad + 14.0 + 8.0 + g.size().x;
    (w, g.size().x)
}

// ---------------------------------------------------------------------------
// Page state snapshot
// ---------------------------------------------------------------------------

struct PageState<'a> {
    p: &'a Palette,
    c: CleanColors,
    mem: MemoryStats,
    elevated: bool,
    cleaning: bool,
    areas: CleanAreas,
    auto_optimize: bool,
    run_on_low_priority: bool,
    notifications: bool,
    exclusions: Vec<String>,
    new_exclusion: String,
    events: Vec<CleanEventRow>,
    event_count: i64,
    history_page: u32,
    popover: u8,
    focus_popover_input: bool,
    settings_changed: bool,
    add_clicked: bool,
    remove_exclusion: Option<usize>,
    request_clean: bool,
    restart_elevated: bool,
    history_page_target: Option<u32>,
}

fn toggle_area(areas: &mut CleanAreas, area: CleanArea) {
    match area {
        CleanArea::CombinedPageList => areas.combined_page_list = !areas.combined_page_list,
        CleanArea::ModifiedPageList => areas.modified_page_list = !areas.modified_page_list,
        CleanArea::ProcessesWorkingSet => {
            areas.processes_working_set = !areas.processes_working_set
        }
        CleanArea::SystemWorkingSet => areas.system_working_set = !areas.system_working_set,
        CleanArea::StandbyList => areas.standby_list = !areas.standby_list,
        CleanArea::StandbyListLowPriority => {
            areas.standby_list_low_priority = !areas.standby_list_low_priority
        }
    }
}

fn risk_spec(area: CleanArea) -> PillSpec {
    let (tone, icon) = match area.risk() {
        "Safe" | "Gentle" => (PillTone::Success, Icon::ShieldCheck),
        "Moderate" => (PillTone::Info, Icon::CircleAlert),
        _ => (PillTone::Warning, Icon::Zap),
    };
    PillSpec {
        text: area.risk().to_string(),
        tone,
        icon,
    }
}

fn paint_panel_header(
    painter: &Painter,
    p: &Palette,
    rect: Rect,
    icon: Icon,
    title: &str,
    subtitle: &str,
    caption: Option<&str>,
) {
    let icon_rect =
        Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 10.0), Vec2::splat(16.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, icon, p.text_faint);
    let caption_g = caption.map(|c| {
        let g = t_line(painter, c, font_regular(12.0), p.text_faint, 16.0, 0.0);
        let w = g.size().x;
        painter.galley(
            Pos2::new(rect.right() - w, rect.top() + 10.0),
            g.clone(),
            p.text_faint,
        );
        w
    });
    let caption_extra = caption_g.map(|w| w + 12.0).unwrap_or(0.0);
    let text_w = (rect.width() - 28.0 - caption_extra).max(40.0);
    let title_g = t_ellipsis(
        painter,
        title,
        font_semibold(15.0),
        p.text,
        text_w,
        20.0,
        -0.075,
    );
    painter.galley(Pos2::new(rect.left() + 28.0, rect.top()), title_g, p.text);
    let sub_g = t_ellipsis(
        painter,
        subtitle,
        font_regular(12.0),
        p.text_muted,
        text_w,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(rect.left() + 28.0, rect.top() + 20.0),
        sub_g,
        p.text_muted,
    );
}

// ---------------------------------------------------------------------------
// Page header and admin banner
// ---------------------------------------------------------------------------

const POPOVER_EXCLUSIONS: u8 = 1;
const POPOVER_SETTINGS: u8 = 2;
const POPOVER_AREAS: u8 = 3;

struct PageHeaderLayout {
    height: f32,
    subtitle: Arc<egui::Galley>,
    subtitle_pos: Pos2,
    button_rects: [Rect; 4],
    optimize_text: &'static str,
}

fn layout_page_header(
    painter: &Painter,
    p: &Palette,
    width: f32,
    cleaning: bool,
) -> PageHeaderLayout {
    let items = [
        ("Process exclusions", Icon::Shield),
        ("Memory Settings", Icon::Activity),
        ("Memory areas", Icon::Gear),
    ];
    let optimize_text = if cleaning {
        "Optimizing…"
    } else {
        "Optimize now"
    };
    let widths: [f32; 3] = [
        icon_button_metrics(painter, items[0].0, p.text, 16.0).0,
        icon_button_metrics(painter, items[1].0, p.text, 16.0).0,
        icon_button_metrics(painter, items[2].0, p.text, 16.0).0,
    ];
    let opt_w = icon_button_metrics(painter, optimize_text, p.on_accent, 16.0).0;
    let total = widths.iter().sum::<f32>() + opt_w + 24.0;

    let wide = width >= total + 300.0;
    let subtitle_w = if wide {
        279.0
    } else {
        (width - 4.0).max(120.0)
    };
    let subtitle = t_wrap(
        painter,
        Screen::Memory.subtitle(),
        font_regular(14.0),
        p.text_muted,
        subtitle_w,
        20.0,
        0.0,
    );
    let sub_h = subtitle.size().y;
    let (buttons_y, height) = if wide {
        (40.0, 84.0)
    } else {
        let y = 36.0 + sub_h + 8.0;
        (y, y + 36.0 + 8.0)
    };

    let mut x = (width - total).max(0.0);
    let y = buttons_y;
    let mut button_rects = [Rect::NOTHING; 4];
    for i in 0..3 {
        button_rects[i] = Rect::from_min_size(Pos2::new(x, y), Vec2::new(widths[i], 36.0));
        x += widths[i] + 8.0;
    }
    button_rects[3] = Rect::from_min_size(Pos2::new(x, y), Vec2::new(opt_w, 36.0));

    PageHeaderLayout {
        height,
        subtitle,
        subtitle_pos: Pos2::new(0.0, 36.0),
        button_rects,
        optimize_text,
    }
}

fn paint_page_header(
    ui: &mut Ui,
    rect: Rect,
    st: &mut PageState,
    layout: &PageHeaderLayout,
) -> [Rect; 4] {
    let p = st.p;
    let c = st.c;
    let painter = ui.painter();
    let title = t_line(
        painter,
        "Memory Cleaner",
        font_semibold(24.0),
        p.text,
        32.0,
        -0.48,
    );
    painter.galley(rect.min, title, p.text);
    painter.galley(
        rect.min + layout.subtitle_pos.to_vec2(),
        layout.subtitle.clone(),
        p.text_muted,
    );

    let items = [
        ("Process exclusions", Icon::Shield),
        ("Memory Settings", Icon::Activity),
        ("Memory areas", Icon::Gear),
    ];
    let mut triggers = [Rect::NOTHING; 4];
    for i in 0..4 {
        let r = layout.button_rects[i].translate(rect.min.to_vec2());
        triggers[i] = r;
    }

    for (i, (text, icon)) in items.iter().enumerate() {
        let r = triggers[i];
        let key = (i + 1) as u8;
        let id = Id::new(("deryxen_memory", "header_btn", key));
        let (resp, activated) = interactive(ui, r, id, true);
        if activated {
            if st.popover == key {
                st.popover = 0;
            } else {
                st.popover = key;
                if key == POPOVER_EXCLUSIONS {
                    st.focus_popover_input = true;
                }
            }
        }
        let active = st.popover == key;
        paint_secondary_button(
            ui,
            r,
            painter,
            p,
            c,
            text,
            *icon,
            resp.hovered() || active,
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
            true,
        );
    }

    // Optimize now (primary, disabled while cleaning).
    {
        let r = triggers[3];
        let id = Id::new(("deryxen_memory", "optimize_now"));
        let (resp, activated) = interactive(ui, r, id, !st.cleaning);
        if activated {
            st.request_clean = true;
        }
        let cleaning = st.cleaning;
        let opt_fg = if cleaning {
            alpha(p.on_accent, 130)
        } else {
            p.on_accent
        };
        let radius = CornerRadius::same(RADIUS_SM);
        let fill = if cleaning {
            alpha(p.accent, 70)
        } else if resp.is_pointer_button_down_on() || resp.hovered() {
            p.accent_hover
        } else {
            p.accent
        };
        painter.rect_filled(r, radius, fill);
        painter.rect_stroke(r, radius, Stroke::new(1.0_f32, fill), StrokeKind::Inside);
        let body = r.translate(Vec2::new(
            0.0,
            if !cleaning && resp.is_pointer_button_down_on() {
                0.5
            } else {
                0.0
            },
        ));
        let g = t_line(
            painter,
            layout.optimize_text,
            font_medium(14.0),
            opt_fg,
            20.0,
            0.0,
        );
        let content_w = 14.0 + 8.0 + g.size().x;
        let start_x = body.center().x - content_w / 2.0;
        let icon_rect =
            Rect::from_min_size(Pos2::new(start_x, body.center().y - 7.0), Vec2::splat(14.0));
        if cleaning {
            let center = icon_rect.center();
            let time = ui.input(|i| i.time) as f32;
            let start = time * std::f32::consts::TAU * 1.1;
            let sweep = 0.72 * std::f32::consts::TAU;
            let mut pts = Vec::with_capacity(25);
            for i in 0..=24 {
                let a = start + sweep * (i as f32 / 24.0);
                pts.push(Pos2::new(
                    center.x + 6.5 * a.cos(),
                    center.y + 6.5 * a.sin(),
                ));
            }
            painter.add(egui::Shape::line(pts, Stroke::new(2.0_f32, opt_fg)));
        } else {
            widgets::paint_icon_painter(painter.with_clip_rect(r), icon_rect, Icon::Zap, opt_fg);
        }
        painter.galley(
            Pos2::new(start_x + 22.0, body.center().y - g.size().y / 2.0),
            g,
            opt_fg,
        );
        if !cleaning && resp.has_focus() {
            focus_ring(painter, r, p, RADIUS_SM);
        }
    }

    triggers
}

fn paint_admin_banner(ui: &mut Ui, st: &mut PageState, width: f32) -> f32 {
    let p = st.p;
    let c = st.c;
    let btn_text = "Restart as administrator";
    let (btn_w, _) = icon_button_metrics(ui.painter(), btn_text, p.text, 12.0);
    let text_x_off = 45.0;
    let right_pad = 17.0;
    let text_w = (width - right_pad - btn_w - 12.0 - text_x_off).max(120.0);
    let (title_g, body_g, content_h, banner_h) = {
        let painter = ui.painter();
        let title_g = t_line(
            painter,
            "Administrator rights required",
            font_semibold(14.0),
            p.warning,
            20.0,
            0.0,
        );
        let body_g = t_wrap(
            painter,
            "Windows memory cleaning needs elevation. Restart Deryxen as administrator to use it.",
            font_regular(12.0),
            p.text_muted,
            text_w,
            16.0,
            0.0,
        );
        let text_h = title_g.size().y + 2.0 + body_g.size().y;
        let content_h = text_h.max(32.0);
        (title_g, body_g, content_h, 26.0 + content_h)
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, banner_h), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), p.warning_soft);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, alpha(p.warning, 110)),
        StrokeKind::Inside,
    );
    let content_top = rect.top() + 13.0;
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 17.0, content_top + 2.0),
        Vec2::splat(16.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Info, p.warning);
    painter.galley(
        Pos2::new(rect.left() + text_x_off, content_top),
        title_g,
        p.warning,
    );
    painter.galley(
        Pos2::new(rect.left() + text_x_off, content_top + 20.0 + 2.0),
        body_g,
        p.text_muted,
    );
    let btn_rect = Rect::from_min_size(
        Pos2::new(
            rect.right() - right_pad - btn_w,
            content_top + (content_h - 32.0) / 2.0,
        ),
        Vec2::new(btn_w, 32.0),
    );
    let id = Id::new(("deryxen_memory", "restart_admin"));
    let (resp, activated) = interactive(ui, btn_rect, id, true);
    if activated {
        st.restart_elevated = true;
    }
    paint_secondary_button(
        ui,
        btn_rect,
        painter,
        p,
        c,
        btn_text,
        Icon::Restart,
        resp.hovered(),
        resp.is_pointer_button_down_on(),
        resp.has_focus(),
        true,
    );
    banner_h
}

// ---------------------------------------------------------------------------
// Physical memory section
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn draw_arc(
    painter: &Painter,
    cx: f32,
    cy: f32,
    r: f32,
    from: f32,
    to: f32,
    color: Color32,
    width: f32,
) {
    let steps = 64usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = from + (to - from) * (i as f32 / steps as f32);
        pts.push(Pos2::new(cx + r * t.cos(), cy + r * t.sin()));
    }
    painter.add(egui::Shape::line(pts, Stroke::new(width, color)));
    let rcap = width / 2.0;
    painter.circle_filled(
        Pos2::new(cx + r * from.cos(), cy + r * from.sin()),
        rcap,
        color,
    );
    painter.circle_filled(Pos2::new(cx + r * to.cos(), cy + r * to.sin()), rcap, color);
}

fn paint_gauge(
    painter: &Painter,
    p: &Palette,
    pane: Rect,
    pad: f32,
    mem: MemoryStats,
    has_mem: bool,
) {
    let content = pane.shrink(pad);
    let scale = (content.width() / 260.0).clamp(0.0, 1.0);
    let wrapper_h = 135.0 * scale;
    let top = content.top() + ((content.height() - wrapper_h) / 2.0).max(0.0);
    let cx = content.center().x;
    let cy = top + 130.0 * scale;
    let radius = 100.0 * scale;
    let stroke_w = 18.0 * scale;

    draw_arc(
        painter,
        cx,
        cy,
        radius,
        std::f32::consts::PI,
        std::f32::consts::TAU,
        p.gauge_track,
        stroke_w,
    );
    if has_mem {
        let f = (mem.used_percent / 100.0).clamp(0.0, 1.0);
        if f > 0.0 {
            let color = if mem.used_percent >= 90.0 {
                p.danger
            } else {
                p.warning
            };
            draw_arc(
                painter,
                cx,
                cy,
                radius,
                std::f32::consts::PI,
                std::f32::consts::PI + f * std::f32::consts::PI,
                color,
                stroke_w,
            );
        }
    }

    let eyebrow = t_line(
        painter,
        "Physical memory",
        font_regular(12.0),
        p.text_muted,
        16.0,
        0.0,
    );
    paint_centered(painter, cx, cy - 51.0, eyebrow, p.text_muted);
    let value_text = if has_mem {
        format!("{:.0}%", mem.used_percent)
    } else {
        "—".to_string()
    };
    let value_color = if has_mem {
        if mem.used_percent >= 90.0 {
            p.danger
        } else {
            p.warning
        }
    } else {
        p.text_faint
    };
    let value_g = t_line(
        painter,
        &value_text,
        font_semibold(34.0),
        value_color,
        40.0,
        -1.02,
    );
    paint_centered(painter, cx, cy - 35.0, value_g, value_color);
}

struct StatSpec {
    icon: Icon,
    icon_color: Color32,
    label: &'static str,
    value: String,
    value_color: Color32,
    sub: String,
}

fn paint_stat_cell(painter: &Painter, p: &Palette, rect: Rect, pad: f32, stat: &StatSpec) {
    let content_left = rect.left() + pad;
    let total_h = 16.0 + 6.0 + 24.0 + 6.0 + 16.0;
    let top = rect.top() + ((rect.height() - total_h) / 2.0).max(pad * 0.5);
    let icon_rect = Rect::from_min_size(Pos2::new(content_left, top + 2.0), Vec2::splat(12.0));
    widgets::paint_icon_painter(painter.clone(), icon_rect, stat.icon, stat.icon_color);
    let label_g = t_line(
        painter,
        stat.label,
        font_regular(12.0),
        p.text_muted,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(content_left + 20.0, top), label_g, p.text_muted);
    let max_w = (rect.width() - pad * 2.0).max(20.0);
    let value_g = t_ellipsis(
        painter,
        &stat.value,
        font_semibold(18.0),
        stat.value_color,
        max_w,
        24.0,
        -0.18,
    );
    painter.galley(
        Pos2::new(content_left, top + 22.0),
        value_g,
        stat.value_color,
    );
    let sub_g = t_ellipsis(
        painter,
        &stat.sub,
        font_regular(12.0),
        p.text_muted,
        max_w,
        16.0,
        0.0,
    );
    painter.galley(Pos2::new(content_left, top + 52.0), sub_g, p.text_muted);
}

fn physical_stats(c: CleanColors, p: &Palette, mem: MemoryStats) -> [StatSpec; 5] {
    let total = mem.total_bytes;
    let has_mem = total > 0;
    let unavailable = "Unavailable";
    let fallback = || "Unavailable on this system".to_string();
    let used_percent = mem.used_percent;
    let free_percent = (100.0 - used_percent).clamp(0.0, 100.0);
    [
        StatSpec {
            icon: Icon::CircleAlert,
            icon_color: c.warning.icon,
            label: "In use",
            value: if has_mem {
                format::bytes(mem.used_bytes)
            } else {
                unavailable.to_string()
            },
            value_color: if has_mem {
                c.warning.text
            } else {
                p.text_faint
            },
            sub: if has_mem {
                format!("{used_percent:.0}% of total")
            } else {
                fallback()
            },
        },
        StatSpec {
            icon: Icon::CircleCheck,
            icon_color: p.text_faint,
            label: "Available",
            value: if has_mem {
                format::bytes(mem.available_bytes)
            } else {
                unavailable.to_string()
            },
            value_color: if has_mem { p.text } else { p.text_faint },
            sub: if has_mem {
                format!("{free_percent:.0}% free")
            } else {
                fallback()
            },
        },
        StatSpec {
            icon: Icon::HardDrive,
            icon_color: p.text_faint,
            label: "Total",
            value: if has_mem {
                format::bytes(total)
            } else {
                unavailable.to_string()
            },
            value_color: if has_mem { p.text } else { p.text_faint },
            sub: if has_mem {
                "Installed RAM".to_string()
            } else {
                fallback()
            },
        },
        StatSpec {
            icon: Icon::HardDrive,
            icon_color: p.text_faint,
            label: "System file cache",
            value: if has_mem {
                format::bytes(mem.system_cache_bytes)
            } else {
                unavailable.to_string()
            },
            value_color: if has_mem { p.text } else { p.text_faint },
            sub: if has_mem {
                "Standby and file cache".to_string()
            } else {
                fallback()
            },
        },
        StatSpec {
            icon: Icon::Activity,
            icon_color: p.text_faint,
            label: "Active processes",
            value: if has_mem {
                mem.process_count.to_string()
            } else {
                unavailable.to_string()
            },
            value_color: if has_mem { p.text } else { p.text_faint },
            sub: if has_mem {
                "Running now".to_string()
            } else {
                fallback()
            },
        },
    ]
}

fn paint_physical_card(ui: &mut Ui, st: &mut PageState, width: f32) -> f32 {
    let p = st.p;
    let c = st.c;
    let mem = st.mem;
    let total = mem.total_bytes;
    let has_mem = total > 0;
    let stats = physical_stats(c, p, mem);
    let pill = if st.elevated {
        Some(PillSpec {
            text: "Elevated".to_string(),
            tone: PillTone::Warning,
            icon: Icon::Activity,
        })
    } else {
        None
    };

    // Section header above the card.
    let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::hover());
    let pill_w = pill
        .as_ref()
        .map(|spec| pill_width(ui.painter(), c, spec))
        .unwrap_or(0.0);
    let painter = ui.painter();
    let icon_rect = Rect::from_min_size(
        Pos2::new(hdr_rect.left(), hdr_rect.top() + 10.0),
        Vec2::splat(16.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::MemoryStick, p.text_faint);
    let header_text_w =
        (hdr_rect.width() - 28.0 - if pill.is_some() { 12.0 + pill_w } else { 0.0 }).max(60.0);
    let title_g = t_line(
        painter,
        "Physical memory",
        font_semibold(15.0),
        p.text,
        20.0,
        -0.075,
    );
    painter.galley(
        Pos2::new(hdr_rect.left() + 28.0, hdr_rect.top()),
        title_g,
        p.text,
    );
    let sub_text = if has_mem {
        format!(
            "{} installed · {} processes",
            bytes_trim(total),
            mem.process_count
        )
    } else {
        "Memory information is unavailable on this system".to_string()
    };
    let sub_g = t_ellipsis(
        painter,
        &sub_text,
        font_regular(12.0),
        p.text_muted,
        header_text_w,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(hdr_rect.left() + 28.0, hdr_rect.top() + 20.0),
        sub_g,
        p.text_muted,
    );
    if let Some(spec) = &pill {
        let pr = Rect::from_min_size(
            Pos2::new(hdr_rect.right() - pill_w, hdr_rect.top() + 4.0),
            Vec2::new(pill_w, 28.0),
        );
        paint_pill(painter, c, pr, spec);
    }

    ui.add_space(12.0);

    let horizontal = width >= 600.0;
    let card_rect = if horizontal {
        ui.allocate_exact_size(Vec2::new(width, 218.0), Sense::hover())
            .0
    } else {
        // Stacked: gauge pane on top, five stats in a two-column grid below.
        let cell_h = 92.0;
        let stats_h = 3.0 * cell_h;
        ui.allocate_exact_size(
            Vec2::new(width, 1.0 + 196.0 + stats_h + 1.0),
            Sense::hover(),
        )
        .0
    };
    let painter = ui.painter();
    painter.rect_filled(card_rect, CornerRadius::same(RADIUS_MD), p.surface);
    painter.rect_stroke(
        card_rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let inner = card_rect.shrink(1.0);

    if horizontal {
        let left_w = (width * 320.0 / 961.0).clamp(220.0, 340.0);
        let divider_x = inner.left() + left_w;
        let left_pane = Rect::from_min_max(inner.min, Pos2::new(divider_x, inner.bottom()));
        painter.line_segment(
            [
                Pos2::new(divider_x, inner.top()),
                Pos2::new(divider_x, inner.bottom()),
            ],
            Stroke::new(1.0_f32, p.border),
        );
        paint_gauge(painter, p, left_pane, 24.0, mem, has_mem);

        let right_left = divider_x + 1.0;
        let right_w = inner.right() - right_left;
        let mid_y = inner.top() + inner.height() * 0.5014;
        let top_cw = right_w / 3.0;
        let bottom_cw = right_w / 2.0;

        // Vertical rules in the top row.
        for i in 1..3 {
            let x = right_left + top_cw * i as f32;
            painter.line_segment(
                [Pos2::new(x, inner.top()), Pos2::new(x, mid_y)],
                Stroke::new(1.0_f32, p.border),
            );
        }
        // Row divider and bottom row vertical rule.
        painter.line_segment(
            [
                Pos2::new(right_left, mid_y),
                Pos2::new(inner.right(), mid_y),
            ],
            Stroke::new(1.0_f32, p.border),
        );
        painter.line_segment(
            [
                Pos2::new(right_left + bottom_cw, mid_y),
                Pos2::new(right_left + bottom_cw, inner.bottom()),
            ],
            Stroke::new(1.0_f32, p.border),
        );

        for (i, spec) in stats.iter().take(3).enumerate() {
            let cell = Rect::from_min_size(
                Pos2::new(right_left + top_cw * i as f32, inner.top()),
                Vec2::new(top_cw, mid_y - inner.top()),
            );
            paint_stat_cell(painter, p, cell, 20.0, spec);
        }
        for (i, spec) in stats.iter().skip(3).enumerate() {
            let cell = Rect::from_min_size(
                Pos2::new(right_left + bottom_cw * i as f32, mid_y + 1.0),
                Vec2::new(bottom_cw, inner.bottom() - mid_y - 1.0),
            );
            paint_stat_cell(painter, p, cell, 20.0, spec);
        }
    } else {
        let gauge_h = 196.0;
        let divider_y = inner.top() + gauge_h;
        let gauge_pane = Rect::from_min_max(inner.min, Pos2::new(inner.right(), divider_y));
        painter.line_segment(
            [
                Pos2::new(inner.left(), divider_y),
                Pos2::new(inner.right(), divider_y),
            ],
            Stroke::new(1.0_f32, p.border),
        );
        paint_gauge(painter, p, gauge_pane, 16.0, mem, has_mem);
        let cell_h = 92.0;
        let cols = 2usize;
        let col_w = inner.width() / cols as f32;
        for (i, spec) in stats.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let spans_row = i + 1 == stats.len() && !stats.len().is_multiple_of(cols);
            let cell_w = if spans_row { inner.width() } else { col_w };
            let cell = Rect::from_min_size(
                Pos2::new(
                    inner.left() + col_w * col as f32,
                    divider_y + 1.0 + cell_h * row as f32,
                ),
                Vec2::new(cell_w, cell_h),
            );
            if col > 0 {
                let x = cell.left();
                painter.line_segment(
                    [Pos2::new(x, cell.top()), Pos2::new(x, cell.bottom())],
                    Stroke::new(1.0_f32, p.border),
                );
            }
            if row > 0 && col == 0 {
                painter.line_segment(
                    [
                        Pos2::new(inner.left(), cell.top()),
                        Pos2::new(inner.right(), cell.top()),
                    ],
                    Stroke::new(1.0_f32, p.border),
                );
            }
            paint_stat_cell(painter, p, cell, 16.0, spec);
        }
    }

    if horizontal {
        36.0 + 12.0 + 218.0
    } else {
        36.0 + 12.0 + 196.0 + 276.0 + 2.0
    }
}

// ---------------------------------------------------------------------------
// Info note
// ---------------------------------------------------------------------------

fn paint_info_note(ui: &mut Ui, st: &mut PageState, width: f32) -> f32 {
    let p = st.p;
    let c = st.c;
    let text = "Windows already manages memory automatically. Cleaning asks it to release cached and unused pages sooner. It does not add RAM, and the amount of additional free memory depends on current system conditions.";
    let text_w = width - 62.0;
    let g = t_wrap(
        ui.painter(),
        text,
        font_regular(14.0),
        p.text_muted,
        text_w,
        20.0,
        0.0,
    );
    let h = 25.0 + g.size().y;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let painter = ui.painter();
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 17.0, rect.top() + 13.0),
        Vec2::splat(16.0),
    );
    widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Info, c.info_icon);
    painter.galley(
        Pos2::new(rect.left() + 45.0, rect.top() + 13.0),
        g,
        p.text_muted,
    );
    h
}

// ---------------------------------------------------------------------------
// Cleanup history
// ---------------------------------------------------------------------------

fn history_col_widths(inner_w: f32) -> [f32; 5] {
    let w0 = inner_w * 0.20;
    let w1 = inner_w * 0.142;
    let w2 = inner_w * 0.22;
    let w3 = inner_w * 0.164;
    let w4 = (inner_w - w0 - w1 - w2 - w3).max(1.0);
    [w0, w1, w2, w3, w4]
}

fn paint_history_row_cells(
    painter: &Painter,
    p: &Palette,
    c: CleanColors,
    row_rect: Rect,
    cols: [f32; 5],
    ev: &CleanEventRow,
) {
    let col_x = |i: usize| -> f32 { row_rect.left() + cols[..i].iter().sum::<f32>() + 12.0 };
    let max_w = |i: usize| -> f32 { (cols[i] - 24.0).max(12.0) };
    let mid_y = row_rect.center().y;
    let line_y = |g: &Arc<egui::Galley>| mid_y - g.size().y / 2.0;

    // Time.
    let time_text = format::date_time(ev.timestamp);
    let g = t_ellipsis(
        painter,
        &time_text,
        font_mono(13.0),
        p.text,
        max_w(0),
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(col_x(0), line_y(&g)), g, p.text);

    // Trigger.
    let trigger = display_trigger(&ev.trigger);
    let g = t_ellipsis(
        painter,
        &trigger,
        font_regular(14.0),
        p.text,
        max_w(1),
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(col_x(1), line_y(&g)), g, p.text);

    // Free memory.
    let free_text = arrow_pair(ev.before_available_bytes, ev.after_available_bytes);
    let g = t_ellipsis(
        painter,
        &free_text,
        font_mono(13.0),
        p.text,
        max_w(2),
        20.0,
        0.0,
    );
    painter.galley(Pos2::new(col_x(2), line_y(&g)), g, p.text);

    // Result pill.
    let spec = if ev.ok && ev.failed_areas > 0 {
        PillSpec {
            text: format!("{} failed", ev.failed_areas),
            tone: PillTone::Warning,
            icon: Icon::CircleMinus,
        }
    } else if ev.ok {
        PillSpec {
            text: "OK".to_string(),
            tone: PillTone::Success,
            icon: Icon::CircleCheck,
        }
    } else {
        PillSpec {
            text: "Failed".to_string(),
            tone: PillTone::Danger,
            icon: Icon::CircleX,
        }
    };
    let pw = pill_width(painter, c, &spec);
    let pill_rect = Rect::from_min_size(Pos2::new(col_x(3), mid_y - 12.0), Vec2::new(pw, 24.0));
    paint_pill(painter, c, pill_rect, &spec);

    // Freed / time.
    let x = col_x(4);
    let max_w4 = max_w(4);
    let time_part = format!("{} ms", ev.duration_ms);
    if ev.freed_bytes > 0 {
        let main_text = format!("+{}", format::bytes(ev.freed_bytes));
        let meta_text = format!("· {time_part}");
        let main_g = t_line(
            painter,
            &main_text,
            font_mono_medium(13.0),
            c.done_text,
            20.0,
            0.0,
        );
        let meta_g = t_line(
            painter,
            &meta_text,
            font_mono(13.0),
            p.text_faint,
            20.0,
            0.0,
        );
        if main_g.size().x + 4.0 + meta_g.size().x <= max_w4 {
            painter.galley(
                Pos2::new(x, mid_y - main_g.size().y / 2.0),
                main_g.clone(),
                c.done_text,
            );
            painter.galley(
                Pos2::new(x + main_g.size().x + 4.0, mid_y - meta_g.size().y / 2.0),
                meta_g,
                p.text_faint,
            );
        } else {
            let combined = format!("{main_text} · {time_part}");
            let g = t_ellipsis(
                painter,
                &combined,
                font_mono(13.0),
                p.text_faint,
                max_w4,
                20.0,
                0.0,
            );
            painter.galley(Pos2::new(x, line_y(&g)), g, p.text_faint);
        }
    } else {
        let text = format!("No change · {time_part}");
        let g = t_ellipsis(
            painter,
            &text,
            font_mono(13.0),
            p.text_faint,
            max_w4,
            20.0,
            0.0,
        );
        painter.galley(Pos2::new(x, line_y(&g)), g, p.text_faint);
    }
}

fn paint_history_card(ui: &mut Ui, st: &mut PageState, width: f32) -> f32 {
    let p = st.p;
    let c = st.c;
    let pad_x = 20.0;
    let pad_y = 16.0;
    let inner_w = width - pad_x * 2.0;

    let events = st.events.clone();
    let total = st.event_count;
    let page = st.history_page;

    let empty_copy = "Run Optimize now or let automatic optimization run. Every run is saved here with its trigger, free memory before and after, and result.";
    let empty_g = if events.is_empty() {
        Some(t_wrap(
            ui.painter(),
            empty_copy,
            font_regular(12.0),
            p.text_muted,
            inner_w - 34.0,
            16.0,
            0.0,
        ))
    } else {
        None
    };
    let empty_h = empty_g.as_ref().map(|g| 58.0 + g.size().y).unwrap_or(0.0);
    let table_h = 32.0 + 44.0 * events.len() as f32;
    let content_h = if events.is_empty() { empty_h } else { table_h };
    let height = pad_y + 36.0 + 16.0 + content_h + 12.0 + 32.0 + pad_y;

    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), p.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );

    let header_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad_x, rect.top() + pad_y),
        Vec2::new(inner_w, 36.0),
    );
    paint_panel_header(
        painter,
        p,
        header_rect,
        Icon::Clock,
        "Cleanup history",
        "Every optimization, manual or automatic, with its before and after values.",
        None,
    );
    let body_top = rect.top() + pad_y + 36.0 + 16.0;

    if let Some(g) = empty_g {
        let inset = Rect::from_min_size(
            Pos2::new(rect.left() + pad_x, body_top),
            Vec2::new(inner_w, empty_h),
        );
        painter.rect_filled(inset, CornerRadius::same(RADIUS_SM), p.bg);
        painter.rect_stroke(
            inset,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.0_f32, p.border),
            StrokeKind::Inside,
        );
        let title_g = t_line(
            painter,
            "No optimization runs yet",
            font_medium(14.0),
            p.text,
            20.0,
            0.0,
        );
        painter.galley(
            Pos2::new(inset.left() + 17.0, inset.top() + 17.0),
            title_g,
            p.text,
        );
        painter.galley(
            Pos2::new(inset.left() + 17.0, inset.top() + 17.0 + 20.0 + 4.0),
            g,
            p.text_muted,
        );
    } else {
        let table_left = rect.left() + pad_x;
        let cols = history_col_widths(inner_w);
        let headers = ["Time", "Trigger", "Free memory", "Result", "Freed / time"];
        let header_h = 32.0;
        for (i, label) in headers.iter().enumerate() {
            let x = table_left + cols[..i].iter().sum::<f32>() + 12.0;
            let g = t_line(painter, label, font_medium(12.0), p.text_faint, 16.0, 0.0);
            painter.galley(
                Pos2::new(x, body_top + (header_h - g.size().y) / 2.0),
                g,
                p.text_faint,
            );
        }
        let mut ry = body_top + header_h;
        for ev in &events {
            painter.line_segment(
                [
                    Pos2::new(table_left, ry + 0.5),
                    Pos2::new(table_left + inner_w, ry + 0.5),
                ],
                Stroke::new(1.0_f32, p.border),
            );
            let row_rect = Rect::from_min_size(Pos2::new(table_left, ry), Vec2::new(inner_w, 44.0));
            paint_history_row_cells(painter, p, c, row_rect, cols, ev);
            ry += 44.0;
        }
    }

    // Footer.
    let footer_top = body_top + content_h + 12.0;
    let footer_text = if events.is_empty() {
        "Showing 0 of 0 runs".to_string()
    } else {
        let start = page * CLEAN_HISTORY_PAGE + 1;
        let end = start + events.len() as u32 - 1;
        format!("Showing {start}–{end} of {total} runs")
    };
    let footer_g = t_line(
        painter,
        &footer_text,
        font_regular(12.0),
        p.text_faint,
        16.0,
        0.0,
    );
    painter.galley(
        Pos2::new(
            rect.left() + pad_x,
            footer_top + (32.0 - footer_g.size().y) / 2.0,
        ),
        footer_g,
        p.text_faint,
    );

    let (older_w, _) = icon_button_metrics(painter, "Older", p.text, 12.0);
    let (newer_w, _) = icon_button_metrics(painter, "Newer", p.text, 12.0);
    let older_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad_x + inner_w - older_w, footer_top),
        Vec2::new(older_w, 32.0),
    );
    let newer_rect = Rect::from_min_size(
        Pos2::new(older_rect.left() - 8.0 - newer_w, footer_top),
        Vec2::new(newer_w, 32.0),
    );
    let end_run = page * CLEAN_HISTORY_PAGE + events.len() as u32;
    let newer_enabled = page > 0 && !events.is_empty();
    let older_enabled = !events.is_empty() && end_run < total.max(0) as u32;
    {
        let id = Id::new(("deryxen_memory", "history_newer"));
        let (resp, activated) = interactive(ui, newer_rect, id, newer_enabled);
        if activated && page > 0 {
            st.history_page_target = Some(page - 1);
        }
        paint_secondary_button(
            ui,
            newer_rect,
            painter,
            p,
            c,
            "Newer",
            Icon::ChevronLeft,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
            newer_enabled,
        );
    }
    {
        let id = Id::new(("deryxen_memory", "history_older"));
        let (resp, activated) = interactive(ui, older_rect, id, older_enabled);
        if activated && older_enabled {
            st.history_page_target = Some(page + 1);
        }
        paint_secondary_button(
            ui,
            older_rect,
            painter,
            p,
            c,
            "Older",
            Icon::ChevronRight,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
            older_enabled,
        );
    }
    height
}

// ---------------------------------------------------------------------------
// Header popovers
// ---------------------------------------------------------------------------

fn paint_toggle(ui: &Ui, rect: Rect, id: Id, on: bool, p: &Palette, c: CleanColors) -> bool {
    let (resp, activated) = interactive(ui, rect, id, true);
    let painter = ui.painter();
    let t = anim_bool(ui.ctx(), id.with("anim"), on);
    let on_color = if resp.hovered() {
        p.accent_hover
    } else {
        p.accent
    };
    let bg = widgets::blend(p.bg, on_color, t);
    let bd = widgets::blend(c.control_border, on_color, t);
    let radius = CornerRadius::same(10);
    painter.rect_filled(rect, radius, bg);
    painter.rect_stroke(rect, radius, Stroke::new(1.0_f32, bd), StrokeKind::Inside);
    let knob_x = rect.left() + 3.0 + 16.0 * t + 7.0;
    let knob_color = widgets::blend(c.neutral.text, p.on_accent, t);
    painter.circle_filled(Pos2::new(knob_x, rect.center().y), 7.0, knob_color);
    if resp.has_focus() {
        focus_ring(painter, rect, p, 10);
    }
    activated
}

fn popover_shell(painter: &Painter, p: &Palette, rect: Rect) {
    for (dy, expand, alpha_v) in [(10.0_f32, 8.0_f32, 8_u8), (5.0, 4.0, 9), (2.0, 2.0, 9)] {
        painter.rect_filled(
            rect.translate(Vec2::new(0.0, dy)).expand(expand),
            CornerRadius::same(RADIUS_MD + 2),
            Color32::from_black_alpha(alpha_v),
        );
    }
    painter.rect_filled(rect, CornerRadius::same(RADIUS_MD), p.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_MD),
        Stroke::new(1.0_f32, p.border),
        StrokeKind::Inside,
    );
}

fn paint_settings_popover(ctx: &egui::Context, pos: Pos2, width: f32, st: &mut PageState) -> Rect {
    let p = st.p;
    let c = st.c;
    let mut out_rect = Rect::NOTHING;
    egui::Area::new(Id::new(("deryxen_memory", "popover_settings")))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let inner_w = width - 40.0;
            let text_w = (inner_w - 36.0 - 16.0).max(80.0);
            let rows = [
                (
                    "Optimize automatically",
                    "Let Deryxen run an optimization on a schedule or when free memory is low.",
                ),
                (
                    "Lower Deryxen priority while optimizing",
                    "Uses idle priority during the run so other apps stay responsive.",
                ),
                (
                    "Show notifications",
                    "In-app messages for optimization results and low battery alerts.",
                ),
            ];
            let painter = ui.painter();
            let mut layouts = Vec::with_capacity(3);
            for (title, desc) in rows {
                let title_g = t_line(painter, title, font_medium(14.0), p.text, 20.0, 0.0);
                let desc_g = t_wrap(
                    painter,
                    desc,
                    font_regular(12.0),
                    p.text_muted,
                    text_w,
                    16.0,
                    0.0,
                );
                let content_h = title_g.size().y + 2.0 + desc_g.size().y;
                layouts.push((title_g, desc_g, content_h.max(20.0)));
            }
            let content_h = (layouts[0].2 + 12.0 + 1.0)
                + (12.0 + layouts[1].2 + 12.0 + 1.0)
                + (12.0 + layouts[2].2);
            let h = 16.0 + 36.0 + 16.0 + content_h + 16.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
            out_rect = rect;
            let painter = ui.painter();
            popover_shell(painter, p, rect);

            let header = Rect::from_min_size(
                Pos2::new(rect.left() + 20.0, rect.top() + 16.0),
                Vec2::new(inner_w, 36.0),
            );
            paint_panel_header(
                painter,
                p,
                header,
                Icon::Activity,
                "Automatic optimization",
                "Runs use the selected areas and exclusions.",
                None,
            );

            let mut y = rect.top() + 16.0 + 36.0 + 16.0;
            for (i, (title_g, desc_g, content_h)) in layouts.iter().enumerate() {
                if i == 1 {
                    y += 12.0;
                }
                let x = rect.left() + 20.0;
                painter.galley(Pos2::new(x, y), title_g.clone(), p.text);
                painter.galley(
                    Pos2::new(x, y + title_g.size().y + 2.0),
                    desc_g.clone(),
                    p.text_muted,
                );
                let toggle_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - 20.0 - 36.0, y + (content_h - 20.0) / 2.0),
                    Vec2::new(36.0, 20.0),
                );
                let id = Id::new(("deryxen_memory", "settings_toggle", i));
                let on = match i {
                    0 => st.auto_optimize,
                    1 => st.run_on_low_priority,
                    _ => st.notifications,
                };
                if paint_toggle(ui, toggle_rect, id, on, p, c) {
                    match i {
                        0 => st.auto_optimize = !st.auto_optimize,
                        1 => st.run_on_low_priority = !st.run_on_low_priority,
                        _ => st.notifications = !st.notifications,
                    }
                    st.settings_changed = true;
                }
                if i < 2 {
                    let border_y = y + content_h + 12.0;
                    painter.line_segment(
                        [
                            Pos2::new(rect.left() + 20.0, border_y + 0.5),
                            Pos2::new(rect.right() - 20.0, border_y + 0.5),
                        ],
                        Stroke::new(1.0_f32, p.border),
                    );
                    y = border_y + 1.0;
                }
            }
        });
    out_rect
}

fn paint_areas_popover(ctx: &egui::Context, pos: Pos2, width: f32, st: &mut PageState) -> Rect {
    let p = st.p;
    let c = st.c;
    let mut out_rect = Rect::NOTHING;
    egui::Area::new(Id::new(("deryxen_memory", "popover_areas")))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let inner_w = width - 40.0;
            let areas = CleanArea::ALL;
            let two_col = inner_w >= 560.0;
            let cols = if two_col { 2usize } else { 1usize };
            let gap = 8.0;
            let cell_w = if two_col {
                (inner_w - gap) / 2.0
            } else {
                inner_w
            };
            let text_w = (cell_w - 12.0 - 18.0 - 12.0 - 12.0).max(80.0);

            struct CellLayout {
                title: Arc<egui::Galley>,
                pill: PillSpec,
                pill_w: f32,
                desc: Arc<egui::Galley>,
                content_h: f32,
            }
            let painter = ui.painter();
            let mut cells: Vec<CellLayout> = Vec::with_capacity(areas.len());
            for area in areas {
                let spec = risk_spec(area);
                let pw = pill_width(painter, c, &spec);
                let title_w = (text_w - pw - 8.0).max(40.0);
                let title = t_ellipsis(
                    painter,
                    area.label(),
                    font_medium(14.0),
                    p.text,
                    title_w,
                    20.0,
                    0.0,
                );
                let desc = t_wrap(
                    painter,
                    area.description(),
                    font_regular(12.0),
                    p.text_muted,
                    text_w,
                    16.0,
                    0.0,
                );
                let content_h = 24.0_f32.max(title.size().y) + 4.0 + desc.size().y;
                cells.push(CellLayout {
                    title,
                    pill: spec,
                    pill_w: pw,
                    desc,
                    content_h,
                });
            }
            let row_count = cells.len().div_ceil(cols);
            let mut row_heights = Vec::with_capacity(row_count);
            for r in 0..row_count {
                let mut mh = 0.0_f32;
                for cix in 0..cols {
                    if let Some(cell) = cells.get(r * cols + cix) {
                        mh = mh.max(cell.content_h);
                    }
                }
                row_heights.push(mh + 24.0);
            }
            let grid_h = row_heights.iter().sum::<f32>()
                + gap * (row_heights.len().saturating_sub(1)) as f32;

            let note_text = "Standby List empties every cached page, so apps reload data from disk afterwards. Standby List (Low Priority) only clears the least useful pages and leaves the rest of the cache in place.";
            let note_w = (inner_w - 26.0 - 4.0).max(80.0);
            let note_g = t_wrap(
                painter,
                note_text,
                font_regular(12.0),
                p.text_muted,
                note_w,
                16.0,
                0.0,
            );
            let note_h = note_g.size().y.max(16.0);
            let content_h = grid_h + 12.0 + note_h;
            let h = 16.0 + 36.0 + 16.0 + content_h + 16.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
            out_rect = rect;
            let painter = ui.painter();
            popover_shell(painter, p, rect);

            let caption = format!("{} of 6 selected", st.areas.count());
            let header = Rect::from_min_size(
                Pos2::new(rect.left() + 20.0, rect.top() + 16.0),
                Vec2::new(inner_w, 36.0),
            );
            paint_panel_header(
                painter,
                p,
                header,
                Icon::Gear,
                "Memory areas",
                "Pick what each run should touch. The defaults are the gentler options.",
                Some(&caption),
            );

            let content_left = rect.left() + 20.0;
            let mut y = rect.top() + 16.0 + 36.0 + 16.0;
            for (r, &row_h) in row_heights.iter().enumerate() {
                for cix in 0..cols {
                    let idx = r * cols + cix;
                    let Some(cell) = cells.get(idx) else {
                        continue;
                    };
                    let area = areas[idx];
                    let cell_rect = Rect::from_min_size(
                        Pos2::new(content_left + cix as f32 * (cell_w + gap), y),
                        Vec2::new(cell_w, row_h),
                    );
                    let id = Id::new(("deryxen_memory", "area_cell", idx));
                    let (resp, activated) = interactive(ui, cell_rect, id, true);
                    if activated {
                        toggle_area(&mut st.areas, area);
                        st.settings_changed = true;
                    }
                    let selected = area.is_enabled(&st.areas);
                    let hovered = resp.hovered() && !selected;
                    let bg = if selected {
                        c.cell_sel_bg
                    } else if hovered {
                        p.surface_alt
                    } else {
                        p.surface
                    };
                    let bd = if selected {
                        c.cell_sel_bd
                    } else {
                        p.border
                    };
                    let painter = ui.painter();
                    painter.rect_filled(cell_rect, CornerRadius::same(RADIUS_SM), bg);
                    painter.rect_stroke(
                        cell_rect,
                        CornerRadius::same(RADIUS_SM),
                        Stroke::new(1.0_f32, bd),
                        StrokeKind::Inside,
                    );

                    // Checkbox.
                    let box_rect = Rect::from_min_size(
                        Pos2::new(cell_rect.left() + 12.0, cell_rect.top() + 15.0),
                        Vec2::splat(18.0),
                    );
                    let t = anim_bool(ui.ctx(), id.with("check"), selected);
                    let box_bg = widgets::blend(p.bg, p.accent, t);
                    let box_bd = widgets::blend(c.control_border, p.accent, t);
                    painter.rect_filled(box_rect, CornerRadius::same(4), box_bg);
                    painter.rect_stroke(
                        box_rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, box_bd),
                        StrokeKind::Inside,
                    );
                    if t > 0.05 {
                        let check_rect = box_rect.shrink(2.0);
                        widgets::paint_icon_painter(
                            painter.clone(),
                            check_rect,
                            Icon::Check,
                            alpha(p.on_accent, (t * 255.0).round().clamp(0.0, 255.0) as u8),
                        );
                    }

                    let text_x = cell_rect.left() + 12.0 + 18.0 + 12.0;
                    let text_right = cell_rect.right() - 12.0;
                    let title_top = cell_rect.top() + 14.0;
                    painter.galley(
                        Pos2::new(text_x, title_top),
                        cell.title.clone(),
                        p.text,
                    );
                    let pill_rect = Rect::from_min_size(
                        Pos2::new(text_right - cell.pill_w, cell_rect.top() + 12.0),
                        Vec2::new(cell.pill_w, 24.0),
                    );
                    paint_pill(painter, c, pill_rect, &cell.pill);
                    painter.galley(
                        Pos2::new(text_x, cell_rect.top() + 40.0),
                        cell.desc.clone(),
                        p.text_muted,
                    );
                    if resp.has_focus() {
                        focus_ring(painter, cell_rect, p, RADIUS_SM);
                    }
                }
                y += row_h + gap;
            }

            let note_top = rect.top() + 16.0 + 36.0 + 16.0 + grid_h + 12.0;
            let painter = ui.painter();
            let icon_rect = Rect::from_min_size(
                Pos2::new(content_left + 4.0, note_top + 1.0),
                Vec2::splat(14.0),
            );
            widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Info, p.text_faint);
            painter.galley(
                Pos2::new(content_left + 4.0 + 14.0 + 8.0, note_top),
                note_g,
                p.text_muted,
            );
        });
    out_rect
}

fn paint_exclusions_popover(
    ctx: &egui::Context,
    pos: Pos2,
    width: f32,
    st: &mut PageState,
) -> Rect {
    let p = st.p;
    let c = st.c;
    let mut out_rect = Rect::NOTHING;
    egui::Area::new(Id::new(("deryxen_memory", "popover_exclusions")))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let inner_w = width - 40.0;
            let painter = ui.painter();
            let count = st.exclusions.len();
            let caption = if count == 1 {
                "1 process".to_string()
            } else {
                format!("{count} processes")
            };

            // Chip layout.
            struct ChipLayout {
                galley: Arc<egui::Galley>,
                name_w: f32,
                x: f32,
                y: f32,
                w: f32,
            }
            let mut chips: Vec<ChipLayout> = Vec::new();
            let mut empty_g: Option<Arc<egui::Galley>> = None;
            let chips_h;
            if st.exclusions.is_empty() {
                let g = t_line(
                    painter,
                    "No exclusions yet. Add a process name to protect it from working-set trimming.",
                    font_regular(12.0),
                    p.text_muted,
                    16.0,
                    0.0,
                );
                empty_g = Some(g);
                chips_h = 28.0;
            } else {
                let max_name_w = (inner_w - 38.0).max(40.0);
                let mut cx = 0.0_f32;
                let mut cy = 0.0_f32;
                for name in &st.exclusions {
                    let g = t_ellipsis(
                        painter,
                        name,
                        font_mono(13.0),
                        c.chip_text,
                        max_name_w,
                        20.0,
                        0.0,
                    );
                    let name_w = g.size().x;
                    let chip_w = 10.0 + name_w + 4.0 + 20.0 + 4.0;
                    if cx > 0.0 && cx + chip_w > inner_w {
                        cx = 0.0;
                        cy += 36.0;
                    }
                    chips.push(ChipLayout {
                        galley: g,
                        name_w,
                        x: cx,
                        y: cy,
                        w: chip_w,
                    });
                    cx += chip_w + 8.0;
                }
                chips_h = cy + 28.0;
            }

            let add_w = icon_button_metrics(painter, "Add", p.text, 12.0).0;
            let input_w = (inner_w - 8.0 - add_w).max(120.0);
            let note_w = (inner_w - 26.0 - 4.0).max(80.0);
            let note_g = t_wrap(
                painter,
                "Exclusions match the process file name, ignoring case. Deryxen never trims its own process.",
                font_regular(12.0),
                p.text_muted,
                note_w,
                16.0,
                0.0,
            );
            let note_h = note_g.size().y.max(16.0);
            let content_h = chips_h + 12.0 + 32.0 + 12.0 + note_h;
            let h = 16.0 + 36.0 + 16.0 + content_h + 16.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
            out_rect = rect;
            let painter = ui.painter();
            popover_shell(painter, p, rect);

            let header = Rect::from_min_size(
                Pos2::new(rect.left() + 20.0, rect.top() + 16.0),
                Vec2::new(inner_w, 36.0),
            );
            paint_panel_header(
                painter,
                p,
                header,
                Icon::Shield,
                "Process exclusions",
                "These processes are never trimmed by Processes Working Set.",
                Some(&caption),
            );

            let content_left = rect.left() + 20.0;
            let content_top = rect.top() + 16.0 + 36.0 + 16.0;

            // Chips.
            if let Some(g) = empty_g {
                let painter = ui.painter();
                painter.galley(
                    Pos2::new(content_left, content_top + 6.0),
                    g,
                    p.text_muted,
                );
            } else {
                for (i, chip) in chips.iter().enumerate() {
                    let chip_rect = Rect::from_min_size(
                        Pos2::new(content_left + chip.x, content_top + chip.y),
                        Vec2::new(chip.w, 28.0),
                    );
                    let painter = ui.painter();
                    painter.rect_filled(chip_rect, CornerRadius::same(RADIUS_SM), p.surface_alt);
                    painter.rect_stroke(
                        chip_rect,
                        CornerRadius::same(RADIUS_SM),
                        Stroke::new(1.0_f32, p.border_strong),
                        StrokeKind::Inside,
                    );
                    painter.galley(
                        Pos2::new(chip_rect.left() + 10.0, chip_rect.top() + 4.0),
                        chip.galley.clone(),
                        c.chip_text,
                    );
                    let remove_rect = Rect::from_min_size(
                        Pos2::new(
                            chip_rect.left() + 10.0 + chip.name_w + 4.0,
                            chip_rect.top() + 4.0,
                        ),
                        Vec2::splat(20.0),
                    );
                    let id = Id::new(("deryxen_memory", "remove_exclusion", i));
                    let (resp, activated) = interactive(ui, remove_rect, id, true);
                    if activated {
                        st.remove_exclusion = Some(i);
                    }
                    let painter = ui.painter();
                    if resp.hovered() {
                        painter.rect_filled(remove_rect, CornerRadius::same(4), p.surface_hover);
                    }
                    let close_rect =
                        Rect::from_center_size(remove_rect.center(), Vec2::splat(12.0));
                    widgets::paint_icon_painter(painter.clone(), close_rect, Icon::Close, c.muted_icon);
                    if resp.has_focus() {
                        painter.rect_stroke(
                            remove_rect,
                            CornerRadius::same(4),
                            Stroke::new(1.5_f32, alpha(p.accent, 200)),
                            StrokeKind::Inside,
                        );
                    }
                }
            }

            // Input row.
            let input_top = content_top + chips_h + 12.0;
            let input_rect = Rect::from_min_size(
                Pos2::new(content_left, input_top),
                Vec2::new(input_w, 32.0),
            );
            {
                let painter = ui.painter();
                painter.rect_filled(input_rect, CornerRadius::same(RADIUS_SM), p.bg);
            }
            let edit_id = Id::new(("deryxen_memory", "exclusion_input"));
            let edit_resp = {
                let child_rect = Rect::from_min_max(
                    Pos2::new(input_rect.left() + 12.0, input_rect.top()),
                    Pos2::new(input_rect.right() - 12.0, input_rect.bottom()),
                );
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("deryxen_memory", "exclusion_input_ui"))
                        .max_rect(child_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                child.spacing_mut().item_spacing = Vec2::ZERO;
                let te = egui::TextEdit::singleline(&mut st.new_exclusion)
                    .id(edit_id)
                    .frame(false)
                    .margin(Margin::ZERO)
                    .font(font_regular(14.0))
                    .text_color(p.text)
                    .hint_text("Process name, e.g. chrome.exe")
                    .hint_text_font(font_regular(14.0))
                    .desired_width(child_rect.width());
                child.add(te)
            };
            if st.focus_popover_input {
                edit_resp.request_focus();
                st.focus_popover_input = false;
            }
            {
                let painter = ui.painter();
                let border = if edit_resp.has_focus() {
                    p.accent
                } else {
                    p.border_strong
                };
                painter.rect_stroke(
                    input_rect,
                    CornerRadius::same(RADIUS_SM),
                    Stroke::new(1.0_f32, border),
                    StrokeKind::Inside,
                );
            }
            if edit_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                st.add_clicked = true;
            }

            // Add button.
            let add_rect = Rect::from_min_size(
                Pos2::new(content_left + input_w + 8.0, input_top),
                Vec2::new(add_w, 32.0),
            );
            {
                let id = Id::new(("deryxen_memory", "add_exclusion"));
                let (resp, activated) = interactive(ui, add_rect, id, true);
                if activated {
                    st.add_clicked = true;
                }
                let painter = ui.painter();
                paint_secondary_button(
                    ui,
                    add_rect,
                    painter,
                    p,
                    c,
                    "Add",
                    Icon::Plus,
                    resp.hovered(),
                    resp.is_pointer_button_down_on(),
                    resp.has_focus(),
                    true,
                );
            }

            // Note.
            let note_top = input_top + 32.0 + 12.0;
            let painter = ui.painter();
            let icon_rect = Rect::from_min_size(
                Pos2::new(content_left + 4.0, note_top + 1.0),
                Vec2::splat(14.0),
            );
            widgets::paint_icon_painter(painter.clone(), icon_rect, Icon::Info, p.text_faint);
            painter.galley(
                Pos2::new(content_left + 4.0 + 14.0 + 8.0, note_top),
                note_g,
                p.text_muted,
            );
        });
    out_rect
}

fn paint_popover(ctx: &egui::Context, st: &mut PageState, triggers: &[Rect; 4]) {
    let key = st.popover;
    let trigger = match key {
        POPOVER_EXCLUSIONS => triggers[0],
        POPOVER_SETTINGS => triggers[1],
        POPOVER_AREAS => triggers[2],
        _ => return,
    };
    let screen = ctx.screen_rect();
    let target_w: f32 = match key {
        POPOVER_EXCLUSIONS => 560.0,
        POPOVER_SETTINGS => 480.0,
        POPOVER_AREAS => 720.0,
        _ => return,
    };
    let max_w = (screen.width() - 16.0).max(300.0);
    let width = target_w.min(max_w);
    let right = trigger.right().min(screen.right() - 8.0);
    let left = (right - width)
        .max(screen.left() + 8.0)
        .min((screen.right() - 8.0 - width).max(screen.left() + 8.0));
    let top = trigger.bottom() + 6.0;
    let pos = Pos2::new(left, top);
    let pop_rect = match key {
        POPOVER_EXCLUSIONS => paint_exclusions_popover(ctx, pos, width, st),
        POPOVER_SETTINGS => paint_settings_popover(ctx, pos, width, st),
        POPOVER_AREAS => paint_areas_popover(ctx, pos, width, st),
        _ => return,
    };

    let escape = ctx.input(|i| i.key_pressed(Key::Escape));
    let press = ctx.input(|i| {
        if i.pointer.any_pressed() {
            i.pointer.interact_pos()
        } else {
            None
        }
    });
    let mut close = escape;
    if let Some(pos) = press {
        let inside_popover = pop_rect.contains(pos);
        let inside_trigger = triggers.iter().any(|r| r.contains(pos));
        if !inside_popover && !inside_trigger {
            close = true;
        }
    }
    if close {
        st.popover = 0;
    }
}

// ---------------------------------------------------------------------------
// Screen entry point
// ---------------------------------------------------------------------------

impl DeryxenApp {
    pub(crate) fn memory_screen_ui(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let p = self.palette.clone();
        let c = CleanColors::new(&p);
        let avail = ui.available_width();

        let mut st = PageState {
            p: &p,
            c,
            mem: self.memory,
            elevated: self.elevated,
            cleaning: self.cleaning,
            areas: self.settings.cleaner.areas,
            auto_optimize: self.settings.cleaner.auto_optimize,
            run_on_low_priority: self.settings.cleaner.run_on_low_priority,
            notifications: self.settings.cleaner.notifications,
            exclusions: self.settings.cleaner.exclusions.clone(),
            new_exclusion: self.new_exclusion.clone(),
            events: self.clean_events.clone(),
            event_count: self.clean_event_count,
            history_page: self.clean_history_page,
            popover: self.memory_popover,
            focus_popover_input: false,
            settings_changed: false,
            add_clicked: false,
            remove_exclusion: None,
            request_clean: false,
            restart_elevated: false,
            history_page_target: None,
        };

        // Page header.
        let header_layout = layout_page_header(ui.painter(), &p, avail, self.cleaning);
        let (header_rect, _) =
            ui.allocate_exact_size(Vec2::new(avail, header_layout.height), Sense::hover());
        let triggers = paint_page_header(ui, header_rect, &mut st, &header_layout);
        ui.add_space(16.0);

        if !st.elevated {
            let _ = paint_admin_banner(ui, &mut st, avail);
            ui.add_space(12.0);
        }

        let _ = paint_physical_card(ui, &mut st, avail);
        ui.add_space(16.0);
        let _ = paint_info_note(ui, &mut st, avail);
        ui.add_space(16.0);
        let _ = paint_history_card(ui, &mut st, avail);

        if st.popover != 0 {
            paint_popover(ui.ctx(), &mut st, &triggers);
        }

        // Apply state back to the app.
        self.memory_popover = st.popover;
        self.settings.cleaner.areas = st.areas;
        self.settings.cleaner.auto_optimize = st.auto_optimize;
        self.settings.cleaner.run_on_low_priority = st.run_on_low_priority;
        self.settings.cleaner.notifications = st.notifications;
        self.settings.cleaner.exclusions = st.exclusions;
        self.new_exclusion = st.new_exclusion;

        let mut dirty = st.settings_changed;
        if let Some(i) = st.remove_exclusion {
            if i < self.settings.cleaner.exclusions.len() {
                self.settings.cleaner.exclusions.remove(i);
                dirty = true;
            }
        }
        if st.add_clicked {
            let name = self.new_exclusion.trim().to_string();
            if name.is_empty() {
                self.toast(
                    "Type a process name before adding it.",
                    widgets::Tone::Warning,
                );
            } else if deryxen_core::settings::is_excluded(&name, &self.settings.cleaner.exclusions)
            {
                self.toast(
                    format!("\"{name}\" is already excluded."),
                    widgets::Tone::Info,
                );
                self.new_exclusion.clear();
            } else {
                self.settings.cleaner.exclusions.push(name.clone());
                self.new_exclusion.clear();
                dirty = true;
                self.toast(
                    format!("{name} added to exclusions."),
                    widgets::Tone::Success,
                );
            }
        }
        if dirty {
            self.save_settings();
        }
        if let Some(page) = st.history_page_target {
            self.set_clean_history_page(page);
        }
        if st.restart_elevated {
            self.elevate_and_restart(ui.ctx());
        }
        if st.request_clean {
            self.request_clean("Memory Cleaner");
        }
        if self.cleaning {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
}
