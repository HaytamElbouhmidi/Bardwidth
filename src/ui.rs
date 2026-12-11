//! Bardwidth 0.1.0 | Native player and music library.
use crate::{
    catalog::{Catalog, ENERGY, genres},
    engine::{Command, Engine, View},
    import::{self, ScanResult, Track},
};
use eframe::egui::{self, *};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const GREEN: Color32 = Color32::from_rgb(0, 132, 61);
const HOVER: Color32 = Color32::from_rgb(0, 107, 53);
const PALE: Color32 = Color32::from_rgb(230, 244, 236);
const DARK: Color32 = Color32::from_rgb(32, 37, 34);
const CANVAS: Color32 = Color32::from_rgb(250, 251, 250);
const SUBTLE: Color32 = Color32::from_rgb(244, 247, 246);
const RULE: Color32 = Color32::from_rgb(229, 229, 229);
const MUTED: Color32 = Color32::from_rgb(146, 146, 146);
const NAVY: Color32 = Color32::from_rgb(18, 52, 71);
const TEAL: Color32 = Color32::from_rgb(22, 124, 128);
const RED: Color32 = Color32::from_rgb(180, 35, 24);
const WHITE: Color32 = Color32::WHITE;
const HEADER: Color32 = Color32::from_rgb(23, 27, 25);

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
                WHITE
            } else {
                GREEN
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
    let mut fonts = FontDefinitions::default();
    #[cfg(windows)]
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\arial.ttf") {
        fonts
            .font_data
            .insert("Arial".into(), Arc::new(FontData::from_owned(data)));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "Arial".into());
    }
    #[cfg(not(windows))]
    fonts.families.entry(FontFamily::Proportional).or_default();
    ctx.set_fonts(fonts);
    ctx.style_mut(|s| {
        s.visuals = Visuals::light();
        s.visuals.panel_fill = CANVAS;
        s.visuals.window_fill = WHITE;
        s.visuals.extreme_bg_color = WHITE;
        s.visuals.override_text_color = Some(DARK);
        s.visuals.selection = egui::style::Selection {
            bg_fill: GREEN,
            stroke: Stroke::new(1_f32, WHITE),
        };
        s.visuals.hyperlink_color = HOVER;
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, RULE);
        s.visuals.widgets.inactive.weak_bg_fill = SUBTLE;
        s.visuals.widgets.inactive.bg_fill = RULE;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, RULE);

        s.visuals.widgets.inactive.fg_stroke.color = DARK;
        s.visuals.widgets.hovered.weak_bg_fill = PALE;
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, GREEN);
        s.visuals.widgets.hovered.fg_stroke.color = HOVER;
        s.visuals.widgets.active.weak_bg_fill = PALE;
        s.visuals.widgets.active.bg_stroke.color = GREEN;
        s.visuals.widgets.active.fg_stroke.color = HOVER;
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.button_padding = vec2(10., 7.);
        s.spacing.interact_size.y = 28.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
    });
}

fn primary(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).strong().color(WHITE))
        .fill(GREEN)
        .corner_radius(5)
}
fn action(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).color(DARK))
        .fill(WHITE)
        .stroke(Stroke::new(1_f32, RULE))
        .corner_radius(5)
}
fn caption(text: &str) -> RichText {
    RichText::new(text).size(12.).color(NAVY).strong()
}
fn line(ui: &mut Ui, text: RichText) {
    ui.add(Label::new(text).truncate());
}
fn time(secs: f32) -> String {
    let s = secs as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Library,
    Queue,
    Filters,
}

enum Dialog {
    Add,
    Link {
        url: String,
        track: Track,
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
                    || [&t.artist, &t.title, &t.genre]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&term))
            })
            .collect();
        self.source = Some(db.visible.clone());
    }
}

pub struct App {
    engine: Engine,
    tab: Tab,
    dialog: Option<Dialog>,
    search: Search,
    block: String,
    target: Option<String>,
    scanning: Arc<AtomicBool>,
    seek: Option<f32>,
    last_id: Option<String>,
    draft: Option<Vec<PathBuf>>,
}

