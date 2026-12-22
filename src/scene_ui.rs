//! Bardwidth v0.22.0 | Grouped game rules and optional visual cue tuning.

use crate::{
    appearance::palette,
    catalog::ENERGY,
    cue::{CueRegion, MAX_EXAMPLES},
    engine::{Command, SceneSettings, View},
    game::{TargetMode, normalize_targets},
    profile::{GameGenre, Mood, Situation},
    scenes::{profile_exe, profile_key, profile_title},
    ui::{bold, switch},
};
use eframe::egui::{
    self, Align, Button, CollapsingHeader, ComboBox, DragValue, Frame, Grid, Key, Label, Layout,
    Margin, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};
use std::{collections::BTreeSet, path::PathBuf};

const LEAGUE_EXE: &str = "league of legends.exe";
const RULE_GROUPS: &[(&str, &[Situation])] = &[
    (
        "Lobby & menus",
        &[
            Situation::Waiting,
            Situation::ReadyCheck,
            Situation::Selection,
            Situation::Preparation,
            Situation::Loading,
            Situation::Menu,
        ],
    ),
    (
        "Exploration & story",
        &[
            Situation::Exploration,
            Situation::Traversal,
            Situation::Stealth,
            Situation::Planning,
            Situation::Crafting,
            Situation::Dialogue,
            Situation::Cinematic,
        ],
    ),
    (
        "Combat & pressure",
        &[
            Situation::Combat,
            Situation::Boss,
            Situation::LowHealth,
            Situation::ObjectiveDefense,
            Situation::RacePressure,
        ],
    ),
    (
        "Results & recovery",
        &[
            Situation::Victory,
            Situation::Defeat,
            Situation::Results,
            Situation::Downed,
            Situation::Death,
            Situation::Respawning,
            Situation::Spectating,
            Situation::Recovery,
        ],
    ),
    (
        "Connection & idle",
        &[Situation::Reconnecting, Situation::Idle],
    ),
];

pub struct ProfileEditor {
    selected: String,
    recent_game: Option<String>,
    typed_exe: String,
    typed_title: String,
    invalid_game: bool,
    scenario: Option<Situation>,
    region: CueRegion,
    customize_region: bool,
    clear_confirmation: bool,
}

impl Default for ProfileEditor {
    fn default() -> Self {
        Self {
            selected: String::new(),
            recent_game: None,
            typed_exe: String::new(),
            typed_title: String::new(),
            invalid_game: false,
            scenario: Some(Situation::Boss),
            region: CueRegion::PRESETS[1].1,
            customize_region: false,
            clear_confirmation: false,
        }
    }
}

impl ProfileEditor {
    pub fn show(&mut self, ui: &mut Ui, view: &View) -> Option<Command> {
        ScrollArea::vertical()
            .id_salt("game-profile-editor")
            .auto_shrink([false, false])
            .show(ui, |ui| self.show_profile(ui, view))
            .inner
    }

