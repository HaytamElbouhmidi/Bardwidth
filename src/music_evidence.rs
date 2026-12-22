//! Bardwidth v0.22.0 | What an upload proves about its own music.
//!
//! Anyone can put a genre, a game or an anime picture on a YouTube video. A category therefore
//! needs a known performer, a known work with a soundtrack term, or a formal credit. Words that
//! describe an edit, a rap about a series or a video that is not a song cancel that evidence.

use crate::{
    import::Track,
    music_match::{Categories, MusicCategory, genre_categories},
    music_reference::{self as reference, Artist, Source, is_cjk, key},
    profile::Mood,
    song_language::{self, Language},
};

/// Longest title that can appear inside an upload name.
const MAX_NAME_WORDS: usize = 14;
const MAX_DESCRIPTION: usize = 700;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Version {
    /// Phonk edits, AMVs, type beats and videos that are not songs.
    FanEdits,
    /// Nightcore, slowed, sped up and other altered playback.
    Altered,
    Covers,
    Remixes,
    Live,
}

impl Version {
    pub const ALL: [Self; 5] = [
        Self::FanEdits,
        Self::Altered,
        Self::Covers,
        Self::Remixes,
        Self::Live,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FanEdits => "Fan edits and non-music videos",
            Self::Altered => "Nightcore, slowed and sped up",
            Self::Covers => "Covers",
            Self::Remixes => "Remixes",
            Self::Live => "Live performances",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Self::FanEdits => "Phonk edits, AMVs, type beats, reactions and gameplay clips.",
            Self::Altered => "Versions with changed speed, pitch or bass.",
            Self::Covers => "Other performers, tutorials and karaoke tracks.",
            Self::Remixes => "Remixes, bootlegs and mashups.",
            Self::Live => "Concert and session recordings.",
        }
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Versions(u8);

impl Versions {
    pub(crate) fn contains(self, version: Version) -> bool {
        self.0 & version.bit() != 0
    }

    fn insert(&mut self, version: Version) {
        self.0 |= version.bit();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Origin {
    pub category: MusicCategory,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Evidence {
    pub categories: Categories,
    pub origin: Option<Origin>,
    pub versions: Versions,
    pub language: Option<Language>,
    pub energy: Option<u8>,
    pub mood: Mood,
    /// A known title without a soundtrack term. The video's own details should confirm it.
    pub tentative: bool,
    /// The uploader is a known performer, composer, label or an official artist channel.
    pub official: bool,
}

// ---------------------------------------------------------------------------- text

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    start: usize,
    end: usize,
}

impl Span {
    fn overlaps(self, other: Self) -> bool {
        self.start < other.end && other.start < self.end
    }

    fn contains(self, other: Self) -> bool {
        self.start <= other.start && other.end <= self.end
    }

    fn len(self) -> usize {
        self.end - self.start
    }
}

struct Segment {
    span: Span,
    /// Performers separated inside one part of the title.
    names: Vec<String>,
    bracketed: bool,
}

/// A title split at the punctuation uploaders use between performers, works and notes.
struct Text {
    key: String,
    /// Byte range of every word in the key.
    words: Vec<(usize, usize)>,
    segments: Vec<Segment>,
}

impl Text {
    fn parse(raw: &str) -> Self {
        let mut text = Self {
            key: String::with_capacity(raw.len()),
            words: Vec::new(),
            segments: Vec::new(),
        };
        let mut piece = String::new();
        let mut depth = 0_usize;
        let mut quoted = false;
        let characters: Vec<char> = raw.chars().collect();
        for (index, &character) in characters.iter().enumerate() {
            let space = |offset: Option<usize>| {
                offset
                    .and_then(|index| characters.get(index))
                    .is_none_or(|next| next.is_whitespace())
            };
            match character {
                '(' | '[' | '{' | '（' | '［' | '【' | '「' | '『' | '〈' | '《' | '〔' | '“'
                | '«' => {
                    text.finish(&mut piece, depth > 0);
                    depth += 1;
                }
                ')' | ']' | '}' | '）' | '］' | '】' | '」' | '』' | '〉' | '》' | '〕' | '”'
                | '»' => {
                    text.finish(&mut piece, depth > 0);
                    depth = depth.saturating_sub(1);
                }
                '"' => {
                    text.finish(&mut piece, quoted || depth > 0);
                    quoted = !quoted;
                }
                '|' | '│' | '｜' | '¦' | '•' | '★' | '☆' | '♪' | '♫' | '♬' | '~' | '〜' | '～'
                | '／' | '►' | '▶' | '#' | '\n' | '⚔' | '✦' | '♡' | '❤' => {
                    text.finish(&mut piece, depth > 0);
                }
                '-' | '–' | '—' | '―' | '/' | ':' | '：'
                    if space(index.checked_sub(1)) || space(Some(index + 1)) =>
                {
                    text.finish(&mut piece, depth > 0);
                }
                _ => piece.push(character),
            }
        }
        text.finish(&mut piece, depth > 0);
        text
    }

    fn finish(&mut self, piece: &mut String, bracketed: bool) {
        let raw = std::mem::take(piece);
        let words = key(&raw);
        if words.is_empty() {
            return;
        }
        let start = self.words.len();
        for word in words.split(' ') {
            if !self.key.is_empty() {
                self.key.push(' ');
            }
            let from = self.key.len();
            self.key.push_str(word);
            self.words.push((from, self.key.len()));
        }
        self.segments.push(Segment {
            span: Span {
                start,
                end: self.words.len(),
            },
            names: performers(&raw),
            bracketed,
        });
    }

    fn slice(&self, span: Span) -> &str {
        if span.start >= span.end || span.end > self.words.len() {
            return "";
        }
        &self.key[self.words[span.start].0..self.words[span.end - 1].1]
    }

    fn word(&self, index: usize) -> &str {
        self.slice(Span {
            start: index,
            end: index + 1,
        })
    }

    /// Every place where one of the phrases appears as whole words.
    fn find<'a>(&'a self, phrases: &'a [&'a str]) -> impl Iterator<Item = Span> + 'a {
        (0..self.words.len()).flat_map(move |start| {
            phrases.iter().filter_map(move |phrase| {
                let size = phrase.split(' ').count();
                let span = Span {
                    start,
                    end: start + size,
                };
                (span.end <= self.words.len() && self.slice(span) == *phrase).then_some(span)
            })
        })
    }

