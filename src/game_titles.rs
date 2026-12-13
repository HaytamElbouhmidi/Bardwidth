//! Bardwidth 0.14.0 | Exact titles for the bundled game metadata.

use std::sync::LazyLock;

type TitleIndex = Vec<(&'static str, u32)>;

static TITLES: LazyLock<TitleIndex> = LazyLock::new(|| index(include_str!("game_titles.tsv")));
static STORE_TITLES: LazyLock<TitleIndex> =
    LazyLock::new(|| index(include_str!("steam_chart_titles.tsv")));

fn index(table: &'static str) -> TitleIndex {
    table
        .lines()
        .filter_map(|line| {
            let (key, id) = line.split_once('\t')?;
            Some((key, id.parse().ok()?))
        })
        .collect()
}

fn lookup(table: &[(&str, u32)], key: &str) -> Option<u32> {
    let item = table.binary_search_by(|(title, _)| title.cmp(&key)).ok()?;
    Some(table[item].1)
}

/// Enrich a title when another signal has already identified a game source.
/// The title index alone must never be used to select a window for capture.
pub(crate) fn app_id(title: &str) -> Option<u32> {
    let key = normalize(title)?;
    // Use the current Store title when the snapshot omits it or points to an older AppID.
    lookup(&STORE_TITLES, &key)
        .or_else(|| lookup(&TITLES, &key))
        .filter(|id| !crate::steam_catalog::is_known_non_game(*id))
}

fn normalize(title: &str) -> Option<String> {
    if title.len() > 512 {
        return None;
    }
    let mut key = String::with_capacity(title.len());
    let mut space = false;
    let mut letters_or_digits = 0;
    for character in title.chars() {
        if character.is_whitespace() {
            space = !key.is_empty() && !key.ends_with('-');
            continue;
        }
        let character = match character {
            '™' | '®' | '©' => continue,
            '‘' | '’' | '＇' => '\'',
            '‐' | '‑' | '‒' | '–' | '—' | '―' | '−' | '－' => '-',
            c if c.is_control() => return None,
            c => c,
        };
        if space && character != '-' {
            key.push(' ');
        }
        space = false;
        if character.is_alphanumeric() {
            letters_or_digits += 1;
        }
        key.extend(character.to_lowercase());
    }
    if letters_or_digits < 3
        || matches!(
            key.as_str(),
            "game"
                | "games"
                | "live"
                | "stream"
                | "online"
                | "home"
                | "test"
                | "demo"
                | "launcher"
                | "main menu"
                | "settings"
        )
    {
        return None;
    }
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn normalizes_case_apostrophes_and_dashes() {
        assert_eq!(
            normalize("  BOB’S  Adventure — Volume 2 ™ ").as_deref(),
            Some("bob's adventure-volume 2")
        );
        assert_eq!(
            normalize("Bob's Adventure-Volume 2"),
            normalize("Bob’s Adventure – Volume 2")
        );
    }

    #[test]
    fn exact_store_titles_cover_current_games_and_leave_out_desktop_tools() {
        assert_eq!(app_id("Deadlock"), Some(1_422_450));
        assert_eq!(app_id("Tom Clancy’s Rainbow Six Siege"), Some(359_550));
        assert_eq!(app_id("Hollow Knight: Silksong"), Some(1_030_300));
        assert_eq!(app_id("Overwatch®"), Some(2_357_570));
        assert_eq!(app_id("Sonic Racing: CrossWorlds"), Some(2_486_820));
        assert_eq!(app_id("PEAK"), Some(3_527_290));
        assert_eq!(app_id("Resident Evil Requiem"), Some(3_764_200));
        assert_eq!(app_id("Wallpaper Animator"), None);
        assert_eq!(app_id("Wallpaper Engine"), None);
        assert_eq!(app_id("Crosshair X"), None);
        assert!(!STORE_TITLES.iter().any(|(_, id)| matches!(
            id,
            480 | 431_960 | 1_366_800 | 1_905_180 | 1_325_860 | 4_484_970
        )));
        assert!(STORE_TITLES.len() >= 120);
        assert!(STORE_TITLES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(
            STORE_TITLES
                .iter()
                .all(|(key, id)| app_id(key) == Some(*id))
        );
    }

    #[test]
    fn exact_titles_do_not_match_fragments_or_host_windows() {
        assert_eq!(app_id("   Half‑Life   "), Some(70));
        assert_eq!(app_id("Half-Life gameplay - YouTube"), None);
        assert_eq!(app_id("Half"), None);
        assert_eq!(app_id("Game"), None);
        // The source assigns this exact title to two different apps.
        assert_eq!(app_id("Portal"), None);
        assert_eq!(app_id(".."), None);
        assert_eq!(app_id(&"x".repeat(513)), None);
    }

    #[test]
    fn title_index_contains_unique_normalized_names_for_bundled_games() {
        let bundled: HashSet<u32> = include_str!("steam_catalog.tsv")
            .lines()
            .filter_map(|line| line.split_once('\t')?.0.parse().ok())
            .collect();
        assert!(TITLES.len() > 5_000);
        assert!(TITLES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(TITLES.iter().all(|(title, id)| {
            bundled.contains(id) && normalize(title).as_deref() == Some(*title)
        }));
    }
}
