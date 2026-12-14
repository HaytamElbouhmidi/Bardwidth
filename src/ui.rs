//! Bardwidth v0.20.1 | Stable music choices and optional detailed diagnostics.
use crate::{
    appearance::{
        self, Mode as AppearanceMode, Preferences as AppearancePreferences,
        Theme as AppearanceTheme,
    },
    catalog::{AutoQueueMode, Catalog, ENERGY, MusicCategory, PlaylistAction, SourceMode, genres},
    covers::Covers,
    engine::{AwayMode, Command, Engine, LibraryAction, PlaylistPlacement, View},
    game::{TargetMode, normalize_targets},
    import::{self, ScanResult, Track},
    playback_policy::Action as PlaybackAction,
    profile::Mood,
    scene_ui::{ProfileEditor, choose_game_executables},
};
use eframe::egui::{self, *};
use std::{collections::HashSet, path::PathBuf, sync::Arc, time::Duration};

const BARS: [i32; 5] = [16, 30, 20, 38, 24];
pub fn icon() -> IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64_i32 {
        for x in 0..64_i32 {
            let bar = BARS
                .iter()
                .enumerate()
                .any(|(idx, &h)| (x - 12 - idx as i32 * 10).abs() < 3 && (y - 32).abs() <= h / 2);
            let corner = (x - 31).abs().saturating_sub(20).max(0).pow(2)
                + (y - 31).abs().saturating_sub(20).max(0).pow(2)
                > 121;
            let color = if corner {
                Color32::TRANSPARENT
            } else if bar {
                Color32::WHITE
            } else {
                Color32::from_rgb(0, 132, 61)
            };
            rgba.extend_from_slice(&color.to_array());
        }
    }
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}

fn system_sans() -> Option<Vec<u8>> {
    #[cfg(windows)]
    let candidates = [r"C:\Windows\Fonts\arial.ttf"].as_slice();
    #[cfg(target_os = "linux")]
    let candidates = [
        "/usr/share/fonts/TTF/Arial.ttf",
        "/usr/share/fonts/TTF/arial.ttf",
        "/usr/share/fonts/TTF/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/msttcorefonts/Arial.ttf",
        "/usr/share/fonts/truetype/msttcorefonts/arial.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf",
    ]
    .as_slice();
    #[cfg(not(any(windows, target_os = "linux")))]
    let candidates: &[&str] = &[];
    candidates.iter().find_map(|path| std::fs::read(path).ok())
}

fn style(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    if let Some(data) = system_sans() {
        let family = "System Sans".to_owned();
        fonts
            .font_data
            .insert(family.clone(), Arc::new(FontData::from_owned(data)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, family);
    }
    ctx.set_fonts(fonts);
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = vec2(8., 8.);
            s.spacing.button_padding = vec2(10., 7.);
            s.spacing.interact_size.y = 28.;
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(15.));
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
        });
    }
    appearance::apply(ctx, AppearancePreferences::default());
}

fn primary<'a>(ui: &Ui, text: &'a str) -> Button<'a> {
    let p = appearance::palette(ui);
    Button::new(RichText::new(text).strong().color(p.on_accent))
        .fill(p.accent)
        .stroke(Stroke::new(1_f32, p.on_accent))
        .corner_radius(5)
}
fn action<'a>(ui: &Ui, text: &'a str) -> Button<'a> {
    let p = appearance::palette(ui);
    Button::new(RichText::new(text).color(p.text))
        .fill(p.surface)
        .stroke(Stroke::new(1_f32, p.rule))
        .corner_radius(5)
}
fn caption(ui: &Ui, text: &str) -> RichText {
    let p = appearance::palette(ui);
    RichText::new(text).size(12.).color(p.navy).strong()
}
fn line(ui: &mut Ui, text: RichText) {
    ui.add(Label::new(text).truncate());
}
fn compact_text(ui: &mut Ui, text: &str, color: Color32, max_rows: usize) {
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(13.),
        color,
        ui.available_width(),
    );
    job.wrap.max_rows = max_rows;
    ui.add(Label::new(job).wrap()).on_hover_text(text);
}
fn selection_reason(ui: &mut Ui, reason: &str, color: Color32) {
    let reason = reason.trim();
    let reason = if reason.is_empty() {
        "Your queue"
    } else {
        reason
    };
    compact_text(ui, &format!("Why this song  ·  {reason}"), color, 2);
}
fn queue_reason<'a>(view: &'a View, id: &str) -> &'a str {
    view.queue_reasons
        .get(id)
        .map(String::as_str)
        .filter(|reason| !reason.trim().is_empty())
        .unwrap_or_else(|| {
            if view.db.requests.iter().any(|request| request.id == id) {
                "Your queue"
            } else {
                "Automatic selection"
            }
        })
}
fn live_mood(ui: &mut Ui, reading: &crate::engine::LiveReading) {
    let p = appearance::palette(ui);
    Frame::new()
        .fill(p.pale)
        .stroke(Stroke::new(1_f32, p.rule))
        .corner_radius(5)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.;
            ui.label(caption(ui, "Current mood"));
            let mood = reading
                .mood
                .filter(|mood| *mood != Mood::Any)
                .map(Mood::label)
                .or_else(|| {
                    reading
                        .energy
                        .and_then(|level| ENERGY.get(level as usize).copied())
                })
                .unwrap_or("Reading the screen");
            ui.label(RichText::new(mood).size(16.).strong().color(p.accent_text));
            if !reading.status.is_empty() {
                ui.label(RichText::new(reading.status).size(12.).color(p.navy));
            }
            if let Some(energy) = reading.energy.and_then(|level| ENERGY.get(level as usize)) {
                ui.label(
                    RichText::new(format!("Energy  ·  {energy}"))
                        .size(13.)
                        .color(p.navy),
                );
            }
            if !reading.activity.is_empty() {
                compact_text(
                    ui,
                    &format!("Situation  ·  {}", reading.activity),
                    p.navy,
                    2,
                );
            }
            if !reading.source.trim().is_empty() {
                compact_text(ui, &format!("From {}", reading.source), p.navy, 2);
            }
        });
}
fn time(secs: f32) -> String {
    let s = secs as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Library,
    Playlists,
    Queue,
    Filters,
    Folders,
    Games,
    Profiles,
    Settings,
}

enum Dialog {
    Add,
    Link {
        url: String,
        track: Track,
        invalid: bool,
    },
    Playlist {
        url: String,
        placement: PlaylistPlacement,
        invalid: bool,
    },
    Edit(Track),
}

#[derive(Default)]
struct Search {
    text: String,
    matches: Vec<usize>,
    source: Option<Arc<Vec<usize>>>,
}

#[derive(Default)]
struct PlaylistSelection {
    id: Option<String>,
    tracks: HashSet<String>,
}

impl PlaylistSelection {
    fn choose(&mut self, id: &str) {
        if self.id.as_deref() != Some(id) {
            self.id = Some(id.to_owned());
            self.tracks.clear();
        }
    }
}

impl Search {
    fn update(&mut self, db: &Catalog, changed: bool) {
        if !changed
            && self
                .source
                .as_ref()
                .is_some_and(|last| Arc::ptr_eq(last, &db.visible))
        {
            return;
        }
        let term = self.text.trim().to_lowercase();
        self.matches = db
            .visible
            .iter()
            .copied()
            .filter(|&i| {
                let t = &db.songs[i];
                term.is_empty()
                    || [&t.artist, &t.title, &t.album, &t.genre]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&term))
            })
            .collect();
        self.source = Some(db.visible.clone());
    }
}

pub struct App {
    #[cfg(any(windows, target_os = "linux"))]
    startup_confirmed: bool,
    #[cfg(any(windows, target_os = "linux", test))]
    updates: crate::update::Updates,
    engine: Engine,
    covers: Covers,
    profiles: ProfileEditor,
    last_scan: Arc<Vec<PathBuf>>,
    tab: Tab,
    dialog: Option<Dialog>,
    search: Search,
    playlist: PlaylistSelection,
    block: String,
    target: String,
    seek: Option<f32>,
    last_id: Option<String>,
    draft: Option<Vec<PathBuf>>,
    appearance_pending: Option<AppearancePreferences>,
    appearance_hex: String,
    appearance_hex_source: Option<[u8; 3]>,
    appearance_hex_error: bool,
    diagnostic_copied_until: Option<f64>,
}

impl App {
    pub fn new(ctx: &Context) -> Self {
        style(ctx);
        Self {
            #[cfg(any(windows, target_os = "linux"))]
            startup_confirmed: false,
            #[cfg(any(windows, target_os = "linux", test))]
            updates: crate::update::Updates::new(ctx),
            engine: Engine::start(ctx.clone()),
            covers: Covers::default(),
            profiles: ProfileEditor::default(),
            last_scan: Arc::default(),
            tab: Tab::Library,
            dialog: None,
            search: Search::default(),
            playlist: PlaylistSelection::default(),
            block: String::new(),
            target: String::new(),
            seek: None,
            last_id: None,
            draft: None,
            appearance_pending: None,
            appearance_hex: String::new(),
            appearance_hex_source: None,
            appearance_hex_error: false,
            diagnostic_copied_until: None,
        }
    }
    fn send(&self, cmd: Command) {
        let _ = self.engine.tx.send(cmd);
    }
    fn scan(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.tab = Tab::Folders;
        self.search = Search::default();
        self.send(Command::Library(LibraryAction::Add(paths)));
    }

    fn link_dialog(&mut self) {
        self.dialog = Some(Dialog::Link {
            url: String::new(),
            track: Track {
                energy: 1,
                ..Default::default()
            },
            invalid: false,
        });
    }

    fn playlist_dialog(&mut self) {
        self.dialog = Some(Dialog::Playlist {
            url: String::new(),
            placement: PlaylistPlacement::Adaptive,
            invalid: false,
        });
    }

