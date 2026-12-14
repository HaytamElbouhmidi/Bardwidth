//! Bardwidth v0.20.2 | Broad musical rotation and persistent protection across scenes.

use super::{Catalog, MusicCategory, RECENT_WINDOW, SourceMode};
use crate::{
    import::Track,
    profile::{Situation, SituationRule},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque, hash_map::RandomState},
    hash::BuildHasher,
    sync::{Arc, Weak},
};

const SCENE_REPEAT_WINDOW: usize = 12;

pub(super) struct AutomaticCache {
    songs: Weak<Vec<Track>>,
    visible: Weak<Vec<usize>>,
    liked: Weak<BTreeMap<String, Option<String>>>,
    audio_aliases: Weak<BTreeMap<String, String>>,
    disliked_playback: Weak<BTreeSet<String>>,
    recordings: Weak<Vec<String>>,
    mode: SourceMode,
    liked_only: bool,
    stream_safe: bool,
    youtube_game_music_only: bool,
    surprise_me: bool,
    genres: BTreeSet<String>,
    disliked: BTreeSet<String>,
    music_categories: BTreeSet<MusicCategory>,
    indices: Vec<usize>,
}

fn same_allocation<T>(saved: &Weak<T>, current: &Arc<T>) -> bool {
    Weak::ptr_eq(saved, &Arc::downgrade(current))
}

pub(super) fn seed() -> u64 {
    RandomState::new().hash_one("Bardwidth playback rotation v1")
}

#[derive(Clone, Copy)]
pub(super) struct Candidate<'a> {
    pub song: &'a Track,
    pub key: &'a str,
    pub fit: (u8, u8, u16),
    pub last_sequence: u64,
    pub blocked: bool,
}

impl Catalog {
    pub(super) fn refresh_automatic_cache(&mut self) {
        let indices = self
            .visible
            .iter()
            .copied()
            .filter(|&index| self.automatic_eligible(&self.songs[index]))
            .collect();
        self.automatic_cache = Some(Arc::new(AutomaticCache {
            songs: Arc::downgrade(&self.songs),
            visible: Arc::downgrade(&self.visible),
            liked: Arc::downgrade(&self.liked),
            audio_aliases: Arc::downgrade(&self.audio_aliases),
            disliked_playback: Arc::downgrade(&self.disliked_playback),
            recordings: Arc::downgrade(&self.recordings),
            mode: self.mode,
            liked_only: self.liked_only,
            stream_safe: self.stream_safe,
            youtube_game_music_only: self.youtube_game_music_only,
            surprise_me: self.surprise_me,
            genres: self.genres.clone(),
            disliked: self.disliked.clone(),
            music_categories: self.music_categories.clone(),
            indices,
        }));
    }

    pub(super) fn cached_automatic(&self) -> Option<&[usize]> {
        let cached = self.automatic_cache.as_ref()?;
        // Weak guards are dissociated by Arc::make_mut even with one strong owner.
        // Filters can also be edited before refresh, so compare those directly.
        (same_allocation(&cached.songs, &self.songs)
            && same_allocation(&cached.visible, &self.visible)
            && same_allocation(&cached.liked, &self.liked)
            && same_allocation(&cached.audio_aliases, &self.audio_aliases)
            && same_allocation(&cached.disliked_playback, &self.disliked_playback)
            && same_allocation(&cached.recordings, &self.recordings)
            && cached.mode == self.mode
            && cached.liked_only == self.liked_only
            && cached.stream_safe == self.stream_safe
            && cached.youtube_game_music_only == self.youtube_game_music_only
            && cached.surprise_me == self.surprise_me
            && cached.genres == self.genres
            && cached.disliked == self.disliked
            && cached.music_categories == self.music_categories)
            .then_some(cached.indices.as_slice())
    }

    /// A scene change must not restart a recently heard recording to improve its mood match.
    pub fn recent_scene_repeat(&self, song: &Track) -> bool {
        self.played_within(song, SCENE_REPEAT_WINDOW)
    }

    pub fn retained_history_count(&self) -> usize {
        self.recent.len()
    }

    /// Internal keys for anonymous diagnostics, newest first and bounded to the freshness window.
    pub(crate) fn diagnostic_recent_recordings(&self) -> impl Iterator<Item = (&str, bool)> {
        self.recent.iter().take(RECENT_WINDOW).map(|entry| {
            let resolved = self.recording_key(&entry.id);
            (resolved.unwrap_or(entry.key.as_str()), resolved.is_some())
        })
    }

    pub fn eligible_recording_count(&self) -> usize {
        self.eligible_recordings(false).len()
    }

    pub fn fresh_eligible_count(&self) -> usize {
        self.eligible_recordings(true).len()
    }

    fn eligible_recordings(&self, fresh_only: bool) -> HashSet<&str> {
        let cached = self.cached_automatic();
        cached
            .unwrap_or(self.visible.as_slice())
            .iter()
            .map(|&index| &self.songs[index])
            .filter(|song| {
                (cached.is_some() || self.automatic_eligible(song))
                    && (!fresh_only || !self.recently_played(song))
            })
            .filter_map(|song| self.recording_key(&song.id))
            .collect()
    }