    fn mentions(&self, phrases: &[&str], hidden: &[Span]) -> bool {
        self.find(phrases)
            .any(|span| !hidden.iter().any(|part| part.overlaps(span)))
    }

    fn segment(&self, span: Span) -> Option<&Segment> {
        self.segments
            .iter()
            .find(|segment| segment.span.contains(span))
    }

    /// Whether a word only describes a release, such as "original" or "vol 2".
    fn describes(&self, index: usize, cues: &Cues) -> bool {
        let word = self.word(index);
        let span = Span {
            start: index,
            end: index + 1,
        };
        FILLERS.contains(&word)
            || word.bytes().all(|byte| byte.is_ascii_digit())
            || [
                &cues.soundtrack,
                &cues.theme,
                &cues.anime,
                &cues.game,
                &cues.film,
            ]
            .into_iter()
            .any(|cues| cues.iter().any(|cue| cue.contains(span)))
    }

    fn whole_segment(&self, span: Span) -> bool {
        self.segments.iter().any(|segment| segment.span == span)
    }
}

/// Read the performers from one part of a title, such as "LiSA feat. Aimer".
fn performers(raw: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut add = |name: &str| {
        let name = key(name);
        if !name.is_empty() && name.len() <= 80 && !names.contains(&name) {
            names.push(name);
        }
    };
    add(raw);
    let lower = raw.to_lowercase();
    // Lowercase text can change length in a few scripts, so only split when offsets agree.
    if lower.len() == raw.len() {
        if let Some(index) = lower.rfind(" by ") {
            add(&raw[index + 4..]);
        }
        let mut cuts = vec![0];
        for separator in [
            " feat. ",
            " feat ",
            " ft. ",
            " ft ",
            " featuring ",
            " with ",
            " x ",
            " vs. ",
            " vs ",
            " and ",
            " & ",
            ", ",
            "、",
            " × ",
            " + ",
        ] {
            for (index, found) in lower.match_indices(separator) {
                cuts.push(index);
                cuts.push(index + found.len());
            }
        }
        if cuts.len() > 1 {
            cuts.push(raw.len());
            cuts.sort_unstable();
            for part in cuts.windows(2) {
                if raw.is_char_boundary(part[0]) && raw.is_char_boundary(part[1]) {
                    add(&raw[part[0]..part[1]]);
                }
            }
        }
    }
    names.truncate(8);
    names
}

// ---------------------------------------------------------------------------- terms

#[rustfmt::skip]
const SOUNDTRACK: &[&str] = &[
    "soundtrack", "soundtracks", "ost", "osts", "o s t", "bgm", "original score", "score suite",
    "gamerip", "game rip", "vgm", "サウンドトラック", "オリジナルサウンドトラック", "サントラ", "オリジナル サウンドトラック", "原声",
    "原声带", "原聲帶", "banda sonora", "bande originale", "trilha sonora", "colonna sonora",
];
#[rustfmt::skip]
const THEME: &[&str] = &[
    "theme", "themes", "theme song", "main theme", "title theme", "main title", "main menu",
    "title screen", "menu", "opening", "openings", "ending", "endings", "intro", "outro",
    "insert song", "insert", "credits", "end credits", "credits song", "music", "boss", "battle",
    "boss theme", "battle theme", "lobby", "login screen", "launch trailer music", "score", "主題歌",
    "オープニング", "エンディング", "オープニングテーマ", "エンディングテーマ", "挿入歌", "劇中歌", "テーマソング", "テーマ", "主题曲", "片头曲",
    "片尾曲", "插曲", "오프닝", "엔딩", "tema", "tema principal", "generique",
];
/// Terms that only describe a song placed in a show.
#[rustfmt::skip]
const EPISODE_THEME: &[&str] = &[
    "opening", "openings", "ending", "endings", "insert song", "insert", "主題歌", "オープニング",
    "エンディング", "オープニングテーマ", "エンディングテーマ", "挿入歌", "劇中歌", "片头曲", "片尾曲", "插曲", "오프닝", "엔딩", "tv size",
    "tv ver", "tv version", "ノンクレジット", "creditless", "ncop", "nced",
];
#[rustfmt::skip]
const ANIME_WORDS: &[&str] = &[
    "anime", "tvアニメ", "アニメ", "tv anime", "anime series", "anime movie", "劇場版", "動漫", "动漫", "动画",
    "애니", "anisong", "アニソン",
];
#[rustfmt::skip]
const GAME_WORDS: &[&str] = &[
    "game", "games", "video game", "videogame", "video games", "original game", "ゲーム", "遊戲", "游戏",
    "게임", "snes", "nes", "n64", "nintendo", "nintendo 64", "gba", "gbc", "game boy", "gamecube",
    "wii", "famicom", "super famicom", "fc", "sfc", "ps1", "ps2", "ps3", "ps4", "ps5", "psx",
    "psp", "ps vita", "playstation", "xbox", "sega", "mega drive", "genesis", "dreamcast",
    "saturn", "arcade", "pc 98", "amiga", "c64", "msx", "neo geo", "vn", "visual novel", "mmorpg",
    "jrpg", "rpg",
];
#[rustfmt::skip]
const FILM_WORDS: &[&str] = &[
    "film", "movie", "motion picture", "original motion picture", "tv series", "series",
    "television", "netflix", "hbo", "disney", "pixar", "marvel", "drama", "kdrama", "k drama",
];
/// Words that can sit between a work and its soundtrack term.
#[rustfmt::skip]
const FILLERS: &[&str] = &[
    "original", "official", "game", "video", "anime", "tv", "the", "full", "complete", "volume",
    "vol", "part", "season", "movie", "film", "series", "motion", "picture", "deluxe", "edition",
    "animation", "final", "cour", "s1", "s2", "s3", "s4", "s5", "1st", "2nd", "3rd", "4th", "of",
    "from", "song", "songs", "main", "title", "sound", "in", "for", "and", "all", "new", "best",
    "netflix", "hbo", "disney", "music", "remastered", "classic", "size",
];

