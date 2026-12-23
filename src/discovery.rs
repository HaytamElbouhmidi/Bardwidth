//! Bardwidth v0.22.0 | Search for real works and performers that fit the scene.

use crate::{
    catalog::{MusicCategory, genres},
    import::Track,
    music_reference::{self as reference, Artist, Source},
    profile::{Mood, Situation, SituationRule},
    song_language::{Language, LanguageMode, LanguagePreferences},
};
use std::{
    collections::BTreeSet,
    hash::{DefaultHasher, Hash, Hasher},
};

/// Enough draws to find a match in the largest table without delaying a search.
const DRAWS: u64 = 4_000;
/// How well known a name has to be in each of four searches. The last one accepts every name,
/// so small works are found as well as famous ones.
const RENOWN: [u8; 4] = [3, 1, 2, 0];

/// The languages a search looks for.
pub(crate) struct Voices<'a> {
    pub choice: &'a LanguagePreferences,
    /// Languages the listener already enjoys.
    pub familiar: BTreeSet<Language>,
}

impl Voices<'_> {
    /// Most searches stay with familiar languages unless the listener chose some.
    fn suit(&self, language: Option<Language>, renown: u8) -> bool {
        self.choice.allows(language)
            && (renown == 0
                || self.choice.mode == LanguageMode::Only
                || language.is_none_or(|language| self.familiar.contains(&language))
                || !self
                    .familiar
                    .iter()
                    .any(|known| self.choice.allows(Some(*known))))
    }
}

/// Walk through the tables in a different order each session without repeating a draw.
fn draw(seed: u64, attempt: u64) -> u64 {
    let mut hasher = DefaultHasher::new();
    (seed, attempt).hash(&mut hasher);
    hasher.finish()
}

fn suits(mood: Mood, rule: SituationRule) -> bool {
    if rule.mood != Mood::Any {
        return mood == rule.mood;
    }
    match rule.energy {
        0 => matches!(mood, Mood::Ambient | Mood::Somber),
        2 => matches!(mood, Mood::Energetic | Mood::Epic),
        _ => mood != Mood::Any,
    }
}

/// Soundtracks name their tracks after the same moments the player recognizes.
fn scene_term(scene: Option<Situation>) -> &'static str {
    match scene {
        Some(Situation::Boss) => "boss theme",
        Some(Situation::Combat | Situation::ObjectiveDefense | Situation::LowHealth) => {
            "battle theme"
        }
        Some(Situation::Menu | Situation::Waiting | Situation::Selection) => "main menu theme",
        Some(Situation::Loading | Situation::ReadyCheck | Situation::Preparation) => "title theme",
        Some(Situation::Exploration | Situation::Traversal) => "exploration theme",
        Some(Situation::Stealth) => "tension theme",
        Some(Situation::RacePressure) => "race theme",
        Some(Situation::Victory | Situation::Results) => "victory theme",
        Some(Situation::Defeat | Situation::Death | Situation::Downed) => "game over theme",
        Some(Situation::Recovery | Situation::Crafting | Situation::Idle) => "calm theme",
        _ => "",
    }
}

/// With no category selected, move between styles that suit the energy of the scene.
pub(crate) fn fitting_category(rule: SituationRule, round: usize) -> MusicCategory {
    use MusicCategory::*;
    let choices: &[MusicCategory] = match (rule.energy, rule.mood) {
        (_, Mood::Epic) => &[GameSoundtracks, OtherSoundtracks, Anime, FilmTv, RockMetal],
        (_, Mood::Tense) => &[GameSoundtracks, AmbientLoFi, FilmTv, Anime, Electronic],
        (0, _) => &[
            AmbientLoFi,
            GameSoundtracks,
            JazzBlues,
            Classical,
            CountryFolk,
            Anime,
            SoulRnb,
            FilmTv,
        ],
        (2, _) => &[
            RockMetal,
            Electronic,
            GameSoundtracks,
            Rap,
            Anime,
            OtherSoundtracks,
            RockMetal,
            Electronic,
        ],
        _ => &[
            Pop,
            RockMetal,
            GameSoundtracks,
            Electronic,
            SoulRnb,
            Anime,
            Rap,
            CountryFolk,
            JazzBlues,
        ],
    };
    choices[round % choices.len()]
}

