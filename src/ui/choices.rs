//! Bardwidth v0.22.0 | Music categories, song languages, skipped versions and blocked music.

use super::widgets::{Icon, Place};
use super::*;
use crate::{
    music_evidence::Version,
    song_language::{Language, LanguageMode, LanguagePreferences},
};

/// Shown first. The rest open on request, and chosen languages are always visible.
const COMMON: &[Language] = &[
    Language::English,
    Language::Japanese,
    Language::Korean,
    Language::Chinese,
    Language::Spanish,
    Language::Portuguese,
    Language::French,
    Language::German,
    Language::Russian,
    Language::Arabic,
    Language::Hindi,
    Language::Indonesian,
];

impl App {
    pub(super) fn filters(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        ScrollArea::vertical()
            .id_salt("music-filters")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !v.filter_explanation.is_empty() {
                    ui.colored_label(p.error, &v.filter_explanation);
                    ui.add_space(8.);
                }
                widgets::card(ui, "What plays", |ui| self.category_choices(ui, v));
                widgets::card(ui, "Song language", |ui| self.language_choices(ui, v));
                widgets::card(ui, "Skip these versions", |ui| self.version_choices(ui, v));
                widgets::card(ui, "Block words and channels", |ui| self.blocked(ui, v));
                widgets::card(ui, "Streaming and source", |ui| self.streaming_choices(ui, v));
                widgets::card(ui, "Excluded genres", |ui| self.excluded_genres(ui, v));
                widgets::card(
                    ui,
                    &format!("Disliked songs  ·  {}", v.db.disliked.len()),
                    |ui| self.disliked_songs(ui, v),
                );
                CollapsingHeader::new("Why songs are excluded")
                    .default_open(v.db.visible.is_empty())
                    .show(ui, |ui| {
                        widgets::note(ui, "Each stored song is counted once under the first filter that excludes it. Search results may add more eligible songs.");
                        Grid::new("filter_counts")
                            .num_columns(2)
                            .spacing([20., 4.])
                            .show(ui, |ui| {
                                for (reason, count) in v.filter_counts.iter() {
                                    ui.label(reason);
                                    ui.label(count.to_string());
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(8.);
            });
    }

    fn category_choices(&mut self, ui: &mut Ui, v: &View) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 24.;
            let mut liked_only = v.db.liked_only;
            if widgets::switch(ui, &mut liked_only, "Liked only").changed() {
                self.send(Command::LikedOnly(liked_only));
            }
            let mut surprise = v.db.surprise_me;
            if widgets::switch(ui, &mut surprise, "Surprise me")
                .on_hover_text("Play across all music categories until you turn this off")
                .changed()
            {
                self.send(Command::SurpriseMe(surprise));
            }
        });
        ui.add_space(4.);
        ui.label(caption(ui, "Music categories"));
        let mut categories = v.db.music_categories.clone();
        ui.add_enabled_ui(!v.db.surprise_me, |ui| {
            ui.horizontal_wrapped(|ui| {
                for category in MusicCategory::ALL {
                    if widgets::chip(ui, categories.contains(&category), category.label()).clicked()
                        && !categories.remove(&category)
                    {
                        categories.insert(category);
                    }
                }
            });
        });
        if categories != v.db.music_categories {
            self.send(Command::SetMusicCategories(categories));
        }
        widgets::note(
            ui,
            if v.db.surprise_me {
                "Surprise me is using every category."
            } else if v.db.music_categories.is_empty() {
                "Every category can play. Choose one or more to narrow it down."
            } else {
                "A YouTube upload counts only when its title, artist or credits prove the category. A picture or a keyword is not enough."
            },
        );
    }

