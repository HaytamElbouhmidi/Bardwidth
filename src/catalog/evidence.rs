//! Bardwidth v0.22.0 | Cached song evidence and the choices that apply to automatic picks.

use super::Catalog;
use crate::{
    import::Track,
    music_evidence::{self, Evidence, Origin, Version},
    music_match::{MusicCategory, MusicMatch},
    music_reference::key,
    song_language::{Language, LanguageMode},
    youtube::Details,
};
use std::{
    collections::{BTreeSet, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

const KNOWN_LANGUAGES: usize = 2_048;
const MAX_TAGS: usize = 24;
const MAX_TAG: usize = 60;
const MAX_ABOUT: usize = 1_024;
const MAX_UNSUITABLE: usize = 4_096;
pub(crate) const MAX_BLOCKED_WORDS: usize = 64;
/// YouTube's own labels for uploads that are almost never a song.
const SPOKEN_CATEGORIES: &[&str] = &[
    "Comedy",
    "News & Politics",
    "Howto & Style",
    "Education",
    "Science & Technology",
    "Sports",
    "Travel & Events",
    "Autos & Vehicles",
    "Pets & Animals",
    "Nonprofits & Activism",
];

#[derive(Clone)]
pub(crate) struct Reading {
    fingerprint: u64,
    pub music: MusicMatch,
    pub evidence: Evidence,
}

impl Reading {
    fn new(song: &Track, fingerprint: u64) -> Self {
        let evidence = music_evidence::read(song);
        Self {
            fingerprint,
            music: MusicMatch::from_evidence(song, &evidence),
            evidence,
        }
    }
}

pub(super) type Readings = HashMap<String, Arc<Reading>>;

/// A large library is read on a few threads, so opening it takes a moment instead of seconds.
fn read_all(songs: &[(&Track, u64)]) -> Vec<(String, Arc<Reading>)> {
    let read = |songs: &[(&Track, u64)]| -> Vec<_> {
        songs
            .iter()
            .map(|(song, fingerprint)| {
                (song.id.clone(), Arc::new(Reading::new(song, *fingerprint)))
            })
            .collect()
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    if threads == 1 || songs.len() < 256 {
        return read(songs);
    }
    std::thread::scope(|scope| {
        let parts: Vec<_> = songs
            .chunks(songs.len().div_ceil(threads))
            .map(|part| scope.spawn(move || read(part)))
            .collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    })
}

/// What Bardwidth knows about a song, worded for the listener.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    /// The game, show or film, when the upload proves one.
    pub origin: Option<String>,
    pub kinds: Vec<&'static str>,
    pub language: Option<Language>,
    pub versions: Vec<Version>,
}

fn fingerprint(song: &Track) -> u64 {
    let mut hasher = DefaultHasher::new();
    let source = &song.music_provenance;
    (
        &song.title,
        &song.artist,
        &song.album,
        &song.genre,
        &source.youtube_channel_id,
        &source.youtube_description,
        &source.youtube_language,
        &source.youtube_tags,
        &source.youtube_category,
    )
        .hash(&mut hasher);
    (
        song.lyric_themes,
        song.mood_override.map(|mood| mood as u8),
        song.tagged_mood as u8,
    )
        .hash(&mut hasher);
    hasher.finish()
}

/// Why a song is kept out of automatic picks. Requests and liked songs ignore these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exclusion {
    Language(Language),
    Version(Version),
    Word(String),
    NotMusic,
    Unconfirmed,
    Unsuitable,
}

impl Exclusion {
    pub fn message(&self) -> String {
        match self {
            Self::Language(language) => format!(
                "Skipped a {} song. Your language choice leaves it out.",
                language.label()
            ),
            Self::Version(version) => match version {
                Version::FanEdits => "Skipped a fan edit or a video that is not a song.".into(),
                Version::Altered => "Skipped a nightcore, slowed or sped up version.".into(),
                Version::Covers => "Skipped a cover version.".into(),
                Version::Remixes => "Skipped a remix.".into(),
                Version::Live => "Skipped a live recording.".into(),
            },
            Self::Word(word) => format!("Skipped a title that contains \"{word}\"."),
            Self::NotMusic => "Skipped a video that YouTube does not list as music.".into(),
            Self::Unsuitable => "Skipped a song you marked as the wrong music.".into(),
            Self::Unconfirmed => {
                "Skipped a video that could not be confirmed as that music.".into()
            }
        }
    }
}

impl Exclusion {
    /// The same reason, worded for a search result the listener can still choose.
    pub fn note(&self) -> String {
        match self {
            Self::Language(language) => {
                format!("Your language choice skips {} songs.", language.label())
            }
            Self::Version(version) => {
                format!(
                    "You skip these versions: {}.",
                    version.label().to_lowercase()
                )
            }
            Self::Word(word) => format!("The title contains \"{word}\", which you blocked."),
            Self::NotMusic => "YouTube does not list this video as music.".into(),
            Self::Unconfirmed => {
                "The title alone does not confirm where this music comes from.".into()
            }
            Self::Unsuitable => "You marked this upload as the wrong music.".into(),
        }
    }
}

impl Catalog {
    /// Whether the song stays in the library after Bardwidth closes.
    pub fn is_saved(&self, id: &str) -> bool {
        self.by_id.contains_key(id) && !self.discovered.iter().any(|known| known == id)
    }

    /// Reuse earlier results so editing one song never reads the whole library again.
    pub(super) fn refresh_readings(&mut self) {
        self.language_index = Arc::new(self.known_languages.iter().cloned().collect());
        let every = self.surprise_me || !self.music_categories.is_empty();
        let previous = std::mem::take(&mut self.readings);
        let mut readings = Readings::with_capacity(self.songs.len());
        let mut unread = Vec::new();
        for song in self
            .songs
            .iter()
            .filter(|song| every || song.video_id().is_some())
        {
            let fingerprint = fingerprint(song);
            match previous.get(&song.id) {
                Some(reading) if reading.fingerprint == fingerprint => {
                    readings.insert(song.id.clone(), Arc::clone(reading));
                }
                _ => unread.push((song, fingerprint)),
            }
        }
        readings.extend(read_all(&unread));
        self.readings = Arc::new(readings);
    }

    pub(crate) fn reading(&self, song: &Track) -> Arc<Reading> {
        self.readings.get(&song.id).cloned().unwrap_or_else(|| {
            let fingerprint = fingerprint(song);
            Arc::new(Reading::new(song, fingerprint))
        })
    }

    /// Continue a related search with the same kind of music as the current song.
    pub(crate) fn related_category(&self, song: &Track) -> Option<MusicCategory> {
        let music = self.reading(song).music;
        MusicCategory::ALL
            .into_iter()
            .find(|category| *category != MusicCategory::Other && music.includes(*category))
    }

    /// Searches differ between listeners and sessions, and never repeat within one.
    pub(crate) fn discovery_seed(&self, round: usize) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.rotation_seed, self.play_sequence, round).hash(&mut hasher);
        hasher.finish()
    }

    /// English and the languages of the songs the listener likes. Most searches stay with them.
    pub(crate) fn familiar_languages(&self) -> BTreeSet<Language> {
        self.liked
            .keys()
            .filter_map(|id| self.find(id))
            .filter_map(|song| self.language_of(song, &self.reading(song).evidence))
            .chain([Language::English])
            .collect()
    }

    /// Name the game, anime or film a song comes from, or describe its style.
    pub(crate) fn facts(&self, song: &Track) -> Facts {
        let reading = self.reading(song);
        let evidence = &reading.evidence;
        let origin = evidence.origin.as_ref().map(|Origin { category, name }| {
            let kind = match category {
                MusicCategory::GameSoundtracks => "Video game",
                MusicCategory::Anime => "Anime",
                MusicCategory::FilmTv => "Film & TV",
                _ => "Soundtrack",
            };
            format!("{kind}  ·  {name}")
        });
        let categories = reading.music.categories();
        Facts {
            kinds: MusicCategory::ALL
                .into_iter()
                .filter(|category| *category != MusicCategory::Other)
                .filter(|category| categories.contains(*category))
                .filter(|category| origin.is_none() || !MusicCategory::WORKS.contains(category))
                .map(MusicCategory::label)
                .take(2)
                .collect(),
            origin,
            language: song
                .video_id()
                .and_then(|_| self.language_of(song, evidence)),
            versions: Version::ALL
                .into_iter()
                .filter(|version| evidence.versions.contains(*version))
                .collect(),
        }
    }

    pub fn channel_key(song: &Track) -> Option<String> {
        song.video_id()?;
        let id = &song.music_provenance.youtube_channel_id;
        if !id.is_empty() {
            return Some(id.clone());
        }
        let name = key(&song.artist);
        (!name.is_empty()).then(|| format!("name:{name}"))
    }

    pub(super) fn channel_blocked(&self, song: &Track) -> bool {
        !self.blocked_channels.is_empty()
            && song.video_id().is_some()
            && (self
                .blocked_channels
                .contains_key(&song.music_provenance.youtube_channel_id)
                || self
                    .blocked_channels
                    .contains_key(&format!("name:{}", key(&song.artist))))
    }

    /// Block by channel ID when it is known. The name stays only as a label.
    pub fn block_channel(&mut self, id: &str) -> Option<String> {
        let song = self.find(id)?;
        let channel = Self::channel_key(song)?;
        let label: String = song.artist.chars().take(120).collect();
        self.blocked_channels.insert(channel, label.clone());
        self.refresh();
        Some(label)
    }

    pub fn unblock_channel(&mut self, channel: &str) {
        if self.blocked_channels.remove(channel).is_some() {
            self.refresh();
        }
    }

    /// Remember a mislabeled upload. Returns false when nothing changed.
    pub fn set_unsuitable(&mut self, id: &str, wrong: bool) -> bool {
        if !wrong {
            return self.unsuitable.remove(id).is_some();
        }
        let Some(song) = self.find(id).filter(|song| song.video_id().is_some()) else {
            return false;
        };
        let label: String = [song.title.as_str(), song.artist.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ")
            .chars()
            .take(200)
            .collect();
        if self.unsuitable.len() >= MAX_UNSUITABLE {
            self.unsuitable.pop_first();
        }
        self.requests.retain(|request| request.id != id);
        self.unsuitable.insert(id.to_owned(), label).is_none()
    }

    fn language_of(&self, song: &Track, evidence: &Evidence) -> Option<Language> {
        evidence
            .language
            .or_else(|| self.language_index.get(&song.id).copied())
    }

    /// Apply the listener's language, version and word choices to one online song.
    pub fn automatic_exclusion(&self, song: &Track) -> Option<Exclusion> {
        if song.video_id().is_none() || self.is_liked(song) {
            return None;
        }
        if self.unsuitable.contains_key(&song.id) {
            return Some(Exclusion::Unsuitable);
        }
        let reading = self.reading(song);
        let evidence = &reading.evidence;
        if let Some(language) = self
            .language_of(song, evidence)
            .filter(|language| !self.language.allows(Some(*language)))
        {
            return Some(Exclusion::Language(language));
        }
        if !self.blocked_words.is_empty() {
            let title = format!(" {} {} ", key(&song.title), key(&song.artist));
            if let Some(word) = self
                .blocked_words
                .iter()
                .find(|word| title.contains(&format!(" {} ", key(word))))
            {
                return Some(Exclusion::Word(word.clone()));
            }
        }
        // A saved song was chosen on purpose, whatever kind of version it is.
        if self.by_id.contains_key(&song.id) && !self.discovered.contains(&song.id) {
            return None;
        }
        if let Some(version) = self
            .skipped_versions
            .iter()
            .find(|version| evidence.versions.contains(**version))
        {
            return Some(Exclusion::Version(*version));
        }
        // Someone who asks for Spanish songs also wants the Spanish version of a known one.
        let requested = self.language.mode == LanguageMode::Only
            && evidence
                .language
                .is_some_and(|language| self.language.languages.contains(&language));
        if evidence.translated && !requested && self.skipped_versions.contains(&Version::Covers) {
            return Some(Exclusion::Version(Version::Covers));
        }
        let category = song.music_provenance.youtube_category.as_deref()?;
        if !evidence.official
            && evidence.origin.is_none()
            && SPOKEN_CATEGORIES.contains(&category)
            && self.skipped_versions.contains(&Version::FanEdits)
        {
            return Some(Exclusion::NotMusic);
        }
        let confirmed = category == "Music"
            || song.music_provenance.youtube_tags.iter().any(|tag| {
                let tag = key(tag);
                ["ost", "soundtrack", "bgm", "theme", "opening", "ending"]
                    .iter()
                    .any(|term| tag.split(' ').any(|word| word == *term))
            });
        (evidence.tentative && !confirmed).then_some(Exclusion::Unconfirmed)
    }

    /// Keep what the video says about itself. Returns true when the song's evidence changed.
    pub fn record_details(&mut self, id: &str, details: &Details) -> bool {
        let Some(&index) = self.by_id.get(id) else {
            return false;
        };
        let trimmed = |value: &str, limit: usize| -> String {
            value
                .chars()
                .filter(|character| !character.is_control())
                .take(limit)
                .collect()
        };
        let songs = Arc::make_mut(&mut self.songs);
        let song = &mut songs[index];
        let before = fingerprint(song);
        let source = &mut song.music_provenance;
        if let Some(language) = &details.language {
            source.youtube_language = Some(trimmed(language, 16));
        }
        if let Some(category) = &details.category {
            source.youtube_category = Some(trimmed(category, 40));
        }
        if !details.tags.is_empty() {
            source.youtube_tags = details
                .tags
                .iter()
                .take(MAX_TAGS)
                .map(|tag| trimmed(tag, MAX_TAG))
                .collect();
        }
        if source.youtube_description.chars().count() < details.about.chars().count() {
            source.youtube_description = trimmed(&details.about, MAX_ABOUT);
        }
        if song.album.is_empty()
            && let Some(album) = &details.album
        {
            song.album = trimmed(album, 300);
        }
        if song.music_provenance.youtube_channel_id.is_empty()
            && let Some(channel) = &details.channel_id
        {
            crate::music_policy::record_source(song, Some(channel));
        }
        if fingerprint(song) == before {
            return false;
        }
        let song = song.clone();
        if let Some(language) = music_evidence::read(&song).language {
            let known = Arc::make_mut(&mut self.known_languages);
            known.retain(|(known, _)| known != id);
            known.push_front((id.to_owned(), language));
            known.truncate(KNOWN_LANGUAGES);
        }
        self.refresh();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog::SourceMode, song_language::LanguagePreferences};

    fn online(index: usize, title: &str, channel: &str) -> Track {
        let mut track = Track::from_link(
            &format!("https://youtu.be/{index:011}"),
            title,
            channel,
            "",
            1,
        )
        .unwrap();
        track.duration_secs = 200.0;
        track
    }

    fn catalog(tracks: Vec<Track>) -> Catalog {
        let mut catalog = Catalog::default();
        catalog.add_discovered(tracks, []);
        catalog
    }

    #[test]
    fn language_choice_filters_automatic_picks_and_never_a_request_or_a_like() {
        let hindi = online(1, "Gurenge Demon Slayer Opening Hindi Cover", "Uploader");
        let original = online(2, "LiSA - Gurenge", "LiSA Official YouTube");
        let mut catalog = catalog(vec![hindi.clone(), original.clone()]);
        // The version choice alone leaves the cover out. The language choice does not need it.
        assert_eq!(
            catalog.automatic_exclusion(&hindi),
            Some(Exclusion::Version(Version::Covers))
        );
        catalog.skipped_versions.remove(&Version::Covers);
        catalog.refresh();
        assert!(catalog.automatic_eligible(&hindi));
        catalog.language = LanguagePreferences {
            mode: LanguageMode::Except,
            languages: [Language::Hindi].into(),
        };
        catalog.refresh();
        assert_eq!(
            catalog.automatic_exclusion(&hindi),
            Some(Exclusion::Language(Language::Hindi))
        );
        assert!(!catalog.automatic_eligible(&hindi));
        assert!(catalog.automatic_eligible(&original));
        assert!(
            catalog.playable(&hindi.id).is_some(),
            "a request still plays"
        );
        catalog.queue(hindi.id.clone(), true);
        assert_eq!(catalog.active_requests().count(), 1);
        catalog.set_liked(&hindi.id, true);
        assert!(catalog.automatic_eligible(&hindi));
        let local = Track {
            id: "local".into(),
            title: "Hindi version".into(),
            path: "song.flac".into(),
            ..Track::default()
        };
        assert_eq!(catalog.automatic_exclusion(&local), None);
    }

    #[test]
    fn searches_learn_languages_from_liked_songs() {
        let korean = online(1, "사건의 지평선", "윤하");
        let spanish = online(2, "Una canción (Versión en Español)", "Uploader");
        let mut catalog = catalog(vec![korean.clone(), spanish]);
        assert_eq!(catalog.familiar_languages(), [Language::English].into());
        catalog.set_liked(&korean.id, true);
        assert_eq!(
            catalog.familiar_languages(),
            [Language::English, Language::Korean].into()
        );
        catalog.set_liked(&korean.id, false);
        assert_eq!(catalog.familiar_languages(), [Language::English].into());
    }

    #[test]
    fn audio_details_reject_a_song_that_the_title_did_not_reveal() {
        let song = online(3, "Gurenge Full Song", "Uploader");
        let mut catalog = catalog(vec![song.clone()]);
        catalog.language = LanguagePreferences {
            mode: LanguageMode::Except,
            languages: [Language::Hindi].into(),
        };
        catalog.refresh();
        assert!(catalog.automatic_eligible(catalog.find(&song.id).unwrap()));
        let details = Details {
            language: Some("hi".into()),
            category: Some("Music".into()),
            ..Details::default()
        };
        assert!(catalog.record_details(&song.id, &details));
        assert!(
            !catalog.record_details(&song.id, &details),
            "nothing changed"
        );
        assert!(!catalog.automatic_eligible(catalog.find(&song.id).unwrap()));
        assert!(!catalog.record_details("yt:missing0000", &details));

        // A later search returns the same upload without audio details.
        catalog.remove(&song.id);
        assert_eq!(
            catalog.automatic_exclusion(&song),
            Some(Exclusion::Language(Language::Hindi))
        );
        let saved = serde_json::to_string(&catalog).unwrap();
        let mut restored: Catalog = serde_json::from_str(&saved).unwrap();
        restored.refresh();
        assert_eq!(restored.language, catalog.language);
        assert!(!restored.automatic_eligible(&song));
    }

    #[test]
    fn a_large_library_reads_every_song_once_and_reuses_the_rest() {
        let titles = [
            "Hollow Knight OST - Night Harbor",
            "LiSA - Gurenge",
            "Naruto x PHONK EDIT",
            "Unravel Hindi Cover",
        ];
        let songs: Vec<_> = (0..700)
            .map(|index| online(index, &format!("{} {index}", titles[index % 4]), "Uploader"))
            .collect();
        let mut catalog = Catalog::default();
        catalog.merge(songs.clone());
        assert_eq!(catalog.readings.len(), songs.len());
        for song in &songs {
            let expected = music_evidence::read(song);
            let reading = &catalog.readings[&song.id].evidence;
            assert_eq!(reading.categories, expected.categories, "{}", song.title);
            assert_eq!(reading.versions, expected.versions, "{}", song.title);
            assert_eq!(reading.language, expected.language, "{}", song.title);
        }
        let before = Arc::clone(&catalog.readings);
        let details = Details {
            language: Some("ko".into()),
            ..Details::default()
        };
        assert!(catalog.record_details(&songs[1].id, &details));
        let changed = songs
            .iter()
            .filter(|song| !Arc::ptr_eq(&before[&song.id], &catalog.readings[&song.id]))
            .count();
        assert_eq!(changed, 1, "only the song that changed is read again");
    }

    #[test]
    fn version_choices_apply_to_discoveries_and_leave_saved_songs_alone() {
        let nightcore = online(4, "Nightcore - Gurenge", "Uploader");
        let cover = online(5, "Unravel Piano Cover", "Uploader");
        let mut catalog = catalog(vec![nightcore.clone(), cover.clone()]);
        assert_eq!(
            catalog.automatic_exclusion(&nightcore),
            Some(Exclusion::Version(Version::Altered))
        );
        assert_eq!(
            catalog.automatic_exclusion(&cover),
            Some(Exclusion::Version(Version::Covers))
        );
        catalog.skipped_versions.remove(&Version::Covers);
        assert_eq!(catalog.automatic_exclusion(&cover), None);
        catalog.merge(vec![nightcore.clone()]);
        assert_eq!(catalog.automatic_exclusion(&nightcore), None);
    }

    #[test]
    fn a_translated_version_counts_as_a_cover_unless_its_language_was_requested() {
        let hindi = online(
            40,
            "Gurenge | Demon Slayer | Hindi Version | Full Song",
            "Uploader",
        );
        let spanish = online(
            41,
            "Gurenge (Demon Slayer OP) Version en Español",
            "Uploader",
        );
        let original = online(42, "Demon Slayer OP - Gurenge", "Uploader");
        let mut catalog = catalog(vec![hindi.clone(), spanish.clone(), original.clone()]);
        let cover = Some(Exclusion::Version(Version::Covers));
        assert_eq!(catalog.automatic_exclusion(&hindi), cover);
        assert_eq!(catalog.automatic_exclusion(&spanish), cover);
        assert_eq!(catalog.automatic_exclusion(&original), None);
        catalog.language = LanguagePreferences {
            mode: LanguageMode::Only,
            languages: [Language::Spanish].into(),
        };
        assert_eq!(catalog.automatic_exclusion(&spanish), None);
        assert_eq!(
            catalog.automatic_exclusion(&hindi),
            Some(Exclusion::Language(Language::Hindi))
        );
        catalog.language = LanguagePreferences::default();
        catalog.skipped_versions.remove(&Version::Covers);
        assert_eq!(catalog.automatic_exclusion(&hindi), None);
    }

    #[test]
    fn words_and_channels_can_be_blocked_and_restored() {
        let mut song = online(6, "Sunset Phonk Drive", "Example Uploads");
        song.music_provenance.youtube_channel_id = "UC1234567890123456789012".into();
        let other = online(7, "Quiet Evening", "Another Channel");
        let mut catalog = catalog(vec![song.clone(), other.clone()]);
        catalog.skipped_versions.clear();
        assert!(catalog.automatic_eligible(&song));
        catalog.blocked_words.insert("phonk".into());
        assert_eq!(
            catalog.automatic_exclusion(&song),
            Some(Exclusion::Word("phonk".into()))
        );
        catalog.blocked_words.clear();
        assert_eq!(
            catalog.block_channel(&song.id).as_deref(),
            Some("Example Uploads")
        );
        assert!(!catalog.allowed(&song));
        assert!(catalog.playable(&song.id).is_none());
        assert!(catalog.playable(&other.id).is_some());
        // Another upload from the channel stays out even under a new name.
        let mut renamed = online(8, "Different", "Renamed");
        renamed.music_provenance.youtube_channel_id = "UC1234567890123456789012".into();
        assert!(!catalog.allowed(&renamed));
        catalog.unblock_channel("UC1234567890123456789012");
        assert!(catalog.playable(&song.id).is_some());
        // Without a channel ID the name is the only identity.
        assert!(catalog.block_channel(&other.id).is_some());
        assert!(!catalog.allowed(&other));
    }

    #[test]
    fn a_title_without_a_soundtrack_term_needs_the_video_to_confirm_it() {
        let song = online(9, "Hollow Knight - City of Tears", "Uploader");
        let mut catalog = catalog(vec![song.clone()]);
        catalog.music_categories = [MusicCategory::GameSoundtracks].into();
        catalog.refresh();
        assert!(
            catalog.automatic_eligible(&song),
            "allowed until the details arrive"
        );
        let mut spoken = Details {
            category: Some("Gaming".into()),
            tags: vec!["walkthrough".into()],
            ..Details::default()
        };
        catalog.record_details(&song.id, &spoken);
        assert_eq!(
            catalog.automatic_exclusion(catalog.find(&song.id).unwrap()),
            Some(Exclusion::Unconfirmed)
        );
        spoken.tags = vec!["hollow knight ost".into()];
        catalog.record_details(&song.id, &spoken);
        assert!(catalog.automatic_eligible(catalog.find(&song.id).unwrap()));
    }

    #[test]
    fn older_libraries_start_with_the_new_defaults() {
        let catalog: Catalog = serde_json::from_str(r#"{"volume":0.4,"mode":"YouTube"}"#).unwrap();
        assert_eq!(catalog.mode, SourceMode::YouTube);
        assert_eq!(catalog.language, LanguagePreferences::default());
        assert_eq!(
            catalog.skipped_versions,
            [Version::FanEdits, Version::Altered, Version::Covers].into()
        );
        assert!(catalog.blocked_channels.is_empty() && catalog.blocked_words.is_empty());
    }
}
