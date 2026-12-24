//! Bardwidth v1.0.0 | Player bar, now playing page and live sound display.

use super::widgets::{Icon, Place, Seek, Timeline, Tone};
use super::*;
use crate::{catalog::Facts, song_language::LanguageMode, spectrum};

const BAR_HEIGHT: f32 = 72.;

impl App {
    /// Song facts change only with the library, so they are read once per change.
    pub(super) fn facts(&mut self, song: &Track, v: &View) -> Facts {
        let key = (Arc::as_ptr(&v.db) as usize, song.id.clone());
        if let Some((known, facts)) = &self.state.facts
            && *known == key
        {
            return facts.clone();
        }
        let facts = v.db.facts(song);
        self.state.facts = Some((key, facts.clone()));
        facts
    }

    fn bar_status(v: &View) -> Option<&'static str> {
        Some(if v.playback_response.paused() {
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
        } else if v.track().is_none() && !v.playback_error.is_empty() && !v.discovering {
            "PLAYBACK NEEDS ATTENTION"
        } else {
            return None;
        })
    }

    fn loading_music(v: &View) -> bool {
        v.discovering || v.loading.is_some() || v.pending_playback || v.preparing_local.is_some()
    }

    pub(super) fn player(&mut self, ctx: &Context, v: &View) {
        let p = appearance::current(ctx);
        if v.current != self.last_id {
            self.last_id = v.current.clone();
            self.seek = None;
        }
        TopBottomPanel::bottom("player")
            .default_height(BAR_HEIGHT + 20.)
            .frame(
                Frame::new()
                    .fill(p.header_surface)
                    .inner_margin(Margin::symmetric(20, 10)),
            )
            .show(ctx, |ui| {
                // The bar is dark in both themes, so disabled controls fade into it.
                ui.visuals_mut().widgets.noninteractive.weak_bg_fill = p.header_surface;
                let width = ui.available_width();
                let (bar, _) = ui.allocate_exact_size(vec2(width, BAR_HEIGHT), Sense::hover());
                let side = (width * 0.26).clamp(236., 350.);
                let (left, rest) = bar.split_left_right_at_x(bar.left() + side);
                let (center, right) = rest.split_left_right_at_x(bar.right() - side);
                let zone =
                    |rect: Rect, layout: Layout| UiBuilder::new().max_rect(rect).layout(layout);
                ui.scope_builder(zone(left, Layout::left_to_right(Align::Center)), |ui| {
                    self.bar_song(ui, v);
                });
                ui.scope_builder(
                    zone(center.shrink2(vec2(16., 0.)), Layout::top_down(Align::Min)),
                    |ui| self.bar_transport(ui, v),
                );
                ui.scope_builder(zone(right, Layout::right_to_left(Align::Center)), |ui| {
                    if let Some(song) = v.track() {
                        self.reactions(ui, song, v, Place::Bar);
                        ui.add_space(4.);
                    }
                    self.bar_volume(ui, v);
                });
                self.bar_details(ui, v);
            });
    }

    fn bar_song(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let active = v.track();
        if let Some(song) = active {
            self.thumbnail(ui, song, 52., false);
            ui.add_space(4.);
        }
        let width = ui.available_width();
        let status = Self::bar_status(v);
        let response = ui
            .allocate_ui_with_layout(
                vec2(
                    width,
                    if status.is_some() {
                        56.
                    } else if active.is_some() {
                        40.
                    } else {
                        20.
                    },
                ),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 3.;
                    if let Some(status) = status {
                        ui.add(
                            Label::new(widgets::bold(status, 10.5).color(p.header_accent_text))
                                .truncate()
                                .selectable(false),
                        );
                    }
                    let title = active.map_or_else(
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
                    );
                    bar_line(ui, widgets::bold(title, 16.).color(p.header_text));
                    if let Some(song) = active {
                        bar_line(
                            ui,
                            RichText::new(if song.artist.is_empty() {
                                credit(song)
                            } else {
                                song.artist.clone()
                            })
                            .color(p.header_muted)
                            .size(13.),
                        );
                    } else if v.loading.is_none() && !v.discovering && !v.playback_error.is_empty()
                    {
                        bar_line(
                            ui,
                            RichText::new(&v.playback_error)
                                .color(p.header_muted)
                                .size(13.),
                        );
                    }
                },
            )
            .response;
        if active.is_some() && self.tab != Tab::NowPlaying {
            let open = response
                .interact(Sense::CLICK)
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Open Now playing");
            if open.clicked() {
                self.tab = Tab::NowPlaying;
            }
        }
    }

    fn bar_transport(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let zone = ui.max_rect();
        let active = v.track().is_some();
        let busy = Self::loading_music(v);
        let cancel = v.current.is_none() && !v.playback_response.paused() && busy;
        let glyph = if cancel {
            Glyph::Cancel
        } else if (active || !v.retry_message.is_empty())
            && !v.paused
            && !v.away_paused
            && !v.playback_response.paused()
        {
            Glyph::Pause
        } else {
            Glyph::Play
        };
        let row = Rect::from_min_size(zone.min, vec2(zone.width(), 42.));
        let middle = row.center();
        let mut place = |x: f32, size: f32, glyph: Glyph, enabled: bool| {
            let rect = Rect::from_center_size(middle + vec2(x, 0.), Vec2::splat(size));
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ui.add_enabled_ui(enabled, |ui| transport(ui, glyph, size, true))
                    .inner
            })
            .inner
        };
        let back = place(-46., 34., Glyph::Previous, v.can_go_back || active)
            .on_hover_text("Previous song. Press twice to skip the restart.");
        let play = place(0., 42., glyph, true).on_hover_text(if cancel {
            "Cancel loading"
        } else if !v.playback_error.is_empty() {
            "Try playing again"
        } else if v.current.is_none() {
            "Start fresh music for the current context"
        } else {
            "Play or pause"
        });
        let next = place(46., 34., Glyph::Next, true).on_hover_text("Next song");
        let stop = place(84., 28., Glyph::Stop, active || busy).on_hover_text("Stop playback");
        if busy {
            progress_ring(ui, middle, 23., p.header_accent_text);
        }
        if back.clicked() {
            self.send(Command::Previous);
        }
        if play.clicked() {
            self.send(if cancel {
                Command::Stop
            } else {
                Command::Toggle
            });
        }
        if next.clicked() {
            self.send(Command::Next);
        }
        if stop.clicked() {
            self.send(Command::Stop);
        }

        let line = Rect::from_min_max(pos2(zone.left(), zone.bottom() - 26.), zone.max);
        let shown = self.seek.unwrap_or(v.elapsed);
        for (x, align, seconds) in [
            (line.left(), Align2::LEFT_CENTER, shown),
            (line.right(), Align2::RIGHT_CENTER, v.length),
        ] {
            ui.painter().text(
                pos2(x, line.center().y),
                align,
                time(seconds),
                FontId::proportional(12.),
                p.header_muted,
            );
        }
        let track = line.shrink2(vec2(44., 1.));
        let waveform = v.current.as_deref().and_then(|id| v.db.waveform(id));
        ui.scope_builder(UiBuilder::new().max_rect(track), |ui| {
            let seek = widgets::timeline(
                ui,
                track.size(),
                &Timeline {
                    position: shown,
                    length: v.length,
                    enabled: v.length > 0. && v.seekable,
                    waveform: waveform.as_deref(),
                },
            );
            match seek {
                Some(Seek::Preview(seconds)) => self.seek = Some(seconds),
                Some(Seek::Commit(seconds)) => {
                    self.seek = None;
                    self.send(Command::Seek(seconds));
                }
                None => {}
            }
        });
    }

    fn bar_volume(&mut self, ui: &mut Ui, v: &View) {
        let mut level = v.db.volume;
        if widgets::volume(ui, 100., &mut level).changed() {
            self.state.muted = None;
            self.send(Command::Volume(level));
        }
        let label = if v.db.volume > 0. { "Mute" } else { "Unmute" };
        if widgets::icon_button(ui, Icon::Volume(v.db.volume), label, Place::Bar).clicked() {
            self.toggle_mute(v);
        }
    }

    pub(super) fn toggle_mute(&mut self, v: &View) {
        let level = if v.db.volume > 0. {
            self.state.muted = Some(v.db.volume);
            0.
        } else {
            self.state.muted.take().unwrap_or(0.5)
        };
        self.send(Command::Volume(level));
    }

    fn bar_details(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        if !v.playback_response.label().is_empty() {
            line(
                ui,
                RichText::new(v.playback_response.label())
                    .color(p.header_accent_text)
                    .size(13.),
            );
        }
        if v.can_replay_recent && v.track().is_none() {
            ui.horizontal(|ui| {
                if ui.add(action(ui, "Replay least recent song")).clicked() {
                    self.send(Command::ReplayRecent);
                }
            });
        }
        if v.track().is_some() && !v.stream_credit.trim().is_empty() {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 116.).max(100.);
                ui.allocate_ui_with_layout(vec2(width, 28.), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    compact_text(
                        ui,
                        &format!("Stream credit  ·  {}", v.stream_credit),
                        p.header_muted,
                        2,
                    );
                });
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

    /// Like and dislike for one song. Dislike hides a song, so it offers Undo.
    pub(super) fn reactions(&mut self, ui: &mut Ui, song: &Track, v: &View, place: Place) {
        let liked = v.db.is_liked(song);
        let disliked = v.db.is_disliked(song);
        let order = if ui.layout().prefer_right_to_left() {
            [false, true]
        } else {
            [true, false]
        };
        for up in order {
            let selected = if up { liked } else { disliked };
            if widgets::reaction(ui, up, selected, place).clicked() {
                if up {
                    self.send(Command::Like(song.id.clone(), !liked));
                } else {
                    self.dislike(ui.ctx(), song, !disliked);
                }
            }
        }
    }

    pub(super) fn dislike(&mut self, ctx: &Context, song: &Track, disliked: bool) {
        self.send(Command::Dislike(song.id.clone(), disliked));
        if disliked {
            self.toast(
                ctx,
                format!("Disliked {}. It will not play again.", song.title),
                Some(Command::Dislike(song.id.clone(), false)),
            );
        }
    }

    pub(super) fn now_playing(&mut self, ui: &mut Ui, v: &View) {
        widgets::page(ui, "now-playing", |ui| {
            let p = appearance::palette(ui);
            let short = ui.ctx().screen_rect().height() < 680.;
            ui.spacing_mut().item_spacing = Vec2::splat(if short { 12. } else { 18. });
            let padding = if short { 14 } else { 24 };
            Frame::new()
                .fill(p.surface)
                .corner_radius(16)
                .inner_margin(padding)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(8., 6.);
                    let height = if short {
                        164.
                    } else {
                        ((ui.ctx().screen_rect().height() - 500.) * 0.96).clamp(190., 304.)
                    };
                    ui.horizontal_top(|ui| {
                        let song = v.track();
                        let playing = !v.paused && !v.away_paused && !v.playback_response.paused();
                        self.artwork(ui, song, height, playing && song.is_some());
                        ui.add_space(if short { 10. } else { 20. });
                        let width = ui.available_width();
                        ui.allocate_ui_with_layout(
                            vec2(width, height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                if let Some(song) = song {
                                    self.current_song(ui, song, v, playing, short);
                                } else {
                                    self.ready(ui, v);
                                }
                            },
                        );
                    });
                });
            if ui.available_width() >= 690. {
                ui.columns(2, |columns| {
                    self.game_summary(&mut columns[0], v);
                    self.next_summary(&mut columns[1], v);
                });
            } else {
                self.game_summary(ui, v);
                self.next_summary(ui, v);
            }
        });
    }

    fn current_song(&mut self, ui: &mut Ui, song: &Track, v: &View, playing: bool, short: bool) {
        let p = appearance::palette(ui);
        ui.spacing_mut().item_spacing.y = if short { 3. } else { 7. };
        ui.horizontal(|ui| {
            let (mark, _) = ui.allocate_exact_size(vec2(16., 14.), Sense::hover());
            widgets::equalizer(ui, mark, p.accent_text, playing);
            ui.label(
                widgets::bold(if playing { "NOW PLAYING" } else { "PAUSED" }, 11.)
                    .extra_letter_spacing(1.4)
                    .color(p.accent_text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.correction_menu(ui, song, v);
            });
        });
        let width = ui.available_width();
        let mut title = egui::text::LayoutJob::simple(
            song.title.clone(),
            widgets::bold_font(if short { 26. } else { 34. }),
            p.text,
            width,
        );
        title.wrap.max_rows = if short { 1 } else { 2 };
        ui.add(Label::new(title)).on_hover_text(&song.title);
        line(
            ui,
            RichText::new(credit(song))
                .size(if short { 15. } else { 17. })
                .color(p.muted),
        );
        self.song_tags(ui, song, v);
        let reason = if v.current_selection_reason.trim().is_empty() {
            "Your selection"
        } else {
            &v.current_selection_reason
        };
        compact_text(ui, reason, p.muted, if short { 1 } else { 2 });
        self.sound_display(ui, playing, short);
    }

    fn song_tags(&mut self, ui: &mut Ui, song: &Track, v: &View) {
        let facts = self.facts(song, v);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6., 6.);
            if let Some(origin) = &facts.origin {
                widgets::tag(ui, origin, Tone::Accent).on_hover_text("Where this music comes from");
            }
            for kind in &facts.kinds {
                widgets::tag(ui, kind, Tone::Accent);
            }
            widgets::tag(ui, ENERGY[song.energy.min(2) as usize], Tone::Teal)
                .on_hover_text("Song energy");
            if let Some(bpm) = song.bpm {
                widgets::tag(ui, &format!("{bpm:.0} BPM"), Tone::Plain);
            }
            if let Some(language) = facts.language {
                widgets::tag(ui, language.label(), Tone::Plain).on_hover_text("Song language");
            }
            for version in &facts.versions {
                widgets::tag(ui, version.label(), Tone::Warning).on_hover_text(version.detail());
            }
        });
    }

    /// Correct a mislabeled song in one step. Every choice can be undone.
    fn correction_menu(&mut self, ui: &mut Ui, song: &Track, v: &View) {
        let facts = self.facts(song, v);
        ui.menu_button("Not right?", |ui| {
            ui.set_min_width(230.);
            if song.video_id().is_some() {
                if ui
                    .button("Wrong kind of music")
                    .on_hover_text("Skip this upload from now on")
                    .clicked()
                {
                    self.send(Command::WrongMusic(song.id.clone(), true));
                    self.toast(
                        ui.ctx(),
                        "This upload stays out of automatic picks.".into(),
                        Some(Command::WrongMusic(song.id.clone(), false)),
                    );
                    ui.close_menu();
                }
                if let Some(language) = facts.language
                    && ui
                        .button(format!("No more {} songs", language.label()))
                        .clicked()
                {
                    let previous = v.db.language.clone();
                    let mut preferences = previous.clone();
                    if preferences.mode == LanguageMode::Only && preferences.languages.len() > 1 {
                        preferences.languages.remove(&language);
                    } else {
                        if preferences.mode != LanguageMode::Except {
                            preferences.languages.clear();
                        }
                        preferences.mode = LanguageMode::Except;
                        preferences.languages.insert(language);
                    }
                    self.send(Command::SongLanguage(preferences));
                    self.send(Command::Next);
                    self.toast(
                        ui.ctx(),
                        format!("{} songs will be skipped.", language.label()),
                        Some(Command::SongLanguage(previous)),
                    );
                    ui.close_menu();
                }
                for version in &facts.versions {
                    if !v.db.skipped_versions.contains(version)
                        && ui
                            .button(format!("Skip: {}", version.label()))
                            .on_hover_text(version.detail())
                            .clicked()
                    {
                        self.send(Command::SkipVersion(*version, true));
                        self.send(Command::Next);
                        self.toast(
                            ui.ctx(),
                            format!("{} will be skipped.", version.label()),
                            Some(Command::SkipVersion(*version, false)),
                        );
                        ui.close_menu();
                    }
                }
                self.block_channel_button(ui, song);
                ui.separator();
            }
            if ui.button("Edit song details").clicked() {
                self.dialog = Some(Dialog::Edit(song.clone()));
                ui.close_menu();
            }
            if ui.button("Open music filters").clicked() {
                self.tab = Tab::Filters;
                ui.close_menu();
            }
        });
    }

    pub(super) fn block_channel_button(&mut self, ui: &mut Ui, song: &Track) {
        let Some(channel) = Catalog::channel_key(song) else {
            return;
        };
        let name: String = if song.artist.is_empty() {
            "this channel".into()
        } else {
            song.artist.chars().take(32).collect()
        };
        if ui.button(format!("Block {name}")).clicked() {
            self.send(Command::BlockChannel(song.id.clone()));
            self.toast(
                ui.ctx(),
                format!("Blocked {name}."),
                Some(Command::UnblockChannel(channel)),
            );
            ui.close_menu();
        }
    }

    /// The sleeve keeps a fixed footprint while cover art loads. Videos keep
    /// their original proportions. Local covers sit in front of a vinyl record.
    fn artwork(&mut self, ui: &mut Ui, song: Option<&Track>, height: f32, playing: bool) {
        let p = appearance::palette(ui);
        let video = song.is_some_and(|song| song.video_id().is_some());
        let ratio = if video { 16. / 9. } else { 1.28 };
        let height = height.min(ui.available_width() * 0.44 / ratio);
        let (rect, response) = ui.allocate_exact_size(vec2(height * ratio, height), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let cover = song.and_then(|song| self.covers.large(ui.ctx(), song));
        let shown = appearance::animate_bool(
            ui.ctx(),
            ui.id().with(("artwork", song.map(|song| &song.id))),
            cover.is_some(),
        );
        let sleeve = if video {
            ui.painter().rect_filled(rect, 8, p.subtle);
            if shown < 1. {
                draw_play_mark(ui.painter(), rect.center(), height * 0.16, p.muted);
            }
            response.on_hover_text("YouTube video thumbnail");
            rect
        } else {
            let radius = height * 0.47;
            self.record(ui, rect.right_center() - vec2(radius, 0.), radius, playing);
            let sleeve = Rect::from_min_size(rect.min, Vec2::splat(height));
            if shown < 1. {
                self.state.sleeves.paint(ui, song, sleeve);
            } else {
                ui.painter().rect_filled(sleeve, 12, p.subtle);
            }
            sleeve
        };
        if let Some((id, dimensions)) = cover {
            let scale = (sleeve.width() / dimensions.x).min(sleeve.height() / dimensions.y);
            let area = Rect::from_center_size(sleeve.center(), dimensions * scale);
            Image::new((id, area.size()))
                .corner_radius(if video { 0 } else { 12 })
                .tint(Color32::WHITE.gamma_multiply(shown.max(0.02)))
                .paint_at(ui, area);
        }
    }

    fn record(&self, ui: &Ui, center: Pos2, radius: f32, playing: bool) {
        let p = appearance::palette(ui);
        let painter = ui.painter();
        painter.circle_filled(center, radius, p.header);
        for step in 0..14 {
            painter.circle_stroke(
                center,
                radius * (0.46 + 0.038 * step as f32),
                Stroke::new(0.8_f32, p.header_muted.gamma_multiply(0.23)),
            );
        }

        // 33 turns a minute, like the real thing.
        let turning = playing && widgets::lively(ui.ctx());
        let angle = if turning {
            (ui.input(|input| input.time) * 33.3 / 60. % 1.) as f32 * std::f32::consts::TAU
        } else {
            0.6
        };
        for side in [0., std::f32::consts::PI] {
            let points: Vec<_> = (0..=8)
                .map(|step| {
                    center + Vec2::angled(angle + side + step as f32 * 0.05) * radius * 0.78
                })
                .collect();
            painter.add(Shape::line(
                points,
                Stroke::new(radius * 0.3, p.header_text.gamma_multiply(0.07)),
            ));
        }
        if turning {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }

    /// Measured levels from the audio that is really playing, from 45 Hz to 15 kHz.
    fn sound_display(&mut self, ui: &mut Ui, playing: bool, short: bool) {
        if !appearance::animations_enabled(ui.ctx()) {
            return;
        }
        let p = appearance::palette(ui);
        let height = ui
            .available_height()
            .clamp(if short { 28. } else { 42. }, 88.);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let live = widgets::lively(ui.ctx());
        self.state.display_visible = live && playing;
        let now = ui.input(|input| input.time);
        let elapsed = (now - self.state.display_time) as f32;
        self.state.display_time = now;
        #[cfg(test)]
        if self.state.sample {
            self.state.spectrum.rehearse(now as f32);
        } else {
            self.state.spectrum.update(elapsed, live && playing);
        }
        #[cfg(not(test))]
        self.state.spectrum.update(elapsed, live && playing);
        let painter = ui.painter();
        let plot = Rect::from_min_max(
            rect.min + vec2(0., 4.),
            rect.max - vec2(0., if short { 0. } else { 16. }),
        );
        for (label, frequency) in [("100 Hz", 100.), ("1 kHz", 1_000.), ("10 kHz", 10_000.)] {
            if short {
                break;
            }
            painter.text(
                pos2(
                    plot.left() + plot.width() * spectrum::place(frequency),
                    rect.bottom() - 8.,
                ),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(10.),
                p.muted,
            );
        }
        let step = plot.width() / spectrum::BANDS as f32;
        for (index, (level, peak)) in self
            .state
            .spectrum
            .levels()
            .iter()
            .zip(self.state.spectrum.peaks())
            .enumerate()
        {
            let left = plot.left() + step * index as f32 + step * 0.16;
            let width = step * 0.58;
            let bar = |from: f32, to: f32| {
                Rect::from_min_max(
                    pos2(left, plot.bottom() - plot.height() * to),
                    pos2(left + width, plot.bottom() - plot.height() * from),
                )
            };
            let ink = widgets::mix(p.accent_text, p.teal, index as f32 / spectrum::BANDS as f32);
            painter.rect_filled(bar(0., level.max(0.02)), 3, ink);
            if *peak > 0.03 {
                let top = peak.min(1.);
                painter.rect_filled(
                    bar((top - 2. / plot.height()).max(0.), top),
                    0,
                    ink.gamma_multiply(0.65),
                );
            }
        }
        response.on_hover_text("Live sound level by frequency");
        if live && (playing || !self.state.spectrum.settled()) {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }

    fn ready(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ui.add_space((ui.available_height() - 150.).max(0.) * 0.5);
        ui.label(
            widgets::bold("NOW PLAYING", 11.)
                .extra_letter_spacing(1.4)
                .color(p.accent_text),
        );
        let needs_files = v.db.mode == SourceMode::Personal
            && !v.db.songs.iter().any(|song| v.db.in_source(song));
        let busy = Self::loading_music(v);
        let title = if v.discovering {
            "Finding your soundtrack…"
        } else if busy {
            "Preparing your music…"
        } else if !v.retry_message.is_empty() {
            "Waiting to retry"
        } else if !v.playback_error.is_empty() {
            "Playback needs attention"
        } else if needs_files {
            "Add your first songs"
        } else if v.db.plays_in_order() {
            "Your playlist is ready"
        } else if v.db.adaptive && v.db.follows_moments() {
            "Your game soundtrack"
        } else {
            "Ready to play"
        };
        ui.label(
            widgets::bold(
                title,
                if ui.available_width() > 450. {
                    32.
                } else {
                    26.
                },
            )
            .color(p.text),
        );
        if busy {
            ui.horizontal_wrapped(|ui| {
                appearance::busy_indicator(ui);
                ui.label(RichText::new("You can keep browsing while music loads.").color(p.muted));
                if ui.add(action(ui, "Cancel loading")).clicked() {
                    self.send(Command::Stop);
                }
            });
        } else if !v.retry_message.is_empty() {
            ui.label(RichText::new(&v.retry_message).color(p.warning));
        } else if !v.playback_error.is_empty() {
            ui.label(RichText::new(&v.playback_error).color(p.error));
        } else {
            ui.label(
                RichText::new(if needs_files {
                    "Drop a music folder here or choose files from your computer."
                } else if v.db.plays_in_order() {
                    "Play the checked songs in your own order."
                } else if v.db.adaptive && v.db.follows_moments() {
                    "Start playing now. The music will follow the pace of your game."
                } else {
                    "Start a new session or pick a song from your library."
                })
                .color(p.muted),
            );
        }
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            if !busy {
                if needs_files {
                    if ui
                        .add_enabled(!v.scanning, primary(ui, "Choose music"))
                        .clicked()
                    {
                        self.draft = None;
                        self.dialog = Some(Dialog::Add);
                    }
                } else if ui.add(primary(ui, "Play music")).clicked() {
                    self.send(Command::Toggle);
                }
            }
            if ui.add(action(ui, "Browse library")).clicked() {
                self.tab = Tab::Library;
            }
            if v.db.resume.is_some()
                && ui
                    .add_enabled(!busy, action(ui, "Resume last song"))
                    .clicked()
            {
                self.send(Command::ResumePrevious);
            }
        });
        ui.add_space(8.);
    }

    // Fit three queue rows and keep both panels aligned when either one is empty.
    fn summary_body(ui: &mut Ui) -> bool {
        let short = ui.ctx().screen_rect().height() < 680.;
        ui.set_min_height(if short { 132. } else { 156. });
        short
    }

    fn game_summary(&mut self, ui: &mut Ui, v: &View) {
        let (heading, link, destination) = if v.db.plays_in_order() {
            ("Playlist order", "Open playlist", Tab::Playlists)
        } else if !v.db.follows_moments() {
            ("Auto queue", "Queue options", Tab::Queue)
        } else {
            ("Game sync", "Game settings", Tab::Games)
        };
        let (_, settings) = widgets::card_with(ui, Some((heading, link)), |ui| {
            let short = Self::summary_body(ui);
            ui.spacing_mut().item_spacing.y = if short { 4. } else { 10. };
            if v.db.plays_in_order() {
                self.only_playlist_notice(ui, v);
                widgets::note(
                    ui,
                    "To match the game again, open the playlist and change its play order.",
                );
            } else if !v.db.follows_moments() {
                ui.label(widgets::bold(
                    if v.db.auto_queue {
                        "Related songs"
                    } else {
                        "Requests only"
                    },
                    16.,
                ));
                widgets::note(
                    ui,
                    if v.db.auto_queue {
                        "Suggestions follow the current song. Choose Follow game & screen in Queue to use game activity."
                    } else {
                        "Turn on Auto queue to keep playing after your last request."
                    },
                );
            } else {
                games::live_status(ui, v, false);
                self.energy_control(ui, v, false);
            }
        });
        if settings {
            if destination == Tab::Playlists
                && let Some(playlist) = v.db.only()
            {
                self.playlist.choose(&playlist.id);
            }
            self.tab = destination;
        }
    }

    fn next_summary(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let (_, queue) = widgets::card_with(ui, Some(("Up next", "Open queue")), |ui| {
            let short = Self::summary_body(ui);
            if !v.db.plays_in_order() {
                self.only_playlist_notice(ui, v);
            }
            let mut upcoming: Vec<&Track> = Vec::new();
            for id in v
                .next
                .iter()
                .chain(v.db.active_requests().map(|request| &request.id))
                .chain(&v.auto_queue)
            {
                if v.current.as_ref() != Some(id)
                    && !upcoming.iter().any(|song| &song.id == id)
                    && let Some(song) = v.db.playable(id)
                {
                    upcoming.push(song);
                }
                if upcoming.len() == 3 {
                    break;
                }
            }
            if upcoming.is_empty() {
                widgets::note(
                    ui,
                    if v.db.continues() {
                        "Suggestions appear here as you play."
                    } else {
                        "Choose Play next on a song to add a request."
                    },
                );
                if ui
                    .horizontal(|ui| ui.add(action(ui, "Find a song")))
                    .inner
                    .clicked()
                {
                    self.open_search();
                }
            }
            ui.spacing_mut().item_spacing.y = 4.;
            for (index, song) in upcoming.into_iter().enumerate() {
                let request = v.db.active_requests().find(|request| request.id == song.id);
                let detail = match request {
                    Some(request) if request.next => "Your next request",
                    Some(_) => "Your request, when it fits",
                    None if index > 0 => "",
                    None if v.db.plays_in_order() => "Next in your order",
                    None if v.db.only().is_none()
                        && v.db.auto_queue_mode == AutoQueueMode::Related =>
                    {
                        "Related to your current music"
                    }
                    None if !v.db.adaptive => "Matches your energy",
                    None => "Adapts to the game",
                };
                let (row, play) =
                    widgets::row(ui, if short { 40. } else { 48. }, false, |ui, hovered| {
                        self.thumbnail(ui, song, if short { 32. } else { 40. }, false);
                        let width = (ui.available_width() - 52.).max(60.);
                        ui.allocate_ui_with_layout(
                            vec2(width, 34.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                ui.spacing_mut().item_spacing.y = 1.;
                                ui.add_space(2.);
                                line(ui, widgets::bold(&song.title, 14.).color(p.text));
                                let text = if detail.is_empty() {
                                    RichText::new(credit(song)).size(12.).color(p.muted)
                                } else {
                                    RichText::new(detail).size(12.).color(p.accent_text)
                                };
                                line(ui, text);
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if hovered {
                                return transport(ui, Glyph::Play, 30., false)
                                    .on_hover_text("Play now")
                                    .clicked();
                            }
                            if song.duration_secs > 0. {
                                ui.label(
                                    RichText::new(time(song.duration_secs))
                                        .size(12.)
                                        .color(p.muted),
                                );
                            }
                            false
                        })
                        .inner
                    });
                if play
                    || row.double_clicked()
                    || (row.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                {
                    self.send(Command::Play(song.id.clone()));
                }
                row.widget_info(|| {
                    WidgetInfo::labeled(WidgetType::Button, true, format!("Play {}", song.title))
                });
                row.on_hover_text(format!(
                    "{} Double click to play now.",
                    reason_line(v, song)
                ));
            }
        });
        if queue {
            self.tab = Tab::Queue;
        }
    }
}

fn reason_line(v: &View, song: &Track) -> String {
    let reason = queue_reason(v, &song.id).trim_end_matches('.');
    format!("{reason}.")
}

fn bar_line(ui: &mut Ui, text: RichText) {
    ui.add(Label::new(text).truncate().selectable(false));
}

pub(super) fn draw_play_mark(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    painter.add(Shape::convex_polygon(
        vec![
            center + vec2(-0.7, -1.) * size,
            center + vec2(1.1, 0.) * size,
            center + vec2(-0.7, 1.) * size,
        ],
        color,
        Stroke::NONE,
    ));
}

/// Loading is visible around Play itself. With motion off the ring stays still.
fn progress_ring(ui: &Ui, center: Pos2, radius: f32, color: Color32) {
    let moving = widgets::lively(ui.ctx());
    let start = if moving {
        (ui.input(|input| input.time) * 1.1 % 1.) as f32 * std::f32::consts::TAU
    } else {
        -std::f32::consts::FRAC_PI_2
    };
    ui.painter().add(Shape::line(
        (0..=20)
            .map(|step| center + Vec2::angled(start + step as f32 * 0.085) * radius)
            .collect(),
        Stroke::new(2_f32, color),
    ));
    if moving {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}
