//! Bardwidth v0.22.0 | Offline names of artists, anime, games and films.

use crate::{
    music_match::{Categories, MusicCategory},
    profile::Mood,
    song_language::Language,
};

const ARTISTS: &str = include_str!("../data/reference/artists.tsv");
const ANIME: &str = include_str!("../data/reference/anime.tsv");
const ANIME_SONGS: &str = include_str!("../data/reference/anime-songs.tsv");
const GAMES: &str = include_str!("../data/reference/games.tsv");
const FILMS: &str = include_str!("../data/reference/films.tsv");

// Base letters for U+00C0 to U+017F and U+1E00 to U+1EFF. An asterisk needs two letters
// and a question mark stays as written.
const LATIN: &[u8; 192] = b"aaaaaa*ceeeeiiiidnooooo ouuuuy**aaaaaa*ceeeeiiiidnooooo ouuuuy*y\
aaaaaaccccccccddddeeeeeeeeeegggggggghhhhiiiiiiiiii??jjkkkllllll?\
?llnnnnnn?nnoooooo**rrrrrrssssssssttttttuuuuuuuuuuuuwwyyyzzzzzzs";
const LATIN_ADDITIONAL: &[u8; 256] =
    b"aabbbbbbccddddddddddeeeeeeeeeeffgghhhhhhhhhhiiiikkkkkkllllllllmm\
mmmmnnnnnnnnoooooooopppprrrrrrrrssssssssssttttttttuuuuuuuuuuvvvv\
wwwwwwwwwwxxxxyyzzzzzzhtwy?s??*?aaaaaaaaaaaaaaaaaaaaaaaaeeeeeeee\
eeeeeeeeiiiioooooooooooooooooooooooouuuuuuuuuuuuuuyyyyyyyy??????";

/// Letters drawn as mathematical, circled or small capital symbols still spell ordinary words.
fn plain(character: char) -> char {
    #[rustfmt::skip]
    const LETTERLIKE: &[(char, char)] = &[
        ('ℬ', 'b'), ('ℰ', 'e'), ('ℱ', 'f'), ('ℋ', 'h'), ('ℐ', 'i'), ('ℒ', 'l'), ('ℳ', 'm'),
        ('ℛ', 'r'), ('ℯ', 'e'), ('ℊ', 'g'), ('ℴ', 'o'), ('ℭ', 'c'), ('ℌ', 'h'), ('ℑ', 'i'),
        ('ℜ', 'r'), ('ℨ', 'z'), ('ℂ', 'c'), ('ℍ', 'h'), ('ℕ', 'n'), ('ℙ', 'p'), ('ℚ', 'q'),
        ('ℝ', 'r'), ('ℤ', 'z'), ('ℎ', 'h'), ('ᴀ', 'a'), ('ʙ', 'b'), ('ᴄ', 'c'), ('ᴅ', 'd'),
        ('ᴇ', 'e'), ('ꜰ', 'f'), ('ɢ', 'g'), ('ʜ', 'h'), ('ɪ', 'i'), ('ᴊ', 'j'), ('ᴋ', 'k'),
        ('ʟ', 'l'), ('ᴍ', 'm'), ('ɴ', 'n'), ('ᴏ', 'o'), ('ᴘ', 'p'), ('ʀ', 'r'), ('ꜱ', 's'),
        ('ᴛ', 't'), ('ᴜ', 'u'), ('ᴠ', 'v'), ('ᴡ', 'w'), ('ʏ', 'y'), ('ᴢ', 'z'),
    ];
    if character.is_ascii() {
        return character;
    }
    let code = character as u32;
    let letter = |offset: u32| char::from(b'a' + (offset % 26) as u8);
    match character {
        '\u{ff01}'..='\u{ff5e}' => {
            char::from_u32(code - 0xfee0).expect("fullwidth forms map to ASCII")
        }
        '\u{1d400}'..='\u{1d6a3}' => letter(code - 0x1d400),
        '\u{1d7ce}'..='\u{1d7ff}' => char::from(b'0' + ((code - 0x1d7ce) % 10) as u8),
        '\u{24b6}'..='\u{24e9}' => letter(code - 0x24b6),
        '\u{1f130}'..='\u{1f149}' => letter(code - 0x1f130),
        '\u{1f150}'..='\u{1f169}' => letter(code - 0x1f150),
        '\u{1f170}'..='\u{1f189}' => letter(code - 0x1f170),
        // Raised capitals are almost always an HD mark.
        '\u{1d2c}'..='\u{1d6a}' => ' ',
        _ => LETTERLIKE
            .iter()
            .find(|(symbol, _)| *symbol == character)
            .map_or(character, |(_, letter)| *letter),
    }
}

