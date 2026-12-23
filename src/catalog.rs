//! Bardwidth v0.24.0 | Durable rotation, saved preferences and choices for online music.
mod evidence;
mod recording;
mod rotation;
pub use crate::music_match::MusicCategory;
use crate::{
    adaptive_music::PlayAtLeast,
    engine::SceneSettings,
    import::{LibraryScan, Track, path_key, tagged_id, under, unique_paths},
    music_evidence::Version,
    music_match::MusicMatch,
    profile::{Mood, Situation, SituationRule},
    song_language::{Language, LanguagePreferences},
    song_map::SongMap,
};
pub use evidence::Exclusion;
pub(crate) use evidence::{Facts, MAX_BLOCKED_WORDS};
pub(crate) use recording::playback_key;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use url::Url;

pub const ENERGY: [&str; 3] = ["Relaxed", "Upbeat", "High energy"];
/// What each energy sounds like and where it fits, for the explanation boxes.
pub const ENERGY_HELP: [&str; 3] = [
    "Soft and slow songs. They fit menus, building and quiet moments.",
    "Songs with a steady beat. They fit travelling and ordinary play.",
    "Fast and powerful songs. They fit fights, races and boss battles.",
];
const MAX_WAIT: u8 = 3;
const MAX_DISCOVERED: usize = 48;
const RECENT_RECORDINGS: usize = 1_024;
const RECENT_WINDOW: usize = 64;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct RecentRecording {
    id: String,
    key: String,
    #[serde(default)]
    played_at: u64,
    #[serde(default)]
    sequence: u64,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    album: String,
    #[serde(default)]
    signature: Option<crate::audio_analysis::RecordingSignature>,
    /// Shown in the listening history, which can outlast a temporary search result.
    #[serde(default)]
    title: String,
    #[serde(default)]
    performer: String,
}

/// One row of the listening history, newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub id: String,
    pub title: String,
    pub performer: String,
    pub played_at: u64,
    pub available: bool,
}

/// A setting that applies to every way of starting a song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Source,
    Disliked,
    Channel,
    Genre,
    NotLiked,
    Category,
    Streaming,
    GameMusic,
}

impl Block {
    fn label(self) -> &'static str {
        match self {
            Self::Source => "Different playback source",
            Self::Disliked => "Disliked recordings",
            Self::Channel => "Blocked channels",
            Self::Genre => "Blocked genres",
            Self::NotLiked => "Not liked",
            Self::Category => "Outside your music categories",
            Self::Streaming => "Streaming permission not verified",
            Self::GameMusic => "Outside YouTube game music",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Source => "Your Music source leaves this song out.",
            Self::Disliked => "You disliked this song. Restore it in Music filters.",
            Self::Channel => "You blocked this channel. Restore it in Music filters.",
            Self::Genre => "This song has a genre you excluded.",
            Self::NotLiked => "Liked only is on, and this song is not liked yet.",
            Self::Category => "This song is outside your music categories.",
            Self::Streaming => "Streaming-safe music is on. This song has no verified permission.",
            Self::GameMusic => "Only video game music from YouTube is on.",
        }
    }
}

