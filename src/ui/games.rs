//! Bardwidth v1.0.0 | What the game is doing, the music it gets and which games are followed.
use super::*;
use crate::{
    adaptive_music::PlayAtLeast,
    catalog::ENERGY_HELP,
    game::{CaptureIssue, CaptureMode},
};

/// Music energy has one control everywhere. Following the game is one of its choices.
pub(super) const MATCH_THE_GAME: &str = "Match the game";
pub(super) const MATCH_HELP: &str = "The music follows what happens in your game. Quiet moments get relaxed songs and fights get high energy.";
pub(super) const ENERGY_ABOUT: &str =
    "Let the music follow the game, or keep one kind of music all the time.";

/// The choices as (value, name, explanation). Three means the game decides.
pub(super) fn energy_choices() -> [(u8, &'static str, &'static str); 4] {
    [
        (3, MATCH_THE_GAME, MATCH_HELP),
        (0, ENERGY[0], ENERGY_HELP[0]),
        (1, ENERGY[1], ENERGY_HELP[1]),
        (2, ENERGY[2], ENERGY_HELP[2]),
    ]
}

/// "High energy epic music" for the scene the app follows right now.
fn music_words(energy: u8, mood: Option<Mood>) -> String {
    let energy = ENERGY[usize::from(energy.min(2))];
    match mood {
        None | Some(Mood::Any | Mood::Energetic) => format!("{energy} music"),
        Some(mood) => format!("{energy} {} music", mood.label().to_lowercase()),
    }
}

impl App {
    pub(super) fn games(&mut self, ui: &mut Ui, v: &View) {
        widgets::page(ui, "game_settings", |ui| self.game_controls(ui, v));
    }

    fn game_controls(&mut self, ui: &mut Ui, v: &View) {
        self.only_playlist_notice(ui, v);
        let status = |ui: &mut Ui| {
            widgets::card(ui, "", |ui| {
                widgets::heading(
                    ui,
                    "Game activity",
                    "Bardwidth compares the current sound and movement with the last few minutes of this game.",
                );
                live_status(ui, v, true);
            });
        };
        let energy = |ui: &mut Ui| {
            widgets::card(ui, "", |ui| {
                widgets::heading(ui, "Music energy", ENERGY_ABOUT);
                self.energy_control(ui, v, true);
                self.quiet_moments(ui, v);
                if !v.db.follows_moments() {
                    let message = if v.db.plays_in_order() {
                        "Playlist order takes priority. Change it in Playlists."
                    } else if !v.db.auto_queue {
                        "Turn on Auto queue in Queue to keep playing after your requests."
                    } else {
                        "For game-based suggestions, choose Follow game & screen in Queue."
                    };
                    ui.colored_label(appearance::palette(ui).accent_text, message);
                }
            });
        };
        if ui.available_width() >= 830. {
            ui.columns(2, |columns| {
                status(&mut columns[0]);
                energy(&mut columns[1]);
            });
        } else {
            status(ui);
            energy(ui);
        }
        widgets::card(ui, "", |ui| self.song_changes(ui, v));
        widgets::card(ui, "", |ui| self.followed_games(ui, v));
        widgets::card(ui, "", |ui| self.away_choice(ui, v));
        CollapsingHeader::new(format!(
            "Installed games  ·  {}",
            v.db.detected_games
                .len()
                .saturating_sub(v.db.excluded_games.len())
        ))
        .id_salt("installed-games-section")
        .show(ui, |ui| self.installed_games(ui, v));
        CollapsingHeader::new("More options")
            .id_salt("more-game-options")
            .default_open(
                v.following_pin
                    || v.db.capture_monitor.is_some()
                    || v.screen_share.active
                    || v.screen_share.pending,
            )
            .show(ui, |ui| self.source_options(ui, v));
    }

