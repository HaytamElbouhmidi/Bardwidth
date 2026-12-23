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
            Self::Covers => "Other performers, translated versions, tutorials and karaoke.",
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
    /// Somebody else sings a known song in another language, such as a Hindi version of Gurenge.
    pub translated: bool,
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
    /// Quotes hold a song title. Brackets hold a note about it.
    quoted: bool,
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
        // Closing marks that are still expected, so a quote inside a note stays part of the note.
        let mut open: Vec<char> = Vec::new();
        let characters: Vec<char> = raw.chars().collect();
        for (index, &character) in characters.iter().enumerate() {
            let space = |offset: Option<usize>| {
                offset
                    .and_then(|index| characters.get(index))
                    .is_none_or(|next| next.is_whitespace())
            };
            let closing = match character {
                '(' | '（' => Some(')'),
                '[' | '［' | '【' | '〔' | '{' => Some(']'),
                '「' | '『' | '〈' | '《' | '“' | '«' => Some('"'),
                _ => None,
            };
            match character {
                '"' if open.last() == Some(&'"') => {
                    text.finish(&mut piece, &open);
                    open.pop();
                }
                '"' => {
                    text.finish(&mut piece, &open);
                    open.push('"');
                }
                _ if closing.is_some() => {
                    text.finish(&mut piece, &open);
                    open.extend(closing);
                }
                ')' | ']' | '}' | '）' | '］' | '】' | '」' | '』' | '〉' | '》' | '〕' | '”'
                | '»' => {
                    text.finish(&mut piece, &open);
                    open.pop();
                }
                '|' | '│' | '｜' | '¦' | '•' | '★' | '☆' | '♪' | '♫' | '♬' | '~' | '〜' | '～'
                | '／' | '►' | '▶' | '#' | '\n' | '⚔' | '✦' | '♡' | '❤' => {
                    text.finish(&mut piece, &open);
                }
                '-' | '–' | '—' | '―' | '/' | ':' | '：'
                    if space(index.checked_sub(1)) || space(Some(index + 1)) =>
                {
                    text.finish(&mut piece, &open);
                }
                _ => piece.push(character),
            }
        }
        text.finish(&mut piece, &open);
        text
    }

    fn finish(&mut self, piece: &mut String, open: &[char]) {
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
            bracketed: !open.is_empty(),
            quoted: matches!(open, ['"']),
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
        self.words
            .iter()
            .enumerate()
            .flat_map(move |(start, word)| {
                let rest = &self.key.as_bytes()[word.0..];
                phrases.iter().filter_map(move |phrase| {
                    let complete = rest.starts_with(phrase.as_bytes())
                        && rest.get(phrase.len()).is_none_or(|next| *next == b' ');
                    complete.then(|| Span {
                        start,
                        end: start + phrase.split(' ').count(),
                    })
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

    /// A name such as "Pokémon Legends: Z-A" can fill several parts of the title.
    fn whole_segment(&self, span: Span) -> bool {
        self.segments
            .iter()
            .any(|segment| segment.span.start == span.start)
            && self
                .segments
                .iter()
                .any(|segment| segment.span.end == span.end)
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
    "boss theme", "battle theme", "lobby", "login screen", "launch trailer music", "score",
    "theme music", "lobby music", "menu music", "title screen music", "battle music", "boss music",
    "boss battle music", "combat music", "opening music", "ending music", "credits music", "主題歌",
    "オープニング", "エンディング", "オープニングテーマ", "エンディングテーマ", "挿入歌", "劇中歌", "テーマソング", "テーマ", "主题曲", "片头曲",
    "片尾曲", "插曲", "오프닝", "엔딩", "tema", "tema principal", "generique",
];
/// Theme terms that also describe a scene or an ordinary phrase, such as "music for sleep".
#[rustfmt::skip]
const LOOSE_THEME: &[&str] = &[
    "music", "menu", "main menu", "title screen", "intro", "outro", "battle", "boss", "score", "credits",
    "end credits", "lobby", "insert", "opening", "openings", "ending", "endings", "tema",
];
/// A game video named after its ending or credits shows them. It is rarely the song itself.
const GAME_SCENES: &[&str] = &[
    "ending",
    "endings",
    "credits",
    "end credits",
    "intro",
    "outro",
];
/// Places and fights in a game have music, but a video named after one can also show it.
#[rustfmt::skip]
const GAME_PLACES: &[&str] = &[
    "boss", "battle", "menu", "main menu", "title screen", "lobby", "tema",
];
/// Phrases that contain a theme term without describing music from a work.
#[rustfmt::skip]
const NOT_A_THEME: &[&str] = &[
    "official music", "music video", "music by", "music company", "music clip", "music sync",
    "music theory", "music festival", "music awards", "battle royale", "battle bus", "battle pass",
    "rap battle",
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
    "netflix", "hbo", "disney", "music", "remastered", "classic", "size", "epic", "sad", "relaxing",
    "calm", "calming", "emotional", "ambient", "background", "beautiful", "peaceful", "orchestral",
    "instrumental", "extended", "hq", "hd", "quality", "nostalgic", "chill",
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
    "game soundtrack", "game ost", "game original soundtrack", "videogame soundtrack",
    "video game ost", "original game score", "original game music", "ゲームサウンドトラック",
];
/// Videos about game music use these words too, so the whole part has to describe the style.
#[rustfmt::skip]
const LOOSE_GAME: &[&str] = &[
    "video game music", "game music", "videogame music", "video game score", "game score",
    "game theme", "game bgm", "vgm", "ゲーム音楽", "ゲームミュージック",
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
    "parodi", "parodia", "parodie",
    "ai generated", "suno", "udio", "ai song", "ai music", "unofficial lyrics", "fan made song",
    "fan song", "fansong", "diss track", "nerdcore", "cypher", "rap battle", "epic rap",
    "style beat", "game music video", "fan animation", "fanmade", "fan made", "in the style of", "but its", "but it s", "buts its",
    "brainrot", "skibidi", "glmv", "gcmv", "gacha", "gacha life", "gacha club", "mmd", "sfm", "pmv",
    "ytpmv", "ytp", "otomad", "音mad", "animation meme", "minecraft animation", "roblox animation",
    "music animation", "fan ost", "fan soundtrack", "unofficial soundtrack", "unofficial ost",
];
/// These channels publish altered or joke versions under the names of real soundtracks.
const PARODY_CHANNELS: &[&str] = &["siivagunner", "giivasunner"];
/// Well known channels that play or sing other people's music.
#[rustfmt::skip]
const COVER_CHANNELS: &[&str] = &[
    "samuel kim", "rozen", "amalee", "leeandlie", "jonathan young", "natewantstobattle",
    "caleb hyles", "pellek", "richaadeb", "familyjules", "little v", "string player gamer",
    "insaneintherainmusic", "the 8 bit big band", "smooth mcgroove", "the consouls",
    "animenz piano sheets", "animenz", "theishter anime on piano", "theishter", "slsmusic",
    "patrik pietschmann", "sheet music boss", "the theorist", "kyle landry", "fonzi m",
    "costantino carrara", "vitamin string quartet", "midnite string quartet",
    "piano tribute players", "l orchestra cinematique", "baltic house orchestra",
    "grissini project", "taylor davis", "raon", "raon lee", "akie秋絵", "first to eleven",
    "frog leap studios", "leo moracchioli", "halocene", "kurt hugo schneider",
];
/// Voice programs sing covers of nearly every known theme.
#[rustfmt::skip]
const VOICES: &[&str] = &[
    "hatsune miku", "miku hatsune", "kagamine len", "len kagamine", "kagamine rin", "rin kagamine",
    "megurine luka", "luka megurine", "kasane teto", "teto kasane", "初音ミク", "鏡音レン", "鏡音リン",
    "巡音ルカ", "重音テト", "vocaloid", "synthv", "synthesizer v", "utau",
];
/// Channels that name what they make. None of it is the original recording.
#[rustfmt::skip]
const EDITORS: &[&str] = &[
    "edit", "edits", "editz", "editx", "editing", "editor", "editors", "gameplay", "gameplays",
    "walkthrough", "walkthroughs", "letsplay", "reacts", "reaction", "reactions", "memes", "news", "newz",
    "podcast", "podcasts", "vanity fair", "wired", "gq", "variety", "genius", "vox", "insider",
    "drum shop", "guitar center", "sweetwater",
];
/// Japanese words for talk, guides, clips and reactions. They join other words without spaces.
#[rustfmt::skip]
const SPOKEN_JAPANESE: &[&str] = &[
    "予想", "解説", "考察", "反応", "実況", "切り抜き", "雑談", "検証", "ゆっくり", "告知", "インタビュー", "レビュー",
    "感想", "ランキング", "攻略", "プレイ動画", "ヲタ芸", "オタ芸", "音mad", "静止画mad", "手描きmad", "コメント動画",
];
/// Collections of many songs in one video.
#[rustfmt::skip]
const COLLECTED: &[&str] = &[
    "全op", "全ed", "全曲", "メドレー", "作業用", "睡眠用", "勉強用", "歴代", "まとめ", "試聴", "クロスフェード",
    "ダイジェスト",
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
    "jukebox", "megamix", "greatest hits", "full album", "playlist", "1 hour", "1 hours", "2 hours",
    "3 hours", "10 hours", "1 hora", "1hour", "video essay", "lore explained", "all opening",
    "all ending", "no commentary", "interview", "press conference", "album review", "in stores now",
    "signs with", "chats with", "talks about", "inside look", "animated intro", "cinematic trailer",
    "opening cinematic", "intro cinematic", "devlog", "speed drawing", "song making", "making video",
    "first time hearing", "first time listening", "listening to all", "косплей", "дефиле", "cosplay show",
    "top anime", "audiobook", "audio book", "talks with", "lyrics and meaning", "award winner",
    "awards ceremony", "acceptance speech", "fancam", "fan cam", "直拍", "직캠", "choreography",
    "dance practice", "dance tutorial", "conversation with", "in conversation", "masterclass",
    "master class", "lecture", "discusses", "breaks down", "on the music of", "created the score",
    "created the music", "composed the music", "behind the score", "behind the music", "drumsticks",
    "rig rundown", "gear tour", "tracking shot", "opening shot", "opening scene", "ending scene",
    "deleted scene", "deleted scenes", "clip of the week", "studio diary", "studio report",
    "recording drums", "got talent", "blind audition", "blind auditions", "revolutionized",
    "starter kit", "starter kits", "for beginners", "easter eggs", "eastereggs", "questions with",
    "on composing", "on writing", "on creating", "on making", "on recording", "on working with",
    "creation of the score", "talk all things", "great composers", "rhythm roulette",
];
/// Someone plays these over a song, so the upload is a performance unless it names a soundtrack.
#[rustfmt::skip]
const RHYTHM_GAMES: &[&str] = &[
    "rocksmith", "clone hero", "stepmania", "beat saber", "osu", "guitar hero", "yarg",
    "piano tiles", "fortnite festival", "synth riders", "ragnarock vr",
];
/// Notes a performer adds to an own release.
#[rustfmt::skip]
const RELEASED_AS: &[&str] = &[
    "official", "official audio", "official video", "official music video", "audio", "visualizer",
    "lyric video",
];
/// Notes that come with a released song. Music from a show rarely has a lyric video.
#[rustfmt::skip]
const FAN_RELEASE: &[&str] = &[
    "lyric video", "lyrics", "official video", "official music video", "official mv", "official audio",
    "mv", "prod", "feat", "ft", "original song", "video oficial", "videoclip oficial", "audio oficial",
    "clipe oficial", "clip officiel",
];
/// Ordinary words that are also song titles. They only count when nobody known performs it.
#[rustfmt::skip]
const PROBABLY_NOT_A_SONG: &[&str] = &[
    "react", "theory", "theories", "analysis", "lore", "review", "recap", "summary", "funny",
    "moments", "memes", "meme", "ranked", "ranking", "guide", "tips", "tricks", "news",
    "interview", "podcast", "episode", "trailer", "teaser", "clips", "vlog", "prank", "challenge",
    "quiz", "trivia", "highlights", "montage", "comparison", "facts", "documentary", "audiobook",
    "mod", "mods", "update", "showcase", "drawing", "cosplay", "figure", "i made", "i wrote",
    "i tried", "i played", "i attempted", "i combined", "i recreated", "i remade", "i turned",
    "i asked", "i spent", "making my", "how i", "when you", "what your", "be like", "the power of",
    "sound design", "my top", "top songs", "speech",
    "best video game music", "best game music", "voice lines", "all skins", "how you", "how the",
    "why the", "what makes", "are connected", "the story behind", "the history of", "brief history",
    "the genius of", "family tree", "old vs new", "soundtrack is", "ost is", "music is so",
];
/// A trailer or a scene is still music when the title says so.
#[rustfmt::skip]
const SONG_CONTEXT: &[&str] = &[
    "trailer music", "trailer song", "trailer theme", "trailer ost", "teaser music",
    "scene music", "scene ost", "cutscene music", "update music", "challenge music",
    "boss fight music", "boss fight theme", "boss fight ost", "bossfight music", "highlight medley",
    "montage music", "music video",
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
    "chiptune", "a cappella", "acapella", "instrumental cover", "minus one", "ai cover", "off vocal",
    "sheet music", "midi", "backing track", "backing tracks", "minus track", "minus tracks",
    "drumless", "isolated vocals", "vocals only", "vocal only", "without vocals",
    "without the vocals", "no vocals", "vocals removed", "play along", "playalong", "dance cover",
    "isolated track", "isolated tracks", "isolated stems",
];
/// Before "version", these describe a new arrangement. Performers release their own songs this
/// way too. From anybody else it is a cover.
#[rustfmt::skip]
const STYLES: &[&str] = &[
    "epic", "emotional", "orchestral", "orchestra", "symphonic", "piano", "guitar", "violin",
    "cello", "flute", "sax", "saxophone", "trumpet", "harp", "ukulele", "metal", "metalcore",
    "rock", "punk", "jazz", "lofi", "acoustic", "choir", "male", "female", "trap", "synthwave",
    "eurobeat", "medieval", "celtic", "gospel", "marimba", "cinematic",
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
/// The same in scripts that join words. An artist can arrange their own song this way.
#[rustfmt::skip]
const ARRANGED: &[&str] = &[
    "楽譜", "ピアノカバー", "ピアノソロ", "ピアノアレンジ", "ピアノ伴奏", "弾き語り", "耳コピ", "弾いてみた", "歌ってみた",
    "叩いてみた", "吹いてみた", "演奏してみた", "踊ってみた", "カラオケ", "オルゴール", "吹奏楽", "アカペラ", "ピアノ 上級",
    "ピアノ 中級", "ピアノ 初級", "피아노 커버", "피아노커버", "기타커버", "커버곡", "노래방", "악보", "오르골", "翻唱", "钢琴版",
    "鋼琴版", "钢琴曲", "鋼琴曲", "八音盒", "吉他版", "教学", "караоке", "на пианино", "на гитаре", "คัฟเวอร์",
];
/// Arrangements of a theme. Pianists and orchestras also release their own music under these.
#[rustfmt::skip]
const PLAYED: &[&str] = &[
    "piano solo", "solo piano", "piano arrangement", "on piano", "on guitar", "fingerstyle",
    "guitar solo", "string quartet", "marching band", "concert band", "brass band", "wind band",
    "wind ensemble", "easy to expert", "piano medley",
    "orchestral arrangement", "easy piano", "orchestral transcription",
    "piano transcription", "solo transcription", "transcribed by", "transcribed for", "harmonic analysis",
    "analyzed", "full score",
];
/// "Dr. Stone OP 2 (piano)" and a channel such as Gabriel Piano play somebody else's theme.
#[rustfmt::skip]
const INSTRUMENTS: &[&str] = &[
    "piano", "pianist", "guitar", "guitarist", "violin", "violinist", "cello", "cellist", "flute",
    "trumpet", "saxophone", "sax", "ukulele", "marimba", "harp", "drums", "drummer",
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
    /// Theme terms that can only mean music, such as "main theme".
    firm: Vec<Span>,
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
                    "ノンクレジット",
                    "op映像",
                    "ed映像",
                    "opテーマ",
                    "edテーマ",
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
            // Albums are often numbered, such as OST2.
            if word.strip_prefix("ost").is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
            }) {
                soundtrack.push(span);
            }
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
        let notes: Vec<_> = text.find(NOT_A_THEME).collect();
        let theme: Vec<_> = text
            .find(THEME)
            .filter(|span| !notes.iter().any(|note| note.overlaps(*span)))
            .chain(episode.iter().copied())
            .collect();
        Self {
            soundtrack,
            firm: theme
                .iter()
                .copied()
                .filter(|span| !LOOSE_THEME.contains(&text.slice(*span)))
                .collect(),
            theme,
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
            let names = reference::titles_starting_with(source, text.word(start));
            let longest = if names.is_empty() {
                0
            } else {
                MAX_NAME_WORDS.min(text.words.len() - start)
            };
            let matched = (1..=longest).rev().find_map(|size| {
                let span = Span {
                    start,
                    end: start + size,
                };
                let name = text.slice(span);
                names.title(name).map(|title| Match {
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
    found.retain(|item| item.span.len() > 1 || !inside_a_name(text, item.span));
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

/// Whether a name directly follows one of the others, such as the title of an anime film.
fn continues(text: &Text, leaders: &[Span], span: Span) -> bool {
    leaders.iter().any(|leader| {
        leader.end <= span.start
            && span.start - leader.end <= 3
            && (leader.end..span.start).all(|index| FILLERS.contains(&text.word(index)))
    })
}

/// The game Zimmer is not what "Hans Zimmer" means.
fn inside_a_name(text: &Text, span: Span) -> bool {
    [(1, 0), (0, 1), (2, 0), (0, 2), (1, 1)]
        .into_iter()
        .filter(|(before, after)| span.start >= *before && span.end + after <= text.words.len())
        .any(|(before, after)| {
            let name = Span {
                start: span.start - before,
                end: span.end + after,
            };
            text.segment(name).is_some()
                && reference::artist(text.slice(name))
                    .is_some_and(|artist| !artist.ordinary && artist.standing > 0)
        })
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
    // "Demon Slayer Entertainment District Arc Theme Song" keeps both in one part of the title.
    let together = text
        .segment(span)
        .is_some_and(|segment| outside(&cues.firm, span).any(|cue| segment.span.contains(cue)));
    // "Unknown Film OST: Singer - Steal the Show" names a song, not the game with that title.
    let titled = || {
        outside(&cues.soundtrack, span).any(|cue| {
            span.start == 0 && !performer
                || text.segment(cue).is_some_and(|segment| {
                    (segment.span.start..segment.span.end).all(|index| {
                        (cue.start..cue.end).contains(&index) || text.describes(index, cues)
                    })
                })
        })
    };
    let soundtrack = near(&cues.soundtrack);
    let episode = item.source == Source::Anime && near(&cues.episode);
    let place = |cue: &Span| item.source == Source::Game && GAME_PLACES.contains(&text.slice(*cue));
    let scenes = |cue: &Span| {
        item.source == Source::Game
            && (GAME_SCENES.contains(&text.slice(*cue)) || GAME_PLACES.contains(&text.slice(*cue)))
    };
    // "Trailer Music - Afterimage" is a track. "Minecraft - Relaxing Music" is music from a game.
    let production = |cue: &Span| {
        cue.start < span.start
            && text.slice(*cue) == "music"
            && text
                .segment(*cue)
                .is_some_and(|segment| !segment.span.contains(span))
    };
    let themes: Vec<_> = cues
        .theme
        .iter()
        .copied()
        .filter(|cue| !scenes(cue) && !production(cue))
        .collect();
    let places: Vec<_> = cues.theme.iter().copied().filter(place).collect();
    let theme = !performer && near(&themes);
    let firm = !performer && near(&cues.firm);
    let kind = match item.source {
        Source::Anime => any(&cues.anime),
        Source::Game => any(&cues.game),
        Source::Film => any(&cues.film),
    };
    let certain = match item.strength {
        2 => {
            let recorded = any(&cues.soundtrack)
                || (item.source == Source::Anime && any(&cues.episode))
                || (!performer
                    && (theme || together || (whole && any(&themes)))
                    && (item.popularity >= 2 || kind));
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
            // "Love Theme" and "music for distance" name no game. One word needs more fame.
            let single = span.len() == 1 && !compact;
            let themed = if single {
                theme && item.popularity == 3 || firm && (item.popularity == 2 || kind)
            } else {
                theme && (item.popularity >= 2 || kind)
            };
            complete && (soundtrack || episode || themed || (whole && titled()))
                || (kind && whole && (titled() || any(&cues.episode)))
        }
        _ => {
            // "Friends Theme Song" is clear. "Friends Theme" can be anything.
            let follows = |cues: &[Span]| {
                outside(cues, span).any(|cue| {
                    cue.start == span.end && (soundtrack || text.slice(cue) == "theme song")
                })
            };
            // "In-game version" says nothing about a game called In.
            let word = text.slice(span);
            let telling = span.len() > 1 || (word.len() > 3 && !FILLERS.contains(&word));
            kind && telling && (soundtrack || episode || (whole && any(&cues.soundtrack)))
                || (span.start == 0
                    && (item.popularity >= 2 && follows(&cues.soundtrack)
                        || item.popularity == 3 && !performer && follows(&cues.firm)))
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
        && !cues.theme.iter().any(production)
        // Fans release songs about a series too, and usually put its name in brackets.
        && !text.mentions(FAN_RELEASE, &[])
        // Edits name the song first and the show after it.
        && (item.source == Source::Game || span.start == 0)
        && text.segments.iter().any(|segment| {
            !segment.bracketed
                && segment.span != span
                && !text
                    .slice(segment.span)
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b' ')
        });
    let fought =
        item.strength == 2 && !performer && (item.popularity >= 2 || kind) && near(&places);
    (named || fought).then_some(false)
}

/// Who published the upload, reduced to the names that performer goes by.
struct Channel {
    /// The name without words such as official. Immediate Music keeps its last word here.
    full: String,
    /// The main name first. "Kenshi Yonezu 米津玄師" also answers to each of its parts.
    names: Vec<String>,
    /// YouTube creates topic channels from released recordings.
    topic: bool,
    /// The channel says it is the performer's own.
    official: bool,
    /// A general word such as music or TV was removed, so the rest may only look like a performer.
    shortened: bool,
}

impl Channel {
    fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let topic = trimmed
            .strip_suffix(" - Topic")
            .or_else(|| trimmed.strip_suffix(" - トピック"));
        let mut name = key(topic.unwrap_or(trimmed));
        let (mut official, mut shortened) = (false, false);
        let mut full = None;
        loop {
            let own = [
                " official youtube channel",
                " official channel",
                " official",
                " vevo",
                " oficial",
                " officiel",
                " offiziell",
                " ufficiale",
                " 公式",
                " 公式チャンネル",
                " 公式youtubeチャンネル",
                " オフィシャル",
            ]
            .into_iter()
            .find_map(|suffix| name.strip_suffix(suffix))
            .or_else(|| name.strip_suffix("vevo"))
            .filter(|rest| !rest.is_empty());
            if let Some(rest) = own {
                name = rest.to_owned();
                official = true;
                continue;
            }
            let general = [" channel", " youtube", " tv", " hd", " hq", " music"]
                .into_iter()
                .find_map(|suffix| name.strip_suffix(suffix))
                .filter(|rest| !rest.is_empty());
            full.get_or_insert_with(|| name.clone());
            let Some(rest) = general else {
                break;
            };
            name = rest.to_owned();
            shortened = true;
        }
        let full = full.unwrap_or_else(|| name.clone());
        let mut names = vec![name.clone()];
        let mut add = |part: String| {
            if part.chars().count() >= 2 && !names.contains(&part) {
                names.push(part);
            }
        };
        add(full.clone());
        for part in raw.split(['/', '／', '|', '｜']) {
            add(key(part));
        }
        let native = |word: &&str| !word.is_ascii();
        if name.split(' ').any(|word| native(&word)) && name.split(' ').any(|word| word.is_ascii())
        {
            for native_part in [true, false] {
                let words: Vec<_> = name
                    .split(' ')
                    .filter(|word| native(word) == native_part)
                    .collect();
                add(words.join(" "));
            }
        }
        Self {
            full,
            names,
            topic: topic.is_some(),
            official,
            shortened: shortened && !official && topic.is_none(),
        }
    }

    fn name(&self) -> &str {
        &self.names[0]
    }

    /// LadyGagaVEVO and Lady Gaga are the same channel written differently.
    fn is(&self, performer: &str) -> bool {
        self.names.iter().any(|name| {
            name == performer
                || (name.len() >= 4
                    && (compact(name) == compact(performer)
                        || name.replace(' ', "") == performer.replace(' ', "")))
        })
    }
}

fn compact(name: &str) -> String {
    name.split(' ').filter(|word| *word != "the").collect()
}

/// "Listen if you like Ritt Momney" is a song by somebody else.
const COMPARED: &[&str] = &["if you like", "for fans of", "similar to", "sounds like"];

struct Performer {
    artist: Artist,
    /// The part of the title that names this performer.
    span: Option<Span>,
    uploader: bool,
    /// This performer decides what kind of song it is. Guests do not.
    lead: bool,
}

/// Find who performs the song. The uploader is stronger proof than a name in the title.
fn find_performers(text: &Text, uploader: &str, channel: &Channel) -> Vec<Performer> {
    let mut result: Vec<Performer> = Vec::new();
    let mentioned = text
        .segments
        .iter()
        .find(|segment| segment.names.iter().any(|name| channel.is(name)))
        .map(|segment| segment.span);
    // "The Residents' Voodoo Doll" starts with the name of the channel theresidents.
    let opening = text
        .segments
        .iter()
        .filter(|segment| !segment.bracketed)
        .find_map(|segment| {
            (1..=5.min(segment.span.len())).find_map(|size| {
                let name = text.slice(Span {
                    start: segment.span.start,
                    end: segment.span.start + size,
                });
                channel.is(name).then(|| reference::artist(name)).flatten()
            })
        });
    // A listener can be called Hunter. The performer says so or is widely known.
    let genuine = |artist: &Artist, name: &str| {
        !artist.ordinary
            || (artist.standing == 3 && name.len() > 2)
            || channel.topic
            || channel.official
            || mentioned.is_some()
    };
    let credited = reference::artist(&channel.full)
        .filter(|artist| genuine(artist, &channel.full))
        .or_else(|| {
            channel
                .names
                .iter()
                .find_map(|name| reference::artist(name))
                .filter(|artist| {
                    if channel.shortened {
                        !artist.ordinary && artist.standing >= 2
                    } else {
                        genuine(artist, channel.name())
                    }
                })
        })
        .or(opening)
        .or_else(|| {
            performers(uploader)
                .iter()
                .skip(1)
                .find_map(|name| reference::artist(name).filter(|artist| !artist.ordinary))
        });
    if let Some(artist) = credited {
        result.push(Performer {
            artist,
            span: mentioned,
            uploader: true,
            lead: true,
        });
    }
    let parts: Vec<_> = text
        .segments
        .iter()
        .filter(|segment| !segment.bracketed || segment.quoted)
        .collect();
    // "Jessie Reyez - Body Count" on her own channel is a song, not the band Body Count.
    let own_song = match parts.as_slice() {
        [first, second] => {
            let own = |segment: &Segment| segment.names.iter().any(|name| channel.is(name));
            match (own(first), own(second)) {
                (true, false) => Some(second.span),
                (false, true) => Some(first.span),
                _ => None,
            }
        }
        _ => None,
    };
    let compared: Vec<_> = text.find(COMPARED).collect();
    for (index, segment) in text.segments.iter().enumerate() {
        let part = text.slice(segment.span);
        // "Show of Hands" by Chris Brook is a song, not the band Show of Hands.
        let credits_another = segment.quoted
            && text
                .segments
                .get(index + 1)
                .is_some_and(|next| text.word(next.span.start) == "by");
        if credits_another || compared.iter().any(|span| segment.span.contains(*span)) {
            continue;
        }
        let first = parts.len() > 1 && parts[0].span == segment.span;
        for name in &segment.names {
            let Some(artist) = reference::artist(name) else {
                continue;
            };
            let uploader = channel.is(name);
            if uploader && result.iter().any(|known| known.uploader)
                || name == part && own_song == Some(segment.span)
            {
                continue;
            }
            if !uploader {
                // Heart or Bush needs its usual place before the song title to mean the band.
                if artist.ordinary && !(first && artist.standing == 3) {
                    continue;
                }
                // "Gallo - Wasted Youth" and "Wasted Youth" name a song, not the band Wasted Youth.
                let distinct = name.contains(' ') && !artist.phrase
                    || artist.categories.works_only() == artist.categories
                    || part.contains(&format!("by {name}"));
                if !first && !distinct && artist.standing < 2 {
                    continue;
                }
                // "Beauty & The Beat" does not feature The Beat, and official uploads put the
                // performer first. "Somebody - Crazy Town (Official Audio)" is a song.
                if !first
                    && artist.phrase
                    && !part.contains(&format!("by {name}"))
                    && (name != part && artist.standing < 3 || text.mentions(RELEASED_AS, &[]))
                {
                    continue;
                }
                if parts.len() == 1 && !segment.bracketed && name == part {
                    continue;
                }
            }
            result.push(Performer {
                artist,
                span: Some(segment.span),
                uploader,
                lead: uploader || (first && !artist.ordinary),
            });
            break;
        }
    }
    // "Vance Joy - Riptide" on the channel of a label or a stranger is still by Vance Joy.
    if mentioned.is_none()
        && let Some(own) = result.iter().position(|performer| performer.uploader)
    {
        let standing = result[own].artist.standing;
        let named = result
            .iter()
            .filter(|performer| performer.lead && !performer.uploader)
            .map(|performer| performer.artist.standing)
            .max();
        if named.is_some_and(|named| named > standing) {
            result.remove(own);
        } else if named != Some(standing) {
            for performer in &mut result {
                performer.lead = performer.uploader;
            }
        }
    }
    result.sort_by_key(|performer| !performer.uploader);
    result.truncate(3);
    result
}

/// A known song from a show.
struct Theme {
    origin: Origin,
    /// A Japanese performer sings the original.
    japanese: bool,
    /// The upload names that performer.
    credited: bool,
}

/// A song title and its performer identify a theme even when the upload never names the anime.
fn find_anime_song(
    text: &Text,
    channel: &Channel,
    shows: &[&Match],
    episode: bool,
) -> Option<Theme> {
    let mut best: Option<(Theme, (usize, bool, bool, u8))> = None;
    for start in 0..text.words.len() {
        let songs = reference::anime_songs_starting_with(text.word(start));
        if songs.is_empty() {
            continue;
        }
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
            let Some(segment) = text.segment(span) else {
                continue;
            };
            let placed =
                segment.span == span || size >= 3 || segment.names.iter().any(|part| part == name);
            // "米津玄師 KICK BACK" only adds the performer.
            let beside = if segment.span.start == span.start {
                Span {
                    start: span.end,
                    end: segment.span.end,
                }
            } else {
                Span {
                    start: segment.span.start,
                    end: if segment.span.end == span.end {
                        span.start
                    } else {
                        segment.span.start
                    },
                }
            };
            let beside = text.slice(beside);
            if !placed && beside.is_empty() {
                continue;
            }
            for song in songs.songs(name) {
                if !placed && !song.performers().any(|performer| performer == beside) {
                    continue;
                }
                let performer = song.performers().any(|performer| {
                    // Ikimono Gakari is also written Ikimonogakari.
                    let joined = performer.len() >= 8
                        && performer.contains(' ')
                        && text.segments.iter().any(|segment| {
                            segment.span != span
                                && segment.names.iter().any(|part| {
                                    !part.contains(' ') && *part == performer.replace(' ', "")
                                })
                        });
                    joined
                        || performer.len() >= 2
                            && (channel.is(performer)
                                || text.find(&[performer]).any(|other| {
                                    !other.overlaps(span)
                                        && (performer.contains(' ')
                                            || performer.len() >= 6
                                            || text.segments.iter().any(|segment| {
                                                segment.names.iter().any(|part| part == performer)
                                            }))
                                }))
                });
                // The game NieR: Automata has a track with the same name as an opening of the show.
                let show = shows.iter().any(|item| {
                    item.name == song.show && !item.span.overlaps(span) && (episode || !item.marked)
                });
                let weight = size + usize::from(performer && show);
                // Shows also play existing hits. Those stay with the performer who made them,
                // unless a Japanese act is best known for the scene, such as Zen Zen Zense.
                let borrowed = song.insert
                    && !show
                    && !song.performers().any(|performer| {
                        reference::artist(performer).is_some_and(|artist| {
                            artist.categories.contains(MusicCategory::Anime)
                                || (song.fame >= 6 && artist.language == Some(Language::Japanese))
                        })
                    });
                // One song can belong to several shows. The one it opens is its home.
                let rank = (weight, !song.insert, song.opening, song.fame);
                if (performer || show)
                    && !borrowed
                    && best.as_ref().is_none_or(|(_, known)| rank > *known)
                {
                    let theme = Theme {
                        origin: Origin {
                            category: MusicCategory::Anime,
                            name: song.show.to_owned(),
                        },
                        japanese: song.performers().any(|performer| {
                            reference::artist(performer)
                                .is_some_and(|artist| artist.language == Some(Language::Japanese))
                        }),
                        credited: performer,
                    };
                    best = Some((theme, rank));
                }
            }
        }
    }
    best.map(|(theme, _)| theme)
}

/// Words that describe a style or an upload without naming a song.
#[rustfmt::skip]
const NEUTRAL: &[&str] = &[
    "music", "song", "songs", "instrumental", "instrumentals", "official", "audio", "video",
    "original", "free", "no", "copyright", "royalty", "background", "relaxing", "chill", "epic",
    "best", "radio", "to", "study", "relax", "sleep", "and", "the", "for", "of", "a", "new", "old",
    "school", "classic", "modern", "style", "vibes", "vibe", "session", "ncs", "release", "beats",
    "hop", "beat", "smooth", "soft", "hard", "heavy", "dark", "deep", "progressive", "melodic",
    "indie", "alternative", "acoustic", "piano", "guitar", "orchestra", "solo", "female", "male",
    "vocal", "vocals", "upbeat", "sad", "happy", "emotional", "full", "version", "track", "single",
    "album", "ep", "lyrics", "lyric", "hd", "hq", "bass", "future", "tropical", "uk", "liquid",
    "minimal", "ambient", "cinematic", "fantasy", "celtic", "medieval", "2020", "2021", "2022",
    "2023", "2024", "2025", "2026",
];

/// Genre words count when a part of the title does nothing except describe the style.
fn described_genres(text: &Text, channel: &str) -> Categories {
    let mut result = Categories::default();
    // "Singer - Heavy Metal (Official Video)" is a song with that name.
    let released = text.mentions(FAN_RELEASE, &[]);
    let alone = text
        .segments
        .iter()
        .filter(|segment| !segment.bracketed)
        .count()
        == 1;
    for (index, segment) in text.segments.iter().enumerate() {
        let words = text.slice(segment.span);
        let genres = genre_categories(words);
        if genres.is_empty() {
            continue;
        }
        let bare = !words.split(' ').any(|word| {
            matches!(
                word,
                "music"
                    | "song"
                    | "songs"
                    | "mix"
                    | "beat"
                    | "beats"
                    | "instrumental"
                    | "style"
                    | "vibes"
            )
        });
        if released && bare && (index > 0 || alone) && !segment.bracketed {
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

/// "GOJO SONG" and "A Fortnite Song" are fan songs. "Opening Song" and "Saria's Song" are not.
fn fan_song(raw: &str, text: &Text) -> bool {
    const RELEASED: &[&str] = &[
        "theme",
        "opening",
        "ending",
        "insert",
        "credits",
        "credit",
        "main",
        "title",
        "full",
        "op",
        "ed",
        "closing",
        "intro",
        "outro",
        "original",
        "official",
        "character",
        "image",
        "battle",
        "boss",
        "menu",
        "trailer",
        "final",
        "love",
        "new",
        "old",
        "this",
        "the",
        "a",
        "my",
        "your",
        "our",
        "her",
        "his",
        "their",
        "video",
        "music",
        "theme song",
        "folk",
        "pop",
        "rock",
        "sad",
        "best",
        "lyric",
        "whole",
        "complete",
        "audio",
        "same",
        "last",
        "first",
        "next",
        "one",
        "wish",
        "birthday",
        "christmas",
        "drinking",
        "swan",
        "war",
        "country",
        "dance",
        "summer",
    ];
    let lower = raw.to_lowercase();
    if ["'s song", "’s song", "s' song"]
        .iter()
        .any(|own| lower.contains(own))
    {
        return false;
    }
    text.segments.iter().any(|segment| {
        let words: Vec<_> = text.slice(segment.span).split(' ').collect();
        words.len() >= 2
            && words[words.len() - 1] == "song"
            && !RELEASED.contains(&words[words.len() - 2])
    })
}

struct Reading<'a> {
    text: &'a Text,
    channel: &'a Channel,
    performers: &'a [Performer],
    /// Parts of the title that name a work or a performer.
    hidden: &'a [Span],
    /// Somebody known performs the song.
    known: bool,
    /// The title states a soundtrack, a theme or an episode song.
    musical: bool,
    /// The title states a soundtrack.
    scored: bool,
    /// The song comes from a game, a show or a film.
    work: bool,
    /// The performer of the song published it.
    original: bool,
}

/// Whether the upload is a clip, a talk, a list or a joke instead of one song.
fn not_a_song(track: &Track, reading: &Reading) -> bool {
    let (text, hidden) = (reading.text, reading.hidden);
    let song_context: Vec<_> = text.find(SONG_CONTEXT).collect();
    let says = |phrases: &[&str]| {
        text.find(phrases).any(|span| {
            !hidden.iter().any(|part| part.overlaps(span))
                && !song_context.iter().any(|part| part.overlaps(span))
        })
    };
    let number = |index: usize| text.word(index).bytes().all(|byte| byte.is_ascii_digit());
    let after = |names: &[&str], at_least: u32| {
        (1..text.words.len()).any(|index| {
            names.contains(&text.word(index - 1))
                && number(index)
                && text
                    .word(index)
                    .parse()
                    .is_ok_and(|count: u32| count >= at_least)
        })
    };
    // Soundtracks mention the episode or part they come from. A walkthrough only counts them.
    let counted = !reading.musical
        && (says(&["boss fight"])
            || after(&["episode", "ep"], 0)
            || (!reading.known && (after(&["part"], 4) || after(&["chapter", "mission"], 0))));
    let collected = says(&["openings", "endings", "osts"])
        && says(&["all", "every", "top", "best", "mix", "medley"])
        || after(&["openings", "endings"], 0)
        || COLLECTED.iter().any(|term| text.key.contains(term));
    // A preview ends before the song does. "Trailer music" and "scene music" are the song itself.
    let excerpt = !reading.scored
        && (says(&["movie clip", "movie clips"])
            || text.segments.iter().enumerate().any(|(index, segment)| {
                // Previews are also called "Concept Teaser 1" and "Teaser Video".
                let end = (segment.span.start + 1..=segment.span.end)
                    .rev()
                    .find(|end| !number(end - 1) && text.word(end - 1) != "video")
                    .unwrap_or(segment.span.end);
                let last = Span {
                    start: end - 1,
                    end,
                };
                let word = text.slice(last);
                // The quotes in ("Fury - Trailer 2" Music) split the note about a complete track.
                let scored = text.segments.get(index + 1).is_some_and(|next| {
                    matches!(text.word(next.span.start), "music" | "song" | "theme")
                });
                !scored
                    && !hidden.iter().any(|part| part.overlaps(last))
                    && (matches!(word, "trailer" | "teaser" | "preview" | "snippet")
                        || (word == "promo" && segment.span.len() == 1 && !segment.bracketed)
                        || (word == "scene"
                            && end == segment.span.end
                            && segment.span.len() >= 3
                            && !reading.musical))
            }));
    // Screen recordings are named after the moment they were made.
    let recorded = (0..text.words.len()).any(|index| text.word(index).len() >= 8 && number(index));
    let edits = text.find(&["edit", "edits"]).any(|span| {
        !hidden.iter().any(|part| part.overlaps(span))
            && !text.find(LABEL_EDITS).any(|part| part.overlaps(span))
    });
    let spoken = SPOKEN_JAPANESE
        .iter()
        .any(|word| track.title.contains(word));
    // The game is hidden with the other names, so it is looked up on its own.
    let played = !reading.scored && text.mentions(RHYTHM_GAMES, &[])
        || !reading.musical && text.mentions(&["audiosurf"], &[]);
    says(NOT_A_SONG)
        || counted
        || played
        || excerpt
        || recorded
        || collected
        || edits
        || spoken
        || (!reading.known && says(PROBABLY_NOT_A_SONG))
}

fn read_versions(track: &Track, reading: &Reading) -> (Versions, bool, bool) {
    let (text, hidden, channel) = (reading.text, reading.hidden, reading.channel);
    let mut versions = Versions::default();
    let uploader = Text::parse(&track.artist);
    let either =
        |phrases: &[&str]| text.mentions(phrases, hidden) || uploader.mentions(phrases, &[]);
    let phonk = either(PHONK);
    let own = reading
        .performers
        .iter()
        .any(|performer| performer.uploader);
    let inspired =
        text.mentions(&["inspired by"], hidden) && !text.mentions(&["from and inspired by"], &[]);
    // EmeraldAMVs joins the word, and Japanese edits are marked MAD.
    let joined = uploader.words.iter().enumerate().any(|(index, _)| {
        let word = uploader.word(index);
        word.len() > 4 && (word.ends_with("amv") || word.ends_with("amvs"))
            || !own && word.len() > 6 && (word.ends_with("news") || word.ends_with("newz"))
    });
    let mad = text.key.chars().any(is_cjk)
        && text
            .segments
            .iter()
            .any(|segment| segment.bracketed && text.slice(segment.span) == "mad");
    let edited = either(FAN_EDIT)
        || joined
        || mad
        || inspired
        || (!own && uploader.mentions(EDITORS, &[]))
        || PARODY_CHANNELS.contains(&channel.name());
    // YouTube creates topic channels from released music, so their titles are never talk or clips.
    if phonk || edited || (!channel.topic && not_a_song(track, reading)) {
        versions.insert(Version::FanEdits);
    }
    if either(ALTERED) {
        versions.insert(Version::Altered);
    }
    // "(piano)" and "(Main Theme Piano)" say what plays the theme.
    let instrument = text.segments.iter().any(|segment| {
        segment.bracketed
            && !segment.quoted
            && segment.span.len() <= 4
            && INSTRUMENTS.contains(&text.word(segment.span.end - 1))
    });
    let restyled = !reading.original
        && text.segments.iter().any(|segment| {
            (segment.span.start + 1..segment.span.end).any(|index| {
                matches!(text.word(index), "version" | "ver")
                    && (segment.span.start.max(index.saturating_sub(3))..index).any(|before| {
                        let style = Span {
                            start: before,
                            end: before + 1,
                        };
                        STYLES.contains(&text.slice(style))
                            && !hidden.iter().any(|part| part.overlaps(style))
                    })
            })
        });
    let arranged = !own
        && (ARRANGED.iter().any(|term| text.key.contains(term))
            || (reading.work
                && (instrument
                    || text.mentions(VOICES, hidden)
                    || text.mentions(PLAYED, hidden)
                    || uploader.mentions(INSTRUMENTS, &[]))));
    if arranged
        || text.mentions(COVER, hidden)
        || restyled
        || uploader.mentions(&["covers", "cover", "karaoke", "sheet music"], &[])
        || channel
            .names
            .iter()
            .any(|name| COVER_CHANNELS.contains(&name.as_str()))
    {
        versions.insert(Version::Covers);
    }
    // Lo-fi is a new version of a known song, except for performers who only make lo-fi.
    let background = reading.performers.iter().any(|performer| {
        performer
            .artist
            .categories
            .contains(MusicCategory::AmbientLoFi)
    });
    if text.mentions(REMIX, hidden)
        || (reading.known && !background && text.mentions(&["lofi", "lo fi"], hidden))
    {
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
    // Love Live, Long Live and How We Live end in the same word.
    let count = text.words.len();
    let live_ending = count > 2
        && text.word(count - 1) == "live"
        && !matches!(
            text.word(count - 2),
            "love" | "long" | "we" | "i" | "you" | "they" | "to" | "can" | "let" | "and"
        );
    if live_note || live_ending || text.mentions(LIVE, hidden) {
        versions.insert(Version::Live);
    }
    (versions, phonk, text.mentions(RAP, hidden))
}

/// The language the title says it is sung in, such as "Hindi version".
fn labelled_language(text: &Text) -> Option<Language> {
    let segments: Vec<_> = text
        .segments
        .iter()
        .map(|segment| text.slice(segment.span))
        .collect();
    song_language::labelled(&text.key, &segments)
}

fn read_language(
    track: &Track,
    text: &Text,
    label: Option<Language>,
    performers: &[Performer],
    work: bool,
) -> Option<Language> {
    label
        .or_else(|| {
            track
                .music_provenance
                .youtube_language
                .as_deref()
                .and_then(Language::from_code)
        })
        .or_else(|| {
            // A name inside a soundtrack title, such as "My Name", is a track and not a singer.
            performers
                .iter()
                .find(|performer| performer.uploader)
                .or(performers.iter().find(|_| !work))
                .and_then(|performer| performer.artist.language)
        })
        .or_else(|| song_language::scripted(&track.title))
        .or_else(|| song_language::worded(&text.key))
}

/// Read everything the title, uploader and description prove about a song.
pub(crate) fn read(track: &Track) -> Evidence {
    let online = track.video_id().is_some();
    let text = Text::parse(&track.title);
    let channel = Channel::parse(&track.artist);
    let performers = find_performers(&text, &track.artist, &channel);
    let mut evidence = Evidence {
        official: channel.topic || performers.iter().any(|performer| performer.uploader),
        ..Evidence::default()
    };
    for performer in &performers {
        // A featured guest does not change what kind of song it is.
        if evidence.categories.is_empty() || performer.lead {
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
    let theme = find_anime_song(&text, &channel, &shows, !cues.episode.is_empty());
    let sung_in_japanese = theme.as_ref().is_some_and(|theme| theme.japanese);
    // Released music on the channel of somebody the song does not list is a cover.
    let covered = channel.topic
        && performers.is_empty()
        && theme.as_ref().is_some_and(|theme| !theme.credited);
    let credited = theme.as_ref().is_some_and(|theme| theme.credited);
    let song = theme.map(|theme| theme.origin);
    let known_performer = performers.iter().any(|performer| {
        !performer.artist.categories.intersects(&[
            MusicCategory::GameSoundtracks,
            MusicCategory::Anime,
            MusicCategory::FilmTv,
        ])
    });
    // A film composer credited beside an ordinary phrase did not write for the game of that name.
    let composed = performers
        .iter()
        .any(|performer| performer.artist.categories.works_only() == performer.artist.categories);
    let unrelated = |item: &Match| {
        let related: &[MusicCategory] = match item.source {
            Source::Game => &[MusicCategory::GameSoundtracks],
            _ => &[MusicCategory::Anime, MusicCategory::FilmTv],
        };
        item.strength < 2
            && item.popularity < 2
            && composed
            && !performers
                .iter()
                .any(|performer| performer.artist.categories.intersects(related))
    };
    let mut accepted: Vec<(&Match, bool)> = titles
        .iter()
        .filter_map(|item| {
            // "Journey - Don't Stop Believin'" names the band, not the game.
            let person = performers.iter().any(|performer| {
                performer.span.is_some_and(|span| span == item.span)
                    || (performer.uploader && channel.is(text.slice(item.span)))
            });
            if person && !beside(&text, &cues.soundtrack, item.span) || unrelated(item) {
                return None;
            }
            proves(&text, &cues, item, known_performer).map(|certain| (item, certain))
        })
        .collect();
    // Naruto Shippuden is an anime first, although games use the same name.
    let adapted: Vec<_> = accepted
        .iter()
        .filter(|(item, _)| item.source == Source::Anime && !item.marked)
        .map(|(item, _)| (item.span, item.popularity))
        .collect();
    // "My Hero Academia: You're Next OST" is not the film You're Next.
    let shown: Vec<Span> = accepted
        .iter()
        .filter(|(item, _)| {
            item.source == Source::Anime && item.strength == 2 && item.popularity >= 2
        })
        .map(|(item, _)| item.span)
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
            // "One Piece Film Gold OST" is One Piece, not the film Gold.
            item.strength == 0 && item.span.start > 0,
            item.source == Source::Film && continues(&text, &shown, item.span),
            !together,
            !(beside(&text, &cues.soundtrack, item.span) || beside(&text, &cues.theme, item.span)),
            std::cmp::Reverse(item.span.len()),
            !named,
            item.source == Source::Game
                && adapted
                    .iter()
                    .any(|(span, popularity)| *span == item.span && *popularity >= item.popularity),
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
    let reading = Reading {
        text: &text,
        channel: &channel,
        performers: &performers,
        hidden: &hidden,
        known,
        musical: !cues.soundtrack.is_empty()
            || cues
                .episode
                .iter()
                .any(|cue| !shows.is_empty() || !GAME_SCENES.contains(&text.slice(*cue)))
            || !cues.firm.is_empty()
            || text.mentions(&["song", "songs"], &hidden),
        scored: !cues.soundtrack.is_empty(),
        work: themed || !accepted.is_empty() || composed,
        original: performers.iter().any(|performer| performer.uploader)
            && (credited || (!themed && accepted.is_empty())),
    };
    let (versions, phonk, rap) = read_versions(track, &reading);
    evidence.versions = versions;
    if covered {
        evidence.versions.insert(Version::Covers);
    }
    // Fans write their own songs about a character and name the series beside it.
    if online
        && !known
        && cues.soundtrack.is_empty()
        && cues.episode.is_empty()
        && fan_song(&track.title, &text)
    {
        evidence.versions.insert(Version::FanEdits);
    }
    let work = !themed && accepted.first().is_some_and(|(_, certain)| *certain);
    let label = labelled_language(&text);
    evidence.language = read_language(track, &text, label, &performers, work);

    if let Some(origin) = song {
        evidence.categories.insert(MusicCategory::Anime);
        evidence.mood = shows
            .iter()
            .find(|item| item.name == origin.name)
            .map_or(Mood::Any, |item| item.mood);
        evidence.origin = Some(origin);
    } else if let Some((item, certain)) = accepted.first() {
        // A film and a game can share a title. "Motion Picture Soundtrack" settles it.
        let states = |formal: &[&str]| text.find(formal).any(|term| !term.overlaps(item.span));
        let category = match item.source {
            Source::Game if states(FORMAL_FILM) => MusicCategory::FilmTv,
            Source::Film if states(FORMAL_GAME) => MusicCategory::GameSoundtracks,
            source => category_of(source),
        };
        evidence.tentative = !certain && !evidence.categories.contains(category);
        evidence.categories.insert(category);
        evidence.mood = item.mood;
        evidence.origin = Some(Origin {
            category,
            name: item.name.clone(),
        });
    }

    if !track.album.is_empty() || !track.music_provenance.youtube_description.is_empty() {
        read_supporting_text(track, !cues.soundtrack.is_empty(), &mut evidence, &channel);
    }
    if evidence.origin.is_some() && !performers.iter().any(|performer| performer.uploader) {
        evidence.categories = MusicCategory::WORKS
            .into_iter()
            .filter(|category| evidence.categories.contains(*category))
            .collect();
    }
    // Someone who composes for games and films wrote this theme for one of them.
    if let Some(origin) = evidence.origin.as_ref().filter(|_| !evidence.tentative) {
        let other: &[MusicCategory] = if origin.category == MusicCategory::GameSoundtracks {
            &[MusicCategory::Anime, MusicCategory::FilmTv]
        } else {
            &[MusicCategory::GameSoundtracks]
        };
        for category in other {
            evidence.categories.remove(*category);
        }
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
        } else if formal(FORMAL_GAME) || describes_game_music(&text) {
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
        let mut described = described_genres(&text, channel.name());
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

    // Performers often release their own songs in these languages, and shows are dubbed in English.
    let common = [
        Language::English,
        Language::Japanese,
        Language::Korean,
        Language::Chinese,
    ];
    evidence.translated = online
        && !performers.iter().any(|performer| performer.uploader)
        && label.is_some_and(|label| {
            let anime = evidence
                .origin
                .as_ref()
                .is_some_and(|origin| origin.category == MusicCategory::Anime);
            // "Gurenge (English Ver.)" is a fan dub when its own performer is not credited.
            let dubbed = label == Language::English && sung_in_japanese && performers.is_empty();
            let foreign = !common.contains(&label)
                && (anime
                    || performers.iter().any(|performer| {
                        performer
                            .artist
                            .language
                            .is_some_and(|original| original != label)
                    }));
            dubbed || foreign
        });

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

/// "Relaxing Video Game Music" describes a song. "The Power of Video Game Music" is a talk.
fn describes_game_music(text: &Text) -> bool {
    let videos: Vec<_> = text.find(NOT_A_THEME).collect();
    text.find(LOOSE_GAME).any(|span| {
        !videos.iter().any(|video| video.overlaps(span))
            && text.segment(span).is_some_and(|segment| {
                (segment.span.start..segment.span.end).all(|index| {
                    let word = text.word(index);
                    (span.start..span.end).contains(&index)
                        || NEUTRAL.contains(&word)
                        || FILLERS.contains(&word)
                        || word.bytes().all(|byte| byte.is_ascii_digit())
                })
            })
    })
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
    soundtrack: bool,
    evidence: &mut Evidence,
    channel: &Channel,
) {
    if evidence.origin.is_some() {
        return;
    }
    let description = short_description(track);
    let generated = channel.topic || description.starts_with("Provided to YouTube by");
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
                    && !channel.is(text.slice(item.span))
            })
            .max_by_key(|item| (item.span.len(), item.strength, item.popularity));
        if let Some(item) = best {
            let item = titles
                .iter()
                .find(|leader| {
                    item.source == Source::Film
                        && leader.source == Source::Anime
                        && leader.strength == 2
                        && continues(&text, &[leader.span], item.span)
                })
                .unwrap_or(item);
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
            find_anime_song(&title, channel, &shows, !cues.episode.is_empty())
                .map(|theme| theme.origin)
        });
        if let Some(origin) = song.flatten() {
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
            || trusted && describes_game_music(&text)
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
        LOOSE_GAME,
        LOOSE_THEME,
        NOT_A_THEME,
        PARODY_CHANNELS,
        EDITORS,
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
        GAME_SCENES,
        RHYTHM_GAMES,
        FAN_RELEASE,
        RELEASED_AS,
        PLAYED,
        INSTRUMENTS,
        GAME_PLACES,
        STYLES,
        COMPARED,
        COVER_CHANNELS,
        VOICES,
    ]
    .into_iter()
    .flatten()
    .copied()
}
