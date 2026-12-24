//! Bardwidth v0.24.0 | Record actual native transitions for the public UI tour.
use super::*;
use crate::action::{Pace, Reading, recorded};
use serde::Serialize;
use std::collections::HashMap;

const FRAME_SECONDS: f64 = 1.0 / 30.0;
const DRAG_SECONDS: f64 = 1.3;
const LOADING_SECONDS: f64 = 1.0;
const PLAYLIST: &str = "PLexample0001";
/// From the title of a YouTube song to the middle of its check mark, and to its handle.
const TO_MARK: f32 = -98.;
const TO_HANDLE: f32 = -152.;

/// What a person does. Every action finds its place through the text on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Click(&'static str),
    /// Only rest the pointer.
    Rest(&'static str),
    Paste(&'static str),
    /// Set or remove the check mark of a song.
    Mark(&'static str),
    /// Drag a song to the place of another one.
    Drag(&'static str, &'static str),
}

use Act::{Click, Drag, Mark, Paste, Rest};

#[derive(Clone, Copy)]
struct Demo {
    name: &'static str,
    description: &'static str,
    tab: Tab,
    actions: &'static [(f64, Act)],
    duration: f64,
    expected_tab: Tab,
    expected_motion: bool,
}

const DEMOS: &[Demo] = &[
    Demo {
        name: "navigation",
        description: "Actual pointer clicks move through the six primary destinations with short page and navigation transitions.",
        tab: Tab::NowPlaying,
        actions: &[
            (0.6, Click("Library")),
            (1.5, Click("Playlists")),
            (2.4, Click("Queue")),
            (3.3, Click("Game sync")),
            (4.2, Click("Settings")),
            (5.1, Click("Now playing")),
        ],
        duration: 6.0,
        expected_tab: Tab::NowPlaying,
        expected_motion: true,
    },
    Demo {
        name: "live-player",
        description: "The sound display, turning record and playing marks move while a sample song plays. The levels are sample data.",
        tab: Tab::NowPlaying,
        actions: &[],
        duration: 4.2,
        expected_tab: Tab::NowPlaying,
        expected_motion: true,
    },
    Demo {
        name: "game-sync",
        description: "The activity mark follows a recorded run of Freedoom, five times faster, and a strong song steps back while it is quiet. Then the pointer rests on a choice and its explanation opens.",
        tab: Tab::Games,
        actions: &[(9.2, Rest("2 minutes"))],
        duration: 12.4,
        expected_tab: Tab::Games,
        expected_motion: true,
    },
    Demo {
        name: "playlist",
        description: "A playlist link is pasted and loaded, one song loses its check mark, another one is dragged to a new place in the own order, and then nothing but the playlist plays. The songs and the loading time are sample data.",
        tab: Tab::Playlists,
        actions: &[
            (
                0.9,
                Paste("https://www.youtube.com/playlist?list=PLexample0001"),
            ),
            (1.8, Click("Load playlist")),
            (4.4, Mark("Shopkeeper's Lullaby (Beta Version)")),
            (5.7, Click("My order")),
            (7.0, Drag("The Tower Falls", "Rain on the Harbor Wall")),
            (9.4, Click("Play only this playlist")),
        ],
        duration: 11.6,
        expected_tab: Tab::Playlists,
        expected_motion: true,
    },
    Demo {
        name: "song-language",
        description: "Two actual pointer clicks leave one song language out of automatic picks.",
        tab: Tab::Filters,
        actions: &[
            (0.9, Click("All except these")),
            (2.1, Click("Hindi & Urdu")),
        ],
        duration: 3.8,
        expected_tab: Tab::Filters,
        expected_motion: true,
    },
    Demo {
        name: "disable-animations",
        description: "The actual Interface animations switch is turned off, then Now playing opens as a still page.",
        tab: Tab::Settings,
        actions: &[
            (0.8, Click("Interface animations")),
            (2.0, Click("Now playing")),
        ],
        duration: 3.6,
        expected_tab: Tab::NowPlaying,
        expected_motion: false,
    },
];

/// A quick check may record a few tours, separated by commas. All of them are the default.
fn wanted(name: &str) -> bool {
    std::env::var("BARDWIDTH_MOTION_ONLY")
        .map_or(true, |only| only.split(',').any(|wanted| wanted == name))
}

#[derive(Clone, Copy)]
struct CaptureTag {
    demo: usize,
    sequence: usize,
}

#[derive(Serialize)]
struct RecordedFrame {
    file: String,
    seconds: f64,
}

#[derive(Serialize)]
struct Recording {
    name: &'static str,
    description: &'static str,
    duration_seconds: f64,
    frames: Vec<RecordedFrame>,
}

#[derive(Default)]
struct MotionResult {
    recordings: Vec<Recording>,
    images: Vec<(PathBuf, Arc<ColorImage>)>,
    error: Option<String>,
}

struct MotionApp {
    app: App,
    view: View,
    commands: mpsc::Receiver<Command>,
    output: PathBuf,
    result: Arc<Mutex<MotionResult>>,
    demo: usize,
    started: Instant,
    demo_started: Option<f64>,
    next_capture: f64,
    action: usize,
    last_action: Option<Act>,
    /// The start of a drag, and the two places it connects.
    drag: Option<(f64, Pos2, Pos2)>,
    /// When the pasted playlist arrives.
    arrival: Option<f64>,
    sequence: usize,
    pending: HashMap<usize, f64>,
    recorded: Vec<RecordedFrame>,
    input: Vec<Event>,
    game: Vec<(f32, Reading)>,
}

impl MotionApp {
    fn fail(&self, ctx: &Context, message: String) {
        self.result.lock().unwrap().error = Some(message);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn save_frame(&mut self, tag: CaptureTag, image: Arc<ColorImage>) -> Result<(), String> {
        let Some(seconds) = self.pending.remove(&tag.sequence) else {
            return Err("The renderer returned an unrequested animation frame.".into());
        };
        if image.size != [WIDTH, HEIGHT] {
            return Err("The animation frame has the wrong client dimensions.".into());
        }
        let demo = DEMOS[tag.demo];
        let file = format!("{}/{:04}.png", demo.name, tag.sequence);
        self.result
            .lock()
            .unwrap()
            .images
            .push((self.output.join(&file), image));
        self.recorded.push(RecordedFrame { file, seconds });
        Ok(())
    }

    fn verify_previous_action(&self) -> Result<(), String> {
        let saved = self.view.db.playlist(PLAYLIST);
        let label = match self.last_action {
            Some(Click(label)) => label,
            Some(Mark(title)) => {
                let left_out = saved.is_some_and(|playlist| {
                    playlist.left_out.iter().any(|id| {
                        self.view
                            .db
                            .find(id)
                            .is_some_and(|song| song.title == title)
                    })
                });
                return if left_out {
                    Ok(())
                } else {
                    Err("The actual check mark did not leave out the song.".into())
                };
            }
            Some(Drag(title, _)) => {
                let first = saved
                    .and_then(|playlist| playlist.track_ids.first())
                    .and_then(|id| self.view.db.find(id));
                return if first.is_some_and(|song| song.title == title) {
                    Ok(())
                } else {
                    Err("The actual drag did not move the song to the top.".into())
                };
            }
            Some(Rest(_) | Paste(_)) | None => return Ok(()),
        };
        if label == "Load playlist" && saved.is_none() {
            return Err("The pasted link did not load the sample playlist.".into());
        }
        if label == "Play only this playlist" && self.view.db.only().is_none() {
            return Err("The actual button did not make the playlist play alone.".into());
        }
        let tab = match label {
            "Now playing" => Some(Tab::NowPlaying),
            "Library" => Some(Tab::Library),
            "Playlists" => Some(Tab::Playlists),
            "Queue" => Some(Tab::Queue),
            "Game sync" => Some(Tab::Games),
            "Settings" => Some(Tab::Settings),
            _ => None,
        };
        if tab.is_some_and(|expected| self.app.tab != expected) {
            return Err(format!(
                "The actual {label:?} click did not open its destination."
            ));
        }
        if label == "Interface animations" && self.view.db.appearance.animations_enabled {
            return Err("The actual motion switch did not save the disabled setting.".into());
        }
        if label == "Hindi & Urdu" && self.view.db.language.allows(Some(Language::Hindi)) {
            return Err("The actual language click did not leave out the language.".into());
        }
        Ok(())
    }

    /// Show what the production code made of a recorded game at this moment.
    fn replay_game(&mut self, seconds: f64) {
        const SPEED: f64 = 5.0;
        const FROM: f64 = 100.0;
        let time = (FROM + seconds * SPEED) as f32;
        let Some((_, reading)) = self.game.iter().rev().find(|(at, _)| *at <= time) else {
            return;
        };
        let rule = reading
            .pace
            .situation()
            .default_rule(crate::profile::GameGenre::Shooter);
        self.view.game = Some("Freedoom".into());
        self.view.action = Some(*reading);
        self.view.live_reading = LiveReading {
            mood: Some(rule.mood),
            energy: Some(rule.energy),
            scene: Some(reading.pace.situation()),
            activity: reading.pace.label(),
            source: "The game's sound and movement",
            status: "Live game reading",
            active: true,
            provisional: false,
        };
        self.view.softness = crate::adaptive_music::softness(2, rule.energy);
        self.view.adaptive_response = if reading.pace == Pace::Action {
            crate::adaptive_music::Status::CurrentFits
        } else {
            crate::adaptive_music::Status::Softer
        };
    }

    /// An empty list of playlists and no music filters, so only the page itself speaks.
    fn without_playlists(&mut self) {
        let db = Arc::make_mut(&mut self.view.db);
        db.playlists = Arc::default();
        db.music_categories.clear();
        db.youtube_game_music_only = false;
        db.refresh();
        self.view.current = None;
        self.view.next = None;
        self.view.auto_queue.clear();
        self.view.elapsed = 0.;
        self.view.length = 0.;
        self.app.playlist.focus_link = true;
    }

    /// The songs arrive the way the engine saves them.
    fn deliver_playlist(&mut self) {
        let songs: Vec<_> = [
            ("Rain on the Harbor Wall", "Example game score", 214.),
            ("Rooftops at Night", "Example game score", 187.),
            (
                "Shopkeeper's Lullaby (Beta Version)",
                "Example game score",
                96.,
            ),
            ("The Tower Falls", "Example battle score", 243.),
            ("Second Phase", "Example battle score", 201.),
            ("One More Try", "Example battle score", 178.),
            ("Credits in Autumn", "Example game score", 262.),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (title, artist, seconds))| Track {
            id: format!("yt:playlist{index:03}"),
            title: title.into(),
            artist: artist.into(),
            genre: "video game soundtrack".into(),
            energy: 1,
            duration_secs: seconds,
            ..Track::default()
        })
        .collect();
        let ids = songs.iter().map(|song| song.id.clone()).collect();
        let db = Arc::make_mut(&mut self.view.db);
        db.merge(songs);
        db.save_playlist(PLAYLIST.into(), "Seven songs for tonight".into(), ids);
        db.refresh();
        self.view.importing_playlist = false;
    }

    fn play_only(&mut self, id: &str) {
        let none = BTreeSet::new();
        let db = Arc::make_mut(&mut self.view.db);
        db.play_only(id);
        let first = db.next_in_order(&none).map(|song| song.id.clone());
        if let Some(first) = &first {
            db.note_playlist_song(first);
        }
        self.view.auto_queue = db.upcoming_in_order(&none, 5);
        self.view.next = self.view.auto_queue.first().cloned();
        self.view.current = first;
        self.view.elapsed = 0.;
        self.view.length = self.view.track().map_or(0., |song| song.duration_secs);
    }

    fn act(&mut self, ctx: &Context, act: Act, elapsed: f64) -> Result<(), String> {
        let place = |label: &str| {
            text_rect(ctx, label)
                .ok_or_else(|| format!("The actual native UI did not expose {label:?}."))
        };
        let position = match act {
            Click(label) => place(label)?.center(),
            Rest(label) => {
                let position = place(label)?.center();
                self.input.push(Event::PointerMoved(position));
                return Ok(());
            }
            Paste(text) => {
                self.input.push(Event::Paste(text.into()));
                return Ok(());
            }
            // The title is the upper one of two lines, the marks sit in the middle of the row.
            Mark(title) => place(title)?.left_center() + vec2(TO_MARK, 10.),
            Drag(title, other) => {
                let from = place(title)?.left_center() + vec2(TO_HANDLE, 10.);
                let to = place(other)?.left_center() + vec2(TO_HANDLE, 10.);
                self.drag = Some((elapsed, from, to));
                self.press(from, true);
                return Ok(());
            }
        };
        self.press(position, true);
        self.press(position, false);
        Ok(())
    }

    fn press(&mut self, position: Pos2, pressed: bool) {
        if pressed {
            self.input.push(Event::PointerMoved(position));
        }
        self.input.push(Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }

    /// Move the held song with the speed of a hand.
    fn go_on_dragging(&mut self, elapsed: f64) {
        let Some((start, from, to)) = self.drag else {
            return;
        };
        let part = ((elapsed - start) / DRAG_SECONDS).clamp(0., 1.) as f32;
        let position = from + (to - from) * (part * part * (3. - 2. * part));
        self.input.push(Event::PointerMoved(position));
        if part >= 1. {
            self.press(position, false);
            self.drag = None;
        }
    }
}

impl eframe::App for MotionApp {
    fn raw_input_hook(&mut self, _: &Context, raw: &mut RawInput) {
        raw.events.append(&mut self.input);
        // A virtual display has no window manager to focus the window.
        raw.focused = true;
    }

    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.demo >= DEMOS.len() || self.result.lock().unwrap().error.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if self.started.elapsed() > Duration::from_secs(150) {
            self.fail(
                ctx,
                "The native animation recording exceeded 150 seconds.".into(),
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
                            .downcast_ref::<CaptureTag>()
                            .map(|tag| (*tag, image.clone()))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        });
        for (tag, image) in screenshots {
            if tag.demo != self.demo {
                self.fail(
                    ctx,
                    "The renderer returned a frame from another recording.".into(),
                );
                return;
            }
            if let Err(error) = self.save_frame(tag, image) {
                self.fail(ctx, error);
                return;
            }
        }

        let now = ctx.input(|input| input.time);
        let demo = DEMOS[self.demo];
        if !wanted(demo.name) {
            self.demo += 1;
            ctx.request_repaint();
            return;
        }
        if self.demo_started.is_none() {
            ctx.memory_mut(|memory| memory.data.clear());
            self.view = sample_view();
            Arc::make_mut(&mut self.view.db).appearance = DARK_GREEN;
            Arc::make_mut(&mut self.view.db).language = LanguagePreferences::default();
            if demo.name == "game-sync" {
                // A strong song plays, so the production rules decide how far it steps back.
                let db = Arc::make_mut(&mut self.view.db);
                for song in Arc::make_mut(&mut db.songs) {
                    if song.id == "sample:trail" {
                        song.energy = 2;
                    }
                }
                self.view.current = Some("sample:trail".into());
            }
            self.app = fixture_app(ctx, &self.view);
            let (tx, commands) = mpsc::channel();
            self.app.engine.tx = tx;
            self.commands = commands;
            self.app.tab = demo.tab;
            self.app.settings_section = SettingsSection::Appearance;
            if demo.name == "playlist" {
                self.without_playlists();
            }
            self.demo_started = Some(now);
            self.next_capture = 0.25;
            self.sequence = 0;
            self.action = 0;
            self.last_action = None;
            self.drag = None;
            self.arrival = None;
            self.pending.clear();
            self.recorded.clear();
            self.input.clear();
            if let Err(error) = std::fs::create_dir_all(self.output.join(demo.name)) {
                self.fail(ctx, error.to_string());
                return;
            }
        }

        if demo.name == "game-sync" {
            self.replay_game(now - self.demo_started.unwrap());
        }
        self.app.paint(ctx, &self.view);
        let mut plays_only = None;
        for command in self.commands.try_iter() {
            match command {
                Command::Appearance(preferences) => {
                    Arc::make_mut(&mut self.view.db).appearance = preferences;
                }
                Command::SongLanguage(preferences) => {
                    Arc::make_mut(&mut self.view.db).language = preferences;
                }
                Command::RefreshOutputDevices => {}
                Command::LoadPlaylist(link) if link.ends_with(PLAYLIST) => {
                    self.view.importing_playlist = true;
                    self.arrival = Some(now - self.demo_started.unwrap() + LOADING_SECONDS);
                }
                Command::Playlist(id, change) => {
                    let db = Arc::make_mut(&mut self.view.db);
                    change.apply(db, &id);
                    db.refresh();
                }
                Command::PlayOnly(Some(id)) => plays_only = Some(id),
                _ => {
                    self.fail(
                        ctx,
                        "The animation tour unexpectedly changed playback.".into(),
                    );
                    return;
                }
            }
        }

        if let Some(id) = plays_only {
            self.play_only(&id);
        }

        let elapsed = now - self.demo_started.unwrap();
        if demo.name == "live-player" {
            self.view.elapsed = 67. + elapsed as f32;
        }
        if self.arrival.is_some_and(|arrival| elapsed >= arrival) {
            self.arrival = None;
            self.deliver_playlist();
        }
        self.go_on_dragging(elapsed);
        if let Some(&(time, act)) = demo.actions.get(self.action)
            && elapsed >= time
        {
            if let Err(error) = self.verify_previous_action() {
                self.fail(ctx, error);
                return;
            }
            if let Err(error) = self.act(ctx, act, elapsed) {
                self.fail(ctx, error);
                return;
            }
            self.last_action = Some(act);
            self.action += 1;
        }
        if elapsed >= self.next_capture && elapsed < demo.duration {
            let tag = CaptureTag {
                demo: self.demo,
                sequence: self.sequence,
            };
            self.pending.insert(self.sequence, elapsed);
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(tag)));
            self.sequence += 1;
            self.next_capture = elapsed + FRAME_SECONDS;
        }
        if elapsed >= demo.duration && self.pending.is_empty() {
            if let Err(error) = self.verify_previous_action() {
                self.fail(ctx, error);
                return;
            }
            if self.action != demo.actions.len()
                || self.app.tab != demo.expected_tab
                || self.view.db.appearance.animations_enabled != demo.expected_motion
                || self.recorded.len() < 20
            {
                self.fail(
                    ctx,
                    format!(
                        "The {} tour ended with {}/{} actions, tab {:?}, motion {}, and {} native frames.",
                        demo.name, self.action, demo.actions.len(), self.app.tab,
                        self.view.db.appearance.animations_enabled, self.recorded.len()
                    ),
                );
                return;
            }
            self.result.lock().unwrap().recordings.push(Recording {
                name: demo.name,
                description: demo.description,
                duration_seconds: elapsed,
                frames: std::mem::take(&mut self.recorded),
            });
            self.demo += 1;
            self.demo_started = None;
        }
        ctx.request_repaint_after(Duration::from_millis(8));
    }
}

