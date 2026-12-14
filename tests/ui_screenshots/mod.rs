//! Bardwidth v0.20.1 | Native settings, verbose logging and diagnostic copy interactions.

use super::*;
use crate::{
    appearance::{
        Mode as AppearanceMode, Palette, Preferences as AppearancePreferences,
        Theme as AppearanceTheme,
    },
    audio::OutputDevice,
    engine::LiveReading,
    game::{CaptureMode, CaptureStatus, Monitor},
    installed_games::{DetectedGame, LauncherReport, SavedGameStatus, ScanReport},
    profile::Situation,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Mutex, mpsc},
    time::Instant,
};
use winit::platform::x11::EventLoopBuilderExtX11;

const WIDTH: usize = 1160;
const HEIGHT: usize = 740;

#[derive(Clone, Copy)]
struct Screen {
    file: &'static str,
    tab: Tab,
    scroll: f32,
    expand: Option<&'static str>,
    description: &'static str,
    appearance: AppearancePreferences,
    dialog: bool,
}

const LIGHT_GREEN: AppearancePreferences = AppearancePreferences {
    mode: AppearanceMode::Light,
    theme: AppearanceTheme::Green,
    custom_accent: None,
};
const DARK_GREEN: AppearancePreferences = AppearancePreferences {
    mode: AppearanceMode::Dark,
    ..LIGHT_GREEN
};
const DARK_CUSTOM: AppearancePreferences = AppearancePreferences {
    custom_accent: Some([240, 160, 48]),
    ..DARK_GREEN
};

const SCREENS: [Screen; 12] = [
    Screen {
        file: "queue-and-mood.png",
        tab: Tab::Queue,
        scroll: 0.,
        expand: None,
        description: "Flexible automatic suggestions, selection reasons and a League matchmaking reading.",
        appearance: LIGHT_GREEN,
        dialog: false,
    },
    Screen {
        file: "game-scan.png",
        tab: Tab::Games,
        scroll: -440.,
        expand: Some("Launcher scan details"),
        description: "Sample launcher reports and saved games, including one unavailable library.",
        appearance: LIGHT_GREEN,
        dialog: false,
    },
    Screen {
        file: "playback-settings.png",
        tab: Tab::Settings,
        scroll: -560.,
        expand: None,
        description: "Measured volume, output scope and independent playback interruption preferences.",
        appearance: LIGHT_GREEN,
        dialog: false,
    },
    Screen {
        file: "music-filters.png",
        tab: Tab::Filters,
        scroll: 0.,
        expand: Some("Why songs are excluded"),
        description: "Video game and anime categories with the actual eligibility explanation controls.",
        appearance: LIGHT_GREEN,
        dialog: false,
    },
    Screen {
        file: "queue-light.png",
        tab: Tab::Queue,
        scroll: 0.,
        expand: None,
        description: "The native player and queue in Light mode with the Green theme.",
        appearance: LIGHT_GREEN,
        dialog: false,
    },
    Screen {
        file: "queue-dark.png",
        tab: Tab::Queue,
        scroll: 0.,
        expand: None,
        description: "The same native player and queue in Dark mode with the Green theme.",
        appearance: DARK_GREEN,
        dialog: false,
    },
    Screen {
        file: "appearance-dark.png",
        tab: Tab::Settings,
        scroll: 0.,
        expand: None,
        description: "Dark mode with native mode controls, five presets and the appearance preview.",
        appearance: DARK_GREEN,
        dialog: false,
    },
    Screen {
        file: "appearance-custom.png",
        tab: Tab::Settings,
        scroll: 0.,
        expand: None,
        description: "A custom warm amber accent with the color picker, hex value and readable preview.",
        appearance: DARK_CUSTOM,
        dialog: false,
    },
    Screen {
        file: "filters-teal-light.png",
        tab: Tab::Filters,
        scroll: 0.,
        expand: Some("Why songs are excluded"),
        description: "The Teal preset in Light mode with the music category and exclusion controls.",
        appearance: AppearancePreferences {
            theme: AppearanceTheme::Teal,
            ..LIGHT_GREEN
        },
        dialog: false,
    },
    Screen {
        file: "profiles-navy-dark.png",
        tab: Tab::Profiles,
        scroll: 0.,
        expand: None,
        description: "The Navy preset in Dark mode with the production per-game soundtrack rules.",
        appearance: AppearancePreferences {
            theme: AppearanceTheme::Navy,
            ..DARK_GREEN
        },
        dialog: false,
    },
    Screen {
        file: "dialog-slate-dark.png",
        tab: Tab::Library,
        scroll: 0.,
        expand: None,
        description: "The Slate preset in Dark mode with the production song editing dialog.",
        appearance: AppearancePreferences {
            theme: AppearanceTheme::Slate,
            ..DARK_GREEN
        },
        dialog: true,
    },
    Screen {
        file: "diagnostics-copied.png",
        tab: Tab::Settings,
        scroll: -5000.,
        expand: Some("Copy diagnostic report"),
        description: "Verbose logging is enabled through its actual checkbox before the diagnostic copy button confirms the report was copied.",
        appearance: DARK_GREEN,
        dialog: false,
    },
];

