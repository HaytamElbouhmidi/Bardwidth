//! Bardwidth 0.8.0 | Playback, game sensing and playlist management.
use crate::{
    audio::{OutputDevice, Player, output_devices},
    auto_cues,
    catalog::{Catalog, MusicCategory, PlaylistAction, SourceMode, genres},
    cue::{CueExample, CueModel, CueRegion, MAX_EXAMPLES},
    game::{GameSensor, Intensity, TargetMode, normalize_targets},
    game_text::Reader as TextReader,
    import::{self, LibraryScan, ScanResult, Track},
    league::LeagueHealth,
    profile::{GameGenre, GameProfile, Mood, Situation, SituationRule},
    scenes::{
        Detection, Evidence, Tracker, matching_profile, profile_exe, profile_key, profile_title,
    },
    youtube, youtube_playlist, youtube_runtime,
};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

const FOCUS_FADE_SECONDS: f32 = 0.65;
const PREFETCH_SECONDS: f32 = 24.;
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(120);

struct Discovery {
    result: Receiver<Result<Vec<Track>, String>>,
    cancel: Arc<AtomicBool>,
    start_fade: Option<f32>,
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn audio_key(song: &Track) -> &Path {
    if song.video_id().is_some() {
        Path::new(&song.id)
    } else {
        &song.path
    }
}

fn discovery_query(scene: Option<Situation>, rule: SituationRule) -> &'static str {
    match scene {
        Some(Situation::Boss) => "epic intense battle soundtrack rock orchestral music",
        Some(Situation::Stealth) => "tense stealth atmospheric instrumental music",
        Some(Situation::LowHealth | Situation::ObjectiveDefense) => {
            "tense action music rock electronic hip hop"
        }
        Some(Situation::RacePressure) => "high energy racing electronic rock music",
        Some(Situation::Victory) => "triumphant victory uplifting music",
        Some(Situation::Recovery | Situation::Exploration) if rule.energy == 0 => {
            "calm atmospheric ambient exploration music"
        }
        _ => match rule.energy {
            0 => "calm atmospheric music",
            2 => "high energy intense music rock electronic hip hop",
            _ => "steady upbeat instrumental soundtrack music",
        },
    }
}

enum OnlineState {
    Fetching(Receiver<Result<youtube::Clip, String>>),
    Ready(Option<Box<youtube::Clip>>),
}

struct Online {
    id: String,
    state: OnlineState,
    cancel: Arc<AtomicBool>,
    fade: Option<f32>,
}

