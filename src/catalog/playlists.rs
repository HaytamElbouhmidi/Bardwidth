//! Bardwidth v0.25.0 | Saved playlists, the songs a listener keeps, and playing only from one.

use super::*;

/// The order of a playlist that plays alone or goes to the queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaylistOrder {
    /// The song that fits the game best.
    #[default]
    Game,
    /// One song after the other, the way the listener arranged them.
    Mine,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedPlaylist {
    pub id: String,
    pub title: String,
    /// In the order of the listener.
    pub track_ids: Vec<String>,
    /// Songs without a check mark.
    pub left_out: BTreeSet<String>,
    pub order: PlaylistOrder,
    /// The order on YouTube, remembered once the listener arranged the songs.
    pub on_youtube: Vec<String>,
}

impl SavedPlaylist {
    /// The songs with a check mark, in the order of the listener.
    pub fn kept(&self) -> impl DoubleEndedIterator<Item = &String> + Clone {
        self.track_ids
            .iter()
            .filter(|id| !self.left_out.contains(*id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistAction {
    Like,
    Dislike,
    QueueNext,
    QueueAdaptive,
}

/// Why checked songs of a playlist cannot play, with the reasons a listener can answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldBack {
    /// Outside the categories, languages or versions the listener chose. They can be let through.
    pub filters: usize,
    /// The music source is set to local files.
    pub source: usize,
    /// Streaming-safe music is on, and the song has no verified permission.
    pub streaming: usize,
    /// A blocked channel or genre.
    pub blocked: usize,
}

impl Catalog {
    pub fn playlist(&self, id: &str) -> Option<&SavedPlaylist> {
        self.playlists.iter().find(|playlist| playlist.id == id)
    }

    fn playlist_mut(&mut self, id: &str) -> Option<&mut SavedPlaylist> {
        Arc::make_mut(&mut self.playlists)
            .iter_mut()
            .find(|playlist| playlist.id == id)
    }

    /// Save what YouTube returned. Loading the same playlist again keeps check marks and an own
    /// order, and new songs join at the end.
    pub fn save_playlist(&mut self, id: String, title: String, mut track_ids: Vec<String>) {
        let mut members = HashSet::new();
        track_ids.retain(|id| self.find(id).is_some() && members.insert(id.clone()));
        Arc::make_mut(&mut self.discovered).retain(|id| !members.contains(id));
        if let Some(existing) = self.playlist_mut(&id) {
            existing.title = title;
            existing.left_out.retain(|id| members.contains(id));
            if existing.on_youtube.is_empty() {
                existing.track_ids = track_ids;
            } else {
                let known: HashSet<_> = existing.track_ids.iter().cloned().collect();
                existing.track_ids.retain(|id| members.contains(id));
                existing
                    .track_ids
                    .extend(track_ids.iter().filter(|id| !known.contains(*id)).cloned());
                existing.on_youtube = track_ids;
            }
        } else {
            Arc::make_mut(&mut self.playlists).push(SavedPlaylist {
                id,
                title,
                track_ids,
                ..SavedPlaylist::default()
            });
        }
        self.refresh_members();
    }

    /// Take a playlist off the list. Its songs stay in the library.
    pub fn remove_playlist(&mut self, id: &str) -> Option<(usize, SavedPlaylist)> {
        let index = self
            .playlists
            .iter()
            .position(|playlist| playlist.id == id)?;
        let removed = Arc::make_mut(&mut self.playlists).remove(index);
        if self.only_playlist.as_deref() == Some(id) {
            self.play_everything();
        }
        self.forget_unused_exceptions();
        Some((index, removed))
    }

    /// Put a removed playlist back, without songs that left the library in the meantime.
    pub fn restore_playlist(&mut self, index: usize, mut playlist: SavedPlaylist) {
        if self.playlist(&playlist.id).is_none() {
            playlist.track_ids.retain(|id| self.find(id).is_some());
            playlist.on_youtube.retain(|id| self.find(id).is_some());
            playlist.left_out.retain(|id| self.find(id).is_some());
            let playlists = Arc::make_mut(&mut self.playlists);
            playlists.insert(index.min(playlists.len()), playlist);
        }
    }

    pub fn check_playlist_songs(&mut self, id: &str, songs: &[String], keep: bool) {
        let Some(playlist) = self.playlist_mut(id) else {
            return;
        };
        let members: HashSet<_> = playlist.track_ids.iter().cloned().collect();
        for song in songs.iter().filter(|song| members.contains(*song)) {
            if keep {
                playlist.left_out.remove(song);
            } else {
                playlist.left_out.insert(song.clone());
            }
        }
        self.forget_unused_exceptions();
        self.refresh_members();
    }

    /// Put the songs of a playlist in the order of `wanted`. Songs it does not name keep their
    /// places at the end.
    pub fn arrange_playlist(&mut self, id: &str, wanted: &[String]) {
        let Some(playlist) = self.playlist_mut(id) else {
            return;
        };
        let place: HashMap<_, _> = wanted
            .iter()
            .enumerate()
            .map(|(index, id)| (id.as_str(), index))
            .collect();
        let mut arranged = playlist.track_ids.clone();
        arranged.sort_by_key(|id| place.get(id.as_str()).copied().unwrap_or(usize::MAX));
        if arranged == playlist.track_ids {
            return;
        }
        let before = std::mem::replace(&mut playlist.track_ids, arranged);
        if playlist.on_youtube.is_empty() {
            playlist.on_youtube = before;
        } else if playlist.on_youtube == playlist.track_ids {
            playlist.on_youtube.clear();
        }
    }

    pub fn restore_youtube_order(&mut self, id: &str) {
        if let Some(playlist) = self.playlist_mut(id)
            && !playlist.on_youtube.is_empty()
        {
            playlist.track_ids = std::mem::take(&mut playlist.on_youtube);
        }
    }

    pub fn set_playlist_order(&mut self, id: &str, order: PlaylistOrder) {
        if let Some(playlist) = self.playlist_mut(id) {
            playlist.order = order;
        }
    }

    /// Play nothing but this playlist until the listener ends it.
    pub fn play_only(&mut self, id: &str) -> bool {
        let playable = self
            .playlist(id)
            .is_some_and(|playlist| playlist.kept().any(|song| self.can_play_alone(song)));
        if playable {
            // The playlist brings these songs by itself, in the arrangement that counts now.
            self.requests
                .retain(|request| request.playlist.as_deref() != Some(id));
            self.only_playlist = Some(id.to_owned());
            self.playlist_song = None;
            self.refresh_members();
        }
        playable
    }

    pub fn play_everything(&mut self) {
        self.only_playlist = None;
        self.playlist_song = None;
        self.refresh_members();
    }

    /// The playlist that plays alone.
    pub fn only(&self) -> Option<&SavedPlaylist> {
        self.playlist(self.only_playlist.as_deref()?)
    }

    /// Whether one song follows the other the way the listener arranged them.
    pub fn plays_in_order(&self) -> bool {
        self.only()
            .is_some_and(|playlist| playlist.order == PlaylistOrder::Mine)
    }

    /// Whether Bardwidth goes on by itself when a song ends.
    pub fn continues(&self) -> bool {
        self.auto_queue || self.only().is_some()
    }

    /// Whether what happens in a game may change the music.
    pub fn follows_moments(&self) -> bool {
        match self.only() {
            Some(playlist) => playlist.order == PlaylistOrder::Game,
            None => self.auto_queue && self.auto_queue_mode == AutoQueueMode::Context,
        }
    }

    fn can_play_alone(&self, id: &str) -> bool {
        self.playable(id).is_some_and(|song| {
            self.let_through.contains(id) || self.automatic_exclusion(song).is_none()
        })
    }

    /// What keeps a song from starting by itself right now. The playlist that plays alone may
    /// hold songs the listener let through.
    pub fn keeps_out(&self, song: &Track) -> Option<Exclusion> {
        if self.only().is_some() && self.let_through.contains(&song.id) {
            return None;
        }
        self.automatic_exclusion(song)
    }

    /// The checked songs after the one that played last, in the order of the listener. After the
    /// end of the list it starts over. A song that lost its check mark still marks the place.
    fn following<'a, 'b>(
        &'a self,
        unavailable: &'b BTreeSet<String>,
    ) -> impl Iterator<Item = &'a Track> + use<'a, 'b> {
        let playlist = self.only();
        let songs = playlist.map_or(&[][..], |playlist| &playlist.track_ids);
        let start = self
            .playlist_song
            .as_ref()
            .and_then(|last| songs.iter().position(|id| id == last))
            .map_or(0, |index| index + 1);
        let count = songs.len();
        (0..count)
            .map(move |step| &songs[(start + step) % count])
            .filter(move |id| {
                playlist.is_some_and(|playlist| !playlist.left_out.contains(*id))
                    && !unavailable.contains(*id)
                    && self.can_play_alone(id)
            })
            .filter_map(|id| self.find(id))
    }

    pub fn next_in_order(&self, unavailable: &BTreeSet<String>) -> Option<&Track> {
        self.following(unavailable).next()
    }

    pub fn upcoming_in_order(&self, unavailable: &BTreeSet<String>, limit: usize) -> Vec<String> {
        self.following(unavailable)
            .take(limit)
            .map(|song| song.id.clone())
            .collect()
    }

    /// Whether a song belongs to the playlist that plays alone.
    pub fn is_playlist_song(&self, id: &str) -> bool {
        self.members.contains(id)
    }

    /// Remember where the playlist goes on, also after a restart. A song from elsewhere or
    /// without a check mark says nothing about what comes next.
    pub fn note_playlist_song(&mut self, id: &str) {
        if self.members.contains(id) {
            self.playlist_song = Some(id.to_owned());
        }
    }

    pub(super) fn refresh_members(&mut self) {
        if self.only().is_none() {
            // The playlist can be gone, for example after a backup was restored.
            self.only_playlist = None;
            self.playlist_song = None;
        }
        self.members = Arc::new(
            self.only()
                .map(|playlist| playlist.kept().cloned().collect())
                .unwrap_or_default(),
        );
    }

    /// Count the checked songs that cannot play, by the reason a listener can do something about.
    pub fn held_back(&self, playlist: &SavedPlaylist) -> HeldBack {
        let mut held = HeldBack::default();
        for song in playlist.kept().filter_map(|id| self.find(id)) {
            let count = match self.block(song) {
                None if self.can_play_alone(&song.id) => continue,
                None | Some(Block::NotLiked | Block::Category | Block::GameMusic) => {
                    &mut held.filters
                }
                Some(Block::Source) => &mut held.source,
                Some(Block::Streaming) => &mut held.streaming,
                Some(Block::Disliked) => continue,
                Some(Block::Channel | Block::Genre) => &mut held.blocked,
            };
            *count += 1;
        }
        held
    }

    /// Let the checked songs of a playlist play although the music filters leave them out.
    pub fn let_playlist_through(&mut self, id: &str) {
        let Some(playlist) = self.playlist(id) else {
            return;
        };
        let songs: Vec<_> = playlist
            .kept()
            .filter(|id| {
                self.find(id).is_some_and(|song| {
                    !self.passes_filters(song) || self.automatic_exclusion(song).is_some()
                })
            })
            .cloned()
            .collect();
        self.let_through.extend(songs);
    }

    pub fn is_let_through(&self, id: &str) -> bool {
        self.let_through.contains(id)
    }

    /// The checked songs that can play and whose sound is still unknown.
    pub fn songs_to_hear<'a>(
        &'a self,
        playlist: &'a SavedPlaylist,
    ) -> impl Iterator<Item = &'a Track> {
        playlist
            .kept()
            .filter(|id| self.can_play_alone(id))
            .filter_map(|id| self.find(id))
            .filter(|song| !song.energy_is_known())
    }

