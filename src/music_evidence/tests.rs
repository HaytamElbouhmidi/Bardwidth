//! Bardwidth v0.22.0 | Checks that uploads are judged by what they prove.

use super::*;

fn song(title: &str, channel: &str) -> Track {
    Track {
        id: "yt:abcdefghijk".into(),
        title: title.into(),
        artist: channel.into(),
        duration_secs: 210.0,
        ..Track::default()
    }
}

fn describe(evidence: &Evidence) -> String {
    let categories: Vec<_> = MusicCategory::ALL
        .into_iter()
        .filter(|category| evidence.categories.contains(*category))
        .map(|category| format!("{category:?}"))
        .collect();
    let versions: Vec<_> = Version::ALL
        .into_iter()
        .filter(|version| evidence.versions.contains(*version))
        .map(|version| format!("{version:?}"))
        .collect();
    format!(
        "{} | {} | {} | {}{}{}",
        categories.join("+"),
        evidence
            .origin
            .as_ref()
            .map_or("-", |origin| origin.name.as_str()),
        versions.join("+"),
        evidence.language.map_or("-", Language::label),
        if evidence.tentative { " tentative" } else { "" },
        if evidence.official { " official" } else { "" },
    )
}

#[test]
#[ignore = "Prints a verdict for every title in the file named by BARDWIDTH_TITLES"]
fn report() {
    let path = std::env::var("BARDWIDTH_TITLES").expect("BARDWIDTH_TITLES names a file");
    let started = std::time::Instant::now();
    let mut count = 0;
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let mut fields = line.split('\t');
        let title = fields.next().unwrap();
        let mut track = song(title, fields.next().unwrap_or("Uploader"));
        track.music_provenance.youtube_description = fields.next().unwrap_or_default().into();
        println!("{title}\n    {}", describe(&read(&track)));
        count += 1;
    }
    println!("{count} titles in {:?}", started.elapsed());
}

const GAME: &[MusicCategory] = &[MusicCategory::GameSoundtracks];
const ANIME: &[MusicCategory] = &[MusicCategory::Anime];
const FILM: &[MusicCategory] = &[MusicCategory::FilmTv];
const ROCK: &[MusicCategory] = &[MusicCategory::RockMetal];
const RAP_ONLY: &[MusicCategory] = &[MusicCategory::Rap];
const NONE: &[MusicCategory] = &[];

