//! Bardwidth v0.25.0 | Songs that are read before a game asks for them.

use super::*;
use crate::audio_analysis::{self, Analysis};

/// Between two files in the background, so a large library never keeps a computer busy.
const PAUSE_BETWEEN_FILES: Duration = Duration::from_millis(400);
/// The same while a game runs, which needs the computer more.
const PAUSE_IN_A_GAME: Duration = Duration::from_millis(1_500);
const LOOK_INTERVAL: Duration = Duration::from_millis(250);
/// Between two songs of a playlist that are loaded only to hear them.
const PAUSE_BETWEEN_DOWNLOADS: Duration = Duration::from_secs(20);
/// Between two tries to find a fitting song among those nobody has heard yet.
const PAUSE_BETWEEN_TRIES: Duration = Duration::from_secs(10);
/// The songs that play first are loaded first.
const LISTEN_AFTER_SECONDS: f32 = 10.0;
/// Answers are entered into the library together, because every entry sorts the next songs anew.
const ENTER_TOGETHER: usize = 16;
const ENTER_AFTER: Duration = Duration::from_secs(10);
/// A game changes its mind quickly. The last songs from YouTube stay in memory, so none of them is
/// loaded again each time a moment comes back.
const SHELF_SONGS: usize = 6;
const SHELF_BYTES: usize = 48 * 1024 * 1024;

enum Work {
    /// Everything that is needed to start this song without a delay.
    Song(Receiver<Result<Analysis, String>>),
    /// Only how energetic it sounds.
    Energy(Receiver<Option<u8>>),
    /// The same for a YouTube song of the playlist that plays alone.
    Online(Online),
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
    /// How often a file gave no answer. It is not read again and again.
    failed: BTreeMap<String, u8>,
    measured: Vec<(String, u8)>,
    measured_since: Option<Instant>,
    /// The song that was needed last comes first.
    shelf: VecDeque<(String, youtube::Clip)>,
    last_download: Option<Instant>,
    last_try: Option<Instant>,
    last_file: Option<Instant>,
    last_look: Option<Instant>,
}

impl Ahead {
    pub(super) fn is_ready(&self, id: &str) -> bool {
        self.ready.contains(id)
    }

    /// The first failure can come from a busy computer. The second one is the file.
    fn gave_up(&self, id: &str) -> bool {
        self.failed.get(id).is_some_and(|times| *times >= 2)
    }

    fn note_failure(&mut self, id: String) {
        let times = self.failed.entry(id).or_default();
        *times = times.saturating_add(1);
    }

    #[cfg(test)]
    pub(super) fn is_busy(&self) -> bool {
        self.task.is_some()
    }

    #[cfg(test)]
    pub(super) fn reading(&self) -> Option<&str> {
        self.task.as_ref().map(|task| task.id.as_str())
    }

    pub(super) fn mark_ready(&mut self, id: &str) {
        self.ready.insert(id.to_owned());
    }

    pub(super) fn listen_to(&mut self, online: Online, now: Instant) {
        self.last_download = Some(now);
        self.task = Some(Task {
            id: online.id.clone(),
            cancel: online.cancel.clone(),
            work: Work::Online(online),
        });
    }

    /// Many songs with an unknown energy can turn out not to fit. They are not loaded one after
    /// the other without a pause, because YouTube would soon refuse them all.
    pub(super) fn may_try_another(&self, now: Instant) -> bool {
        self.last_try
            .is_none_or(|last| now.saturating_duration_since(last) >= PAUSE_BETWEEN_TRIES)
    }

    pub(super) fn note_try(&mut self, now: Instant) {
        self.last_try = Some(now);
        self.last_download = Some(now);
    }

    /// Remember a song that has arrived.
    pub(super) fn keep(&mut self, id: &str, clip: &youtube::Clip) {
        self.shelf.retain(|(kept, _)| kept != id);
        self.shelf.push_front((id.to_owned(), clip.clone()));
        self.shelf.truncate(SHELF_SONGS);
        let mut bytes = 0;
        // The newest song always stays.
        let fit = self
            .shelf
            .iter()
            .take_while(|(_, clip)| {
                let room = bytes < SHELF_BYTES;
                bytes += clip.size();
                room && bytes <= SHELF_BYTES
            })
            .count();
        self.shelf.truncate(fit.max(1));
    }

