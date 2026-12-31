//! Design tokens, fonts and egui style for Deryxen.
//!
//! Design direction: the Subframe "Deryxen" design system (dark by default).
//! Neutral layered surfaces (#0b0d0f sidebar, #111315 base, #171a1d cards), one cyan
//! accent (#38c2e8), hairline strokes instead of drop shadows, 6-8 px corners and
//! calm type: Geist carries the UI text, IBM Plex Mono is reserved for aligned
//! numeric values. The light theme keeps the same structure on a quiet warm-white base.

use eframe::egui::{self, Color32};

pub const FONT_REGULAR: &str = "geist_regular";
pub const FONT_MEDIUM: &str = "geist_medium";
pub const FONT_SEMIBOLD: &str = "geist_semibold";
pub const FONT_BOLD: &str = "geist_bold";
pub const FONT_MONO: &str = "plexmono_regular";
pub const FONT_MONO_MEDIUM: &str = "plexmono_medium";

pub const FAMILY_REGULAR: &str = "geist";
pub const FAMILY_MEDIUM: &str = "geist-medium";
pub const FAMILY_SEMIBOLD: &str = "geist-semibold";
pub const FAMILY_BOLD: &str = "geist-bold";
pub const FAMILY_MONO: &str = "plexmono";
pub const FAMILY_MONO_MEDIUM: &str = "plexmono-medium";

/// Shared corner radii (px): controls, surfaces, dialogs.
pub const RADIUS_SM: u8 = 6;
pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 10;

/// Shared motion timings (seconds).
pub const MOTION_FAST: f32 = 0.10;
pub const MOTION_STANDARD: f32 = 0.16;
pub const MOTION_PAGE: f32 = 0.14;

