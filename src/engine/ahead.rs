//! Bardwidth v0.24.0 | Songs that are read before a game asks for them.

use super::*;
use crate::audio_analysis::{self, Analysis};

/// Between two files in the background, so a large library never keeps a computer busy.
const PAUSE_BETWEEN_FILES: Duration = Duration::from_millis(1_500);
const LOOK_INTERVAL: Duration = Duration::from_millis(500);

enum Work {
    /// Everything that is needed to start this song without a delay.
    Song(Receiver<Result<Analysis, String>>),
    /// Only how energetic it sounds.
    Energy(Receiver<Option<u8>>),
}

struct Task {
    id: String,
    work: Work,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct Ahead {
    task: Option<Task>,
    /// Local songs that can start at once because they were read since the app started.
    ready: BTreeSet<String>,
    /// Files that gave no answer are not read again and again.
    silent: BTreeSet<String>,
    last_file: Option<Instant>,
    last_look: Option<Instant>,
}

impl Ahead {
    pub(super) fn is_ready(&self, id: &str) -> bool {
        self.ready.contains(id)
    }

    pub(super) fn mark_ready(&mut self, id: &str) {
        self.ready.insert(id.to_owned());
    }

    /// A song that is needed now goes first. If it is the one that is being read, the work goes on.
    pub(super) fn hand_over(&mut self, id: &str, start: TrackStart) -> Option<LocalPreparation> {
        let task = self.task.take()?;
        match task.work {
            Work::Song(result) if task.id == id => Some(LocalPreparation {
                id: task.id,
                start,
                result,
                cancel: task.cancel,
            }),
            _ => {
                task.cancel.store(true, Ordering::Relaxed);
                None
            }
        }
    }
}

impl Session {
    pub(super) fn read_ahead(&mut self, now: Instant) {
        self.collect_ahead();
        if self.ahead.task.is_some()
            || self.local_preparation.is_some()
            || self
                .ahead
                .last_look
                .is_some_and(|last| now.saturating_duration_since(last) < LOOK_INTERVAL)
        {
            return;
        }
        self.ahead.last_look = Some(now);
        let song = self.song_to_prepare();
        let whole = song.is_some();
        let song = song.or_else(|| {
            self.ahead
                .last_file
                .is_none_or(|last| now.saturating_duration_since(last) >= PAUSE_BETWEEN_FILES)
                .then(|| self.song_to_measure())
                .flatten()
        });
        let Some((id, path)) = song.map(|song| (song.id.clone(), song.path.clone())) else {
            return;
        };
        self.ahead.last_file = Some(now);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let builder = thread::Builder::new().name("bardwidth-read-ahead".into());
        let started = if whole {
            let (sender, result) = mpsc::sync_channel(1);
            builder
                .spawn(move || {
                    let _ = sender.send(audio_analysis::local(&path, &worker_cancel));
                })
                .map(|_| Work::Song(result))
        } else {
            let (sender, result) = mpsc::sync_channel(1);
            builder
                .spawn(move || {
                    let _ = sender.send(audio_analysis::energy(&path, &worker_cancel));
                })
                .map(|_| Work::Energy(result))
        };
        if let Ok(work) = started {
            self.ahead.task = Some(Task { id, work, cancel });
        }
    }

    /// The next song, or the one for the opposite kind of moment, if it is a file nobody read yet.
    fn song_to_prepare(&self) -> Option<&Track> {
        if !self.running() || self.heard_seconds() < PREFETCH_AFTER_SECONDS {
            return None;
        }
        [self.prefetch_response_candidate(), self.pick()]
            .into_iter()
            .flatten()
            .find(|song| {
                song.video_id().is_none()
                    && !self.ahead.is_ready(&song.id)
                    && !self.ahead.silent.contains(&song.id)
            })
    }

    fn song_to_measure(&self) -> Option<&Track> {
        let db = &self.view.db;
        db.songs
            .iter()
            .find(|song| song.wants_measuring() && !self.ahead.silent.contains(&song.id))
    }

    fn collect_ahead(&mut self) {
        let Some(task) = &self.ahead.task else {
            return;
        };
        let (known, whole) = match &task.work {
            Work::Song(result) => match result.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Ok(analysis)) => {
                    let known = analysis.level.frames > 0;
                    if known {
                        Arc::make_mut(&mut self.view.db).record_analysis(&task.id, analysis);
                    }
                    (known, true)
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => (false, true),
            },
            Work::Energy(result) => match result.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Some(energy)) => {
                    Arc::make_mut(&mut self.view.db).record_energy(&task.id, energy);
                    (true, false)
                }
                Ok(None) | Err(TryRecvError::Disconnected) => (false, false),
            },
        };
        let Some(Task { id, .. }) = self.ahead.task.take() else {
            return;
        };
        if !known {
            self.ahead.silent.insert(id);
        } else if whole {
            self.ahead.mark_ready(&id);
        }
        // A measured energy can change which song fits next.
        self.reselect = true;
        self.view.unmeasured = self
            .view
            .db
            .songs
            .iter()
            .filter(|song| song.wants_measuring() && !self.ahead.silent.contains(&song.id))
            .count();
        if whole || self.view.unmeasured.is_multiple_of(20) {
            self.save_after
                .get_or_insert(Instant::now() + Duration::from_secs(5));
        }
    }
}