    /// Whether any checked song of a playlist was let through.
    pub fn has_exceptions(&self, playlist: &SavedPlaylist) -> bool {
        playlist.kept().any(|id| self.let_through.contains(id))
    }

    /// Apply the music filters to a playlist again.
    pub fn filter_playlist(&mut self, id: &str) {
        let Some(playlist) = self.playlist(id) else {
            return;
        };
        let songs: Vec<_> = playlist.track_ids.clone();
        for song in songs {
            self.let_through.remove(&song);
        }
    }

    /// An exception ends with the last check mark of its song.
    fn forget_unused_exceptions(&mut self) {
        if self.let_through.is_empty() {
            return;
        }
        let kept: HashSet<_> = self
            .playlists
            .iter()
            .flat_map(SavedPlaylist::kept)
            .cloned()
            .collect();
        self.let_through.retain(|id| kept.contains(id));
    }

    pub fn apply_playlist_selection(
        &mut self,
        playlist_id: &str,
        selected_ids: &[String],
        action: PlaylistAction,
    ) -> usize {
        let Some(playlist) = self.playlist(playlist_id) else {
            return 0;
        };
        let mut selected: HashSet<_> = selected_ids.iter().map(String::as_str).collect();
        let ordered_ids: Vec<_> = playlist
            .track_ids
            .iter()
            .filter(|id| selected.remove(id.as_str()))
            .cloned()
            .collect();
        match action {
            PlaylistAction::QueueNext => {
                return self.queue_playlist(playlist_id, &ordered_ids, true);
            }
            PlaylistAction::QueueAdaptive => {
                return self.queue_playlist(playlist_id, &ordered_ids, false);
            }
            PlaylistAction::Like | PlaylistAction::Dislike => {}
        }

        // Visible playlist members can be rated while playback filters are active.
        let reactions: Vec<_> = ordered_ids
            .into_iter()
            .filter_map(|id| {
                let song = self.find(&id).filter(|song| !self.is_disliked(song))?;
                Some((id, tagged_id(&song.artist, &song.title)))
            })
            .collect();
        let count = reactions.len();
        if count == 0 {
            return 0;
        }
        if action == PlaylistAction::Like {
            Arc::make_mut(&mut self.liked).extend(reactions);
        } else {
            let ids: HashSet<_> = reactions.iter().map(|(id, _)| id.as_str()).collect();
            let keys: HashSet<_> = reactions
                .iter()
                .filter_map(|(_, key)| key.as_deref())
                .collect();
            Arc::make_mut(&mut self.liked).retain(|id, key| {
                !ids.contains(id.as_str()) && key.as_deref().is_none_or(|key| !keys.contains(key))
            });
            self.disliked
                .extend(reactions.into_iter().map(|(id, _)| id));
        }
        self.refresh();
        count
    }

