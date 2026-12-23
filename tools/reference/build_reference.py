#!/usr/bin/env python3
"""Bardwidth v0.22.0 | Build the offline music reference from pinned open data.

Run this only to refresh data/reference. The app reads the finished tables and never
downloads them. Every source is pinned to a commit or a checksum, so the same inputs
always give the same tables.

    python3 tools/reference/build_reference.py --cache /tmp/bardwidth-reference
"""

from __future__ import annotations

import argparse
import collections
import csv
import gzip
import hashlib
import io
import json
import re
import sqlite3
import subprocess
import unicodedata
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CURATED = Path(__file__).resolve().parent / "curated"
OUTPUT = ROOT / "data" / "reference"

RELEASES = {
    "anime.json": (
        "https://github.com/manami-project/anime-offline-database/releases/download/"
        "2026-27/anime-offline-database-minified.json",
        "395be786fb2f98f1fca9e963911b9332110098a080e7e2569902bbc5641d1a41",
    ),
    "steamdb.json.gz": (
        "https://github.com/leinstay/steamdb/releases/download/2026-12-21/steamdb.min.json.gz",
        "493a5a2f95ec196e62c096be2dd8cec7d69395de3ea2970ceedc5a0fe790dc44",
    ),
}
REPOSITORIES = {
    "libretro": (
        "libretro/libretro-database",
        "f6732281e42e95caf5020b216f0af47234945901",
        ["metadat/no-intro", "metadat/redump"],
    ),
    "titledb": (
        "blawar/titledb",
        "d424690446eec6f4484209b9a1c067c7f7511398",
        ["US.en.json", "JP.ja.json"],
    ),
    "amq": (
        "xSardine/AMQ-Artists-DB",
        "1964e0fde902f869524b3b099705da17d1ac2273",
        ["backEnd/app/data/Enhanced-AMQ-Database.sample.db"],
    ),
    "wikibio": (
        "DavidGrangier/wikipedia-biography-dataset",
        "d0d6c789815142dcfb88a97f9fe9ed3dcd02ffcd",
        ["."],
    ),
    "movies": (
        "prust/wikipedia-movie-data",
        "cef043a7263498604cd4b26feb84af059a950391",
        ["movies.json"],
    ),
    "productions": (
        "Flightmussy/filmmap-dataset",
        "2e12b200d65b90626f003fe358c2e2f68fafd753",
        ["productions.csv"],
    ),
}

# --------------------------------------------------------------------------- names

FOLD = {
    "ß": "ss", "æ": "ae", "œ": "oe", "ø": "o", "ł": "l", "đ": "d", "ı": "i", "þ": "th",
    "ð": "d", "ħ": "h", "ŧ": "t", "ĸ": "k", "ŋ": "n", "ſ": "s", "ơ": "o", "ư": "u",
    "ș": "s", "ț": "t",
}
APOSTROPHES = set("'’‘`´ʼ＇′")


# Stage names such as A$AP Rocky, P!nk and THE IDOLM@STER use these in place of letters.
STYLED = {"$": "s", "!": "i", "@": "a"}


# Letters drawn as mathematical, circled or small capital symbols still spell ordinary words.
LETTERLIKE = dict(zip(
    "ℬℰℱℋℐℒℳℛℯℊℴℭℌℑℜℨℂℍℕℙℚℝℤℎᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘʀꜱᴛᴜᴠᴡʏᴢ",
    "befhilmregochirzchnpqrzhabcdefghijklmnoprstuvwyz",
    strict=True,
))
LETTER_BLOCKS = [
    (0x1D400, 0x1D6A3), (0x24B6, 0x24E9), (0x1F130, 0x1F149), (0x1F150, 0x1F169), (0x1F170, 0x1F189),
]


def plain(character: str) -> str:
    code = ord(character)
    if 0xFF01 <= code <= 0xFF5E:
        return chr(code - 0xFEE0)
    for first, last in LETTER_BLOCKS:
        if first <= code <= last:
            return chr(ord("a") + (code - first) % 26)
    if 0x1D7CE <= code <= 0x1D7FF:
        return chr(ord("0") + (code - 0x1D7CE) % 10)
    if 0x1D2C <= code <= 0x1D6A:
        return " "
    return LETTERLIKE.get(character, character)


def key(text: str) -> str:
    """Match src/music_reference.rs. Both sides must fold a name to the same words."""
    out = []
    for index, character in enumerate(text):
        character = plain(character)
        if character in STYLED:
            before = index > 0 and text[index - 1].isalpha()
            after = index + 1 < len(text) and text[index + 1].isalpha()
            styled = before or after or (index > 0 and text[index - 1] == "$") if character == "$" else before and after
            out.append(STYLED[character] if styled else " ")
            continue
        for c in character.lower():
            code = ord(c)
            if c in APOSTROPHES or 0x300 <= code <= 0x36F:
                continue
            if c == "&":
                out.append(" and ")
            elif c == "×":
                out.append(" x ")
            elif c in FOLD:
                out.append(FOLD[c])
            elif 0xC0 <= code <= 0x17F or 0x1E00 <= code <= 0x1EFF:
                base = unicodedata.normalize("NFD", c)[0]
                out.append(FOLD.get(base, base) if base.isalnum() else " ")
            else:
                out.append(c if c.isalnum() else " ")
    return " ".join("".join(out).split())


def is_cjk(c: str) -> bool:
    code = ord(c)
    return 0x3040 <= code <= 0x30FF or 0x3400 <= code <= 0x9FFF or code in (0x3005, 0x3006)


def is_supported(name_key: str) -> bool:
    """Keep Latin, Japanese, Chinese and Korean names. Those are the scripts titles use."""
    return bool(name_key) and all(
        ord(c) < 0x250 or is_cjk(c) or 0xAC00 <= ord(c) <= 0xD7A3 for c in name_key
    )


def title_case(name_key: str) -> str:
    return " ".join(word[:1].upper() + word[1:] for word in name_key.split(" "))


# Explicit titles are left out of every table, because the app may look up any name in them.
EXPLICIT = re.compile(
    r"\b(hentai|futa|futanari|milf(?!ord)\w*|porn\w*|nsfw|erotic\w*|ecchi|boobs?|boobies|tits|titty|titties|puss(?:y|ies)|cums?|cumming|"
    r"cumshot|cumverse|cocks?|big dick|dicks|orgasms?|bdsm|fetish|femdom|sluts?|whores?|fuck\w*|blow ?jobs?|hand ?jobs?|masturbat\w*|"
    r"penis\w*|vagina\w*|gangbang|rape|rapist|incest|nudes?|horny|sex|sexy|sexual|lewd|waifus?|succubus|succubi|strippers?|"
    r"strip poker|onlyfans|hitler\w*|nazi girl|swastika|kkk|femboys?|ahegao|oppai|threesome|deepthroat|dildo\w*|brothel|bondage|"
    r"hookers?|naked girls?|adults only|suicide note|feminazis?|niggers?|faggots?|cunts?|molest\w*|orgy|orgies|wank(?:ing|ers?)|"
    r"jerk(?:ing)? off|kill yourself|prostitutes?|semen)\b"
)
# Films use these words in ordinary titles. Games with them are nearly always made for adults.
ADULT_GAMES = re.compile(
    r"\b(lusts?|lustful|busty|kinky|harems?|lolis?|lolitas?|naughty(?! bear)|seductions?|seduce[ds]?|seducing|strip|panty|panties|"
    r"perverts?|uncensored|playboy|mistress(?:es)?|slaves?(?! zero)|virgins?|undress\w*|temptations?|breasts?|cuckold\w*|"
    r"step ?moms?|step ?sisters?|lingerie|topless|nymphomaniacs?|pheromones?|aphrodisiacs?|bikinis?(?! bottom)|bitch\w*|anal|"
    r"nipples?|sperm\w*|spank(?:ing|ed|ers?)?|peeping|underwear|escort girls?|sugar daddy)\b"
)
# A title made only of these words describes an upload more often than it names a work.
UPLOAD_WORDS = set(
    """visualizer visualiser audio video videos music song songs lyrics lyric official remix remixes cover covers mix live extended loop
    loops hd hq 4k 8k 720p 1080p 1440p 2160p 60fps uhd hdr trailer teaser clip clips intro outro original version karaoke
    instrumental piano guitar orchestra orchestral
    choir epic sad happy chill relaxing ambient nightcore slowed reverb lofi best top album single ep full complete deluxe edition
    soundtrack score theme themes main title track tracks playlist session sessions studio acoustic unplugged concert tour
    performance animation animated episode season part chapter volume vol disc cd dvd radio edit club dance party bass beats beat dj
    feat prod featuring free download new old classic remastered remaster anniversary birthday special bonus demo cut uncut explicit
    clean mv pv amv sound sounds effects background study sleep focus gaming game games anime movie film tv series show opening
    ending op ed ost bgm credits menu lobby battle boss final fight scene scenes compilation reaction gameplay in the of and a to for
    on by with from at is it my your our you me we us up out all one two three first last next more no not so what when where who
    why how vs""".split()
)
ROMAJI = re.compile(r"(?:(?:[kgsztdnhbpmyrwjfv]|[kgnhbpmrj]y|sh|ch|ssh|tch|cch|ts)?[aiueo]|n|([kstpgdbzj])(?=\1))+")
ROMAN = {"i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv", "xvi"}