    fn header(&mut self, ctx: &Context, v: &View) {
        let p = appearance::current(ctx);
        TopBottomPanel::top("brand")
            .frame(
                Frame::new()
                    .fill(p.header)
                    .inner_margin(Margin::symmetric(24, 14)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(40., 36.), Sense::hover());
                    for (i, &h) in BARS.iter().enumerate() {
                        let x = rect.left() + 4. + 8. * i as f32;
                        let height = h as f32 * 0.4;
                        let y = rect.center().y;
                        ui.painter().line_segment(
                            [pos2(x, y - height), pos2(x, y + height)],
                            Stroke::new(4_f32, p.header_accent_text),
                        );
                    }
                    ui.label(
                        RichText::new("Bardwidth")
                            .size(26.)
                            .strong()
                            .color(p.header_text),
                    );
                    ui.add_space(4.);
                    ui.label(
                        RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                            .color(p.header_muted)
                            .size(13.),
                    );
                    ui.add_space(14.);
                    ui.label(RichText::new("Source").color(p.header_muted).size(13.));
                    for (mode, name, help) in [
                        (SourceMode::Personal, "Personal", "Use local music only"),
                        (
                            SourceMode::YouTube,
                            "YouTube",
                            "Find music automatically and play saved YouTube links",
                        ),
                        (
                            SourceMode::Both,
                            "Both",
                            "Use personal tracks and automatically find YouTube music",
                        ),
                    ] {
                        let selected = mode == v.db.mode;
                        let button = Button::new(RichText::new(name).color(if selected {
                            p.on_accent
                        } else {
                            p.header_text
                        }))
                        .fill(if selected { p.accent } else { p.header_surface })
                        .stroke(if selected {
                            Stroke::new(1_f32, p.on_accent)
                        } else {
                            Stroke::new(1_f32, p.header_muted)
                        })
                        .corner_radius(5);
                        if ui.add(button).on_hover_text(help).clicked() && !selected {
                            self.search = Search::default();
                            self.send(Command::Mode(mode));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                !v.scanning,
                                primary(
                                    ui,
                                    if v.scanning {
                                        "Scanning…"
                                    } else {
                                        "+  Add music"
                                    },
                                ),
                            )
                            .clicked()
                        {
                            self.draft = None;
                            self.dialog = Some(Dialog::Add);
                        }
                        let list = Button::new(RichText::new("+  Playlist").color(p.header_text))
                            .fill(p.header_surface)
                            .stroke(Stroke::new(1_f32, p.header_muted));
                        if ui.add_enabled(!v.importing_playlist, list).clicked() {
                            self.playlist_dialog();
                        }
                        let link =
                            Button::new(RichText::new("+  YouTube link").color(p.header_text))
                                .fill(p.header_surface)
                                .stroke(Stroke::new(1_f32, p.header_muted));
                        if ui.add(link).clicked() {
                            self.link_dialog();
                        }
                    });
                });
            });
    }

    fn sidebar(&mut self, ctx: &Context, v: &View) {
        let p = appearance::current(ctx);
        SidePanel::right("game")
            .resizable(false)
            .exact_width(280.)
            .frame(Frame::new().fill(p.subtle).inner_margin(20))
            .show(ctx, |ui| {
                ScrollArea::vertical().id_salt("settings").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Game sync").size(20.).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut active = v.db.adaptive;
                            if ui.checkbox(&mut active, "Auto").changed() {
                                self.send(Command::Adaptive(active));
                            }
                        });
                    });
                    ui.add_space(4.);
                    ui.horizontal(|ui| {
                        for (idx, name) in ENERGY.iter().enumerate() {
                            let active = v.energy as usize == idx;
                            let b = if active { primary(ui, name) } else { action(ui, name) };
                            if ui
                                .add_sized([71., 32.], b)
                                .on_hover_text("Set a fixed energy level")
                                .clicked()
                            {
                                self.send(Command::Level(idx as u8));
                            }
                        }
                    });
                    if v.db.adaptive {
                        let activity = v.motion.unwrap_or(0.);
                        ui.add_space(4.);
                        ui.add(
                            ProgressBar::new(activity)
                                .fill(p.accent)
                                .desired_height(6.)
                                .corner_radius(4),
                        );
                        let label = match (v.motion, &v.game) {
                            (Some(_), Some(name)) => {
                                format!("{name}  ·  {:.0}% motion", activity * 100.)
                            }
                            _ if v.away_paused => "Paused while away".to_owned(),
                            _ if v.away && v.db.away == AwayMode::Continue => {
                                "Holding the last game energy".to_owned()
                            }
                            (_, Some(name)) => name.clone(),
                            _ => v.live_reading.activity.to_owned(),
                        };
                        line(ui, RichText::new(label).size(14.).color(p.navy));
                        if let Some(ready) = v.league_signal_ready {
                            let (label, detail) = if ready {
                                (
                                    "Following League match data",
                                    "Fresh local player state and match events support the soundtrack alongside screen cues, including when screen capture briefly fails.",
                                )
                            } else {
                                (
                                    "League match data unavailable",
                                    "Local match data becomes available in an active game. Screen recognition continues while the connection is unavailable.",
                                )
                            };
                            ui.label(RichText::new(label).size(13.).color(p.navy))
                                .on_hover_text(detail);
                        }
                        let scope = match v.db.target_mode.unwrap_or_default() {
                            TargetMode::Automatic => "Automatic game detection".to_owned(),
                            TargetMode::Selected => format!("{} selected apps", v.targets.len()),
                            TargetMode::Fullscreen => "Fullscreen and borderless apps".to_owned(),
                            TargetMode::Any => "Any window".to_owned(),
                        };
                        ui.label(RichText::new(scope).color(p.navy).size(13.));
                        let behavior = match v.db.away {
                            AwayMode::Pause => "Fade and pause",
                            AwayMode::Continue => "Keep playing",
                            AwayMode::Follow => "Follow new app",
                        };
                        ui.label(
                            RichText::new(format!("Alt+Tab  ·  {behavior}"))
                                .color(p.navy)
                                .size(13.),
                        );
                    } else {
                        ui.label(
                            RichText::new(
                                "Enable Auto to match music to game situations and activity.",
                            )
                            .color(p.navy)
                            .size(14.),
                        );
                    }
                    live_mood(ui, &v.live_reading);
                    if !v.playback_response.label().is_empty() {
                        ui.label(RichText::new(v.playback_response.label()).color(p.navy).size(13.));
                    }
                    if v.db.adaptive {
                        ui.label(RichText::new(v.capture_status.label()).color(p.navy).size(12.))
                            .on_hover_text(v.capture_status.detail());
                        ui.label(RichText::new(v.adaptive_response.label()).color(p.navy).size(12.));
                    }
                    ui.horizontal(|ui| {
                        if ui.add(action(ui, "Game settings")).clicked() {
                            self.tab = Tab::Games;
                        }
                        if ui.add(action(ui, "Profiles")).clicked() {
                            self.tab = Tab::Profiles;
                        }
                    });
                    ui.add_space(4.);
                    ui.separator();
                    ui.add_space(4.);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Crossfade").strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(format!("{:.1} s", v.db.fade)).color(p.accent_text));
                        });
                    });
                    ui.spacing_mut().slider_width = ui.available_width() - 6.;
                    let mut fade = v.db.fade;
                    if ui
                        .add(
                            Slider::new(&mut fade, 0.5..=12.)
                                .step_by(0.5)
                                .show_value(false)
                                .trailing_fill(true),
                        )
                        .changed()
                    {
                        self.send(Command::Fade(fade));
                    }
                    ui.label(
                        RichText::new("Automatic changes use this duration. The outgoing song fades down as the next song fades in.")
                            .size(13.)
                            .color(p.navy),
                    );
                    ui.add_space(8.);
                    ui.separator();
                    ui.add_space(4.);
                    let explicit_next = v.next.as_ref().is_some_and(|id| {
                        v.db.active_requests().any(|request| request.next && &request.id == id)
                    });
                    ui.label(RichText::new(if explicit_next { "Up next" } else { "Current suggestion" }).size(19.).strong());
                    if !explicit_next && v.db.auto_queue {
                        ui.label(RichText::new("The game can change this choice at any time.").color(p.navy).size(12.));
                    }
                    if let Some(next) = v.next.as_deref().and_then(|id| v.db.playable(id)) {
                        ui.horizontal(|ui| {
                            self.thumbnail(ui, next, 40., false);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.;
                                line(ui, RichText::new(&next.title).strong().size(15.));
                                line(ui, RichText::new(details(next)).color(p.navy).size(13.));
                            });
                        });
                        let source = if next.video_id().is_some() {
                            "YouTube  ·  "
                        } else {
                            ""
                        };
                        ui.label(
                            RichText::new(format!(
                                "{source}{}",
                                ENERGY[next.energy as usize]
                            ))
                            .color(p.accent_text)
                            .size(13.),
                        );
                        selection_reason(ui, queue_reason(v, &next.id), p.accent_text);
                    } else {
                        ui.label(
                            RichText::new(if v.db.auto_queue {
                                "Press Play to start the automatic queue."
                            } else {
                                "Your queued songs will appear here."
                            })
                                .color(p.navy)
                                .size(14.),
                        );
                    }
                });
            });
    }

    fn tabs(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.horizontal_wrapped(|ui| {
            let tabs = [
                (Tab::Library, format!("Library  {}", v.db.visible.len())),
                (Tab::Playlists, "Playlists".to_owned()),
                (
                    Tab::Queue,
                    format!(
                        "Queue  {}",
                        v.db.active_requests().count() + v.auto_queue.len()
                    ),
                ),
                (Tab::Folders, "Folders".to_owned()),
                (Tab::Games, "Games".to_owned()),
                (Tab::Profiles, "Profiles".to_owned()),
                (Tab::Filters, "Filters".to_owned()),
                (Tab::Settings, "Settings".to_owned()),
            ];
            for (tab, label) in tabs {
                let selected = self.tab == tab;
                let text = RichText::new(label).strong().size(16.).color(if selected {
                    p.accent_text
                } else {
                    p.text
                });
                let btn = Button::new(text)
                    .fill(if selected { p.pale } else { p.canvas })
                    .corner_radius(6);
                if ui.add(btn).clicked() {
                    if tab == Tab::Settings && !selected {
                        self.send(Command::RefreshOutputDevices);
                    }
                    self.tab = tab;
                }
            }
            if self.tab == Tab::Library && !v.db.songs.is_empty() {
                let changed = ui
                    .add_sized(
                        [ui.available_width().clamp(180., 265.), 32.],
                        TextEdit::singleline(&mut self.search.text)
                            .font(TextStyle::Body)
                            .hint_text("Search songs, albums or genres"),
                    )
                    .changed();
                self.search.update(&v.db, changed);
            }
        });
        ui.add_space(8.);
        #[cfg(any(windows, target_os = "linux", test))]
        if self.tab != Tab::Settings
            && let crate::update::Status::Available(release) = &self.updates.status
        {
            let notice = format!("Bardwidth v{} is available.", release.version);
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(p.accent_text, notice);
                if ui.add(action(ui, "View update")).clicked() {
                    self.tab = Tab::Settings;
                    self.send(Command::RefreshOutputDevices);
                }
            });
        }
        if v.importing_playlist {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Importing YouTube playlist");
                if ui.add(action(ui, "Cancel")).clicked() {
                    self.send(Command::CancelPlaylistImport);
                }
            });
        }
        if !v.storage_error.is_empty() {
            ui.colored_label(p.error, &v.storage_error);
        }
        if !v.message.is_empty() {
            Frame::new()
                .fill(p.pale)
                .corner_radius(4)
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if ui.small_button("Dismiss").clicked() {
                            self.send(Command::ClearNotice);
                        }
                        ui.label(RichText::new(&v.message).size(13.).color(p.accent_text));
                    });
                });
        }
        match self.tab {
            Tab::Library => self.library(ui, v),
            Tab::Playlists => self.playlists(ui, v),
            Tab::Queue => self.queue(ui, v),
            Tab::Filters => self.filters(ui, v),
            Tab::Folders => self.folders(ui, v),
            Tab::Games => self.games(ui, v),
            Tab::Settings => self.settings(ui, v),
            Tab::Profiles => {
                ScrollArea::vertical()
                    .id_salt("game_profiles")
                    .show(ui, |ui| {
                        if let Some(command) = self.profiles.show(ui, v) {
                            self.send(command);
                        }
                    });
            }
        }
    }
    fn library(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        self.search.update(&v.db, false);
        if self.search.matches.is_empty() {
            let empty = !v.db.songs.iter().any(|song| v.db.in_source(song));
            let online = v.db.mode != SourceMode::Personal;
            ui.add_space((ui.available_height() * 0.5 - 118.).max(4.));
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(212., 64.), Sense::hover());
                for (i, h) in [
                    4, 7, 11, 6, 15, 22, 10, 17, 30, 19, 12, 22, 14, 7, 18, 24, 13, 8, 13, 6, 3,
                ]
                .iter()
                .enumerate()
                {
                    let x = r.center().x + (i as f32 - 10.) * 10.;
                    let h = *h as f32;
                    ui.painter().rect_filled(
                        Rect::from_center_size(pos2(x, r.center().y), vec2(5., 2. * h)),
                        3,
                        if (5..16).contains(&i) { p.accent } else { p.teal },
                    );
                }
                ui.add_space(10.);
                let (title, detail) = if empty && online {
                    (
                        "Press Play to find music",
                        "Continue your saved session or start music from recognized game and app cues.",
                    )
                } else if empty {
                    (
                        "Add your first tracks",
                        "Drop audio files or a folder here to get started.",
                    )
                } else if v.db.visible.is_empty() {
                    ("All songs are filtered", "Review your playback filters.")
                } else {
                    ("No matches", "Try another artist, title or genre.")
                };
                ui.label(RichText::new(title).size(24.).strong());
                ui.label(RichText::new(detail).color(p.navy).size(15.));
                ui.add_space(8.);
                if empty && online {
                    if ui
                        .add_enabled(!v.discovering && v.loading.is_none(), primary(ui, "Play"))
                        .clicked()
                    {
                        self.send(Command::Toggle);
                    }
                    ui.label(
                        RichText::new("You can also add a favorite song or playlist above.")
                            .color(p.navy)
                            .size(13.),
                    );
                } else if empty {
                    if ui
                        .add_enabled(!v.scanning, primary(ui, "Choose music"))
                        .clicked()
                    {
                        self.draft = None;
                        self.dialog = Some(Dialog::Add);
                    }
                } else if v.db.visible.is_empty() {
                    if ui.add(action(ui, "Review filters")).clicked() {
                        self.tab = Tab::Filters;
                    }
                } else if ui.add(action(ui, "Clear search")).clicked() {
                    self.search = Search::default();
                }
            });
            return;
        }
        ui.separator();
        ScrollArea::vertical()
            .id_salt("library")
            .auto_shrink([false, false])
            .show_rows(ui, 60., self.search.matches.len(), |ui, range| {
                for row in range {
                    let song = &v.db.songs[self.search.matches[row]];
                    ui.push_id(&song.id, |ui| {
                        self.library_row(ui, song, v);
                    });
                }
            });
    }

    fn library_row(&mut self, ui: &mut Ui, song: &Track, v: &View) {
        let p = appearance::palette(ui);
        let playing = v.current.as_ref() == Some(&song.id);
        let bg = if playing { p.pale } else { p.surface };
        let pending = v.db.requests.iter().find(|r| r.id == song.id);
        Frame::new()
            .fill(bg)
            .inner_margin(Margin::symmetric(10, 6))
            .corner_radius(5)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 48.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let glyph = if playing && !v.paused && !v.away_paused {
                            Glyph::Pause
                        } else {
                            Glyph::Play
                        };
                        if transport(ui, glyph, 30., false)
                            .on_hover_text("Play this selection")
                            .clicked()
                        {
                            if playing {
                                self.send(Command::Toggle);
                            } else {
                                self.send(Command::Play(song.id.clone()));
                            }
                        }
                        self.thumbnail(ui, song, 42., true);
                        let title_width = (ui.available_width() - 348.).max(78.);
                        ui.allocate_ui_with_layout(
                            vec2(title_width, 44.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(title_width);
                                ui.spacing_mut().item_spacing.y = 2.;
                                line(
                                    ui,
                                    RichText::new(&song.title).color(p.text).strong().size(16.),
                                );
                                line(ui, RichText::new(credit(song)).size(13.).color(p.navy));
                            },
                        );
                        ui.add_sized(
                            [64., 28.],
                            Label::new(
                                RichText::new(ENERGY[song.energy as usize])
                                    .color(p.teal)
                                    .size(13.),
                            )
                            .truncate(),
                        );
                        let next = if pending.is_some_and(|r| r.next) {
                            primary(ui, "Play next")
                        } else {
                            action(ui, "Play next")
                        };
                        if ui
                            .add_sized([82., 32.], next)
                            .on_hover_text("Reserve the very next slot")
                            .clicked()
                        {
                            self.send(Command::Queue(song.id.clone(), true));
                        }
                        let fit = if pending.is_some_and(|r| !r.next) {
                            primary(ui, "When it fits")
                        } else {
                            action(ui, "When it fits")
                        };
                        if ui
                            .add_sized([100., 32.], fit)
                            .on_hover_text("Wait for matching energy or three selections")
                            .clicked()
                        {
                            self.send(Command::Queue(song.id.clone(), false));
                        }
                        ui.menu_button("More", |ui| self.row_menu(ui, song, v));
                    },
                );
            });
    }
    fn row_menu(&mut self, ui: &mut Ui, song: &Track, v: &View) {
        if let Some(url) = song.link()
            && ui.button("Copy YouTube link").clicked()
        {
            ui.ctx().copy_text(url);
            ui.close_menu();
        }
        if ui.button("Edit song details").clicked() {
            self.dialog = Some(Dialog::Edit(song.clone()));
            ui.close_menu();
        }
        ui.horizontal(|ui| {
            ui.label("Rate song");
            if let Some(command) = song_reactions(ui, song, &v.db) {
                self.send(command);
                ui.close_menu();
            }
        });
        for genre in genres(&song.genre) {
            if ui.button(format!("Block {genre}")).clicked() {
                self.send(Command::Block(genre, true));
                ui.close_menu();
            }
        }
        let linked =
            v.db.folders
                .iter()
                .any(|root| import::under(&song.path, root));
        if !linked
            && ui
                .add_enabled(!v.scanning, Button::new("Remove from library"))
                .clicked()
        {
            self.send(Command::Remove(song.id.clone()));
            ui.close_menu();
        }
    }

    fn thumbnail(&mut self, ui: &mut Ui, song: &Track, size: f32, in_list: bool) {
        let p = appearance::palette(ui);
        let video = song.video_id().is_some();
        let box_size = if video || (in_list && ui.available_width() >= 720.) {
            vec2(size * 16. / 9., size)
        } else {
            Vec2::splat(size)
        };
        let (rect, response) = ui.allocate_exact_size(box_size, Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        if video {
            response.on_hover_text("YouTube video thumbnail");
        }
        if let Some((id, dimensions)) = self.covers.get(ui.ctx(), song) {
            let scaled = dimensions * (box_size.x / dimensions.x).min(box_size.y / dimensions.y);
            let area = Rect::from_center_size(rect.center(), scaled);
            Image::new((id, scaled))
                .corner_radius(if video { 0 } else { 5 })
                .paint_at(ui, area);
            return;
        }
        let painter = ui.painter();
        if video {
            painter.rect_filled(rect, 4, p.navy);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "YouTube",
                FontId::proportional(12.),
                p.surface,
            );
            return;
        }
        let rect = Rect::from_center_size(rect.center(), Vec2::splat(size));
        let tone = [p.teal, p.navy, p.accent][song.energy.min(2) as usize];
        painter.rect_filled(rect, 5, tone);
        let c = rect.center();
        painter.circle_filled(c, size * 0.37, p.header);
        for radius in [0.24, 0.30] {
            painter.circle_stroke(c, size * radius, Stroke::new(0.75_f32, tone));
        }
        painter.circle_filled(c, size * 0.16, p.pale);
        painter.circle_filled(c, size * 0.055, tone);
    }

    fn playlists(&mut self, ui: &mut Ui, v: &View) {
        let mut playlist =
            v.db.playlists
                .iter()
                .find(|list| Some(list.id.as_str()) == self.playlist.id.as_deref())
                .or_else(|| v.db.playlists.last());
        ui.horizontal_wrapped(|ui| {
            if let Some(chosen) = &mut playlist {
                ComboBox::from_id_salt("saved_playlist")
                    .width(ui.available_width().min(340.))
                    .truncate()
                    .selected_text(&chosen.title)
                    .show_ui(ui, |ui| {
                        for list in v.db.playlists.iter() {
                            if ui
                                .selectable_label(list.id == chosen.id, &list.title)
                                .clicked()
                            {
                                *chosen = list;
                                self.playlist.choose(&list.id);
                            }
                        }
                    });
            }
            if ui
                .add_enabled(!v.importing_playlist, action(ui, "Import playlist"))
                .clicked()
            {
                self.playlist_dialog();
            }
        });
        let Some(playlist) = playlist else {
            if !v.importing_playlist {
                ui.label("Import a YouTube playlist to select and manage its songs together.");
            }
            return;
        };

        let rows: Vec<&Track> = playlist
            .track_ids
            .iter()
            .filter_map(|id| v.db.find(id))
            .filter(|song| !v.db.is_disliked(song))
            .collect();
        let selectable: HashSet<&str> = rows.iter().map(|song| song.id.as_str()).collect();
        // Keep the requested playlist during an import until its tracks arrive.
        let waiting_for_playlist =
            v.importing_playlist && self.playlist.id.as_deref() != Some(playlist.id.as_str());
        if self.playlist.id.is_none() {
            self.playlist.choose(&playlist.id);
        }
        self.playlist
            .tracks
            .retain(|id| selectable.contains(id.as_str()));

        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            let selection_available = !waiting_for_playlist && !selectable.is_empty();
            if ui
                .add_enabled(
                    selection_available && self.playlist.tracks.len() < selectable.len(),
                    primary(ui, "Select all"),
                )
                .clicked()
            {
                self.playlist.tracks = selectable.iter().map(|id| (*id).to_owned()).collect();
            }
            if ui
                .add_enabled(
                    !self.playlist.tracks.is_empty(),
                    action(ui, "Clear selection"),
                )
                .clicked()
            {
                self.playlist.tracks.clear();
            }
            ui.label(format!(
                "{} selected of {} tracks",
                self.playlist.tracks.len(),
                rows.len(),
            ));
        });
        ui.horizontal_wrapped(|ui| {
            for (operation, label, hint) in [
                (
                    PlaylistAction::Like,
                    "Like selected",
                    "Save likes in Bardwidth",
                ),
                (
                    PlaylistAction::Dislike,
                    "Dislike selected",
                    "Hide these songs. Restore them in Filters.",
                ),
                (
                    PlaylistAction::QueueNext,
                    "Play next",
                    "Queue eligible tracks in playlist order",
                ),
                (
                    PlaylistAction::QueueAdaptive,
                    "When it fits",
                    "Queue eligible tracks for playback when they fit",
                ),
            ] {
                if ui
                    .add_enabled(!self.playlist.tracks.is_empty(), action(ui, label))
                    .on_hover_text(hint)
                    .clicked()
                {
                    let ordered = playlist
                        .track_ids
                        .iter()
                        .filter(|id| self.playlist.tracks.contains(*id))
                        .cloned()
                        .collect();
                    self.send(Command::PlaylistBulk(
                        playlist.id.clone(),
                        ordered,
                        operation,
                    ));
                }
            }
        });
        ui.separator();
        if rows.is_empty() {
            ui.label("No tracks available. You can restore disliked songs in Filters.");
        }
        ScrollArea::vertical()
            .id_salt(("playlist_members", &playlist.id))
            .show_rows(ui, 56., rows.len(), |ui, range| {
                for row in range {
                    let song = rows[row];
                    ui.push_id(row, |ui| {
                        self.playlist_row(ui, song, v.db.is_liked(song), waiting_for_playlist);
                    });
                }
            });
    }

    fn playlist_row(&mut self, ui: &mut Ui, song: &Track, liked: bool, importing: bool) {
        let p = appearance::palette(ui);
        let mut marked = self.playlist.tracks.contains(&song.id);
        Frame::new()
            .fill(if marked { p.pale } else { p.surface })
            .inner_margin(Margin::symmetric(8, 6))
            .corner_radius(5)
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 44.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let enabled = !importing;
                        let response = ui.add_enabled(enabled, Checkbox::without_text(&mut marked));
                        response.widget_info(|| {
                            WidgetInfo::selected(
                                WidgetType::Checkbox,
                                enabled,
                                marked,
                                format!("Select {}", song.title),
                            )
                        });
                        if response
                            .on_hover_text(format!("Select {}", song.title))
                            .changed()
                        {
                            if marked {
                                self.playlist.tracks.insert(song.id.clone());
                            } else {
                                self.playlist.tracks.remove(&song.id);
                            }
                        }
                        self.thumbnail(ui, song, 40., false);
                        let width = (ui.available_width() - 72.).max(90.);
                        ui.allocate_ui_with_layout(
                            vec2(width, 44.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                ui.spacing_mut().item_spacing.y = 2.;
                                line(ui, RichText::new(&song.title).size(16.).strong());
                                let details = details(song);
                                let summary = if song.artist.is_empty() {
                                    details
                                } else {
                                    format!("{}  ·  {details}", song.artist)
                                };
                                line(ui, RichText::new(summary).color(p.navy).size(13.));
                            },
                        );
                        if liked {
                            ui.label(
                                RichText::new("Liked")
                                    .color(p.accent_text)
                                    .size(13.)
                                    .strong(),
                            );
                        }
                    },
                );
            });
    }

    fn queue(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        self.auto_queue_controls(ui, v);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    v.db.auto_queue || !v.db.requests.is_empty() || !v.auto_queue.is_empty(),
                    action(ui, "Clear queue"),
                )
                .on_hover_text("Remove every upcoming song and turn off Auto queue. The current song keeps playing.")
                .clicked()
            {
                self.send(Command::ClearQueue);
            }
            ui.label(RichText::new("Clear upcoming songs and stop automatic refilling.").size(14.).color(p.navy));
        });
        ui.add_space(4.);
        ui.separator();
        let active: Vec<_> = v.db.active_requests().collect();
        let hidden = v.db.requests.len() - active.len();
        ScrollArea::vertical().id_salt("requests").show(ui, |ui| {
            ui.label(RichText::new("Your requests").size(19.).strong());
            ui.label(RichText::new("Play next takes priority. When it fits requests wait for matching energy or three selections.").color(p.navy).size(14.));
            if hidden > 0 {
                ui.label(format!("Requests on hold while their source is off  ·  {hidden}"));
            }
            if active.is_empty() {
                ui.label("No manual requests. Use Play next on any song to choose it yourself.");
            }
            for req in active {
                self.request_row(ui, v, req);
            }
            ui.add_space(8.);
            ui.separator();
            self.automatic_queue_rows(ui, v);
        });
    }

    fn request_row(&mut self, ui: &mut Ui, v: &View, req: &crate::catalog::Request) {
        let p = appearance::palette(ui);
        let Some(song) = v.db.playable(&req.id) else {
            return;
        };
        let fill = if v.next.as_ref() == Some(&req.id) {
            p.pale
        } else {
            p.surface
        };
        Frame::new()
            .fill(fill)
            .corner_radius(5)
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 48.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        self.thumbnail(ui, song, 44., true);
                        let show_energy = ui.available_width() >= 665.;
                        let reserved = if show_energy { 437. } else { 365. };
                        let width = (ui.available_width() - reserved).max(108.);
                        ui.allocate_ui_with_layout(
                            vec2(width, 44.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                ui.spacing_mut().item_spacing.y = 2.;
                                line(ui, RichText::new(&song.title).size(16.).strong());
                                line(ui, RichText::new(credit(song)).color(p.navy).size(13.));
                            },
                        );
                        if show_energy {
                            ui.add_sized(
                                [64., 28.],
                                Label::new(
                                    RichText::new(ENERGY[song.energy as usize])
                                        .color(p.teal)
                                        .size(13.),
                                )
                                .truncate(),
                            );
                        }
                        ui.allocate_ui_with_layout(
                            vec2(155., 44.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(155.);
                                ui.spacing_mut().item_spacing.y = 2.;
                                let status = if req.next {
                                    "Play next".to_owned()
                                } else {
                                    format!("When it fits  ·  {}/3", req.waited.min(3))
                                };
                                line(
                                    ui,
                                    RichText::new(status)
                                        .color(p.accent_text)
                                        .strong()
                                        .size(14.),
                                );
                                line(ui, RichText::new(details(song)).color(p.navy).size(13.));
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(action(ui, "Remove")).clicked() {
                                self.send(Command::Unqueue(req.id.clone()));
                            }
                            if ui
                                .add_sized(
                                    [100., 32.],
                                    action(
                                        ui,
                                        if req.next {
                                            "When it fits"
                                        } else {
                                            "Play next"
                                        },
                                    ),
                                )
                                .clicked()
                            {
                                self.send(Command::Queue(req.id.clone(), !req.next));
                            }
                        });
                    },
                );
                selection_reason(ui, queue_reason(v, &req.id), p.accent_text);
            });
    }

    fn auto_queue_controls(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        if v.current.is_none() && v.db.resume.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Play starts a fresh selection for the current context.")
                        .size(13.)
                        .color(p.navy),
                );
                if ui
                    .add_enabled(
                        !v.pending_playback && !v.discovering && v.loading.is_none(),
                        action(ui, "Resume last song"),
                    )
                    .clicked()
                {
                    self.send(Command::ResumePrevious);
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Automatic queue").size(20.).strong());
            let mut enabled = v.db.auto_queue;
            if ui.checkbox(&mut enabled, "Auto queue").changed() {
                self.send(Command::AutoQueue(enabled));
            }
        });
        let mut mode = v.db.auto_queue_mode;
        ui.add_enabled_ui(v.db.auto_queue, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut mode, AutoQueueMode::Context, "Follow screen");
                ui.selectable_value(&mut mode, AutoQueueMode::Related, "Related to current song");
            });
        });
        if mode != v.db.auto_queue_mode {
            self.send(Command::AutoQueueMode(mode));
        }
        let detail = if !v.db.auto_queue {
            "Finish the current song and your manual requests, then stop."
        } else if mode == AutoQueueMode::Related {
            "Keep finding songs related to the current music. Your playback filters still apply."
        } else {
            "Respond to the game as it changes, including during a song. Upcoming suggestions adapt to fresh cues and your playback filters."
        };
        ui.label(RichText::new(detail).size(14.).color(p.navy));
        let mut variety = v.db.variety;
        if ui
            .checkbox(
                &mut variety,
                "Vary artists and soundtracks when the mood fits",
            )
            .changed()
        {
            self.send(Command::Variety(variety));
        }
        if v.can_replay_recent {
            ui.horizontal_wrapped(|ui| {
                ui.label("The matching songs were played recently.");
                if ui.add(action(ui, "Replay least recent song")).clicked() {
                    self.send(Command::ReplayRecent);
                }
            });
            ui.label(
                RichText::new(
                    "Replay keeps your filters and repeat history. You can also add more music.",
                )
                .color(p.navy)
                .size(13.),
            );
        }
    }

    fn automatic_queue_rows(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.label(RichText::new("Possible next songs").size(19.).strong());
        ui.label(RichText::new("A flexible shortlist. New game events can change the order or bring in another song, including before the current song ends.").size(13.).color(p.navy));
        if v.buffered_tracks > 0 || v.preparing_tracks > 0 {
            ui.label(
                RichText::new(format!(
                    "{} online songs buffered · {} preparing",
                    v.buffered_tracks, v.preparing_tracks
                ))
                .size(13.)
                .color(p.navy),
            );
        }
        if !v.db.auto_queue {
            ui.label("Auto queue is off. Your manual requests are kept.");
            return;
        }
        if v.auto_queue.is_empty() {
            let detail = if v.discovering {
                "Finding the next songs…"
            } else if v.current.is_some() {
                "The queue fills as eligible music becomes available."
            } else {
                "Press Play to start. Bardwidth will keep the music going."
            };
            ui.label(RichText::new(detail).color(p.navy));
            return;
        }
        for id in &v.auto_queue {
            let Some(song) = v.db.playable(id) else {
                continue;
            };
            Frame::new()
                .fill(p.surface)
                .corner_radius(5)
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        self.thumbnail(ui, song, 44., true);
                        let width = (ui.available_width() - 148.).max(90.);
                        ui.allocate_ui_with_layout(
                            vec2(width, 48.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                ui.spacing_mut().item_spacing.y = 2.;
                                line(ui, RichText::new(&song.title).size(16.).strong());
                                line(
                                    ui,
                                    RichText::new(format!(
                                        "{}  ·  {}",
                                        credit(song),
                                        details(song)
                                    ))
                                    .size(13.)
                                    .color(p.navy),
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if reaction(ui, false, false).clicked() {
                                self.send(Command::Dislike(id.clone(), true));
                            }
                            if ui.add(action(ui, "Play next")).clicked() {
                                self.send(Command::Queue(id.clone(), true));
                            }
                        });
                    });
                    selection_reason(ui, queue_reason(v, id), p.accent_text);
                });
        }
    }

    fn games(&mut self, ui: &mut Ui, v: &View) {
        let scroll = ScrollArea::vertical().id_salt("game_settings");
        scroll.show(ui, |ui| self.game_controls(ui, v));
    }

    fn settings(&mut self, ui: &mut Ui, v: &View) {
        ScrollArea::vertical()
            .id_salt("bardwidth-settings")
            .show(ui, |ui| {
                self.appearance_settings(ui, v);
                ui.add_space(8.);
                ui.separator();
                ui.add_space(8.);
                self.auto_queue_controls(ui, v);
                ui.add_space(8.);
                ui.separator();
                ui.add_space(8.);
                self.output_settings(ui, v);
                self.playback_settings(ui, v);
                self.recovery_settings(ui, v);
                #[cfg(any(windows, target_os = "linux", test))]
                self.update_settings(ui, v);
            });
    }

    fn appearance_settings(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let mut preferences = self.appearance_pending.unwrap_or(v.db.appearance);
        let previous = preferences;
        ui.label(RichText::new("Appearance").size(20.).strong());
        ui.label("Choose the look of Bardwidth. Changes apply immediately and save automatically.");
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.label(caption(ui, "Mode"));
            for mode in AppearanceMode::ALL {
                ui.selectable_value(&mut preferences.mode, mode, mode.label());
            }
        });
        if preferences.mode == AppearanceMode::System {
            ui.label(RichText::new("Follows your desktop appearance. Uses Light when the desktop does not report a preference.").size(13.).color(p.navy));
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(caption(ui, "Theme"));
            for theme in AppearanceTheme::ALL {
                let selected = preferences.theme == theme && preferences.custom_accent.is_none();
                if ui.selectable_label(selected, theme.label()).clicked() {
                    preferences.theme = theme;
                    preferences.custom_accent = None;
                    self.appearance_hex_error = false;
                }
            }
        });
        let mut custom = preferences.custom_accent.is_some();
        if ui.checkbox(&mut custom, "Custom accent color").changed() {
            preferences.custom_accent = custom.then(|| preferences.accent());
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
                        .desired_width(100.)
                        .char_limit(7)
                        .hint_text("#00843D"),
                );
                let enter = edit.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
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
            ui.label(
                RichText::new(
                    "The accent keeps your chosen color. Text and icons adjust to stay readable.",
                )
                .size(13.)
                .color(p.navy),
            );
        } else {
            self.appearance_hex_source = None;
        }
        ui.add_space(4.);
        Frame::new()
            .fill(p.subtle)
            .stroke(Stroke::new(1_f32, p.rule))
            .corner_radius(5)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(caption(ui, "Preview"));
                    let _ = ui.add(primary(ui, "Primary button"));
                    let _ = ui.add(action(ui, "Secondary button"));
                    let _ = ui.selectable_label(true, "Selected item");
                    ui.label(RichText::new("Accent text").color(p.accent_text));
                });
            });
        ui.horizontal_wrapped(|ui| {
            if ui.add(action(ui, "Reset appearance")).clicked() {
                preferences = AppearancePreferences::default();
                self.appearance_hex.clear();
                self.appearance_hex_source = None;
                self.appearance_hex_error = false;
            }
            ui.label(
                RichText::new("Restores Light mode and the Green theme.")
                    .size(13.)
                    .color(p.navy),
            );
        });
        if preferences != previous {
            self.appearance_pending = Some(preferences);
            appearance::apply(ui.ctx(), preferences);
            self.send(Command::Appearance(preferences));
            ui.ctx().request_repaint();
        }
    }

    fn playback_settings(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.add_space(12.);
        ui.separator();
        ui.add_space(8.);
        ui.label(
            RichText::new("Playback during other activity")
                .size(20.)
                .strong(),
        );
        if !v.db.adaptive {
            ui.label(RichText::new("Other-app audio handling requires Auto game sync to separate game audio. Call and session handling still use available system signals.").size(13.).color(p.navy));
        }
        let mut preferences = v.db.playback.clone();
        ui.checkbox(
            &mut preferences.consistent_volume,
            "Keep track volumes more consistent",
        );
        ui.label(RichText::new("Uses a measured level for each song. Your volume and the song's dynamics stay under your control.").size(13.).color(p.navy));
        ui.horizontal_wrapped(|ui| {
            ui.label("Watch other audio on");
            ComboBox::from_id_salt("observed_audio_scope")
                .selected_text(preferences.audio_scope.label())
                .show_ui(ui, |ui| {
                    for scope in crate::system_context::AudioScope::ALL {
                        ui.selectable_value(&mut preferences.audio_scope, scope, scope.label());
                    }
                });
        });
        ui.label(RichText::new("Use the selected output for separate game, chat and virtual audio routes. Recognized calls remain a separate signal.").size(13.).color(p.navy));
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
        ui.add(
            Slider::new(&mut preferences.lowered_volume, 0.05..=0.8)
                .text("Volume while lowered")
                .custom_formatter(|value, _| format!("{:.0}%", value * 100.0)),
        );
        ui.label(RichText::new("Lowering is relative to your normal volume. The volume slider stays where you set it.").size(13.).color(p.navy));
        ui.checkbox(
            &mut preferences.pause_on_lock,
            "Pause when the computer locks",
        );
        ui.checkbox(
            &mut preferences.resume_after_unlock,
            "Resume automatically after unlocking or waking",
        );
        let mut idle = preferences.idle_after_minutes > 0;
        if ui
            .checkbox(&mut idle, "Pause after input inactivity")
            .changed()
        {
            preferences.idle_after_minutes = if idle { 10 } else { 0 };
        }
        if idle {
            ui.add(Slider::new(&mut preferences.idle_after_minutes, 1..=120).text("minutes"));
            if !v.controller_status.is_empty() {
                ui.label(RichText::new(&v.controller_status).size(13.).color(p.navy));
            }
            ui.label(RichText::new("Supported controller input also resets the timer. Leave this off when watching without input. A still picture alone never means you are away.").size(13.).color(p.navy));
        }
        ui.add_space(8.);
        ui.label(RichText::new("Audio device changes").strong());
        ui.checkbox(
            &mut preferences.allow_default_fallback,
            "Allow switching to System default if the output changes or disconnects",
        );
        ui.checkbox(
            &mut preferences.resume_when_device_returns,
            "Resume when the selected audio device returns",
        );
        ui.label(RichText::new("With switching off, playback waits for the chosen device. You can select another output above.").size(13.).color(p.navy));
        ui.add_space(8.);
        ui.checkbox(
            &mut preferences.context_continuity,
            "Keep a visible game in context for brief app or monitor switches",
        );
        ui.label(RichText::new("The game must remain visible on the selected monitor. This lasts up to 5 seconds, then your Alt+Tab setting applies.").size(13.).color(p.navy));
        if !v.system_status.is_empty() {
            ui.add_space(4.);
            ui.label(RichText::new(&v.system_status).size(13.).color(p.navy));
        }
        if preferences != v.db.playback {
            self.send(Command::PlaybackPreferences(preferences));
        }
    }

    fn recovery_settings(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.add_space(12.);
        ui.separator();
        ui.label(
            RichText::new("Library backup and recovery")
                .size(20.)
                .strong(),
        );
        ui.label(RichText::new("Backups include music locations, playlists, likes, preferences and recent history. Restoring replaces the active library and preserves the previous file.").size(13.).color(p.navy));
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
        if let Some(backup) = &v.backup {
            ui.label(
                RichText::new(format!(
                    "A valid local backup is available ({:.1} KiB).",
                    backup.bytes as f64 / 1024.
                ))
                .size(13.)
                .color(p.accent_text),
            );
        } else {
            ui.label(
                RichText::new("A backup is created after the library saves successfully.")
                    .size(13.)
                    .color(p.navy),
            );
        }
        if !v.library_writable {
            ui.colored_label(
                p.error,
                "Close the other Bardwidth window before restoring.",
            );
        }
        ui.add_space(8.);
        ui.label(RichText::new("Troubleshooting").strong());
        ui.label(RichText::new("Copy a diagnostic report with playback, filters, capture status and recent state changes. Screen contents, document titles, song identities, device names and personal paths are omitted.").size(13.).color(p.navy));
        self.diagnostic_copy_controls(ui, v);
        if !v.retry_message.is_empty() {
            ui.label(&v.retry_message);
            if ui.add(action(ui, "Retry playback now")).clicked() {
                self.send(Command::RetryPlayback);
            }
        }
    }

    fn diagnostic_copy_controls(&mut self, ui: &mut Ui, v: &View) {
        let mut verbose_logging = v.db.verbose_logging;
        if ui
            .checkbox(&mut verbose_logging, "Verbose logging")
            .changed()
        {
            self.send(Command::VerboseLogging(verbose_logging));
        }
        ui.label(RichText::new("While enabled, keeps a limited local history of detailed song changes and game capture decisions for copied reports. Songs use anonymous labels. Turn this on before reproducing a problem. Turning it off clears this history.").size(13.).color(appearance::palette(ui).navy));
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
    fn update_settings(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        use crate::update::Status;
        ui.add_space(12.);
        ui.separator();
        ui.add_space(8.);
        ui.label(RichText::new("App updates").size(20.).strong());
        if matches!(self.updates.status, Status::PackageManaged) {
            #[cfg(windows)]
            ui.label("Updates are managed by Microsoft Store or the package provider.");
            #[cfg(target_os = "linux")]
            ui.label("This copy is managed by your Linux package manager. Use your distribution's software updater to update Bardwidth.");
            return;
        }
        if !self.updates.portable_allowed() {
            if let Status::Error(error) = &self.updates.status {
                ui.colored_label(p.error, error);
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(concat!("Installed version  ", env!("CARGO_PKG_VERSION")));
            if ui
                .add_enabled(!self.updates.busy(), action(ui, "Check for updates"))
                .clicked()
            {
                self.updates.check(ui.ctx());
            }
        });
        let mut automatic = self.updates.automatic;
        if ui
            .checkbox(&mut automatic, "Check automatically when Bardwidth starts")
            .changed()
        {
            self.updates.set_automatic(automatic);
        }
        ui.label(RichText::new("Bardwidth only downloads and installs an update when you choose Update and restart.").size(14.).color(p.navy));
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
                ui.label("Checking GitHub for updates…");
            }
            Status::Current => {
                ui.colored_label(p.accent_text, "Bardwidth is up to date.");
            }
            Status::Available(release) => {
                ui.colored_label(
                    p.accent_text,
                    format!("Version {} is available.", release.version),
                );
                ui.label("Playback will stop when the update is ready. Your library and settings will be kept.");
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
                    ui.label("Finish any scans or imports, or resolve the library warning before updating.");
                }
            }
            Status::Installing => {
                ui.label("Downloading and checking the Bardwidth update…");
            }
            Status::Restarting => {
                ui.label("Restarting Bardwidth…");
            }
            Status::Error(error) => {
                ui.colored_label(p.error, error);
            }
        }
    }

    fn output_settings(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.label(RichText::new("Playback device").size(20.).strong());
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
            ui.label(
                RichText::new(format!("Current output  ·  {}", v.output_device_name))
                    .size(13.)
                    .color(p.navy),
            );
        }
    }

    fn game_controls(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        self.monitor_controls(ui, v);
        ui.add_space(8.);
        ui.separator();
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Which apps should drive the music?")
                    .strong()
                    .size(20.),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut auto = v.db.adaptive;
                if ui.checkbox(&mut auto, "Enable game sync").changed() {
                    self.send(Command::Adaptive(auto));
                }
            });
        });
        let selected = v.db.target_mode.unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (TargetMode::Automatic, "Automatic"),
                (TargetMode::Fullscreen, "Fullscreen / borderless"),
                (TargetMode::Selected, "Selected games"),
                (TargetMode::Any, "Any active window"),
            ] {
                let button = if mode == selected {
                    primary(ui, label)
                } else {
                    action(ui, label)
                };
                if ui.add(button).clicked() && selected != mode {
                    self.send(Command::Target(mode, normalize_targets(&v.db.game)));
                }
            }
        });
        ui.add_space(4.);
        match selected {
            TargetMode::Automatic => {
                ui.label("Recognize games in fullscreen, borderless or windowed mode. Music starts from the game's style, then follows recognized cues.");
            }
            TargetMode::Fullscreen => {
                ui.label("Follow the focused app when it fills a monitor, including borderless fullscreen games.");
            }
            TargetMode::Selected => self.selected_games(ui, v),
            TargetMode::Any => {
                ui.label("Follow the active window, including windowed apps. Switching between eligible windows updates the music.");
            }
        }
        ui.add_space(8.);
        ui.separator();
        ui.add_space(4.);
        self.installed_games(ui, v);
        #[cfg(any(target_os = "linux", test))]
        self.screen_sharing(ui, v);
        ui.add_space(8.);
        ui.separator();
        ui.add_space(4.);
        ui.label(RichText::new("When I Alt+Tab away").strong().size(19.));
        if v.screen_share.active || v.screen_share.pending {
            ui.label(RichText::new("Screen sharing stays on your selected source when you Alt+Tab. These controls apply to automatic foreground capture after sharing stops.").size(14.).color(p.navy));
        }
        for (mode, label, detail) in [
            (
                AwayMode::Pause,
                "Fade and pause",
                "Fade out over 0.65 s and fade back in when I return.",
            ),
            (
                AwayMode::Continue,
                "Keep playing",
                "Hold the last game energy while I use another app.",
            ),
            (
                AwayMode::Follow,
                "Follow new app",
                "Use motion in the new window to choose the next transition.",
            ),
        ] {
            let active = v.db.away == mode;
            let fill = if active { p.pale } else { p.surface };
            Frame::new()
                .fill(fill)
                .corner_radius(5)
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized([160., 30.], RadioButton::new(active, label))
                            .clicked()
                        {
                            self.send(Command::Away(mode));
                        }
                        ui.label(RichText::new(detail).size(14.).color(p.navy));
                    });
                });
        }
        ui.add_space(4.);
    }

    fn installed_games(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Installed games").strong().size(19.));
            if ui
                .add_enabled(!v.scanning_games, action(ui, "Scan installed games"))
                .clicked()
            {
                self.send(Command::ScanGames);
            }
            if v.scanning_games {
                ui.spinner();
                ui.label("Scanning…");
            }
        });
        ui.label(RichText::new("Find games in supported launcher libraries. Remove any game you do not want Bardwidth to follow.").size(14.).color(p.navy));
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
                            RichText::new(format!("{} · {}", launcher.name, launcher.status()))
                                .strong(),
                        );
                        ui.label(RichText::new(launcher.detail()).size(13.).color(p.navy));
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
                                line(ui, RichText::new(&game.name).strong().size(15.));
                                if let Some(status) = v.saved_game_status.get(&game.id) {
                                    line(ui, RichText::new(status.label()).size(12.).color(p.navy));
                                }
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(action(ui, "Remove"))
                                .on_hover_text("Keep this game out of future scans until restored")
                                .clicked()
                            {
                                self.send(Command::RemoveDetectedGame(game.id.clone()));
                            }
                        });
                    });
                });
        }
        if added == 0 && !v.scanning_games {
            ui.label(RichText::new("Scan to add installed games, or use Selected games to add an executable yourself.").size(14.).color(p.navy));
        }
        if !v.db.excluded_games.is_empty() {
            CollapsingHeader::new(format!("Removed games  {}", v.db.excluded_games.len()))
                .id_salt("removed_installed_games")
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Removed games stay excluded when you scan again.")
                            .size(14.)
                            .color(p.navy),
                    );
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
        let p = appearance::palette(ui);
        ui.label(RichText::new("Monitor to follow").strong().size(20.));
        let preferred = v.db.capture_monitor.as_deref();
        let selected = preferred.and_then(|id| v.monitors.iter().find(|monitor| monitor.id == id));
        let label = match (preferred, selected) {
            (None, _) => "Follow the game's display (automatic)",
            (Some(_), Some(monitor)) => monitor.label.as_str(),
            (Some(_), None) => "Saved monitor unavailable, choose a display",
        };
        ui.add_enabled_ui(!v.screen_share.active && !v.screen_share.pending, |ui| {
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("capture_monitor")
                    .width(ui.available_width().min(390.))
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                preferred.is_none(),
                                "Follow the game's display (automatic)",
                            )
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
                if ui.add(action(ui, "Refresh monitors")).clicked() {
                    self.send(Command::RefreshMonitors);
                }
            });
        });
        let detail = if v.screen_share.active || v.screen_share.pending {
            "Your shared source controls the music. Stop sharing to use automatic monitor selection, or choose another source below."
        } else if cfg!(target_os = "linux") {
            "Automatic follows the active game's display. A selected monitor limits capture to that display. For native Wayland, choose the source with the screen-sharing picker below."
        } else {
            "Automatic follows the game's window across displays. Choose a specific monitor to keep capture on that display."
        };
        ui.label(RichText::new(detail).size(14.).color(p.navy));
        if !v.screen_share.active && !v.screen_share.pending {
            ui.add_space(8.);
            ui.label(RichText::new("Window to follow").strong());
            ui.horizontal_wrapped(|ui| {
                if ui.add(action(ui, "Find open windows")).clicked() {
                    self.send(Command::RefreshSources);
                }
                if v.following_pin && ui.add(action(ui, "Follow foreground again")).clicked() {
                    self.send(Command::FollowForeground);
                }
            });
            if v.following_pin {
                ui.label(v.pinned_source.as_deref().unwrap_or(
                    "The selected source is no longer available. Choose a new window or follow the foreground.",
                ));
            }
            if !v.source_choices.is_empty() {
                ComboBox::from_id_salt("pinned_window_choice")
                    .width(ui.available_width().min(420.))
                    .selected_text("Choose a window to keep following")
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
            ui.label(RichText::new("A selected window stays in context while you use another app. New readings require it to be visible. Automatic display selection follows the window when it moves. Choosing a fixed monitor clears the window selection.").size(13.).color(p.navy));
        }
    }

    #[cfg(any(target_os = "linux", test))]
    fn screen_sharing(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        use crate::profile::GameGenre;
        ui.add_space(8.);
        ui.separator();
        ui.add_space(4.);
        ui.label(
            RichText::new("Share a game window or screen")
                .strong()
                .size(19.),
        );
        ui.label(RichText::new("Use your desktop sharing picker for Wayland games. The selected source stays active until you stop sharing, even when you switch apps.").size(14.).color(p.navy));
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
                        action(ui, "Reconnect previous source"),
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
                ui.spinner();
            }
        });
        if !v.screen_share.message.is_empty() {
            ui.label(
                RichText::new(&v.screen_share.message)
                    .size(14.)
                    .color(p.navy),
            );
        }
        let mut reconnect = v.db.screen_share_on_play;
        if ui
            .checkbox(
                &mut reconnect,
                "Reconnect my previous source when I press Play",
            )
            .changed()
        {
            self.send(Command::ScreenShareOnPlay(reconnect));
        }
        ui.label(
            RichText::new(
                "Your desktop may ask you to choose again. Images are analyzed on this computer.",
            )
            .size(14.)
            .color(p.navy),
        );
        let current =
            v.db.profiles
                .get("desktop-portal")
                .map_or(GameGenre::Auto, |settings| settings.profile.genre);
        let mut genre = current;
        ui.horizontal(|ui| {
            ui.label("Shared game type");
            ComboBox::from_id_salt("shared_game_type")
                .selected_text(genre.label())
                .show_ui(ui, |ui| {
                    for item in GameGenre::ALL {
                        ui.selectable_value(&mut genre, item, item.label());
                    }
                });
        });
        if genre != current {
            self.send(Command::GameGenre("desktop-portal".into(), genre));
        }
        ui.label(RichText::new("Choose the game type if the shared window does not provide enough information. This explicit source overrides the automatic game list.").size(14.).color(p.navy));
    }

    fn selected_games(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let manual_targets = normalize_targets(&v.db.game);
        let (instructions, placeholder, browse) = if cfg!(windows) {
            (
                "Scanned games are included. Add more .exe files or enter process names separated by commas.",
                "Game.exe, Racing.exe",
                "Browse .exe files",
            )
        } else {
            (
                "Scanned games are included. Add more executables or enter process names separated by commas.",
                "game-client, Racing.exe",
                "Browse executables",
            )
        };
        ui.label(caption(ui, "Manually added games"));
        ui.label(instructions);
        ui.horizontal(|ui| {
            let response = ui.add_sized(
                [ui.available_width() - 222., 32.],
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
            if cfg!(any(windows, target_os = "linux")) && ui.add(action(ui, browse)).clicked() {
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
                if ui
                    .add(action(ui, &format!("{name}   ×")))
                    .on_hover_text("Remove this manual entry")
                    .clicked()
                {
                    let mut remaining = manual_targets.clone();
                    remaining.retain(|n| n != name);
                    self.send(Command::Target(TargetMode::Selected, remaining));
                }
            }
        });
        ui.label(
            RichText::new("Manage scanned games in Installed games below.")
                .size(13.)
                .color(p.navy),
        );
        if manual_targets.is_empty()
            && !v
                .db
                .detected_games
                .iter()
                .any(|game| !v.db.excluded_games.contains(&game.id))
        {
            ui.label(
                RichText::new("Scan installed games or add an executable to begin.")
                    .size(14.)
                    .color(p.accent_text),
            );
        }
    }

    fn folders(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Personal music").size(20.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(!v.scanning, primary(ui, "+  Link folders"))
                    .clicked()
                {
                    #[cfg(any(windows, target_os = "linux"))]
                    if let Some(paths) = rfd::FileDialog::new().pick_folders() {
                        self.scan(paths);
                    }
                    #[cfg(not(any(windows, target_os = "linux")))]
                    {
                        self.dialog = Some(Dialog::Add);
                    }
                }
                let has_paths = !v.db.folders.is_empty() || !v.db.singles.is_empty();
                if ui
                    .add_enabled(has_paths && !v.scanning, action(ui, "Rescan"))
                    .clicked()
                {
                    self.send(Command::Library(LibraryAction::Refresh));
                }
            });
        });
        ui.label(
            RichText::new(
                "Choose music you own or have permission to play and mix. Subfolders are included.",
            )
            .size(14.)
            .color(p.navy),
        );
        if v.db.mode == SourceMode::YouTube {
            ui.label(
                RichText::new("Switch the source to Personal or Both to include these songs.")
                    .color(p.accent_text),
            );
        }
        ui.add_space(4.);
        ui.separator();
        let scroll = ScrollArea::vertical().id_salt("roots");
        scroll.show(ui, |ui| self.linked_folders(ui, v));
    }

    fn linked_folders(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        if v.db.folders.is_empty() {
            ui.label("Drop a folder here or select Link folders to get started.");
        }
        for root in &v.db.folders {
            let offline = v.unavailable_paths.iter().any(|path| path == root);
            let fill = if offline { p.warning_bg } else { p.surface };
            Frame::new()
                .fill(fill)
                .corner_radius(5)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 114.).max(100.);
                        ui.allocate_ui_with_layout(
                            vec2(width, 46.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                ui.spacing_mut().item_spacing.y = 3.;
                                let path = root.to_string_lossy();
                                let display = root
                                    .file_name()
                                    .and_then(|name| name.to_str())
                                    .unwrap_or(&path);
                                let title = if offline {
                                    format!("{display}  ·  Unavailable")
                                } else {
                                    display.to_owned()
                                };
                                line(ui, RichText::new(title).size(17.).color(p.text).strong());
                                ui.add(
                                    Label::new(
                                        RichText::new(path.as_ref()).size(14.).color(p.navy),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(path.as_ref());
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(!v.scanning, action(ui, "Unlink"))
                                .on_hover_text(
                                    "Remove the folder from Bardwidth and keep the files on disk",
                                )
                                .clicked()
                            {
                                self.send(Command::Library(LibraryAction::Unlink(root.clone())));
                            }
                        });
                    });
                });
        }
        ui.add_space(8.);
        ui.label(RichText::new("Bardwidth checks linked folders at startup. Use Rescan to pick up new songs during a session. Unlinking keeps the files on disk.").size(14.).color(p.navy));
        ui.add_space(4.);
        ui.label(RichText::new("Song energy").size(17.).strong());
        ui.label("Mood, tempo and genre tags set each song’s energy. Use More > Edit song details to adjust it.");
    }

    fn filters(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ScrollArea::vertical().show(ui, |ui| {
            self.music_filters(ui, v);
            if !v.filter_explanation.is_empty() {
                ui.colored_label(p.error, &v.filter_explanation);
            }
            CollapsingHeader::new("Why songs are excluded").default_open(v.db.visible.is_empty()).show(ui, |ui| {
                ui.label(RichText::new("Each stored song is counted once under the first filter that excludes it. Search results may add more eligible songs.").size(13.).color(p.navy));
                Grid::new("filter_counts").num_columns(2).spacing([20., 4.]).show(ui, |ui| {
                    for (reason, count) in v.filter_counts.iter() {
                        ui.label(reason); ui.label(count.to_string()); ui.end_row();
                    }
                });
            });
            ui.add_space(8.);
            ui.separator();
            ui.label(RichText::new("Excluded genres").size(19.).strong());
            ui.label(
                RichText::new("Block any genre tag. Use commas to enter several at once.")
                    .color(p.navy)
                    .size(14.),
            );
            ui.horizontal(|ui| {
                let field = ui.add_sized(
                    [ui.available_width() - 100., 32.],
                    TextEdit::singleline(&mut self.block)
                        .font(TextStyle::Body)
                        .hint_text("Genre names"),
                );
                if (ui.add(primary(ui, "Exclude")).clicked()
                    || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
                    && !self.block.trim().is_empty()
                {
                    let value = std::mem::take(&mut self.block);
                    self.send(Command::Block(value, true));
                }
            });
            ui.horizontal_wrapped(|ui| {
                for label in &v.db.genres {
                    if ui
                        .add(action(ui, &format!("{label}   ×")))
                        .on_hover_text("Allow this genre")
                        .clicked()
                    {
                        self.send(Command::Block(label.clone(), false));
                    }
                }
            });
            ui.add_space(8.);
            ui.separator();
            ui.label(
                RichText::new(format!("Disliked songs  {}", v.db.disliked.len()))
                    .size(19.)
                    .strong(),
            );
            if v.db.disliked.is_empty() {
                ui.label("Disliked songs stay out of the library and queue until restored.");
            }
            for id in &v.db.disliked {
                let label = v.db.disliked_track(id).map_or_else(
                    || "Unavailable track".to_owned(),
                    |song| format!("{}  ·  {}", song.title, subtitle(song)),
                );
                ui.horizontal(|ui| {
                    if ui.add(action(ui, "Restore")).clicked() {
                        self.send(Command::Dislike(id.clone(), false));
                    }
                    line(ui, RichText::new(label));
                });
            }
            if !v.db.genres.is_empty() {
                ui.separator();
                ui.label(RichText::new("Hidden by genre").strong());
                for song in v.db.songs.iter().filter(|s| {
                    !v.db.is_disliked(s) && genres(&s.genre).any(|g| v.db.genres.contains(&g))
                }) {
                    ui.horizontal(|ui| {
                        if ui.add(action(ui, "Edit tags")).clicked() {
                            self.dialog = Some(Dialog::Edit(song.clone()));
                        }
                        line(
                            ui,
                            RichText::new(format!("{}  ·  {}", song.title, song.genre)),
                        );
                    });
                }
            }
        });
    }

    fn music_filters(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.label(RichText::new("Playback filters").size(19.).strong());
        ui.horizontal_wrapped(|ui| {
            let mut liked_only = v.db.liked_only;
            if ui.checkbox(&mut liked_only, "Liked only").changed() {
                self.send(Command::LikedOnly(liked_only));
            }
            let mut surprise = v.db.surprise_me;
            if ui
                .checkbox(&mut surprise, "Surprise me")
                .on_hover_text("Temporarily play across all music categories")
                .changed()
            {
                self.send(Command::SurpriseMe(surprise));
            }
        });
        let mut categories = v.db.music_categories.clone();
        ui.add_space(4.);
        ui.label(caption(ui, "Music categories"));
        ui.add_enabled_ui(!v.db.surprise_me, |ui| {
            ui.horizontal_wrapped(|ui| {
                for &category in MusicCategory::ALL.iter() {
                    let mut selected = categories.contains(&category);
                    if ui.checkbox(&mut selected, category.label()).changed() {
                        if selected {
                            categories.insert(category);
                        } else {
                            categories.remove(&category);
                        }
                    }
                }
            });
        });
        if categories != v.db.music_categories {
            self.send(Command::SetMusicCategories(categories));
        }
        if v.db.surprise_me {
            ui.label("Surprise me is using all categories.");
        } else if v.db.music_categories.is_empty() {
            ui.label("All categories are eligible.");
        }
        ui.add_space(8.);
        let mut stream_safe = v.db.stream_safe;
        if ui
            .checkbox(&mut stream_safe, "Streaming-safe music")
            .on_hover_text("Reviewed creator-use permissions can require attribution. Automated composition claims can still occur.")
            .changed()
        {
            self.send(Command::StreamSafe(stream_safe));
        }
        ui.label(
            RichText::new("Use music with verified creator permission for streaming. Check and include the displayed credit.")
                .size(14.)
                .color(p.navy),
        );
        let mut game_music_only = v.db.youtube_game_music_only;
        if ui
            .checkbox(&mut game_music_only, "Only video game music from YouTube")
            .changed()
        {
            self.send(Command::YouTubeGameMusicOnly(game_music_only));
        }
        ui.label(
            RichText::new(
                "This applies to YouTube songs. Personal music keeps its other playback filters.",
            )
            .size(14.)
            .color(p.navy),
        );
    }

    fn player(&mut self, ctx: &Context, v: &View) {
        let p = appearance::current(ctx);
        if v.current != self.last_id {
            self.last_id = v.current.clone();
            self.seek = None;
        }
        TopBottomPanel::bottom("player")
            .frame(
                Frame::new()
                    .fill(p.header_surface)
                    .inner_margin(Margin::symmetric(24, 16)),
            )
            .show(ctx, |ui| {
                let active = v.track();
                ui.horizontal(|ui| {
                    ui.set_height(66.);
                    let mut width = (ui.available_width() * 0.27).max(200.);
                    if let Some(track) = active {
                        self.thumbnail(ui, track, 52., false);
                        width -= if track.video_id().is_some() {
                            101.
                        } else {
                            60.
                        };
                    }
                    ui.allocate_ui_with_layout(
                        vec2(width, 60.),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 3.;
                            let state = if v.playback_response.paused() {
                                "AUTOMATICALLY PAUSED"
                            } else if v.preparing_local.is_some() {
                                "PREPARING AUDIO"
                            } else if !v.retry_message.is_empty() {
                                "WAITING TO RETRY"
                            } else if v.loading.is_some() && v.youtube_setup {
                                "PREPARING YOUTUBE"
                            } else if v.loading.is_some() {
                                "BUFFERING YOUTUBE"
                            } else if v.away_paused {
                                "PAUSED ON ALT+TAB"
                            } else if v.paused {
                                "PAUSED"
                            } else if active.is_some() {
                                "NOW PLAYING"
                            } else if !v.playback_error.is_empty() && !v.discovering {
                                "PLAYBACK NEEDS ATTENTION"
                            } else {
                                "PLAYER"
                            };
                            ui.label(
                                RichText::new(state)
                                    .color(p.header_muted)
                                    .size(11.)
                                    .strong(),
                            );
                            line(
                                ui,
                                RichText::new(active.map_or_else(
                                    || {
                                        v.preparing_local
                                            .as_deref()
                                            .or(v.loading.as_deref())
                                            .unwrap_or(if !v.retry_message.is_empty() {
                                                &v.retry_message
                                            } else if v.discovering {
                                                "Finding music…"
                                            } else if !v.playback_error.is_empty() {
                                                "Could not start playback"
                                            } else {
                                                "Ready to play"
                                            })
                                    },
                                    |song| song.title.as_str(),
                                ))
                                .size(18.)
                                .strong()
                                .color(p.header_text),
                            );
                            if let Some(s) = active {
                                line(
                                    ui,
                                    RichText::new(subtitle(s)).color(p.header_muted).size(13.),
                                );
                            } else if v.loading.is_none()
                                && !v.discovering
                                && !v.playback_error.is_empty()
                            {
                                line(
                                    ui,
                                    RichText::new(&v.playback_error)
                                        .color(p.header_muted)
                                        .size(13.),
                                );
                            }
                        },
                    );
                    {
                        let cancel_search = v.current.is_none()
                            && !v.playback_response.paused()
                            && (v.discovering || v.loading.is_some() || v.pending_playback);
                        let symbol = if cancel_search {
                            Glyph::Cancel
                        } else if (active.is_some() || !v.retry_message.is_empty())
                            && !v.paused
                            && !v.away_paused
                            && !v.playback_response.paused()
                        {
                            Glyph::Pause
                        } else {
                            Glyph::Play
                        };
                        if transport(ui, symbol, 44., true)
                            .on_hover_text(if cancel_search {
                                "Cancel loading"
                            } else if !v.playback_error.is_empty() {
                                "Try playing again"
                            } else if v.current.is_none() {
                                "Start fresh music for the current context"
                            } else {
                                "Play or pause"
                            })
                            .clicked()
                        {
                            self.send(if cancel_search {
                                Command::Stop
                            } else {
                                Command::Toggle
                            });
                        }
                        if transport(ui, Glyph::Next, 36., true)
                            .on_hover_text("Skip")
                            .clicked()
                        {
                            self.send(Command::Next);
                        }
                        if transport(ui, Glyph::Stop, 28., true)
                            .on_hover_text("Stop playback")
                            .clicked()
                        {
                            self.send(Command::Stop);
                        }
                        ui.add_space(8.);
                        let available = (ui.available_width() - 276.).max(100.);
                        ui.allocate_ui_with_layout(
                            vec2(available, 58.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 1.;
                                ui.spacing_mut().slider_width = available;
                                ui.visuals_mut().widgets.inactive.bg_fill = p.header_muted;
                                let mut pos = self.seek.unwrap_or(v.elapsed);
                                let seek = ui.add_enabled(
                                    v.length > 0. && v.seekable,
                                    Slider::new(&mut pos, 0.0..=v.length.max(1.))
                                        .show_value(false)
                                        .trailing_fill(true),
                                );
                                if seek.changed() {
                                    self.seek = Some(pos);
                                }
                                if (seek.drag_stopped() || (!seek.dragged() && seek.changed()))
                                    && let Some(secs) = self.seek.take()
                                {
                                    self.send(Command::Seek(secs));
                                }
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(time(pos)).size(12.).color(p.header_muted),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(time(v.length))
                                                .size(12.)
                                                .color(p.header_muted),
                                        );
                                    });
                                });
                            },
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(song) = active
                            && let Some(command) = song_reactions(ui, song, &v.db)
                        {
                            self.send(command);
                        }
                        {
                            let mut vol = v.db.volume;
                            ui.spacing_mut().slider_width = 96.;
                            ui.visuals_mut().widgets.inactive.bg_fill = p.header_muted;
                            if ui
                                .add(
                                    Slider::new(&mut vol, 0.0..=1.)
                                        .show_value(false)
                                        .trailing_fill(true),
                                )
                                .on_hover_text("Volume")
                                .changed()
                            {
                                self.send(Command::Volume(vol));
                            }
                            ui.label(
                                RichText::new(format!("{:.0}%", vol * 100.))
                                    .color(p.header_text)
                                    .size(13.),
                            );
                        }
                    });
                });
                if !v.playback_response.label().is_empty() {
                    line(
                        ui,
                        RichText::new(v.playback_response.label())
                            .color(p.header_accent_text)
                            .size(13.),
                    );
                }
                if v.can_replay_recent
                    && active.is_none()
                    && ui.add(action(ui, "Replay least recent song")).clicked()
                {
                    self.send(Command::ReplayRecent);
                }
                if active.is_some() {
                    selection_reason(ui, &v.current_selection_reason, p.header_accent_text);
                    if !v.stream_credit.trim().is_empty() {
                        ui.horizontal(|ui| {
                            let width = (ui.available_width() - 116.).max(100.);
                            ui.allocate_ui_with_layout(
                                vec2(width, 28.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(width);
                                    compact_text(
                                        ui,
                                        &format!("Stream credit  ·  {}", v.stream_credit),
                                        p.header_muted,
                                        2,
                                    );
                                },
                            );
                            if ui
                                .add(action(ui, "Copy credit"))
                                .on_hover_text("Copy the full streaming credit")
                                .clicked()
                            {
                                ui.ctx().copy_text(v.stream_credit.clone());
                            }
                        });
                    }
                }
            });
    }

    fn dialogs(&mut self, ctx: &Context) {
        let p = appearance::current(ctx);
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let title = match dialog {
            Dialog::Add => "Add local music",
            Dialog::Link { .. } => "Add a YouTube Music link",
            Dialog::Playlist { .. } => "Import a YouTube playlist",
            Dialog::Edit(_) => "Edit song",
        };
        let mut open = true;
        let mut done = false;
        let window = Window::new(title)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(420.)
            .resizable(false)
            .collapsible(false)
            .open(&mut open);
        window.show(ctx, |ui| {
            ui.set_width(420.);
            ui.visuals_mut().extreme_bg_color = p.subtle;
            ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1_f32, p.muted);
            ui.add_space(4.);
            done = match &mut dialog {
                Dialog::Add => self.choose_music(ui),
                Dialog::Link {
                    url,
                    track,
                    invalid,
                } => self.add_link(ui, url, track, invalid),
                Dialog::Playlist {
                    url,
                    placement,
                    invalid,
                } => {
                    field(ui, "YouTube playlist link", url);
                    ui.add_space(4.);
                    ui.radio_value(placement, PlaylistPlacement::Next, "Play playlist next");
                    ui.label(
                        RichText::new("Play its songs in order after the current track.")
                            .color(p.navy)
                            .size(13.),
                    );
                    ui.radio_value(placement, PlaylistPlacement::Adaptive, "Mix by situation");
                    ui.label(
                        RichText::new("Add its songs to adaptive playback.")
                            .color(p.navy)
                            .size(13.),
                    );
                    ui.add_space(4.);
                    if *invalid {
                        ui.colored_label(p.error, "Paste a valid YouTube playlist link.");
                    }
                    let submit = ui.add(primary(ui, "Import playlist")).clicked();
                    if submit && let Some(id) = crate::youtube_playlist::playlist_id(url) {
                        self.send(Command::ImportPlaylist(url.trim().to_owned(), *placement));
                        self.playlist.choose(&id);
                        self.tab = if *placement == PlaylistPlacement::Next {
                            Tab::Queue
                        } else {
                            Tab::Playlists
                        };
                        true
                    } else {
                        *invalid |= submit;
                        false
                    }
                }
                Dialog::Edit(track) => {
                    line(ui, RichText::new(&track.title).size(18.).strong());
                    if !track.path.as_os_str().is_empty() {
                        line(
                            ui,
                            RichText::new(track.path.to_string_lossy())
                                .size(13.)
                                .color(p.navy),
                        );
                    }
                    tags(ui, track);
                    let save = ui.add(primary(ui, "Save changes")).clicked();
                    if save {
                        self.send(Command::Edit(
                            track.id.clone(),
                            track.genre.trim().into(),
                            track.energy,
                            track.bpm,
                            track.mood_override,
                        ));
                    }
                    save
                }
            };
        });
        if open && !done && !ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.dialog = Some(dialog);
        } else {
            self.draft = None;
        }
    }

    fn choose_music(&mut self, ui: &mut Ui) -> bool {
        let p = appearance::palette(ui);
        ui.label("Choose music you own or have permission to play and mix. Files stay on your PC.");
        ui.label(
            RichText::new("MP3, FLAC, WAV, Ogg Vorbis, M4A and AAC")
                .size(13.)
                .color(p.navy),
        );
        ui.add_space(8.);
        if let Some(paths) = self.draft.as_ref() {
            if ui
                .add(primary(
                    ui,
                    &format!("Import {} dropped items", paths.len()),
                ))
                .clicked()
            {
                let paths = self.draft.take().unwrap_or_default();
                self.scan(paths);
                return true;
            }
            return false;
        }
        #[cfg(any(windows, target_os = "linux"))]
        {
            let selection = ui
                .horizontal(|ui| {
                    if ui.add(primary(ui, "Choose files")).clicked() {
                        return rfd::FileDialog::new()
                            .add_filter(
                                "Audio",
                                &["mp3", "flac", "wav", "ogg", "oga", "m4a", "aac"],
                            )
                            .pick_files();
                    }
                    if ui.add(action(ui, "Link folders")).clicked() {
                        return rfd::FileDialog::new().pick_folders();
                    }
                    None
                })
                .inner;
            if let Some(paths) = selection {
                self.scan(paths);
                return true;
            }
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        ui.label("Drag files or a folder onto the window to import.");
        false
    }
    fn add_link(
        &mut self,
        ui: &mut Ui,
        url: &mut String,
        track: &mut Track,
        invalid: &mut bool,
    ) -> bool {
        let p = appearance::palette(ui);
        ui.label("Paste a song link to play in Bardwidth. First playback prepares YouTube automatically.");
        field(ui, "Song URL", url);
        field(ui, "Title", &mut track.title);
        field(ui, "Artist", &mut track.artist);
        tags(ui, track);
        if *invalid {
            ui.colored_label(p.error, "Enter a title and a valid YouTube song link.");
        }
        if !ui.add(primary(ui, "Save link")).clicked() {
            return false;
        }
        let Some(mut link) =
            Track::from_link(url, &track.title, &track.artist, &track.genre, track.energy)
        else {
            *invalid = true;
            return false;
        };
        link.bpm = track.bpm;
        link.mood_override = track.mood_override;
        link.bpm_override = track.bpm.is_some();
        self.send(Command::Import(ScanResult {
            tracks: vec![link],
            skipped: 0,
        }));
        self.search = Search::default();
        self.tab = Tab::Library;
        true
    }

    fn paint(&mut self, ctx: &Context, v: &View) {
        if self.appearance_pending == Some(v.db.appearance) {
            self.appearance_pending = None;
        }
        let p = appearance::apply(ctx, self.appearance_pending.unwrap_or(v.db.appearance));
        if v.db.mode == SourceMode::Personal {
            self.covers.stop_video_requests();
        }
        if !Arc::ptr_eq(&self.last_scan, &v.unavailable_paths) {
            self.covers.clear_files();
            self.last_scan = v.unavailable_paths.clone();
        }
        if !v.scanning {
            let paths = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>()
            });
            if !paths.is_empty() {
                self.draft = Some(paths);
                self.dialog = Some(Dialog::Add);
            }
        }
        self.header(ctx, v);
        self.player(ctx, v);
        self.sidebar(ctx, v);
        CentralPanel::default()
            .frame(Frame::new().fill(p.canvas).inner_margin(20))
            .show(ctx, |ui| self.tabs(ui, v));
        self.dialogs(ctx);
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        #[cfg(any(windows, target_os = "linux", test))]
        self.updates.poll(ctx);
        let view = self.engine.view.lock().unwrap().clone();
        self.paint(ctx, &view);
        #[cfg(any(windows, target_os = "linux"))]
        if !self.startup_confirmed {
            // Glow reports frame time only after painting and a successful buffer swap.
            // A repeated egui layout pass alone cannot confirm replacement startup.
            if _frame.info().cpu_usage.is_some() {
                self.startup_confirmed = true;
                if let Err(error) = crate::update::confirm_startup() {
                    self.updates.status = crate::update::Status::Error(error);
                }
            } else {
                ctx.request_repaint();
            }
        }
        if (view.db.adaptive || (view.current.is_some() && !view.paused))
            && !ctx.input(|i| i.viewport().minimized == Some(true))
        {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

fn field(ui: &mut Ui, label: &str, value: &mut String) {
    ui.label(caption(ui, label));
    ui.add_sized(
        [ui.available_width(), 30.],
        TextEdit::singleline(value).font(TextStyle::Body),
    );
}
fn tags(ui: &mut Ui, track: &mut Track) {
    field(ui, "Genres, separated by commas", &mut track.genre);
    ui.horizontal(|ui| {
        ui.label(caption(ui, "Tempo"));
        if let Some(bpm) = &mut track.bpm {
            ui.add(
                DragValue::new(bpm)
                    .speed(0.5)
                    .range(1.0..=999.0)
                    .max_decimals(2)
                    .suffix(" BPM"),
            );
            if ui.add(action(ui, "Clear")).clicked() {
                track.bpm = None;
            }
        } else if ui.add(action(ui, "Add BPM")).clicked() {
            track.bpm = Some(120.0);
        }
    });
    ui.label(caption(ui, "Energy"));
    ui.horizontal(|ui| {
        for (i, &name) in ENERGY.iter().enumerate() {
            let b = if i == track.energy as usize {
                primary(ui, name)
            } else {
                action(ui, name)
            };
            if ui.add(b).clicked() {
                track.energy = i as u8;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(caption(ui, "Mood"));
        let mut chosen = track.mood_override;
        ComboBox::from_id_salt("song_mood")
            .selected_text(chosen.map_or("Use song tags", Mood::label))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen, None, "Use song tags");
                for mood in Mood::ALL {
                    ui.selectable_value(&mut chosen, Some(mood), mood.label());
                }
            });
        track.mood_override = chosen;
    });
    ui.add_space(8.);
}
fn details(song: &Track) -> String {
    let tempo = song
        .bpm
        .map_or_else(|| "BPM unknown".to_owned(), |bpm| format!("{bpm} BPM"));
    let genre = if song.genre.is_empty() {
        "Untagged"
    } else {
        &song.genre
    };
    format!("{tempo}  ·  {genre}")
}

