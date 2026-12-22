//! Bardwidth v0.22.0 | Listener choices, the play trail and YouTube searches made on request.

use super::{Session, TrackStart};
use crate::{
    catalog::{MAX_BLOCKED_WORDS, SourceMode},
    import::Track,
    music_evidence::Version,
    music_reference::key,
    song_language::LanguagePreferences,
    youtube_playlist,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::Duration,
};

/// Previous restarts a song that has played this long. A second press goes back.
const RESTART_AFTER: f32 = 4.0;
const MAX_TRAIL: usize = 60;

/// Songs in the order they started, so Previous and Next can walk through them.
#[derive(Default)]
pub(super) struct Trail {
    songs: Vec<String>,
    at: usize,
}

impl Trail {
    /// Follow what really started. A chosen song can load slowly, fail or be replaced.
    pub(super) fn started(&mut self, id: &str) {
        if self.songs.get(self.at).is_some_and(|song| song == id) {
            return;
        }
        if self.at > 0 && self.songs[self.at - 1] == id {
            self.at -= 1;
        } else if self.songs.get(self.at + 1).is_some_and(|song| song == id) {
            self.at += 1;
        } else {
            self.songs.truncate(self.at + 1);
            self.songs.push(id.to_owned());
            if self.songs.len() > MAX_TRAIL {
                self.songs.remove(0);
            }
            self.at = self.songs.len() - 1;
        }
    }

    /// Forget songs that can no longer play, without losing the current place.
    fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        let at = self.at;
        let mut index = 0;
        let mut removed = 0;
        self.songs.retain(|song| {
            let kept = index == at || keep(song);
            removed += usize::from(!kept && index < at);
            index += 1;
            kept
        });
        self.at = at - removed;
    }

    fn earlier(&self) -> Option<&String> {
        self.at
            .checked_sub(1)
            .and_then(|index| self.songs.get(index))
    }

    fn current(&self) -> Option<&String> {
        self.songs.get(self.at)
    }

    fn later(&self) -> Option<&String> {
        self.songs.get(self.at + 1)
    }
}

/// Results of a search the listener typed. Nothing is saved until they choose a song.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub query: String,
    pub songs: Vec<Track>,
    pub error: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoundUse {
    Play,
    Next,
    Save,
}

