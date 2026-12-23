//! Bardwidth v0.22.0 | Song languages from titles, artists and YouTube audio details.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

macro_rules! languages {
    ($($name:ident, $label:literal, $codes:literal, $terms:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub enum Language { $($name),* }

        impl Language {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            pub fn label(self) -> &'static str {
                match self { $(Self::$name => $label),* }
            }

            fn codes(self) -> &'static str {
                match self { $(Self::$name => $codes),* }
            }

            /// Words that name this language in its own titles or in English ones.
            fn terms(self) -> impl Iterator<Item = &'static str> {
                match self { $(Self::$name => $terms),* }.split('|')
            }
        }
    };
}

// Hindi comes early because its covers are the ones most often mixed into search results.
languages! {
    English, "English", "en", "english|ingles|anglais|englisch|inglese|eng";
    Japanese, "Japanese", "ja", "japanese|japones|japonais|japanisch|giapponese|jepang|日本語|jpn|jp";
    Korean, "Korean", "ko", "korean|coreano|coreen|koreanisch|한국어|kor";
    Chinese, "Chinese", "zh yue cmn wuu nan", "chinese|mandarin|cantonese|chino|chinois|中文|国语|國語|粤语|粵語|chn";
    Spanish, "Spanish", "es", "spanish|espanol|castellano|latino|espagnol|spanisch|spagnolo|esp";
    Portuguese, "Portuguese", "pt", "portuguese|portugues|pt br|ptbr|brasileiro|portugais";
    French, "French", "fr", "french|francais|francaise|frances|franzosisch|francese|vf";
    German, "German", "de", "german|deutsch|deutsche|aleman|allemand|tedesco";
    Italian, "Italian", "it", "italian|italiano|italiana|italien|ita";
    Russian, "Russian", "ru", "russian|ruso|russe|russisch|русский|русская|русском|русски|rus";
    Ukrainian, "Ukrainian", "uk", "ukrainian|українська|українською|ucraniano";
    Polish, "Polish", "pl", "polish|polski|polska|polsku|polaco";
    Turkish, "Turkish", "tr", "turkish|turkce|turco|turc";
    Arabic, "Arabic", "ar", "arabic|arabe|arab|عربي|العربية|بالعربي";
    Persian, "Persian", "fa", "persian|farsi|iranian|فارسی";
    Hebrew, "Hebrew", "he iw", "hebrew|hebreo|עברית";
    Greek, "Greek", "el", "greek|griego|ελληνικα";
    Hindi, "Hindi & Urdu", "hi ur bho", "hindi|urdu|bollywood|bhojpuri|हिंदी|हिन्दी|اردو";
    Punjabi, "Punjabi", "pa", "punjabi|panjabi|ਪੰਜਾਬੀ";
    Tamil, "Tamil", "ta", "tamil|kollywood|தமிழ்";
    Telugu, "Telugu", "te", "telugu|tollywood|తెలుగు";
    Malayalam, "Malayalam", "ml", "malayalam|മലയാളം";
    Kannada, "Kannada", "kn", "kannada|ಕನ್ನಡ";
    Bengali, "Bengali", "bn as", "bengali|bangla|বাংলা";
    Marathi, "Marathi & Gujarati", "mr gu", "marathi|gujarati|मराठी|ગુજરાતી";
    Indonesian, "Indonesian & Malay", "id ms jv su", "indonesian|bahasa|indo|malay|melayu|jawa";
    Thai, "Thai", "th", "thai|ไทย";
    Vietnamese, "Vietnamese", "vi", "vietnamese|viet|tieng viet";
    Filipino, "Filipino", "tl fil ceb", "tagalog|filipino|pinoy|bisaya";
    Romanian, "Romanian", "ro", "romanian|romana|rumano";
    Serbian, "Serbian & Croatian", "sr hr bs sl mk", "serbian|croatian|bosnian|srpski|hrvatski";
    Hungarian, "Hungarian", "hu", "hungarian|magyar|magyarul|hungaro";
    Czech, "Czech & Slovak", "cs sk", "czech|slovak|cesky|cestina|slovensky";
    Dutch, "Dutch", "nl af", "dutch|nederlands|nederlandse|holandes";
    Nordic, "Nordic languages", "sv no nb nn da fi is", "swedish|norwegian|danish|finnish|icelandic|svenska|norsk|dansk|suomi|suomeksi";
}

/// A country names a language only beside a term such as version. A concert there proves nothing.
const COUNTRIES: &[(&str, Language)] = &[
    ("indonesia", Language::Indonesian),
    ("malaysia", Language::Indonesian),
    ("korea", Language::Korean),
    ("thailand", Language::Thai),
    ("vietnam", Language::Vietnamese),
    ("brasil", Language::Portuguese),
];