fn credit(song: &Track) -> String {
    if song.video_id().is_some() {
        return if song.artist.is_empty() {
            "YouTube Music".to_owned()
        } else {
            format!("YouTube Music  ·  {}", song.artist)
        };
    }
    if song.album.is_empty() {
        return subtitle(song);
    }
    if song.artist.is_empty() {
        return song.album.clone();
    }
    format!("{}  ·  {}", song.artist, song.album)
}

fn subtitle(song: &Track) -> String {
    let mut parts = Vec::with_capacity(3);
    if !song.artist.is_empty() {
        parts.push(song.artist.as_str());
    }
    if !song.genre.is_empty() {
        parts.push(song.genre.as_str());
    }
    if song.id.starts_with("yt:") {
        parts.push("YouTube Music");
    }
    if parts.is_empty() {
        parts.push("Local file");
    }
    parts.join("  ·  ")
}

#[derive(Copy, Clone)]
enum Glyph {
    Play,
    Pause,
    Cancel,
    Next,
    Stop,
}

fn song_reactions(ui: &mut Ui, song: &Track, db: &Catalog) -> Option<Command> {
    let liked = db.is_liked(song);
    let disliked = db.is_disliked(song);
    let order = if ui.layout().prefer_right_to_left() {
        [false, true]
    } else {
        [true, false]
    };
    let mut command = None;
    for up in order {
        if reaction(ui, up, if up { liked } else { disliked }).clicked() {
            command = Some(if up {
                Command::Like(song.id.clone(), !liked)
            } else {
                Command::Dislike(song.id.clone(), !disliked)
            });
        }
    }
    command
}

