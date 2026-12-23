//! Bardwidth v0.25.0 | Paste a playlist, check its songs, put them in order and play nothing else.

use super::widgets::{Icon, Tone};
use super::*;
use crate::{
    catalog::{PlaylistOrder, SavedPlaylist},
    engine::PlaylistChange,
    youtube_playlist::playlist_link,
};

const ROW: f32 = 54.;
const GAP: f32 = 4.;
/// More playlists than this are easier to find in a list.
const MOST_CHIPS: usize = 6;
/// A short playlist is read at a glance.
const FILTER_FROM: usize = 13;

#[derive(Default)]
pub(super) struct PlaylistPage {
    pub id: Option<String>,
    pub link: String,
    pub focus_link: bool,
    filter: String,
    /// The song that is being moved and where the pointer holds its row.
    drag: Option<(String, f32)>,
}

impl PlaylistPage {
    pub(super) fn choose(&mut self, id: &str) {
        if self.id.as_deref() != Some(id) {
            self.id = Some(id.to_owned());
            self.filter.clear();
            self.drag = None;
        }
    }
}

/// Move one entry to another place. The others close the gap.
fn moved(ids: &[String], from: usize, to: usize) -> Vec<String> {
    let mut ids = ids.to_vec();
    let id = ids.remove(from);
    ids.insert(to.min(ids.len()), id);
    ids
}

fn songs(count: usize) -> String {
    format!(
        "{} {}",
        grouped(count),
        if count == 1 { "song" } else { "songs" }
    )
}