#[rustfmt::skip]
const FORMAL_ANIME: &[&str] = &[
    "anime series original soundtrack", "original anime soundtrack", "anime original soundtrack",
    "original soundtrack anime", "anime ost", "anime theme song", "tvアニメ", "tv アニメ", "tvアニメーション",
    "劇場アニメ", "アニメ主題歌",
];
#[rustfmt::skip]
const FORMAL_GAME: &[&str] = &[
    "original game soundtrack", "original video game soundtrack", "video game soundtrack",
    "video game music", "game soundtrack", "game ost", "game music", "game original soundtrack",
    "videogame soundtrack", "videogame music", "video game ost", "video game score", "game score",
    "original game score", "original game music", "game theme", "game bgm", "vgm", "ゲームサウンドトラック",
    "ゲーム音楽", "ゲームミュージック",
];
#[rustfmt::skip]
const FORMAL_FILM: &[&str] = &[
    "original motion picture soundtrack", "motion picture soundtrack", "motion picture score",
    "original motion picture score", "original film soundtrack", "original film score",
    "original movie soundtrack", "film soundtrack", "movie soundtrack", "film score",
    "movie score", "from the motion picture", "music from the motion picture", "motion picture",
    "tv soundtrack", "television soundtrack", "television score", "series soundtrack",
    "tv series soundtrack", "original series soundtrack", "original television soundtrack",
    "from the series", "from the netflix series", "music from the netflix series",
    "music from the hbo series", "soundtrack from the netflix series", "netflix original series",
    "drama ost", "kdrama ost", "korean drama ost",
];

#[rustfmt::skip]
const FAN_EDIT: &[&str] = &[
    "amv", "amvs", "gmv", "mmv", "mep", "anime edit", "anime edits", "animeedit", "animeedits",
    "edit audio", "edit audios", "audio edit", "audio edits", "edit music", "edit song",
    "edits audio", "badass edit", "hard edit", "manga edit", "game edit", "capcut", "type beat",
    "type beats", "free beat", "beat instrumental", "typebeat", "montagem", "mtg", "automotivo",
    "beat switch", "earrape", "ear rape", "vine", "ringtone", "whatsapp status", "status video",
    "sigma", "gym motivation", "workout motivation", "villain arc", "aura farming", "parody",
    "ai generated", "suno", "udio", "ai song", "ai music", "unofficial lyrics", "fan made song",
    "fan song", "fansong", "diss track", "nerdcore", "cypher", "rap battle", "epic rap",
];
#[rustfmt::skip]
const PHONK: &[&str] = &[
    "phonk", "phonks", "phonkmusic", "driftphonk", "drift phonk", "brazilian phonk",
    "phonk music", "funk brasileiro", "slowed phonk", "gym phonk", "aggressive phonk",
    "phonk edit",
];
#[rustfmt::skip]
const RAP: &[&str] = &[
    "rap", "raps", "rapping", "rapper", "anime rap", "drill", "drill remix", "trap remix",
    "freestyle", "rap song", "geek music", "hip hop remix",
];
#[rustfmt::skip]
const NOT_A_SONG: &[&str] = &[
    "reaction", "reactions", "reacts", "reacting", "gameplay", "walkthrough", "playthrough",
    "lets play", "longplay", "speedrun", "no damage", "all bosses", "boss fights", "all endings",
    "ending explained", "explained", "funny moments", "best moments", "compilation", "top 5",
    "top 10", "top 15", "top 20", "top 30", "top 50", "top 100", "tier list", "how to",
    "tutorial", "behind the scenes", "making of", "unboxing", "full movie", "full episode",
    "cutscene", "cutscenes", "all cutscenes", "fight scene", "death scene", "best scenes",
    "all scenes", "official trailer", "official teaser", "blind test", "guess the", "asmr",
    "animatic", "short film", "stream highlights", "evolution of", "patch notes", "speedpaint",
    "livestream", "live stream", "openings mix", "endings mix", "all openings",
    "openings and endings", "best openings", "best endings", "best anime openings", "nonstop",
    "jukebox", "megamix", "greatest hits", "full album", "playlist", "1 hour", "2 hours",
    "3 hours", "10 hours", "1 hora", "1hour", "video essay", "lore explained",
];
/// Ordinary words that are also song titles. They only count when nobody known performs it.
#[rustfmt::skip]
const PROBABLY_NOT_A_SONG: &[&str] = &[
    "react", "theory", "theories", "analysis", "lore", "review", "recap", "summary", "funny",
    "moments", "memes", "meme", "ranked", "ranking", "guide", "tips", "tricks", "news",
    "interview", "podcast", "episode", "trailer", "teaser", "clips", "vlog", "prank", "challenge",
    "quiz", "trivia", "highlights", "montage", "comparison", "facts", "documentary", "audiobook",
    "mod", "mods", "update", "showcase", "drawing", "cosplay", "figure",
];
/// A trailer or a scene is still music when the title says so.
#[rustfmt::skip]
const SONG_CONTEXT: &[&str] = &[
    "trailer music", "trailer song", "trailer theme", "trailer ost", "teaser music",
    "scene music", "scene ost", "cutscene music", "update music", "challenge music",
    "boss fight music", "highlight medley", "montage music", "music video",
];
#[rustfmt::skip]
const ALTERED: &[&str] = &[
    "nightcore", "night core", "daycore", "anti nightcore", "slowed", "slowed reverb",
    "slowed and reverb", "super slowed", "ultra slowed", "sped up", "speed up", "spedup",
    "sped up version", "speed up version", "reverb", "8d", "8d audio", "16d", "bass boosted",
    "bassboosted", "bass boost", "432hz", "432 hz", "pitched", "pitch shifted", "chipmunk",
    "from another room", "muffled", "reversed", "backwards", "slow version", "fast version",
];
#[rustfmt::skip]
const COVER: &[&str] = &[
    "cover", "covers", "covered", "covered by", "cover by", "coverversion", "tribute", "karaoke",
    "piano tutorial", "synthesia", "guitar tab", "guitar tabs", "tabs", "guitar lesson", "lesson",
    "fandub", "歌ってみた", "弾いてみた", "叩いてみた", "演奏してみた", "踊ってみた", "カバー", "翻唱", "커버", "кавер",
    "music box", "kalimba", "otamatone", "ocarina", "recorder cover", "8 bit", "8bit", "16 bit",
    "chiptune", "epic version", "orchestral version", "piano version", "guitar version",
    "violin version", "metal version", "jazz version", "lofi version", "acoustic version",
    "a cappella", "acapella", "instrumental cover", "minus one", "ai cover", "off vocal",
    "sheet music", "midi",
];
#[rustfmt::skip]
const REMIX: &[&str] = &[
    "remix", "remixes", "remixed", "rmx", "bootleg", "mashup", "mash up", "flip", "vip mix",
    "rework", "remake", "lofi remix", "edm remix", "dubstep remix", "hardstyle",
    "club mix", "extended mix", "dj mix", "megamix",
];
#[rustfmt::skip]
const LIVE: &[&str] = &[
    "live at", "live in", "live from", "live on", "live performance", "live session",
    "live video", "live version", "live ver", "in concert", "concert", "unplugged", "live tour",
    "world tour", "ライブ", "ライブ映像", "live clip", "ao vivo", "en vivo", "en directo", "dal vivo",
    "first take", "the first take", "tiny desk", "tiny desk concert",
];
/// An edit made by a record label is still the original performer.
#[rustfmt::skip]
const LABEL_EDITS: &[&str] = &[
    "radio edit", "single edit", "video edit", "extended edit", "original edit", "album edit",
    "clean edit", "short edit", "vocal edit", "club edit", "7 edit", "movie edit", "tv edit",
];
// ------------------------------------------------------------------------- evidence

