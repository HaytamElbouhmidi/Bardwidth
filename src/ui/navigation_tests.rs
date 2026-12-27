//! Bardwidth v0.22.0 | Native navigation, choices, search and keys at the minimum window size.

use super::*;
use crate::{
    music_evidence::Version,
    song_language::{Language, LanguageMode},
};
use std::sync::mpsc;

const WINDOW: Vec2 = vec2(960., 600.);

struct Harness {
    ctx: Context,
    app: App,
    view: View,
    commands: mpsc::Receiver<Command>,
    time: f64,
}

impl Harness {
    fn new() -> Self {
        let ctx = Context::default();
        style(&ctx);
        ctx.set_pixels_per_point(1.);
        let mut view = View::default();
        let db = Arc::make_mut(&mut view.db);
        db.mode = SourceMode::Both;
        db.appearance.animations_enabled = false;
        let mut engine = Engine::fixture(view.clone());
        let (tx, commands) = mpsc::channel();
        engine.tx = tx;
        let app = App {
            startup_confirmed: false,
            updates: crate::update::Updates::fixture(),
            engine,
            covers: Covers::default(),
            profiles: ProfileEditor::default(),
            last_scan: Arc::default(),
            tab: Tab::NowPlaying,
            settings_section: SettingsSection::Appearance,
            dialog: None,
            search: Search::default(),
            playlist: playlists::PlaylistPage::default(),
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
            state: Interface::default(),
        };
        Self {
            ctx,
            app,
            view,
            commands,
            time: 0.,
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 1. / 30.;
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
            time: Some(self.time),
            events,
            focused: true,
            ..RawInput::default()
        };
        // The running app reads shortcuts here too, before the interface sees the keys.
        self.app.read_shortcuts(&self.ctx, &mut raw);
        self.ctx.run(raw, |ctx| self.app.paint(ctx, &self.view))
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            let _ = self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
    }

    fn sent(&self) -> Vec<Command> {
        self.commands.try_iter().collect()
    }

    fn shows(&mut self, label: &str) -> bool {
        self.frame(Vec::new()).shapes.iter().any(|clipped| {
            text_rect(&clipped.shape, label).is_some_and(|rect| clipped.clip_rect.intersects(rect))
        })
    }

    /// Bring a label into view the way a person would, with the pointer wheel.
    fn scroll_to(&mut self, label: &str) {
        for _ in 0..60 {
            let output = self.frame(Vec::new());
            let visible = output.shapes.iter().any(|clipped| {
                text_rect(&clipped.shape, label)
                    .is_some_and(|rect| clipped.clip_rect.contains_rect(rect))
            });
            if visible {
                return;
            }
            let _ = self.frame(vec![
                Event::PointerMoved(pos2(500., 380.)),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., -60.),
                    modifiers: Modifiers::default(),
                },
            ]);
            for _ in 0..8 {
                let _ = self.frame(Vec::new());
            }
        }
        panic!("The page never scrolled to {label:?}.");
    }

    fn play_sample(&mut self, song: Track) {
        let id = song.id.clone();
        Arc::make_mut(&mut self.view.db).merge(vec![song]);
        self.view.current = Some(id);
        self.view.elapsed = 30.;
        self.view.length = 200.;
        self.view.seekable = true;
        let _ = self.frame(Vec::new());
    }

    fn click(&mut self, label: &str, left: f32, right: f32) {
        let _ = self.click_output(label, left, right);
        let _ = self.frame(Vec::new());
    }

    fn click_output(&mut self, label: &str, left: f32, right: f32) -> FullOutput {
        let output = self.frame(Vec::new());
        let bounds = Rect::from_min_max(pos2(left, 0.), pos2(right, WINDOW.y));
        let position = output
            .shapes
            .iter()
            .find_map(|clipped| {
                text_rect(&clipped.shape, label).filter(|rect| {
                    bounds.contains_rect(*rect) && clipped.clip_rect.contains_rect(*rect)
                })
            })
            .unwrap_or_else(|| panic!("The visible UI did not expose {label:?} at 960 × 600."))
            .center();
        let _ = self.frame(vec![Event::PointerMoved(position)]);
        let button = |pressed| Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        };
        let _ = self.frame(vec![button(true)]);
        self.frame(vec![button(false)])
    }

    fn navigate(&mut self, label: &str, expected: Tab) {
        self.click(label, 0., 176.);
        assert_eq!(self.app.tab, expected);
    }

    fn choose_page(&mut self, label: &str, expected: Tab) {
        self.click(label, 176., WINDOW.x);
        assert_eq!(self.app.tab, expected);
    }
}

