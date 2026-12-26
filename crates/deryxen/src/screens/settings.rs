//! Settings screen: appearance, startup, global hotkey recorder, battery history and data.

use super::{page_header, text_edit};
use crate::app::{DeryxenApp, SettingsSection, UpdatePhase};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use deryxen_core::settings::{
    hotkey_from_key, parse_auto_interval, parse_hotkey, HotkeySpec, IntervalUnit,
    MemoryWatcherClickAction, MemoryWatcherSettings, DEFAULT_HOTKEY,
};
use deryxen_core::startup::apply_autostart;
use deryxen_core::update as core_update;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, Stroke, Ui,
    Vec2,
};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Layout helpers
// ---------------------------------------------------------------------------

/// One settings row: title and description on the left, one control on the right.
pub(super) fn setting_row(
    ui: &mut Ui,
    title: &str,
    description: &str,
    control_w: f32,
    p: &Palette,
    add_control: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        let text_w = (ui.available_width() - control_w - 20.0).max(180.0);
        ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_w);
            ui.spacing_mut().item_spacing.y = 1.0;
            widgets::label(ui, title, font_medium(13.5), p.text);
            if !description.is_empty() {
                widgets::label(ui, description, font_regular(12.5), p.text_muted);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            add_control(ui);
        });
    });
}

/// Toggle row with the standard right-aligned switch. Returns true when toggled.
pub(super) fn setting_toggle(
    ui: &mut Ui,
    title: &str,
    description: &str,
    on: &mut bool,
    p: &Palette,
) -> bool {
    let mut changed = false;
    setting_row(ui, title, description, 42.0, p, |ui| {
        changed = widgets::toggle(ui, on, p).changed();
    });
    changed
}

/// Right-aligned mono value with a fixed width so sliders do not jump.
pub(super) fn value_text(ui: &mut Ui, text: String, p: &Palette) {
    ui.allocate_ui_with_layout(
        Vec2::new(58.0, 22.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            widgets::label(ui, text, font_mono_medium(12.5), p.text);
        },
    );
}

/// Readable interval text for labels and toasts.
fn interval_summary(value: u32, unit: IntervalUnit) -> String {
    match unit {
        IntervalUnit::Minutes => {
            if value == 1 {
                "1 minute".to_string()
            } else {
                format!("{value} minutes")
            }
        }
        IntervalUnit::Hours => {
            if value == 1 {
                "1 hour".to_string()
            } else {
                format!("{value} hours")
            }
        }
    }
}

/// A card with a section title and body. Returns the card rectangle.
pub(super) fn card(ui: &mut Ui, p: &Palette, body: impl FnOnce(&mut Ui)) -> egui::Rect {
    widgets::card_frame(p)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        })
        .response
        .rect
}

// ---------------------------------------------------------------------------
// Shortcut recorder parts
// ---------------------------------------------------------------------------

/// Display text for a key name.
fn key_text(key: &str) -> &str {
    match key {
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Semicolon" => ";",
        "Quote" => "'",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        "Backslash" => "\\",
        "Minus" => "-",
        "Equals" => "=",
        "Backtick" => "`",
        other => other,
    }
}

fn spec_keys(spec: &HotkeySpec) -> Vec<String> {
    let mut keys = Vec::new();
    if spec.ctrl {
        keys.push("Ctrl".to_string());
    }
    if spec.alt {
        keys.push("Alt".to_string());
    }
    if spec.shift {
        keys.push("Shift".to_string());
    }
    if spec.win {
        keys.push("Win".to_string());
    }
    keys.push(key_text(&spec.key).to_string());
    keys
}

fn keycap(ui: &mut Ui, text: &str, p: &Palette, highlight: bool) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_medium(13.5), p.text);
    let width = (galley.size().x + 20.0).max(34.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 31.0), egui::Sense::hover());
    let fill = if highlight { p.accent_soft } else { p.surface };
    let edge = if highlight { p.accent } else { p.border_strong };
    let painter = ui.painter();
    // Lower lip gives the key cap a small press edge.
    let lip = egui::Rect::from_min_size(
        rect.min + egui::vec2(0.0, 2.0),
        Vec2::new(rect.width(), rect.height() - 2.0),
    );
    painter.rect_filled(lip, CornerRadius::same(4), p.border_strong);
    let face = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), rect.height() - 2.0));
    painter.rect_filled(face, CornerRadius::same(4), fill);
    painter.rect_stroke(
        face,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, edge),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(
            face.center().x - galley.size().x / 2.0,
            face.center().y - galley.size().y / 2.0,
        ),
        galley,
        p.text,
    );
}

fn shortcut_chips(ui: &mut Ui, keys: &[String], p: &Palette, highlight: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, key) in keys.iter().enumerate() {
            if i > 0 {
                widgets::label(ui, "+", font_regular(13.0), p.text_faint);
            }
            keycap(ui, key, p, highlight);
        }
    });
}

/// Map an egui key to the key name used by `deryxen-core`.
fn egui_key_name(key: egui::Key) -> Option<&'static str> {
    use egui::Key;
    Some(match key {
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::F13 => "F13",
        Key::F14 => "F14",
        Key::F15 => "F15",
        Key::F16 => "F16",
        Key::F17 => "F17",
        Key::F18 => "F18",
        Key::F19 => "F19",
        Key::F20 => "F20",
        Key::F21 => "F21",
        Key::F22 => "F22",
        Key::F23 => "F23",
        Key::F24 => "F24",
        Key::Space => "Space",
        Key::Tab => "Tab",
        Key::Enter => "Enter",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::Comma => "Comma",
        Key::Period => "Period",
        Key::Slash => "Slash",
        Key::Semicolon => "Semicolon",
        Key::Quote => "Quote",
        Key::OpenBracket => "OpenBracket",
        Key::CloseBracket => "CloseBracket",
        Key::Backslash => "Backslash",
        Key::Minus => "Minus",
        Key::Equals => "Equals",
        Key::Backtick => "Backtick",
        _ => return None,
    })
}