    /// Background discovery can expand a small repertoire before playback exhausts it.
    pub fn fresh_automatic_count(
        &self,
        rule: SituationRule,
        situation: Option<Situation>,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> usize {
        self.automatic_pool(rule, situation, history, unavailable)
            .into_iter()
            .filter(|candidate| !candidate.blocked && !self.recently_played(candidate.song))
            .map(|candidate| candidate.key)
            .collect::<HashSet<_>>()
            .len()
    }

    /// Use the same rotation policy when a delayed automatic start becomes ready.
    pub fn automatic_repeat_blocked(
        &self,
        song: &Track,
        rule: SituationRule,
        situation: Option<Situation>,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> bool {
        self.automatic_pool(rule, situation, history, unavailable)
            .iter()
            .find(|candidate| candidate.song.id == song.id)
            .is_none_or(|candidate| candidate.blocked)
    }

    pub(super) fn automatic_pool(
        &self,
        rule: SituationRule,
        situation: Option<Situation>,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Vec<Candidate<'_>> {
        let requested: HashSet<_> = self
            .active_requests()
            .map(|request| request.id.as_str())
            .collect();
        let reserved: HashSet<_> = unavailable
            .iter()
            .map(String::as_str)
            .chain(requested.iter().copied())
            .filter_map(|id| self.recording_key(id))
            .collect();
        let current = if let Some(id) = history.front() {
            self.recording_key(id)
        } else {
            self.recent
                .front()
                .map(|entry| self.recording_key(&entry.id).unwrap_or(entry.key.as_str()))
        };
        let cached = self.cached_automatic();
        let mut candidates: Vec<_> = cached
            .unwrap_or(self.visible.as_slice())
            .iter()
            .map(|&index| &self.songs[index])
            .filter(|song| cached.is_some() || self.automatic_eligible(song))
            .filter_map(|song| {
                Some(Candidate {
                    song,
                    key: self.recording_key(&song.id)?,
                    fit: self.match_score(song, rule, situation),
                    last_sequence: 0,
                    blocked: false,
                })
            })
            .collect();

        // Keep one history window before context and preparation reservations.
        // The current recording is always excluded and does not use a history slot.
        let pool: HashSet<_> = candidates.iter().map(|candidate| candidate.key).collect();
        let window = RECENT_WINDOW.min(pool.len().saturating_sub(1));
        let mut seen = HashSet::new();
        let mut blocked = HashSet::new();
        for key in history
            .iter()
            .filter_map(|id| self.recording_key(id))
            .chain(
                self.recent
                    .iter()
                    .map(|entry| self.recording_key(&entry.id).unwrap_or(entry.key.as_str())),
            )
        {
            if Some(key) != current
                && pool.contains(key)
                && seen.insert(key)
                && blocked.len() < window
            {
                blocked.insert(key);
            }
        }

        let mut last_sequence = HashMap::new();
        for entry in self.recent.iter() {
            let key = self.recording_key(&entry.id).unwrap_or(entry.key.as_str());
            last_sequence
                .entry(key)
                .and_modify(|sequence: &mut u64| *sequence = (*sequence).max(entry.sequence))
                .or_insert(entry.sequence);
        }
        for (index, id) in history.iter().enumerate() {
            if let Some(key) = self.recording_key(id) {
                last_sequence.entry(key).or_insert_with(|| {
                    self.play_sequence
                        .saturating_add((history.len() - index) as u64)
                });
            }
        }
        for candidate in &mut candidates {
            candidate.blocked = blocked.contains(candidate.key);
            candidate.last_sequence = last_sequence.get(candidate.key).copied().unwrap_or(0);
        }
        candidates.retain(|candidate| {
            Some(candidate.key) != current
                && !reserved.contains(candidate.key)
                && !unavailable.contains(&candidate.song.id)
                && !requested.contains(candidate.song.id.as_str())
        });

        // Exact mood is a preference. Adjacent energy remains available without
        // jumping between Calm and Intense while a closer option is available.
        let maximum_energy_distance = candidates
            .iter()
            .map(|candidate| candidate.fit.0)
            .min()
            .unwrap_or(0)
            .max(1);
        candidates.retain(|candidate| candidate.fit.0 <= maximum_energy_distance);
        if candidates.iter().all(|candidate| candidate.blocked)
            && let Some(oldest) = candidates
                .iter()
                .min_by_key(|candidate| {
                    (
                        candidate.last_sequence,
                        candidate.fit,
                        self.rotation_tie_break(candidate.key),
                    )
                })
                .map(|candidate| candidate.key)
        {
            // Natural continuation can rotate an exhausted repertoire. A suggestion
            // reserves only this oldest recording, never the rest of recent history.
            // Optional scene changes still apply their separate 12-recording veto.
            for candidate in &mut candidates {
                candidate.blocked = candidate.key != oldest;
            }
        }
        candidates
    }

    pub(super) fn rotation_tie_break(&self, key: &str) -> u64 {
        let mut hash = blake3::Hasher::new();
        hash.update(b"Bardwidth playback rotation v1\0");
        hash.update(&self.rotation_seed.to_le_bytes());
        hash.update(&self.play_sequence.to_le_bytes());
        hash.update(key.as_bytes());
        let bytes = hash.finalize();
        u64::from_le_bytes(bytes.as_bytes()[..8].try_into().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog::MusicCategory, profile::Mood};
    use std::sync::Arc;

    fn song(index: usize, energy: u8, mood: Mood) -> Track {
        Track {
            id: format!("local-{index}"),
            path: format!("/music/score-{index}.flac").into(),
            title: format!("The long journey {index}"),
            artist: format!("Composer {index}"),
            album: format!("Adventure {index} Video Game Soundtrack"),
            genre: "Soundtrack".into(),
            energy,
            mood_override: Some(mood),
            ..Track::default()
        }
    }

    fn library(count: usize) -> Catalog {
        let mut catalog = Catalog {
            rotation_seed: 7,
            ..Catalog::default()
        };
        catalog.merge(
            (0..count)
                .map(|index| song(index, 0, Mood::Ambient))
                .collect(),
        );
        catalog
    }

    fn rule() -> SituationRule {
        SituationRule {
            energy: 0,
            mood: Mood::Ambient,
        }
    }

    fn restored(catalog: &Catalog) -> Catalog {
        let bytes = serde_json::to_vec(catalog.snapshot_for_storage().as_ref()).unwrap();
        let mut loaded: Catalog = serde_json::from_slice(&bytes).unwrap();
        loaded.refresh();
        loaded
    }

    fn assert_uncached_selection_equivalent(catalog: &Catalog) {
        let mut uncached = catalog.clone();
        uncached.automatic_cache = None;
        let history = VecDeque::from(["local-0".into(), "local-1".into()]);
        let unavailable = BTreeSet::from(["local-4".into()]);
        for (rule, scene) in [
            (rule(), None),
            (
                Situation::Combat.default_rule(crate::profile::GameGenre::Moba),
                Some(Situation::Combat),
            ),
            (
                Situation::Waiting.default_rule(crate::profile::GameGenre::Moba),
                Some(Situation::Waiting),
            ),
        ] {
            let pool = |db: &Catalog| {
                db.automatic_pool(rule, scene, &history, &unavailable)
                    .into_iter()
                    .map(|candidate| {
                        (
                            candidate.song.id.clone(),
                            candidate.key.to_owned(),
                            candidate.fit,
                            candidate.last_sequence,
                            candidate.blocked,
                        )
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(pool(catalog), pool(&uncached));
            assert_eq!(
                catalog.eligible_recording_count(),
                uncached.eligible_recording_count()
            );
            assert_eq!(
                catalog.fresh_eligible_count(),
                uncached.fresh_eligible_count()
            );
            assert_eq!(
                catalog
                    .pick_for_situation(rule, scene, &history, &unavailable)
                    .map(|song| &song.id),
                uncached
                    .pick_for_situation(rule, scene, &history, &unavailable)
                    .map(|song| &song.id),
            );
            assert_eq!(
                catalog.preview_for_situation(rule, scene, &history, &unavailable, 5),
                uncached.preview_for_situation(rule, scene, &history, &unavailable, 5),
            );
        }
    }

    #[test]
    fn cached_selection_matches_live_policy_after_filter_and_metadata_updates() {
        let mut catalog = library(6);
        catalog.merge(
            (6..8)
                .map(|index| {
                    let mut track = song(index, 2, Mood::Epic);
                    track.id = format!("yt:y{index:010}");
                    track.path.clear();
                    track.genre = if index == 6 {
                        "anime soundtrack"
                    } else {
                        "video game soundtrack"
                    }
                    .into();
                    track.duration_secs = 180.;
                    track
                })
                .collect(),
        );
        let check = |catalog: &Catalog| {
            assert!(catalog.cached_automatic().is_some());
            assert_uncached_selection_equivalent(catalog);
        };
        check(&catalog);
        catalog.played("local-1");
        catalog.played("local-2");
        catalog.queue("local-3".into(), true);
        check(&catalog);
        catalog.set_liked("local-0", true);
        catalog.liked_only = true;
        catalog.refresh();
        check(&catalog);
        catalog.liked_only = false;
        catalog.set_disliked("local-1", true);
        check(&catalog);
        catalog.genres.insert("soundtrack".into());
        catalog.refresh();
        check(&catalog);
        catalog.genres.clear();
        catalog.set_mode(super::super::SourceMode::YouTube);
        check(&catalog);
        catalog.music_categories = BTreeSet::from([MusicCategory::Anime]);
        catalog.refresh();
        check(&catalog);
        catalog.surprise_me = true;
        catalog.refresh();
        check(&catalog);
        catalog.stream_safe = true;
        catalog.refresh();
        check(&catalog);
        catalog.stream_safe = false;
        catalog.youtube_game_music_only = true;
        catalog.refresh();
        check(&catalog);
        catalog.edit(
            "yt:y0000000006",
            "Electronic".into(),
            1,
            None,
            Some(Mood::Tense),
        );
        check(&catalog);
        let mut replacement = catalog.find("yt:y0000000007").unwrap().clone();
        replacement.title = "Seven hour continuous loop".into();
        replacement.duration_secs = 25_200.;
        catalog.merge(vec![replacement]);
        check(&catalog);
        catalog.remove("local-5");
        check(&catalog);
        let snapshot = serde_json::to_value(&catalog).unwrap();
        assert!(snapshot.get("automatic_cache").is_none());
        check(&restored(&catalog));
    }

    #[test]
    fn direct_filter_and_copy_on_write_changes_bypass_cached_indices() {
        let changes: [fn(&mut Catalog); 11] = [
            |db| db.mode = super::super::SourceMode::YouTube,
            |db| db.liked_only = true,
            |db| db.stream_safe = true,
            |db| db.youtube_game_music_only = true,
            |db| db.surprise_me = true,
            |db| {
                db.genres.insert("soundtrack".into());
            },
            |db| {
                db.disliked.insert("local-2".into());
            },
            |db| {
                db.music_categories.insert(MusicCategory::Anime);
            },
            |db| {
                Arc::make_mut(&mut db.liked).insert("local-2".into(), None);
            },
            |db| Arc::make_mut(&mut db.visible).reverse(),
            |db| Arc::make_mut(&mut db.songs)[2].mood_override = Some(Mood::Tense),
        ];
        for change in changes {
            let mut catalog = library(6);
            assert_eq!(Arc::strong_count(&catalog.songs), 1);
            assert_eq!(Arc::strong_count(&catalog.liked), 1);
            assert!(catalog.cached_automatic().is_some());
            change(&mut catalog);
            assert!(catalog.cached_automatic().is_none());
            assert_uncached_selection_equivalent(&catalog);
            catalog.refresh();
            assert!(catalog.cached_automatic().is_some());
            assert_uncached_selection_equivalent(&catalog);
        }
        let original = library(6);
        let mut clone = original.clone();
        Arc::make_mut(&mut clone.songs)[2].energy = 2;
        assert!(clone.cached_automatic().is_none());
        assert!(original.cached_automatic().is_some());
        assert_uncached_selection_equivalent(&clone);
    }

    fn mixed_library() -> Catalog {
        let mut catalog = Catalog {
            rotation_seed: 31,
            music_categories: BTreeSet::from([
                MusicCategory::GameSoundtracks,
                MusicCategory::Anime,
            ]),
            ..Catalog::default()
        };
        catalog.merge(
            (0..44)
                .map(|index| {
                    let (energy, mood) = match index {
                        0..2 => (2, Mood::Tense),
                        2..16 => (2, Mood::Epic),
                        16..30 => (1, Mood::Any),
                        30..32 => (0, Mood::Ambient),
                        _ => (0, Mood::Somber),
                    };
                    let mut track = song(index, energy, mood);
                    if index % 2 == 1 {
                        track.genre = "Anime soundtrack".into();
                    }
                    track
                })
                .collect(),
        );
        catalog
    }

    #[test]
    fn reload_excludes_the_last_recording_before_sparse_energy_fallback() {
        let mut catalog = Catalog::default();
        catalog.merge(
            std::iter::once(song(0, 0, Mood::Ambient))
                .chain((1..44).map(|index| song(index, 2, Mood::Tense)))
                .collect(),
        );
        let mut alias = catalog.find("local-0").unwrap().clone();
        alias.id = "yt:a0123456789".into();
        alias.path.clear();
        catalog.merge(vec![alias]);
        catalog.played("local-0");
        catalog = restored(&catalog);
        assert_eq!(catalog.eligible_recording_count(), 44);
        let empty = VecDeque::new();
        let unavailable = BTreeSet::new();
        let next = catalog
            .pick_for_situation(rule(), None, &empty, &unavailable)
            .unwrap();
        assert_eq!(next.energy, 2);
        for id in ["local-0", "yt:a0123456789"] {
            assert_ne!(next.id, id);
            assert!(catalog.automatic_repeat_blocked(
                catalog.find(id).unwrap(),
                rule(),
                None,
                &empty,
                &unavailable,
            ));
        }
        catalog.queue("yt:a0123456789".into(), true);
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &empty, &unavailable)
                .unwrap()
                .id,
            "yt:a0123456789"
        );

        let mut single = library(1);
        single.played("local-0");
        single = restored(&single);
        assert!(
            single
                .pick_for_situation(rule(), None, &empty, &unavailable)
                .is_none()
        );
        assert!(single.playable("local-0").is_some());
        assert_eq!(
            single.replay_candidate(&unavailable, None).unwrap().id,
            "local-0"
        );
        single.queue("local-0".into(), true);
        assert_eq!(
            single
                .pick_for_situation(rule(), None, &empty, &unavailable)
                .unwrap()
                .id,
            "local-0"
        );
    }

    #[test]
    fn context_and_reservations_do_not_redefine_the_global_repeat_window() {
        let mut catalog = Catalog::default();
        catalog.merge(
            (0..70)
                .map(|index| {
                    if index < 20 {
                        song(index, 0, Mood::Ambient)
                    } else {
                        song(index, 2, Mood::Tense)
                    }
                })
                .collect(),
        );
        for index in 0..70 {
            catalog.played(&format!("local-{index}"));
        }
        let history = VecDeque::from(["local-69".into()]);
        let available = BTreeSet::new();
        let baseline = catalog.automatic_pool(rule(), None, &history, &available);
        let unblocked: BTreeSet<_> = baseline
            .iter()
            .filter(|candidate| !candidate.blocked)
            .map(|candidate| candidate.song.id.as_str())
            .collect();
        assert_eq!(
            unblocked,
            BTreeSet::from(["local-0", "local-1", "local-2", "local-3", "local-4"])
        );
        let reserved = BTreeSet::from(["local-18".into(), "local-19".into()]);
        let buffered = catalog.automatic_pool(rule(), None, &history, &reserved);
        for candidate in buffered {
            assert!(!reserved.contains(&candidate.song.id));
            let previous = baseline
                .iter()
                .find(|old| old.song.id == candidate.song.id)
                .unwrap();
            assert_eq!(candidate.blocked, previous.blocked);
            assert_eq!(candidate.last_sequence, previous.last_sequence);
        }
    }

    #[test]
    fn exhausted_rotation_does_not_reopen_queued_or_reserved_recordings() {
        let mut catalog = library(4);
        let mut alias = catalog.find("local-1").unwrap().clone();
        alias.id = "yt:a0123456789".into();
        alias.path.clear();
        catalog.merge(vec![alias]);
        for index in 0..4 {
            catalog.played(&format!("local-{index}"));
        }
        catalog.queue("local-0".into(), true);
        let history = VecDeque::from(["local-3".into()]);
        let mut reserved = BTreeSet::from(["local-1".into()]);
        let automatic = catalog.preview_for_situation(rule(), None, &history, &reserved, 5);
        assert_eq!(automatic, ["local-2"]);
        for id in ["local-0", "local-1", "yt:a0123456789", "local-3"] {
            assert!(catalog.automatic_repeat_blocked(
                catalog.find(id).unwrap(),
                rule(),
                None,
                &history,
                &reserved,
            ));
        }
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &history, &reserved)
                .unwrap()
                .id,
            "local-0"
        );
        reserved.insert("local-2".into());
        assert!(
            catalog
                .preview_for_situation(rule(), None, &history, &reserved, 5)
                .is_empty()
        );
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &history, &reserved)
                .unwrap()
                .id,
            "local-0"
        );
    }