impl Drop for Online {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AwayMode {
    Pause,
    #[default]
    Continue,
    Follow,
}

pub enum LibraryAction {
    Add(Vec<PathBuf>),
    Unlink(PathBuf),
    Refresh,
}

pub struct Inventory {
    roots: Vec<PathBuf>,
    singles: Vec<PathBuf>,
    scan: LibraryScan,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SceneSettings {
    pub profile: GameProfile,
    pub cues: CueModel,
    pub league_health: bool,
    pub fixed_intensity: Option<u8>,
}

pub struct CueTraining {
    exe: String,
    examples: Vec<CueExample>,
    skipped: usize,
    first_error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaylistPlacement {
    Next,
    #[default]
    Adaptive,
}

pub struct PlaylistImport {
    id: String,
    token: Arc<AtomicBool>,
    placement: PlaylistPlacement,
    result: Result<youtube_playlist::Playlist, String>,
}

pub enum Command {
    Mode(SourceMode),
    Library(LibraryAction),
    Scanned(Inventory),
    Import(ScanResult),
    ImportPlaylist(String, PlaylistPlacement),
    PlaylistImported(PlaylistImport),
    PlaylistBulk(String, Vec<String>, PlaylistAction),
    CancelPlaylistImport,
    Play(String),
    Toggle,
    Next,
    Stop,
    Seek(f32),
    Volume(f32),
    RefreshOutputDevices,
    SetOutputDevice(Option<String>),
    Fade(f32),
    Queue(String, bool),
    Unqueue(String),
    Edit(String, String, u8, Option<f32>, Option<Mood>),
    Remove(String),
    Like(String, bool),
    Dislike(String, bool),
    SetMusicCategories(BTreeSet<MusicCategory>),
    SurpriseMe(bool),
    LikedOnly(bool),
    Block(String, bool),
    Adaptive(bool),
    Target(TargetMode, Vec<String>),
    Away(AwayMode),
    GameGenre(String, GameGenre),
    FixedIntensity(String, Option<u8>),
    SceneRule(String, Situation, Option<SituationRule>),
    ResetSceneRules(String),
    LeagueHealth(String, bool),
    AddCueFiles(String, CueRegion, Option<Situation>, Vec<PathBuf>),
    Trained(CueTraining),
    RemoveCue(String, usize),
    ClearCues(String),
    Level(u8),
    ClearNotice,
    Quit,
}

#[derive(Clone, Default)]
pub struct View {
    pub db: Arc<Catalog>,
    pub current: Option<String>,
    pub loading: Option<String>,
    pub youtube_setup: bool,
    pub importing_playlist: bool,
    pub discovering: bool,
    pub seekable: bool,
    pub next: Option<String>,
    pub paused: bool,
    pub audio_devices: Arc<Vec<OutputDevice>>,
    pub audio_device_error: String,
    pub away_paused: bool,
    pub away: bool,
    pub targets: Arc<Vec<String>>,
    pub elapsed: f32,
    pub length: f32,
    pub energy: u8,
    pub motion: Option<f32>,
    pub scene: Option<Situation>,
    pub scene_reason: &'static str,
    pub mood: Mood,
    pub teaching: bool,
    pub league_signal_ready: Option<bool>,
    pub game: Option<String>,
    pub message: String,
    pub storage_error: String,
    pub scanning: bool,
    pub unavailable_paths: Arc<Vec<PathBuf>>,
}

impl View {
    pub fn track(&self) -> Option<&Track> {
        self.current.as_deref().and_then(|id| self.db.playable(id))
    }
}

pub struct Engine {
    pub tx: Sender<Command>,
    pub view: Arc<Mutex<View>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Engine {
    pub fn start(ctx: eframe::egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let view = Arc::new(Mutex::new(View::default()));
        let published = view.clone();
        let scanner_tx = tx.clone();
        let worker = thread::spawn(move || {
            let path = state_path();
            // Hold the write lock for the lifetime of this worker so a second
            // window cannot overwrite a more recent library or exclusion list.
            let lock = lock_storage(&path);
            let mut session = Session::load(&path);
            if let Err(e) = &lock {
                session.read_only = true;
                session.view.storage_error =
                    format!("Changes are temporary. Could not lock the library. {e}");
            }
            let mut needs_scan =
                !session.view.db.folders.is_empty() || !session.view.db.singles.is_empty();
            let mut refresh = true;
            loop {
                let old_loading = session.view.loading.clone();
                let was_discovering = session.view.discovering;
                let old_current = session.view.current.clone();
                let old_unavailable = session.unavailable.len();
                if needs_scan && session.view.db.mode != SourceMode::YouTube {
                    session.begin_scan(LibraryAction::Refresh, scanner_tx.clone());
                    needs_scan = false;
                }
                session.tick();
                if session.reselect {
                    session.view.next = session.pick().map(|track| track.id.clone());
                    session.reselect = false;
                }
                *published.lock().unwrap() = session.view.clone();
                if refresh
                    || old_loading != session.view.loading
                    || was_discovering != session.view.discovering
                    || old_current != session.view.current
                    || old_unavailable != session.unavailable.len()
                {
                    ctx.request_repaint();
                }
                if session.save_after.is_some_and(|t| t <= Instant::now()) {
                    session.save(&path);
                    *published.lock().unwrap() = session.view.clone();
                    ctx.request_repaint();
                }
                let delay =
                    if session.running() || session.online.is_some() || session.discovery.is_some()
                    {
                        125
                    } else if session.view.db.adaptive || session.save_after.is_some() {
                        250
                    } else {
                        60000
                    };
                refresh = false;
                match rx.recv_timeout(Duration::from_millis(delay)) {
                    Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                    Ok(Command::Library(action)) => {
                        session.begin_scan(action, scanner_tx.clone());
                        needs_scan = false;
                        refresh = true;
                    }
                    Ok(Command::ImportPlaylist(url, placement)) => {
                        session.begin_playlist(&url, placement, scanner_tx.clone());
                        refresh = true;
                    }
                    Ok(Command::AddCueFiles(exe, region, label, paths)) => {
                        session.begin_training(exe, region, label, paths, scanner_tx.clone());
                        refresh = true;
                    }
                    Ok(cmd) => {
                        session.handle(cmd);
                        refresh = true;
                    }
                    Err(RecvTimeoutError::Timeout) => (),
                }
            }
            session.cancel_playlist();
            if session.save_after.is_some() {
                session.save(&path);
            }
        });
        Self {
            tx,
            view,
            worker: Some(worker),
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Quit);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn state_path() -> PathBuf {
    #[cfg(windows)]
    let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let root = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|home| home.join(".local/state"))
        });
    root.unwrap_or_else(|| std::env::temp_dir().join("BardwidthUser"))
        .join("Bardwidth")
        .join("library.json")
}

fn lock_storage(path: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let lock = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.try_lock()?;
    Ok(lock)
}

fn store(db: &Catalog, path: &Path) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let staging = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create(&staging)?;
    file.write_all(&serde_json::to_vec(db.snapshot_for_storage().as_ref())?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(staging, path)
}

fn automatic_targets(selected: &[String], catalog: &Catalog) -> Vec<String> {
    let mut known: BTreeSet<_> = selected.iter().cloned().collect();
    known.extend(
        catalog
            .profiles
            .keys()
            .map(|key| profile_exe(key).to_owned()),
    );
    known.into_iter().collect()
}

struct Session {
    view: View,
    audio: Option<Player>,
    online: Option<Online>,
    discovery: Option<Discovery>,
    last_discovery: Option<Instant>,
    discovery_category: usize,
    playlist_import: Option<Arc<AtomicBool>>,
    sensor: GameSensor,
    text_reader: TextReader,
    automatic_targets: Vec<String>,
    health: LeagueHealth,
    scene_tracker: Tracker,
    scene_exe: Option<String>,
    title_profile: Option<(String, Option<String>, Instant)>,
    seen_target: bool,
    history: VecDeque<String>,
    unavailable: BTreeSet<String>,
    level_since: Instant,
    // A user request gets the entire track even if game activity changes.
    requested: bool,
    tried_level: bool,
    reselect: bool,
    save_after: Option<Instant>,
    read_only: bool,
}

impl Session {
    fn load(path: &Path) -> Self {
        let mut view = View::default();
        let mut db = match fs::read(path)
            .and_then(|bytes| serde_json::from_slice::<Catalog>(&bytes).map_err(io::Error::from))
        {
            Ok(db) => db,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Catalog::default(),
            Err(e) => {
                view.storage_error =
                    format!("Read-only session. Could not load {}. {e}", path.display());
                Catalog::default()
            }
        };
        db.manual = db.manual.min(2);
        db.volume = db.volume.clamp(0., 1.);
        db.fade = db.fade.clamp(0.5, 12.);
        for song in Arc::make_mut(&mut db.songs) {
            song.energy = song.energy.min(2);
        }
        view.targets = Arc::new(normalize_targets(&db.game));
        // Preserve the single executable or all-window mode saved in 0.1.0.
        if db.target_mode.is_none() {
            db.target_mode = Some(if !view.targets.is_empty() {
                TargetMode::Selected
            } else if db.adaptive {
                TargetMode::Any
            } else {
                TargetMode::Fullscreen
            });
        }
        db.migrate_paths();
        db.refresh();
        view.energy = db.manual;
        let automatic_targets = automatic_targets(&view.targets, &db);
        view.db = Arc::new(db);
        Self {
            read_only: !view.storage_error.is_empty(),
            view,
            audio: None,
            online: None,
            discovery: None,
            last_discovery: None,
            discovery_category: 0,
            playlist_import: None,
            sensor: GameSensor::default(),
            text_reader: TextReader::default(),
            automatic_targets,
            health: LeagueHealth::default(),
            scene_tracker: Tracker::default(),
            scene_exe: None,
            title_profile: None,
            seen_target: false,
            history: VecDeque::new(),
            unavailable: BTreeSet::new(),
            level_since: Instant::now(),
            requested: false,
            tried_level: false,
            reselect: true,
            save_after: None,
        }
    }
    fn begin_scan(&mut self, action: LibraryAction, tx: Sender<Command>) {
        if self.view.scanning {
            self.view.message = "A music scan is already in progress.".into();
            return;
        }
        self.view.scanning = true;
        self.view.message.clear();
        let mut roots = self.view.db.folders.clone();
        let mut singles = self.view.db.singles.clone();
        // Enumerate only on startup or request. Metadata and directory reads stay
        // off the playback loop, including when a removable drive is unavailable.
        thread::spawn(move || {
            match action {
                LibraryAction::Add(paths) => {
                    for path in paths {
                        if path.is_dir() {
                            roots.push(path);
                        } else {
                            singles.push(path);
                        }
                    }
                }
                LibraryAction::Unlink(path) => roots.retain(|root| *root != path),
                LibraryAction::Refresh => {}
            }
            let roots = import::unique_paths(roots);
            let singles = import::unique_paths(singles);
            let scan = import::scan_library(&roots, &singles);
            let _ = tx.send(Command::Scanned(Inventory {
                roots,
                singles,
                scan,
            }));
        });
    }

