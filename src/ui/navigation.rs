//! Bardwidth v1.0.0 | Global search, playback context and desktop navigation.
use super::*;

impl Tab {
    fn destination(self) -> Self {
        match self {
            Self::Folders | Self::Filters => Self::Library,
            Self::History => Self::Queue,
            Self::Profiles => Self::Games,
            other => other,
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::NowPlaying => "Now playing",
            Self::Library | Self::Folders | Self::Filters => "Library",
            Self::Playlists => "Playlists",
            Self::Queue | Self::History => "Queue",
            Self::Find => "Search",
            Self::Games | Self::Profiles => "Game sync",
            Self::Settings => "Settings",
        }
    }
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

/// Describe what will actually choose the next song. An ordered playlist or
/// a related queue can take precedence over the saved game preference.
fn playback_context(v: &View) -> (&'static str, &'static str, Tab) {
    if v.db.plays_in_order() {
        (
            "Playlist order",
            "The playlist plays in your order. Open Playlists to change it.",
            Tab::Playlists,
        )
    } else if !v.db.continues() {
        (
            "Auto queue off",
            "Open Queue to turn automatic suggestions back on.",
            Tab::Queue,
        )
    } else if !v.db.follows_moments() {
        (
            "Related songs",
            "Suggestions follow the current song. Change this in Queue.",
            Tab::Queue,
        )
    } else if !v.db.adaptive {
        (
            "Fixed energy",
            "One energy level is selected. Open Game sync to change it.",
            Tab::Games,
        )
    } else if v.game.is_none() {
        (
            "Waiting for game",
            "Game sync is on. Open Game sync to choose which games to follow.",
            Tab::Games,
        )
    } else {
        (
            "Game sync on",
            "See the current game activity and change music energy.",
            Tab::Games,
        )
    }
}

impl App {
    pub(super) fn header(&mut self, ctx: &Context, v: &View) {
        let p = appearance::current(ctx);
        TopBottomPanel::top("brand")
            .show_separator_line(false)
            .frame(Frame::new().fill(p.canvas).inner_margin(Margin {
                left: widgets::PAGE_MARGIN,
                right: widgets::PAGE_MARGIN,
                top: if ctx.screen_rect().height() < 680. {
                    10
                } else {
                    16
                },
                bottom: 0,
            }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 346.).clamp(180., 470.);
                    self.search_field(ui, width);
                    #[cfg(test)]
                    if self.state.sample {
                        ui.label(RichText::new("Sample data").size(12.).color(p.muted));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        egui::menu::menu_custom_button(
                            ui,
                            primary(ui, "+  Add music").min_size(vec2(110., 36.)),
                            |ui| {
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
                                    .add_enabled(
                                        !v.importing_playlist,
                                        Button::new("YouTube playlist"),
                                    )
                                    .clicked()
                                {
                                    self.add_playlist();
                                    ui.close_menu();
                                }
                            },
                        );
                        ui.add_space(12.);
                        let (status, help, tab) = playback_context(v);
                        let response = ui.add(
                            Button::new(RichText::new(status).size(13.).color(p.muted))
                                .frame(false),
                        );
                        let center = response.rect.left_center() - vec2(10., 0.);
                        let dot = if v.db.adaptive && v.db.follows_moments() && v.game.is_some() {
                            p.accent_text
                        } else {
                            p.muted
                        };
                        ui.painter().circle_filled(center, 3.5, dot);
                        if widgets::explain(response, status, help).clicked() {
                            if tab == Tab::Playlists
                                && let Some(playlist) = v.db.only()
                            {
                                self.playlist.choose(&playlist.id);
                            }
                            self.tab = tab;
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
            206.
        };
        let compact = ctx.screen_rect().height() < 680.;
        let (height, gap) = if compact { (36., 3.) } else { (42., 5.) };
        SidePanel::left("navigation")
            .resizable(false)
            .exact_width(width)
            .frame(
                Frame::new()
                    .fill(p.surface)
                    .inner_margin(Margin::symmetric(12, 14)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt("navigation-scroll")
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = gap;
                        ui.horizontal(|ui| {
                            ui.add_space(4.);
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(32.), Sense::hover());
                            let logo = self.state.logo.get_or_insert_with(|| {
                                let icon = super::icon();
                                let size = [icon.width as usize, icon.height as usize];
                                let image = ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
                                ctx.load_texture("Bardwidth", image, TextureOptions::LINEAR)
                            });
                            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                            ui.painter().image(logo.id(), rect, uv, Color32::WHITE);
                            ui.label(widgets::bold("Bardwidth", 20.).color(p.text))
                                .on_hover_text(format!("Bardwidth {}", crate::DISPLAY_VERSION));
                        });
                        ui.add_space(if compact { 14. } else { 26. });
                        for tab in [
                            Tab::NowPlaying,
                            Tab::Library,
                            Tab::Playlists,
                            Tab::Queue,
                            Tab::Games,
                        ] {
                            if tab == Tab::Games {
                                ui.add_space(gap);
                            }
                            self.nav_item(ui, tab, height);
                        }

                        // Keep the two playback filters and Settings within reach even at 960 × 600.
                        ui.add_space((ui.available_height() - height - 122. - 8. * gap).max(12.));
                        ui.separator();
                        ui.add_space(5.);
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
                        // The language choice is worth finding before a song needs correcting.
                        ui.add_space(4.);
                        ui.label(RichText::new("Song language").size(12.).color(p.muted));
                        if language_button(ui, &v.db.language.summary()).clicked() {
                            self.tab = Tab::Filters;
                            self.state.show_languages = true;
                        }

                        ui.add_space(gap);
                        self.nav_item(ui, Tab::Settings, height);
                    });
            });
    }