    #[test]
    fn eligibility_cache_rebuilds_when_bounded_analysis_evicts_an_alias() {
        for disliked in ["local-0", "local-1"] {
            let mut catalog = library(3);
            let key = catalog.recording_key("local-0").unwrap().to_owned();
            Arc::make_mut(&mut catalog.audio_aliases).insert("local-1".into(), key);
            let analysis = crate::audio_analysis::Analysis {
                level: crate::audio::AudioLevel::default(),
                recording: None,
            };
            let entries = Arc::make_mut(&mut catalog.analysis);
            entries.insert("local-1".into(), analysis.clone());
            for index in 0..255 {
                entries.insert(format!("zz-{index:03}"), analysis.clone());
            }
            catalog.set_disliked(disliked, true);
            for id in ["local-0", "local-1"] {
                assert!(!catalog.automatic_eligible(catalog.find(id).unwrap()));
            }
            assert!(catalog.cached_automatic().is_some());
            catalog.record_analysis("new-analysis", analysis.clone());
            assert!(!catalog.audio_aliases.contains_key("local-1"));
            assert!(catalog.cached_automatic().is_some());
            for id in ["local-0", "local-1"] {
                assert_eq!(
                    catalog.automatic_eligible(catalog.find(id).unwrap()),
                    id != disliked,
                );
            }
            assert_uncached_selection_equivalent(&catalog);
            catalog.record_analysis("new-analysis", analysis);
            assert!(catalog.cached_automatic().is_some());
            assert_uncached_selection_equivalent(&catalog);
        }
    }

