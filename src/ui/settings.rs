//! Bardwidth v0.22.0 | Focused settings groups with saved motion preferences.
use super::*;

fn hint(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(13.)
            .color(appearance::palette(ui).muted),
    );
}

impl App {
    pub(super) fn settings_navigation(&mut self, ui: &mut Ui) {
        if let Some(section) = widgets::tabs(
            ui,
            self.settings_section,
            &[
                (SettingsSection::Appearance, "Appearance", ""),
                (SettingsSection::Audio, "Audio & playback", ""),
                (SettingsSection::Support, "Backup & diagnostics", ""),
                (SettingsSection::Updates, "Updates", ""),
                (SettingsSection::Credits, "Credits", ""),
            ],
        ) {
            self.settings_section = section;
            if section == SettingsSection::Audio {
                self.send(Command::RefreshOutputDevices);
            }
        }
        ui.add_space(8.);
    }

    pub(super) fn settings(&mut self, ui: &mut Ui, v: &View) {
        let section_id = match self.settings_section {
            SettingsSection::Appearance => "appearance",
            SettingsSection::Audio => "audio",
            SettingsSection::Support => "support",
            SettingsSection::Updates => "updates",
            SettingsSection::Credits => "credits",
        };
        widgets::page(ui, ("bardwidth-settings", section_id), |ui| {
            ui.set_max_width(ui.available_width().min(940.));
            match self.settings_section {
                SettingsSection::Appearance => self.appearance_settings(ui, v),
                SettingsSection::Audio => {
                    widgets::card(ui, "Audio output", |ui| self.output_settings(ui, v));
                    self.playback_settings(ui, v);
                }
                SettingsSection::Support => self.recovery_settings(ui, v),
                SettingsSection::Credits => self.state.sleeves.credits(ui),
                SettingsSection::Updates => {
                    #[cfg(any(windows, target_os = "linux", test))]
                    widgets::card(ui, "App updates", |ui| self.update_settings(ui, v));
                }
            }
        });
    }