    fn begin_playlist(&mut self, raw: &str, placement: PlaylistPlacement, tx: Sender<Command>) {
        let Some(id) = youtube_playlist::playlist_id(raw) else {
            self.view.message = "Paste a valid YouTube playlist link.".into();
            return;
        };
        self.cancel_playlist();
        self.view.importing_playlist = true;
        self.view.message.clear();
        let token = Arc::new(AtomicBool::new(false));
        let worker_token = token.clone();
        let spawned = thread::Builder::new()
            .name("bardwidth-youtube-playlist".into())
            .spawn(move || {
                let result = youtube_playlist::load(&id, &worker_token);
                let _ = tx.send(Command::PlaylistImported(PlaylistImport {
                    id,
                    token: worker_token,
                    placement,
                    result,
                }));
            });
        if let Err(error) = spawned {
            self.view.importing_playlist = false;
            self.view.message = format!("Could not start the playlist import. {error}");
        } else {
            self.playlist_import = Some(token);
        }
    }

    fn cancel_playlist(&mut self) {
        if let Some(token) = self.playlist_import.take() {
            token.store(true, Ordering::Relaxed);
        }
        self.view.importing_playlist = false;
    }

    fn apply_playlist(&mut self, import: PlaylistImport) {
        if !self
            .playlist_import
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(t, &import.token))
        {
            return;
        }
        self.cancel_playlist();
        let list = match import.result {
            Ok(list) => list,
            Err(error) => {
                self.view.message = error;
                return;
            }
        };
        let catalog = Arc::make_mut(&mut self.view.db);
        if catalog.mode == SourceMode::Personal && !list.tracks.is_empty() {
            catalog.set_mode(SourceMode::Both);
        }
        let ids: Vec<_> = list.tracks.iter().map(|song| song.id.clone()).collect();
        let new_tracks: Vec<_> = list
            .tracks
            .into_iter()
            .filter(|song| catalog.find(&song.id).is_none())
            .collect();
        let added = catalog.merge(new_tracks);
        let mut start_now = false;
        let placement = match import.placement {
            PlaylistPlacement::Next => {
                let queued = catalog.queue_playlist_next(&ids);
                start_now = queued != 0 && self.view.current.is_none() && self.online.is_none();
                format!("{queued} queued in playlist order")
            }
            PlaylistPlacement::Adaptive => {
                let available = ids
                    .iter()
                    .filter(|id| catalog.playable(id).is_some())
                    .count();
                format!("{available} available for adaptive picks")
            }
        };
        catalog.save_playlist(import.id, list.title.clone(), ids);
        self.view.message = format!(
            "{} · {placement} · {added} new · {} unavailable",
            list.title, list.skipped
        );
        self.changed();
        if start_now {
            self.advance(0.);
        }
    }

    fn apply_playlist_selection(&mut self, id: &str, tracks: &[String], action: PlaylistAction) {
        let count = Arc::make_mut(&mut self.view.db).apply_playlist_selection(id, tracks, action);
        if count == 0 {
            self.view.message = "No selected tracks are eligible for that action.".into();
            return;
        }
        if matches!(action, PlaylistAction::Like | PlaylistAction::Dislike) {
            self.apply_filters();
        }
        let verb = match action {
            PlaylistAction::Like => "Liked",
            PlaylistAction::Dislike => "Disliked",
            PlaylistAction::QueueNext | PlaylistAction::QueueAdaptive => "Queued",
        };
        let noun = if count == 1 { "track" } else { "tracks" };
        self.view.message = format!("{verb} {count} {noun}.");
        self.changed();
    }

    fn begin_training(
        &mut self,
        exe: String,
        region: CueRegion,
        label: Option<Situation>,
        paths: Vec<PathBuf>,
        done: Sender<Command>,
    ) {
        let Some(exe) = profile_key(&exe) else {
            return;
        };
        if paths.is_empty() || self.view.teaching {
            return;
        }
        let used = self
            .view
            .db
            .profiles
            .get(&exe)
            .map_or(0, |settings| settings.cues.len());
        let available = MAX_EXAMPLES.saturating_sub(used);
        if available == 0 {
            self.view.message = "Remove an example before adding more.".into();
            return;
        }
        self.view.teaching = true;
        self.view.message.clear();
        let worker = thread::Builder::new()
            .name("bardwidth-train-cues".into())
            .spawn(move || {
                let mut report = CueTraining {
                    exe,
                    examples: Vec::new(),
                    skipped: paths.len().saturating_sub(available),
                    first_error: None,
                };
                for path in paths.into_iter().take(available) {
                    match CueExample::from_file(&path, region, label) {
                        Ok(example) => report.examples.push(example),
                        Err(error) => {
                            report.skipped += 1;
                            if report.first_error.is_none() {
                                report.first_error = Some(error);
                            }
                        }
                    }
                }
                let _ = done.send(Command::Trained(report));
            });
        if let Err(error) = worker {
            self.view.teaching = false;
            self.view.message = format!("Could not start the example importer. {error}");
        }
    }

    fn save(&mut self, path: &Path) {
        self.save_after = None;
        if self.read_only {
            return;
        }
        self.view.storage_error = match store(&self.view.db, path) {
            Ok(()) => String::new(),
            Err(e) => {
                self.save_after = Some(Instant::now() + Duration::from_secs(10));
                format!("Could not save your library. Retrying in 10 seconds. {e}")
            }
        };
    }
    fn changed(&mut self) {
        self.automatic_targets = automatic_targets(&self.view.targets, &self.view.db);
        self.title_profile = None;
        self.save_after = Some(Instant::now() + Duration::from_millis(350));
        self.reselect = true;
        self.tried_level = false;
    }
    fn running(&self) -> bool {
        self.view.current.is_some() && !self.view.paused && !self.view.away_paused
    }
    fn desired_music(&self) -> SituationRule {
        SituationRule {
            energy: self.view.energy,
            mood: self.view.mood,
        }
    }
    fn pick(&self) -> Option<&Track> {
        self.view.db.pick_for_situation(
            self.desired_music(),
            self.view.scene,
            &self.history,
            &self.unavailable,
        )
    }

    fn can_discover(&self) -> bool {
        (self.view.db.surprise_me || !self.view.db.music_categories.is_empty())
            && !self.view.db.liked_only
            && self.view.db.mode != SourceMode::Personal
    }

    fn cancel_discovery(&mut self) {
        self.discovery = None;
        self.view.discovering = false;
    }

