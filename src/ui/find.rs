//! Bardwidth v0.25.0 | One search for the library and YouTube.

use super::widgets::{Icon, Place, Tone};
use super::*;
use crate::{catalog::Facts, engine::FoundUse, youtube_playlist::playlist_link};

const LIBRARY_ROWS: usize = 5;

pub(super) fn field_id() -> Id {
    Id::new("bardwidth-search-field")
}

#[derive(Default)]
pub(super) struct Finder {
    pub text: String,
    focus: bool,
    library: Search,
    notes: Vec<Note>,
    notes_for: (usize, usize),
}

/// What the listener should know about a result before playing it.
struct Note {
    facts: Facts,
    block: Option<&'static str>,
    exclusion: Option<String>,
    saved: bool,
}

/// A pasted link that leads to a playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaylistLink {
    Whole,
    /// It also names one song of the playlist.
    WithSong,
}

fn playlist_in(text: &str) -> Option<PlaylistLink> {
    if !text.contains("list=") || playlist_link(text).is_err() {
        return None;
    }
    Some(if text.contains("/playlist") {
        PlaylistLink::Whole
    } else {
        PlaylistLink::WithSong
    })
}

impl App {
    pub(super) fn open_search(&mut self) {
        self.tab = Tab::Find;
        self.state.finder.focus = true;
    }