pub(super) struct Finding {
    query: String,
    result: Receiver<Result<Vec<Track>, String>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Finding {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Session {
    /// Start a song the listener picked. Their other filters still apply and are explained.
    pub(super) fn play_chosen(&mut self, id: &str, reason: &'static str) {
        self.retry_intent = None;
        self.view.retry_message.clear();
        self.view.playback_error.clear();
        self.seen_target = false;
        self.unavailable.remove(id);
        let Some(song) = self.view.db.playable(id).cloned() else {
            if let Some(block) = self
                .view
                .db
                .find(id)
                .and_then(|song| self.view.db.block(song))
            {
                self.view.message = block.message().into();
            }
            return;
        };
        self.resume_seek = None;
        self.view.paused = false;
        self.view.away_paused = false;
        let fade = self.view.db.fade;
        self.acknowledge_play();
        self.reconnect_screen_for_play();
        self.cancel_discovery();
        let start = TrackStart {
            requested: false,
            fade,
            startup_retries: 0,
            scene: None,
            automatic: false,
        };
        self.selection_origin = Some(reason);
        if let Err(error) = self.start_track(&song, true, start) {
            self.view.playback_error.clone_from(&error);
            self.view.message = error;
        }
        self.selection_origin = None;
    }

    pub(super) fn previous(&mut self) {
        if self.view.current.is_some() && self.view.elapsed > RESTART_AFTER && self.view.seekable {
            self.seek_to(0.0);
            return;
        }
        let db = Arc::clone(&self.view.db);
        self.trail.retain(|id| db.playable(id).is_some());
        let target = if self.view.current.is_none() {
            self.trail.current()
        } else {
            self.trail.earlier()
        };
        if let Some(id) = target.cloned() {
            self.play_chosen(&id, "You went back to this song");
        } else if self.view.seekable {
            self.seek_to(0.0);
        }
    }

    /// Return to a song that Previous left. New requests keep their priority.
    pub(super) fn go_forward(&mut self) -> bool {
        if self.view.current.is_none()
            || self.view.pending_playback
            || self.view.db.active_requests().next().is_some()
        {
            return false;
        }
        let db = Arc::clone(&self.view.db);
        self.trail.retain(|id| db.playable(id).is_some());
        let Some(id) = self.trail.later().cloned() else {
            return false;
        };
        self.play_chosen(&id, "You returned to this song");
        true
    }

    pub(super) fn publish_trail(&mut self) {
        self.view.can_go_back = if self.view.current.is_none() {
            self.trail.current().is_some()
        } else {
            self.trail.earlier().is_some()
        };
    }

    pub(super) fn seek_to(&mut self, seconds: f32) {
        if let Some(player) = &mut self.audio
            && let Err(error) = player.seek(Duration::from_secs_f32(seconds.max(0.0)))
        {
            self.view.message = error;
        }
        self.remember_playback();
    }

    /// Apply a new automatic choice to upcoming music. The current song keeps playing.
    fn choices_changed(&mut self) {
        self.cancel_discovery();
        self.last_discovery = None;
        self.apply_filters();
        let unwanted = |id: &str| {
            let db = &self.view.db;
            !db.requests.iter().any(|request| request.id == id)
                && db
                    .find(id)
                    .is_some_and(|song| db.automatic_exclusion(song).is_some())
        };
        if self
            .lookahead
            .as_ref()
            .is_some_and(|task| unwanted(&task.id))
        {
            self.lookahead = None;
        }
        self.changed();
    }

    pub(super) fn set_song_language(&mut self, preferences: LanguagePreferences) {
        if self.view.db.language != preferences {
            Arc::make_mut(&mut self.view.db).language = preferences;
            self.choices_changed();
        }
    }

    pub(super) fn skip_version(&mut self, version: Version, skip: bool) {
        let versions = &mut Arc::make_mut(&mut self.view.db).skipped_versions;
        let changed = if skip {
            versions.insert(version)
        } else {
            versions.remove(&version)
        };
        if changed {
            self.choices_changed();
        }
    }

    pub(super) fn block_words(&mut self, value: &str, block: bool) {
        let words = &mut Arc::make_mut(&mut self.view.db).blocked_words;
        let mut changed = false;
        if block {
            for word in value.split(',').map(str::trim) {
                let name = key(word);
                if name.is_empty() || word.chars().count() > 60 {
                    continue;
                }
                if words.len() >= MAX_BLOCKED_WORDS {
                    self.view.message = format!("You can block up to {MAX_BLOCKED_WORDS} words.");
                    break;
                }
                if !words.iter().any(|known| key(known) == name) {
                    changed |= words.insert(word.to_owned());
                }
            }
        } else {
            changed = words.remove(value);
        }
        if changed {
            self.choices_changed();
        }
    }

    pub(super) fn block_channel(&mut self, song: &str) {
        if Arc::make_mut(&mut self.view.db)
            .block_channel(song)
            .is_some()
        {
            self.choices_changed();
        }
    }

    pub(super) fn unblock_channel(&mut self, channel: &str) {
        Arc::make_mut(&mut self.view.db).unblock_channel(channel);
        self.choices_changed();
    }

    /// Keep one mislabeled upload out of automatic picks and move on when it is playing.
    pub(super) fn wrong_music(&mut self, id: &str, wrong: bool) {
        let playing = self.view.current.as_deref() == Some(id);
        if !Arc::make_mut(&mut self.view.db).set_unsuitable(id, wrong) {
            return;
        }
        self.choices_changed();
        if wrong && playing {
            self.advance(self.view.db.fade);
        }
    }

    pub(super) fn find_music(&mut self, query: &str) {
        let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        self.finding = None;
        self.view.finding = false;
        // Nothing is asked while Music source is local. The page offers to turn YouTube on.
        if query.is_empty() || self.view.db.mode == SourceMode::Personal {
            self.view.found = Arc::default();
            return;
        }
        let mut found = Found {
            query: query.clone(),
            ..Found::default()
        };
        let (send, result) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let text = query.clone();
        // A pasted link means that exact video, not a search for its address.
        let linked = Track::from_link(&query, "Song", "", "", 1)
            .and_then(|song| song.video_id().map(str::to_owned));
        if thread::Builder::new()
            .name("bardwidth-music-search".into())
            .spawn(move || {
                let _ = send.send(match linked {
                    Some(id) => {
                        youtube_playlist::look_up(&id, &worker_cancel).map(|song| vec![song])
                    }
                    None => youtube_playlist::search_on_request(&text, &worker_cancel),
                });
            })
            .is_err()
        {
            found.error = "The search could not start. Try again.".into();
            self.view.found = Arc::new(found);
            return;
        }
        self.finding = Some(Finding {
            query,
            result,
            cancel,
        });
        self.view.finding = true;
        self.view.found = Arc::new(found);
    }

    pub(super) fn collect_found(&mut self) {
        let Some(finding) = &self.finding else {
            return;
        };
        let result = match finding.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("The search stopped early. Try again.".into()),
        };
        let query = finding.query.clone();
        self.finding = None;
        self.view.finding = false;
        let (songs, error) = match result {
            Ok(songs) => (songs, String::new()),
            Err(error) => (Vec::new(), error),
        };
        self.view.found = Arc::new(Found {
            query,
            songs,
            error,
        });
    }

    /// A chosen result plays right away. Only Save adds it to the library.
    pub(super) fn use_found(&mut self, song: Track, choice: FoundUse) {
        let id = song.id.clone();
        if choice == FoundUse::Save {
            let title = song.title.clone();
            let added = Arc::make_mut(&mut self.view.db).merge(vec![song]);
            self.view.message = if added == 0 {
                format!("{title} is in your library.")
            } else {
                format!("Saved {title} to your library.")
            };
            self.changed();
            return;
        }
        if self.view.db.find(&id).is_none() {
            if let Some(block) = self.view.db.block(&song) {
                self.view.message = block.message().into();
                return;
            }
            self.add_discovered(vec![song]);
        }
        if choice == FoundUse::Play {
            self.play_chosen(&id, "You chose this song");
        } else {
            Arc::make_mut(&mut self.view.db).queue(id, true);
            self.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine::Command,
        song_language::{Language, LanguageMode},
    };

    #[test]
    fn the_trail_goes_back_and_forward_until_something_new_starts() {
        let mut trail = Trail::default();
        for id in ["one", "two", "three"] {
            trail.started(id);
        }
        assert_eq!(trail.earlier().unwrap(), "two");
        trail.started("two");
        trail.started("two");
        assert_eq!(trail.earlier().unwrap(), "one");
        assert_eq!(trail.later().unwrap(), "three");
        trail.started("three");
        assert!(trail.later().is_none());
        trail.started("two");
        trail.started("four");
        assert_eq!(trail.songs, ["one", "two", "four"]);
        assert!(trail.later().is_none());
        trail.retain(|id| id != "one" && id != "four");
        assert_eq!(
            trail.songs,
            ["two", "four"],
            "the current song keeps its place"
        );
        assert_eq!(trail.earlier().unwrap(), "two");
        for index in 0..MAX_TRAIL * 2 {
            trail.started(&format!("song {index}"));
        }
        assert_eq!(trail.songs.len(), MAX_TRAIL);
        assert_eq!(trail.at, MAX_TRAIL - 1);
    }

    fn session(name: &str, songs: Vec<Track>) -> Session {
        let path = std::env::temp_dir()
            .join(format!("bardwidth-listening-{name}-{}", std::process::id()))
            .join("library.json");
        let mut session = Session::load(&path);
        let db = Arc::make_mut(&mut session.view.db);
        db.merge(songs);
        session.view.library_writable = false;
        session.read_only = true;
        session
    }

    fn local(id: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("Song {id}"),
            artist: "Example artist".into(),
            path: format!("/sample/{id}.flac").into(),
            duration_secs: 200.0,
            ..Track::default()
        }
    }

    fn online(id: &str, title: &str, channel: &str) -> Track {
        Track {
            id: format!("yt:{id}"),
            title: title.into(),
            artist: channel.into(),
            duration_secs: 200.0,
            ..Track::default()
        }
    }

    #[test]
    fn previous_and_next_walk_the_trail_and_requests_come_first() {
        let mut session = session("trail", ["a", "b", "c"].map(local).to_vec());
        for id in ["a", "b"] {
            session.trail.started(id);
        }
        session.view.current = Some("b".into());
        session.publish_trail();
        assert!(session.view.can_go_back);
        session.handle(Command::Previous);
        assert_eq!(session.local_preparation.as_ref().unwrap().id, "a");
        // The song is still loading, so the trail has not moved yet.
        assert_eq!(session.trail.current().unwrap(), "b");
        session.local_preparation = None;
        session.view.pending_playback = false;
        session.trail.started("a");
        session.view.current = Some("a".into());
        Arc::make_mut(&mut session.view.db).queue("c".into(), true);
        assert!(!session.go_forward(), "a request plays before the trail");
        Arc::make_mut(&mut session.view.db).requests.clear();
        assert!(session.go_forward());
        assert_eq!(session.local_preparation.as_ref().unwrap().id, "b");
    }

    #[test]
    fn a_blocked_choice_explains_itself_and_changes_nothing() {
        let mut session = session("blocked", vec![local("a")]);
        Arc::make_mut(&mut session.view.db).set_mode(SourceMode::YouTube);
        session.handle(Command::Play("a".into()));
        assert!(session.local_preparation.is_none());
        assert!(
            session.view.message.contains("Music source"),
            "{}",
            session.view.message
        );
    }

    #[test]
    fn listener_choices_are_saved_limited_and_reversible() {
        let song = online("abcdefghij0", "Night Song", "Example Channel");
        let mut session = session("choices", vec![song.clone()]);
        Arc::make_mut(&mut session.view.db).set_mode(SourceMode::Both);
        session.handle(Command::SongLanguage(LanguagePreferences {
            mode: LanguageMode::Except,
            languages: [Language::Hindi].into_iter().collect(),
        }));
        assert!(!session.view.db.language.allows(Some(Language::Hindi)));
        session.handle(Command::SkipVersion(Version::Covers, true));
        assert!(session.view.db.skipped_versions.contains(&Version::Covers));
        session.handle(Command::SkipVersion(Version::Covers, false));
        assert!(!session.view.db.skipped_versions.contains(&Version::Covers));
        session.handle(Command::BlockWord(
            "Lyrics, lyrics ,  8D audio,,!".into(),
            true,
        ));
        assert_eq!(session.view.db.blocked_words.len(), 2);
        session.handle(Command::BlockWord("8D audio".into(), false));
        assert_eq!(session.view.db.blocked_words.len(), 1);
        for index in 0..MAX_BLOCKED_WORDS * 2 {
            session.handle(Command::BlockWord(format!("word{index}"), true));
        }
        assert_eq!(session.view.db.blocked_words.len(), MAX_BLOCKED_WORDS);
        assert!(session.view.message.contains("up to"));
        session.handle(Command::BlockChannel(song.id.clone()));
        assert!(session.view.db.playable(&song.id).is_none());
        let channel = session
            .view
            .db
            .blocked_channels
            .keys()
            .next()
            .unwrap()
            .clone();
        session.handle(Command::UnblockChannel(channel));
        assert!(session.view.db.playable(&song.id).is_some());
        session.handle(Command::WrongMusic(song.id.clone(), true));
        assert!(session.view.db.automatic_exclusion(&song).is_some());
        assert!(
            session.view.db.playable(&song.id).is_some(),
            "it can still be chosen"
        );
        session.handle(Command::WrongMusic(song.id.clone(), false));
        assert!(session.view.db.automatic_exclusion(&song).is_none());
    }

    #[test]
    fn searches_wait_for_a_choice_before_anything_is_stored() {
        let mut session = session("search", Vec::new());
        Arc::make_mut(&mut session.view.db).set_mode(SourceMode::Personal);
        session.handle(Command::FindMusic("  night   song ".into()));
        assert!(session.finding.is_none() && !session.view.finding);
        assert!(session.view.found.query.is_empty() && session.view.found.error.is_empty());
        Arc::make_mut(&mut session.view.db).set_mode(SourceMode::Both);
        let (send, result) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        session.finding = Some(Finding {
            query: "night song".into(),
            result,
            cancel: Arc::clone(&cancel),
        });
        session.view.finding = true;
        let song = online("abcdefghij1", "Night Song", "Example Channel");
        send.send(Ok(vec![song.clone()])).unwrap();
        session.collect_found();
        assert_eq!(session.view.found.songs.len(), 1);
        assert!(
            session.view.db.songs.is_empty(),
            "results are not saved by themselves"
        );
        session.handle(Command::UseFound(Box::new(song.clone()), FoundUse::Next));
        assert_eq!(session.view.db.requests.len(), 1);
        assert!(session.view.db.snapshot_for_storage().songs.is_empty());
        session.handle(Command::UseFound(Box::new(song.clone()), FoundUse::Save));
        assert_eq!(session.view.db.snapshot_for_storage().songs.len(), 1);
        session.handle(Command::FindMusic(String::new()));
        assert!(session.view.found.query.is_empty());
        assert!(
            cancel.load(Ordering::Relaxed),
            "a finished search is released"
        );
        let (_send, result) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        session.finding = Some(Finding {
            query: "night song".into(),
            result,
            cancel: Arc::clone(&cancel),
        });
        session.view.finding = true;
        session.handle(Command::Mode(SourceMode::Personal));
        assert!(
            cancel.load(Ordering::Relaxed) && !session.view.finding,
            "choosing local music stops a running search"
        );
    }
}