fn playback_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn variety_key(value: &str) -> String {
    let key = value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if matches!(
        key.as_str(),
        "unknown" | "unknown artist" | "various artists" | "soundtrack" | ""
    ) {
        String::new()
    } else {
        key.chars()
            .filter(|character| !character.is_control())
            .take(160)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceMode {
    #[default]
    Both,
    Personal,
    YouTube,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoQueueMode {
    #[default]
    Context,
    Related,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResumePlayback {
    pub track: Track,
    pub position: f32,
}

impl SourceMode {
    fn includes(self, id: &str) -> bool {
        match self {
            Self::Both => true,
            Self::Personal => !id.starts_with("yt:"),
            Self::YouTube => id.starts_with("yt:"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    pub next: bool,
    pub waited: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedPlaylist {
    pub id: String,
    pub title: String,
    pub track_ids: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistAction {
    Like,
    Dislike,
    QueueNext,
    QueueAdaptive,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalog {
    pub songs: Arc<Vec<Track>>,
    pub mode: SourceMode,
    pub folders: Vec<PathBuf>,
    pub singles: Vec<PathBuf>,
    pub playlists: Arc<Vec<SavedPlaylist>>,
    pub requests: VecDeque<Request>,
    pub auto_queue: bool,
    pub auto_queue_mode: AutoQueueMode,
    pub playback: crate::playback_policy::Preferences,
    pub appearance: crate::appearance::Preferences,
    pub verbose_logging: bool,
    pub variety: bool,
    pub stream_safe: bool,
    pub youtube_game_music_only: bool,
    pub resume: Option<ResumePlayback>,
    recent: Arc<VecDeque<RecentRecording>>,
    play_sequence: u64,
    rotation_seed: u64,
    analysis: Arc<BTreeMap<String, crate::audio_analysis::Analysis>>,
    audio_aliases: Arc<BTreeMap<String, String>>,
    pub detected_games: Vec<crate::installed_games::DetectedGame>,
    pub excluded_games: BTreeSet<String>,
    pub screen_share_token: Option<String>,
    pub screen_share_on_play: bool,
    pub capture_monitor: Option<String>,
    pub disliked: BTreeSet<String>,
    dislike_labels: Arc<BTreeMap<String, Track>>,
    pub liked: Arc<BTreeMap<String, Option<String>>>,
    pub liked_only: bool,
    pub music_categories: BTreeSet<MusicCategory>,
    pub surprise_me: bool,
    pub genres: BTreeSet<String>,
    pub language: LanguagePreferences,
    pub skipped_versions: BTreeSet<Version>,
    pub blocked_words: BTreeSet<String>,
    /// Channel ID, or a normalized name when YouTube gave no ID, with the name to show.
    pub blocked_channels: BTreeMap<String, String>,
    known_languages: Arc<VecDeque<(String, Language)>>,
    #[serde(skip)]
    language_index: Arc<HashMap<String, Language>>,
    /// Online songs marked as the wrong kind of music, with a title for the restore list.
    pub unsuitable: BTreeMap<String, String>,
    pub volume: f32,
    pub output_device: Option<String>,
    pub fade: f32,
    /// No automatic change ends a song sooner.
    pub play_at_least: PlayAtLeast,
    /// Strong songs step back while a game is quiet.
    pub softer_when_quiet: bool,
    pub adaptive: bool,
    pub game: String,
    #[serde(default)]
    pub target_mode: Option<crate::game::TargetMode>,
    pub away: crate::engine::AwayMode,
    pub manual: u8,
    pub profiles: Arc<BTreeMap<String, SceneSettings>>,
    #[serde(skip)]
    pub visible: Arc<Vec<usize>>,
    #[serde(skip)]
    by_id: Arc<HashMap<String, usize>>,
    #[serde(skip)]
    disliked_recordings: Arc<BTreeSet<String>>,
    #[serde(skip)]
    disliked_playback: Arc<BTreeSet<String>>,
    #[serde(skip)]
    liked_recordings: Arc<BTreeSet<String>>,
    #[serde(skip)]
    discovered: Arc<VecDeque<String>>,
    #[serde(skip)]
    readings: Arc<evidence::Readings>,
    #[serde(skip)]
    recordings: Arc<Vec<String>>,
    /// Keys from the tags of songs that were heard under another key.
    #[serde(skip)]
    own_keys: Arc<HashMap<usize, String>>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            songs: Arc::default(),
            mode: SourceMode::default(),
            folders: Vec::new(),
            singles: Vec::new(),
            playlists: Arc::default(),
            requests: VecDeque::new(),
            auto_queue: true,
            auto_queue_mode: AutoQueueMode::default(),
            playback: crate::playback_policy::Preferences::default(),
            appearance: crate::appearance::Preferences::default(),
            verbose_logging: false,
            variety: true,
            stream_safe: false,
            youtube_game_music_only: false,
            resume: None,
            recent: Arc::default(),
            play_sequence: 0,
            rotation_seed: rotation::seed(),
            analysis: Arc::default(),
            audio_aliases: Arc::default(),
            detected_games: Vec::new(),
            excluded_games: BTreeSet::new(),
            screen_share_token: None,
            screen_share_on_play: true,
            capture_monitor: None,
            disliked: BTreeSet::new(),
            dislike_labels: Arc::default(),
            liked: Arc::default(),
            liked_only: false,
            music_categories: BTreeSet::new(),
            surprise_me: false,
            genres: BTreeSet::new(),
            language: LanguagePreferences::default(),
            skipped_versions: [Version::FanEdits, Version::Altered, Version::Covers].into(),
            blocked_words: BTreeSet::new(),
            blocked_channels: BTreeMap::new(),
            known_languages: Arc::default(),
            language_index: Arc::default(),
            unsuitable: BTreeMap::new(),
            volume: 0.65,
            output_device: None,
            fade: 4.0,
            play_at_least: PlayAtLeast::default(),
            softer_when_quiet: true,
            adaptive: true,
            game: String::new(),
            target_mode: Some(crate::game::TargetMode::Automatic),
            away: crate::engine::AwayMode::Continue,
            manual: 1,
            profiles: Arc::default(),
            visible: Arc::default(),
            by_id: Arc::default(),
            disliked_recordings: Arc::default(),
            disliked_playback: Arc::default(),
            liked_recordings: Arc::default(),
            discovered: Arc::default(),
            readings: Arc::default(),
            recordings: Arc::default(),
            own_keys: Arc::default(),
        }
    }
}

pub fn genres(value: &str) -> impl Iterator<Item = String> + '_ {
    value
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
}

impl Track {
    fn keep_edits(&mut self, previous: &Self) {
        if previous.edited {
            self.genre.clone_from(&previous.genre);
            self.energy = previous.energy;
            self.edited = true;
        } else if previous.measured {
            self.energy = previous.energy;
            self.measured = true;
        }
        if self.mood_override.is_none() {
            self.mood_override = previous.mood_override;
        }
        if previous.bpm_override {
            self.bpm = previous.bpm;
            self.bpm_override = true;
        }
    }

    /// Its energy may come from its sound. A mood tag and a choice by the listener know better.
    fn energy_is_a_guess(&self) -> bool {
        !self.edited && self.tagged_mood == Mood::Any
    }

    /// A file that nobody listened to yet. A jingle is too short to be measured.
    pub fn wants_measuring(&self) -> bool {
        self.video_id().is_none()
            && !self.measured
            && self.energy_is_a_guess()
            && !(self.duration_secs > 0.0 && self.duration_secs < 20.0)
    }

    pub fn soundtrack_mood(&self) -> Mood {
        self.mood_override.unwrap_or_else(|| {
            if self.tagged_mood == Mood::Any {
                Mood::infer("", &self.genre)
            } else {
                self.tagged_mood
            }
        })
    }

    pub fn fit(&self, rule: SituationRule) -> (u8, u8) {
        let mood_distance = if rule.mood == Mood::Any {
            0
        } else {
            rule.mood.distance(self.soundtrack_mood())
        };
        (self.energy.abs_diff(rule.energy), mood_distance)
    }

    pub fn video_id(&self) -> Option<&str> {
        self.id
            .strip_prefix("yt:")
            .filter(|key| valid_video_id(key))
    }

    pub fn link(&self) -> Option<String> {
        self.video_id()
            .map(|key| format!("https://music.youtube.com/watch?v={key}"))
    }

    pub fn from_link(
        raw: &str,
        title: &str,
        artist: &str,
        genre: &str,
        energy: u8,
    ) -> Option<Self> {
        let url = Url::parse(raw.trim()).ok()?;
        if url.scheme() != "https" || title.trim().is_empty() {
            return None;
        }
        let key = match (url.host_str()?, url.path()) {
            (
                "music.youtube.com" | "youtube.com" | "www.youtube.com" | "m.youtube.com",
                "/watch",
            ) => url.query_pairs().find(|(k, _)| k == "v")?.1.into_owned(),
            ("youtu.be", path) => path.strip_prefix('/')?.to_owned(),
            _ => return None,
        };
        valid_video_id(&key).then(|| Self {
            id: format!("yt:{key}"),
            title: title.trim().into(),
            artist: artist.trim().into(),
            genre: genre.trim().into(),
            energy: energy.min(2),
            ..Self::default()
        })
    }
}

fn valid_video_id(key: &str) -> bool {
    key.len() == 11
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Catalog {
    pub fn find(&self, id: &str) -> Option<&Track> {
        self.by_id.get(id).and_then(|&i| self.songs.get(i))
    }

    pub fn disliked_track(&self, id: &str) -> Option<&Track> {
        self.find(id).or_else(|| self.dislike_labels.get(id))
    }

    pub fn save_playlist(&mut self, id: String, title: String, mut track_ids: Vec<String>) {
        let mut members = HashSet::new();
        track_ids.retain(|id| self.find(id).is_some() && members.insert(id.clone()));
        Arc::make_mut(&mut self.discovered).retain(|id| !members.contains(id));

        let playlist = SavedPlaylist {
            id,
            title,
            track_ids,
        };
        let playlists = Arc::make_mut(&mut self.playlists);
        if let Some(existing) = playlists.iter_mut().find(|entry| entry.id == playlist.id) {
            *existing = playlist;
        } else {
            playlists.push(playlist);
        }
    }

    pub fn apply_playlist_selection(
        &mut self,
        playlist_id: &str,
        selected_ids: &[String],
        action: PlaylistAction,
    ) -> usize {
        let Some(playlist) = self.playlists.iter().find(|entry| entry.id == playlist_id) else {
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
            PlaylistAction::QueueNext => return self.queue_playlist_next(&ordered_ids),
            PlaylistAction::QueueAdaptive => return self.queue_playlist(&ordered_ids, false),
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

    pub fn set_mode(&mut self, mode: SourceMode) {
        self.mode = mode;
        self.refresh();
    }

    pub fn in_source(&self, song: &Track) -> bool {
        self.mode.includes(&song.id)
    }

    pub fn active_requests(&self) -> impl Iterator<Item = &Request> + Clone {
        self.requests
            .iter()
            .filter(|r| self.playable(&r.id).is_some())
    }

    pub fn recording_key(&self, id: &str) -> Option<&str> {
        self.audio_aliases.get(id).map(String::as_str).or_else(|| {
            self.by_id
                .get(id)
                .and_then(|&index| self.recordings.get(index))
                .map(String::as_str)
        })
    }

    /// Keep external discovery from fetching another recent upload of the same recording.
    pub fn recently_played(&self, song: &Track) -> bool {
        self.played_within(song, RECENT_WINDOW)
    }

    fn played_within(&self, song: &Track, window: usize) -> bool {
        let key = self
            .recording_key(&song.id)
            .map(Cow::Borrowed)
            .unwrap_or_else(|| Cow::Owned(playback_key(song)));
        self.recent.iter().take(window).any(|entry| {
            entry.id == song.id
                || entry.key == key
                || self.audio_aliases.get(&song.id) == Some(&entry.key)
        })
    }

    pub fn record_analysis(
        &mut self,
        id: &str,
        mut analysis: crate::audio_analysis::Analysis,
    ) -> bool {
        if analysis
            .recording
            .as_ref()
            .is_some_and(|signature| !signature.valid())
        {
            analysis.recording = None;
        }
        let measured_recording = analysis.recording.is_some();
        let previous_alias = self.audio_aliases.get(id).cloned();
        let matched = analysis.recording.as_ref().and_then(|signature| {
            self.recent
                .iter()
                .find(|entry| {
                    entry
                        .signature
                        .as_ref()
                        .is_some_and(|old| old.matches(signature))
                })
                .map(|entry| {
                    self.recording_key(&entry.id)
                        .unwrap_or(entry.key.as_str())
                        .to_owned()
                })
        });
        let aliases = Arc::make_mut(&mut self.audio_aliases);
        if let Some(key) = &matched {
            aliases.insert(id.to_owned(), key.clone());
        } else if measured_recording {
            aliases.remove(id);
        }
        let matched = matched.or_else(|| aliases.get(id).cloned());
        let cached = Arc::make_mut(&mut self.analysis);
        if cached.len() >= 256
            && !cached.contains_key(id)
            && let Some(oldest) = cached.keys().next().cloned()
        {
            cached.remove(&oldest);
            aliases.remove(&oldest);
        }
        let measured = (!analysis.map.is_empty())
            .then_some(analysis.map.measured)
            .filter(|measured| measured.valid())
            .map(|measured| measured.energy());
        cached.insert(id.to_owned(), analysis);
        if let Some(energy) = measured {
            self.record_energies(&[(id.to_owned(), energy)]);
        }
        if self.audio_aliases.get(id) != previous_alias.as_ref() {
            self.refresh();
        }
        matched.is_some_and(|key| {
            self.recent
                .iter()
                .take(RECENT_WINDOW)
                .any(|entry| entry.key == key)
        })
    }

    pub fn heard(&self, limit: usize) -> Vec<Heard> {
        self.recent
            .iter()
            .filter(|entry| !entry.title.is_empty())
            .take(limit)
            .map(|entry| Heard {
                id: entry.id.clone(),
                title: entry.title.clone(),
                performer: entry.performer.clone(),
                played_at: entry.played_at,
                available: self.playable(&entry.id).is_some(),
            })
            .collect()
    }

    pub fn waveform(&self, id: &str) -> Option<Arc<[u8]>> {
        self.analysis
            .get(id)
            .map(|analysis| Arc::clone(&analysis.waveform))
            .filter(|waveform| !waveform.is_empty())
    }

    /// What a song sounds like replaces a guess from its tempo or genre.
    pub fn record_energies(&mut self, measured: &[(String, u8)]) {
        let measured: HashMap<&str, u8> = measured
            .iter()
            .map(|(id, energy)| (id.as_str(), (*energy).min(2)))
            .collect();
        let news = |song: &Track| {
            measured.get(song.id.as_str()).copied().filter(|energy| {
                song.energy_is_a_guess() && (!song.measured || song.energy != *energy)
            })
        };
        if self.songs.iter().any(|song| news(song).is_some()) {
            for song in Arc::make_mut(&mut self.songs) {
                if let Some(energy) = news(song) {
                    song.energy = energy;
                    song.measured = true;
                }
            }
        }
    }

    /// The strong and calm parts of a song that was read since the app started.
    pub fn song_map(&self, id: &str) -> Option<Arc<SongMap>> {
        self.analysis
            .get(id)
            .map(|analysis| Arc::clone(&analysis.map))
            .filter(|map| !map.is_empty())
    }

    pub fn track_level(&self, id: &str) -> Option<crate::audio::AudioLevel> {
        self.analysis.get(id).map(|analysis| analysis.level)
    }

    pub fn replay_candidate(
        &self,
        unavailable: &BTreeSet<String>,
        current: Option<&str>,
    ) -> Option<&Track> {
        let current_key = current.and_then(|id| self.recording_key(id));
        self.recent.iter().rev().find_map(|entry| {
            self.visible
                .iter()
                .map(|&index| &self.songs[index])
                .find(|song| {
                    !unavailable.contains(&song.id)
                        && self.automatic_eligible(song)
                        && self.recording_key(&song.id) == Some(entry.key.as_str())
                        && self.recording_key(&song.id) != current_key
                })
        })
    }

    fn refresh_recent(&mut self) {
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        let recent = Arc::make_mut(&mut self.recent);
        for entry in recent.iter_mut() {
            if let Some(key) = self.audio_aliases.get(&entry.id) {
                entry.key.clone_from(key);
            }
            if entry.signature.is_none() {
                entry.signature = self
                    .analysis
                    .get(&entry.id)
                    .and_then(|analysis| analysis.recording.clone());
            }
        }
        recent.retain(|entry| {
            !entry.id.is_empty()
                && entry.id.len() <= 512
                && !entry.key.is_empty()
                && entry.key.len() <= 512
                && keys.len() < RECENT_RECORDINGS
                && !ids.contains(&entry.id)
                && !keys.contains(&entry.key)
                && {
                    ids.insert(entry.id.clone());
                    keys.insert(entry.key.clone());
                    true
                }
        });
        for entry in recent.iter_mut() {
            entry.artist = variety_key(&entry.artist);
            entry.album = variety_key(&entry.album);
            if entry
                .signature
                .as_ref()
                .is_some_and(|signature| !signature.valid())
            {
                entry.signature = None;
            }
        }
        self.play_sequence = self
            .play_sequence
            .max(recent.iter().map(|entry| entry.sequence).max().unwrap_or(0));
        let mut previous = None;
        let needs_migration = recent.iter().any(|entry| {
            let invalid =
                entry.sequence == 0 || previous.is_some_and(|older| entry.sequence >= older);
            previous = Some(entry.sequence);
            invalid
        });
        if needs_migration || self.play_sequence == u64::MAX {
            // The saved deque already records newest first, including old libraries
            // with missing timestamps or a clock that moved backwards.
            self.play_sequence = if self.play_sequence == u64::MAX {
                recent.len() as u64
            } else {
                self.play_sequence.max(recent.len() as u64)
            };
            for (index, entry) in recent.iter_mut().enumerate() {
                entry.sequence = self.play_sequence - index as u64;
            }
        }
    }

    pub fn is_disliked(&self, song: &Track) -> bool {
        if self.disliked.contains(&song.id) || self.disliked_recordings.contains(&song.id) {
            return true;
        }
        !self.disliked.is_empty()
            && song.id.starts_with("yt:")
            && tagged_id(&song.artist, &song.title).is_some_and(|key| {
                self.disliked.contains(&key) || self.disliked_recordings.contains(&key)
            })
    }

    pub fn allowed(&self, song: &Track) -> bool {
        !self.is_disliked(song)
            && !self.channel_blocked(song)
            && (self.genres.is_empty() || !genres(&song.genre).any(|g| self.genres.contains(&g)))
    }

    pub fn is_liked(&self, song: &Track) -> bool {
        self.liked.contains_key(&song.id)
            || self.liked_recordings.contains(&song.id)
            || (!self.liked_recordings.is_empty()
                && song.video_id().is_some()
                && tagged_id(&song.artist, &song.title)
                    .is_some_and(|key| self.liked_recordings.contains(&key)))
    }

    pub fn set_liked(&mut self, id: &str, enabled: bool) {
        let key = self
            .find(id)
            .and_then(|song| tagged_id(&song.artist, &song.title));
        if enabled {
            if self.find(id).is_none() {
                return;
            }
            let labels = &self.dislike_labels;
            self.disliked.retain(|disliked| {
                disliked != id
                    && key.as_ref().is_none_or(|key| {
                        disliked != key
                            && !labels.get(disliked).is_some_and(|song| {
                                tagged_id(&song.artist, &song.title).as_ref() == Some(key)
                            })
                    })
            });
            Arc::make_mut(&mut self.liked).insert(id.into(), key);
            Arc::make_mut(&mut self.discovered).retain(|candidate| candidate != id);
        } else {
            self.clear_likes(id, key.as_deref());
        }
        self.refresh();
    }

    pub fn set_disliked(&mut self, id: &str, enabled: bool) {
        if enabled {
            let key = self
                .find(id)
                .and_then(|song| tagged_id(&song.artist, &song.title));
            self.clear_likes(id, key.as_deref());
            self.disliked.insert(id.into());
        } else {
            self.disliked.remove(id);
        }
        self.refresh();
    }

    fn clear_likes(&mut self, id: &str, recording: Option<&str>) {
        Arc::make_mut(&mut self.liked).retain(|song, key| {
            song != id
                && recording.is_none_or(|key_to_remove| key.as_deref() != Some(key_to_remove))
        });
    }

    pub fn discovery_block(&self) -> Option<&'static str> {
        if self.stream_safe && self.mode == SourceMode::Personal {
            return Some(
                "Streaming-safe mode requires a reviewed online release. Personal files do not carry verified streaming permission.",
            );
        }
        if self.youtube_game_music_only
            && !self.surprise_me
            && !self.music_categories.is_empty()
            && !self
                .music_categories
                .contains(&MusicCategory::GameSoundtracks)
        {
            return Some(
                "YouTube game music only conflicts with the selected categories. Add Video game music, or turn off the game-only choice.",
            );
        }
        if self.stream_safe
            && !self.surprise_me
            && !self.music_categories.is_empty()
            && !crate::music_policy::curated_candidates(true, self.youtube_game_music_only)
                .iter()
                .any(|song| self.category_allows(song))
        {
            return Some(
                "The reviewed streaming catalog has no releases in your selected categories. Choose an available category, or turn off Streaming-safe music when you are not broadcasting.",
            );
        }
        None
    }

    /// The first setting that keeps a song from playing, even when it is chosen directly.
    pub fn block(&self, song: &Track) -> Option<Block> {
        if !self.in_source(song) {
            Some(Block::Source)
        } else if self.is_disliked(song) {
            Some(Block::Disliked)
        } else if self.channel_blocked(song) {
            Some(Block::Channel)
        } else if !self.allowed(song) {
            Some(Block::Genre)
        } else if self.liked_only && !self.is_liked(song) {
            Some(Block::NotLiked)
        } else if !self.category_allows(song) {
            Some(Block::Category)
        } else if self.stream_safe && !crate::music_policy::streaming_allowed(song) {
            Some(Block::Streaming)
        } else if self.youtube_game_music_only && !crate::music_policy::youtube_game_music(song) {
            Some(Block::GameMusic)
        } else {
            None
        }
    }

    pub fn filter_counts(&self) -> Vec<(String, usize)> {
        let mut excluded: BTreeMap<(u8, &str), usize> = BTreeMap::new();
        let mut eligible = 0;
        for song in self.songs.iter() {
            let reason = if let Some(block) = self.block(song) {
                (block as u8, block.label())
            } else {
                match self.automatic_exclusion(song) {
                    None => {
                        eligible += 1;
                        continue;
                    }
                    Some(Exclusion::Language(_)) => (20, "Outside your song languages"),
                    Some(Exclusion::Word(_)) => (22, "Titles with a blocked word"),
                    Some(Exclusion::Unsuitable) => (23, "Marked as the wrong music"),
                    Some(_) => (21, "Skipped versions and videos"),
                }
            };
            *excluded.entry(reason).or_default() += 1;
        }
        let mut counts = vec![("Songs matching your filters".into(), eligible)];
        counts.extend(
            excluded
                .into_iter()
                .map(|((_, label), count)| (label.into(), count)),
        );
        counts
    }

    pub fn empty_filter_message(&self) -> String {
        if let Some(reason) = self.discovery_block() {
            return reason.into();
        }
        if self.liked_only {
            return "No liked songs match these choices. Like more music or turn off Only liked music.".into();
        }
        if self.mode == SourceMode::Personal {
            return "No available personal music matches these choices. Add a music folder, reconnect its drive, or enable YouTube.".into();
        }
        if self.stream_safe {
            return "No fresh reviewed streaming releases match these choices. Review categories, dislikes and repeat history. Streaming permission remains required.".into();
        }
        "No playable matches were returned. Check the filter counts, or retry the music search."
            .into()
    }

    pub fn eligible(&self, song: &Track) -> bool {
        self.allowed(song)
            && (!self.liked_only || self.is_liked(song))
            && self.category_allows(song)
            && (!self.stream_safe || crate::music_policy::streaming_allowed(song))
            && (!self.youtube_game_music_only || crate::music_policy::youtube_game_music(song))
    }

    pub fn automatic_eligible(&self, song: &Track) -> bool {
        self.eligible(song)
            && crate::youtube_playlist::automatic_candidate(song)
            && !self.disliked_elsewhere(song)
            && self.automatic_exclusion(song).is_none()
    }

    /// Whether another upload or file of the same recording was disliked.
    fn disliked_elsewhere(&self, song: &Track) -> bool {
        if self.disliked_playback.is_empty() {
            return false;
        }
        let disliked = |key: &str| self.disliked_playback.contains(key);
        // Building the key again takes longer than all other checks together.
        let stored = self.by_id.get(&song.id).and_then(|index| {
            self.own_keys
                .get(index)
                .or_else(|| self.recordings.get(*index))
        });
        debug_assert!(stored.is_none_or(|key| *key == playback_key(song)));
        stored.map_or_else(|| disliked(&playback_key(song)), |key| disliked(key))
            || self.recording_key(&song.id).is_some_and(disliked)
    }

    fn category_allows(&self, song: &Track) -> bool {
        if self.surprise_me || self.music_categories.is_empty() {
            return true;
        }
        let music = self.music_for(song);
        self.music_categories
            .iter()
            .any(|category| music.includes(*category))
    }

    pub fn playable(&self, id: &str) -> Option<&Track> {
        self.find(id)
            .filter(|s| self.in_source(s) && self.eligible(s))
    }

    pub fn refresh(&mut self) {
        self.refresh_recent();
        self.by_id = Arc::new(
            self.songs
                .iter()
                .enumerate()
                .map(|(i, s)| (s.id.clone(), i))
                .collect(),
        );
        // Keep exclusions restorable after a folder is removed, without retaining its path.
        self.dislike_labels = Arc::new(
            self.disliked
                .iter()
                .filter_map(|id| {
                    let song = self.disliked_track(id)?;
                    let label = Track {
                        id: id.clone(),
                        title: song.title.clone(),
                        artist: song.artist.clone(),
                        album: song.album.clone(),
                        genre: song.genre.clone(),
                        ..Track::default()
                    };
                    Some((id.clone(), label))
                })
                .collect(),
        );
        // A link and a tagged local file can refer to the same song.
        self.disliked_recordings = Arc::new(
            self.dislike_labels
                .values()
                .filter_map(|song| tagged_id(&song.artist, &song.title))
                .collect(),
        );
        self.disliked_playback = Arc::new(self.dislike_labels.values().map(playback_key).collect());
        self.liked_recordings = Arc::new(self.liked.values().filter_map(Clone::clone).collect());
        let remembered_keys: HashMap<_, _> = self
            .recent
            .iter()
            .map(|entry| (entry.id.as_str(), entry.key.as_str()))
            .collect();
        let mut own_keys = HashMap::new();
        self.recordings = Arc::new(
            self.songs
                .iter()
                .enumerate()
                .map(|(index, song)| {
                    let key = playback_key(song);
                    match remembered_keys.get(song.id.as_str()) {
                        Some(remembered) if *remembered != key => {
                            own_keys.insert(index, key);
                            (*remembered).to_owned()
                        }
                        _ => key,
                    }
                })
                .collect(),
        );
        self.own_keys = Arc::new(own_keys);
        let disliked_keys: Vec<_> = self
            .disliked
            .iter()
            .filter_map(|id| self.recording_key(id).map(str::to_owned))
            .collect();
        Arc::make_mut(&mut self.disliked_playback).extend(disliked_keys);
        self.refresh_readings();
        self.visible = Arc::new(
            self.songs
                .iter()
                .enumerate()
                .filter(|(_, s)| self.in_source(s) && self.eligible(s))
                .map(|(i, _)| i)
                .collect(),
        );
        let mut queue = std::mem::take(&mut self.requests);
        let mut queued_recordings = HashSet::new();
        // Source, category and liked-only switches hide requests. Permanent exclusions remove them.
        queue.retain(|r| {
            self.find(&r.id).is_some_and(|song| self.allowed(song))
                && self
                    .recording_key(&r.id)
                    .is_some_and(|key| queued_recordings.insert(key))
        });
        self.requests = queue;
    }

    /// Search results remain in memory unless the user saves or likes a track.
    pub fn add_discovered<'a>(
        &mut self,
        tracks: Vec<Track>,
        protected: impl IntoIterator<Item = &'a str>,
    ) {
        let mut incoming = HashSet::new();
        let filtered: Vec<_> = tracks
            .into_iter()
            .filter(|track| track.video_id().is_some() && self.allowed(track))
            .filter(|track| {
                !self.by_id.contains_key(&track.id) && incoming.insert(track.id.clone())
            })
            .collect();
        if filtered.is_empty() {
            return;
        }
        let discovered = Arc::make_mut(&mut self.discovered);
        let songs = Arc::make_mut(&mut self.songs);
        discovered.extend(filtered.iter().map(|track| track.id.clone()));
        songs.extend(filtered);
        let protected: HashSet<_> = protected
            .into_iter()
            .map(str::to_owned)
            .chain(self.requests.iter().map(|request| request.id.clone()))
            .collect();
        let mut old = HashSet::new();
        while discovered.len() > MAX_DISCOVERED {
            let Some(index) = discovered
                .iter()
                .position(|id| !protected.contains(id.as_str()))
            else {
                break;
            };
            let id = discovered.remove(index).expect("discovered track index");
            old.insert(id);
        }
        songs.retain(|song| !old.contains(&song.id));
        songs.sort_by_cached_key(|song| song.title.to_lowercase());
        self.refresh();
    }

    pub fn snapshot_for_storage(&self) -> Cow<'_, Self> {
        if self.discovered.is_empty() {
            return Cow::Borrowed(self);
        }
        let temporary: HashSet<_> = self.discovered.iter().map(String::as_str).collect();
        let mut snapshot = self.clone();
        Arc::make_mut(&mut snapshot.songs).retain(|track| !temporary.contains(track.id.as_str()));
        snapshot
            .requests
            .retain(|request| !temporary.contains(request.id.as_str()));
        Cow::Owned(snapshot)
    }

    pub fn merge(&mut self, additions: Vec<Track>) -> usize {
        if !self.discovered.is_empty() {
            let saved: HashSet<_> = additions.iter().map(|song| song.id.as_str()).collect();
            Arc::make_mut(&mut self.discovered).retain(|id| !saved.contains(id.as_str()));
        }
        let before = self.songs.len();
        let songs = Arc::make_mut(&mut self.songs);
        let index = Arc::make_mut(&mut self.by_id);
        for mut track in additions {
            if let Some(&i) = index.get(&track.id) {
                track.keep_edits(&songs[i]);
                songs[i] = track;
            } else {
                index.insert(track.id.clone(), songs.len());
                songs.push(track);
            }
        }
        songs.sort_by_cached_key(|s| s.title.to_lowercase());
        self.refresh();
        self.songs.len() - before
    }

    /// Older libraries stored individual songs without their original folder selections.
    pub fn migrate_paths(&mut self) {
        let mut accepted = 0;
        Arc::make_mut(&mut self.analysis).retain(|id, analysis| {
            accepted += 1;
            accepted <= 256
                && id.len() <= 512
                && analysis
                    .recording
                    .as_ref()
                    .is_none_or(|signature| signature.valid())
        });
        Arc::make_mut(&mut self.audio_aliases)
            .retain(|id, key| self.analysis.contains_key(id) && key.len() <= 512);
        self.folders = unique_paths(std::mem::take(&mut self.folders));
        for song in self.songs.iter() {
            if !song.id.starts_with("yt:")
                && !self.folders.iter().any(|root| under(&song.path, root))
            {
                self.singles.push(song.path.clone());
            }
        }
        self.singles = unique_paths(std::mem::take(&mut self.singles));
    }

    /// Reconcile a complete scan, keeping online links and temporarily inaccessible files.
    pub fn sync_library(
        &mut self,
        folders: Vec<PathBuf>,
        singles: Vec<PathBuf>,
        scan: LibraryScan,
    ) {
        self.folders = unique_paths(folders);
        self.singles = unique_paths(singles);
        // An unplugged drive can make thousands of individual files unreachable at once.
        let selected: HashSet<_> = self
            .folders
            .iter()
            .chain(&self.singles)
            .map(|path| path_key(path))
            .collect();
        let offline: HashSet<_> = scan.unavailable.iter().map(|path| path_key(path)).collect();
        let covered =
            |key: &Path, roots: &HashSet<PathBuf>| key.ancestors().any(|part| roots.contains(part));
        let mut tracks = scan.tracks;
        let mut seen = HashSet::new();
        tracks.retain(|song| {
            covered(&path_key(&song.path), &selected) && seen.insert(song.id.clone())
        });
        for song in &mut tracks {
            if let Some(previous) = self.find(&song.id) {
                song.keep_edits(previous);
            }
        }

        for previous in self.songs.iter() {
            if seen.contains(&previous.id) {
                continue;
            }
            if previous.id.starts_with("yt:") {
                tracks.push(previous.clone());
            } else if !offline.is_empty() {
                let key = path_key(&previous.path);
                if covered(&key, &selected) && covered(&key, &offline) {
                    tracks.push(previous.clone());
                }
            }
        }
        tracks.sort_by_cached_key(|song| song.title.to_lowercase());
        self.songs = Arc::new(tracks);
        self.refresh();
    }

    pub fn remove(&mut self, id: &str) {
        let Some(&index) = self.by_id.get(id) else {
            return;
        };
        let song = Arc::make_mut(&mut self.songs).remove(index);
        Arc::make_mut(&mut self.discovered).retain(|candidate| candidate != id);
        for playlist in Arc::make_mut(&mut self.playlists) {
            playlist.track_ids.retain(|candidate| candidate != id);
        }
        if !song.path.as_os_str().is_empty() {
            self.singles.retain(|file| !under(file, &song.path));
        }
        self.refresh();
    }

    pub fn edit(
        &mut self,
        id: &str,
        genre: String,
        energy: u8,
        bpm: Option<f32>,
        mood: Option<Mood>,
    ) {
        if let Some(&i) = self.by_id.get(id) {
            let song = &mut Arc::make_mut(&mut self.songs)[i];
            song.genre = genre;
            song.energy = energy.min(2);
            song.edited = true;
            // Saving an unchanged imported tempo keeps the track linked to future tag updates.
            song.bpm_override = bpm.is_some() && (song.bpm_override || bpm != song.bpm);
            song.bpm = bpm;
            song.mood_override = mood;
            self.refresh();
        }
    }

    pub fn queue(&mut self, id: String, next: bool) {
        if self.playable(&id).is_none() {
            return;
        }
        let key = self.recording_key(&id).map(str::to_owned);
        let mut requests = std::mem::take(&mut self.requests);
        requests.retain(|r| self.recording_key(&r.id) != key.as_deref());
        self.requests = requests;
        let request = Request {
            id,
            next,
            waited: 0,
        };
        if next {
            self.requests.push_front(request)
        } else {
            self.requests.push_back(request)
        }
    }

    pub fn queue_playlist_next(&mut self, ordered_ids: &[String]) -> usize {
        self.queue_playlist(ordered_ids, true)
    }

    fn queue_playlist(&mut self, ordered_ids: &[String], next: bool) -> usize {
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

    pub fn played(&mut self, id: &str) {
        let key = self.recording_key(id).map(str::to_owned);
        let (artist, album) = self.find(id).map_or_else(Default::default, |song| {
            (variety_key(&song.artist), variety_key(&song.album))
        });
        let shown = |text: &str| text.chars().take(160).collect::<String>();
        let (title, performer) = self.find(id).map_or_else(Default::default, |song| {
            (shown(&song.title), shown(&song.artist))
        });
        let signature = self
            .analysis
            .get(id)
            .and_then(|analysis| analysis.recording.clone());
        if let Some(key) = &key {
            self.refresh_recent();
            self.play_sequence += 1;
            let recent = Arc::make_mut(&mut self.recent);
            recent.retain(|entry| entry.id != id && entry.key != *key);
            recent.push_front(RecentRecording {
                id: id.into(),
                key: key.clone(),
                played_at: playback_time(),
                sequence: self.play_sequence,
                artist,
                album,
                signature,
                title,
                performer,
            });
            recent.truncate(RECENT_RECORDINGS);
        }
        let mut requests = std::mem::take(&mut self.requests);
        requests.retain(|r| self.recording_key(&r.id) != key.as_deref());
        self.requests = requests;
        let active: HashSet<_> = self
            .active_requests()
            .map(|request| request.id.clone())
            .collect();
        for pending in &mut self.requests {
            if !pending.next && active.contains(&pending.id) {
                pending.waited = pending.waited.saturating_add(1);
            }
        }
    }

    /// Explicit requests have priority. Smart requests can defer for three selections.
    #[cfg(test)]
    fn pick(
        &self,
        energy: u8,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        self.pick_matching(
            SituationRule {
                energy,
                mood: Mood::Any,
            },
            history,
            unavailable,
        )
    }

    #[cfg(test)]
    fn pick_matching(
        &self,
        rule: SituationRule,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        self.pick_for_situation(rule, None, history, unavailable)
    }

    fn music_for(&self, song: &Track) -> MusicMatch {
        self.reading(song).music
    }

    pub fn match_score(
        &self,
        song: &Track,
        rule: SituationRule,
        situation: Option<Situation>,
    ) -> (u8, u8, u16) {
        if self.surprise_me {
            self.music_for(song).score(song, rule, situation)
        } else {
            let (energy, mood) = song.fit(rule);
            (energy, mood, 0)
        }
    }

    pub fn pick_for_situation(
        &self,
        rule: SituationRule,
        situation: Option<Situation>,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        self.pick_with_anchor(rule, situation, None, history, unavailable)
    }

    /// The song for a change in the middle of another one. Its energy has to fit better than that
    /// of the playing song, and it must not be one that was heard a moment ago.
    pub fn pick_for_change(
        &self,
        rule: SituationRule,
        situation: Option<Situation>,
        current: &Track,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        let now = current.fit(rule).0;
        let candidates = self
            .automatic_pool(rule, situation, history, unavailable)
            .into_iter()
            .filter(|candidate| {
                !candidate.blocked
                    && candidate.song.fit(rule).0 < now
                    && !self.recent_scene_repeat(candidate.song)
            })
            .collect::<Vec<_>>();
        let best = candidates
            .iter()
            .map(|candidate| candidate.song.fit(rule).0)
            .min()?;
        self.best_automatic(
            candidates
                .into_iter()
                .filter(|candidate| candidate.song.fit(rule).0 == best),
            None,
            history,
        )
        .map(|candidate| candidate.song)
    }

    pub fn pick_related(
        &self,
        anchor: &Track,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        self.pick_with_anchor(
            SituationRule {
                energy: anchor.energy,
                mood: anchor.soundtrack_mood(),
            },
            None,
            Some(anchor),
            history,
            unavailable,
        )
    }

    pub fn preview_for_situation(
        &self,
        rule: SituationRule,
        situation: Option<Situation>,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
        limit: usize,
    ) -> Vec<String> {
        self.preview_with_anchor(rule, situation, None, history, unavailable, limit)
    }

    pub fn preview_related(
        &self,
        anchor: &Track,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
        limit: usize,
    ) -> Vec<String> {
        self.preview_with_anchor(
            SituationRule {
                energy: anchor.energy,
                mood: anchor.soundtrack_mood(),
            },
            None,
            Some(anchor),
            history,
            unavailable,
            limit,
        )
    }

    fn preview_with_anchor(
        &self,
        rule: SituationRule,
        situation: Option<Situation>,
        anchor: Option<&Track>,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
        limit: usize,
    ) -> Vec<String> {
        // Reservations change suggestion order, never the actual repeat window.
        let pool = self.automatic_pool(rule, situation, history, unavailable);
        let mut preview_history = history.clone();
        let mut reserved = HashSet::new();
        let mut result = Vec::new();
        while result.len() < limit {
            let next = self.best_automatic(
                pool.iter()
                    .copied()
                    .filter(|candidate| !reserved.contains(candidate.key)),
                anchor,
                &preview_history,
            );
            let Some(candidate) = next else { break };
            reserved.insert(candidate.key);
            preview_history.push_front(candidate.song.id.clone());
            result.push(candidate.song.id.clone());
        }
        result
    }

    fn pick_with_anchor(
        &self,
        rule: SituationRule,
        situation: Option<Situation>,
        anchor: Option<&Track>,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        let pending = self
            .active_requests()
            .filter(|r| !unavailable.contains(&r.id))
            .filter_map(|r| self.playable(&r.id).map(|song| (r, song)));
        if let Some((_, song)) = pending
            .clone()
            .find(|(r, _)| r.next || r.waited >= MAX_WAIT)
            .or_else(|| pending.clone().find(|(_, song)| song.fit(rule) == (0, 0)))
        {
            return Some(song);
        }

        let current = history.front().and_then(|id| self.find(id));
        let repeated = |song: &Track| {
            current.is_some_and(|last| {
                last.id == song.id
                    || (!last.artist.is_empty()
                        && !last.title.is_empty()
                        && last.artist.eq_ignore_ascii_case(&song.artist)
                        && last.title.eq_ignore_ascii_case(&song.title))
            })
        };
        let best = self
            .best_automatic(
                self.automatic_pool(rule, situation, history, unavailable)
                    .into_iter(),
                anchor,
                history,
            )
            .map(|candidate| candidate.song);
        let waiting = pending
            .map(|(_, song)| song)
            .min_by_key(|song| (repeated(song), self.match_score(song, rule, situation)));
        match (best, waiting) {
            (Some(s), Some(request))
                if (
                    repeated(request),
                    self.match_score(request, rule, situation),
                ) <= (repeated(s), self.match_score(s, rule, situation)) =>
            {
                Some(request)
            }
            (Some(s), _) => Some(s),
            (None, request) => request,
        }
    }

    fn best_automatic<'a>(
        &'a self,
        candidates: impl Iterator<Item = rotation::Candidate<'a>>,
        anchor: Option<&Track>,
        history: &VecDeque<String>,
    ) -> Option<rotation::Candidate<'a>> {
        let alternate_sources = self.mode == SourceMode::Both && !self.surprise_me;
        let previous_id = history
            .front()
            .map(String::as_str)
            .or_else(|| self.recent.front().map(|entry| entry.id.as_str()));
        let prefer_link = alternate_sources && previous_id.is_some_and(|id| !id.starts_with("yt:"));
        let affinity = |song: &Track| {
            anchor.map_or(0, |anchor| {
                if !anchor.artist.trim().is_empty()
                    && anchor.artist.eq_ignore_ascii_case(&song.artist)
                {
                    0_u8
                } else if genres(&anchor.genre).any(|genre| genres(&song.genre).any(|g| g == genre))
                {
                    1
                } else {
                    2
                }
            })
        };
        let mut variety_seen = HashSet::new();
        let variety_history: Vec<_> = history
            .iter()
            .filter_map(|id| self.find(id))
            .filter_map(|song| {
                Some((
                    self.recording_key(&song.id)?,
                    variety_key(&song.artist),
                    variety_key(&song.album),
                ))
            })
            .chain(self.recent.iter().map(|entry| {
                (
                    self.recording_key(&entry.id).unwrap_or(entry.key.as_str()),
                    entry.artist.clone(),
                    entry.album.clone(),
                )
            }))
            .filter(|(key, _, _)| variety_seen.insert(*key))
            .take(3)
            .map(|(_, artist, album)| (artist, album))
            .collect();
        let variety = |song: &Track| -> u8 {
            if !self.variety {
                return 0;
            }
            let artist = variety_key(&song.artist);
            let album = variety_key(&song.album);
            variety_history
                .iter()
                .enumerate()
                .map(|(index, (previous_artist, previous_album))| {
                    let weight = if index == 0 { 3 } else { 1 };
                    weight
                        * (u8::from(!artist.is_empty() && artist == *previous_artist)
                            + u8::from(!album.is_empty() && album == *previous_album))
                })
                .sum()
        };
        candidates
            .filter(|candidate| !candidate.blocked)
            .min_by_key(|candidate| {
                (
                    // Visit unheard or older suitable recordings before replaying
                    // the same exact mood match after every change in the game.
                    candidate.last_sequence,
                    candidate.fit,
                    variety(candidate.song),
                    affinity(candidate.song),
                    alternate_sources && candidate.song.id.starts_with("yt:") != prefer_link,
                    self.rotation_tie_break(candidate.key),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variety_prefers_another_artist_only_after_the_music_fits() {
        let mut db = Catalog {
            mode: SourceMode::Personal,
            ..Catalog::default()
        };
        let track = |id: &str, artist: &str, mood, energy| Track {
            id: id.into(),
            title: id.into(),
            artist: artist.into(),
            album: format!("{artist} album"),
            mood_override: Some(mood),
            energy,
            ..Track::default()
        };
        db.merge(vec![
            track("anchor", "First artist", Mood::Ambient, 0),
            track("same-artist", "First artist", Mood::Ambient, 0),
            track("wrong-fit", "Third artist", Mood::Epic, 2),
            track("varied", "Second artist", Mood::Ambient, 0),
        ]);
        db.played("anchor");
        let history = VecDeque::from(["anchor".into()]);
        let rule = SituationRule {
            mood: Mood::Ambient,
            energy: 0,
        };
        assert_eq!(
            db.pick_matching(rule, &history, &BTreeSet::new())
                .unwrap()
                .id,
            "varied"
        );
        db.variety = false;
        assert!(matches!(
            db.pick_matching(rule, &history, &BTreeSet::new())
                .unwrap()
                .id
                .as_str(),
            "same-artist" | "varied"
        ));
        db.variety = true;
        db.set_disliked("varied", true);
        assert_eq!(
            db.pick_matching(rule, &history, &BTreeSet::new())
                .unwrap()
                .id,
            "same-artist"
        );
    }

    #[test]
    fn explicit_least_recent_replay_preserves_source_likes_dislikes_and_history() {
        let mut db = Catalog {
            mode: SourceMode::Personal,
            ..Catalog::default()
        };
        db.merge(vec![
            local("first", "/first.flac"),
            local("second", "/second.flac"),
        ]);
        db.played("first");
        db.played("second");
        db.played("first");
        assert_eq!(
            db.pick(0, &VecDeque::new(), &BTreeSet::new()).unwrap().id,
            "second"
        );
        assert_eq!(
            db.replay_candidate(&BTreeSet::new(), None).unwrap().id,
            "second"
        );
        db.liked_only = true;
        db.set_liked("first", true);
        assert_eq!(
            db.replay_candidate(&BTreeSet::new(), None).unwrap().id,
            "first"
        );
        assert!(
            db.replay_candidate(&BTreeSet::from(["first".into()]), None)
                .is_none()
        );
        assert!(
            db.replay_candidate(&BTreeSet::new(), Some("first"))
                .is_none()
        );
        db.set_disliked("first", true);
        assert!(db.replay_candidate(&BTreeSet::new(), None).is_none());
        assert_eq!(db.recent.len(), 2);
        assert!(db.recently_played(db.find("second").unwrap()));
    }

    fn link() -> Track {
        Track::from_link("https://youtu.be/01234567890", "Link", "Singer", "Dance", 0).unwrap()
    }

    fn local(id: &str, path: &str) -> Track {
        Track {
            id: id.into(),
            path: path.into(),
            title: id.into(),
            ..Track::default()
        }
    }

    #[test]
    fn saved_playlist_keeps_order_and_promotes_discovered_tracks() {
        let mut db = Catalog::default();
        let online = link();
        db.add_discovered(vec![online.clone()], None);
        db.merge(vec![local("second", "D:/second.flac")]);
        let order = vec![online.id.clone(), "second".into()];
        db.save_playlist(
            "playlist-a".into(),
            "Mix".into(),
            [order.clone(), vec![online.id.clone(), "missing".into()]].concat(),
        );
        assert_eq!(db.playlists[0].track_ids, order);
        let bytes = serde_json::to_vec(db.snapshot_for_storage().as_ref()).unwrap();
        let mut restored: Catalog = serde_json::from_slice(&bytes).unwrap();
        restored.refresh();
        assert_eq!(restored.playlists[0].track_ids, order);
        assert!(restored.find(&online.id).is_some());
        restored.save_playlist("playlist-a".into(), "New mix".into(), vec!["second".into()]);
        assert_eq!(restored.playlists.len(), 1);
        assert_eq!(restored.playlists[0].title, "New mix");
        assert_eq!(restored.playlists[0].track_ids, ["second"]);
    }

    #[test]
    fn playlist_batch_queues_only_eligible_members_with_existing_priorities() {
        let mut db = library();
        db.merge(vec![local("outside", "D:/outside.flac")]);
        db.save_playlist(
            "playlist-a".into(),
            "Mix".into(),
            ["c", "b", "a"].map(String::from).to_vec(),
        );
        db.set_disliked("b", true);
        db.queue("outside".into(), true);
        let selection = ["outside", "a", "a", "b", "c"].map(String::from);
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &selection, PlaylistAction::QueueNext),
            2
        );
        let queue = |db: &Catalog| {
            db.requests
                .iter()
                .map(|r| (r.id.clone(), r.next))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            queue(&db),
            [
                ("c".into(), true),
                ("a".into(), true),
                ("outside".into(), true)
            ]
        );
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &selection, PlaylistAction::QueueAdaptive),
            2
        );
        assert_eq!(
            queue(&db),
            [
                ("outside".into(), true),
                ("c".into(), false),
                ("a".into(), false)
            ]
        );
        db.liked_only = true;
        db.refresh();
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &selection, PlaylistAction::QueueNext),
            0
        );
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &selection, PlaylistAction::Like),
            2
        );
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &selection, PlaylistAction::QueueNext),
            2
        );
        assert_eq!(db.playlists[0].track_ids, ["c", "b", "a"]);
    }

    #[test]
    fn bulk_reactions_cover_a_thousand_tracks_and_remove_matching_requests() {
        let tracks: Vec<_> = (0..1_000)
            .map(|i| {
                Track::from_link(
                    &format!("https://youtu.be/b{i:010}"),
                    &format!("Track {i}"),
                    "Test artist",
                    "Pop",
                    1,
                )
                .unwrap()
            })
            .collect();
        let ids: Vec<_> = tracks.iter().map(|track| track.id.clone()).collect();
        let equivalent = Track {
            id: tagged_id(&tracks[0].artist, &tracks[0].title).unwrap(),
            title: tracks[0].title.clone(),
            artist: tracks[0].artist.clone(),
            path: "D:/equivalent.flac".into(),
            ..Track::default()
        };
        let mut db = Catalog::default();
        db.merge(tracks);
        db.merge(vec![equivalent.clone()]);
        db.save_playlist("playlist-a".into(), "Mix".into(), ids.clone());
        db.set_mode(SourceMode::Personal);
        db.liked_only = true;
        db.refresh();
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &ids, PlaylistAction::Like),
            1_000
        );
        assert!(db.is_liked(&equivalent));
        db.set_mode(SourceMode::Both);
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &ids, PlaylistAction::QueueNext),
            1_000
        );
        db.queue(equivalent.id.clone(), false);
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &ids, PlaylistAction::Dislike),
            1_000
        );
        assert!(db.requests.is_empty());
        assert!(db.liked.is_empty());
        assert!(db.is_disliked(&equivalent));
        assert_eq!(db.playlists[0].track_ids.len(), 1_000);
        db.remove(&ids[0]);
        let bytes = serde_json::to_vec(db.snapshot_for_storage().as_ref()).unwrap();
        let mut restored: Catalog = serde_json::from_slice(&bytes).unwrap();
        restored.refresh();
        assert!(restored.find(&ids[0]).is_none());
        assert!(restored.is_disliked(&equivalent));
    }

    #[test]
    fn genre_blocks_affect_playlist_queueing_and_leave_reactions_available() {
        let mut db = Catalog::default();
        let track = link();
        let ids = vec![track.id.clone()];
        db.merge(vec![track.clone()]);
        db.save_playlist("playlist-a".into(), "Mix".into(), ids.clone());
        db.genres.insert("dance".into());
        db.refresh();

        assert_eq!(
            db.apply_playlist_selection("playlist-a", &ids, PlaylistAction::QueueNext),
            0
        );
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &ids, PlaylistAction::Like),
            1
        );
        assert!(db.is_liked(&track));
        assert_eq!(
            db.apply_playlist_selection("playlist-a", &ids, PlaylistAction::Dislike),
            1
        );
        assert!(db.is_disliked(&track));
        assert!(!db.is_liked(&track));
    }

    #[test]
    fn selected_categories_and_liked_only_hold_requests_until_eligible() {
        use MusicCategory::{Anime, GameSoundtracks, Pop, Rap};
        let mut db = Catalog::default();
        db.merge(vec![
            Track {
                title: "The Long Fight".into(),
                album: "Lakeside Adventure Video Game Soundtrack".into(),
                ..local("game", "D:/game.ogg")
            },
            Track {
                genre: "Anime, J-Pop".into(),
                ..local("anime", "D:/anime.flac")
            },
            Track {
                genre: "Hip-Hop".into(),
                ..local("rap", "D:/rap.wav")
            },
        ]);
        db.queue("rap".into(), true);
        db.music_categories.extend([GameSoundtracks, Anime]);
        db.refresh();
        assert_eq!(db.visible.len(), 2);
        assert!(db.playable("rap").is_none());
        assert_eq!(db.active_requests().count(), 0);
        assert_eq!(db.requests.len(), 1);
        db.music_categories = BTreeSet::from([Rap, Pop]);
        db.refresh();
        assert!(db.playable("anime").is_some());
        assert_eq!(db.active_requests().count(), 1);
        db.set_liked("rap", true);
        db.liked_only = true;
        db.refresh();
        assert!(db.playable("anime").is_none());
        assert!(db.playable("rap").is_some());
        db.set_disliked("rap", true);
        assert!(db.playable("rap").is_none());
        assert!(!db.is_liked(db.find("rap").unwrap()));
        assert!(db.requests.is_empty());
    }

    #[test]
    fn surprise_uses_lyrics_theme_and_tempo_without_lifting_blocks() {
        let mut db = Catalog {
            music_categories: BTreeSet::from([MusicCategory::Pop]),
            surprise_me: true,
            ..Catalog::default()
        };
        db.merge(vec![
            Track {
                genre: "Synthwave".into(),
                energy: 2,
                bpm: Some(146.),
                lyric_themes: crate::music_match::lyric_themes("speed to the finish line"),
                ..local("pace", "D:/pace.wav")
            },
            Track {
                genre: "Synthwave".into(),
                energy: 2,
                bpm: Some(112.),
                ..local("angle", "D:/angle.wav")
            },
        ]);
        let rule = SituationRule {
            energy: 2,
            mood: Mood::Any,
        };
        let pick = |db: &Catalog| {
            db.pick_for_situation(
                rule,
                Some(Situation::RacePressure),
                &VecDeque::new(),
                &BTreeSet::new(),
            )
            .map(|s| s.id.clone())
        };
        assert_eq!(pick(&db).as_deref(), Some("pace"));
        db.set_disliked("pace", true);
        assert_eq!(pick(&db).as_deref(), Some("angle"));
        db.genres.insert("synthwave".into());
        db.refresh();
        assert!(pick(&db).is_none());
    }

    #[test]
    fn discovery_only_saves_explicit_library_changes() {
        let mut db = Catalog::default();
        let blocked = link();
        let discovered = Track::from_link(
            "https://youtu.be/01234567891",
            "Search song",
            "Artist",
            "Pop",
            1,
        )
        .unwrap();
        db.add_discovered(vec![blocked.clone(), discovered.clone()], None);
        assert!(db.find(&discovered.id).is_some());
        db.queue(blocked.id.clone(), true);
        let temporary = db.snapshot_for_storage();
        assert!(temporary.songs.is_empty());
        assert!(temporary.requests.is_empty());
        drop(temporary);
        db.set_liked(&discovered.id, true);
        db.set_disliked(&blocked.id, true);
        assert!(!db.allowed(&blocked));
        let encoded = serde_json::to_string(db.snapshot_for_storage().as_ref()).unwrap();
        let mut loaded: Catalog = serde_json::from_str(&encoded).unwrap();
        loaded.refresh();
        assert!(loaded.find(&blocked.id).is_none());
        assert!(loaded.find(&discovered.id).is_some());
        assert!(loaded.is_liked(&discovered));
        assert!(loaded.is_disliked(&blocked));
        assert_eq!(
            loaded.disliked_track(&blocked.id).unwrap().title,
            blocked.title
        );
        assert!(loaded.requests.is_empty());
    }

    #[test]
    fn local_reactions_apply_to_matching_recordings() {
        let mut db = Catalog::default();
        let online = link();
        let local = Track {
            id: tagged_id(&online.artist, &online.title).unwrap(),
            title: online.title.clone(),
            artist: online.artist.clone(),
            ..local("shared-song", "D:/shared-song.flac")
        };
        db.merge(vec![online.clone(), local.clone()]);
        db.set_liked(&online.id, true);
        assert!(db.is_liked(&local));
        db.set_disliked(&local.id, true);
        assert!(db.is_disliked(&online));
        assert!(!db.is_liked(&online));
        db.set_liked(&online.id, true);
        assert!(db.is_liked(&local));
        assert!(!db.is_disliked(&local));
        db.set_liked(&local.id, false);
        assert!(!db.is_liked(&online));
    }

    #[test]
    fn discovery_bounds_results_without_evicting_active_requests_or_tracks() {
        let mut db = Catalog::default();
        let track = |i| {
            Track::from_link(
                &format!("https://youtu.be/a{i:010}"),
                &format!("Song {i}"),
                "Artist",
                "Pop",
                1,
            )
            .unwrap()
        };
        let first = track(0).id;
        let current = track(1).id;
        let pruned = track(2).id;
        db.add_discovered((0..MAX_DISCOVERED).map(track).collect(), None);
        db.queue(first.clone(), true);
        db.add_discovered(vec![track(MAX_DISCOVERED)], Some(current.as_str()));
        assert!(db.find(&first).is_some());
        assert!(db.find(&current).is_some());
        assert!(db.find(&pruned).is_none());
        assert_eq!(db.songs.len(), MAX_DISCOVERED);
    }

    fn library() -> Catalog {
        let mut c = Catalog::default();
        c.merge(vec![
            Track {
                id: "a".into(),
                genre: "Metal, Rock".into(),
                energy: 2,
                ..Track::default()
            },
            Track {
                id: "b".into(),
                genre: "Jazz".into(),
                energy: 0,
                ..Track::default()
            },
            Track {
                id: "c".into(),
                genre: "Pop".into(),
                energy: 0,
                ..Track::default()
            },
        ]);
        c
    }

    #[test]
    fn scenario_mood_distinguishes_tracks_of_the_same_energy() {
        let mut db = Catalog::default();
        let track = |id: &str, mood| Track {
            id: id.into(),
            title: id.into(),
            energy: 2,
            mood_override: Some(mood),
            ..Default::default()
        };
        db.merge(vec![track("epic", Mood::Epic), track("tense", Mood::Tense)]);
        let rule = SituationRule {
            energy: 2,
            mood: Mood::Tense,
        };
        let history = VecDeque::new();
        let unavailable = BTreeSet::new();
        assert_eq!(
            db.pick_matching(rule, &history, &unavailable).unwrap().id,
            "tense"
        );
        db.queue("epic".into(), true);
        assert_eq!(
            db.pick_matching(rule, &history, &unavailable).unwrap().id,
            "epic"
        );
    }

    #[test]
    fn ordered_playlist_keeps_its_order_and_filters_exclusions() {
        let mut db = library();
        db.queue("c".into(), false);
        db.disliked.insert("b".into());
        db.refresh();
        assert_eq!(
            db.queue_playlist_next(&["a".into(), "b".into(), "c".into(), "a".into()]),
            2
        );
        assert_eq!(
            db.active_requests()
                .map(|request| request.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "c"]
        );
        assert!(db.active_requests().all(|request| request.next));
    }

    #[test]
    fn smart_wait_is_bounded_and_next_wins() {
        let mut c = library();
        c.merge(vec![Track {
            id: "d".into(),
            energy: 0,
            ..Track::default()
        }]);
        let history = VecDeque::new();
        let bad = BTreeSet::new();
        c.queue("a".into(), false);
        assert_eq!(c.pick(2, &history, &bad).unwrap().id, "a");
        for _ in 0..3 {
            let id = c.pick(0, &history, &bad).unwrap().id.clone();
            assert_ne!(id, "a");
            c.played(&id);
        }
        assert_eq!(c.pick(0, &history, &bad).unwrap().id, "a");
        c.queue("c".into(), true);
        assert_eq!(c.pick(2, &history, &bad).unwrap().id, "c");
    }

    #[test]
    fn recent_recordings_survive_cache_eviction_and_old_or_future_timestamps() {
        let mut db = Catalog::default();
        let mut last = Track::default();
        for number in 0..140 {
            let song = Track::from_link(
                &format!("https://youtu.be/a{number:010}"),
                &format!("Specific song {number}"),
                "Band",
                "",
                1,
            )
            .unwrap();
            db.add_discovered(vec![song.clone()], None);
            db.played(&song.id);
            last = song;
        }
        assert_eq!(db.recent.len(), 140);
        assert!(db.songs.len() <= MAX_DISCOVERED);
        let mut alias = last.clone();
        alias.id = "yt:abcdefghij0".into();
        alias.artist = "Different uploader".into();
        alias.title = format!("Band - {} (Official Audio)", last.title);
        assert!(db.recently_played(&alias));
        Arc::make_mut(&mut db.recent).front_mut().unwrap().played_at = 1;
        db.refresh();
        assert!(db.recently_played(&alias));
        Arc::make_mut(&mut db.recent).front_mut().unwrap().played_at = u64::MAX;
        db.refresh();
        assert!(db.recently_played(&alias));
        let saved = serde_json::to_vec(db.snapshot_for_storage().as_ref()).unwrap();
        let mut restored: Catalog = serde_json::from_slice(&saved).unwrap();
        restored.refresh();
        assert!(restored.songs.is_empty());
        assert!(restored.recently_played(&alias));
        let mut changed = last;
        changed.title = "Metadata changed for the same video".into();
        assert!(restored.recently_played(&changed));
    }

    #[test]
    fn disliking_an_upload_blocks_recognized_alternatives_from_automatic_selection() {
        let mut db = Catalog::default();
        let original = Track::from_link(
            "https://youtu.be/abcdefghij0",
            "A specific song",
            "Band - Topic",
            "",
            1,
        )
        .unwrap();
        let alias = Track::from_link(
            "https://youtu.be/abcdefghij1",
            "Band - A specific song (Official Audio)",
            "Another uploader",
            "",
            1,
        )
        .unwrap();
        db.merge(vec![original.clone(), alias.clone()]);
        db.set_disliked(&original.id, true);
        assert!(!db.automatic_eligible(&alias));
        assert!(db.pick(1, &VecDeque::new(), &BTreeSet::new()).is_none());
        let saved = serde_json::to_vec(&db).unwrap();
        let mut restored: Catalog = serde_json::from_slice(&saved).unwrap();
        restored.refresh();
        assert!(!restored.automatic_eligible(&alias));
        assert!(restored.disliked.contains(&original.id));
        restored.set_disliked(&original.id, false);
        assert!(restored.automatic_eligible(&alias));
    }
    #[test]
    fn bans_survive_reimport_and_reload() {
        let mut c = library();
        c.queue("a".into(), true);
        c.queue("b".into(), false);
        c.genres.extend(genres(" ROCK "));
        c.disliked.insert("b".into());
        c.refresh();
        assert!(c.requests.is_empty());
        let mut loaded: Catalog =
            serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        loaded.refresh();
        loaded.merge(library().songs.as_ref().clone());
        loaded.queue("b".into(), true);
        assert_eq!(loaded.visible.len(), 1);
        assert!(loaded.requests.is_empty());
        assert_eq!(
            loaded
                .pick(2, &VecDeque::new(), &BTreeSet::new())
                .unwrap()
                .id,
            "c"
        );
        loaded.disliked.insert("c".into());
        loaded.refresh();
        assert!(loaded.pick(0, &VecDeque::new(), &BTreeSet::new()).is_none());
    }
    #[test]
    fn links_use_only_the_official_host_and_canonical_id() {
        let add = |s| Track::from_link(s, "Title", "", "", 0);
        assert!(add("https://music.youtube.com.example.org/watch?v=01234567890").is_none());
        assert!(add("https://youtu.be/abc").is_none());
        let song = add("https://youtu.be/01234567890?extra=x").unwrap();
        assert_eq!(
            song.link().unwrap(),
            "https://music.youtube.com/watch?v=01234567890"
        );
        assert_eq!(
            song.id,
            add("https://music.youtube.com/watch?v=01234567890")
                .unwrap()
                .id
        );
    }
    #[test]
    fn dislike_covers_matching_copies_across_sources() {
        let mut db = Catalog::default();
        let link = Track::from_link(
            "https://youtu.be/01234567890",
            "My Title",
            "My Artist",
            "Rock",
            1,
        )
        .unwrap();
        let local = Track {
            id: tagged_id("my artist", "my title").unwrap(),
            title: "my title".into(),
            artist: "my artist".into(),
            ..Default::default()
        };
        db.merge(vec![local.clone(), link.clone()]);
        db.queue(local.id.clone(), true);
        db.disliked.insert(link.id);
        db.refresh();
        assert!(db.visible.is_empty() && db.requests.is_empty());
        db.disliked.clear();
        db.disliked.insert(local.id);
        db.refresh();
        assert!(db.visible.is_empty());
    }

    #[test]
    fn moving_a_request_does_not_duplicate_it() {
        let mut c = library();
        c.queue("a".into(), false);
        c.queue("a".into(), true);
        assert_eq!(c.requests.len(), 1);
        c.edit("a", "Pop".into(), 1, None, None);
        c.genres.insert("pop".into());
        c.refresh();
        assert!(c.requests.is_empty());
    }

    #[test]
    fn requests_wait_while_their_source_is_disabled_but_exclusions_remove_them() {
        let mut db = library();
        let yt = link();
        db.merge(vec![yt.clone()]);
        db.queue("b".into(), false);
        db.queue(yt.id.clone(), true);
        db.set_mode(SourceMode::Personal);
        assert_eq!(db.visible.len(), 3);
        assert!(db.playable(&yt.id).is_none());
        assert_eq!(db.active_requests().next().unwrap().id, "b");
        assert_eq!(
            db.pick(0, &VecDeque::new(), &BTreeSet::new()).unwrap().id,
            "b"
        );
        db.set_mode(SourceMode::YouTube);
        db.queue("a".into(), true);
        assert_eq!(db.requests.len(), 2);
        assert_eq!(db.visible.len(), 1);
        assert_eq!(
            db.pick(2, &VecDeque::new(), &BTreeSet::new()).unwrap().id,
            yt.id
        );
        db.played(&yt.id);
        assert_eq!(db.requests.front().unwrap().waited, 0);
        db.genres.insert("jazz".into());
        db.set_mode(SourceMode::Both);
        assert!(db.requests.is_empty());
        db.queue(yt.id.clone(), false);
        db.set_mode(SourceMode::Personal);
        db.disliked.insert(yt.id);
        db.refresh();
        assert!(db.requests.is_empty());
    }

    #[test]
    fn mixed_rotation_prefers_intensity_then_alternates_sources_without_repeats() {
        let mut db = library();
        let yt = link();
        db.merge(vec![yt.clone()]);
        let from_local = VecDeque::from(["b".into()]);
        let from_link = VecDeque::from([yt.id.clone()]);
        let ok = BTreeSet::new();
        assert_eq!(db.pick(0, &from_local, &ok).unwrap().id, yt.id);
        assert_eq!(db.pick(2, &from_local, &ok).unwrap().id, "a");
        assert!(matches!(
            db.pick(0, &from_link, &ok).unwrap().id.as_str(),
            "b" | "c"
        ));
        let unavailable = BTreeSet::from(["c".into(), yt.id]);
        assert_eq!(db.pick(0, &from_local, &unavailable).unwrap().id, "a");
    }

    #[test]
    fn older_library_migrates_and_saves_playback_preferences() {
        let yt = link();
        let mut db: Catalog = serde_json::from_value(serde_json::json!({
            "songs": [local("one","D:/Audio/one.wav"), local("two","D:/Other/two.wav"), yt]
        }))
        .unwrap();
        assert_eq!(db.mode, SourceMode::Both);
        assert_eq!(db.output_device, None);
        db.folders.push("d:/audio".into());
        db.migrate_paths();
        db.migrate_paths();
        assert_eq!(db.singles, [PathBuf::from("D:/Other/two.wav")]);
        db.set_mode(SourceMode::YouTube);
        db.output_device = Some("USB audio".into());
        let mut loaded: Catalog =
            serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
        loaded.refresh();
        assert_eq!(loaded.mode, SourceMode::YouTube);
        assert_eq!(loaded.output_device.as_deref(), Some("USB audio"));
        assert_eq!(loaded.visible.len(), 1);
        assert_eq!(loaded.folders, db.folders);
        assert_eq!(loaded.singles, db.singles);
    }

    #[test]
    fn older_library_keeps_light_green_and_roundtrips_custom_appearance() {
        use crate::appearance::{Mode, Preferences, Theme};

        let mut db: Catalog = serde_json::from_value(serde_json::json!({
            "songs": [local("one", "D:/Audio/one.wav")],
            "volume": 0.42,
            "auto_queue": false
        }))
        .unwrap();
        assert_eq!(db.appearance, Preferences::default());
        assert_eq!(db.appearance.mode, Mode::Light);
        assert_eq!(db.appearance.theme, Theme::Green);
        assert_eq!(db.appearance.custom_accent, None);

        db.appearance = Preferences {
            mode: Mode::Dark,
            theme: Theme::Teal,
            custom_accent: Some([23, 183, 220]),
            animations_enabled: false,
        };
        let loaded: Catalog = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
        assert_eq!(loaded.appearance, db.appearance);
        assert_eq!(loaded.songs[0].id, "one");
        assert_eq!(loaded.volume, 0.42);
        assert!(!loaded.auto_queue);
    }

    #[test]
    fn folder_sync_keeps_loose_files_links_offline_tracks_and_prior_edits() {
        let mut db = Catalog::default();
        let yt = link();
        let loose = local("loose", "D:/one.wav");
        db.merge(vec![
            yt.clone(),
            loose.clone(),
            local("gone", "D:/Music/gone.wav"),
            local("keep", "D:/Music/old.wav"),
            local("offline", "E:/Music/CD/copied.wav"),
            local("removed", "F:/Audio/removed.wav"),
        ]);
        db.edit("keep", "Ambient".into(), 2, None, None);
        db.queue("gone".into(), true);
        db.queue("offline".into(), false);
        db.disliked.insert("removed".into());
        db.refresh();
        db.sync_library(
            vec!["D:/Music".into(), "E:/Music".into()],
            vec![loose.path.clone()],
            LibraryScan {
                tracks: vec![local("keep", "D:/Music/new.wav"), loose],
                unavailable: vec!["e:/music".into(), "F:/Audio".into()],
                ..Default::default()
            },
        );
        assert_eq!(db.songs.len(), 4);
        assert!(db.find(&yt.id).is_some());
        assert!(db.find("gone").is_none() && db.find("removed").is_none());
        assert_eq!(db.requests.len(), 1);
        assert_eq!(db.requests[0].id, "offline");
        let keep = db.find("keep").unwrap();
        assert!(keep.path.ends_with("new.wav"));
        assert_eq!((&*keep.genre, keep.energy), ("Ambient", 2));
        let removed = db.disliked_track("removed").unwrap();
        assert!(removed.path.as_os_str().is_empty());
        db.remove("loose");
        assert!(db.singles.is_empty() && db.find("loose").is_none());
        db.merge(vec![local("removed", "F:/Audio/removed.wav")]);
        assert!(db.playable("removed").is_none());
        db.disliked.clear();
        db.refresh();
        assert!(db.playable("removed").is_some());
    }

    #[test]
    fn rescans_update_automatic_tags_and_tempo_but_keep_user_overrides() {
        let mut db = Catalog::default();
        let inputs = |bpm: f32, genre: &str, energy| {
            ["edited", "auto", "manual"]
                .into_iter()
                .map(|id| Track {
                    bpm: Some(bpm),
                    genre: genre.into(),
                    energy,
                    ..local(id, &format!("D:/Music/{id}.wav"))
                })
                .collect()
        };
        db.merge(inputs(70., "Ambient", 0));
        db.edit("edited", "Custom".into(), 1, Some(70.), None);
        db.edit("manual", "Custom".into(), 1, Some(117.5), None);
        let mut db: Catalog = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
        db.refresh();
        db.edit("manual", "Other".into(), 2, Some(117.5), None);
        db.merge(inputs(142., "Metal", 2));
        let check = |db: &Catalog, bpm: f32, genre: &str, energy| {
            let edited = db.find("edited").unwrap();
            let automatic = db.find("auto").unwrap();
            let manual = db.find("manual").unwrap();
            assert!(edited.edited && !automatic.edited);
            assert!(manual.bpm_override && !edited.bpm_override);
            assert_eq!(manual.bpm, Some(117.5));
            assert_eq!((edited.genre.as_str(), edited.energy), ("Custom", 1));
            assert_eq!(
                (automatic.genre.as_str(), automatic.energy),
                (genre, energy)
            );
            assert_eq!((edited.bpm, automatic.bpm), (Some(bpm), Some(bpm)));
        };
        check(&db, 142., "Metal", 2);
        db.sync_library(
            vec!["D:/Music".into()],
            vec![],
            LibraryScan {
                tracks: inputs(84., "Chill", 0),
                ..Default::default()
            },
        );
        check(&db, 84., "Chill", 0);
        db.edit("manual", "Other".into(), 2, None, None);
        db.merge(inputs(97., "Pop", 1));
        assert_eq!(db.find("manual").unwrap().bpm, Some(97.));
        assert!(!db.find("manual").unwrap().bpm_override);
    }
}