    fn nav_item(&mut self, ui: &mut Ui, tab: Tab, height: f32) {
        let p = appearance::palette(ui);
        let title = tab.heading();
        let selected = self.tab.destination() == tab;
        let id = ui.make_persistent_id(("destination", tab));
        let selected_amount = appearance::animate_bool(ui.ctx(), id, selected);
        let fill = widgets::mix(p.surface, p.pale, selected_amount);
        let response = ui.add_sized(
            [ui.available_width(), height],
            Button::new("")
                .fill(fill)
                .stroke(Stroke::NONE)
                .corner_radius(9),
        );
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, title)
        });
        let hover = appearance::animate_bool(ui.ctx(), id.with("hover"), response.hovered());
        if hover > 0. && !selected {
            ui.painter()
                .rect_filled(response.rect, 9, widgets::mix(p.surface, p.subtle, hover));
        }
        let ink = if selected {
            p.accent_text
        } else {
            widgets::mix(p.muted, p.text, 0.6 + 0.4 * hover)
        };
        nav_icon(ui, tab, response.rect.left_center() + vec2(22., 0.), ink);
        ui.painter().text(
            response.rect.left_center() + vec2(44., 0.),
            Align2::LEFT_CENTER,
            title,
            if selected {
                widgets::bold_font(15.)
            } else {
                FontId::proportional(15.)
            },
            ink,
        );
        if response.has_focus() {
            ui.painter().rect_stroke(
                response.rect.shrink(1.),
                9,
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

    pub(super) fn content(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        if self.tab != Tab::NowPlaying {
            ui.label(widgets::bold(self.tab.heading(), 28.).color(p.text));
        }
        self.notices(ui, v);
        let views: &[(Tab, &str, &str)] = match self.tab.destination() {
            Tab::Library => &[
                (
                    Tab::Library,
                    "Songs",
                    "Browse and play your available music",
                ),
                (
                    Tab::Folders,
                    "Music folders",
                    "Link folders and rescan local files",
                ),
                (
                    Tab::Filters,
                    "Music filters",
                    "Categories, languages, versions and blocked music",
                ),
            ],
            Tab::Queue => &[
                (Tab::Queue, "Up next", "Your requests and suggestions"),
                (
                    Tab::History,
                    "Recently played",
                    "Songs you heard, newest first",
                ),
            ],
            Tab::Games => &[
                (
                    Tab::Games,
                    "Overview",
                    "What your game is doing, the music it gets and which games are followed.",
                ),
                (
                    Tab::Profiles,
                    "Rules for each game",
                    "Choose different music for one game. Bardwidth already picks fitting music without rules.",
                ),
            ],
            _ => &[],
        };
        if !views.is_empty() {
            if let Some(tab) = widgets::tabs(ui, self.tab, views) {
                self.tab = tab;
            }
            ui.add_space(8.);
        } else if self.tab == Tab::Settings {
            self.settings_navigation(ui);
        } else if self.tab != Tab::NowPlaying {
            ui.add_space(4.);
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
                Tab::History => self.history(ui, v),
                Tab::Find => self.find(ui, v),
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
                    format!("Version {} is available", release.display_version()),
                );
                if ui.small_button("View update").clicked() {
                    self.tab = Tab::Settings;
                    self.settings_section = SettingsSection::Updates;
                }
            });
        }
        // The Playlists page shows this beside its link field.
        if v.importing_playlist && self.tab != Tab::Playlists {
            ui.horizontal(|ui| {
                appearance::busy_indicator(ui);
                ui.label("Loading playlist…");
                if ui.small_button("Cancel").clicked() {
                    self.send(Command::CancelPlaylistImport);
                }
            });
        }
        if !v.storage_error.is_empty() {
            ui.colored_label(p.error, &v.storage_error);
        }
    }
}

/// The language rule in one line. It opens the full choice, so it points right.
fn language_button(ui: &mut Ui, summary: &str) -> Response {
    let p = appearance::palette(ui);
    let width = ui.available_width();
    let mut text = egui::text::LayoutJob::simple_singleline(
        summary.to_owned(),
        TextStyle::Button.resolve(ui.style()),
        p.text,
    );
    text.wrap = egui::text::TextWrapping::truncate_at_width(width - 36.);
    let text = ui.painter().layout_job(text);
    let response = ui.add(Button::new(text).min_size(vec2(width, 0.)));
    response.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            true,
            format!("Song language: {summary}"),
        )
    });
    let tip = response.rect.right_center() - vec2(12., 0.);
    ui.painter().line(
        vec![tip + vec2(-4., -4.), tip, tip + vec2(-4., 4.)],
        Stroke::new(1.6_f32, p.muted),
    );
    response.on_hover_text("Choose the song languages that automatic picks can use")
}
