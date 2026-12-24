//! Bardwidth v0.24.0 | Broad musical rotation and persistent protection across scenes.

use super::{Catalog, RECENT_WINDOW};
use crate::{
    import::Track,
    profile::{Situation, SituationRule},
};
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque, hash_map::RandomState},
    hash::BuildHasher,
};

const SCENE_REPEAT_WINDOW: usize = 12;
/// A jingle ends before it becomes music. It plays by itself only when nothing longer fits.
const SHORTEST_SONG_SECS: f32 = 45.0;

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
    /// A scene change must not restart a recently heard recording to improve its mood match.
    /// A playlist that plays alone can be shorter than the usual window.
    pub fn recent_scene_repeat(&self, song: &Track) -> bool {
        let window = if self.only_playlist.is_some() {
            SCENE_REPEAT_WINDOW.min(self.members.len() / 2)
        } else {
            SCENE_REPEAT_WINDOW
        };
        self.played_within(song, window)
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
        self.visible
            .iter()
            .map(|&index| &self.songs[index])
            .filter(|song| {
                self.automatic_eligible(song) && (!fresh_only || !self.recently_played(song))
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
        let current = history.front().and_then(|id| self.recording_key(id));
        let mut candidates: Vec<_> = self
            .visible
            .iter()
            .map(|&index| &self.songs[index])
            .filter(|song| {
                !unavailable.contains(&song.id)
                    && !requested.contains(song.id.as_str())
                    && self.automatic_eligible(song)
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

        let short =
            |song: &Track| song.duration_secs > 0.0 && song.duration_secs < SHORTEST_SONG_SECS;
        // A listener who plays only one playlist chose its short songs as well.
        if self.only_playlist.is_none() && candidates.iter().any(|candidate| !short(candidate.song))
        {
            candidates.retain(|candidate| !short(candidate.song));
        }

        // Exact mood is a preference. Restricting the pool to one matching tag
        // made a scene change reset protection around the same one or two songs.
        // Adjacent energy gives the player a usable fallback without jumping
        // directly between Calm and Intense while a closer option is available.
        let maximum_energy_distance = candidates
            .iter()
            .map(|candidate| candidate.fit.0)
            .min()
            .unwrap_or(0)
            .max(1);
        candidates.retain(|candidate| candidate.fit.0 <= maximum_energy_distance);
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
    fn a_jingle_never_plays_by_itself_while_there_is_a_longer_song() {
        let mut catalog = Catalog::default();
        let lengths = [6.0, 30.0, 44.0, 150.0, 0.0];
        catalog.merge(
            lengths
                .iter()
                .enumerate()
                .map(|(index, seconds)| Track {
                    duration_secs: *seconds,
                    ..song(index, 0, Mood::Ambient)
                })
                .collect(),
        );
        let picks = |catalog: &Catalog| {
            catalog.preview_for_situation(rule(), None, &VecDeque::new(), &BTreeSet::new(), 9)
        };
        let mut long = picks(&catalog);
        long.sort();
        // A length of zero is unknown, which is common for songs from a search.
        assert_eq!(long, ["local-3", "local-4"]);
        let mut only_short = Catalog::default();
        only_short.merge(vec![Track {
            duration_secs: 30.0,
            ..song(1, 0, Mood::Ambient)
        }]);
        assert_eq!(picks(&only_short), ["local-1"], "better than silence");
    }

    #[test]
    fn a_change_takes_the_right_energy_and_nothing_that_was_just_heard() {
        let mut catalog = Catalog {
            rotation_seed: 5,
            ..Catalog::default()
        };
        catalog.merge(
            (0..9)
                .map(|index| song(index, (index / 3) as u8, Mood::Any))
                .collect(),
        );
        let rule = SituationRule {
            energy: 2,
            mood: Mood::Tense,
        };
        let pick = |catalog: &Catalog, current: &str| {
            let current = catalog.find(current).unwrap();
            let history = VecDeque::from([current.id.clone()]);
            catalog
                .pick_for_change(rule, None, current, &history, &BTreeSet::new())
                .map(|song| song.id.clone())
        };
        assert!(
            ["local-6", "local-7", "local-8"]
                .contains(&pick(&catalog, "local-0").unwrap().as_str())
        );
        // Songs with the right energy that were just heard give way to the next closest.
        for id in ["local-6", "local-7", "local-8", "local-0"] {
            catalog.played(id);
        }
        let next = pick(&catalog, "local-0").unwrap();
        assert!(
            ["local-3", "local-4", "local-5"].contains(&next.as_str()),
            "{next}"
        );
        // An upbeat song is not swapped for another upbeat one.
        assert_eq!(pick(&catalog, "local-3"), None);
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