    fn begin_discovery(&mut self, start_fade: Option<f32>) -> bool {
        if !self.can_discover() {
            return false;
        }
        if let Some(pending) = &mut self.discovery {
            if start_fade.is_some() {
                pending.start_fade = start_fade;
            }
            return true;
        }
        let now = Instant::now();
        if self
            .last_discovery
            .is_some_and(|last| now.duration_since(last) < DISCOVERY_INTERVAL)
        {
            return false;
        }
        let scene = discovery_query(self.view.scene, self.desired_music());
        let categories = &self.view.db.music_categories;
        let query = if self.view.db.surprise_me || categories.is_empty() {
            scene.to_owned()
        } else {
            let category = categories
                .iter()
                .nth(self.discovery_category % categories.len())
                .unwrap();
            self.discovery_category = self.discovery_category.wrapping_add(1);
            format!("{} {scene}", category.label())
        };
        let (send, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        if thread::Builder::new()
            .name("bardwidth-discovery".into())
            .spawn(move || {
                let _ = send.send(youtube_playlist::search_for_music(&query, &worker_cancel));
            })
            .is_err()
        {
            return false;
        }
        self.last_discovery = Some(now);
        self.discovery = Some(Discovery {
            result,
            cancel,
            start_fade,
        });
        self.view.discovering = true;
        true
    }

    fn collect_discovery(&mut self) {
        let Some(pending) = &self.discovery else {
            return;
        };
        let start_fade = pending.start_fade;
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Music discovery stopped.".into()),
        };
        self.cancel_discovery();
        match result {
            Ok(tracks) => {
                Arc::make_mut(&mut self.view.db)
                    .add_discovered(tracks, self.view.current.as_deref());
                self.reselect = true;
                self.tried_level = false;
            }
            Err(error) if start_fade.is_some() => self.view.message = error,
            Err(_) => {}
        }
        if let Some(fade) = start_fade
            && !self.view.paused
            && !self.view.away_paused
        {
            self.advance(fade);
        }
    }
    fn cancel_online(&mut self) {
        self.online = None;
        self.view.loading = None;
        self.view.youtube_setup = false;
    }

    fn stop(&mut self) {
        self.cancel_online();
        self.cancel_discovery();
        self.audio = None;
        self.view.current = None;
        self.view.elapsed = 0.;
        self.view.length = 0.;
        self.view.paused = false;
        self.view.away_paused = false;
        self.view.seekable = false;
    }

    fn output(&mut self) -> Result<&mut Player, String> {
        if self.audio.is_none() {
            let preferred = self.view.db.output_device.as_deref();
            match Player::new_for_output(preferred) {
                Ok(player) => {
                    self.audio = Some(player);
                    self.view.audio_device_error.clear();
                }
                Err(error) if preferred.is_some() => {
                    self.audio = Some(Player::new_for_output(None)?);
                    self.view.audio_device_error = format!("Using System default. {error}");
                }
                Err(error) => return Err(error),
            }
        }
        let player = self.audio.as_mut().unwrap();
        player.set_volume(self.view.db.volume);
        Ok(player)
    }

    fn refresh_output_devices(&mut self) {
        match output_devices() {
            Ok(devices) => self.view.audio_devices = Arc::new(devices),
            Err(error) => self.view.audio_device_error = error,
        }
    }

    fn select_output(&mut self, device: Option<String>) {
        let result = if let Some(player) = self.audio.as_mut() {
            player.set_output_device(device.as_deref())
        } else {
            Player::new_for_output(device.as_deref()).map(drop)
        };
        match result {
            Ok(()) => {
                self.view.audio_device_error.clear();
                Arc::make_mut(&mut self.view.db).output_device = device;
                self.save_after = Some(Instant::now() + Duration::from_millis(350));
            }
            Err(error) => self.view.audio_device_error = error,
        }
    }

    fn start_track(&mut self, song: &Track, requested: bool, fade: f32) -> Result<(), String> {
        if song.video_id().is_some() {
            return self.fetch_online(song, Some(fade));
        }
        self.cancel_online();
        self.output()?.play(&song.path, fade)?;
        self.track_started(song, requested);
        Ok(())
    }

    fn fetch_online(&mut self, song: &Track, fade: Option<f32>) -> Result<(), String> {
        let id = song.video_id().ok_or("Invalid video ID.")?;
        if let Some(preparing) = self.online.as_mut().filter(|item| item.id == song.id) {
            if let Some(fade) = fade {
                preparing.fade = Some(fade);
                if matches!(&preparing.state, OnlineState::Fetching(_)) {
                    self.view.loading = Some(song.title.clone());
                    self.view.youtube_setup = youtube_runtime::setup_needed();
                }
                self.collect_online();
            }
            return Ok(());
        }
        self.cancel_online();
        let id = id.to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancellation = cancel.clone();
        let (results, state) = mpsc::channel();
        thread::Builder::new()
            .name("bardwidth-online-track".into())
            .spawn(move || {
                let _ = results.send(youtube::load(&id, &cancellation));
            })
            .map_err(|error| format!("Could not start loading the online track. {error}"))?;
        self.online = Some(Online {
            id: song.id.clone(),
            state: OnlineState::Fetching(state),
            cancel,
            fade,
        });
        self.view.loading = fade.map(|_| song.title.clone());
        self.view.youtube_setup = fade.is_some() && youtube_runtime::setup_needed();
        Ok(())
    }

    fn collect_online(&mut self) {
        let Some(online) = self.online.as_mut() else {
            return;
        };
        let Some(song) = self.view.db.playable(&online.id).cloned() else {
            self.cancel_online();
            return;
        };
        let result = match &online.state {
            OnlineState::Fetching(receiver) => match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => {
                    Some(Err("The stream helper stopped.".to_owned()))
                }
                Err(TryRecvError::Empty) => None,
            },
            OnlineState::Ready(_) => None,
        };
        if let Some(result) = result {
            self.view.loading = None;
            self.view.youtube_setup = false;
            match result {
                Ok(clip) => online.state = OnlineState::Ready(Some(Box::new(clip))),
                Err(error) => {
                    self.unavailable.insert(song.id.clone());
                    self.view.message = format!("{} · {error}", song.title);
                    self.cancel_online();
                    self.reselect = true;
                    return;
                }
            }
        }
        if let Some(fade) = online.fade
            && !self.view.away_paused
            && !self.view.paused
            && let OnlineState::Ready(clip) = &mut online.state
            && let Some(clip) = clip.take()
        {
            let queued = self.view.db.requests.iter().any(|r| r.id == song.id);
            self.cancel_online();
            match self
                .output()
                .and_then(|player| player.play_clip(audio_key(&song), *clip, fade))
            {
                Ok(()) => self.track_started(&song, queued),
                Err(error) => {
                    self.unavailable.insert(song.id.clone());
                    self.view.message = format!("{} · {error}", song.title);
                    self.reselect = true;
                }
            }
        }
    }