impl App {
    pub fn new(ctx: &Context) -> Self {
        style(ctx);
        Self {
            engine: Engine::start(ctx.clone()),
            tab: Tab::Library,
            dialog: None,
            search: Search::default(),
            block: String::new(),
            target: None,
            scanning: Arc::default(),
            seek: None,
            last_id: None,
            draft: None,
        }
    }
    fn send(&self, cmd: Command) {
        let _ = self.engine.tx.send(cmd);
    }
    fn scan(&mut self, paths: Vec<PathBuf>, ctx: &Context) {
        if paths.is_empty() || self.scanning.swap(true, Ordering::Relaxed) {
            return;
        }
        self.tab = Tab::Library;
        self.search = Search::default();
        let tx = self.engine.tx.clone();
        let scanning = self.scanning.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = import::scan(paths);
            let _ = tx.send(Command::Import(result));
            scanning.store(false, Ordering::Relaxed);
            ctx.request_repaint();
        });
    }
    fn header(&mut self, ctx: &Context) {
        TopBottomPanel::top("brand")
            .frame(
                Frame::new()
                    .fill(HEADER)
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
                            Stroke::new(4_f32, GREEN),
                        );
                    }
                    ui.label(RichText::new("Bardwidth").size(26.).strong().color(WHITE));
                    ui.add_space(4.);
                    ui.label(
                        RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                            .color(MUTED)
                            .size(13.),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let busy = self.scanning.load(Ordering::Relaxed);
                        if ui
                            .add_enabled(
                                !busy,
                                primary(if busy { "Scanning…" } else { "+  Add music" }),
                            )
                            .clicked()
                        {
                            self.draft = None;
                            self.dialog = Some(Dialog::Add);
                        }
                        if ui
                            .add(
                                Button::new(RichText::new("YouTube Music link").color(WHITE))
                                    .fill(DARK)
                                    .stroke(Stroke::new(1_f32, MUTED)),
                            )
                            .clicked()
                        {
                            self.dialog = Some(Dialog::Link {
                                url: String::new(),
                                track: Track {
                                    energy: 1,
                                    ..Default::default()
                                },
                                invalid: false,
                            });
                        }
                    });
                });
            });
    }
    fn sidebar(&mut self, ctx: &Context, v: &View) {
        SidePanel::right("game")
            .resizable(false)
            .exact_width(280.)
            .frame(Frame::new().fill(SUBTLE).inner_margin(20))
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
                            let b = if active { primary(name) } else { action(name) };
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
                                .fill(GREEN)
                                .desired_height(6.)
                                .corner_radius(4),
                        );
                        let label = match (v.motion, &v.game) {
                            (Some(_), Some(name)) => {
                                format!("{name}  ·  {:.0}% motion", activity * 100.)
                            }
                            _ => "Waiting for a visible game".to_owned(),
                        };
                        line(ui, RichText::new(label).size(14.).color(NAVY));
                        let mut edit = self.target.take().unwrap_or_else(|| v.db.game.clone());
                        ui.horizontal(|ui| {
                            let r = ui.add_sized(
                                [158., 28.],
                                TextEdit::singleline(&mut edit)
                                    .hint_text("Game.exe")
                                    .font(TextStyle::Body),
                            );
                            if ui.add(action("Set")).clicked()
                                || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                            {
                                self.send(Command::Target(edit.clone()));
                            }
                        });
                        self.target = Some(edit);
                        ui.label(
                            RichText::new(
                                "Leave blank to follow any active window. Motion stays on this PC.",
                            )
                            .color(NAVY)
                            .size(13.),
                        );
                    } else {
                        ui.label(
                            RichText::new(
                                "Enable Auto to match music to on-screen motion during play.",
                            )
                            .color(NAVY)
                            .size(14.),
                        );
                    }
                    ui.add_space(8.);
                    ui.separator();
                    ui.add_space(4.);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Crossfade").strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(format!("{:.1} s", v.db.fade)).color(HOVER));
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
                        RichText::new("Sudden action uses a 0.75 s fade.")
                            .size(13.)
                            .color(NAVY),
                    );
                    ui.add_space(8.);
                    ui.separator();
                    ui.add_space(4.);
                    ui.label(RichText::new("Up next").size(19.).strong());
                    if let Some(next) = v.next.as_deref().and_then(|id| v.db.playable(id)) {
                        line(ui, RichText::new(&next.title).strong().size(16.));
                        line(ui, RichText::new(subtitle(next)).color(NAVY).size(14.));
                        let reason = match v.db.requests.iter().find(|r| r.id == next.id) {
                            Some(r) if r.next => "Play next",
                            Some(_) => "Play when it fits",
                            None => "Automatic selection",
                        };
                        ui.label(RichText::new(reason).color(HOVER).size(13.));
                    } else {
                        ui.label(
                            RichText::new("Add songs to start a queue.")
                                .color(NAVY)
                                .size(14.),
                        );
                    }
                });
            });
    }

    fn tabs(&mut self, ui: &mut Ui, v: &View) {
        ui.horizontal(|ui| {
            let tabs = [
                (Tab::Library, format!("Library  {}", v.db.visible.len())),
                (Tab::Queue, format!("Queue  {}", v.db.requests.len())),
                (Tab::Filters, "Filters".to_owned()),
            ];
            for (tab, label) in tabs {
                let selected = self.tab == tab;
                let text = RichText::new(label).strong().size(16.).color(if selected {
                    HOVER
                } else {
                    DARK
                });
                let btn = Button::new(text)
                    .fill(if selected { PALE } else { CANVAS })
                    .corner_radius(6);
                if ui.add(btn).clicked() {
                    self.tab = tab;
                }
            }
            if self.tab == Tab::Library && !v.db.songs.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let changed = ui
                        .add_sized(
                            [ui.available_width().min(265.), 32.],
                            TextEdit::singleline(&mut self.search.text)
                                .font(TextStyle::Body)
                                .hint_text("Search songs, artists or genres"),
                        )
                        .changed();
                    self.search.update(&v.db, changed);
                });
            }
        });
        ui.add_space(8.);
        if !v.storage_error.is_empty() {
            ui.colored_label(RED, &v.storage_error);
        }
        if !v.message.is_empty() {
            Frame::new()
                .fill(PALE)
                .corner_radius(4)
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if ui.small_button("Dismiss").clicked() {
                            self.send(Command::ClearNotice);
                        }
                        line(ui, RichText::new(&v.message).size(13.).color(HOVER));
                    });
                });
        }
        match self.tab {
            Tab::Library => self.library(ui, v),
            Tab::Queue => self.queue(ui, v),
            Tab::Filters => self.filters(ui, v),
        }
    }
    fn library(&mut self, ui: &mut Ui, v: &View) {
        self.search.update(&v.db, false);
        if self.search.matches.is_empty() {
            let empty = v.db.songs.is_empty();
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
                        if (5..16).contains(&i) { GREEN } else { TEAL },
                    );
                }
                ui.add_space(10.);
                let (title, detail) = if empty {
                    (
                        "Add your first tracks",
                        "Drop audio files or a folder here to get started.",
                    )
                } else if v.db.visible.is_empty() {
                    (
                        "All songs are filtered",
                        "Review disliked songs and excluded genres.",
                    )
                } else {
                    ("No matches", "Try another artist, title or genre.")
                };
                ui.label(RichText::new(title).size(24.).strong());
                ui.label(RichText::new(detail).color(NAVY).size(15.));
                ui.add_space(8.);
                if empty {
                    if ui.add(primary("Choose music")).clicked() {
                        self.draft = None;
                        self.dialog = Some(Dialog::Add);
                    }
                } else if v.db.visible.is_empty() {
                    if ui.add(action("Review filters")).clicked() {
                        self.tab = Tab::Filters;
                    }
                } else if ui.add(action("Clear search")).clicked() {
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
        let playing = v.current.as_ref() == Some(&song.id);
        let bg = if playing { PALE } else { WHITE };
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
                        let glyph = if playing && !v.paused {
                            Glyph::Pause
                        } else {
                            Glyph::Play
                        };
                        if transport(ui, glyph, 30., false)
                            .on_hover_text("Play this selection")
                            .clicked()
                        {
                            if playing {
                                if let Some(url) = song.link() {
                                    ui.ctx().open_url(OpenUrl::new_tab(url));
                                } else {
                                    self.send(Command::Toggle);
                                }
                            } else {
                                self.send(Command::Play(song.id.clone()));
                            }
                        }
                        let title_width = (ui.available_width() - 348.).max(78.);
                        ui.allocate_ui_with_layout(
                            vec2(title_width, 44.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(title_width);
                                ui.spacing_mut().item_spacing.y = 2.;
                                line(
                                    ui,
                                    RichText::new(&song.title).color(DARK).strong().size(16.),
                                );
                                line(ui, RichText::new(subtitle(song)).size(13.).color(NAVY));
                            },
                        );
                        ui.add_sized(
                            [64., 28.],
                            Label::new(
                                RichText::new(ENERGY[song.energy as usize])
                                    .color(TEAL)
                                    .size(13.),
                            )
                            .truncate(),
                        );
                        let next = if pending.is_some_and(|r| r.next) {
                            primary("Play next")
                        } else {
                            action("Play next")
                        };
                        if ui
                            .add_sized([82., 32.], next)
                            .on_hover_text("Reserve the very next slot")
                            .clicked()
                        {
                            self.send(Command::Queue(song.id.clone(), true));
                        }
                        let fit = if pending.is_some_and(|r| !r.next) {
                            primary("When it fits")
                        } else {
                            action("When it fits")
                        };
                        if ui
                            .add_sized([100., 32.], fit)
                            .on_hover_text("Wait for matching energy or three selections")
                            .clicked()
                        {
                            self.send(Command::Queue(song.id.clone(), false));
                        }
                        ui.menu_button("More", |ui| self.row_menu(ui, song));
                    },
                );
            });
    }
    fn row_menu(&mut self, ui: &mut Ui, song: &Track) {
        if ui.button("Edit genre and energy").clicked() {
            self.dialog = Some(Dialog::Edit(song.clone()));
            ui.close_menu();
        }
        if ui.button("Dislike song").clicked() {
            self.send(Command::Dislike(song.id.clone(), true));
            ui.close_menu();
        }
        for genre in genres(&song.genre) {
            if ui.button(format!("Block {genre}")).clicked() {
                self.send(Command::Block(genre, true));
                ui.close_menu();
            }
        }
        if ui.button("Remove from library").clicked() {
            self.send(Command::Remove(song.id.clone()));
            ui.close_menu();
        }
    }

    fn queue(&self, ui: &mut Ui, v: &View) {
        ui.label(
            RichText::new("Play next takes priority. Other requests wait for matching energy or three selections.").color(NAVY).size(14.)
        );
        ui.separator();
        if v.db.requests.is_empty() {
            ui.label("Choose Play next or When it fits in the library.");
        }
        ScrollArea::vertical().show(ui, |ui| {
            for req in &v.db.requests {
                let Some(song) = v.db.playable(&req.id) else {
                    continue;
                };
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 245.).max(100.);
                    ui.allocate_ui_with_layout(
                        vec2(width, 48.),
                        Layout::top_down(Align::Min),
                        |ui| {
                            line(ui, RichText::new(&song.title).size(16.).strong());
                            let status = if req.next {
                                "Play next".to_string()
                            } else {
                                format!("When it fits  ·  {} of 3 passed", req.waited.min(3))
                            };
                            line(
                                ui,
                                RichText::new(format!(
                                    "{}  ·  {status}",
                                    ENERGY[song.energy as usize]
                                ))
                                .color(HOVER)
                                .size(13.),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(action("Remove")).clicked() {
                            self.send(Command::Unqueue(req.id.clone()));
                        }
                        if ui
                            .add(action(if req.next {
                                "When it fits"
                            } else {
                                "Play next"
                            }))
                            .clicked()
                        {
                            self.send(Command::Queue(req.id.clone(), !req.next));
                        }
                    });
                });
                ui.separator();
            }
        });
    }

    fn filters(&mut self, ui: &mut Ui, v: &View) {
        ScrollArea::vertical().show(ui, |ui| {
            ui.label(RichText::new("Excluded genres").size(19.).strong());
            ui.label(
                RichText::new("Block any genre tag. Use commas to enter several at once.")
                    .color(NAVY)
                    .size(14.),
            );
            ui.horizontal(|ui| {
                let field = ui.add_sized(
                    [ui.available_width() - 100., 32.],
                    TextEdit::singleline(&mut self.block)
                        .font(TextStyle::Body)
                        .hint_text("Genre names"),
                );
                if (ui.add(primary("Exclude")).clicked()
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
                        .add(action(&format!("{label}   ×")))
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
                if let Some(song) = v.db.find(id) {
                    ui.horizontal(|ui| {
                        if ui.add(action("Restore")).clicked() {
                            self.send(Command::Dislike(id.clone(), false));
                        }
                        line(
                            ui,
                            RichText::new(format!("{}  ·  {}", song.title, subtitle(song))),
                        );
                    });
                }
            }
            if !v.db.genres.is_empty() {
                ui.separator();
                ui.label(RichText::new("Hidden by genre").strong());
                for song in
                    v.db.songs
                        .iter()
                        .filter(|s| !v.db.allowed(s) && !v.db.is_disliked(s))
                {
                    ui.horizontal(|ui| {
                        if ui.add(action("Edit tags")).clicked() {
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

    fn player(&mut self, ctx: &Context, v: &View) {
        if v.current != self.last_id {
            self.last_id = v.current.clone();
            self.seek = None;
        }
        TopBottomPanel::bottom("player")
            .frame(
                Frame::new()
                    .fill(DARK)
                    .inner_margin(Margin::symmetric(24, 16)),
            )
            .show(ctx, |ui| {
                let active = v.track();
                let link = active.and_then(Track::link);
                ui.horizontal(|ui| {
                    ui.set_height(66.);
                    let width = (ui.available_width() * 0.27).max(200.);
                    ui.allocate_ui_with_layout(
                        vec2(width, 60.),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 3.;
                            let state = if link.is_some() {
                                "YOUTUBE MUSIC"
                            } else if v.paused {
                                "PAUSED"
                            } else if active.is_some() {
                                "NOW PLAYING"
                            } else {
                                "PLAYER"
                            };
                            ui.label(RichText::new(state).color(MUTED).size(11.).strong());
                            line(
                                ui,
                                RichText::new(active.map_or("Ready to play", |s| s.title.as_str()))
                                    .size(18.)
                                    .strong()
                                    .color(WHITE),
                            );
                            if let Some(s) = active {
                                line(ui, RichText::new(subtitle(s)).color(RULE).size(13.));
                            }
                        },
                    );
                    if let Some(url) = link {
                        if ui.add(primary("Open YouTube Music")).clicked() {
                            ctx.open_url(OpenUrl::new_tab(url));
                        }
                        if transport(ui, Glyph::Next, 36., true)
                            .on_hover_text("Next selection")
                            .clicked()
                        {
                            self.send(Command::Next);
                        }
                        ui.label(RichText::new("Playback in browser").color(WHITE).size(14.));
                    } else {
                        let symbol = if active.is_some() && !v.paused {
                            Glyph::Pause
                        } else {
                            Glyph::Play
                        };
                        if transport(ui, symbol, 44., true)
                            .on_hover_text("Play or pause")
                            .clicked()
                        {
                            self.send(Command::Toggle);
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
                                ui.visuals_mut().widgets.inactive.bg_fill = MUTED;
                                let mut pos = self.seek.unwrap_or(v.elapsed);
                                let seek = ui.add_enabled(
                                    v.length > 0.,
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
                                    ui.label(RichText::new(time(pos)).size(12.).color(RULE));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(time(v.length)).size(12.).color(RULE),
                                        );
                                    });
                                });
                            },
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(s) = active
                            && ui
                                .add(
                                    Button::new(RichText::new("Dislike").color(WHITE))
                                        .fill(HEADER)
                                        .stroke(Stroke::new(1_f32, MUTED)),
                                )
                                .clicked()
                        {
                            self.send(Command::Dislike(s.id.clone(), true));
                        }
                        if active.is_none_or(|s| s.link().is_none()) {
                            let mut vol = v.db.volume;
                            ui.spacing_mut().slider_width = 96.;
                            ui.visuals_mut().widgets.inactive.bg_fill = MUTED;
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
                                    .color(WHITE)
                                    .size(13.),
                            );
                        }
                    });
                });
            });
    }

    fn dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let title = match dialog {
            Dialog::Add => "Add local music",
            Dialog::Link { .. } => "Add a YouTube Music link",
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
            ui.visuals_mut().extreme_bg_color = SUBTLE;
            ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1_f32, MUTED);
            ui.add_space(4.);
            done = match &mut dialog {
                Dialog::Add => self.choose_music(ui),
                Dialog::Link {
                    url,
                    track,
                    invalid,
                } => self.add_link(ui, url, track, invalid),
                Dialog::Edit(track) => {
                    line(ui, RichText::new(&track.title).size(18.).strong());
                    if !track.path.as_os_str().is_empty() {
                        line(
                            ui,
                            RichText::new(track.path.to_string_lossy())
                                .size(13.)
                                .color(NAVY),
                        );
                    }
                    tags(ui, track);
                    let save = ui.add(primary("Save changes")).clicked();
                    if save {
                        self.send(Command::Edit(
                            track.id.clone(),
                            track.genre.trim().into(),
                            track.energy,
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
        ui.label("Choose music you own or have permission to play and mix. Files stay on your PC.");
        ui.label(
            RichText::new("MP3, FLAC, WAV, Ogg Vorbis, M4A and AAC")
                .size(13.)
                .color(NAVY),
        );
        ui.add_space(8.);
        if let Some(paths) = self.draft.as_ref() {
            if ui
                .add(primary(&format!("Import {} dropped items", paths.len())))
                .clicked()
            {
                let paths = self.draft.take().unwrap_or_default();
                self.scan(paths, ui.ctx());
                return true;
            }
            return false;
        }
        #[cfg(windows)]
        {
            let selection = ui
                .horizontal(|ui| {
                    if ui.add(primary("Choose files")).clicked() {
                        return rfd::FileDialog::new()
                            .add_filter(
                                "Audio",
                                &["mp3", "flac", "wav", "ogg", "oga", "m4a", "aac"],
                            )
                            .pick_files();
                    }
                    if ui.add(action("Choose folder")).clicked() {
                        return rfd::FileDialog::new().pick_folder().map(|path| vec![path]);
                    }
                    None
                })
                .inner;
            if let Some(paths) = selection {
                self.scan(paths, ui.ctx());
                return true;
            }
        }
        #[cfg(not(windows))]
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
        ui.label("Open this song on YouTube Music when it comes up. Select Next here when ready.");
        field(ui, "Song URL", url);
        field(ui, "Title", &mut track.title);
        field(ui, "Artist", &mut track.artist);
        tags(ui, track);
        if *invalid {
            ui.colored_label(RED, "Enter a title and a valid YouTube song link.");
        }
        if !ui.add(primary("Save link")).clicked() {
            return false;
        }
        let Some(link) =
            Track::from_link(url, &track.title, &track.artist, &track.genre, track.energy)
        else {
            *invalid = true;
            return false;
        };
        self.send(Command::Import(ScanResult {
            tracks: vec![link],
            skipped: 0,
        }));
        self.search = Search::default();
        self.tab = Tab::Library;
        true
    }

    fn paint(&mut self, ctx: &Context, v: &View) {
        if !self.scanning.load(Ordering::Relaxed) {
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
        self.header(ctx);
        self.player(ctx, v);
        self.sidebar(ctx, v);
        CentralPanel::default()
            .frame(Frame::new().fill(CANVAS).inner_margin(20))
            .show(ctx, |ui| self.tabs(ui, v));
        self.dialogs(ctx);
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let view = self.engine.view.lock().unwrap().clone();
        self.paint(ctx, &view);
        if (view.db.adaptive || (view.current.is_some() && !view.paused))
            && !ctx.input(|i| i.viewport().minimized == Some(true))
        {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

fn field(ui: &mut Ui, label: &str, value: &mut String) {
    ui.label(caption(label));
    ui.add_sized(
        [ui.available_width(), 30.],
        TextEdit::singleline(value).font(TextStyle::Body),
    );
}
fn tags(ui: &mut Ui, track: &mut Track) {
    field(ui, "Genres, separated by commas", &mut track.genre);
    ui.label(caption("Energy"));
    ui.horizontal(|ui| {
        for (i, &name) in ENERGY.iter().enumerate() {
            let b = if i == track.energy as usize {
                primary(name)
            } else {
                action(name)
            };
            if ui.add(b).clicked() {
                track.energy = i as u8;
            }
        }
    });
    ui.add_space(8.);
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
    Next,
    Stop,
}

fn transport(ui: &mut Ui, glyph: Glyph, size: f32, dark: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let c = rect.center();
    let r = size * 0.5;
    let paint = ui.painter();
    let primary = matches!(glyph, Glyph::Play | Glyph::Pause);
    let ink = if dark { WHITE } else { HOVER };
    if primary {
        let bg = match (dark, response.hovered()) {
            (true, true) => HOVER,
            (true, false) => GREEN,
            (false, true) => RULE,
            (false, false) => PALE,
        };
        paint.circle_filled(c, r, bg);
    } else if response.hovered() {
        paint.circle_filled(c, r, GREEN);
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
        Glyph::Stop => {
            paint.rect_filled(Rect::from_center_size(c, Vec2::splat(0.8 * r)), 1, ink);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}
