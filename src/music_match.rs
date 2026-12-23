//! Bardwidth v0.22.0 | Categories from proven sources, and lifecycle themes from metadata.

use crate::import::Track;
use crate::music_evidence::Evidence;
use crate::profile::{Mood, Situation, SituationRule};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MusicCategory {
    GameSoundtracks,
    Anime,
    FilmTv,
    OtherSoundtracks,
    Pop,
    Rap,
    RockMetal,
    Electronic,
    AmbientLoFi,
    Classical,
    JazzBlues,
    SoulRnb,
    CountryFolk,
    Other,
}

impl MusicCategory {
    pub const ALL: [Self; 14] = [
        Self::GameSoundtracks,
        Self::Anime,
        Self::FilmTv,
        Self::OtherSoundtracks,
        Self::Pop,
        Self::Rap,
        Self::RockMetal,
        Self::Electronic,
        Self::AmbientLoFi,
        Self::Classical,
        Self::JazzBlues,
        Self::SoulRnb,
        Self::CountryFolk,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::GameSoundtracks => "Video game music",
            Self::Anime => "Anime music",
            Self::FilmTv => "Film & TV soundtracks",
            Self::OtherSoundtracks => "Other soundtracks",
            Self::Pop => "Pop",
            Self::Rap => "Rap & hip-hop",
            Self::RockMetal => "Rock & metal",
            Self::Electronic => "Electronic & dance",
            Self::AmbientLoFi => "Ambient & lo-fi",
            Self::Classical => "Classical & orchestral",
            Self::JazzBlues => "Jazz & blues",
            Self::SoulRnb => "Soul & R&B",
            Self::CountryFolk => "Country & folk",
            Self::Other => "Other & untagged",
        }
    }

    fn bit(self) -> u16 {
        1 << self as u16
    }

    /// Music that belongs to another work instead of a style.
    pub(crate) const WORKS: [Self; 4] = [
        Self::GameSoundtracks,
        Self::Anime,
        Self::FilmTv,
        Self::OtherSoundtracks,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Categories(u16);

impl Categories {
    pub(crate) fn contains(self, category: MusicCategory) -> bool {
        self.0 & category.bit() != 0
    }

    pub(crate) fn intersects(self, categories: &[MusicCategory]) -> bool {
        categories.iter().any(|category| self.contains(*category))
    }

    pub(crate) fn insert(&mut self, category: MusicCategory) {
        self.0 |= category.bit();
    }

    pub(crate) fn remove(&mut self, category: MusicCategory) {
        self.0 &= !category.bit();
    }

    pub(crate) fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) fn count(self) -> u32 {
        self.0.count_ones()
    }

    pub(crate) fn works_only(self) -> Self {
        MusicCategory::WORKS
            .into_iter()
            .filter(|category| self.contains(*category))
            .collect()
    }
}

impl FromIterator<MusicCategory> for Categories {
    fn from_iter<T: IntoIterator<Item = MusicCategory>>(categories: T) -> Self {
        let mut result = Self::default();
        for category in categories {
            result.insert(category);
        }
        result
    }
}

const GENRE_CUES: &[(MusicCategory, &[&str])] = &[
    (
        MusicCategory::Pop,
        &["pop", "kpop", "jpop", "k pop", "j pop"],
    ),
    (
        MusicCategory::Rap,
        &["rap", "hip hop", "hiphop", "trap", "boom bap", "drill"],
    ),
    (
        MusicCategory::RockMetal,
        &[
            "rock",
            "metal",
            "punk",
            "hardcore",
            "grunge",
            "metalcore",
            "deathcore",
            "emo",
        ],
    ),
    (
        MusicCategory::Electronic,
        &[
            "electronic",
            "edm",
            "dance",
            "techno",
            "house",
            "trance",
            "synthwave",
            "dubstep",
            "drum and bass",
            "dnb",
            "industrial",
            "electro",
            "electronica",
            "future bass",
            "hardstyle",
            "vaporwave",
            "phonk",
            "chiptune",
            "eurobeat",
            "jungle",
        ],
    ),
    (
        MusicCategory::AmbientLoFi,
        &[
            "ambient",
            "lo fi",
            "lofi",
            "chillout",
            "downtempo",
            "chillhop",
            "meditative",
        ],
    ),
    (
        MusicCategory::Classical,
        &[
            "classical",
            "orchestral",
            "symphony",
            "baroque",
            "chamber music",
        ],
    ),
    (
        MusicCategory::JazzBlues,
        &["jazz", "blues", "bebop", "swing", "bossa nova", "big band"],
    ),
    (
        MusicCategory::SoulRnb,
        &["soul", "rnb", "r b", "rhythm and blues", "funk"],
    ),
    (
        MusicCategory::CountryFolk,
        &["country", "folk", "americana", "bluegrass"],
    ),
];