/// Clickable text link that opens an http(s) URL in the default browser.
fn link_label(ui: &mut Ui, text: &str, url: &str, p: &Palette) {
    let response = ui
        .add(
            egui::Label::new(
                RichText::new(text)
                    .font(font_medium(13.0))
                    .color(p.accent_text),
            )
            .sense(egui::Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(url);
    if response.hovered() {
        let rect = response.rect;
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() + 1.0,
            Stroke::new(1.0_f32, p.accent_text),
        );
    }
    if response.clicked() {
        let _ = crate::platform::open_url(url);
    }
}

/// Label and value row used by the About card.
fn about_row(ui: &mut Ui, label: &str, value: &str, p: &Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.allocate_ui_with_layout(
            Vec2::new(120.0, 0.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_width(120.0);
                widgets::label(ui, label, font_regular(13.0), p.text_muted);
            },
        );
        widgets::label(ui, value, font_medium(13.0), p.text);
    });
}

/// State needed to draw the Optimizer settings section. Kept separate from the
/// full app so the section can be rendered in a visual snapshot test.
pub(super) struct OptimizerSectionState<'a> {
    pub settings: &'a mut MemoryWatcherSettings,
}

#[derive(Default)]
pub(super) struct OptimizerSectionActions {
    pub changed: bool,
    pub open_optimizer: bool,
    pub restore_defaults: bool,
}

/// Draw the Optimizer settings section. Returns the actions the caller must
/// apply after the UI borrow ends.
pub(super) fn optimizer_section_ui(
    ui: &mut Ui,
    p: &Palette,
    state: &mut OptimizerSectionState<'_>,
) -> OptimizerSectionActions {
    let mut changed = false;
    let mut open_optimizer = false;
    let mut restore_defaults = false;

    let _ = card(ui, p, |ui| {
        let mut always_on_top = state.settings.always_on_top;
        if setting_toggle(
            ui,
            "Keep Deryxen Optimizer on top",
            "Pins the compact Optimizer window above other windows.",
            &mut always_on_top,
            p,
        ) {
            state.settings.always_on_top = always_on_top;
            changed = true;
        }

        widgets::row_divider(ui, p);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            widgets::label(ui, "Live Memory Watcher click", font_medium(14.0), p.text);
        });
        widgets::label(
            ui,
            "Choose what happens when you click the Live Memory Watcher tray icon.",
            font_regular(12.5),
            p.text_muted,
        );
        ui.add_space(6.0);
        let mut click_action = state.settings.click_action;
        egui::ComboBox::from_id_salt("memory_watcher_click_action")
            .width(260.0)
            .selected_text(click_action.label())
            .show_ui(ui, |ui| {
                for option in [
                    MemoryWatcherClickAction::OpenOptimizer,
                    MemoryWatcherClickAction::OpenMainWindow,
                    MemoryWatcherClickAction::DoNothing,
                ] {
                    ui.selectable_value(&mut click_action, option, option.label());
                }
            });
        widgets::label(
            ui,
            click_action.description(),
            font_regular(12.0),
            p.text_faint,
        );
        if click_action != state.settings.click_action {
            state.settings.click_action = click_action;
            changed = true;
        }
    });

    ui.add_space(16.0);
    let _ = card(ui, p, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if widgets::button_ex(
                ui,
                "Open Deryxen Optimizer",
                Some(Icon::Memory),
                BtnKind::Primary,
                p,
                true,
                0.0,
            )
            .clicked()
            {
                open_optimizer = true;
            }
            if widgets::button_ex(
                ui,
                "Restore defaults",
                Some(Icon::Restart),
                BtnKind::Secondary,
                p,
                true,
                0.0,
            )
            .clicked()
            {
                restore_defaults = true;
            }
        });
        ui.add_space(6.0);
        widgets::label(
            ui,
            "The Optimizer shows real physical memory from Windows. Used memory is total minus available; it never counts cached pages as used. Deryxen Optimizer is also available from Overview and Memory Cleaner. Settings save automatically and persist across restarts.",
            font_regular(12.0),
            p.text_faint,
        );
    });

    OptimizerSectionActions {
        changed,
        open_optimizer,
        restore_defaults,
    }
}

impl DeryxenApp {
    /// Validate, register and persist a new global hotkey. On failure the old
    /// shortcut stays active and the error stays on screen.
    fn apply_hotkey_spec(&mut self, spec: HotkeySpec) {
        if let Err(err) = deryxen_core::settings::validate_hotkey(&spec) {
            self.hotkey_error = Some(err);
            return;
        }
        let display = spec.display();
        #[cfg(windows)]
        {
            if let Err(err) = crate::platform::replace_hotkey(&mut self.hotkey_state, &spec) {
                self.hotkey_error = Some(err);
                return;
            }
        }
        self.settings.hotkey = spec.normalized();
        self.hotkey_error = None;
        self.hotkey_pending = None;
        self.hotkey_recording = false;
        self.hotkey_capture_hint = None;
        self.save_settings();
        #[cfg(windows)]
        let note = format!("Global hotkey set to {display}.");
        #[cfg(not(windows))]
        let note = format!("Hotkey {display} saved. Global hotkeys work in the Windows build.");
        self.toast(note, Tone::Success);
    }