    fn show_profile(&mut self, ui: &mut Ui, view: &View) -> Option<Command> {
        let (selected, command) = section(ui)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold("Game rules", 17.).color(palette(ui).text));
                let Some(exe) = self.choose_game(ui, view) else {
                    ui.label(small(
                        ui,
                        "Start a game or choose one above to customize its music.",
                    ));
                    return (None, None);
                };
                let preset = SceneSettings::default();
                let settings = view.db.profiles.get(&exe).unwrap_or(&preset);
                let mut command = None;
                if view.db.target_mode == Some(TargetMode::Selected)
                    && !view
                        .targets
                        .iter()
                        .any(|target| target == profile_exe(&exe))
                    && ui
                        .add(action(ui, "Watch this game"))
                        .on_hover_text(
                            "Include this game in the selected apps that drive your music.",
                        )
                        .clicked()
                {
                    let mut targets = view.targets.as_ref().clone();
                    targets.push(profile_exe(&exe).to_owned());
                    command = Some(Command::Target(TargetMode::Selected, targets));
                }
                ui.add_space(4.);
                ui.separator();
                if ui.available_width() >= 620. {
                    ui.columns(2, |columns| {
                        command = self
                            .choose_genre(&mut columns[0], &exe, settings)
                            .or(command.take());
                        command = self
                            .choose_intensity(&mut columns[1], &exe, settings.fixed_intensity)
                            .or(command.take());
                    });
                } else {
                    command = self.choose_genre(ui, &exe, settings).or(command.take());
                    command = self
                        .choose_intensity(ui, &exe, settings.fixed_intensity)
                        .or(command.take());
                }
                (Some(exe), command)
            })
            .inner;
        if command.is_some() {
            return command;
        }
        let exe = selected?;
        let base_exe = profile_exe(&exe);
        let preset = SceneSettings::default();
        let settings = view.db.profiles.get(&exe).unwrap_or(&preset);
        ui.add_space(8.);
        let command = section(ui)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold("Soundtrack rules", 17.).color(palette(ui).text));
                ui.label(small(
                    ui,
                    "Automatic defaults are ready. Open a group to make changes.",
                ));
                self.show_rules(ui, &exe, settings)
            })
            .inner;
        if command.is_some() {
            return command;
        }
        ui.add_space(8.);
        section(ui)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let command = CollapsingHeader::new("Visual cue tuning (optional)")
                    .id_salt(("visual-cue-tuning", &exe))
                    .default_open(false)
                    .show(ui, |ui| self.show_cues(ui, &exe, settings, view.teaching))
                    .body_returned
                    .flatten();
                if command.is_some() || base_exe != LEAGUE_EXE {
                    return command;
                }
                CollapsingHeader::new("League match data")
                    .id_salt(("league-match-data", &exe))
                    .show(ui, |ui| {
                        let mut health_enabled = settings.league_health.unwrap_or(true);
                        switch(ui, &mut health_enabled, "Follow match events and player state")
                            .on_hover_text(
                                "Use fresh health, combat, death and respawn signals from the local League client alongside screen cues. No sign-in is needed.",
                            )
                            .changed()
                            .then_some(Command::LeagueHealth(exe.clone(), health_enabled))
                    })
                    .body_returned
                    .flatten()
            })
            .inner
    }

    fn choose_game(&mut self, ui: &mut Ui, view: &View) -> Option<String> {
        let running = view
            .game
            .as_deref()
            .and_then(executable)
            .filter(|exe| !matches!(exe.as_str(), "bardwidth" | "bardwidth.exe"));
        if let Some(exe) = &running {
            self.recent_game = Some(exe.clone());
        }
        let games: BTreeSet<_> = view
            .db
            .profiles
            .keys()
            .chain(view.targets.iter())
            .chain(self.recent_game.iter())
            .cloned()
            .chain((!self.selected.is_empty()).then(|| self.selected.clone()))
            .collect();

        ui.horizontal_wrapped(|ui| {
            ui.label("Game");
            let previous = self.selected.clone();
            let label = if self.selected.is_empty() {
                running
                    .as_deref()
                    .map_or_else(|| "Choose a game".to_owned(), game_name)
            } else {
                game_name(&self.selected)
            };
            ComboBox::from_id_salt("profile-exe")
                .selected_text(label)
                .width(280.)
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.selected, String::new(), "Follow focused game");
                    for game in games {
                        let label = game_name(&game);
                        ui.selectable_value(&mut self.selected, game, label);
                    }
                });
            if self.selected != previous {
                self.clear_confirmation = false;
                self.invalid_game = false;
            }
        });
        ui.collapsing("Choose another game", |ui| {
            let current = if self.selected.is_empty() {
                running.as_deref().unwrap_or_default()
            } else {
                &self.selected
            };
            let current = profile_exe(current).to_owned();
            let (placeholder, browse) = if cfg!(windows) {
                ("Game executable (.exe)", "Browse .exe")
            } else {
                ("Game process name", "Browse executable")
            };
            ui.horizontal_wrapped(|ui| {
                let exe_field = ui.add(
                    TextEdit::singleline(&mut self.typed_exe)
                        .hint_text(placeholder)
                        .desired_width(166.),
                );
                let title_field = ui.add(
                    TextEdit::singleline(&mut self.typed_title)
                        .hint_text("Window title contains (optional)")
                        .desired_width(230.),
                );
                let enter = (exe_field.lost_focus() || title_field.lost_focus())
                    && ui.input(|input| input.key_pressed(Key::Enter));
                if enter || ui.add(action(ui, "Use this game")).clicked() {
                    self.select_profile(&current);
                }
                if cfg!(any(windows, target_os = "linux"))
                    && ui.add(action(ui, browse)).clicked()
                    && let Some(name) = choose_game_executables(false).pop()
                {
                    self.typed_exe = name;
                    self.select_profile(&current);
                }
            });
            ui.label(small(
                ui,
                "For emulators, add part of the game title.",
            ))
            .on_hover_text("A title filter keeps separate music rules for games that share the same program.");
            if self.invalid_game {
                ui.colored_label(palette(ui).error, "Enter one game program name to continue.");
            }
        });
        if self.selected.is_empty() {
            running
        } else {
            Some(self.selected.clone())
        }
    }

    fn select_profile(&mut self, current: &str) {
        let exe = if self.typed_exe.trim().is_empty() {
            (!current.is_empty()).then(|| current.to_owned())
        } else {
            executable(&self.typed_exe)
        };
        let Some(key) = exe.and_then(|name| {
            let title = self.typed_title.trim();
            if title.is_empty() {
                profile_key(&name)
            } else {
                profile_key(&format!("{name}|{title}"))
            }
        }) else {
            self.invalid_game = true;
            return;
        };
        self.selected = key;
        self.typed_exe.clear();
        self.typed_title.clear();
        self.invalid_game = false;
        self.clear_confirmation = false;
    }

    fn choose_genre(&self, ui: &mut Ui, exe: &str, settings: &SceneSettings) -> Option<Command> {
        let mut genre = settings.profile.genre;
        ui.vertical(|ui| {
            ui.label(bold("Game type", 12.).color(palette(ui).muted));
            ComboBox::from_id_salt(("profile-genre", exe))
                .selected_text(genre.label())
                .width(180.)
                .show_ui(ui, |ui| {
                    for item in GameGenre::ALL {
                        ui.selectable_value(&mut genre, item, item.label());
                    }
                })
                .response
                .on_hover_text("Automatic chooses a starting soundtrack from the game's type. Choose a type to override it for this game.");
            if genre == GameGenre::Auto {
                let inferred = settings.profile.effective_genre(profile_exe(exe));
                let detail = if inferred == GameGenre::Auto {
                    "General defaults".to_owned()
                } else {
                    format!("{} defaults", inferred.label())
                };
                ui.label(small(ui, detail));
            }
        });
        (genre != settings.profile.genre).then(|| Command::GameGenre(exe.to_owned(), genre))
    }

    fn choose_intensity(&self, ui: &mut Ui, exe: &str, fixed: Option<u8>) -> Option<Command> {
        let mut selected = fixed.map(|level| level.min(2));
        ui.vertical(|ui| {
            ui.label(bold("Music energy", 12.).color(palette(ui).muted));
            ComboBox::from_id_salt(("profile-intensity", exe))
                .selected_text(selected.map_or("Automatic", |level| ENERGY[usize::from(level)]))
                .width(180.)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut selected, None, "Automatic");
                    for (level, label) in ENERGY.iter().enumerate() {
                        ui.selectable_value(&mut selected, Some(level as u8), *label);
                    }
                })
                .response
                .on_hover_text("Automatic follows each situation below. A fixed energy applies only to this game.");
            if selected.is_none() {
                ui.label(small(ui, "Follows the situation"));
            }
        });
        (selected != fixed).then(|| Command::FixedIntensity(exe.to_owned(), selected))
    }

    fn show_rules(&self, ui: &mut Ui, exe: &str, settings: &SceneSettings) -> Option<Command> {
        let mut command = None;
        for &(name, situations) in RULE_GROUPS {
            let customized = situations
                .iter()
                .filter(|situation| settings.profile.rules.contains_key(*situation))
                .count();
            let summary = if customized == 0 {
                format!("{name}   {}", situations.len())
            } else {
                format!("{name}   {} changed", customized)
            };
            CollapsingHeader::new(summary)
                .id_salt(("rule-group", exe, name))
                .default_open(false)
                .show(ui, |ui| {
                    Grid::new(("profile-rules", exe, name))
                        .num_columns(4)
                        .striped(true)
                        .spacing([12., 8.])
                        .show(ui, |ui| {
                            for label in ["Situation", "Energy", "Music mood", ""] {
                                ui.label(bold(label, 12.).color(palette(ui).muted));
                            }
                            ui.end_row();
                            for &situation in situations {
                                let previous = settings.profile.rule(profile_exe(exe), situation);
                                let mut rule = previous;
                                ui.label(situation.label());
                                ComboBox::from_id_salt(("energy", exe, situation.label()))
                                    .selected_text(ENERGY[usize::from(rule.energy.min(2))])
                                    .width(84.)
                                    .show_ui(ui, |ui| {
                                        for (level, label) in ENERGY.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut rule.energy,
                                                level as u8,
                                                *label,
                                            );
                                        }
                                    });
                                ComboBox::from_id_salt(("mood", exe, situation.label()))
                                    .selected_text(rule.mood.label())
                                    .width(104.)
                                    .show_ui(ui, |ui| {
                                        for mood in Mood::ALL {
                                            ui.selectable_value(&mut rule.mood, mood, mood.label());
                                        }
                                    });
                                if rule != previous {
                                    command = Some(Command::SceneRule(
                                        exe.to_owned(),
                                        situation,
                                        Some(rule),
                                    ));
                                }
                                if settings.profile.rules.contains_key(&situation)
                                    && ui
                                        .add(action(ui, "Reset"))
                                        .on_hover_text(
                                            "Restore the game type's default for this situation.",
                                        )
                                        .clicked()
                                {
                                    command =
                                        Some(Command::SceneRule(exe.to_owned(), situation, None));
                                }
                                ui.end_row();
                            }
                        });
                });
        }
        if !settings.profile.rules.is_empty()
            && ui
                .add(action(ui, "Reset all situation rules"))
                .on_hover_text("Restore every situation to this game's type defaults.")
                .clicked()
        {
            command = Some(Command::ResetSceneRules(exe.to_owned()));
        }
        command
    }

    fn show_cues(
        &mut self,
        ui: &mut Ui,
        exe: &str,
        settings: &SceneSettings,
        teaching: bool,
    ) -> Option<Command> {
        ui.label(small(
            ui,
            "Optional screenshot examples for a specific cue.",
        ))
        .on_hover_text("Automatic recognition works without examples. Add screenshots to tune a particular game situation.");

        ui.horizontal_wrapped(|ui| {
            ui.label("Situation");
            ComboBox::from_id_salt("cue-situation")
                .selected_text(scenario_name(self.scenario))
                .width(164.)
                .show_ui(ui, |ui| {
                    for situation in Situation::ALL {
                        ui.selectable_value(&mut self.scenario, Some(situation), situation.label());
                    }
                    ui.selectable_value(&mut self.scenario, None, scenario_name(None));
                });
            ui.label("Screen region");
            ComboBox::from_id_salt("cue-region")
                .selected_text(self.region.name())
                .width(122.)
                .show_ui(ui, |ui| {
                    for (name, region) in CueRegion::PRESETS {
                        ui.selectable_value(&mut self.region, region, name);
                    }
                });
        });
        ui.horizontal_wrapped(|ui| {
            draw_region(ui, self.region);
            ui.vertical(|ui| {
                switch(ui, &mut self.customize_region, "Custom region").on_hover_text(
                    "Adjust the portion of the game window used for these examples.",
                );
                if self.customize_region {
                    self.adjust_region(ui);
                }
            });
        });
        let samples = settings.cues.samples();
        let can_import = !teaching
            && self.region.is_valid()
            && settings.cues.len() < MAX_EXAMPLES
            && cfg!(any(windows, target_os = "linux"));
        if settings.cues.len() >= MAX_EXAMPLES {
            ui.label(small(ui, "Remove an example before adding more."));
        }
        if !self.region.is_valid() {
            ui.label(small(
                ui,
                "Keep the region inside the screen and large enough to show the cue.",
            ));
        }
        if ui
            .add_enabled(
                can_import,
                primary(
                    ui,
                    if teaching {
                        "Reading screenshots…"
                    } else {
                        "Add screenshots"
                    },
                ),
            )
            .on_hover_text("Choose full game-window screenshots. A normal view in the same region can help prevent false matches.")
            .clicked()
        {
            let paths = choose_examples();
            if !paths.is_empty() {
                return Some(Command::AddCueFiles(
                    exe.to_owned(),
                    self.region,
                    self.scenario,
                    paths,
                ));
            }
        }

        if settings.cues.is_empty() {
            self.clear_confirmation = false;
            ui.label(small(ui, "No examples saved for this game."));
            return None;
        }

        self.saved_examples(ui, exe, samples, teaching)
    }

    fn adjust_region(&mut self, ui: &mut Ui) {
        Grid::new("visual-cue-region-adjustment")
            .num_columns(2)
            .spacing([8., 4.])
            .show(ui, |ui| {
                percent(ui, "Left", &mut self.region.x);
                percent(ui, "Top", &mut self.region.y);
                ui.end_row();
                percent(ui, "Width", &mut self.region.width);
                percent(ui, "Height", &mut self.region.height);
                ui.end_row();
            });
    }

    fn saved_examples(
        &mut self,
        ui: &mut Ui,
        exe: &str,
        samples: &[crate::cue::CueExample],
        teaching: bool,
    ) -> Option<Command> {
        let mut command = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                bold(format!("Saved examples ({})", samples.len()), 14.).color(palette(ui).text),
            );
            if self.clear_confirmation {
                if ui
                    .add_enabled(!teaching, action(ui, "Remove all examples"))
                    .clicked()
                {
                    command = Some(Command::ClearCues(exe.to_owned()));
                    self.clear_confirmation = false;
                }
                if ui.add(action(ui, "Cancel")).clicked() {
                    self.clear_confirmation = false;
                }
            } else if ui
                .add_enabled(!teaching, action(ui, "Clear examples"))
                .clicked()
            {
                self.clear_confirmation = true;
            }
        });
        ScrollArea::vertical()
            .id_salt(("cue-samples", exe))
            .max_height(224.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (index, sample) in samples.iter().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                Label::new(small(
                                    ui,
                                    format!(
                                        "{}  ·  {}",
                                        scenario_name(sample.situation),
                                        sample.region.name()
                                    ),
                                ))
                                .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!teaching, action(ui, "Remove")).clicked() {
                                    command = Some(Command::RemoveCue(exe.to_owned(), index));
                                }
                            });
                        });
                    });
                }
            });
        command
    }
}

