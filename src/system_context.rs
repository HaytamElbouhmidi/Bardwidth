//! Bardwidth v0.24.0 | Scoped OS activity signals without microphone or content recording.

#[cfg(any(windows, test))]
mod calls;
mod controllers;
#[cfg(target_os = "linux")]
mod linux;
pub(crate) mod process;
#[cfg(windows)]
pub(crate) mod windows;

use crate::audio::OutputDevice;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
const STALE_AFTER: Duration = Duration::from_secs(3);
const AUDIBLE_HOLD: Duration = Duration::from_millis(1500);
/// Ten seconds of loudness values. Nothing else about the game's sound is ever kept.
const MAX_GAME_LEVELS: usize = 200;

type GameLevels = Arc<Mutex<VecDeque<(Instant, f32)>>>;

/// Let a game and everything else go first. Only the thread that calls this steps back.
pub fn work_in_the_background() {
    #[cfg(target_os = "linux")]
    // SAFETY: Zero names the calling thread. A failure leaves its priority as it was.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 15);
    }
    #[cfg(windows)]
    // SAFETY: The handle names the calling thread and needs no closing.
    unsafe {
        use ::windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioScope {
    #[default]
    PlaybackOutput,
    AnyOutput,
}

impl AudioScope {
    pub const ALL: [Self; 2] = [Self::PlaybackOutput, Self::AnyOutput];

    pub fn label(self) -> &'static str {
        match self {
            Self::PlaybackOutput => "Bardwidth's playback output",
            Self::AnyOutput => "All audio outputs",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AudioOutput {
    #[default]
    SystemDefault,
    Device(OutputDevice),
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Observation {
    scope: AudioScope,
    output: AudioOutput,
    roots: Vec<PathBuf>,
    generation: u64,
}

#[cfg(target_os = "linux")]
type DefaultOutput = Option<(Option<String>, Instant)>;
#[cfg(target_os = "linux")]
static DEFAULT_OUTPUT: OnceLock<Mutex<DefaultOutput>> = OnceLock::new();

#[cfg(target_os = "linux")]
fn publish_default_output(identity: Option<String>, observed: Instant) {
    if let Ok(mut current) = DEFAULT_OUTPUT.get_or_init(|| Mutex::new(None)).try_lock() {
        *current = Some((identity, observed));
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn default_output_id() -> Option<String> {
    DEFAULT_OUTPUT
        .get()?
        .try_lock()
        .ok()?
        .as_ref()
        .filter(|(_, observed)| observed.elapsed() <= STALE_AFTER)
        .and_then(|(identity, _)| identity.clone())
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub observed: Option<Instant>,
    pub locked: Option<bool>,
    pub suspended: Option<bool>,
    pub idle_seconds: Option<u64>,
    pub controller_status: String,
    pub other_audio_active: Option<bool>,
    pub communications_active: Option<bool>,
    pub suspend_generation: u64,
    pub resume_generation: u64,
    pub status: String,
}

impl Snapshot {
    fn fresh_at(mut self, now: Instant) -> Self {
        if self
            .observed
            .is_none_or(|observed| now.saturating_duration_since(observed) > STALE_AFTER)
        {
            self.locked = None;
            self.suspended = None;
            self.idle_seconds = None;
            self.controller_status = "Controller activity is unavailable or still starting.".into();
            self.other_audio_active = None;
            self.communications_active = None;
            self.status = "System activity is unavailable or still starting.".into();
        }
        self
    }
}

pub struct Watcher {
    shared: Arc<Mutex<(Snapshot, u64, u64)>>,
    stop: Arc<AtomicBool>,
    game_process: Arc<AtomicU64>,
    observation: Arc<Mutex<Observation>>,
    requested_generation: Arc<AtomicU64>,
    last_read: RefCell<(Snapshot, u64, u64)>,
    game_levels: GameLevels,
}

impl Watcher {
    #[cfg(test)]
    pub fn inert() -> Self {
        Self {
            shared: Arc::new(Mutex::new((Snapshot::default(), 0, 0))),
            stop: Arc::new(AtomicBool::new(false)),
            game_process: Arc::new(AtomicU64::new(0)),
            observation: Arc::new(Mutex::new(Observation::default())),
            requested_generation: Arc::new(AtomicU64::new(0)),
            last_read: RefCell::new((Snapshot::default(), 0, 0)),
            game_levels: GameLevels::default(),
        }
    }

    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new((Snapshot::default(), 0, 0)));
        let stop = Arc::new(AtomicBool::new(false));
        let game_process = Arc::new(AtomicU64::new(0));
        let observation = Arc::new(Mutex::new(Observation::default()));
        let requested_generation = Arc::new(AtomicU64::new(0));
        let worker_shared = shared.clone();
        let worker_stop = stop.clone();
        let worker_game = game_process.clone();
        let worker_observation = observation.clone();
        let game_levels = GameLevels::default();
        let worker_levels = game_levels.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("bardwidth-system-context".into())
            .spawn(move || {
                watch(
                    worker_shared,
                    worker_stop,
                    worker_game,
                    worker_observation,
                    worker_levels,
                )
            })
            && let Ok(mut snapshot) = shared.lock()
        {
            snapshot.0.status = format!("System activity could not start. {error}");
        }
        Self {
            shared,
            stop,
            game_process,
            observation,
            requested_generation,
            last_read: RefCell::new((Snapshot::default(), 0, 0)),
            game_levels,
        }
    }

    /// Loudness of the followed game's own sound since the last call, about 20 values a second.
    pub fn take_game_levels(&self) -> Vec<(Instant, f32)> {
        self.game_levels
            .try_lock()
            .map(|mut levels| levels.drain(..).collect())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub fn hear_game(&self, at: Instant, level: f32) {
        self.game_levels.lock().unwrap().push_back((at, level));
    }

    pub fn set_game_process(&self, process: Option<u32>, game_context: bool) {
        self.game_process.store(
            u64::from(process.unwrap_or(0)) | (u64::from(game_context) << 32),
            Relaxed,
        );
    }

    pub fn set_game_roots(&self, roots: &[PathBuf]) {
        let roots: Vec<_> = roots.iter().take(16).cloned().collect();
        if let Ok(mut observation) = self.observation.lock()
            && observation.roots != roots
        {
            observation.roots = roots;
            observation.generation = observation.generation.wrapping_add(1);
            self.requested_generation
                .store(observation.generation, Relaxed);
        }
    }

    pub fn set_audio_output(&self, scope: AudioScope, output: AudioOutput) {
        if let Ok(mut observation) = self.observation.lock()
            && (observation.scope != scope || observation.output != output)
        {
            observation.scope = scope;
            observation.output = output;
            observation.generation = observation.generation.wrapping_add(1);
            self.requested_generation
                .store(observation.generation, Relaxed);
        }
    }

    pub fn poll(&self) -> Snapshot {
        if let Ok(snapshot) = self.shared.try_lock() {
            self.last_read.replace(snapshot.clone());
        }
        let (snapshot, observed_game, observed_generation) = self.last_read.borrow().clone();
        let mut snapshot = snapshot.fresh_at(Instant::now());
        if observed_game != self.game_process.load(Relaxed)
            || observed_generation != self.requested_generation.load(Relaxed)
        {
            snapshot.other_audio_active = None;
            snapshot.status.push_str(
                " Waiting for audio observation of the selected output and game context.",
            );
        }
        snapshot
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

#[derive(Default)]
struct ActivityHold {
    last_active: Option<Instant>,
}

impl ActivityHold {
    fn observe(&mut self, now: Instant, active: Option<bool>) -> Option<bool> {
        match active {
            Some(true) => {
                self.last_active = Some(now);
                Some(true)
            }
            Some(false) => Some(
                self.last_active
                    .is_some_and(|last| now.saturating_duration_since(last) < AUDIBLE_HOLD),
            ),
            None => {
                self.last_active = None;
                None
            }
        }
    }
}

fn watch(
    shared: Arc<Mutex<(Snapshot, u64, u64)>>,
    stop: Arc<AtomicBool>,
    game_process: Arc<AtomicU64>,
    observation: Arc<Mutex<Observation>>,
    game_levels: GameLevels,
) {
    #[cfg(windows)]
    let mut native = windows::Native::new();
    #[cfg(target_os = "linux")]
    let mut native = linux::Native::new();
    let mut hold = ActivityHold::default();
    let mut last_game = 0;
    let mut last_observation = Observation::default();
    let mut controllers = controllers::Watcher::new();
    while !stop.load(Relaxed) {
        let began = Instant::now();
        let game = game_process.load(Relaxed);
        let settings = observation
            .lock()
            .map(|value| value.clone())
            .unwrap_or_else(|_| last_observation.clone());
        if game != last_game || settings.generation != last_observation.generation {
            hold = ActivityHold::default();
            if game != last_game
                && let Ok(mut levels) = game_levels.lock()
            {
                levels.clear();
            }
            last_game = game;
        }
        let process = (game as u32 != 0).then_some(game as u32);
        #[cfg(any(windows, target_os = "linux"))]
        native.configure(process, &settings.roots, settings.scope, &settings.output);
        last_observation = settings;
        #[cfg(any(windows, target_os = "linux"))]
        let mut snapshot = native.poll();
        #[cfg(not(any(windows, target_os = "linux")))]
        let mut snapshot = Snapshot {
            status: "System activity is unavailable on this platform.".into(),
            ..Snapshot::default()
        };
        snapshot.observed = Some(Instant::now());
        controllers.observe(&mut snapshot, began);
        if game >> 32 != 0 && process.is_none() {
            snapshot.other_audio_active = None;
            snapshot.status.push_str(
                " Other audio is unclassified because the game's process is unavailable.",
            );
        }
        snapshot.other_audio_active = hold.observe(began, snapshot.other_audio_active);
        if let Ok(mut current) = shared.lock() {
            *current = (snapshot, game, last_observation.generation);
        }
        let mut loudest = None::<f32>;
        let mut window = Instant::now();
        while !stop.load(Relaxed) && began.elapsed() < POLL_INTERVAL {
            #[cfg(windows)]
            native.pump();
            #[cfg(any(windows, target_os = "linux"))]
            if let Some(level) = native.game_level() {
                loudest = Some(loudest.map_or(level, |previous| previous.max(level)));
            }
            if window.elapsed() >= crate::action::SOUND_INTERVAL {
                window = Instant::now();
                if let Some(level) = loudest.take()
                    && let Ok(mut levels) = game_levels.lock()
                {
                    if levels.len() >= MAX_GAME_LEVELS {
                        levels.pop_front();
                    }
                    levels.push_back((window, level));
                }
            }
            // Short reads catch single shots. Without a game there is nothing to listen for.
            std::thread::sleep(Duration::from_millis(if process.is_some() {
                15
            } else {
                25
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_signal_never_becomes_observed_silence() {
        let now = Instant::now();
        let mut hold = ActivityHold::default();
        assert_eq!(hold.observe(now, None), None);
        assert_eq!(hold.observe(now, Some(false)), Some(false));
        assert_eq!(hold.observe(now, Some(true)), Some(true));
        assert_eq!(hold.observe(now + Duration::from_millis(500), None), None);
        assert_eq!(
            hold.observe(now + Duration::from_millis(600), Some(false)),
            Some(false)
        );
    }

    #[test]
    fn brief_audio_gaps_do_not_pump_the_music_gain() {
        let now = Instant::now();
        let mut hold = ActivityHold::default();
        assert_eq!(hold.observe(now, Some(true)), Some(true));
        assert_eq!(
            hold.observe(now + Duration::from_secs(1), Some(false)),
            Some(true)
        );
        assert_eq!(hold.observe(now + AUDIBLE_HOLD, Some(false)), Some(false));
    }

    #[test]
    fn stale_signals_clear_without_losing_lifecycle_generations() {
        let now = Instant::now();
        let current = Snapshot {
            observed: Some(now),
            locked: Some(false),
            suspended: Some(false),
            idle_seconds: Some(15),
            other_audio_active: Some(false),
            communications_active: Some(true),
            resume_generation: 2,
            ..Snapshot::default()
        };
        assert_eq!(
            current.clone().fresh_at(now).communications_active,
            Some(true)
        );
        let stale = current.fresh_at(now + STALE_AFTER + Duration::from_millis(1));
        assert_eq!(stale.locked, None);
        assert_eq!(stale.other_audio_active, None);
        assert_eq!(stale.communications_active, None);
        assert_eq!(stale.idle_seconds, None);
        assert_eq!(stale.resume_generation, 2);
    }

    #[test]
    fn switching_game_identity_invalidates_only_unattributed_audio() {
        let watcher = Watcher::inert();
        *watcher.shared.lock().unwrap() = (
            Snapshot {
                observed: Some(Instant::now()),
                other_audio_active: Some(true),
                communications_active: Some(true),
                locked: Some(false),
                ..Snapshot::default()
            },
            0,
            0,
        );
        assert_eq!(watcher.poll().other_audio_active, Some(true));
        watcher.set_game_process(Some(417), true);
        let snapshot = watcher.poll();
        assert_eq!(snapshot.other_audio_active, None);
        assert_eq!(snapshot.communications_active, Some(true));
        assert_eq!(snapshot.locked, Some(false));
    }

    #[test]
    fn changed_route_scope_and_install_roots_invalidate_only_media_attribution() {
        let watcher = Watcher::inert();
        let snapshot = Snapshot {
            observed: Some(Instant::now()),
            other_audio_active: Some(true),
            communications_active: Some(true),
            locked: Some(false),
            ..Snapshot::default()
        };
        *watcher.shared.lock().unwrap() = (snapshot.clone(), 0, 0);
        watcher.set_audio_output(AudioScope::PlaybackOutput, AudioOutput::Unavailable);
        let unavailable = watcher.poll();
        assert_eq!(unavailable.other_audio_active, None);
        assert_eq!(unavailable.communications_active, Some(true));
        assert_eq!(unavailable.locked, Some(false));
        let generation = watcher.requested_generation.load(Relaxed);
        *watcher.shared.lock().unwrap() = (snapshot.clone(), 0, generation);
        assert_eq!(watcher.poll().other_audio_active, Some(true));
        watcher.set_game_roots(&[PathBuf::from("/games/current")]);
        assert_eq!(watcher.poll().other_audio_active, None);
        let generation = watcher.requested_generation.load(Relaxed);
        *watcher.shared.lock().unwrap() = (snapshot, 0, generation);
        watcher.set_audio_output(AudioScope::AnyOutput, AudioOutput::Unavailable);
        assert_eq!(watcher.poll().other_audio_active, None);
    }

    #[test]
    fn read_contention_does_not_replay_a_lifecycle_event() {
        let watcher = Watcher::inert();
        *watcher.shared.lock().unwrap() = (
            Snapshot {
                observed: Some(Instant::now()),
                resume_generation: 3,
                locked: Some(false),
                ..Snapshot::default()
            },
            0,
            0,
        );
        assert_eq!(watcher.poll().resume_generation, 3);
        let _publishing = watcher.shared.lock().unwrap();
        let snapshot = watcher.poll();
        assert_eq!(snapshot.resume_generation, 3);
        assert_eq!(snapshot.locked, Some(false));
    }

    #[test]
    #[ignore = "Requires a live desktop session and audio server"]
    fn live_system_watcher_observes_without_blocking_or_recording_content() {
        let began = Instant::now();
        let watcher = Watcher::new();
        watcher.set_game_process(None, false);
        let mut snapshot = watcher.poll();
        while snapshot.observed.is_none() && began.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(25));
            snapshot = watcher.poll();
        }
        assert!(snapshot.observed.is_some(), "{}", snapshot.status);
        let worker_lifetime = watcher.stop.clone();
        let dropping = Instant::now();
        drop(watcher);
        assert!(dropping.elapsed() < Duration::from_millis(100));
        while Arc::strong_count(&worker_lifetime) > 1 && dropping.elapsed() < Duration::from_secs(2)
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            Arc::strong_count(&worker_lifetime),
            1,
            "The OS worker did not finish after cancellation"
        );
        eprintln!("System activity support: {snapshot:?}");
    }
}
