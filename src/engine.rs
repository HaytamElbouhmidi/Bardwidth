//! Bardwidth v0.24.0 | Stable musical phrases and fresh choices for game events.
#[cfg(test)]
use crate::installed_games::DetectedGame;
use crate::{
    adaptive_music::{self, PlayAtLeast, Status as AdaptiveStatus},
    audio::{Entry, OutputDevice, OutputHealth, Player, output_devices},
    auto_cues,
    catalog::{
        AutoQueueMode, Catalog, MusicCategory, PlaylistAction, ResumePlayback, SourceMode, genres,
    },
    cue::{CueExample, CueModel, CueRegion, MAX_EXAMPLES},
    desktop_context::{ContextKind, DesktopContext},
    discovery::{
        Voices, bounded_query, category_search, discovery_query, fitting_category,
        known_music_query, related_query,
    },
    game::{
        CaptureMode, CaptureStatus, GameSensor, Monitor, ScreenShareStatus, SourceChoice,
        StartContext, TargetMode, TextCapture, TextRegion, Window, normalize_targets,
    },
    game_text::{HudText, Reader as TextReader},
    import::{self, LibraryScan, ScanResult, Track},
    installed_games::{self, SavedGameStatus, ScanReport},
    league::LeagueHealth,
    music_evidence::Version,
    playback_policy::{
        Controller as PlaybackController, Decision as PlaybackDecision,
        Preferences as PlaybackPreferences,
    },
    playback_retry::{Failure, FailureKind, RetryBook},
    profile::{GameGenre, GameProfile, Mood, Situation, SituationRule},
    scenes::{
        CaptureState, Detection, Evidence, GameSignal, Tracker, matching_profile, profile_exe,
        profile_key, profile_title,
    },
    song_language::LanguagePreferences,
    system_context::{Snapshot as SystemSnapshot, Watcher as SystemWatcher},
    youtube, youtube_playlist, youtube_runtime,
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

mod ahead;
mod listening;
mod shapes;
pub use listening::{Found, FoundUse};

const FOCUS_FADE_SECONDS: f32 = 0.65;
const PREFETCH_AFTER_SECONDS: f32 = 2.;
const PREFETCH_TRACKS: usize = 2;
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(120);
const CONTEXT_DISCOVERY_INTERVAL: Duration = Duration::from_secs(8);
const TRANSITION_RETRY_INTERVAL: Duration = Duration::from_millis(750);
const DISCOVERY_BATCH_SEARCHES: usize = 3;
const DISCOVERY_BATCH_TRACKS: usize = 24;
/// One search usually returns a single performer. Leave room for others in the same batch.
const DISCOVERY_PERFORMER_TRACKS: usize = 8;
const MAX_START_RETRIES: u8 = 2;
const MAX_START_SEARCHES: u8 = 3;
const AUTO_QUEUE_LENGTH: usize = 5;
const RESUME_INTERVAL: Duration = Duration::from_secs(10);
const PLANNING_INTERVAL: Duration = Duration::from_secs(1);

/// Everything that can lead to another choice of songs.
#[derive(PartialEq)]
struct Planned {
    library: usize,
    started: u64,
    music: (u8, Mood, Option<Situation>),
    prepared: [Option<bool>; 2],
    unavailable: usize,
    running: bool,
}

struct Discovery {
    result: Receiver<Result<Vec<Track>, String>>,
    cancel: Arc<AtomicBool>,
    start_fade: Option<f32>,
    automatic: bool,
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct DiscoverySelection {
    catalog: Arc<Catalog>,
    blocked: BTreeSet<String>,
    recordings: BTreeSet<String>,
    performers: BTreeMap<String, usize>,
}

impl DiscoverySelection {
    fn accepts(&self, song: &Track) -> bool {
        self.catalog.automatic_eligible(song)
            && !self.catalog.recently_played(song)
            && !self.blocked.contains(&song.id)
            && !self
                .recordings
                .contains(&crate::catalog::playback_key(song))
            && self
                .performers
                .get(&song.artist)
                .is_none_or(|count| *count < DISCOVERY_PERFORMER_TRACKS)
    }

    fn exclude(&mut self, song: &Track) {
        *self.performers.entry(song.artist.clone()).or_default() += 1;
        self.blocked.insert(song.id.clone());
        self.recordings.insert(crate::catalog::playback_key(song));
    }
}

fn discover_fresh_music(
    queries: &[String],
    cancel: &AtomicBool,
    mut selection: DiscoverySelection,
    mut search: impl FnMut(&str, &AtomicBool, &dyn Fn(&Track) -> bool) -> Result<Vec<Track>, String>,
) -> Result<Vec<Track>, String> {
    let mut found = Vec::new();
    let mut last_error = None;
    let mut read_results = false;
    for query in queries.iter().take(DISCOVERY_BATCH_SEARCHES) {
        if cancel.load(Ordering::Relaxed) {
            return Err("Music search was canceled.".into());
        }
        let seen = std::cell::RefCell::new(BTreeSet::new());
        let eligible = |song: &Track| {
            selection.accepts(song) && seen.borrow_mut().insert(crate::catalog::playback_key(song))
        };
        match search(query, cancel, &eligible) {
            Ok(tracks) => {
                read_results = true;
                for song in tracks {
                    if selection.accepts(&song) && found.len() < DISCOVERY_BATCH_TRACKS {
                        selection.exclude(&song);
                        found.push(song);
                    }
                }
            }
            Err(error) => {
                if crate::playback_retry::transport_failure(&error).recoverable() {
                    return Err(error);
                }
                last_error = Some(error);
            }
        }
        if found.len() >= AUTO_QUEUE_LENGTH {
            break;
        }
    }
    if !read_results && let Some(error) = last_error {
        Err(error)
    } else {
        Ok(found)
    }
}

fn audio_key(song: &Track) -> &Path {
    if song.video_id().is_some() {
        Path::new(&song.id)
    } else {
        &song.path
    }
}

enum OnlineState {
    Fetching(Receiver<Result<youtube::Clip, Failure>>),
    Ready(Option<youtube::Clip>),
}

struct LocalPreparation {
    id: String,
    start: TrackStart,
    result: Receiver<Result<crate::audio_analysis::Analysis, String>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for LocalPreparation {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Default)]
struct TrackStart {
    fade: f32,
    startup_retries: u8,
    scene: Option<SceneTransition>,
    automatic: bool,
    // Filled by start_track and retained while an online song is prepared.
    requested: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SceneTransition {
    window: Window,
    content_epoch: u64,
    track_generation: u64,
    situation: Option<Situation>,
    rule: SituationRule,
}

fn next_text_region(genre: GameGenre, viewport: [u16; 4], text: HudText) -> TextRegion {
    let completed = [
        TextRegion::Full,
        TextRegion::QueueBottom,
        TextRegion::QueueTop,
        TextRegion::QueueCenter,
        TextRegion::LeftControls,
    ]
    .into_iter()
    .find(|region| region.viewport() == viewport)
    .unwrap_or_default();
    match text {
        HudText::Scene(scene) if scene.is_queue_phase() => completed,
        HudText::Scene(Situation::Menu) if completed == TextRegion::LeftControls => completed,
        HudText::Scene(_) => TextRegion::Full,
        HudText::Inactive | HudText::Unknown => completed.next(genre),
    }
}

struct Online {
    id: String,
    state: OnlineState,
    cancel: Arc<AtomicBool>,
    start: Option<TrackStart>,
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
    pub league_health: Option<bool>,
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
    ResumePrevious,
    Toggle,
    Previous,
    Next,
    Stop,
    Seek(f32),
    Volume(f32),
    RefreshOutputDevices,
    SetOutputDevice(Option<String>),
    Fade(f32),
    Queue(String, bool),
    Unqueue(String),
    ClearQueue,
    StreamSafe(bool),
    YouTubeGameMusicOnly(bool),
    AutoQueue(bool),
    AutoQueueMode(AutoQueueMode),
    PlaybackPreferences(PlaybackPreferences),
    Appearance(crate::appearance::Preferences),
    VerboseLogging(bool),
    Variety(bool),
    ReplayRecent,
    RetryPlayback,
    ScanGames,
    GamesScanned(Result<ScanReport, String>),
    RemoveDetectedGame(String),
    RestoreDetectedGame(String),
    // The shared command handler serves controls shown only on Linux.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    ShareScreen(bool),
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    StopScreenShare,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    ScreenShareOnPlay(bool),
    SelectMonitor(Option<String>),
    RefreshMonitors,
    RefreshSources,
    PinSource(SourceChoice),
    FollowForeground,
    ExportLibrary(PathBuf),
    ImportLibrary(PathBuf),
    RestoreLibrary,
    Edit(String, String, u8, Option<f32>, Option<Mood>),
    Remove(String),
    Like(String, bool),
    Dislike(String, bool),
    SetMusicCategories(BTreeSet<MusicCategory>),
    SurpriseMe(bool),
    LikedOnly(bool),
    Block(String, bool),
    SongLanguage(LanguagePreferences),
    SkipVersion(Version, bool),
    BlockWord(String, bool),
    BlockChannel(String),
    UnblockChannel(String),
    WrongMusic(String, bool),
    FindMusic(String),
    UseFound(Box<Track>, FoundUse),
    Adaptive(bool),
    Target(TargetMode, Vec<String>),
    Away(AwayMode),
    PlayAtLeast(PlayAtLeast),
    SofterWhenQuiet(bool),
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

#[derive(Clone, PartialEq)]
pub struct LiveReading {
    pub mood: Option<Mood>,
    pub energy: Option<u8>,
    pub scene: Option<Situation>,
    pub activity: &'static str,
    pub source: &'static str,
    pub status: &'static str,
    /// A fresh game cue is separate from the always-visible desktop estimate.
    pub active: bool,
    pub provisional: bool,
}

impl Default for LiveReading {
    fn default() -> Self {
        Self {
            mood: Some(Mood::Ambient),
            energy: Some(0),
            scene: None,
            activity: "Reading the selected screen",
            source: "Starting up",
            status: "Estimate · checking current activity",
            active: false,
            provisional: true,
        }
    }
}

impl LiveReading {
    fn desktop(context: DesktopContext) -> Self {
        Self {
            mood: Some(context.mood),
            energy: Some(context.energy),
            scene: None,
            activity: context.activity,
            source: context.source,
            status: if context.provisional {
                "Estimate · current activity"
            } else {
                "Current activity"
            },
            active: false,
            provisional: context.provisional,
        }
    }

    fn manual(energy: u8, fixed_game: bool) -> Self {
        let energy = energy.min(2);
        Self {
            mood: Some(Mood::Any),
            energy: Some(energy),
            scene: None,
            activity: if fixed_game {
                "Game with a fixed music setting"
            } else {
                "Manual music setting"
            },
            source: "Your chosen energy",
            status: "Manual setting",
            active: false,
            provisional: false,
        }
    }
}

#[derive(Clone, Default)]
pub struct View {
    pub db: Arc<Catalog>,
    pub current: Option<String>,
    pub current_selection_reason: String,
    pub queue_reasons: Arc<BTreeMap<String, String>>,
    pub live_reading: LiveReading,
    pub playback_response: PlaybackDecision,
    pub adaptive_response: AdaptiveStatus,
    pub automatic_transitions: u64,
    /// 0 while a song plays in full, up to 1 while it steps back in a quiet moment.
    pub softness: f32,
    /// Local songs whose energy is still a guess from their tags.
    pub unmeasured: usize,
    pub tracks_started: u64,
    pub system_status: String,
    pub capture_status: CaptureStatus,
    pub capture_diagnostics: crate::game::CaptureDiagnostics,
    pub can_replay_recent: bool,
    pub can_go_back: bool,
    pub finding: bool,
    pub found: Arc<Found>,
    pub pending_playback: bool,
    pub buffered_tracks: usize,
    pub preparing_tracks: usize,
    pub retry_message: String,
    pub stream_credit: String,
    pub loading: Option<String>,
    pub preparing_local: Option<String>,
    pub youtube_setup: bool,
    pub importing_playlist: bool,
    pub discovering: bool,
    pub seekable: bool,
    pub next: Option<String>,
    pub auto_queue: Vec<String>,
    pub paused: bool,
    pub audio_devices: Arc<Vec<OutputDevice>>,
    pub audio_device_error: String,
    pub output_device_name: String,
    pub away_paused: bool,
    pub away: bool,
    pub targets: Arc<Vec<String>>,
    pub elapsed: f32,
    pub length: f32,
    pub energy: u8,
    pub action: Option<crate::action::Reading>,
    pub scene: Option<Situation>,
    pub scene_reason: &'static str,
    pub mood: Mood,
    pub teaching: bool,
    pub league_signal_ready: Option<bool>,
    pub game: Option<String>,
    pub message: String,
    pub playback_error: String,
    pub storage_error: String,
    pub scanning: bool,
    pub scanning_games: bool,
    pub game_scan_message: String,
    pub game_scan_report: Arc<ScanReport>,
    pub saved_game_status: Arc<BTreeMap<String, SavedGameStatus>>,
    pub source_choices: Arc<Vec<SourceChoice>>,
    pub pinned_source: Option<String>,
    pub following_pin: bool,
    pub backup: Option<crate::storage::BackupInfo>,
    pub library_writable: bool,
    pub controller_status: String,
    pub filter_counts: Arc<Vec<(String, usize)>>,
    pub filter_explanation: String,
    pub diagnostic_events: Arc<VecDeque<String>>,
    pub(crate) diagnostic_detail: Option<crate::diagnostics::DecisionDetail>,
    pub(crate) verbose_diagnostics: crate::diagnostics::VerboseSnapshot,
    pub(crate) screen_share: ScreenShareStatus,
    pub monitors: Arc<Vec<Monitor>>,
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
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn fixture(view: View) -> Self {
        let (tx, _) = mpsc::channel();
        Self {
            tx,
            view: Arc::new(Mutex::new(view)),
            worker: None,
        }
    }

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
                session.view.library_writable = false;
                session.view.storage_error =
                    format!("Changes are temporary. Could not lock the library. {e}");
            }
            let mut needs_scan =
                !session.view.db.folders.is_empty() || !session.view.db.singles.is_empty();
            let mut refresh = true;
            let mut media_keys = crate::media_keys::MediaKeys::start(scanner_tx.clone());
            loop {
                let old_loading = session.view.loading.clone();
                let was_finding = session.view.finding;
                let was_discovering = session.view.discovering;
                let old_current = session.view.current.clone();
                let old_unavailable = session.unavailable.len();
                let old_screen_share = session.view.screen_share.clone();
                let old_monitors = session.view.monitors.clone();
                let old_reading = session.view.live_reading.clone();
                let old_response = session.view.playback_response;
                let old_adaptive_response = session.view.adaptive_response;
                let old_capture = session.view.capture_status;
                if needs_scan && session.view.db.mode != SourceMode::YouTube {
                    session.begin_scan(LibraryAction::Refresh, scanner_tx.clone());
                    session.startup_scan = true;
                    needs_scan = false;
                }
                session.tick();
                session.view.buffered_tracks = session
                    .online
                    .iter()
                    .chain(session.lookahead.iter())
                    .filter(|task| matches!(task.state, OnlineState::Ready(Some(_))))
                    .count();
                session.view.preparing_tracks = session
                    .online
                    .iter()
                    .chain(session.lookahead.iter())
                    .filter(|task| matches!(task.state, OnlineState::Fetching(_)))
                    .count();
                session.view.diagnostic_events = session.diagnostics.observe(&session.view);
                session.view.verbose_diagnostics = session.diagnostics.verbose_snapshot();
                if session.reselect {
                    session.refill_auto_queue();
                    session.view.next = session.pick().map(|track| track.id.clone());
                    session.reselect = false;
                }
                *published.lock().unwrap() = session.view.clone();
                media_keys.update(&session.view);
                if refresh
                    || old_loading != session.view.loading
                    || was_discovering != session.view.discovering
                    || was_finding != session.view.finding
                    || old_current != session.view.current
                    || old_unavailable != session.unavailable.len()
                    || old_screen_share != session.view.screen_share
                    || old_monitors != session.view.monitors
                    || old_reading != session.view.live_reading
                    || old_response != session.view.playback_response
                    || old_adaptive_response != session.view.adaptive_response
                    || old_capture != session.view.capture_status
                {
                    ctx.request_repaint();
                }
                if session.save_after.is_some_and(|t| t <= Instant::now()) {
                    session.save(&path);
                    *published.lock().unwrap() = session.view.clone();
                    ctx.request_repaint();
                }
                let delay = if session.running()
                    || session.online.is_some()
                    || session.discovery.is_some()
                    || session.finding.is_some()
                {
                    125
                } else if session.view.db.adaptive || session.save_after.is_some() {
                    250
                } else {
                    1000
                };
                refresh = false;
                match rx.recv_timeout(Duration::from_millis(delay)) {
                    Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                    Ok(Command::Library(action)) => {
                        session.begin_scan(action, scanner_tx.clone());
                        needs_scan = false;
                        refresh = true;
                    }
                    Ok(Command::ScanGames) => {
                        session.begin_game_scan(scanner_tx.clone());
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
            session.remember_playback();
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

/// Everything Bardwidth remembers stays in this folder of the user's own profile.
pub fn state_folder() -> PathBuf {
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
}

fn state_path() -> PathBuf {
    state_folder().join("library.json")
}

fn scan_summary(found: usize, skipped: usize, offline: usize) -> String {
    let mut summary = match found {
        1 => "1 song in your music folders".to_owned(),
        _ => format!("{found} songs in your music folders"),
    };
    for (count, label) in [(skipped, "skipped"), (offline, "unavailable")] {
        if count > 0 {
            summary.push_str(&format!("  ·  {count} {label}"));
        }
    }
    summary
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
    crate::storage::save(db, path)
}

fn automatic_targets(selected: &[String], catalog: &Catalog) -> Vec<String> {
    let mut known: BTreeSet<_> = selected.iter().cloned().collect();
    known.extend(
        catalog
            .profiles
            .keys()
            .map(|key| profile_exe(key).to_owned()),
    );
    known.extend(scanned_targets(catalog));
    known.into_iter().collect()
}

fn scanned_targets(catalog: &Catalog) -> impl Iterator<Item = String> + '_ {
    catalog
        .detected_games
        .iter()
        .filter(|game| !catalog.excluded_games.contains(&game.id))
        .flat_map(|game| game.executables.iter())
        .filter(|name| !installed_games::is_shared_runtime(name))
        .cloned()
}

struct Session {
    storage_path: PathBuf,
    diagnostics: crate::diagnostics::History,
    diagnostic_previous_age: Option<f32>,
    view: View,
    audio: Option<Player>,
    pending_start: Option<(Track, TrackStart)>,
    system_watcher: SystemWatcher,
    system_snapshot: SystemSnapshot,
    playback_controller: PlaybackController,
    output_missing: bool,
    last_output_retry: Option<Instant>,
    online: Option<Online>,
    lookahead: Option<Online>,
    local_preparation: Option<LocalPreparation>,
    local_prepared: Option<String>,
    ahead: ahead::Ahead,
    planned: Option<(Instant, Planned)>,
    pending_selection_reason: Option<(String, String)>,
    selection_origin: Option<&'static str>,
    discovery: Option<Discovery>,
    discovery_music: Option<(SituationRule, Option<Situation>)>,
    last_discovery: Option<Instant>,
    last_context_discovery: Option<Instant>,
    context_discovery_attempts: u8,
    discovery_category: usize,
    startup_searches: u8,
    playlist_import: Option<Arc<AtomicBool>>,
    playlist_start_allowed: bool,
    sensor: GameSensor,
    text_reader: TextReader,
    text_region: TextRegion,
    automatic_targets: Vec<String>,
    health: LeagueHealth,
    league_match_epoch: Option<u64>,
    scene_tracker: Tracker,
    combat_tracker: auto_cues::CombatTracker,
    action: crate::action::Sense,
    shapes: shapes::Shapes,
    scene_window: Option<Window>,
    scene_profile: Option<String>,
    scene_content_epoch: u64,
    scene_genre: GameGenre,
    music_scene: Option<Situation>,
    track_context: Option<SceneTransition>,
    music_continuity: adaptive_music::Continuity,
    continuity_window: Option<Window>,
    match_staging_seen: Option<Instant>,
    title_profile: Option<(Window, Option<String>, Instant)>,
    seen_target: bool,
    history: VecDeque<String>,
    trail: listening::Trail,
    finding: Option<listening::Finding>,
    /// The first scan after opening. It stays silent when nothing changed.
    startup_scan: bool,
    unavailable: BTreeSet<String>,
    retries: RetryBook,
    retry_intent: Option<(Option<String>, TrackStart)>,
    level_since: Instant,
    transition_attempt_at: Option<Instant>,
    // A user request gets the entire track even if game activity changes.
    requested: bool,
    reselect: bool,
    save_after: Option<Instant>,
    read_only: bool,
    resume_at: Instant,
    resume_seek: Option<(String, f32)>,
}

impl Session {
    fn load(path: &Path) -> Self {
        let mut view = View {
            library_writable: true,
            backup: crate::storage::backup_info(path).ok().flatten(),
            ..View::default()
        };
        let mut db = match crate::storage::load(path) {
            Ok(db) => db,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if view.backup.is_some() {
                    view.storage_error = "Your library file is missing, but a valid saved backup is available. Use Settings to restore it.".into();
                }
                Catalog::default()
            }
            Err(e) => {
                view.storage_error =
                    format!("Read-only session. Could not load {}. {e}", path.display());
                Catalog::default()
            }
        };
        db.manual = db.manual.min(2);
        db.volume = db.volume.clamp(0., 1.);
        db.fade = db.fade.clamp(0.5, 12.);
        db.playback.normalize();
        db.screen_share_token = db
            .screen_share_token
            .filter(|token| !token.is_empty() && token.len() <= 8_192);
        db.capture_monitor = db
            .capture_monitor
            .filter(|id| !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control));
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
        if let Some(resume) = db.resume.clone()
            && db.find(&resume.track.id).is_none()
            && resume.track.video_id().is_some()
        {
            db.add_discovered(vec![resume.track], None);
        }
        view.energy = db.manual;
        let automatic_targets = automatic_targets(&view.targets, &db);
        view.db = Arc::new(db);
        let mut session = Self {
            storage_path: path.to_owned(),
            diagnostics: crate::diagnostics::History::default(),
            diagnostic_previous_age: None,
            read_only: !view.storage_error.is_empty(),
            view,
            audio: None,
            pending_start: None,
            system_watcher: {
                #[cfg(test)]
                {
                    // Only the live run beside a real game listens to the computer.
                    if std::env::var_os("BARDWIDTH_WATCH_SECONDS").is_some() {
                        SystemWatcher::new()
                    } else {
                        SystemWatcher::inert()
                    }
                }
                #[cfg(not(test))]
                {
                    SystemWatcher::new()
                }
            },
            system_snapshot: SystemSnapshot::default(),
            playback_controller: PlaybackController::default(),
            output_missing: false,
            last_output_retry: None,
            online: None,
            lookahead: None,
            local_preparation: None,
            local_prepared: None,
            ahead: ahead::Ahead::default(),
            planned: None,
            pending_selection_reason: None,
            selection_origin: None,
            discovery: None,
            discovery_music: None,
            last_discovery: None,
            last_context_discovery: None,
            context_discovery_attempts: 0,
            discovery_category: 0,
            startup_searches: 0,
            playlist_import: None,
            playlist_start_allowed: true,
            sensor: GameSensor::default(),
            text_reader: TextReader::default(),
            text_region: TextRegion::Full,
            automatic_targets,
            health: LeagueHealth::default(),
            league_match_epoch: None,
            scene_tracker: Tracker::default(),
            combat_tracker: auto_cues::CombatTracker::default(),
            action: crate::action::Sense::default(),
            shapes: shapes::Shapes::default(),
            scene_window: None,
            scene_profile: None,
            scene_content_epoch: 0,
            scene_genre: GameGenre::Auto,
            music_scene: None,
            track_context: None,
            music_continuity: adaptive_music::Continuity::default(),
            continuity_window: None,
            match_staging_seen: None,
            title_profile: None,
            seen_target: false,
            history: VecDeque::new(),
            trail: listening::Trail::default(),
            finding: None,
            startup_scan: false,
            unavailable: BTreeSet::new(),
            retries: RetryBook::default(),
            retry_intent: None,
            level_since: Instant::now(),
            transition_attempt_at: None,
            requested: false,
            reselect: true,
            save_after: None,
            resume_at: Instant::now(),
            resume_seek: None,
        };
        session.refresh_game_targets();
        session.seed_reviewed_music();
        session.view.filter_counts = Arc::new(session.view.db.filter_counts());
        session.view.filter_explanation =
            session.view.db.discovery_block().unwrap_or_default().into();
        if session.view.db.adaptive {
            session.text_reader.prepare();
        }
        session
            .sensor
            .set_monitor(session.view.db.capture_monitor.clone());
        session
            .sensor
            .set_context_continuity(session.view.db.playback.context_continuity);
        session.view.monitors = Arc::new(session.sensor.monitors(true));
        session
    }

    fn refresh_game_targets(&mut self) {
        let selected = normalize_targets(&self.view.db.game);
        let targets: BTreeSet<_> = selected
            .into_iter()
            .chain(scanned_targets(&self.view.db))
            .collect();
        self.view.targets = Arc::new(targets.into_iter().collect());
        self.automatic_targets = automatic_targets(&self.view.targets, &self.view.db);
        self.sensor.set_excluded_games(
            self.view
                .db
                .detected_games
                .iter()
                .filter(|game| self.view.db.excluded_games.contains(&game.id))
                .cloned()
                .collect(),
        );
        self.sensor.set_detected_games(
            self.view
                .db
                .detected_games
                .iter()
                .filter(|game| !self.view.db.excluded_games.contains(&game.id))
                .cloned()
                .collect(),
        );
    }

    fn begin_game_scan(&mut self, tx: Sender<Command>) {
        if self.view.scanning_games {
            return;
        }
        self.view.scanning_games = true;
        self.view.game_scan_message = "Looking for installed games...".into();
        let saved_games = self.view.db.detected_games.clone();
        if let Err(error) = thread::Builder::new()
            .name("bardwidth-game-scan".into())
            .spawn(move || {
                let result = installed_games::scan().map(|mut report| {
                    report.availability = saved_games
                        .iter()
                        .chain(report.games.iter())
                        .map(|game| (game.id.clone(), report.saved_game_status(game)))
                        .collect();
                    report
                });
                let _ = tx.send(Command::GamesScanned(result));
            })
        {
            self.view.scanning_games = false;
            self.view.game_scan_message = format!("Could not start the game scan. {error}");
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
        self.playlist_start_allowed = !self.view.paused;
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
        let ids: Vec<_> = list.tracks.iter().map(|song| song.id.clone()).collect();
        let new_tracks: Vec<_> = list
            .tracks
            .into_iter()
            .filter(|song| catalog.find(&song.id).is_none())
            .collect();
        let added = catalog.merge(new_tracks);
        let mut start_now = false;
        let placement = match (catalog.mode, import.placement) {
            (SourceMode::Personal, _) if !ids.is_empty() => {
                "Saved to Playlists. Enable YouTube or Both to play this playlist.".to_owned()
            }
            (_, PlaylistPlacement::Next) => {
                let queued = catalog.queue_playlist_next(&ids);
                start_now = queued != 0
                    && self.playlist_start_allowed
                    && !self.view.paused
                    && !self.view.away_paused
                    && self.view.current.is_none()
                    && self.online.is_none()
                    && self.pending_start.is_none()
                    && self.local_preparation.is_none()
                    && self.discovery.is_none();
                format!("{queued} queued in playlist order")
            }
            (_, PlaylistPlacement::Adaptive) => {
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
            Ok(()) => {
                self.view.backup = crate::storage::backup_info(path).ok().flatten();
                String::new()
            }
            Err(e) => {
                self.save_after = Some(Instant::now() + Duration::from_secs(10));
                format!("Could not save your library. Retrying in 10 seconds. {e}")
            }
        };
    }
    fn changed(&mut self) {
        self.view.filter_counts = Arc::new(self.view.db.filter_counts());
        self.view.filter_explanation = self.view.db.discovery_block().unwrap_or_default().into();
        self.refresh_game_targets();
        self.title_profile = None;
        self.save_after = Some(Instant::now() + Duration::from_millis(350));
        self.reselect = true;
    }
    fn running(&self) -> bool {
        self.view.current.is_some()
            && !self.view.paused
            && !self.view.away_paused
            && !self.view.playback_response.paused()
    }
    fn desired_music(&self) -> SituationRule {
        SituationRule {
            energy: self.view.energy,
            mood: self.view.mood,
        }
    }

    fn related_anchor(&self) -> Option<&Track> {
        (self.view.db.auto_queue_mode == AutoQueueMode::Related)
            .then(|| {
                self.view
                    .track()
                    .or_else(|| self.view.db.resume.as_ref().map(|saved| &saved.track))
            })
            .flatten()
    }

    fn selection_music(&self) -> (SituationRule, Option<Situation>) {
        self.related_anchor()
            .map_or((self.desired_music(), self.music_scene), |song| {
                (
                    SituationRule {
                        energy: song.energy,
                        mood: song.soundtrack_mood(),
                    },
                    None,
                )
            })
    }

    fn selection_explanation(&self, song: &Track) -> String {
        if let Some(origin) = self.selection_origin {
            return origin.to_owned();
        }
        if let Some(request) = self
            .view
            .db
            .requests
            .iter()
            .find(|request| request.id == song.id)
        {
            return if request.next {
                "You queued this song next".into()
            } else {
                "Your queue, placed when it fits the music".into()
            };
        }
        let energy = crate::catalog::ENERGY[usize::from(self.view.energy.min(2))].to_lowercase();
        if let Some(anchor) = self.related_anchor() {
            return if !anchor.artist.trim().is_empty()
                && anchor.artist.eq_ignore_ascii_case(&song.artist)
            {
                format!("Related to your current song, same artist: {}", song.artist)
            } else if genres(&anchor.genre)
                .any(|genre| genres(&song.genre).any(|value| value == genre))
            {
                "Related to your current song, matching music genre".into()
            } else {
                "Related to your current song, closest available mood and energy".into()
            };
        }
        let music = match self.view.mood {
            Mood::Any | Mood::Energetic => format!("{energy} music"),
            mood => format!("{energy} {} music", mood.label().to_lowercase()),
        };
        let fits = song.fit(self.desired_music()) == (0, 0);
        let context = self
            .music_scene
            .map_or(self.view.live_reading.activity, Situation::label);
        match (self.view.db.adaptive, fits) {
            (true, true) => format!("{context}: {music}"),
            (true, false) => format!("{context}: closest to {music}"),
            (false, true) => format!("Your choice: {music}"),
            (false, false) => format!("Closest to your choice: {music}"),
        }
    }

    fn refresh_queue_reasons(&mut self) {
        let reasons = self
            .view
            .db
            .active_requests()
            .map(|request| &request.id)
            .chain(self.view.auto_queue.iter())
            .filter_map(|id| {
                self.view
                    .db
                    .playable(id)
                    .map(|song| (id.clone(), self.selection_explanation(song)))
            })
            .collect();
        self.view.queue_reasons = Arc::new(reasons);
    }

    fn pick_candidate(
        &self,
        blocked: &BTreeSet<String>,
        history: &VecDeque<String>,
    ) -> Option<&Track> {
        if let Some(anchor) = self.related_anchor() {
            self.view.db.pick_related(anchor, history, blocked)
        } else {
            self.view.db.pick_for_situation(
                self.desired_music(),
                self.music_scene,
                history,
                blocked,
            )
        }
    }

    fn pick(&self) -> Option<&Track> {
        let candidate = self.pick_candidate(&self.unavailable, &self.selection_history());
        if let Some(song) = candidate
            && self
                .view
                .db
                .active_requests()
                .any(|request| request.id == song.id)
        {
            return Some(song);
        }
        if !self.view.db.auto_queue && self.view.current.is_some() {
            return self
                .view
                .db
                .active_requests()
                .find(|request| !self.unavailable.contains(&request.id))
                .and_then(|request| self.view.db.playable(&request.id));
        }
        // Suggestions are a preview. The current scene chooses from the whole eligible library.
        candidate.filter(|song| {
            self.view.current.as_deref().is_none_or(|current| {
                self.view.db.recording_key(current) != self.view.db.recording_key(&song.id)
            })
        })
    }

    /// The song for a change in the middle of the current one. A request that waits for its
    /// moment comes first.
    fn pick_for_change(&self, rule: SituationRule, situation: Option<Situation>) -> Option<&Track> {
        let db = &self.view.db;
        let current = self.view.track()?;
        let now = current.fit(rule).0;
        db.active_requests()
            .filter(|request| !self.unavailable.contains(&request.id))
            .filter_map(|request| db.playable(&request.id))
            .find(|song| {
                song.fit(rule).0 < now
                    && !db.recent_scene_repeat(song)
                    && db.recording_key(&song.id) != db.recording_key(&current.id)
            })
            .or_else(|| {
                db.pick_for_change(
                    rule,
                    situation,
                    current,
                    &self.selection_history(),
                    &self.unavailable,
                )
            })
    }

    fn refill_auto_queue(&mut self) {
        self.view.auto_queue.clear();
        if !self.view.db.auto_queue {
            self.refresh_queue_reasons();
            return;
        }
        self.seed_reviewed_music();
        let history = self.selection_history();
        self.view.auto_queue = if let Some(anchor) = self.related_anchor() {
            self.view
                .db
                .preview_related(anchor, &history, &self.unavailable, AUTO_QUEUE_LENGTH)
        } else {
            self.view.db.preview_for_situation(
                self.desired_music(),
                self.music_scene,
                &history,
                &self.unavailable,
                AUTO_QUEUE_LENGTH,
            )
        };
        self.refresh_queue_reasons();
    }

    fn remember_playback(&mut self) {
        let Some(track) = self.view.track().cloned() else {
            return;
        };
        let position = if self.view.seekable
            && self.view.elapsed.is_finite()
            && (self.view.length <= 0. || self.view.elapsed < self.view.length - 0.5)
        {
            self.view.elapsed.max(0.)
        } else {
            0.
        };
        Arc::make_mut(&mut self.view.db).resume = Some(ResumePlayback { track, position });
        self.resume_at = Instant::now();
        self.save_after = Some(Instant::now() + Duration::from_millis(350));
    }

    fn resume_previous(&mut self) -> bool {
        let Some(saved) = self.view.db.resume.clone() else {
            return false;
        };
        let Some(song) = self.view.db.playable(&saved.track.id).cloned() else {
            return false;
        };
        if self.unavailable.contains(&song.id) {
            return false;
        }
        self.resume_seek = Some((song.id.clone(), saved.position));
        let start = TrackStart {
            requested: false,
            fade: 0.,
            startup_retries: 0,
            scene: None,
            automatic: false,
        };
        self.selection_origin = Some("Resuming your previous session");
        let result = self.start_track(&song, true, start);
        self.selection_origin = None;
        match result {
            Ok(()) => true,
            Err(_) => {
                self.resume_seek = None;
                self.unavailable.insert(song.id);
                false
            }
        }
    }

    fn start_from_context(&mut self) {
        self.retry_intent = None;
        self.retries.retry_now(Instant::now());
        self.view.retry_message.clear();
        self.view.playback_error.clear();
        self.reconnect_screen_for_play();
        self.view.paused = false;
        self.view.away_paused = false;
        self.seen_target = false;
        self.unavailable.clear();
        self.view.message.clear();
        self.last_discovery = None;
        self.last_context_discovery = None;
        self.startup_searches = 0;
        self.resume_seek = None;
        self.start_new_from_context();
    }

    fn start_new_from_context(&mut self) {
        let mode = self.view.db.target_mode.unwrap_or_default();
        let targets = if mode == TargetMode::Automatic {
            &self.automatic_targets
        } else {
            self.view.targets.as_ref()
        };
        let context = self
            .view
            .db
            .adaptive
            .then(|| self.sensor.start_context(mode, targets))
            .flatten();
        self.start_with_context(context);
    }

    fn start_with_context(&mut self, context: Option<StartContext>) {
        if self.view.db.adaptive {
            if let Some(desktop) = context.as_ref().and_then(|context| context.desktop) {
                self.view.game = None;
                self.view.scene = None;
                self.view.live_reading = LiveReading::desktop(desktop);
                self.view.scene_reason = desktop.source;
                self.set_music(SituationRule {
                    energy: desktop.energy,
                    mood: desktop.mood,
                });
            } else if let Some(context) = context {
                let scene = context.scene.unwrap_or_else(|| context.genre.fallback(1));
                let rule = context.tags.map_or_else(
                    || scene.default_rule(context.genre),
                    |tags| {
                        if context.scene.is_some() {
                            scene.default_rule(context.genre)
                        } else {
                            tags.baseline(scene, context.genre)
                        }
                    },
                );
                self.view.game = Some(context.name);
                self.view.scene_reason = if context.scene.is_some() {
                    "Screen context"
                } else {
                    "Starting with this game's music style"
                };
                self.set_scene_music(Some(scene), rule);
            } else {
                let desktop = self.sensor.desktop_context();
                self.view.game = None;
                self.view.scene = None;
                self.view.live_reading = LiveReading::desktop(desktop);
                self.set_music(SituationRule {
                    energy: desktop.energy,
                    mood: desktop.mood,
                });
            }
        }
        self.refill_auto_queue();
        self.advance(0.);
    }

    fn scene_transition(&self) -> Option<SceneTransition> {
        Some(SceneTransition {
            window: self.scene_window?,
            content_epoch: self.scene_content_epoch,
            track_generation: self.view.tracks_started,
            situation: self.view.scene,
            rule: self.desired_music(),
        })
    }

    fn has_next_request(&self) -> bool {
        self.view
            .db
            .active_requests()
            .any(|request| request.next && !self.unavailable.contains(&request.id))
    }

    fn scene_start_still_fits(&self, context: SceneTransition, song: &Track) -> bool {
        self.scene_start_still_fits_at(context, song, Instant::now())
    }

    fn scene_start_still_fits_at(
        &self,
        context: SceneTransition,
        song: &Track,
        now: Instant,
    ) -> bool {
        self.view.db.adaptive
            && self.view.db.auto_queue
            && self.view.db.auto_queue_mode == AutoQueueMode::Context
            && self.scene_transition() == Some(context)
            && context.situation.is_some_and(|situation| {
                self.scene_tracker.current_observation(now).is_some_and(|reading| {
                    reading.situation == situation
                        && (!situation.is_lifecycle() || reading.evidence.confirmed())
                })
            })
            && !self.has_next_request()
            && !self.view.db.recent_scene_repeat(song)
            // Explicit queued tracks take priority over an in-game transition.
            && !self.requested
            // Mood, lyrics and tempo alone do not interrupt a song with the right energy.
            && self
                .view
                .track()
                .is_some_and(|current| song.fit(context.rule).0 < current.fit(context.rule).0)
    }

    /// Time the current song was really heard. Pauses and seeking do not add to it.
    fn heard_seconds(&self) -> f32 {
        self.audio
            .as_ref()
            .map_or(self.view.elapsed, |player| player.listened().as_secs_f32())
    }

    fn almost_over(&self) -> bool {
        self.view.length > 0.0 && self.view.length - self.view.elapsed < adaptive_music::ALMOST_OVER
    }

    /// A song that starts by itself in the middle of a fight skips a long quiet introduction.
    fn opening(&self, song: &Track, start: TrackStart) -> f32 {
        let at_least = self.view.db.play_at_least.seconds();
        if !start.automatic
            || start.requested
            || at_least.is_infinite()
            || !self.view.scene.is_some_and(adaptive_music::is_pressure)
            || self.view.energy < 2
            || self.resume_seek.is_some()
        {
            return 0.0;
        }
        self.view
            .db
            .song_map(&song.id)
            .map_or(0.0, |map| map.strong_opening(at_least + start.fade))
    }

    /// Let a strong song step back while the moment asks for less, and open up again with it.
    fn follow_inside_song(&mut self) {
        let follows = self.view.db.softer_when_quiet
            // A fixed music energy is no quiet moment.
            && self.view.db.adaptive
            && self.view.db.auto_queue
            && self.view.db.auto_queue_mode == AutoQueueMode::Context
            && !self.requested;
        let amount = self.view.track().filter(|_| follows).map_or(0.0, |song| {
            adaptive_music::softness(song.energy, self.view.energy)
        });
        if amount == self.view.softness {
            return;
        }
        // A fight has to be heard at once. A quiet moment may take its time.
        let seconds = if amount > self.view.softness {
            3.0
        } else {
            0.9
        };
        self.view.softness = amount;
        if let Some(player) = &self.audio {
            player.soften(amount, seconds);
        }
    }

    fn starts_new_match_phase(&self, context: SceneTransition) -> bool {
        context
            .situation
            .is_some_and(|scene| self.music_continuity.starts_new_phase(scene))
    }

    fn observe_music_continuity(&mut self, evidence: Option<Evidence>, now: Instant) {
        let Some((context, evidence, reading)) = self
            .scene_transition()
            .zip(evidence)
            .zip(self.scene_tracker.current_observation(now))
            .map(|((context, evidence), reading)| (context, evidence, reading))
            .filter(|(context, evidence, reading)| {
                context.situation == Some(reading.situation)
                    && *evidence == reading.evidence
                    && (!reading.situation.is_lifecycle() || evidence.confirmed())
            })
        else {
            self.music_continuity.clear_candidate();
            return;
        };
        if self.continuity_window != Some(context.window) {
            self.music_continuity.new_match();
            self.continuity_window = Some(context.window);
            if let Some(previous) = self.track_context.filter(|previous| {
                previous.window == context.window && previous.content_epoch == context.content_epoch
            }) {
                self.music_continuity.track_started(previous.situation);
            }
        }
        let recent_staging = self
            .match_staging_seen
            .is_some_and(|seen| now.saturating_duration_since(seen) < Duration::from_secs(90));
        self.music_continuity.observe(
            reading.situation,
            context.rule,
            evidence,
            recent_staging,
            now,
        );
    }

    fn seek_scene_match(&mut self, now: Instant) {
        if self.discovery.is_some() || !self.discovery_is_due(false, now) {
            return;
        }
        if self.context_discovery_attempts >= 3
            || self.last_context_discovery.is_some_and(|previous| {
                now.saturating_duration_since(previous) < CONTEXT_DISCOVERY_INTERVAL
            })
        {
            return;
        }
        if !self.can_discover() || !self.retries.can_attempt(now) {
            return;
        }
        if self.begin_discovery(None) {
            self.last_context_discovery = Some(now);
            self.context_discovery_attempts += 1;
        }
    }

    fn try_scene_transition(&mut self, evidence: Option<Evidence>, now: Instant) {
        let Some((candidate, start)) = self.scene_transition_request(evidence, now) else {
            return;
        };
        let queued = self
            .view
            .db
            .requests
            .iter()
            .any(|request| request.id == candidate.id);
        // A failed optional change leaves the current audio playing and can try another match.
        if let Err(error) = self.start_track(&candidate, queued, start) {
            self.unavailable.insert(candidate.id);
            self.view.message = format!("{} · {error}", candidate.title);
            self.reselect = true;
            self.view.adaptive_response = AdaptiveStatus::FindingMatch;
        }
    }

    fn scene_transition_request(
        &mut self,
        evidence: Option<Evidence>,
        now: Instant,
    ) -> Option<(Track, TrackStart)> {
        if self.view.db.verbose_logging {
            let rule = self.desired_music();
            self.view.diagnostic_detail = Some(crate::diagnostics::DecisionDetail {
                current: self.view.current.clone(),
                track_generation: self.view.tracks_started,
                current_fit: self
                    .view
                    .track()
                    .map(|song| self.view.db.match_score(song, rule, self.view.scene)),
                evidence,
                evidence_fresh: self.scene_tracker.current_observation(now).is_some_and(
                    |reading| {
                        Some(reading.evidence) == evidence
                            && Some(reading.situation) == self.view.scene
                    },
                ),
                stage: "adaptive decision",
                ..crate::diagnostics::DecisionDetail::default()
            });
        } else {
            self.view.diagnostic_detail = None;
        }
        let request = self.evaluate_scene_transition(evidence, now);
        if let Some(detail) = &mut self.view.diagnostic_detail
            && detail.reason.is_empty()
        {
            detail.reason = self.view.adaptive_response.label();
        }
        request
    }

    fn trace_candidate(
        &mut self,
        song: &Track,
        context: Option<SceneTransition>,
        stage: &'static str,
        rejected: bool,
    ) {
        if !self.view.db.verbose_logging {
            return;
        }
        let rule = context.map_or_else(|| self.desired_music(), |context| context.rule);
        let scene = context
            .and_then(|context| context.situation)
            .or(self.view.scene);
        let fresh = self.scene_tracker.current_observation(Instant::now());
        let recent = self.view.db.recent_scene_repeat(song);
        let timing = self
            .view
            .diagnostic_detail
            .as_ref()
            .filter(|detail| {
                detail.track_generation == self.view.tracks_started
                    && context.is_some_and(|context| {
                        context.situation == self.view.scene && context.rule == self.desired_music()
                    })
            })
            .and_then(|detail| detail.timing);
        self.view.diagnostic_detail = Some(crate::diagnostics::DecisionDetail {
            current: self.view.current.clone(),
            candidate: Some(song.id.clone()),
            track_generation: self.view.tracks_started,
            request_generation: context.map(|context| context.track_generation),
            current_fit: self
                .view
                .track()
                .map(|current| self.view.db.match_score(current, rule, scene)),
            candidate_fit: Some(self.view.db.match_score(song, rule, scene)),
            candidate_recent_repeat: Some(recent),
            candidate_rejected: rejected,
            evidence: fresh.map(|reading| reading.evidence),
            evidence_fresh: fresh.is_some_and(|reading| Some(reading.situation) == self.view.scene),
            stage,
            reason: if rejected && context.is_none() {
                "The candidate is no longer eligible for automatic playback"
            } else if rejected && recent {
                "A recently heard recording cannot interrupt the current song"
            } else if rejected {
                "The candidate no longer improves the current scene or its request is stale"
            } else {
                ""
            },
            timing,
        });
    }

    fn trace_rejected_start(
        &mut self,
        song: &Track,
        context: Option<SceneTransition>,
        stage: &'static str,
    ) {
        if !self.view.db.verbose_logging {
            return;
        }
        self.trace_candidate(song, context, stage, true);
        self.diagnostics.rejected_start(&self.view, Instant::now());
    }

    fn evaluate_scene_transition(
        &mut self,
        evidence: Option<Evidence>,
        now: Instant,
    ) -> Option<(Track, TrackStart)> {
        self.observe_music_continuity(evidence, now);
        self.view.adaptive_response = if self.view.current.is_none() {
            AdaptiveStatus::Idle
        } else if !self.running() {
            AdaptiveStatus::Paused
        } else if !self.view.db.adaptive || !self.view.db.auto_queue {
            AdaptiveStatus::Disabled
        } else if self.view.db.auto_queue_mode != AutoQueueMode::Context {
            AdaptiveStatus::RelatedMusic
        } else if self.requested {
            AdaptiveStatus::ManualSong
        } else if self.has_next_request() {
            AdaptiveStatus::ExplicitNext
        } else {
            AdaptiveStatus::AwaitingCue
        };
        if self.view.adaptive_response != AdaptiveStatus::AwaitingCue {
            return None;
        }
        let evidence = evidence?;
        let context = self.scene_transition()?;
        let scene = context.situation?;
        let misfit = adaptive_music::Misfit(self.view.track()?.fit(context.rule).0);
        let response = adaptive_music::response(
            scene,
            evidence,
            self.starts_new_match_phase(context),
            misfit,
            self.view.db.play_at_least,
            self.view.db.fade,
        )?;
        if let Some(detail) = &mut self.view.diagnostic_detail {
            detail.timing = Some(self.music_continuity.diagnostic_timing(
                Detection {
                    situation: scene,
                    evidence,
                },
                context.rule,
                response,
                now,
            ));
        }
        if self
            .scene_tracker
            .current_observation(now)
            .is_none_or(|reading| {
                reading.situation != scene || scene.is_lifecycle() && !reading.evidence.confirmed()
            })
        {
            return None;
        }
        if self
            .online
            .as_ref()
            .is_some_and(|task| task.start.is_some())
            || self.local_preparation.is_some()
            || self.pending_start.is_some()
        {
            self.view.adaptive_response = AdaptiveStatus::Preparing;
            return None;
        }
        if misfit.0 == 0 {
            self.view.adaptive_response = AdaptiveStatus::CurrentFits;
            return None;
        }
        if self.almost_over() {
            self.view.adaptive_response = AdaptiveStatus::AlmostOver;
            return None;
        }
        if let Some(status) = self.music_continuity.waiting(
            Detection {
                situation: scene,
                evidence,
            },
            context.rule,
            response,
            self.heard_seconds(),
            now,
        ) {
            self.view.adaptive_response =
                if self.view.softness > 0.0 && status != AdaptiveStatus::WholeSong {
                    AdaptiveStatus::Softer
                } else {
                    status
                };
            return None;
        }
        if self.transition_attempt_at.is_some_and(|attempt| {
            now.saturating_duration_since(attempt) < TRANSITION_RETRY_INTERVAL
        }) {
            self.view.adaptive_response = AdaptiveStatus::Confirming;
            return None;
        }
        let Some(candidate) = self
            .pick_for_change(context.rule, context.situation)
            .cloned()
        else {
            self.view.adaptive_response = AdaptiveStatus::FindingMatch;
            self.seek_scene_match(now);
            return None;
        };
        let fits = self.scene_start_still_fits_at(context, &candidate, now);
        self.trace_candidate(&candidate, Some(context), "candidate selection", !fits);
        if !fits {
            self.view.adaptive_response = AdaptiveStatus::FindingMatch;
            self.seek_scene_match(now);
            return None;
        }
        self.transition_attempt_at = Some(now);
        self.view.adaptive_response = AdaptiveStatus::Preparing;
        let start = TrackStart {
            fade: response.fade,
            scene: Some(context),
            automatic: true,
            ..TrackStart::default()
        };
        Some((candidate, start))
    }

    fn can_discover(&self) -> bool {
        self.view.db.discovery_block().is_none()
            && !self.view.db.liked_only
            && self.view.db.mode != SourceMode::Personal
    }

    fn seed_reviewed_music(&mut self) {
        if !self.can_discover() {
            return;
        }
        let db = &self.view.db;
        let candidates = if db.stream_safe || db.youtube_game_music_only {
            crate::music_policy::curated_candidates(db.stream_safe, db.youtube_game_music_only)
        } else {
            db.music_categories
                .iter()
                .flat_map(|category| crate::music_policy::curated_category_candidates(*category))
                .collect()
        };
        self.add_discovered(candidates);
    }

    fn add_discovered(&mut self, tracks: Vec<Track>) {
        // Keep upcoming audio and recent recording identities while search results rotate.
        let protected: BTreeSet<_> = self
            .history
            .iter()
            .chain(self.view.current.iter())
            .chain(self.view.auto_queue.iter())
            .chain(self.online.iter().map(|task| &task.id))
            .chain(self.lookahead.iter().map(|task| &task.id))
            .cloned()
            .collect();
        Arc::make_mut(&mut self.view.db)
            .add_discovered(tracks, protected.iter().map(String::as_str));
    }

    fn should_seek_better_fit(&self, next: Option<&Track>) -> bool {
        next.is_none_or(|song| {
            let (rule, scene) = self.selection_music();
            let (energy, mood, _) = self.view.db.match_score(song, rule, scene);
            energy != 0
                || (self.view.db.surprise_me && mood != 0)
                || Some(&song.id) == self.view.current.as_ref()
        })
    }

    fn should_expand_fresh_pool(&self, now: Instant) -> bool {
        if !self.can_discover()
            || !self.view.db.auto_queue
            || self.discovery.is_some()
            || !self.discovery_is_due(false, now)
            || !self.retries.can_attempt(now)
        {
            return false;
        }
        let (rule, scene) = self.selection_music();
        self.view.db.fresh_automatic_count(
            rule,
            scene,
            &self.selection_history(),
            &self.unavailable,
        ) < 3
    }

    fn cancel_discovery(&mut self) {
        self.discovery = None;
        self.discovery_music = None;
        self.view.discovering = false;
    }

    fn discovery_is_due(&self, starting: bool, now: Instant) -> bool {
        if starting {
            self.startup_searches < MAX_START_SEARCHES
        } else {
            self.last_discovery
                .is_none_or(|last| now.duration_since(last) >= DISCOVERY_INTERVAL)
        }
    }

    fn discovery_selection(&self) -> DiscoverySelection {
        let history = self.selection_history();
        let blocked: BTreeSet<_> = self
            .unavailable
            .iter()
            .chain(history.iter())
            .chain(self.view.current.iter())
            .chain(self.view.auto_queue.iter())
            .chain(self.view.db.requests.iter().map(|request| &request.id))
            .chain(self.online.iter().map(|task| &task.id))
            .chain(self.lookahead.iter().map(|task| &task.id))
            .cloned()
            .collect();
        let recordings = blocked
            .iter()
            .filter_map(|id| self.view.db.recording_key(id).map(str::to_owned))
            .collect();
        DiscoverySelection {
            catalog: Arc::clone(&self.view.db),
            blocked,
            recordings,
            performers: BTreeMap::new(),
        }
    }

    fn selection_history(&self) -> VecDeque<String> {
        let mut history = self.history.clone();
        if let Some(current) = &self.view.current {
            history.retain(|id| id != current);
            history.push_front(current.clone());
        }
        history
    }

    fn automatic_repeat_blocked(&self, song: &Track) -> bool {
        let (rule, scene) = self.selection_music();
        self.view.db.automatic_repeat_blocked(
            song,
            rule,
            scene,
            &self.selection_history(),
            &self.unavailable,
        )
    }

    fn next_discovery_query(&mut self) -> String {
        let (rule, situation) = self.selection_music();
        let scene = self
            .related_anchor()
            .map(related_query)
            .unwrap_or_else(|| discovery_query(situation, rule).to_owned());
        let db = &self.view.db;
        let categories = &db.music_categories;
        let round = self.discovery_category;
        self.discovery_category = self.discovery_category.wrapping_add(1);
        // The reviewed streaming catalog keeps its own searches.
        if !db.stream_safe && (self.related_anchor().is_none() || round % 2 == 1) {
            let category = if db.youtube_game_music_only {
                MusicCategory::GameSoundtracks
            } else if db.surprise_me || categories.is_empty() {
                self.related_anchor()
                    .and_then(|song| db.related_category(song))
                    .unwrap_or_else(|| fitting_category(rule, round))
            } else {
                *categories.iter().nth(round % categories.len()).unwrap()
            };
            let turn = round / categories.len().max(1);
            let voices = Voices {
                choice: &db.language,
                familiar: db.familiar_languages(),
            };
            let seed = db.discovery_seed(round);
            if let Some(query) = known_music_query(category, rule, situation, &voices, turn, seed) {
                return query;
            }
        }
        let query = if self.view.db.surprise_me || categories.is_empty() {
            let form = [
                "song",
                "official audio",
                "new releases",
                "album track",
                "single",
                "music video",
            ][round % 6];
            bounded_query(&format!("{form} {scene}"))
        } else {
            let category = categories.iter().nth(round % categories.len()).unwrap();
            let variant = ((round / categories.len()) % 6) as u8;
            category_search(*category, rule.energy, &scene, variant)
        };
        crate::music_policy::discovery_query(
            &query,
            self.view.db.stream_safe,
            self.view.db.youtube_game_music_only,
        )
    }

    fn discovery_queries(&mut self, starting: bool) -> Vec<String> {
        let next_round = self.discovery_category.wrapping_add(1);
        let searches = if starting {
            1
        } else {
            DISCOVERY_BATCH_SEARCHES
        };
        let queries = (0..searches).map(|_| self.next_discovery_query()).collect();
        self.discovery_category = next_round;
        queries
    }

    fn begin_discovery(&mut self, start_fade: Option<f32>) -> bool {
        if !self.retries.can_attempt(Instant::now()) {
            return false;
        }
        if !self.can_discover() || (start_fade.is_none() && !self.view.db.auto_queue) {
            return false;
        }
        if let Some(pending) = &mut self.discovery {
            if start_fade.is_some() {
                if pending.start_fade.is_none() {
                    self.startup_searches = MAX_START_SEARCHES;
                }
                pending.start_fade = start_fade;
            }
            return true;
        }
        let starting = start_fade.is_some();
        let now = Instant::now();
        if !self.discovery_is_due(starting, now) {
            return false;
        }
        let queries = self.discovery_queries(starting);
        let (send, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let selection = self.discovery_selection();
        let round = std::cell::Cell::new(self.discovery_category);
        if thread::Builder::new()
            .name("bardwidth-discovery".into())
            .spawn(move || {
                let _ = send.send(discover_fresh_music(
                    &queries,
                    &worker_cancel,
                    selection,
                    |query, cancel, eligible| {
                        // Full songs first. Every third search looks for shorter themes.
                        let length = if round.replace(round.get().wrapping_add(1)) % 3 == 2 {
                            youtube_playlist::SongLength::Short
                        } else {
                            youtube_playlist::SongLength::Full
                        };
                        youtube_playlist::search_for_music_matching(query, length, cancel, eligible)
                    },
                ));
            })
            .is_err()
        {
            return false;
        }
        self.last_discovery = Some(now);
        if starting {
            self.startup_searches += 1;
        }
        self.discovery = Some(Discovery {
            result,
            cancel,
            start_fade,
            automatic: start_fade.is_none(),
        });
        self.discovery_music = Some(self.selection_music());
        self.view.discovering = true;
        true
    }

    fn collect_discovery(&mut self) {
        let Some(pending) = &self.discovery else {
            return;
        };
        let start_fade = pending.start_fade;
        let automatic = pending.automatic;
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Music discovery stopped.".into()),
        };
        self.cancel_discovery();
        match result {
            Ok(tracks) => {
                let selection = self.discovery_selection();
                let tracks = tracks
                    .into_iter()
                    .filter(|track| selection.accepts(track))
                    .collect();
                self.add_discovered(tracks);
                self.reselect = true;
                self.refill_auto_queue();
            }
            Err(error) if start_fade.is_some() => {
                let failure = crate::playback_retry::transport_failure(&error);
                self.retries.failed("discovery", &failure, Instant::now());
                if failure.recoverable() {
                    self.retry_intent = Some((
                        None,
                        TrackStart {
                            fade: start_fade.unwrap_or_default(),
                            automatic,
                            ..TrackStart::default()
                        },
                    ));
                }
                self.view.playback_error = error.clone();
                self.view.message = error;
                if failure.recoverable() {
                    self.stop_playback();
                    return;
                }
            }
            Err(_) => {}
        }
        if let Some(fade) = start_fade
            && self.pick().is_none()
            && !self.view.paused
            && !self.view.away_paused
            && self.begin_discovery(Some(fade))
        {
            if let Some(pending) = &mut self.discovery {
                pending.automatic = automatic;
            }
            self.view.playback_error.clear();
            self.view.message.clear();
            return;
        }
        if let Some(fade) = start_fade
            && !self.view.paused
            && !self.view.away_paused
        {
            self.advance_with_origin(fade, automatic);
        }
    }
    fn cancel_online(&mut self) {
        self.lookahead = None;
        self.clear_online_start();
    }

    fn cancel_local_start(&mut self) {
        self.local_preparation = None;
        self.local_prepared = None;
        self.view.preparing_local = None;
        self.view.pending_playback = self.pending_start.is_some()
            || self
                .online
                .as_ref()
                .is_some_and(|task| task.start.is_some());
    }

    fn clear_online_start(&mut self) {
        self.online = None;
        self.view.loading = None;
        self.view.youtube_setup = false;
        self.view.pending_playback =
            self.pending_start.is_some() || self.local_preparation.is_some();
    }

    fn stop(&mut self) {
        self.playlist_start_allowed = false;
        self.retry_intent = None;
        self.view.retry_message.clear();
        self.stop_playback();
    }

    fn stop_playback(&mut self) {
        self.view.adaptive_response = AdaptiveStatus::Idle;
        self.track_context = None;
        self.music_continuity = adaptive_music::Continuity::default();
        self.continuity_window = None;
        self.transition_attempt_at = None;
        self.local_preparation = None;
        self.local_prepared = None;
        self.view.preparing_local = None;
        self.remember_playback();
        self.cancel_online();
        self.cancel_discovery();
        self.audio = None;
        self.pending_start = None;
        self.view.pending_playback = false;
        self.output_missing = false;
        self.last_output_retry = None;
        self.view.current = None;
        self.view.current_selection_reason.clear();
        self.view.stream_credit.clear();
        self.pending_selection_reason = None;
        self.view.elapsed = 0.;
        self.view.length = 0.;
        self.view.paused = false;
        self.view.away_paused = false;
        self.view.seekable = false;
        self.resume_seek = None;
    }

    fn output(&mut self) -> Result<&mut Player, String> {
        if self.audio.is_none() {
            if self.output_missing
                && self
                    .last_output_retry
                    .is_some_and(|last| last.elapsed() < Duration::from_secs(2))
            {
                return Err(self.view.audio_device_error.clone());
            }
            self.last_output_retry = Some(Instant::now());
            let preferred = self.view.db.output_device.as_deref();
            match Player::new_for_output(preferred) {
                Ok(player) => {
                    if preferred.is_some()
                        && preferred != Some(player.output_identity().id.as_str())
                    {
                        Arc::make_mut(&mut self.view.db).output_device =
                            Some(player.output_identity().id.clone());
                        self.save_after = Some(Instant::now() + Duration::from_millis(350));
                    }
                    self.audio = Some(player);
                    self.view.audio_device_error.clear();
                    self.output_missing = false;
                }
                Err(error)
                    if preferred.is_some() && self.view.db.playback.allow_default_fallback =>
                {
                    match Player::new_for_output(None) {
                        Ok(player) => {
                            self.audio = Some(player);
                            self.output_missing = false;
                            self.view.audio_device_error =
                                format!("Using your allowed System default fallback. {error}");
                        }
                        Err(fallback) => {
                            self.output_missing = true;
                            self.view.audio_device_error = fallback.clone();
                            return Err(fallback);
                        }
                    }
                }
                Err(error) => {
                    self.output_missing = true;
                    self.view.audio_device_error = error.clone();
                    return Err(error);
                }
            }
        }
        let player = self.audio.as_mut().unwrap();
        self.view
            .output_device_name
            .clone_from(&player.output_identity().name);
        player.set_volume(self.view.db.volume);
        player.set_consistent_volume(self.view.db.playback.consistent_volume);
        player.set_duck_gain(self.view.playback_response.gain, FOCUS_FADE_SECONDS);
        player.set_interruption_paused(self.view.playback_response.paused(), 0.0);
        Ok(player)
    }

    fn refresh_playback_response(&mut self) {
        self.read_system_context();
        self.apply_playback_response();
    }

    fn read_system_context(&mut self) {
        let snapshot = self.system_watcher.poll();
        if (snapshot.locked == Some(true) && self.system_snapshot.locked != Some(true))
            || snapshot.resume_generation > self.system_snapshot.resume_generation
        {
            self.scene_tracker = Tracker::default();
            self.combat_tracker.reset();
            self.text_reader.reset();
            self.level_since = Instant::now();
        }
        self.system_snapshot = snapshot;
    }

    fn apply_playback_response(&mut self) {
        let engaged = self.view.current.is_some()
            || self.local_preparation.is_some()
            || self.retry_intent.is_some()
            || self.pending_start.is_some()
            || self
                .online
                .as_ref()
                .is_some_and(|task| task.start.is_some())
            || self
                .discovery
                .as_ref()
                .is_some_and(|task| task.start_fade.is_some());
        let decision = self.playback_controller.observe(
            Instant::now(),
            &self.view.db.playback,
            &self.system_snapshot,
            self.view
                .live_reading
                .active
                .then_some(self.view.live_reading.scene)
                .flatten(),
            self.output_missing,
            engaged,
        );
        self.view.playback_response = decision;
        if let Some(player) = &self.audio {
            player.set_duck_gain(decision.gain, FOCUS_FADE_SECONDS);
            player.set_interruption_paused(decision.paused(), FOCUS_FADE_SECONDS);
        }
        self.view
            .system_status
            .clone_from(&self.system_snapshot.status);
        self.view.pending_playback = self.pending_start.is_some()
            || self.local_preparation.is_some()
            || self
                .online
                .as_ref()
                .is_some_and(|task| task.start.is_some());
    }

    fn recover_output(&mut self) {
        self.promote_queued_starts();
        let health = self.audio.as_mut().map(Player::check_output);
        if let Some(health) = health {
            match health {
                OutputHealth::Ready => self.output_missing = false,
                OutputHealth::Failed { message } => {
                    self.output_missing = true;
                    self.view.audio_device_error = message;
                    self.apply_playback_response();
                    let player = self.audio.as_mut().unwrap();
                    // Keep the interruption gate closed while a new output is attached.
                    player.set_interruption_paused(true, 0.0);
                    if self
                        .last_output_retry
                        .is_none_or(|last| last.elapsed() >= Duration::from_secs(2))
                    {
                        self.last_output_retry = Some(Instant::now());
                        if player
                            .reconnect_output(self.view.db.playback.allow_default_fallback)
                            .is_ok()
                        {
                            self.output_missing = false;
                            self.view.audio_device_error.clear();
                            self.view
                                .output_device_name
                                .clone_from(&player.output_identity().name);
                        }
                    }
                }
            }
        }
        if self.audio.is_none()
            && self.output_missing
            && (self.pending_start.is_some()
                || self
                    .online
                    .as_ref()
                    .is_some_and(|task| task.start.is_some()))
        {
            let _ = self.output();
        }
        self.apply_playback_response();
        if !self.view.paused
            && !self.view.away_paused
            && !self.view.playback_response.paused()
            && let Some((song, start)) = self.pending_start.take()
        {
            if self.view.db.playable(&song.id).is_none()
                || (!start.requested && self.automatic_repeat_blocked(&song))
                || start
                    .scene
                    .is_some_and(|context| !self.scene_start_still_fits(context, &song))
            {
                self.trace_rejected_start(&song, start.scene, "pending output revalidation");
                self.pending_selection_reason = None;
                self.view.pending_playback = false;
                self.reselect = true;
                if !start.requested && start.scene.is_none() && self.view.current.is_none() {
                    self.advance_with_origin(start.fade, start.automatic);
                }
                return;
            }
            let requested = start.requested;
            if let Err(error) = self.start_track(&song, requested, start) {
                self.local_start_failed(song, start, error);
            }
        }
    }

    fn toggle_pending_pause(&mut self) {
        let resume =
            self.view.paused || self.view.away_paused || self.view.playback_response.paused();
        self.view.paused = !resume;
        if resume {
            self.view.away_paused = false;
            self.acknowledge_play();
        }
    }

    fn acknowledge_play(&mut self) {
        self.playback_controller.request_play();
        self.refresh_playback_response();
    }

    fn audio_attribution(&self) -> (Option<u32>, bool) {
        if !self.view.db.adaptive {
            return (None, true);
        }
        (
            self.sensor.context_process_id(),
            self.scene_window.is_some() && !self.is_desktop_context(self.sensor.desktop_context()),
        )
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
                self.output_missing = false;
                self.last_output_retry = None;
                Arc::make_mut(&mut self.view.db).output_device = device;
                self.save_after = Some(Instant::now() + Duration::from_millis(350));
                self.acknowledge_play();
            }
            Err(error) => self.view.audio_device_error = error,
        }
    }

    fn start_track(
        &mut self,
        song: &Track,
        requested: bool,
        mut start: TrackStart,
    ) -> Result<(), String> {
        start.requested = requested;
        self.pending_start = None;
        self.view.pending_playback = false;
        if self.selection_origin.is_some()
            || self
                .pending_selection_reason
                .as_ref()
                .is_none_or(|(id, _)| id != &song.id)
        {
            self.pending_selection_reason =
                Some((song.id.clone(), self.selection_explanation(song)));
        }
        if song.video_id().is_some() {
            self.local_preparation = None;
            self.local_prepared = None;
            self.view.preparing_local = None;
            return self.fetch_online(song, Some(start));
        }
        if self
            .online
            .as_ref()
            .is_some_and(|task| task.start.is_some())
        {
            self.clear_online_start();
        }
        if self.local_prepared.as_deref() != Some(&song.id) && !self.ahead.is_ready(&song.id) {
            return self.prepare_local(song, start);
        }
        let level = self.view.db.track_level(&song.id);
        if self.view.db.verbose_logging {
            self.diagnostic_previous_age = Some(
                self.audio
                    .as_ref()
                    .map_or(self.view.elapsed, |player| player.position().as_secs_f32()),
            );
        }
        let entry = Entry {
            fade: start.fade,
            start: self.opening(song, start),
        };
        let output = self.output();
        match output {
            Ok(player) => {
                player.set_track_level(level);
                player.play(&song.path, entry)?;
            }
            Err(_) => {
                self.pending_start = Some((song.clone(), start));
                self.view.pending_playback = true;
                self.apply_playback_response();
                return Ok(());
            }
        }
        self.pending_start = None;
        self.local_prepared = None;
        self.track_started(song, start);
        Ok(())
    }

    fn prepare_local(&mut self, song: &Track, start: TrackStart) -> Result<(), String> {
        if let Some(task) = &mut self.local_preparation
            && task.id == song.id
        {
            task.start = start;
            return Ok(());
        }
        self.local_preparation = None;
        self.local_prepared = None;
        if let Some(reading) = self.ahead.hand_over(&song.id, start) {
            self.local_preparation = Some(reading);
            self.view.preparing_local = Some(song.title.clone());
            self.view.pending_playback = true;
            return Ok(());
        }
        let path = song.path.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, result) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("bardwidth-audio-analysis".into())
            .spawn(move || {
                let _ = sender.send(crate::audio_analysis::local(&path, &worker_cancel));
            })
            .map_err(|_| "Could not prepare the selected audio file.".to_owned())?;
        self.local_preparation = Some(LocalPreparation {
            id: song.id.clone(),
            start,
            result,
            cancel,
        });
        self.view.preparing_local = Some(song.title.clone());
        self.view.pending_playback = true;
        Ok(())
    }

    fn collect_local(&mut self) {
        self.promote_queued_starts();
        let Some(task) = &self.local_preparation else {
            return;
        };
        let result = match task.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("Could not prepare the selected audio file.".to_owned())
            }
        };
        let task = self.local_preparation.take().unwrap();
        self.view.preparing_local = None;
        let Some(song) = self.view.db.playable(&task.id).cloned() else {
            self.view.pending_playback = false;
            return;
        };
        if task
            .start
            .scene
            .is_some_and(|scene| !self.scene_start_still_fits(scene, &song))
        {
            self.trace_rejected_start(&song, task.start.scene, "local preparation revalidation");
            self.view.pending_playback = false;
            return;
        }
        let analysis = match result {
            Ok(analysis) => analysis,
            Err(error) => {
                self.local_start_failed(song, task.start, error);
                return;
            }
        };
        if analysis.level.frames > 0 {
            self.ahead.mark_ready(&song.id);
        }
        Arc::make_mut(&mut self.view.db).record_analysis(&song.id, analysis);
        if task
            .start
            .scene
            .is_some_and(|context| !self.scene_start_still_fits(context, &song))
        {
            self.trace_rejected_start(&song, task.start.scene, "local audio identity revalidation");
            self.view.pending_playback = false;
            self.reselect = true;
            return;
        }
        if !task.start.requested && self.automatic_repeat_blocked(&song) {
            self.trace_rejected_start(&song, task.start.scene, "local rotation revalidation");
            self.view.message = "Skipped another copy of a recently played recording.".into();
            self.view.pending_playback = false;
            if task.start.scene.is_none() {
                self.advance_with_origin(task.start.fade, task.start.automatic);
            } else {
                self.reselect = true;
                self.transition_attempt_at = None;
            }
            return;
        }
        self.local_prepared = Some(song.id.clone());
        if self.view.paused || self.view.away_paused || self.view.playback_response.paused() {
            self.pending_start = Some((song, task.start));
            return;
        }
        if let Err(error) = self.start_track(&song, task.start.requested, task.start) {
            self.local_start_failed(song, task.start, error);
        }
    }

    fn promote_queued_starts(&mut self) {
        let db = &self.view.db;
        let promote = |id: &str, start: &mut TrackStart| {
            if db.active_requests().any(|request| request.id == id) {
                start.requested = true;
                start.automatic = false;
                start.scene = None;
            }
        };
        if let Some(task) = &mut self.online
            && let Some(start) = &mut task.start
        {
            promote(&task.id, start);
        }
        if let Some(task) = &mut self.local_preparation {
            promote(&task.id, &mut task.start);
        }
        if let Some((song, start)) = &mut self.pending_start {
            promote(&song.id, start);
        }
    }

    fn cancel_stale_scene_starts(&mut self) {
        self.promote_queued_starts();
        let cancelled_start = self.local_preparation.as_ref().and_then(|task| {
            (!task.start.requested
                && task.start.scene.is_none()
                && !self.view.paused
                && !self.view.away_paused
                && !self.view.playback_response.paused()
                && self
                    .view
                    .db
                    .playable(&task.id)
                    .is_none_or(|song| self.automatic_repeat_blocked(song)))
            .then_some(task.start)
        });
        let stale_local = self.local_preparation.as_ref().is_some_and(|task| {
            task.start.scene.is_some_and(|context| {
                self.view
                    .db
                    .playable(&task.id)
                    .is_none_or(|song| !self.scene_start_still_fits(context, song))
            })
        });
        if stale_local || cancelled_start.is_some() {
            if self.view.db.verbose_logging
                && let Some((song, context)) = self.local_preparation.as_ref().and_then(|task| {
                    self.view
                        .db
                        .playable(&task.id)
                        .cloned()
                        .map(|song| (song, task.start.scene))
                })
            {
                self.trace_rejected_start(&song, context, "cancelled local preparation");
            }
            self.cancel_local_start();
            self.reselect = true;
        }
        if self.pending_start.as_ref().is_some_and(|(song, start)| {
            start
                .scene
                .is_some_and(|context| !self.scene_start_still_fits(context, song))
        }) {
            if self.view.db.verbose_logging
                && let Some((song, start)) = self.pending_start.clone()
            {
                self.trace_rejected_start(&song, start.scene, "cancelled pending output");
            }
            self.pending_start = None;
            self.reselect = true;
        }
        self.view.pending_playback = self.local_preparation.is_some()
            || self.pending_start.is_some()
            || self
                .online
                .as_ref()
                .is_some_and(|task| task.start.is_some());
        if let Some(start) = cancelled_start
            && self.view.current.is_none()
        {
            self.advance_with_origin(start.fade, start.automatic);
        }
    }

    fn local_start_failed(&mut self, mut song: Track, mut start: TrackStart, mut error: String) {
        loop {
            self.unavailable.insert(song.id.clone());
            self.local_prepared = None;
            self.view.playback_error = error.clone();
            self.view.message = format!("{} · {error}", song.title);
            self.view.pending_playback = false;
            self.reselect = true;
            if self.view.paused
                || self.view.away_paused
                || self.view.playback_response.paused()
                || start.scene.is_some()
            {
                return;
            }
            if self.view.current.is_none()
                && self
                    .resume_seek
                    .as_ref()
                    .is_some_and(|(id, _)| id == &song.id)
            {
                self.resume_seek = None;
                self.view.message.clear();
                self.start_new_from_context();
                return;
            }
            let Some((next, retry)) = self.next_start_after_failure(&song, start) else {
                return;
            };
            let requested = self
                .view
                .db
                .requests
                .iter()
                .any(|request| request.id == next.id);
            match self.start_track(&next, requested, retry) {
                Ok(()) => return,
                Err(next_error) => {
                    song = next;
                    start = retry;
                    error = next_error;
                }
            }
        }
    }

    fn fetch_online(&mut self, song: &Track, start: Option<TrackStart>) -> Result<(), String> {
        self.view.pending_playback = start.is_some();
        if let Some(preparing) = self.online.as_mut().filter(|item| item.id == song.id) {
            if start.is_some() {
                preparing.start = start;
                if matches!(&preparing.state, OnlineState::Fetching(_)) {
                    self.view.loading = Some(song.title.clone());
                    self.view.youtube_setup = youtube_runtime::setup_needed();
                }
                self.collect_online();
            }
            return Ok(());
        }
        if self
            .lookahead
            .as_ref()
            .is_some_and(|item| item.id == song.id)
        {
            let previous = std::mem::replace(&mut self.online, self.lookahead.take());
            self.lookahead = previous.filter(|item| item.start.is_none());
            self.online.as_mut().unwrap().start = start;
        } else {
            if !self.retries.can_attempt(Instant::now()) {
                if let Some(start) = start {
                    self.retry_intent = Some((start.requested.then(|| song.id.clone()), start));
                }
                return Ok(());
            }
            self.clear_online_start();
            self.online = Some(Self::online_task(song, start)?);
        }
        self.view.loading = start.map(|_| song.title.clone());
        self.view.youtube_setup = start.is_some() && youtube_runtime::setup_needed();
        if start.is_some() {
            self.collect_online();
        }
        Ok(())
    }

    fn online_task(song: &Track, start: Option<TrackStart>) -> Result<Online, String> {
        let id = song.video_id().ok_or("Invalid video ID.")?;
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
        Ok(Online {
            id: song.id.clone(),
            state: OnlineState::Fetching(state),
            cancel,
            start,
        })
    }

    fn prefetch_candidate(&self) -> Option<&Track> {
        if !self.running() || self.view.elapsed < PREFETCH_AFTER_SECONDS {
            return None;
        }
        self.pick().filter(|song| song.video_id().is_some())
    }

    /// The song for the opposite kind of moment, so a change does not have to wait for it.
    fn prefetch_response_candidate(&self) -> Option<&Track> {
        if !self.view.db.adaptive
            || !self.view.db.auto_queue
            || self.view.db.auto_queue_mode != AutoQueueMode::Context
        {
            return None;
        }
        let scene = if self.music_scene.is_some_and(|scene| {
            adaptive_music::is_match_staging(scene) || scene == Situation::Menu
        }) {
            self.scene_genre.fallback(1)
        } else if self.view.energy < 2 {
            Situation::Combat
        } else {
            Situation::Exploration
        };
        let rule = self.scene_music_rule(Detection {
            situation: scene,
            evidence: Evidence::GameData,
        });
        self.pick_for_change(rule, Some(scene))
    }

    fn prefetch_next(&mut self) {
        if !self.retries.can_attempt(Instant::now()) {
            return;
        }
        if self
            .online
            .as_ref()
            .is_some_and(|item| item.start.is_some())
        {
            return;
        }
        if !self.running() || self.view.elapsed < PREFETCH_AFTER_SECONDS {
            return;
        }
        let mut seen = BTreeSet::new();
        let candidates: Vec<_> = self
            .prefetch_candidate()
            .into_iter()
            .chain(
                self.view
                    .db
                    .active_requests()
                    .filter(|item| item.next)
                    .filter_map(|item| self.view.db.playable(&item.id)),
            )
            .chain(self.prefetch_response_candidate())
            .chain(
                self.view
                    .auto_queue
                    .iter()
                    .filter_map(|id| self.view.db.playable(id)),
            )
            .chain(
                self.view
                    .db
                    .active_requests()
                    .filter(|item| !item.next)
                    .filter_map(|item| self.view.db.playable(&item.id)),
            )
            .filter(|song| song.video_id().is_some() && !self.unavailable.contains(&song.id))
            .filter(|song| {
                self.view
                    .db
                    .recording_key(&song.id)
                    .is_some_and(|key| seen.insert(key))
            })
            .take(PREFETCH_TRACKS)
            .cloned()
            .collect();
        let seek_better_fit = self.should_seek_better_fit(self.pick())
            || self.should_expand_fresh_pool(Instant::now());
        let mut existing = [self.online.take(), self.lookahead.take()];
        let mut planned = Vec::with_capacity(PREFETCH_TRACKS);
        for candidate in candidates {
            let prepared = existing
                .iter_mut()
                .find(|task| task.as_ref().is_some_and(|task| task.id == candidate.id))
                .and_then(Option::take);
            let task = match prepared
                .map(Ok)
                .unwrap_or_else(|| Self::online_task(&candidate, None))
            {
                Ok(task) => Some(task),
                Err(error) => {
                    self.unavailable.insert(candidate.id);
                    self.view.message = error;
                    self.reselect = true;
                    None
                }
            };
            planned.push(task);
        }
        let mut planned = planned.into_iter();
        self.online = planned.next().flatten();
        self.lookahead = planned.next().flatten();
        if seek_better_fit {
            self.begin_discovery(None);
        }
    }

    fn record_online_failure(
        &mut self,
        song: &Track,
        error: Failure,
        start: Option<TrackStart>,
    ) -> Option<(Track, TrackStart)> {
        if error.kind == FailureKind::Cancelled {
            return None;
        }
        self.unavailable.insert(song.id.clone());
        self.retries.failed(&song.id, &error, Instant::now());
        if error.recoverable()
            && let Some(start) = start
        {
            // New automatic attempts use the current situation, never a stale scene transition.
            if start.scene.is_none() {
                self.retry_intent = Some((start.requested.then(|| song.id.clone()), start));
            }
        }
        if self.view.current.is_none() && start.is_some() {
            self.view.playback_error = error.message.clone();
        }
        self.view.message = format!("{} · {error}", song.title);
        self.clear_online_start();
        self.reselect = true;

        self.next_start_after_failure(song, start?)
    }

    fn next_start_after_failure(
        &self,
        song: &Track,
        mut start: TrackStart,
    ) -> Option<(Track, TrackStart)> {
        // A contextual Play request can try another result without leaving the player idle.
        if start.startup_retries == 0
            || self.view.current.is_some()
            || self.view.paused
            || self.view.away_paused
        {
            return None;
        }
        start.startup_retries -= 1;
        let ordered = self
            .view
            .db
            .requests
            .iter()
            .any(|item| item.next && item.id == song.id);
        let next = if ordered {
            self.view
                .db
                .active_requests()
                .find(|item| item.next && !self.unavailable.contains(&item.id))
                .and_then(|request| self.view.db.playable(&request.id))
        } else {
            self.pick()
        };
        next.cloned().map(|song| (song, start))
    }

    fn retry_pending(&mut self, now: Instant) {
        let suspended = self.retry_intent.is_some()
            && (self.view.paused
                || self.view.away_paused
                || self.view.playback_response.paused()
                || self.discovery.is_some()
                || self.pending_start.is_some()
                || self.local_preparation.is_some()
                || self
                    .online
                    .as_ref()
                    .is_some_and(|task| task.start.is_some()));
        let due = if suspended {
            Vec::new()
        } else {
            self.retries.release_due(now)
        };
        for id in &due {
            self.unavailable.remove(id);
        }
        if !due.is_empty() {
            self.reselect = true;
        }
        self.view.retry_message = if self.retry_intent.is_some() {
            if self.view.paused {
                "Retry paused. Press Play to continue.".into()
            } else if let Some(next) = self.retries.next_due() {
                format!(
                    "Connection interrupted. Retrying in {} seconds.",
                    next.saturating_duration_since(now)
                        .as_secs()
                        .saturating_add(1)
                )
            } else {
                "Waiting to retry online playback.".into()
            }
        } else {
            String::new()
        };
        if self.retry_intent.is_none()
            || self.view.paused
            || self.view.away_paused
            || self.view.playback_response.paused()
            || self
                .online
                .as_ref()
                .is_some_and(|task| task.start.is_some())
            || self.discovery.is_some()
            || self.pending_start.is_some()
            || !self.retries.can_attempt(now)
        {
            return;
        }
        if self.view.current.is_some() && self.audio.as_ref().is_some_and(|player| !player.ended())
        {
            return;
        }
        let Some((id, start)) = self.retry_intent.clone() else {
            return;
        };
        if let Some(id) = id {
            if self.unavailable.contains(&id) {
                return;
            }
            let Some(song) = self.view.db.playable(&id).cloned() else {
                self.retry_intent = None;
                return;
            };
            self.retry_intent = None;
            self.view.playback_error.clear();
            if let Err(error) = self.start_track(&song, true, start) {
                self.record_online_failure(&song, error.into(), Some(start));
            }
        } else if !due.is_empty() {
            self.retry_intent = None;
            self.last_discovery = None;
            self.startup_searches = 0;
            self.view.playback_error.clear();
            self.view.message.clear();
            self.refill_auto_queue();
            self.advance_with_origin(start.fade, start.automatic);
        }
    }

    fn collect_lookahead(&mut self) {
        let Some(task) = self.lookahead.as_mut() else {
            return;
        };
        if self.view.db.playable(&task.id).is_none() {
            self.lookahead = None;
            return;
        }
        let result = match &task.state {
            OnlineState::Fetching(receiver) => match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err("The stream helper stopped.".into())),
                Err(TryRecvError::Empty) => None,
            },
            OnlineState::Ready(_) => None,
        };
        match result {
            Some(Ok(clip)) => {
                let db = Arc::make_mut(&mut self.view.db);
                db.record_analysis(&task.id, clip.analysis.clone());
                db.record_details(&task.id, &clip.details);
                let db = &self.view.db;
                let current_copy =
                    self.view.current.as_ref().is_some_and(|current| {
                        db.recording_key(current) == db.recording_key(&task.id)
                    });
                let requested = db.requests.iter().any(|request| request.id == task.id);
                let unwanted = !requested
                    && db
                        .find(&task.id)
                        .is_none_or(|song| db.automatic_exclusion(song).is_some());
                if current_copy || unwanted {
                    self.lookahead = None;
                    self.reselect = true;
                } else {
                    task.state = OnlineState::Ready(Some(clip));
                }
            }
            Some(Err(error)) => {
                self.retries.failed(&task.id, &error, Instant::now());
                self.unavailable.insert(task.id.clone());
                self.lookahead = None;
                self.reselect = true;
            }
            None => {}
        }
    }

    fn collect_online(&mut self) {
        self.promote_queued_starts();
        let Some(online) = self.online.as_ref() else {
            return;
        };
        let Some(song) = self.view.db.playable(&online.id).cloned() else {
            self.clear_online_start();
            return;
        };
        if let Some(start) = online.start.filter(|start| !start.requested)
            && self.automatic_repeat_blocked(&song)
        {
            // Keep the pending intent through a pause, then choose for the current scene.
            if self.view.paused || self.view.away_paused || self.view.playback_response.paused() {
                return;
            }
            self.trace_rejected_start(&song, start.scene, "online rotation revalidation");
            self.clear_online_start();
            self.reselect = true;
            if start.scene.is_none() && self.view.current.is_none() {
                self.advance_with_origin(start.fade, start.automatic);
            }
            return;
        }
        if let Some(context) = online.start.and_then(|start| start.scene)
            && !self.scene_start_still_fits(context, &song)
        {
            self.trace_rejected_start(&song, Some(context), "online preparation revalidation");
            self.clear_online_start();
            return;
        }
        let online = self.online.as_ref().unwrap();
        let result = match &online.state {
            OnlineState::Fetching(receiver) => match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err(Failure::new(
                    FailureKind::Temporary,
                    "The stream helper stopped.",
                ))),
                Err(TryRecvError::Empty) => None,
            },
            OnlineState::Ready(_) => None,
        };
        if let Some(result) = result {
            self.view.loading = None;
            self.view.youtube_setup = false;
            match result {
                Ok(clip) => {
                    let start = online.start;
                    let db = Arc::make_mut(&mut self.view.db);
                    db.record_analysis(&song.id, clip.analysis.clone());
                    db.record_details(&song.id, &clip.details);
                    let song = self
                        .view
                        .db
                        .find(&song.id)
                        .cloned()
                        .unwrap_or_else(|| song.clone());
                    if start
                        .and_then(|start| start.scene)
                        .is_some_and(|context| !self.scene_start_still_fits(context, &song))
                    {
                        self.trace_rejected_start(
                            &song,
                            start.and_then(|start| start.scene),
                            "online audio identity revalidation",
                        );
                        self.clear_online_start();
                        self.reselect = true;
                        return;
                    }
                    let blocked = if let Some(start) = start {
                        !start.requested && self.automatic_repeat_blocked(&song)
                    } else {
                        let requested = self
                            .view
                            .db
                            .requests
                            .iter()
                            .any(|request| request.id == song.id);
                        (!requested && self.view.db.automatic_exclusion(&song).is_some())
                            || self.view.current.as_ref().is_some_and(|current| {
                                self.view.db.recording_key(current)
                                    == self.view.db.recording_key(&song.id)
                            })
                    };
                    if blocked {
                        self.trace_rejected_start(
                            &song,
                            start.and_then(|start| start.scene),
                            "online decoded recording revalidation",
                        );
                        self.clear_online_start();
                        self.reselect = true;
                        self.view.message = self.view.db.automatic_exclusion(&song).map_or_else(
                            || "Skipped another copy of a recently played recording.".into(),
                            |reason| reason.message(),
                        );
                        if let Some(start) = start.filter(|start| start.scene.is_none()) {
                            self.advance_with_origin(start.fade, start.automatic);
                        }
                        return;
                    }
                    self.online.as_mut().unwrap().state = OnlineState::Ready(Some(clip));
                }
                Err(error) => {
                    let resuming = self
                        .resume_seek
                        .as_ref()
                        .is_some_and(|(id, _)| id == &song.id);
                    let start = online.start;
                    let mut next = self.record_online_failure(&song, error, start);
                    while let Some((queued, start)) = next {
                        let requested = self
                            .view
                            .db
                            .requests
                            .iter()
                            .any(|request| request.id == queued.id);
                        next = match self.start_track(&queued, requested, start) {
                            Ok(()) => return,
                            Err(error) => {
                                self.record_online_failure(&queued, error.into(), Some(start))
                            }
                        };
                    }
                    if resuming && self.view.current.is_none() {
                        self.resume_seek = None;
                        self.view.message.clear();
                        self.start_new_from_context();
                    }
                    return;
                }
            }
        }
        let online = self.online.as_ref().unwrap();
        let start = online.start.filter(|_| {
            !self.view.away_paused
                && !self.view.paused
                && !self.view.playback_response.paused()
                && matches!(&online.state, OnlineState::Ready(Some(_)))
        });
        if let Some(start) = start {
            let analysis = match &self.online.as_ref().unwrap().state {
                OnlineState::Ready(Some(clip)) => Some(clip.analysis.clone()),
                _ => None,
            };
            if let Some(analysis) = analysis {
                Arc::make_mut(&mut self.view.db).record_analysis(&song.id, analysis);
            }
            if start
                .scene
                .is_some_and(|context| !self.scene_start_still_fits(context, &song))
            {
                self.trace_rejected_start(&song, start.scene, "ready online identity revalidation");
                self.clear_online_start();
                self.reselect = true;
                return;
            }
            if !start.requested && self.automatic_repeat_blocked(&song) {
                self.trace_rejected_start(&song, start.scene, "ready online rotation revalidation");
                self.clear_online_start();
                self.reselect = true;
                self.view.message = "Skipped another copy of a recently played recording.".into();
                if start.scene.is_none() {
                    self.advance_with_origin(start.fade, start.automatic);
                }
                return;
            }
            if self.output().is_err() {
                self.apply_playback_response();
                return;
            }
            let OnlineState::Ready(clip) = &mut self.online.as_mut().unwrap().state else {
                return;
            };
            let Some(clip) = clip.take() else { return };
            self.clear_online_start();
            if self.view.db.verbose_logging {
                self.diagnostic_previous_age = Some(
                    self.audio
                        .as_ref()
                        .map_or(self.view.elapsed, |player| player.position().as_secs_f32()),
                );
            }
            let entry = Entry {
                fade: start.fade,
                start: self.opening(&song, start),
            };
            match self.output().and_then(|player| {
                player.set_track_level(Some(clip.analysis.level));
                player.play_clip(audio_key(&song), clip, entry)
            }) {
                Ok(()) => self.track_started(&song, start),
                Err(error) => {
                    if self.view.current.is_none() {
                        self.view.playback_error = error.clone();
                    }
                    self.unavailable.insert(song.id.clone());
                    self.view.message = format!("{} · {error}", song.title);
                    self.reselect = true;
                }
            }
        }
    }

    fn track_started(&mut self, song: &Track, start: TrackStart) {
        let diagnostic_start = self.view.db.verbose_logging.then(|| {
            self.diagnostics
                .configure_verbose(&self.view, Instant::now());
            use crate::diagnostics::StartOrigin;
            crate::diagnostics::StartDetail {
                previous: self.view.current.clone(),
                previous_age_s: self
                    .diagnostic_previous_age
                    .take()
                    .unwrap_or(self.view.elapsed),
                origin: if self
                    .resume_seek
                    .as_ref()
                    .is_some_and(|(id, _)| id == &song.id)
                {
                    StartOrigin::Resume
                } else if start.requested {
                    StartOrigin::Requested
                } else if start.scene.is_some() {
                    StartOrigin::SceneTransition
                } else if start.automatic {
                    StartOrigin::AutomaticQueue
                } else {
                    StartOrigin::PlaybackStart
                },
                fade_s: start.fade,
            }
        });
        self.view.tracks_started = self.view.tracks_started.saturating_add(1);
        self.track_context = self.scene_transition();
        self.music_continuity
            .track_started(self.track_context.and_then(|context| context.situation));
        if let Some(context) = self.track_context {
            self.continuity_window = Some(context.window);
        }
        if start.scene.is_some() {
            self.view.automatic_transitions = self.view.automatic_transitions.saturating_add(1);
            self.view.adaptive_response = AdaptiveStatus::Switching;
        }
        if self
            .track_context
            .is_some_and(|context| context.situation.is_some_and(adaptive_music::is_gameplay))
        {
            self.match_staging_seen = None;
        }
        self.retries.succeeded(&song.id);
        self.retry_intent = None;
        self.view.retry_message.clear();
        self.startup_searches = 0;
        self.view.playback_error.clear();
        self.view.current_selection_reason = self
            .pending_selection_reason
            .take()
            .filter(|(id, _)| id == &song.id)
            .map_or_else(|| self.selection_explanation(song), |(_, reason)| reason);
        self.view.stream_credit = crate::music_policy::stream_credit(song).unwrap_or_default();
        self.history.retain(|k| k != &song.id);
        self.history.push_front(song.id.clone());
        self.history.truncate(12);
        self.trail.started(&song.id);
        self.view.current = Some(song.id.clone());
        self.view.pending_playback = false;
        self.view.can_replay_recent = false;
        self.view.paused = false;
        self.view.away_paused = false;
        self.view.elapsed = 0.;
        self.view.softness = 0.;
        self.view.length = self
            .audio
            .as_ref()
            .and_then(Player::duration)
            .map_or(song.duration_secs, |duration| duration.as_secs_f32());
        self.view.seekable = self.audio.as_ref().is_some_and(Player::seekable);
        self.requested = start.requested;
        Arc::make_mut(&mut self.view.db).played(&song.id);
        if let Some(detail) = diagnostic_start {
            self.diagnostics
                .track_started(&self.view, detail, Instant::now());
        }
        if let Some((id, position)) = self.resume_seek.take()
            && id == song.id
            && self.view.seekable
            && adaptive_music::worth_resuming(position, self.view.length)
            && let Some(player) = &mut self.audio
            && player.seek(Duration::from_secs_f32(position)).is_ok()
        {
            self.view.elapsed = position;
        }
        self.remember_playback();
        self.refill_auto_queue();
        self.changed();
        self.level_since = Instant::now();
        self.reselect = true;
    }
    fn advance(&mut self, fade: f32) {
        self.advance_with_origin(fade, false);
    }

    fn advance_with_origin(&mut self, fade: f32, automatic: bool) {
        let was_idle = self.view.current.is_none();
        // Quarantine unreadable files for this session, including failed requests.
        while let Some(song) = self.pick().cloned() {
            let request = self.view.db.requests.iter().find(|r| r.id == song.id);
            let startup_retries = if self.view.current.is_none() {
                MAX_START_RETRIES
            } else {
                0
            };
            let start = TrackStart {
                requested: false,
                fade,
                startup_retries,
                scene: None,
                automatic: automatic && request.is_none(),
            };
            match self.start_track(&song, request.is_some(), start) {
                Ok(()) => return,
                Err(error) => {
                    if self.view.current.is_none() {
                        self.view.playback_error = error.clone();
                    }
                    self.view.message = format!("{} · {error}", song.title);
                    if self.audio.is_none() {
                        break;
                    }
                    self.unavailable.insert(song.id);
                }
            }
        }
        if (self.view.current.is_none() || self.view.db.auto_queue)
            && self.view.playback_error.is_empty()
            && self.begin_discovery(Some(fade))
        {
            self.view.message.clear();
            if let Some(pending) = &mut self.discovery {
                pending.automatic = automatic;
            }
            return;
        }
        self.stop_playback();
        self.reselect = true;
        if self.view.playback_error.is_empty() && (self.view.db.auto_queue || was_idle) {
            let eligible: Vec<_> = self
                .view
                .db
                .visible
                .iter()
                .map(|&index| &self.view.db.songs[index])
                .filter(|song| {
                    self.view.db.automatic_eligible(song) && !self.unavailable.contains(&song.id)
                })
                .collect();
            let all_recent = !eligible.is_empty()
                && eligible
                    .iter()
                    .all(|song| self.view.db.recently_played(song));
            self.view.message = if all_recent {
                "All available songs were recently played. Choose a song to replay or add more music.".into()
            } else {
                self.view.db.empty_filter_message()
            };
        }
        if self.view.current.is_none() && !self.view.message.is_empty() {
            self.view.playback_error = self.view.message.clone();
        }
    }
    fn apply_filters(&mut self) {
        self.startup_searches = 0;
        if !self.can_discover() {
            self.cancel_discovery();
        }
        Arc::make_mut(&mut self.view.db).refresh();
        if self
            .pending_start
            .as_ref()
            .is_some_and(|(song, _)| self.view.db.playable(&song.id).is_none())
        {
            self.pending_start = None;
            self.view.pending_playback = false;
        }
        self.seed_reviewed_music();
        if self
            .lookahead
            .as_ref()
            .is_some_and(|task| self.view.db.playable(&task.id).is_none())
        {
            self.lookahead = None;
        }
        if self
            .online
            .as_ref()
            .is_some_and(|task| self.view.db.playable(&task.id).is_none())
        {
            self.clear_online_start();
        }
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
        self.set_scene_music(None, rule);
    }

    fn set_scene_music(&mut self, scene: Option<Situation>, rule: SituationRule) {
        let level = rule.energy.min(2);
        if self.view.energy != level || self.view.mood != rule.mood || self.music_scene != scene {
            self.context_discovery_attempts = 0;
            self.music_scene = scene;
            self.view.energy = level;
            self.view.mood = rule.mood;
            self.level_since = Instant::now();
            self.transition_attempt_at = None;
            self.reselect = true;
        }
    }
    fn handle(&mut self, cmd: Command) {
        use Command::*;
        match cmd {
            RefreshSources => {
                self.view.source_choices = Arc::new(self.sensor.list_pinnable_sources());
                return;
            }
            PinSource(source) => {
                match self.sensor.pin_source(&source) {
                    Ok(()) => {
                        Arc::make_mut(&mut self.view.db).adaptive = true;
                        self.scene_tracker = Tracker::default();
                        self.combat_tracker.reset();
                        self.text_reader.reset();
                        self.text_reader.prepare();
                        self.changed();
                        self.view.message =
                            format!("Following {} while it remains visible.", source.label);
                    }
                    Err(error) => self.view.message = error,
                }
                return;
            }
            FollowForeground => {
                self.sensor.clear_pinned_source();
                self.scene_tracker = Tracker::default();
                self.combat_tracker.reset();
                self.text_reader.reset();
                self.view.message = "Following the foreground on the selected monitor.".into();
                return;
            }
            ExportLibrary(path) => {
                let active = self
                    .storage_path
                    .parent()
                    .and_then(|parent| parent.canonicalize().ok());
                let destination = path.parent().and_then(|parent| parent.canonicalize().ok());
                if active
                    .as_ref()
                    .zip(destination.as_ref())
                    .is_none_or(|(active, destination)| import::under(destination, active))
                {
                    self.view.message =
                        "Choose a backup location outside Bardwidth's active data folder.".into();
                    return;
                }
                self.view.message = match crate::storage::export(&self.view.db, &path) {
                    Ok(()) => "Library backup exported.".into(),
                    Err(error) => format!("Could not export your library. {error}"),
                };
                return;
            }
            ImportLibrary(_) | RestoreLibrary => {
                if !self.view.library_writable {
                    self.view.message =
                        "Close the other Bardwidth window before restoring the library.".into();
                    return;
                }
                if self.view.scanning
                    || self.view.scanning_games
                    || self.view.importing_playlist
                    || self.view.teaching
                {
                    self.view.message =
                        "Wait for the current scan or import to finish before restoring.".into();
                    return;
                }
                let path = self.storage_path.clone();
                let result = match cmd {
                    ImportLibrary(source) => crate::storage::import_backup(&source, &path),
                    _ => crate::storage::restore_backup(&path),
                };
                match result {
                    Ok(_) => {
                        self.stop();
                        *self = Self::load(&path);
                        self.view.message =
                            "Library restored. Previous data was preserved in a recovery copy."
                                .into();
                    }
                    Err(error) => {
                        self.view.message = format!("Could not restore your library. {error}")
                    }
                }
                return;
            }
            Appearance(preferences) => {
                if self.view.db.appearance != preferences {
                    Arc::make_mut(&mut self.view.db).appearance = preferences;
                    self.save_after = Some(Instant::now() + Duration::from_millis(350));
                }
                return;
            }
            VerboseLogging(enabled) => {
                if self.view.db.verbose_logging != enabled {
                    Arc::make_mut(&mut self.view.db).verbose_logging = enabled;
                    self.save_after = Some(Instant::now() + Duration::from_millis(350));
                }
                self.view.diagnostic_detail = None;
                self.diagnostic_previous_age = None;
                self.diagnostics
                    .configure_verbose(&self.view, Instant::now());
                self.view.verbose_diagnostics = self.diagnostics.verbose_snapshot();
                return;
            }
            PlaybackPreferences(mut preferences) => {
                preferences.normalize();
                self.sensor
                    .set_context_continuity(preferences.context_continuity);
                if let Some(player) = &mut self.audio {
                    player.set_consistent_volume(preferences.consistent_volume);
                }
                Arc::make_mut(&mut self.view.db).playback = preferences;
                self.refresh_playback_response();
                self.changed();
                return;
            }
            Variety(enabled) => {
                Arc::make_mut(&mut self.view.db).variety = enabled;
                self.changed();
                return;
            }
            RetryPlayback => {
                self.retries.retry_now(Instant::now());
                self.view.paused = false;
                self.view.away_paused = false;
                self.acknowledge_play();
                self.retry_pending(Instant::now());
                return;
            }
            ReplayRecent => {
                if let Some(song) = self
                    .view
                    .db
                    .replay_candidate(&self.unavailable, self.view.current.as_deref())
                    .cloned()
                {
                    self.cancel_discovery();
                    self.resume_seek = None;
                    self.view.playback_error.clear();
                    self.view.paused = false;
                    self.view.away_paused = false;
                    self.acknowledge_play();
                    self.selection_origin =
                        Some("You chose to replay the least recent eligible song");
                    let start = TrackStart {
                        fade: self.view.db.fade,
                        ..TrackStart::default()
                    };
                    if let Err(error) = self.start_track(&song, true, start) {
                        self.view.playback_error = error.clone();
                        self.view.message = error;
                    }
                    self.selection_origin = None;
                }
                return;
            }
            SongLanguage(preferences) => {
                self.set_song_language(preferences);
                return;
            }
            SkipVersion(version, skip) => {
                self.skip_version(version, skip);
                return;
            }
            BlockWord(word, block) => {
                self.block_words(&word, block);
                return;
            }
            BlockChannel(song) => {
                self.block_channel(&song);
                return;
            }
            UnblockChannel(channel) => {
                self.unblock_channel(&channel);
                return;
            }
            WrongMusic(id, wrong) => {
                self.wrong_music(&id, wrong);
                return;
            }
            FindMusic(query) => {
                self.find_music(&query);
                return;
            }
            UseFound(song, choice) => {
                self.use_found(*song, choice);
                return;
            }
            StreamSafe(enabled) => {
                Arc::make_mut(&mut self.view.db).stream_safe = enabled;
                self.cancel_discovery();
                self.last_discovery = None;
                self.apply_filters();
                self.changed();
                return;
            }
            YouTubeGameMusicOnly(enabled) => {
                Arc::make_mut(&mut self.view.db).youtube_game_music_only = enabled;
                self.cancel_discovery();
                self.last_discovery = None;
                self.apply_filters();
                self.changed();
                return;
            }
            SelectMonitor(id) => {
                let id = id.filter(|value| {
                    !value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control)
                });
                Arc::make_mut(&mut self.view.db).capture_monitor = id.clone();
                self.sensor.set_monitor(id);
                self.scene_tracker = Tracker::default();
                self.combat_tracker.reset();
                self.text_reader.reset();
                self.changed();
                return;
            }
            RefreshMonitors => {
                self.view.monitors = Arc::new(self.sensor.monitors(true));
                return;
            }
            ClearQueue => {
                if self.local_preparation.as_ref().is_some_and(|task| {
                    task.start.automatic
                        || self
                            .view
                            .db
                            .requests
                            .iter()
                            .any(|request| request.id == task.id)
                }) {
                    self.local_preparation = None;
                    self.view.preparing_local = None;
                    self.view.pending_playback = false;
                }
                self.retry_intent = None;
                self.view.retry_message.clear();
                self.view.playback_error.clear();
                self.cancel_playlist();
                self.lookahead = None;
                if self.pending_start.as_ref().is_some_and(|(song, start)| {
                    start.automatic
                        || self
                            .view
                            .db
                            .requests
                            .iter()
                            .any(|request| request.id == song.id)
                }) {
                    self.pending_start = None;
                    self.view.pending_playback = false;
                }
                let cancel_online = self.online.as_ref().is_some_and(|task| {
                    task.start.is_none_or(|start| start.automatic)
                        || self
                            .view
                            .db
                            .requests
                            .iter()
                            .any(|request| request.id == task.id)
                });
                if cancel_online {
                    self.cancel_online();
                }
                if self.discovery.as_ref().is_some_and(|task| task.automatic) {
                    self.cancel_discovery();
                }
                let db = Arc::make_mut(&mut self.view.db);
                db.requests.clear();
                db.auto_queue = false;
                self.view.auto_queue.clear();
                self.view.next = None;
                self.view.message = if self.view.current.is_some() {
                    "Queue cleared. Auto queue is off. The current song keeps playing."
                } else {
                    "Queue cleared. Auto queue is off."
                }
                .into();
                self.changed();
                return;
            }
            ShareScreen(reuse) => {
                let token = reuse
                    .then(|| self.view.db.screen_share_token.clone())
                    .flatten();
                self.sensor.share_screen(token);
                let db = Arc::make_mut(&mut self.view.db);
                db.screen_share_on_play = true;
                db.adaptive = true;
                self.refresh_screen_share();
                self.changed();
                return;
            }
            StopScreenShare => {
                self.sensor.stop_screen_share();
                Arc::make_mut(&mut self.view.db).screen_share_on_play = false;
                self.refresh_screen_share();
                self.changed();
                return;
            }
            ScreenShareOnPlay(enabled) => {
                Arc::make_mut(&mut self.view.db).screen_share_on_play = enabled;
                self.changed();
                return;
            }
            GamesScanned(result) => {
                self.view.scanning_games = false;
                match result {
                    Ok(report) => {
                        self.view.game_scan_report = Arc::new(report);
                        let report = self.view.game_scan_report.clone();
                        let db = Arc::make_mut(&mut self.view.db);
                        for game in report.games.clone() {
                            if let Some(previous) =
                                db.detected_games.iter_mut().find(|old| old.id == game.id)
                            {
                                *previous = game;
                            } else {
                                db.detected_games.push(game);
                            }
                        }
                        db.detected_games
                            .sort_by_cached_key(|game| game.name.to_lowercase());
                        let included = db
                            .detected_games
                            .iter()
                            .filter(|game| !db.excluded_games.contains(&game.id))
                            .count();
                        self.view.saved_game_status = Arc::new(report.availability.clone());
                        self.view.game_scan_message =
                            format!("{} {included} games enabled.", report.summary());
                        self.changed();
                    }
                    Err(error) => self.view.game_scan_message = error,
                }
                return;
            }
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
                if mode == SourceMode::Personal {
                    self.find_music("");
                }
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
                let known = db
                    .songs
                    .iter()
                    .filter(|song| song.video_id().is_none())
                    .count();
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
                let changed = (found, skipped, offline) != (known, 0, 0);
                if changed || !std::mem::take(&mut self.startup_scan) {
                    self.view.message = scan_summary(found, skipped, offline);
                }
                self.startup_scan = false;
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
            Unqueue(id) => {
                let queued = db.requests.iter().any(|request| request.id == id);
                Arc::make_mut(db)
                    .requests
                    .retain(|request| request.id != id);
                if queued
                    && self
                        .local_preparation
                        .as_ref()
                        .is_some_and(|task| task.id == id)
                {
                    self.cancel_local_start();
                }
                if queued && self.online.as_ref().is_some_and(|task| task.id == id) {
                    self.clear_online_start();
                }
                if queued && self.lookahead.as_ref().is_some_and(|task| task.id == id) {
                    self.lookahead = None;
                }
                if queued
                    && self
                        .pending_start
                        .as_ref()
                        .is_some_and(|(song, _)| song.id == id)
                {
                    self.pending_start = None;
                    self.view.pending_playback = false;
                }
            }
            AutoQueue(enabled) => {
                Arc::make_mut(db).auto_queue = enabled;
                self.view.auto_queue.clear();
                if !enabled {
                    self.lookahead = None;
                    if self
                        .local_preparation
                        .as_ref()
                        .is_some_and(|task| task.start.automatic)
                    {
                        self.cancel_local_start();
                    }
                    if self
                        .pending_start
                        .as_ref()
                        .is_some_and(|(_, start)| start.automatic)
                    {
                        self.pending_start = None;
                        self.view.pending_playback = false;
                    }
                    if self.discovery.as_ref().is_some_and(|task| task.automatic) {
                        self.cancel_discovery();
                    }
                    if self.online.as_ref().is_some_and(|task| {
                        task.start.is_none() || task.start.is_some_and(|start| start.automatic)
                    }) {
                        self.cancel_online();
                    }
                }
            }
            AutoQueueMode(mode) => {
                Arc::make_mut(db).auto_queue_mode = mode;
                self.lookahead = None;
                if self
                    .local_preparation
                    .as_ref()
                    .is_some_and(|task| task.start.automatic)
                {
                    self.cancel_local_start();
                }
                if self
                    .pending_start
                    .as_ref()
                    .is_some_and(|(_, start)| start.automatic)
                {
                    self.pending_start = None;
                    self.view.pending_playback = false;
                }
                self.view.auto_queue.clear();
                if self.discovery.as_ref().is_some_and(|task| task.automatic) {
                    self.cancel_discovery();
                }
                self.last_discovery = None;
                if self.online.as_ref().is_some_and(|task| {
                    task.start.is_none() || task.start.is_some_and(|start| start.automatic)
                }) {
                    self.cancel_online();
                }
            }
            RemoveDetectedGame(id) => {
                if db.detected_games.iter().any(|game| game.id == id) {
                    Arc::make_mut(db).excluded_games.insert(id);
                }
                self.scene_tracker = Tracker::default();
                self.combat_tracker.reset();
                self.text_reader.reset();
            }
            RestoreDetectedGame(id) => {
                Arc::make_mut(db).excluded_games.remove(&id);
            }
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
                    self.sensor.stop_screen_share();
                    self.refresh_screen_share();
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
                self.seen_target = false;
                self.scene_tracker = Tracker::default();
                self.combat_tracker.reset();
                self.text_reader.reset();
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
                self.combat_tracker.reset();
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
                        .league_health = Some(enabled);
                    self.health.reset();
                    self.league_match_epoch = None;
                    self.scene_tracker.observe_game_signal(Instant::now(), None);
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
                self.combat_tracker.reset();
            }
            RemoveCue(exe, index) => {
                if let Some(profile) = Arc::make_mut(&mut Arc::make_mut(db).profiles).get_mut(&exe)
                {
                    profile.cues.remove(index);
                    self.scene_tracker = Tracker::default();
                    self.combat_tracker.reset();
                }
            }
            ClearCues(exe) => {
                if let Some(profile) = Arc::make_mut(&mut Arc::make_mut(db).profiles).get_mut(&exe)
                {
                    profile.cues = CueModel::default();
                    self.scene_tracker = Tracker::default();
                    self.combat_tracker.reset();
                }
            }
            Level(level) => {
                let settings = Arc::make_mut(db);
                settings.manual = level.min(2);
                settings.adaptive = false;
                self.sensor.stop_screen_share();
                self.refresh_screen_share();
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
            PlayAtLeast(choice) => Arc::make_mut(db).play_at_least = choice,
            SofterWhenQuiet(enabled) => Arc::make_mut(db).softer_when_quiet = enabled,
            ResumePrevious => {
                self.retry_intent = None;
                self.view.retry_message.clear();
                self.view.playback_error.clear();
                self.view.paused = false;
                self.view.away_paused = false;
                self.acknowledge_play();
                self.reconnect_screen_for_play();
                self.cancel_discovery();
                if !self.resume_previous() {
                    self.view.message =
                        "The saved song is unavailable. Press Play for a fresh selection.".into();
                }
                return;
            }
            Play(id) => {
                self.play_chosen(&id, "You chose this song");
                return;
            }
            Previous => {
                self.previous();
                return;
            }
            Next => {
                if self.go_forward() {
                    return;
                }
                let db = &mut self.view.db;
                self.resume_seek = None;
                if let Some(task) = self.local_preparation.take() {
                    Arc::make_mut(db).played(&task.id);
                    self.view.preparing_local = None;
                    self.view.pending_playback = false;
                }
                self.retry_intent = None;
                self.view.retry_message.clear();
                self.view.playback_error.clear();
                self.seen_target = false;
                let fade = db.fade;
                self.view.paused = false;
                self.view.away_paused = false;
                if let Some((song, _)) = self.pending_start.take() {
                    self.history.retain(|previous| previous != &song.id);
                    self.history.push_front(song.id.clone());
                    self.history.truncate(12);
                    Arc::make_mut(&mut self.view.db).played(&song.id);
                    self.view.pending_playback = false;
                    self.refill_auto_queue();
                }
                if let Some(pending) = self.online.as_ref().filter(|item| item.start.is_some()) {
                    let id = pending.id.clone();
                    self.history.retain(|previous| previous != &id);
                    self.history.push_front(id.clone());
                    self.history.truncate(12);
                    Arc::make_mut(&mut self.view.db).played(&id);
                    self.clear_online_start();
                    self.refill_auto_queue();
                }
                self.advance(fade);
                return;
            }
            Toggle => {
                if self.pending_start.is_some()
                    || self.local_preparation.is_some()
                    || (self.retry_intent.is_some() && self.view.current.is_none())
                {
                    self.toggle_pending_pause();
                    return;
                }
                if self.view.playback_response.paused() {
                    self.view.paused = false;
                    self.view.away_paused = false;
                    self.acknowledge_play();
                    if let Some(player) = &self.audio {
                        player.fade_pause(false, FOCUS_FADE_SECONDS);
                    }
                    if self.view.current.is_none()
                        && self.online.is_none()
                        && self.discovery.is_none()
                        && self.pending_start.is_none()
                    {
                        self.start_from_context();
                    }
                } else if self.view.current.is_none() && self.discovery.is_some() {
                    self.retry_intent = None;
                    self.cancel_discovery();
                } else if self.view.current.is_none() && self.online.is_some() {
                    self.retry_intent = None;
                    self.cancel_online();
                } else if self.view.current.is_none() {
                    self.acknowledge_play();
                    self.start_from_context();
                } else if let Some(p) = self.audio.as_ref() {
                    if self.view.away_paused {
                        self.seen_target = false;
                        self.view.away_paused = false;
                        self.view.paused = false;
                    } else {
                        self.view.paused = !self.view.paused;
                    }
                    p.fade_pause(self.view.paused, FOCUS_FADE_SECONDS);
                    self.remember_playback();
                }
                return;
            }
            Seek(secs) => {
                self.seek_to(secs);
                return;
            }
            Stop => {
                self.stop();
                self.view.playback_error.clear();
                return;
            }
            ClearNotice
            | Quit
            | SongLanguage(_)
            | SkipVersion(..)
            | BlockWord(..)
            | BlockChannel(_)
            | UnblockChannel(_)
            | WrongMusic(..)
            | FindMusic(_)
            | UseFound(..)
            | Library(_)
            | AddCueFiles(..)
            | ImportPlaylist(..)
            | PlaylistImported(_)
            | PlaylistBulk(..)
            | CancelPlaylistImport
            | StreamSafe(_)
            | YouTubeGameMusicOnly(_)
            | RefreshOutputDevices
            | SetOutputDevice(_)
            | Like(..)
            | Dislike(..)
            | ScanGames
            | GamesScanned(_)
            | ShareScreen(_)
            | StopScreenShare
            | ScreenShareOnPlay(_)
            | ClearQueue
            | SelectMonitor(_)
            | RefreshMonitors
            | RefreshSources
            | PinSource(_)
            | FollowForeground
            | ExportLibrary(_)
            | ImportLibrary(_)
            | RestoreLibrary => return,
            Appearance(_)
            | VerboseLogging(_)
            | PlaybackPreferences(_)
            | Variety(_)
            | ReplayRecent
            | RetryPlayback => {
                return;
            }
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

    fn focused_profile(&mut self, window: Window, exe: String) -> String {
        let now = Instant::now();
        if let Some((previous_window, key, until)) = &self.title_profile
            && *previous_window == window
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
        self.title_profile = Some((window, key.clone(), now + Duration::from_millis(500)));
        key.unwrap_or(exe)
    }

    fn update_scene_focus(&mut self, window: Option<Window>, profile: Option<String>) {
        let content_epoch = self.sensor.content_epoch();
        if self.scene_window != window
            || self.scene_profile != profile
            || self.scene_content_epoch != content_epoch
        {
            self.scene_window = window;
            self.scene_profile = profile;
            self.scene_content_epoch = content_epoch;
            self.scene_genre = GameGenre::Auto;
            self.scene_tracker = Tracker::default();
            self.music_continuity.clear_candidate();
            self.combat_tracker.reset();
            self.shapes.reset();
            self.text_reader.reset();
            self.text_region = self.sensor.initial_text_region();
            self.health.reset();
            self.league_match_epoch = None;
            self.context_discovery_attempts = 0;
            self.level_since = Instant::now();
            self.reselect = true;
            if self.scene_profile.is_none() {
                self.action = crate::action::Sense::default();
            }
        }
    }

    fn detect_situation(&mut self) -> Option<Evidence> {
        let active = self.view.db.adaptive;
        let follow = self.seen_target && self.view.db.away == AwayMode::Follow;
        let mode = self.view.db.target_mode.unwrap_or_default();
        let captures_visual = self
            .scene_profile
            .as_ref()
            .and_then(|key| self.view.db.profiles.get(key))
            .is_none_or(|settings| settings.fixed_intensity.is_none());
        self.sensor.set_visual_sampling(active && captures_visual);
        let targets = if mode == TargetMode::Automatic {
            self.automatic_targets.as_slice()
        } else {
            self.view.targets.as_slice()
        };
        self.sensor.poll(active, mode, targets, follow);
        self.view.game = self.sensor.display_name().map(str::to_owned);
        let window = self.sensor.sampled_window();
        if self.scene_content_epoch != self.sensor.content_epoch() {
            self.title_profile = None;
        }
        let profile = window.and_then(|window| {
            let executable = self.sensor.executable()?.to_lowercase();
            Some(self.focused_profile(window, executable))
        });
        self.update_scene_focus(window, profile);
        let desktop = self.is_desktop_context(self.sensor.desktop_context());
        if desktop {
            self.view.game = None;
        }
        self.focus_changed(self.sensor.on_target() && !desktop);
        self.resolve_scene(self.sensor.capture_state())
    }

    /// Listen to and watch the followed game. Nothing here depends on which game it is.
    fn sense_action(&mut self, now: Instant) -> Option<crate::action::Reading> {
        // A window without a readable name is followed too.
        let mut game = self.scene_profile.clone().unwrap_or_default();
        // One emulator runs many games, and each has a quiet and a busy end of its own.
        if let Some(title) = self.sensor.hosted_game() {
            game.push('|');
            game.extend(title.to_lowercase().chars().take(160));
        }
        self.action.follow(&game);
        for (heard, level) in self.system_watcher.take_game_levels() {
            self.action.hear(heard, level);
        }
        if let Some(movement) = self.sensor.take_movement() {
            self.action.see(now, movement);
        }
        // A video of a game in a browser moves and sounds like its page, not like a game.
        self.action
            .update(now)
            .filter(|_| !self.sensor.requires_gameplay_cue())
    }

    fn resolve_scene(&mut self, capture: CaptureState) -> Option<Evidence> {
        self.view.league_signal_ready = None;
        self.view.action = None;
        if capture == CaptureState::Missing {
            self.combat_tracker.reset();
        }
        let desktop = self.sensor.desktop_context();
        if self.apply_desktop_context(desktop) {
            self.combat_tracker.reset();
            return None;
        }
        self.scene_window?;
        self.view.action = self.sense_action(Instant::now());
        self.shapes.feel(self.view.action, Instant::now());
        let current = self.scene_profile.as_deref();
        let settings = current.and_then(|key| self.view.db.profiles.get(key));
        if let Some(energy) = settings.and_then(|settings| settings.fixed_intensity) {
            self.combat_tracker.reset();
            self.health.update(false);
            self.view.scene = None;
            self.view.scene_reason = Evidence::Fixed.label();
            self.set_music(SituationRule {
                energy,
                mood: Mood::Any,
            });
            return Some(Evidence::Fixed);
        }
        let exe = current.map_or("", profile_exe);
        let health_enabled = exe == "league of legends.exe"
            && self.sensor.on_target()
            && self.sensor.capture_status().mode == CaptureMode::Foreground
            && settings
                .and_then(|settings| settings.league_health)
                .unwrap_or(true);
        let game_data = self.health.observe(health_enabled);
        self.view.league_signal_ready = health_enabled.then_some(game_data.is_some());
        let default_profile = GameProfile::default();
        let profile = settings.map_or(&default_profile, |settings| &settings.profile);
        let game_tags = self
            .sensor
            .tag_profile()
            .filter(|_| profile.genre == GameGenre::Auto);
        let mut genre = profile.effective_genre(exe);
        if genre == GameGenre::Auto {
            genre = game_tags.map_or(GameGenre::Auto, |(tags, _)| tags.genre);
        }
        if genre == GameGenre::Auto {
            genre = self.sensor.title_genre();
        }
        if self.scene_genre != genre {
            // A result from the old genre's OCR vocabulary cannot label this scene.
            self.scene_genre = genre;
            self.scene_tracker = Tracker::default();
            self.combat_tracker.reset();
            self.text_reader.reset();
            self.text_region = self.sensor.initial_text_region();
        }
        let now = Instant::now();
        if let Some(observation) = &game_data {
            if self
                .league_match_epoch
                .is_some_and(|epoch| epoch != observation.match_epoch)
            {
                self.scene_tracker = Tracker::default();
                self.music_continuity.new_match();
                self.combat_tracker.reset();
                self.text_reader.reset();
            }
            self.league_match_epoch = Some(observation.match_epoch);
        }
        self.scene_tracker.observe_game_baseline(
            now,
            game_data
                .filter(|observation| {
                    observation.is_fresh(now)
                        && observation.player_state == crate::league::PlayerState::Alive
                        && observation.cue.is_none()
                })
                .map(|observation| GameSignal {
                    situation: genre.fallback(0),
                    observed_at: observation.observed_at,
                    expires_at: observation.expires_at,
                }),
        );
        self.scene_tracker.observe_game_signal(
            now,
            game_data
                .filter(|observation| observation.is_fresh(now))
                .and_then(|observation| {
                    observation.cue.map(|cue| GameSignal {
                        situation: cue.situation,
                        observed_at: cue.observed_at,
                        expires_at: cue.expires_at,
                    })
                }),
        );
        let cue = self.sensor.take_visual_sample().map(|rgb| {
            if let Some(matched) = settings.and_then(|settings| settings.cues.predict(&rgb)) {
                self.combat_tracker.reset();
                return Some(Detection {
                    situation: matched.situation,
                    evidence: Evidence::Visual,
                });
            }
            let combat = self.combat_tracker.observe(genre, &rgb, now);
            self.shapes
                .judge(
                    auto_cues::detect(genre, &rgb),
                    combat,
                    self.view.scene,
                    self.view.action,
                    now,
                )
                .map(|situation| Detection {
                    situation,
                    evidence: Evidence::Hud,
                })
        });
        self.text_reader.prepare();
        if let Some(reading) = self.text_reader.take_result() {
            if matches!(reading.text, HudText::Inactive)
                || matches!(reading.text, HudText::Scene(scene) if scene.is_lifecycle())
            {
                self.combat_tracker.reset();
            }
            self.text_region = next_text_region(genre, reading.viewport, reading.text);
            self.scene_tracker
                .observe_text_at(now, reading.captured, reading.text);
        }
        if self.text_reader.wants_sample() {
            match self.sensor.capture_text_region(self.text_region) {
                TextCapture::Frame(frame) => self.text_reader.submit_region(
                    genre,
                    frame.image,
                    frame.captured,
                    frame.viewport,
                ),
                TextCapture::Unavailable => self.text_region = self.text_region.next(genre),
                TextCapture::Deferred => {}
            }
        }
        let pace = self.view.action.map(|action| action.pace.situation());
        let decision = self
            .scene_tracker
            .update_after_capture(now, None, cue, pace, capture);
        if let Some(detection) = decision {
            if detection.evidence.confirmed()
                && adaptive_music::is_match_staging(detection.situation)
            {
                self.match_staging_seen = Some(now);
            }
            self.view.scene = Some(detection.situation);
            self.view.scene_reason = match detection.evidence {
                Evidence::Action => game_tags.map_or(Evidence::Action.label(), |(_, label)| label),
                evidence => evidence.label(),
            };
            let rule = self.scene_music_rule(detection);
            self.set_scene_music(Some(detection.situation), rule);
        }
        if decision.is_none() {
            self.view.scene_reason = if self.scene_tracker.inactive(now) {
                "Menu or loading screen · holding the music"
            } else {
                "Waiting to hear or see the game"
            };
        }
        decision.map(|decision| decision.evidence)
    }

    fn is_desktop_context(&self, context: DesktopContext) -> bool {
        let profile = self
            .scene_profile
            .as_ref()
            .and_then(|key| self.view.db.profiles.get(key));
        let custom_game = profile.is_some_and(|settings| {
            settings.fixed_intensity.is_some()
                || settings.profile.genre != GameGenre::Auto
                || !settings.cues.is_empty()
        });
        let selected_browser = context.generic_browser
            && self.view.db.target_mode == Some(TargetMode::Selected)
            && self.sensor.on_target();
        self.view.db.adaptive
            && context.kind == ContextKind::Desktop
            && !custom_game
            && !selected_browser
    }

    fn apply_desktop_context(&mut self, context: DesktopContext) -> bool {
        if !self.is_desktop_context(context) {
            return false;
        }
        // Known desktop apps do not turn scrolling or page furniture into game events.
        self.scene_tracker = Tracker::default();
        self.combat_tracker.reset();
        self.text_reader.reset();
        self.health.update(false);
        self.view.scene = None;
        self.view.scene_reason = context.source;
        if !self.seen_target || self.view.db.away == AwayMode::Follow {
            self.set_music(SituationRule {
                energy: context.energy,
                mood: context.mood,
            });
        }
        true
    }

    fn scene_music_rule(&self, detection: Detection) -> SituationRule {
        let profile = self
            .scene_profile
            .as_ref()
            .and_then(|key| self.view.db.profiles.get(key))
            .map(|settings| &settings.profile);
        if let Some(rule) = profile.and_then(|profile| profile.rules.get(&detection.situation)) {
            return *rule;
        }
        if detection.evidence == Evidence::Action
            && profile.is_none_or(|profile| profile.genre == GameGenre::Auto)
            && let Some((tags, _)) = self.sensor.tag_profile()
        {
            return tags.baseline(detection.situation, self.scene_genre);
        }
        detection.situation.default_rule(self.scene_genre)
    }

    fn update_live_reading(&mut self, detection: Option<Evidence>) {
        let fresh = self
            .scene_tracker
            .live_observation(Instant::now())
            .filter(|_| {
                self.view.db.adaptive
                    && self.scene_window.is_some()
                    && detection != Some(Evidence::Fixed)
            });
        self.view.live_reading = if let Some(observation) = fresh {
            let observed = observation.detection;
            let rule = self.scene_music_rule(observed);
            LiveReading {
                mood: (rule.mood != Mood::Any).then_some(rule.mood),
                energy: Some(rule.energy),
                scene: Some(observed.situation),
                activity: match (
                    observed.evidence,
                    crate::action::Pace::of(observed.situation),
                ) {
                    (Evidence::GameBaseline, _) => "In a match",
                    (Evidence::Action, Some(pace)) => pace.label(),
                    _ => observed.situation.label(),
                },
                source: observed.evidence.label(),
                status: if observation.provisional || observed.evidence == Evidence::GameBaseline {
                    "Estimate · checking fresh cues"
                } else {
                    "Live game reading"
                },
                active: true,
                provisional: observation.provisional || observed.evidence == Evidence::GameBaseline,
            }
        } else if !self.view.db.adaptive || detection == Some(Evidence::Fixed) {
            LiveReading::manual(self.view.energy, detection == Some(Evidence::Fixed))
        } else {
            LiveReading::desktop(self.sensor.desktop_context())
        };
    }

    fn tick(&mut self) {
        self.read_system_context();
        self.refresh_screen_share();
        let monitors = self.sensor.monitors(false);
        if *self.view.monitors != monitors {
            self.view.monitors = Arc::new(monitors);
        }
        let capture_allowed = self.system_snapshot.locked != Some(true)
            && self.system_snapshot.suspended != Some(true)
            && self.playback_controller.capture_allowed();
        self.sensor.set_session_active(capture_allowed);
        let detection = if capture_allowed {
            self.detect_situation()
        } else {
            None
        };
        self.view.capture_status = if capture_allowed {
            self.sensor.capture_status()
        } else {
            CaptureStatus {
                issue: crate::game::CaptureIssue::SessionInactive,
                ..CaptureStatus::default()
            }
        };
        self.view.capture_diagnostics = self.sensor.capture_diagnostics();
        self.update_live_reading(detection);
        let (process, game_context) = self.audio_attribution();
        self.system_watcher.set_game_process(process, game_context);
        self.system_watcher
            .set_game_roots(&self.sensor.context_install_roots());
        let output = if let Some(player) = &self.audio {
            crate::system_context::AudioOutput::Device(player.output_identity().clone())
        } else if self.view.db.output_device.is_none() {
            crate::system_context::AudioOutput::SystemDefault
        } else {
            self.view
                .audio_devices
                .iter()
                .find(|device| Some(&device.id) == self.view.db.output_device.as_ref())
                .cloned()
                .map_or(
                    crate::system_context::AudioOutput::Unavailable,
                    crate::system_context::AudioOutput::Device,
                )
        };
        self.system_watcher
            .set_audio_output(self.view.db.playback.audio_scope, output);
        self.view
            .controller_status
            .clone_from(&self.system_snapshot.controller_status);
        self.view.pinned_source = self.sensor.pinned_source_name().map(str::to_owned);
        self.view.following_pin = self.sensor.has_pinned_source();
        self.refresh_playback_response();
        let system_activity = if self.system_snapshot.suspended == Some(true) {
            Some("Computer sleeping")
        } else if self.system_snapshot.locked == Some(true) {
            Some("Computer locked")
        } else if !capture_allowed {
            Some("Waiting for an unlocked session")
        } else if !self.view.live_reading.active
            && self.system_snapshot.communications_active == Some(true)
        {
            Some("Call in progress")
        } else if !self.view.live_reading.active
            && self.system_snapshot.other_audio_active == Some(true)
        {
            Some("Another app playing audio")
        } else {
            None
        };
        if let Some(activity) = system_activity {
            let provisional = activity == "Waiting for an unlocked session";
            self.view.live_reading = LiveReading {
                mood: Some(Mood::Ambient),
                energy: Some(0),
                scene: None,
                activity,
                source: "System activity",
                status: if provisional {
                    "Estimate · awaiting session signal"
                } else {
                    "Current activity"
                },
                active: false,
                provisional,
            };
        }
        self.recover_output();
        if detection.is_none() {
            self.view.scene = None;
            if self.scene_window.is_none() {
                self.view.scene_reason = "";
            }
            self.level_since = Instant::now();
        }
        if detection == Some(Evidence::Held)
            && self
                .online
                .as_ref()
                .and_then(|item| item.start)
                .is_some_and(|start| start.scene.is_some())
        {
            // A held cue can preserve the mix during a capture gap. A new early fade can wait.
            self.cancel_online();
            self.level_since = Instant::now();
        }
        self.observe_music_continuity(detection, Instant::now());
        self.cancel_stale_scene_starts();
        self.retry_pending(Instant::now());
        self.collect_discovery();
        self.collect_found();
        self.collect_local();
        self.collect_lookahead();
        self.collect_online();
        let plan = self.planning_is_due(Instant::now());
        self.read_ahead(Instant::now(), plan);
        if self.reselect {
            self.refill_auto_queue();
        }
        self.publish_trail();
        if plan {
            self.view.can_replay_recent = self.pick().is_none()
                && self
                    .view
                    .db
                    .replay_candidate(&self.unavailable, self.view.current.as_deref())
                    .is_some();
        }
        let Some(player) = &self.audio else {
            self.view.adaptive_response = if self.view.pending_playback
                || self.view.loading.is_some()
                || self.view.discovering
            {
                AdaptiveStatus::Preparing
            } else {
                AdaptiveStatus::Idle
            };
            return;
        };
        self.view.elapsed = player.position().as_secs_f32();
        if let Some(length) = player.duration() {
            self.view.length = length.as_secs_f32();
        }
        let ended = player.ended();
        self.follow_inside_song();
        if !self.running() {
            self.try_scene_transition(detection, Instant::now());
            return;
        }
        let fade = self.view.db.fade;
        let length = self.view.length;
        let overlap = fade.min(length * 0.4);
        if self.resume_at.elapsed() >= RESUME_INTERVAL {
            self.remember_playback();
        }
        if plan
            && self.view.db.auto_queue
            && (self
                .view
                .auto_queue
                .iter()
                .filter(|id| !self.history.contains(id))
                .count()
                < 3
                || self.should_expand_fresh_pool(Instant::now()))
        {
            self.begin_discovery(None);
        }
        if self
            .online
            .as_ref()
            .is_some_and(|item| item.start.is_some())
        {
            self.try_scene_transition(detection, Instant::now());
            return;
        }
        if ended
            || (length > 0.
                && self.view.elapsed >= length - overlap
                && (self.view.db.auto_queue || self.view.db.active_requests().next().is_some()))
        {
            self.advance_with_origin(overlap, true);
            return;
        }
        // Prepare upcoming music and a possible response while the current track continues.
        if plan {
            self.prefetch_next();
        }
        self.try_scene_transition(detection, Instant::now());
    }

    /// Choosing from thousands of songs takes a while. A computer that runs a game should do it
    /// when something changed and otherwise once a second, not with every step.
    fn planning_is_due(&mut self, now: Instant) -> bool {
        let moment = Planned {
            library: Arc::as_ptr(&self.view.db) as usize,
            started: self.view.tracks_started,
            music: (self.view.energy, self.view.mood, self.music_scene),
            prepared: [&self.online, &self.lookahead]
                .map(|task| task.as_ref().map(|task| task.start.is_some())),
            unavailable: self.unavailable.len(),
            running: self.running(),
        };
        let due = self.planned.as_ref().is_none_or(|(at, planned)| {
            *planned != moment || now.saturating_duration_since(*at) >= PLANNING_INTERVAL
        });
        if due {
            self.planned = Some((now, moment));
        }
        due
    }

    fn refresh_screen_share(&mut self) {
        let status = self.sensor.screen_share_status();
        if status.token_revision != 0
            && status.token_revision != self.view.screen_share.token_revision
        {
            Arc::make_mut(&mut self.view.db).screen_share_token = status.restore_token.clone();
            self.save_after = Some(Instant::now() + Duration::from_millis(350));
        }
        self.view.screen_share = status;
    }

    fn reconnect_screen_for_play(&mut self) {
        #[cfg(target_os = "linux")]
        if self.view.db.adaptive
            && self.view.db.screen_share_on_play
            && !self.view.screen_share.active
            && !self.view.screen_share.pending
            && let Some(token) = self.view.db.screen_share_token.clone()
        {
            self.sensor.share_screen(Some(token));
            self.refresh_screen_share();
        }
    }
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod playback_tests;

#[cfg(test)]
#[path = "../tests/resources/mod.rs"]
mod resources;

#[cfg(test)]
fn confirm_text_scene(session: &mut Session, scene: Situation) {
    let now = Instant::now();
    for captured in [now - Duration::from_millis(750), now] {
        session
            .scene_tracker
            .observe_text_at(now, captured, HudText::Scene(scene));
    }
    session
        .scene_tracker
        .update_after_capture(now, None, Some(None), None, CaptureState::Fresh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_the_app_reports_a_music_scan_only_when_something_changed() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("music");
        let mut session = Session::load(&directory.path().join("library.json"));
        let song = |name: &str| Track {
            id: name.into(),
            path: root.join(name),
            ..Track::default()
        };
        let mut scan = |startup: bool, names: &[&str], skipped: usize| {
            session.startup_scan = startup;
            session.view.message.clear();
            session.handle(Command::Scanned(Inventory {
                roots: vec![root.clone()],
                singles: Vec::new(),
                scan: crate::import::LibraryScan {
                    tracks: names.iter().map(|name| song(name)).collect(),
                    skipped,
                    unavailable: Vec::new(),
                },
            }));
            session.view.message.clone()
        };
        assert_eq!(scan(true, &["one.flac"], 0), "1 song in your music folders");
        assert_eq!(scan(true, &["one.flac"], 0), "");
        assert_eq!(
            scan(false, &["one.flac"], 0),
            "1 song in your music folders",
            "a requested scan always answers"
        );
        assert_eq!(
            scan(true, &["one.flac", "two.flac"], 3),
            "2 songs in your music folders  ·  3 skipped"
        );
    }

    #[test]
    fn appearance_saves_without_reselecting_music_or_resetting_capture() {
        use crate::appearance::{Mode, Preferences, Theme};

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.json");
        let mut session = Session::load(&path);
        let song = Track {
            id: "current-song".into(),
            ..Track::default()
        };
        Arc::make_mut(&mut session.view.db).merge(vec![song]);
        Arc::make_mut(&mut session.view.db).queue("current-song".into(), false);
        session.view.current = Some("current-song".into());
        session.view.paused = true;
        session.view.elapsed = 73.;
        session.view.auto_queue = vec!["current-song".into()];
        session.view.message = "Existing playback message".into();
        session.scene_content_epoch = 19;
        session.music_scene = Some(Situation::Exploration);
        session.history.push_back("previous-song".into());
        session.reselect = false;
        session.transition_attempt_at = Some(Instant::now());
        let attempt_at = session.transition_attempt_at;
        let level_since = session.level_since;
        let songs = session.view.db.songs.clone();
        let preferences = Preferences {
            mode: Mode::Dark,
            theme: Theme::Navy,
            custom_accent: Some([220, 150, 40]),
            animations_enabled: false,
        };

        session.handle(Command::Appearance(preferences));

        assert_eq!(session.view.db.appearance, preferences);
        assert_eq!(session.view.current.as_deref(), Some("current-song"));
        assert!(session.view.paused);
        assert_eq!(session.view.elapsed, 73.);
        assert_eq!(session.view.auto_queue, ["current-song"]);
        assert_eq!(session.view.message, "Existing playback message");
        assert_eq!(session.scene_content_epoch, 19);
        assert_eq!(session.music_scene, Some(Situation::Exploration));
        assert_eq!(session.history, ["previous-song"]);
        assert_eq!(session.level_since, level_since);
        assert!(!session.reselect);
        assert_eq!(session.transition_attempt_at, attempt_at);
        assert!(Arc::ptr_eq(&songs, &session.view.db.songs));
        assert_eq!(session.view.db.requests.len(), 1);
        assert!(session.save_after.is_some());

        session.save(&path);
        let reopened = Session::load(&path);
        assert_eq!(reopened.view.db.appearance, preferences);
    }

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
    fn playlist_import_preserves_personal_source_and_existing_song_edits() {
        let mut s = Session::load(Path::new("no-saved-bardwidth-playlist-state.json"));
        let original = Track::from_link(
            "https://youtu.be/Ab_cd-Ef123",
            "Edited title",
            "Artist",
            "",
            1,
        )
        .unwrap();
        let local = Track {
            id: "local-song".into(),
            ..Track::default()
        };
        Arc::make_mut(&mut s.view.db).merge(vec![original.clone(), local.clone()]);
        s.handle(Command::Mode(SourceMode::Personal));
        Arc::make_mut(&mut s.view.db).queue(local.id.clone(), true);
        for placement in [PlaylistPlacement::Adaptive, PlaylistPlacement::Next] {
            let token = Arc::new(AtomicBool::new(false));
            s.playlist_import = Some(token.clone());
            let mut imported = original.clone();
            imported.title = "Public title".into();
            s.handle(Command::PlaylistImported(PlaylistImport {
                id: "PL_example".into(),
                token,
                placement,
                result: Ok(youtube_playlist::Playlist {
                    title: "Example".into(),
                    tracks: vec![imported],
                    skipped: 0,
                }),
            }));
            assert!(s.view.message.contains("Enable YouTube or Both"));
        }
        assert_eq!(s.view.db.find(&original.id).unwrap().title, "Edited title");
        assert_eq!(s.view.db.mode, SourceMode::Personal);
        assert!(s.audio.is_none() && s.online.is_none());
        assert_eq!(s.view.db.requests.len(), 1);
        assert_eq!(s.view.db.requests[0].id, local.id);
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
    fn ordered_queue_retries_stay_within_the_queue_and_budget() {
        let mut s = Session::load(Path::new("no-saved-bardwidth-state.json"));
        let songs: Vec<_> = (0..4)
            .map(|i| {
                Track::from_link(
                    &format!("https://youtu.be/a{i:010}"),
                    &format!("Song {i}"),
                    "Artist",
                    "",
                    1,
                )
                .unwrap()
            })
            .collect();
        let ids: Vec<_> = songs.iter().map(|song| song.id.clone()).collect();
        let db = Arc::make_mut(&mut s.view.db);
        db.merge(songs.clone());
        db.queue_playlist_next(&ids);

        let start = TrackStart {
            requested: false,
            fade: 0.,
            startup_retries: MAX_START_RETRIES,
            scene: None,
            automatic: false,
        };
        let (next, start) = s
            .record_online_failure(&songs[0], "Unavailable".into(), Some(start))
            .unwrap();
        assert_eq!(next.id, songs[1].id);
        assert!(s.unavailable.contains(&songs[0].id));
        let (next, start) = s
            .record_online_failure(&next, "Unavailable".into(), Some(start))
            .unwrap();
        assert_eq!(next.id, songs[2].id);
        assert_eq!(start.startup_retries, 0);
        assert!(
            s.record_online_failure(&next, "Unavailable".into(), Some(start))
                .is_none()
        );
        assert!(!s.unavailable.contains(&songs[3].id));
    }

    #[test]
    fn direct_track_failure_leaves_other_queue_items_ready_for_user() {
        let mut s = Session::load(Path::new("no-saved-bardwidth-state.json"));
        let track = Track::from_link("https://youtu.be/01234567890", "First", "", "", 1).unwrap();
        let second = Track::from_link("https://youtu.be/01234567891", "Second", "", "", 1).unwrap();
        let db = Arc::make_mut(&mut s.view.db);
        db.merge(vec![track.clone(), second.clone()]);
        db.queue_playlist_next(&[track.id.clone(), second.id]);

        let (send, result) = mpsc::channel();
        send.send(Err("Unavailable".into())).unwrap();
        s.online = Some(Online {
            id: track.id.clone(),
            state: OnlineState::Fetching(result),
            cancel: Arc::new(AtomicBool::new(false)),
            start: Some(TrackStart {
                requested: false,
                fade: 0.,
                startup_retries: 0,
                scene: None,
                automatic: false,
            }),
        });
        s.collect_online();
        assert!(s.unavailable.contains(&track.id));
        assert_eq!(s.view.db.requests.len(), 2);
        assert!(s.online.is_none() && s.audio.is_none());
    }

    #[test]
    fn an_online_scene_transition_is_discarded_before_it_can_replace_the_current_track() {
        let mut session = Session::load(Path::new("no-saved-bardwidth-state.json"));
        let playing = Track {
            id: "current-track".into(),
            energy: 1,
            ..Track::default()
        };
        let incoming =
            Track::from_link("https://youtu.be/01234567890", "Boss theme", "", "", 2).unwrap();
        let db = Arc::make_mut(&mut session.view.db);
        db.set_mode(SourceMode::Both);
        db.merge(vec![playing.clone(), incoming.clone()]);
        session.view.current = Some(playing.id.clone());
        let first = Window { handle: 1, pid: 5 };
        session.update_scene_focus(Some(first), None);
        session.view.scene = Some(Situation::Boss);
        session.set_music(Situation::Boss.default_rule(GameGenre::Auto));
        confirm_text_scene(&mut session, Situation::Boss);
        let transition = session.scene_transition().unwrap();
        assert!(session.scene_start_still_fits(transition, &incoming));

        for expired_by in ["menu", "new window", "new content", "play next"] {
            let cancel = Arc::new(AtomicBool::new(false));
            let (_sender, receiver) = mpsc::channel();
            session.online = Some(Online {
                id: incoming.id.clone(),
                state: OnlineState::Fetching(receiver),
                cancel: cancel.clone(),
                start: Some(TrackStart {
                    requested: false,
                    fade: 0.75,
                    startup_retries: 0,
                    scene: Some(transition),
                    automatic: true,
                }),
            });
            match expired_by {
                "menu" => session.view.scene = None,
                "new window" => {
                    session.update_scene_focus(Some(Window { handle: 2, ..first }), None)
                }
                "new content" => {
                    session.scene_content_epoch = transition.content_epoch.wrapping_add(1)
                }
                _ => Arc::make_mut(&mut session.view.db).queue(playing.id.clone(), true),
            }
            session.collect_online();
            assert!(cancel.load(Ordering::Relaxed), "{expired_by}");
            assert!(session.online.is_none());
            assert_eq!(session.view.current.as_ref(), Some(&playing.id));
            assert!(session.unavailable.is_empty());
            session.update_scene_focus(Some(first), None);
            session.view.scene = Some(Situation::Boss);
            confirm_text_scene(&mut session, Situation::Boss);
        }
    }

    #[test]
    fn focused_reads_find_queue_labels_then_return_to_full_gameplay() {
        let mut region = TextRegion::Full;
        for expected in [
            TextRegion::QueueBottom,
            TextRegion::QueueTop,
            TextRegion::Full,
        ] {
            region = next_text_region(GameGenre::Moba, region.viewport(), HudText::Unknown);
            assert_eq!(region, expected);
        }
        for expected in [
            TextRegion::QueueCenter,
            TextRegion::QueueBottom,
            TextRegion::QueueTop,
            TextRegion::Full,
        ] {
            region = next_text_region(GameGenre::Shooter, region.viewport(), HudText::Unknown);
            assert_eq!(region, expected);
        }
        for region in [
            TextRegion::Full,
            TextRegion::QueueBottom,
            TextRegion::QueueTop,
            TextRegion::QueueCenter,
        ] {
            assert_eq!(
                next_text_region(
                    GameGenre::Shooter,
                    region.viewport(),
                    HudText::Scene(Situation::Waiting),
                ),
                region,
            );
            assert_eq!(
                next_text_region(
                    GameGenre::Shooter,
                    region.viewport(),
                    HudText::Scene(Situation::Combat),
                ),
                TextRegion::Full,
            );
        }
    }

    #[test]
    fn simulator_controls_stay_readable_and_resume_scanning_when_closed() {
        assert_eq!(
            next_text_region(
                GameGenre::Simulation,
                TextRegion::Full.viewport(),
                HudText::Unknown
            ),
            TextRegion::LeftControls
        );
        assert_eq!(
            next_text_region(
                GameGenre::Simulation,
                TextRegion::LeftControls.viewport(),
                HudText::Scene(Situation::Menu)
            ),
            TextRegion::LeftControls
        );
        assert_eq!(
            next_text_region(
                GameGenre::Simulation,
                TextRegion::LeftControls.viewport(),
                HudText::Unknown
            ),
            TextRegion::QueueBottom
        );
        assert_eq!(
            next_text_region(
                GameGenre::Simulation,
                TextRegion::LeftControls.viewport(),
                HudText::Scene(Situation::Combat)
            ),
            TextRegion::Full
        );
    }

    #[test]
    fn prepared_waiting_music_is_cancelled_when_the_queue_reading_is_gone() {
        let mut session = Session::load(Path::new("no-saved-bardwidth-waiting-state.json"));
        let playing = Track {
            id: "playing-combat".into(),
            energy: 2,
            ..Track::default()
        };
        let incoming = Track::from_link(
            "https://youtu.be/01234567890",
            "Quiet lobby",
            "",
            "ambient",
            0,
        )
        .unwrap();
        let db = Arc::make_mut(&mut session.view.db);
        db.set_mode(SourceMode::Both);
        db.merge(vec![playing.clone(), incoming.clone()]);
        session.view.current = Some(playing.id.clone());
        session.update_scene_focus(Some(Window { handle: 1, pid: 5 }), None);
        session.view.scene = Some(Situation::Waiting);
        session.set_scene_music(
            Some(Situation::Waiting),
            Situation::Waiting.default_rule(GameGenre::Moba),
        );
        let now = Instant::now();
        session.scene_tracker.observe_text_at(
            now,
            now - Duration::from_millis(200),
            HudText::Scene(Situation::Waiting),
        );
        session.scene_tracker.update_after_capture(
            now,
            None,
            Some(None),
            None,
            crate::scenes::CaptureState::Fresh,
        );
        let context = session.scene_transition().unwrap();
        assert!(session.scene_start_still_fits(context, &incoming));
        let cancel = Arc::new(AtomicBool::new(false));
        let (_sender, result) = mpsc::channel();
        session.online = Some(Online {
            id: incoming.id,
            state: OnlineState::Fetching(result),
            cancel: cancel.clone(),
            start: Some(TrackStart {
                requested: false,
                fade: 2.0,
                startup_retries: 0,
                scene: Some(context),
                automatic: true,
            }),
        });
        let gone = Instant::now();
        session
            .scene_tracker
            .observe_text_at(gone, gone, HudText::Unknown);
        assert_eq!(session.view.scene, Some(Situation::Waiting));
        assert!(!session.scene_start_still_fits(context, &Track::default()));
        session.collect_online();
        assert!(cancel.load(Ordering::Relaxed));
        assert!(session.online.is_none());
        assert_eq!(session.view.current.as_ref(), Some(&playing.id));
    }

    #[test]
    fn surprise_discovery_can_seek_a_better_mood_at_the_same_energy() {
        let mut s = Session::load(Path::new("no-saved-bardwidth-state.json"));
        s.view.energy = 1;
        s.view.mood = Mood::Tense;
        let mismatched = Track {
            energy: 1,
            tagged_mood: Mood::Ambient,
            ..Track::default()
        };
        assert!(!s.should_seek_better_fit(Some(&mismatched)));
        Arc::make_mut(&mut s.view.db).surprise_me = true;
        assert!(s.should_seek_better_fit(Some(&mismatched)));
        let matched = Track {
            tagged_mood: Mood::Tense,
            ..mismatched
        };
        assert!(!s.should_seek_better_fit(Some(&matched)));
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
    fn unnamed_windows_participate_and_same_process_switches_drop_stale_cues() {
        /// Read the scene while the picture of the followed window moves.
        fn seen(session: &mut Session) -> Option<Evidence> {
            session.resolve_scene(CaptureState::Fresh);
            session.action.see(Instant::now(), 0.1);
            session.resolve_scene(CaptureState::Fresh)
        }
        let mut session = Session::load(Path::new("no-saved-bardwidth-state.json"));
        let first = Window { handle: 1, pid: 5 };
        let second = Window { handle: 2, ..first };
        session.update_scene_focus(Some(first), None);
        assert_eq!(session.resolve_scene(CaptureState::Fresh), None);
        assert_eq!(seen(&mut session), Some(Evidence::Action));
        assert_eq!(session.view.scene, Some(Situation::Traversal));
        let now = Instant::now();
        for age in [Duration::from_secs(2), Duration::ZERO] {
            session
                .scene_tracker
                .observe_text(now - age, crate::game_text::HudText::Scene(Situation::Boss));
        }
        session.update_scene_focus(Some(first), None);
        assert_eq!(seen(&mut session), Some(Evidence::Text));
        assert_eq!(session.view.scene, Some(Situation::Boss));
        session.update_scene_focus(Some(second), None);
        assert_eq!(session.resolve_scene(CaptureState::Fresh), None);
        assert_eq!(seen(&mut session), Some(Evidence::Action));
        assert_eq!(session.view.scene, Some(Situation::Traversal));
    }

    #[test]
    fn live_mood_uses_the_first_fresh_cue_before_the_music_is_confirmed() {
        let mut session = Session::load(Path::new("no-saved-live-mood-state.json"));
        session.update_scene_focus(Some(Window { handle: 1, pid: 19 }), None);
        session.scene_genre = GameGenre::Moba;
        session.view.scene = Some(Situation::Traversal);
        session.set_music(SituationRule {
            energy: 1,
            mood: Mood::Any,
        });
        let now = Instant::now();
        session.scene_tracker.observe_text_at(
            now,
            now - Duration::from_millis(900),
            crate::game_text::HudText::Scene(Situation::Boss),
        );
        let decision =
            session
                .scene_tracker
                .update(now, None, Some(None), Some(Situation::Traversal));
        assert_eq!(decision.unwrap().situation, Situation::Traversal);
        session.update_live_reading(Some(Evidence::Action));
        assert_eq!(session.view.live_reading.scene, Some(Situation::Boss));
        assert_eq!(session.view.live_reading.mood, Some(Mood::Epic));
        assert!(session.view.live_reading.provisional);
        assert_eq!(session.view.scene, Some(Situation::Traversal));
        assert_eq!(session.view.energy, 1);

        session.update_scene_focus(Some(Window { handle: 2, pid: 20 }), None);
        session.update_live_reading(None);
        assert!(!session.view.live_reading.active);
        assert!(session.view.live_reading.energy.is_some());
        assert!(!session.view.live_reading.activity.is_empty());
    }

    #[test]
    fn desktop_capture_gaps_and_manual_mode_always_keep_a_current_mood() {
        let mut session = Session::load(Path::new("no-saved-continuous-context-state.json"));
        assert_eq!(session.view.live_reading.energy, Some(0));
        assert!(session.view.live_reading.mood.is_some());
        assert!(!session.view.live_reading.activity.is_empty());
        for evidence in [None, Some(Evidence::Held)] {
            session.update_live_reading(evidence);
            assert!(session.view.live_reading.energy.is_some());
            assert!(session.view.live_reading.mood.is_some());
            assert!(!session.view.live_reading.activity.is_empty());
            assert!(!session.view.live_reading.source.is_empty());
            assert_eq!(session.view.live_reading.scene, None);
        }
        Arc::make_mut(&mut session.view.db).adaptive = false;
        session.view.energy = 2;
        session.update_live_reading(None);
        assert_eq!(session.view.live_reading.energy, Some(2));
        assert_eq!(session.view.live_reading.mood, Some(Mood::Any));
        assert_eq!(session.view.live_reading.activity, "Manual music setting");
        assert!(!session.view.live_reading.provisional);
        Arc::make_mut(&mut session.view.db).adaptive = true;
        session.view.energy = 0;
        session.update_live_reading(Some(Evidence::Fixed));
        assert_eq!(session.view.live_reading.energy, Some(0));
        assert_eq!(
            session.view.live_reading.activity,
            "Game with a fixed music setting"
        );
    }

    #[test]
    fn known_desktop_work_clears_game_cues_and_follows_the_chosen_away_behavior() {
        let mut session = Session::load(Path::new("no-saved-desktop-policy-state.json"));
        session.update_scene_focus(Some(Window { handle: 1, pid: 29 }), None);
        let now = Instant::now();
        session.scene_tracker.observe_text_at(
            now,
            now,
            crate::game_text::HudText::Scene(Situation::Boss),
        );
        let context = crate::desktop_context::classify(
            Some("notepad.exe"),
            Some("Notes.txt - Notepad"),
            false,
            None,
        );
        let intense = SituationRule {
            energy: 2,
            mood: Mood::Epic,
        };
        session.set_scene_music(Some(Situation::Boss), intense);
        session.seen_target = true;
        Arc::make_mut(&mut session.view.db).away = AwayMode::Continue;
        assert!(session.apply_desktop_context(context));
        assert!(session.scene_tracker.live_observation(now).is_none());
        assert!(session.view.scene.is_none());
        assert_eq!(session.desired_music(), intense);
        assert_eq!(LiveReading::desktop(context).activity, "Text editing");

        Arc::make_mut(&mut session.view.db).away = AwayMode::Follow;
        assert!(session.apply_desktop_context(context));
        assert_eq!(session.desired_music().energy, 0);
        assert_eq!(session.desired_music().mood, Mood::Ambient);
        assert!(session.music_scene.is_none());

        Arc::make_mut(&mut session.view.db).away = AwayMode::Continue;
        session.seen_target = false;
        session.set_music(intense);
        assert!(session.apply_desktop_context(context));
        assert_eq!(session.desired_music().energy, 0);
        assert!(!session.apply_desktop_context(DesktopContext::unavailable()));
    }

    #[test]
    fn explicit_game_profiles_and_manual_settings_keep_their_priority_over_desktop_estimates() {
        let mut session = Session::load(Path::new("no-saved-desktop-profile-state.json"));
        let context = crate::desktop_context::classify(Some("chrome.exe"), None, false, None);
        session.scene_profile = Some("chrome.exe".into());
        Arc::make_mut(&mut Arc::make_mut(&mut session.view.db).profiles).insert(
            "chrome.exe".into(),
            SceneSettings {
                profile: GameProfile {
                    genre: GameGenre::Moba,
                    ..GameProfile::default()
                },
                ..SceneSettings::default()
            },
        );
        assert!(!session.apply_desktop_context(context));
        let settings = Arc::make_mut(&mut Arc::make_mut(&mut session.view.db).profiles)
            .get_mut("chrome.exe")
            .unwrap();
        settings.profile.genre = GameGenre::Auto;
        settings.fixed_intensity = Some(2);
        assert!(!session.apply_desktop_context(context));
        Arc::make_mut(&mut session.view.db).adaptive = false;
        assert!(!session.apply_desktop_context(context));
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
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.json");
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