def short_vowels(name_key: str, words: set[str]) -> str:
    """Official spellings leave out the long vowels that fans write. Netsujou becomes Netsujo."""
    return " ".join(
        re.sub(r"ou|oo", "o", word).replace("uu", "u") if word not in words and ROMAJI.fullmatch(word) else word
        for word in name_key.split()
    )


class Names:
    """Grades how much a bare name proves. Two is distinctive, zero is an ordinary phrase."""

    def __init__(self, words: set[str], weak: set[str], distinct: set[str], artists: set[str]):
        self.words, self.weak, self.distinct, self.artists = words, weak, distinct, artists

    def ordinary(self, word: str) -> bool:
        return word in self.words or word in ROMAN or word.isdigit() or len(word) <= 2

    def strength(self, name_key: str, popularity: int) -> int:
        if name_key in self.distinct:
            return 2
        if name_key in self.weak:
            return 0
        if popularity < 3 and all(word in UPLOAD_WORDS or word.isdigit() for word in name_key.split()):
            return 0
        if any(is_cjk(c) or 0xAC00 <= ord(c) <= 0xD7A3 for c in name_key):
            compact = name_key.replace(" ", "")
            kana = all(0x3040 <= ord(c) <= 0x30FF for c in compact)
            size = len(compact) - (1 if kana else 0)
            return 2 if size >= 4 else 1 if size == 3 else 0
        words = name_key.split()
        letters = sum(len(word) for word in words if not word.isdigit())
        rare = [word for word in words if not self.ordinary(word)]
        if rare and letters >= 6 and (len(words) > 1 or len(rare[0]) >= 6 or popularity >= 1):
            grade = 2
        elif rare and letters >= 4:
            grade = 1
        elif len(words) >= 5:
            grade = 2
        elif len(words) == 4:
            grade = 2 if popularity >= 1 else 1
        elif len(words) == 3:
            grade = 2 if popularity >= 2 and letters >= 10 else 1
        elif len(words) == 2:
            grade = 1 if popularity >= 1 else 0
        else:
            grade = 1 if popularity >= 3 and letters >= 4 else 0
        if name_key in self.artists and popularity < 3:
            grade = min(grade, 1 if popularity == 2 or len(words) >= 3 else 0)
        return grade


# ------------------------------------------------------------------------- sources


def fetch_release(name: str, cache: Path) -> Path:
    url, digest = RELEASES[name]
    path = cache / name
    if not path.exists():
        print("downloading", name)
        urllib.request.urlretrieve(url, path)
    with path.open("rb") as stream:
        actual = hashlib.file_digest(stream, "sha256").hexdigest()
    if actual != digest:
        raise SystemExit(f"{name} has checksum {actual}, expected {digest}")
    return path


def fetch_repository(name: str, cache: Path) -> Path:
    repository, commit, paths = REPOSITORIES[name]
    folder = cache / name

    def git(*arguments: str) -> str:
        return subprocess.run(
            ["git", "-C", str(folder), *arguments], check=True, capture_output=True, text=True
        ).stdout.strip()

    if not (folder / ".git").exists():
        print("fetching", repository)
        folder.mkdir(parents=True, exist_ok=True)
        git("init", "-q")
        git("remote", "add", "origin", f"https://github.com/{repository}")
    known = subprocess.run(["git", "-C", str(folder), "cat-file", "-e", commit], capture_output=True)
    if known.returncode != 0:
        git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", commit)
    git("-c", "gc.auto=0", "checkout", "-q", commit, "--", *paths)
    return folder


def curated_blocks(file: str) -> list[tuple[str, list[str]]]:
    blocks: list[tuple[str, list[str]]] = []
    for line in (CURATED / file).read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            blocks.append((line[1:-1], []))
        else:
            blocks[-1][1].extend(part.strip() for part in line.split(" | ") if part.strip())
    return blocks


# ------------------------------------------------------------------------- artists