    fn language_choices(&mut self, ui: &mut Ui, v: &View) {
        let current = &v.db.language;
        let send = |app: &Self, mode: LanguageMode, change: Option<Language>| {
            let mut preferences = LanguagePreferences {
                mode,
                languages: current.languages.clone(),
            };
            if let Some(language) = change
                && !preferences.languages.remove(&language)
            {
                preferences.languages.insert(language);
            }
            app.send(Command::SongLanguage(preferences));
        };
        if let Some(mode) = widgets::segmented(
            ui,
            "song-language-mode",
            current.mode,
            &[
                (
                    LanguageMode::Any,
                    "Any language",
                    "Songs in every language can play",
                ),
                (
                    LanguageMode::Only,
                    "Only these",
                    "Skip songs in every other language",
                ),
                (
                    LanguageMode::Except,
                    "All except these",
                    "Skip songs in the languages you choose",
                ),
            ],
        ) {
            send(self, mode, None);
        }
        if current.mode == LanguageMode::Any {
            widgets::note(
                ui,
                "Choose All except these to stop covers in a language you do not want.",
            );
            return;
        }
        ui.add_space(4.);
        let more = self.state.more_languages;
        ui.horizontal_wrapped(|ui| {
            for &language in Language::ALL {
                let selected = current.languages.contains(&language);
                if (more || selected || COMMON.contains(&language))
                    && widgets::chip(ui, selected, language.label()).clicked()
                {
                    send(self, current.mode, Some(language));
                }
            }
            if ui
                .add(tertiary(
                    ui,
                    if more { "Show fewer" } else { "More languages" },
                ))
                .clicked()
            {
                self.state.more_languages = !more;
            }
        });
        if current.languages.is_empty() {
            let p = appearance::palette(ui);
            ui.label(
                RichText::new("Choose at least one language. Until then, every language can play.")
                    .size(13.)
                    .color(p.warning),
            );
        }
        widgets::note(
            ui,
            "Applies to automatic YouTube picks. Your files, liked songs and songs you choose still play. Bardwidth reads the title first, then checks the language of the audio before a song starts. Instrumentals are kept.",
        );
    }

    fn version_choices(&mut self, ui: &mut Ui, v: &View) {
        for version in Version::ALL {
            let mut skipped = v.db.skipped_versions.contains(&version);
            ui.horizontal_wrapped(|ui| {
                if widgets::switch(ui, &mut skipped, version.label()).changed() {
                    self.send(Command::SkipVersion(version, skipped));
                }
                widgets::note(ui, version.detail());
            });
        }
        widgets::note(
            ui,
            "Applies to songs Bardwidth finds on YouTube. Songs you saved or liked still play.",
        );
    }

    fn blocked(&mut self, ui: &mut Ui, v: &View) {
        ui.label(caption(ui, "Words in titles or channel names"));
        let mut entry = std::mem::take(&mut self.state.word);
        if entry_field(ui, &mut entry, "karaoke, 8D audio, hour loop", "Block") {
            self.send(Command::BlockWord(std::mem::take(&mut entry), true));
        }
        self.state.word = entry;
        ui.horizontal_wrapped(|ui| {
            for word in &v.db.blocked_words {
                if removable(ui, word, "Allow this word") {
                    self.send(Command::BlockWord(word.clone(), false));
                }
            }
        });
        ui.add_space(4.);
        ui.label(caption(ui, "Channels"));
        if v.db.blocked_channels.is_empty() {
            widgets::note(
                ui,
                "Use Not right? on Now playing, or More on any song, to block its channel.",
            );
        }
        ui.horizontal_wrapped(|ui| {
            for (channel, label) in &v.db.blocked_channels {
                let name = if label.is_empty() { channel } else { label };
                if removable(ui, name, "Allow this channel") {
                    self.send(Command::UnblockChannel(channel.clone()));
                }
            }
        });
        if !v.db.unsuitable.is_empty() {
            CollapsingHeader::new(format!(
                "Marked as the wrong music  ·  {}",
                v.db.unsuitable.len()
            ))
            .id_salt("unsuitable-songs")
            .show(ui, |ui| {
                for (id, label) in v.db.unsuitable.iter().take(200) {
                    ui.horizontal(|ui| {
                        if ui.add(action(ui, "Restore")).clicked() {
                            self.send(Command::WrongMusic(id.clone(), false));
                        }
                        line(ui, RichText::new(label));
                    });
                }
            });
        }
    }