    #[cfg(test)]
    pub fn queue_playlist_next(&mut self, ordered_ids: &[String]) -> usize {
        self.queue_playlist("sample", ordered_ids, true)
    }

    fn queue_playlist(&mut self, playlist: &str, ordered_ids: &[String], next: bool) -> usize {
        let mut seen = HashSet::new();
        let requests: Vec<_> = ordered_ids
            .iter()
            .filter(|id| {
                self.playable(id).is_some()
                    && self
                        .recording_key(id)
                        .is_some_and(|key| seen.insert(key.to_owned()))
            })
            .map(|id| Request {
                id: id.clone(),
                next,
                waited: 0,
                playlist: Some(playlist.to_owned()),
            })
            .collect();
        let mut previous = std::mem::take(&mut self.requests);
        previous.retain(|item| {
            self.recording_key(&item.id)
                .is_none_or(|key| !seen.contains(key))
        });
        self.requests = previous;
        let count = requests.len();
        if next {
            for request in requests.into_iter().rev() {
                self.requests.push_front(request);
            }
        } else {
            self.requests.extend(requests);
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn online(id: &str) -> Track {
        Track {
            id: format!("yt:{id:_<11}"),
            title: format!("Theme {id}"),
            artist: format!("Composer {id}"),
            genre: "video game soundtrack".into(),
            energy: 1,
            duration_secs: 200.0,
            ..Track::default()
        }
    }

    fn id(name: &str) -> String {
        online(name).id
    }

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| id(name)).collect()
    }