/// Search for one known game, anime, film or performer.
pub(crate) fn known_music_query(
    category: MusicCategory,
    rule: SituationRule,
    scene: Option<Situation>,
    voices: &Voices,
    round: usize,
    seed: u64,
) -> Option<String> {
    let renown = RENOWN[round % RENOWN.len()];
    let query = match category {
        MusicCategory::GameSoundtracks => {
            let name = known_title(Source::Game, rule, renown, seed)?;
            match round % 3 {
                0 => format!("{name} OST {}", scene_term(scene)),
                1 => format!("{name} original soundtrack"),
                _ => format!("{name} soundtrack"),
            }
        }
        MusicCategory::Anime => {
            let sung = voices.choice.allows(Some(Language::Japanese));
            if sung && (round.is_multiple_of(2) || rule.energy > 0 && !round.is_multiple_of(3)) {
                known_theme(rule, renown, seed)?
            } else {
                let name = known_title(Source::Anime, rule, renown, seed)?;
                format!("{name} anime original soundtrack")
            }
        }
        MusicCategory::FilmTv => {
            if round.is_multiple_of(3) {
                let (name, _) = known_performer(category, rule, voices, renown, seed)?;
                format!("{name} score main theme")
            } else {
                let name = known_title(Source::Film, rule, renown, seed)?;
                format!("{name} original soundtrack score")
            }
        }
        MusicCategory::Other => return None,
        _ => {
            let (name, artist) = known_performer(category, rule, voices, renown, seed)?;
            let hint = meaning(category);
            let clear = !artist.ordinary && !artist.phrase || name.split(' ').any(|w| w == hint);
            let hint = if clear { "" } else { hint };
            let form = match category {
                MusicCategory::Classical | MusicCategory::OtherSoundtracks => {
                    ["", "official audio"]
                }
                _ => ["official audio", "official video"],
            }[round % 2];
            format!("{name} {hint} {form}")
        }
    };
    Some(bounded_query(&query))
}

/// Queen and Metallica are also dictionary words, so a search for them says which kind of act.
fn meaning(category: MusicCategory) -> &'static str {
    match category {
        MusicCategory::Pop => "pop",
        MusicCategory::Rap => "rap",
        MusicCategory::RockMetal => "band",
        MusicCategory::Electronic => "electronic",
        MusicCategory::AmbientLoFi => "ambient",
        MusicCategory::Classical => "classical",
        MusicCategory::JazzBlues => "jazz",
        MusicCategory::SoulRnb => "soul",
        MusicCategory::CountryFolk => "country",
        _ => "music",
    }
}

fn known_title(source: Source, rule: SituationRule, renown: u8, seed: u64) -> Option<String> {
    let mut nearby = None;
    for attempt in 0..DRAWS {
        let Some(pick) = reference::sample_title(source, draw(seed, attempt)) else {
            continue;
        };
        let familiar = match (renown, source) {
            (0, _) => true,
            (1, Source::Game) => pick.marked || pick.popularity >= 2,
            (1, Source::Anime) => pick.popularity >= 2,
            _ => pick.popularity >= renown,
        };
        // Alternative spellings in other scripts search less reliably than the main title.
        let readable =
            pick.name.is_ascii() || pick.name.chars().filter(|c| c.is_ascii()).count() > 4;
        if !readable || pick.key.split(' ').count() > 9 || !familiar {
            continue;
        }
        if suits(pick.mood, rule) {
            return Some(pick.name);
        }
        if nearby.is_none() && (source == Source::Film || attempt > DRAWS / 2) {
            nearby = Some(pick.name);
        }
        if source == Source::Film && nearby.is_some() {
            break;
        }
    }
    nearby
}

fn known_theme(rule: SituationRule, renown: u8, seed: u64) -> Option<String> {
    let fame = [0, 4, 5, 6][usize::from(renown)];
    let mut nearby = None;
    for attempt in 0..DRAWS {
        let Some((title, song)) = reference::sample_anime_song(draw(seed, attempt)) else {
            continue;
        };
        // Other versions of a song hardly ever have an upload of their own.
        let version = title.split(' ').any(|word| {
            matches!(
                word,
                "Ver" | "Version" | "Mix" | "Remix" | "Edit" | "Medley"
            )
        });
        if song.insert || version || song.fame < fame {
            continue;
        }
        let credit = song.performers().next().unwrap_or_default();
        // One name finds a duet. The complete credit and the show ask for too much.
        let performer = song
            .performers()
            .skip(1)
            .find(|name| credit.starts_with(name) && credit.len() > name.len())
            .unwrap_or(credit);
        let query = format!("{performer} {title} {}", song.show);
        let mood = reference::title(Source::Anime, &reference::key(song.show))
            .map_or(Mood::Any, |show| show.mood);
        if suits(mood, rule) {
            return Some(query);
        }
        nearby.get_or_insert(query);
        if attempt > DRAWS / 4 {
            break;
        }
    }
    nearby
}

