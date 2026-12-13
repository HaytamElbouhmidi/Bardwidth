//! Bardwidth v0.15.0 | Private OS activity signals without microphone or content recording.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
pub(crate) mod windows;

use std::cell::RefCell;
#[cfg(target_os = "linux")]
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
const STALE_AFTER: Duration = Duration::from_secs(3);
const AUDIBLE_HOLD: Duration = Duration::from_millis(1500);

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
            self.other_audio_active = None;
            self.communications_active = None;
            self.status = "System activity is unavailable or still starting.".into();
        }
        self
    }
}

pub struct Watcher {
    shared: Arc<Mutex<(Snapshot, u64)>>,
    stop: Arc<AtomicBool>,
    game_process: Arc<AtomicU64>,
    last_read: RefCell<(Snapshot, u64)>,
}

impl Watcher {
    #[cfg(test)]
    pub fn inert() -> Self {
        Self {
            shared: Arc::new(Mutex::new((Snapshot::default(), 0))),
            stop: Arc::new(AtomicBool::new(false)),
            game_process: Arc::new(AtomicU64::new(0)),
            last_read: RefCell::new((Snapshot::default(), 0)),
        }
    }

    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new((Snapshot::default(), 0)));
        let stop = Arc::new(AtomicBool::new(false));
        let game_process = Arc::new(AtomicU64::new(0));
        let worker_shared = shared.clone();
        let worker_stop = stop.clone();
        let worker_game = game_process.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("bardwidth-system-context".into())
            .spawn(move || watch(worker_shared, worker_stop, worker_game))
            && let Ok(mut snapshot) = shared.lock()
        {
            snapshot.0.status = format!("System activity could not start. {error}");
        }
        Self {
            shared,
            stop,
            game_process,
            last_read: RefCell::new((Snapshot::default(), 0)),
        }
    }

    pub fn set_game_process(&self, process: Option<u32>, game_context: bool) {
        self.game_process.store(
            u64::from(process.unwrap_or(0)) | (u64::from(game_context) << 32),
            Relaxed,
        );
    }

    pub fn poll(&self) -> Snapshot {
        if let Ok(snapshot) = self.shared.try_lock() {
            self.last_read.replace(snapshot.clone());
        }
        let (snapshot, observed_game) = self.last_read.borrow().clone();
        let mut snapshot = snapshot.fresh_at(Instant::now());
        if observed_game != self.game_process.load(Relaxed) {
            snapshot.other_audio_active = None;
            snapshot
                .status
                .push_str(" Waiting for audio observation of the current game context.");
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

fn watch(shared: Arc<Mutex<(Snapshot, u64)>>, stop: Arc<AtomicBool>, game_process: Arc<AtomicU64>) {
    #[cfg(windows)]
    let mut native = windows::Native::new();
    #[cfg(target_os = "linux")]
    let mut native = linux::Native::new();
    let mut hold = ActivityHold::default();
    let mut last_game = 0;
    while !stop.load(Relaxed) {
        let began = Instant::now();
        let game = game_process.load(Relaxed);
        if game != last_game {
            hold = ActivityHold::default();
            last_game = game;
        }
        let process = (game as u32 != 0).then_some(game as u32);
        #[cfg(any(windows, target_os = "linux"))]
        native.set_game_process(process);
        #[cfg(any(windows, target_os = "linux"))]
        let mut snapshot = native.poll();
        #[cfg(not(any(windows, target_os = "linux")))]
        let mut snapshot = Snapshot {
            status: "System activity is unavailable on this platform.".into(),
            ..Snapshot::default()
        };
        snapshot.observed = Some(Instant::now());
        if game >> 32 != 0 && process.is_none() {
            snapshot.other_audio_active = None;
            snapshot.status.push_str(
                " Other audio is unclassified because the game's process is unavailable.",
            );
        }
        snapshot.other_audio_active = hold.observe(began, snapshot.other_audio_active);
        if let Ok(mut current) = shared.lock() {
            *current = (snapshot, game);
        }
        while !stop.load(Relaxed) && began.elapsed() < POLL_INTERVAL {
            #[cfg(windows)]
            native.pump();
            std::thread::sleep(Duration::from_millis(25));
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
        );
        assert_eq!(watcher.poll().other_audio_active, Some(true));
        watcher.set_game_process(Some(417), true);
        let snapshot = watcher.poll();
        assert_eq!(snapshot.other_audio_active, None);
        assert_eq!(snapshot.communications_active, Some(true));
        assert_eq!(snapshot.locked, Some(false));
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