#[derive(Clone, Debug)]
struct Match {
    source: Source,
    span: Span,
    strength: u8,
    popularity: u8,
    mood: Mood,
    marked: bool,
    name: String,
}

struct Cues {
    soundtrack: Vec<Span>,
    theme: Vec<Span>,
    episode: Vec<Span>,
    anime: Vec<Span>,
    game: Vec<Span>,
    film: Vec<Span>,
}

impl Cues {
    fn read(text: &Text) -> Self {
        let mut episode: Vec<_> = text.find(EPISODE_THEME).collect();
        for index in 0..text.words.len() {
            let word = text.word(index);
            // OP and ED numbers are the usual short form. Ed alone is often a person.
            let short = word
                .strip_prefix("op")
                .or_else(|| word.strip_prefix("ed"))
                .is_some_and(|rest| {
                    rest.len() <= 2 && rest.bytes().all(|byte| byte.is_ascii_digit())
                });
            let named =
                word == "ed" && index + 1 < text.words.len() && text.word(index + 1) == "sheeran";
            let compact = word.chars().any(is_cjk)
                && [
                    "オープニング",
                    "エンディング",
                    "主題歌",
                    "挿入歌",
                    "劇中歌",
                    "片头曲",
                    "片尾曲",
                ]
                .iter()
                .any(|term| word.contains(term));
            if (short && !named) || compact {
                episode.push(Span {
                    start: index,
                    end: index + 1,
                });
            }
        }
        let mut soundtrack: Vec<_> = text.find(SOUNDTRACK).collect();
        let mut anime: Vec<_> = text.find(ANIME_WORDS).collect();
        let mut game: Vec<_> = text.find(GAME_WORDS).collect();
        for index in 0..text.words.len() {
            let word = text.word(index);
            let span = Span {
                start: index,
                end: index + 1,
            };
            if word.chars().any(is_cjk) {
                if word.contains("サウンドトラック") || word.contains("サントラ") {
                    soundtrack.push(span);
                }
                if word.contains("アニメ") {
                    anime.push(span);
                }
                if word.contains("ゲーム") {
                    game.push(span);
                }
            }
        }
        // "Official music video" describes the upload, not where the song comes from.
        let notes: Vec<_> = text
            .find(&[
                "official music",
                "music video",
                "music by",
                "music company",
                "music clip",
            ])
            .collect();
        Self {
            soundtrack,
            theme: text
                .find(THEME)
                .filter(|span| !notes.iter().any(|note| note.overlaps(*span)))
                .chain(episode.iter().copied())
                .collect(),
            episode,
            anime,
            game,
            film: text.find(FILM_WORDS).collect(),
        }
    }
}

fn outside(spans: &[Span], span: Span) -> impl Iterator<Item = Span> + '_ {
    spans.iter().copied().filter(move |cue| !cue.overlaps(span))
}

/// Accept a term beside a name, with only words such as "original game" between them.
fn beside(text: &Text, cues: &[Span], span: Span) -> bool {
    outside(cues, span).any(|cue| {
        let gap = if cue.start >= span.end {
            Span {
                start: span.end,
                end: cue.start,
            }
        } else {
            Span {
                start: cue.end,
                end: span.start,
            }
        };
        gap.len() <= 5
            && (gap.start..gap.end).all(|index| {
                let word = text.word(index);
                FILLERS.contains(&word)
                    || word.bytes().all(|byte| byte.is_ascii_digit())
                    || matches!(word, "ii" | "iii" | "iv" | "v" | "vi" | "x")
            })
    })
}

fn find_titles(text: &Text) -> Vec<Match> {
    let mut found: Vec<Match> = Vec::new();
    for source in [Source::Game, Source::Anime, Source::Film] {
        let mut start = 0;
        while start < text.words.len() {
            let longest = MAX_NAME_WORDS.min(text.words.len() - start);
            let matched = (1..=longest).rev().find_map(|size| {
                let span = Span {
                    start,
                    end: start + size,
                };
                let name = text.slice(span);
                reference::title(source, name).map(|title| Match {
                    source,
                    span,
                    strength: title.strength,
                    popularity: title.popularity,
                    mood: title.mood,
                    marked: title.marked,
                    name: title.name(name),
                })
            });
            if let Some(matched) = matched {
                found.push(matched);
            } else if text.word(start).chars().any(is_cjk) {
                found.extend(find_inside(text, source, start));
            }
            start += 1;
        }
    }
    // "Silksong" inside "Hollow Knight: Silksong" is the same work, not a second one.
    let spans: Vec<_> = found
        .iter()
        .filter(|item| item.strength > 0)
        .map(|item| item.span)
        .collect();
    found.retain(|item| {
        !spans
            .iter()
            .any(|span| span.contains(item.span) && span.len() > item.span.len())
    });
    found
}

/// Japanese and Chinese titles often join a work and its description without spaces.
fn find_inside(text: &Text, source: Source, index: usize) -> Option<Match> {
    let word = text.word(index);
    let offsets: Vec<_> = word
        .char_indices()
        .map(|(offset, _)| offset)
        .chain([word.len()])
        .collect();
    let count = offsets.len() - 1;
    for size in (3..count.min(20)).rev() {
        for start in 0..=count - size {
            let part = &word[offsets[start]..offsets[start + size]];
            if let Some(title) = reference::title(source, part).filter(|title| title.strength == 2)
            {
                return Some(Match {
                    source,
                    span: Span {
                        start: index,
                        end: index + 1,
                    },
                    strength: title.strength,
                    popularity: title.popularity,
                    mood: title.mood,
                    marked: title.marked,
                    name: title.name(part),
                });
            }
        }
    }
    None
}

