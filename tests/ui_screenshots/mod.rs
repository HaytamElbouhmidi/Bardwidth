//! Bardwidth v1.0.1 | Native navigation, settings, screenshots and motion captures.

use super::*;
use crate::{
    appearance::{
        Mode as AppearanceMode, Palette, Preferences as AppearancePreferences,
        Theme as AppearanceTheme,
    },
    audio::OutputDevice,
    engine::{Found, LiveReading},
    game::{CaptureMode, CaptureStatus, Monitor},
    installed_games::{DetectedGame, LauncherReport, SavedGameStatus, ScanReport},
    profile::Situation,
    song_language::{Language, LanguageMode, LanguagePreferences},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Mutex, mpsc},
    time::Instant,
};
use winit::platform::x11::EventLoopBuilderExtX11;

mod motion;

const WIDTH: usize = 1160;
const HEIGHT: usize = 740;

#[derive(Clone, Copy, Debug)]
enum SampleDialog {
    LocalMusic,
    YouTubeLink,
    SongDetails,
    Shortcuts,
}

#[derive(Clone, Copy)]
struct Screen {
    file: &'static str,
    tab: Tab,
    settings: SettingsSection,
    scroll: f32,
    scroll_anchor: Option<&'static str>,
    first_click: Option<&'static str>,
    expand: Option<&'static str>,
    /// The pointer rests here, so its explanation box is open in the picture.
    hover: Option<&'static str>,
    description: &'static str,
    appearance: AppearancePreferences,
    dialog: Option<SampleDialog>,
    size: [usize; 2],
}

impl Screen {
    const fn new(file: &'static str, tab: Tab, description: &'static str) -> Self {
        Self {
            file,
            tab,
            settings: SettingsSection::Appearance,
            scroll: 0.,
            scroll_anchor: None,
            first_click: None,
            expand: None,
            hover: None,
            description,
            appearance: LIGHT_GREEN,
            dialog: None,
            size: [WIDTH, HEIGHT],
        }
    }
}

const LIGHT_GREEN: AppearancePreferences = AppearancePreferences {
    mode: AppearanceMode::Light,
    theme: AppearanceTheme::Green,
    custom_accent: None,
    animations_enabled: true,
};
const DARK_GREEN: AppearancePreferences = AppearancePreferences {
    mode: AppearanceMode::Dark,
    ..LIGHT_GREEN
};
const DARK_CUSTOM: AppearancePreferences = AppearancePreferences {
    custom_accent: Some([240, 160, 48]),
    ..DARK_GREEN
};

fn wanted(file: &str) -> bool {
    std::env::var("BARDWIDTH_SCREENSHOT_ONLY")
        .map_or(true, |files| files.split(',').any(|name| name == file))
}