    /// The search field in the header is reachable from every page.
    pub(super) fn search_field(&mut self, ui: &mut Ui, width: f32) {
        let p = appearance::palette(ui);
        let response = ui.add_sized(
            [width, 36.],
            TextEdit::singleline(&mut self.state.finder.text)
                .id(field_id())
                .font(FontId::proportional(14.))
                .char_limit(160)
                .margin(Margin {
                    left: 32,
                    right: 30,
                    top: 9,
                    bottom: 9,
                })
                .hint_text("Search music or paste a YouTube link"),
        );
        widgets::draw_icon(
            ui.painter(),
            Icon::Search,
            // The reported area is the text itself, inside the field's margins.
            response.rect.left_center() - vec2(15., 0.),
            15.,
            p.muted,
        );
        if self.state.finder.text.is_empty() && !response.has_focus() && width > 364. {
            ui.painter().text(
                response.rect.right_center() + vec2(16., 0.),
                Align2::RIGHT_CENTER,
                "Ctrl F",
                FontId::proportional(12.),
                p.muted,
            );
        }
        if std::mem::take(&mut self.state.finder.focus) {
            response.request_focus();
            // A new search usually replaces the old one.
            let length = self.state.finder.text.chars().count();
            if let Some(mut state) = TextEdit::load_state(ui.ctx(), field_id()) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(length),
                    )));
                state.store(ui.ctx(), field_id());
            }
        }
        if response.changed() && !self.state.finder.text.trim().is_empty() {
            self.tab = Tab::Find;
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            self.search_youtube();
        }
        if !self.state.finder.text.is_empty() {
            let area = Rect::from_center_size(
                response.rect.right_center() + vec2(14., 0.),
                Vec2::splat(24.),
            );
            let clear = ui
                .interact(area, field_id().with("clear"), Sense::click())
                .on_hover_text("Clear search")
                .on_hover_cursor(CursorIcon::PointingHand);
            clear.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Clear search"));
            widgets::draw_icon(
                ui.painter(),
                Icon::Close,
                area.center(),
                13.,
                if clear.hovered() || clear.has_focus() {
                    p.text
                } else {
                    p.muted
                },
            );
            if clear.clicked() {
                self.state.finder.text.clear();
                self.send(Command::FindMusic(String::new()));
                self.state.finder.focus = true;
            }
        }
    }

    fn search_youtube(&mut self) {
        let text = self.state.finder.text.trim().to_owned();
        if playlist_in(&text) == Some(PlaylistLink::Whole) {
            self.state.finder.text.clear();
            self.load_playlist(&text);
        } else if !text.is_empty() {
            self.tab = Tab::Find;
            self.send(Command::FindMusic(text));
        }
    }

    pub(super) fn find(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        self.read_notes(v);
        let finder = &mut self.state.finder;
        let changed = finder.library.text != finder.text;
        if changed {
            finder.library.text.clone_from(&finder.text);
        }
        finder.library.update(&v.db, changed);
        let text = finder.text.trim().to_owned();
        let matches: Vec<usize> = if text.is_empty() {
            Vec::new()
        } else {
            finder
                .library
                .matches
                .iter()
                .copied()
                .take(LIBRARY_ROWS)
                .collect()
        };
        let total = finder.library.matches.len();
        widgets::page(ui, "find", |ui| {
            if text.is_empty() && v.found.query.is_empty() {
                self.search_ideas(ui, v);
                return;
            }
            if let Some(link) = playlist_in(&text) {
                widgets::card(ui, "YouTube playlist", |ui| {
                    ui.label(match link {
                        PlaylistLink::Whole => "This link opens a playlist. Load it to choose its songs.",
                        PlaylistLink::WithSong => {
                            "This song belongs to a playlist. You can load the whole playlist and choose its songs."
                        }
                    });
                    ui.add_space(4.);
                    if ui.add(primary(ui, "Load playlist")).clicked() {
                        self.state.finder.text.clear();
                        self.load_playlist(&text);
                    }
                });
                if link == PlaylistLink::Whole {
                    return;
                }
            }
            if !text.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(widgets::bold("In your library", 17.).color(p.text));
                    if total > matches.len()
                        && ui.add(tertiary(ui, &format!("Show all {total}"))).clicked()
                    {
                        self.search.text.clone_from(&text);
                        self.search.source = None;
                        self.tab = Tab::Library;
                    }
                });
                if matches.is_empty() {
                    widgets::note(ui, "No saved song matches. YouTube may have it.");
                }
                for index in matches {
                    let song = &v.db.songs[index];
                    ui.push_id(("library", &song.id), |ui| self.library_row(ui, song, v));
                }
                ui.add_space(12.);
            }
            self.youtube_results(ui, v, &text);
        });
    }

    fn youtube_results(&mut self, ui: &mut Ui, v: &View, text: &str) {
        let p = appearance::palette(ui);
        ui.label(widgets::bold("On YouTube", 17.).color(p.text));
        let found = Arc::clone(&v.found);
        let current = !found.query.is_empty() && (text.is_empty() || same(&found.query, text));
        if v.finding && current {
            ui.horizontal(|ui| {
                appearance::busy_indicator(ui);
                ui.label(RichText::new("Searching YouTube…").color(p.muted));
                if ui.add(action(ui, "Cancel search")).clicked() {
                    self.send(Command::FindMusic(String::new()));
                }
            });
            return;
        }
        if v.db.mode == SourceMode::Personal {
            ui.horizontal_wrapped(|ui| {
                ui.label("YouTube is off in Music source.");
                if ui.add(action(ui, "Use local music and YouTube")).clicked() {
                    self.send(Command::Mode(SourceMode::Both));
                    self.search_youtube();
                }
            });
            return;
        }
        if !current {
            ui.horizontal(|ui| {
                if ui
                    .add(primary(ui, "Search YouTube"))
                    .on_hover_text("Or press Enter in the search field")
                    .clicked()
                {
                    self.search_youtube();
                }
                widgets::note(ui, "Bardwidth contacts YouTube only when you ask.");
            });
            return;
        }
        if !found.error.is_empty() {
            ui.label(RichText::new(&found.error).color(p.error));
            if ui.add(action(ui, "Try again")).clicked() {
                self.send(Command::FindMusic(found.query.clone()));
            }
            return;
        }
        if found.songs.is_empty() {
            widgets::note(ui, "YouTube returned no songs. Try fewer words.");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            widgets::note(
                ui,
                "Songs you play from here are temporary. Save or like a song to keep it.",
            );
            if self
                .state
                .finder
                .notes
                .iter()
                .any(|note| note.block.is_some())
                && ui.add(tertiary(ui, "Change music filters")).clicked()
            {
                self.tab = Tab::Filters;
            }
        });
        for (index, song) in found.songs.iter().enumerate() {
            ui.push_id(("found", index), |ui| self.found_row(ui, song, index, v));
            ui.add_space(-4.);
        }
    }

    fn found_row(&mut self, ui: &mut Ui, song: &Track, index: usize, v: &View) {
        let p = appearance::palette(ui);
        let playing = v.current.as_ref() == Some(&song.id);
        let queued = v.db.requests.iter().any(|request| request.id == song.id);
        let Some(note) = self.state.finder.notes.get(index) else {
            return;
        };
        let (block, saved) = (note.block, note.saved);
        let warning = note.exclusion.clone();
        let mut tags: Vec<(String, Tone)> = Vec::new();
        if let Some(reason) = block {
            tags.push((reason.into(), Tone::Warning));
        }
        for version in &note.facts.versions {
            tags.push((version.label().into(), Tone::Warning));
        }
        if let Some(origin) = &note.facts.origin {
            tags.push((origin.clone(), Tone::Accent));
        }
        tags.extend(
            note.facts
                .kinds
                .iter()
                .map(|kind| ((*kind).to_owned(), Tone::Accent)),
        );
        if let Some(language) = note.facts.language {
            tags.push((language.label().into(), Tone::Plain));
        }
        let mut chosen = None;
        let (row, ()) = widgets::row(ui, 64., playing, |ui, _| {
            self.thumbnail(ui, song, 44., false);
            let actions = 176.;
            let width = (ui.available_width() - actions).max(120.);
            ui.allocate_ui_with_layout(vec2(width, 56.), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 2.;
                ui.spacing_mut().interact_size.y = 14.;
                ui.add_space(1.);
                line(ui, widgets::bold(&song.title, 15.).color(p.text));
                let length = if song.duration_secs > 0. {
                    format!("  ·  {}", time(song.duration_secs))
                } else {
                    String::new()
                };
                line(
                    ui,
                    RichText::new(format!("{}{length}", song.artist))
                        .size(13.)
                        .color(p.muted),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    for (text, tone) in tags.iter().take(3) {
                        small_tag(ui, text, *tone);
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if saved {
                    let (mark, response) = ui.allocate_exact_size(vec2(32., 32.), Sense::hover());
                    widgets::draw_icon(
                        ui.painter(),
                        Icon::Check,
                        mark.center(),
                        15.,
                        p.accent_text,
                    );
                    response.on_hover_text("In your library");
                } else if widgets::icon_button(ui, Icon::Plus, "Save to library", Place::Page)
                    .clicked()
                {
                    chosen = Some(FoundUse::Save);
                }
                ui.add_enabled_ui(block.is_none() && !queued, |ui| {
                    if widgets::icon_button(ui, Icon::PlayNext, "Play next", Place::Page).clicked()
                    {
                        chosen = Some(FoundUse::Next);
                    }
                });
                let play = ui.add_enabled(
                    block.is_none() && !playing,
                    if playing {
                        action(ui, "Playing")
                    } else {
                        primary(ui, "Play")
                    },
                );
                if let Some(reason) = block {
                    play.on_disabled_hover_text(reason);
                } else if play.clicked() {
                    chosen = Some(FoundUse::Play);
                }
            });
        });
        if row.double_clicked() && block.is_none() {
            chosen = Some(FoundUse::Play);
        }
        if let Some(reason) = block {
            row.on_hover_text(reason);
        } else if let Some(warning) = warning {
            row.on_hover_text(format!("Automatic picks leave this out. {warning}"));
        }
        if let Some(choice) = chosen {
            if choice == FoundUse::Next {
                self.toast(
                    ui.ctx(),
                    format!("{} plays next.", song.title),
                    Some(Command::Unqueue(song.id.clone())),
                );
            }
            self.send(Command::UseFound(Box::new(song.clone()), choice));
        }
    }

    /// Suggestions come from the listener's own games and recent songs.
    fn search_ideas(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.label(widgets::bold("Find a song, artist, game or anime", 17.).color(p.text));
        widgets::note(
            ui,
            "Type above to search your library. Press Enter to search YouTube as well.",
        );
        ui.add_space(8.);
        let mut ideas: Vec<String> = Vec::new();
        for game in
            v.db.detected_games
                .iter()
                .filter(|game| !v.db.excluded_games.contains(&game.id))
                .take(4)
        {
            ideas.push(format!("{} soundtrack", game.name));
        }
        for song in v.db.heard(12) {
            if !song.performer.is_empty() && !ideas.contains(&song.performer) && ideas.len() < 8 {
                ideas.push(song.performer);
            }
        }
        if ideas.is_empty() {
            return;
        }
        ui.label(
            RichText::new("From your games and recent songs")
                .size(13.)
                .color(p.muted),
        );
        ui.horizontal_wrapped(|ui| {
            for idea in ideas {
                if ui.add(action(ui, &idea)).clicked() {
                    self.state.finder.text = idea;
                    self.search_youtube();
                }
            }
        });
    }

    fn read_notes(&mut self, v: &View) {
        let key = (Arc::as_ptr(&v.found) as usize, Arc::as_ptr(&v.db) as usize);
        let finder = &mut self.state.finder;
        if finder.notes_for == key && finder.notes.len() == v.found.songs.len() {
            return;
        }
        finder.notes_for = key;
        finder.notes = v
            .found
            .songs
            .iter()
            .map(|song| Note {
                facts: v.db.facts(song),
                block: v.db.block(song).map(|block| block.message()),
                exclusion: v
                    .db
                    .automatic_exclusion(song)
                    .map(|exclusion| exclusion.note()),
                saved: v.db.is_saved(&song.id),
            })
            .collect();
    }
}

fn same(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

fn small_tag(ui: &mut Ui, text: &str, tone: Tone) {
    let p = appearance::palette(ui);
    let ink = match tone {
        Tone::Plain => p.muted,
        Tone::Accent => p.accent_text,
        Tone::Teal => p.teal,
        Tone::Warning => p.warning,
    };
    ui.add(Label::new(RichText::new(text).size(12.).color(ink)).truncate());
}

#[cfg(all(test, target_os = "linux"))]
impl Finder {
    pub(super) fn sample(text: &str) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}
