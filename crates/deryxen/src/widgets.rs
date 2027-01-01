//! Reusable custom widgets. Everything here is painted with egui so the look
//! stays consistent across Windows versions and both themes.

use crate::theme::*;
use deryxen_core::battery::{ChartPoint, HistoryRange};
use deryxen_core::format;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Pos2,
    Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Dashboard,
    Memory,
    Battery,
    Settings,
    Close,
    Trash,
    ArrowDown,
    Check,
    ChevronRight,
    Bolt,
    Folder,
    Restart,
    Info,
    Wellbeing,
    ChevronLeft,
    Monitor,
    Drive,
    Shield,
    Pulse,
    Power,
    Pencil,
    Plug,
    Cpu,
    MemoryStick,
    BatteryCharging,
    HardDrive,
    FolderSearch,
    Grid,
    ShieldCheck,
    Zap,
    Activity,
    Clock,
    CircleCheck,
    CircleX,
    CircleMinus,
    CircleAlert,
    Plus,
    Gear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerGhost,
}

// ---------------------------------------------------------------------------
// Basic text and frames
// ---------------------------------------------------------------------------

pub fn label(ui: &mut Ui, text: impl Into<String>, font: FontId, color: Color32) -> Response {
    ui.add(egui::Label::new(RichText::new(text.into()).font(font).color(color)).selectable(false))
}

/// Lay out one line of text with design tracking (letter spacing in px).
pub fn layout_tracked(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    if tracking != 0.0 {
        for section in &mut job.sections {
            section.format.extra_letter_spacing = tracking;
        }
    }
    painter.layout_job(job)
}

/// Single-line label with design tracking (letter spacing in px).
pub fn label_tracked(
    ui: &mut Ui,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
    tracking: f32,
) -> Response {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    if tracking != 0.0 {
        for section in &mut job.sections {
            section.format.extra_letter_spacing = tracking;
        }
    }
    ui.add(egui::Label::new(job).selectable(false))
}

/// Linear blend between two colors (t = 0 gives `a`, t = 1 gives `b`).
pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

pub fn heading(ui: &mut Ui, text: &str, p: &Palette) {
    label(ui, text, font_semibold(26.0), p.text);
}

/// Top-level Fluent surface: one flat layer, a hairline stroke, no drop shadow.
pub fn card_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::same(16))
}

/// Quiet inset group used for lists nested inside a card. It never draws a
/// second border: the contrast step alone separates it from its parent.
pub fn group_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.surface_alt)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .inner_margin(Margin::symmetric(12, 10))
}

/// Section header: title and optional description.
pub fn section_header(
    ui: &mut Ui,
    _eyebrow_text: &str,
    title: &str,
    description: &str,
    p: &Palette,
) {
    label(ui, title, font_semibold(20.0), p.text);
    if !description.is_empty() {
        ui.add_space(2.0);
        label(ui, description, font_regular(13.0), p.text_muted);
    }
}

/// Thin divider used between rows inside a card.
pub fn row_divider(ui: &mut Ui, p: &Palette) {
    ui.add_space(10.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.divider);
    ui.add_space(10.0);
}

/// Inline loading indicator with a label.
pub fn loading_row(ui: &mut Ui, text: &str, p: &Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.spinner();
        label(ui, text, font_medium(13.5), p.text);
    });
}

pub fn card_title(ui: &mut Ui, title: &str, subtitle: Option<&str>, p: &Palette) {
    label(ui, title, font_semibold(15.0), p.text);
    if let Some(sub) = subtitle {
        label(ui, sub, font_regular(12.5), p.text_muted);
    }
}

pub fn empty_state(ui: &mut Ui, title: &str, body: &str, p: &Palette) {
    ui.add_space(8.0);
    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
    ui.painter()
        .rect_filled(icon_rect, CornerRadius::same(RADIUS_SM), p.surface_alt);
    paint_icon(ui, icon_rect.shrink(8.0), Icon::Info, p.text_faint);
    ui.add_space(8.0);
    label(ui, title, font_semibold(14.0), p.text);
    ui.add_space(2.0);
    label(ui, body, font_regular(13.0), p.text_muted);
    ui.add_space(8.0);
}

/// Rounded status pill.
pub fn pill(ui: &mut Ui, text: &str, fill: Color32, text_color: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_medium(11.5), text_color);
    let size = Vec2::new(galley.size().x + 16.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(11), fill);
    let pos = Pos2::new(
        rect.center().x - galley.size().x / 2.0,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(pos, galley, text_color);
    response
}

/// Draw a pill inline with text and custom colors in a horizontal layout.
pub fn status_pill(ui: &mut Ui, text: &str, tone: Tone, p: &Palette) -> Response {
    let (fill, color) = match tone {
        Tone::Accent => (p.accent_soft, p.accent_text),
        Tone::Info => (p.info_soft, p.info),
        Tone::Success => (p.success_soft, p.success),
        Tone::Warning => (p.warning_soft, p.warning),
        Tone::Danger => (p.danger_soft, p.danger),
        Tone::Neutral => (p.surface_alt, p.text_muted),
    };
    pill(ui, text, fill, color)
}

/// Rounded status pill with a leading icon, as used in the top bar and cards.
/// Design: 28 px tall, 10 px side padding, 6 px gap, 12 px icon, 1 px outline.
pub fn icon_pill(ui: &mut Ui, icon: Icon, text: &str, tone: Tone, p: &Palette) -> Response {
    let (fill, color) = tone_colors(tone, p);
    let icon_color = tone_solid(tone, p);
    let border = tone_border(tone, p);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_medium(12.0), color);
    let height = 28.0_f32;
    let icon_w = 12.0_f32;
    let gap = 6.0_f32;
    let pad = 10.0_f32;
    let size = Vec2::new(galley.size().x + icon_w + gap + pad * 2.0, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(14), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + pad + icon_w / 2.0, rect.center().y),
        Vec2::splat(icon_w),
    );
    paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, icon_color);
    let pos = Pos2::new(
        rect.left() + pad + icon_w + gap,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(pos, galley, color);
    response
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Accent,
    Info,
    Success,
    Warning,
    Danger,
    Neutral,
}

pub fn tone_colors(tone: Tone, p: &Palette) -> (Color32, Color32) {
    // Design pills pair a deep tinted fill with a lighter text tone and a
    // solid-tone icon (warning-700 text on warning-600 icon, and so on).
    let (fill, solid) = match tone {
        Tone::Accent => (p.accent_soft, p.accent),
        Tone::Info => (p.info_soft, p.info),
        Tone::Success => (p.success_soft, p.success),
        Tone::Warning => (p.warning_soft, p.warning),
        Tone::Danger => (p.danger_soft, p.danger),
        Tone::Neutral => (p.surface, p.text_muted),
    };
    let text = if tone == Tone::Neutral {
        if p.is_dark {
            blend(p.text_muted, p.text, 0.55)
        } else {
            p.text_muted
        }
    } else if p.is_dark {
        blend(solid, Color32::WHITE, 0.30)
    } else if tone == Tone::Accent || tone == Tone::Info {
        p.accent_text
    } else {
        solid
    };
    (fill, text)
}

/// Solid tone color used for pill icons and progress fills.
pub fn tone_solid(tone: Tone, p: &Palette) -> Color32 {
    match tone {
        Tone::Accent => p.accent,
        Tone::Info => p.accent,
        Tone::Success => p.success,
        Tone::Warning => p.warning,
        Tone::Danger => p.danger,
        Tone::Neutral => p.text_muted,
    }
}