const SCREENS: &[Screen] = &[
    Screen {
        appearance: DARK_GREEN,
        ..Screen::new(
            "now-playing-dark.png",
            Tab::NowPlaying,
            "The focused player, current game situation and upcoming music in Dark mode.",
        )
    },
    Screen::new(
        "now-playing-light.png",
        Tab::NowPlaying,
        "The focused player in Light mode with the Green theme.",
    ),
    Screen {
        appearance: DARK_GREEN,
        size: [960, 600],
        ..Screen::new(
            "now-playing-compact.png",
            Tab::NowPlaying,
            "The player at the supported minimum window size of 960 by 600 pixels.",
        )
    },
    Screen::new(
        "welcome.png",
        Tab::NowPlaying,
        "A fresh start with no game or music loaded.",
    ),
    Screen {
        appearance: DARK_GREEN,
        size: [960, 600],
        ..Screen::new(
            "local-start.png",
            Tab::NowPlaying,
            "A new local-only library at the minimum window size.",
        )
    },
    Screen::new(
        "library.png",
        Tab::Library,
        "The searchable song library with rating and queue controls.",
    ),
    Screen::new(
        "library-folders.png",
        Tab::Folders,
        "Music folders grouped under Library with three clearly labeled sample paths.",
    ),
    Screen::new(
        "search.png",
        Tab::Find,
        "One search for the library and YouTube, with the source, language and version of each sample result.",
    ),
    Screen {
        appearance: DARK_GREEN,
        expand: Some("Not right?"),
        ..Screen::new(
            "correct-a-song.png",
            Tab::NowPlaying,
            "The Not right? menu corrects a mislabeled song, its language, its version or its channel.",
        )
    },
    Screen::new(
        "library-filters.png",
        Tab::Filters,
        "Music categories and the song language choice.",
    ),
    Screen {
        appearance: DARK_GREEN,
        scroll: -520.,
        scroll_anchor: Some("Skip these versions"),
        ..Screen::new(
            "filters-versions.png",
            Tab::Filters,
            "Skipped versions, blocked words and blocked channels.",
        )
    },
    Screen {
        scroll: -1400.,
        scroll_anchor: Some("Excluded genres"),
        expand: Some("Why songs are excluded"),
        ..Screen::new(
            "filters-exclusions.png",
            Tab::Filters,
            "Excluded genre tags, a sample disliked song and the actual expandable filter explanation.",
        )
    },
    Screen::new(
        "playlists.png",
        Tab::Playlists,
        "A loaded sample playlist with a check mark for every song and the choice to play nothing else.",
    ),
    Screen {
        appearance: DARK_GREEN,
        ..Screen::new(
            "playlist-order.png",
            Tab::Playlists,
            "A playlist in the listener's own order, with numbers, handles to move songs and one song left out.",
        )
    },
    Screen {
        appearance: DARK_GREEN,
        ..Screen::new(
            "playlist-only.png",
            Tab::NowPlaying,
            "Now playing while nothing but one playlist plays, with the way back to all music.",
        )
    },
    Screen {
        dialog: Some(SampleDialog::YouTubeLink),
        ..Screen::new(
            "youtube-link.png",
            Tab::Library,
            "The native YouTube link dialog with sample title, artist, genre and tempo fields.",
        )
    },
    Screen {
        dialog: Some(SampleDialog::LocalMusic),
        ..Screen::new(
            "add-music.png",
            Tab::Library,
            "The native file and folder import dialog. No file picker is opened.",
        )
    },
    Screen::new(
        "queue.png",
        Tab::Queue,
        "Manual requests and adaptive suggestions share a dedicated queue screen.",
    ),
    Screen {
        appearance: DARK_GREEN,
        ..Screen::new(
            "queue-dark.png",
            Tab::Queue,
            "The dedicated queue in Dark mode with the Green theme.",
        )
    },
    Screen::new(
        "undo-notice.png",
        Tab::Library,
        "A dislike confirmation that offers Undo without moving the page.",
    ),
    Screen::new(
        "queue-history.png",
        Tab::History,
        "Recently played songs, which can be played or queued again.",
    ),
    Screen {
        expand: Some("More"),
        ..Screen::new(
            "song-menu.png",
            Tab::Library,
            "The actual song menu opened by a pointer click, including ratings and song details.",
        )
    },
    Screen {
        appearance: AppearancePreferences {
            theme: AppearanceTheme::Slate,
            ..DARK_GREEN
        },
        dialog: Some(SampleDialog::SongDetails),
        ..Screen::new(
            "song-details.png",
            Tab::Library,
            "The native song editor in Dark mode with the Slate theme.",
        )
    },
    Screen::new(
        "game-sync.png",
        Tab::Games,
        "What the game is doing right now, the music it gets and how long every song plays.",
    ),
    Screen {
        appearance: DARK_GREEN,
        scroll: -400.,
        scroll_anchor: Some("Every song plays at least"),
        hover: Some("Softer in quiet moments"),
        ..Screen::new(
            "song-changes.png",
            Tab::Games,
            "How long every song plays at least, and the explanation of softer music in quiet moments.",
        )
    },
    Screen {
        appearance: DARK_GREEN,
        scroll: -500.,
        scroll_anchor: Some("Games to follow"),
        hover: Some("Only games I pick"),
        ..Screen::new(
            "game-sync-explained.png",
            Tab::Games,
            "Resting the pointer on a choice opens a box that explains it.",
        )
    },
    Screen {
        scroll: -800.,
        scroll_anchor: Some("Installed games"),
        first_click: Some("Installed games  ·  3"),
        expand: Some("Launcher scan details"),
        ..Screen::new(
            "game-scan.png",
            Tab::Games,
            "Sample launcher reports and saved games, including one unavailable library.",
        )
    },
    Screen {
        appearance: AppearancePreferences {
            theme: AppearanceTheme::Navy,
            ..DARK_GREEN
        },
        scroll: -200.,
        scroll_anchor: Some("Music for each moment"),
        ..Screen::new(
            "game-rules.png",
            Tab::Profiles,
            "Music for each moment of one game, in the Navy theme.",
        )
    },
    Screen {
        appearance: DARK_GREEN,
        ..Screen::new(
            "settings-appearance.png",
            Tab::Settings,
            "Appearance controls in the dedicated settings section with motion preferences.",
        )
    },
    Screen {
        appearance: DARK_CUSTOM,
        ..Screen::new(
            "settings-custom-accent.png",
            Tab::Settings,
            "The custom accent picker, hex value and readable preview in Dark mode.",
        )
    },
    Screen {
        settings: SettingsSection::Audio,
        ..Screen::new(
            "settings-audio.png",
            Tab::Settings,
            "Audio output and playback preferences in a dedicated settings section.",
        )
    },
    Screen {
        settings: SettingsSection::Support,
        appearance: DARK_GREEN,
        ..Screen::new(
            "settings-support.png",
            Tab::Settings,
            "Troubleshooting and diagnostics grouped in Support.",
        )
    },
    Screen {
        settings: SettingsSection::Support,
        appearance: DARK_GREEN,
        first_click: Some("Verbose logging"),
        expand: Some("Copy diagnostic report"),
        ..Screen::new(
            "diagnostics-copied.png",
            Tab::Settings,
            "Verbose logging is enabled through its checkbox before diagnostic copy confirms the report was copied.",
        )
    },
    Screen {
        settings: SettingsSection::Updates,
        ..Screen::new(
            "settings-updates.png",
            Tab::Settings,
            "The production Linux update controls with automatic checks disabled.",
        )
    },
    Screen {
        settings: SettingsSection::Credits,
        appearance: DARK_GREEN,
        ..Screen::new(
            "settings-credits.png",
            Tab::Settings,
            "Six mood covers, artist credits and the GitHub, Ko-fi and Patreon buttons.",
        )
    },
    Screen {
        settings: SettingsSection::Credits,
        size: [960, 600],
        ..Screen::new(
            "credits-compact.png",
            Tab::Settings,
            "The cover credits in light mode at the minimum window size.",
        )
    },
    Screen {
        appearance: DARK_GREEN,
        dialog: Some(SampleDialog::Shortcuts),
        ..Screen::new(
            "keyboard-shortcuts.png",
            Tab::NowPlaying,
            "The keyboard shortcut list opened with F1.",
        )
    },
    Screen {
        appearance: DARK_GREEN,
        expand: Some("Interface animations"),
        ..Screen::new(
            "animations-off.png",
            Tab::Settings,
            "The actual interface animation checkbox is turned off and the saved preference is acknowledged.",
        )
    },
];