fn reaction(ui: &mut Ui, up: bool, selected: bool) -> Response {
    let p = appearance::palette(ui);
    let label = match (up, selected) {
        (true, false) => "Like this song",
        (true, true) => "Remove like",
        (false, false) => "Dislike this song",
        (false, true) => "Remove dislike",
    };
    let response = ui.add_sized(
        [36., 32.],
        Button::new("")
            .fill(if selected { p.accent } else { p.header })
            .stroke(Stroke::new(
                1_f32,
                if selected { p.on_accent } else { p.muted },
            )),
    );
    response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, label));
    let center = response.rect.center();
    let direction = if up { 1_f32 } else { -1_f32 };
    let point = |(x, y): (f32, f32)| center + vec2(x, direction * y);
    let outline = [
        (-4., -2.),
        (-1., -8.),
        (1., -8.),
        (2., -6.),
        (1., -2.),
        (7., -2.),
        (9., 0.),
        (7., 7.),
        (5., 8.),
        (-4., 8.),
        (-4., -2.),
        (-8., -2.),
        (-8., 8.),
        (-4., 8.),
    ];
    ui.painter().add(Shape::line(
        outline.into_iter().map(point).collect(),
        Stroke::new(1.5_f32, if selected { p.on_accent } else { p.header_text }),
    ));
    response
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn transport(ui: &mut Ui, glyph: Glyph, size: f32, dark: bool) -> Response {
    let p = appearance::palette(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let c = rect.center();
    let r = size * 0.5;
    let paint = ui.painter();
    let primary = matches!(glyph, Glyph::Play | Glyph::Pause | Glyph::Cancel);
    let hovered = response.hovered();
    let ink = if (dark && primary) || (!primary && hovered) {
        p.on_accent
    } else if dark {
        p.header_text
    } else {
        p.accent_text
    };
    if primary {
        let bg = match (dark, hovered) {
            (true, true) => p.hover,
            (true, false) => p.accent,
            (false, true) => p.subtle,
            (false, false) => p.pale,
        };
        paint.circle_filled(c, r, bg);
        if dark {
            paint.circle_stroke(c, r - 0.5, Stroke::new(1_f32, p.header_accent_text));
        }
    } else if hovered {
        paint.circle_filled(c, r, p.accent);
    }
    match glyph {
        Glyph::Play | Glyph::Next => {
            let dx = if primary { 0. } else { -0.13 * r };
            let center = c + vec2(dx, 0.);
            paint.add(Shape::convex_polygon(
                vec![
                    center + vec2(-0.26, -0.43) * r,
                    center + vec2(0.46, 0.) * r,
                    center + vec2(-0.26, 0.43) * r,
                ],
                ink,
                Stroke::NONE,
            ));
            if !primary {
                paint.rect_filled(
                    Rect::from_center_size(c + vec2(0.43 * r, 0.), vec2(0.14 * r, 0.85 * r)),
                    1,
                    ink,
                );
            }
        }
        Glyph::Pause => {
            for d in [-0.2, 0.2] {
                paint.rect_filled(
                    Rect::from_center_size(c + vec2(d * r, 0.), vec2(r * 0.23, r * 0.78)),
                    1,
                    ink,
                );
            }
        }
        Glyph::Cancel => {
            for direction in [-1., 1.] {
                let offset = vec2(1., direction) * (r * 0.36);
                paint.line_segment([c - offset, c + offset], Stroke::new(2_f32, ink));
            }
        }
        Glyph::Stop => {
            paint.rect_filled(Rect::from_center_size(c, Vec2::splat(0.8 * r)), 1, ink);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/ui_screenshots/mod.rs"]
mod screenshots;
