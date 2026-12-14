//! Bardwidth v0.20.0 | Context-aware rotation without a wall-clock history reset.

use super::{Catalog, RECENT_WINDOW};
use crate::{
    import::Track,
    profile::{Situation, SituationRule},
};
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque, hash_map::RandomState},
    hash::BuildHasher,
};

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
        let reserved: HashSet<_> = unavailable
            .iter()
            .chain(self.requests.iter().map(|request| &request.id))
            .filter_map(|id| self.recording_key(id))
            .collect();
        let requested: HashSet<_> = self.requests.iter().map(|request| &request.id).collect();
        let current = history.front().and_then(|id| self.recording_key(id));
        let cached = self.cached_automatic();
        let indices = cached.unwrap_or(self.visible.as_slice());
        let mut candidates: Vec<_> = indices
            .iter()
            .map(|&index| &self.songs[index])
            .filter(|song| {
                !unavailable.contains(&song.id)
                    && !requested.contains(&song.id)
                    && (cached.is_some() || self.automatic_eligible(song))
            })
            .filter_map(|song| {
                let key = self.recording_key(&song.id)?;
                (Some(key) != current && !reserved.contains(key)).then(|| Candidate {
                    song,
                    key,
                    fit: self.match_score(song, rule, situation),
                    last_sequence: 0,
                    blocked: false,
                })
            })
            .collect();

        // Rotate within the best available energy and mood tier. A large unrelated
        // library must not prevent an appropriate small mood pool from playing.
        let best_fit = candidates
            .iter()
            .map(|candidate| (candidate.fit.0, candidate.fit.1))
            .min();
        candidates.retain(|candidate| Some((candidate.fit.0, candidate.fit.1)) == best_fit);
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
            if pool.contains(key) && seen.insert(key) && blocked.len() < window {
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
    use crate::{
        catalog::MusicCategory,
        profile::{GameGenre, Mood},
    };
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
                Situation::Combat.default_rule(GameGenre::Moba),
                Some(Situation::Combat),
            ),
            (
                Situation::Waiting.default_rule(GameGenre::Moba),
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
    fn mood_pool_and_unavailable_recordings_allow_oldest_appropriate_rotation() {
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
            catalog.preview_for_situation(
                rule(),
                None,
                &VecDeque::from(["local-7".into()]),
                &BTreeSet::new(),
                5,
            )
        };
        let expected = preview(&catalog);
        assert_eq!(expected.len(), 5);
        assert_eq!(expected.iter().collect::<HashSet<_>>().len(), 5);
        assert_eq!(preview(&catalog), expected);
        assert_eq!(preview(&restored(&catalog)), expected);
        assert_eq!(serde_json::to_vec(&catalog).unwrap(), saved);
    }

    #[test]
    fn preview_reservations_do_not_release_recent_or_requested_recordings() {
        let mut catalog = library(7);
        let duplicates = (0..7).map(|index| {
            let mut duplicate = song(index, 0, Mood::Ambient);
            duplicate.id = format!("duplicate-{index}");
            duplicate.path = format!("/another/score-{index}.flac").into();
            duplicate
        });
        catalog.merge(duplicates.collect());
        catalog.played("local-0");
        catalog.played("local-1");
        catalog.queue("local-2".into(), true);
        let history = VecDeque::from(["local-0".into(), "local-1".into()]);
        let saved = serde_json::to_vec(&catalog).unwrap();
        for _ in 0..5 {
            let preview =
                catalog.preview_for_situation(rule(), None, &history, &BTreeSet::new(), 5);
            assert_eq!(preview.len(), 4);
            let keys: HashSet<_> = preview
                .iter()
                .map(|id| catalog.recording_key(id).unwrap())
                .collect();
            assert_eq!(keys.len(), 4);
            for id in ["local-0", "local-1", "local-2"] {
                assert!(!keys.contains(catalog.recording_key(id).unwrap()));
            }
        }
        assert_eq!(serde_json::to_vec(&catalog).unwrap(), saved);
    }

    #[test]
    fn exhausted_listening_pool_reopens_only_its_oldest_preview_candidate() {
        let mut catalog = library(4);
        for index in 0..4 {
            catalog.played(&format!("local-{index}"));
        }
        let history = VecDeque::from(["local-3".into()]);
        let preview = catalog.preview_for_situation(rule(), None, &history, &BTreeSet::new(), 5);
        assert_eq!(preview, ["local-0"]);
        assert_eq!(
            catalog
                .pick_for_situation(rule(), None, &history, &BTreeSet::new())
                .unwrap()
                .id,
            preview[0],
        );
        assert_eq!(
            catalog.preview_related(
                catalog.find("local-3").unwrap(),
                &history,
                &BTreeSet::new(),
                5
            ),
            preview,
        );
        catalog.played("local-0");
        assert_eq!(
            catalog.preview_for_situation(
                rule(),
                None,
                &VecDeque::from(["local-0".into()]),
                &BTreeSet::new(),
                5
            ),
            ["local-1"],
        );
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
    fn acoustic_aliases_share_rotation_and_current_reservations() {
        let mut catalog = library(3);
        let analysis: crate::audio_analysis::Analysis = serde_json::from_value(serde_json::json!({
            "level": crate::audio::AudioLevel::default(),
            "recording": {"version": 1, "words": (0..240_u32).map(|index| index.wrapping_mul(1_234_567)).collect::<Vec<_>>(), "duration": 180.0}
        })).unwrap();
        assert!(!catalog.record_analysis("local-0", analysis.clone()));
        catalog.played("local-0");
        assert!(catalog.record_analysis("local-1", analysis.clone()));
        assert!(catalog.cached_automatic().is_some());
        assert_uncached_selection_equivalent(&catalog);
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
        assert_eq!(
            catalog.preview_for_situation(rule(), None, &current, &available, 5),
            ["local-2"],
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