#[allow(clippy::field_reassign_with_default)]
/// An invented song shape with an intro, verses, louder choruses and a fade.
fn sample_loudness() -> Arc<[u8]> {
    (0..crate::audio_analysis::WAVEFORM_BARS)
        .map(|bar| {
            let section = match bar {
                0..=13 => 0.18 + bar as f32 * 0.02,
                14..=43 | 76..=101 => 0.5,
                44..=75 | 102..=139 => 0.86,
                _ => 0.86 - (bar - 139) as f32 * 0.036,
            };
            let beat = ((bar * 37 % 11) as f32 / 11. - 0.5) * 0.26;
            ((section + beat).clamp(0.06, 1.) * 255.) as u8
        })
        .collect()
}

fn sample_view() -> View {
    let songs = [
        (
            "harbor",
            "Harbor After Rain",
            "Example game score",
            "Example Worlds",
            "video game soundtrack, ambient",
            0,
            78.,
            Mood::Ambient,
        ),
        (
            "lobby",
            "Before the Match",
            "Example arena score",
            "Lobby Themes",
            "video game soundtrack, suspense",
            0,
            84.,
            Mood::Tense,
        ),
        (
            "starlight",
            "Starlight Interlude",
            "Example anime score",
            "Evening Stories",
            "anime soundtrack, reflective",
            0,
            76.,
            Mood::Somber,
        ),
        (
            "trail",
            "Along the Ridge",
            "Example adventure score",
            "Open Trails",
            "video game soundtrack, orchestral",
            1,
            108.,
            Mood::Epic,
        ),
        (
            "drive",
            "Night Drive Study",
            "Example electronic artist",
            "Example Sessions",
            "electronic",
            2,
            140.,
            Mood::Energetic,
        ),
    ]
    .into_iter()
    .map(
        |(key, title, artist, album, genre, energy, bpm, tagged_mood)| Track {
            id: format!("sample:{key}"),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            genre: genre.into(),
            energy,
            bpm: Some(bpm),
            duration_secs: 204.,
            tagged_mood,
            ..Track::default()
        },
    )
    .collect();
    let league = DetectedGame {
        id: "riot:league:sample".into(),
        name: "League of Legends".into(),
        executables: vec!["league of legends.exe".into()],
        install_paths: Vec::new(),
    };
    let minecraft = DetectedGame {
        id: "minecraft:java:sample".into(),
        name: "Minecraft: Java Edition".into(),
        executables: vec!["javaw.exe".into()],
        install_paths: Vec::new(),
    };
    let steam = DetectedGame {
        id: "steam:548430:sample".into(),
        name: "Deep Rock Galactic".into(),
        executables: vec!["fsd-win64-shipping.exe".into()],
        install_paths: Vec::new(),
    };
    let mut db = Catalog::default();
    db.mode = SourceMode::Both;
    db.songs = Arc::new(songs);
    db.folders = vec![
        PathBuf::from("/Sample Music/Game Soundtracks"),
        PathBuf::from("/Sample Music/Anime Scores"),
        PathBuf::from("/Sample Music/Evening Mix"),
    ];
    db.playlists = Arc::new(vec![crate::catalog::SavedPlaylist {
        id: "sample:evening".into(),
        title: "Evening Soundtracks".into(),
        track_ids: db.songs.iter().map(|song| song.id.clone()).collect(),
        ..crate::catalog::SavedPlaylist::default()
    }]);
    db.detected_games = vec![league.clone(), minecraft.clone(), steam.clone()];
    db.music_categories = BTreeSet::from([MusicCategory::GameSoundtracks, MusicCategory::Anime]);
    db.youtube_game_music_only = true;
    db.volume = 0.7;
    db.fade = 4.;
    db.output_device = Some("sample:music-output".into());
    db.playback.consistent_volume = true;
    db.playback.idle_after_minutes = 10;
    db.playback.speech = PlaybackAction::Lower;
    db.playback.other_audio = PlaybackAction::Pause;
    db.language = LanguagePreferences {
        mode: LanguageMode::Except,
        languages: BTreeSet::from([Language::Hindi]),
    };
    db.blocked_words = BTreeSet::from(["karaoke".into(), "8D audio".into()]);
    db.blocked_channels = BTreeMap::from([("name:example edits".into(), "Example Edits".into())]);
    db.refresh();
    db.record_analysis(
        "sample:harbor",
        crate::audio_analysis::Analysis {
            waveform: sample_loudness(),
            ..Default::default()
        },
    );
    db.set_liked("sample:harbor", true);
    for id in [
        "sample:harbor",
        "sample:lobby",
        "sample:starlight",
        "sample:trail",
    ] {
        assert!(
            db.playable(id).is_some(),
            "The screenshot fixture must use eligible songs."
        );
    }
    let filter_counts = db.filter_counts();
    let report = ScanReport {
        availability: BTreeMap::new(),
        games: vec![league.clone(), minecraft.clone()],
        launchers: vec![
            LauncherReport {
                id: "riot".into(),
                name: "Riot Games".into(),
                games_found: 1,
                locations_checked: 2,
                locations_present: 2,
                records_checked: 3,
                ..LauncherReport::default()
            },
            LauncherReport {
                id: "minecraft".into(),
                name: "Minecraft".into(),
                games_found: 1,
                locations_checked: 2,
                locations_present: 1,
                records_checked: 2,
                ..LauncherReport::default()
            },
            LauncherReport {
                id: "steam".into(),
                name: "Steam".into(),
                locations_checked: 2,
                locations_present: 1,
                unavailable_installs: 1,
                ..LauncherReport::default()
            },
        ],
    };
    View {
        db: Arc::new(db),
        current: Some("sample:harbor".into()),
        current_selection_reason: "Waiting for a match: relaxed ambient music.".into(),
        queue_reasons: Arc::new(BTreeMap::from([
            (
                "sample:lobby".into(),
                "A quiet build-up before the match.".into(),
            ),
            (
                "sample:starlight".into(),
                "A reflective song for a quiet moment.".into(),
            ),
            ("sample:trail".into(), "Ready for a livelier moment.".into()),
        ])),
        live_reading: LiveReading {
            mood: Some(Mood::Ambient),
            energy: Some(0),
            scene: Some(Situation::Waiting),
            activity: "Waiting for a match",
            source: "Text in the game",
            status: "Live game reading",
            active: true,
            provisional: false,
        },
        capture_status: CaptureStatus {
            mode: CaptureMode::Foreground,
            foreground_known: true,
            ..CaptureStatus::default()
        },
        adaptive_response: crate::adaptive_music::Status::CurrentFits,
        action: Some(crate::action::Reading {
            pace: crate::action::Pace::Quiet,
            level: 0.21,
            hears: true,
            sees: true,
        }),
        next: Some("sample:lobby".into()),
        auto_queue: vec![
            "sample:lobby".into(),
            "sample:starlight".into(),
            "sample:trail".into(),
        ],
        audio_devices: Arc::new(vec![OutputDevice {
            id: "sample:music-output".into(),
            name: "Music (virtual output)".into(),
        }]),
        output_device_name: "Music (virtual output)".into(),
        elapsed: 67.,
        length: 204.,
        seekable: true,
        energy: 0,
        mood: Mood::Ambient,
        scene: Some(Situation::Waiting),
        scene_reason: "Matchmaking queue",
        game: Some("League of Legends".into()),
        game_scan_message: report.summary(),
        game_scan_report: Arc::new(report),
        saved_game_status: Arc::new(BTreeMap::from([
            (league.id, SavedGameStatus::FoundThisScan),
            (minecraft.id, SavedGameStatus::FoundThisScan),
            (steam.id, SavedGameStatus::LocationUnavailable),
        ])),
        monitors: Arc::new(vec![Monitor {
            id: "sample:main".into(),
            label: "Main display · 1920 × 1080".into(),
            primary: true,
            bounds: [0, 0, 1920, 1080],
        }]),
        system_status: "Example output and activity signals.".into(),
        controller_status: "Example controller input. Support depends on the device and platform."
            .into(),
        filter_counts: Arc::new(filter_counts),
        library_writable: true,
        ..View::default()
    }
}