    #[test]
    fn a_tiny_exact_mood_pool_does_not_hide_fresh_same_energy_music() {
        let mut catalog = mixed_library();
        catalog.played("local-0");
        catalog.played("local-1");
        let rule = SituationRule {
            energy: 2,
            mood: Mood::Tense,
        };
        let current = VecDeque::from(["local-1".into()]);
        let available = BTreeSet::new();
        let next = catalog
            .pick_for_situation(rule, Some(Situation::Combat), &current, &available)
            .unwrap();
        assert_eq!(next.energy, 2);
        assert_eq!(next.soundtrack_mood(), Mood::Epic);
        assert!(!catalog.recent_scene_repeat(next));
        assert!(!catalog.automatic_repeat_blocked(
            next,
            rule,
            Some(Situation::Combat),
            &current,
            &available,
        ));
        assert_eq!(
            catalog
                .preview_for_situation(rule, Some(Situation::Combat), &current, &available, 5)
                .len(),
            5
        );
    }

    #[test]
    fn forty_four_mixed_tracks_do_not_ping_pong_when_the_game_changes_mood() {
        let mut catalog = mixed_library();
        let mut history = VecDeque::new();
        let available = BTreeSet::new();
        let mut heard = BTreeSet::new();
        let mut selected_exact_tense = 0;
        for index in 0..88 {
            let (scene, rule) = match index % 8 {
                6 => (Situation::Respawning, rule()),
                0 | 2 | 4 => (
                    Situation::Combat,
                    SituationRule {
                        energy: 2,
                        mood: Mood::Tense,
                    },
                ),
                _ => (
                    Situation::Traversal,
                    SituationRule {
                        energy: 1,
                        mood: Mood::Any,
                    },
                ),
            };
            let next = catalog
                .pick_for_situation(rule, Some(scene), &history, &available)
                .unwrap();
            assert!(
                !catalog.recent_scene_repeat(next),
                "Selection {index} in {scene:?} repeated a recently heard recording"
            );
            assert!(next.energy.abs_diff(rule.energy) <= 1);
            assert!(!catalog.automatic_repeat_blocked(
                next,
                rule,
                Some(scene),
                &history,
                &available,
            ));
            selected_exact_tense += usize::from(next.soundtrack_mood() == Mood::Tense);
            let id = next.id.clone();
            heard.insert(id.clone());
            catalog.played(&id);
            history.push_front(id);
            history.truncate(12);
            if index % 11 == 10 {
                catalog = restored(&catalog);
                history.clear();
            }
        }
        assert_eq!(heard.len(), 44);
        assert!(selected_exact_tense <= 6);
    }

