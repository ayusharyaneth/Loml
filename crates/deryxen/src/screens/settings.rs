//! Settings screen: theme, startup, hotkey, battery history, data and about.

use super::{page_header, text_edit};
use crate::app::{DeryxenApp, Screen};
use crate::theme::*;
use crate::widgets::{self, BtnKind, Icon, Tone};
use deryxen_core::settings::parse_hotkey;
use deryxen_core::startup::apply_autostart;
use eframe::egui::{self, Align, Layout, Ui};

impl DeryxenApp {
    fn apply_hotkey(&mut self) {
        let Some(spec) = parse_hotkey(&self.hotkey_input) else {
            self.hotkey_error =
                Some("Use at least one modifier and one key, for example Ctrl+Alt+M.".to_string());
            return;
        };
        let normalized = spec.normalized();
        #[cfg(windows)]
        {
            match crate::platform::register_hotkey(&spec) {
                Ok(state) => {
                    self.hotkey_state = Some(state);
                }
                Err(err) => {
                    self.hotkey_error = Some(err);
                    return;
                }
            }
        }
        self.settings.hotkey = normalized.clone();
        self.hotkey_input = normalized.clone();
        self.hotkey_error = None;
        self.save_settings();
        #[cfg(windows)]
        let note = format!("Global hotkey set to {normalized}.");
        #[cfg(not(windows))]
        let note = format!("Hotkey {normalized} saved. Global hotkeys work in the Windows build.");
        self.toast(note, Tone::Success);
    }