    /// The same control on Now playing and here. The chosen line stays visible below it.
    pub(super) fn energy_control(&self, ui: &mut Ui, v: &View, explained: bool) {
        // One control answers one question: who decides the energy.
        let current = if v.db.adaptive { 3 } else { v.energy.min(2) };
        let choices = energy_choices();
        if let Some(choice) = widgets::segmented(ui, "energy", current, &choices) {
            self.send(if choice == 3 {
                Command::Adaptive(true)
            } else {
                Command::Level(choice)
            });
        }
        if explained && let Some((.., help)) = choices.iter().find(|(value, ..)| *value == current)
        {
            widgets::note(ui, help);
        }
    }

    /// Minimum playback time before an automatic change.
    fn song_changes(&self, ui: &mut Ui, v: &View) {
        widgets::heading(
            ui,
            "Every song plays at least",
            "Bardwidth never changes a song by itself before this time is over, whatever happens in your game. Next, a song you pick and your other choices always work at once.",
        );
        let choices = PlayAtLeast::ALL.map(|choice| (choice, choice.label(), choice.help()));
        if let Some(choice) = widgets::segmented(ui, "play-at-least", v.db.play_at_least, &choices)
        {
            self.send(Command::PlayAtLeast(choice));
        }
        widgets::note(ui, v.db.play_at_least.help());
    }

    fn quiet_moments(&self, ui: &mut Ui, v: &View) {
        ui.add_space(8.);
        let mut softer = v.db.softer_when_quiet;
        if widgets::explain(
            widgets::switch(ui, &mut softer, "Softer in quiet moments"),
            "Softer in quiet moments",
            "When a fight is over, a powerful song gets softer and goes on. It opens up again with the next fight, so the music follows your game without changing the song.",
        )
        .changed()
        {
            self.send(Command::SofterWhenQuiet(softer));
        }
    }

    fn followed_games(&mut self, ui: &mut Ui, v: &View) {
        widgets::heading(
            ui,
            "Games to follow",
            "Which programs may change the music. New and old games are noticed by themselves. No list is needed.",
        );
        let selected = v.db.target_mode.unwrap_or_default();
        let mut choices = vec![
            (
                TargetMode::Automatic,
                "Every game",
                "Bardwidth notices each game you start, new or old, in a window or fullscreen. Browsers and office programs do not count as games.",
            ),
            (
                TargetMode::Selected,
                "Only games I pick",
                "The music reacts to the games on your own list and ignores all others.",
            ),
            (
                TargetMode::Any,
                "Whatever I use",
                "The music reacts to the window in front, even when it is not a game.",
            ),
        ];
        // An older choice that Every game includes. It stays until another one is picked.
        if selected == TargetMode::Fullscreen {
            choices.push((
                TargetMode::Fullscreen,
                "Only fullscreen",
                "The music reacts to programs that fill a whole screen. Every game includes these and games in a window.",
            ));
        }
        if let Some(mode) = widgets::segmented(ui, "target-mode", selected, &choices) {
            self.send(Command::Target(mode, normalize_targets(&v.db.game)));
        }
        if let Some((.., help)) = choices.iter().find(|(mode, ..)| *mode == selected) {
            widgets::note(ui, help);
        }
        if selected == TargetMode::Selected {
            ui.add_space(4.);
            self.selected_games(ui, v);
        }
    }

    fn away_choice(&self, ui: &mut Ui, v: &View) {
        widgets::heading(
            ui,
            "When I switch to another window",
            "What happens to the music when you leave the game for a moment, for example with Alt+Tab.",
        );
        let choices = [
            (
                AwayMode::Pause,
                "Pause",
                "The music fades out quickly and comes back when you return to the game.",
            ),
            (
                AwayMode::Continue,
                "Keep playing",
                "The music goes on as it was in the game.",
            ),
            (
                AwayMode::Follow,
                "Match the other window",
                "The music fits what you do next, for example relaxed music while you write.",
            ),
        ];
        if let Some(mode) = widgets::segmented(ui, "away-mode", v.db.away, &choices) {
            self.send(Command::Away(mode));
        }
        if let Some((.., help)) = choices.iter().find(|(mode, ..)| *mode == v.db.away) {
            widgets::note(ui, help);
        }
        if v.screen_share.active || v.screen_share.pending {
            widgets::note(ui, "Screen sharing keeps following your selected source.");
        }
    }