/// Judge one known title by how distinctive it is and what surrounds it.
///
/// `performer` is true when a known band or singer is credited. "Metallica - Fade to Black"
/// then needs a real soundtrack term before the title can mean the game of the same name.
fn proves(text: &Text, cues: &Cues, item: &Match, performer: bool) -> Option<bool> {
    let span = item.span;
    // Compact Japanese words can contain the work and its soundtrack term together.
    let compact = span.len() == 1 && text.word(span.start).chars().any(is_cjk);
    let any = |spans: &[Span]| spans.iter().any(|cue| compact || !cue.overlaps(span));
    let near = |spans: &[Span]| beside(text, spans, span) || (compact && any(spans));
    let whole = text.whole_segment(span);
    let soundtrack = near(&cues.soundtrack);
    let episode = item.source == Source::Anime && near(&cues.episode);
    let theme = !performer && near(&cues.theme);
    let kind = match item.source {
        Source::Anime => any(&cues.anime),
        Source::Game => any(&cues.game),
        Source::Film => any(&cues.film),
    };
    let certain = match item.strength {
        2 => {
            let recorded = any(&cues.soundtrack)
                || (item.source == Source::Anime && any(&cues.episode))
                || (!performer && any(&cues.theme) && (item.popularity >= 2 || kind));
            let placed = match item.source {
                Source::Film => soundtrack || theme || (whole && recorded),
                _ => item.popularity >= 1 || soundtrack || episode || theme || kind || whole,
            };
            recorded && placed
        }
        1 => {
            // "Mori OST" inside "Memento Mori OST" is part of a longer name.
            let complete = text.segment(span).is_none_or(|segment| {
                (segment.span.start..segment.span.end).all(|index| {
                    (span.start..span.end).contains(&index) || text.describes(index, cues)
                })
            });
            complete
                && (soundtrack
                    || episode
                    || (theme && (item.popularity >= 2 || kind))
                    || (whole && any(&cues.soundtrack)))
                || (kind && whole && (any(&cues.soundtrack) || any(&cues.episode)))
        }
        _ => {
            kind && (soundtrack || episode || (whole && any(&cues.soundtrack)))
                || (item.popularity == 3
                    && span.start == 0
                    && outside(&cues.soundtrack, span).any(|cue| cue.start == span.end))
        }
    };
    if certain {
        return Some(true);
    }
    // "Hollow Knight - City of Tears" is usually the soundtrack, but not always.
    let named = item.strength == 2
        && item.popularity == 3
        && item.source != Source::Film
        && whole
        && !performer
        && text
            .segments
            .iter()
            .any(|segment| !segment.bracketed && segment.span != span);
    named.then_some(false)
}

/// Reduce an uploader name to the performer it represents.
fn channel_name(raw: &str) -> (String, bool) {
    let trimmed = raw.trim();
    let topic = trimmed
        .strip_suffix(" - Topic")
        .or_else(|| trimmed.strip_suffix(" - トピック"));
    let mut name = key(topic.unwrap_or(trimmed));
    loop {
        let shorter = [
            " official youtube channel",
            " official channel",
            " official",
            " vevo",
            " channel",
            " youtube",
            " tv",
            " oficial",
            " officiel",
            " offiziell",
            " ufficiale",
            " hd",
            " hq",
            " music",
            " 公式",
            " 公式チャンネル",
            " 公式youtubeチャンネル",
            " オフィシャル",
        ]
        .into_iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .or_else(|| name.strip_suffix("vevo"));
        match shorter {
            Some(shorter) if !shorter.is_empty() => name = shorter.to_owned(),
            _ => break,
        }
    }
    (name, topic.is_some())
}

fn compact(name: &str) -> String {
    name.split(' ').filter(|word| *word != "the").collect()
}

struct Performer {
    artist: Artist,
    span: Option<Span>,
    uploader: bool,
}

/// Find who performs the song. The uploader is stronger proof than a name in the title.
fn find_performers(text: &Text, uploader: &str, channel: &str, topic: bool) -> Vec<Performer> {
    let mut result = Vec::new();
    let raw = compact(channel);
    let credited = reference::artist(channel).or_else(|| {
        performers(uploader)
            .iter()
            .skip(1)
            .find_map(|name| reference::artist(name).filter(|artist| !artist.ordinary))
    });
    if let Some(artist) = credited {
        result.push(Performer {
            artist,
            span: text
                .segments
                .iter()
                .find(|segment| segment.names.iter().any(|name| name == channel))
                .map(|segment| segment.span),
            uploader: true,
        });
    }
    for (index, segment) in text.segments.iter().enumerate() {
        for name in &segment.names {
            let Some(artist) = reference::artist(name) else {
                continue;
            };
            // LadyGagaVEVO and Lady Gaga are the same channel written differently.
            let uploader = name == channel || (raw.len() >= 4 && compact(name) == raw);
            if uploader && result.iter().any(|known: &Performer| known.uploader) {
                continue;
            }
            // Heart or Bush needs its usual place before the song title to mean the band.
            let placed = index == 0 && text.segments.len() > 1 && !segment.bracketed;
            if !uploader && artist.ordinary && !(placed && artist.standing == 3) {
                continue;
            }
            if !uploader && segment.bracketed && artist.standing < 2 {
                continue;
            }
            result.push(Performer {
                artist,
                span: Some(segment.span),
                uploader: uploader || (topic && name == channel),
            });
            break;
        }
    }
    result.sort_by_key(|performer| !performer.uploader);
    result.truncate(3);
    result
}