    pub(crate) fn settings_screen_ui(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let settings_path = self.paths.settings_file.display().to_string();
        let db_path = self.paths.database_file.display().to_string();
        let data_dir = self.paths.data_dir.display().to_string();

        page_header(ui, "Settings", Screen::Settings.subtitle(), &p, |ui| {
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
        });
        ui.add_space(14.0);

        // ------------------------------------------------------------
        // Appearance
        // ------------------------------------------------------------
        widgets::card_frame(&p).show(ui, |ui| {
            widgets::card_title(
                ui,
                "Appearance",
                Some("Both themes use the same layout and colors are checked for text contrast."),
                &p,
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    widgets::label(ui, "Theme", font_medium(14.0), p.text);
                    widgets::label(
                        ui,
                        "\"Follow Windows\" reads your Apps use light theme setting.",
                        font_regular(12.0),
                        p.text_muted,
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut theme = self.settings.theme;
                    let changed = widgets::segmented(
                        ui,
                        &[
                            (ThemeMode::Dark, "Dark"),
                            (ThemeMode::Light, "Light"),
                            (ThemeMode::System, "Follow Windows"),
                        ],
                        &mut theme,
                        &p,
                    );
                    if changed {
                        self.settings.theme = theme;
                        self.apply_theme(ui.ctx());
                        self.save_settings();
                    }
                });
            });
        });

        ui.add_space(14.0);

        // ------------------------------------------------------------
        // Startup and window
        // ------------------------------------------------------------
        widgets::card_frame(&p).show(ui, |ui| {
            widgets::card_title(ui, "Startup & window", Some("How Deryxen starts and behaves when you close its window."), &p);
            ui.add_space(6.0);

            let mut run_at_startup = self.settings.run_at_startup;
            if widgets::toggle_row(
                ui,
                "Run at Windows sign-in",
                "Creates a Task Scheduler logon task named Deryxen for your account, with the highest run level. It starts minimized at sign-in without a UAC prompt.",
                &mut run_at_startup,
                &p,
            ) {
                let result = match std::env::current_exe() {
                    Ok(exe) => apply_autostart(run_at_startup, &exe),
                    Err(err) => Err(format!("Deryxen could not find its own executable ({err}).")),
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

            let mut start_minimized = self.settings.start_minimized;
            if widgets::toggle_row(
                ui,
                "Start minimized to the notification area",
                "Deryxen starts in the tray and the dock still appears. Open the window from the tray menu.",
                &mut start_minimized,
                &p,
            ) {
                self.settings.start_minimized = start_minimized;
                self.save_settings();
            }

            let mut close_to_tray = self.settings.close_to_tray;
            if widgets::toggle_row(
                ui,
                "Close to the notification area",
                "The X button hides the window. Use Quit Deryxen in the tray menu to exit fully.",
                &mut close_to_tray,
                &p,
            ) {
                self.settings.close_to_tray = close_to_tray;
                self.save_settings();
            }

            let mut always_on_top = self.settings.always_on_top;
            if widgets::toggle_row(
                ui,
                "Keep the main window on top",
                "Pins the Deryxen window above normal windows.",
                &mut always_on_top,
                &p,
            ) {
                self.settings.always_on_top = always_on_top;
                self.save_settings();
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(if always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                }));
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(8.0);
            widgets::label(ui, "Global hotkey", font_medium(14.0), p.text);
            widgets::label(
                ui,
                "Starts an optimization from any app. Default: Ctrl+Alt+M.",
                font_regular(12.0),
                p.text_muted,
            );
            ui.add_space(4.0);
            let mut apply = false;
            let mut clear_error = false;
            ui.horizontal(|ui| {
                let resp = text_edit(ui, &mut self.hotkey_input, "Ctrl+Alt+M", 190.0);
                if resp.changed() {
                    clear_error = true;
                }
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if widgets::button(ui, "Apply hotkey", BtnKind::Secondary, &p, true).clicked() || enter {
                    apply = true;
                }
            });
            if clear_error && self.hotkey_error.is_some() {
                self.hotkey_error = None;
            }
            if apply {
                self.apply_hotkey();
            }
            if let Some(err) = &self.hotkey_error {
                ui.add_space(3.0);
                widgets::label(ui, err.clone(), font_regular(12.0), p.warning);
            } else {
                ui.add_space(3.0);
                widgets::label(
                    ui,
                    format!("Active hotkey: {}", self.settings.hotkey),
                    font_mono(11.5),
                    p.text_faint,
                );
            }
        });

        ui.add_space(14.0);

        // ------------------------------------------------------------
        // Battery and history
        // ------------------------------------------------------------
        widgets::card_frame(&p).show(ui, |ui| {
            widgets::card_title(ui, "Battery & history", Some("History lives in a local SQLite file. Deryxen only stores samples that it reads from Windows."), &p);
            ui.add_space(6.0);
            let mut changed = false;

            let mut record = self.settings.battery.monitor;
            if widgets::toggle_row(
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

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                widgets::label(ui, "Live status refresh", font_medium(13.5), p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::label(ui, format!("{} s", self.settings.battery.poll_seconds), font_mono_medium(12.5), p.text);
                    if ui.add(egui::Slider::new(&mut self.settings.battery.poll_seconds, 2..=30).show_value(false)).changed() {
                        changed = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                widgets::label(ui, "History sample interval", font_medium(13.5), p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::label(ui, format!("{} s", self.settings.battery.sample_seconds), font_mono_medium(12.5), p.text);
                    if ui.add(egui::Slider::new(&mut self.settings.battery.sample_seconds, 15..=300).show_value(false)).changed() {
                        changed = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                widgets::label(ui, "Keep history for", font_medium(13.5), p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::label(ui, format!("{} days", self.settings.battery.retention_days), font_mono_medium(12.5), p.text);
                    if ui.add(egui::Slider::new(&mut self.settings.battery.retention_days, 30..=1095).show_value(false)).changed() {
                        changed = true;
                    }
                });
            });
            widgets::label(
                ui,
                "Older samples are removed automatically. The database is kept when you uninstall.",
                font_regular(11.5),
                p.text_faint,
            );

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            let mut low_alerts = self.settings.battery.low_battery_notifications;
            if widgets::toggle_row(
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
                ui.horizontal(|ui| {
                    widgets::label(ui, "Alert at or below", font_medium(13.5), p.text);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::label(ui, format!("{}%", self.settings.battery.low_battery_percent), font_mono_medium(12.5), p.text);
                        if ui.add(egui::Slider::new(&mut self.settings.battery.low_battery_percent, 5..=50).show_value(false)).changed() {
                            changed = true;
                        }
                    });
                });
            }

            if changed {
                self.save_settings();
                self.refresh_history();
            }
        });

        ui.add_space(14.0);

        // ------------------------------------------------------------
        // Data and about
        // ------------------------------------------------------------
        widgets::card_frame(&p).show(ui, |ui| {
            widgets::card_title(ui, "Data & about", Some("Everything stays on this PC. Deryxen sends no telemetry."), &p);
            ui.add_space(8.0);
            widgets::kv_row(ui, "Settings file", &settings_path, &p);
            widgets::kv_row(ui, "History database", &db_path, &p);
            widgets::kv_row(ui, "Data folder", &data_dir, &p);
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            widgets::kv_row(ui, "Version", deryxen_core::VERSION, &p);
            widgets::kv_row(ui, "License", "MIT", &p);
            widgets::kv_row(
                ui,
                "Build target",
                if cfg!(target_arch = "aarch64") {
                    "Windows 11 ARM64 (native)"
                } else {
                    "Windows 11 x64 (native)"
                },
                &p,
            );
            ui.add_space(8.0);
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
            ui.add_space(8.0);
            if widgets::button_ex(ui, "Open data folder", Some(Icon::Folder), BtnKind::Secondary, &p, true, 0.0).clicked() {
                self.open_data_folder();
            }
        });
    }
}