    /// Four songs in a playlist and one song that is not in it.
    fn library() -> Catalog {
        let mut db = Catalog::default();
        db.merge(["a", "b", "c", "d", "other"].map(online).to_vec());
        db.save_playlist("mix".into(), "Mix".into(), ids(&["a", "b", "c", "d"]));
        db
    }

    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    #[test]
    fn queued_songs_play_when_they_fit_and_take_turns_with_other_music() {
        let mut db = library();
        for (name, energy) in [("a", 0), ("b", 1), ("c", 2), ("d", 2)] {
            let song = Arc::make_mut(&mut db.songs)
                .iter_mut()
                .find(|song| song.id == id(name))
                .unwrap();
            // YouTube tells nothing about the mood of these songs.
            (song.energy, song.measured, song.genre) = (energy, true, String::new());
        }
        db.merge(["x1", "x2", "x3", "x4"].map(online).to_vec());
        let all = ids(&["a", "b", "c", "d"]);
        let queue = |db: &mut Catalog| {
            assert_eq!(
                db.apply_playlist_selection("mix", &all, PlaylistAction::QueueAdaptive),
                4
            );
        };
        queue(&mut db);
        let due = |db: &Catalog, energy, mood| {
            db.request_that_is_due(SituationRule { energy, mood }, &none())
                .map(|song| song.id.clone())
        };
        // A fight takes the strong songs, not the first ones in the queue.
        for name in ["c", "d"] {
            assert_eq!(due(&db, 2, Mood::Tense), Some(id(name)));
            db.played(&id(name));
        }
        // No other one fits a fight, so other music plays for three songs.
        for other in ["x1", "x2", "x3"] {
            assert_eq!(due(&db, 2, Mood::Tense), None, "before {other}");
            db.played(&id(other));
        }
        assert_eq!(due(&db, 2, Mood::Tense), Some(id("b")), "the closest one");
        db.played(&id("b"));
        assert_eq!(due(&db, 2, Mood::Tense), None, "the last one waits again");
        assert_eq!(due(&db, 0, Mood::Ambient), Some(id("a")));
        // A song to play next comes before all of them and keeps its place.
        queue(&mut db);
        db.queue(id("x4"), true);
        assert_eq!(due(&db, 0, Mood::Ambient), Some(id("x4")));
        // The playlist that plays alone brings its songs by itself. Other requests stay.
        assert!(db.play_only("mix"));
        assert_eq!(
            db.requests.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
            ids(&["x4"])
        );
        // An older version wrote requests without the name of a playlist.
        let old: Request =
            serde_json::from_str(r#"{"id":"yt:old","next":false,"waited":2}"#).unwrap();
        assert!(old.playlist.is_none() && old.waited == 2);
    }

    #[test]
    fn a_playlist_in_the_listeners_order_skips_what_is_unchecked_and_starts_over() {
        let mut db = library();
        db.check_playlist_songs("mix", &ids(&["b"]), false);
        db.arrange_playlist("mix", &ids(&["d", "a"]));
        assert_eq!(
            db.playlist("mix").unwrap().track_ids,
            ids(&["d", "a", "b", "c"])
        );
        db.set_playlist_order("mix", PlaylistOrder::Mine);
        assert!(!db.plays_in_order(), "nothing plays alone yet");
        assert!(db.play_only("mix"));
        assert!(db.plays_in_order() && db.continues() && !db.follows_moments());
        let next = |db: &Catalog| db.next_in_order(&none()).unwrap().id.clone();
        assert_eq!(next(&db), id("d"), "it starts at the top");
        for (last, following) in [("d", "a"), ("a", "c"), ("c", "d")] {
            db.note_playlist_song(&id(last));
            assert_eq!(next(&db), id(following));
        }
        db.note_playlist_song(&id("a"));
        assert_eq!(
            db.upcoming_in_order(&none(), 5),
            ids(&["c", "d", "a"]),
            "it starts over"
        );
        // Songs that cannot be loaded are skipped.
        let broken = BTreeSet::from([id("c")]);
        assert_eq!(db.next_in_order(&broken).unwrap().id, id("d"));
        // A song from elsewhere does not lose the place, and neither does a restart.
        db.note_playlist_song(&id("other"));
        assert_eq!(next(&db), id("c"));
        let mut restored: Catalog =
            serde_json::from_str(&serde_json::to_string(&db).unwrap()).unwrap();
        restored.refresh();
        assert_eq!(next(&restored), id("c"));
        // Without its check mark or liking, the song that plays is still the place to go on.
        db.check_playlist_songs("mix", &ids(&["a"]), false);
        assert_eq!(next(&db), id("c"));
        db.check_playlist_songs("mix", &ids(&["a"]), true);
        db.set_disliked(&id("a"), true);
        assert_eq!(next(&db), id("c"));
        restored.play_everything();
        assert!(restored.only().is_none() && restored.follows_moments());
    }

    #[test]
    fn only_checked_songs_of_the_playlist_play_by_themselves() {
        let mut db = library();
        let automatic = |db: &Catalog| {
            let mut songs: Vec<_> = db
                .songs
                .iter()
                .filter(|song| db.automatic_eligible(song))
                .map(|song| song.id.clone())
                .collect();
            songs.sort();
            songs
        };
        assert_eq!(automatic(&db), ids(&["a", "b", "c", "d", "other"]));
        assert!(db.play_only("mix"));
        assert_eq!(automatic(&db), ids(&["a", "b", "c", "d"]));
        db.check_playlist_songs("mix", &ids(&["a", "d", "other"]), false);
        assert_eq!(automatic(&db), ids(&["b", "c"]));
        // A dislike is final, also inside a playlist.
        db.set_disliked(&id("b"), true);
        db.refresh();
        assert_eq!(automatic(&db), ids(&["c"]));
        // Other songs can still be asked for.
        assert!(db.playable(&id("other")).is_some());
        assert_eq!(
            db.pick_for_situation(
                SituationRule {
                    energy: 1,
                    mood: Mood::Any
                },
                None,
                &VecDeque::new(),
                &none(),
            )
            .unwrap()
            .id,
            id("c")
        );
        assert!(!db.play_only("missing"));
        assert!(db.remove_playlist("mix").is_some());
        assert!(db.only().is_none());
        assert_eq!(automatic(&db), ids(&["a", "c", "d", "other"]));
    }

    #[test]
    fn filters_hold_playlist_songs_back_until_the_listener_lets_them_through() {
        let mut db = library();
        for song in Arc::make_mut(&mut db.songs) {
            if song.id == id("a") {
                song.genre = "hip hop".into();
                song.title = "A rap song".into();
            }
        }
        db.music_categories = BTreeSet::from([MusicCategory::GameSoundtracks]);
        db.refresh();
        let held = |db: &Catalog| db.held_back(db.playlist("mix").unwrap());
        assert_eq!(held(&db).filters, 1);
        assert_eq!(db.block(db.find(&id("a")).unwrap()), Some(Block::Category));
        db.let_playlist_through("mix");
        db.refresh();
        assert_eq!(held(&db), HeldBack::default());
        assert!(db.has_exceptions(db.playlist("mix").unwrap()));
        let song = db.find(&id("a")).unwrap().clone();
        assert!(db.playable(&song.id).is_some());
        assert!(
            !db.automatic_eligible(&song),
            "the exception is not a wish for more of this music"
        );
        db.play_only("mix");
        assert!(db.automatic_eligible(&song));
        // Filters that no exception lifts.
        db.stream_safe = true;
        assert!(!db.automatic_eligible(&song));
        assert_eq!(held(&db).streaming, 4);
        db.stream_safe = false;
        db.set_mode(SourceMode::Personal);
        assert_eq!(held(&db).source, 4);
        assert!(!db.play_only("mix"));
        db.set_mode(SourceMode::Both);
        // The exception ends with the check mark, and with the listener's word.
        db.check_playlist_songs("mix", &ids(&["a"]), false);
        db.check_playlist_songs("mix", &ids(&["a"]), true);
        assert_eq!(held(&db).filters, 1);
        db.let_playlist_through("mix");
        db.filter_playlist("mix");
        assert_eq!(held(&db).filters, 1);
    }

    #[test]
    fn loading_a_playlist_again_keeps_check_marks_and_the_own_order() {
        let mut db = library();
        db.check_playlist_songs("mix", &ids(&["c"]), false);
        // Without an own order the playlist follows YouTube.
        db.save_playlist("mix".into(), "Mix 2".into(), ids(&["c", "a", "b"]));
        let playlist = db.playlist("mix").unwrap();
        assert_eq!(playlist.title, "Mix 2");
        assert_eq!(playlist.track_ids, ids(&["c", "a", "b"]));
        assert_eq!(
            playlist.kept().cloned().collect::<Vec<_>>(),
            ids(&["a", "b"])
        );
        // With an own order only new songs join, at the end.
        db.arrange_playlist("mix", &ids(&["b", "a", "c"]));
        db.save_playlist("mix".into(), "Mix".into(), ids(&["d", "c", "b"]));
        assert_eq!(db.playlist("mix").unwrap().track_ids, ids(&["b", "c", "d"]));
        db.restore_youtube_order("mix");
        let playlist = db.playlist("mix").unwrap();
        assert_eq!(playlist.track_ids, ids(&["d", "c", "b"]));
        assert!(playlist.on_youtube.is_empty());
        // Arranging the songs back by hand is the order on YouTube again.
        db.arrange_playlist("mix", &ids(&["b", "c", "d"]));
        assert!(!db.playlist("mix").unwrap().on_youtube.is_empty());
        db.arrange_playlist("mix", &ids(&["d", "c", "b"]));
        assert!(db.playlist("mix").unwrap().on_youtube.is_empty());
        // Undo puts a removed playlist back.
        let (index, removed) = db.remove_playlist("mix").unwrap();
        assert!(db.playlists.is_empty());
        db.restore_playlist(index, removed);
        assert_eq!(db.playlist("mix").unwrap().track_ids, ids(&["d", "c", "b"]));
        // A song that left the library in between does not come back as an empty row.
        let (index, removed) = db.remove_playlist("mix").unwrap();
        db.remove(&id("c"));
        db.restore_playlist(index, removed);
        assert_eq!(db.playlist("mix").unwrap().track_ids, ids(&["d", "b"]));
    }

    #[test]
    fn a_library_from_an_earlier_version_opens_with_every_song_checked() {
        let old = r#"{"playlists":[{"id":"mix","title":"Mix","track_ids":["a","b"]}]}"#;
        let mut db: Catalog = serde_json::from_str(old).unwrap();
        db.refresh();
        let playlist = db.playlist("mix").unwrap();
        assert_eq!(playlist.kept().count(), 2);
        assert_eq!(playlist.order, PlaylistOrder::Game);
        assert!(db.only().is_none());
    }

    #[test]
    fn a_short_playlist_can_still_change_with_the_game() {
        let mut db = library();
        db.play_only("mix");
        for name in ["a", "b", "c", "d"] {
            db.played(&id(name));
        }
        let repeats: Vec<_> = ["a", "b", "c", "d"]
            .iter()
            .filter(|name| db.recent_scene_repeat(db.find(&id(name)).unwrap()))
            .collect();
        assert_eq!(repeats, [&"c", &"d"]);
        db.play_everything();
        assert!(db.recent_scene_repeat(db.find(&id("a")).unwrap()));
    }
}