#[derive(Clone, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub surface_hover: Color32,
    pub surface_strong: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    /// Mid accent used for storage bars and the CPU sparkline (brand-500).
    pub accent_dim: Color32,
    /// Accent outline (brand-200) and stronger accent outline (brand-300).
    pub brand_border: Color32,
    pub brand_border_strong: Color32,
    pub on_accent: Color32,
    pub info: Color32,
    pub info_soft: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub gauge_track: Color32,
    pub shadow: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            // Subframe dark tokens: neutral-50 #111315, sidebar #0b0d0f, card #171a1d.
            bg: Color32::from_rgb(17, 19, 21),
            sidebar: Color32::from_rgb(11, 13, 15),
            surface: Color32::from_rgb(23, 26, 29),
            surface_alt: Color32::from_rgb(34, 38, 42),
            surface_hover: Color32::from_rgb(44, 49, 54),
            surface_strong: Color32::from_rgb(58, 65, 72),
            border: Color32::from_rgb(34, 38, 42),
            border_strong: Color32::from_rgb(44, 49, 54),
            divider: Color32::from_rgb(34, 38, 42),
            text: Color32::from_rgb(241, 243, 244),
            text_muted: Color32::from_rgb(163, 170, 177),
            text_faint: Color32::from_rgb(133, 141, 149),
            accent: Color32::from_rgb(56, 194, 232),
            accent_hover: Color32::from_rgb(106, 211, 240),
            accent_text: Color32::from_rgb(106, 211, 240),
            accent_soft: Color32::from_rgb(10, 36, 44),
            accent_dim: Color32::from_rgb(31, 155, 191),
            brand_border: Color32::from_rgb(14, 53, 64),
            brand_border_strong: Color32::from_rgb(18, 77, 93),
            on_accent: Color32::from_rgb(6, 22, 27),
            info: Color32::from_rgb(106, 211, 240),
            info_soft: Color32::from_rgb(10, 36, 44),
            success: Color32::from_rgb(95, 207, 140),
            success_soft: Color32::from_rgb(14, 36, 25),
            warning: Color32::from_rgb(229, 169, 58),
            warning_soft: Color32::from_rgb(42, 32, 11),
            danger: Color32::from_rgb(242, 112, 114),
            danger_soft: Color32::from_rgb(46, 20, 22),
            gauge_track: Color32::from_rgb(44, 49, 54),
            shadow: Color32::from_rgba_premultiplied(0, 0, 0, 90),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg: Color32::from_rgb(243, 243, 243),
            sidebar: Color32::from_rgb(249, 249, 249),
            surface: Color32::from_rgb(255, 255, 255),
            surface_alt: Color32::from_rgb(246, 246, 246),
            surface_hover: Color32::from_rgb(237, 237, 237),
            surface_strong: Color32::from_rgb(226, 226, 226),
            border: Color32::from_rgb(229, 229, 229),
            border_strong: Color32::from_rgb(203, 203, 203),
            divider: Color32::from_rgb(234, 234, 234),
            text: Color32::from_rgb(26, 26, 26),
            text_muted: Color32::from_rgb(92, 92, 92),
            text_faint: Color32::from_rgb(117, 117, 117),
            accent: Color32::from_rgb(0, 95, 184),
            accent_hover: Color32::from_rgb(0, 120, 212),
            accent_text: Color32::from_rgb(0, 102, 184),
            accent_soft: Color32::from_rgb(222, 238, 252),
            accent_dim: Color32::from_rgb(0, 120, 190),
            brand_border: Color32::from_rgb(170, 215, 230),
            brand_border_strong: Color32::from_rgb(120, 190, 215),
            on_accent: Color32::from_rgb(255, 255, 255),
            info: Color32::from_rgb(0, 102, 184),
            info_soft: Color32::from_rgb(222, 238, 252),
            success: Color32::from_rgb(15, 123, 15),
            success_soft: Color32::from_rgb(223, 246, 221),
            warning: Color32::from_rgb(157, 93, 0),
            warning_soft: Color32::from_rgb(255, 244, 206),
            danger: Color32::from_rgb(196, 43, 28),
            danger_soft: Color32::from_rgb(253, 231, 229),
            gauge_track: Color32::from_rgb(229, 229, 229),
            shadow: Color32::from_rgba_premultiplied(0, 0, 0, 40),
        }
    }

    pub fn for_mode(mode: crate::theme::ThemeMode, system_dark: bool) -> Self {
        let dark = match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => system_dark,
        };
        if dark {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

pub use deryxen_core::settings::ThemeMode;

/// Install the bundled fonts. Geist for UI text, IBM Plex Mono for numbers.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let faces: [(&str, &[u8]); 6] = [
        (
            FONT_REGULAR,
            include_bytes!("../../../assets/fonts/Geist-Regular.ttf"),
        ),
        (
            FONT_MEDIUM,
            include_bytes!("../../../assets/fonts/Geist-Medium.ttf"),
        ),
        (
            FONT_SEMIBOLD,
            include_bytes!("../../../assets/fonts/Geist-SemiBold.ttf"),
        ),
        (
            FONT_BOLD,
            include_bytes!("../../../assets/fonts/Geist-Bold.ttf"),
        ),
        (
            FONT_MONO,
            include_bytes!("../../../assets/fonts/IBMPlexMono-Regular.ttf"),
        ),
        (
            FONT_MONO_MEDIUM,
            include_bytes!("../../../assets/fonts/IBMPlexMono-Medium.ttf"),
        ),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), egui::FontData::from_static(bytes).into());
    }

    let regular_fallback = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mono_fallback = fonts
        .families
        .get(&egui::FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let with_primary = |primary: &str, fallback: &[String]| -> Vec<String> {
        let mut list = vec![primary.to_owned()];
        list.extend(fallback.iter().cloned());
        list
    };

    fonts.families.insert(
        egui::FontFamily::Proportional,
        with_primary(FONT_REGULAR, &regular_fallback),
    );
    fonts.families.insert(
        egui::FontFamily::Monospace,
        with_primary(FONT_MONO, &mono_fallback),
    );
    fonts.families.insert(
        egui::FontFamily::Name(FAMILY_REGULAR.into()),
        with_primary(FONT_REGULAR, &regular_fallback),
    );
    fonts.families.insert(
        egui::FontFamily::Name(FAMILY_MEDIUM.into()),
        with_primary(FONT_MEDIUM, &regular_fallback),
    );
    fonts.families.insert(
        egui::FontFamily::Name(FAMILY_SEMIBOLD.into()),
        with_primary(FONT_SEMIBOLD, &regular_fallback),
    );
    fonts.families.insert(
        egui::FontFamily::Name(FAMILY_BOLD.into()),
        with_primary(FONT_BOLD, &regular_fallback),
    );
    fonts.families.insert(
        egui::FontFamily::Name(FAMILY_MONO.into()),
        with_primary(FONT_MONO, &mono_fallback),
    );
    fonts.families.insert(
        egui::FontFamily::Name(FAMILY_MONO_MEDIUM.into()),
        with_primary(FONT_MONO_MEDIUM, &mono_fallback),
    );
    ctx.set_fonts(fonts);
}