/// Invented uploads that show how each kind of result is labelled.
fn sample_results() -> Found {
    let songs = [
        (
            "sample00001",
            "Attack on Titan Season 2 Opening (Official)",
            "Example Records",
            252.,
        ),
        (
            "sample00002",
            "Attack on Titan OST - Beyond the Wall",
            "Example Soundtracks",
            228.,
        ),
        (
            "sample00003",
            "ATTACK ON TITAN x PHONK EDIT",
            "Example Uploads",
            131.,
        ),
        (
            "sample00004",
            "Attack on Titan Opening Hindi Version",
            "Example Voices",
            96.,
        ),
        (
            "sample00005",
            "Attack on Titan Theme - Piano Cover",
            "Example Keys",
            187.,
        ),
    ]
    .into_iter()
    .map(|(id, title, artist, seconds)| Track {
        id: format!("yt:{id}"),
        title: title.into(),
        artist: artist.into(),
        energy: 2,
        duration_secs: seconds,
        ..Track::default()
    })
    .collect();
    Found {
        query: "attack on titan".into(),
        songs,
        error: String::new(),
    }
}

fn fixture_app(ctx: &Context, view: &View) -> App {
    style(ctx);
    ctx.set_pixels_per_point(1.0);
    App {
        startup_confirmed: false,
        updates: crate::update::Updates::fixture(),
        engine: Engine::fixture(view.clone()),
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
        state: Interface {
            sample: true,
            ..Interface::default()
        },
    }
}

fn shape_text_position(shape: &Shape, label: &str) -> Option<Pos2> {
    shape_text_rect(shape, label).map(|rect| rect.center())
}

fn shape_text_rect(shape: &Shape, label: &str) -> Option<Rect> {
    match shape {
        Shape::Text(text) if text.galley.text() == label => {
            // Right-aligned text extends to the left of its origin.
            Some(text.galley.rect.translate(text.pos.to_vec2()))
        }
        Shape::Vec(shapes) => shapes
            .iter()
            .find_map(|shape| shape_text_rect(shape, label)),
        _ => None,
    }
}

fn text_position(ctx: &Context, label: &str) -> Option<Pos2> {
    text_rect(ctx, label).map(|rect| rect.center())
}

fn text_rect(ctx: &Context, label: &str) -> Option<Rect> {
    let mut layers = ctx.memory(|memory| memory.layer_ids().collect::<Vec<_>>());
    layers.push(LayerId::background());
    let layers: Vec<_> = layers
        .into_iter()
        .map(|layer| {
            (
                layer,
                ctx.layer_transform_to_global(layer).unwrap_or_default(),
            )
        })
        .collect();
    ctx.graphics(|graphics| {
        layers.into_iter().rev().find_map(|(layer, transform)| {
            graphics.get(layer)?.all_entries().find_map(|clipped| {
                shape_text_rect(&clipped.shape, label)
                    .filter(|rect| clipped.clip_rect.contains(rect.center()))
                    .map(|rect| transform * rect)
            })
        })
    })
}

#[derive(Default)]
struct ResultState {
    files: Vec<(String, AppearancePreferences)>,
    error: Option<String>,
}

struct CaptureApp {
    app: App,
    view: View,
    commands: mpsc::Receiver<Command>,
    output: PathBuf,
    result: Arc<Mutex<ResultState>>,
    page: usize,
    frames: u32,
    input: Vec<Event>,
    started: Instant,
}