/// 1 px outline that belongs to a tone (design-y200 borders, neutral-300 for neutral).
pub fn tone_border(tone: Tone, p: &Palette) -> Color32 {
    match tone {
        Tone::Accent => p.brand_border_strong,
        Tone::Info => p.brand_border,
        Tone::Success => blend(p.success_soft, p.success, 0.12),
        Tone::Warning => blend(p.warning_soft, p.warning, 0.12),
        Tone::Danger => blend(p.danger_soft, p.danger, 0.14),
        Tone::Neutral => p.border_strong,
    }
}

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

#[allow(clippy::if_same_then_else)]
fn button_colors(
    kind: BtnKind,
    p: &Palette,
    hovered: bool,
    pressed: bool,
    enabled: bool,
) -> (Color32, Color32, Option<Stroke>) {
    let (fill, text, border) = match kind {
        BtnKind::Primary => (
            if pressed {
                p.accent_hover
            } else if hovered {
                p.accent_hover
            } else {
                p.accent
            },
            p.on_accent,
            None,
        ),
        BtnKind::Secondary => (
            if pressed {
                p.surface_strong
            } else if hovered {
                p.surface_hover
            } else {
                p.surface_alt
            },
            p.text,
            Some(Stroke::new(
                1.0_f32,
                if hovered { p.border_strong } else { p.border },
            )),
        ),
        BtnKind::Ghost => (
            if hovered || pressed {
                p.surface_hover
            } else {
                Color32::TRANSPARENT
            },
            if hovered { p.text } else { p.text_muted },
            None,
        ),
        BtnKind::Danger => (
            if hovered || pressed {
                p.danger
            } else {
                p.danger
            },
            if p.is_dark {
                Color32::from_rgb(40, 12, 16)
            } else {
                Color32::WHITE
            },
            None,
        ),
        BtnKind::DangerGhost => (
            if hovered || pressed {
                p.danger_soft
            } else {
                Color32::TRANSPARENT
            },
            p.danger,
            None,
        ),
    };
    if !enabled {
        return (
            if kind == BtnKind::Primary {
                alpha(p.accent, 70)
            } else if kind == BtnKind::DangerGhost || kind == BtnKind::Ghost {
                Color32::TRANSPARENT
            } else {
                alpha(p.surface_alt, 120)
            },
            alpha(
                if kind == BtnKind::Primary {
                    p.on_accent
                } else {
                    p.text
                },
                if p.is_dark { 130 } else { 110 },
            ),
            border.map(|s| Stroke::new(s.width, alpha(s.color, 90))),
        );
    }
    (fill, text, border)
}

pub fn button(ui: &mut Ui, text: &str, kind: BtnKind, p: &Palette, enabled: bool) -> Response {
    button_ex(ui, text, None, kind, p, enabled, 0.0)
}

pub fn button_ex(
    ui: &mut Ui,
    text: &str,
    icon: Option<Icon>,
    kind: BtnKind,
    p: &Palette,
    enabled: bool,
    min_width: f32,
) -> Response {
    button_impl(ui, text, icon, kind, p, enabled, min_width, false)
}

/// Full-width button that fills the available row width.
pub fn button_wide(
    ui: &mut Ui,
    text: &str,
    icon: Option<Icon>,
    kind: BtnKind,
    p: &Palette,
    enabled: bool,
) -> Response {
    button_impl(ui, text, icon, kind, p, enabled, 0.0, true)
}

#[allow(clippy::too_many_arguments)]
fn button_impl(
    ui: &mut Ui,
    text: &str,
    icon: Option<Icon>,
    kind: BtnKind,
    p: &Palette,
    enabled: bool,
    min_width: f32,
    fill_width: bool,
) -> Response {
    let font = font_medium(14.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, p.text);
    let icon_w = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() { 8.0 } else { 0.0 };
    let pad = 12.0;
    let width = if fill_width {
        ui.available_width().max(40.0)
    } else {
        (galley.size().x + icon_w + gap + pad * 2.0)
            .max(min_width)
            .max(40.0)
    };
    let height = 32.0;
    let radius = RADIUS_SM;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, text_color, border) = button_colors(kind, p, hovered, pressed, enabled);
    let painter = ui.painter();
    let press_nudge = if pressed { 0.5 } else { 0.0 };
    let body = rect.translate(Vec2::new(0.0, press_nudge));
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(body, CornerRadius::same(radius), fill);
    }
    if let Some(stroke) = border {
        painter.rect_stroke(body, CornerRadius::same(radius), stroke, StrokeKind::Inside);
    }
    let content_w = galley.size().x + icon_w + gap;
    let start_x = rect.center().x - content_w / 2.0;
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_w / 2.0, rect.center().y),
            Vec2::splat(14.0),
        );
        paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, text_color);
    }
    let text_pos = Pos2::new(
        start_x + icon_w + gap,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(text_pos, galley, text_color);
    if enabled && response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(RADIUS_MD),
            Stroke::new(1.5_f32, p.accent),
            StrokeKind::Outside,
        );
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Full-width action button for the Overview Quick actions card.
/// Design: the primary style is 40 px tall with centred icon and label; the
/// secondary rows are 36 px tall with a left-aligned 14 px icon and label.
pub fn quick_button(
    ui: &mut Ui,
    text: &str,
    icon: Icon,
    kind: BtnKind,
    p: &Palette,
    enabled: bool,
) -> Response {
    let font = font_medium(14.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, p.text);
    let width = ui.available_width().max(40.0);
    let height = if kind == BtnKind::Primary { 40.0 } else { 36.0 };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, text_color, border) = button_colors(kind, p, hovered, pressed, enabled);
    let painter = ui.painter();
    let radius = CornerRadius::same(RADIUS_SM);
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, radius, fill);
    }
    if let Some(stroke) = border {
        painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
    }
    if kind == BtnKind::Primary {
        let content_w = galley.size().x + 14.0 + 8.0;
        let start_x = rect.center().x - content_w / 2.0;
        let icon_rect =
            Rect::from_center_size(Pos2::new(start_x + 7.0, rect.center().y), Vec2::splat(14.0));
        paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, text_color);
        painter.galley(
            Pos2::new(
                start_x + 14.0 + 8.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            text_color,
        );
    } else {
        let icon_color = if p.is_dark {
            blend(p.text_muted, p.text, 0.5)
        } else {
            text_color
        };
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 19.0, rect.center().y),
            Vec2::splat(14.0),
        );
        paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, icon_color);
        painter.galley(
            Pos2::new(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0),
            galley,
            text_color,
        );
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    tooltip: &str,
    p: &Palette,
    enabled: bool,
    tone: Tone,
) -> Response {
    let size = 28.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    let hovered = enabled && response.hovered();
    let (_, color) = tone_colors(tone, p);
    let display_color = if enabled { color } else { alpha(color, 80) };
    if hovered {
        let (bg, _) = tone_colors(tone, p);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SM), bg);
    }
    paint_icon_painter(
        ui.painter().with_clip_rect(rect),
        rect.shrink(7.0),
        icon,
        if hovered { color } else { display_color },
    );
    if enabled && response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.5_f32, p.accent),
            StrokeKind::Inside,
        );
    }
    if enabled {
        response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tooltip)
    } else {
        response
    }
}

