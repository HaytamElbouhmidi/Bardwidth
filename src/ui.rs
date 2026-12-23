//! Bardwidth v0.22.0 | Clear navigation, one search, focused playback and optional motion.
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
    window_size::WindowSize,
};
use eframe::egui::{self, *};
use std::{collections::HashSet, path::PathBuf, sync::Arc, time::Duration};

mod choices;
mod find;
mod fonts;
mod keys;
mod navigation;
mod player;
mod settings;
mod toasts;
mod widgets;
pub(crate) use widgets::{bold, page, switch};

#[cfg(all(test, target_os = "linux"))]
mod navigation_tests;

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

fn style(ctx: &Context) {
    fonts::install(ctx);
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = vec2(8., 8.);
            s.spacing.button_padding = vec2(12., 8.);
            s.spacing.interact_size.y = 32.;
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
    Button::new(widgets::bold(text, 14.).color(p.on_accent))
        .fill(p.accent)
        .stroke(Stroke::new(1_f32, p.accent))
        .corner_radius(5)
}
fn action<'a>(ui: &Ui, text: &'a str) -> Button<'a> {
    let p = appearance::palette(ui);
    Button::new(RichText::new(text).color(p.text))
        .fill(p.surface)
        .stroke(Stroke::new(1_f32, p.rule))
        .corner_radius(5)
}
/// The quietest action. It reads as a link and has no box at rest.
fn tertiary<'a>(ui: &Ui, text: &'a str) -> Button<'a> {
    let p = appearance::palette(ui);
    Button::new(RichText::new(text).color(p.accent_text))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(5)
}
fn caption(ui: &Ui, text: &str) -> RichText {
    widgets::bold(text, 12.).color(appearance::palette(ui).muted)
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
fn time(secs: f32) -> String {
    let s = secs as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn capture_attention(ui: &mut Ui, v: &View) {
    use crate::game::{CaptureIssue, CaptureMode};
    if !v.db.adaptive {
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
        ui.label(
            RichText::new(v.capture_status.label())
                .size(13.)
                .color(p.warning),
        )
        .on_hover_text(v.capture_status.detail());
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Default)]
enum Tab {
    #[default]
    NowPlaying,
    Library,
    Playlists,
    Queue,
    History,
    Find,
    Filters,
    Folders,
    Games,
    Profiles,
    Settings,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Default)]
enum SettingsSection {
    #[default]
    Appearance,
    Audio,
    Support,
    Updates,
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
    Shortcuts,
}

/// Which saved songs the library lists.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Show {
    #[default]
    All,
    Liked,
    Files,
    YouTube,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Sort {
    #[default]
    Title,
    Artist,
    Energy,
    Tempo,
    Length,
}

impl Sort {
    const ALL: [Self; 5] = [
        Self::Title,
        Self::Artist,
        Self::Energy,
        Self::Tempo,
        Self::Length,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Artist => "Artist",
            Self::Energy => "Energy",
            Self::Tempo => "Tempo",
            Self::Length => "Length",
        }
    }
}

#[derive(Default)]
struct Search {
    text: String,
    show: Show,
    sort: Sort,
    matches: Vec<usize>,
    source: Option<Arc<Vec<usize>>>,
}

/// Interface state that is never saved.
#[derive(Default)]
struct Interface {
    typefaces: fonts::Typefaces,
    facts: Option<((usize, String), crate::catalog::Facts)>,
    spectrum: crate::spectrum::Spectrum,
    display_visible: bool,
    display_time: f64,
    muted: Option<f32>,
    toasts: Vec<toasts::Toast>,
    toast_count: u64,
    notice: Option<(String, f64)>,
    finder: find::Finder,
    word: String,
    more_languages: bool,
    show_languages: bool,
    shortcuts: Vec<keys::Shortcut>,
    window: WindowSize,
    /// Marks screenshots that use sample data.
    #[cfg(test)]
    sample: bool,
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
                let shown = match self.show {
                    Show::All => true,
                    Show::Liked => db.is_liked(t),
                    Show::Files => t.video_id().is_none(),
                    Show::YouTube => t.video_id().is_some(),
                };
                shown
                    && (term.is_empty()
                        || [&t.artist, &t.title, &t.album, &t.genre]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&term)))
            })
            .collect();
        let songs = &db.songs;
        match self.sort {
            // The catalog already keeps songs in title order.
            Sort::Title => {}
            Sort::Artist => self
                .matches
                .sort_by_cached_key(|&i| songs[i].artist.to_lowercase()),
            Sort::Energy => self.matches.sort_by_key(|&i| songs[i].energy),
            // Songs without a value go last instead of pretending to be zero.
            Sort::Tempo => self.matches.sort_by(|&a, &b| {
                let tempo = |i: usize| songs[i].bpm.unwrap_or(f32::INFINITY);
                tempo(a).total_cmp(&tempo(b))
            }),
            Sort::Length => self.matches.sort_by(|&a, &b| {
                let length = |i: usize| {
                    let seconds = songs[i].duration_secs;
                    if seconds > 0. { seconds } else { f32::INFINITY }
                };
                length(a).total_cmp(&length(b))
            }),
        }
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
    settings_section: SettingsSection,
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
    state: Interface,
}