impl CaptureApp {
    fn fail(&self, ctx: &Context, message: String) {
        self.result.lock().unwrap().error = Some(message);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn save_screenshot(&self, image: &ColorImage, screen: Screen) -> Result<(), String> {
        if image.size != screen.size {
            return Err(format!(
                "Expected {:?} client pixels, got {:?}.",
                screen.size, image.size
            ));
        }
        let colors = Palette::new(
            screen.appearance,
            screen.appearance.mode == AppearanceMode::Dark,
        );
        if image
            .pixels
            .iter()
            .filter(|pixel| **pixel == colors.accent)
            .count()
            < 100
            || image
                .pixels
                .iter()
                .filter(|pixel| **pixel == colors.header)
                .count()
                < 100
        {
            return Err(
                "The native screenshot does not contain the rendered Bardwidth interface.".into(),
            );
        }
        let bytes: Vec<_> = image
            .pixels
            .iter()
            .flat_map(|color| color.to_array())
            .collect();
        image::save_buffer_with_format(
            self.output.join(screen.file),
            &bytes,
            screen.size[0] as u32,
            screen.size[1] as u32,
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        )
        .map_err(|error| error.to_string())
    }
}

impl eframe::App for CaptureApp {
    fn raw_input_hook(&mut self, _: &Context, raw: &mut RawInput) {
        raw.events.append(&mut self.input);
    }

    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.page >= SCREENS.len() || self.result.lock().unwrap().error.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if self.started.elapsed() > Duration::from_secs(180) {
            self.fail(
                ctx,
                "Native screenshot capture exceeded 180 seconds.".into(),
            );
            return;
        }
        let screenshots = ctx.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| {
                    if let Event::Screenshot {
                        user_data, image, ..
                    } = event
                    {
                        user_data
                            .data
                            .as_ref()?
                            .downcast_ref::<usize>()
                            .map(|page| (*page, image.clone()))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        });
        for (page, image) in screenshots {
            if page != self.page || self.page >= SCREENS.len() {
                continue;
            }
            let screen = SCREENS[self.page];
            if let Err(error) = self.save_screenshot(&image, screen) {
                self.fail(ctx, error);
                return;
            }
            self.result
                .lock()
                .unwrap()
                .files
                .push((screen.file.into(), self.view.db.appearance));
            self.page += 1;
            self.frames = 0;
            if self.page == SCREENS.len() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
        }
        if self.frames == 0 {
            // A few pictures are enough while a page is being designed.
            while self.page < SCREENS.len() && !wanted(SCREENS[self.page].file) {
                self.page += 1;
            }
            if self.page == SCREENS.len() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
        }
        let screen = SCREENS[self.page];
        if self.frames == 0 {
            // Each image starts with independent scroll and expansion state.
            ctx.memory_mut(|memory| memory.data.clear());
            self.view = match screen.file {
                "welcome.png" | "local-start.png" => View::default(),
                _ => sample_view(),
            };
            if screen.file == "local-start.png" {
                Arc::make_mut(&mut self.view.db).set_mode(SourceMode::Personal);
            }
            Arc::make_mut(&mut self.view.db).appearance = screen.appearance;
            self.app.appearance_pending = None;
            self.app.appearance_hex.clear();
            self.app.appearance_hex_source = None;
            self.app.appearance_hex_error = false;
            self.app.diagnostic_copied_until = None;
            self.app.settings_section = screen.settings;
            self.app.playlist = playlists::PlaylistPage::default();
            self.app.search = Search::default();
            self.app.dialog = screen.dialog.map(|dialog| match dialog {
                SampleDialog::LocalMusic => Dialog::Add,
                SampleDialog::YouTubeLink => Dialog::Link {
                    url: "https://music.youtube.com/watch?v=sample00001".into(),
                    track: self.view.db.songs[0].clone(),
                    invalid: false,
                },
                SampleDialog::SongDetails => Dialog::Edit(self.view.db.songs[0].clone()),
                SampleDialog::Shortcuts => Dialog::Shortcuts,
            });
            self.app.state.finder = find::Finder::default();
            self.app.state.toasts.clear();
            if screen.file == "undo-notice.png" {
                let song = self.view.db.songs[2].clone();
                Arc::make_mut(&mut self.view.db).set_disliked(&song.id, true);
                self.app.dislike(ctx, &song, true);
            }
            if screen.tab == Tab::Find {
                self.app.state.finder = find::Finder::sample("attack on titan");
                self.view.found = Arc::new(sample_results());
                Arc::make_mut(&mut self.view.db).youtube_game_music_only = false;
            }
            if screen.file == "correct-a-song.png" {
                let song = sample_results().songs.remove(3);
                self.view.current = Some(song.id.clone());
                self.view.current_selection_reason =
                    "Lots of action: high energy tense music.".into();
                let db = Arc::make_mut(&mut self.view.db);
                db.youtube_game_music_only = false;
                db.language = LanguagePreferences::default();
                db.merge(vec![song]);
                self.view.action = Some(crate::action::Reading {
                    pace: crate::action::Pace::Action,
                    level: 0.86,
                    hears: true,
                    sees: true,
                });
                self.view.live_reading = LiveReading {
                    mood: Some(Mood::Tense),
                    energy: Some(2),
                    scene: Some(Situation::Combat),
                    activity: crate::action::Pace::Action.label(),
                    source: "The game's sound and movement",
                    status: "Live game reading",
                    active: true,
                    provisional: false,
                };
            }
            if screen.tab == Tab::History {
                let db = Arc::make_mut(&mut self.view.db);
                for id in [
                    "sample:trail",
                    "sample:starlight",
                    "sample:lobby",
                    "sample:harbor",
                ] {
                    db.played(id);
                }
            }
            if screen.file == "filters-exclusions.png" {
                let db = Arc::make_mut(&mut self.view.db);
                db.set_disliked("sample:drive", true);
                db.genres.insert("heavy metal".into());
                db.refresh();
                self.view.filter_counts = Arc::new(db.filter_counts());
            }
            if screen.file.starts_with("playlist-") {
                let db = Arc::make_mut(&mut self.view.db);
                let id = db.playlists[0].id.clone();
                db.let_playlist_through(&id);
                db.set_playlist_order(&id, crate::catalog::PlaylistOrder::Mine);
                db.check_playlist_songs(&id, &["sample:starlight".into()], false);
                if screen.file == "playlist-only.png" {
                    db.play_only(&id);
                    db.note_playlist_song("sample:harbor");
                    self.view.current_selection_reason =
                        "Playing Evening Soundtracks in your order.".into();
                    self.view.adaptive_response = crate::adaptive_music::Status::OwnOrder;
                }
                db.refresh();
                self.view.auto_queue = db.upcoming_in_order(&BTreeSet::new(), 5);
                self.view.next = self.view.auto_queue.first().cloned();
            }
            if screen.tab == Tab::Queue {
                Arc::make_mut(&mut self.view.db).queue("sample:trail".into(), true);
                self.view.next = Some("sample:trail".into());
                self.view.auto_queue.retain(|id| id != "sample:trail");
            }
            if screen.tab == Tab::Profiles {
                self.view.game = Some("league of legends.exe".into());
            }
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                screen.size[0] as f32,
                screen.size[1] as f32,
            )));
        }
        self.app.tab = screen.tab;
        self.app.paint(ctx, &self.view);
        for command in self.commands.try_iter() {
            // Publish the clicked preference as the worker does in a live session.
            match command {
                Command::VerboseLogging(enabled) => {
                    Arc::make_mut(&mut self.view.db).verbose_logging = enabled;
                }
                Command::Appearance(preferences) => {
                    Arc::make_mut(&mut self.view.db).appearance = preferences;
                }
                _ => {}
            }
        }
        self.frames += 1;
        // The last correction comes before the pointer rests on something.
        let scrolls = matches!(self.frames, 3 | 32) || self.frames == 50 && screen.hover.is_none();
        if scrolls && screen.scroll != 0. {
            let anchor = screen.scroll_anchor.unwrap_or("");
            let position = text_position(ctx, anchor);
            let scroll = position.map_or(
                if self.frames == 3 { screen.scroll } else { 0. },
                |position| 280. - position.y,
            );
            self.input.extend([
                Event::PointerMoved(pos2(350., 350.)),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., scroll),
                    modifiers: Modifiers::default(),
                },
            ]);
        }
        let click = if self.frames == 20 {
            screen.first_click
        } else if self.frames == 42 {
            if screen.file == "diagnostics-copied.png" && !self.view.db.verbose_logging {
                self.fail(
                    ctx,
                    "The verbose logging checkbox did not enable logging.".into(),
                );
                return;
            }
            screen.expand
        } else {
            None
        };
        if let Some(label) = click {
            let Some(position) = text_position(ctx, label) else {
                self.fail(
                    ctx,
                    format!("The actual UI did not expose {label:?} after scrolling."),
                );
                return;
            };
            self.input.push(Event::PointerMoved(position));
            for pressed in [true, false] {
                self.input.push(Event::PointerButton {
                    pos: position,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                });
            }
        }
        if self.frames == 44 {
            let rest = match screen.hover {
                None => pos2(3., 3.),
                Some(label) => match text_position(ctx, label) {
                    Some(position) => position,
                    None => {
                        self.fail(ctx, format!("The actual UI did not expose {label:?}."));
                        return;
                    }
                },
            };
            self.input.push(Event::PointerMoved(rest));
        }
        // An explanation opens after the pointer has been still for a moment.
        let capture_frame = match (screen.hover, screen.scroll) {
            (Some(_), _) => 120,
            (None, 0.) => 60,
            _ => 80,
        };
        if self.frames == capture_frame {
            if screen.file == "animations-off.png" && self.view.db.appearance.animations_enabled {
                self.fail(
                    ctx,
                    "The animation checkbox did not disable animations.".into(),
                );
                return;
            }
            if screen.file == "diagnostics-copied.png"
                && text_position(ctx, "Diagnostic report copied to clipboard.").is_none()
            {
                self.fail(
                    ctx,
                    "The diagnostic copy confirmation was not visible.".into(),
                );
                return;
            }
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(self.page)));
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

