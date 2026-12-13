//! Bardwidth v0.14.1 | Music categories and local metadata matching.

use crate::import::Track;
use crate::profile::{GameGenre, Mood, Situation, SituationRule};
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
        &["rock", "metal", "punk", "hardcore", "grunge"],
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
        &["jazz", "blues", "bebop", "swing", "bossa nova"],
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

const THEME_CUES: &[(Situation, &[&str])] = &[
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
fn theme_bit(situation: Situation) -> u16 {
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

fn themes(text: &str, minimum: usize) -> u16 {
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

pub(crate) fn lyric_themes(text: &str) -> u16 {
    themes(&words(text), 2)
}

#[derive(Clone, Copy, Default)]
pub(crate) struct MusicMatch {
    categories: u16,
    themes: u16,
    mood: Mood,
}

impl MusicMatch {
    pub(crate) fn classify(track: &Track) -> Self {
        use MusicCategory::*;

        let genre = words(&track.genre);
        let context = words(&format!(
            "{} {} {} {}",
            track.title, track.album, track.genre, track.music_provenance.youtube_description
        ));
        // Titles and albums describe a soundtrack's origin even when tags describe its style.
        let anime = mentions_any(&context, &["anime", "anison"]);
        let film = mentions_any(
            &context,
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
        );
        let soundtrack = mentions_any(&context, &["soundtrack", "ost", "score music"]);
        let game = mentions_any(
            &context,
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
        ) || (soundtrack
            && !anime
            && !film
            && GameGenre::infer_title(&context) != GameGenre::Auto);

        let mut categories = 0;
        for (category, matched) in [
            (GameSoundtracks, game),
            (Anime, anime),
            (FilmTv, film),
            (OtherSoundtracks, soundtrack && !game && !film && !anime),
        ] {
            if matched {
                categories |= category.bit();
            }
        }
        if let Some(category) = crate::music_policy::reviewed_category(track) {
            categories |= category.bit();
        }
        for (category, cues) in GENRE_CUES {
            if mentions_any(&genre, cues) || (genre.is_empty() && mentions_any(&context, cues)) {
                categories |= category.bit();
            }
        }
        if categories == 0 {
            categories = Other.bit();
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
            Mood::Any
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
        self.categories & category.bit() != 0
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

fn theme_distance(tags: u16, target: u16) -> u16 {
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