fn text_rect(shape: &Shape, label: &str) -> Option<Rect> {
    match shape {
        Shape::Text(text) if text.galley.text() == label => {
            // Right-aligned links use the right edge as their origin.
            Some(text.galley.rect.translate(text.pos.to_vec2()))
        }
        Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_rect(shape, label)),
        _ => None,
    }
}

#[test]
fn grouped_destinations_are_reachable_at_minimum_window_size() {
    let mut h = Harness::new();
    h.navigate("Library", Tab::Library);
    h.choose_page("Music folders", Tab::Folders);
    h.choose_page("Music filters", Tab::Filters);
    h.choose_page("Songs", Tab::Library);
    h.navigate("Playlists", Tab::Playlists);
    h.navigate("Queue", Tab::Queue);
    h.navigate("Game sync", Tab::Games);
    h.choose_page("Rules for each game", Tab::Profiles);
    h.choose_page("Overview", Tab::Games);
    h.navigate("Settings", Tab::Settings);
    h.click("Audio & playback", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Audio);
    h.click("Backup & diagnostics", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Support);
    h.click("Updates", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Updates);
    h.place_of(concat!(
        "Installed version  ",
        env!("CARGO_PKG_VERSION"),
        ".0"
    ));
    h.click("Appearance", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Appearance);
    h.navigate("Now playing", Tab::NowPlaying);
    let refreshes = h
        .commands
        .try_iter()
        .filter(|command| matches!(command, Command::RefreshOutputDevices))
        .count();
    assert!(
        refreshes >= 2,
        "Both settings entry and Audio must refresh the device list."
    );
}

#[test]
fn global_add_music_menu_opens_each_import_flow() {
    let mut h = Harness::new();
    h.navigate("Queue", Tab::Queue);
    for (item, expected) in [("YouTube song", 0), ("Local files or folders", 1)] {
        h.click("+  Add music", 0., WINDOW.x);
        h.click(item, 0., WINDOW.x);
        assert!(matches!(
            (&h.app.dialog, expected),
            (Some(Dialog::Link { .. }), 0) | (Some(Dialog::Add), 1)
        ));
        h.app.dialog = None;
        let _ = h.frame(Vec::new());
    }
    // A playlist has its own page, which is ready for a paste.
    h.click("+  Add music", 0., WINDOW.x);
    h.click("YouTube playlist", 0., WINDOW.x);
    assert_eq!(h.app.tab, Tab::Playlists);
    assert!(h.app.dialog.is_none());
}

#[test]
fn music_source_menu_stays_reachable_when_navigation_scrolls() {
    let mut h = Harness::new();
    let output = h.frame(Vec::new());
    assert!(
        output.shapes.iter().any(|clipped| {
            text_rect(&clipped.shape, "Local + YouTube")
                .is_some_and(|rect| clipped.clip_rect.contains_rect(rect))
        }),
        "The music source must be visible before scrolling at 960 × 600."
    );
    let _ = h.frame(vec![
        Event::PointerMoved(pos2(100., 350.)),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., -1000.),
            modifiers: Modifiers::default(),
        },
    ]);
    h.click("Local + YouTube", 0., 176.);
    h.click("Local music", 0., WINDOW.x);
    assert!(
        h.commands
            .try_iter()
            .any(|command| matches!(command, Command::Mode(SourceMode::Personal)))
    );
}

