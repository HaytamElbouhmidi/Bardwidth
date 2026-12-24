//! Bardwidth v0.25.0 | Load YouTube playlists, choose their songs and play nothing else.

use super::*;
use crate::catalog::{PlaylistOrder, SavedPlaylist};

pub struct PlaylistImport {
    pub(super) id: String,
    pub(super) token: Arc<AtomicBool>,
    pub(super) result: Result<youtube_playlist::Playlist, String>,
}

/// What a listener can do with a saved playlist.
pub enum PlaylistChange {
    /// Set or remove the check marks of these songs.
    Check(Vec<String>, bool),
    /// The songs in the order the listener wants.
    Arrange(Vec<String>),
    /// Go back to the order on YouTube.
    YouTubeOrder,
    Order(PlaylistOrder),
    /// Let songs play although the music filters leave them out, or apply the filters again.
    LetThrough(bool),
    Remove,
    Restore(usize, Box<SavedPlaylist>),
}

impl PlaylistChange {
    /// What the change means for the saved playlist.
    pub(crate) fn apply(self, db: &mut Catalog, id: &str) {
        match self {
            Self::Check(songs, keep) => db.check_playlist_songs(id, &songs, keep),
            Self::Arrange(songs) => db.arrange_playlist(id, &songs),
            Self::YouTubeOrder => db.restore_youtube_order(id),
            Self::Order(order) => db.set_playlist_order(id, order),
            Self::LetThrough(true) => db.let_playlist_through(id),
            Self::LetThrough(false) => db.filter_playlist(id),
            Self::Remove => {
                db.remove_playlist(id);
            }
            Self::Restore(index, playlist) => db.restore_playlist(index, *playlist),
        }
    }
}