/// Words an owner can use in a tag or an album to state where a recording comes from.
const SOURCE_CUES: &[(MusicCategory, &[&str])] = &[
    (MusicCategory::Anime, &["anime", "anison"]),
    (
        MusicCategory::FilmTv,
        &[
            "film score",
            "movie score",
            "film soundtrack",
            "movie soundtrack",
            "motion picture",
            "tv soundtrack",
            "television soundtrack",
            "television score",
            "series soundtrack",
            "from the series",
            "from the motion picture",
        ],
    ),
    (
        MusicCategory::GameSoundtracks,
        &[
            "video game",
            "videogame",
            "game soundtrack",
            "game music",
            "gaming soundtrack",
            "game score",
            "game ost",
            "vgm",
        ],
    ),
];

const THEME_CUES: &[(Situation, &[&str])] = &[
    (
        Situation::Waiting,
        &["matchmaking", "lobby", "waiting room"],
    ),
    (
        Situation::ReadyCheck,
        &["ready check", "match found", "anticipation"],
    ),
    (
        Situation::Selection,
        &["character select", "champion select", "drafting", "loadout"],
    ),
    (
        Situation::Preparation,
        &["preparation", "warmup", "buy phase", "prelude"],
    ),
    (
        Situation::Loading,
        &["loading screen", "loading theme", "waiting"],
    ),
    (
        Situation::Menu,
        &["main menu", "title screen", "menu theme"],
    ),
    (
        Situation::Dialogue,
        &["dialogue", "conversation", "storytelling"],
    ),
    (
        Situation::Cinematic,
        &["cinematic", "cutscene", "interlude"],
    ),
    (Situation::Downed, &["downed", "last stand", "revive"]),
    (Situation::Death, &["death", "fallen", "mourning"]),
    (Situation::Respawning, &["respawn", "respawning", "rebirth"]),
    (
        Situation::Spectating,
        &["spectator", "spectating", "observer"],
    ),
    (Situation::Defeat, &["defeat", "game over", "loss"]),
    (Situation::Results, &["results", "post match", "scoreboard"]),
    (
        Situation::Reconnecting,
        &["reconnecting", "connection lost", "intermission"],
    ),
    (
        Situation::Planning,
        &["planning", "strategy", "tactics", "thinking"],
    ),
    (Situation::Crafting, &["crafting", "workshop", "inventory"]),
    (Situation::Idle, &["idle", "afk", "resting"]),
    (
        Situation::Exploration,
        &[
            "exploration",
            "wander",
            "wilderness",
            "horizon",
            "journey",
            "open world",
            "discovery",
            "adventure",
            "forest",
        ],
    ),
    (
        Situation::Traversal,
        &[
            "travel", "journey", "highway", "road", "onward", "ride", "fly", "running", "walking",
        ],
    ),
    (
        Situation::Stealth,
        &[
            "stealth",
            "shadow",
            "shadows",
            "sneak",
            "unseen",
            "whisper",
            "hide",
            "silent",
            "silent approach",
        ],
    ),
    (
        Situation::Combat,
        &[
            "combat",
            "battle",
            "battlefield",
            "fight",
            "fighting",
            "warrior",
            "attack",
            "war",
        ],
    ),
    (
        Situation::Boss,
        &[
            "boss",
            "final battle",
            "final fight",
            "showdown",
            "duel",
            "confrontation",
            "clash",
            "nemesis",
            "epic",
        ],
    ),
    (
        Situation::LowHealth,
        &[
            "last stand",
            "danger",
            "panic",
            "heartbeat",
            "desperate",
            "survive",
            "under pressure",
        ],
    ),
    (
        Situation::ObjectiveDefense,
        &[
            "defend",
            "defense",
            "defence",
            "hold the line",
            "under siege",
            "protect",
            "rescue",
            "siege",
        ],
    ),
    (
        Situation::RacePressure,
        &[
            "race",
            "racing",
            "final lap",
            "finish line",
            "speed",
            "redline",
            "turbo",
            "accelerate",
            "chase",
        ],
    ),
    (
        Situation::Victory,
        &[
            "victory",
            "triumph",
            "celebration",
            "champion",
            "win",
            "we won",
            "winner",
            "fanfare",
            "parade",
        ],
    ),
    (
        Situation::Recovery,
        &[
            "recovery",
            "rest",
            "safe haven",
            "home",
            "peace",
            "quiet",
            "healing",
            "breathe",
            "calm",
        ],
    ),
];