fn hindi_cover() -> Track {
    Track {
        id: "yt:sample00004".into(),
        title: "Attack on Titan Opening Hindi Version".into(),
        artist: "Example Voices".into(),
        duration_secs: 200.,
        ..Track::default()
    }
}

#[test]
fn a_song_language_is_chosen_with_two_clicks() {
    let mut h = Harness::new();
    h.navigate("Library", Tab::Library);
    h.choose_page("Music filters", Tab::Filters);
    h.scroll_to("All except these");
    h.click("All except these", 176., WINDOW.x);
    let sent = h.sent();
    let Some(Command::SongLanguage(choice)) = sent.last() else {
        panic!("The language control sent nothing.");
    };
    assert_eq!(choice.mode, LanguageMode::Except);
    assert!(choice.languages.is_empty());
    Arc::make_mut(&mut h.view.db).language = choice.clone();
    h.scroll_to("Choose at least one language. Until then, every language can play.");
    h.scroll_to("Hindi & Urdu");
    h.click("Hindi & Urdu", 176., WINDOW.x);
    let sent = h.sent();
    let Some(Command::SongLanguage(choice)) = sent.last() else {
        panic!("The language chip sent nothing.");
    };
    assert!(choice.languages.contains(&Language::Hindi));
    assert!(!choice.allows(Some(Language::Hindi)));
    assert!(choice.allows(Some(Language::Japanese)) && choice.allows(None));
    Arc::make_mut(&mut h.view.db).language = choice.clone();
    h.scroll_to("More languages");
    h.click("More languages", 176., WINDOW.x);
    h.scroll_to("Vietnamese");
}

#[test]
fn the_language_choice_opens_from_the_sidebar() {
    let mut h = Harness::new();
    assert!(
        h.shows("Any language"),
        "the language stays visible beside Music source at 960 × 600"
    );
    h.click("Any language", 0., 176.);
    assert_eq!(h.app.tab, Tab::Filters);
    for _ in 0..30 {
        let _ = h.frame(Vec::new());
    }
    assert!(h.shows("Song language") && h.shows("All except these"));
    Arc::make_mut(&mut h.view.db).language = crate::song_language::LanguagePreferences {
        mode: LanguageMode::Except,
        languages: [Language::Hindi].into(),
    };
    assert!(h.shows("No Hindi & Urdu"));
}

#[test]
fn versions_words_and_channels_are_managed_on_one_page() {
    let mut h = Harness::new();
    Arc::make_mut(&mut h.view.db).blocked_channels = [(
        "name:example uploads".to_owned(),
        "Example Uploads".to_owned(),
    )]
    .into();
    h.navigate("Library", Tab::Library);
    h.choose_page("Music filters", Tab::Filters);
    h.scroll_to("Covers");
    h.click("Covers", 176., WINDOW.x);
    assert!(matches!(
        h.sent().last(),
        Some(Command::SkipVersion(Version::Covers, false))
    ));
    h.scroll_to("Block");
    h.app.state.word = "hour loop".into();
    h.click("Block", 176., WINDOW.x);
    assert!(matches!(h.sent().last(), Some(Command::BlockWord(word, true)) if word == "hour loop"));
    assert!(h.app.state.word.is_empty());
    h.scroll_to("Example Uploads");
    h.click("Example Uploads", 176., WINDOW.x);
    assert!(
        matches!(h.sent().last(), Some(Command::UnblockChannel(id)) if id == "name:example uploads")
    );
}

#[test]
fn a_wrong_language_is_corrected_from_the_playing_song_and_can_be_undone() {
    let mut h = Harness::new();
    h.play_sample(hindi_cover());
    assert!(
        h.shows("Hindi & Urdu"),
        "the language is visible on the song"
    );
    h.click("Not right?", 176., WINDOW.x);
    h.click("No more Hindi & Urdu songs", 176., WINDOW.x);
    let sent = h.sent();
    let [Command::SongLanguage(choice), Command::Next] = sent.as_slice() else {
        panic!("The correction must save the language and move on.");
    };
    assert_eq!(choice.mode, LanguageMode::Except);
    assert!(!choice.allows(Some(Language::Hindi)));
    h.click("Undo", 176., WINDOW.x);
    let sent = h.sent();
    let Some(Command::SongLanguage(choice)) = sent.last() else {
        panic!("Undo must restore the previous choice.");
    };
    assert_eq!(choice.mode, LanguageMode::Any);
    assert!(h.app.state.toasts.is_empty());
}