impl Session {
    pub(super) fn begin_playlist(&mut self, raw: &str, tx: Sender<Command>) {
        self.view.playlist_error.clear();
        let id = match youtube_playlist::playlist_link(raw) {
            Ok(id) => id,
            Err(error) => {
                self.view.playlist_error = error.into();
                return;
            }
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
                    result,
                }));
            });
        if let Err(error) = spawned {
            self.view.importing_playlist = false;
            self.view.playlist_error = format!("Could not start loading the playlist. {error}");
        } else {
            self.playlist_import = Some(token);
        }
    }

    pub(super) fn cancel_playlist(&mut self) {
        if let Some(token) = self.playlist_import.take() {
            token.store(true, Ordering::Relaxed);
        }
        self.view.importing_playlist = false;
    }

    /// Save a loaded playlist. Nothing plays or waits in the queue until the listener says so.
    pub(super) fn apply_playlist(&mut self, import: PlaylistImport) {
        if !self
            .playlist_import
            .as_ref()
            .is_some_and(|token| Arc::ptr_eq(token, &import.token))
        {
            return;
        }
        self.cancel_playlist();
        let list = match import.result {
            Ok(list) => list,
            Err(error) => {
                self.view.playlist_error = error;
                return;
            }
        };
        let db = Arc::make_mut(&mut self.view.db);
        let ids: Vec<_> = list.tracks.iter().map(|song| song.id.clone()).collect();
        let new_tracks: Vec<_> = list
            .tracks
            .into_iter()
            .filter(|song| db.find(&song.id).is_none())
            .collect();
        db.merge(new_tracks);
        db.save_playlist(import.id.clone(), list.title.clone(), ids);
        let count = |count: usize| format!("{count} {}", if count == 1 { "song" } else { "songs" });
        let total = db
            .playlist(&import.id)
            .map_or(0, |saved| saved.track_ids.len());
        let mut message = format!("{} is ready with {}.", list.title, count(total));
        if list.beyond > 0 {
            message
                .push_str(" That is the first part. Bardwidth reads 1,000 entries of a playlist.");
        }
        if list.skipped > 0 {
            message.push_str(&format!(" {} cannot be played.", count(list.skipped)));
        }
        self.view.message = message;
        self.apply_filters();
        self.changed();
    }

    pub(super) fn apply_playlist_selection(
        &mut self,
        id: &str,
        tracks: &[String],
        action: PlaylistAction,
    ) {
        let count = Arc::make_mut(&mut self.view.db).apply_playlist_selection(id, tracks, action);
        if count == 0 {
            self.view.message = "None of the checked songs can be used for that.".into();
            return;
        }
        if matches!(action, PlaylistAction::Like | PlaylistAction::Dislike) {
            self.apply_filters();
        }
        let noun = if count == 1 { "song" } else { "songs" };
        self.view.message = match action {
            PlaylistAction::Like => format!("Liked {count} {noun}."),
            PlaylistAction::Dislike => format!("Disliked {count} {noun}."),
            PlaylistAction::QueueNext => format!("{count} {noun} play next, in your order."),
            PlaylistAction::QueueAdaptive => {
                format!("{count} {noun} added to the queue. Each one plays when it fits.")
            }
        };
        self.changed();
    }

    pub(super) fn change_playlist(&mut self, id: &str, change: PlaylistChange) {
        self.view.message.clear();
        let db = Arc::make_mut(&mut self.view.db);
        let plays_alone = db.only().is_some_and(|playlist| playlist.id == id);
        change.apply(db, id);
        // Exceptions decide which songs count as playable.
        self.apply_filters();
        if plays_alone {
            self.forget_automatic_starts();
        }
        self.changed();
    }

    /// Songs that were prepared for another way of choosing must not start by themselves.
    fn forget_automatic_starts(&mut self) {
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
        if self
            .online
            .as_ref()
            .is_some_and(|task| task.start.is_none_or(|start| start.automatic))
        {
            self.cancel_online();
        }
        if self.discovery.is_some() && !self.can_discover() {
            self.cancel_discovery();
        }
        self.view.auto_queue.clear();
        self.reselect = true;
    }

    /// Start a playlist and play nothing else until the listener ends it.
    pub(super) fn play_only(&mut self, id: Option<String>) {
        self.view.message.clear();
        let db = Arc::make_mut(&mut self.view.db);
        let Some(id) = id else {
            db.play_everything();
            // Whoever wants other music does not want silence after this song.
            db.auto_queue = true;
            self.forget_automatic_starts();
            self.changed();
            return;
        };
        if !db.play_only(&id) {
            self.view.message = "None of the checked songs can play right now.".into();
            return;
        }
        self.unavailable.clear();
        self.forget_automatic_starts();
        self.changed();
        let in_order = self.view.db.plays_in_order();
        let current = self.view.current.clone();
        if let Some(current) = current.filter(|_| self.running()) {
            // A song of this playlist goes on when it is the first one, or when it fits anyway.
            let first = self
                .view
                .db
                .next_in_order(&self.unavailable)
                .is_some_and(|song| song.id == current);
            if self.view.db.is_playlist_song(&current) && (first || !in_order) {
                Arc::make_mut(&mut self.view.db).note_playlist_song(&current);
                return;
            }
            self.acknowledge_play();
            self.advance(self.view.db.fade);
        } else {
            self.stop();
            self.acknowledge_play();
            self.start_from_context();
        }
    }

    /// Whether the playlist that plays alone leads to this song next. In a short playlist that can
    /// be a song from a moment ago, or the current one again.
    pub(super) fn playlist_leads_to(&self, id: &str) -> bool {
        self.view.db.only().is_some() && self.pick().is_some_and(|next| next.id == id)
    }

    /// Whether a playlist song that was chosen before it was loaded should still start. Without
    /// an answer the rules for all music decide.
    pub(super) fn still_wanted_in_playlist(&self, song: &Track) -> Option<bool> {
        let db = &self.view.db;
        db.only()?;
        if self.playlist_leads_to(&song.id) {
            return Some(true);
        }
        if db.plays_in_order() {
            return Some(false);
        }
        // Silence is worse than a song that sounds different from what its title promised.
        let silent =
            self.view.current.is_none() || self.audio.as_ref().is_some_and(|player| player.ended());
        let again = self
            .view
            .current
            .as_deref()
            .is_some_and(|current| db.recording_key(current) == db.recording_key(&song.id));
        (silent && !again && db.automatic_eligible(song) && !self.unavailable.contains(&song.id))
            .then_some(true)
    }

    /// The next song while a playlist plays alone. Songs the listener asked for come first.
    pub(super) fn pick_from_playlist(&self) -> Option<&Track> {
        let db = &self.view.db;
        if db.plays_in_order() {
            return db
                .request_that_is_due(self.desired_music(), &self.unavailable)
                .or_else(|| db.next_in_order(&self.unavailable));
        }
        self.pick_candidate(&self.unavailable, &self.selection_history())
            .filter(|song| {
                self.view
                    .current
                    .as_deref()
                    .is_none_or(|current| db.recording_key(current) != db.recording_key(&song.id))
            })
            // One song, or a playlist whose other songs cannot be loaded, plays again.
            .or_else(|| db.next_in_order(&self.unavailable))
    }

    pub(super) fn playlist_suggestions(&self) -> Option<Vec<String>> {
        self.view.db.plays_in_order().then(|| {
            self.view
                .db
                .upcoming_in_order(&self.unavailable, AUTO_QUEUE_LENGTH)
        })
    }
}