/// A song title and its performer identify a theme even when the upload never names the anime.
fn find_anime_song(text: &Text, channel: &str, shows: &[&Match]) -> Option<(Origin, u8)> {
    let raw = compact(channel);
    let mut best: Option<(Origin, u8, usize)> = None;
    for start in 0..text.words.len() {
        for size in 1..=10.min(text.words.len() - start) {
            let span = Span {
                start,
                end: start + size,
            };
            let name = text.slice(span);
            if name.len() < 2 {
                continue;
            }
            // A short song title has to stand alone. "Hero" appears in thousands of titles.
            let placed = text.segment(span).is_some_and(|segment| {
                segment.span == span || size >= 3 || segment.names.iter().any(|part| part == name)
            });
            if !placed {
                continue;
            }
            for song in reference::anime_songs(name) {
                let performer = song.performers().any(|performer| {
                    performer.len() >= 2
                        && (performer == channel
                            || (raw.len() >= 4 && compact(performer) == raw)
                            || text.find(&[performer]).any(|other| {
                                !other.overlaps(span)
                                    && (performer.contains(' ')
                                        || performer.len() >= 6
                                        || text.segments.iter().any(|segment| {
                                            segment.names.iter().any(|part| part == performer)
                                        }))
                            }))
                });
                let show = shows
                    .iter()
                    .any(|item| item.name == song.show && !item.span.overlaps(span));
                let weight = size + usize::from(performer && show);
                // Shows also play existing hits. Those stay with the performer who made them.
                let borrowed = song.insert
                    && !show
                    && !song.performers().any(|performer| {
                        reference::artist(performer)
                            .is_some_and(|artist| artist.categories.contains(MusicCategory::Anime))
                    });
                if (performer || show)
                    && !borrowed
                    && best.as_ref().is_none_or(|(_, _, old)| weight > *old)
                {
                    best = Some((
                        Origin {
                            category: MusicCategory::Anime,
                            name: song.show.to_owned(),
                        },
                        song.fame,
                        weight,
                    ));
                }
            }
        }
    }
    best.map(|(origin, fame, _)| (origin, fame))
}

/// Genre words count when a part of the title does nothing except describe the style.
fn described_genres(text: &Text, channel: &str) -> Categories {
    const NEUTRAL: &[&str] = &[
        "music",
        "song",
        "songs",
        "instrumental",
        "instrumentals",
        "official",
        "audio",
        "video",
        "original",
        "free",
        "no",
        "copyright",
        "royalty",
        "background",
        "relaxing",
        "chill",
        "epic",
        "best",
        "radio",
        "to",
        "study",
        "relax",
        "sleep",
        "and",
        "the",
        "for",
        "of",
        "a",
        "new",
        "old",
        "school",
        "classic",
        "modern",
        "style",
        "vibes",
        "vibe",
        "session",
        "ncs",
        "release",
        "beats",
        "hop",
        "beat",
        "smooth",
        "soft",
        "hard",
        "heavy",
        "dark",
        "deep",
        "progressive",
        "melodic",
        "indie",
        "alternative",
        "acoustic",
        "piano",
        "guitar",
        "orchestra",
        "solo",
        "female",
        "male",
        "vocal",
        "vocals",
        "upbeat",
        "sad",
        "happy",
        "emotional",
        "full",
        "version",
        "track",
        "single",
        "album",
        "ep",
        "lyrics",
        "lyric",
        "hd",
        "hq",
        "bass",
        "future",
        "tropical",
        "uk",
        "liquid",
        "minimal",
        "ambient",
        "cinematic",
        "fantasy",
        "celtic",
        "medieval",
        "2020",
        "2021",
        "2022",
        "2023",
        "2024",
        "2025",
        "2026",
    ];
    let mut result = Categories::default();
    for segment in &text.segments {
        let words = text.slice(segment.span);
        let genres = genre_categories(words);
        if genres.is_empty() {
            continue;
        }
        let descriptive = words.split(' ').all(|word| {
            NEUTRAL.contains(&word)
                || !genre_categories(word).is_empty()
                || matches!(
                    word,
                    "lo" | "fi"
                        | "hip"
                        | "drum"
                        | "n"
                        | "r"
                        | "b"
                        | "nova"
                        | "bossa"
                        | "roll"
                        | "bap"
                        | "boom"
                )
        });
        if descriptive {
            result = result.union(genres);
            // Lo-fi hip hop is background music, not rap.
            if words.contains("lofi") || words.contains("lo fi") {
                result.remove(MusicCategory::Rap);
            }
        }
    }
    if result.is_empty() && !channel.is_empty() {
        let words: Vec<_> = channel.split(' ').collect();
        if words.len() <= 5
            && words.iter().any(|word| {
                matches!(
                    *word,
                    "music" | "records" | "beats" | "radio" | "cafe" | "channel" | "sounds"
                )
            })
        {
            result = genre_categories(channel);
        }
    }
    result
}

fn read_versions(
    text: &Text,
    channel: &str,
    hidden: &[Span],
    known: bool,
) -> (Versions, bool, bool) {
    let mut versions = Versions::default();
    let uploader = Text::parse(channel);
    let either =
        |phrases: &[&str]| text.mentions(phrases, hidden) || uploader.mentions(phrases, &[]);
    let phonk = either(PHONK);
    let song_context: Vec<_> = text.find(SONG_CONTEXT).collect();
    let says = |phrases: &[&str]| {
        text.find(phrases).any(|span| {
            !hidden.iter().any(|part| part.overlaps(span))
                && !song_context.iter().any(|part| part.overlaps(span))
        })
    };
    let numbered = (1..text.words.len()).any(|index| {
        matches!(text.word(index - 1), "episode" | "ep")
            && text.word(index).bytes().all(|byte| byte.is_ascii_digit())
    });
    let not_song = says(NOT_A_SONG) || numbered || (!known && says(PROBABLY_NOT_A_SONG));
    let edits = text.find(&["edit", "edits"]).any(|span| {
        !hidden.iter().any(|part| part.overlaps(span))
            && !text.find(LABEL_EDITS).any(|part| part.overlaps(span))
    });
    if phonk || either(FAN_EDIT) || not_song || edits {
        versions.insert(Version::FanEdits);
    }
    if either(ALTERED) {
        versions.insert(Version::Altered);
    }
    if text.mentions(COVER, hidden) || uploader.mentions(&["covers", "cover", "karaoke"], &[]) {
        versions.insert(Version::Covers);
    }
    if text.mentions(REMIX, hidden) || (known && text.mentions(&["lofi", "lo fi"], hidden)) {
        versions.insert(Version::Remixes);
    }
    let live_note = text.segments.iter().any(|segment| {
        segment.bracketed
            && text
                .slice(segment.span)
                .split(' ')
                .any(|word| word == "live")
            && !hidden.iter().any(|part| part.overlaps(segment.span))
    });
    let live_ending = text.words.len() > 2 && text.word(text.words.len() - 1) == "live";
    if live_note || live_ending || text.mentions(LIVE, hidden) {
        versions.insert(Version::Live);
    }
    (versions, phonk, text.mentions(RAP, hidden))
}