#[test]
fn search_reads_typing_and_asks_youtube_only_on_enter() {
    let mut h = Harness::new();
    h.press(Key::F, Modifiers::COMMAND | Modifiers::CTRL);
    assert_eq!(h.app.tab, Tab::Find);
    let _ = h.frame(Vec::new());
    let _ = h.frame(vec![Event::Text("night song".into())]);
    // Space and letters belong to the field while it has the focus.
    h.press(Key::Space, Modifiers::NONE);
    h.press(Key::M, Modifiers::NONE);
    assert!(h.app.state.finder.text.starts_with("night song"));
    assert!(h.sent().is_empty(), "typing never contacts YouTube");
    h.press(Key::Enter, Modifiers::NONE);
    assert!(matches!(h.sent().as_slice(), [Command::FindMusic(text)] if text == "night song"));
    // With YouTube off, one click turns it on and runs the search that was typed.
    Arc::make_mut(&mut h.view.db).mode = SourceMode::Personal;
    h.click("Use local music and YouTube", 176., WINDOW.x);
    assert!(matches!(
        h.sent().as_slice(),
        [Command::Mode(SourceMode::Both), Command::FindMusic(text)] if text == "night song"
    ));
    Arc::make_mut(&mut h.view.db).mode = SourceMode::Both;
    h.view.found = Arc::new(crate::engine::Found {
        query: "night song".into(),
        songs: vec![hindi_cover()],
        error: String::new(),
    });
    assert!(h.shows("Attack on Titan Opening Hindi Version"));
    h.click("Play", 176., WINDOW.x);
    assert!(matches!(
        h.sent().last(),
        Some(Command::UseFound(song, crate::engine::FoundUse::Play)) if song.id == "yt:sample00004"
    ));
}

#[test]
fn keys_control_playback_from_every_page() {
    let mut h = Harness::new();
    h.play_sample(hindi_cover());
    let _ = h.sent();
    let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
    h.press(Key::Space, Modifiers::NONE);
    h.press(Key::ArrowRight, ctrl);
    h.press(Key::ArrowLeft, ctrl);
    assert!(matches!(
        h.sent().as_slice(),
        [Command::Toggle, Command::Next, Command::Previous]
    ));
    let volume = h.view.db.volume;
    h.press(Key::M, Modifiers::NONE);
    assert!(matches!(h.sent().as_slice(), [Command::Volume(level)] if *level == 0.));
    Arc::make_mut(&mut h.view.db).volume = 0.;
    h.press(Key::M, Modifiers::NONE);
    assert!(matches!(h.sent().as_slice(), [Command::Volume(level)] if *level == volume));
    h.press(Key::Num4, ctrl);
    assert_eq!(h.app.tab, Tab::Queue);
    h.press(Key::F1, Modifiers::NONE);
    assert!(matches!(h.app.dialog, Some(Dialog::Shortcuts)));
    assert!(h.shows("Play or pause"));
    h.press(Key::Space, Modifiers::NONE);
    assert!(h.sent().is_empty(), "an open dialog keeps the keys");
    h.press(Key::Escape, Modifiers::NONE);
    assert!(h.app.dialog.is_none());
}

