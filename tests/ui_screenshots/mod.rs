//! Bardwidth v0.16.0 | Real native UI screenshots with an explicit sample library.

use super::*;
use crate::{
    audio::OutputDevice,
    engine::LiveReading,
    game::{CaptureMode, CaptureStatus, Monitor},
    installed_games::{DetectedGame, LauncherReport, SavedGameStatus, ScanReport},
    profile::Situation,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Mutex,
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
}

const SCREENS: [Screen; 4] = [
    Screen {
        file: "queue-and-mood.png",
        tab: Tab::Queue,
        scroll: 0.,
        expand: None,
        description: "Sample queue, selection reasons and a League matchmaking reading.",
    },
    Screen {
        file: "game-scan.png",
        tab: Tab::Games,
        scroll: -440.,
        expand: Some("Launcher scan details"),
        description: "Sample launcher reports and saved games, including one unavailable library.",
    },
    Screen {
        file: "playback-settings.png",
        tab: Tab::Settings,
        scroll: -285.,
        expand: None,
        description: "Measured volume, output scope and independent playback interruption preferences.",
    },
    Screen {
        file: "music-filters.png",
        tab: Tab::Filters,
        scroll: 0.,
        expand: Some("Why songs are excluded"),
        description: "Video game and anime categories with the actual eligibility explanation controls.",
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
    }
}

fn text_position(ctx: &Context, label: &str) -> Option<Pos2> {
    fn find(shape: &Shape, label: &str) -> Option<Pos2> {
        match shape {
            Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
            _ => None,
        }
    }
    ctx.graphics(|graphics| {
        graphics
            .get(LayerId::background())?
            .all_entries()
            .find_map(|clipped| {
                find(&clipped.shape, label).filter(|point| clipped.clip_rect.contains(*point))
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
        if image.pixels.iter().filter(|pixel| **pixel == GREEN).count() < 100
            || image
                .pixels
                .iter()
                .filter(|pixel| **pixel == HEADER)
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
        if self.started.elapsed() > Duration::from_secs(30) {
            self.fail(ctx, "Native screenshot capture exceeded 30 seconds.".into());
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
        self.app.tab = screen.tab;
        self.app.paint(ctx, &self.view);
        self.frames += 1;
        if self.frames == 3 && screen.scroll != 0. {
            let anchor = match screen.tab {
                Tab::Games => "Installed games",
                Tab::Settings => "Playback during other activity",
                _ => "",
            };
            let scroll =
                text_position(ctx, anchor).map_or(screen.scroll, |position| 185. - position.y);
            self.input.extend([
                Event::PointerMoved(pos2(350., 350.)),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., scroll),
                    modifiers: Modifiers::default(),
                },
            ]);
        }
        if self.frames == 30
            && let Some(label) = screen.expand
        {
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
        "screens": SCREENS.iter().map(|screen| serde_json::json!({"file": screen.file, "description": screen.description})).collect::<Vec<_>>(),
        "limits": "These are rendered UI fixtures. They do not demonstrate live game recognition, installed games, audio playback or controller hardware."
    });
    std::fs::write(
        output.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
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
            let app = fixture_app(&creation.egui_ctx, &view);
            Ok(Box::new(CaptureApp {
                app,
                view,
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