# Each rule gives the categories and energy for one genre label. The first match wins.
GENRES: list[tuple[re.Pattern[str], str, int]] = [
    (re.compile(pattern), categories, energy)
    for pattern, categories, energy in [
        (r"video ?game|game music|vgm", "G", 1),
        (r"\banime\b|anison|anisong", "N", 1),
        (r"film scor|film music|\bscores?\b|soundtrack|movie|television music|^film$", "M", 1),
        (r"filmi|playback|bollywood|hindustani|carnatic|indian classical|bhangra|ghazal|qawwali|bhajan|sufi", "W", 1),
        (r"(indian|hindustani|carnatic|persian|ottoman|turkish|arabic|chinese|korean|japanese|iranian|azerbaijani|andalusi|thai|indonesian) (classical|traditional|folk)", "W", 0),
        (r"comedy|parody|novelty|spoken|stand up|children|satire|christmas|podcast|audiobook|poetry", "W", 1),
        (r"musical theat|show tunes|broadway|\bmusicals?\b", "O", 1),
        (r"lo ?fi hip hop|chillhop|lofi beats", "A", 0),
        (r"trip hop|downtempo|chill ?out|chillwave|illbient|psybient|psydub|ambient dub|balearic", "AE", 0),
        (r"dark ambient|ambient|new age|\bdrone\b|space music|meditat|nature sounds|soundscape", "A", 0),
        (r"trap metal|rap metal|nu metal|rapcore|rap rock|crunkcore", "KR", 2),
        (r"jazz rap|jazz hop|jazz hip hop", "RJ", 1),
        (r"hip house|ghetto house|ghettotech|electro hop", "ER", 2),
        (r"country rap|hick hop", "FR", 1),
        (r"\bedm trap|trap edm|electronic trap", "E", 2),
        (r"hip ?hop|\brap\b|\btrap\b|grime|\bdrill\b|crunk|gangsta|g funk|boom bap|horrorcore|snap music|hyphy|chopper|turntabl|miami bass|bounce music", "R", 1),
        (r"hardcore techno|happy hardcore|digital hardcore|uk hardcore|gabber|breakcore|speedcore|hardstyle|frenchcore|terrorcore", "E", 2),
        (r"industrial metal|industrial rock|electronicore|electronic rock|dance punk|dance rock|synth rock", "KE", 2),
        (r"industrial|\bebm\b|electronic body|power noise|aggrotech|futurepop", "E", 2),
        (r"symphonic (black |death |power |gothic )?metal|neo ?classical metal|symphonic rock|rock opera|folk metal|viking metal|pagan metal|celtic metal|medieval metal|christian metal", "K", 2),
        (r"christian rock|worship rock", "K", 1),
        (r"soft rock|pop rock|indie pop|noise pop|jangle pop|britpop|dream pop|baroque pop|chamber pop|sophisti ?pop|art pop|piano rock|adult album", "PK", 1),
        (r"pop punk|power pop|ska punk|skate punk|emo pop|punk pop|easycore|neon pop", "K", 2),
        (r"folk punk|celtic punk|cowpunk|gypsy punk", "KF", 2),
        (r"folk rock|country rock|roots rock|heartland rock|psychedelic folk|freak folk|anti ?folk|alternative country|alt country|southern rock|swamp rock|celtic rock|americana rock", "KF", 1),
        (r"rockabilly|psychobilly|rock ?(and|n) ?roll|rock n roll", "K", 1),
        (r"blues ?rock|boogie rock|british blues", "KJ", 1),
        (r"jazz fusion|jazz rock|jazz funk|soul jazz|acid jazz|nu jazz|electro jazz", "J", 1),
        (r"funk metal|funk rock", "K", 2),
        (r"thrash|death metal|black metal|metalcore|deathcore|grindcore|mathcore|speed metal|power metal|djent|sludge|crust|hardcore|screamo|\boi\b|powerviolence|groove metal|\bmetal\b|metal$|punk", "K", 2),
        (r"post rock|math rock|shoegaz|space rock|slowcore|sadcore|acoustic rock|krautrock", "K", 1),
        (r"trance|techno|\bhouse\b|drum and bass|drum n bass|\bdnb\b|\bjungle\b|dubstep|\bedm\b|electronic dance|eurodance|eurobeat|hi ?nrg|rave|big beat|breakbeat|breaks|electro house|electroclash|moombahton|future bass|\bbass music|uk garage|2 step|speed garage|acid house|complextro|phonk|psytrance|goa", "E", 2),
        (r"synth ?pop|electro ?pop|dance ?pop|euro ?pop|electronic pop|indietronica|alternative dance|hyperpop|bubblegum dance|dance music|^dance$|techno pop", "PE", 1),
        (r"synthwave|vaporwave|electro swing|glitch|\bidm\b|intelligent dance|electro\b|electronica|electronic|chiptune|8 ?bit|bitpop|italo disco|nu disco|post disco|\bminimal\b|dark ?wave|cold ?wave|electroacoustic|electroac|beatmaking|nightcore", "E", 1),
        (r"\bdisco\b|boogie$", "SE", 1),
        (r"operatic pop|classical crossover|popera|classical pop", "CP", 0),
        (r"post punk|new wave|gothic rock|grunge|garage rock|garage punk|psychedelic|neo ?psychedelia|progressive rock|art rock|glam|hard rock|stoner|surf|alternative|indie|\bemo\b|no wave|noise rock|jam band|\brock\b|rock$|\baor\b|visual kei|noise$|avant ?rock", "K", 1),
        (r"contemporary classical|modern classical|neo ?classical|minimalis|classical guitar|classical|opera|orchestra|symphon|baroque|chamber|choral|oratorio|renaissance|early music|art music|lieder|art song|operetta|sacred music|avant ?garde classical", "C", 0),
        (r"country pop|pop country|bro country|country music$|countrypolitan", "FP", 1),
        (r"pop folk|turbo ?folk|chalga|arabesque|manele|\blaika\b|laiko", "P", 1),
        (r"southern gospel|country gospel|bluegrass|americana|\bcountry\b|honky tonk|western swing|outlaw|old time|hillbilly|cajun|zydeco|red dirt|texas country", "F", 1),
        (r"folk|singer ?songwriter|celtic|acoustic|skiffle|sea shant|traditional irish|irish traditional|\broots\b|neofolk|nordic|mongolian", "F", 0),
        (r"rhythm (and|n) blues|\br ?(and|n) ?b\b|\brnb\b|contemporary r|new jack swing|quiet storm|\bsoul\b|\bfunk\b|motown|doo ?wop|gospel|urban|slow jam", "S", 1),
        (r"blues|boogie woogie|jug band", "J", 1),
        (r"jazz|swing|bebop|hard bop|post bop|big band|bossa nova|dixieland|ragtime|stride|crooner|lounge|improvis", "J", 0),
        (r"reggaeton|latin trap|urbano", "W", 1),
        (r"latin pop|k ?pop|j ?pop|c ?pop|mandopop|cantopop|v ?pop|t ?pop|city pop|teen pop|traditional pop|adult contemporary|easy listening|bubblegum|schlager|chanson|\bopm\b|variete|nouvelle|contemporary christian|\bccm\b|worship|christian|vocal|kayokyoku|enka|\bidol\b|power ballad|ballad|\bpop\b|pop$|popular", "P", 1),
        (r"reggae|\bska\b|\bdub\b|dancehall|rocksteady|ragga|soca|calypso|latin|salsa|merengue|bachata|cumbia|samba|\bmpb\b|tango|flamenco|fado|afro|highlife|world|zouk|kizomba|mariachi|ranchera|norte|banda|corrido|vallenato|forro|axe|sertanejo|pagode|bolero|\brai\b|mbalax|soukous|juju|kwaito|gqom|amapiano|klezmer|polka|gypsy|balkan|dangdut|kroncong|luk thung|hawaiian|ragas?", "W", 1),
        (r"experimental|avant ?garde|noise|musique concrete|free improvisation|sound art", "E", 0),
    ]
]

NATIONS: list[tuple[str, str]] = [
    (r"\b(hindi|bollywood|filmi|urdu|bhojpuri|haryanvi|ghazal|qawwali)\b", "hi"),
    (r"\b(punjabi|bhangra)\b", "pa"),
    (r"\b(tamil|kollywood)\b", "ta"),
    (r"\b(telugu|tollywood)\b", "te"),
    (r"\bmalayalam\b", "ml"),
    (r"\bkannada\b", "kn"),
    (r"\b(bengali|bangladeshi)\b", "bn"),
    (r"\bmarathi\b", "mr"),
    (r"\b(indian|pakistani|india|pakistan)\b", "hi"),
    (r"\bjapanese\b", "ja"),
    (r"\b(south korean|korean)\b", "ko"),
    (r"\b(chinese|taiwanese|hong kong|cantopop|mandopop)\b", "zh"),
    (r"\b(filipino|philippine)\b", "tl"),
    (r"\b(indonesian|malaysian|malay)\b", "id"),
    (r"\bthai\b", "th"),
    (r"\bvietnamese\b", "vi"),
    (r"\b(brazilian|portuguese)\b", "pt"),
    (r"\b(mexican|spanish|argentine|argentinian|colombian|chilean|peruvian|venezuelan|cuban|puerto rican|dominican|uruguayan|ecuadorian|guatemalan)\b", "es"),
    (r"\bfrench\b(?! canadian)|\bquebec|\bfrancophone\b", "fr"),
    (r"\b(german|austrian)\b", "de"),
    (r"\bitalian\b", "it"),
    (r"\b(russian|soviet)\b", "ru"),
    (r"\bukrainian\b", "uk"),
    (r"\bpolish\b", "pl"),
    (r"\bturkish\b", "tr"),
    (r"\b(egyptian|lebanese|syrian|iraqi|moroccan|algerian|tunisian|saudi|arab|arabic|kuwaiti|jordanian|palestinian)\b", "ar"),
    (r"\b(iranian|persian)\b", "fa"),
    (r"\bisraeli\b", "he"),
    (r"\bgreek\b", "el"),
    (r"\b(serbian|croatian|bosnian|slovenian|macedonian|bulgarian|yugoslav)\b", "sr"),
    (r"\bromanian\b", "ro"),
    (r"\bhungarian\b", "hu"),
    (r"\bczech\b|\bslovak\b", "cs"),
    (r"\b(american|english|british|scottish|welsh|irish|canadian|australian|new zealand|jamaican|u\.s\.|united states|england)\b", "en"),
]
# Bands and dance acts from these countries often sing in English, so their nationality proves nothing.
UNCERTAIN = {"de", "it", "fr", "sr", "ro", "hu", "cs", "he", "el", "pl", "pt", "es", "ja", "ko", "ru", "uk", "tr", "id", "tl", "zh"}
ASIAN = {"ja", "ko", "zh", "id", "tl"}
REGIONAL = ("pa", "ta", "te", "ml", "kn", "bn", "mr")
FACTS = re.compile(
    r"\b(?:is|are|was|were|be) (?:an?|the|one)?\s*(.{3,220}?)(?: who | which | from | formed | based | born | whose | that | best | known | \. |$)"
)


