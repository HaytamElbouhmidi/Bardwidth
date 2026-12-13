//! Bardwidth 0.14.0 | Store tag names and built-in game metadata.

use crate::{
    profile::GameGenre,
    steam_tags::{Baseline, TagProfile},
};
use std::sync::LazyLock;

type Index = Vec<(u32, &'static str)>;

static NAMES: LazyLock<Index> = LazyLock::new(|| index(include_str!("steam_tag_names.tsv")));
static GAMES: LazyLock<Index> = LazyLock::new(|| index(include_str!("steam_catalog.tsv")));
static STORE_TAGS: LazyLock<Index> = LazyLock::new(|| index(include_str!("steam_chart_tags.tsv")));

fn index(table: &'static str) -> Index {
    table
        .lines()
        .filter_map(|line| {
            let (id, value) = line.split_once('\t')?;
            Some((id.parse().ok()?, value))
        })
        .collect()
}

fn lookup(table: &[(u32, &'static str)], id: u32) -> Option<&'static str> {
    let item = table.binary_search_by_key(&id, |(key, _)| *key).ok()?;
    Some(table[item].1)
}

pub(crate) fn profile(ids: impl IntoIterator<Item = u32>) -> Option<TagProfile> {
    let mut names = ids
        .into_iter()
        .filter_map(|id| lookup(&NAMES, id))
        .peekable();
    names.peek()?;
    Some(TagProfile::from_tags(names))
}

pub(crate) fn profile_for(id: u32, tags: impl IntoIterator<Item = u32>) -> Option<TagProfile> {
    if is_known_non_game(id) {
        return None;
    }
    game_profile(id, profile(tags))
}

pub(crate) fn is_known_non_game(id: u32) -> bool {
    matches!(
        id,
        480 | 769
            | 228_980
            | 250_820
            | 431_960
            | 1_070_560
            | 1_325_860
            | 1_366_800
            | 1_391_110
            | 1_628_350
            | 1_826_330
            | 1_905_180
            | 4_484_970
    )
}

pub(crate) fn bundled_profile(id: u32) -> Option<TagProfile> {
    let tags = lookup(&STORE_TAGS, id).or_else(|| lookup(&GAMES, id));
    profile_for(
        id,
        tags.into_iter()
            .flat_map(|value| value.split(','))
            .filter_map(|tag| tag.parse().ok()),
    )
}

// Explicit defaults for titles where community tags can describe a side activity,
// a different mode, or a genre that shares the same store name.
fn game_profile(id: u32, tags: Option<TagProfile>) -> Option<TagProfile> {
    use Baseline::{Ambient, Calm, Energetic, Epic, Tense};
    use GameGenre::{
        ActionAdventure, ActionRpg, Fighting, Moba, Platformer, Racing, Sandbox, Shooter,
        Simulation, Sports, Strategy, Survival, TurnBased,
    };
    let (genre, mood) = match id {
        // Team fights and lane objectives.
        570 | 1_422_450 | 1_049_590 => (Moba, Some(Tense)),
        // Tactical shooters and extraction games.
        730 | 359_550 | 552_990 | 594_650 | 1_808_500 | 1_818_450 | 1_867_240 | 1_938_090
        | 2_073_620 | 2_507_950 | 2_807_960 | 3_065_800 | 3_932_890 | 4_262_460 => {
            (Shooter, Some(Tense))
        }
        // Fast team and cooperative shooters.
        440 | 230_410 | 553_850 | 1_172_470 | 1_361_210 | 2_357_570 | 2_767_030 => {
            (Shooter, Some(Energetic))
        }
        // Open-world games with both action and quiet travel.
        271_590 | 1_174_180 | 3_240_220 | 4_115_450 => (ActionAdventure, Some(Ambient)),
        1_091_500 | 1_771_300 | 2_246_340 | 3_065_170 | 3_393_110 | 3_564_740 | 4_126_040 => {
            (ActionRpg, None)
        }
        105_600 | 1_281_930 => (Sandbox, None),
        438_100 => (Sandbox, Some(Calm)),
        1_364_780 => (Fighting, Some(Energetic)),
        322_170 | 1_030_300 => (Platformer, None),
        381_210 | 3_241_660 => (Survival, Some(Tense)),
        250_900 => (Shooter, Some(Energetic)),
        // Give ordinary driving, management and desktop games a calm mix.
        227_300 | 284_160 | 2_300_320 | 3_218_350 | 3_419_430 | 3_678_970 | 4_348_910
        | 4_530_370 | 5_052_450 => (Simulation, Some(Calm)),
        1_665_460 | 3_405_690 | 4_080_220 | 4_356_430 => (Sports, Some(Energetic)),
        2_483_190 => (Racing, Some(Energetic)),
        1_449_850 | 1_973_530 | 2_868_840 => (TurnBased, None),
        2_272_360 => (Strategy, Some(Epic)),
        _ => return tags,
    };
    Some(tags.unwrap_or_default().with_game_preset(genre, mood))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{GameGenre, Mood, Situation};

    #[test]
    fn official_tag_ids_drive_genre_and_default_music() {
        let racing = profile([u32::MAX, 3859, 699]).unwrap();
        assert_eq!(racing.genre, GameGenre::Racing);
        assert_eq!(
            racing.baseline(Situation::Traversal, racing.genre).mood,
            Mood::Energetic
        );
        assert_eq!(profile([u32::MAX]), None);
    }

    #[test]
    fn desktop_tools_never_receive_game_profiles_from_community_tags() {
        for id in [431_960, 1_366_800, 4_484_970] {
            assert!(is_known_non_game(id));
            assert_eq!(bundled_profile(id), None);
            assert_eq!(profile_for(id, [19, 3810, 1667, 29482]), None);
        }
        assert_eq!(bundled_profile(2_486_820).unwrap().genre, GameGenre::Racing);
        assert_eq!(
            bundled_profile(3_764_200).unwrap().genre,
            GameGenre::Survival
        );
    }

    #[test]
    fn current_game_presets_survive_live_store_tags_and_respect_actual_gameplay() {
        for (id, tags, genre, mood) in [
            (
                3_240_220,
                vec![699, 19],
                GameGenre::ActionAdventure,
                Mood::Ambient,
            ),
            (
                227_300,
                vec![699, 599],
                GameGenre::Simulation,
                Mood::Ambient,
            ),
            (1_281_930, vec![1662], GameGenre::Sandbox, Mood::Ambient),
            (1_422_450, vec![1663], GameGenre::Moba, Mood::Tense),
            (1_364_780, vec![122], GameGenre::Fighting, Mood::Energetic),
        ] {
            for profile in [bundled_profile(id).unwrap(), profile_for(id, tags).unwrap()] {
                assert_eq!(profile.genre, genre);
                assert_eq!(profile.baseline(Situation::Traversal, genre).mood, mood);
                assert_eq!(
                    profile.baseline(Situation::Boss, genre),
                    Situation::Boss.default_rule(genre)
                );
            }
        }
        assert_eq!(
            bundled_profile(227_300)
                .unwrap()
                .baseline(Situation::Traversal, GameGenre::Simulation)
                .energy,
            0
        );
    }

    #[test]
    fn compact_tables_are_sorted_and_references_resolve() {
        for table in [&*NAMES, &*GAMES, &*STORE_TAGS] {
            assert!(table.windows(2).all(|pair| pair[0].0 < pair[1].0));
        }
        assert!(NAMES.len() >= 400);
        assert!(GAMES.len() >= 6000);
        assert_eq!(bundled_profile(730).unwrap().genre, GameGenre::Shooter);
        assert_eq!(bundled_profile(805_550).unwrap().genre, GameGenre::Racing);
        for (id, tags) in GAMES.iter().chain(STORE_TAGS.iter()) {
            let tags = tags.split(',');
            assert!(*id != 0 && tags.clone().count() <= 20);
            assert!(
                tags.into_iter()
                    .all(|tag| { tag.parse().is_ok_and(|id| lookup(&NAMES, id).is_some()) })
            );
        }
    }
}