#[allow(clippy::field_reassign_with_default)]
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
        ),
        (
            "lobby",
            "Before the Match",
            "Example arena score",
            "Lobby Themes",
            "video game soundtrack, ambient",
            0,
            84.,
        ),
        (
            "starlight",
            "Starlight Interlude",
            "Example anime score",
            "Evening Stories",
            "anime soundtrack, ambient",
            0,
            76.,
        ),
        (
            "trail",
            "Along the Ridge",
            "Example adventure score",
            "Open Trails",
            "video game soundtrack, orchestral",
            1,
            108.,
        ),
        (
            "drive",
            "Night Drive Study",
            "Example electronic artist",
            "Example Sessions",
            "electronic",
            2,
            140.,
        ),
    ]
    .into_iter()
    .map(|(key, title, artist, album, genre, energy, bpm)| Track {
        id: format!("sample:{key}"),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        genre: genre.into(),
        energy,
        bpm: Some(bpm),
        duration_secs: 204.,
        tagged_mood: Mood::Ambient,
        ..Track::default()
    })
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
    db.refresh();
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
        current_selection_reason:
            "Calm music for the matchmaking queue. Fits your video game music category.".into(),
        queue_reasons: Arc::new(BTreeMap::from([
            (
                "sample:lobby".into(),
                "Waiting for a match. Calm game music with a different soundtrack.".into(),
            ),
            (
                "sample:starlight".into(),
                "Calm anime music within your enabled categories.".into(),
            ),
            (
                "sample:trail".into(),
                "A steady option ready for the next scene.".into(),
            ),
        ])),
        live_reading: LiveReading {
            mood: Some(Mood::Ambient),
            energy: Some(0),
            scene: Some(Situation::Waiting),
            activity: "Waiting for a match",
            source: "League client and matchmaking cues",
            status: "Current game situation",
            active: true,
            provisional: false,
        },
        capture_status: CaptureStatus {
            mode: CaptureMode::Foreground,
            foreground_known: true,
            ..CaptureStatus::default()
        },
        adaptive_response: crate::adaptive_music::Status::CurrentFits,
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
        message: "Example library and activity. Screenshots use sample data.".into(),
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
        tab: Tab::Queue,
        dialog: None,
        search: Search::default(),
        playlist: PlaylistSelection::default(),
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
    }
}

fn shape_text_position(shape: &Shape, label: &str) -> Option<Pos2> {
    match shape {
        Shape::Text(text) if text.galley.text() == label => {
            Some(text.pos + text.galley.size() * 0.5)
        }
        Shape::Vec(shapes) => shapes
            .iter()
            .find_map(|shape| shape_text_position(shape, label)),
        _ => None,
    }
}