QUALIFIERS = {
    "alternative", "indie", "experimental", "progressive", "psychedelic", "christian", "classical", "latin", "electronic",
    "industrial", "acoustic", "avant garde", "hardcore", "world", "folk", "pop", "jazz", "vocal", "traditional irish",
}


def separate(label: str) -> list[str]:
    """Many articles list styles without punctuation, such as "post rock ambient shoegaze"."""
    if label.count(" ") < 3:
        return [label]
    found = sorted((match.start(), -match.end(), match[0]) for pattern, _, _ in GENRES for match in pattern.finditer(label))
    parts: list[str] = []
    end = 0
    for start, stop, part in found:
        if start < end:
            continue
        # The last word decides what "alternative hip hop" is.
        if parts and start == end + 1 and parts[-1] in QUALIFIERS:
            parts.pop()
        parts.append(part)
        end = -stop
    return parts if len(parts) > 1 else [label]


def genre_categories(labels: list[str]) -> tuple[dict[str, float], float]:
    weights: dict[str, float] = collections.defaultdict(float)
    energy, total = 0.0, 0.0
    labels = [part for label in labels for part in separate(label)]
    for index, label in enumerate(labels[:8]):
        weight = (1.0, 0.8, 0.6)[index] if index < 3 else 0.45
        for pattern, categories, level in GENRES:
            if pattern.search(label):
                for position, category in enumerate(categories):
                    weights[category] += weight if position == 0 else weight * 0.6
                energy += level * weight
                total += weight
                break
    return weights, energy / total if total else 1.0


def strongest(weights: dict[str, float]) -> str:
    """Keep what an artist is known for and drop styles they only touched."""
    if not weights:
        return ""
    ranked = sorted(weights.items(), key=lambda item: (-item[1], item[0]))
    # A pop singer who also appeared in a musical still mostly records pop.
    player = [item for item in ranked if item[0] != "W" and (item[0] != "O" or item == ranked[0])]
    if ranked[0][0] == "W" and (not player or player[0][1] < ranked[0][1] * 0.75):
        return "W"
    best = player[0][1]
    return "".join(name for name, weight in player if weight >= best * 0.42)[:3]


def explicit(name_key: str, popularity: int) -> bool:
    """Sex Education is a well known series. Most other explicit names are not worth a search."""
    found = EXPLICIT.search(name_key)
    return bool(found) and not (popularity >= 2 and found[1] in ("sex", "sexy", "sexual", "nude", "cock", "cocks"))


def artist_rows(cache: Path) -> dict[str, tuple[str, int, int, str]]:
    archive = io.BytesIO(
        b"".join(part.read_bytes() for part in sorted((cache / "wikibio").glob("*.z[0-9][0-9]")))
    )
    source = zipfile.ZipFile(archive)
    musical = re.compile(
        r"(?:^|\t)(?:background_1:(?:solo_singer|group_or_band|non_vocal|non_performing|classical_ensemble|temporary)"
        r"|genres?_1:|occupation_\d+:(?:singer|musician|rapper|dj|singer-songwriter|guitarist|pianist))"
    )
    wanted = {"article_title", "name", "background", "genre", "genres", "origin", "occupation", "associated_acts", "alias"}

    def lines(path: str) -> io.TextIOWrapper:
        return io.TextIOWrapper(source.open("wikipedia-biography-dataset/" + path), encoding="utf-8")

    people = []
    for part in ("train", "valid", "test"):
        sentences = lines(f"{part}/{part}.sent")
        for box, count in zip(lines(f"{part}/{part}.box"), lines(f"{part}/{part}.nb")):
            text = " ".join(next(sentences).strip() for _ in range(int(count)))
            if not musical.search(box):
                continue
            fields: dict[str, list[str]] = collections.defaultdict(list)
            for token in box.rstrip("\n").split("\t"):
                field, _, value = token.partition(":")
                match = re.match(r"(.*)_(\d+)$", field)
                if match and match[1] in wanted:
                    fields[match[1]].append(value)
            people.append(({field: " ".join(value) for field, value in fields.items()}, text[:700]))

    found: dict[str, list[tuple[str, int, str, bool]]] = collections.defaultdict(list)
    acts = []
    skipped = collections.Counter()
    for box, text in people:
        title = re.sub(r"-lrb-.*", "", box.get("article_title", ""))
        name_key = key(title)
        background = box.get("background", "")
        occupation = box.get("occupation", "")
        if not name_key or not is_supported(name_key):
            continue
        if not background and not re.search(
            r"singer|musician|rapper|\bdj\b|guitarist|pianist|composer|band\b|songwriter|producer|drummer|bassist|violinist|vocalist|orchestra",
            occupation + " " + text[:260],
        ):
            skipped["not a musician"] += 1
            continue
        genre = box.get("genre") or box.get("genres") or ""
        genre = re.sub(r"-lrb-.*?-rrb-|-lsb-.*?-rsb-|<.*?>|\bref\b.*", " ", genre)
        labels = [
            key(part)
            for part in re.split(r"\s*(?:,|/|;|\||·|•|\*|\band\b(?! (?:bass|blues|roll|western|b\b)))\s*", genre)
        ]
        labels = [label for label in labels if label]
        opening = " ".join(text.split(" . ")[:2])
        if not labels:
            # Many large articles keep the genre in a template. Their first sentence still states it.
            fact = FACTS.search(re.sub(r"-lrb-.*?-rrb-", " ", opening + " . "))
            described = key(fact[1]) if fact else ""
            labels = [
                match[0]
                for match in re.finditer(
                    r"(?:(?:hard|punk|pop|indie|alternative|progressive|folk|glam|art|soft|psychedelic|gothic|post|nu|heavy|death|black|thrash|power|doom|symphonic|industrial|electronic|country|r and b|hip hop|jazz|blues|classical|soul|gospel|reggae|dance|house|techno|trance|dubstep|metalcore|deathcore|grunge|christian|latin|avant garde|experimental|new wave|synth|electro|funk|opera|film score|film|video game|girl|boy) ?)+(?:rock|metal|pop|music|punk|band|group|singer|rapper|musician|composer|duo|dj|producer|artist|guitarist|pianist)?|\brapper\b|\bdj\b",
                    described,
                )
            ]
            if "girl group" in described or "boy band" in described or "boy group" in described:
                labels = ["pop", *labels]
            if "rapper" in described:
                labels = ["hip hop", *labels]
            if not labels and re.search(r"\bcomposer\b", described) and re.search(
                r"classical|romantic|baroque|symphon|opera|organist|conductor|1[5-8]\d\d", text[:500]
            ):
                labels = ["classical"]
        weights, energy = genre_categories(labels)
        categories = strongest(weights)
        if not categories:
            skipped["no usable genre"] += 1
            continue
        # "An American singer of Mexican descent" is American, so the first nation named counts.
        regional = [code for pattern, code in NATIONS if code in ("hi", "pa", "ta", "te", "ml") and re.search(pattern, genre)]
        nations = [(match.start(), code) for pattern, code in NATIONS if (match := re.search(pattern, opening.lower()))]
        language = regional[0] if regional else min(nations)[1] if nations else ""
        # India has many languages, and singers from Malaysia also record in Mandarin.
        closer = REGIONAL if language == "hi" else ("zh",) if language == "id" else ()
        language = next((code for _, code in sorted(nations) if code in closer), language)
        if language in UNCERTAIN and ("K" in categories or "E" in categories and language not in ASIAN):
            language = ""
        if background == "non_vocal_instrumentalist" or set(categories) <= set("CJGMNAO"):
            language = language if language in ("hi", "pa", "ta", "te", "ml") else ""
        level = 0 if energy < 0.55 else 2 if energy >= 1.5 else 1
        found[name_key].append((categories, level, language, bool(background)))
        acts.append(box.get("associated_acts", ""))

    rows: dict[str, tuple[str, int, int, str]] = {}
    for name_key, acts_named in found.items():
        # Lucero is a country band and a pop singer. A shared name proves only what they have in common.
        named = [act for act in acts_named if act[3]] or acts_named
        categories = "".join(c for c in named[0][0] if all(c in act[0] for act in named))
        if not categories:
            skipped["shared name"] += 1
            continue
        languages = {act[2] for act in named}
        rows[name_key] = (categories, named[0][1], 0, languages.pop() if len(languages) == 1 else "")

    mentions: collections.Counter[str] = collections.Counter()
    for text in acts:
        words = key(text).split()
        start = 0
        while start < len(words):
            for size in range(min(6, len(words) - start), 0, -1):
                candidate = " ".join(words[start : start + size])
                if candidate in rows and (size > 1 or len(candidate) >= 5):
                    mentions[candidate] += 1
                    start += size - 1
                    break
            start += 1
    for name_key, (categories, level, _, language) in list(rows.items()):
        count = mentions[name_key]
        rows[name_key] = (categories, level, 2 if count >= 12 else 1 if count >= 3 else 0, language)
    print("wikipedia artists", len(rows), dict(skipped))

    for file in ("artists.txt", "composers.txt"):
        for header, names in curated_blocks(file):
            categories, level, language = header.split()
            for name in names:
                rows[key(name)] = (categories, int(level), 3, "" if language == "xx" else language)
    for name in dict(curated_blocks("not-suggested.txt"))["artists"]:
        rows.pop(key(name), None)
    return rows


