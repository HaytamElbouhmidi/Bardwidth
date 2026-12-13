//! Bardwidth v0.15.0 | Preserve the intended scene and mood through every music search.

use crate::{
    catalog::{MusicCategory, genres},
    import::Track,
    profile::{Mood, Situation, SituationRule},
};

pub(crate) fn discovery_query(scene: Option<Situation>, rule: SituationRule) -> String {
    let energy = match rule.energy {
        0 => "calm low energy",
        2 => "intense high energy",
        _ => "steady moderate energy",
    };
    let mood = match rule.mood {
        Mood::Any => "",
        Mood::Ambient => "ambient atmospheric",
        Mood::Tense => "tense suspense",
        Mood::Energetic => "energetic rhythmic",
        Mood::Epic => "epic orchestral",
        Mood::Somber => "somber reflective",
    };
    let situation = scene.map_or("background", |scene| match scene {
        Situation::Waiting => "lobby matchmaking waiting",
        Situation::ReadyCheck => "ready check pre match",
        Situation::Selection => "character selection drafting",
        Situation::Preparation => "preparation warmup",
        Situation::Loading => "loading screen",
        Situation::Menu => "menu",
        Situation::Dialogue => "dialogue sparse instrumental",
        Situation::Cinematic => "cinematic scene",
        Situation::Downed => "rescue revive",
        Situation::Death => "death screen",
        Situation::Respawning => "respawn waiting",
        Situation::Spectating => "spectating match",
        Situation::Defeat => "defeat aftermath",
        Situation::Results => "post match results",
        Situation::Reconnecting => "connection waiting",
        Situation::Planning => "strategy planning concentration",
        Situation::Crafting => "building crafting focus",
        Situation::Idle => "idle background",
        Situation::Exploration => "exploration adventure",
        Situation::Traversal => "travel journey",
        Situation::Stealth => "stealth",
        Situation::Combat => "battle action",
        Situation::Boss => "boss encounter",
        Situation::LowHealth => "critical danger",
        Situation::ObjectiveDefense => "objective defense",
        Situation::RacePressure => "race finale",
        Situation::Victory => "victory celebration",
        Situation::Recovery => "recovery rest",
    });
    bounded_query(&format!("{energy} {mood} {situation} soundtrack music"))
}

pub(crate) fn related_query(song: &Track) -> String {
    let artist = short_text(&song.artist, 38);
    let title = short_text(&song.title, 45);
    let genre = short_text(
        &genres(&song.genre).take(2).collect::<Vec<_>>().join(" "),
        24,
    );
    let mood = song.soundtrack_mood();
    let mood = if mood == Mood::Any { "" } else { mood.label() };
    bounded_query(&format!("{artist} {title} related {genre} {mood} songs"))
}

pub(crate) fn category_search(
    category: MusicCategory,
    energy: u8,
    context: &str,
    attempt: u8,
) -> String {
    let terms = match (category, attempt % 6) {
        (MusicCategory::GameSoundtracks, 0) => "video game original soundtrack track",
        (MusicCategory::GameSoundtracks, 1) => "video game music OST song",
        (MusicCategory::GameSoundtracks, 2) => "GameChops video game remix single",
        (MusicCategory::GameSoundtracks, 3) => "indie game soundtrack original music",
        (MusicCategory::GameSoundtracks, 4) => "RPG game soundtrack music theme",
        (MusicCategory::GameSoundtracks, _) => "adventure game soundtrack song",
        (MusicCategory::Anime, 0) => "anime original soundtrack song",
        (MusicCategory::Anime, 1) => "anime opening ending official song",
        (MusicCategory::Anime, 2) => "anime OST theme song",
        (MusicCategory::Anime, 3) => "anime ending theme full song",
        (MusicCategory::Anime, 4) => "anime opening music official audio",
        (MusicCategory::Anime, _) => "anime insert song original soundtrack",
        _ => category.label(),
    };
    let fallback;
    let context = if context.trim().is_empty() {
        fallback = discovery_query(
            None,
            SituationRule {
                energy,
                mood: Mood::Any,
            },
        );
        fallback.as_str()
    } else {
        context
    };
    // Keep the mood and related-song identity that previously disappeared here.
    bounded_query(&format!("{terms} {}", short_text(context, 120)))
}

fn short_text(value: &str, limit: usize) -> String {
    let words = value
        .chars()
        .filter(|character| !character.is_control())
        .take(limit)
        .collect::<String>();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn bounded_query(query: &str) -> String {
    let mut result = String::new();
    for word in query.split_whitespace() {
        let word: String = word
            .chars()
            .filter(|character| !character.is_control())
            .collect();
        if word.is_empty() {
            continue;
        }
        if result.len() + usize::from(!result.is_empty()) + word.len() > 160 {
            break;
        }
        if !result.is_empty() {
            result.push(' ');
        }
        result.push_str(&word);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_tension_and_custom_moods_survive_every_category_variant() {
        for mood in [Mood::Tense, Mood::Somber, Mood::Ambient, Mood::Epic] {
            let query = discovery_query(
                Some(Situation::Traversal),
                SituationRule { energy: 1, mood },
            );
            for category in [MusicCategory::GameSoundtracks, MusicCategory::Anime] {
                for variant in 0..6 {
                    let categorized = category_search(category, 1, &query, variant);
                    assert!(categorized.contains(&mood.label().to_ascii_lowercase()));
                    assert!(categorized.contains("travel journey"));
                    assert!(!categorized.contains("upbeat"));
                    assert!(categorized.len() <= 160);
                }
            }
        }
    }

    #[test]
    fn related_search_keeps_the_anchor_with_game_and_anime_filters() {
        let song = Track {
            artist: "Example Composer".into(),
            title: "A Quiet Passage".into(),
            genre: "Video Game Music".into(),
            mood_override: Some(Mood::Tense),
            ..Track::default()
        };
        let related = related_query(&song);
        for category in [MusicCategory::GameSoundtracks, MusicCategory::Anime] {
            let query = category_search(category, 1, &related, 0);
            assert!(query.contains("Example Composer"));
            assert!(query.contains("A Quiet Passage"));
            assert!(query.contains("Tense"));
        }
    }

    #[test]
    fn every_lifecycle_scene_has_distinct_terms_without_overriding_custom_mood() {
        let mut seen = std::collections::BTreeSet::new();
        for scene in Situation::ALL {
            let query = discovery_query(
                Some(scene),
                SituationRule {
                    energy: 0,
                    mood: Mood::Somber,
                },
            );
            assert!(query.contains("somber"));
            assert!(!query.contains("upbeat"));
            assert!(!query.contains("high energy"));
            assert!(seen.insert(query));
        }
    }
}