/// The length of a whole playlist in words a person would use.
fn whole_length(seconds: f32) -> String {
    let minutes = (seconds / 60.).round() as u32;
    match (minutes / 60, minutes % 60) {
        (0, 0) => String::new(),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

impl App {
    /// Open the page with the link field ready for a paste.
    pub(super) fn add_playlist(&mut self) {
        self.tab = Tab::Playlists;
        self.playlist.focus_link = true;
    }

    /// Load a pasted link and show its playlist as soon as it arrives.
    pub(super) fn load_playlist(&mut self, link: &str) {
        if let Ok(id) = playlist_link(link) {
            self.playlist.choose(&id);
        }
        self.tab = Tab::Playlists;
        self.send(Command::LoadPlaylist(link.trim().to_owned()));
    }

    pub(super) fn playlists(&mut self, ui: &mut Ui, v: &View) {
        if self.playlist.id.is_none() {
            // The playlist that plays alone matters most. Otherwise the newest one.
            let first = v.db.only().or_else(|| v.db.playlists.last());
            self.playlist.id = first.map(|playlist| playlist.id.clone());
        }
        let known = |id: &str| v.db.playlist(id).is_some();
        if !v.importing_playlist && self.playlist.id.as_deref().is_some_and(|id| !known(id)) {
            self.playlist.id = v.db.playlists.last().map(|playlist| playlist.id.clone());
        }
        widgets::page(ui, "playlists", |ui| {
            self.playlist_loader(ui, v);
            self.playlist_chooser(ui, v);
            let chosen = self
                .playlist
                .id
                .as_deref()
                .and_then(|id| v.db.playlist(id))
                .cloned();
            let Some(playlist) = chosen else {
                if !v.importing_playlist {
                    self.no_playlists(ui);
                }
                return;
            };
            self.playlist_card(ui, v, &playlist);
            self.playlist_songs(ui, v, &playlist);
            ui.add_space(12.);
        });
    }

    fn playlist_loader(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 132.).clamp(160., 560.);
            let field = ui.add_enabled(
                !v.importing_playlist,
                TextEdit::singleline(&mut self.playlist.link)
                    .font(TextStyle::Body)
                    .desired_width(width - 20.)
                    .min_size(vec2(width, 32.))
                    .char_limit(4_096)
                    .margin(Margin::symmetric(10, 7))
                    .hint_text("Paste a YouTube playlist link"),
            );
            if std::mem::take(&mut self.playlist.focus_link) {
                field.request_focus();
            }
            let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let ready = !v.importing_playlist && !self.playlist.link.trim().is_empty();
            let load = ui.add_enabled(ready, primary(ui, "Load playlist"));
            if ready && (load.clicked() || entered) {
                let link = std::mem::take(&mut self.playlist.link);
                self.load_playlist(&link);
                if playlist_link(&link).is_err() {
                    // The message below says what is wrong with it.
                    self.playlist.link = link;
                }
            }
        });
        if !v.playlist_error.is_empty() && !v.importing_playlist {
            ui.add_space(2.);
            ui.colored_label(p.error, &v.playlist_error);
        }
        ui.add_space(8.);
    }

    fn playlist_chooser(&mut self, ui: &mut Ui, v: &View) {
        let playlists = &v.db.playlists;
        if playlists.len() < 2 {
            return;
        }
        let short = |title: &str| {
            let mut short: String = title.chars().take(32).collect();
            if title.chars().count() > 32 {
                short.push('…');
            }
            short
        };
        if playlists.len() <= MOST_CHIPS {
            ui.horizontal_wrapped(|ui| {
                for playlist in playlists.iter() {
                    let chosen = self.playlist.id.as_deref() == Some(playlist.id.as_str());
                    if widgets::chip(ui, chosen, &short(&playlist.title)).clicked() {
                        self.playlist.choose(&playlist.id);
                    }
                }
            });
        } else {
            let title = self
                .playlist
                .id
                .as_deref()
                .and_then(|id| v.db.playlist(id))
                .map_or("Choose a playlist", |playlist| playlist.title.as_str());
            ComboBox::from_id_salt("saved-playlist")
                .width(ui.available_width().min(420.))
                .truncate()
                .selected_text(title)
                .show_ui(ui, |ui| {
                    for playlist in playlists.iter() {
                        let chosen = self.playlist.id.as_deref() == Some(playlist.id.as_str());
                        if ui.selectable_label(chosen, &playlist.title).clicked() {
                            self.playlist.choose(&playlist.id);
                        }
                    }
                });
        }
        ui.add_space(8.);
    }

    fn no_playlists(&self, ui: &mut Ui) {
        widgets::card(ui, "Bring your own playlist", |ui| {
            for (number, text) in [
                "Copy the link of a public or unlisted playlist on YouTube or YouTube Music.",
                "Paste it above. Bardwidth shows every song with a check mark.",
                "Uncheck what you do not want. Then play only this playlist, or add its songs to the queue.",
            ]
            .into_iter()
            .enumerate()
            {
                ui.horizontal(|ui| {
                    ui.label(widgets::bold(format!("{}", number + 1), 15.));
                    ui.add(Label::new(text).wrap());
                });
            }
        });
    }

    fn change(&self, playlist: &SavedPlaylist, change: PlaylistChange) {
        self.send(Command::Playlist(playlist.id.clone(), change));
    }

    fn playlist_card(&mut self, ui: &mut Ui, v: &View, playlist: &SavedPlaylist) {
        let p = appearance::palette(ui);
        let alone = v.db.only().is_some_and(|only| only.id == playlist.id);
        let kept: Vec<&Track> = playlist.kept().filter_map(|id| v.db.find(id)).collect();
        widgets::card(ui, "", |ui| {
            self.playlist_title(ui, v, playlist, &kept);
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                self.playlist_order(ui, playlist);
                ui.add_space(8.);
                self.playlist_actions(ui, playlist, kept.is_empty(), alone);
            });
            widgets::note(
                ui,
                match playlist.order {
                    PlaylistOrder::Game => {
                        "Bardwidth plays the song that fits what is happening in your game."
                    }
                    PlaylistOrder::Mine => {
                        "The songs play from top to bottom and then start over. Drag a song to move it."
                    }
                },
            );
            self.held_back(ui, v, playlist);
            if playlist.order == PlaylistOrder::Game {
                let waiting = v.db.songs_to_hear(playlist).count();
                if waiting > 0 {
                    let note = ui.label(
                        RichText::new(format!(
                            "Bardwidth has not heard {} of them yet.",
                            grouped(waiting)
                        ))
                        .size(13.)
                        .color(p.muted),
                    );
                    widgets::explain(
                        note,
                        "Songs Bardwidth has not heard",
                        "Whether a song is relaxed or powerful comes from its sound. While only this playlist plays, Bardwidth loads each song once in the background and listens to it. Until then it guesses from the title.",
                    );
                }
            }
        });
    }

    fn playlist_title(&mut self, ui: &mut Ui, v: &View, playlist: &SavedPlaylist, kept: &[&Track]) {
        let p = appearance::palette(ui);
        let length = whole_length(kept.iter().map(|song| song.duration_secs.max(0.)).sum());
        let mut facts = if kept.len() == playlist.track_ids.len() {
            songs(kept.len())
        } else {
            format!(
                "{} of {}",
                grouped(kept.len()),
                songs(playlist.track_ids.len())
            )
        };
        if !length.is_empty() {
            facts = format!("{facts}  ·  {length}");
        }
        ui.horizontal(|ui| {
            let room = (ui.available_width() - 330.).max(120.);
            let title = ui.painter().layout_no_wrap(
                playlist.title.clone(),
                widgets::bold_font(17.),
                p.text,
            );
            let width = title.size().x.min(room);
            ui.add_sized(
                [width, 24.],
                Label::new(widgets::bold(&playlist.title, 17.).color(p.text)).truncate(),
            );
            ui.add_space(6.);
            ui.label(RichText::new(facts).size(13.).color(p.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(tertiary(ui, "Remove"))
                    .on_hover_text(
                        "Take this playlist off the list. Its songs stay in your library.",
                    )
                    .clicked()
                {
                    self.remove_playlist(ui.ctx(), v, playlist);
                }
                if ui
                    .add_enabled(!v.importing_playlist, tertiary(ui, "Update"))
                    .on_hover_text(
                        "Load the playlist from YouTube again. Your check marks and your order stay.",
                    )
                    .clicked()
                {
                    self.load_playlist(&format!(
                        "https://www.youtube.com/playlist?list={}",
                        playlist.id
                    ));
                }
            });
        });
    }

    fn playlist_order(&self, ui: &mut Ui, playlist: &SavedPlaylist) {
        let choices = [
            (
                PlaylistOrder::Game,
                "Match the game",
                "Bardwidth arranges the songs itself. It plays the one that fits what is happening, and none comes back before the others had their turn.",
            ),
            (
                PlaylistOrder::Mine,
                "My order",
                "The songs play from top to bottom and then start over. Nothing in your game changes the song. Drag a song to move it.",
            ),
        ];
        if let Some(order) = widgets::segmented(ui, "playlist-order", playlist.order, &choices) {
            self.change(playlist, PlaylistChange::Order(order));
        }
    }

    fn playlist_actions(&self, ui: &mut Ui, playlist: &SavedPlaylist, empty: bool, alone: bool) {
        if alone {
            let end = ui.add(primary(ui, "Play other music again"));
            if widgets::explain(
                end,
                "Play other music again",
                "Only this playlist plays right now. End that, and Bardwidth picks from all your music again.",
            )
            .clicked()
            {
                self.send(Command::PlayOnly(None));
            }
        } else {
            let play = ui.add_enabled(!empty, primary(ui, "Play only this playlist"));
            if widgets::explain(
                play,
                "Play only this playlist",
                "Nothing but the checked songs plays, until you end it. Songs you pick or queue yourself still play.",
            )
            .clicked()
            {
                self.send(Command::PlayOnly(Some(playlist.id.clone())));
            }
        }
        let queue = ui.add_enabled(!empty, action(ui, "Add to queue"));
        let help = match playlist.order {
            PlaylistOrder::Game => {
                "The checked songs wait in your queue. Each one plays when it fits your game, mixed with your other music."
            }
            PlaylistOrder::Mine => {
                "The checked songs play next, one after the other in your order. Then your other music goes on."
            }
        };
        if widgets::explain(queue, "Add to queue", help).clicked() {
            let action = match playlist.order {
                PlaylistOrder::Game => PlaylistAction::QueueAdaptive,
                PlaylistOrder::Mine => PlaylistAction::QueueNext,
            };
            self.send(Command::PlaylistBulk(
                playlist.id.clone(),
                playlist.kept().cloned().collect(),
                action,
            ));
        }
        if alone {
            widgets::tag(ui, "Nothing else plays", Tone::Accent);
        }
    }

    /// Songs that cannot play, and the one click that changes it.
    fn held_back(&self, ui: &mut Ui, v: &View, playlist: &SavedPlaylist) {
        let p = appearance::palette(ui);
        let held = v.db.held_back(playlist);
        let is = |count: usize| if count == 1 { "is" } else { "are" };
        if held.source > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    p.warning,
                    "Music source is set to local files, so YouTube songs cannot play.",
                );
                if ui.add(action(ui, "Use YouTube as well")).clicked() {
                    self.send(Command::Mode(SourceMode::Both));
                }
            });
        }
        if held.filters > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    p.warning,
                    format!(
                        "{} {} outside your music filters and will not play.",
                        songs(held.filters),
                        is(held.filters)
                    ),
                );
                let anyway = if held.filters == 1 {
                    "Play it anyway"
                } else {
                    "Play them anyway"
                };
                let include = ui.add(action(ui, anyway));
                if widgets::explain(
                    include,
                    anyway,
                    "Your music categories, languages and Liked only stay as they are. The checked songs of this playlist may play although they do not match.",
                )
                .clicked()
                {
                    self.change(playlist, PlaylistChange::LetThrough(true));
                }
            });
        } else if v.db.has_exceptions(playlist) {
            ui.horizontal_wrapped(|ui| {
                widgets::note(
                    ui,
                    "Some of these songs are outside your music filters. They play anyway.",
                );
                if ui.add(tertiary(ui, "Leave them out")).clicked() {
                    self.change(playlist, PlaylistChange::LetThrough(false));
                }
            });
        }
        if held.streaming > 0 {
            ui.colored_label(
                p.warning,
                format!(
                    "Streaming-safe music is on. {} {} no verified permission and will not play.",
                    songs(held.streaming),
                    if held.streaming == 1 { "has" } else { "have" }
                ),
            );
        }
        if held.blocked > 0 {
            ui.colored_label(
                p.warning,
                format!(
                    "{} {} from a channel or genre you blocked.",
                    songs(held.blocked),
                    is(held.blocked)
                ),
            );
        }
    }

    fn remove_playlist(&mut self, ctx: &Context, v: &View, playlist: &SavedPlaylist) {
        let index =
            v.db.playlists
                .iter()
                .position(|saved| saved.id == playlist.id)
                .unwrap_or_default();
        self.change(playlist, PlaylistChange::Remove);
        self.toast(
            ctx,
            format!(
                "Removed {}. Its songs stay in your library.",
                playlist.title
            ),
            Some(Command::Playlist(
                playlist.id.clone(),
                PlaylistChange::Restore(index, Box::new(playlist.clone())),
            )),
        );
        self.playlist.id = None;
    }

    fn playlist_songs(&mut self, ui: &mut Ui, v: &View, playlist: &SavedPlaylist) {
        let p = appearance::palette(ui);
        ui.add_space(4.);
        let total = playlist.track_ids.len();
        let kept = playlist.kept().count();
        ui.horizontal(|ui| {
            // In line with the check marks of the songs below.
            ui.add_space(10.);
            let mut all = kept == total && total > 0;
            let label = if all {
                "Uncheck every song"
            } else {
                "Check every song"
            };
            if ui
                .add_enabled_ui(total > 0, |ui| widgets::tick(ui, &mut all, label))
                .inner
                .changed()
            {
                self.change(
                    playlist,
                    PlaylistChange::Check(playlist.track_ids.clone(), all),
                );
            }
            ui.label(
                RichText::new(format!("{} of {} checked", grouped(kept), songs(total)))
                    .color(p.text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("More", |ui| self.playlist_menu(ui, playlist, kept));
                if total >= FILTER_FROM {
                    ui.add_sized(
                        [ui.available_width().min(240.), 32.],
                        TextEdit::singleline(&mut self.playlist.filter)
                            .font(TextStyle::Body)
                            .margin(Margin::symmetric(10, 7))
                            .hint_text("Filter this list"),
                    );
                } else {
                    self.playlist.filter.clear();
                }
            });
        });
        ui.add_space(4.);
        let term = self.playlist.filter.trim().to_lowercase();
        let shown: Vec<&Track> = playlist
            .track_ids
            .iter()
            .filter_map(|id| v.db.find(id))
            .filter(|song| {
                term.is_empty()
                    || song.title.to_lowercase().contains(&term)
                    || song.artist.to_lowercase().contains(&term)
            })
            .collect();
        if shown.is_empty() {
            widgets::note(
                ui,
                if term.is_empty() {
                    "This playlist has no songs that Bardwidth can play."
                } else {
                    "No song matches."
                },
            );
            return;
        }
        // Moving songs in a filtered list would put them in surprising places.
        let movable = playlist.order == PlaylistOrder::Mine && term.is_empty();
        self.song_list(ui, v, playlist, &shown, movable);
    }

    fn playlist_menu(&mut self, ui: &mut Ui, playlist: &SavedPlaylist, kept: usize) {
        let bulk = |app: &Self, action| {
            app.send(Command::PlaylistBulk(
                playlist.id.clone(),
                playlist.kept().cloned().collect(),
                action,
            ));
        };
        if ui
            .add_enabled(kept > 0, Button::new("Like the checked songs"))
            .clicked()
        {
            bulk(self, PlaylistAction::Like);
            ui.close_menu();
        }
        if ui
            .add_enabled(kept > 0, Button::new("Dislike the checked songs"))
            .on_hover_text("They never play again. Restore them in Library > Music filters.")
            .clicked()
        {
            bulk(self, PlaylistAction::Dislike);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(
                !playlist.on_youtube.is_empty(),
                Button::new("Back to the order on YouTube"),
            )
            .clicked()
        {
            self.change(playlist, PlaylistChange::YouTubeOrder);
            ui.close_menu();
        }
    }

    /// Draw only the rows in view. Every row has a known place, so a dragged song can find its own.
    fn song_list(
        &mut self,
        ui: &mut Ui,
        v: &View,
        playlist: &SavedPlaylist,
        shown: &[&Track],
        movable: bool,
    ) {
        let step = ROW + GAP;
        let count = shown.len();
        let (area, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), step * count as f32 - GAP),
            Sense::hover(),
        );
        let view = ui.clip_rect();
        let mut order: Vec<usize> = (0..count).collect();
        let mut held = None;
        if !movable {
            self.playlist.drag = None;
        }
        if let Some((id, grip)) = self.playlist.drag.clone() {
            let pointer =
                ui.input(|input| (input.pointer.latest_pos(), input.pointer.primary_down()));
            let from = shown.iter().position(|song| song.id == id);
            if let (Some(from), (Some(at), down)) = (from, pointer) {
                let y = (at.y - grip - area.top()).clamp(0., area.height() - ROW);
                let to = ((y + step * 0.5) / step).floor() as usize;
                let to = to.min(count - 1);
                order.remove(from);
                order.insert(to, from);
                if down {
                    held = Some((from, y));
                    self.scroll_while_dragging(ui, at, view);
                } else {
                    self.playlist.drag = None;
                    if from != to {
                        self.change(
                            playlist,
                            PlaylistChange::Arrange(moved(&playlist.track_ids, from, to)),
                        );
                    }
                }
            } else {
                self.playlist.drag = None;
            }
        }
        let first = (((view.top() - area.top()) / step).floor().max(0.) as usize).min(count);
        let last = (((view.bottom() - area.top()) / step).ceil().max(0.) as usize).min(count);
        for (place, &index) in order.iter().enumerate().take(last).skip(first) {
            if held.is_none_or(|(from, _)| from != index) {
                let y = self.settle(ui, &shown[index].id, place as f32 * step, held.is_some());
                self.playlist_row(ui, v, playlist, shown, (index, place), area, y, movable);
            }
        }
        // The song in the hand comes last, so it lies on top of the others.
        if let Some((from, y)) = held {
            let place = order
                .iter()
                .position(|index| *index == from)
                .unwrap_or(from);
            self.playlist_row(ui, v, playlist, shown, (from, place), area, y, movable);
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            ui.ctx().request_repaint();
        }
    }

    /// Rows glide to their new places while a song is moved. Otherwise they are simply there.
    fn settle(&self, ui: &Ui, song: &str, y: f32, moving: bool) -> f32 {
        let id = Id::new(("playlist-place", song));
        if moving && appearance::animations_enabled(ui.ctx()) {
            ui.ctx().animate_value_with_time(id, y, 0.12)
        } else {
            ui.ctx().animate_value_with_time(id, y, 0.)
        }
    }

    fn scroll_while_dragging(&self, ui: &Ui, pointer: Pos2, view: Rect) {
        const EDGE: f32 = 48.;
        let above = (view.top() + EDGE - pointer.y).max(0.);
        let below = (pointer.y - view.bottom() + EDGE).max(0.);
        if above > 0. || below > 0. {
            let speed = (above - below).clamp(-EDGE, EDGE) / EDGE * 14.;
            ui.scroll_with_delta(vec2(0., speed));
            ui.ctx().request_repaint();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn playlist_row(
        &mut self,
        ui: &mut Ui,
        v: &View,
        playlist: &SavedPlaylist,
        shown: &[&Track],
        (index, place): (usize, usize),
        area: Rect,
        y: f32,
        movable: bool,
    ) {
        let song = shown[index];
        let rect = Rect::from_min_size(area.min + vec2(0., y), vec2(area.width(), ROW));
        let p = appearance::palette(ui);
        let playing = v.current.as_ref() == Some(&song.id);
        let lifted = self
            .playlist
            .drag
            .as_ref()
            .is_some_and(|(id, _)| *id == song.id);
        let mut checked = !playlist.left_out.contains(&song.id);
        let reason = self.reason_against(v, song);
        ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(&song.id), |ui| {
            let (row, ()) = widgets::row(ui, ROW, playing || lifted, |ui, _| {
                if movable {
                    self.handle(ui, song, rect, place);
                }
                let label = format!("Play {} with this playlist", song.title);
                if widgets::tick(ui, &mut checked, &label).changed() {
                    self.change(
                        playlist,
                        PlaylistChange::Check(vec![song.id.clone()], checked),
                    );
                }
                self.thumbnail(ui, song, 38., false);
                let facts = ui.available_width() > 460.;
                let reserved = 84. + if facts { 60. + 48. + 24. } else { 0. };
                let width = (ui.available_width() - reserved).max(90.);
                let ink = if checked && reason.is_none() {
                    p.text
                } else {
                    p.muted
                };
                ui.allocate_ui_with_layout(vec2(width, 44.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.add_space(2.);
                    line(ui, widgets::bold(&song.title, 15.).color(ink));
                    match &reason {
                        Some(reason) if checked => {
                            line(ui, RichText::new(reason).size(13.).color(p.warning));
                        }
                        _ => line(ui, RichText::new(credit(song)).size(13.).color(p.muted)),
                    }
                });
                if facts {
                    let energy = if song.energy_is_known() {
                        ENERGY[usize::from(song.energy.min(2))]
                    } else {
                        ""
                    };
                    ui.add_sized(
                        [60., 28.],
                        Label::new(RichText::new(energy).color(p.teal).size(12.)).truncate(),
                    );
                    let length = if song.duration_secs > 0. {
                        time(song.duration_secs)
                    } else {
                        String::new()
                    };
                    ui.add_sized(
                        [48., 28.],
                        Label::new(RichText::new(length).color(p.muted).size(12.)),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let block = v.db.block(song);
                    let play = ui.add_enabled(
                        block.is_none() && !playing,
                        action(ui, if playing { "Playing" } else { "Play" }),
                    );
                    if let Some(block) = block {
                        play.on_disabled_hover_text(block.message());
                    } else if play.clicked() {
                        self.send(Command::Play(song.id.clone()));
                    }
                });
            });
            if row.double_clicked() && !playing {
                self.send(Command::Play(song.id.clone()));
            }
            row.context_menu(|ui| {
                if movable {
                    self.move_menu(ui, playlist, index);
                    ui.separator();
                }
                self.row_menu(ui, song, v);
            });
        });
    }

    /// Why this song will not play by itself, in the words of the setting that holds it back.
    fn reason_against(&self, v: &View, song: &Track) -> Option<String> {
        if let Some(block) = v.db.block(song) {
            return Some(block.message().to_owned());
        }
        if v.db.is_let_through(&song.id) {
            return None;
        }
        v.db.automatic_exclusion(song)
            .map(|exclusion| exclusion.note())
    }

    /// The part of a row that moves it, with its number in the order.
    fn handle(&mut self, ui: &mut Ui, song: &Track, row: Rect, place: usize) {
        let p = appearance::palette(ui);
        let (rect, response) = ui.allocate_exact_size(vec2(40., 36.), Sense::drag());
        let label = format!("Move {}", song.title);
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
        let strong = response.hovered() || response.dragged();
        let ink = if strong { p.text } else { p.muted };
        widgets::draw_icon(
            ui.painter(),
            Icon::Grip,
            rect.left_center() + vec2(8., 0.),
            15.,
            ink,
        );
        ui.painter().text(
            pos2(rect.right() - 4., rect.center().y),
            Align2::RIGHT_CENTER,
            place + 1,
            FontId::proportional(12.),
            p.muted,
        );
        if response.drag_started()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            self.playlist.drag = Some((song.id.clone(), pointer.y - row.top()));
        }
        response
            .on_hover_cursor(CursorIcon::Grab)
            .on_hover_text("Drag to move this song. Right-click the row for more.");
    }

    fn move_menu(&mut self, ui: &mut Ui, playlist: &SavedPlaylist, index: usize) {
        let last = playlist.track_ids.len().saturating_sub(1);
        for (label, to, possible) in [
            ("Move to the top", 0, index > 0),
            ("Move up", index.saturating_sub(1), index > 0),
            ("Move down", index + 1, index < last),
            ("Move to the end", last, index < last),
        ] {
            if ui.add_enabled(possible, Button::new(label)).clicked() {
                self.change(
                    playlist,
                    PlaylistChange::Arrange(moved(&playlist.track_ids, index, to)),
                );
                ui.close_menu();
            }
        }
    }

    /// Say on other pages that only one playlist plays, and offer the way out.
    pub(super) fn only_playlist_notice(&mut self, ui: &mut Ui, v: &View) {
        let Some(playlist) = v.db.only() else {
            return;
        };
        let p = appearance::palette(ui);
        let (row, ()) = widgets::row(ui, 48., true, |ui, _| {
            ui.add_space(4.);
            let width = (ui.available_width() - 150.).max(100.);
            ui.allocate_ui_with_layout(vec2(width, 40.), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 1.;
                ui.add_space(2.);
                line(
                    ui,
                    widgets::bold(format!("Only {} plays", playlist.title), 14.).color(p.text),
                );
                line(
                    ui,
                    RichText::new(match playlist.order {
                        PlaylistOrder::Game => "The song that fits the game comes next",
                        PlaylistOrder::Mine => "One song after the other, in your order",
                    })
                    .size(12.)
                    .color(p.muted),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let end = ui.add(action(ui, "Play other music"));
                if widgets::explain(
                    end,
                    "Play other music",
                    "End this. Bardwidth picks from all your music again, and the current song plays on.",
                )
                .clicked()
                {
                    self.send(Command::PlayOnly(None));
                }
            });
        });
        if row
            .on_hover_text("Open this playlist")
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            self.playlist.choose(&playlist.id);
            self.tab = Tab::Playlists;
        }
        ui.add_space(4.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_song_takes_its_new_place_and_the_others_keep_their_order() {
        let ids: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        assert_eq!(moved(&ids, 0, 2), ["b", "c", "a", "d"]);
        assert_eq!(moved(&ids, 3, 0), ["d", "a", "b", "c"]);
        assert_eq!(moved(&ids, 1, 1), ["a", "b", "c", "d"]);
        assert_eq!(moved(&ids, 0, 99), ["b", "c", "d", "a"]);
    }

    #[test]
    fn the_length_of_a_playlist_reads_naturally() {
        assert_eq!(whole_length(0.), "");
        assert_eq!(whole_length(200.), "3 min");
        assert_eq!(whole_length(3_600.), "1 h");
        assert_eq!(whole_length(5_520.), "1 h 32 min");
        assert_eq!(songs(1), "1 song");
        assert_eq!(songs(1_200), "1,200 songs");
    }
}