// ---------------------------------------------------------------------------
// Toggle, checkbox, segmented control
// ---------------------------------------------------------------------------

pub fn toggle(ui: &mut Ui, on: &mut bool, p: &Palette) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(40.0, 20.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, *on, MOTION_STANDARD);
    let track = if *on {
        if response.hovered() {
            p.accent_hover
        } else {
            p.accent
        }
    } else if response.hovered() {
        p.border_strong
    } else {
        p.surface_strong
    };
    let stroke = if *on {
        Stroke::NONE
    } else {
        Stroke::new(1.0_f32, p.border_strong)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), track);
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, CornerRadius::same(10), stroke, StrokeKind::Inside);
    }
    let knob_x = rect.left() + 10.0 + (rect.width() - 20.0) * t;
    let knob_color = if *on {
        p.on_accent
    } else if p.is_dark {
        p.text_muted
    } else {
        Color32::from_rgb(92, 92, 92)
    };
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), 6.0, knob_color);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(12),
            Stroke::new(1.5_f32, alpha(p.accent, 180)),
            StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn check_box(ui: &mut Ui, checked: &mut bool, p: &Palette) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let hovered = response.hovered();
    if *checked {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(4),
            if hovered { p.accent_hover } else { p.accent },
        );
        paint_icon_painter(
            ui.painter().with_clip_rect(rect),
            rect.shrink(4.0),
            Icon::Check,
            p.on_accent,
        );
    } else {
        let fill = if hovered {
            p.surface_hover
        } else {
            p.surface_alt
        };
        ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, if hovered { p.accent } else { p.border_strong }),
            StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.5_f32, alpha(p.accent, 190)),
            StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A row with title, description and a toggle on the right. Returns true when toggled.
pub fn toggle_row(ui: &mut Ui, title: &str, description: &str, on: &mut bool, p: &Palette) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let toggle_w = 42.0 + 12.0;
        let text_w = (ui.available_width() - toggle_w).max(120.0);
        ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_w);
            label(ui, title, font_medium(14.0), p.text);
            if !description.is_empty() {
                label(ui, description, font_regular(12.0), p.text_muted);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if toggle(ui, on, p).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Segmented selector. Returns true when the selection changed.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    options: &[(T, &str)],
    selected: &mut T,
    p: &Palette,
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(p.surface_alt)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (value, text) in options {
                    let active = *selected == *value;
                    let text_color = if active { p.on_accent } else { p.text_muted };
                    let galley = ui.painter().layout_no_wrap(
                        (*text).to_string(),
                        font_medium(12.5),
                        text_color,
                    );
                    let size = Vec2::new((galley.size().x + 24.0).max(54.0), 26.0);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    let hovered = response.hovered();
                    if active {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(4),
                            if hovered { p.accent_hover } else { p.accent },
                        );
                    } else if hovered {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(4), p.surface_hover);
                    }
                    let pos = Pos2::new(
                        rect.center().x - galley.size().x / 2.0,
                        rect.center().y - galley.size().y / 2.0,
                    );
                    ui.painter().galley(pos, galley, text_color);
                    if response.clicked() && !active {
                        *selected = *value;
                        changed = true;
                    }
                    if response.has_focus() {
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(4),
                            Stroke::new(1.5_f32, p.accent),
                            StrokeKind::Inside,
                        );
                    }
                    let _ = response.on_hover_cursor(CursorIcon::PointingHand);
                }
            });
        });
    changed
}

// ---------------------------------------------------------------------------
// Bars and gauges
// ---------------------------------------------------------------------------

pub fn progress_bar(
    ui: &mut Ui,
    fraction: f32,
    color: Color32,
    p: &Palette,
    height: f32,
    width: f32,
) -> Response {
    let w = if width <= 0.0 {
        ui.available_width()
    } else {
        width
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    let radius = CornerRadius::same((height / 2.0).round().clamp(1.0, 4.0) as u8);
    ui.painter().rect_filled(rect, radius, p.gauge_track);
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.0 {
        let fill_w = (rect.width() * f).max(height);
        let fill_rect =
            Rect::from_min_size(rect.min, Vec2::new(fill_w.min(rect.width()), rect.height()));
        ui.painter().rect_filled(fill_rect, radius, color);
    }
    response
}

pub struct GaugeText<'a> {
    pub eyebrow: &'a str,
    pub value: &'a str,
    pub sub: &'a str,
}

/// A 270-degree instrument gauge with tick marks and centred text.
pub fn arc_gauge(
    ui: &mut Ui,
    size: f32,
    fraction: f32,
    color: Color32,
    p: &Palette,
    text: GaugeText<'_>,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    let stroke_w = (size * 0.062).clamp(7.0, 13.0);
    let radius = size / 2.0 - stroke_w / 2.0 - 9.0;
    let f = fraction.clamp(0.0, 1.0);
    const START: f32 = 135.0;
    const SWEEP: f32 = 270.0;

    let arc_points = |from_deg: f32, to_deg: f32| -> Vec<Pos2> {
        let steps = (((to_deg - from_deg).abs() / 3.0).ceil() as usize).max(2);
        (0..=steps)
            .map(|i| {
                let deg = from_deg + (to_deg - from_deg) * (i as f32 / steps as f32);
                let rad = deg.to_radians();
                Pos2::new(center.x + radius * rad.cos(), center.y + radius * rad.sin())
            })
            .collect()
    };

    // Track.
    let track_pts = arc_points(START, START + SWEEP);
    painter.add(Shape::line(
        track_pts.clone(),
        Stroke::new(stroke_w, p.gauge_track),
    ));
    painter.circle_filled(track_pts[0], stroke_w / 2.0, p.gauge_track);
    painter.circle_filled(*track_pts.last().unwrap(), stroke_w / 2.0, p.gauge_track);

    // Tick marks at 0, 25, 50, 75 and 100 percent.
    for i in 0..=4 {
        let deg = (START + SWEEP * i as f32 / 4.0).to_radians();
        let inner = radius + stroke_w / 2.0 + 3.0;
        let outer = inner + 4.0;
        let a = Pos2::new(center.x + inner * deg.cos(), center.y + inner * deg.sin());
        let b = Pos2::new(center.x + outer * deg.cos(), center.y + outer * deg.sin());
        painter.line_segment([a, b], Stroke::new(1.6_f32, p.border_strong));
    }

    // Value arc.
    if f > 0.001 {
        let end = START + SWEEP * f;
        let pts = arc_points(START, end);
        painter.add(Shape::line(pts.clone(), Stroke::new(stroke_w, color)));
        painter.circle_filled(pts[0], stroke_w / 2.0, color);
        painter.circle_filled(*pts.last().unwrap(), stroke_w / 2.0, color);
    } else {
        let rad = START.to_radians();
        let pt = Pos2::new(center.x + radius * rad.cos(), center.y + radius * rad.sin());
        painter.circle_filled(pt, stroke_w / 2.0, color);
    }

    // Centre text.
    painter.text(
        Pos2::new(center.x, center.y - size * 0.145),
        Align2::CENTER_CENTER,
        text.eyebrow,
        font_medium(12.0),
        p.text_muted,
    );
    painter.text(
        Pos2::new(center.x, center.y + size * 0.005),
        Align2::CENTER_CENTER,
        text.value,
        font_semibold((size * 0.205).clamp(26.0, 44.0)),
        p.text,
    );
    painter.text(
        Pos2::new(center.x, center.y + size * 0.15),
        Align2::CENTER_CENTER,
        text.sub,
        font_regular(12.5),
        p.text_muted,
    );
    response
}