    /// The shortcut recorder: listening state, captured key caps, Apply/Cancel/Reset.
    fn hotkey_recorder_ui(&mut self, ui: &mut Ui, p: &Palette) {
        // Capture keys while listening. Escape cancels; modifier-only presses are ignored.
        if self.hotkey_recording {
            let events = ui.input(|i| i.events.clone());
            for event in events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    if key == egui::Key::Escape {
                        self.hotkey_recording = false;
                        self.hotkey_pending = None;
                        self.hotkey_capture_hint = None;
                        break;
                    }
                    let Some(name) = egui_key_name(key) else {
                        continue;
                    };
                    let win = modifiers.mac_cmd;
                    match hotkey_from_key(name, modifiers.ctrl, modifiers.alt, modifiers.shift, win)
                    {
                        Ok(spec) => {
                            self.hotkey_recording = false;
                            self.hotkey_capture_hint = None;
                            self.hotkey_error = None;
                            self.hotkey_pending = Some(spec);
                            break;
                        }
                        Err(msg) => {
                            self.hotkey_capture_hint = Some(msg);
                        }
                    }
                }
            }
        }

        let recording = self.hotkey_recording;
        let has_pending = self.hotkey_pending.is_some();
        let is_default = self.settings.hotkey == DEFAULT_HOTKEY;
        let active_text = parse_hotkey(&self.settings.hotkey)
            .map(|s| s.display())
            .unwrap_or_else(|| self.settings.hotkey.clone());

        let mut start_record = false;
        let mut cancel = false;
        let mut apply = false;
        let mut reset = false;

        let fill = if recording {
            p.accent_soft
        } else {
            p.surface_alt
        };
        let edge = if recording { p.accent } else { p.border };
        let stroke_w = if recording { 1.5_f32 } else { 1.0_f32 };

        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(stroke_w, edge))
            .corner_radius(CornerRadius::same(RADIUS_MD))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_min_height(38.0);
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if recording {
                        // Pulsing dot shows that recording is active.
                        let t = ui.input(|i| i.time) as f32;
                        let pulse = 0.5 + 0.5 * (t * 4.5).sin().abs();
                        let (dot, _) =
                            ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot.center(),
                            4.0,
                            alpha(p.accent, (pulse * 210.0) as u8),
                        );
                        ui.ctx().request_repaint_after(Duration::from_millis(60));
                        widgets::label(
                            ui,
                            "Press your desired shortcut…",
                            font_medium(14.5),
                            p.text,
                        );
                    } else if let Some(spec) = &self.hotkey_pending {
                        shortcut_chips(ui, &spec_keys(spec), p, true);
                    } else {
                        let keys = parse_hotkey(&self.settings.hotkey)
                            .map(|s| spec_keys(&s))
                            .unwrap_or_else(|| vec![active_text.clone()]);
                        shortcut_chips(ui, &keys, p, false);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if recording {
                            if widgets::button(ui, "Cancel", BtnKind::Secondary, p, true).clicked()
                            {
                                cancel = true;
                            }
                        } else if has_pending {
                            if widgets::button(ui, "Apply", BtnKind::Primary, p, true).clicked() {
                                apply = true;
                            }
                            if widgets::button(ui, "Cancel", BtnKind::Secondary, p, true).clicked()
                            {
                                cancel = true;
                            }
                        } else {
                            if widgets::button_ex(
                                ui,
                                "Edit shortcut",
                                Some(Icon::Settings),
                                BtnKind::Secondary,
                                p,
                                true,
                                0.0,
                            )
                            .clicked()
                            {
                                start_record = true;
                            }
                            if !is_default
                                && widgets::button(ui, "Reset to default", BtnKind::Ghost, p, true)
                                    .clicked()
                            {
                                reset = true;
                            }
                        }
                    });
                });
            });

        if cancel {
            self.hotkey_recording = false;
            self.hotkey_pending = None;
            self.hotkey_capture_hint = None;
            self.hotkey_error = None;
        }
        if start_record {
            self.hotkey_recording = true;
            self.hotkey_pending = None;
            self.hotkey_capture_hint = None;
            self.hotkey_error = None;
        }
        if reset {
            if let Some(spec) = parse_hotkey(DEFAULT_HOTKEY) {
                self.apply_hotkey_spec(spec);
            }
        }
        if apply {
            if let Some(spec) = self.hotkey_pending.clone() {
                self.apply_hotkey_spec(spec);
            }
        }

        ui.add_space(8.0);
        if let Some(err) = self.hotkey_error.clone() {
            widgets::icon_label(ui, Icon::Info, &err, p.warning, font_regular(12.5));
        } else if self.hotkey_recording {
            let (text, color) = match &self.hotkey_capture_hint {
                Some(hint) => (hint.clone(), p.warning),
                None => (
                    "Hold Ctrl, Alt, Shift or Win and press a key. Press Esc to cancel."
                        .to_string(),
                    p.text_muted,
                ),
            };
            widgets::label(ui, text, font_regular(12.5), color);
        } else if self.hotkey_pending.is_some() {
            widgets::label(
                ui,
                "Click Apply to make this the active shortcut. Esc or Cancel keeps the current one.",
                font_regular(12.5),
                p.text_muted,
            );
        } else {
            widgets::label(
                ui,
                format!(
                    "Active shortcut: {active_text}. It works while Deryxen runs in the background."
                ),
                font_regular(12.5),
                p.text_muted,
            );
        }
    }

    /// Optimizer section: compact Optimizer window preferences. Every change
    /// saves at once.
    pub(crate) fn memory_watcher_settings_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let ctx = ui.ctx().clone();
        let actions = {
            let mut state = OptimizerSectionState {
                settings: &mut self.settings.memory_watcher,
            };
            optimizer_section_ui(ui, p, &mut state)
        };

        if actions.changed {
            self.save_settings();
        }

        if actions.restore_defaults {
            self.reset_memory_watcher_defaults();
            self.toast(
                "Optimizer settings were restored to defaults.",
                Tone::Success,
            );
        } else if actions.open_optimizer {
            self.open_optimizer(&ctx);
        }
    }

    /// System Tray Monitoring section: two independent watcher toggles.
    /// Every change saves at once and updates the tray without a restart.
    pub(crate) fn tray_monitoring_settings_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let mut changed = false;
        {
            let monitoring = &mut self.settings.tray_monitoring;
            let _ = card(ui, p, |ui| {
                if setting_toggle(
                    ui,
                    "Live Memory Watcher",
                    "Shows live physical RAM usage as a percentage. Click the icon to open the compact Memory Cleaner (Deryxen Optimizer) only.",
                    &mut monitoring.memory,
                    p,
                ) {
                    changed = true;
                }
                widgets::row_divider(ui, p);
                if setting_toggle(
                    ui,
                    "Live CPU Usage Watcher",
                    "Shows overall system CPU utilization as a percentage. Click the icon to open the main Deryxen window.",
                    &mut monitoring.cpu,
                    p,
                ) {
                    changed = true;
                }
            });
        }

        if changed {
            self.save_settings();
        }

        ui.add_space(8.0);
        widgets::label(
            ui,
            "Each enabled watcher adds one separate tray icon. Hover an icon to see its live value. Changes take effect immediately and save automatically. The CPU reading runs only while the CPU Usage Watcher is enabled.",
            font_regular(12.0),
            p.text_faint,
        );
    }

    /// Automatic Memory Optimization section: enable toggle, presets and a
    /// custom numeric interval with a Minutes/Hours dropdown. Valid changes
    /// save and reschedule immediately without a restart.
    pub(crate) fn auto_memory_settings_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let mut enable_changed: Option<bool> = None;
        let current = self.settings.auto_memory.clone();
        let mut enabled = current.enabled;
        let _ = card(ui, p, |ui| {
            if setting_toggle(
                ui,
                "Enable automatic memory optimization",
                "Runs the same memory optimization as manual cleaning at a fixed interval while Deryxen stays open, including when the main window is closed.",
                &mut enabled,
                p,
            ) {
                enable_changed = Some(enabled);
            }
        });
        if let Some(enabled) = enable_changed {
            self.settings.auto_memory.enabled = enabled;
            self.save_settings();
            let note = if enabled {
                format!(
                    "Automatic memory optimization is on. It runs every {}.",
                    interval_summary(
                        self.settings.auto_memory.value,
                        self.settings.auto_memory.unit
                    )
                )
            } else {
                "Automatic memory optimization is off.".to_string()
            };
            self.toast(note, Tone::Info);
        }

        ui.add_space(16.0);
        let mut pick: Option<(u32, IntervalUnit)> = None;
        let mut unit_changed = false;
        let mut text_changed = false;
        let mut unit = self.auto_unit;
        let draft = parse_auto_interval(&self.auto_interval_input, unit).ok();
        let _ = card(ui, p, |ui| {
            widgets::card_title(
                ui,
                "Interval",
                Some("Pick a preset or enter your own interval. Changes apply immediately and save automatically."),
                p,
            );
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for (label, value, preset_unit) in [
                    ("5 minutes", 5u32, IntervalUnit::Minutes),
                    ("30 minutes", 30, IntervalUnit::Minutes),
                    ("1 hour", 1, IntervalUnit::Hours),
                    ("2 hours", 2, IntervalUnit::Hours),
                ] {
                    let selected = draft == Some(value) && unit == preset_unit;
                    let kind = if selected {
                        BtnKind::Primary
                    } else {
                        BtnKind::Secondary
                    };
                    if widgets::button(ui, label, kind, p, true).clicked() {
                        pick = Some((value, preset_unit));
                    }
                }
            });
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(10.0);
            widgets::label(ui, "Custom interval", font_medium(13.5), p.text);
            ui.add_space(3.0);
            widgets::label(
                ui,
                "Enter a whole number and choose Minutes or Hours. The minimum is 5 minutes and the maximum is 24 hours.",
                font_regular(12.5),
                p.text_muted,
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let resp = text_edit(ui, &mut self.auto_interval_input, "e.g. 15", 110.0);
                if resp.changed() {
                    text_changed = true;
                }
                egui::ComboBox::from_id_salt("auto_memory_unit")
                    .width(110.0)
                    .selected_text(unit.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut unit, IntervalUnit::Minutes, "Minutes");
                        ui.selectable_value(&mut unit, IntervalUnit::Hours, "Hours");
                    });
            });
            ui.add_space(6.0);
            match parse_auto_interval(&self.auto_interval_input, unit) {
                Ok(value) => {
                    widgets::label(
                        ui,
                        format!(
                            "Runs every {} while Deryxen is running.",
                            interval_summary(value, unit)
                        ),
                        font_regular(12.0),
                        p.text_muted,
                    );
                }
                Err(err) => {
                    widgets::label(ui, err, font_medium(12.0), p.danger);
                }
            }
        });

        if let Some((value, unit)) = pick {
            self.auto_interval_input = value.to_string();
            self.auto_unit = unit;
            self.settings.auto_memory.value = value;
            self.settings.auto_memory.unit = unit;
            self.save_settings();
        } else {
            if unit != self.auto_unit {
                unit_changed = true;
                self.auto_unit = unit;
            }
            if unit_changed || text_changed {
                // Invalid input keeps the previous valid schedule and shows the
                // message from the field check above. Nothing is substituted.
                if let Ok(value) = parse_auto_interval(&self.auto_interval_input, self.auto_unit) {
                    if self.settings.auto_memory.value != value
                        || self.settings.auto_memory.unit != self.auto_unit
                    {
                        self.settings.auto_memory.value = value;
                        self.settings.auto_memory.unit = self.auto_unit;
                        self.save_settings();
                    }
                }
            }
        }

        ui.add_space(8.0);
        widgets::label(
            ui,
            "The scheduler runs inside the existing Deryxen background worker, so it keeps working when the main window is minimized or closed. It stops when Deryxen exits. Overlapping runs are skipped.",
            font_regular(12.0),
            p.text_faint,
        );
    }

    pub(crate) fn settings_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let settings_path = self.paths.settings_file.display().to_string();
        let db_path = self.paths.database_file.display().to_string();
        let data_dir = self.paths.data_dir.display().to_string();
        let jump_target = self.settings_jump.take();
        if let Some(section) = jump_target {
            if self.settings_section != section {
                self.settings_section_started = std::time::Instant::now();
            }
            self.settings_section = section;
        }

        page_header(
            ui,
            "Settings",
            "Appearance, startup, hotkey, battery history, screen time, local data and updates. Changes save as you make them.",
            &p,
            |_ui| {},
        );
        ui.add_space(12.0);

        // Left navigation for settings categories.
        let nav_w = 188.0;
        let content_w = (ui.available_width() - nav_w - 16.0).max(320.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.allocate_ui_with_layout(
                egui::vec2(nav_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(nav_w);
                    for (section, label) in SettingsSection::ALL {
                        let selected = self.settings_section == section;
                        if widgets::nav_item(ui, label, section.icon(), selected, &p).clicked() {
                            if self.settings_section != section {
                                self.settings_section_started = std::time::Instant::now();
                            }
                            self.settings_section = section;
                        }
                        ui.add_space(2.0);
                    }
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(content_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(content_w);
                    // Fade the new category in for a short, calm transition.
                    let fade = if crate::platform::animations_enabled() {
                        (self
                            .settings_section_started
                            .elapsed()
                            .as_secs_f32()
                            / MOTION_PAGE)
                            .clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let fade = 1.0 - (1.0 - fade).powi(2);
                    if fade < 1.0 {
                        ui.ctx().request_repaint();
                    }
                    ui.multiply_opacity(fade);
                    let section = self.settings_section;
                    widgets::section_header(
                        ui,
                        "Settings",
                        section.title(),
                        section.description(),
                        &p,
                    );
                    ui.add_space(14.0);
                    match self.settings_section {
                        SettingsSection::Appearance => {
        let mut theme = self.settings.theme;
        let mut theme_changed = false;
        let _section_rect = card(
            ui,
            &p,
            |ui| {
                setting_row(
                    ui,
                    "Theme",
                    "Follow Windows uses your Apps use light theme setting.",
                    300.0,
                    &p,
                    |ui| {
                        theme_changed = widgets::segmented(
                            ui,
                            &[
                                (ThemeMode::Dark, "Dark"),
                                (ThemeMode::Light, "Light"),
                                (ThemeMode::System, "Follow Windows"),
                            ],
                            &mut theme,
                            &p,
                        );
                    },
                );
                widgets::row_divider(ui, &p);
                widgets::label(
                    ui,
                    "Theme colors",
                    font_medium(13.5),
                    p.text,
                );
                ui.add_space(2.0);
                widgets::label(
                    ui,
                    "The four colors every screen uses. They follow the theme you pick.",
                    font_regular(12.5),
                    p.text_muted,
                );
                ui.add_space(10.0);
                let swatches: [(&str, Color32, Color32); 4] = [
                    ("Window", p.bg, p.text_muted),
                    ("Card", p.surface, p.text_muted),
                    ("Text", p.text, p.text_muted),
                    ("Accent", p.accent, p.text_muted),
                ];
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (name, color, caption) in swatches {
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(96.0, 44.0),
                            egui::Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(RADIUS_SM), color);
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(RADIUS_SM),
                            Stroke::new(1.0_f32, p.border_strong),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            egui::Pos2::new(rect.left(), rect.bottom() + 5.0),
                            Align2::LEFT_TOP,
                            name,
                            font_regular(11.5),
                            caption,
                        );
                        ui.add_space(0.0);
                    }
                });
                ui.add_space(22.0);
            },
        );
        if theme_changed {
            self.settings.theme = theme;
            self.apply_theme(ui.ctx());
            self.save_settings();
        }

        ui.add_space(16.0);

                        }
                        SettingsSection::Startup => {
        let _section_rect = card(
            ui,
            &p,
            |ui| {
                let mut run_at_startup = self.settings.run_at_startup;
                if setting_toggle(
                        ui,
                        "Run at Windows sign-in",
                        "Creates a Task Scheduler logon task named Deryxen for your account, with the highest run level. It starts minimized at sign-in without a UAC prompt.",
                        &mut run_at_startup,
                        &p,
                    ) {
                        let result = match std::env::current_exe() {
                            Ok(exe) => apply_autostart(run_at_startup, &exe),
                            Err(err) => Err(format!(
                                "Deryxen could not find its own executable ({err})."
                            )),
                        };
                        match result {
                            Ok(()) => {
                                self.settings.run_at_startup = run_at_startup;
                                self.save_settings();
                                self.toast(
                                    if run_at_startup {
                                        "Deryxen will start at Windows sign-in."
                                    } else {
                                        "Deryxen will not start at Windows sign-in."
                                    },
                                    Tone::Success,
                                );
                            }
                            Err(err) => self.toast(err, Tone::Warning),
                        }
                    }

                widgets::row_divider(ui, &p);
                let mut always_on_top = self.settings.always_on_top;
                if setting_toggle(
                    ui,
                    "Keep the main window on top",
                    "Pins the Deryxen window above normal windows.",
                    &mut always_on_top,
                    &p,
                ) {
                    self.settings.always_on_top = always_on_top;
                    self.save_settings();
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::WindowLevel(if always_on_top {
                            egui::WindowLevel::AlwaysOnTop
                        } else {
                            egui::WindowLevel::Normal
                        }));
                }
            },
        );

        ui.add_space(16.0);

                        }
                        SettingsSection::Hotkey => {
        let _section_rect = card(
                ui,
                &p,
                |ui| {
                    self.hotkey_recorder_ui(ui, &p);
                },
            );

        ui.add_space(16.0);

                        }
                        SettingsSection::Optimizer => {
                            self.memory_watcher_settings_ui(ui, &p);
                        }
                        SettingsSection::AutoMemory => {
                            self.auto_memory_settings_ui(ui, &p);
                        }
                        SettingsSection::TrayMonitoring => {
                            self.tray_monitoring_settings_ui(ui, &p);
                        }
                        SettingsSection::Battery => {
        let mut changed = false;
        let _section_rect = card(
                ui,
                &p,
                |ui| {
                    let mut record = self.settings.battery.monitor;
                    if setting_toggle(
                        ui,
                        "Record battery history",
                        "Stores one sample at each sample interval while Deryxen runs and a battery is present. When off, no new samples are added.",
                        &mut record,
                        &p,
                    ) {
                        self.settings.battery.monitor = record;
                        changed = true;
                        self.toast(
                            if record {
                                "Battery history recording is on."
                            } else {
                                "Battery history recording is paused."
                            },
                            Tone::Info,
                        );
                    }

                    widgets::row_divider(ui, &p);
                    let poll = self.settings.battery.poll_seconds;
                    setting_row(
                        ui,
                        "Live status refresh",
                        "How often live battery values update.",
                        250.0,
                        &p,
                        |ui| {
                            value_text(ui, format!("{poll} s"), &p);
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.settings.battery.poll_seconds, 2..=30)
                                        .show_value(false),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        },
                    );

                    widgets::row_divider(ui, &p);
                    let sample = self.settings.battery.sample_seconds;
                    setting_row(
                        ui,
                        "History sample interval",
                        "How often a history sample is stored while recording is on.",
                        250.0,
                        &p,
                        |ui| {
                            value_text(ui, format!("{sample} s"), &p);
                            if ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.settings.battery.sample_seconds,
                                        15..=300,
                                    )
                                    .show_value(false),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        },
                    );

                    widgets::row_divider(ui, &p);
                    let days = self.settings.battery.retention_days;
                    setting_row(
                        ui,
                        "Keep history for",
                        "Older samples are removed automatically. The database is kept when you uninstall.",
                        250.0,
                        &p,
                        |ui| {
                            value_text(ui, format!("{days} days"), &p);
                            if ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.settings.battery.retention_days,
                                        30..=1095,
                                    )
                                    .show_value(false),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        },
                    );

                    widgets::row_divider(ui, &p);
                    let mut low_alerts = self.settings.battery.low_battery_notifications;
                    if setting_toggle(
                        ui,
                        "Low battery alerts",
                        "Shows an in-app warning when the battery drops to the threshold while discharging.",
                        &mut low_alerts,
                        &p,
                    ) {
                        self.settings.battery.low_battery_notifications = low_alerts;
                        changed = true;
                    }
                    if self.settings.battery.low_battery_notifications {
                        widgets::row_divider(ui, &p);
                        let percent = self.settings.battery.low_battery_percent;
                        setting_row(
                            ui,
                            "Alert at or below",
                            "The warning appears once each time the level drops to this value.",
                            250.0,
                            &p,
                            |ui| {
                                value_text(ui, format!("{percent}%"), &p);
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.settings.battery.low_battery_percent,
                                            5..=50,
                                        )
                                        .show_value(false),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            },
                        );
                    }
                },
            );
        if changed {
            self.save_settings();
            self.refresh_history();
        }

        ui.add_space(16.0);

                        }
                        SettingsSection::Wellbeing => {
                            self.wellbeing_settings_ui(ui, &p);
                        }
                        SettingsSection::Data => {
        let _section_rect = card(
            ui,
            &p,
            |ui| {
                widgets::kv_row(ui, "Settings file", &settings_path, &p);
                ui.add_space(8.0);
                widgets::kv_row(ui, "History database", &db_path, &p);
                ui.add_space(8.0);
                widgets::kv_row(ui, "Data folder", &data_dir, &p);
                ui.add_space(8.0);
                widgets::label(
                    ui,
                    "The local database also holds Digital Wellbeing screen-time history for each application and day.",
                    font_regular(12.0),
                    p.text_muted,
                );
                widgets::row_divider(ui, &p);
                widgets::label(
                        ui,
                        "Memory cleaning uses NtSetSystemInformation, SetSystemFileCacheSize and EmptyWorkingSet. Battery data comes from GetSystemPowerStatus, CallNtPowerInformation, the battery device interface and, when needed, Win32_Battery through WMI.",
                        font_regular(12.0),
                        p.text_muted,
                    );
                ui.add_space(4.0);
                widgets::label(
                        ui,
                        "Battery history begins with the first real sample. Missing readings are stored and shown as Unavailable, never as zero.",
                        font_regular(12.0),
                        p.text_faint,
                    );
                widgets::row_divider(ui, &p);
                if widgets::button_ex(
                    ui,
                    "Open data folder",
                    Some(Icon::Folder),
                    BtnKind::Secondary,
                    &p,
                    true,
                    0.0,
                )
                .clicked()
                {
                    self.open_data_folder();
                }
            },
        );

        ui.add_space(16.0);

                        }
                        SettingsSection::About => {
        let logo = self.about_logo(ui.ctx());
        let build_target = if cfg!(target_arch = "aarch64") {
            "Windows 11 ARM64 (native)"
        } else {
            "Windows 11 x64 (native)"
        };
        let description = env!("CARGO_PKG_DESCRIPTION");
        let _section_rect = card(
            ui,
            &p,
            |ui| {
                // App mark, name and installed version.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(58.0), egui::Sense::hover());
                    if let Some(texture) = &logo {
                        ui.painter().image(
                            texture.id(),
                            icon_rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter()
                            .rect_filled(icon_rect, CornerRadius::same(14), p.accent);
                        ui.painter().text(
                            icon_rect.center(),
                            Align2::CENTER_CENTER,
                            "D",
                            font_bold(28.0),
                            p.on_accent,
                        );
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        widgets::label(ui, deryxen_core::PRODUCT, font_semibold(24.0), p.text);
                        widgets::label(
                            ui,
                            format!("Version {}, {}", deryxen_core::VERSION, build_target),
                            font_regular(12.5),
                            p.text_muted,
                        );
                    });
                });
                ui.add_space(12.0);
                widgets::label(ui, description, font_regular(13.5), p.text);
                widgets::row_divider(ui, &p);
                about_row(ui, "Developer", deryxen_core::AUTHORS, &p);
                ui.add_space(6.0);
                about_row(ui, "Copyright", deryxen_core::COPYRIGHT, &p);
                ui.add_space(6.0);
                about_row(
                    ui,
                    "License",
                    &format!("{} License", deryxen_core::LICENSE),
                    &p,
                );
                ui.add_space(6.0);
                about_row(ui, "Build", build_target, &p);
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(18.0, 6.0);
                    link_label(ui, "GitHub repository", core_update::REPOSITORY_URL, &p);
                    link_label(ui, "Releases", core_update::RELEASES_URL, &p);
                    link_label(ui, "Report an issue", core_update::SUPPORT_URL, &p);
                    link_label(ui, "License text", core_update::LICENSE_URL, &p);
                });

                ui.add_space(16.0);
                let (line, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 1.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(line, 0.0, p.divider);
                ui.add_space(16.0);

                self.about_updates_ui(ui, &p);
            },
        );
                        }
                    }
                },
            );
        });
    }
    /// Update status, Check for Updates, release notes and the automatic check toggle.
    fn about_updates_ui(&mut self, ui: &mut Ui, p: &Palette) {
        widgets::label(ui, "Updates", font_semibold(15.0), p.text);
        ui.add_space(2.0);
        widgets::label(
            ui,
            "Checks GitHub Releases for a newer stable version. Update files are verified with SHA-256 before they run.",
            font_regular(12.5),
            p.text_muted,
        );
        ui.add_space(12.0);

        let phase = self.update_phase.clone();
        let release = self.update_release.clone();
        let busy = self.update_busy();
        let checking = matches!(phase, UpdatePhase::Checking);
        let available = matches!(phase, UpdatePhase::Available) && release.is_some();
        let mut check_clicked = false;
        let mut download_clicked = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if widgets::button_ex(
                ui,
                if checking {
                    "Checking…"
                } else {
                    "Check for updates"
                },
                Some(Icon::Restart),
                BtnKind::Secondary,
                p,
                !busy,
                0.0,
            )
            .clicked()
            {
                check_clicked = true;
            }
            if available
                && widgets::button_ex(
                    ui,
                    "Download and install update",
                    Some(Icon::ArrowDown),
                    BtnKind::Primary,
                    p,
                    !busy,
                    0.0,
                )
                .clicked()
            {
                download_clicked = true;
            }
        });
        ui.add_space(10.0);

        match &phase {
            UpdatePhase::Idle => {
                widgets::label(
                    ui,
                    "Deryxen has not checked for updates yet.",
                    font_regular(13.0),
                    p.text_muted,
                );
            }
            UpdatePhase::Checking => {
                widgets::loading_row(ui, "Checking for updates…", p);
            }
            UpdatePhase::UpToDate => {
                widgets::icon_label(
                    ui,
                    Icon::Check,
                    "You're using the latest version.",
                    p.success,
                    font_medium(13.5),
                );
                if let Some(release) = &release {
                    ui.add_space(2.0);
                    widgets::label(
                        ui,
                        format!("Latest stable release: v{}", release.version),
                        font_regular(12.5),
                        p.text_muted,
                    );
                }
            }
            UpdatePhase::Available => {
                if let Some(release) = &release {
                    widgets::icon_label(
                        ui,
                        Icon::Info,
                        "A new version is available.",
                        p.accent_text,
                        font_medium(13.5),
                    );
                    ui.add_space(10.0);
                    Frame::new()
                        .fill(p.surface_alt)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            about_row(ui, "Latest version", &format!("v{}", release.version), p);
                            ui.add_space(6.0);
                            about_row(
                                ui,
                                "Installed version",
                                &format!("v{}", deryxen_core::VERSION),
                                p,
                            );
                            if let Some(date) = release
                                .published_at
                                .as_deref()
                                .and_then(core_update::format_release_date)
                            {
                                ui.add_space(6.0);
                                about_row(ui, "Release date", &date, p);
                            }
                            let notes = core_update::brief_notes(&release.notes, 8, 520);
                            if !notes.is_empty() {
                                ui.add_space(10.0);
                                widgets::label(
                                    ui,
                                    "Release notes",
                                    font_medium(12.0),
                                    p.text_muted,
                                );
                                ui.add_space(3.0);
                                widgets::label(ui, notes, font_regular(12.5), p.text);
                            }
                            ui.add_space(10.0);
                            link_label(ui, "View release on GitHub", &release.page_url, p);
                        });
                }
            }
            UpdatePhase::CheckFailed(reason) => {
                widgets::icon_label(
                    ui,
                    Icon::Info,
                    "Unable to check for updates.",
                    p.warning,
                    font_medium(13.5),
                );
                ui.add_space(3.0);
                widgets::label(ui, reason, font_regular(12.5), p.text_muted);
                ui.add_space(2.0);
                widgets::label(
                    ui,
                    "Check your internet connection and try again.",
                    font_regular(12.5),
                    p.text_faint,
                );
            }
            UpdatePhase::Downloading { received, total } => {
                let fraction = if *total > 0 {
                    *received as f32 / *total as f32
                } else {
                    0.0
                };
                widgets::label(ui, "Downloading update…", font_medium(13.5), p.text);
                ui.add_space(6.0);
                widgets::progress_bar(ui, fraction, p.accent, p, 8.0, 0.0);
                ui.add_space(4.0);
                widgets::label(
                    ui,
                    format!(
                        "{} of {} ({:.0}%)",
                        deryxen_core::format::bytes(*received),
                        deryxen_core::format::bytes(*total),
                        fraction * 100.0
                    ),
                    font_mono(11.5),
                    p.text_muted,
                );
            }
            UpdatePhase::Verifying => {
                widgets::label(
                    ui,
                    "Verifying the download with SHA-256…",
                    font_medium(13.5),
                    p.text,
                );
            }
            UpdatePhase::DownloadFailed(reason) => {
                widgets::icon_label(
                    ui,
                    Icon::Info,
                    "Update download failed.",
                    p.danger,
                    font_medium(13.5),
                );
                ui.add_space(3.0);
                widgets::label(ui, reason, font_regular(12.5), p.text_muted);
                ui.add_space(8.0);
                if widgets::button(ui, "Try again", BtnKind::Secondary, p, true).clicked() {
                    download_clicked = true;
                }
            }
            UpdatePhase::InstallFailed(reason) => {
                widgets::icon_label(
                    ui,
                    Icon::Info,
                    "The update could not be installed.",
                    p.danger,
                    font_medium(13.5),
                );
                ui.add_space(3.0);
                widgets::label(ui, reason, font_regular(12.5), p.text_muted);
                ui.add_space(8.0);
                if widgets::button(ui, "Try again", BtnKind::Secondary, p, true).clicked() {
                    download_clicked = true;
                }
            }
            UpdatePhase::Installing => {
                widgets::label(
                    ui,
                    "Starting the installer. Deryxen will close and reopen as the new version.",
                    font_medium(13.5),
                    p.text,
                );
            }
        }

        ui.add_space(16.0);
        let mut auto_check = self.settings.updates.auto_check;
        if setting_toggle(
            ui,
            "Automatically check for updates",
            "Runs one check shortly after Deryxen starts, then about once a day. A new version only shows a small hint in the sidebar until you open About.",
            &mut auto_check,
            p,
        ) {
            self.settings.updates.auto_check = auto_check;
            self.save_settings();
            if auto_check {
                // Let the normal startup delay and last-checked time decide when to run.
                self.update_last_auto_attempt = None;
            }
        }
        ui.add_space(8.0);
        let last_text = match self
            .settings
            .updates
            .last_checked
            .and_then(core_update::format_local_time)
        {
            Some(time) => format!("Last checked: {time}"),
            None => "Last checked: never".to_string(),
        };
        widgets::label(ui, last_text, font_regular(12.5), p.text_muted);

        if check_clicked {
            self.request_update_check(ui.ctx());
        }
        if download_clicked {
            self.start_update_download(ui.ctx());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::epaint::{ClippedPrimitive, ImageData, Primitive};
    use eframe::egui::{ColorImage, TextureId};
    use std::collections::HashMap;

    /// Visual check helper. Renders the real Optimizer settings section into a
    /// software-rasterized PNG on a machine without a display. Run with
    /// DERYXEN_SETTINGS_SNAPSHOT=<path> and --ignored.
    #[test]
    #[ignore]
    #[allow(clippy::chunks_exact_to_as_chunks, clippy::needless_range_loop)]
    fn snapshot_optimizer_settings() {
        let Ok(path) = std::env::var("DERYXEN_SETTINGS_SNAPSHOT") else {
            return;
        };
        let width = 760usize;
        let height = 900usize;
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let p = Palette::for_mode(ThemeMode::Dark, true);
        crate::theme::apply_style(&ctx, &p);
        let mut settings = MemoryWatcherSettings::default();
        let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
        let mut primitives: Vec<ClippedPrimitive> = Vec::new();
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(width as f32, height as f32),
                )),
                ..Default::default()
            };
            let out = ctx.run(raw, |octx| {
                egui::CentralPanel::default()
                    .frame(Frame::new().fill(p.bg))
                    .show(octx, |ui| {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.set_width((width as f32 - 24.0).max(320.0));
                                widgets::section_header(
                                    ui,
                                    "Settings",
                                    "Deryxen Optimizer",
                                    "Compact Optimizer window and live memory monitoring.",
                                    &p,
                                );
                                ui.add_space(14.0);
                                let mut state = OptimizerSectionState {
                                    settings: &mut settings,
                                };
                                let _ = optimizer_section_ui(ui, &p, &mut state);
                            });
                        });
                    });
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

        let mut fb = vec![[p.bg.r() as f32, p.bg.g() as f32, p.bg.b() as f32]; width * height];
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
                        let pos = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                        if !clip.contains(pos) {
                            continue;
                        }
                        let w0 = edge(v[1].pos, v[2].pos, pos) / area;
                        let w1 = edge(v[2].pos, v[0].pos, pos) / area;
                        let w2 = edge(v[0].pos, v[1].pos, pos) / area;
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
        let big = image::imageops::resize(
            &img,
            (width as u32 * 3) / 2,
            (height as u32 * 3) / 2,
            image::imageops::FilterType::Lanczos3,
        );
        big.save(&path).unwrap();
    }
}
