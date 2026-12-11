//! Bardwidth 0.12.0 | Music defaults from Steam game tags.

use crate::profile::{GameGenre, Mood, Situation, SituationRule};

const TAG_LIMIT: usize = 20;

// Mechanical tags guide which HUD cues to look for. Broad features such as
// Multiplayer, Controller and Early Access provide no gameplay evidence.
const GENRE_TAGS: &[(GameGenre, u8, &[&str])] = &[
    (GameGenre::Moba, 3, &["MOBA"]),
    (GameGenre::Racing, 3, &["Racing"]),
    (
        GameGenre::Shooter,
        3,
        &[
            "Arena Shooter",
            "Boomer Shooter",
            "Extraction Shooter",
            "FPS",
            "Hero Shooter",
            "Looter Shooter",
            "On-Rails Shooter",
            "Shoot 'Em Up",
            "Third-Person Shooter",
            "Top-Down Shooter",
            "Twin Stick Shooter",
        ],
    ),
    (
        GameGenre::TurnBased,
        3,
        &["Turn-Based Combat", "Turn-Based Tactics", "Tactical RPG"],
    ),
    (
        GameGenre::Strategy,
        3,
        &[
            "4X",
            "Auto Battler",
            "City Builder",
            "Colony Sim",
            "Grand Strategy",
            "Real Time Tactics",
            "RTS",
            "Tower Defense",
            "Turn-Based Strategy",
            "Wargame",
        ],
    ),
    (GameGenre::ActionRpg, 3, &["Action RPG", "Souls-like"]),
    (GameGenre::ActionAdventure, 2, &["Action-Adventure"]),
    (GameGenre::Fighting, 3, &["2D Fighter", "3D Fighter"]),
    (GameGenre::Fighting, 2, &["Fighting"]),
    (
        GameGenre::Simulation,
        2,
        &["Auto Sim", "Driving", "Flight", "Idler"],
    ),
    (GameGenre::Simulation, 1, &["Simulation"]),
    (
        GameGenre::Platformer,
        3,
        &[
            "2D Platformer",
            "3D Platformer",
            "Precision Platformer",
            "Puzzle Platformer",
        ],
    ),
    (
        GameGenre::Survival,
        3,
        &["Open World Survival Craft", "Survival Horror"],
    ),
    (
        GameGenre::Sports,
        3,
        &[
            "Baseball",
            "Basketball",
            "Football (American)",
            "Football (Soccer)",
            "Golf",
            "Skateboarding",
            "Tennis",
        ],
    ),
    (
        GameGenre::Sandbox,
        3,
        &["Automation", "Farming Sim", "Life Sim"],
    ),
    (GameGenre::Platformer, 2, &["Metroidvania", "Platformer"]),
    (GameGenre::Survival, 2, &["Survival"]),
    (GameGenre::Shooter, 2, &["Shooter"]),
    (GameGenre::Sports, 2, &["Sports"]),
    (GameGenre::TurnBased, 2, &["Turn-Based"]),
    (GameGenre::Sandbox, 2, &["Sandbox"]),
    (GameGenre::Strategy, 1, &["Strategy"]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Baseline {
    Calm,
    Ambient,
    Energetic,
    Epic,
    Tense,
}

const MUSIC_TAGS: &[(Baseline, u8, &[&str])] = &[
    (
        Baseline::Tense,
        3,
        &[
            "Horror",
            "Psychological Horror",
            "Stealth",
            "Survival Horror",
        ],
    ),
    (
        Baseline::Calm,
        3,
        &[
            "Cozy",
            "Farming Sim",
            "Interactive Fiction",
            "Idler",
            "Relaxing",
            "Visual Novel",
            "Walking Simulator",
        ],
    ),
    (
        Baseline::Energetic,
        3,
        &[
            "2D Fighter",
            "3D Fighter",
            "Beat 'em up",
            "Fighting",
            "Racing",
        ],
    ),
    (Baseline::Epic, 3, &["Boss Rush", "Epic"]),
    (
        Baseline::Tense,
        2,
        &["Dark Fantasy", "Lovecraftian", "Thriller"],
    ),
    (
        Baseline::Energetic,
        2,
        &[
            "Action Roguelike",
            "Bullet Hell",
            "Character Action Game",
            "Fast-Paced",
            "Hack and Slash",
            "Runner",
        ],
    ),
    (
        Baseline::Ambient,
        2,
        &["Hidden Object", "Point & Click", "Puzzle"],
    ),
    (Baseline::Tense, 1, &["Tactical"]),
    (Baseline::Ambient, 1, &["Atmospheric"]),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TagProfile {
    pub(crate) genre: GameGenre,
    music: Option<Baseline>,
}

impl TagProfile {
    /// Accept English tags in descending order of their relevance to the game.
    pub(crate) fn from_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Self {
        let mut result = Self::default();
        let mut genre_score = 0;
        let mut music_score = 0;
        for (rank, tag) in tags.into_iter().take(TAG_LIMIT).enumerate() {
            let tag = tag.trim();
            // A specific subgenre outranks a broad label. Within each level,
            // prefer the earlier store tag and avoid stacking synonyms.
            let score = |specificity: u8| usize::from(specificity) * TAG_LIMIT + TAG_LIMIT - rank;
            for &(genre, specificity, names) in GENRE_TAGS {
                let choice = score(specificity);
                if choice > genre_score && names.iter().any(|name| name.eq_ignore_ascii_case(tag)) {
                    genre_score = choice;
                    result.genre = genre;
                }
            }
            for &(music, specificity, names) in MUSIC_TAGS {
                let choice = score(specificity);
                if choice > music_score && names.iter().any(|name| name.eq_ignore_ascii_case(tag)) {
                    music_score = choice;
                    result.music = Some(music);
                }
            }
        }
        result
    }

    pub(crate) fn with_game_preset(mut self, genre: GameGenre, mood: Option<Baseline>) -> Self {
        self.genre = genre;
        if let Some(mood) = mood {
            self.music = Some(mood);
        }
        self
    }

    /// Apply only to an automatic, unconfirmed estimate without a custom rule.
    pub(crate) fn baseline(self, situation: Situation, genre: GameGenre) -> SituationRule {
        let rule = situation.default_rule(genre);
        if !matches!(situation, Situation::Exploration | Situation::Traversal) {
            return rule;
        }
        match self.music {
            Some(Baseline::Calm) => SituationRule {
                energy: if matches!(
                    genre,
                    GameGenre::Auto
                        | GameGenre::Sandbox
                        | GameGenre::TurnBased
                        | GameGenre::Simulation
                ) {
                    0
                } else {
                    rule.energy
                },
                mood: Mood::Ambient,
            },
            Some(Baseline::Ambient) if rule.mood == Mood::Any => SituationRule {
                energy: rule.energy,
                mood: Mood::Ambient,
            },
            Some(Baseline::Energetic) => SituationRule {
                energy: rule.energy.max(1),
                mood: Mood::Energetic,
            },
            Some(Baseline::Epic) => SituationRule {
                energy: rule.energy,
                mood: Mood::Epic,
            },
            Some(Baseline::Tense) => SituationRule {
                energy: rule.energy.max(1),
                mood: Mood::Tense,
            },
            _ => rule,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specialized_mechanics_outrank_generic_tags() {
        let racing = TagProfile::from_tags(["Multiplayer", "Sports", "Racing", "PvP"]);
        assert_eq!(racing.genre, GameGenre::Racing);
        assert_eq!(
            racing.baseline(Situation::Traversal, racing.genre),
            SituationRule {
                energy: 1,
                mood: Mood::Energetic
            }
        );
        let tactical = TagProfile::from_tags(["Strategy", "RPG", "Turn-Based Tactics"]);
        assert_eq!(tactical.genre, GameGenre::TurnBased);
        let shooter = TagProfile::from_tags(["Tactical", "Multiplayer", "fps"]);
        assert_eq!(shooter.genre, GameGenre::Shooter);
        assert_eq!(
            shooter.baseline(Situation::Traversal, shooter.genre),
            SituationRule {
                energy: 1,
                mood: Mood::Tense
            }
        );
    }

    #[test]
    fn equal_specificity_prefer_rank_and_repeated_tags_do_not_stack() {
        let shooter = TagProfile::from_tags(["FPS", "MOBA", "MOBA", "MOBA"]);
        assert_eq!(shooter.genre, GameGenre::Shooter);
        let moba = TagProfile::from_tags(["MOBA", "FPS", "Shooter"]);
        assert_eq!(moba.genre, GameGenre::Moba);
    }

    #[test]
    fn themes_guide_music_without_implying_a_gameplay_event() {
        let cases = [
            (["Puzzle", "Psychological Horror"], 1, Mood::Tense),
            (["Adventure", "3D Fighter"], 1, Mood::Energetic),
            (["Visual Novel", "Story Rich"], 0, Mood::Ambient),
            (["Atmospheric", "Singleplayer"], 1, Mood::Ambient),
            (["Epic", "Boss Rush"], 1, Mood::Epic),
        ];
        for (tags, energy, mood) in cases {
            let profile = TagProfile::from_tags(tags);
            let expected = if tags.contains(&"3D Fighter") {
                GameGenre::Fighting
            } else {
                GameGenre::Auto
            };
            assert_eq!(profile.genre, expected, "{tags:?}");
            assert_eq!(
                profile.baseline(Situation::Traversal, profile.genre),
                SituationRule { energy, mood },
                "{tags:?}",
            );
        }
    }

    #[test]
    fn a_quiet_theme_cannot_override_a_confirmed_scene() {
        let profile = TagProfile::from_tags(["Cozy", "Sandbox"]);
        for scene in [Situation::Boss, Situation::LowHealth, Situation::Victory] {
            assert_eq!(
                profile.baseline(scene, profile.genre),
                scene.default_rule(profile.genre)
            );
        }
    }

    #[test]
    fn generic_tags_and_part_of_a_tag_name_have_no_effect() {
        assert_eq!(
            TagProfile::from_tags(["Co-op", "Singleplayer", "Free to Play", "Trading Card Game"]),
            TagProfile::default()
        );
    }
}