// ---------------------------------------------------------------------------
// Battery history chart
// ---------------------------------------------------------------------------

/// Line + area chart for percent over time. Gaps stay as real gaps.
#[allow(clippy::needless_range_loop)]
pub fn battery_chart(
    ui: &mut Ui,
    points: &[ChartPoint],
    range: HistoryRange,
    p: &Palette,
    height: f32,
) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 36.0, rect.top() + 10.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 24.0),
    );
    if points.is_empty() || plot.width() <= 10.0 || plot.height() <= 10.0 {
        return response;
    }

    // Horizontal grid + percent labels.
    for pct in [0.0f32, 25.0, 50.0, 75.0, 100.0] {
        let y = plot.bottom() - pct / 100.0 * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, if pct == 0.0 { p.border } else { p.divider }),
        );
        painter.text(
            Pos2::new(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format!("{pct:.0}"),
            font_mono(10.0),
            p.text_faint,
        );
    }

    let n = points.len();
    let x_at = |i: usize| -> f32 { plot.left() + (i as f32 + 0.5) / n as f32 * plot.width() };
    let y_at = |pct: f32| -> f32 { plot.bottom() - pct.clamp(0.0, 100.0) / 100.0 * plot.height() };

    // Time labels.
    let label_fmt = match range {
        HistoryRange::Day => "%H:%M",
        HistoryRange::Week => "%a %H:%M",
        HistoryRange::Month => "%d %b",
    };
    let label_indices = [0usize, n / 4, n / 2, (3 * n) / 4, n.saturating_sub(1)];
    for (k, idx) in label_indices.iter().enumerate() {
        if *idx >= n {
            continue;
        }
        let ts = if *idx == 0 && n > 1 {
            points[*idx].start_ts
        } else if *idx == n - 1 {
            points[*idx].end_ts
        } else {
            (points[*idx].start_ts + points[*idx].end_ts) / 2
        };
        let text = format::timestamp(ts, label_fmt);
        let x = if k == 0 {
            plot.left() + 4.0
        } else if k == label_indices.len() - 1 {
            plot.right() - 4.0
        } else {
            x_at(*idx)
        };
        let align = if k == 0 {
            Align2::LEFT_CENTER
        } else if k == label_indices.len() - 1 {
            Align2::RIGHT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        painter.text(
            Pos2::new(x, plot.bottom() + 13.0),
            align,
            text,
            font_mono(10.0),
            p.text_faint,
        );
    }

    // Hovered bucket.
    let hovered_idx = response.hover_pos().and_then(|pos| {
        if !plot.contains(pos) {
            None
        } else {
            let i = (((pos.x - plot.left()) / plot.width()) * n as f32).floor() as isize;
            let i = i.clamp(0, n as isize - 1) as usize;
            if points[i].avg_percent.is_some() {
                Some(i)
            } else {
                None
            }
        }
    });

    // Area + line for each adjacent pair of buckets that both have data.
    for i in 0..n.saturating_sub(1) {
        let (Some(a), Some(b)) = (points[i].avg_percent, points[i + 1].avg_percent) else {
            continue;
        };
        let a_pos = Pos2::new(x_at(i), y_at(a));
        let b_pos = Pos2::new(x_at(i + 1), y_at(b));
        let on_battery = points[i].on_battery_fraction.is_some_and(|f| f > 0.5);
        let line_color = if on_battery { p.info } else { p.accent };
        let fill_color = if on_battery {
            alpha(p.info, 22)
        } else {
            alpha(p.accent, 24)
        };
        painter.add(Shape::convex_polygon(
            vec![
                a_pos,
                b_pos,
                Pos2::new(b_pos.x, plot.bottom()),
                Pos2::new(a_pos.x, plot.bottom()),
            ],
            fill_color,
            Stroke::NONE,
        ));
        painter.line_segment([a_pos, b_pos], Stroke::new(2.2_f32, line_color));
    }

    // Markers at every bucket with data.
    for i in 0..n {
        if let Some(v) = points[i].avg_percent {
            let pos = Pos2::new(x_at(i), y_at(v));
            let radius = if hovered_idx == Some(i) { 4.6 } else { 2.5 };
            painter.circle_filled(pos, radius + 1.5, p.surface);
            painter.circle_filled(
                pos,
                radius,
                if hovered_idx == Some(i) {
                    p.text
                } else {
                    p.accent
                },
            );
        }
    }

    // Hover marker + readout.
    if let Some(i) = hovered_idx {
        let v = points[i].avg_percent.unwrap_or(0.0);
        let pos = Pos2::new(x_at(i), y_at(v));
        painter.line_segment(
            [
                Pos2::new(pos.x, plot.top()),
                Pos2::new(pos.x, plot.bottom()),
            ],
            Stroke::new(1.0_f32, alpha(p.text_muted, 110)),
        );
        let ts = (points[i].start_ts + points[i].end_ts) / 2;
        let source = match points[i].on_battery_fraction {
            Some(f) if f > 0.5 => "on battery",
            Some(_) => "on AC",
            None => "source unknown",
        };
        let readout = format!(
            "{}, {:.0}%, {}",
            format::timestamp(
                ts,
                if range == HistoryRange::Day {
                    "%H:%M"
                } else {
                    "%d %b %H:%M"
                }
            ),
            v,
            source
        );
        let galley = painter.layout_no_wrap(readout, font_mono_medium(11.5), p.text);
        let box_rect = Rect::from_min_size(
            Pos2::new(plot.left() + 8.0, plot.top() + 6.0),
            galley.size() + Vec2::new(18.0, 10.0),
        );
        painter.rect_filled(box_rect, CornerRadius::same(RADIUS_SM), p.surface);
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.0_f32, p.border_strong),
            StrokeKind::Inside,
        );
        painter.galley(box_rect.min + Vec2::new(9.0, 5.0), galley, p.text);
    }

    response
}