# --------------------------------------------------------------------------- anime

ANIME_MOODS = {
    "t": {"horror", "psychological", "thriller", "suspense", "mystery", "dark fantasy", "gore", "death game", "vampire", "survival", "detective", "crime"},
    "c": {"slice of life", "iyashikei", "cgdct", "school club", "cute girls doing cute things", "gag humor", "family life", "food and beverage", "outdoor activities", "pastoral", "countryside", "childcare", "comedy", "romance"},
    "i": {"shounen", "martial arts", "super power", "action", "sports", "racing", "fighting", "swordplay", "gunfights", "battle royale", "demons", "ninja"},
    "e": {"mecha", "military", "war", "space", "adventure", "fantasy", "high fantasy", "historical", "space opera", "politics", "kingdom management", "revenge"},
    "s": {"tragedy", "drama", "coming of age", "terminal illness", "memory manipulation", "melancholy", "crying"},
}


def mood_of(tags: set[str], moods: dict[str, set[str]]) -> str:
    scores = {mood: len(tags & cues) for mood, cues in moods.items()}
    best = max(scores.values())
    return next(mood for mood, score in scores.items() if score == best) if best else "-"


def anime_rows(cache: Path, names: Names) -> tuple[dict[str, tuple[str, str]], dict[str, str]]:
    data = json.loads((cache / "anime.json").read_text(encoding="utf-8"))["data"]

    def usable(entry: dict) -> bool:
        tags = set(entry["tags"])
        minutes = ((entry.get("duration") or {}).get("value") or 0) / 60
        single = "music" in tags and entry["episodes"] <= 1 and minutes <= 12 and entry["type"] != "TV"
        return not single and not tags & {"hentai", "pornography"} and entry["type"] != "UNKNOWN" and len(entry["sources"]) >= 2

    def standing(entry: dict) -> float:
        score = (entry.get("score") or {}).get("arithmeticMean", 0)
        return (
            len(entry["sources"]) * 2 + min(len(entry["synonyms"]), 40) + score * 2
            + (6 if entry["type"] == "TV" else 0) + min(len(entry["relatedAnime"]), 10)
        )

    rows: dict[str, tuple[str, str]] = {}
    entries = sorted((entry for entry in data if usable(entry)), key=lambda e: (-standing(e), e["title"]))
    familiar: dict[str, str] = {}

    def add(name: str, title: str, popularity: int, mood: str, game: bool, main: bool) -> None:
        name_key = key(name)
        if not is_supported(name_key) or name_key in rows or len(name_key) > 90 or len(name_key.replace(" ", "")) < 2:
            return
        if explicit(name_key, popularity):
            return
        strength = names.strength(name_key, popularity if main else max(0, popularity - 1))
        if not main and (len(name_key) > 64 or re.fullmatch(r"[a-z0-9 ]{1,4}", name_key)):
            return
        if not main and strength < (1 if any(is_cjk(c) for c in name_key) else 2):
            return
        rows[name_key] = (f"{strength}{popularity}{mood}{'g' if game else '-'}", title)

    main_titles = {key(entry["title"]) for entry in entries}
    for index, entry in enumerate(entries):
        tags = set(entry["tags"])
        popularity = 3 if index < 1500 else 2 if index < 5000 else 1 if index < 12000 else 0
        mood = mood_of(tags, ANIME_MOODS)
        game = bool(tags & {"based on a video game", "based on a mobile game", "based on a visual novel", "based on an eroge", "based on an otome game", "visual novel"})
        title = entry["title"].strip()
        add(title, title, popularity, mood, game, True)
        if len(entry["sources"]) >= 4:
            for synonym in sorted(entry["synonyms"]):
                if key(synonym) not in main_titles:
                    add(synonym, title, popularity, mood, game, False)

    # Main titles often carry a season or subtitle. The base name is what uploads use.
    for name_key, (flags, title) in list(rows.items()):
        base = re.split(r":| - | Season\b| \(TV\)| \d(?:st|nd|rd|th) ", title)[0].strip()
        base_key = key(base)
        if base_key and base_key not in rows and name_key == key(title) and len(base_key) >= 4:
            strength = names.strength(base_key, max(0, int(flags[1]) - 1))
            if strength == 2:
                rows[base_key] = (f"2{flags[1:]}", base)

    database = sqlite3.connect(cache / "amq/backEnd/app/data/Enhanced-AMQ-Database.sample.db")
    for english, japanese in database.execute("select animeENName, animeJPName from animes order by annId"):
        title = english or japanese
        for name in (english, japanese):
            if name:
                add(name, title, 1, "-", False, True)

    for header, aliases in curated_blocks("titles.txt"):
        if header != "anime":
            continue
        for alias in aliases:
            name, _, target = alias.partition(" = ")
            name_key, target_key = key(name), key(target or name)
            known = rows.get(target_key) or rows.get(name_key)
            flags = known[0] if known else "22--"
            title = target or name
            strength = 1 if target and len(name_key) <= 5 and name_key.isascii() else names.strength(name_key, 3)
            rows[name_key] = (f"{strength}3{flags[2:]}", title)
            if strength == 2:
                familiar[name_key] = title
    for name_key, (flags, title) in list(rows.items()):
        rows[name_key] = (flags, familiar_title(title, familiar))
        if flags[0] == "2":
            rows.setdefault(short_vowels(name_key, names.words), rows[name_key])
    print("anime names", len(rows))
    return rows, familiar


def familiar_title(title: str, familiar: dict[str, str]) -> str:
    """Show the name most people use, such as Attack on Titan for every season of it."""
    words = key(title).split()
    for size in range(len(words), 0, -1):
        known = familiar.get(" ".join(words[:size]))
        if known:
            return known
    return title


def japanese_names() -> tuple[dict[str, list[str]], dict[tuple[str, str], str]]:
    """Read the original names of performers and songs, keyed by the names the song data uses."""
    blocks = dict(curated_blocks("japanese.txt"))
    performers: dict[str, list[str]] = collections.defaultdict(list)
    for pair in blocks["performers"]:
        name, original = pair.split(" = ")
        performers[key(name)].append(key(original))
    songs = {}
    for pair in blocks["songs"]:
        song, original = pair.split(" = ")
        title, performer = song.rsplit(" / ", 1)
        songs[key(title), key(performer)] = key(original)
    return performers, songs