#[test]
fn the_timeline_seeks_once_when_a_drag_ends() {
    let mut h = Harness::new();
    h.play_sample(hindi_cover());
    let _ = h.sent();
    let bar = containers::panel::PanelState::load(&h.ctx, Id::new("player"))
        .unwrap()
        .rect;
    assert_eq!(
        bar.bottom(),
        WINDOW.y,
        "the bar has its size in the first frame"
    );
    let y = bar.bottom() - 10. - 13.;
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    let (from, to) = (pos2(400., y), pos2(560., y));
    let _ = h.frame(vec![Event::PointerMoved(from)]);
    let _ = h.frame(vec![button(from, true)]);
    for step in 1..=8 {
        let _ = h.frame(vec![Event::PointerMoved(
            from + (to - from) * step as f32 / 8.,
        )]);
    }
    assert!(h.app.seek.is_some(), "the time follows the pointer");
    assert!(h.sent().is_empty(), "the song keeps playing until release");
    let _ = h.frame(vec![button(to, false)]);
    let sent = h.sent();
    let [Command::Seek(seconds)] = sent.as_slice() else {
        panic!("A drag must seek once.");
    };
    assert!(*seconds > 30. && *seconds < 200.);
    assert!(h.app.seek.is_none());
}

#[test]
fn history_offers_songs_again() {
    let mut h = Harness::new();
    let song = hindi_cover();
    Arc::make_mut(&mut h.view.db).merge(vec![song.clone()]);
    Arc::make_mut(&mut h.view.db).played(&song.id);
    h.navigate("Queue", Tab::Queue);
    h.choose_page("Recently played", Tab::History);
    assert!(h.shows(&song.title) && h.shows("Just now"));
    h.click("Play", 176., WINDOW.x);
    assert!(matches!(h.sent().last(), Some(Command::Play(id)) if *id == song.id));
}

/// How soon the interface wants to draw again without any input.
fn idle_repaint(h: &mut Harness, focused: bool) -> Duration {
    let mut delay = Duration::MAX;
    for _ in 0..40 {
        h.time += 0.1;
        let output = h.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
                time: Some(h.time),
                focused,
                ..RawInput::default()
            },
            |ctx| h.app.paint(ctx, &h.view),
        );
        delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
    }
    delay
}

#[test]
fn motion_stops_behind_other_windows_when_paused_and_when_turned_off() {
    let mut h = Harness::new();
    h.play_sample(hindi_cover());
    let settled = Duration::from_millis(200);
    assert!(
        idle_repaint(&mut h, true) > settled,
        "animations are off in this fixture"
    );
    Arc::make_mut(&mut h.view.db).appearance.animations_enabled = true;
    assert!(
        idle_repaint(&mut h, true) <= Duration::from_millis(50),
        "the display moves while the window is in use"
    );
    assert!(
        idle_repaint(&mut h, false) > settled,
        "nothing moves behind a game"
    );
    h.view.paused = true;
    assert!(
        idle_repaint(&mut h, true) > settled,
        "a paused song comes to rest"
    );
}

#[test]
fn every_dialog_keeps_its_main_action_in_view() {
    let song = Track::from_link(
        "https://music.youtube.com/watch?v=sample00001",
        "Harbor After Rain",
        "Example game score",
        "video game soundtrack",
        0,
    )
    .unwrap();
    let mut h = Harness::new();
    let dialogs = [
        (
            Dialog::Link {
                url: "https://music.youtube.com/watch?v=sample00001".into(),
                track: song.clone(),
                invalid: true,
            },
            "Save link",
        ),
        (Dialog::Edit(song), "Save changes"),
        (Dialog::Add, "Choose files"),
    ];
    for (dialog, action) in dialogs {
        h.app.dialog = Some(dialog);
        for _ in 0..4 {
            let _ = h.frame(Vec::new());
        }
        let visible = h.frame(Vec::new()).shapes.iter().any(|clipped| {
            text_rect(&clipped.shape, action)
                .is_some_and(|rect| rect.bottom() < 560. && clipped.clip_rect.contains_rect(rect))
        });
        assert!(visible, "{action} is out of view at 960 × 600.");
    }
}

#[test]
fn long_counts_are_grouped() {
    for (count, expected) in [
        (0, "0"),
        (12, "12"),
        (999, "999"),
        (1_000, "1,000"),
        (54_321, "54,321"),
        (1_234_567, "1,234,567"),
    ] {
        assert_eq!(grouped(count), expected);
    }
}