fn game_name(key: &str) -> String {
    let exe = profile_exe(key);
    let base = if exe == LEAGUE_EXE {
        "League of Legends"
    } else {
        exe
    };
    match profile_title(key) {
        Some(title) => format!("{base}  ·  {title}"),
        None => base.to_owned(),
    }
}

fn executable(value: &str) -> Option<String> {
    let mut names = normalize_targets(value);
    if names.len() == 1 { names.pop() } else { None }
}

fn scenario_name(situation: Option<Situation>) -> &'static str {
    situation.map_or("Normal view", Situation::label)
}

fn small(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.).color(palette(ui).muted)
}

fn section(ui: &Ui) -> Frame {
    let colors = palette(ui);
    Frame::new()
        .fill(colors.surface)
        .stroke(Stroke::new(1_f32, colors.rule))
        .corner_radius(8)
        .inner_margin(16)
}

fn action<'a>(ui: &Ui, text: &'a str) -> Button<'a> {
    let colors = palette(ui);
    Button::new(RichText::new(text).color(colors.text))
        .fill(colors.surface)
        .stroke(Stroke::new(1_f32, colors.rule))
        .corner_radius(5)
}

fn primary<'a>(ui: &Ui, text: &'a str) -> Button<'a> {
    let colors = palette(ui);
    Button::new(bold(text, 14.).color(colors.on_accent))
        .fill(colors.accent)
        .corner_radius(5)
}