fn read_language(track: &Track, text: &Text, performers: &[Performer]) -> Option<Language> {
    let segments: Vec<_> = text
        .segments
        .iter()
        .map(|segment| text.slice(segment.span))
        .collect();
    song_language::labelled(&text.key, &segments)
        .or_else(|| {
            track
                .music_provenance
                .youtube_language
                .as_deref()
                .and_then(Language::from_code)
        })
        .or_else(|| {
            performers
                .iter()
                .find(|performer| performer.uploader)
                .or(performers.first())
                .and_then(|performer| performer.artist.language)
        })
        .or_else(|| song_language::scripted(&track.title))
        .or_else(|| song_language::worded(&text.key))
}

/// Read everything the title, uploader and description prove about a song.
pub(crate) fn read(track: &Track) -> Evidence {
    let online = track.video_id().is_some();
    let text = Text::parse(&track.title);
    let (channel, topic) = channel_name(&track.artist);
    let performers = find_performers(&text, &track.artist, &channel, topic);
    let mut evidence = Evidence {
        official: topic || performers.iter().any(|performer| performer.uploader),
        ..Evidence::default()
    };
    for performer in &performers {
        // A featured guest does not change what kind of song it is.
        if evidence.categories.is_empty() || performer.uploader {
            evidence.categories = evidence.categories.union(performer.artist.categories);
            evidence.energy.get_or_insert(performer.artist.energy);
        }
    }

    let titles = find_titles(&text);
    let cues = Cues::read(&text);
    let shows: Vec<_> = titles
        .iter()
        .filter(|item| item.source == Source::Anime && item.strength > 0)
        .collect();
    let song = find_anime_song(&text, &channel, &shows);
    let known_performer = performers.iter().any(|performer| {
        !performer.artist.categories.intersects(&[
            MusicCategory::GameSoundtracks,
            MusicCategory::Anime,
            MusicCategory::FilmTv,
        ])
    });
    let mut accepted: Vec<(&Match, bool)> = titles
        .iter()
        .filter_map(|item| {
            // "Journey - Don't Stop Believin'" names the band, not the game.
            let person = performers.iter().any(|performer| {
                performer.span.is_some_and(|span| span == item.span)
                    || (performer.uploader && text.slice(item.span) == channel)
            });
            if person && !beside(&text, &cues.soundtrack, item.span) {
                return None;
            }
            proves(&text, &cues, item, known_performer).map(|certain| (item, certain))
        })
        .collect();
    accepted.sort_by_key(|(item, certain)| {
        // The word "game" inside "Game of Thrones" says nothing about where the song comes from.
        let compact = item.span.len() == 1 && text.word(item.span.start).chars().any(is_cjk);
        let says = |spans: &[Span]| spans.iter().any(|cue| compact || !cue.overlaps(item.span));
        let named = match item.source {
            Source::Anime => says(&cues.anime) || (says(&cues.episode) && !item.marked),
            Source::Game => says(&cues.game),
            Source::Film => says(&cues.film),
        };
        // "Her Soundtrack - Song on the Beach" names Her, which shares its part of the title.
        let together = text.segment(item.span).is_some_and(|segment| {
            outside(&cues.soundtrack, item.span)
                .chain(outside(&cues.theme, item.span))
                .any(|cue| segment.span.contains(cue))
        });
        (
            !certain,
            !(beside(&text, &cues.soundtrack, item.span) || beside(&text, &cues.theme, item.span)),
            !together,
            std::cmp::Reverse(item.span.len()),
            !named,
            std::cmp::Reverse((item.popularity, item.strength)),
            // An anime made from a game shares its music, so the game is the better answer.
            item.source == Source::Anime && item.marked,
        )
    });

    let mut hidden: Vec<Span> = titles
        .iter()
        .filter(|item| {
            item.strength == 2 || accepted.iter().any(|(known, _)| known.span == item.span)
        })
        .map(|item| item.span)
        .collect();
    hidden.extend(performers.iter().filter_map(|performer| {
        performer.span.filter(|span| {
            text.segment(*span).is_some_and(|segment| {
                segment
                    .names
                    .first()
                    .is_some_and(|name| reference::artist(name).is_some())
            })
        })
    }));
    let themed = song.is_some();
    let known = themed || !performers.is_empty();
    let (versions, phonk, rap) = read_versions(&text, &channel, &hidden, known);
    evidence.versions = versions;
    evidence.language = read_language(track, &text, &performers);

    if let Some((origin, _)) = song {
        evidence.categories.insert(MusicCategory::Anime);
        evidence.mood = shows
            .iter()
            .find(|item| item.name == origin.name)
            .map_or(Mood::Any, |item| item.mood);
        evidence.origin = Some(origin);
    } else if let Some((item, certain)) = accepted.first() {
        let category = category_of(item.source);
        evidence.tentative = !certain && !evidence.categories.contains(category);
        evidence.categories.insert(category);
        evidence.mood = item.mood;
        evidence.origin = Some(Origin {
            category,
            name: item.name.clone(),
        });
    }

    if !track.album.is_empty() || !track.music_provenance.youtube_description.is_empty() {
        read_supporting_text(
            track,
            topic,
            !cues.soundtrack.is_empty(),
            &mut evidence,
            &channel,
        );
    }
    if evidence.origin.is_some() && !performers.iter().any(|performer| performer.uploader) {
        evidence.categories = MusicCategory::WORKS
            .into_iter()
            .filter(|category| evidence.categories.contains(*category))
            .collect();
    }
    let formal = |phrases: &[&str]| text.mentions(phrases, &[]);
    if evidence.origin.is_none() {
        if formal(FORMAL_ANIME)
            && (!cues.episode.is_empty()
                || !cues.soundtrack.is_empty()
                || !cues.theme.is_empty()
                || formal(&["anime ost", "anime series original soundtrack"]))
        {
            evidence.categories.insert(MusicCategory::Anime);
        } else if formal(FORMAL_FILM) {
            evidence.categories.insert(MusicCategory::FilmTv);
        } else if formal(FORMAL_GAME) {
            evidence.categories.insert(MusicCategory::GameSoundtracks);
        } else if !cues.soundtrack.is_empty()
            && !evidence.categories.intersects(&[
                MusicCategory::Anime,
                MusicCategory::GameSoundtracks,
                MusicCategory::FilmTv,
            ])
        {
            evidence.categories.insert(MusicCategory::OtherSoundtracks);
        }
    }
    if performers.is_empty() && evidence.origin.is_none() {
        let mut described = described_genres(&text, &channel);
        if described.is_empty() && evidence.categories.is_empty() {
            let note = Text::parse(&short_description(track));
            described = described_genres(&note, "");
            // A long list of styles is a search term, not a description.
            if described.count() > 2 {
                described = Categories::default();
            }
        }
        evidence.categories = evidence.categories.union(described);
    }

    if evidence.language.is_none()
        && evidence.categories.contains(MusicCategory::Anime)
        && evidence.origin.is_some()
        && (themed || !cues.episode.is_empty())
    {
        evidence.language = Some(Language::Japanese);
    }

    evidence.tentative &= evidence.origin.is_some();
    if online {
        veto(track, &mut evidence, phonk, rap, &performers);
    }
    evidence
}

