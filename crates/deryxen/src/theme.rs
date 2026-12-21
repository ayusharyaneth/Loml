//! Design tokens, fonts and egui style for Deryxen.
//!
//! Design direction: calm "instrument panel" minimalism. Deep ink surfaces, a single
//! signal-mint accent, crisp Barlow type, tabular JetBrains Mono numbers, thin borders
//! and almost no decoration. Light theme uses the same structure on a cool paper base.

use eframe::egui::{self, Color32};

pub const FONT_REGULAR: &str = "barlow_regular";
pub const FONT_MEDIUM: &str = "barlow_medium";
pub const FONT_SEMIBOLD: &str = "barlow_semibold";
pub const FONT_BOLD: &str = "barlow_bold";
pub const FONT_MONO: &str = "jbmono_regular";
pub const FONT_MONO_MEDIUM: &str = "jbmono_medium";

pub const FAMILY_REGULAR: &str = "barlow";
pub const FAMILY_MEDIUM: &str = "barlow-medium";
pub const FAMILY_SEMIBOLD: &str = "barlow-semibold";
pub const FAMILY_BOLD: &str = "barlow-bold";
pub const FAMILY_MONO: &str = "jbmono";
pub const FAMILY_MONO_MEDIUM: &str = "jbmono-medium";

/// Shared corner radii (px).
pub const RADIUS_SM: u8 = 10;
pub const RADIUS_MD: u8 = 12;
pub const RADIUS_LG: u8 = 16;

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
    pub dock_bar: Color32,
    pub dock_tile: Color32,
    pub dock_tile_hover: Color32,
    pub shadow: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg: Color32::from_rgb(9, 15, 24),
            sidebar: Color32::from_rgb(6, 11, 18),
            surface: Color32::from_rgb(16, 25, 37),
            surface_alt: Color32::from_rgb(21, 33, 48),
            surface_hover: Color32::from_rgb(27, 43, 62),
            surface_strong: Color32::from_rgb(34, 52, 74),
            border: Color32::from_rgb(31, 47, 66),
            border_strong: Color32::from_rgb(48, 70, 96),
            divider: Color32::from_rgb(26, 40, 57),
            text: Color32::from_rgb(233, 241, 250),
            text_muted: Color32::from_rgb(147, 166, 189),
            text_faint: Color32::from_rgb(96, 117, 141),
            accent: Color32::from_rgb(85, 224, 194),
            accent_hover: Color32::from_rgb(111, 235, 208),
            accent_text: Color32::from_rgb(103, 230, 203),
            accent_soft: Color32::from_rgba_premultiplied(24, 68, 63, 255),
            on_accent: Color32::from_rgb(3, 28, 24),
            info: Color32::from_rgb(116, 180, 255),
            info_soft: Color32::from_rgb(22, 42, 66),
            success: Color32::from_rgb(99, 217, 155),
            success_soft: Color32::from_rgb(19, 48, 39),
            warning: Color32::from_rgb(245, 186, 99),
            warning_soft: Color32::from_rgb(56, 43, 23),
            danger: Color32::from_rgb(243, 126, 134),
            danger_soft: Color32::from_rgb(58, 29, 36),
            gauge_track: Color32::from_rgb(26, 41, 59),
            dock_bar: Color32::from_rgba_premultiplied(13, 22, 34, 236),
            dock_tile: Color32::from_rgb(24, 38, 56),
            dock_tile_hover: Color32::from_rgb(35, 55, 79),
            shadow: Color32::from_rgba_premultiplied(0, 0, 0, 110),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg: Color32::from_rgb(242, 246, 250),
            sidebar: Color32::from_rgb(252, 253, 255),
            surface: Color32::from_rgb(255, 255, 255),
            surface_alt: Color32::from_rgb(238, 243, 249),
            surface_hover: Color32::from_rgb(229, 237, 246),
            surface_strong: Color32::from_rgb(214, 226, 239),
            border: Color32::from_rgb(219, 229, 240),
            border_strong: Color32::from_rgb(190, 206, 223),
            divider: Color32::from_rgb(228, 236, 245),
            text: Color32::from_rgb(15, 27, 45),
            text_muted: Color32::from_rgb(86, 106, 130),
            text_faint: Color32::from_rgb(128, 145, 166),
            accent: Color32::from_rgb(13, 143, 122),
            accent_hover: Color32::from_rgb(10, 125, 106),
            accent_text: Color32::from_rgb(9, 116, 99),
            accent_soft: Color32::from_rgb(222, 244, 239),
            on_accent: Color32::from_rgb(255, 255, 255),
            info: Color32::from_rgb(35, 111, 214),
            info_soft: Color32::from_rgb(226, 238, 253),
            success: Color32::from_rgb(22, 133, 84),
            success_soft: Color32::from_rgb(224, 244, 234),
            warning: Color32::from_rgb(173, 107, 15),
            warning_soft: Color32::from_rgb(253, 240, 217),
            danger: Color32::from_rgb(197, 48, 61),
            danger_soft: Color32::from_rgb(253, 229, 232),
            gauge_track: Color32::from_rgb(224, 233, 243),
            dock_bar: Color32::from_rgba_premultiplied(250, 252, 255, 242),
            dock_tile: Color32::from_rgb(233, 240, 247),
            dock_tile_hover: Color32::from_rgb(219, 230, 242),
            shadow: Color32::from_rgba_premultiplied(20, 41, 66, 46),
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

/// Install the bundled fonts. Barlow for UI text, JetBrains Mono for numbers.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let faces: [(&str, &[u8]); 6] = [
        (
            FONT_REGULAR,
            include_bytes!("../../../assets/fonts/Barlow-Regular.ttf"),
        ),
        (
            FONT_MEDIUM,
            include_bytes!("../../../assets/fonts/Barlow-Medium.ttf"),
        ),
        (
            FONT_SEMIBOLD,
            include_bytes!("../../../assets/fonts/Barlow-SemiBold.ttf"),
        ),
        (
            FONT_BOLD,
            include_bytes!("../../../assets/fonts/Barlow-Bold.ttf"),
        ),
        (
            FONT_MONO,
            include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"),
        ),
        (
            FONT_MONO_MEDIUM,
            include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf"),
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
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.window_margin = egui::Margin::same(0);
    style.spacing.indent = 16.0;
    style.spacing.slider_width = 160.0;
    style.spacing.combo_width = 160.0;
    style.animation_time = 0.14;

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
    style.visuals = v;
    ctx.set_style(style);
}

/// Soft alpha helper.
pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}