/// Twenty songs on the Playlists page.
fn with_playlist(h: &mut Harness) -> Vec<String> {
    let songs: Vec<_> = (0..20)
        .map(|index| {
            Track::from_link(
                &format!("https://youtu.be/sample{index:05}"),
                &format!("Melody {index:02}"),
                "Example artist",
                "video game soundtrack",
                1,
            )
            .unwrap()
        })
        .collect();
    let ids: Vec<_> = songs.iter().map(|song| song.id.clone()).collect();
    let db = Arc::make_mut(&mut h.view.db);
    db.merge(songs);
    db.save_playlist("PLmix".into(), "Mix".into(), ids.clone());
    db.set_playlist_order("PLmix", crate::catalog::PlaylistOrder::Mine);
    db.refresh();
    h.app.tab = Tab::Playlists;
    // A pointer that appears out of nowhere opens explanations at once.
    for x in [500., 510., 520.] {
        let _ = h.frame(vec![Event::PointerMoved(pos2(x, 590.))]);
    }
    ids
}

impl Harness {
    fn place_of(&mut self, label: &str) -> Pos2 {
        self.frame(Vec::new())
            .shapes
            .iter()
            .find_map(|clipped| {
                text_rect(&clipped.shape, label)
                    .filter(|rect| clipped.clip_rect.contains_rect(*rect))
            })
            .unwrap_or_else(|| panic!("{label:?} is not in view."))
            .center()
    }

    /// Do what the engine does with a changed playlist, and return the new order if there is one.
    fn apply_playlist_changes(&mut self) -> Option<Vec<String>> {
        let mut arranged = None;
        for command in self.sent() {
            if let Command::Playlist(id, change) = command {
                let db = Arc::make_mut(&mut self.view.db);
                match change {
                    crate::engine::PlaylistChange::Arrange(songs) => {
                        db.arrange_playlist(&id, &songs);
                        arranged = Some(songs);
                    }
                    crate::engine::PlaylistChange::Check(songs, keep) => {
                        db.check_playlist_songs(&id, &songs, keep);
                    }
                    _ => {}
                }
            }
        }
        arranged
    }
}

#[test]
fn a_song_can_be_dragged_to_another_place() {
    let mut h = Harness::new();
    let ids = with_playlist(&mut h);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    h.scroll_to("Melody 03");
    // The number beside the handle belongs to the part that moves the song.
    let grip = h.place_of("1");
    let _ = h.frame(vec![Event::PointerMoved(grip)]);
    let _ = h.frame(vec![button(grip, true)]);
    for step in 1..=10 {
        let _ = h.frame(vec![Event::PointerMoved(
            grip + vec2(0., 11.6 * step as f32),
        )]);
    }
    assert!(
        h.sent().is_empty(),
        "nothing changes before the song is let go"
    );
    let target = grip + vec2(0., 116.);
    let _ = h.frame(vec![button(target, false)]);
    let _ = h.frame(Vec::new());
    let expected: Vec<_> = [1, 2, 0]
        .into_iter()
        .chain(3..20)
        .map(|index| ids[index].clone())
        .collect();
    assert_eq!(h.apply_playlist_changes(), Some(expected));
    // A press without a move changes nothing.
    let grip = h.place_of("2");
    let _ = h.frame(vec![Event::PointerMoved(grip)]);
    let _ = h.frame(vec![button(grip, true)]);
    let _ = h.frame(vec![button(grip, false)]);
    let _ = h.frame(Vec::new());
    assert_eq!(h.apply_playlist_changes(), None);
}

#[test]
fn a_dragged_song_scrolls_a_long_playlist() {
    let mut h = Harness::new();
    let ids = with_playlist(&mut h);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    h.scroll_to("Melody 03");
    let grip = h.place_of("1");
    let _ = h.frame(vec![Event::PointerMoved(grip)]);
    let _ = h.frame(vec![button(grip, true)]);
    // Hold the song at the lower edge of the list until its end has arrived.
    let edge = pos2(grip.x, 495.);
    for _ in 0..240 {
        let _ = h.frame(vec![Event::PointerMoved(edge)]);
    }
    let _ = h.frame(vec![button(edge, false)]);
    let _ = h.frame(Vec::new());
    let order = h.apply_playlist_changes().expect("the song has moved");
    let place = order.iter().position(|id| *id == ids[0]).unwrap();
    assert!(place >= 17, "{place}");
}