fn write_manifest(output: &Path, captured: &ResultState) {
    let manifest = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"), "author": "Haytam Elbouhmidi", "sample_data": true,
        "renderer": "eframe / egui Glow", "capture": "ViewportCommand::Screenshot and Event::Screenshot",
        "source": "src/ui.rs App::paint",
        "screens": SCREENS.iter().map(|screen| {
            let appearance = captured.files.iter().find(|(file, _)| file == screen.file).unwrap().1;
            serde_json::json!({"file": screen.file, "description": screen.description, "viewport_pixels": screen.size, "appearance": appearance, "dialog": screen.dialog.map(|dialog| format!("{dialog:?}"))})
        }).collect::<Vec<_>>(),
        "limits": "These are rendered UI fixtures. They do not demonstrate live game recognition, installed games, audio playback or controller hardware."
    });
    std::fs::write(
        output.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

#[test]
fn appearance_controls_apply_custom_colors_and_reset() {
    fn frame(ctx: &Context, app: &mut App, view: &View, events: Vec<Event>) -> FullOutput {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(WIDTH as f32, HEIGHT as f32),
                )),
                events,
                focused: true,
                ..RawInput::default()
            },
            |ctx| app.paint(ctx, view),
        )
    }

    fn click(ctx: &Context, app: &mut App, view: &View, label: &str) {
        let output = frame(ctx, app, view, Vec::new());
        let position = output
            .shapes
            .iter()
            .find_map(|clipped| {
                shape_text_position(&clipped.shape, label)
                    .filter(|point| clipped.clip_rect.contains(*point))
            })
            .unwrap_or_else(|| panic!("The actual UI did not expose {label:?}."));
        let _ = frame(ctx, app, view, vec![Event::PointerMoved(position)]);
        for pressed in [true, false] {
            let _ = frame(
                ctx,
                app,
                view,
                vec![Event::PointerButton {
                    pos: position,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                }],
            );
        }
    }

    fn acknowledge(ctx: &Context, app: &mut App, view: &mut View) {
        // The native fixture has no worker. Publish the command result as the engine does.
        Arc::make_mut(&mut view.db).appearance = app.appearance_pending.unwrap();
        let _ = frame(ctx, app, view, Vec::new());
        assert!(app.appearance_pending.is_none());
    }

    fn enter_hex(ctx: &Context, app: &mut App, view: &View, value: &str) {
        let current = app.appearance_hex.clone();
        click(ctx, app, view, &current);
        let select_all = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::default()
        };
        let _ = frame(
            ctx,
            app,
            view,
            vec![
                Event::Key {
                    key: Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: select_all,
                },
                Event::Text(value.to_owned()),
                Event::Key {
                    key: Key::A,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: select_all,
                },
            ],
        );
        click(ctx, app, view, "Apply color");
    }

    let ctx = Context::default();
    let mut view = sample_view();
    let mut app = fixture_app(&ctx, &view);
    app.tab = Tab::Settings;
    let _ = frame(&ctx, &mut app, &view, Vec::new());

    click(&ctx, &mut app, &view, "Dark");
    assert_eq!(app.appearance_pending.unwrap().mode, AppearanceMode::Dark);
    assert!(appearance::current(&ctx).dark);
    acknowledge(&ctx, &mut app, &mut view);

    // Enabling a custom accent keeps the exact color already shown on screen.
    let dark_green = appearance::current(&ctx).accent;
    assert_eq!(dark_green, Color32::from_rgb(81, 227, 176));
    click(&ctx, &mut app, &view, "Custom accent color");
    assert_eq!(
        app.appearance_pending.unwrap().custom_accent,
        Some([dark_green.r(), dark_green.g(), dark_green.b()])
    );
    acknowledge(&ctx, &mut app, &mut view);

    enter_hex(&ctx, &mut app, &view, "#ZZZZZZ");
    assert!(app.appearance_hex_error);
    assert!(app.appearance_pending.is_none());
    assert_eq!(appearance::current(&ctx).accent, dark_green);

    enter_hex(&ctx, &mut app, &view, "#F0A030");
    assert!(!app.appearance_hex_error);
    assert_eq!(
        app.appearance_pending.unwrap().custom_accent,
        Some([240, 160, 48])
    );
    assert_eq!(
        appearance::current(&ctx).accent,
        Color32::from_rgb(240, 160, 48)
    );
    acknowledge(&ctx, &mut app, &mut view);

    click(&ctx, &mut app, &view, "Navy");
    let navy = app.appearance_pending.unwrap();
    assert_eq!(navy.mode, AppearanceMode::Dark);
    assert_eq!(navy.theme, AppearanceTheme::Navy);
    assert_eq!(navy.custom_accent, None);
    acknowledge(&ctx, &mut app, &mut view);

    click(&ctx, &mut app, &view, "Reset appearance");
    assert_eq!(
        app.appearance_pending,
        Some(AppearancePreferences::default())
    );
    assert!(!appearance::current(&ctx).dark);
    assert_eq!(
        appearance::current(&ctx).accent,
        Color32::from_rgb(0, 132, 61)
    );
}

