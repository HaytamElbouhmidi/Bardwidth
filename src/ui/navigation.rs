//! Bardwidth v0.21.0 | A focused player and task-based desktop navigation.
use super::*;

impl Tab {
    fn destination(self) -> Self {
        match self {
            Self::Folders | Self::Filters => Self::Library,
            Self::Profiles => Self::Games,
            other => other,
        }
    }

    fn heading(self) -> (&'static str, &'static str) {
        match self {
            Self::NowPlaying => ("Now playing", "Your soundtrack, in the moment."),
            Self::Library | Self::Folders | Self::Filters => {
                ("Library", "Your music, folders and listening preferences.")
            }
            Self::Playlists => (
                "Playlists",
                "Import a playlist and make it part of your soundtrack.",
            ),
            Self::Queue => (
                "Queue",
                "Choose what plays next, or let Bardwidth follow the moment.",
            ),
            Self::Games | Self::Profiles => (
                "Game sync",
                "Choose what Bardwidth follows and how the music responds.",
            ),
            Self::Settings => ("Settings", "Make Bardwidth work the way you like."),
        }
    }
}

fn surface(ui: &Ui) -> Frame {
    let p = appearance::palette(ui);
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1_f32, p.rule))
        .corner_radius(8)
        .inner_margin(16)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

fn nav_icon(ui: &Ui, tab: Tab, center: Pos2, ink: Color32) {
    let painter = ui.painter();
    let stroke = Stroke::new(1.6_f32, ink);
    let point = |x, y| center + vec2(x, y);
    match tab {
        Tab::NowPlaying => {
            for (x, height) in [(-7., 4.), (-2., 9.), (3., 6.), (8., 3.)] {
                painter.line_segment([point(x, -height), point(x, height)], stroke);
            }
        }
        Tab::Library => {
            for x in [-7., -1., 5.] {
                painter.rect_stroke(
                    Rect::from_min_size(point(x, -8.), vec2(4., 16.)),
                    1,
                    stroke,
                    StrokeKind::Inside,
                );
            }
        }
        Tab::Playlists => {
            for y in [-6., 0., 6.] {
                painter.line_segment([point(-9., y), point(0., y)], stroke);
            }
            painter.line_segment([point(6., -8.), point(6., 5.)], stroke);
            painter.line_segment([point(6., -8.), point(10., -6.)], stroke);
            painter.circle_filled(point(3., 6.), 3., ink);
        }
        Tab::Queue => {
            for y in [-6., 0., 6.] {
                painter.circle_filled(point(-8., y), 1.5, ink);
                painter.line_segment([point(-2., y), point(9., y)], stroke);
            }
        }
        Tab::Games => {
            painter.rect_stroke(
                Rect::from_center_size(center, vec2(22., 15.)),
                5,
                stroke,
                StrokeKind::Inside,
            );
            painter.line_segment([point(-7., 0.), point(-1., 0.)], stroke);
            painter.line_segment([point(-4., -3.), point(-4., 3.)], stroke);
            painter.circle_filled(point(5., -2.), 1.4, ink);
            painter.circle_filled(point(8., 2.), 1.4, ink);
        }
        Tab::Settings => {
            painter.circle_stroke(center, 6., stroke);
            painter.circle_stroke(center, 2., stroke);
            for i in 0..8 {
                let direction = Vec2::angled(i as f32 * std::f32::consts::TAU / 8.);
                painter.line_segment([center + direction * 6., center + direction * 9.], stroke);
            }
        }
        _ => {}
    }
}

