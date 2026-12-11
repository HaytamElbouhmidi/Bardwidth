//! Bardwidth 0.2.0 | Playback and game sensing run independently of the window.
use crate::{
    audio::Player,
    catalog::{Catalog, SourceMode, genres},
    game::{GameSensor, Intensity, TargetMode, normalize_targets},
    import::{self, LibraryScan, ScanResult, Track},
};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

const FOCUS_FADE_SECONDS: f32 = 0.65;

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

pub enum Command {
    Mode(SourceMode),
    Library(LibraryAction),
    Scanned(Inventory),
    Import(ScanResult),
    Play(String),
    Toggle,
    Next,
    Stop,
    Seek(f32),
    Volume(f32),
    Fade(f32),
    Queue(String, bool),
    Unqueue(String),
    Edit(String, String, u8, Option<f32>),
    Remove(String),
    Dislike(String, bool),
    Block(String, bool),
    Adaptive(bool),
    Target(TargetMode, Vec<String>),
    Away(AwayMode),
    Level(u8),
    ClearNotice,
    Quit,
}

#[derive(Clone, Default)]
pub struct View {
    pub db: Arc<Catalog>,
    pub current: Option<String>,
    pub next: Option<String>,
    pub paused: bool,
    pub away_paused: bool,
    pub away: bool,
    pub targets: Arc<Vec<String>>,
    pub elapsed: f32,
    pub length: f32,
    pub energy: u8,
    pub motion: Option<f32>,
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
            let mut needs_scan = !session.view.db.folders.is_empty();
            let mut refresh = true;
            loop {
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
                if refresh {
                    ctx.request_repaint();
                }
                if session.save_after.is_some_and(|t| t <= Instant::now()) {
                    session.save(&path);
                    *published.lock().unwrap() = session.view.clone();
                    ctx.request_repaint();
                }
                let delay = if session.running() {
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
                    Ok(cmd) => {
                        session.handle(cmd);
                        refresh = true;
                    }
                    Err(RecvTimeoutError::Timeout) => (),
                }
            }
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
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_STATE_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("BardwidthUser"))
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
    file.write_all(&serde_json::to_vec(db)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(staging, path)
}