    fn track_started(&mut self, song: &Track, requested: bool) {
        self.history.retain(|k| k != &song.id);
        self.history.push_front(song.id.clone());
        self.history.truncate(12);
        self.view.current = Some(song.id.clone());
        self.view.paused = false;
        self.view.away_paused = false;
        self.view.elapsed = 0.;
        self.view.length = self
            .audio
            .as_ref()
            .and_then(Player::duration)
            .map_or(song.duration_secs, |duration| duration.as_secs_f32());
        self.view.seekable = self.audio.as_ref().is_some_and(Player::seekable);
        self.requested = requested;
        if !self.view.db.requests.is_empty() {
            Arc::make_mut(&mut self.view.db).played(&song.id);
            self.changed();
        }
        self.level_since = Instant::now();
        self.tried_level = false;
        self.reselect = true;
    }
    fn advance(&mut self, fade: f32) {
        // Quarantine unreadable files for this session, including failed requests.
        while let Some(song) = self.pick().cloned() {
            let requested = self.view.db.requests.iter().any(|r| r.id == song.id);
            match self.start_track(&song, requested, fade) {
                Ok(()) => return,
                Err(error) => {
                    self.view.message = format!("{} · {error}", song.title);
                    if self.audio.is_none() {
                        break;
                    }
                    self.unavailable.insert(song.id);
                }
            }
        }
        if self.view.message.is_empty() && self.begin_discovery(Some(fade)) {
            return;
        }
        self.stop();
        self.reselect = true;
        if self.view.message.is_empty() {
            self.view.message = "No eligible songs. Add music or review your filters.".into();
        }
    }
    fn apply_filters(&mut self) {
        if !self.can_discover() {
            self.cancel_discovery();
        }
        Arc::make_mut(&mut self.view.db).refresh();
        let removed = self
            .view
            .current
            .as_ref()
            .is_some_and(|id| self.view.db.playable(id).is_none());
        let was_running = self.running();
        if removed {
            self.stop();
            if was_running {
                self.advance(0.0);
            }
        } else if let Some(player) = self.audio.as_mut() {
            for song in self
                .view
                .db
                .songs
                .iter()
                .filter(|s| self.view.db.playable(&s.id).is_none())
            {
                player.cut(audio_key(song));
            }
        }
    }
    fn set_music(&mut self, rule: SituationRule) {
        let level = rule.energy.min(2);
        if self.view.energy != level || self.view.mood != rule.mood {
            self.view.energy = level;
            self.view.mood = rule.mood;
            self.level_since = Instant::now();
            self.tried_level = false;
            self.reselect = true;
        }
    }
    fn handle(&mut self, cmd: Command) {
        use Command::*;
        match cmd {
            PlaylistBulk(id, tracks, action) => {
                self.apply_playlist_selection(&id, &tracks, action);
                return;
            }
            Like(id, enabled) => {
                Arc::make_mut(&mut self.view.db).set_liked(&id, enabled);
                self.apply_filters();
                self.changed();
                return;
            }
            Dislike(id, enabled) => {
                Arc::make_mut(&mut self.view.db).set_disliked(&id, enabled);
                self.apply_filters();
                self.changed();
                return;
            }
            RefreshOutputDevices => {
                self.refresh_output_devices();
                return;
            }
            SetOutputDevice(device) => {
                self.select_output(device);
                return;
            }
            PlaylistImported(import) => {
                self.apply_playlist(import);
                return;
            }
            CancelPlaylistImport => {
                self.cancel_playlist();
                self.view.message.clear();
                return;
            }
            _ => {}
        }
        let db = &mut self.view.db;
        self.view.message.clear();
        match cmd {
            Mode(mode) => {
                Arc::make_mut(db).set_mode(mode);
                self.apply_filters();
            }
            Scanned(Inventory {
                roots,
                singles,
                scan,
            }) => {
                self.view.scanning = false;
                let skipped = scan.skipped;
                let offline = scan.unavailable.len();
                let found = scan.tracks.len();
                self.view.unavailable_paths = Arc::new(scan.unavailable.clone());
                self.unavailable.clear();
                Arc::make_mut(db).sync_library(roots, singles, scan);
                if let Some(player) = self.audio.as_mut() {
                    player.retain_outgoing(|path| {
                        db.songs.iter().any(|song| {
                            audio_key(song) == path && db.in_source(song) && db.allowed(song)
                        })
                    });
                }
                self.apply_filters();
                self.view.message = format!(
                    "Personal music  ·  {found} found  ·  {skipped} skipped  ·  {offline} unavailable"
                );
            }
            Import(result) => {
                self.unavailable.clear();
                let count = Arc::make_mut(db).merge(result.tracks);
                self.view.message = format!(
                    "Added {count} · {} skipped · {} available",
                    result.skipped,
                    db.visible.len()
                );
            }
            Queue(id, next) => Arc::make_mut(db).queue(id, next),
            Unqueue(id) => Arc::make_mut(db).requests.retain(|r| r.id != id),
            Edit(id, genre, energy, bpm, mood) => {
                Arc::make_mut(db).edit(&id, genre, energy, bpm, mood);
                self.apply_filters();
            }
            Remove(id) => {
                if self.view.scanning {
                    self.view.message = "Wait for the scan to finish before removing songs.".into();
                    return;
                }
                if let Some(song) = db.find(&id)
                    && let Some(p) = &mut self.audio
                {
                    p.cut(audio_key(song));
                }
                Arc::make_mut(db).remove(&id);
                self.apply_filters();
            }
            SetMusicCategories(categories) => {
                Arc::make_mut(db).music_categories = categories;
                self.cancel_discovery();
                self.last_discovery = None;
                self.apply_filters();
            }
            SurpriseMe(enabled) => {
                Arc::make_mut(db).surprise_me = enabled;
                self.cancel_discovery();
                self.last_discovery = None;
                self.apply_filters();
            }
            LikedOnly(enabled) => {
                Arc::make_mut(db).liked_only = enabled;
                self.apply_filters();
            }
            Block(value, enabled) => {
                let banned = &mut Arc::make_mut(db).genres;
                for g in genres(&value) {
                    if enabled {
                        banned.insert(g);
                    } else {
                        banned.remove(&g);
                    }
                }
                self.apply_filters();
            }
            Adaptive(active) => {
                Arc::make_mut(db).adaptive = active;
                let manual = db.manual;
                if !active {
                    self.set_music(SituationRule {
                        energy: manual,
                        mood: Mood::Any,
                    });
                }
            }
            Target(mode, targets) => {
                let targets = normalize_targets(&targets.join(";"));
                let settings = Arc::make_mut(db);
                settings.target_mode = Some(mode);
                settings.game = targets.join(";");
                self.view.targets = Arc::new(targets);
                self.sensor = GameSensor::default();
                self.seen_target = false;
            }
            Away(mode) => Arc::make_mut(db).away = mode,
            GameGenre(exe, genre) => {
                if let Some(exe) = profile_key(&exe) {
                    Arc::make_mut(&mut Arc::make_mut(db).profiles)
                        .entry(exe)
                        .or_default()
                        .profile
                        .genre = genre;
                }
            }
            FixedIntensity(exe, energy) => {
                if let Some(exe) = profile_key(&exe) {
                    Arc::make_mut(&mut Arc::make_mut(db).profiles)
                        .entry(exe)
                        .or_default()
                        .fixed_intensity = energy.map(|level| level.min(2));
                }
                self.scene_tracker = Tracker::default();
                self.text_reader.reset();
            }
            SceneRule(exe, scene, rule) => {
                if let Some(exe) = profile_key(&exe) {
                    let rules = &mut Arc::make_mut(&mut Arc::make_mut(db).profiles)
                        .entry(exe)
                        .or_default()
                        .profile
                        .rules;
                    if let Some(mut rule) = rule {
                        rule.energy = rule.energy.min(2);
                        rules.insert(scene, rule);
                    } else {
                        rules.remove(&scene);
                    }
                }
            }
            ResetSceneRules(exe) => {
                if let Some(settings) = Arc::make_mut(&mut Arc::make_mut(db).profiles).get_mut(&exe)
                {
                    settings.profile.rules.clear();
                }
            }
            LeagueHealth(exe, enabled) => {
                if profile_exe(&exe) == "league of legends.exe" {
                    Arc::make_mut(&mut Arc::make_mut(db).profiles)
                        .entry(exe)
                        .or_default()
                        .league_health = enabled;
                }
            }
            Trained(report) => {
                self.view.teaching = false;
                let model = &mut Arc::make_mut(&mut Arc::make_mut(db).profiles)
                    .entry(report.exe.clone())
                    .or_default()
                    .cues;
                let mut added = 0;
                let mut skipped = report.skipped;
                for example in report.examples {
                    if model.add(example) {
                        added += 1;
                    } else {
                        skipped += 1;
                    }
                }
                let detail = report
                    .first_error
                    .map_or_else(String::new, |error| format!(" · {error}"));
                self.view.message = format!(
                    "{} · {added} examples added · {skipped} skipped{detail}",
                    report.exe
                );
                self.scene_tracker = Tracker::default();
            }
            RemoveCue(exe, index) => {
                if let Some(profile) = Arc::make_mut(&mut Arc::make_mut(db).profiles).get_mut(&exe)
                {
                    profile.cues.remove(index);
                    self.scene_tracker = Tracker::default();
                }
            }
            ClearCues(exe) => {
                if let Some(profile) = Arc::make_mut(&mut Arc::make_mut(db).profiles).get_mut(&exe)
                {
                    profile.cues = CueModel::default();
                    self.scene_tracker = Tracker::default();
                }
            }
            Level(level) => {
                let settings = Arc::make_mut(db);
                settings.manual = level.min(2);
                settings.adaptive = false;
                self.set_music(SituationRule {
                    energy: level,
                    mood: Mood::Any,
                });
            }
            Volume(level) => {
                Arc::make_mut(db).volume = level.clamp(0., 1.);
                if let Some(player) = &mut self.audio {
                    player.set_volume(db.volume);
                }
            }
            Fade(secs) => Arc::make_mut(db).fade = secs.clamp(0.5, 12.),
            Play(id) => {
                self.seen_target = false;
                self.unavailable.remove(&id);
                if let Some(song) = db.playable(&id).cloned() {
                    self.view.paused = false;
                    self.view.away_paused = false;
                    let fade = db.fade;
                    let queued = db.requests.iter().any(|r| r.id == id);
                    self.cancel_discovery();
                    if let Err(e) = self.start_track(&song, queued, fade) {
                        self.view.message = e;
                    }
                }
                return;
            }
            Next => {
                self.seen_target = false;
                let fade = db.fade;
                self.view.paused = false;
                self.view.away_paused = false;
                self.advance(fade);
                return;
            }
            Toggle => {
                if self.view.current.is_none() && self.discovery.is_some() {
                    self.cancel_discovery();
                } else if self.view.current.is_none() && self.online.is_some() {
                    self.cancel_online();
                } else if self.view.current.is_none() {
                    self.seen_target = false;
                    self.unavailable.clear();
                    self.advance(0.);
                } else if let Some(p) = self.audio.as_ref() {
                    if self.view.away_paused {
                        self.seen_target = false;
                        self.view.away_paused = false;
                        self.view.paused = false;
                    } else {
                        self.view.paused = !self.view.paused;
                    }
                    p.fade_pause(self.view.paused, FOCUS_FADE_SECONDS);
                }
                return;
            }
            Seek(secs) => {
                if let Some(p) = &mut self.audio
                    && let Err(e) = p.seek(Duration::from_secs_f32(secs.max(0.)))
                {
                    self.view.message = e;
                }
                return;
            }
            Stop => {
                self.stop();
                return;
            }
            ClearNotice | Quit | Library(_) | AddCueFiles(..) | ImportPlaylist(..)
            | PlaylistImported(_) | PlaylistBulk(..) | CancelPlaylistImport
            | RefreshOutputDevices | SetOutputDevice(_) | Like(..) | Dislike(..) => return,
        }
        self.changed();
    }