    #[test]
    fn unheard_adjacent_energy_beats_replaying_the_same_exact_track() {
        let mut catalog = library(2);
        catalog.merge(vec![song(2, 1, Mood::Ambient), song(3, 2, Mood::Epic)]);
        catalog.played("local-0");
        catalog.played("local-1");
        let current = VecDeque::from(["local-1".into()]);
        let available = BTreeSet::new();
        assert_eq!(
            catalog
                .pick_for_situation(rule(), Some(Situation::Waiting), &current, &available)
                .unwrap()
                .id,
            "local-2"
        );
        catalog.played("local-2");
        assert!(
            catalog
                .automatic_pool(rule(), Some(Situation::Waiting), &current, &available)
                .iter()
                .all(|candidate| candidate.song.energy != 2)
        );
    }

    #[test]
    fn scene_repeat_protection_is_global_while_small_libraries_can_finish_naturally() {
        let mut catalog = library(2);
        catalog.played("local-0");
        catalog.played("local-1");
        catalog = restored(&catalog);
        let current = VecDeque::from(["local-1".into()]);
        let available = BTreeSet::new();
        let next = catalog
            .pick_for_situation(rule(), None, &current, &available)
            .unwrap();
        assert_eq!(next.id, "local-0");
        assert!(catalog.recent_scene_repeat(next));
        assert!(!catalog.automatic_repeat_blocked(next, rule(), None, &current, &available));

        catalog.merge((2..15).map(|index| song(index, 2, Mood::Tense)).collect());
        for index in 2..13 {
            catalog.played(&format!("local-{index}"));
        }
        assert!(catalog.recent_scene_repeat(catalog.find("local-1").unwrap()));
        catalog.played("local-13");
        assert!(!catalog.recent_scene_repeat(catalog.find("local-1").unwrap()));
        assert!(catalog.recent_scene_repeat(catalog.find("local-13").unwrap()));
    }