/// Seven-day screen-time bar chart (Monday to Sunday). Each bar can be clicked
/// to select that day. Returns the clicked day, ignoring future days.
#[allow(clippy::needless_range_loop)]
pub fn week_bar_chart(
    ui: &mut Ui,
    days: &[(chrono::NaiveDate, i64)],
    selected: chrono::NaiveDate,
    today: chrono::NaiveDate,
    p: &Palette,
    height: f32,
) -> Option<chrono::NaiveDate> {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let painter = ui.painter().with_clip_rect(rect);
    if days.is_empty() || rect.width() < 140.0 || rect.height() < 100.0 {
        return None;
    }
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 46.0, rect.top() + 20.0),
        Pos2::new(rect.right() - 6.0, rect.bottom() - 38.0),
    );
    let max_ms = days.iter().map(|(_, ms)| (*ms).max(0)).max().unwrap_or(0);
    let top = nice_time_ceiling(max_ms);

    // Grid lines and time labels (0, half and top).
    for step in 0..=2 {
        let frac = step as f32 / 2.0;
        let y = plot.bottom() - frac * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, if step == 0 { p.border } else { p.divider }),
        );
        let value = (top as f64 * frac as f64) as i64;
        painter.text(
            Pos2::new(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format::screen_time(value),
            font_mono(9.5),
            p.text_faint,
        );
    }

    let n = days.len() as f32;
    let slot_w = plot.width() / n;
    let bar_w = (slot_w * 0.42).clamp(14.0, 34.0);
    let in_plot_x = |x: f32| x >= plot.left() && x <= plot.right();
    let hovered_idx = response.hover_pos().and_then(|pos| {
        if in_plot_x(pos.x) && pos.y >= rect.top() && pos.y <= rect.bottom() {
            let i = ((pos.x - plot.left()) / slot_w).floor() as isize;
            Some(i.clamp(0, days.len() as isize - 1) as usize)
        } else {
            None
        }
    });

    let mut clicked = None;
    if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            if in_plot_x(pos.x) && pos.y >= rect.top() && pos.y <= rect.bottom() {
                let i = (((pos.x - plot.left()) / slot_w).floor() as isize)
                    .clamp(0, days.len() as isize - 1) as usize;
                if days[i].0 <= today {
                    clicked = Some(days[i].0);
                }
            }
        }
    }

    for (i, (day, ms)) in days.iter().enumerate() {
        let center_x = plot.left() + (i as f32 + 0.5) * slot_w;
        let future = *day > today;
        let is_selected = *day == selected;
        let is_hovered = hovered_idx == Some(i) && !future;
        if is_selected || is_hovered {
            let slot = Rect::from_min_max(
                Pos2::new(center_x - slot_w * 0.44, plot.top() - 4.0),
                Pos2::new(center_x + slot_w * 0.44, plot.bottom()),
            );
            painter.rect_filled(
                slot,
                CornerRadius::same(RADIUS_SM),
                if is_selected {
                    p.accent_soft
                } else {
                    p.surface_alt
                },
            );
        }

        let frac = if top > 0 {
            (*ms as f32 / top as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let bar_h = (frac * plot.height()).max(if *ms > 0 { 4.0 } else { 0.0 });
        let bar = Rect::from_min_max(
            Pos2::new(center_x - bar_w / 2.0, plot.bottom() - bar_h),
            Pos2::new(center_x + bar_w / 2.0, plot.bottom()),
        );
        if bar_h > 0.0 {
            let color = if future {
                alpha(p.accent, 70)
            } else if is_selected {
                p.accent
            } else if is_hovered {
                p.accent_hover
            } else {
                alpha(p.accent, if p.is_dark { 170 } else { 140 })
            };
            painter.rect_filled(
                bar,
                CornerRadius {
                    nw: 4,
                    ne: 4,
                    sw: 0,
                    se: 0,
                },
                color,
            );
        } else if !future {
            let base = Rect::from_min_max(
                Pos2::new(center_x - bar_w / 2.0, plot.bottom() - 2.0),
                Pos2::new(center_x + bar_w / 2.0, plot.bottom()),
            );
            painter.rect_filled(base, CornerRadius::same(1), p.gauge_track);
        }

        // Duration label above the selected or hovered bar.
        if (is_selected || is_hovered) && *ms > 0 {
            let y = (plot.bottom() - bar_h - 3.0).max(rect.top() + 11.0);
            painter.text(
                Pos2::new(center_x, y),
                Align2::CENTER_BOTTOM,
                format::screen_time(*ms),
                font_mono_medium(10.0),
                if is_selected { p.text } else { p.text_muted },
            );
        }

        // Weekday and date labels.
        painter.text(
            Pos2::new(center_x, plot.bottom() + 8.0),
            Align2::CENTER_TOP,
            day.format("%a").to_string(),
            if is_selected {
                font_medium(11.5)
            } else {
                font_regular(11.5)
            },
            if future {
                alpha(p.text_faint, 120)
            } else if is_selected {
                p.text
            } else {
                p.text_muted
            },
        );
        painter.text(
            Pos2::new(center_x, plot.bottom() + 25.0),
            Align2::CENTER_TOP,
            day.format("%d %b").to_string(),
            font_regular(10.0),
            if is_selected {
                p.accent_text
            } else {
                p.text_faint
            },
        );
    }

    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if let Some(i) = hovered_idx {
        let (day, ms) = &days[i];
        let text = format!(
            "{}, {}",
            day.format("%a %d %b"),
            if *day > today {
                "not yet".to_string()
            } else {
                format::screen_time(*ms)
            }
        );
        let _ = response.on_hover_text(text);
    }
    clicked
}

/// Smallest clean upper bound for a screen-time axis, in milliseconds.
fn nice_time_ceiling(max_ms: i64) -> i64 {
    const STEPS: [i64; 10] = [
        1_800_000,  // 30m
        3_600_000,  // 1h
        7_200_000,  // 2h
        10_800_000, // 3h
        14_400_000, // 4h
        21_600_000, // 6h
        28_800_000, // 8h
        43_200_000, // 12h
        57_600_000, // 16h
        86_400_000, // 24h
    ];
    if max_ms <= 0 {
        return 3_600_000;
    }
    for step in STEPS {
        if max_ms <= step {
            return step;
        }
    }
    ((max_ms + 3_599_999) / 3_600_000) * 3_600_000
}

/// Horizontal stacked breakdown bar for one day's application usage.
pub fn stacked_bar(
    ui: &mut Ui,
    segments: &[(String, i64, Color32)],
    p: &Palette,
    height: f32,
) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let radius = CornerRadius::same((height / 2.0).round().clamp(2.0, 6.0) as u8);
    ui.painter().rect_filled(rect, radius, p.gauge_track);
    let total: i64 = segments.iter().map(|(_, ms, _)| (*ms).max(0)).sum();
    if total <= 0 || rect.width() <= 2.0 {
        return response;
    }
    let visible: Vec<&(String, i64, Color32)> =
        segments.iter().filter(|(_, ms, _)| *ms > 0).collect();
    let gap = 2.0_f32;
    let mut x = rect.left();
    for (i, (_, ms, color)) in visible.iter().enumerate() {
        let frac = *ms as f32 / total as f32;
        let full_w = frac * rect.width();
        let w = if i + 1 == visible.len() {
            rect.right() - x
        } else {
            (full_w - gap).max(2.0)
        };
        let w = w.min(rect.right() - x).max(0.0);
        if w > 0.5 {
            let seg = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, rect.height()));
            ui.painter().rect_filled(seg, CornerRadius::same(2), *color);
        }
        x = (x + full_w).min(rect.right());
    }
    response
}