pub fn font_regular(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(FAMILY_REGULAR.into()))
}
pub fn font_medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(FAMILY_MEDIUM.into()))
}
pub fn font_semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(FAMILY_SEMIBOLD.into()))
}
pub fn font_bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(FAMILY_BOLD.into()))
}
pub fn font_mono(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(FAMILY_MONO.into()))
}
pub fn font_mono_medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(FAMILY_MONO_MEDIUM.into()))
}

/// Apply spacing, motion and widget visuals for the palette.
pub fn apply_style(ctx: &egui::Context, p: &Palette) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(0);
    style.spacing.indent = 16.0;
    style.spacing.slider_width = 160.0;
    style.spacing.combo_width = 160.0;
    style.animation_time = MOTION_STANDARD;

    let mut v = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.dark_mode = p.is_dark;
    v.override_text_color = Some(p.text);
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = egui::Stroke::new(1.0_f32, p.border_strong);
    v.extreme_bg_color = p.surface_alt;
    v.faint_bg_color = p.surface_alt;
    v.code_bg_color = p.surface_alt;
    v.hyperlink_color = p.accent_text;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = egui::Stroke::new(1.0_f32, p.accent);
    v.widgets.noninteractive.bg_fill = p.surface;
    v.widgets.noninteractive.weak_bg_fill = p.surface;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.text);
    v.widgets.inactive.bg_fill = p.surface_alt;
    v.widgets.inactive.weak_bg_fill = p.surface_alt;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, p.border);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, p.text);
    v.widgets.hovered.bg_fill = p.surface_hover;
    v.widgets.hovered.weak_bg_fill = p.surface_hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, p.border_strong);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, p.text);
    v.widgets.active.bg_fill = p.accent;
    v.widgets.active.weak_bg_fill = p.accent;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, p.accent);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, p.on_accent);
    v.widgets.open.bg_fill = p.surface_hover;
    v.widgets.open.weak_bg_fill = p.surface_hover;
    v.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, p.border_strong);
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, p.text);
    v.window_corner_radius = egui::CornerRadius::same(RADIUS_LG);
    v.menu_corner_radius = egui::CornerRadius::same(RADIUS_MD);
    // Fluent controls use small 4-6 px corners, not pills.
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(4);
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(RADIUS_SM);
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(RADIUS_SM);
    v.widgets.active.corner_radius = egui::CornerRadius::same(RADIUS_SM);
    v.widgets.open.corner_radius = egui::CornerRadius::same(RADIUS_SM);
    // Text fields sit one step darker than their surface, with a quiet stroke.
    v.extreme_bg_color = if p.is_dark {
        Color32::from_rgb(36, 36, 36)
    } else {
        Color32::from_rgb(251, 251, 251)
    };
    style.visuals = v;
    ctx.set_style(style);
}

/// Soft alpha helper.
pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}