/// Reduce a name to plain lowercase words. The table builder applies the same rules.
pub(crate) fn key(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut previous = None;
    let mut characters = text.chars().peekable();
    while let Some(original) = characters.next() {
        let before = previous.is_some_and(char::is_alphabetic);
        let after = characters.peek().is_some_and(|next| next.is_alphabetic());
        let character = plain(original);
        // Stage names such as A$AP Rocky, P!nk and THE IDOLM@STER use these as letters.
        let styled = match character {
            '$' if before || after || previous == Some('$') => Some('s'),
            '!' if before && after => Some('i'),
            '@' if before && after => Some('a'),
            '$' | '!' | '@' => Some(' '),
            _ => None,
        };
        previous = Some(original);
        if let Some(letter) = styled {
            push(&mut result, letter);
            continue;
        }
        for lower in character.to_lowercase() {
            match lower {
                '\'' | '’' | '‘' | '`' | '´' | 'ʼ' | '′' | '\u{300}'..='\u{36f}' => {}
                '&' => push_word(&mut result, "and"),
                '×' => push_word(&mut result, "x"),
                'ß' => result.push_str("ss"),
                'æ' => result.push_str("ae"),
                'œ' => result.push_str("oe"),
                'þ' => result.push_str("th"),
                'ơ' => result.push('o'),
                'ư' => result.push('u'),
                'ș' => result.push('s'),
                'ț' => result.push('t'),
                '\u{c0}'..='\u{17f}' => fold(&mut result, lower, LATIN[lower as usize - 0xc0]),
                '\u{1e00}'..='\u{1eff}' => {
                    fold(
                        &mut result,
                        lower,
                        LATIN_ADDITIONAL[lower as usize - 0x1e00],
                    );
                }
                _ => push(&mut result, lower),
            }
        }
    }
    result.truncate(result.trim_end().len());
    result
}

fn fold(result: &mut String, original: char, base: u8) {
    push(
        result,
        if matches!(base, b'?' | b'*') {
            original
        } else {
            base.into()
        },
    );
}

fn push(result: &mut String, character: char) {
    if character.is_alphanumeric() {
        result.push(character);
    } else if !result.is_empty() && !result.ends_with(' ') {
        result.push(' ');
    }
}

fn push_word(result: &mut String, word: &str) {
    push(result, ' ');
    result.push_str(word);
    result.push(' ');
}

pub(crate) fn is_cjk(character: char) -> bool {
    matches!(character, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '々' | '〆')
}

/// Find the first row at or after a name. Sorted rows need no index and no extra memory.
fn lower_bound(table: &str, name: &[u8]) -> usize {
    let bytes = table.as_bytes();
    let (mut low, mut high) = (0, bytes.len());
    while low < high {
        let middle = low + (high - low) / 2;
        let start = bytes[low..middle]
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(low, |index| low + index + 1);
        let end = bytes[middle..high]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(high, |index| middle + index + 1);
        let row = &bytes[start..end];
        let length = row.iter().position(|byte| *byte == b'\t');
        if &row[..length.unwrap_or(row.len() - 1)] < name {
            low = end;
        } else {
            high = start;
        }
    }
    low
}

fn rows<'a>(
    table: &'static str,
    name: &'a str,
) -> impl Iterator<Item = std::str::Split<'static, char>> + 'a {
    table[lower_bound(table, name.as_bytes())..]
        .lines()
        .map(|row| row.split('\t'))
        .take_while(move |fields| fields.clone().next() == Some(name))
        .map(|mut fields| {
            fields.next();
            fields
        })
}

