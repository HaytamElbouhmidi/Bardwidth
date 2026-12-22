//! Bardwidth v0.16.0 | Reviewed release identities, creator permissions and origin evidence.

use crate::{
    import::Track,
    music_match::{MusicCategory, MusicMatch},
    profile::Mood,
};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

const CATALOG_JSON: &str = include_str!("../data/music-sources-0.16.0.json");
static CATALOG: LazyLock<SourceCatalog> =
    LazyLock::new(|| serde_json::from_str(CATALOG_JSON).unwrap_or_default());

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct MusicProvenance {
    pub youtube_channel_id: String,
    pub youtube_description: String,
    pub official_release: Option<ReleaseProof>,
    /// Read from the video itself when its audio is prepared, so they can be missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub youtube_language: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub youtube_tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub youtube_category: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ReleaseProof {
    pub video_id: String,
    pub provider: String,
    pub release_url: String,
    pub policy_url: String,
    pub reviewed_on: String,
    pub catalog_version: String,
    #[serde(default)]
    pub creator_streaming: bool,
    pub original_game: Option<String>,
    pub original_composer: Option<String>,
    #[serde(default)]
    pub original_anime: Option<String>,
}

#[derive(Default, Deserialize)]
struct SourceCatalog {
    version: String,
    reviewed_on: String,
    policies: Vec<ProviderPolicy>,
    releases: Vec<Release>,
}

#[derive(Deserialize)]
struct ProviderPolicy {
    provider: String,
    policy_url: String,
    creator_streaming: bool,
}

#[derive(Deserialize)]
struct Release {
    video_id: String,
    title: String,
    artist: String,
    provider: String,
    release_url: String,
    original_game: Option<String>,
    original_composer: Option<String>,
    original_anime: Option<String>,
    reviewed_on: Option<String>,
    #[serde(default)]
    creator_streaming: bool,
    genre: String,
    mood: Mood,
    energy: u8,
    #[serde(default)]
    duration_secs: f32,
    #[serde(default)]
    credit: String,
}

fn release_for(track: &Track) -> Option<&'static Release> {
    let id = track.video_id()?;
    CATALOG
        .releases
        .iter()
        .find(|release| release.video_id == id)
}

fn policy_for(release: &Release) -> Option<&'static ProviderPolicy> {
    CATALOG
        .policies
        .iter()
        .find(|policy| policy.provider == release.provider)
}

/// Permission is tied to a reviewed official video, never a title or editable tag.
pub fn streaming_allowed(track: &Track) -> bool {
    release_for(track).is_some_and(|release| {
        release.creator_streaming
            && policy_for(release).is_some_and(|policy| policy.creator_streaming)
    })
}

/// This preference restricts online music. Local files retain their normal behavior.
pub fn youtube_game_music(track: &Track) -> bool {
    if track.video_id().is_none() {
        return true;
    }
    match reviewed_category(track) {
        Some(category) => category == MusicCategory::GameSoundtracks,
        None => MusicMatch::from_evidence(track, &crate::music_evidence::read(track))
            .includes(MusicCategory::GameSoundtracks),
    }
}

/// Category evidence is independent from permission and from editable library labels.
pub fn reviewed_category(track: &Track) -> Option<MusicCategory> {
    let release = release_for(track)?;
    release_category(release)
}

fn release_category(release: &Release) -> Option<MusicCategory> {
    if release
        .original_game
        .as_ref()
        .is_some_and(|game| !game.is_empty())
    {
        Some(MusicCategory::GameSoundtracks)
    } else if release
        .original_anime
        .as_ref()
        .is_some_and(|anime| !anime.is_empty())
    {
        Some(MusicCategory::Anime)
    } else {
        None
    }
}

/// Produce credits from the reviewed source, even when library labels were edited.
pub fn stream_credit(track: &Track) -> Option<String> {
    let release = release_for(track).filter(|release| release.creator_streaming)?;
    let policy = policy_for(release).filter(|policy| policy.creator_streaming)?;
    let attribution = if release.credit.is_empty() {
        format!(
            "Song: {} - {}\nOriginal composer: {}\nOriginal game: {}\nMusic released by {}\nRelease: {}",
            release.artist,
            release.title,
            release.original_composer.as_deref()?,
            release.original_game.as_deref()?,
            release.provider,
            release.release_url,
        )
    } else {
        release.credit.clone()
    };
    Some(format!(
        "{attribution}\nCreator-use policy: {}",
        policy.policy_url
    ))
}