// These bits are stored with metadata and remain stable if the Situation enum changes.
fn theme_bit(situation: Situation) -> u32 {
    match situation {
        Situation::Waiting => 1 << 10,
        Situation::Exploration => 1,
        Situation::Traversal => 1 << 1,
        Situation::Stealth => 1 << 2,
        Situation::Combat => 1 << 3,
        Situation::Boss => 1 << 4,
        Situation::LowHealth => 1 << 5,
        Situation::ObjectiveDefense => 1 << 6,
        Situation::RacePressure => 1 << 7,
        Situation::Victory => 1 << 8,
        Situation::Recovery => 1 << 9,
        Situation::ReadyCheck => 1 << 11,
        Situation::Selection => 1 << 12,
        Situation::Preparation => 1 << 13,
        Situation::Loading => 1 << 14,
        Situation::Menu => 1 << 15,
        Situation::Dialogue => 1 << 16,
        Situation::Cinematic => 1 << 17,
        Situation::Downed => 1 << 18,
        Situation::Death => 1 << 19,
        Situation::Respawning => 1 << 20,
        Situation::Spectating => 1 << 21,
        Situation::Defeat => 1 << 22,
        Situation::Results => 1 << 23,
        Situation::Reconnecting => 1 << 24,
        Situation::Planning => 1 << 25,
        Situation::Crafting => 1 << 26,
        Situation::Idle => 1 << 27,
    }
}

fn words(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for character in text.chars().flat_map(char::to_lowercase) {
        if character.is_alphanumeric() {
            result.push(character);
        } else if !result.is_empty() && !result.ends_with(' ') {
            result.push(' ');
        }
    }
    result
}

fn mentions(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(start, matched)| {
        let end = start + matched.len();
        let bytes = text.as_bytes();
        (start == 0 || bytes[start - 1] == b' ') && (end == bytes.len() || bytes[end] == b' ')
    })
}

fn mentions_any(text: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| mentions(text, phrase))
}

fn themes(text: &str, minimum: usize) -> u32 {
    THEME_CUES.iter().fold(0, |mask, (situation, cues)| {
        if cues
            .iter()
            .filter(|cue| mentions(text, cue))
            .take(minimum)
            .count()
            == minimum
        {
            mask | theme_bit(*situation)
        } else {
            mask
        }
    })
}

pub(crate) fn lyric_themes(text: &str) -> u32 {
    themes(&words(text), 2)
}

/// Read style words, such as the ones in a genre tag, as player categories.
pub(crate) fn genre_categories(words: &str) -> Categories {
    GENRE_CUES
        .iter()
        .filter(|(_, cues)| mentions_any(words, cues))
        .map(|(category, _)| *category)
        .collect()
}

#[derive(Clone, Copy, Default)]
pub(crate) struct MusicMatch {
    categories: Categories,
    themes: u32,
    mood: Mood,
}

impl MusicMatch {
    #[cfg(test)]
    pub(crate) fn classify(track: &Track) -> Self {
        Self::from_evidence(track, &crate::music_evidence::read(track))
    }