fn percent(ui: &mut Ui, label: &str, thousandths: &mut u16) {
    let mut value = f32::from(*thousandths) * 0.1;
    ui.horizontal(|ui| {
        ui.label(small(ui, label));
        if ui
            .add(
                DragValue::new(&mut value)
                    .range(0.0..=100.0)
                    .speed(0.5)
                    .fixed_decimals(1)
                    .suffix(" %"),
            )
            .changed()
        {
            *thousandths = (10. * value).round().clamp(0., 1000.) as u16;
        }
    });
}

fn draw_region(ui: &mut Ui, region: CueRegion) {
    let colors = palette(ui);
    egui::Frame::new()
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            let (screen, response) = ui.allocate_exact_size(vec2(144., 81.), Sense::hover());
            response.on_hover_text(
                "The highlighted box shows the part of the game window Bardwidth will compare.",
            );
            let paint = ui.painter().with_clip_rect(screen);
            paint.rect_filled(screen, 4, colors.subtle);
            if region.is_valid() {
                let x = screen.left() + screen.width() * (f32::from(region.x) * 0.001);
                let y = screen.top() + screen.height() * (f32::from(region.y) * 0.001);
                let width = screen.width() * (f32::from(region.width) * 0.001);
                let height = screen.height() * (f32::from(region.height) * 0.001);
                let cue = Rect::from_min_size(pos2(x, y), vec2(width, height));
                paint.rect_filled(cue, 4, colors.pale);
                paint.rect_stroke(
                    cue,
                    4,
                    Stroke::new(2_f32, colors.accent_text),
                    StrokeKind::Inside,
                );
            } else {
                paint.rect_stroke(
                    screen,
                    4,
                    Stroke::new(1_f32, colors.rule),
                    StrokeKind::Inside,
                );
            }
        });
}

pub(crate) fn choose_game_executables(multiple: bool) -> Vec<String> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let dialog = rfd::FileDialog::new().set_title("Select game executables");
        #[cfg(windows)]
        let dialog = dialog.add_filter("Applications", &["exe"]);
        // Linux game binaries can have no extension. Proton games can still use .exe.
        let paths = if multiple {
            dialog.pick_files().unwrap_or_default()
        } else {
            dialog.pick_file().into_iter().collect()
        };
        paths
            .iter()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = multiple;
        Vec::new()
    }
}

fn choose_examples() -> Vec<PathBuf> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        rfd::FileDialog::new()
            .add_filter("Screenshots", &["png", "jpg", "jpeg"])
            .pick_files()
            .unwrap_or_default()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    Vec::new()
}