/// Titles are real uploads. Small channels are replaced with a neutral name.
fn check(cases: &[(&str, &str, &[MusicCategory], &str)]) {
    let mut wrong = Vec::new();
    for (title, channel, categories, origin) in cases {
        let evidence = read(&song(title, channel));
        let expected: Categories = categories.iter().copied().collect();
        let found = evidence
            .origin
            .as_ref()
            .map_or("", |origin| origin.name.as_str());
        if evidence.categories != expected || found != *origin {
            wrong.push(format!("{title}\n    {}", describe(&evidence)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_anime_picture_or_word_never_makes_a_phonk_edit_anime_music() {
    for title in [
        "FINAL FORM ☄ Ultimate Anime Phonk Anthem",
        "I have the fastest regeneration ability phonk #anime #animeedit #phonk #amv",
        "The Best Phonk Anime Edit You Will Ever See",
        "🔥 SLAVA PHONK X ANIME EDIT",
        "Pink Hair Anime Girl - Phonk/EDM edit music",
        "Most Insane Anime Phonk Edit 😈 Loucura Letal",
        "Naruto Pain Edit - The Ultimate Phonk Mix",
        "⚔ Epic Anime & Manga Fights Edits x Phonk Music",
        "Demon Slayer Opening Phonk Remix",
        "Hollow Knight OST but it's phonk",
        "Best Anime Openings and Endings Music Mix │Full Songs - Spring 2024",
        "Naruto x one piece x bleach x Dragon ball Edit #animeedit #onepiece #naruto",
        "Luffy and Ace edit / One piece",
        "Every Anime Has THAT One Moment... 🥶🔥",
        "What If Naruto Joined Luffy's Crew?",
        "Minecraft Parody - Revenge",
        "Skyrim - Funny Moments",
        "Attack on Titan - Final Season Reaction",
        "Hollow Knight - All Bosses No Damage",
        "Zelda Official GameChops Copyright Free",
        "Hanging out in Zelda",
        "[FREE] Drake Type Beat - \"Lonely\" | Free Type Beat 2024",
    ] {
        let evidence = read(&song(title, "Uploader"));
        assert!(
            !evidence.categories.intersects(&MusicCategory::WORKS),
            "{title}: {}",
            describe(&evidence)
        );
        assert!(evidence.origin.is_none(), "{title}");
    }
}

#[test]
fn raps_about_a_series_are_rap() {
    check(&[
        (
            "NERDCORE! Naruto Rap! \"Sasuke & Itachi\" !REACTION!",
            "Uploader",
            RAP_ONLY,
            "",
        ),
        (
            "Nightcore - Red [NARUTO Uchiha Rap Song]",
            "Uploader",
            RAP_ONLY,
            "",
        ),
        (
            "[NIGHTCORE] RAP Naruto vs Sasuke FR",
            "Uploader",
            RAP_ONLY,
            "",
        ),
        (
            "Nightcore - One Piece Yonko Rap Cypher",
            "Uploader",
            RAP_ONLY,
            "",
        ),
        ("Goku vs Saitama Rap Battle", "Uploader", RAP_ONLY, ""),
    ]);
}

#[test]
fn genuine_anime_songs_name_their_show() {
    check(&[
        (
            "Undead Unluck | \"Love Call\" - Shiyui | Official Opening 2",
            "Crunchyroll",
            ANIME,
            "Undead Unluck",
        ),
        (
            "Detective Conan | \"Destiny\" - Miki Matsuhashi | Opening 09",
            "Uploader",
            ANIME,
            "Detective Conan",
        ),
        (
            "LUPIN THE 3rd PART 6 | Official Ending Theme: \"MILK TEA\"",
            "TMS Anime",
            ANIME,
            "Lupin III",
        ),
        (
            "Attack on Titan Season 2 - Official Opening Song - Shinzou wo Sasageyo by Linked Horizon",
            "Crunchyroll",
            ANIME,
            "Attack on Titan",
        ),
        (
            "Sword Art Online: Alicization Opening Full『LiSA - ADAMAS』【ENG Sub】",
            "Uploader",
            ANIME,
            "Sword Art Online",
        ),
        (
            "Kuzu no Honkai Ending Full『Sayuri - Heikousen』(ENG SUB)",
            "Uploader",
            ANIME,
            "Scum's Wish",
        ),
        (
            "Fruits Basket S2 OP2 Full [Toki Asako – HOME]",
            "Uploader",
            ANIME,
            "Fruits Basket",
        ),
        (
            "Gintama Opening 5 | Donten (HD)",
            "Uploader",
            ANIME,
            "Gintama",
        ),
        (
            "Black Clover - Opening 10 (HD)",
            "Uploader",
            ANIME,
            "Black Clover",
        ),
        (
            "LOST IN PARADISE (Jujutsu Kaisen Ending Theme Song)",
            "Uploader",
            ANIME,
            "Jujutsu Kaisen",
        ),
        (
            "フジファブリック 『楽園』(TVアニメ「Ｄｒ．ＳＴＯＮＥ」第2期オープニングテーマ)",
            "Uploader",
            ANIME,
            "Dr. Stone",
        ),
        (
            "Kirie and Shuichi | Uzumaki (Anime Series Original Soundtrack)",
            "Uploader",
            ANIME,
            "Uzumaki",
        ),
        ("LiSA - Gurenge", "Uploader", ANIME, "Demon Slayer"),
        ("Hope", "kensuke ushio - Topic", ANIME, ""),
    ]);
}

#[test]
fn genuine_game_music_names_its_game() {
    check(&[
        (
            "The World Ends With You Opening Theme - Twister",
            "Uploader",
            GAME,
            "The World Ends with You",
        ),
        (
            "Hollow Knight OST - City of Tears",
            "Uploader",
            GAME,
            "Hollow Knight",
        ),
        (
            "Hollow Knight - City of Tears",
            "Uploader",
            GAME,
            "Hollow Knight",
        ),
        ("City of Tears", "Christopher Larkin - Topic", GAME, ""),
        (
            "Minecraft - Volume Alpha - Sweden",
            "C418",
            GAME,
            "Minecraft",
        ),
        (
            "Skyrim - Dragonborn (Main Theme)",
            "Uploader",
            GAME,
            "The Elder Scrolls V: Skyrim",
        ),
        (
            "DOOM Eternal OST - The Only Thing They Fear Is You (Mick Gordon) [Doom Eternal Theme]",
            "Uploader",
            GAME,
            "DOOM Eternal",
        ),
        (
            "Undertale OST: 100 - MEGALOVANIA",
            "Uploader",
            GAME,
            "Undertale",
        ),
        (
            "Zelda: Breath of the Wild OST - Hyrule Castle",
            "Uploader",
            GAME,
            "Breath of the Wild",
        ),
        ("Journey OST - Apotheosis", "Uploader", GAME, "Journey"),
        ("Valheim - All Boss Themes", "Uploader", GAME, "Valheim"),
        (
            "Code Vein - Boss Battle Theme - OST",
            "Uploader",
            GAME,
            "CODE VEIN",
        ),
        (
            "SSBB OST - Boss Battle Song 1",
            "Uploader",
            GAME,
            "Super Smash Bros. Brawl",
        ),
        (
            "Death Boss Theme - Castlevania: Belmont's Curse OST (Full Version)",
            "Uploader",
            GAME,
            "Castlevania: Belmont's Curse",
        ),
        (
            "Final Fantasy Legend 3 OST - Boss Fight Battle Theme",
            "Uploader",
            GAME,
            "Final Fantasy",
        ),
    ]);
}

#[test]
fn film_and_series_music_from_any_country_names_its_source() {
    check(&[
        (
            "Game of Thrones Theme (Official Audio)",
            "Uploader",
            FILM,
            "Game of Thrones",
        ),
        (
            "The Imitation Game Soundtrack - Main Theme",
            "Uploader",
            FILM,
            "The Imitation Game",
        ),
        ("Ender's Game OST", "Uploader", FILM, "Ender's Game"),
        (
            "Squid Game Soundtrack - Pink Soldiers",
            "Uploader",
            FILM,
            "Squid Game",
        ),
        (
            "Parasite OST - The Belt of Faith",
            "Uploader",
            FILM,
            "Parasite",
        ),
        (
            "Crash Landing on You OST - Flower",
            "Uploader",
            FILM,
            "Crash Landing on You",
        ),
        (
            "Her Soundtrack - Song on the Beach",
            "Uploader",
            FILM,
            "Her",
        ),
        (
            "Peaky Blinders Theme Song",
            "Uploader",
            FILM,
            "Peaky Blinders",
        ),
        (
            "Money Heist Main Title - My Life Is Going On",
            "Uploader",
            FILM,
            "Money Heist",
        ),
        ("It - Lil Peep type beat", "Uploader", NONE, ""),
    ]);
}

#[test]
fn a_known_performer_settles_every_other_genre() {
    use MusicCategory::*;
    check(&[
        (
            "Queen – Bohemian Rhapsody (Official Video Remastered)",
            "Queen Official",
            ROCK,
            "",
        ),
        (
            "Journey - Don't Stop Believin' (Official Video)",
            "journeyVEVO",
            ROCK,
            "",
        ),
        (
            "Metallica - Fade to black (Official music video) HD",
            "Uploader",
            ROCK,
            "",
        ),
        (
            "Metallica: Enter Sandman (Official Music Video)",
            "Metallica",
            ROCK,
            "",
        ),
        (
            "BROTHERS OF METAL - Fimbulvinter (2024) // Official Music Video // AFM Records",
            "AFM Records",
            ROCK,
            "",
        ),
        (
            "Impellitteri - \"Out Of My Mind (Heavy Metal)\" - Official Music Video",
            "Uploader",
            ROCK,
            "",
        ),
        (
            "Lady Gaga - Abracadabra (Official Music Video)",
            "LadyGagaVEVO",
            &[Pop],
            "",
        ),
        (
            "Bruno Mars - Why You Wanna Fight? [Official Audio]",
            "Bruno Mars",
            &[Pop],
            "",
        ),
        (
            "Pop Smoke - Dior (Official Audio)",
            "POP SMOKE",
            RAP_ONLY,
            "",
        ),
        ("House of the Rising Sun", "The Animals - Topic", ROCK, ""),
        ("Let's Stay Together", "Al Green", &[SoulRnb], ""),
        (
            "I Remember Everything",
            "Kacey Musgraves & Zach Bryan",
            &[CountryFolk],
            "",
        ),
        ("Take Five", "The Dave Brubeck Quartet", &[JazzBlues], ""),
        (
            "Five Spot After Dark",
            "Curtis Fuller Quintet",
            &[JazzBlues],
            "",
        ),
        ("Chopin - Nocturne op.9 No.2", "Uploader", &[Classical], ""),
        (
            "[Electro House] Tristam - Till It's Over [Monstercat Release]",
            "Monstercat",
            &[Electronic],
            "",
        ),
        ("Sad Lofi Hip Hop", "Uploader", &[AmbientLoFi], ""),
        (
            "Interstellar Main Theme - Hans Zimmer",
            "Hans Zimmer",
            FILM,
            "Interstellar",
        ),
        ("Gurenge (Hindi Version)", "Uploader", NONE, ""),
        ("Megalovania", "Uploader", NONE, ""),
    ]);
}

#[test]
fn versions_and_languages_are_labelled_without_changing_the_source() {
    for (title, version, language) in [
        (
            "Demon Slayer Opening Song - Gurenge (Hindi Version) Cover",
            Version::Covers,
            Some(Language::Hindi),
        ),
        (
            "GURENGE - HINDI COVER ⚜||DEMON SLAYER (Kimetsu No Yaiba): 1st Opening Theme song",
            Version::Covers,
            Some(Language::Hindi),
        ),
        (
            "Gurenge Demon Slayer Opening-1 Hindi Cover",
            Version::Covers,
            Some(Language::Hindi),
        ),
        (
            "Demon Slayer - Gurenge (Hindi Version) Cover | Lisa | लाल कमल",
            Version::Covers,
            Some(Language::Hindi),
        ),
        ("Tokyo Ghoul - Unravel | Piano Cover", Version::Covers, None),
        ("Nightcore - Gurenge (Lyrics)", Version::Altered, None),
        ("unravel (slowed + reverb)", Version::Altered, None),
        ("Crossing Field (Live at Budokan)", Version::Live, None),
        (
            "Hollow Knight - Hornet (Metal Remix)",
            Version::Remixes,
            None,
        ),
    ] {
        let evidence = read(&song(title, "Uploader"));
        assert!(
            evidence.versions.contains(version),
            "{title}: {}",
            describe(&evidence)
        );
        assert_eq!(
            evidence
                .language
                .filter(|found| Some(*found) == language || language.is_some()),
            language,
            "{title}"
        );
    }
    for title in [
        "Ed Sheeran - Perfect (Official Music Video)",
        "Aerosmith - I Don't Want to Miss a Thing",
        "Queen - Radio Ga Ga (Radio Edit)",
        "Drake - Facts",
        "The Police - Every Breath You Take",
        "Oasis - Live Forever (Official Video)",
        "Guns N' Roses - Live And Let Die",
        "Love Live! School Idol Project - Snow Halation",
    ] {
        let evidence = read(&song(title, "Uploader"));
        assert_eq!(
            evidence.versions,
            Versions::default(),
            "{title}: {}",
            describe(&evidence)
        );
    }
}

#[test]
fn descriptions_confirm_releases_but_pasted_tags_do_not() {
    let mut track = song("Main Theme (Redux)", "Andrew Hale");
    track.music_provenance.youtube_description = "L.A. Noire Official Soundtrack".into();
    let evidence = read(&track);
    assert_eq!(evidence.origin.unwrap().name, "L.A. Noire");

    let mut track = song("Quiet Passage", "Composer - Topic");
    track.music_provenance.youtube_description =
        "Provided to YouTube by Example Label Quiet Passage · Composer Violet Evergarden (Original Soundtrack)".into();
    assert!(read(&track).categories.contains(MusicCategory::Anime));

    let mut track = song("Midnight run", "Uploader");
    track.music_provenance.youtube_description =
        "tags: anime, naruto, one piece, demon slayer, minecraft, fortnite, music, amv".into();
    let evidence = read(&track);
    assert!(
        !evidence.categories.intersects(&MusicCategory::WORKS),
        "{}",
        describe(&evidence)
    );

    let mut track = song("Naruto Opening 16", "Uploader");
    track.music_provenance.youtube_tags = vec!["anime".into(), "phonk".into()];
    assert!(!read(&track).categories.contains(MusicCategory::Anime));
}

#[test]
fn every_phrase_can_match_a_normalized_title() {
    for term in every_term() {
        assert_eq!(key(term), term, "{term}");
    }
}

#[test]
fn unusual_titles_are_read_without_losing_words_or_time() {
    for title in [
        "",
        "   ",
        "-",
        "((((",
        "\"",
        "🔥🔥🔥",
        "a",
        "::::",
        "【】【】",
        "İ ǅ ﬁ ẞ - ŉ",
    ] {
        let text = Text::parse(title);
        assert_eq!(
            text.key,
            key(title)
                .split(' ')
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        );
        read(&song(title, title));
    }
    let long = "進撃の巨人オープニング ".repeat(40);
    let started = std::time::Instant::now();
    read(&song(&long, &long));
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}