/// Sidebar navigation item. Returns the click response.
pub fn nav_item(ui: &mut Ui, text: &str, icon: Icon, selected: bool, p: &Palette) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    let hovered = response.hovered();
    let t_hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), hovered, MOTION_FAST);
    let t_sel = ui
        .ctx()
        .animate_bool_with_time(response.id.with("sel"), selected, MOTION_STANDARD);
    let painter = ui.painter();
    // Design rows: 36 px tall, 6 px corners, neutral-100 hover and neutral-200
    // selected fill with a 3 x 16 px accent bar.
    if t_hover > 0.0 && !selected {
        painter.rect_filled(
            rect,
            CornerRadius::same(RADIUS_SM),
            alpha(p.surface, (t_hover * 255.0) as u8),
        );
    }
    if t_sel > 0.0 {
        painter.rect_filled(
            rect,
            CornerRadius::same(RADIUS_SM),
            alpha(p.surface_alt, (t_sel * 255.0) as u8),
        );
        let pill = Rect::from_min_size(
            rect.left_top() + Vec2::new(12.0, (rect.height() - 16.0) / 2.0),
            Vec2::new(3.0, 16.0),
        );
        painter.rect_filled(
            pill,
            CornerRadius::same(2),
            alpha(p.accent, (t_sel * 255.0) as u8),
        );
    }
    let color = if selected || hovered {
        p.text
    } else {
        p.text_muted
    };
    let soft_icon = blend(p.text_muted, p.text, 0.5);
    // The selected row carries the accent bar, so its icon and label sit
    // further right, like the design reference.
    let (icon_x, text_x) = if selected {
        (rect.left() + 35.0, rect.left() + 55.0)
    } else {
        (rect.left() + 20.0, rect.left() + 40.0)
    };
    let icon_color = if selected {
        p.accent
    } else if hovered {
        soft_icon
    } else {
        p.text_faint
    };
    let icon_rect = Rect::from_center_size(Pos2::new(icon_x, rect.center().y), Vec2::splat(16.0));
    paint_icon_painter(painter.with_clip_rect(rect), icon_rect, icon, icon_color);
    painter.galley(
        Pos2::new(text_x, rect.center().y - 10.0),
        layout_tracked(
            painter,
            text,
            if selected {
                font_medium(14.0)
            } else {
                font_regular(14.0)
            },
            color,
            0.0,
        ),
        color,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.5_f32, p.accent),
            StrokeKind::Inside,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

// ---------------------------------------------------------------------------
// Icons
// ---------------------------------------------------------------------------

pub fn paint_icon(ui: &Ui, rect: Rect, icon: Icon, color: Color32) {
    paint_icon_painter(ui.painter().with_clip_rect(rect), rect, icon, color);
}