/// A word that says the recording itself uses the language named beside it.
#[rustfmt::skip]
const VERSION_TERMS: &[&str] = &[
    "version", "ver", "vers", "versi", "versao", "versione", "versiyon", "wersja", "cover",
    "covers", "dub", "dubbed", "dublado", "doblaje", "fandub", "song", "songs", "opening",
    "ending", "op", "ed", "remix", "rap", "vocal", "vocals", "sung", "language", "adaptation",
    "adaptacion", "кавер", "версия", "cover version", "audio", "mix", "kavar", "gana", "gaana",
    "medley", "mashup", "amv", "lofi", "ost", "theme", "lyrical", "singing", "sings", "sing",
];
/// Translations shown on screen say nothing about the vocals.
#[rustfmt::skip]
const TRANSLATION_TERMS: &[&str] = &[
    "sub", "subs", "subbed", "subtitle", "subtitles", "subtitled", "subtitulado", "subtitulada",
    "legendado", "legendas", "lyric", "lyrics", "letra", "paroles", "translation", "translated",
    "traduccion", "traducao", "traduction", "lirik", "terjemahan", "romaji", "romanized", "cc",
    "sottotitoli", "untertitel", "vietsub", "karaoke", "transcription", "meaning", "rom", "kan",
];

impl Language {
    /// Accept the short code used by the reference tables and full YouTube language tags.
    pub(crate) fn from_code(code: &str) -> Option<Self> {
        let base = code.split(['-', '_']).next()?.to_ascii_lowercase();
        if base.is_empty() {
            return None;
        }
        Self::ALL
            .iter()
            .copied()
            .find(|language| language.codes().split(' ').any(|known| known == base))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageMode {
    #[default]
    Any,
    Only,
    Except,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguagePreferences {
    pub mode: LanguageMode,
    pub languages: BTreeSet<Language>,
}

impl LanguagePreferences {
    pub(crate) fn active(&self) -> bool {
        self.mode != LanguageMode::Any && !self.languages.is_empty()
    }

    /// Instrumental and unlabelled songs stay available until their audio proves a language.
    pub(crate) fn allows(&self, language: Option<Language>) -> bool {
        let Some(language) = language.filter(|_| self.active()) else {
            return true;
        };
        self.languages.contains(&language) == (self.mode == LanguageMode::Only)
    }

    pub(crate) fn summary(&self) -> String {
        if !self.active() {
            return "Any language".into();
        }
        let names: Vec<_> = self
            .languages
            .iter()
            .take(2)
            .map(|language| language.label())
            .collect();
        let extra = self.languages.len().saturating_sub(2);
        let suffix = if extra == 0 {
            String::new()
        } else {
            format!(" and {extra} more")
        };
        let prefix = if self.mode == LanguageMode::Only {
            "Only"
        } else {
            "No"
        };
        format!("{prefix} {}{suffix}", names.join(", "))
    }
}

/// Read a label such as "Hindi version" or "cover en español" from normalized title words.
pub(crate) fn labelled(title: &str, segments: &[&str]) -> Option<Language> {
    let words: Vec<_> = title.split(' ').collect();
    for pair in words.windows(2) {
        for (term, version) in [(pair[0], pair[1]), (pair[1], pair[0])] {
            if matches!(
                version,
                "version" | "ver" | "versi" | "versao" | "cover" | "dub"
            ) && let Some((_, language)) = COUNTRIES.iter().find(|(name, _)| *name == term)
            {
                return Some(*language);
            }
        }
    }
    // The part of the title each word belongs to.
    let parts: Vec<usize> = segments
        .iter()
        .enumerate()
        .flat_map(|(index, segment)| std::iter::repeat_n(index, segment.split(' ').count()))
        .collect();
    // Where each word starts, so a term is compared in place.
    let starts: Vec<usize> = words
        .iter()
        .scan(0, |next, word| {
            let start = *next;
            *next += word.len() + 1;
            Some(start)
        })
        .collect();
    for language in Language::ALL.iter().copied() {
        for term in language.terms() {
            let size = term.split(' ').count();
            // "OP) [Eng/Rom Lyrics]" is a translation. ENG only describes words beside it.
            let short = term.is_ascii() && term.len() <= 4;
            for (start, offset) in starts.iter().enumerate() {
                let rest = &title[*offset..];
                let complete = rest
                    .strip_prefix(term)
                    .is_some_and(|after| after.is_empty() || after.starts_with(' '));
                if !complete {
                    continue;
                }
                let word = |index: Option<usize>| {
                    index
                        .filter(|index| !short || parts.get(*index) == parts.get(start))
                        .and_then(|index| words.get(index).copied())
                };
                // "OP 2 English" leaves a number between the term and the language.
                let mut previous = start.checked_sub(1);
                while let Some(index) = previous
                    && words[index].bytes().all(|byte| byte.is_ascii_digit())
                {
                    previous = index.checked_sub(1);
                }
                let before = word(previous);
                let earlier = word(previous.and_then(|index| index.checked_sub(1)));
                let after = word(Some(start + size));
                let later = word(Some(start + size + 1));
                let near = |terms: &[&str]| {
                    [before, after]
                        .into_iter()
                        .flatten()
                        .any(|word| terms.contains(&word))
                };
                if near(TRANSLATION_TERMS)
                    || later.is_some_and(|word| matches!(word, "sub" | "subs" | "subtitles"))
                {
                    continue;
                }
                let preposition = before.is_some_and(|word| {
                    matches!(word, "in" | "en" | "em" | "auf" | "na" | "на" | "по" | "po")
                });
                // "Hindi love song" and "Hindi sad cover" leave one word between them.
                let version = near(VERSION_TERMS)
                    || (preposition && earlier.is_some_and(|word| VERSION_TERMS.contains(&word)))
                    || (after.is_some_and(|word| {
                        matches!(
                            word,
                            "love" | "sad" | "romantic" | "lofi" | "rap" | "dubbed"
                        )
                    }) && later.is_some_and(|word| {
                        matches!(word, "song" | "songs" | "cover" | "version" | "mix")
                    }));
                // Short codes such as ITA or ENG need a version term beside them.
                let alone = term.chars().count() > 4 && segments.contains(&term);
                if version || (preposition && term.chars().count() > 4) || alone {
                    return Some(language);
                }
            }
        }
    }
    None
}

/// Most of a title written in one script normally means the song uses that language.
pub(crate) fn scripted(title: &str) -> Option<Language> {
    const TRANSLATED: &[&str] = &[
        "가사",
        "해석",
        "자막",
        "번역",
        "발음",
        "듣기",
        "和訳",
        "日本語字幕",
        "歌詞",
        "歌词",
        "翻译",
        "字幕",
        "แปล",
        "ซับ",
        "مترجم",
        "ترجمة",
        "перевод",
        "субтитр",
        "текст",
        "vietsub",
    ];
    if TRANSLATED.iter().any(|term| title.contains(term)) {
        return None;
    }
    let mut counts = std::collections::BTreeMap::<Language, usize>::new();
    let (mut letters, mut han, mut kana) = (0_usize, 0_usize, 0_usize);
    for character in title.chars() {
        if character.is_alphabetic() {
            letters += 1;
        }
        let language = match character {
            '\u{3040}'..='\u{30ff}' if character != '・' && character != 'ー' => {
                kana += 1;
                continue;
            }
            '\u{3400}'..='\u{9fff}' => {
                han += 1;
                continue;
            }
            '\u{ac00}'..='\u{d7a3}' => Language::Korean,
            '\u{0900}'..='\u{097f}' => Language::Hindi,
            '\u{0980}'..='\u{09ff}' => Language::Bengali,
            '\u{0a00}'..='\u{0a7f}' => Language::Punjabi,
            '\u{0a80}'..='\u{0aff}' => Language::Marathi,
            '\u{0b80}'..='\u{0bff}' => Language::Tamil,
            '\u{0c00}'..='\u{0c7f}' => Language::Telugu,
            '\u{0c80}'..='\u{0cff}' => Language::Kannada,
            '\u{0d00}'..='\u{0d7f}' => Language::Malayalam,
            '\u{0e00}'..='\u{0e7f}' => Language::Thai,
            '\u{0590}'..='\u{05ff}' => Language::Hebrew,
            '\u{0370}'..='\u{03ff}' => Language::Greek,
            'і' | 'ї' | 'є' | 'ґ' | 'І' | 'Ї' | 'Є' | 'Ґ' => Language::Ukrainian,
            '\u{0400}'..='\u{04ff}' => Language::Russian,
            'ٹ' | 'ڈ' | 'ڑ' | 'ے' | 'ں' => Language::Hindi,
            'پ' | 'چ' | 'ژ' | 'گ' => Language::Persian,
            '\u{0600}'..='\u{06ff}' => Language::Arabic,
            'ơ' | 'ư' | 'đ' | 'Ơ' | 'Ư' | 'Đ' | '\u{1ea0}'..='\u{1ef9}' => {
                Language::Vietnamese
            }
            _ => continue,
        };
        *counts.entry(language).or_default() += 1;
    }
    // Kana settles whether Chinese characters belong to a Japanese title.
    if kana >= 2 && (kana + han) * 5 >= letters * 2 {
        return Some(Language::Japanese);
    }
    let special = |language| counts.get(&language).copied().unwrap_or(0);
    if special(Language::Ukrainian) > 0 && special(Language::Russian) > 0 {
        return Some(Language::Ukrainian);
    }
    if special(Language::Hindi) > 0 && special(Language::Arabic) > 0 {
        return Some(Language::Hindi);
    }
    if special(Language::Persian) > 0 && special(Language::Arabic) > 0 {
        return Some(Language::Persian);
    }
    let (&language, &count) = counts.iter().max_by_key(|(_, count)| **count)?;
    let enough = if language == Language::Vietnamese {
        count >= 3
    } else {
        count >= 3 && count * 5 >= letters * 2
    };
    enough.then_some(language)
}

/// Two distinctive words are needed because single words are shared between languages.
pub(crate) fn worded(title: &str) -> Option<Language> {
    const WORDS: &[(Language, &str)] = &[
        (
            Language::Hindi,
            "tere|tera|teri|mere|mera|meri|dil|pyaar|pyar|ishq|tum|tumhe|hai|hain|nahi|nahin|kya|hum|humko|jaan|jaane|sajna|mohabbat|zindagi|yaar|kabhi|aashiqui|bewafa|sanam|saath|raat|aankhon|dard|khuda|tujhe|mujhe|mainu|hoon|jaana|dhadkan|gaana|gaane",
        ),
        (
            Language::Punjabi,
            "munda|kudi|jatt|sohniye|vich|nachde|gabru|mundeya|kudiye|tenu|jatta|sohne|ankhiyan",
        ),
        (
            Language::Spanish,
            "el|los|las|una|corazon|cancion|eres|contigo|quiero|vida|noche|conmigo|siempre|nunca|como|donde|porque|letra|mejor|estoy|tengo|amor|solo|mi|sin|oficial|vivo",
        ),
        (
            Language::Portuguese,
            "voce|nao|coracao|saudade|meu|minha|pra|clipe|ao|dvd|comigo|amor|letra|oficial|gente|tudo|agora|mulher|noite|paixao|sertanejo|pagode",
        ),
        (
            Language::French,
            "je|les|une|mon|pour|dans|avec|clip|officiel|paroles|amour|coeur|toi|moi|nuit|sans|quand|elle|suis|jamais|toujours|vie",
        ),
        (
            Language::German,
            "ich|und|der|die|das|nicht|mein|dein|liebe|herz|offizielles|musikvideo|wir|ein|eine|leben|nacht|wenn|fur|auf|mit",
        ),
        (
            Language::Italian,
            "il|della|che|sono|testo|ufficiale|amore|cuore|vita|notte|senza|tutto|quando|perche|di|non|con",
        ),
        (
            Language::Indonesian,
            "lirik|lagu|cinta|aku|kamu|kau|yang|tak|bisa|hati|untuk|jangan|dengan|ini|itu|rindu|kasih|sayang|terbaru",
        ),
        (
            Language::Turkish,
            "ask|seni|bir|sarki|sozleri|gibi|benim|sevgilim|beni|canim|yalan|kalbim|official klip",
        ),
        (
            Language::Polish,
            "nie|jest|milosc|moja|moje|teledysk|zycie|serce|piosenka|oficjalny",
        ),
        (
            Language::Filipino,
            "ang|ng|mga|ako|ikaw|mahal|pag|ibig|ko|sayo|lang|puso|sana|kita",
        ),
        (
            Language::Romanian,
            "iubire|inima|mea|manele|videoclip|viata|dragoste|sunt|pentru",
        ),
    ];
    let words: BTreeSet<_> = title.split(' ').collect();
    let mut best = None;
    for (language, terms) in WORDS {
        let hits = terms.split('|').filter(|term| words.contains(term)).count();
        if hits >= 2 && best.is_none_or(|(_, count)| hits > count) {
            best = Some((*language, hits));
        }
    }
    best.map(|(language, _)| language)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music_reference::key;

    fn label(title: &str) -> Option<Language> {
        let words = key(title);
        let parts: Vec<_> = title
            .split(['(', ')', '[', ']', '|', '-'])
            .map(key)
            .collect();
        labelled(
            &words,
            &parts.iter().map(String::as_str).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn version_labels_name_the_vocal_language() {
        for (title, expected) in [
            (
                "Demon Slayer Opening Song - Gurenge (Hindi Version) Cover",
                Language::Hindi,
            ),
            ("GURENGE - HINDI COVER ⚜||DEMON SLAYER", Language::Hindi),
            (
                "Gurenge Demon Slayer Opening-1 Hindi Cover",
                Language::Hindi,
            ),
            ("Blue Bird (Hindi)", Language::Hindi),
            ("Naruto Opening 3 Tamil version", Language::Tamil),
            ("Unravel cover en español", Language::Spanish),
            (
                "Unravel - Tokyo Ghoul (Versión en Español)",
                Language::Spanish,
            ),
            ("Renai Circulation versi Indonesia", Language::Indonesian),
            ("Idol (German Version)", Language::German),
            ("Silhouette ENGLISH COVER", Language::English),
            ("Blue Bird на русском", Language::Russian),
            ("Sadness and Sorrow em português", Language::Portuguese),
        ] {
            assert_eq!(label(title), Some(expected), "{title}");
        }
        for title in [
            "LiSA - ADAMAS 【ENG Sub】",
            "Kuzu no Honkai Ending Full (ENG SUB)",
            "Lemon Kenshi Yonezu English Lyrics",
            "Unravel Sub Español",
            "Spanish Flea",
            "The Italian Job Soundtrack",
            "Turkish March - Mozart",
            "Lost in Japan",
            "Live in Thailand",
            "Eng",
        ] {
            assert_eq!(label(title), None, "{title}");
        }
    }

    #[test]
    fn scripts_and_distinctive_words_identify_unlabelled_titles() {
        for (title, expected) in [
            ("紅蓮華 フル 歌ってみた", Some(Language::Japanese)),
            ("तुम ही हो", Some(Language::Hindi)),
            ("아이유 밤편지", Some(Language::Korean)),
            ("Кино Группа крови", Some(Language::Russian)),
            ("Океан Ельзи Обійми", Some(Language::Ukrainian)),
            ("Sơn Tùng Chúng Ta Của Hiện Tại", Some(Language::Vietnamese)),
            ("Adele Hello 가사 해석", None),
            ("紅蓮華", None),
            ("Pokémon Theme", None),
            ("Bohemian Rhapsody", None),
        ] {
            assert_eq!(scripted(title), expected, "{title}");
        }
        assert_eq!(worded(&key("Tum Hi Ho Tera Dil")), Some(Language::Hindi));
        assert_eq!(
            worded(&key("Quiero vivir contigo")),
            Some(Language::Spanish)
        );
        assert_eq!(
            worded(&key("Meu coração ao vivo")),
            Some(Language::Portuguese)
        );
        assert_eq!(worded(&key("El Scorcho")), None);
        assert_eq!(worded(&key("Die For You")), None);
    }

    #[test]
    fn preferences_keep_unknown_songs_and_respect_both_modes() {
        let mut preferences = LanguagePreferences::default();
        assert!(preferences.allows(Some(Language::Hindi)));
        preferences.mode = LanguageMode::Except;
        assert!(
            preferences.allows(Some(Language::Hindi)),
            "an empty list hides nothing"
        );
        preferences.languages.insert(Language::Hindi);
        assert!(!preferences.allows(Some(Language::Hindi)));
        assert!(preferences.allows(Some(Language::Japanese)));
        assert!(preferences.allows(None));
        assert_eq!(preferences.summary(), "No Hindi & Urdu");
        preferences.mode = LanguageMode::Only;
        preferences.languages = [Language::English, Language::Japanese].into();
        assert!(!preferences.allows(Some(Language::Hindi)));
        assert!(preferences.allows(Some(Language::Japanese)));
        assert!(preferences.allows(None));
        assert_eq!(preferences.summary(), "Only English, Japanese");
    }

    #[test]
    fn youtube_language_tags_share_one_choice() {
        for (code, expected) in [
            ("en-US", Some(Language::English)),
            ("hi", Some(Language::Hindi)),
            ("ur", Some(Language::Hindi)),
            ("zh-Hans", Some(Language::Chinese)),
            ("pt-BR", Some(Language::Portuguese)),
            ("iw", Some(Language::Hebrew)),
            ("fil", Some(Language::Filipino)),
            ("und", None),
            ("", None),
        ] {
            assert_eq!(Language::from_code(code), expected, "{code}");
        }
        let saved = serde_json::to_string(&LanguagePreferences {
            mode: LanguageMode::Except,
            languages: [Language::Hindi].into(),
        })
        .unwrap();
        assert_eq!(saved, r#"{"mode":"Except","languages":["Hindi"]}"#);
        assert_eq!(
            serde_json::from_str::<LanguagePreferences>("{}").unwrap(),
            LanguagePreferences::default()
        );
    }
}
