//! Bardwidth v0.22.0 | Player bar, now playing page and live sound display.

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

    fn bar_status(v: &View) -> &'static str {
        if v.playback_response.paused() {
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
        } else if v.track().is_some() {
            "NOW PLAYING"
        } else if !v.playback_error.is_empty() && !v.discovering {
            "PLAYBACK NEEDS ATTENTION"
        } else {
            "PLAYER"
        }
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
                let side = (width * 0.27).clamp(214., 330.);
                let (left, rest) = bar.split_left_right_at_x(bar.left() + side);
                let (center, right) = rest.split_left_right_at_x(bar.right() - 206.);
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
        let response = ui
            .allocate_ui_with_layout(vec2(width, 56.), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 3.;
                ui.add(
                    Label::new(widgets::bold(Self::bar_status(v), 10.5).color(p.header_muted))
                        .selectable(false),
                );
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
                        RichText::new(subtitle(song))
                            .color(p.header_muted)
                            .size(13.),
                    );
                } else if v.loading.is_none() && !v.discovering && !v.playback_error.is_empty() {
                    bar_line(
                        ui,
                        RichText::new(&v.playback_error)
                            .color(p.header_muted)
                            .size(13.),
                    );
                }
            })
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
        let cancel = v.current.is_none()
            && !v.playback_response.paused()
            && (v.discovering || v.loading.is_some() || v.pending_playback);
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
        let busy = v.discovering
            || v.loading.is_some()
            || v.pending_playback
            || v.preparing_local.is_some();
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
            widgets::card(ui, "", |ui| {
                if let Some(song) = v.track() {
                    self.current_song(ui, song, v);
                } else {
                    self.ready(ui, v);
                }
            });
            if ui.available_width() >= 640. {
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

    fn current_song(&mut self, ui: &mut Ui, song: &Track, v: &View) {
        let p = appearance::palette(ui);
        let playing = !v.paused && !v.away_paused && !v.playback_response.paused();
        let wide = ui.available_width() >= 760.;
        // A short window keeps the energy control visible below the song.
        let short = ui.ctx().screen_rect().height() < 680.;
        let height = match (wide, short) {
            (_, true) => 120.,
            (true, false) => 156.,
            (false, false) => 136.,
        };
        ui.horizontal_top(|ui| {
            self.artwork(ui, song, height, playing);
            ui.add_space(12.);
            let width = ui.available_width();
            ui.allocate_ui_with_layout(vec2(width, height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 5.;
                ui.horizontal(|ui| {
                    ui.set_height(14.);
                    let (mark, _) = ui.allocate_exact_size(vec2(14., 12.), Sense::hover());
                    widgets::equalizer(ui, mark, p.accent_text, playing);
                    ui.label(
                        widgets::bold(if playing { "NOW PLAYING" } else { "PAUSED" }, 11.)
                            .color(p.muted),
                    );
                });
                let mut title = egui::text::LayoutJob::simple(
                    song.title.clone(),
                    widgets::bold_font(if wide { 24. } else { 21. }),
                    p.text,
                    width,
                );
                title.wrap.max_rows = 2;
                ui.add(Label::new(title)).on_hover_text(&song.title);
                line(ui, RichText::new(credit(song)).size(15.).color(p.muted));
                self.song_tags(ui, song, v);
                let reason = if v.current_selection_reason.trim().is_empty() {
                    "Your selection"
                } else {
                    &v.current_selection_reason
                };
                compact_text(ui, reason, p.muted, if wide { 2 } else { 1 });
                ui.horizontal(|ui| {
                    self.reactions(ui, song, v, Place::Page);
                    self.correction_menu(ui, song, v);
                });
            });
        });
        self.sound_display(ui, playing, short);
        if !v.stream_credit.trim().is_empty() {
            ui.horizontal_wrapped(|ui| {
                compact_text(
                    ui,
                    &format!("Stream credit  ·  {}", v.stream_credit),
                    p.muted,
                    2,
                );
                if ui.small_button("Copy credit").clicked() {
                    ui.ctx().copy_text(v.stream_credit.clone());
                }
            });
        }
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

    /// Large artwork that fades between songs. A record turns when a file has no cover.
    fn artwork(&mut self, ui: &mut Ui, song: &Track, height: f32, playing: bool) {
        let p = appearance::palette(ui);
        let video = song.video_id().is_some();
        let size = vec2(if video { height * 16. / 9. } else { height }, height);
        let size = size * (ui.available_width() * 0.46 / size.x).min(1.);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let cover = self.covers.large(ui.ctx(), song);
        let shown = appearance::animate_bool(
            ui.ctx(),
            ui.id().with(("artwork", &song.id)),
            cover.is_some(),
        );
        ui.painter().rect_filled(rect, 6, p.subtle);
        if shown < 1. {
            if video {
                draw_play_mark(ui.painter(), rect.center(), rect.height() * 0.16, p.muted);
            } else {
                self.record(ui, rect.center(), rect.height() * 0.44, song, playing);
            }
        }
        if let Some((id, dimensions)) = cover {
            let scale = (size.x / dimensions.x).min(size.y / dimensions.y);
            let area = Rect::from_center_size(rect.center(), dimensions * scale);
            Image::new((id, area.size()))
                .corner_radius(if video { 0 } else { 6 })
                .tint(Color32::WHITE.gamma_multiply(shown.max(0.02)))
                .paint_at(ui, area);
        }
        if video {
            response.on_hover_text("YouTube video thumbnail");
        }
    }

    fn record(&self, ui: &Ui, center: Pos2, radius: f32, song: &Track, playing: bool) {
        let p = appearance::palette(ui);
        let tone = [p.teal, p.navy, p.accent][song.energy.min(2) as usize];
        let painter = ui.painter();
        painter.circle_filled(center, radius, p.header);
        for step in 0..5 {
            painter.circle_stroke(
                center,
                radius * (0.5 + 0.1 * step as f32),
                Stroke::new(0.8_f32, p.header_muted.gamma_multiply(0.28)),
            );
        }
        painter.circle_filled(center, radius * 0.36, tone);
        painter.circle_filled(center, radius * 0.06, p.surface);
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
        painter.circle_filled(
            center + Vec2::angled(angle) * radius * 0.24,
            radius * 0.035,
            p.surface.gamma_multiply(0.75),
        );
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
        ui.add_space(4.);
        let (rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), if short { 44. } else { 68. }),
            Sense::hover(),
        );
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
        painter.rect_filled(rect, 5, p.subtle);
        let plot = Rect::from_min_max(
            rect.min + vec2(12., 8.),
            rect.max - vec2(12., if short { 6. } else { 16. }),
        );
        for step in 0..3 {
            let y = plot.top() + plot.height() * step as f32 / 3.;
            painter.hline(plot.x_range(), y, Stroke::new(1_f32, p.rule));
        }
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
            let width = step * 0.68;
            let bar = |from: f32, to: f32| {
                Rect::from_min_max(
                    pos2(left, plot.bottom() - plot.height() * to),
                    pos2(left + width, plot.bottom() - plot.height() * from),
                )
            };
            painter.rect_filled(bar(0., level.max(0.02)), 1, p.accent);
            if *peak > 0.03 {
                let top = peak.min(1.);
                painter.rect_filled(
                    bar((top - 2. / plot.height()).max(0.), top),
                    0,
                    p.accent_text.gamma_multiply(0.55),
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
        ui.add_space(8.);
        let busy = v.discovering
            || v.loading.is_some()
            || v.pending_playback
            || v.preparing_local.is_some();
        let title = if v.discovering {
            "Finding your soundtrack…"
        } else if busy {
            "Preparing your music…"
        } else if !v.retry_message.is_empty() {
            "Waiting to retry"
        } else if !v.playback_error.is_empty() {
            "Playback needs attention"
        } else {
            "Ready for your next session"
        };
        ui.label(widgets::bold(title, 24.).color(p.text));
        if busy {
            ui.horizontal(|ui| {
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
                RichText::new("Press Play to find a soundtrack, or search for music you love.")
                    .color(p.muted),
            );
        }
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!busy, primary(ui, "Play music")).clicked() {
                self.send(Command::Toggle);
            }
            if ui.add(action(ui, "Search")).clicked() {
                self.open_search();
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

    fn game_summary(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let (_, settings) = widgets::card_with(ui, Some(("Game sync", "Game settings")), |ui| {
            capture_attention(ui, v);
            let game = v.game.as_deref().unwrap_or(if v.db.adaptive {
                "Waiting for a game"
            } else {
                "You choose the energy"
            });
            line(ui, RichText::new(game).size(15.).color(p.text));
            let mood = v
                .live_reading
                .mood
                .filter(|mood| *mood != Mood::Any)
                .map(Mood::label)
                .unwrap_or_else(|| ENERGY[v.energy.min(2) as usize]);
            ui.horizontal(|ui| {
                ui.label(widgets::bold(mood, 20.).color(p.accent_text));
                if !v.live_reading.activity.is_empty() {
                    compact_text(ui, v.live_reading.activity, p.muted, 1);
                }
            });
            // One control answers one question: who decides the energy.
            let current = if v.db.adaptive { 3 } else { v.energy.min(2) };
            if let Some(choice) = widgets::segmented(
                ui,
                "energy",
                current,
                &[
                    (3, "Auto", "Match music to the active game"),
                    (0, ENERGY[0], "Keep music calm and turn off Auto"),
                    (1, ENERGY[1], "Keep music steady and turn off Auto"),
                    (2, ENERGY[2], "Keep music intense and turn off Auto"),
                ],
            ) {
                self.send(if choice == 3 {
                    Command::Adaptive(true)
                } else {
                    Command::Level(choice)
                });
            }
            CollapsingHeader::new("Detection details")
                .id_salt("live-detection-details")
                .show(ui, |ui| {
                    ui.label(v.capture_status.label())
                        .on_hover_text(v.capture_status.detail());
                    ui.label(v.adaptive_response.label());
                    if !v.live_reading.status.is_empty() {
                        ui.label(v.live_reading.status);
                    }
                    if !v.live_reading.source.is_empty() {
                        ui.label(format!("Source: {}", v.live_reading.source));
                    }
                    if let Some(ready) = v.league_signal_ready {
                        ui.label(if ready {
                            "Following League match data"
                        } else {
                            "League match data unavailable"
                        });
                    }
                });
        });
        if settings {
            self.tab = Tab::Games;
        }
    }

    fn next_summary(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let (_, queue) = widgets::card_with(ui, Some(("Up next", "Open queue")), |ui| {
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
                ui.label(
                    RichText::new(if v.db.auto_queue {
                        "The next suggestion appears when music starts."
                    } else {
                        "Choose Play next on any song to add a request."
                    })
                    .color(p.muted),
                );
            }
            ui.spacing_mut().item_spacing.y = 4.;
            for (index, song) in upcoming.into_iter().enumerate() {
                let request = v.db.active_requests().find(|request| request.id == song.id);
                let detail = match request {
                    Some(request) if request.next => "Your next request",
                    Some(_) => "Your request, when it fits",
                    None if index > 0 => "",
                    None if v.db.auto_queue_mode == AutoQueueMode::Related => {
                        "Related to your current music"
                    }
                    None if !v.db.adaptive => "Matches your energy",
                    None => "Adapts to the game",
                };
                let (row, _) = widgets::row(ui, 44., false, |ui, _| {
                    self.thumbnail(ui, song, 36., false);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.add_space(2.);
                        line(ui, widgets::bold(&song.title, 14.).color(p.text));
                        let text = if detail.is_empty() {
                            RichText::new(credit(song)).size(12.).color(p.muted)
                        } else {
                            RichText::new(detail).size(12.).color(p.accent_text)
                        };
                        line(ui, text);
                    });
                });
                if row.double_clicked() {
                    self.send(Command::Play(song.id.clone()));
                }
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