pub fn paint_icon_painter(painter: egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let w = rect.width();
    let stroke = Stroke::new((w * 0.095).clamp(1.4, 2.4), color);
    let pt = |x: f32, y: f32| -> Pos2 { Pos2::new(rect.left() + x * w, rect.top() + y * w) };
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([pt(a.0, a.1), pt(b.0, b.1)], stroke);
    };
    let polyline = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|(x, y)| pt(*x, *y)).collect();
        painter.add(Shape::line(pts, stroke));
    };
    let boxed = |x1: f32, y1: f32, x2: f32, y2: f32, rad: f32, filled: bool| {
        let r = Rect::from_min_max(pt(x1, y1), pt(x2, y2));
        let cr = CornerRadius::same(((r.width() * rad).round() as u8).max(1));
        if filled {
            painter.rect_filled(r, cr, color);
        } else {
            painter.rect_stroke(r, cr, stroke, StrokeKind::Inside);
        }
    };
    // Lucide icons are authored on a 24 x 24 view box; these map that space
    // into the target rect.
    let v = |x: f32, y: f32| -> Pos2 { pt(x / 24.0, y / 24.0) };
    let vline = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([v(a.0, a.1), v(b.0, b.1)], stroke);
    };
    let vpoly = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|(x, y)| v(*x, *y)).collect();
        painter.add(Shape::line(pts, stroke));
    };

    match icon {
        Icon::Dashboard => {
            boxed(0.10, 0.10, 0.43, 0.43, 0.16, true);
            boxed(0.57, 0.10, 0.90, 0.43, 0.16, true);
            boxed(0.10, 0.57, 0.43, 0.90, 0.16, true);
            boxed(0.57, 0.57, 0.90, 0.90, 0.16, true);
        }
        Icon::Memory => {
            boxed(0.27, 0.27, 0.73, 0.73, 0.14, false);
            boxed(0.42, 0.42, 0.58, 0.58, 0.12, true);
            for t in [0.36f32, 0.50, 0.64] {
                line((t, 0.08), (t, 0.27));
                line((t, 0.73), (t, 0.92));
                line((0.08, t), (0.27, t));
                line((0.73, t), (0.92, t));
            }
        }
        Icon::Battery => {
            boxed(0.07, 0.30, 0.81, 0.72, 0.22, false);
            boxed(0.86, 0.42, 0.95, 0.60, 0.3, true);
            boxed(0.16, 0.39, 0.52, 0.63, 0.14, true);
        }
        Icon::Settings => {
            let center = pt(0.5, 0.5);
            painter.circle_stroke(center, w * 0.21, stroke);
            painter.circle_filled(center, w * 0.07, color);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::FRAC_PI_4;
                let inner = 0.31 * w;
                let outer = 0.43 * w;
                line(
                    (0.5 + inner / w * angle.cos(), 0.5 + inner / w * angle.sin()),
                    (0.5 + outer / w * angle.cos(), 0.5 + outer / w * angle.sin()),
                );
            }
        }
        Icon::Close => {
            line((0.22, 0.22), (0.78, 0.78));
            line((0.78, 0.22), (0.22, 0.78));
        }
        Icon::Trash => {
            line((0.16, 0.26), (0.84, 0.26));
            polyline(&[(0.38, 0.26), (0.40, 0.14), (0.60, 0.14), (0.62, 0.26)]);
            polyline(&[(0.24, 0.26), (0.28, 0.87), (0.72, 0.87), (0.76, 0.26)]);
            line((0.42, 0.40), (0.43, 0.74));
            line((0.58, 0.40), (0.57, 0.74));
        }
        Icon::ArrowDown => {
            polyline(&[(0.22, 0.38), (0.5, 0.66), (0.78, 0.38)]);
        }
        Icon::Check => {
            polyline(&[(0.16, 0.52), (0.40, 0.76), (0.84, 0.24)]);
        }
        Icon::ChevronRight => {
            polyline(&[(0.36, 0.18), (0.66, 0.5), (0.36, 0.82)]);
        }
        Icon::Bolt => {
            polyline(&[
                (0.58, 0.08),
                (0.22, 0.55),
                (0.47, 0.55),
                (0.40, 0.92),
                (0.79, 0.43),
                (0.53, 0.43),
                (0.58, 0.08),
            ]);
        }
        Icon::Cpu => {
            boxed(0.26, 0.26, 0.74, 0.74, 0.16, false);
            boxed(0.41, 0.41, 0.59, 0.59, 0.14, true);
            for t in [0.37f32, 0.50, 0.63] {
                line((t, 0.08), (t, 0.26));
                line((t, 0.74), (t, 0.92));
                line((0.08, t), (0.26, t));
                line((0.74, t), (0.92, t));
            }
        }
        Icon::MemoryStick => {
            // Lucide memory-stick: body 2..22 x 5..17, bus line at 15, pins.
            vpoly(&[
                (4.0, 5.0),
                (20.0, 5.0),
                (21.4, 5.6),
                (22.0, 7.0),
                (22.0, 15.0),
                (21.4, 16.4),
                (20.0, 17.0),
                (4.0, 17.0),
                (2.6, 16.4),
                (2.0, 15.0),
                (2.0, 7.0),
                (2.6, 5.6),
                (4.0, 5.0),
            ]);
            vline((2.0, 15.0), (22.0, 15.0));
            for x in [6.0, 10.0, 14.0, 18.0] {
                vline((x, 19.0), (x, 16.0));
            }
            for x in [8.0, 12.0, 16.0] {
                vline((x, 11.0), (x, 9.0));
            }
        }
        Icon::BatteryCharging => {
            // Lucide battery-charging: shell split around the bolt.
            vpoly(&[
                (6.0, 7.0),
                (4.0, 7.0),
                (2.0, 9.0),
                (2.0, 15.0),
                (4.0, 17.0),
                (5.0, 17.0),
            ]);
            vpoly(&[
                (15.0, 7.0),
                (16.0, 7.0),
                (18.0, 9.0),
                (18.0, 15.0),
                (16.0, 17.0),
                (14.0, 17.0),
            ]);
            vpoly(&[(11.0, 7.0), (8.0, 12.0), (12.0, 12.0), (9.0, 17.0)]);
            vline((22.0, 11.0), (22.0, 13.0));
        }
        Icon::HardDrive => {
            // Lucide hard-drive: top face, body, seam line and two LEDs.
            vpoly(&[
                (7.0, 4.0),
                (17.0, 4.0),
                (18.4, 4.6),
                (19.2, 5.4),
                (22.0, 12.0),
                (22.0, 18.0),
                (21.4, 19.4),
                (20.0, 20.0),
                (4.0, 20.0),
                (2.6, 19.4),
                (2.0, 18.0),
                (2.0, 12.0),
                (4.8, 5.4),
                (5.6, 4.6),
                (7.0, 4.0),
            ]);
            vline((2.0, 12.0), (22.0, 12.0));
            for x in [6.0, 10.0] {
                painter.circle_filled(v(x, 16.0), stroke.width * 0.5, color);
            }
        }
        Icon::FolderSearch => {
            // Lucide folder-search: open folder plus magnifier at bottom right.
            vpoly(&[
                (10.7, 20.0),
                (4.0, 20.0),
                (2.0, 18.0),
                (2.0, 5.0),
                (4.0, 3.0),
                (7.9, 3.0),
                (9.6, 3.6),
                (10.4, 5.1),
                (12.1, 6.0),
                (20.0, 6.0),
                (22.0, 8.0),
                (22.0, 12.1),
            ]);
            painter.circle_stroke(v(16.5, 16.5), w * 3.0 / 24.0, stroke);
            vline((18.7, 18.7), (21.0, 21.0));
        }
        Icon::Grid => {
            // Design Win 11 chip icon: four 5.5 x 5.5 squares in a 12 view box.
            let s = 5.5 / 12.0 * w;
            let g = 6.5 / 12.0 * w;
            for (dx, dy) in [(0.0, 0.0), (g, 0.0), (0.0, g), (g, g)] {
                let r = Rect::from_min_size(
                    Pos2::new(rect.left() + dx, rect.top() + dy),
                    Vec2::splat(s),
                );
                painter.rect_filled(r, CornerRadius::same(1), color);
            }
        }
        Icon::ShieldCheck => {
            // Lucide shield-check: shield silhouette plus a check mark.
            vpoly(&[
                (12.0, 3.0),
                (19.2, 5.3),
                (20.0, 6.2),
                (20.0, 13.0),
                (18.6, 16.6),
                (15.8, 19.2),
                (12.8, 20.6),
                (11.2, 20.6),
                (8.2, 19.2),
                (5.4, 16.6),
                (4.0, 13.0),
                (4.0, 6.2),
                (4.8, 5.3),
                (12.0, 3.0),
            ]);
            vpoly(&[(9.0, 12.0), (11.0, 14.0), (15.0, 10.0)]);
        }
        Icon::Folder => {
            polyline(&[
                (0.10, 0.82),
                (0.10, 0.20),
                (0.42, 0.20),
                (0.50, 0.32),
                (0.90, 0.32),
                (0.90, 0.82),
                (0.10, 0.82),
            ]);
        }
        Icon::Restart => {
            let center = pt(0.5, 0.52);
            let r = w * 0.34;
            let pts: Vec<Pos2> = (0..=22)
                .map(|i| {
                    let deg = 30.0 + 300.0 * i as f32 / 22.0;
                    let rad = deg.to_radians();
                    Pos2::new(center.x + r * rad.cos(), center.y + r * rad.sin())
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            polyline(&[(0.30, 0.16), (0.66, 0.20), (0.80, 0.40)]);
        }
        Icon::Info => {
            painter.circle_stroke(pt(0.5, 0.5), w * 0.38, stroke);
            painter.circle_filled(pt(0.5, 0.30), w * 0.06, color);
            line((0.5, 0.45), (0.5, 0.72));
        }
        Icon::Wellbeing => {
            line((0.24, 0.10), (0.76, 0.10));
            line((0.24, 0.90), (0.76, 0.90));
            polyline(&[
                (0.30, 0.10),
                (0.30, 0.30),
                (0.50, 0.50),
                (0.70, 0.30),
                (0.70, 0.10),
            ]);
            polyline(&[
                (0.30, 0.90),
                (0.30, 0.70),
                (0.50, 0.50),
                (0.70, 0.70),
                (0.70, 0.90),
            ]);
        }
        Icon::ChevronLeft => {
            polyline(&[(0.64, 0.18), (0.34, 0.5), (0.64, 0.82)]);
        }
        Icon::Monitor => {
            boxed(0.08, 0.14, 0.92, 0.72, 0.12, false);
            line((0.50, 0.72), (0.50, 0.88));
            line((0.30, 0.90), (0.70, 0.90));
        }
        Icon::Drive => {
            boxed(0.08, 0.18, 0.92, 0.82, 0.18, false);
            line((0.20, 0.36), (0.80, 0.36));
            painter.circle_filled(pt(0.74, 0.60), w * 0.05, color);
            line((0.22, 0.60), (0.50, 0.60));
        }
        Icon::Shield => {
            polyline(&[
                (0.50, 0.09),
                (0.85, 0.22),
                (0.85, 0.52),
                (0.50, 0.91),
                (0.15, 0.52),
                (0.15, 0.22),
                (0.50, 0.09),
            ]);
            polyline(&[(0.34, 0.50), (0.46, 0.62), (0.68, 0.37)]);
        }
        Icon::Pulse => {
            polyline(&[
                (0.08, 0.55),
                (0.30, 0.55),
                (0.42, 0.22),
                (0.58, 0.80),
                (0.70, 0.55),
                (0.92, 0.55),
            ]);
        }
        Icon::Power => {
            let center = pt(0.5, 0.54);
            let r = w * 0.34;
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let deg = -60.0 + 300.0 * i as f32 / 24.0;
                    let rad = deg.to_radians();
                    Pos2::new(center.x + r * rad.cos(), center.y + r * rad.sin())
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            line((0.50, 0.10), (0.50, 0.52));
        }
        Icon::Pencil => {
            polyline(&[
                (0.16, 0.84),
                (0.21, 0.64),
                (0.66, 0.19),
                (0.81, 0.34),
                (0.36, 0.79),
                (0.16, 0.84),
            ]);
            line((0.58, 0.27), (0.73, 0.42));
        }
        Icon::Plug => {
            polyline(&[
                (0.32, 0.16),
                (0.32, 0.44),
                (0.40, 0.58),
                (0.60, 0.58),
                (0.68, 0.44),
                (0.68, 0.16),
            ]);
            line((0.50, 0.58), (0.50, 0.90));
        }
        Icon::Zap => {
            // Lucide zap outline.
            vpoly(&[
                (13.0, 2.0),
                (3.0, 14.0),
                (12.0, 14.0),
                (11.0, 22.0),
                (21.0, 10.0),
                (12.0, 10.0),
                (13.0, 2.0),
            ]);
        }
        Icon::Activity => {
            // Lucide activity heartbeat line.
            vpoly(&[
                (22.0, 12.0),
                (17.5, 12.0),
                (15.0, 20.0),
                (9.0, 4.0),
                (6.5, 12.0),
                (2.0, 12.0),
            ]);
        }
        Icon::Clock => {
            painter.circle_stroke(v(12.0, 12.0), w * 10.0 / 24.0, stroke);
            vpoly(&[(12.0, 6.0), (12.0, 12.0), (16.0, 14.0)]);
        }
        Icon::CircleCheck => {
            painter.circle_stroke(v(12.0, 12.0), w * 10.0 / 24.0, stroke);
            vpoly(&[(8.0, 12.3), (10.3, 14.6), (16.0, 8.8)]);
        }
        Icon::CircleX => {
            painter.circle_stroke(v(12.0, 12.0), w * 10.0 / 24.0, stroke);
            vline((15.0, 9.0), (9.0, 15.0));
            vline((9.0, 9.0), (15.0, 15.0));
        }
        Icon::CircleMinus => {
            painter.circle_stroke(v(12.0, 12.0), w * 10.0 / 24.0, stroke);
            vline((8.0, 12.0), (16.0, 12.0));
        }
        Icon::CircleAlert => {
            painter.circle_stroke(v(12.0, 12.0), w * 10.0 / 24.0, stroke);
            vline((12.0, 8.0), (12.0, 12.0));
            painter.circle_filled(v(12.0, 16.0), (w * 0.05).max(1.0), color);
        }
        Icon::Plus => {
            vline((5.0, 12.0), (19.0, 12.0));
            vline((12.0, 5.0), (12.0, 19.0));
        }
        Icon::Gear => {
            // Lucide settings gear: eight teeth around a hollow hub.
            let center = v(12.0, 12.0);
            let scale = w / 24.0;
            let step = std::f32::consts::TAU / 8.0;
            let mut pts = Vec::with_capacity(33);
            for i in 0..8 {
                let base = i as f32 * step;
                for (off, radius) in [(-0.19, 9.0), (-0.10, 11.0), (0.10, 11.0), (0.19, 9.0)] {
                    let ang = base + off;
                    pts.push(Pos2::new(
                        center.x + radius * scale * ang.cos(),
                        center.y + radius * scale * ang.sin(),
                    ));
                }
            }
            if let Some(&first) = pts.first() {
                pts.push(first);
            }
            painter.add(Shape::line(pts, stroke));
            painter.circle_stroke(center, 3.1 * scale, stroke);
        }
    }
}