/// Preserve observed channel metadata separately from reviewed permission evidence.
pub(crate) fn record_source(track: &mut Track, channel_id: Option<&str>) {
    if let Some(id) = channel_id.filter(|id| valid_channel_id(id)) {
        track.music_provenance.youtube_channel_id = id.to_owned();
    }
    track.music_provenance.official_release = release_for(track).map(|release| ReleaseProof {
        video_id: release.video_id.clone(),
        provider: release.provider.clone(),
        release_url: release.release_url.clone(),
        policy_url: policy_for(release)
            .map(|policy| policy.policy_url.clone())
            .unwrap_or_default(),
        reviewed_on: release
            .reviewed_on
            .as_ref()
            .unwrap_or(&CATALOG.reviewed_on)
            .clone(),
        catalog_version: CATALOG.version.clone(),
        creator_streaming: release.creator_streaming
            && policy_for(release).is_some_and(|policy| policy.creator_streaming),
        original_game: release.original_game.clone(),
        original_composer: release.original_composer.clone(),
        original_anime: release.original_anime.clone(),
    });
}

fn valid_channel_id(id: &str) -> bool {
    id.len() == 24
        && id.starts_with("UC")
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

/// Seed reviewed singles before an online lookup so restrictive modes can start promptly.
pub fn curated_candidates(stream_safe: bool, youtube_game_only: bool) -> Vec<Track> {
    if !stream_safe && !youtube_game_only {
        return Vec::new();
    }
    curated_tracks()
        .filter(|track| {
            (!stream_safe || streaming_allowed(track))
                && (!youtube_game_only || youtube_game_music(track))
        })
        .collect()
}

/// Provide reviewed category seeds even when the separate permission filters are off.
pub fn curated_category_candidates(category: MusicCategory) -> Vec<Track> {
    curated_tracks()
        .filter(|track| reviewed_category(track) == Some(category))
        .collect()
}

fn curated_tracks() -> impl Iterator<Item = Track> {
    CATALOG.releases.iter().filter_map(|release| {
        let mut track = Track::from_link(
            &format!("https://www.youtube.com/watch?v={}", release.video_id),
            &release.title,
            &release.artist,
            &release.genre,
            release.energy,
        )?;
        track.tagged_mood = release.mood;
        track.duration_secs = release.duration_secs;
        record_source(&mut track, None);
        Some(track)
    })
}

/// Query terms can help discovery but never grant rights or game-music classification.
pub fn discovery_query(query: &str, stream_safe: bool, youtube_game_only: bool) -> String {
    let prefix = if youtube_game_only {
        "GameChops "
    } else if stream_safe {
        "NCS "
    } else {
        ""
    };
    let clean = query
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>();
    let mut query = format!("{prefix}{}", clean.trim());
    query.truncate(query.floor_char_boundary(160));
    query
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn reviewed_catalog_has_sources_credits_and_a_useful_intersection() {
        let catalog: SourceCatalog = serde_json::from_str(CATALOG_JSON).unwrap();
        assert_eq!(catalog.version, "0.16.0");
        assert_eq!(catalog.reviewed_on, "2026-12-13");
        let mut ids = HashSet::new();
        for release in &catalog.releases {
            assert!(ids.insert(&release.video_id));
            assert!(
                release
                    .reviewed_on
                    .as_deref()
                    .is_some_and(|date| matches!(date, "2026-12-12" | "2026-12-13"))
            );
            assert!(release.energy <= 2);
            let prefix = match release.provider.as_str() {
                "GameChops" => "https://gamechops.com/",
                "NCS" => "https://ncs.io/",
                "YOASOBI" => "https://www.yoasobi-music.jp/",
                "REISSUE RECORDS" => "https://reissuerecords.net/",
                other => panic!("Unreviewed provider {other}"),
            };
            assert!(release.release_url.starts_with(prefix));
            if let Some(policy) = policy_for(release) {
                assert!(policy.policy_url.starts_with(prefix));
            }
            if release.original_game.is_some() {
                assert!(
                    release
                        .original_composer
                        .as_ref()
                        .is_some_and(|name| !name.is_empty())
                );
            }
        }
        let intersection = curated_candidates(true, true);
        assert_eq!(intersection.len(), 27);
        assert!(intersection.iter().all(streaming_allowed));
        assert!(intersection.iter().all(youtube_game_music));
        assert!(
            intersection
                .iter()
                .all(|track| stream_credit(track).is_some())
        );
        assert!(curated_candidates(true, false).len() > intersection.len());
        assert!(curated_candidates(false, false).is_empty());
    }

    #[test]
    fn spoofed_names_and_copied_proof_cannot_approve_an_unknown_upload() {
        let approved = curated_candidates(true, true).remove(0);
        let mut unknown = Track::from_link(
            "https://youtu.be/abcdefghijk",
            "Zelda Official GameChops Copyright Free",
            "GameChops",
            "Pop",
            1,
        )
        .unwrap();
        unknown.music_provenance = approved.music_provenance;
        assert!(!streaming_allowed(&unknown));
        assert!(!youtube_game_music(&unknown));
        assert!(stream_credit(&unknown).is_none());
        record_source(&mut unknown, Some("UC1234567890123456789012"));
        assert!(unknown.music_provenance.official_release.is_none());
        assert!(!streaming_allowed(&unknown));
    }

    #[test]
    fn known_release_credit_survives_edited_display_metadata() {
        let mut track = curated_candidates(true, true).remove(0);
        let credit = stream_credit(&track).unwrap();
        track.title = "My custom label".into();
        track.artist = "Edited artist".into();
        track.genre = "Pop".into();
        assert!(streaming_allowed(&track));
        assert!(youtube_game_music(&track));
        assert_eq!(stream_credit(&track).unwrap(), credit);
        let saved = serde_json::to_vec(&track).unwrap();
        let restored: Track = serde_json::from_slice(&saved).unwrap();
        assert_eq!(restored.music_provenance, track.music_provenance);
    }

    #[test]
    fn reviewed_category_does_not_require_a_soundtrack_word_in_the_title() {
        let mut games = curated_category_candidates(MusicCategory::GameSoundtracks);
        assert_eq!(games.len(), 27);
        let game = games
            .iter_mut()
            .find(|track| track.title == "Underworld")
            .unwrap();
        game.genre.clear();
        game.album.clear();
        assert_eq!(
            reviewed_category(game),
            Some(MusicCategory::GameSoundtracks)
        );
        assert!(youtube_game_music(game));

        let anime = curated_category_candidates(MusicCategory::Anime);
        assert_eq!(anime.len(), 7);
        assert_eq!(
            anime
                .iter()
                .filter(|track| streaming_allowed(track))
                .count(),
            1
        );
        assert!(anime.iter().all(|track| !youtube_game_music(track)));
        assert!(
            anime
                .iter()
                .filter(|track| !streaming_allowed(track))
                .all(|track| stream_credit(track).is_none())
        );
        assert!(
            anime
                .iter()
                .filter(|track| !streaming_allowed(track))
                .all(|track| {
                    track
                        .music_provenance
                        .official_release
                        .as_ref()
                        .is_some_and(|proof| {
                            proof.original_anime.is_some()
                                && proof.policy_url.is_empty()
                                && !proof.creator_streaming
                        })
                })
        );
    }

    #[test]
    fn credited_anime_cover_does_not_become_game_music_from_pokemon_or_edited_labels() {
        let mut track = curated_category_candidates(MusicCategory::Anime)
            .into_iter()
            .find(|track| track.video_id() == Some("9bZjRfk6hVA"))
            .unwrap();
        assert!(streaming_allowed(&track));
        assert!(MusicMatch::classify(&track).includes(MusicCategory::Anime));
        assert!(!youtube_game_music(&track));
        let credit = stream_credit(&track).unwrap();
        assert!(credit.contains("John Siegler"));
        assert!(credit.contains("Pokémon Indigo League"));
        assert!(credit.contains("gamechops.com/gotta-catch-em-all-pokemon-lofi/"));
        track.title = "Pokémon video game soundtrack".into();
        track.genre = "Video game soundtrack".into();
        assert!(!youtube_game_music(&track));
        assert_eq!(stream_credit(&track).unwrap(), credit);
        let proof = track.music_provenance.official_release.as_ref().unwrap();
        assert_eq!(proof.reviewed_on, "2026-12-13");
    }

    #[test]
    fn soundtrack_metadata_can_identify_game_music_without_granting_stream_permission() {
        let mut track = Track::from_link(
            "https://youtu.be/abcdefghijk",
            "Battle Theme",
            "Composer",
            "Video game soundtrack",
            2,
        )
        .unwrap();
        assert!(youtube_game_music(&track));
        assert!(!streaming_allowed(&track));
        assert_eq!(reviewed_category(&track), None);
        track.genre = "Rock".into();
        track.title = "Hanging out in Zelda".into();
        assert!(!youtube_game_music(&track));
        assert!(!streaming_allowed(&track));
    }

    #[test]
    fn local_tracks_are_not_implicitly_licensed_for_streaming() {
        let local = Track {
            title: "Copyright free game music".into(),
            path: "song.flac".into(),
            ..Track::default()
        };
        assert!(youtube_game_music(&local));
        assert!(!streaming_allowed(&local));
        assert!(stream_credit(&local).is_none());
    }

    #[test]
    fn old_catalog_json_defaults_to_unknown_provenance() {
        let track: Track = serde_json::from_str(r#"{"id":"yt:abcdefghijk","path":"","title":"Song","artist":"Artist","genre":"","duration_secs":0,"energy":1}"#).unwrap();
        assert_eq!(track.music_provenance, MusicProvenance::default());
        assert!(!streaming_allowed(&track));
    }

    #[test]
    fn bounded_queries_do_not_change_authorization() {
        assert!(discovery_query("calm music", true, true).starts_with("GameChops "));
        assert!(discovery_query("battle music", true, false).starts_with("NCS "));
        let query = discovery_query(&"é".repeat(120), true, true);
        assert!(query.len() <= 160);
        assert!(valid_channel_id("UC1234567890123456789012"));
        assert!(!valid_channel_id("GameChops"));
        assert!(!valid_channel_id("UC1234567890123456789012\n"));
    }
}