    #[test]
    fn fresh_counts_and_scene_guard_share_aliases_and_playback_filters() {
        let mut catalog = library(3);
        let mut alias = catalog.find("local-0").unwrap().clone();
        alias.id = "yt:a0123456789".into();
        alias.path.clear();
        catalog.merge(vec![alias]);
        assert_eq!(catalog.eligible_recording_count(), 3);
        assert_eq!(catalog.fresh_eligible_count(), 3);
        assert_eq!(catalog.retained_history_count(), 0);
        catalog.played("local-0");
        catalog.queue("local-1".into(), true);
        let current = VecDeque::from(["local-0".into()]);
        let available = BTreeSet::new();
        assert_eq!(catalog.fresh_eligible_count(), 2);
        assert_eq!(catalog.retained_history_count(), 1);
        assert!(catalog.recent_scene_repeat(catalog.find("yt:a0123456789").unwrap()));
        assert_eq!(
            catalog.fresh_automatic_count(rule(), None, &current, &available),
            1
        );
        catalog.set_disliked("local-2", true);
        assert_eq!(catalog.eligible_recording_count(), 2);
        assert_eq!(catalog.fresh_eligible_count(), 1);
        assert_eq!(
            catalog.fresh_automatic_count(rule(), None, &current, &available),
            0
        );
        catalog.liked_only = true;
        catalog.refresh();
        assert_eq!(catalog.eligible_recording_count(), 0);
        assert_eq!(catalog.fresh_eligible_count(), 0);
    }

    #[test]
    fn thirty_four_filtered_recordings_rotate_across_sessions_before_repeating() {
        let mut catalog = Catalog {
            rotation_seed: 31,
            music_categories: BTreeSet::from([
                MusicCategory::GameSoundtracks,
                MusicCategory::Anime,
            ]),
            ..Catalog::default()
        };
        let tracks = (0..34).map(|index| {
            let mut track = song(index, 0, Mood::Ambient);
            if index % 2 == 1 {
                track.id = format!("yt:r{index:010}");
                track.path.clear();
                track.genre = "Anime, J-Pop".into();
            }
            track
        });
        catalog.merge(tracks.collect());
        assert_eq!(catalog.visible.len(), 34);
        let mut first_cycle = Vec::new();
        let empty = VecDeque::new();
        let available = BTreeSet::new();
        for index in 0..68 {
            let next = catalog
                .pick_for_situation(rule(), None, &empty, &available)
                .unwrap();
            let id = next.id.clone();
            assert!(!catalog.automatic_repeat_blocked(next, rule(), None, &empty, &available));
            if index < 34 {
                assert!(!first_cycle.contains(&id));
                first_cycle.push(id.clone());
            } else {
                assert_eq!(id, first_cycle[index - 34]);
            }
            catalog.played(&id);
            Arc::make_mut(&mut catalog.recent)
                .front_mut()
                .unwrap()
                .played_at = match index % 3 {
                0 => 0,
                1 => 1,
                _ => u64::MAX,
            };
            catalog = restored(&catalog);
            assert_eq!(catalog.play_sequence, index as u64 + 1);
            assert_eq!(catalog.rotation_seed, 31);
        }
        assert_eq!(catalog.recent.len(), 34);
    }