impl App {
    pub fn new(ctx: &Context, window: WindowSize) -> Self {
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
            tab: Tab::NowPlaying,
            settings_section: SettingsSection::default(),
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
            state: Interface {
                window,
                ..Interface::default()
            },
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

    fn library(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.horizontal(|ui| {
            let mut changed = ui
                .add_sized(
                    [(ui.available_width() - 480.).clamp(160., 360.), 32.],
                    TextEdit::singleline(&mut self.search.text)
                        .font(TextStyle::Body)
                        .margin(Margin::symmetric(10, 7))
                        .hint_text("Filter this list"),
                )
                .changed();
            if let Some(show) = widgets::segmented(
                ui,
                "library-show",
                self.search.show,
                &[
                    (Show::All, "All", "Every song that passes your filters"),
                    (Show::Liked, "Liked", "Songs you like"),
                    (Show::Files, "Files", "Music on this computer"),
                    (Show::YouTube, "YouTube", "Saved and found on YouTube"),
                ],
            ) {
                self.search.show = show;
                changed = true;
            }
            let mut sort = self.search.sort;
            ComboBox::from_id_salt("library-sort")
                .width(96.)
                .selected_text(sort.label())
                .show_ui(ui, |ui| {
                    for option in Sort::ALL {
                        ui.selectable_value(&mut sort, option, option.label());
                    }
                })
                .response
                .on_hover_text("Sort the list");
            if sort != self.search.sort {
                self.search.sort = sort;
                changed = true;
            }
            self.search.update(&v.db, changed);
            let count = self.search.matches.len();
            ui.label(
                RichText::new(if count == 1 {
                    "1 song".to_owned()
                } else {
                    format!("{} songs", grouped(count))
                })
                .size(13.)
                .color(p.muted),
            );
            if v.db.liked_only {
                ui.label(RichText::new("Liked only").size(12.).color(p.accent_text));
            }
        });
        ui.add_space(8.);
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
                    ("No matches", "Try another word, or show all songs.")
                };
                ui.label(widgets::bold(title, 24.).color(p.text));
                ui.label(RichText::new(detail).color(p.muted).size(15.));
                ui.add_space(8.);
                if empty && online {
                    if ui
                        .add_enabled(!v.discovering && v.loading.is_none(), primary(ui, "Play"))
                        .clicked()
                    {
                        self.send(Command::Toggle);
                    }
                    ui.label(
                        RichText::new("Search for a song, or add a playlist from Add music.")
                            .color(p.muted)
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
                } else {
                    let text = self.search.text.trim().to_owned();
                    if ui.add(action(ui, "Clear filters")).clicked() {
                        self.search = Search::default();
                    }
                    if !text.is_empty() && ui.add(tertiary(ui, "Search YouTube instead")).clicked()
                    {
                        self.state.finder.text.clone_from(&text);
                        self.tab = Tab::Find;
                        self.send(Command::FindMusic(text));
                    }
                }
            });
            return;
        }
        ui.spacing_mut().item_spacing.y = 4.;
        widgets::page_rows(
            ui,
            "library",
            56.,
            self.search.matches.len(),
            |ui, range| {
                for row in range {
                    let song = &v.db.songs[self.search.matches[row]];
                    ui.push_id(&song.id, |ui| {
                        self.library_row(ui, song, v);
                    });
                }
            },
        );
    }

    fn library_row(&mut self, ui: &mut Ui, song: &Track, v: &View) {
        let p = appearance::palette(ui);
        let current = v.current.as_ref() == Some(&song.id);
        let playing = current && !v.paused && !v.away_paused;
        let pending = v.db.requests.iter().any(|r| r.id == song.id);
        let (row, ()) = widgets::row(ui, 56., current, |ui, hovered| {
            if current && !hovered {
                let (mark, _) = ui.allocate_exact_size(vec2(30., 30.), Sense::hover());
                widgets::equalizer(
                    ui,
                    Rect::from_center_size(mark.center(), vec2(16., 14.)),
                    p.accent_text,
                    playing,
                );
            } else {
                let glyph = if playing { Glyph::Pause } else { Glyph::Play };
                if transport(ui, glyph, 30., false)
                    .on_hover_text("Play or pause this song")
                    .clicked()
                {
                    self.send(if current {
                        Command::Toggle
                    } else {
                        Command::Play(song.id.clone())
                    });
                }
            }
            self.thumbnail(ui, song, 40., true);
            let room = ui.available_width();
            let show_facts = room > 560.;
            let show_label = room > 640.;
            // Everything after the title has a known size, so the row ends at its right edge.
            let more = ui
                .painter()
                .layout_no_wrap("More".into(), TextStyle::Button.resolve(ui.style()), p.text)
                .size()
                .x
                + 2. * ui.spacing().button_padding.x;
            let reserved = 2. * 40.
                + if show_label { 96. } else { 40. }
                + if show_facts { 60. + 44. + 16. } else { 0. }
                + more
                + 8.;
            let title_width = (room - reserved).max(100.);
            ui.allocate_ui_with_layout(
                vec2(title_width, 44.),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(title_width);
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.add_space(2.);
                    line(ui, widgets::bold(&song.title, 15.).color(p.text));
                    line(ui, RichText::new(credit(song)).size(13.).color(p.muted));
                },
            );
            if show_facts {
                ui.add_sized(
                    [60., 28.],
                    Label::new(
                        RichText::new(ENERGY[song.energy.min(2) as usize])
                            .color(p.teal)
                            .size(12.),
                    )
                    .truncate(),
                );
                ui.add_sized(
                    [44., 28.],
                    Label::new(
                        RichText::new(if song.duration_secs > 0. {
                            time(song.duration_secs)
                        } else {
                            String::new()
                        })
                        .color(p.muted)
                        .size(12.),
                    ),
                );
            }
            self.reactions(ui, song, v, widgets::Place::Page);
            let hint = "Reserve the next slot. More has an option to wait for matching energy.";
            let next = if show_label {
                ui.add_sized(
                    [88., 32.],
                    if pending {
                        primary(ui, "Queued")
                    } else {
                        action(ui, "Play next")
                    },
                )
            } else {
                widgets::icon_button(
                    ui,
                    if pending {
                        widgets::Icon::Check
                    } else {
                        widgets::Icon::PlayNext
                    },
                    if pending { "Queued" } else { "Play next" },
                    widgets::Place::Page,
                )
            };
            if next.on_hover_text(hint).clicked() {
                self.send(Command::Queue(song.id.clone(), true));
            }
            ui.menu_button("More", |ui| self.row_menu(ui, song, v));
        });
        if row.double_clicked() && !current {
            self.send(Command::Play(song.id.clone()));
        }
        row.context_menu(|ui| self.row_menu(ui, song, v));
    }
    fn row_menu(&mut self, ui: &mut Ui, song: &Track, v: &View) {
        ui.set_min_width(200.);
        if ui.button("Play now").clicked() {
            self.send(Command::Play(song.id.clone()));
            ui.close_menu();
        }
        if ui.button("Play next").clicked() {
            self.send(Command::Queue(song.id.clone(), true));
            ui.close_menu();
        }
        if ui
            .button("Queue when it fits")
            .on_hover_text("Wait for matching energy or three selections")
            .clicked()
        {
            self.send(Command::Queue(song.id.clone(), false));
            ui.close_menu();
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Rate song");
            self.reactions(ui, song, v, widgets::Place::Page);
        });
        if ui.button("Edit song details").clicked() {
            self.dialog = Some(Dialog::Edit(song.clone()));
            ui.close_menu();
        }
        if !song.artist.is_empty() && ui.button("Show songs by this artist").clicked() {
            self.search = Search {
                text: song.artist.clone(),
                ..Search::default()
            };
            self.tab = Tab::Library;
            ui.close_menu();
        }
        if let Some(url) = song.link()
            && ui.button("Copy YouTube link").clicked()
        {
            ui.ctx().copy_text(url);
            self.toast(ui.ctx(), "Link copied.".into(), None);
            ui.close_menu();
        }
        ui.separator();
        for genre in genres(&song.genre).take(4) {
            if ui.button(format!("Block {genre}")).clicked() {
                self.toast(
                    ui.ctx(),
                    format!("Excluded the genre {genre}."),
                    Some(Command::Block(genre.clone(), false)),
                );
                self.send(Command::Block(genre, true));
                ui.close_menu();
            }
        }
        self.block_channel_button(ui, song);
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
            self.toast(
                ui.ctx(),
                format!("Removed {} from your library.", song.title),
                Some(Command::Import(ScanResult {
                    tracks: vec![song.clone()],
                    skipped: 0,
                })),
            );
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
            player::draw_play_mark(painter, rect.center(), size * 0.16, p.surface);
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
                    "Hide these songs. Restore them in Library > Music filters.",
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
            ui.label("No tracks available. Restore disliked songs in Library > Music filters.");
        }
        let members = ("playlist_members", &playlist.id);
        widgets::page_rows(ui, members, 52., rows.len(), |ui, range| {
            for row in range {
                let song = rows[row];
                ui.push_id(row, |ui| {
                    self.playlist_row(ui, song, v, waiting_for_playlist);
                });
            }
        });
    }

    fn playlist_row(&mut self, ui: &mut Ui, song: &Track, v: &View, importing: bool) {
        let p = appearance::palette(ui);
        let mut marked = self.playlist.tracks.contains(&song.id);
        let playing = v.current.as_ref() == Some(&song.id);
        let (row, changed) = widgets::row(ui, 52., marked, |ui, _| {
            let label = format!("Select {}", song.title);
            let changed = ui
                .add_enabled_ui(!importing, |ui| widgets::tick(ui, &mut marked, &label))
                .inner
                .changed();
            self.thumbnail(ui, song, 38., false);
            let width = (ui.available_width() - 160.).max(90.);
            ui.allocate_ui_with_layout(vec2(width, 44.), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 2.;
                ui.add_space(2.);
                line(ui, widgets::bold(&song.title, 15.).color(p.text));
                let details = details(song);
                let summary = if song.artist.is_empty() {
                    details
                } else if details.is_empty() {
                    song.artist.clone()
                } else {
                    format!("{}  ·  {details}", song.artist)
                };
                line(ui, RichText::new(summary).color(p.muted).size(13.));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let playable = v.db.block(song);
                let play = ui.add_enabled(
                    playable.is_none() && !playing,
                    action(ui, if playing { "Playing" } else { "Play" }),
                );
                if let Some(block) = playable {
                    play.on_disabled_hover_text(block.message());
                } else if play.clicked() {
                    self.send(Command::Play(song.id.clone()));
                }
                if v.db.is_liked(song) {
                    ui.label(widgets::bold("Liked", 13.).color(p.accent_text));
                }
            });
            changed
        });
        if changed {
            if marked {
                self.playlist.tracks.insert(song.id.clone());
            } else {
                self.playlist.tracks.remove(&song.id);
            }
        }
        if row.double_clicked() && !playing {
            self.send(Command::Play(song.id.clone()));
        }
        row.context_menu(|ui| self.row_menu(ui, song, v));
    }

    fn queue(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        self.auto_queue_controls(ui, v);
        ui.add_space(4.);
        ui.separator();
        let active: Vec<_> = v.db.active_requests().collect();
        let hidden = v.db.requests.len() - active.len();
        widgets::page(ui, "requests", |ui| {
            ui.horizontal(|ui| {
                ui.label(widgets::bold(format!("Your requests  ·  {}", active.len()), 17.).color(p.text))
                    .on_hover_text("Play next takes priority. When it fits waits for matching energy or three selections.");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled(v.db.auto_queue || !v.db.requests.is_empty() || !v.auto_queue.is_empty(), action(ui, "Clear queue"))
                        .on_hover_text("Remove upcoming songs and turn off Auto queue. The current song keeps playing.")
                        .clicked()
                    {
                        self.send(Command::ClearQueue);
                    }
                });
            });
            if hidden > 0 {
                ui.label(
                    RichText::new(format!(
                        "{hidden} requests on hold while their source is off"
                    ))
                    .size(12.)
                    .color(p.muted),
                );
            }
            if active.is_empty() {
                ui.label(
                    RichText::new("Use Play next on a song to add your own request.")
                        .size(13.)
                        .color(p.muted),
                );
            }
            for req in active {
                self.request_row(ui, v, req);
            }
            ui.add_space(8.);
            self.automatic_queue_rows(ui, v);
        });
    }

    fn request_row(&mut self, ui: &mut Ui, v: &View, req: &crate::catalog::Request) {
        let p = appearance::palette(ui);
        let Some(song) = v.db.playable(&req.id) else {
            return;
        };
        let first = v.next.as_ref() == Some(&req.id);
        let status = if req.next {
            "Play next".to_owned()
        } else {
            format!("When it fits  ·  {}/3", req.waited.min(3))
        };
        let (row, ()) = widgets::row(ui, 60., first, |ui, _| {
            self.thumbnail(ui, song, 44., true);
            let width = (ui.available_width() - 250.).max(108.);
            ui.allocate_ui_with_layout(vec2(width, 48.), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 2.;
                ui.add_space(3.);
                line(ui, widgets::bold(&song.title, 15.).color(p.text));
                line(
                    ui,
                    RichText::new(format!("{status}  ·  {}", credit(song)))
                        .color(p.accent_text)
                        .size(13.),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::icon_button(
                    ui,
                    widgets::Icon::Close,
                    "Remove from the queue",
                    widgets::Place::Page,
                )
                .clicked()
                {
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
                    .on_hover_text(if req.next {
                        "Wait for matching energy or three selections"
                    } else {
                        "Play right after the current song"
                    })
                    .clicked()
                {
                    self.send(Command::Queue(req.id.clone(), !req.next));
                }
                if ui.add(action(ui, "Play now")).clicked() {
                    self.send(Command::Play(req.id.clone()));
                }
            });
        });
        // Details remain available without increasing every row's height.
        row.on_hover_text(queue_reason(v, &req.id));
        ui.add_space(4.);
    }

    fn auto_queue_controls(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.horizontal_wrapped(|ui| {
            let mut enabled = v.db.auto_queue;
            if widgets::switch(ui, &mut enabled, "Auto queue")
                .on_hover_text("Keep finding songs after your requests")
                .changed()
            {
                self.send(Command::AutoQueue(enabled));
            }
            let mut mode = v.db.auto_queue_mode;
            ui.add_enabled_ui(enabled, |ui| {
                ComboBox::from_id_salt("automatic-queue-mode")
                    .selected_text(if mode == AutoQueueMode::Context {
                        "Follow game & screen"
                    } else {
                        "Related music"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut mode,
                            AutoQueueMode::Context,
                            "Follow game & screen",
                        );
                        ui.selectable_value(&mut mode, AutoQueueMode::Related, "Related music");
                    });
            });
            if mode != v.db.auto_queue_mode {
                self.send(Command::AutoQueueMode(mode));
            }
        });
        CollapsingHeader::new("Queue options")
            .id_salt("auto-queue-options")
            .show(ui, |ui| {
                let mut variety = v.db.variety;
                if widgets::switch(ui, &mut variety, "Vary artists and soundtracks")
                    .on_hover_text("Prefer variety when the mood fits")
                    .changed()
                {
                    self.send(Command::Variety(variety));
                }
                ui.label(
                    RichText::new(if !v.db.auto_queue {
                        "Playback ends after your queued requests."
                    } else if v.db.auto_queue_mode == AutoQueueMode::Related {
                        "Find music related to the current song, within your filters."
                    } else {
                        "Suggestions adapt to fresh game cues and your music filters."
                    })
                    .size(13.)
                    .color(p.muted),
                );
                if v.current.is_none()
                    && v.db.resume.is_some()
                    && ui
                        .add_enabled(
                            !v.pending_playback && !v.discovering && v.loading.is_none(),
                            action(ui, "Resume last song"),
                        )
                        .clicked()
                {
                    self.send(Command::ResumePrevious);
                }
            });
        if v.can_replay_recent {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Matching songs were played recently.").color(p.muted));
                if ui.add(action(ui, "Replay least recent song")).clicked() {
                    self.send(Command::ReplayRecent);
                }
            });
        }
    }

    fn automatic_queue_rows(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.label(
            widgets::bold(format!("Suggestions  ·  {}", v.auto_queue.len()), 17.).color(p.text),
        )
        .on_hover_text("The game can change this shortlist. Use Play next to reserve a song.");
        if v.buffered_tracks > 0 || v.preparing_tracks > 0 {
            ui.label(
                RichText::new(format!(
                    "{} online songs buffered · {} preparing",
                    v.buffered_tracks, v.preparing_tracks
                ))
                .size(13.)
                .color(p.muted),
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
            ui.label(RichText::new(detail).color(p.muted));
            return;
        }
        for id in &v.auto_queue {
            let Some(song) = v.db.playable(id) else {
                continue;
            };
            let (row, ()) = widgets::row(ui, 60., v.next.as_ref() == Some(id), |ui, _| {
                self.thumbnail(ui, song, 44., true);
                let width = (ui.available_width() - 224.).max(90.);
                ui.allocate_ui_with_layout(vec2(width, 48.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.add_space(3.);
                    line(ui, widgets::bold(&song.title, 15.).color(p.text));
                    let facts = details(song);
                    line(
                        ui,
                        RichText::new(if facts.is_empty() {
                            credit(song)
                        } else {
                            format!("{}  ·  {facts}", credit(song))
                        })
                        .size(13.)
                        .color(p.muted),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::reaction(ui, false, false, widgets::Place::Page).clicked() {
                        self.dislike(ui.ctx(), song, true);
                    }
                    if ui.add(action(ui, "Play next")).clicked() {
                        self.send(Command::Queue(id.clone(), true));
                    }
                    if ui.add(action(ui, "Play now")).clicked() {
                        self.send(Command::Play(id.clone()));
                    }
                });
            });
            row.on_hover_text(queue_reason(v, id));
            ui.add_space(4.);
        }
    }

    fn games(&mut self, ui: &mut Ui, v: &View) {
        widgets::page(ui, "game_settings", |ui| self.game_controls(ui, v));
    }

    fn game_controls(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        capture_attention(ui, v);
        Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1_f32, p.rule))
            .corner_radius(8)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(widgets::bold("Follow these apps", 17.).color(p.text));
                    ui.add_space(8.);
                    let mut auto = v.db.adaptive;
                    if widgets::switch(ui, &mut auto, "Enable game sync").changed() {
                        self.send(Command::Adaptive(auto));
                    }
                });
                let selected = v.db.target_mode.unwrap_or_default();
                if let Some(mode) = widgets::segmented(
                    ui,
                    "target-mode",
                    selected,
                    &[
                        (
                            TargetMode::Automatic,
                            "Automatic",
                            "Recognize games in fullscreen, borderless or windowed mode",
                        ),
                        (
                            TargetMode::Fullscreen,
                            "Fullscreen",
                            "Follow apps that fill a monitor, including borderless games",
                        ),
                        (
                            TargetMode::Selected,
                            "Selected games",
                            "Only follow the games you choose",
                        ),
                        (
                            TargetMode::Any,
                            "Any window",
                            "Follow the active app, including windowed apps",
                        ),
                    ],
                ) {
                    self.send(Command::Target(mode, normalize_targets(&v.db.game)));
                }
                if selected == TargetMode::Selected {
                    self.selected_games(ui, v);
                }
                ui.add_space(8.);
                self.monitor_controls(ui, v);
            });
        ui.add_space(8.);
        Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1_f32, p.rule))
            .corner_radius(8)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(widgets::bold("When I Alt+Tab away", 17.).color(p.text));
                ui.add_space(4.);
                if v.screen_share.active || v.screen_share.pending {
                    ui.label(
                        RichText::new("Screen sharing keeps following your selected source.")
                            .size(13.)
                            .color(p.muted),
                    );
                }
                if let Some(mode) = widgets::segmented(
                    ui,
                    "away-mode",
                    v.db.away,
                    &[
                        (
                            AwayMode::Pause,
                            "Fade and pause",
                            "Fade out over 0.65 s, then fade back in when you return",
                        ),
                        (
                            AwayMode::Continue,
                            "Keep playing",
                            "Keep the last game energy while you use another app",
                        ),
                        (
                            AwayMode::Follow,
                            "Follow new app",
                            "Let the new app guide the soundtrack",
                        ),
                    ],
                ) {
                    self.send(Command::Away(mode));
                }
            });
        ui.add_space(8.);
        CollapsingHeader::new(format!(
            "Installed games  ·  {}",
            v.db.detected_games
                .len()
                .saturating_sub(v.db.excluded_games.len())
        ))
        .id_salt("installed-games-section")
        .show(ui, |ui| self.installed_games(ui, v));
        #[cfg(any(target_os = "linux", test))]
        CollapsingHeader::new("Screen sharing (Wayland)")
            .id_salt("screen-sharing-section")
            .default_open(v.screen_share.active || v.screen_share.pending)
            .show(ui, |ui| self.screen_sharing(ui, v));
        CollapsingHeader::new("Live detection details")
            .id_salt("game-status-details")
            .show(ui, |ui| {
                ui.label(v.capture_status.label())
                    .on_hover_text(v.capture_status.detail());
                ui.label(v.adaptive_response.label());
                if !v.live_reading.activity.is_empty() {
                    ui.label(v.live_reading.activity);
                }
                if !v.live_reading.source.is_empty() {
                    ui.label(v.live_reading.source);
                }
            });
    }

    fn installed_games(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label(widgets::bold("Installed games", 17.).color(p.text));
            if ui
                .add_enabled(!v.scanning_games, action(ui, "Scan installed games"))
                .clicked()
            {
                self.send(Command::ScanGames);
            }
            if v.scanning_games {
                appearance::busy_indicator(ui);
                ui.label("Scanning…");
            }
        });
        ui.label(RichText::new("Find games in supported launcher libraries. Remove any game you do not want Bardwidth to follow.").size(13.).color(p.muted));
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
            ui.label(RichText::new("Scan to add installed games, or use Selected games to add an executable yourself.").size(13.).color(p.muted));
        }
        if !v.db.excluded_games.is_empty() {
            CollapsingHeader::new(format!("Removed games  {}", v.db.excluded_games.len()))
                .id_salt("removed_installed_games")
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Removed games stay excluded when you scan again.")
                            .size(14.)
                            .color(p.muted),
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
        ui.label(widgets::bold("Monitor to follow", 14.).color(p.text));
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
        ui.label(
            RichText::new(if v.screen_share.active || v.screen_share.pending {
                "Using your shared source"
            } else if preferred.is_some() {
                "Capture is limited to the selected monitor"
            } else {
                "Automatic follows the game's display"
            })
            .size(12.)
            .color(p.muted),
        )
        .on_hover_text(detail);
        if !v.screen_share.active && !v.screen_share.pending {
            CollapsingHeader::new("Follow a specific window").id_salt("pin-window-settings").default_open(v.following_pin).show(ui, |ui| {
            ui.add_space(8.);
            ui.label(widgets::bold("Window to follow", 14.).color(p.text));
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
            ui.label(RichText::new("Keep this window visible so Bardwidth can read it.").size(13.).color(p.muted))
                .on_hover_text("The selected window stays in context when you switch apps. Automatic display selection follows it across monitors. Choosing a fixed monitor clears the window selection.");
            });
        }
    }

    #[cfg(any(target_os = "linux", test))]
    fn screen_sharing(&self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        use crate::profile::GameGenre;
        ui.add_space(8.);
        ui.separator();
        ui.add_space(4.);
        ui.label(widgets::bold("Share a game window or screen", 17.).color(p.text));
        ui.label(RichText::new("Use your desktop sharing picker for Wayland games. The selected source stays active until you stop sharing, even when you switch apps.").size(13.).color(p.muted));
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
                appearance::busy_indicator(ui);
            }
        });
        if !v.screen_share.message.is_empty() {
            ui.label(
                RichText::new(&v.screen_share.message)
                    .size(14.)
                    .color(p.muted),
            );
        }
        let mut reconnect = v.db.screen_share_on_play;
        if widgets::switch(
            ui,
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
            .color(p.muted),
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
        ui.label(RichText::new("Choose the game type if the shared window does not provide enough information. This explicit source overrides the automatic game list.").size(13.).color(p.muted));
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
                .color(p.muted),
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
            ui.label(widgets::bold("Personal music", 17.).color(p.text));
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
            .color(p.muted),
        );
        if v.db.mode == SourceMode::YouTube {
            ui.label(
                RichText::new(
                    "Choose Local music or Local + YouTube in Music source to include these songs.",
                )
                .color(p.accent_text),
            );
        }
        ui.add_space(4.);
        ui.separator();
        widgets::page(ui, "roots", |ui| self.linked_folders(ui, v));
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
                                line(ui, widgets::bold(title, 15.).color(p.text));
                                ui.add(
                                    Label::new(
                                        RichText::new(path.as_ref()).size(13.).color(p.muted),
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
        CollapsingHeader::new("About linked music").show(ui, |ui| {
            ui.label("Folders are checked at startup. Rescan picks up new music during a session. Unlink keeps your files on disk.");
            ui.label("To change a song's energy, open Songs > More > Edit song details.");
        });
    }

    fn dialogs(&mut self, ctx: &Context, v: &View) {
        let p = appearance::current(ctx);
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let title = match dialog {
            Dialog::Add => "Add local music",
            Dialog::Link { .. } => "Add a YouTube Music link",
            Dialog::Playlist { .. } => "Import a YouTube playlist",
            Dialog::Edit(_) => "Edit song",
            Dialog::Shortcuts => "Keyboard shortcuts",
        };
        let mut open = true;
        let mut done = false;
        let window = Window::new(widgets::bold(title, 16.))
            .frame(Frame::window(&ctx.style()).inner_margin(16))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(420.)
            .resizable(false)
            .collapsible(false)
            .open(&mut open);
        let contents = |ui: &mut Ui| {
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
                } => self.add_link(ui, url, track, invalid, v),
                Dialog::Playlist {
                    url,
                    placement,
                    invalid,
                } => {
                    field(ui, "YouTube playlist link", url);
                    ui.add_space(4.);
                    let choices = [
                        (PlaylistPlacement::Adaptive, "Mix by situation", ""),
                        (PlaylistPlacement::Next, "Play playlist next", ""),
                    ];
                    if let Some(choice) =
                        widgets::segmented(ui, "playlist-placement", *placement, &choices)
                    {
                        *placement = choice;
                    }
                    widgets::note(
                        ui,
                        if *placement == PlaylistPlacement::Next {
                            "Play its songs in order after the current track."
                        } else {
                            "Add its songs to the music that adapts to your game."
                        },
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
                Dialog::Shortcuts => {
                    Self::shortcut_list(ui);
                    ui.add_space(8.);
                    widgets::note(ui, "Media keys on your keyboard or headset work as well.");
                    false
                }
                Dialog::Edit(track) => {
                    line(ui, widgets::bold(&track.title, 17.).color(p.text));
                    if !track.path.as_os_str().is_empty() {
                        line(
                            ui,
                            RichText::new(track.path.to_string_lossy())
                                .size(13.)
                                .color(p.muted),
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
        };
        // The window follows its content and scrolls only when the screen is too short.
        let room = (ctx.screen_rect().height() - 120.).max(200.);
        window.show(ctx, |ui| {
            ScrollArea::vertical()
                .max_height(room)
                .auto_shrink([true, true])
                .show(ui, contents);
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
                .color(p.muted),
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
        v: &View,
    ) -> bool {
        let p = appearance::palette(ui);
        ui.label("Paste a song link to play in Bardwidth. First playback prepares YouTube automatically.");
        field(ui, "Song URL", url);
        self.fill_from_link(ui, url, track, v);
        field(ui, "Title", &mut track.title);
        field(ui, "Artist", &mut track.artist);
        ui.add_space(4.);
        // Optional details stay folded, so Save link is in view in every window.
        CollapsingHeader::new("Genre, tempo, energy and mood").show(ui, |ui| tags(ui, track));
        ui.add_space(4.);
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

    /// Read the title and artist from YouTube so nobody has to type them.
    fn fill_from_link(&mut self, ui: &mut Ui, url: &str, track: &mut Track, v: &View) {
        let Some(link) = Track::from_link(url, "Song", "", "", 1) else {
            return;
        };
        let found = v.found.songs.iter().find(|song| song.id == link.id);
        if let Some(song) = found.filter(|_| track.title.is_empty()) {
            track.title.clone_from(&song.title);
            track.artist.clone_from(&song.artist);
        }
        let asked = v.found.query == url.trim();
        if asked && v.finding {
            ui.horizontal(|ui| {
                appearance::busy_indicator(ui);
                widgets::note(ui, "Reading the title…");
            });
        } else if asked && found.is_none() && track.title.is_empty() {
            widgets::note(
                ui,
                "The title could not be read. Type it below, or save it after a search.",
            );
        } else if track.title.is_empty()
            && !asked
            && v.db.mode != SourceMode::Personal
            && ui.add(action(ui, "Read title from YouTube")).clicked()
        {
            self.send(Command::FindMusic(url.trim().to_owned()));
        }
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
        self.state.typefaces.update(ctx, v);
        self.run_shortcuts(ctx, v);
        self.state.display_visible = false;
        self.header(ctx, v);
        self.player(ctx, v);
        self.navigation(ctx, v);
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.canvas)
                    .inner_margin(widgets::PAGE_MARGIN),
            )
            .show(ctx, |ui| self.content(ui, v));
        self.dialogs(ctx, v);
        self.show_toasts(ctx, v);
        // Nothing is measured while the display is hidden, paused or behind another window.
        crate::spectrum::set_active(self.state.display_visible);
    }
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        self.read_shortcuts(ctx, raw);
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        #[cfg(any(windows, target_os = "linux", test))]
        self.updates.poll(ctx);
        self.state.window.follow(ctx);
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

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Losing the window size is not worth a message while the app closes.
        let _ = self.state.window.save(&crate::engine::state_folder());
    }
}

/// 12345 is easier to read as 12,345.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let first = (digits.len() + 2) % 3 + 1;
    let mut text = digits[..first].to_owned();
    for start in (first..digits.len()).step_by(3) {
        text.push(',');
        text.push_str(&digits[start..start + 3]);
    }
    text
}

fn field(ui: &mut Ui, label: &str, value: &mut String) {
    ui.label(caption(ui, label));
    ui.add_sized(
        [ui.available_width(), 32.],
        TextEdit::singleline(value)
            .font(TextStyle::Body)
            .margin(Margin::symmetric(10, 7)),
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
    let levels = [0, 1, 2].map(|level| (level, ENERGY[usize::from(level)], ""));
    if let Some(energy) = widgets::segmented(ui, "song-energy", track.energy.min(2), &levels) {
        track.energy = energy;
    }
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
/// Known facts only. An unknown tempo or genre is left out.
fn details(song: &Track) -> String {
    let mut parts = Vec::with_capacity(2);
    if let Some(bpm) = song.bpm {
        parts.push(format!("{bpm:.0} BPM"));
    }
    if !song.genre.is_empty() {
        parts.push(song.genre.clone());
    }
    parts.join("  ·  ")
}

fn credit(song: &Track) -> String {
    if song.video_id().is_some() {
        return if song.artist.is_empty() {
            "YouTube".to_owned()
        } else {
            format!("{}  ·  YouTube", song.artist)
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
        parts.push("YouTube");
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
    Previous,
    Next,
    Stop,
}

fn transport(ui: &mut Ui, glyph: Glyph, size: f32, dark: bool) -> Response {
    let p = appearance::palette(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let label = match glyph {
        Glyph::Play => "Play",
        Glyph::Pause => "Pause",
        Glyph::Cancel => "Cancel loading",
        Glyph::Previous => "Previous song",
        Glyph::Next => "Next song",
        Glyph::Stop => "Stop playback",
    };
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    let hover = appearance::animate_bool(ui.ctx(), response.id.with("hover"), response.hovered());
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
        paint.circle_filled(c, r - 1. + hover, bg);
    } else if hover > 0. {
        paint.circle_filled(c, r * (0.86 + 0.14 * hover), p.accent.gamma_multiply(hover));
    }
    match glyph {
        Glyph::Play | Glyph::Previous | Glyph::Next => {
            let side = if matches!(glyph, Glyph::Previous) {
                -1.
            } else {
                1.
            };
            let dx = if primary { 0. } else { -0.13 * r * side };
            let center = c + vec2(dx, 0.);
            paint.add(Shape::convex_polygon(
                vec![
                    center + vec2(-0.26 * side, -0.43) * r,
                    center + vec2(0.46 * side, 0.) * r,
                    center + vec2(-0.26 * side, 0.43) * r,
                ],
                ink,
                Stroke::NONE,
            ));
            if !primary {
                paint.rect_filled(
                    Rect::from_center_size(c + vec2(0.43 * r * side, 0.), vec2(0.14 * r, 0.85 * r)),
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
    if response.has_focus() {
        paint.circle_stroke(
            c,
            r - 1.,
            Stroke::new(2_f32, if dark { p.header_text } else { p.accent_text }),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/ui_screenshots/mod.rs"]
mod screenshots;