    pub(super) fn appearance_settings(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let mut preferences = self.appearance_pending.unwrap_or(v.db.appearance);
        let previous = preferences;
        widgets::card(ui, "Color & theme", |ui| {
            ui.label(caption(ui, "Mode"));
            let modes = AppearanceMode::ALL.map(|mode| {
                let hint = match mode {
                    AppearanceMode::System => {
                        "Follow your desktop appearance. Defaults to Light when unavailable."
                    }
                    AppearanceMode::Light => "Use a light background.",
                    AppearanceMode::Dark => "Use a dark background.",
                };
                (mode, mode.label(), hint)
            });
            if let Some(mode) = widgets::segmented(ui, "appearance-mode", preferences.mode, &modes)
            {
                preferences.mode = mode;
            }
            ui.add_space(4.);
            ui.label(caption(ui, "Theme"));
            ui.horizontal_wrapped(|ui| {
                for theme in AppearanceTheme::ALL {
                    let selected =
                        preferences.theme == theme && preferences.custom_accent.is_none();
                    let [r, g, b] = theme.accent(p.dark);
                    let color = Color32::from_rgb(r, g, b);
                    if widgets::swatch(ui, color, selected, theme.label()).clicked() {
                        preferences.theme = theme;
                        preferences.custom_accent = None;
                        self.appearance_hex_error = false;
                    }
                }
            });
            let mut custom = preferences.custom_accent.is_some();
            if widgets::switch(ui, &mut custom, "Custom accent color")
                .on_hover_text("Choose an accent. Text and icons adjust to keep their contrast.")
                .changed()
            {
                preferences.custom_accent = custom.then(|| preferences.accent(p.dark));
                self.appearance_hex_error = false;
            }
            if let Some(mut rgb) = preferences.custom_accent {
                if self.appearance_hex_source != Some(rgb) {
                    self.appearance_hex = appearance::hex(rgb);
                    self.appearance_hex_source = Some(rgb);
                    self.appearance_hex_error = false;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(caption(ui, "Accent"));
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        preferences.custom_accent = Some(rgb);
                        self.appearance_hex = appearance::hex(rgb);
                        self.appearance_hex_source = Some(rgb);
                        self.appearance_hex_error = false;
                    }
                    ui.label("Hex");
                    let edit = ui.add(
                        TextEdit::singleline(&mut self.appearance_hex)
                            .id_salt("appearance-accent-hex")
                            .desired_width(84.)
                            .margin(Margin::symmetric(8, 6))
                            .char_limit(7)
                            .hint_text("#00843D"),
                    );
                    let enter =
                        edit.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                    if ui.add(action(ui, "Apply color")).clicked() || enter {
                        if let Some(value) = appearance::parse_hex(&self.appearance_hex) {
                            preferences.custom_accent = Some(value);
                            self.appearance_hex = appearance::hex(value);
                            self.appearance_hex_source = Some(value);
                            self.appearance_hex_error = false;
                        } else {
                            self.appearance_hex_error = true;
                        }
                    }
                });
                if self.appearance_hex_error {
                    ui.colored_label(p.error, "Enter a hex color such as #00843D or #F80.");
                }
            } else {
                self.appearance_hex_source = None;
            }
            ui.add_space(4.);
            CollapsingHeader::new("Preview colors")
                .id_salt("appearance-preview")
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let _ = ui.add(primary(ui, "Primary button"));
                        let _ = ui.add(action(ui, "Secondary button"));
                        let _ = ui.selectable_label(true, "Selected item");
                        ui.label(RichText::new("Accent text").color(p.accent_text));
                    });
                });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(action(ui, "Reset appearance"))
                    .on_hover_text(
                        "Restore Light mode and the Green theme. Keep the motion setting.",
                    )
                    .clicked()
                {
                    preferences = AppearancePreferences {
                        animations_enabled: preferences.animations_enabled,
                        ..AppearancePreferences::default()
                    };
                    self.appearance_hex.clear();
                    self.appearance_hex_source = None;
                    self.appearance_hex_error = false;
                }
                hint(ui, "Reset colors and display mode.");
            });
        });
        widgets::card(ui, "Motion", |ui| {
            widgets::switch(
                ui,
                &mut preferences.animations_enabled,
                "Interface animations",
            )
            .on_hover_text(
                "Page transitions, the live sound display and moving artwork. This setting affects visual motion only.",
            );
            hint(
                ui,
                "Turn off for a still interface on slower PCs. Motion also stops while another window has the focus.",
            );
        });
        widgets::card(ui, "Keyboard", |ui| {
            CollapsingHeader::new("Keyboard shortcuts")
                .id_salt("keyboard-shortcuts-section")
                .show(ui, Self::shortcut_list);
        });
        hint(ui, "Changes save automatically.");
        if preferences != previous {
            self.appearance_pending = Some(preferences);
            appearance::apply(ui.ctx(), preferences);
            self.send(Command::Appearance(preferences));
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn playback_settings(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let mut preferences = v.db.playback.clone();
        widgets::card(ui, "Volume & transitions", |ui| {
            widgets::switch(
                ui,
                &mut preferences.consistent_volume,
                "Keep track volumes more consistent",
            )
            .on_hover_text(
                "Use measured song levels while preserving your volume setting and song dynamics.",
            );
            let mut fade = v.db.fade;
            if widgets::slider(ui, "Crossfade", &mut fade, 0.5..=12., 0.5, |value| {
                format!("{value:.1} s")
            })
            .on_hover_text("Blend automatic song changes over this duration.")
            .changed()
            {
                self.send(Command::Fade(fade));
            }
        });
        widgets::card(ui, "", |ui| self.auto_queue_controls(ui, v));
        widgets::card(ui, "During calls & other audio", |ui| {
            for (id, label, value) in [
                (
                    "speech-response",
                    "Dialogue, cinematics and calls",
                    &mut preferences.speech,
                ),
                (
                    "media-response",
                    "Other apps playing audio",
                    &mut preferences.other_audio,
                ),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(label);
                    ComboBox::from_id_salt(id)
                        .selected_text(value.label())
                        .show_ui(ui, |ui| {
                            for action in PlaybackAction::ALL {
                                ui.selectable_value(value, action, action.label());
                            }
                        });
                });
            }
            let can_lower = preferences.speech == PlaybackAction::Lower
                || preferences.other_audio == PlaybackAction::Lower;
            ui.add_enabled_ui(can_lower, |ui| {
                widgets::slider(
                    ui,
                    "Volume while lowered",
                    &mut preferences.lowered_volume,
                    0.05..=0.8,
                    0.05,
                    |value| format!("{:.0}%", value * 100.0),
                )
                .on_hover_text("Relative to your normal volume. Your main volume setting is kept.");
            });
            if !v.db.adaptive {
                ui.label(
                    RichText::new("Other app audio handling needs Game sync.")
                        .size(13.)
                        .color(p.warning),
                )
                .on_hover_text("Calls and computer lock handling use available system signals.");
            }
        });
        widgets::card(ui, "", |ui| {
            CollapsingHeader::new("Advanced playback")
                .id_salt("advanced-playback")
                .show(ui, |ui| {
                    ui.label(caption(ui, "While away"));
                    widgets::switch(
                        ui,
                        &mut preferences.pause_on_lock,
                        "Pause when the computer locks",
                    );
                    widgets::switch(
                        ui,
                        &mut preferences.resume_after_unlock,
                        "Resume after unlocking or waking",
                    );
                    let mut idle = preferences.idle_after_minutes > 0;
                    if widgets::switch(ui, &mut idle, "Pause after inactivity").changed() {
                        preferences.idle_after_minutes = if idle { 10 } else { 0 };
                    }
                    if idle {
                        let mut minutes = f32::from(preferences.idle_after_minutes);
                        if widgets::slider(ui, "Idle time", &mut minutes, 1.0..=120., 1., |value| {
                            format!("{value:.0} min")
                        })
                        .on_hover_text(
                            "Keyboard, mouse and supported controller input reset the timer. Turn off while watching without input.",
                        )
                        .changed()
                        {
                            preferences.idle_after_minutes = minutes.round() as u16;
                        }
                        if !v.controller_status.is_empty() {
                            compact_text(ui, &v.controller_status, p.muted, 2);
                        }
                    }
                    ui.add_space(12.);
                    ui.label(caption(ui, "Audio device changes"));
                    widgets::switch(
                        ui,
                        &mut preferences.allow_default_fallback,
                        "Switch to System default if the output disconnects",
                    )
                    .on_hover_text("When off, playback waits for your chosen audio device.");
                    widgets::switch(
                        ui,
                        &mut preferences.resume_when_device_returns,
                        "Resume when the selected audio device returns",
                    );
                    ui.add_space(12.);
                    ui.label(caption(ui, "Audio routing & game context"));
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Watch other audio on");
                        ComboBox::from_id_salt("observed_audio_scope")
                            .selected_text(preferences.audio_scope.label())
                            .show_ui(ui, |ui| {
                                for scope in crate::system_context::AudioScope::ALL {
                                    ui.selectable_value(
                                        &mut preferences.audio_scope,
                                        scope,
                                        scope.label(),
                                    );
                                }
                            })
                            .response
                            .on_hover_text(
                                "Choose the selected output when game, chat or virtual audio use separate routes. Calls remain a separate signal.",
                            );
                    });
                    widgets::switch(
                        ui,
                        &mut preferences.context_continuity,
                        "Keep game context during brief app switches",
                    )
                    .on_hover_text(
                        "Keep a game that remains visible on the selected monitor in context for up to 5 seconds, then use your Alt+Tab setting.",
                    );
                    if !v.system_status.is_empty() {
                        ui.add_space(8.);
                        compact_text(ui, &v.system_status, p.muted, 3);
                    }
                });
        });
        if preferences != v.db.playback {
            self.send(Command::PlaybackPreferences(preferences));
        }
    }

    pub(super) fn recovery_settings(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        widgets::card(ui, "Library backups", |ui| {
            hint(
                ui,
                "Save playlists, likes, music locations and preferences.",
            );
            let ready = v.library_writable
                && !v.scanning
                && !v.scanning_games
                && !v.importing_playlist
                && !v.teaching;
            ui.horizontal_wrapped(|ui| {
                if ui.add(action(ui, "Export library backup")).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Library backup", &["json"])
                        .set_file_name("Bardwidth-library-backup.json")
                        .save_file()
                {
                    self.send(Command::ExportLibrary(path));
                }
                if ui
                    .add_enabled(ready, action(ui, "Import library backup"))
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Library backup", &["json"])
                        .pick_file()
                {
                    self.appearance_pending = None;
                    self.send(Command::ImportLibrary(path));
                }
                if ui
                    .add_enabled(
                        ready && v.backup.is_some(),
                        action(ui, "Restore last saved backup"),
                    )
                    .clicked()
                {
                    self.appearance_pending = None;
                    self.send(Command::RestoreLibrary);
                }
            });
            ui.label(
                RichText::new(
                    "Import and restore replace your active library. The previous library is kept as a backup.",
                )
                .size(13.)
                .color(p.warning),
            );
            if let Some(backup) = &v.backup {
                ui.label(
                    RichText::new(format!(
                        "Local backup available · {:.1} KiB",
                        backup.bytes as f64 / 1024.
                    ))
                    .size(13.)
                    .color(p.accent_text),
                );
            } else {
                hint(
                    ui,
                    "A backup is created after the library saves successfully.",
                );
            }
            if !v.library_writable {
                ui.colored_label(
                    p.error,
                    "Close the other Bardwidth window before restoring.",
                );
            }
        });
        widgets::card(ui, "Troubleshooting", |ui| {
            hint(
                ui,
                "Copy a report to help diagnose playback or game detection.",
            );
            self.diagnostic_copy_controls(ui, v);
            CollapsingHeader::new("Report contents")
                .id_salt("diagnostic-report-contents")
                .show(ui, |ui| {
                    hint(ui, "Includes playback, filters, capture status and recent state changes.");
                    hint(ui, "Enable verbose logging before reproducing a problem. It keeps a limited local history using anonymous song labels.");
                    hint(ui, "Excludes screen contents, document titles, song names, device names and personal paths.");
                });
            if !v.retry_message.is_empty() {
                ui.label(&v.retry_message);
                if ui.add(action(ui, "Retry playback now")).clicked() {
                    self.send(Command::RetryPlayback);
                }
            }
        });
    }

    pub(super) fn diagnostic_copy_controls(&mut self, ui: &mut Ui, v: &View) {
        let mut verbose_logging = v.db.verbose_logging;
        if widgets::switch(ui, &mut verbose_logging, "Verbose logging").changed() {
            self.send(Command::VerboseLogging(verbose_logging));
        }
        hint(
            ui,
            "Adds detail to copied reports. Turning off clears the history.",
        );
        let now = ui.input(|input| input.time);
        let copied = self
            .diagnostic_copied_until
            .is_some_and(|until| now < until);
        if !copied {
            self.diagnostic_copied_until = None;
        }
        ui.horizontal_wrapped(|ui| {
            let label = if copied {
                "Copied"
            } else {
                "Copy diagnostic report"
            };
            if ui.add(action(ui, label)).clicked() {
                ui.ctx().copy_text(crate::diagnostics::report(v));
                self.diagnostic_copied_until = Some(now + 4.0);
                ui.ctx().request_repaint();
            }
            if let Some(until) = self.diagnostic_copied_until {
                ui.colored_label(
                    appearance::palette(ui).accent_text,
                    "Diagnostic report copied to clipboard.",
                );
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64((until - now).max(0.0)));
            }
        });
    }

    #[cfg(any(windows, target_os = "linux", test))]
    pub(super) fn update_settings(&mut self, ui: &mut Ui, v: &View) {
        use crate::update::Status;
        let p = appearance::palette(ui);
        ui.label(concat!("Installed version  ", env!("CARGO_PKG_VERSION")));
        if matches!(self.updates.status, Status::PackageManaged) {
            #[cfg(windows)]
            {
                ui.label(concat!(
                    "Windows package  ",
                    env!("CARGO_PKG_VERSION"),
                    ".0"
                ));
                ui.label("Update Bardwidth through Microsoft Store or your package provider.");
            }
            #[cfg(target_os = "linux")]
            ui.label("Update Bardwidth through your distribution's software updater.");
            return;
        }
        if !self.updates.portable_allowed() {
            if let Status::Error(error) = &self.updates.status {
                ui.colored_label(p.error, error);
            }
            return;
        }
        if ui
            .add_enabled(!self.updates.busy(), action(ui, "Check for updates"))
            .clicked()
        {
            self.updates.check(ui.ctx());
        }
        let mut automatic = self.updates.automatic;
        if widgets::switch(
            ui,
            &mut automatic,
            "Check automatically when Bardwidth starts",
        )
        .changed()
        {
            self.updates.set_automatic(automatic);
        }
        hint(ui, "Updates install when you choose Update and restart.");
        if self.updates.preference_error {
            ui.colored_label(
                p.error,
                "Could not save your choice. The previous setting still applies.",
            );
        }
        ui.add_space(4.);
        match &self.updates.status {
            Status::Idle | Status::PackageManaged => {}
            Status::Checking => {
                ui.horizontal(|ui| {
                    appearance::busy_indicator(ui);
                    ui.label("Checking for updates…");
                });
            }
            Status::Current => {
                ui.colored_label(p.accent_text, "Bardwidth is up to date.");
            }
            Status::Available(release) => {
                ui.colored_label(
                    p.accent_text,
                    format!("Version {} is available.", release.version),
                );
                hint(
                    ui,
                    "Playback stops when the update is ready. Your library and settings are kept.",
                );
                let ready = v.library_writable
                    && !v.scanning
                    && !v.scanning_games
                    && !v.importing_playlist
                    && !v.teaching
                    && v.storage_error.is_empty();
                if ui
                    .add_enabled(ready, primary(ui, "Update and restart"))
                    .clicked()
                {
                    self.updates.install(ui.ctx());
                }
                if !ready {
                    ui.label(
                        "Finish scans or imports and resolve any library warning before updating.",
                    );
                }
            }
            Status::Installing => {
                ui.horizontal(|ui| {
                    appearance::busy_indicator(ui);
                    ui.label("Downloading and checking the update…");
                });
            }
            Status::Restarting => {
                ui.label("Restarting Bardwidth…");
            }
            Status::Error(error) => {
                ui.colored_label(p.error, error);
            }
        }
    }

    pub(super) fn output_settings(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let preferred = v.db.output_device.as_deref();
        let preferred_device = v.audio_devices.iter().find(|device| {
            Some(device.id.as_str()) == preferred || Some(device.name.as_str()) == preferred
        });
        let label = match (preferred, preferred_device) {
            (None, _) => "System default",
            (Some(_), Some(device)) => device.name.as_str(),
            (Some(_), None) => "Saved device unavailable",
        };
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("playback_device")
                .width(ui.available_width().min(320.))
                .truncate()
                .selected_text(label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(preferred.is_none(), "System default")
                        .clicked()
                    {
                        self.send(Command::SetOutputDevice(None));
                    }
                    for device in v.audio_devices.iter() {
                        let selected = preferred == Some(device.id.as_str())
                            || preferred == Some(device.name.as_str());
                        if ui.selectable_label(selected, &device.name).clicked() {
                            self.send(Command::SetOutputDevice(Some(device.id.clone())));
                        }
                    }
                });
            if ui.add(action(ui, "Refresh devices")).clicked() {
                self.send(Command::RefreshOutputDevices);
            }
        });
        if !v.audio_device_error.is_empty() {
            ui.colored_label(p.error, &v.audio_device_error);
        } else if preferred.is_some() && preferred_device.is_none() {
            ui.label("Connect the saved device, then refresh.");
        }
        if !v.output_device_name.is_empty() {
            hint(ui, &format!("Current output · {}", v.output_device_name));
        }
    }
}