    pub(crate) fn from_evidence(track: &Track, evidence: &Evidence) -> Self {
        use MusicCategory::*;

        let genre = words(&track.genre);
        let context = words(&format!(
            "{} {} {} {}",
            track.title, track.album, track.genre, track.music_provenance.youtube_description
        ));
        let tagged = genre_categories(&genre);
        // A genre tag is chosen by the listener or the file's owner, so it settles the style.
        let mut categories = if tagged.is_empty() {
            evidence.categories
        } else {
            evidence.categories.works_only().union(tagged)
        };
        // Search results cannot use their own title as proof. Tags and local albums still can.
        let owned = if track.video_id().is_some() {
            genre.clone()
        } else {
            context.clone()
        };
        for (category, cues) in SOURCE_CUES {
            if mentions_any(&owned, cues) {
                categories.insert(*category);
            }
        }
        if mentions_any(&owned, &["soundtrack", "ost", "score music"])
            && !categories.intersects(&[GameSoundtracks, Anime, FilmTv])
        {
            categories.insert(OtherSoundtracks);
        } else if categories.intersects(&[GameSoundtracks, Anime, FilmTv]) {
            categories.remove(OtherSoundtracks);
        }
        if let Some(category) = crate::music_policy::reviewed_category(track) {
            categories.insert(category);
        }
        if categories.is_empty() {
            categories.insert(Other);
        }
        let genre_mood = if mentions_any(&genre, &["horror", "dark ambient", "suspense"]) {
            Mood::Tense
        } else if mentions_any(
            &genre,
            &["ambient", "lo fi", "lofi", "downtempo", "chillout"],
        ) {
            Mood::Ambient
        } else if mentions_any(&genre, &["epic", "battle", "trailer music"]) {
            Mood::Epic
        } else if mentions_any(
            &genre,
            &["metal", "techno", "hardcore", "punk", "drum and bass"],
        ) {
            Mood::Energetic
        } else {
            evidence.mood
        };
        let mood = match track.soundtrack_mood() {
            Mood::Any => genre_mood,
            explicit => explicit,
        };
        Self {
            categories,
            themes: themes(&context, 1),
            mood,
        }
    }

    pub(crate) fn includes(self, category: MusicCategory) -> bool {
        self.categories.contains(category)
    }

    pub(crate) fn categories(self) -> Categories {
        self.categories
    }

    pub(crate) fn score(
        self,
        track: &Track,
        rule: SituationRule,
        situation: Option<Situation>,
    ) -> (u8, u8, u16) {
        let energy = track.energy.abs_diff(rule.energy);
        let tempo = tempo_distance(track.bpm, rule);
        let extra = situation.map_or(0, |situation| {
            let target = theme_bit(situation);
            theme_distance(self.themes, target) * 16
                + theme_distance(track.lyric_themes, target) * 10
        });
        (energy, rule.mood.distance(self.mood), tempo + extra)
    }
}

fn theme_distance(tags: u32, target: u32) -> u16 {
    if tags & target != 0 {
        0
    } else if tags == 0 {
        1
    } else {
        2
    }
}

fn tempo_distance(bpm: Option<f32>, rule: SituationRule) -> u16 {
    let Some(bpm) = bpm.filter(|bpm| (30.0..=300.0).contains(bpm)) else {
        return 13;
    };
    let target = [78.0, 108.0, 146.0][usize::from(rule.energy.min(2))]
        - if matches!(rule.mood, Mood::Tense | Mood::Epic) {
            8.0
        } else {
            0.0
        };
    // Tags often count twice or half as many beats for the same rhythm.
    let distance = (bpm - target)
        .abs()
        .min((bpm * 0.5 - target).abs() + 6.0)
        .min((bpm * 2.0 - target).abs() + 6.0);
    (distance / 3.0).min(26.0).round() as u16
}

#[cfg(test)]
mod lifecycle_theme_tests {
    use super::*;

    #[test]
    fn stored_theme_bits_are_stable_and_new_phases_do_not_overlap() {
        for (scene, bit) in [
            (Situation::Exploration, 0),
            (Situation::Traversal, 1),
            (Situation::Stealth, 2),
            (Situation::Combat, 3),
            (Situation::Boss, 4),
            (Situation::LowHealth, 5),
            (Situation::ObjectiveDefense, 6),
            (Situation::RacePressure, 7),
            (Situation::Victory, 8),
            (Situation::Recovery, 9),
            (Situation::Waiting, 10),
        ] {
            assert_eq!(theme_bit(scene), 1_u32 << bit);
        }
        let mask = Situation::ALL.into_iter().fold(0, |mask, scene| {
            assert_eq!(mask & theme_bit(scene), 0);
            mask | theme_bit(scene)
        });
        assert_eq!(mask.count_ones(), 28);
        let old = Track {
            lyric_themes: 1 << 9,
            ..Track::default()
        };
        let encoded = serde_json::to_string(&old).unwrap();
        assert!(encoded.contains("\"lyric_themes\":512"));
        assert_eq!(
            serde_json::from_str::<Track>(&encoded)
                .unwrap()
                .lyric_themes,
            512
        );
        let new = Track {
            lyric_themes: theme_bit(Situation::Planning),
            ..Track::default()
        };
        let encoded = serde_json::to_string(&new).unwrap();
        assert_eq!(
            serde_json::from_str::<Track>(&encoded)
                .unwrap()
                .lyric_themes,
            1 << 25
        );
    }
}