/// Pick a row for discovery. Any seed is valid, so a caller can walk through the table.
fn sample(table: &'static str, seed: u64) -> Option<std::str::Split<'static, char>> {
    let start = (seed % table.len() as u64) as usize;
    let bytes = table.as_bytes();
    let row = bytes[start..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map(|index| start + index + 1)
        .filter(|start| *start < bytes.len())
        .unwrap_or(0);
    table[row..]
        .lines()
        .find(|row| !row.starts_with('#'))
        .map(|row| row.split('\t'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Artist {
    pub categories: Categories,
    /// The style this performer is best known for.
    pub main: Option<MusicCategory>,
    pub energy: u8,
    pub standing: u8,
    pub language: Option<Language>,
    /// An ordinary word such as Heart needs an exact place in a title to mean the band.
    pub ordinary: bool,
    /// Wasted Youth is made of ordinary words, so it is as likely to be a song title.
    pub phrase: bool,
}

impl Artist {
    fn parse(mut fields: std::str::Split<'static, char>) -> Option<Self> {
        let categories = fields.next()?;
        let details = fields.next()?;
        let ordinary = details.ends_with('~');
        let phrase = details.ends_with('-');
        let details = details.trim_end_matches(['~', '-']);
        let digit = |index: usize| details.as_bytes().get(index).map(|byte| byte - b'0');
        Some(Self {
            categories: categories.chars().filter_map(category).collect(),
            main: categories.chars().find_map(category),
            energy: digit(0)?.min(2),
            standing: digit(1)?.min(3),
            language: details.get(2..).and_then(Language::from_code),
            ordinary,
            phrase,
        })
    }
}

fn category(letter: char) -> Option<MusicCategory> {
    Some(match letter {
        'P' => MusicCategory::Pop,
        'R' => MusicCategory::Rap,
        'K' => MusicCategory::RockMetal,
        'E' => MusicCategory::Electronic,
        'A' => MusicCategory::AmbientLoFi,
        'C' => MusicCategory::Classical,
        'J' => MusicCategory::JazzBlues,
        'S' => MusicCategory::SoulRnb,
        'F' => MusicCategory::CountryFolk,
        'G' => MusicCategory::GameSoundtracks,
        'N' => MusicCategory::Anime,
        'M' => MusicCategory::FilmTv,
        'O' => MusicCategory::OtherSoundtracks,
        'W' => MusicCategory::Other,
        _ => return None,
    })
}

/// Names are listed the way most releases credit them. Uploads often add or drop "The".
pub(crate) fn artist(name: &str) -> Option<Artist> {
    if name.is_empty() {
        return None;
    }
    let find = |name: &str| rows(ARTISTS, name).next().and_then(Artist::parse);
    find(name)
        .or_else(|| match name.strip_prefix("the ") {
            Some(short) => find(short),
            None => find(&format!("the {name}")),
        })
        .or_else(|| {
            // Curtis Fuller Quintet and John Mayall and Friends are led by one listed performer.
            [
                " quintet",
                " quartet",
                " trio",
                " sextet",
                " octet",
                " orchestra",
                " band",
                " ensemble",
                " big band",
                " and his orchestra",
                " and friends",
                " project",
            ]
            .into_iter()
            .filter_map(|suffix| name.strip_suffix(suffix))
            .filter(|leader| leader.contains(' '))
            .find_map(find)
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Game,
    Anime,
    Film,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Title {
    /// Two is distinctive, one needs a soundtrack term beside it, zero is an ordinary phrase.
    pub strength: u8,
    pub popularity: u8,
    pub mood: Mood,
    /// A game with a known soundtrack, or an anime adapted from a game.
    pub marked: bool,
    display: Option<&'static str>,
}

impl Title {
    fn parse(mut fields: std::str::Split<'static, char>) -> Option<Self> {
        let flags = fields.next()?.as_bytes();
        Some(Self {
            strength: flags.first()? - b'0',
            popularity: flags.get(1)? - b'0',
            mood: match flags.get(2) {
                Some(b't') => Mood::Tense,
                Some(b'c') => Mood::Ambient,
                Some(b'i') => Mood::Energetic,
                Some(b'e') => Mood::Epic,
                Some(b's') => Mood::Somber,
                _ => Mood::Any,
            },
            marked: matches!(flags.get(3), Some(b'+' | b'g')),
            display: fields.next(),
        })
    }

    pub(crate) fn name(&self, key: &str) -> String {
        self.display.map_or_else(|| title_case(key), str::to_owned)
    }
}

fn title_case(key: &str) -> String {
    key.split(' ')
        .map(|word| {
            let mut characters = word.chars();
            characters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(characters).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn table(source: Source) -> &'static str {
    match source {
        Source::Game => GAMES,
        Source::Anime => ANIME,
        Source::Film => FILMS,
    }
}

/// The rows that begin with one word. Looking for longer names among them is quick.
#[derive(Clone, Copy)]
pub(crate) struct Names(&'static str);

impl Names {
    fn starting_with(table: &'static str, word: &str) -> Self {
        let table = &table[lower_bound(table, word.as_bytes())..];
        // Names hold letters, digits and spaces, so this sorts after every name with that word.
        let end = lower_bound(table, format!("{word}!").as_bytes());
        Self(&table[..end])
    }

    pub(crate) fn title(self, name: &str) -> Option<Title> {
        rows(self.0, name).next().and_then(Title::parse)
    }

    pub(crate) fn songs(self, name: &str) -> impl Iterator<Item = Song> + '_ {
        rows(self.0, name).filter_map(Song::parse)
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0.is_empty()
    }
}

pub(crate) fn titles_starting_with(source: Source, word: &str) -> Names {
    Names::starting_with(table(source), word)
}

pub(crate) fn anime_songs_starting_with(word: &str) -> Names {
    Names::starting_with(ANIME_SONGS, word)
}

pub(crate) fn title(source: Source, name: &str) -> Option<Title> {
    rows(table(source), name).next().and_then(Title::parse)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Song {
    performers: &'static str,
    pub show: &'static str,
    pub fame: u8,
    /// Played inside an episode instead of opening or closing it.
    pub insert: bool,
    pub opening: bool,
}

impl Song {
    fn parse(mut fields: std::str::Split<'static, char>) -> Option<Self> {
        let performers = fields.next()?;
        let show = fields.next()?;
        let details = fields.next()?.as_bytes();
        Some(Self {
            performers,
            show,
            fame: details.get(1)? - b'0',
            insert: details[0] == b'i',
            opening: details[0] == b'o',
        })
    }

    pub(crate) fn performers(&self) -> impl Iterator<Item = &'static str> {
        self.performers.split('/').filter(|name| !name.is_empty())
    }
}

/// Different shows and performers can share one song title.
#[cfg(test)]
pub(crate) fn anime_songs(name: &str) -> impl Iterator<Item = Song> + '_ {
    rows(ANIME_SONGS, name).filter_map(Song::parse)
}

/// Words in names the app recognizes but never looks for unasked.
#[rustfmt::skip]
const UNSOLICITED: &[&str] = &[
    "anal", "anorexia", "auschwitz", "bitch", "bitches", "cock", "cocks", "cunt", "cunts", "fuck",
    "fucked", "fuckin", "fucking", "genocide", "hitler", "holocaust", "molesters", "nazi", "nazis",
    "nigger", "nipple", "nipples", "nude", "orgies", "orgy", "porn", "porno", "pornography",
    "prostitute", "prostitutes", "pussy", "rape", "rapeman", "sex", "sexy", "slut", "sluts",
    "suicide", "tits", "whore", "whores",
];

fn welcome(name: &str) -> bool {
    !name.split(' ').any(|word| UNSOLICITED.contains(&word))
}

pub(crate) struct Pick {
    pub key: &'static str,
    pub name: String,
    pub mood: Mood,
    pub popularity: u8,
    pub marked: bool,
}

pub(crate) fn sample_title(source: Source, seed: u64) -> Option<Pick> {
    let mut fields = sample(table(source), seed)?;
    let key = fields.next().filter(|name| welcome(name))?;
    let title = Title::parse(fields)?;
    Some(Pick {
        key,
        name: title.name(key),
        mood: title.mood,
        popularity: title.popularity,
        marked: title.marked,
    })
}

pub(crate) fn sample_anime_song(seed: u64) -> Option<(String, Song)> {
    let mut fields = sample(ANIME_SONGS, seed)?;
    let title = title_case(fields.next().filter(|name| welcome(name))?);
    Song::parse(fields)
        .filter(|song| welcome(&key(song.show)))
        .map(|song| (title, song))
}

pub(crate) fn sample_artist(seed: u64) -> Option<(&'static str, Artist)> {
    let mut fields = sample(ARTISTS, seed)?;
    let name = fields.next().filter(|name| welcome(name))?;
    Artist::parse(fields).map(|artist| (name, artist))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fold_the_same_way_as_the_table_builder() {
        for (name, expected) in [
            ("A$AP Rocky", "asap rocky"),
            ("$uicideboy$", "suicideboys"),
            ("Joey Bada$$", "joey badass"),
            ("win $500 now", "win 500 now"),
            ("P!nk", "pink"),
            ("Panic! At The Disco", "panic at the disco"),
            ("THE IDOLM@STER", "the idolmaster"),
            ("Yu-Gi-Oh! 5D's", "yu gi oh 5ds"),
            ("Pokémon™: Let's Go", "pokemon lets go"),
            ("Ｄｒ．ＳＴＯＮＥ", "dr stone"),
            ("TVアニメ「鬼滅の刃」", "tvアニメ 鬼滅の刃"),
            ("Beyoncé & JAY-Z", "beyonce and jay z"),
            ("Hunter×Hunter", "hunter x hunter"),
            ("Ólafur Arnalds", "olafur arnalds"),
            ("Sơn Tùng M-TP", "son tung m tp"),
            ("Straße Ærø Þór", "strasse aero thor"),
            ("AC/DC", "ac dc"),
            ("𝐆𝐎𝐉𝐎 𝑺𝒐𝒏𝒈", "gojo song"),
            ("ℋ𝒶𝓁𝑜 ᴛʜᴇᴍᴇ 𝟐𝟎𝟐𝟔", "halo theme 2026"),
            ("Ⓞⓢⓣ 🅐🅜🅥", "ost amv"),
            ("Unravel ᴴᴰ", "unravel"),
            ("  ", ""),
        ] {
            assert_eq!(key(name), expected, "{name}");
        }
    }

    #[test]
    fn every_row_is_sorted_valid_and_reachable() {
        for table in [ARTISTS, ANIME, ANIME_SONGS, GAMES, FILMS] {
            let mut previous = "";
            for row in table.lines().filter(|row| !row.starts_with('#')) {
                assert!(previous < row, "{previous} / {row}");
                let name = row.split('\t').next().unwrap();
                assert_eq!(key(name), name);
                previous = row;
            }
        }
        for (table, minimum) in [(ANIME, 70_000), (GAMES, 240_000), (FILMS, 20_000)] {
            let mut count = 0;
            for row in table.lines().filter(|row| !row.starts_with('#')) {
                let mut fields = row.split('\t');
                let name = fields.next().unwrap();
                let title = Title::parse(fields).expect(row);
                assert!(title.strength <= 2 && title.popularity <= 3, "{row}");
                assert!(!title.name(name).is_empty());
                count += 1;
                if count % 97 == 0 {
                    assert!(rows(table, name).next().is_some(), "{name}");
                }
            }
            assert!(count >= minimum, "{count}");
        }
        for row in ARTISTS.lines().filter(|row| !row.starts_with('#')) {
            let mut fields = row.split('\t');
            let name = fields.next().unwrap();
            let artist = Artist::parse(fields).expect(row);
            assert_ne!(artist.categories, Categories::default(), "{name}");
        }
        for row in ANIME_SONGS.lines().filter(|row| !row.starts_with('#')) {
            let mut fields = row.split('\t');
            fields.next();
            let song = Song::parse(fields).expect(row);
            assert!(song.performers().next().is_some() && !song.show.is_empty());
        }
    }

    #[test]
    fn lookups_cover_ends_gaps_and_alternative_names() {
        assert!(title(Source::Game, "").is_none());
        assert!(title(Source::Game, "zzzzzzzzzzzz").is_none());
        assert_eq!(
            title(Source::Game, "hollow knight silksong")
                .unwrap()
                .name("hollow knight silksong"),
            "Hollow Knight: Silksong"
        );
        assert_eq!(
            title(Source::Anime, "shingeki no kyojin").unwrap().name(""),
            "Attack on Titan"
        );
        assert_eq!(
            title(Source::Anime, "鬼滅の刃").unwrap().name(""),
            "Demon Slayer"
        );
        assert!(anime_songs("gurenge").any(|song| {
            song.show == "Demon Slayer" && song.performers().any(|name| name == "lisa")
        }));
        assert!(anime_songs("idol").count() > 1);
        assert_eq!(artist("beatles"), artist("the beatles"));
        assert_eq!(artist("the queen"), artist("queen"));
        assert!(artist("queen").unwrap().ordinary);
        assert!(!artist("hans zimmer").unwrap().ordinary);
        assert!(artist("wasted youth").unwrap().phrase);
        assert!(!artist("june christy").unwrap().phrase);
        assert_eq!(
            artist("いきものがかり").map(|artist| artist.categories),
            artist("ikimono gakari").map(|artist| artist.categories)
        );
        assert!(artist("not a real performer name").is_none());
        for name in ["skrewdriver", "landser", "prussian blue"] {
            assert!(artist(name).is_none(), "{name}");
        }
        for name in ["visualizer", "in", "remix"] {
            assert!(title(Source::Game, name).is_none_or(|title| title.strength == 0));
        }
    }

    #[test]
    fn any_seed_selects_a_real_row() {
        for seed in [0, 1, 99, 4_096, 700_001, u64::MAX - 1, u64::MAX] {
            assert!(sample_artist(seed).is_some());
            assert!(sample_anime_song(seed).is_some());
            for source in [Source::Game, Source::Anime, Source::Film] {
                assert!(!sample_title(source, seed).unwrap().name.is_empty());
            }
        }
    }
}