impl App {
    pub(super) fn header(&mut self, ctx: &Context, v: &View) {
        let p = appearance::current(ctx);
        TopBottomPanel::top("brand")
            .frame(
                Frame::new()
                    .fill(p.header)
                    .inner_margin(Margin::symmetric(20, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(32., 32.), Sense::hover());
                    for (i, &h) in BARS.iter().enumerate() {
                        let x = rect.left() + 3. + 6. * i as f32;
                        let height = h as f32 * 0.32;
                        ui.painter().line_segment(
                            [
                                pos2(x, rect.center().y - height),
                                pos2(x, rect.center().y + height),
                            ],
                            Stroke::new(3_f32, p.header_accent_text),
                        );
                    }
                    ui.label(
                        RichText::new("Bardwidth")
                            .size(23.)
                            .strong()
                            .color(p.header_text),
                    );
                    ui.label(
                        RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                            .size(12.)
                            .color(p.header_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button(RichText::new("+  Add music").strong(), |ui| {
                            if ui
                                .add_enabled(!v.scanning, Button::new("Local files or folders"))
                                .clicked()
                            {
                                self.draft = None;
                                self.dialog = Some(Dialog::Add);
                                ui.close_menu();
                            }
                            if ui.button("YouTube song").clicked() {
                                self.link_dialog();
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(!v.importing_playlist, Button::new("YouTube playlist"))
                                .clicked()
                            {
                                self.playlist_dialog();
                                ui.close_menu();
                            }
                        });
                        let status = if v.db.adaptive {
                            "Game sync on"
                        } else {
                            "Manual energy"
                        };
                        if ui
                            .add(
                                Button::new(RichText::new(status).size(12.).color(p.header_muted))
                                    .frame(false),
                            )
                            .on_hover_text("Open game detection and soundtrack rules")
                            .clicked()
                        {
                            self.tab = Tab::Games;
                        }
                    });
                });
            });
    }

    pub(super) fn navigation(&mut self, ctx: &Context, v: &View) {
        let p = appearance::current(ctx);
        let width = if ctx.screen_rect().width() < 1080. {
            176.
        } else {
            196.
        };
        SidePanel::left("navigation")
            .resizable(false)
            .exact_width(width)
            .frame(
                Frame::new()
                    .fill(p.surface)
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt("navigation-scroll")
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        for (group, entries) in [
                            (
                                "MUSIC",
                                vec![
                                    (Tab::NowPlaying, "Now playing"),
                                    (Tab::Library, "Library"),
                                    (Tab::Playlists, "Playlists"),
                                    (Tab::Queue, "Queue"),
                                ],
                            ),
                            ("GAME", vec![(Tab::Games, "Game sync")]),
                            ("APP", vec![(Tab::Settings, "Settings")]),
                        ] {
                            ui.label(RichText::new(group).size(10.).strong().color(p.muted));
                            ui.add_space(2.);
                            for (tab, title) in entries {
                                let selected = self.tab.destination() == tab;
                                let id = ui.make_persistent_id(("destination", tab));
                                let selected_amount = appearance::animate_bool(ctx, id, selected);
                                let fill = mix(p.surface, p.pale, selected_amount);
                                let response = ui.add_sized(
                                    [ui.available_width(), 40.],
                                    Button::new("")
                                        .fill(fill)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(6),
                                );
                                response.widget_info(|| {
                                    WidgetInfo::selected(
                                        WidgetType::SelectableLabel,
                                        true,
                                        selected,
                                        title,
                                    )
                                });
                                let hover = appearance::animate_bool(
                                    ctx,
                                    id.with("hover"),
                                    response.hovered(),
                                );
                                if hover > 0. && !selected {
                                    ui.painter().rect_filled(
                                        response.rect,
                                        6,
                                        mix(p.surface, p.subtle, hover),
                                    );
                                }
                                let ink = if selected { p.accent_text } else { p.text };
                                if selected_amount > 0. {
                                    let rail = Rect::from_min_size(
                                        response.rect.left_center()
                                            + vec2(0., -10. * selected_amount),
                                        vec2(3., 20. * selected_amount),
                                    );
                                    ui.painter().rect_filled(rail, 2, p.accent);
                                }
                                nav_icon(ui, tab, response.rect.left_center() + vec2(22., 0.), ink);
                                ui.painter().text(
                                    response.rect.left_center() + vec2(42., 0.),
                                    Align2::LEFT_CENTER,
                                    title,
                                    FontId::proportional(14.),
                                    ink,
                                );
                                if response.has_focus() {
                                    ui.painter().rect_stroke(
                                        response.rect.shrink(1.),
                                        6,
                                        Stroke::new(1.5_f32, p.accent_text),
                                        StrokeKind::Inside,
                                    );
                                }
                                if response.clicked() {
                                    self.tab = tab;
                                    if tab == Tab::Settings {
                                        self.send(Command::RefreshOutputDevices);
                                    }
                                }
                            }
                            ui.add_space(12.);
                        }
                        ui.separator();
                        ui.add_space(6.);
                        ui.label(RichText::new("Music source").size(12.).color(p.muted));
                        let label = match v.db.mode {
                            SourceMode::Personal => "Local music",
                            SourceMode::YouTube => "YouTube",
                            SourceMode::Both => "Local + YouTube",
                        };
                        ComboBox::from_id_salt("music-source")
                            .width(ui.available_width())
                            .truncate()
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                for (mode, title) in [
                                    (SourceMode::Both, "Local + YouTube"),
                                    (SourceMode::Personal, "Local music"),
                                    (SourceMode::YouTube, "YouTube"),
                                ] {
                                    if ui.selectable_label(v.db.mode == mode, title).clicked() {
                                        self.search = Search::default();
                                        self.send(Command::Mode(mode));
                                    }
                                }
                            });
                    });
            });
    }

    pub(super) fn content(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let (title, description) = self.tab.heading();
        ui.label(RichText::new(title).size(26.).strong().color(p.text));
        ui.label(RichText::new(description).size(13.).color(p.muted));
        ui.add_space(8.);
        self.notices(ui, v);
        let family = self.tab.destination();
        if family == Tab::Library {
            ui.horizontal_wrapped(|ui| {
                for (tab, label, hint) in [
                    (
                        Tab::Library,
                        "Songs",
                        "Search and play your available music",
                    ),
                    (
                        Tab::Folders,
                        "Music folders",
                        "Link folders and rescan local files",
                    ),
                    (
                        Tab::Filters,
                        "Music filters",
                        "Categories, likes and excluded music",
                    ),
                ] {
                    if ui
                        .selectable_label(self.tab == tab, label)
                        .on_hover_text(hint)
                        .clicked()
                    {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(8.);
        } else if family == Tab::Games {
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in [(Tab::Games, "Detection"), (Tab::Profiles, "Game rules")] {
                    if ui.selectable_label(self.tab == tab, label).clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(8.);
        } else if family == Tab::Settings {
            self.settings_navigation(ui);
        }
        // A finite fade marks a page change without moving any controls.
        let now = ui.input(|input| input.time);
        let key = (self.tab, self.settings_section);
        let id = ui.make_persistent_id("page-transition");
        let start = ui.ctx().data_mut(|data| {
            let previous = data.get_temp::<((Tab, SettingsSection), f64)>(id);
            let start = previous
                .filter(|(old, _)| *old == key)
                .map_or(now, |(_, time)| time);
            data.insert_temp(id, (key, start));
            start
        });
        let progress = ((now - start) / 0.16).clamp(0., 1.) as f32;
        ui.scope(|ui| {
            if appearance::animations_enabled(ui.ctx()) && progress < 1. {
                ui.set_opacity(0.72 + 0.28 * progress);
                ui.ctx().request_repaint();
            }
            match self.tab {
                Tab::NowPlaying => self.now_playing(ui, v),
                Tab::Library => self.library(ui, v),
                Tab::Playlists => self.playlists(ui, v),
                Tab::Queue => self.queue(ui, v),
                Tab::Filters => self.filters(ui, v),
                Tab::Folders => self.folders(ui, v),
                Tab::Games => self.games(ui, v),
                Tab::Settings => self.settings(ui, v),
                Tab::Profiles => {
                    if let Some(command) = self.profiles.show(ui, v) {
                        self.send(command);
                    }
                }
            }
        });
    }

    fn notices(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        #[cfg(any(windows, target_os = "linux", test))]
        if let crate::update::Status::Available(release) = &self.updates.status
            && !(self.tab == Tab::Settings && self.settings_section == SettingsSection::Updates)
        {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    p.accent_text,
                    format!("Version {} is available", release.version),
                );
                if ui.small_button("View update").clicked() {
                    self.tab = Tab::Settings;
                    self.settings_section = SettingsSection::Updates;
                }
            });
        }
        if v.importing_playlist {
            ui.horizontal(|ui| {
                appearance::busy_indicator(ui);
                ui.label("Importing playlist…");
                if ui.small_button("Cancel").clicked() {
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
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&v.message).size(13.).color(p.accent_text));
                        if ui.small_button("Dismiss").clicked() {
                            self.send(Command::ClearNotice);
                        }
                    });
                });
        }
    }

    fn now_playing(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ScrollArea::vertical()
            .id_salt("now-playing")
            .show(ui, |ui| {
                surface(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(song) = v.track() {
                        ui.horizontal(|ui| {
                            self.thumbnail(
                                ui,
                                song,
                                if ui.available_width() < 800. {
                                    88.
                                } else {
                                    112.
                                },
                                false,
                            );
                            ui.add_space(12.);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 6.;
                                ui.label(caption(
                                    ui,
                                    if v.paused || v.away_paused || v.playback_response.paused() {
                                        "PAUSED"
                                    } else {
                                        "YOUR SOUNDTRACK"
                                    },
                                ));
                                line(
                                    ui,
                                    RichText::new(&song.title).size(27.).strong().color(p.text),
                                );
                                line(ui, RichText::new(credit(song)).size(16.).color(p.muted));
                                ui.label(
                                    RichText::new(details(song)).size(13.).color(p.accent_text),
                                );
                            });
                        });
                        CollapsingHeader::new("Why this song")
                            .id_salt("current-song-reason")
                            .show(ui, |ui| {
                                ui.label(if v.current_selection_reason.trim().is_empty() {
                                    "Your selection"
                                } else {
                                    &v.current_selection_reason
                                });
                            });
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
                    } else {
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
                        ui.label(RichText::new(title).size(25.).strong());
                        if busy {
                            ui.horizontal(|ui| {
                                appearance::busy_indicator(ui);
                                ui.label(
                                    RichText::new("You can keep browsing while music loads.")
                                        .color(p.muted),
                                );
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
                                RichText::new(
                                    "Press Play to find a soundtrack, or add music you love.",
                                )
                                .color(p.muted),
                            );
                        }
                        ui.add_space(8.);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    !v.discovering
                                        && !v.pending_playback
                                        && v.loading.is_none()
                                        && v.preparing_local.is_none(),
                                    primary(ui, "Play music"),
                                )
                                .clicked()
                            {
                                self.send(Command::Toggle);
                            }
                            if ui.add(action(ui, "Browse library")).clicked() {
                                self.tab = Tab::Library;
                            }
                            if v.db.resume.is_some()
                                && ui
                                    .add_enabled(
                                        !v.pending_playback
                                            && !v.discovering
                                            && v.loading.is_none()
                                            && v.preparing_local.is_none(),
                                        action(ui, "Resume last song"),
                                    )
                                    .clicked()
                            {
                                self.send(Command::ResumePrevious);
                            }
                        });
                        ui.add_space(8.);
                    }
                });
                ui.add_space(8.);
                if ui.available_width() >= 720. {
                    ui.columns(2, |columns| {
                        self.game_summary(&mut columns[0], v);
                        self.next_summary(&mut columns[1], v);
                    });
                } else {
                    self.game_summary(ui, v);
                    ui.add_space(8.);
                    self.next_summary(ui, v);
                }
            });
    }

    fn game_summary(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        surface(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Game sync").size(18.).strong().color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut active = v.db.adaptive;
                    if ui
                        .checkbox(&mut active, "Auto")
                        .on_hover_text("Match music to the active game")
                        .changed()
                    {
                        self.send(Command::Adaptive(active));
                    }
                });
            });
            capture_attention(ui, v);
            let game = v.game.as_deref().unwrap_or(if v.db.adaptive {
                "Waiting for a game"
            } else {
                "Choose your energy"
            });
            line(ui, RichText::new(game).size(16.).strong());
            let mood = v
                .live_reading
                .mood
                .filter(|mood| *mood != Mood::Any)
                .map(Mood::label)
                .unwrap_or_else(|| ENERGY[v.energy.min(2) as usize]);
            ui.label(RichText::new(mood).size(22.).strong().color(p.accent_text));
            if !v.live_reading.activity.is_empty() {
                compact_text(ui, v.live_reading.activity, p.muted, 1);
            }
            ui.horizontal_wrapped(|ui| {
                for (index, label) in ENERGY.iter().enumerate() {
                    if ui
                        .selectable_label(!v.db.adaptive && v.energy as usize == index, *label)
                        .on_hover_text("Use a fixed energy level and turn off Auto")
                        .clicked()
                    {
                        self.send(Command::Level(index as u8));
                    }
                }
            });
            if ui.add(action(ui, "Game settings")).clicked() {
                self.tab = Tab::Games;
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
    }

    fn next_summary(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        surface(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Up next").size(18.).strong().color(p.text));
            if let Some(next) = v.next.as_deref().and_then(|id| v.db.playable(id)) {
                ui.horizontal(|ui| {
                    self.thumbnail(ui, next, 48., false);
                    ui.vertical(|ui| {
                        line(
                            ui,
                            RichText::new(&next.title).size(16.).strong().color(p.text),
                        );
                        line(ui, RichText::new(credit(next)).size(13.).color(p.muted));
                    });
                });
                ui.label(RichText::new(details(next)).size(13.).color(p.muted));
                let request = v.db.active_requests().find(|request| request.id == next.id);
                let detail = match request {
                    Some(request) if request.next => "Your next request",
                    Some(_) => "Your request · When it fits",
                    None if v.db.auto_queue_mode == AutoQueueMode::Related => {
                        "Suggestion based on your current music"
                    }
                    None if !v.db.adaptive => "Suggestion matches your energy",
                    None => "Suggestion adapts to the game",
                };
                ui.label(RichText::new(detail).size(12.).color(p.accent_text))
                    .on_hover_text(queue_reason(v, &next.id));
            } else {
                ui.label(
                    RichText::new(if v.db.auto_queue {
                        "The next suggestion appears when music starts."
                    } else {
                        "Choose Play next on any song to add a request."
                    })
                    .color(p.muted),
                );
            }
            ui.add_space(4.);
            if ui.add(action(ui, "Open queue")).clicked() {
                self.tab = Tab::Queue;
            }
        });
    }
}