/// Deryxen "D" mark from the design SVG (24 view box, 2.4 stroke): a D outline
/// with a short inner dash, drawn inside `rect` in `color`.
pub fn paint_deryxen_mark(painter: egui::Painter, rect: Rect, color: Color32) {
    let w = rect.width();
    let v = |x: f32, y: f32| -> Pos2 {
        Pos2::new(rect.left() + x / 24.0 * w, rect.top() + y / 24.0 * w)
    };
    let stroke = Stroke::new(2.4 / 24.0 * w, color);
    // Path: M6 4 h6.5 a7.5 7.5 0 0 1 0 15 H6 z
    let mut pts = vec![v(6.0, 4.0), v(12.5, 4.0)];
    for i in 1..=20 {
        let t = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 20.0;
        pts.push(v(12.5 + 7.5 * t.cos(), 11.5 + 7.5 * t.sin()));
    }
    pts.push(v(6.0, 19.0));
    pts.push(v(6.0, 4.0));
    painter.add(Shape::line(pts, stroke));
    // Inner dash: M9.5 11.5 H13 with round caps.
    let a = v(9.5, 11.5);
    let b = v(13.0, 11.5);
    painter.line_segment([a, b], stroke);
    let cap = stroke.width * 0.5;
    painter.circle_filled(a, cap, color);
    painter.circle_filled(b, cap, color);
}

// ---------------------------------------------------------------------------
// Small layout helpers
// ---------------------------------------------------------------------------

/// Horizontal label/value row with the value on the right.
pub fn kv_row(ui: &mut Ui, key: &str, value: &str, p: &Palette) {
    ui.horizontal(|ui| {
        label(ui, key, font_regular(13.0), p.text_muted);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label(ui, value, font_medium(13.0), p.text);
        });
    });
}

/// Draw text with an icon in a horizontal sequence, vertically centred.
pub fn icon_label(ui: &mut Ui, icon: Icon, text: &str, color: Color32, font: FontId) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        paint_icon(ui, rect, icon, color);
        label(ui, text, font, color);
    });
}

/// Compact inline stat: small muted label above a mono value.
pub fn mini_stat(
    ui: &mut Ui,
    title: &str,
    value: &str,
    value_color: Color32,
    p: &Palette,
    width: f32,
) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        label(ui, title, font_regular(12.0), p.text_muted);
        ui.add_space(1.0);
        label(ui, value, font_mono_medium(15.5), value_color);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn sample_week() -> Vec<(NaiveDate, i64)> {
        let monday = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let values = [1_800_000i64, 0, 3_600_000, 900_000, 0, 0, 0];
        (0..7)
            .map(|i| (monday + chrono::Duration::days(i), values[i as usize]))
            .collect()
    }

    /// Run two frames (press, release) and return the day the chart reports.
    fn click_chart(pos: Pos2) -> Option<NaiveDate> {
        let p = Palette::dark();
        let week = sample_week();
        let today = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let selected = today;
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut result = None;
        // Frame 0 hovers the chart, frame 1 presses, frame 2 releases.
        for step in 0..3 {
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if step > 0 {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step == 1,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 500.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(Rect::from_min_size(
                                Pos2::new(20.0, 20.0),
                                Vec2::new(760.0, 212.0),
                            )),
                            |ui| {
                                result = week_bar_chart(ui, &week, selected, today, &p, 212.0);
                            },
                        );
                    });
            });
        }
        result
    }

    #[test]
    fn week_chart_selects_clicked_day_and_ignores_future_days() {
        let week = sample_week();
        // Plot: left = 20 + 46, width = 760 - 52, seven equal slots.
        let plot_left = 66.0;
        let slot = (760.0 - 52.0) / 7.0;
        let click =
            |index: usize| click_chart(Pos2::new(plot_left + (index as f32 + 0.5) * slot, 120.0));
        assert_eq!(click(3), Some(week[3].0));
        assert_eq!(click(0), Some(week[0].0));
        // Saturday and Sunday are after today (Friday), so they stay unselectable.
        assert_eq!(click(5), None);
        assert_eq!(click(6), None);
    }

    #[test]
    fn stacked_bar_paints_segments() {
        let p = Palette::dark();
        let segments = vec![
            ("Chrome".to_string(), 1_200_000i64, p.accent),
            ("Code".to_string(), 600_000, p.info),
            ("Other".to_string(), 200_000, p.text_faint),
        ];
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 100.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let response = stacked_bar(ui, &segments, &p, 14.0);
                    assert_eq!(response.rect.height(), 14.0);
                    let empty: Vec<(String, i64, Color32)> = Vec::new();
                    let _ = stacked_bar(ui, &empty, &p, 14.0);
                });
        });
    }
}