    #[test]
    fn recent_window_is_bounded_but_longer_history_prefers_the_oldest_match() {
        let mut catalog = library(70);
        for index in 0..70 {
            catalog.played(&format!("local-{index}"));
        }
        let pool = catalog.automatic_pool(rule(), None, &VecDeque::new(), &BTreeSet::new());
        assert_eq!(
            pool.iter().filter(|candidate| candidate.blocked).count(),
            64
        );
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                .unwrap()
                .id,
            "local-0"
        );
        assert!(!catalog.recently_played(catalog.find("local-0").unwrap()));
        assert!(catalog.recently_played(catalog.find("local-69").unwrap()));
    }

    #[test]
    fn mood_pool_and_reserved_previews_allow_oldest_appropriate_rotation() {
        let mut catalog = library(4);
        catalog.merge((4..34).map(|index| song(index, 2, Mood::Epic)).collect());
        for index in 0..4 {
            catalog.played(&format!("local-{index}"));
        }
        let history = VecDeque::from(["local-3".into()]);
        let mut reserved = BTreeSet::from(["local-1".into()]);
        let next = catalog
            .pick_for_situation(rule(), None, &history, &reserved)
            .unwrap();
        assert_eq!(next.id, "local-0");
        assert!(!catalog.automatic_repeat_blocked(next, rule(), None, &history, &reserved));
        assert!(catalog.automatic_repeat_blocked(
            catalog.find("local-3").unwrap(),
            rule(),
            None,
            &history,
            &reserved
        ));
        reserved.insert(next.id.clone());
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &history, &reserved)
                .unwrap()
                .id,
            "local-2"
        );
    }

    #[test]
    fn preview_reservations_are_distinct_and_do_not_write_play_history() {
        let mut catalog = library(8);
        catalog.played("local-7");
        let saved = serde_json::to_vec(&catalog).unwrap();
        let preview = |catalog: &Catalog| {
            let mut history = VecDeque::from(["local-7".into()]);
            let mut reserved = BTreeSet::from(["local-7".into()]);
            let mut result = Vec::new();
            for _ in 0..5 {
                let id = catalog
                    .pick_for_situation(rule(), None, &history, &reserved)
                    .unwrap()
                    .id
                    .clone();
                assert!(reserved.insert(id.clone()));
                history.push_front(id.clone());
                result.push(id);
            }
            result
        };
        let expected = preview(&catalog);
        assert_eq!(preview(&catalog), expected);
        assert_eq!(preview(&restored(&catalog)), expected);
        assert_eq!(serde_json::to_vec(&catalog).unwrap(), saved);
    }

    #[test]
    fn explicit_queue_order_overrides_history_without_lifting_filters() {
        let mut catalog = library(4);
        for index in 0..4 {
            catalog.played(&format!("local-{index}"));
        }
        let order = vec!["local-3".into(), "local-1".into(), "local-2".into()];
        assert_eq!(catalog.queue_playlist_next(&order), 3);
        let history = VecDeque::from(["local-3".into()]);
        for id in order {
            assert_eq!(
                catalog
                    .pick_for_situation(rule(), None, &history, &BTreeSet::new())
                    .unwrap()
                    .id,
                id
            );
            catalog.played(&id);
        }
        catalog.liked_only = true;
        catalog.refresh();
        assert!(
            catalog
                .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                .is_none()
        );
        for index in 0..4 {
            catalog.set_liked(&format!("local-{index}"), true);
        }
        assert!(
            catalog
                .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                .is_some()
        );
        for index in 0..4 {
            catalog.set_disliked(&format!("local-{index}"), true);
        }
        assert!(
            catalog
                .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                .is_none()
        );
    }

    #[test]
    fn a_hidden_source_request_does_not_reserve_its_available_local_recording() {
        let mut catalog = library(2);
        let mut online = catalog.find("local-0").unwrap().clone();
        online.id = "yt:a0123456789".into();
        online.path.clear();
        let online_id = online.id.clone();
        catalog.merge(vec![online]);
        catalog.queue(online_id.clone(), true);
        catalog.set_mode(super::super::SourceMode::Personal);

        assert_eq!(catalog.requests.len(), 1);
        assert_eq!(catalog.active_requests().count(), 0);
        assert_eq!(
            catalog
                .pick_for_situation(
                    rule(),
                    None,
                    &VecDeque::from(["local-1".into()]),
                    &BTreeSet::new(),
                )
                .unwrap()
                .id,
            "local-0"
        );

        catalog.set_mode(super::super::SourceMode::Both);
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                .unwrap()
                .id,
            online_id
        );
    }

    #[test]
    fn secondary_theme_fit_cannot_starve_unplayed_music_with_the_same_energy_and_mood() {
        let mut catalog = Catalog {
            surprise_me: true,
            ..Catalog::default()
        };
        catalog.merge(
            (0..70)
                .map(|index| {
                    let mut track = song(index, 2, Mood::Epic);
                    if index < 65 {
                        track.title = format!("Battlefield combat {index}");
                        track.bpm = Some(138.0);
                        track.lyric_themes = crate::music_match::lyric_themes("battle fight");
                    }
                    track
                })
                .collect(),
        );
        for index in 0..65 {
            catalog.played(&format!("local-{index}"));
        }
        let rule = SituationRule {
            energy: 2,
            mood: Mood::Epic,
        };
        let next = catalog
            .pick_for_situation(
                rule,
                Some(Situation::Combat),
                &VecDeque::new(),
                &BTreeSet::new(),
            )
            .unwrap();
        assert!(
            next.id
                .strip_prefix("local-")
                .unwrap()
                .parse::<usize>()
                .unwrap()
                >= 65
        );
        assert_eq!(next.fit(rule), (0, 0));
    }

    #[test]
    fn later_audio_matching_merges_play_history_and_dislikes_across_sources() {
        let mut catalog = library(3);
        let analysis: crate::audio_analysis::Analysis = serde_json::from_value(serde_json::json!({
            "level": crate::audio::AudioLevel::default(),
            "recording": {"version": 1, "words": (0..240_u32).map(|index| index.wrapping_mul(1_234_567)).collect::<Vec<_>>(), "duration": 180.0}
        })).unwrap();
        catalog.record_analysis("local-0", analysis.clone());
        catalog.played("local-0");
        catalog.played("local-1");
        assert_eq!(catalog.recent.len(), 2);

        assert!(catalog.record_analysis("local-1", analysis));
        assert_eq!(catalog.recent.len(), 1);
        assert_eq!(catalog.recent.front().unwrap().id, "local-1");
        assert_eq!(catalog.recent.front().unwrap().sequence, 2);
        assert!(catalog.recent.front().unwrap().signature.is_some());
        assert_eq!(
            catalog.recording_key("local-0"),
            catalog.recording_key("local-1")
        );
        catalog.set_disliked("local-0", true);
        assert!(!catalog.automatic_eligible(catalog.find("local-1").unwrap()));

        catalog = restored(&catalog);
        assert_eq!(catalog.recent.len(), 1);
        assert!(catalog.recently_played(catalog.find("local-0").unwrap()));
        assert!(catalog.recently_played(catalog.find("local-1").unwrap()));
        assert!(!catalog.automatic_eligible(catalog.find("local-1").unwrap()));
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                .unwrap()
                .id,
            "local-2"
        );
    }

    #[test]
    fn acoustic_aliases_share_rotation_and_current_reservations() {
        let mut catalog = library(3);
        let analysis: crate::audio_analysis::Analysis = serde_json::from_value(serde_json::json!({
            "level": crate::audio::AudioLevel::default(),
            "recording": {"version": 1, "words": (0..240_u32).map(|index| index.wrapping_mul(1_234_567)).collect::<Vec<_>>(), "duration": 180.0}
        })).unwrap();
        assert!(!catalog.record_analysis("local-0", analysis.clone()));
        catalog.played("local-0");
        assert!(catalog.record_analysis("local-1", analysis.clone()));
        assert_eq!(
            catalog.recording_key("local-0"),
            catalog.recording_key("local-1")
        );
        assert!(catalog.record_analysis("local-1", crate::audio_analysis::Analysis::default()));
        assert_eq!(
            catalog.recording_key("local-0"),
            catalog.recording_key("local-1")
        );
        let current = VecDeque::from(["local-0".into()]);
        let available = BTreeSet::new();
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &current, &available)
                .unwrap()
                .id,
            "local-2"
        );
        let mut blocked = BTreeSet::from(["local-0".into()]);
        catalog.block_matching_recordings(&mut blocked);
        assert!(blocked.contains("local-1"));
        catalog.played("local-2");
        catalog = restored(&catalog);
        let current = VecDeque::from(["local-2".into()]);
        for id in ["local-0", "local-1"] {
            assert!(catalog.recently_played(catalog.find(id).unwrap()));
            assert!(!catalog.automatic_repeat_blocked(
                catalog.find(id).unwrap(),
                rule(),
                None,
                &current,
                &available
            ));
        }
        catalog.played("local-1");
        assert_eq!(catalog.recent.len(), 2);
        assert_eq!(catalog.recent.front().unwrap().sequence, 3);
    }

    #[test]
    fn diagnostic_history_resolves_aliases_keeps_evicted_keys_and_stays_bounded() {
        let mut catalog = library(70);
        let analysis: crate::audio_analysis::Analysis = serde_json::from_value(serde_json::json!({
            "level": crate::audio::AudioLevel::default(),
            "recording": {"version": 1, "words": (0..240_u32).map(|index| index.wrapping_mul(1_234_567)).collect::<Vec<_>>(), "duration": 180.0}
        })).unwrap();
        catalog.record_analysis("local-0", analysis.clone());
        catalog.played("local-0");
        catalog.played("local-1");
        assert!(catalog.record_analysis("local-1", analysis));
        let shared_key = catalog.recording_key("local-0").unwrap().to_owned();
        assert_eq!(catalog.recording_key("local-1"), Some(shared_key.as_str()));
        for index in 2..70 {
            catalog.played(&format!("local-{index}"));
        }
        catalog.played("local-1");
        let evicted_key = catalog.recording_key("local-69").unwrap().to_owned();
        catalog.remove("local-69");
        assert_eq!(catalog.recording_key("local-69"), None);

        let history: Vec<_> = catalog
            .diagnostic_recent_recordings()
            .map(|(key, resolved)| (key.to_owned(), resolved))
            .collect();
        assert_eq!(history.len(), RECENT_WINDOW);
        assert_eq!(history[0], (shared_key.clone(), true));
        assert_eq!(history[1], (evicted_key, false));
        assert_eq!(
            history.iter().filter(|(key, _)| key == &shared_key).count(),
            1
        );
        assert_eq!(catalog.retained_history_count(), 69);

        let loaded = restored(&catalog);
        assert_eq!(
            loaded
                .diagnostic_recent_recordings()
                .map(|(key, resolved)| (key.to_owned(), resolved))
                .collect::<Vec<_>>(),
            history
        );
        assert_eq!(loaded.retained_history_count(), 69);
    }

    #[test]
    fn legacy_history_migrates_in_saved_order_without_trusting_the_clock() {
        let tracks: Vec<_> = (0..3).map(|index| song(index, 0, Mood::Ambient)).collect();
        let recent: Vec<_> = tracks
            .iter()
            .enumerate()
            .rev()
            .map(|(index, track)| {
                serde_json::json!({
                    "id": track.id,
                    "key": crate::catalog::playback_key(track),
                "played_at": ([0, u64::MAX, 1][index])
                })
            })
            .collect();
        let mut catalog: Catalog =
            serde_json::from_value(serde_json::json!({"songs": tracks, "recent": recent})).unwrap();
        catalog.refresh();
        assert_eq!(
            catalog
                .recent
                .iter()
                .map(|entry| entry.sequence)
                .collect::<Vec<_>>(),
            [3, 2, 1]
        );
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                .unwrap()
                .id,
            "local-0"
        );
        let timestamps: Vec<_> = catalog.recent.iter().map(|entry| entry.played_at).collect();
        catalog = restored(&catalog);
        assert_eq!(
            catalog
                .recent
                .iter()
                .map(|entry| entry.played_at)
                .collect::<Vec<_>>(),
            timestamps
        );
        catalog.play_sequence = u64::MAX;
        catalog.played("local-0");
        assert_eq!(catalog.play_sequence, 4);
        assert_eq!(catalog.recent.front().unwrap().sequence, 4);
    }

    #[test]
    fn tie_seed_changes_first_selection_and_survives_restart() {
        let mut catalog = library(8);
        let mut selected = BTreeSet::new();
        for seed in 0..16 {
            catalog.rotation_seed = seed;
            let expected = catalog
                .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                .unwrap()
                .id
                .clone();
            selected.insert(expected.clone());
            assert_eq!(
                restored(&catalog)
                    .pick_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new())
                    .unwrap()
                    .id,
                expected
            );
        }
        assert!(selected.len() > 1);
    }

    #[test]
    fn retained_history_is_bounded_and_metadata_edits_keep_recording_identity() {
        let mut catalog = library(1);
        catalog.played("local-0");
        let key = catalog.recording_key("local-0").unwrap().to_owned();
        let mut edited = catalog.find("local-0").unwrap().clone();
        edited.title = "A corrected title".into();
        edited.artist = "A corrected artist".into();
        catalog.merge(vec![edited]);
        assert_eq!(catalog.recording_key("local-0"), Some(key.as_str()));
        let template = catalog.recent.front().unwrap().clone();
        let entries = Arc::make_mut(&mut catalog.recent);
        for index in 1..super::super::RECENT_RECORDINGS + 20 {
            let mut entry = template.clone();
            entry.id = format!("evicted-{index}");
            entry.key = format!("source:evicted-{index}");
            entry.sequence = 0;
            entries.push_back(entry);
        }
        catalog.refresh();
        assert_eq!(catalog.recent.len(), super::super::RECENT_RECORDINGS);
        assert_eq!(catalog.recent.front().unwrap().id, "local-0");
        assert_eq!(catalog.recent.back().unwrap().sequence, 1);
    }
}