struct Session {
    view: View,
    audio: Option<Player>,
    sensor: GameSensor,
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
        view.db = Arc::new(db);
        Self {
            read_only: !view.storage_error.is_empty(),
            view,
            audio: None,
            sensor: GameSensor::default(),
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
        self.save_after = Some(Instant::now() + Duration::from_millis(350));
        self.reselect = true;
        self.tried_level = false;
    }
    fn running(&self) -> bool {
        self.view.current.is_some() && !self.view.paused && !self.view.away_paused
    }
    fn pick(&self) -> Option<&Track> {
        self.view
            .db
            .pick(self.view.energy, &self.history, &self.unavailable)
    }
    fn stop(&mut self) {
        self.audio = None;
        self.view.current = None;
        self.view.elapsed = 0.;
        self.view.length = 0.;
        self.view.paused = false;
        self.view.away_paused = false;
    }
    fn start_track(&mut self, song: &Track, requested: bool, fade: f32) -> Result<(), String> {
        let link = song.link().is_some();
        if link {
            self.stop();
        } else {
            if self.audio.is_none() {
                self.audio = Some(Player::new()?);
            }
            let player = self.audio.as_mut().unwrap();
            player.set_volume(self.view.db.volume);
            player.play(&song.path, fade)?;
        }
        self.history.retain(|k| k != &song.id);
        self.history.push_front(song.id.clone());
        self.history.truncate(12);
        self.view.current = Some(song.id.clone());
        self.view.paused = link;
        self.view.away_paused = false;
        self.view.elapsed = 0.;
        self.view.length = song.duration_secs;
        self.requested = requested;
        if !self.view.db.requests.is_empty() {
            Arc::make_mut(&mut self.view.db).played(&song.id);
            self.changed();
        }
        self.level_since = Instant::now();
        self.tried_level = false;
        self.reselect = true;
        Ok(())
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
        self.stop();
        self.reselect = true;
        if self.view.message.is_empty() {
            self.view.message = "No eligible songs. Add music or review your filters.".into();
        }
    }
    fn apply_filters(&mut self) {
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
                .filter(|s| !self.view.db.allowed(s))
            {
                player.cut(&song.path);
            }
        }
    }
    fn set_energy(&mut self, level: u8) {
        if self.view.energy != level {
            self.view.energy = level;
            self.level_since = Instant::now();
            self.tried_level = false;
            self.reselect = true;
        }
    }
    fn handle(&mut self, cmd: Command) {
        use Command::*;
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
                        db.songs
                            .iter()
                            .any(|song| song.path == path && db.allowed(song))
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
            Edit(id, genre, energy, bpm) => {
                Arc::make_mut(db).edit(&id, genre, energy, bpm);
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
                    p.cut(&song.path);
                }
                Arc::make_mut(db).remove(&id);
                self.apply_filters();
            }
            Dislike(id, enabled) => {
                let blocked = &mut Arc::make_mut(db).disliked;
                if enabled {
                    blocked.insert(id);
                } else {
                    blocked.remove(&id);
                }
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
                    self.set_energy(manual);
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
            Level(level) => {
                let settings = Arc::make_mut(db);
                settings.manual = level.min(2);
                settings.adaptive = false;
                self.set_energy(level.min(2));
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
                    let fade = db.fade;
                    let queued = db.requests.iter().any(|r| r.id == id);
                    if let Err(e) = self.start_track(&song, queued, fade) {
                        self.view.message = e;
                    }
                }
                return;
            }
            Next => {
                self.seen_target = false;
                let fade = db.fade;
                self.advance(fade);
                return;
            }
            Toggle => {
                if self.view.current.is_none() {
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
            ClearNotice | Quit | Library(_) => return,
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

    fn tick(&mut self) {
        let active = self.view.db.adaptive;
        let follow = self.seen_target && self.view.db.away == AwayMode::Follow;
        let mode = self.view.db.target_mode.unwrap_or_default();
        let intensity = self.sensor.poll(active, mode, &self.view.targets, follow);
        self.focus_changed(self.sensor.on_target());
        self.view.game = self.sensor.foreground().map(str::to_owned);
        self.view.motion = intensity.map(|_| self.sensor.activity());
        if let Some(level) = intensity {
            self.set_energy(match level {
                Intensity::Low => 0,
                Intensity::Balanced => 1,
                Intensity::High => 2,
            });
        } else {
            self.level_since = Instant::now();
        }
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
        if player.ended() || (length > 0. && self.view.elapsed >= length - overlap) {
            // Let the local track finish before waiting for a browser handoff.
            if !player.ended() && self.pick().is_some_and(|song| song.id.starts_with("yt:")) {
                return;
            }
            self.advance(overlap);
            return;
        }
        if self.requested
            || self.tried_level
            || intensity.is_none()
            || self
                .view
                .db
                .active_requests()
                .find(|request| !self.unavailable.contains(&request.id))
                .is_some_and(|r| r.next)
        {
            return;
        }
        let target = self.view.energy;
        let urgent = target == 2;
        let held = self.level_since.elapsed().as_secs_f32();
        let (minimum_play, minimum_hold) = if urgent { (6., 0.5) } else { (18., 5.) };
        if self.view.elapsed < minimum_play || held < minimum_hold {
            return;
        }
        self.tried_level = true;
        if self.view.track().is_some_and(|s| s.energy == target) {
            return;
        }
        if let Some(candidate) = self.pick()
            && candidate.link().is_none()
            && candidate.energy == target
        {
            self.advance(if urgent { 0.75 } else { fade });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn queued_link_waits_for_user_and_survives_a_reload() {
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
        next.handle(Command::Toggle);
        assert_eq!(next.view.current, Some(song.id.clone()));
        assert!(next.view.paused && next.audio.is_none());
        next.handle(Command::Dislike(song.id, true));
        assert!(next.view.current.is_none());
        next.save(&path);
        assert!(Session::load(&path).view.db.visible.is_empty());
        fs::remove_file(path).unwrap();
    }
}