fn text_position(ctx: &Context, label: &str) -> Option<Pos2> {
    ctx.graphics(|graphics| {
        graphics
            .get(LayerId::background())?
            .all_entries()
            .find_map(|clipped| {
                shape_text_position(&clipped.shape, label)
                    .filter(|point| clipped.clip_rect.contains(*point))
            })
    })
}

#[derive(Default)]
struct ResultState {
    files: Vec<String>,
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
        if image.size != [WIDTH, HEIGHT] {
            return Err(format!(
                "Expected {WIDTH} × {HEIGHT} client pixels, got {:?}.",
                image.size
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
            WIDTH as u32,
            HEIGHT as u32,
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
        if self.started.elapsed() > Duration::from_secs(60) {
            self.fail(ctx, "Native screenshot capture exceeded 60 seconds.".into());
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
            self.result.lock().unwrap().files.push(screen.file.into());
            self.page += 1;
            self.frames = 0;
            if self.page == SCREENS.len() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
        }
        let screen = SCREENS[self.page];
        if self.frames == 0 {
            // Each image starts with independent scroll and expansion state.
            ctx.memory_mut(|memory| memory.data.clear());
            self.view = sample_view();
            self.app.appearance_pending = None;
            self.app.appearance_hex.clear();
            self.app.appearance_hex_source = None;
            self.app.appearance_hex_error = false;
            self.app.diagnostic_copied_until = None;
            self.app.dialog = screen
                .dialog
                .then(|| Dialog::Edit(self.view.db.songs[0].clone()));
            if screen.tab == Tab::Profiles {
                self.view.game = Some("league of legends.exe".into());
            }
        }
        Arc::make_mut(&mut self.view.db).appearance = screen.appearance;
        self.app.tab = screen.tab;
        self.app.paint(ctx, &self.view);
        for command in self.commands.try_iter() {
            // Publish the clicked preference as the worker does in a live session.
            if let Command::VerboseLogging(enabled) = command {
                Arc::make_mut(&mut self.view.db).verbose_logging = enabled;
            }
        }
        self.frames += 1;
        if matches!(self.frames, 3 | 20) && screen.scroll != 0. {
            let anchor = match screen.tab {
                Tab::Games => "Installed games",
                Tab::Settings if screen.file == "diagnostics-copied.png" => "Troubleshooting",
                Tab::Settings => "Playback during other activity",
                _ => "",
            };
            let position = text_position(ctx, anchor);
            let scroll = position.map_or_else(
                || if self.frames == 3 { screen.scroll } else { 0. },
                |position| 185. - position.y,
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
        let click = if self.frames == 26 && screen.file == "diagnostics-copied.png" {
            Some("Verbose logging")
        } else if self.frames == 30 {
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
        if self.frames == 32 {
            self.input.push(Event::PointerMoved(pos2(3., 3.)));
        }
        if self.frames == 60 {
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

fn write_manifest(output: &Path) {
    let manifest = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"), "author": "Haytam Elbouhmidi", "sample_data": true,
        "renderer": "eframe / egui Glow", "capture": "ViewportCommand::Screenshot and Event::Screenshot",
        "viewport_pixels": [WIDTH, HEIGHT], "source": "src/ui.rs App::paint",
        "screens": SCREENS.iter().map(|screen| serde_json::json!({"file": screen.file, "description": screen.description, "appearance": screen.appearance, "dialog": screen.dialog})).collect::<Vec<_>>(),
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

    click(&ctx, &mut app, &view, "Custom accent color");
    assert_eq!(
        app.appearance_pending.unwrap().custom_accent,
        Some([0, 132, 61])
    );
    acknowledge(&ctx, &mut app, &mut view);

    enter_hex(&ctx, &mut app, &view, "#ZZZZZZ");
    assert!(app.appearance_hex_error);
    assert!(app.appearance_pending.is_none());
    assert_eq!(
        appearance::current(&ctx).accent,
        Color32::from_rgb(0, 132, 61)
    );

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
        SCREENS.len(),
        "The native renderer did not return every requested screenshot."
    );
    write_manifest(&output);
}