    fn streaming_choices(&mut self, ui: &mut Ui, v: &View) {
        let mut stream_safe = v.db.stream_safe;
        if widgets::switch(ui, &mut stream_safe, "Streaming-safe music")
            .on_hover_text("Reviewed creator-use permissions can require attribution. Automated composition claims can still occur.")
            .changed()
        {
            self.send(Command::StreamSafe(stream_safe));
        }
        widgets::note(
            ui,
            "Use music with verified creator permission for streaming. Check and include the displayed credit.",
        );
        let mut game_music_only = v.db.youtube_game_music_only;
        if widgets::switch(
            ui,
            &mut game_music_only,
            "Only video game music from YouTube",
        )
        .changed()
        {
            self.send(Command::YouTubeGameMusicOnly(game_music_only));
        }
        widgets::note(
            ui,
            "This applies to YouTube songs. Personal music keeps its other playback filters.",
        );
    }

    fn excluded_genres(&mut self, ui: &mut Ui, v: &View) {
        widgets::note(
            ui,
            "Block any genre tag. Use commas to enter several at once.",
        );
        let mut entry = std::mem::take(&mut self.block);
        if entry_field(ui, &mut entry, "Genre names", "Exclude") {
            self.send(Command::Block(std::mem::take(&mut entry), true));
        }
        self.block = entry;
        ui.horizontal_wrapped(|ui| {
            for label in &v.db.genres {
                if removable(ui, label, "Allow this genre") {
                    self.send(Command::Block(label.clone(), false));
                }
            }
        });
        if v.db.genres.is_empty() {
            return;
        }
        CollapsingHeader::new("Hidden by genre")
            .id_salt("hidden-by-genre")
            .show(ui, |ui| {
                for song in
                    v.db.songs
                        .iter()
                        .filter(|song| {
                            !v.db.is_disliked(song)
                                && genres(&song.genre).any(|genre| v.db.genres.contains(&genre))
                        })
                        .take(200)
                {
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
            });
    }

    fn disliked_songs(&mut self, ui: &mut Ui, v: &View) {
        if v.db.disliked.is_empty() {
            widgets::note(
                ui,
                "Disliked songs stay out of the library and queue until restored.",
            );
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
    }
}

/// A text field with one button. Enter does the same as the button.
fn entry_field(ui: &mut Ui, value: &mut String, hint: &str, button: &str) -> bool {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 96.).clamp(120., 420.);
        let field = ui.add_sized(
            [width, 32.],
            TextEdit::singleline(value)
                .font(TextStyle::Body)
                .margin(Margin::symmetric(10, 7))
                .hint_text(hint),
        );
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        (ui.add(primary(ui, button)).clicked() || entered) && !value.trim().is_empty()
    })
    .inner
}

fn removable(ui: &mut Ui, text: &str, hint: &str) -> bool {
    let p = appearance::palette(ui);
    let label: String = text.chars().take(48).collect();
    let galley = ui
        .painter()
        .layout_no_wrap(label.clone(), FontId::proportional(14.), p.text);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 42., 32.), Sense::click());
    response
        .widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{hint}: {label}")));
    if ui.is_rect_visible(rect) {
        let hover =
            appearance::animate_bool(ui.ctx(), response.id.with("hover"), response.hovered());
        ui.painter().rect(
            rect,
            5,
            widgets::mix(p.surface, p.subtle, hover),
            Stroke::new(1_f32, widgets::mix(p.rule, p.muted, hover)),
            StrokeKind::Inside,
        );
        ui.painter().galley(
            pos2(rect.left() + 12., rect.center().y - galley.size().y / 2.),
            galley,
            p.text,
        );
        widgets::draw_icon(
            ui.painter(),
            Icon::Close,
            pos2(rect.right() - 16., rect.center().y),
            12.,
            widgets::mix(p.muted, p.text, hover),
        );
    }
    response
        .on_hover_text(hint)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}