    // A foreground change only owns the pause it initiated. A manual pause
    // remains in effect even if the player switches back to the game.
    fn focus_changed(&mut self, on_target: bool) {
        let active = self.view.db.adaptive;
        self.seen_target = active && (on_target || self.seen_target);
        self.view.away = self.seen_target && !on_target;
        let pause = self.view.away
            && self.view.db.away == AwayMode::Pause
            && !self.view.paused
            && self.view.current.is_some();
        if self.view.away_paused != pause {
            self.view.away_paused = pause;
            if let Some(player) = &self.audio {
                player.fade_pause(self.view.paused || pause, FOCUS_FADE_SECONDS);
            }
        }
    }

    fn focused_profile(&mut self, exe: String) -> String {
        let now = Instant::now();
        if let Some((previous_exe, key, until)) = &self.title_profile
            && previous_exe == &exe
            && now < *until
        {
            return key.clone().unwrap_or(exe);
        }
        let profiles = &self.view.db.profiles;
        let uses_titles = profiles
            .keys()
            .any(|key| profile_exe(key) == exe && profile_title(key).is_some());
        let key = uses_titles
            .then(|| self.sensor.foreground_title())
            .flatten()
            .and_then(|title| matching_profile(profiles.keys(), &exe, &title).map(str::to_owned));
        self.title_profile = Some((exe.clone(), key.clone(), now + Duration::from_millis(500)));
        key.unwrap_or(exe)
    }