    /// Seldom needed. Bardwidth finds the right window and screen by itself.
    fn source_options(&mut self, ui: &mut Ui, v: &View) {
        widgets::card(ui, "", |ui| {
            self.monitor_controls(ui, v);
            self.window_choice(ui, v);
        });
        #[cfg(any(target_os = "linux", test))]
        widgets::card(ui, "", |ui| self.screen_sharing(ui, v));
        widgets::card(ui, "", |ui| detection_details(ui, v));
    }

    fn installed_games(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.horizontal_wrapped(|ui| {
            widgets::heading(
                ui,
                "Installed games",
                "Games found in Steam, Epic Games, GOG and other launchers. Other games are still followed when you play them.",
            );
            if widgets::explain(
                ui.add_enabled(!v.scanning_games, action(ui, "Scan installed games")),
                "Scan installed games",
                "Look through your launchers again. Nothing is changed in them.",
            )
            .clicked()
            {
                self.send(Command::ScanGames);
            }
            if v.scanning_games {
                appearance::busy_indicator(ui);
                ui.label("Scanning…");
            }
        });
        widgets::note(
            ui,
            "Remove a game here if it should never change your music.",
        );
        if !v.game_scan_message.is_empty() {
            ui.label(
                RichText::new(&v.game_scan_message)
                    .color(p.accent_text)
                    .size(14.),
            );
        }
        if !v.game_scan_report.launchers.is_empty() {
            CollapsingHeader::new("Launcher scan details")
                .id_salt("launcher_scan_details")
                .show(ui, |ui| {
                    for launcher in &v.game_scan_report.launchers {
                        ui.label(
                            widgets::bold(
                                format!("{} · {}", launcher.name, launcher.status()),
                                14.,
                            )
                            .color(p.text),
                        );
                        ui.label(RichText::new(launcher.detail()).size(13.).color(p.muted));
                    }
                });
        }
        let mut added = 0;
        for game in &v.db.detected_games {
            if v.db.excluded_games.contains(&game.id) {
                continue;
            }
            added += 1;
            Frame::new()
                .fill(p.surface)
                .corner_radius(5)
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 96.).max(100.);
                        ui.allocate_ui_with_layout(
                            vec2(width, 28.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                line(ui, widgets::bold(&game.name, 15.).color(p.text));
                                if let Some(status) = v.saved_game_status.get(&game.id) {
                                    line(
                                        ui,
                                        RichText::new(status.label()).size(12.).color(p.muted),
                                    );
                                }
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::explain(
                                ui.add(action(ui, "Remove")),
                                "Remove",
                                "This game no longer changes your music. You can bring it back below the list.",
                            )
                            .clicked()
                            {
                                self.send(Command::RemoveDetectedGame(game.id.clone()));
                            }
                        });
                    });
                });
        }
        if added == 0 && !v.scanning_games {
            widgets::note(
                ui,
                "No launcher games found yet. Games you start are still followed.",
            );
        }
        if !v.db.excluded_games.is_empty() {
            CollapsingHeader::new(format!("Removed games  {}", v.db.excluded_games.len()))
                .id_salt("removed_installed_games")
                .show(ui, |ui| {
                    widgets::note(ui, "Removed games stay removed when you scan again.");
                    for id in &v.db.excluded_games {
                        let name =
                            v.db.detected_games
                                .iter()
                                .find(|game| &game.id == id)
                                .map_or("Unavailable game", |game| game.name.as_str());
                        ui.horizontal(|ui| {
                            if ui.add(action(ui, "Restore")).clicked() {
                                self.send(Command::RestoreDetectedGame(id.clone()));
                            }
                            line(ui, RichText::new(name).size(15.));
                        });
                    }
                });
        }
    }

    fn monitor_controls(&self, ui: &mut Ui, v: &View) {
        widgets::heading(
            ui,
            "Screen",
            "Bardwidth looks at the screen your game is on. Pick one here only if it should never look at another.",
        );
        const AUTOMATIC: &str = "The screen the game is on";
        let preferred = v.db.capture_monitor.as_deref();
        let selected = preferred.and_then(|id| v.monitors.iter().find(|monitor| monitor.id == id));
        let label = match (preferred, selected) {
            (None, _) => AUTOMATIC,
            (Some(_), Some(monitor)) => monitor.label.as_str(),
            (Some(_), None) => "The saved screen is not connected",
        };
        ui.add_enabled_ui(!v.screen_share.active && !v.screen_share.pending, |ui| {
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("capture_monitor")
                    .width(ui.available_width().min(390.))
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(preferred.is_none(), AUTOMATIC)
                            .clicked()
                        {
                            self.send(Command::SelectMonitor(None));
                        }
                        for monitor in v.monitors.iter() {
                            if ui
                                .selectable_label(
                                    preferred == Some(monitor.id.as_str()),
                                    &monitor.label,
                                )
                                .clicked()
                            {
                                self.send(Command::SelectMonitor(Some(monitor.id.clone())));
                            }
                        }
                    });
                if widgets::explain(
                    ui.add(action(ui, "Refresh")),
                    "Refresh",
                    "Look for screens that were connected or removed.",
                )
                .clicked()
                {
                    self.send(Command::RefreshMonitors);
                }
            });
        });
        if v.screen_share.active || v.screen_share.pending {
            widgets::note(ui, "Your shared window or screen is used instead.");
        }
    }

    fn window_choice(&self, ui: &mut Ui, v: &View) {
        if v.screen_share.active || v.screen_share.pending {
            return;
        }
        ui.add_space(8.);
        widgets::heading(
            ui,
            "One window only",
            "Keeps following a single window, even while you work in another one. Leave that window visible.",
        );
        ui.horizontal_wrapped(|ui| {
            if ui.add(action(ui, "Show open windows")).clicked() {
                self.send(Command::RefreshSources);
            }
            if v.following_pin && ui.add(action(ui, "Stop following it")).clicked() {
                self.send(Command::FollowForeground);
            }
        });
        if v.following_pin {
            ui.label(
                v.pinned_source
                    .as_deref()
                    .unwrap_or("That window is closed. Choose another one or stop following it."),
            );
        }
        if !v.source_choices.is_empty() {
            ComboBox::from_id_salt("pinned_window_choice")
                .width(ui.available_width().min(420.))
                .selected_text("Choose a window")
                .show_ui(ui, |ui| {
                    for source in v.source_choices.iter() {
                        if ui
                            .selectable_label(
                                false,
                                format!("{} · {}", source.label, source.executable),
                            )
                            .clicked()
                        {
                            self.send(Command::PinSource(source.clone()));
                        }
                    }
                });
        }
    }

    #[cfg(any(target_os = "linux", test))]
    fn screen_sharing(&self, ui: &mut Ui, v: &View) {
        use crate::profile::GameGenre;
        widgets::heading(
            ui,
            "Screen sharing on Wayland",
            "Some Linux desktops only show a window to other programs after you choose it. Pictures are read on this computer and never saved or sent.",
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !v.screen_share.pending,
                    action(ui, "Choose window or screen"),
                )
                .clicked()
            {
                self.send(Command::ShareScreen(false));
            }
            if !v.screen_share.active
                && v.db.screen_share_token.is_some()
                && ui
                    .add_enabled(
                        !v.screen_share.pending,
                        action(ui, "Use the last one again"),
                    )
                    .clicked()
            {
                self.send(Command::ShareScreen(true));
            }
            if (v.screen_share.active || v.screen_share.pending)
                && ui.add(action(ui, "Stop sharing")).clicked()
            {
                self.send(Command::StopScreenShare);
            }
            if v.screen_share.pending {
                appearance::busy_indicator(ui);
            }
        });
        if !v.screen_share.message.is_empty() {
            widgets::note(ui, &v.screen_share.message);
        }
        let mut reconnect = v.db.screen_share_on_play;
        if widgets::explain(
            widgets::switch(ui, &mut reconnect, "Share it again when I press Play"),
            "Share it again when I press Play",
            "Your desktop may still ask you to confirm the choice.",
        )
        .changed()
        {
            self.send(Command::ScreenShareOnPlay(reconnect));
        }
        let current =
            v.db.profiles
                .get("desktop-portal")
                .map_or(GameGenre::Auto, |settings| settings.profile.genre);
        let mut genre = current;
        ui.horizontal(|ui| {
            ui.label("Kind of game");
            ComboBox::from_id_salt("shared_game_type")
                .selected_text(genre.label())
                .show_ui(ui, |ui| {
                    for item in GameGenre::ALL {
                        ui.selectable_value(&mut genre, item, item.label());
                    }
                });
            widgets::info(
                ui,
                "Kind of game",
                "A shared window does not say which game it is. This helps to pick fitting music.",
            );
        });
        if genre != current {
            self.send(Command::GameGenre("desktop-portal".into(), genre));
        }
    }

    fn selected_games(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let manual_targets = normalize_targets(&v.db.game);
        let (placeholder, browse) = if cfg!(windows) {
            ("Game.exe, Racing.exe", "Browse")
        } else {
            ("game-client, Racing.exe", "Browse")
        };
        ui.horizontal(|ui| {
            ui.label(widgets::bold("Your list", 14.).color(p.text));
            widgets::info(
                ui,
                "Your list",
                "Your installed games are on it already. Add other games by the name of their program.",
            );
        });
        ui.horizontal(|ui| {
            let response = ui.add_sized(
                [ui.available_width() - 170., 32.],
                TextEdit::singleline(&mut self.target)
                    .font(TextStyle::Body)
                    .hint_text(placeholder),
            );
            if ui.add(action(ui, "Add")).clicked()
                || (response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
            {
                let extra = normalize_targets(&self.target);
                if !extra.is_empty() {
                    let mut targets = manual_targets.clone();
                    targets.extend(extra);
                    self.send(Command::Target(TargetMode::Selected, targets));
                    self.target.clear();
                }
            }
            if cfg!(any(windows, target_os = "linux"))
                && widgets::explain(
                    ui.add(action(ui, browse)),
                    "Browse",
                    "Choose the program of a game on your computer.",
                )
                .clicked()
            {
                let extra = choose_game_executables(true);
                if !extra.is_empty() {
                    let mut targets = manual_targets.clone();
                    targets.extend(extra);
                    self.send(Command::Target(TargetMode::Selected, targets));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for name in &manual_targets {
                if widgets::explain(
                    ui.add(action(ui, &format!("{name}   ×"))),
                    name,
                    "Take this game off your list.",
                )
                .clicked()
                {
                    let mut remaining = manual_targets.clone();
                    remaining.retain(|n| n != name);
                    self.send(Command::Target(TargetMode::Selected, remaining));
                }
            }
        });
        if manual_targets.is_empty()
            && !v
                .db
                .detected_games
                .iter()
                .any(|game| !v.db.excluded_games.contains(&game.id))
        {
            ui.label(
                RichText::new("The list is empty. Add a game or scan your installed games below.")
                    .size(14.)
                    .color(p.accent_text),
            );
        }
    }
}

/// The game, how busy it is and what that means for the music, in one glance.
/// Now playing leaves out what the reading is based on.
pub(super) fn live_status(ui: &mut Ui, v: &View, sources: bool) {
    let p = appearance::palette(ui);
    if !v.db.adaptive {
        ui.label(widgets::bold("Fixed energy", 16.).color(p.text));
        widgets::note(
            ui,
            "Choose Match the game to adapt the music to your game again.",
        );
        return;
    }
    let reading = &v.live_reading;
    let Some(game) = v.game.as_deref() else {
        ui.label(widgets::bold("Waiting for a game", 16.).color(p.text));
        widgets::note(ui, "Music can play before your game starts.");
        if !reading.activity.is_empty() {
            widgets::note(
                ui,
                &format!(
                    "{}. {}.",
                    reading.activity,
                    music_words(reading.energy.unwrap_or(v.energy), reading.mood)
                ),
            );
        }
        return;
    };
    line(ui, widgets::bold(game, 16.).color(p.text));
    widgets::explain(
        widgets::pace_meter(ui, v.action),
        "Activity in your game",
        "The mark moves with the sound and movement of your game. Left is as quiet as this game gets, right is as busy as it gets. The lit part decides the music.",
    );
    let activity = if reading.activity.is_empty() {
        "Getting to know this game"
    } else {
        reading.activity
    };
    let music = music_words(reading.energy.unwrap_or(v.energy), reading.mood);
    if !sources {
        let response = v.adaptive_response.label();
        let sentence = ui.add(
            Label::new(
                RichText::new(format!("{activity}  ·  {response}"))
                    .size(13.)
                    .color(p.muted),
            )
            .truncate(),
        );
        widgets::explain(sentence, activity, &format!("{music}. {response}."));
        capture_attention(ui, v);
        return;
    }
    ui.label(
        RichText::new(format!("{activity}  ·  {music}"))
            .size(14.)
            .color(p.text),
    );
    ui.horizontal_wrapped(|ui| {
        let (hears, sees) = v
            .action
            .map_or((false, false), |action| (action.hears, action.sees));
        let tone = |on| {
            if on {
                widgets::Tone::Accent
            } else {
                widgets::Tone::Plain
            }
        };
        widgets::explain(
            widgets::tag(
                ui,
                if hears { "Hears the game" } else { "No game sound" },
                tone(hears),
            ),
            "Game sound",
            "Bardwidth reads how loud your game is, many times a second. It never records, saves or sends any sound.",
        );
        widgets::explain(
            widgets::tag(
                ui,
                if sees { "Sees the game" } else { "No picture" },
                tone(sees),
            ),
            "Game picture",
            "Bardwidth compares small pictures of your game on this computer. They are never saved or sent. Some games block pictures, and then the sound is enough.",
        );
        ui.label(
            RichText::new(v.adaptive_response.label())
                .size(13.)
                .color(p.muted),
        );
    });
    capture_attention(ui, v);
}

/// A problem with the picture matters only when the game cannot be heard either.
pub(super) fn capture_attention(ui: &mut Ui, v: &View) {
    if !v.db.adaptive || v.action.is_some_and(|action| action.hears || action.sees) {
        return;
    }
    let expected = matches!(
        v.capture_status.issue,
        CaptureIssue::Disabled
            | CaptureIssue::SessionInactive
            | CaptureIssue::NotSelected
            | CaptureIssue::Excluded
    ) || (v.capture_status.issue == CaptureIssue::None
        && (v.capture_status.mode != CaptureMode::Unavailable || v.game.is_none()));
    if !expected {
        let p = appearance::palette(ui);
        let label = ui.label(
            RichText::new(v.capture_status.label())
                .size(13.)
                .color(p.warning),
        );
        widgets::explain(label, v.capture_status.label(), v.capture_status.detail());
    }
}

/// Exact wording for a question or a problem report.
pub(super) fn detection_details(ui: &mut Ui, v: &View) {
    widgets::heading(
        ui,
        "Details",
        "What Bardwidth used for its last decision. Helpful when you report a problem.",
    );
    let mut fact = |name: &str, value: &str| {
        if !value.is_empty() {
            ui.label(RichText::new(format!("{name}: {value}")).size(13.5));
        }
    };
    fact("Picture", v.capture_status.label());
    if let Some(action) = v.action {
        fact(
            "Activity",
            &format!("{}, {:.0} %", action.pace.label(), action.position() * 100.),
        );
    }
    fact("Moment", v.live_reading.activity);
    fact("Noticed by", v.live_reading.source);
    fact("Reading", v.live_reading.status);
    fact("Music", v.adaptive_response.label());
    if let Some(ready) = v.league_signal_ready {
        fact(
            "League of Legends",
            if ready {
                "Following the match data"
            } else {
                "No match data yet"
            },
        );
    }
}