fn known_performer(
    category: MusicCategory,
    rule: SituationRule,
    voices: &Voices,
    renown: u8,
    seed: u64,
) -> Option<(&'static str, Artist)> {
    let mut nearby = None;
    let mut lesser = None;
    for attempt in 0..DRAWS * 2 {
        let Some((name, artist)) = reference::sample_artist(draw(seed, attempt)) else {
            continue;
        };
        // Labels are listed to credit their channels. Their names find studio tours.
        let label = name.ends_with(" records") || name.ends_with(" recordings");
        // A small act counts for its main style, and a name like an ordinary phrase finds others.
        let distinct = !artist.ordinary && !artist.phrase;
        let fits = artist.standing == 3 || (artist.main == Some(category) && distinct);
        if !artist.categories.contains(category)
            || !fits
            || label
            || !voices.suit(artist.language, renown)
        {
            continue;
        }
        if artist.standing < renown {
            // A language with few listed performers still gets a search.
            lesser.get_or_insert((name, artist));
            continue;
        }
        if artist.energy == rule.energy {
            return Some((name, artist));
        }
        if nearby.is_none() {
            nearby = Some((name, artist));
        } else if attempt > DRAWS {
            break;
        }
    }
    nearby.or(lesser)
}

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
    use crate::{
        music_evidence,
        song_language::{LanguageMode, LanguagePreferences},
    };

    const ANY: SituationRule = SituationRule {
        energy: 1,
        mood: Mood::Any,
    };

    fn english(choice: &LanguagePreferences) -> Voices<'_> {
        Voices {
            choice,
            familiar: [Language::English].into(),
        }
    }

    #[test]
    fn every_category_searches_for_a_real_name_in_every_mood() {
        let language = LanguagePreferences::default();
        for category in MusicCategory::ALL {
            for energy in 0..=2 {
                for mood in [Mood::Any, Mood::Tense, Mood::Epic, Mood::Somber] {
                    let rule = SituationRule { energy, mood };
                    for round in 0..4 {
                        let query = known_music_query(
                            category,
                            rule,
                            None,
                            &english(&language),
                            round,
                            40 + round as u64,
                        );
                        if category == MusicCategory::Other {
                            assert!(query.is_none());
                            continue;
                        }
                        let query = query.unwrap();
                        assert!(query.len() <= 160 && query.trim().len() > 2, "{query}");
                    }
                }
            }
        }
    }

    #[test]
    fn searches_change_every_round_and_reach_less_known_works() {
        let language = LanguagePreferences::default();
        for category in [
            MusicCategory::GameSoundtracks,
            MusicCategory::Anime,
            MusicCategory::RockMetal,
        ] {
            let queries: std::collections::BTreeSet<_> = (0..60)
                .filter_map(|round| {
                    let seed = round as u64 * 977;
                    known_music_query(category, ANY, None, &english(&language), round, seed)
                })
                .collect();
            assert!(queries.len() >= 58, "{category:?} {}", queries.len());
        }
        let little_known = (0..80)
            .filter_map(|seed| known_title(Source::Game, ANY, 0, seed))
            .filter(|name| {
                reference::title(Source::Game, &reference::key(name))
                    .is_some_and(|title| title.popularity == 0)
            })
            .count();
        assert!(little_known > 10, "{little_known}");
    }

    #[test]
    fn searches_leave_out_labels_other_versions_and_unsuitable_names() {
        let language = LanguagePreferences::default();
        for category in MusicCategory::ALL {
            for round in 0..240 {
                let seed = round as u64 * 613;
                let voices = english(&language);
                let Some(query) = known_music_query(category, ANY, None, &voices, round, seed)
                else {
                    continue;
                };
                let words = reference::key(&query);
                assert!(
                    !words.split(' ').any(|word| matches!(
                        word,
                        "hentai"
                            | "porn"
                            | "sex"
                            | "nazi"
                            | "hitler"
                            | "fuck"
                            | "whore"
                            | "suicide"
                    )),
                    "{query}"
                );
                assert!(!words.contains(" records official"), "{query}");
            }
        }
        for seed in 0..200 {
            let query = known_theme(ANY, (seed % 4) as u8, seed).unwrap();
            assert!(
                !query.contains(" Ver ") && !query.contains(" Remix "),
                "{query}"
            );
        }
    }

    #[test]
    fn performers_follow_the_language_choice_and_the_category() {
        let mut language = LanguagePreferences {
            mode: LanguageMode::Except,
            languages: [Language::Hindi, Language::Punjabi].into(),
        };
        for seed in 0..60 {
            let voices = english(&language);
            let pick = known_performer(MusicCategory::Pop, ANY, &voices, 0, seed);
            let artist = pick.unwrap().1;
            assert!(artist.categories.contains(MusicCategory::Pop));
            assert!(!matches!(
                artist.language,
                Some(Language::Hindi | Language::Punjabi)
            ));
        }
        language.mode = LanguageMode::Only;
        language.languages = [Language::Korean].into();
        for seed in 0..20 {
            let renown = RENOWN[seed as usize % 4];
            let voices = english(&language);
            let pick = known_performer(MusicCategory::Pop, ANY, &voices, renown, seed);
            assert!(matches!(
                pick.unwrap().1.language,
                Some(Language::Korean) | None
            ));
        }
        // Without Japanese vocals, anime searches move to soundtracks.
        for round in 0..6 {
            let voices = english(&language);
            let query =
                known_music_query(MusicCategory::Anime, ANY, None, &voices, round, 9).unwrap();
            assert!(query.ends_with("anime original soundtrack"), "{query}");
        }
    }

    #[test]
    fn searches_stay_with_languages_the_listener_enjoys_and_still_reach_further() {
        let mut choice = LanguagePreferences::default();
        let spoken = |voices: &Voices, renown: u8| -> BTreeSet<Language> {
            (0..120)
                .filter_map(|seed| {
                    known_performer(MusicCategory::Pop, ANY, voices, renown, seed)?
                        .1
                        .language
                })
                .collect()
        };
        for renown in 1..=3 {
            assert_eq!(
                spoken(&english(&choice), renown),
                [Language::English].into(),
                "{renown}"
            );
        }
        assert!(spoken(&english(&choice), 0).len() > 5);

        // Liking a Korean song brings more of them.
        let mut voices = english(&choice);
        voices.familiar.insert(Language::Korean);
        assert_eq!(
            spoken(&voices, 3),
            [Language::English, Language::Korean].into()
        );

        // Somebody who leaves out English is not offered silence.
        choice.mode = LanguageMode::Except;
        choice.languages = [Language::English].into();
        let others = spoken(&english(&choice), 3);
        assert!(others.len() > 5 && !others.contains(&Language::English));
    }

    #[test]
    fn famous_names_that_are_also_words_are_searched_with_their_style() {
        let choice = LanguagePreferences::default();
        let voices = english(&choice);
        let mut words = 0;
        for seed in 0..400 {
            let (name, artist) =
                known_performer(MusicCategory::RockMetal, ANY, &voices, 3, seed).unwrap();
            if artist.ordinary {
                words += 1;
                let query =
                    known_music_query(MusicCategory::RockMetal, ANY, None, &voices, 0, seed);
                assert_eq!(query, Some(format!("{name} band official audio")));
            }
        }
        assert!(words > 20, "{words}");
        // A small act needs a name of its own and the right main style.
        for seed in 0..120 {
            let (name, artist) =
                known_performer(MusicCategory::Classical, ANY, &voices, 0, seed).unwrap();
            assert!(
                artist.standing == 3
                    || !artist.ordinary
                        && !artist.phrase
                        && artist.main == Some(MusicCategory::Classical),
                "{name}"
            );
        }
    }

    #[test]
    fn famous_and_little_known_names_take_turns() {
        let choice = LanguagePreferences::default();
        for round in 0..80 {
            let seed = round as u64 * 31;
            let renown = RENOWN[round % 4];
            let game = known_title(Source::Game, ANY, renown, seed).unwrap();
            let game = reference::title(Source::Game, &reference::key(&game)).unwrap();
            let voices = english(&choice);
            let band = known_performer(MusicCategory::RockMetal, ANY, &voices, renown, seed);
            let (_, band) = band.unwrap();
            if renown >= 2 {
                assert!(game.popularity >= renown);
            }
            assert!(band.standing >= renown);
        }
    }

    #[test]
    fn an_upload_that_answers_a_theme_search_is_recognized() {
        let mut recognized = 0;
        for seed in 0..60 {
            let Some((title, song)) = reference::sample_anime_song(draw(seed, 1)) else {
                continue;
            };
            let performer = song.performers().next().unwrap_or_default();
            let upload = Track {
                id: "yt:abcdefghijk".into(),
                title: format!("{} OP - {title} / {performer}", song.show),
                artist: "Uploader".into(),
                ..Track::default()
            };
            recognized += usize::from(
                music_evidence::read(&upload)
                    .categories
                    .contains(MusicCategory::Anime),
            );
        }
        assert!(recognized >= 54, "{recognized}");
    }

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