    fn detect_situation(&mut self) -> Option<Evidence> {
        let active = self.view.db.adaptive;
        let follow = self.seen_target && self.view.db.away == AwayMode::Follow;
        let mode = self.view.db.target_mode.unwrap_or_default();
        let captures_visual = self
            .scene_exe
            .as_ref()
            .and_then(|key| self.view.db.profiles.get(key))
            .is_none_or(|settings| settings.fixed_intensity.is_none());
        self.sensor.set_visual_sampling(active && captures_visual);
        let targets = if mode == TargetMode::Automatic {
            self.automatic_targets.as_slice()
        } else {
            self.view.targets.as_slice()
        };
        let intensity = self.sensor.poll(active, mode, targets, follow);
        self.focus_changed(self.sensor.on_target());
        self.view.game = self.sensor.foreground().map(str::to_owned);
        self.view.motion = intensity.map(|_| self.sensor.activity());
        let foreground = self
            .view
            .game
            .as_deref()
            .filter(|_| active && (self.sensor.on_target() || follow));
        let exe = foreground
            .map(str::to_lowercase)
            .map(|exe| self.focused_profile(exe));
        if self.scene_exe != exe {
            self.scene_exe = exe;
            self.scene_tracker = Tracker::default();
            self.text_reader.reset();
            self.health.update(false);
        }
        self.view.league_signal_ready = None;
        let current = self.scene_exe.as_deref()?;
        let settings = self.view.db.profiles.get(current);
        if let Some(energy) = settings.and_then(|settings| settings.fixed_intensity) {
            self.health.update(false);
            self.view.scene = None;
            self.view.scene_reason = Evidence::Fixed.label();
            self.set_music(SituationRule {
                energy,
                mood: Mood::Any,
            });
            return Some(Evidence::Fixed);
        }
        let exe = profile_exe(current);
        let health_enabled = exe == "league of legends.exe"
            && settings.is_some_and(|settings| settings.league_health);
        let health = self.health.update(health_enabled);
        self.view.league_signal_ready = health_enabled.then_some(health.is_some());
        let default_profile = GameProfile::default();
        let profile = settings.map_or(&default_profile, |settings| &settings.profile);
        let mut genre = profile.effective_genre(exe);
        if genre == GameGenre::Auto {
            genre = self.sensor.title_genre();
        }
        let cue = self.sensor.take_visual_sample().map(|rgb| {
            if let Some(matched) = settings.and_then(|settings| settings.cues.predict(&rgb)) {
                return Some(Detection {
                    situation: matched.situation,
                    evidence: Evidence::Visual,
                });
            }
            auto_cues::detect(genre, &rgb).map(|situation| Detection {
                situation,
                evidence: Evidence::Hud,
            })
        });
        if let Some(detection) = self.text_reader.take_result() {
            self.scene_tracker.observe_text(Instant::now(), detection);
        }
        if self.text_reader.wants_sample()
            && let Some(rgb) = self.sensor.capture_text_sample()
        {
            self.text_reader.submit(genre, rgb);
        }
        let fallback = intensity.map(|motion| {
            genre.fallback(match motion {
                Intensity::Low => 0,
                Intensity::Balanced => 1,
                Intensity::High => 2,
            })
        });
        let decision = self
            .scene_tracker
            .update(Instant::now(), health, cue, fallback);
        if let Some(detection) = decision {
            self.view.scene = Some(detection.situation);
            self.view.scene_reason = detection.evidence.label();
            let rule = profile
                .rules
                .get(&detection.situation)
                .copied()
                .unwrap_or_else(|| detection.situation.default_rule(genre));
            self.set_music(rule);
        }
        decision.map(|decision| decision.evidence)
    }