#[test]
fn diagnostic_copy_emits_report_and_visible_confirmation_then_expires() {
    let ctx = Context::default();
    let mut view = sample_view();
    let mut app = fixture_app(&ctx, &view);
    let (tx, commands) = mpsc::channel();
    app.engine.tx = tx;
    let frame = |app: &mut App, view: &View, time: f64, events: Vec<Event>| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 200.))),
                time: Some(time),
                events,
                focused: true,
                ..RawInput::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| app.diagnostic_copy_controls(ui, view));
            },
        )
    };
    let pointer = |position, pressed| Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    assert!(!view.db.verbose_logging);
    let output = frame(&mut app, &view, 0.0, Vec::new());
    let verbose_position = output
        .shapes
        .iter()
        .find_map(|shape| shape_text_position(&shape.shape, "Verbose logging"))
        .expect("The verbose logging option must be visible.");
    let _ = frame(
        &mut app,
        &view,
        0.1,
        vec![Event::PointerMoved(verbose_position)],
    );
    let _ = frame(&mut app, &view, 0.2, vec![pointer(verbose_position, true)]);
    let _ = frame(&mut app, &view, 0.3, vec![pointer(verbose_position, false)]);
    let Command::VerboseLogging(enabled) = commands
        .try_recv()
        .expect("The pointer click must send a logging preference.")
    else {
        panic!("The checkbox sent an unrelated command.");
    };
    assert!(enabled);
    // The worker-free fixture publishes the actual command value before copying.
    Arc::make_mut(&mut view.db).verbose_logging = enabled;
    let output = frame(&mut app, &view, 1.0, Vec::new());
    let position = output
        .shapes
        .iter()
        .find_map(|shape| shape_text_position(&shape.shape, "Copy diagnostic report"))
        .expect("The copy action must be visible.");
    let _ = frame(&mut app, &view, 1.1, vec![Event::PointerMoved(position)]);
    let _ = frame(&mut app, &view, 1.2, vec![pointer(position, true)]);
    let copied = frame(&mut app, &view, 1.3, vec![pointer(position, false)]);
    assert!(copied.platform_output.commands.iter().any(|command| {
        matches!(command, OutputCommand::CopyText(text) if text == &crate::diagnostics::report(&view))
    }));
    let visible = frame(&mut app, &view, 1.4, Vec::new());
    assert!(
        visible
            .shapes
            .iter()
            .any(|shape| shape_text_position(&shape.shape, "Copied").is_some())
    );
    assert!(visible.shapes.iter().any(|shape| {
        shape_text_position(&shape.shape, "Diagnostic report copied to clipboard.").is_some()
    }));
    let expired = frame(&mut app, &view, 5.4, Vec::new());
    assert!(
        expired
            .shapes
            .iter()
            .any(|shape| { shape_text_position(&shape.shape, "Copy diagnostic report").is_some() })
    );
    assert!(expired.shapes.iter().all(|shape| {
        shape_text_position(&shape.shape, "Diagnostic report copied to clipboard.").is_none()
    }));
    let _ = frame(
        &mut app,
        &view,
        5.5,
        vec![Event::PointerMoved(verbose_position)],
    );
    let _ = frame(&mut app, &view, 5.6, vec![pointer(verbose_position, true)]);
    let _ = frame(&mut app, &view, 5.7, vec![pointer(verbose_position, false)]);
    assert!(matches!(
        commands.try_recv(),
        Ok(Command::VerboseLogging(false))
    ));
}