fn short_description(track: &Track) -> String {
    track
        .music_provenance
        .youtube_description
        .chars()
        .take(MAX_DESCRIPTION)
        .collect()
}

fn category_of(source: Source) -> MusicCategory {
    match source {
        Source::Game => MusicCategory::GameSoundtracks,
        Source::Anime => MusicCategory::Anime,
        Source::Film => MusicCategory::FilmTv,
    }
}

/// Albums and generated descriptions carry the release name. Ordinary descriptions need a
/// distinctive title directly beside a soundtrack term, because tags are often pasted there.
fn read_supporting_text(
    track: &Track,
    topic: bool,
    soundtrack: bool,
    evidence: &mut Evidence,
    channel: &str,
) {
    if evidence.origin.is_some() {
        return;
    }
    let description = short_description(track);
    let generated = topic || description.starts_with("Provided to YouTube by");
    for (raw, trusted) in [
        (track.album.as_str(), true),
        (description.as_str(), generated),
    ] {
        if raw.is_empty() {
            continue;
        }
        let text = Text::parse(raw);
        let cues = Cues::read(&text);
        let titles = find_titles(&text);
        let best = titles
            .iter()
            .filter(|item| {
                item.strength >= if trusted { 1 } else { 2 }
                    && match item.source {
                        Source::Anime => {
                            beside(&text, &cues.soundtrack, item.span)
                                || beside(&text, &cues.episode, item.span)
                        }
                        Source::Game | Source::Film => beside(&text, &cues.soundtrack, item.span),
                    }
                    && text.slice(item.span) != channel
            })
            .max_by_key(|item| (item.span.len(), item.strength, item.popularity));
        if let Some(item) = best {
            let category = category_of(item.source);
            evidence.categories.insert(category);
            evidence.mood = item.mood;
            evidence.origin = Some(Origin {
                category,
                name: item.name.clone(),
            });
            return;
        }
        let song = trusted.then(|| {
            let title = Text::parse(&track.title);
            let shows: Vec<_> = titles
                .iter()
                .filter(|item| item.source == Source::Anime && item.strength == 2)
                .collect();
            find_anime_song(&title, channel, &shows)
        });
        if let Some((origin, _)) = song.flatten() {
            evidence.categories.insert(MusicCategory::Anime);
            evidence.origin = Some(origin);
            return;
        }
        if text.mentions(FORMAL_FILM, &[]) {
            evidence.categories.insert(MusicCategory::FilmTv);
            return;
        }
        if text.mentions(FORMAL_GAME, &[])
            && (trusted || soundtrack || text.mentions(&FORMAL_GAME[..2], &[]))
        {
            evidence.categories.insert(MusicCategory::GameSoundtracks);
            return;
        }
        if text.mentions(&FORMAL_ANIME[..4], &[])
            || (text.key.contains("tvアニメ") && !cues.episode.is_empty())
        {
            evidence.categories.insert(MusicCategory::Anime);
            return;
        }
    }
}

/// Remove categories that an edit, a rap or a video cannot honestly claim.
fn veto(track: &Track, evidence: &mut Evidence, phonk: bool, rap: bool, performers: &[Performer]) {
    let description = Text::parse(&short_description(track));
    let tagged = |terms: &[&str]| {
        track
            .music_provenance
            .youtube_tags
            .iter()
            .any(|tag| terms.contains(&key(tag).as_str()))
    };
    let phonk = phonk || description.mentions(PHONK, &[]) || tagged(PHONK);
    let known_rapper = performers
        .iter()
        .any(|performer| performer.artist.categories.contains(MusicCategory::Rap));
    if phonk {
        evidence.versions.insert(Version::FanEdits);
        evidence.categories = Categories::from_iter([MusicCategory::Electronic]);
        evidence.origin = None;
        return;
    }
    if description.mentions(
        &[
            "amv",
            "animeedit",
            "type beat",
            "typebeat",
            "anime edit",
            "edit audio",
        ],
        &[],
    ) || tagged(&[
        "type beat",
        "anime edit",
        "edit audio",
        "animeedit",
        "phonk edit",
    ]) {
        evidence.versions.insert(Version::FanEdits);
    }
    if evidence.versions.contains(Version::FanEdits) {
        for category in MusicCategory::WORKS {
            evidence.categories.remove(category);
        }
        // A type beat is not the rapper it imitates.
        if !performers.iter().any(|performer| performer.uploader) {
            evidence.categories = Categories::default();
        }
        evidence.origin = None;
        evidence.tentative = false;
    }
    if rap && !known_rapper {
        for category in MusicCategory::WORKS {
            evidence.categories.remove(category);
        }
        evidence.origin = None;
        evidence.tentative = false;
        evidence.categories.insert(MusicCategory::Rap);
    }
}

#[cfg(test)]
mod tests;

/// Every phrase the title reader looks for.
#[cfg(test)]
fn every_term() -> impl Iterator<Item = &'static str> {
    [
        SOUNDTRACK,
        THEME,
        EPISODE_THEME,
        ANIME_WORDS,
        GAME_WORDS,
        FILM_WORDS,
        FILLERS,
        FORMAL_ANIME,
        FORMAL_GAME,
        FORMAL_FILM,
        FAN_EDIT,
        PHONK,
        RAP,
        NOT_A_SONG,
        SONG_CONTEXT,
        ALTERED,
        COVER,
        REMIX,
        LIVE,
        LABEL_EDITS,
        PROBABLY_NOT_A_SONG,
    ]
    .into_iter()
    .flatten()
    .copied()
}