    fn tick(&mut self) {
        let previous_scene = self.view.scene;
        let detection = self.detect_situation();
        if detection.is_none() {
            self.view.scene = None;
            self.view.scene_reason = "";
            self.level_since = Instant::now();
        }
        if self.view.db.surprise_me && previous_scene != self.view.scene {
            self.level_since = Instant::now();
            self.reselect = true;
            self.tried_level = false;
        }
        self.collect_discovery();
        self.collect_online();
        let Some(player) = &self.audio else { return };
        self.view.elapsed = player.position().as_secs_f32();
        if let Some(length) = player.duration() {
            self.view.length = length.as_secs_f32();
        }
        if !self.running() {
            return;
        }
        let fade = self.view.db.fade;
        let length = self.view.length;
        let overlap = fade.min(length * 0.4);
        let ended = player.ended();
        if self.online.as_ref().is_some_and(|item| item.fade.is_some()) {
            return;
        }
        if ended || (length > 0. && self.view.elapsed >= length - overlap) {
            self.advance(overlap);
            return;
        }
        if length > 0. && self.view.elapsed >= length - overlap - PREFETCH_SECONDS {
            let next = if self.reselect {
                self.pick()
            } else {
                self.view
                    .next
                    .as_deref()
                    .and_then(|id| self.view.db.playable(id))
            };
            let candidate = next.filter(|song| song.video_id().is_some()).cloned();
            let seek_better_fit = next.is_none_or(|song| {
                song.energy != self.view.energy || Some(&song.id) == self.view.current.as_ref()
            });
            if let Some(candidate) = candidate
                && let Err(error) = self.fetch_online(&candidate, None)
            {
                self.unavailable.insert(candidate.id);
                self.view.message = error;
                self.reselect = true;
            }
            if seek_better_fit {
                self.begin_discovery(None);
            }
        }
        if self.requested
            || self.tried_level
            || detection.is_none()
            || self
                .view
                .db
                .active_requests()
                .find(|request| !self.unavailable.contains(&request.id))
                .is_some_and(|r| r.next)
        {
            return;
        }
        let rule = self.desired_music();
        let urgent = rule.energy == 2;
        let recognized = detection.is_some_and(Evidence::confirmed);
        let held = self.level_since.elapsed().as_secs_f32();
        let (minimum_play, minimum_hold) = match (urgent, recognized) {
            (true, true) => (3., 0.5),
            (true, false) => (6., 0.5),
            (false, _) => (18., 5.),
        };
        if self.view.elapsed < minimum_play || held < minimum_hold {
            return;
        }
        self.tried_level = true;
        let track_fit = |song: &Track| self.view.db.match_score(song, rule, self.view.scene);
        if let Some(current) = self.view.track()
            && let Some(candidate) = self.pick()
            && track_fit(candidate) < track_fit(current)
        {
            self.advance(if urgent { 0.75 } else { fade });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_is_default_and_fixed_energy_is_specific_to_one_game() {
        let path =
            std::env::temp_dir().join(format!("bardwidth-fresh-{}.json", std::process::id()));
        let mut s = Session::load(&path);
        assert!(s.view.db.adaptive);
        assert_eq!(s.view.db.target_mode, Some(TargetMode::Automatic));
        s.handle(Command::FixedIntensity("RACER.EXE".into(), Some(2)));
        assert!(s.view.db.adaptive);
        assert_eq!(
            s.view.db.profiles.get("racer.exe").unwrap().fixed_intensity,
            Some(2)
        );
        assert!(s.view.db.profiles.get("platformer.exe").is_none());
        s.handle(Command::FixedIntensity("racer.exe".into(), None));
        assert!(
            s.view
                .db
                .profiles
                .get("racer.exe")
                .unwrap()
                .fixed_intensity
                .is_none()
        );
    }

    #[test]
    fn adaptive_playlist_keeps_existing_song_edits_and_does_not_pin_requests() {
        let mut s = Session::load(Path::new("no-saved-bardwidth-playlist-state.json"));
        let original = Track::from_link(
            "https://youtu.be/Ab_cd-Ef123",
            "Edited title",
            "Artist",
            "",
            1,
        )
        .unwrap();
        let mut imported = original.clone();
        imported.title = "Public title".into();
        Arc::make_mut(&mut s.view.db).merge(vec![original.clone()]);
        s.handle(Command::Mode(SourceMode::Personal));
        let token = Arc::new(AtomicBool::new(false));
        s.playlist_import = Some(token.clone());
        s.handle(Command::PlaylistImported(PlaylistImport {
            id: "PL_example".into(),
            token,
            placement: PlaylistPlacement::Adaptive,
            result: Ok(youtube_playlist::Playlist {
                title: "Example".into(),
                tracks: vec![imported],
                skipped: 0,
            }),
        }));
        assert_eq!(s.view.db.find(&original.id).unwrap().title, "Edited title");
        assert_eq!(s.view.db.mode, SourceMode::Both);
        assert!(s.view.db.requests.is_empty());
        assert_eq!(s.view.db.playlists[0].title, "Example");
        assert_eq!(
            s.view.db.playlists[0].track_ids.as_slice(),
            std::slice::from_ref(&original.id)
        );
        s.handle(Command::PlaylistBulk(
            "PL_example".into(),
            vec![original.id.clone()],
            PlaylistAction::Like,
        ));
        assert!(s.view.db.is_liked(&original));
    }

    #[test]
    fn focus_pauses_only_after_playing_a_game_and_respects_manual_pause() {
        let mut s = Session::load(Path::new("no-saved-bardwidth-state.json"));
        s.view.current = Some("file".into());
        s.handle(Command::Adaptive(true));
        s.handle(Command::Away(AwayMode::Pause));
        s.focus_changed(false);
        assert!(s.running());
        s.focus_changed(true);
        s.focus_changed(false);
        assert!(s.view.away_paused && !s.running());
        s.focus_changed(true);
        assert!(s.running());
        s.view.paused = true;
        s.focus_changed(false);
        s.focus_changed(true);
        assert!(s.view.paused && !s.running());
        s.view.paused = false;
        for behavior in [AwayMode::Continue, AwayMode::Follow] {
            s.handle(Command::Away(behavior));
            s.focus_changed(false);
            assert!(s.view.away && s.running());
            s.focus_changed(true);
        }
        s.handle(Command::Away(AwayMode::Pause));
        s.focus_changed(false);
        s.handle(Command::Adaptive(false));
        s.focus_changed(false);
        assert!(s.running() && !s.view.away);
    }

    #[test]
    fn old_game_profile_upgrades_and_roundtrips_multiple_executables() {
        let path =
            std::env::temp_dir().join(format!("bardwidth-game-test-{}.json", std::process::id()));
        fs::write(&path, r#"{"game":"First.exe","adaptive":true}"#).unwrap();
        let mut s = Session::load(&path);
        assert_eq!(s.view.db.target_mode, Some(TargetMode::Selected));
        assert_eq!(&*s.view.targets, &["first.exe"]);
        s.handle(Command::Target(
            TargetMode::Selected,
            vec!["First.exe".into(), "Second.exe".into(), "FIRST.EXE".into()],
        ));
        s.handle(Command::Away(AwayMode::Follow));
        s.save(&path);
        let restored = Session::load(&path);
        assert_eq!(restored.view.db.away, AwayMode::Follow);
        assert_eq!(&*restored.view.targets, &["first.exe", "second.exe"]);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn taught_objective_roundtrips_and_sets_the_next_music() {
        use image::{Rgb, RgbImage};
        let root =
            std::env::temp_dir().join(format!("bardwidth-scene-test-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let state = root.join("state.json");
        let example_path = root.join("objective.png");
        let mut session = Session::load(&root.join("empty-library.json"));
        let exe = "shared-emulator.exe|arena";
        let frame = RgbImage::from_fn(crate::cue::FRAME_WIDTH, crate::cue::FRAME_HEIGHT, |x, y| {
            let warning = (52..140).contains(&x) && (13..30).contains(&y);
            if warning {
                Rgb([220, 58, 26])
            } else {
                Rgb([34, 53, 67])
            }
        });
        frame.save(&example_path).unwrap();

        let (tx, rx) = mpsc::channel();
        session.handle(Command::GameGenre(exe.to_owned(), GameGenre::Moba));
        session.begin_training(
            exe.to_owned(),
            CueRegion::FULL,
            Some(Situation::ObjectiveDefense),
            vec![example_path],
            tx,
        );
        assert!(session.view.teaching);
        session.handle(rx.recv_timeout(Duration::from_secs(5)).unwrap());
        assert!(!session.view.teaching);
        session.save(&state);
        let mut restored = Session::load(&state);
        let profile = restored.view.db.profiles.get(exe).unwrap();
        let cue = Detection {
            situation: profile.cues.predict(&frame).unwrap().situation,
            evidence: Evidence::Visual,
        };
        let now = Instant::now();
        let fallback = Some(Situation::Traversal);
        restored
            .scene_tracker
            .update(now, None, Some(Some(cue)), fallback);
        let situation = restored
            .scene_tracker
            .update(
                now + Duration::from_millis(250),
                None,
                Some(Some(cue)),
                fallback,
            )
            .unwrap()
            .situation;
        assert_eq!(situation, Situation::ObjectiveDefense);
        let objective_mix = profile.profile.rule("shared-emulator.exe", situation);
        restored.set_music(objective_mix);
        assert_eq!(
            restored.desired_music(),
            SituationRule {
                energy: 2,
                mood: Mood::Tense
            }
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn second_instance_cannot_overwrite_the_active_library() {
        let path = std::env::temp_dir().join(format!(
            "bardwidth-storage-test-{}.json",
            std::process::id()
        ));
        let first = lock_storage(&path).unwrap();
        assert!(lock_storage(&path).is_err());
        drop(first);
        drop(lock_storage(&path).unwrap());
        fs::remove_file(path.with_extension("lock")).unwrap();
    }

    #[test]
    fn queued_link_survives_a_reload_without_starting_the_helper() {
        let path = std::env::temp_dir().join(format!("bardwidth-test-{}.json", std::process::id()));
        let mut session = Session::load(&path);
        let song =
            Track::from_link("https://youtu.be/01234567890", "Test", "", "Ambient", 0).unwrap();
        session.handle(Command::Import(ScanResult {
            tracks: vec![song.clone()],
            skipped: 0,
        }));
        session.handle(Command::Queue(song.id.clone(), true));
        session.save(&path);
        let mut next = Session::load(&path);
        assert_eq!(next.view.db.requests.len(), 1);
        assert_eq!(next.pick().map(|item| &item.id), Some(&song.id));
        assert!(next.online.is_none() && next.audio.is_none());
        next.handle(Command::Dislike(song.id, true));
        assert!(next.view.current.is_none());
        next.save(&path);
        assert!(Session::load(&path).view.db.visible.is_empty());
        fs::remove_file(path).unwrap();
    }
}
