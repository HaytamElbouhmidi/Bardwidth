//! Bardwidth 0.10.0 | Store tag names and built-in game metadata.

use crate::steam_tags::TagProfile;
use std::sync::LazyLock;

type Index = Vec<(u32, &'static str)>;

static NAMES: LazyLock<Index> = LazyLock::new(|| index(include_str!("steam_tag_names.tsv")));
static GAMES: LazyLock<Index> = LazyLock::new(|| index(include_str!("steam_catalog.tsv")));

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

pub(crate) fn bundled_profile(id: u32) -> Option<TagProfile> {
    profile(
        lookup(&GAMES, id)?
            .split(',')
            .filter_map(|tag| tag.parse().ok()),
    )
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
    fn compact_tables_are_sorted_and_references_resolve() {
        for table in [&*NAMES, &*GAMES] {
            assert!(table.windows(2).all(|pair| pair[0].0 < pair[1].0));
        }
        assert!(NAMES.len() >= 400);
        assert!(GAMES.len() >= 6000);
        assert_eq!(bundled_profile(730).unwrap().genre, GameGenre::Shooter);
        assert_eq!(bundled_profile(805_550).unwrap().genre, GameGenre::Racing);
        for (id, tags) in &*GAMES {
            let tags = tags.split(',');
            assert!(*id != 0 && tags.clone().count() <= 20);
            assert!(
                tags.into_iter()
                    .all(|tag| { tag.parse().is_ok_and(|id| lookup(&NAMES, id).is_some()) })
            );
        }
    }
}