def anime_song_rows(
    cache: Path, anime: dict[str, tuple[str, str]], familiar: dict[str, str], words: set[str]
) -> list[str]:
    database = sqlite3.connect(cache / "amq/backEnd/app/data/Enhanced-AMQ-Database.sample.db")
    artist_names: dict[int, list[str]] = collections.defaultdict(list)
    for identifier, name in database.execute(
        "select artist_id, romaji_name from link_artist_name order by inserted_order"
    ):
        artist_names[identifier].append(key(name))
    performers: dict[int, list[int]] = collections.defaultdict(list)
    for song, artist in database.execute("select song_id, artist_id from link_song_artist order by rowid"):
        performers[song].append(artist)
    rows = set()
    original_names, original_titles = japanese_names()
    unused = set(original_titles)
    for song, kind, title, credit, english, japanese, difficulty in database.execute(
        "select s.id, s.songType, s.romajiSongName, s.romajiSongArtist, a.animeENName, a.animeJPName, s.songDifficulty"
        " from songs s join animes a using(annId)"
    ):
        song_key = key(title or "")
        if not song_key or not is_supported(song_key):
            continue
        artists = [key(credit or "")]
        for artist in performers[song][:4]:
            artists.extend(artist_names[artist][:3])
        artists = [name for name in dict.fromkeys(artists) if name and len(name) <= 60][:8]
        if not artists or not (english or japanese):
            continue
        shows = [name for name in (english, japanese) if name]
        show = next((anime[key(name)][1] for name in shows if key(name) in anime), shows[0] if shows else "")
        show = familiar_title(show, familiar)
        if EXPLICIT.search(key(show)):
            continue
        fame = min(9, int((difficulty or 0) // 10))
        titles = {song_key, short_vowels(song_key, words)}
        for (romaji, performer), original in original_titles.items():
            # "Zen Zen Zense (movie ver.)" is the same song under a longer title.
            same = song_key == romaji or song_key.startswith(f"{romaji} movie")
            if same and any(name == performer or performer in name.split(" and ") for name in artists):
                titles.add(original)
                unused.discard((romaji, performer))
        artists.extend(dict.fromkeys(other for name in artists for other in original_names.get(name, ())))
        for title_key in titles:
            rows.add("\t".join((title_key, "/".join(artists), show, "oei"[kind - 1] + str(fame))))
    if unused:
        print("Japanese titles without a matching song:", sorted(unused))
    # The same recording is listed once for every season. One row per show is enough.
    best: dict[tuple[str, str, str], tuple[bool, str, str]] = {}
    for row in sorted(rows):
        song_key, artists, show, kind = row.split("\t")
        base = re.split(r":| Season\b| Part\b| \d", show)[0].strip().lower()
        slot = (song_key, artists.split("/")[0], base)
        # An opening that also plays inside an episode is still the opening.
        rank = (kind[0] != "i", kind[1], row)
        if slot not in best or rank[:2] > best[slot][:2]:
            best[slot] = rank
    print("anime songs", len(best))
    return sorted((rank[2] for rank in best.values()), key=lambda row: row.encode())


def anime_specialists(cache: Path, artists: dict[str, tuple[str, int, int, str]]) -> int:
    """Performers whose published work is almost entirely anime. Mainstream acts are judged per song."""
    database = sqlite3.connect(cache / "amq/backEnd/app/data/Enhanced-AMQ-Database.sample.db")
    mainstream = {
        key(name)
        for name in """GARNET CROW|the pillows|The Planet Smashers|UVERworld|Momoiro Clover Z|BUMP OF CHICKEN|B'z|
        ASIAN KUNG-FU GENERATION|Ikimono-gakari|SPYAIR|Porno Graffitti|Hatsune Miku|L'Arc~en~Ciel|THE ALFEE|ZARD|GLAY|SID|
        KANA-BOON|PUFFY|Sukima Switch|MAN WITH A MISSION|supercell|BREAKERZ|OKAMOTO'S|BLUE ENCOUNT|Little Glee Monster|
        AKB48|Official HIGE DANdism|sumika|Yorushika|BOOM BOOM SATELLITES|Johnny's WEST|Aqua Timez|Perfume|BiSH|YOASOBI|
        Fear, and Loathing in Las Vegas|SutoPuri|SCANDAL|Yuzu|CHEMISTRY|9nine|NIGHTMARE|NICO Touches the Walls|Fujifabric|
        Galileo Galilei|BAND-MAID|BiS|ALI|UNISON SQUARE GARDEN|m.o.v.e|Mili|Mai Kuraki|T.M.Revolution|Shoko Nakagawa|Hitomi|
        Buono!|Dream5|Mongol800|Ado|Eve|Kenshi Yonezu|Hikaru Utada|Namie Amuro|Tetsuya Komuro|globe|TRF|Arashi|KinKi Kids|
        Nogizaka46|SKE48|Tokimeki Kanshasai|Vocal Shop|Every Little Thing|FLOW|ORANGE RANGE|ROOKiEZ is PUNK'D|Vaundy|
        King Gnu|Aimyon|Mrs. GREEN APPLE|milet|Uru|Cö shu Nie|Survive Said The Prophet|Tokyo Konsei Gasshou-dan|
        Suginami Jidou Gasshou-dan|Mori no Ki Jidou Gasshou-dan|Our Special Choir|Daiichi Uchuu Sokudo|GReeeeN|
        ONE OK ROCK|RADWIMPS|Superfly|MISIA|YUI|AI|Crystal Kay|BoA|DOES|HOME MADE KAZOKU|High and Mighty Color|NEWS|
        KAT-TUN|SMAP|Hey! Say! JUMP|Kis-My-Ft2|SEKAI NO OWARI|back number|Da-iCE|EXILE|GENERATIONS|TWICE|BTS|JO1|INI|
        Reol|Creepy Nuts|Kobukuro|MONKEY MAJIK|Stereophonics|The Seatbelts|Snow Man|SixTONES|Yuki Saito|TUBE|Wands|
        Hironobu Kageyama Band|Ziyoou-vachi|Tatsuro Yamashita|Mariya Takeuchi|Seiko Matsuda|Akina Nakamori|SHISHAMO|ZUTOMAYO|TK from Ling
        tosite sigure|Ling tosite sigure|WANIMA|My First Story|coldrain|Hello Sleepwalkers|yonige|Lenny code fiction""".replace("\n", " ").split("|")
    }
    names: dict[int, list[str]] = collections.defaultdict(list)
    for identifier, name in database.execute("select artist_id, romaji_name from link_artist_name order by inserted_order"):
        names[identifier].append(key(name))
    themes: dict[int, set[str]] = collections.defaultdict(set)
    inserts: dict[int, set[str]] = collections.defaultdict(set)
    for artist, kind, title in database.execute(
        "select l.artist_id, s.songType, lower(s.romajiSongName) from link_song_artist l join songs s on s.id = l.song_id"
    ):
        (themes if kind in (1, 2) else inserts)[artist].add(title)
    added = 0
    for artist, aliases in names.items():
        weight = len(themes[artist]) + 0.4 * len(inserts[artist])
        if weight < 7 or any(alias in mainstream for alias in aliases):
            continue
        for alias in aliases[:3]:
            if len(alias) < 3 or not is_supported(alias) or alias in ("true", "nano", "hitomi", "lia", "aim", "asaka", "aimi"):
                continue
            known = artists.get(alias)
            if known and known[2] == 3 and "N" not in known[0]:
                continue
            artists[alias] = ("N", 1, 2 if weight >= 20 else 1, "ja")
            added += 1
    return added


# --------------------------------------------------------------------------- games

GAME_MOODS = {
    "t": {"horror", "survival horror", "psychological horror", "lovecraftian", "dark", "thriller", "psychological", "atmospheric horror", "zombies", "mystery", "stealth", "post-apocalyptic", "noir"},
    "c": {"relaxing", "cozy", "farming sim", "walking simulator", "life sim", "cute", "wholesome", "nature", "puzzle", "casual", "city builder", "colony sim", "agriculture", "fishing", "card & board game", "crafting", "sandbox"},
    "i": {"fps", "shooter", "fast-paced", "bullet hell", "fighting", "racing", "hack and slash", "boomer shooter", "shoot 'em up", "spectacle fighter", "beat 'em up", "rhythm", "souls-like", "action roguelike", "arena shooter", "pvp", "twin stick shooter", "parkour", "metroidvania", "hack and slash/beat 'em up"},
    "e": {"epic", "rpg", "jrpg", "fantasy", "dark fantasy", "medieval", "space", "grand strategy", "war", "historical", "mythology", "open world", "strategy", "4x", "role-playing (rpg)", "party-based rpg", "crpg", "dragons", "naval"},
    "s": {"emotional", "story rich", "drama", "sad", "narrative"},
}
NOT_A_GAME = re.compile(
    r"\b(demo|playtest|soundtrack|ost|artbook|art book|dedicated server|test server|beta test|sdk|trailer|"
    r"wallpapers?|dlc|season pass|expansion pack|hentai|sex|porn|nsfw|xxx|boobs|nude|milf|futanari|"
    r"rpg maker|gamemaker|benchmark|modding tool|editor tool|server browser|public test)\b",
    re.I,
)
EDITION = re.compile(
    r"[\s:\-–—]*[\(\[]?\b(?:(?:the )?(?:definitive|deluxe|digital deluxe|ultimate|complete|enhanced|gold|platinum|goty|game of the year|"
    r"anniversary|\d+(?:st|nd|rd|th) anniversary|legendary|special|collector'?s|standard|premium|legacy|extended|classic|royal|redux|"
    r"nintendo switch\W*2?|windows 10|\d{4}|day one|launch|steam|vr|director'?s cut|final|imperial|voices of the void|cloud|for nintendo switch|remastered|hd) "
    r"(?:edition|version|collection|remaster|remastered|cut)|remastered|hd remaster(?:ed)?|director'?s cut|redux|goty|reloaded|"
    r"for nintendo switch|cloud version)[\)\]]?\s*$",
    re.I,
)
MARKS = re.compile(r"[™®©]|\((?:TM|R|C)\)|\[(?:TM|R)\]", re.I)


def clean_game(name: str) -> str:
    name = MARKS.sub("", name).replace("\u3000", " ")
    return re.sub(r"\s+", " ", name).strip(" -–—:|")


def game_rows(cache: Path, names: Names) -> dict[str, tuple[str, str]]:
    found: dict[str, list] = {}

    def add(name: str, popularity: int, mood: str, recorded: bool) -> None:
        name = clean_game(name)
        name_key = key(name)
        if not is_supported(name_key) or NOT_A_GAME.search(name) or len(name_key) > 90 or len(name_key.replace(" ", "")) < 2:
            return
        if EXPLICIT.search(name_key) or ADULT_GAMES.search(name_key):
            return
        for version in (name, clean_game(EDITION.sub("", name))):
            version_key = key(version)
            if not version_key or version_key.isdigit():
                continue
            current = found.get(version_key)
            if current is None:
                found[version_key] = [popularity, mood, recorded, version]
            else:
                if popularity > current[0]:
                    current[0], current[3] = popularity, version
                current[1] = current[1] if current[1] != "-" else mood
                current[2] = current[2] or recorded

    with gzip.open(cache / "steamdb.json.gz", "rt", encoding="utf-8") as stream:
        steam = json.load(stream)
    for game in steam:
        reviews = game.get("steam_reviews_count") or 0
        tags = {tag.lower() for tag in (game.get("tags") or []) + (game.get("genres") or [])}
        popularity = 3 if reviews >= 8000 else 2 if reviews >= 800 else 1 if reviews >= 60 else 0
        # Players add these tags to ordinary games as a joke, so a known game keeps its place.
        if popularity < 2 and tags & {"hentai", "nsfw"}:
            continue
        add(game["name"], popularity, mood_of(tags, GAME_MOODS), "great soundtrack" in tags or popularity >= 2)
    print("steam and gog", len(steam))

    folder = cache / "titledb"
    switch = 0
    for file in ("US.en.json", "JP.ja.json"):
        for game in json.loads((folder / file).read_text(encoding="utf-8")).values():
            identifier = (game.get("id") or "").upper()
            if game.get("name") and identifier.endswith("000") and not game.get("isDemo"):
                publisher = (game.get("publisher") or "").lower()
                add(game["name"], 1 if "nintendo" in publisher else 0, "-", "nintendo" in publisher)
                switch += 1
    print("switch", switch)

    rejected = re.compile(
        r"\((Demo|Beta|Proto|Sample|Kiosk|Unl|Pirate|Aftermarket|Program|Test|Tech Demo|Promo|Rental|Taikenban|Hibaihin|"
        r"Update|DLC|Theme|Hack|Homebrew|Preview|Trade|Bonus|Making|Movie|Video|Audio|Debug|Alt|Possible|Putative|Digital|PSN)[^)]*\)"
        r"|\[BIOS\]|^\[|Demo Disc|Trial Version|Kiosk|\bDVD\b|Cheat|GameShark|Action Replay|Code ?Breaker|Magazine|Coverdisk|"
        r"Browser|Utility|BIOS|Karaoke|Dictionary",
        re.I,
    )
    systems = re.compile(r"Nintendo|Sega|Sony|Xbox|PC Engine|Neo Geo|WonderSwan|Atari|3DO|TurboGrafx")
    consoles: dict[str, list] = {}
    for file in sorted((cache / "libretro/metadat").glob("*/*.dat")):
        if not systems.search(file.name) or "Digital" in file.name or "DLC" in file.name:
            continue
        for match in re.finditer(r'^\tname "((?:[^"\\]|\\.)*)"', file.read_text(encoding="utf-8", errors="replace"), re.M):
            if rejected.search(match[1]):
                continue
            base = re.sub(r"\s*[\(\[][^\)\]]*[\)\]]", "", match[1]).strip()
            base = re.sub(
                r"^([^-]*?), (The|A|An|Le|La|Les|El|Los|Der|Die|Das|Il|L')(?= - |$|:)", r"\2 \1", base
            ).replace(" - ", ": ", 1)
            consoles.setdefault(key(base), [base, 0])[1] += 1
    for base, releases in consoles.values():
        add(base, 1 if releases >= 3 else 0, "-", releases >= 3)
    print("console games", len(consoles))

    # A series name such as Final Fantasy never appears alone in a store list.
    series: dict[str, dict[str, int]] = collections.defaultdict(dict)
    shown: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    for name_key, (popularity, mood, recorded, name) in found.items():
        stems = set()
        if re.search(r": | - | – ", name):
            stems.add(re.split(r": | - | – ", name)[0])
        stems |= {re.sub(r"\s+(?:[IVX]{1,5}|\d{1,2})$", "", stem) for stem in {name, *stems}}
        for stem in stems:
            stem_key = key(stem)
            if stem_key and stem_key != name_key:
                series[stem_key][name_key] = popularity
                shown[stem_key][stem] += 1
    added = 0
    for stem_key, members in series.items():
        best = sorted(members.values(), reverse=True)
        if stem_key in found or len(members) < 3 or best[0] < 1 or len(stem_key) < 4:
            continue
        popularity = 3 if sum(level >= 2 for level in best) >= 3 else 2 if best[0] >= 2 else 1
        if names.strength(stem_key, popularity) == 2:
            found[stem_key] = [popularity, "-", popularity >= 2, shown[stem_key].most_common(1)[0][0]]
            added += 1
    print("series names", added)

    rows: dict[str, tuple[str, str]] = {}
    for name_key, (popularity, mood, recorded, name) in found.items():
        strength = names.strength(name_key, popularity)
        rows[name_key] = (f"{strength}{popularity}{mood}{'+' if recorded else '-'}", name)

    # Uploads usually name the subtitle alone, such as Breath of the Wild.
    for name_key, (flags, name) in list(rows.items()):
        parts = re.split(r": | - | – ", name)
        if int(flags[1]) >= 3 and len(parts) == 2:
            subtitle = key(parts[1])
            if subtitle and subtitle not in rows and len(subtitle.split()) >= 2 and names.strength(subtitle, 1) == 2:
                rows[subtitle] = (f"2{flags[1:]}", name)

    for header, aliases in curated_blocks("titles.txt"):
        if header != "game":
            continue
        for alias in aliases:
            name, _, target = alias.partition(" = ")
            name_key, target_key = key(name), key(target or name)
            known = rows.get(target_key) or rows.get(name_key)
            flags = known[0] if known else "23-+"
            strength = 1 if target and len(name_key) <= 5 and name_key.isascii() else names.strength(name_key, 3)
            rows[name_key] = (f"{strength}3{flags[2]}+", target or name)
    print("game names", len(rows))
    return rows


# -------------------------------------------------------------------- film and series


def film_rows(cache: Path, names: Names) -> dict[str, tuple[str, str]]:
    rows: dict[str, tuple[str, str]] = {}

    def add(name: str, popularity: int, kind: str) -> None:
        name_key = key(name)
        if not is_supported(name_key) or len(name_key.replace(" ", "")) < 2 or explicit(name_key, popularity):
            return
        strength = names.strength(name_key, popularity)
        if len(name_key.split()) < 3:
            strength = min(1, strength)
        previous = rows.get(name_key)
        if previous is None or int(previous[0][1]) < popularity:
            rows[name_key] = (f"{strength}{popularity}{kind}", name)

    # Silent films have no recorded soundtrack to match.
    for film in json.loads((cache / "movies/movies.json").read_text(encoding="utf-8")):
        if film["year"] >= 1930 and "Silent" not in film["genres"] and film.get("extract"):
            add(film["title"].strip(), 1 if film["year"] >= 1975 else 0, "f")
    # This list covers every country. A title with many Wikipedia editions is widely known.
    with (cache / "productions/productions.csv").open(encoding="utf-8", newline="") as stream:
        for work in csv.DictReader(stream):
            if work["kind"] not in ("film", "tv") or int(work["year"] or 0) < 1930:
                continue
            editions = int(work["sitelinks"] or 0)
            popularity = 3 if editions >= 60 else 2 if editions >= 20 else 1 if editions >= 5 else 0
            add(work["name"].strip(), popularity, "s" if work["kind"] == "tv" else "f")
    for header, titles in curated_blocks("titles.txt"):
        if header in ("series", "film"):
            for name in titles:
                name_key = key(name)
                rows[name_key] = (f"{names.strength(name_key, 3)}3{'s' if header == 'series' else 'f'}", name)
    print("film and series names", len(rows))
    return rows


# -------------------------------------------------------------------------- output


def write_table(name: str, description: str, columns: str, rows: list[str]) -> None:
    # Titles are shown with ordinary hyphens, whatever dash their source used.
    rows = sorted((re.sub("[–—―]", "-", row) for row in rows), key=lambda row: row.encode())
    text = f"# Bardwidth v0.22.0 | {description}\n# {columns}\n" + "\n".join(rows) + "\n"
    path = OUTPUT / name
    path.write_text(text, encoding="utf-8", newline="\n")
    print(f"{name}: {len(rows)} rows, {path.stat().st_size / 1e6:.2f} MB")


SEQUEL = re.compile(
    r"\b(season|seasons|part|cour|movie|film|ova|oad|ona|special|specials|tv|recap|episode|temporada|saison|staffel|"
    r"stagione|parte|partie|teil|\d+(?:st|nd|rd|th)|\d{4}|[2-9]|ii|iii|iv|v|vi)\b|第|期|映画|劇場版"
)


def without_repeats(rows: dict[str, tuple[str, str]], keep: set[str], names_everything: bool) -> dict[str, tuple[str, str]]:
    """Drop longer names whose opening words are already distinctive. The shorter name matches them."""
    result = {}
    for name_key, (flags, name) in rows.items():
        words = name_key.split()
        covered = any(
            rows.get(" ".join(words[:size]), ("0",))[0][0] == "2" for size in range(1, len(words))
        )
        repeat = names_everything and (key(name) != name_key or SEQUEL.search(name_key))
        if name_key in keep or not covered or (int(flags[1]) >= 2 and not repeat):
            result[name_key] = (flags, name)
    return result


def named(rows: dict[str, tuple[str, str]]) -> list[str]:
    """Leave out a display name the key already spells, or that few people would see."""
    return [
        f"{name_key}\t{flags}" + ("" if name == title_case(name_key) or flags[1] == "0" else f"\t{name}")
        for name_key, (flags, name) in rows.items()
    ]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, required=True, help="folder for the downloaded sources")
    parser.add_argument(
        "--words", type=Path, nargs="+",
        default=[Path("/usr/share/dict/american-english"), Path("/usr/share/dict/british-english")],
    )
    arguments = parser.parse_args()
    cache = arguments.cache.resolve()
    cache.mkdir(parents=True, exist_ok=True)
    for name in RELEASES:
        fetch_release(name, cache)
    for name in REPOSITORIES:
        fetch_repository(name, cache)

    listed = [
        line for path in arguments.words for line in path.read_text(encoding="utf-8").splitlines() if line.strip()
    ]
    words = {key(line) for line in listed}
    # The list writes personal names with a capital. June Christy is not an ordinary phrase.
    plain_words = {key(line) for line in listed if line[0].islower()}
    words |= {"vs", "ova", "tv", "dx", "hd", "vr", "online", "simulator", "ultra", "mega", "super", "retro"}
    blocks = dict(curated_blocks("titles.txt"))
    artists = artist_rows(cache)
    weak = {key(name) for header, titles in curated_blocks("titles.txt") if header == "weak" for name in titles}
    distinct = {key(name) for header, titles in curated_blocks("titles.txt") if header == "distinct" for name in titles}
    assert "weak" in blocks and "distinct" in blocks
    names = Names(words, weak, distinct, set(artists))

    OUTPUT.mkdir(parents=True, exist_ok=True)
    curated = {
        key(part)
        for header, titles in curated_blocks("titles.txt")
        for title in titles
        for part in title.split(" = ")
    }
    anime, familiar = anime_rows(cache, names)
    songs = anime_song_rows(cache, anime, familiar, names.words)
    anime = without_repeats(anime, curated, True)
    print("anime specialists", anime_specialists(cache, artists))
    for name, originals in japanese_names()[0].items():
        for original in originals:
            if name in artists:
                artists.setdefault(original, artists[name])
            else:
                print("Japanese name without a known performer:", name)
    games = without_repeats(game_rows(cache, names), curated, False)
    films = film_rows(cache, names)

    def shared(name_key: str) -> bool:
        """Spectre is a film more often than the rapper with that name."""
        return any(int(table.get(name_key, ("00",))[0][1]) >= 2 for table in (anime, games, films))

    write_table(
        "artists.tsv", "Artists and the categories they record in.",
        "name, categories, energy 0 to 2, standing 0 to 3, language when it is certain, ~ for an ordinary word and - for an ordinary phrase",
        [
            f"{name_key}\t{categories}\t{energy}{rank}{language}"
            + ("~" if len(name_key) <= 3 or (" " not in name_key and (names.ordinary(name_key) or rank < 3 and shared(name_key)))
               else "-" if " " in name_key and set(name_key.split()) <= plain_words else "")
            for name_key, (categories, energy, rank, language) in artists.items()
        ],
    )
    write_table(
        "anime.tsv", "Anime titles and alternative titles.",
        "name, then strength, popularity, mood and g for a game adaptation, then the display title",
        named(anime),
    )
    write_table(
        "anime-songs.tsv", "Openings, endings and insert songs.",
        "song, performers, anime, then o e or i with how widely it is recognised",
        songs,
    )
    write_table(
        "games.tsv", "Video game titles.",
        "name, then strength, popularity, mood and + for a known soundtrack, then the display title",
        named(games),
    )
    write_table(
        "films.tsv", "Film and television titles.",
        "name, then strength, popularity and f or s, then the display title",
        named(films),
    )


if __name__ == "__main__":
    main()