impl App {
    /// Songs in the order they played, including ones that were only borrowed from a search.
    pub(super) fn history(&mut self, ui: &mut Ui, v: &View) {
        let p = appearance::palette(ui);
        let heard = v.db.heard(100);
        if heard.is_empty() {
            widgets::note(ui, "Songs appear here after they start playing.");
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        ScrollArea::vertical()
            .id_salt("history")
            .auto_shrink([false, false])
            .show_rows(ui, 56., heard.len(), |ui, range| {
                for index in range {
                    let entry = &heard[index];
                    ui.push_id(index, |ui| {
                        let playing = v.current.as_deref() == Some(entry.id.as_str());
                        let mut play = false;
                        let mut search = false;
                        let (row, ()) = widgets::row(ui, 56., playing, |ui, _| {
                            if let Some(song) = v.db.find(&entry.id) {
                                self.thumbnail(ui, song, 40., true);
                            }
                            let width = (ui.available_width() - 190.).max(100.);
                            ui.allocate_ui_with_layout(
                                vec2(width, 44.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(width);
                                    ui.spacing_mut().item_spacing.y = 2.;
                                    ui.add_space(2.);
                                    line(ui, widgets::bold(&entry.title, 15.).color(p.text));
                                    line(
                                        ui,
                                        RichText::new(&entry.performer).size(13.).color(p.muted),
                                    );
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if entry.available {
                                    play = ui
                                        .add_enabled(
                                            !playing,
                                            action(ui, if playing { "Playing" } else { "Play" }),
                                        )
                                        .clicked();
                                    if widgets::icon_button(
                                        ui,
                                        Icon::PlayNext,
                                        "Play next",
                                        Place::Page,
                                    )
                                    .clicked()
                                    {
                                        self.send(Command::Queue(entry.id.clone(), true));
                                    }
                                } else {
                                    search = ui
                                        .add(action(ui, "Find again"))
                                        .on_hover_text("Search YouTube for this song")
                                        .clicked();
                                }
                                ui.label(
                                    RichText::new(ago(now.saturating_sub(entry.played_at)))
                                        .size(12.)
                                        .color(p.muted),
                                );
                            });
                        });
                        if play || (entry.available && !playing && row.double_clicked()) {
                            self.send(Command::Play(entry.id.clone()));
                        }
                        if search {
                            let text = format!("{} {}", entry.performer, entry.title);
                            self.state.finder.text = text.trim().chars().take(150).collect();
                            self.tab = Tab::Find;
                            self.send(Command::FindMusic(self.state.finder.text.clone()));
                        }
                    });
                }
            });
    }
}

fn ago(seconds: u64) -> String {
    let (count, unit) = match seconds {
        0..60 => return "Just now".into(),
        60..3_600 => (seconds / 60, "min"),
        3_600..86_400 => (seconds / 3_600, "h"),
        86_400..172_800 => return "Yesterday".into(),
        _ => (seconds / 86_400, "days"),
    };
    format!("{count} {unit} ago")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn played_times_stay_short_and_honest() {
        for (seconds, expected) in [
            (0, "Just now"),
            (59, "Just now"),
            (60, "1 min ago"),
            (7_300, "2 h ago"),
            (90_000, "Yesterday"),
            (260_000, "3 days ago"),
        ] {
            assert_eq!(ago(seconds), expected);
        }
    }

    #[test]
    fn common_languages_are_unique_and_include_the_ones_covers_use_most() {
        let mut unique = COMMON.to_vec();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), COMMON.len());
        assert!(COMMON.contains(&Language::Hindi) && COMMON.contains(&Language::Japanese));
    }
}