pub(super) fn capture() {
    let output = PathBuf::from(
        std::env::var_os("BARDWIDTH_MOTION_DIR")
            .expect("Set BARDWIDTH_MOTION_DIR to an absolute frame output directory."),
    );
    assert!(output.is_absolute());
    std::fs::create_dir_all(&output).unwrap();
    let result = Arc::new(Mutex::new(MotionResult::default()));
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
        "Bardwidth native motion samples",
        options,
        Box::new(move |creation| {
            let view = sample_view();
            let app = fixture_app(&creation.egui_ctx, &view);
            let (_, commands) = mpsc::channel();
            Ok(Box::new(MotionApp {
                app,
                view,
                commands,
                output: destination,
                result: captured,
                demo: 0,
                started: Instant::now(),
                demo_started: None,
                next_capture: 0.,
                action: 0,
                last_action: None,
                drag: None,
                arrival: None,
                sequence: 0,
                pending: HashMap::new(),
                recorded: Vec::new(),
                input: Vec::new(),
                game: recorded(include_str!("../action/shooter-doom.txt")),
            }))
        }),
    )
    .unwrap();
    // The frames of a failed tour are written as well, so it can be looked at.
    let result = result.lock().unwrap();
    for (path, image) in &result.images {
        let bytes: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|pixel| pixel.to_array())
            .collect();
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            std::fs::File::create(path).unwrap(),
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::NoFilter,
        );
        image::ImageEncoder::write_image(
            encoder,
            &bytes,
            WIDTH as u32,
            HEIGHT as u32,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    }
    assert!(
        result.error.is_none(),
        "{}",
        result.error.as_deref().unwrap_or_default()
    );
    assert_eq!(
        result.recordings.len(),
        DEMOS.iter().filter(|demo| wanted(demo.name)).count()
    );
    let manifest = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "author": "Haytam Elbouhmidi",
        "sample_data": true,
        "renderer": "eframe / egui Glow",
        "capture": "ViewportCommand::Screenshot and Event::Screenshot",
        "viewport_pixels": [WIDTH, HEIGHT],
        "target_frames_per_second": 30,
        "recordings": result.recordings,
        "limits": "These recordings show actual native UI transitions with sample data. They do not measure game or audio performance."
    });
    std::fs::write(
        output.join("recordings.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}