fn interaction_frame(
    ctx: &Context,
    app: &mut App,
    view: &View,
    events: Vec<Event>,
    size: Vec2,
) -> FullOutput {
    ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            focused: true,
            ..RawInput::default()
        },
        |ctx| app.paint(ctx, view),
    )
}

fn click_visible_label(ctx: &Context, app: &mut App, view: &View, label: &str, size: Vec2) {
    let output = interaction_frame(ctx, app, view, Vec::new(), size);
    let position = output
        .shapes
        .iter()
        .find_map(|clipped| {
            shape_text_position(&clipped.shape, label)
                .filter(|point| clipped.clip_rect.contains(*point))
        })
        .unwrap_or_else(|| panic!("The {size:?} interface did not expose {label:?}."));
    let _ = interaction_frame(ctx, app, view, vec![Event::PointerMoved(position)], size);
    for pressed in [true, false] {
        let _ = interaction_frame(
            ctx,
            app,
            view,
            vec![Event::PointerButton {
                pos: position,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            }],
            size,
        );
    }
}

#[test]
fn motion_checkbox_saves_immediately_and_color_reset_keeps_it_disabled() {
    let ctx = Context::default();
    let mut view = sample_view();
    let mut app = fixture_app(&ctx, &view);
    app.tab = Tab::Settings;
    let (tx, commands) = mpsc::channel();
    app.engine.tx = tx;
    click_visible_label(
        &ctx,
        &mut app,
        &view,
        "Interface animations",
        vec2(WIDTH as f32, HEIGHT as f32),
    );
    let Command::Appearance(preferences) = commands.try_recv().unwrap() else {
        panic!("The motion checkbox must send a saved appearance preference.");
    };
    assert!(!preferences.animations_enabled);
    assert_eq!(ctx.style().animation_time, 0.);
    Arc::make_mut(&mut view.db).appearance = preferences;
    let _ = interaction_frame(
        &ctx,
        &mut app,
        &view,
        Vec::new(),
        vec2(WIDTH as f32, HEIGHT as f32),
    );
    assert!(app.appearance_pending.is_none());
    click_visible_label(
        &ctx,
        &mut app,
        &view,
        "Navy",
        vec2(WIDTH as f32, HEIGHT as f32),
    );
    let Command::Appearance(preferences) = commands.try_recv().unwrap() else {
        panic!("Changing the theme must save its appearance preference.");
    };
    Arc::make_mut(&mut view.db).appearance = preferences;
    click_visible_label(
        &ctx,
        &mut app,
        &view,
        "Reset appearance",
        vec2(WIDTH as f32, HEIGHT as f32),
    );
    let Command::Appearance(preferences) = commands.try_recv().unwrap() else {
        panic!("Resetting colors must save its appearance preference.");
    };
    assert!(!preferences.animations_enabled);
    assert_eq!(preferences.theme, AppearanceTheme::Green);
    assert_eq!(ctx.style().animation_time, 0.);
}

#[test]
#[ignore = "Requires an X11 display, OpenGL and BARDWIDTH_SCREENSHOT_DIR"]
fn native_ui_screenshots() {
    let output = PathBuf::from(
        std::env::var_os("BARDWIDTH_SCREENSHOT_DIR")
            .expect("Set an output directory for native screenshots."),
    );
    assert!(
        output.is_absolute(),
        "Use an absolute screenshot output directory."
    );
    std::fs::create_dir_all(&output).unwrap();
    let result = Arc::new(Mutex::new(ResultState::default()));
    let captured = result.clone();
    let destination = output.clone();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([WIDTH as f32, HEIGHT as f32])
            .with_resizable(false)
            .with_decorations(false),
        renderer: eframe::Renderer::Glow,
        event_loop_builder: Some(Box::new(|builder| {
            builder.with_x11().with_any_thread(true);
        })),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "Bardwidth native UI samples",
        options,
        Box::new(move |creation| {
            let view = sample_view();
            let mut app = fixture_app(&creation.egui_ctx, &view);
            let (tx, commands) = mpsc::channel();
            app.engine.tx = tx;
            Ok(Box::new(CaptureApp {
                app,
                view,
                commands,
                output: destination,
                result: captured,
                page: 0,
                frames: 0,
                input: Vec::new(),
                started: Instant::now(),
            }))
        }),
    )
    .unwrap();
    let result = result.lock().unwrap();
    assert!(
        result.error.is_none(),
        "{}",
        result.error.as_deref().unwrap_or_default()
    );
    assert_eq!(
        result.files.len(),
        SCREENS.iter().filter(|screen| wanted(screen.file)).count(),
        "The native renderer did not return every requested screenshot."
    );
    if result.files.len() == SCREENS.len() {
        write_manifest(&output, &result);
    }
}

#[test]
#[ignore = "Requires an X11 display, OpenGL and BARDWIDTH_MOTION_DIR"]
fn native_motion_recordings() {
    motion::capture();
}
