//! Bardwidth v0.20.1 | Guarded automatic eligibility without repeated metadata normalization.

use super::{Catalog, MusicCategory, SourceMode};
use crate::import::Track;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Weak},
};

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
        // Filters can also be edited directly before refresh, so compare those here.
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
}