    /// The song that is needed now, when it was loaded a while ago or is on its way already.
    pub(super) fn take_online(&mut self, id: &str) -> Option<Online> {
        if let Some(place) = self.shelf.iter().position(|(kept, _)| kept == id) {
            let kept = self.shelf.remove(place)?;
            let clip = kept.1.clone();
            self.shelf.push_front(kept);
            return Some(Online {
                id: id.to_owned(),
                state: OnlineState::Ready(Some(clip)),
                cancel: Arc::default(),
                start: None,
            });
        }
        match self.task.take()? {
            Task {
                id: loading,
                work: Work::Online(online),
                ..
            } if loading == id => Some(online),
            other => {
                self.task = Some(other);
                None
            }
        }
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
    /// `plan` says that it is time to choose upcoming songs again.
    pub(super) fn read_ahead(&mut self, now: Instant, plan: bool) {
        self.collect_ahead(now);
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
        if plan && let Some(song) = self.song_to_hear(now) {
            if let Ok(online) = Self::online_task(song, None) {
                self.ahead.listen_to(online, now);
            }
            return;
        }
        let song = plan.then(|| self.song_to_prepare()).flatten();
        let whole = song.is_some();
        let pause = if self.view.game.is_some() {
            PAUSE_IN_A_GAME
        } else {
            PAUSE_BETWEEN_FILES
        };
        let rested = self
            .ahead
            .last_file
            .is_none_or(|last| now.saturating_duration_since(last) >= pause);
        let song = song.or_else(|| rested.then(|| self.songs_to_measure().next()).flatten());
        let Some((id, path)) = song.map(|song| (song.id.clone(), song.path.clone())) else {
            // Every file was read, so nothing is left to wait for.
            if rested && self.view.unmeasured > 0 {
                self.enter_measured();
            }
            return;
        };
        self.ahead.last_file = Some(now);
        if !whole && self.view.unmeasured == 0 {
            self.view.unmeasured = self.songs_to_measure().count();
        }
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
                    && !self.ahead.gave_up(&song.id)
            })
    }

    /// A song can only match a game when Bardwidth knows how it sounds. This is for a playlist
    /// that plays alone and for songs that wait in the queue for a fitting moment.
    pub(super) fn song_to_hear(&self, now: Instant) -> Option<&Track> {
        let fetching = |task: &Option<Online>| {
            task.as_ref()
                .is_some_and(|task| matches!(task.state, OnlineState::Fetching(_)))
        };
        let db = &self.view.db;
        if !db.follows_moments()
            || !self.running()
            || self.heard_seconds() < LISTEN_AFTER_SECONDS
            || !self.retries.can_attempt(now)
            || fetching(&self.online)
            || fetching(&self.lookahead)
            || self
                .ahead
                .last_download
                .is_some_and(|last| now.saturating_duration_since(last) < PAUSE_BETWEEN_DOWNLOADS)
        {
            return None;
        }
        let waiting = db
            .active_requests()
            .filter(|request| !request.next)
            .filter_map(|request| db.playable(&request.id))
            .filter(|song| !song.energy_is_known());
        db.only()
            .into_iter()
            .flat_map(|playlist| db.songs_to_hear(playlist))
            .chain(waiting)
            .find(|song| {
                song.video_id().is_some()
                    && !self.unavailable.contains(&song.id)
                    && !self.ahead.gave_up(&song.id)
            })
    }

    fn songs_to_measure(&self) -> impl Iterator<Item = &Track> {
        self.view.db.songs.iter().filter(|song| {
            song.wants_measuring()
                && !self.ahead.gave_up(&song.id)
                && !self.ahead.measured.iter().any(|(id, _)| *id == song.id)
        })
    }

    /// Put the measured energies into the library.
    fn enter_measured(&mut self) {
        self.ahead.measured_since = None;
        let measured = std::mem::take(&mut self.ahead.measured);
        if !measured.is_empty() {
            Arc::make_mut(&mut self.view.db).record_energies(&measured);
            // Another song can fit better now.
            self.reselect = true;
            self.save_after
                .get_or_insert(Instant::now() + Duration::from_secs(5));
        }
        self.view.unmeasured = self.songs_to_measure().count();
    }

    fn collect_ahead(&mut self, now: Instant) {
        let Some(task) = &self.ahead.task else {
            return;
        };
        match &task.work {
            Work::Song(result) => {
                let analysis = match result.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Ok(Ok(analysis)) => Some(analysis).filter(|read| read.level.frames > 0),
                    Ok(Err(_)) | Err(TryRecvError::Disconnected) => None,
                };
                let Some(Task { id, .. }) = self.ahead.task.take() else {
                    return;
                };
                if let Some(analysis) = analysis {
                    Arc::make_mut(&mut self.view.db).record_analysis(&id, analysis);
                    self.ahead.mark_ready(&id);
                    self.reselect = true;
                    self.save_after
                        .get_or_insert(Instant::now() + Duration::from_secs(5));
                } else {
                    self.ahead.note_failure(id);
                }
            }
            Work::Online(online) => {
                let OnlineState::Fetching(result) = &online.state else {
                    self.ahead.task = None;
                    return;
                };
                let result = match result.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Ok(result) => result,
                    Err(TryRecvError::Disconnected) => Err("The stream helper stopped.".into()),
                };
                let Some(Task { id, .. }) = self.ahead.task.take() else {
                    return;
                };
                match result {
                    Ok(clip) => {
                        self.ahead.keep(&id, &clip);
                        let db = Arc::make_mut(&mut self.view.db);
                        db.record_analysis(&id, clip.analysis.clone());
                        db.record_details(&id, &clip.details);
                        // A song without a clear energy is not loaded again and again.
                        self.ahead.failed.insert(id, 2);
                        self.reselect = true;
                        self.save_after
                            .get_or_insert(Instant::now() + Duration::from_secs(5));
                    }
                    Err(error) => {
                        self.retries.failed(&id, &error, now);
                        if !error.recoverable() {
                            self.unavailable.insert(id.clone());
                            self.reselect = true;
                        }
                        self.ahead.note_failure(id);
                    }
                }
            }
            Work::Energy(result) => {
                let energy = match result.try_recv() {
                    Err(TryRecvError::Empty) => return,
                    Ok(energy) => energy,
                    Err(TryRecvError::Disconnected) => None,
                };
                let Some(Task { id, .. }) = self.ahead.task.take() else {
                    return;
                };
                if let Some(energy) = energy {
                    self.ahead.measured.push((id, energy));
                } else {
                    self.ahead.note_failure(id);
                }
                let since = *self.ahead.measured_since.get_or_insert(now);
                if self.ahead.measured.len() >= ENTER_TOGETHER
                    || now.saturating_duration_since(since) >= ENTER_AFTER
                {
                    self.enter_measured();
                }
            }
        }
    }
}