#[test]
fn check_marks_and_the_two_ways_to_play_send_what_they_say() {
    let mut h = Harness::new();
    let ids = with_playlist(&mut h);
    h.click("Play only this playlist", 176., WINDOW.x);
    h.click("Add to queue", 176., WINDOW.x);
    let sent = h.sent();
    assert!(matches!(&sent[0], Command::PlayOnly(Some(id)) if id == "PLmix"));
    assert!(matches!(
        &sent[1],
        Command::PlaylistBulk(id, songs, PlaylistAction::QueueNext)
            if id == "PLmix" && songs == &ids
    ));
    h.click("Match the game", 176., WINDOW.x);
    assert!(matches!(
        &h.sent()[0],
        Command::Playlist(
            _,
            crate::engine::PlaylistChange::Order(crate::catalog::PlaylistOrder::Game)
        )
    ));
    // The first mark belongs to all songs, the next one to the first song.
    let all = h.place_of("20 of 20 songs checked");
    let mark = pos2(236., all.y);
    for pressed in [true, false] {
        let _ = h.frame(vec![
            Event::PointerMoved(mark),
            Event::PointerButton {
                pos: mark,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            },
        ]);
    }
    h.apply_playlist_changes();
    assert_eq!(h.view.db.playlist("PLmix").unwrap().kept().count(), 0);
    assert!(h.shows("0 of 20 songs checked"));
    // Nothing is left to play, so both buttons wait.
    h.click("Play only this playlist", 176., WINDOW.x);
    assert!(h.sent().is_empty());
}

#[test]
fn a_pasted_playlist_link_loads_from_the_page_and_from_search() {
    let link = "https://www.youtube.com/playlist?list=PLexample0001";
    let mut h = Harness::new();
    h.app.tab = Tab::Playlists;
    h.app.playlist.focus_link = true;
    let _ = h.frame(Vec::new());
    let _ = h.frame(vec![Event::Paste(link.into())]);
    h.press(Key::Enter, Modifiers::default());
    assert!(
        matches!(&h.sent()[..], [Command::LoadPlaylist(sent)] if sent == link),
        "Enter loads the pasted link"
    );
    assert_eq!(h.app.playlist.id.as_deref(), Some("PLexample0001"));
    h.app.tab = Tab::NowPlaying;
    h.press(Key::F, Modifiers::COMMAND);
    let _ = h.frame(Vec::new());
    let _ = h.frame(vec![Event::Paste(link.into())]);
    assert!(h.shows("Load playlist"));
    h.press(Key::Enter, Modifiers::default());
    assert!(matches!(&h.sent()[..], [Command::LoadPlaylist(sent)] if sent == link));
    assert_eq!(h.app.tab, Tab::Playlists);
}

#[test]
fn a_loading_playlist_can_be_cancelled_from_every_page() {
    let mut h = Harness::new();
    h.app.tab = Tab::Playlists;
    let _ = h.frame(Vec::new());
    let before = h.place_of("Bring your own playlist");
    h.view.importing_playlist = true;
    let _ = h.frame(Vec::new());
    assert_eq!(
        h.place_of("Bring your own playlist"),
        before,
        "nothing on the page jumps while the songs load"
    );
    assert!(!h.shows("Loading playlist…"));
    for tab in [Tab::Playlists, Tab::Library] {
        h.app.tab = tab;
        let _ = h.frame(Vec::new());
        h.click("Cancel", 176., WINDOW.x);
        assert!(
            matches!(&h.sent()[..], [Command::CancelPlaylistImport]),
            "{tab:?}"
        );
    }
}

#[test]
fn first_run_offers_playback_or_local_import_and_loading_can_be_cancelled() {
    let mut h = Harness::new();
    let _ = h.frame(Vec::new());
    h.click("Play music", 176., WINDOW.x);
    assert!(matches!(h.sent().as_slice(), [Command::Toggle]));
    h.view.discovering = true;
    h.click("Cancel loading", 176., WINDOW.x);
    assert!(matches!(h.sent().as_slice(), [Command::Stop]));
    h.view.discovering = false;
    h.choose_page("Find a song", Tab::Find);
    h.navigate("Now playing", Tab::NowPlaying);
    Arc::make_mut(&mut h.view.db).set_mode(SourceMode::Personal);
    assert!(!h.shows("Play music"));
    h.click("Choose music", 176., WINDOW.x);
    assert!(matches!(h.app.dialog, Some(Dialog::Add)));
}

#[test]
fn compact_player_keeps_energy_and_three_distinct_suggestions_above_transport() {
    let mut h = Harness::new();
    let ids = with_playlist(&mut h);
    h.app.tab = Tab::NowPlaying;
    h.view.game = Some("A game with a long name ".repeat(10));
    h.view.next = Some(ids[0].clone());
    h.view.auto_queue = ids[..4].to_vec();
    Arc::make_mut(&mut h.view.db).appearance.animations_enabled = true;
    h.play_sample(Track {
        title: "A long title ".repeat(20),
        artist: "A long artist name ".repeat(15),
        ..hindi_cover()
    });
    for title in ["Melody 00", "Melody 01", "Melody 02"] {
        h.place_of(title);
    }
    assert!(!h.shows("Melody 03"));
    h.click("High energy", 176., WINDOW.x);
    assert!(matches!(h.sent().as_slice(), [Command::Level(2)]));
    h.choose_page("Open queue", Tab::Queue);
}

#[test]
fn header_opens_the_setting_that_controls_what_plays_next() {
    let mut h = Harness::new();
    let _ = h.frame(Vec::new());
    h.choose_page("Waiting for game", Tab::Games);
    let db = Arc::make_mut(&mut h.view.db);
    db.adaptive = false;
    db.auto_queue_mode = crate::catalog::AutoQueueMode::Related;
    h.choose_page("Related songs", Tab::Queue);
    h.navigate("Now playing", Tab::NowPlaying);
    Arc::make_mut(&mut h.view.db).auto_queue = false;
    h.choose_page("Auto queue off", Tab::Queue);
    with_playlist(&mut h);
    assert!(Arc::make_mut(&mut h.view.db).play_only("PLmix"));
    h.navigate("Now playing", Tab::NowPlaying);
    h.choose_page("Playlist order", Tab::Playlists);
    h.navigate("Now playing", Tab::NowPlaying);
    h.choose_page("Open playlist", Tab::Playlists);
}

#[test]
fn credits_show_all_moods_and_sources_in_the_minimum_window() {
    let mut h = Harness::new();
    h.navigate("Settings", Tab::Settings);
    h.click("Credits", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Credits);
    for mood in Mood::ALL {
        h.place_of(mood.label());
    }
    for name in [
        "KARSIORI STUDIO",
        "Gianqui",
        "Vladimir Hovakimyan (Val_DeMar)",
    ] {
        h.place_of(name);
    }
    assert!(!h.shows("CC0 1.0 Universal"));
    assert!(!h.shows("When a song has no artwork, Bardwidth uses a scene that matches its mood."));
    for (label, url) in [
        ("GitHub", "https://github.com/HaytamElbouhmidi/Bardwidth"),
        ("Ko-fi", "https://ko-fi.com/haytamelbouhmidi"),
        ("Patreon", "https://www.patreon.com/c/HaytamElbouhmidi"),
    ] {
        let output = h.click_output(label, 176., WINDOW.x);
        assert!(matches!(
            output.platform_output.commands.as_slice(),
            [OutputCommand::OpenUrl(target)] if target.url == url
        ));
    }
    h.click("Updates", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Updates);
}
