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
fn videos_about_music_and_songs_by_fans_are_not_that_music() {
    for (title, channel) in [
        ("GOJO SONG | \"Who's Next?\" | [Jujutsu Kaisen]", "Uploader"),
        (
            "SATORU GOJO SONG – \"ABOVE INFINITY\" | Jujutsu Kaisen",
            "Uploader",
        ),
        (
            "\"Reality\" - A Fortnite Song | (Chapter 2 Season 6 Battle Royale)",
            "Uploader",
        ),
        (
            "Satoru Gojo - Blindfold Off (Jujutsu Kaisen) | Uploader",
            "Uploader",
        ),
        ("All Naruto Openings", "Crunchyroll"),
        ("Demon Slayer All Opening 1-3", "Uploader"),
        ("Demon Slayer Hindi Opening Full HD 1080p", "Example Editz"),
        (
            "【Liella!】今までとは趣向が変わる？ユニットのメンバー予想をしてみた！【ラブライブ！スーパースター！！】",
            "Uploader",
        ),
        (
            "Demon Slayer: Kimetsu no Yaiba (Групповое дефиле азия) - That fest 2020",
            "Uploader",
        ),
        (
            "Let's beyblade [Eb] - Sick Kid ft Lucas Rossi | Rocksmith 2014",
            "Uploader",
        ),
        (
            "Stepmania 5/SM5 - Let’s Beyblade! / Sick Kid featuring Lukas Rossi",
            "Uploader",
        ),
        ("osu! Blue Bird - Ikimono-gakari FC", "Uploader"),
        (
            "This is how we say goodbye to TESS in the Game - The Last of Us",
            "Example Gameplays",
        ),
        (
            "The Raven: Legacy of a Master Thief (Credits) (Windows)",
            "Uploader",
        ),
        (
            "The Raven: Legacy of a Master Thief - Chapter 1 / Part 11 (Ending Credits)",
            "Uploader",
        ),
        (
            "MapleStory Europe - Phantom, the Master Thief Animated Intro",
            "Uploader",
        ),
        ("Portal Ending", "Uploader"),
        ("Girl Next Door (Steam Version) - DELTARUNE", "SiIvaGunner"),
        ("Megalovania - Undertale", "GiIvaSunner"),
        ("Odd Time Signatures in Video Game Music", "Uploader"),
        ("The Power of Video Game Music", "Uploader"),
        (
            "Someone talks about video game music | Example Post",
            "Uploader",
        ),
        ("All Elden Ring OST be like:", "Uploader"),
        (
            "Making My Own Indie Game Soundtrack | Forgotten Relics",
            "Uploader",
        ),
        (
            "I attempted building the CRAZIEST Music Sync ever in Minecraft…",
            "Uploader",
        ),
        (
            "Great One's Nightmare - Music inspired by Bloodborne [Epic Choir Bossfight Music]",
            "Uploader",
        ),
        ("Epic Movie theme song", "Uploader"),
        ("Friends Theme", "Uploader"),
    ] {
        let evidence = read(&song(title, channel));
        assert!(
            !evidence.categories.intersects(&MusicCategory::WORKS) && evidence.origin.is_none(),
            "{title}: {}",
            describe(&evidence)
        );
    }
    // A performer can also publish talk and announcements.
    for (title, channel) in [
        (
            "Glenn Gould - Interview about audiences (OFFICIAL)",
            "Glenn Gould",
        ),
        (
            "CES Cru - Catastrophic Event Specialists | In Stores Now!",
            "Uploader",
        ),
        (
            "Inside look at the life of a Pegboard NERD",
            "Pegboard Nerds",
        ),
    ] {
        let evidence = read(&song(title, channel));
        assert!(
            evidence.versions.contains(Version::FanEdits),
            "{title}: {}",
            describe(&evidence)
        );
    }
}

#[test]
fn a_song_named_like_a_performer_is_not_by_that_performer() {
    use MusicCategory::*;
    check(&[
        (
            "Uploader - Wasted Youth (Official Audio)",
            "Uploader",
            NONE,
            "",
        ),
        ("WASTED YOUTH (Official Audio)", "Uploader", NONE, ""),
        ("Someone - Laika (Official Video)", "Uploader", NONE, ""),
        (
            "Wasted Youth - Problem Child (Music Video)",
            "Uploader",
            ROCK,
            "",
        ),
        (
            "Vance Joy - 'Riptide' Official Video",
            "Mushroom",
            &[Pop],
            "",
        ),
        ("Riptide- Vance Joy", "Hunter Music", &[Pop], ""),
        (
            "Bill Conti's music score from NORTH AND SOUTH, The TV.Series (Book I) End Titles.",
            "RM",
            FILM,
            "North and South",
        ),
        (
            "Taz Lazuli - Park Avenue - The Jazz Hop Café",
            "Uploader",
            &[AmbientLoFi],
            "",
        ),
    ]);
}

#[test]
fn official_uploads_are_recognized_under_the_names_performers_use() {
    use MusicCategory::*;
    let pop = &[Anime, Pop];
    let rock = &[Anime, RockMetal];
    check(&[
        ("KICK BACK", "Kenshi Yonezu 米津玄師", pop, "Chainsaw Man"),
        ("米津玄師 KICK BACK", "米津玄師", pop, "Chainsaw Man"),
        (
            "米津玄師 MV「ピースサイン」",
            "米津玄師",
            pop,
            "My Hero Academia",
        ),
        ("廻廻奇譚 / Eve MV", "Eve", pop, "Jujutsu Kaisen"),
        (
            "YOASOBI「アイドル」 Official Music Video",
            "Ayase / YOASOBI",
            pop,
            "Oshi no Ko",
        ),
        (
            "いきものがかり 『ブルーバード』Music Video",
            "いきものがかり Official YouTube Channel",
            pop,
            "Naruto Shippuden",
        ),
        (
            "LiSA『紅蓮華』-MUSiC CLiP-",
            "LiSA Official YouTube",
            ANIME,
            "Demon Slayer",
        ),
        (
            "【Ado】新時代 (ウタ from ONE PIECE FILM RED)",
            "Ado",
            pop,
            "One Piece",
        ),
        (
            "Official髭男dism - ミックスナッツ [Official Video]",
            "Official髭男dism",
            rock,
            "Spy x Family",
        ),
        (
            "女王蜂 『メフィスト(MEPHISTO)』Official MV",
            "女王蜂 (ZIYOOU-VACHI)",
            rock,
            "Oshi no Ko",
        ),
        (
            "KANA-BOON 『シルエット』Music Video",
            "KANA-BOON",
            rock,
            "Naruto Shippuden",
        ),
        (
            "RADWIMPS - 前前前世 (movie ver.) [Official Music Video]",
            "radwimpsstaff",
            ANIME,
            "Your Name",
        ),
        (
            "Linked Horizon / 紅蓮の弓矢",
            "Uploader",
            ANIME,
            "Attack on Titan",
        ),
        ("Bauklötze", "澤野弘之 / SawanoHiroyuki[nZk]", ANIME, ""),
        (
            "Godfrey, First Elden Lord",
            "Tai Tomisawa - Topic",
            GAME,
            "",
        ),
        ("It's Going Down Now", "Azumi Takahashi - Topic", GAME, ""),
        // A Japanese title alone names no performer.
        ("「怪物」", "Uploader", NONE, ""),
        ("アイドル", "Uploader", NONE, ""),
    ]);
}

#[test]
fn a_name_shared_by_several_works_goes_to_the_right_one() {
    check(&[
        (
            "Naruto Shippuden OST - Saika (Colourful Mist) Extended",
            "Uploader",
            ANIME,
            "Naruto Shippuden",
        ),
        (
            "Naruto Shippuden - Samidare |EXTENDED| (Early Summer Rain)",
            "Uploader",
            ANIME,
            "Naruto Shippuden",
        ),
        (
            "One Piece Film Gold Ost - Daigyakuten",
            "Uploader",
            ANIME,
            "One Piece",
        ),
        (
            "Garp Galaxy Impact Theme One Piece EP 1114 Soundtrack ♪",
            "Uploader",
            ANIME,
            "One Piece",
        ),
        (
            "HALO - Theme Song LIVE | ORCHESTRA & CHOIR CONCERT [HQ] Music from OST Soundtrack",
            "Uploader",
            GAME,
            "Halo",
        ),
        (
            "Undertale Ending Credits Song",
            "Uploader",
            GAME,
            "Undertale",
        ),
        (
            "Pokémon Scarlet & Violet - Final Boss Battle Music (HQ)",
            "Uploader",
            GAME,
            "Pokémon Scarlet and Violet",
        ),
        (
            "Fortnite Lobby Music - Chapter 2 Season 4",
            "Uploader",
            GAME,
            "Fortnite",
        ),
        (
            "Persona 5 Opening - Wake Up, Get Up, Get Out There",
            "Uploader",
            GAME,
            "Persona 5",
        ),
        (
            "Beat Saber OST2 - Unlimited Power",
            "Uploader",
            GAME,
            "Beat Saber",
        ),
        (
            "Friends Theme Song - I'll Be There for You",
            "Uploader",
            FILM,
            "Friends",
        ),
    ]);
}

#[test]
fn a_title_used_for_something_else_names_no_work() {
    use MusicCategory::*;
    let other = &[OtherSoundtracks];
    check(&[
        (
            "Steal the mamba GT mission OST | (Extended in-game version)",
            "Uploader",
            other,
            "",
        ),
        (
            "Gta 6: Steal the mamba GT mission OST | (Extended in-game version)",
            "Uploader",
            GAME,
            "Grand Theft Auto VI",
        ),
        (
            "Lauv - Steal The Show [lyrics] | 엘리멘탈 OST",
            "Uploader",
            &[OtherSoundtracks, Pop],
            "",
        ),
        (
            "Quasar from \"I Am Everything\" (Original Soundtrack/Visualizer)",
            "Uploader",
            other,
            "",
        ),
        (
            "Epic Dramatic Trailer Music - Afterimage",
            "Uploader",
            NONE,
            "",
        ),
        (
            "Afterimage OST - Forgotten Lands",
            "Uploader",
            GAME,
            "Afterimage",
        ),
        (
            "Final Fantasy Type-0 Soundtrack - Tempus Bellum",
            "Uploader",
            GAME,
            "Final Fantasy",
        ),
        (
            "Lost in the Shadows (2016) - Motion Picture Soundtrack",
            "Uploader",
            FILM,
            "Lost In The Shadows",
        ),
        (
            "Nier Automata LoFi OST - Thoughts of a Dying Android (Black Box)",
            "Uploader",
            GAME,
            "NieR: Automata",
        ),
        (
            "Gohan - I am The Rage | Dragon Ball ( Lyric Video )",
            "Uploader",
            NONE,
            "",
        ),
        (
            "Example - Heavy Metal (Official Music Video)",
            "Uploader",
            &[Pop, Rap],
            "",
        ),
        (
            "Somebody - Heavy Metal (Official Music Video)",
            "Uploader",
            NONE,
            "",
        ),
        (
            "RESIDENT EVIL || Partners Till The End | Beauté & The Beat (Official Music Video)",
            "Uploader",
            NONE,
            "",
        ),
    ]);
}

#[test]
fn channels_are_matched_by_their_complete_name_first() {
    use MusicCategory::*;
    let trailer = &[OtherSoundtracks, Classical];
    check(&[
        ("Believe", "Immediate Music - Topic", trailer, ""),
        (
            "The Residents' Voodoo Doll",
            "theresidents",
            &[RockMetal, Electronic],
            "",
        ),
        ("Heavy rotation", "Hunter Music", NONE, ""),
        ("Hello Goodbye", "YB", NONE, ""),
        (
            "Somebody - Crazy Town (Official Audio)",
            "Uploader",
            NONE,
            "",
        ),
        ("Butterfly - Crazy Town", "Uploader", &[Rap, RockMetal], ""),
        ("Spectre • Main Title", "Uploader", FILM, "Spectre"),
    ]);
}

#[test]
fn arrangements_collections_and_excerpts_are_recognized_in_any_script() {
    for (title, version) in [
        (
            "【ピアノソロ】 ずっと真夜中でいいのに。- ultra魂",
            Version::Covers,
        ),
        (
            "人生のメリーゴーランド ピアノ（ぷりんと楽譜・上級） スタジオジブリ 「ハウルの動く城」",
            Version::Covers,
        ),
        (
            "Hans Zimmer - Interstellar: Main Theme [EPIC Piano Solo]",
            Version::Covers,
        ),
        (
            "Sick Kid - Let's Beyblade (vocals backing track)",
            Version::Covers,
        ),
        (
            "呪術廻戦 《全OP主題歌》｜廻廻奇譚｜VIVID VICE｜青のすみか",
            Version::FanEdits,
        ),
        ("Demon Slayer Openings 1-4", Version::FanEdits),
        ("Top Anime Ending Spring 2023", Version::FanEdits),
        (
            "ずっと真夜中でいいのに。『ぐされ』Trailer（ZUTOMAYO – GUSARE）",
            Version::FanEdits,
        ),
        ("Lester Chambers - My Girl [Preview]", Version::FanEdits),
        ("Scarface - Sosa phone call scene", Version::FanEdits),
        (
            "The Call of Cthulhu Audiobook by H. P. Lovecraft",
            Version::FanEdits,
        ),
        (
            "kaash paige - Love Songs [GLMV] Ft. fans",
            Version::FanEdits,
        ),
        ("Call of Duty_20250403163245", Version::FanEdits),
        ("How the song \"Undertale\" Hits Home", Version::FanEdits),
        (
            "【MAD】呪術廻戦 懐玉・玉折(過去編) [青のすみか/キタニタツヤ]",
            Version::FanEdits,
        ),
        (
            "【ヲタ芸】Dr.STONE OP/三原色【PELICAN FANCLUB】",
            Version::FanEdits,
        ),
        ("Minecraft Music Animation Believer", Version::FanEdits),
        (
            "Stranger Things - Finale Ending Music - Fan OST",
            Version::FanEdits,
        ),
        (
            "How Hans Zimmer Created the Score for 'Dune: Part Three'",
            Version::FanEdits,
        ),
        (
            "A Conversation with RALPH HARDIMON, hosted by Somebody",
            Version::FanEdits,
        ),
        (
            "Jam - Michael Jackson / J-San Choreography",
            Version::FanEdits,
        ),
        ("Spectre- Opening Tracking Shot in 1080p", Version::FanEdits),
        (
            "【Acoustic ver.】KAIKAIKITAN (廻廻奇譚) / Eve 【JUJUTSU KAISEN OP】",
            Version::Covers,
        ),
        (
            "Sangenshoku - Dr. Stone OP 2 | PELICAN FANCLUB (piano)",
            Version::Covers,
        ),
        (
            "Joe Hisaishi - The Merry-Go-Round of Life (Full Orchestral Transcription)",
            Version::Covers,
        ),
    ] {
        let evidence = read(&song(title, "Uploader"));
        assert!(
            evidence.versions.contains(version),
            "{title}: {}",
            describe(&evidence)
        );
    }
    for title in [
        "Chopin - Nocturne op.9 No.2 (Piano Solo)",
        "E.S. Posthumus - Unstoppable (Sherlock Holmes Trailer soundtrack)",
        "Elden Ring Nightreign Trailer Music",
        "Billie Eilish - Ocean Eyes",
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
fn channels_say_who_plays_a_theme_and_what_a_video_is() {
    for (title, channel, version) in [
        ("Let Her Go - Hyouka", "ExampleAMVs", Version::FanEdits),
        (
            "LISTEN: Lee Greenwood, new version of 'God Bless the USA'",
            "Example News",
            Version::FanEdits,
        ),
        (
            "Interstellar - Main Theme",
            "Example Piano",
            Version::Covers,
        ),
        (
            "Sangenshoku (From \"Dr. Stone\")",
            "Somebody Else - Topic",
            Version::Covers,
        ),
    ] {
        let evidence = read(&song(title, channel));
        assert!(
            evidence.versions.contains(version),
            "{title}: {}",
            describe(&evidence)
        );
    }
    for (title, channel) in [
        ("Sangenshoku", "PELICAN FANCLUB - Topic"),
        ("Interstellar - Main Theme", "Hans Zimmer - Topic"),
        (
            "Demon Slayer Opening [LiSA-Gurenge] with Hindi transcription",
            "Uploader",
        ),
    ] {
        let evidence = read(&song(title, channel));
        assert_eq!(
            evidence.versions,
            Versions::default(),
            "{title}: {}",
            describe(&evidence)
        );
    }
}

#[test]
fn a_show_named_after_the_song_is_an_edit_until_something_proves_otherwise() {
    check(&[
        ("Another Love || A Silent Voice", "Uploader", NONE, ""),
        ("Let Her Go - Hyouka", "Uploader", NONE, ""),
        ("Freeman Guerrilla Warfare #5", "Uploader", NONE, ""),
        (
            "My Hero Academia - You Say Run",
            "Uploader",
            ANIME,
            "My Hero Academia",
        ),
        (
            "My Hero Academia: You're Next OST - Battle",
            "Uploader",
            ANIME,
            "My Hero Academia",
        ),
        (
            "Silent Love (Main Theme) - Joe Hisaishi (A Scene at the Sea Soundtrack)",
            "Uploader",
            &[MusicCategory::Anime, MusicCategory::FilmTv],
            "",
        ),
        (
            "Sarah Schachner: Predator - Badlands [Extended Theme Suite]",
            "Uploader",
            FILM,
            "Predator: Badlands",
        ),
    ]);
    // A fight or a menu has music, but the video's own details decide.
    for title in [
        "The Legend of Zelda Skyward Sword: Demon King Demise Final Boss",
        "Legend of Dragoon - Boss Battle 1 (Extended)",
        "Another Love - Minecraft",
    ] {
        let evidence = read(&song(title, "Uploader"));
        assert!(evidence.tentative, "{title}: {}", describe(&evidence));
    }
}

#[test]
fn clips_previews_and_shared_names_do_not_count_as_that_music() {
    let versions = |title: &str, channel: &str| read(&song(title, channel)).versions;
    for (title, channel) in [
        (
            "Darkane - Clip of the Week #14 - Guest performances",
            "Darkane",
        ),
        ("LiSA \"Black Box\" -Concept Teaser 1-", "Uploader"),
        (
            "IGNITION w/ ANGGER DIMAS | TEASER VIDEO | 11/29/12",
            "Uploader",
        ),
        ("ELENOWEN - Promo", "elenowen"),
        ("LiSAコメント動画", "Uploader"),
        (
            "Charlie Green - Semi Final Britains Got Talent 28/5/08",
            "Uploader",
        ),
        (
            "New FEN song Consequence -- New DARKANE -- New DAGOBA",
            "rockandmetalnewz",
        ),
        (
            "Bofuri OP Parodi Lirik Indonesia | Junjou No Afilia - Kyuukyoku Unbalance!",
            "Uploader",
        ),
        (
            "TVアニメ『スケートリーディング☆スターズ』キャラクターソングミニアルバム① 試聴動画",
            "Uploader",
        ),
        (
            "David Oistrakh: The Violinist Who Revolutionized Classical Music",
            "Uploader",
        ),
        ("Undertale | ALL Undertale Naming Eastereggs!", "Uploader"),
        ("25 Questions with Stick To Your Guns", "Uploader"),
        (
            "Ramin Djawadi on Composing the Music of 3 Body Problem | Netflix",
            "Uploader",
        ),
        (
            "9th Wonder & Alchemist Style Beat Hip Hop Underground Instrumental",
            "Uploader",
        ),
        (
            "Mirror's Edge Catalyst - Still Alive (Game Music Video)",
            "Uploader",
        ),
        ("Audiosurf - Darude - Sandstorm", "Uploader"),
    ] {
        assert!(
            versions(title, channel).contains(Version::FanEdits),
            "{title}"
        );
    }
    // Music written for a trailer is a complete track.
    for (title, channel) in [
        (
            "Hi-Finesse - Spectra (\"Fury - International Trailer 2\" Music)",
            "Uploader",
        ),
        (
            "The Amazing Spider-Man 2 - Final Trailer Music | Hi-Finesse - Millenia",
            "Uploader",
        ),
        ("Imagine Dragons - Enemy (Official Music Video)", "Uploader"),
        ("Hans Zimmer - Time (Extended Version)", "Uploader"),
        ("Joe Hisaishi - Summer (Original Version)", "Uploader"),
        ("Blink-182 - What's My Age Again? 1999", "Uploader"),
    ] {
        assert_eq!(versions(title, channel), Versions::default(), "{title}");
    }
    for title in [
        "LiSA「ブラックボックス」 but without the vocals",
        "Imagine Dragons - Believer | Hard Rock Version",
        "Ed Sheeran - Perfect - Male Version",
        "Coldplay - Yellow (Choir Version)",
        "Ed Sheeran - Perfect (Acoustic Version)",
        "Hans Zimmer - Interstellar Theme | EPIC EMOTIONAL VERSION",
        "Interstellar (Main Theme Piano)",
        "Naruto - Sadness and Sorrow | CINEMATIC VERSION (Hans Zimmer Style)",
        "Len Kagamine- Uragiri no Yuuyake [Theatre Brook]",
        "Uragiri no Yuuyake [THEATRE BROOK] - Durarara!! Opening (Isolated Tracks)",
        "GLADIATOR - Hans Zimmer & Lisa Gerrard, arr. Frank Bernaerts - Concert Band Version",
    ] {
        assert!(
            versions(title, "Uploader").contains(Version::Covers),
            "{title}"
        );
    }
    for (title, channel) in [
        ("Undertale", "Sheet Music Boss"),
        ("Elden Ring (from \"Elden Ring\")", "ROZEN"),
        (
            "Attack on Titan OST - YouSeeBIGGIRL/T:T",
            "Samuel Kim Music",
        ),
    ] {
        assert!(
            versions(title, channel).contains(Version::Covers),
            "{title}"
        );
    }
    // The performer can publish an own song in another arrangement.
    for title in [
        "Ed Sheeran - Perfect (Acoustic Version)",
        "Perfect (Piano Version)",
    ] {
        assert_eq!(
            versions(title, "Ed Sheeran"),
            Versions::default(),
            "{title}"
        );
    }
    check(&[
        // A song can have the name of a band or of a style.
        (
            "\"Show Of Hands\" by Chris Brook prod. by Mark Merren [Official Music Video]",
            "Uploader",
            NONE,
            "",
        ),
        ("LOFI (Video Oficial)", "Uploader", NONE, ""),
        // Two performers called Lucero make different kinds of music.
        ("Lucero - Ya No (Video Oficial)", "Uploader", NONE, ""),
        (
            "GTA VI Official Soundtrack | Rockstar Games",
            "Uploader",
            GAME,
            "Grand Theft Auto VI",
        ),
        (
            "FALLEN LEAVES - Miracle Of Sound ft Vaatividya (Elden Ring Song)",
            "miracleofsound",
            ROCK,
            "",
        ),
        // On the channel of the performer, the other half of the title is the song.
        ("Jessie Reyez - Body Count", "Jessie Reyez", NONE, ""),
        (
            "BRONZE AVERY - HEATWAVE (Official Video)",
            "BRONZE AVERY",
            NONE,
            "",
        ),
        ("Isenmor - Saxon Shore", "Isenmor", NONE, ""),
        ("Body Count (Official Audio) - Shilow", "Shilow", NONE, ""),
        ("Body Count - Black Hoodie", "Uploader", ROCK, ""),
        (
            "Listen if you like Benson Boone and Ritt Momney - Feel the Change",
            "Uploader",
            NONE,
            "",
        ),
        // The song belongs to one show, whatever game the video shows.
        (
            "Genshin Impact Anime Opening「 Ikimonogakari - Netsujou no Spectrum 」",
            "Uploader",
            ANIME,
            "The Seven Deadly Sins",
        ),
        (
            "Road to Empress OST - Main Theme HD 1080p",
            "Uploader",
            GAME,
            "Road to Empress",
        ),
        // Official spellings drop the long vowels that fans write out.
        (
            "Netsujō no Spectrum - Ikimono Gakari",
            "Uploader",
            ANIME,
            "The Seven Deadly Sins",
        ),
        (
            "Netsujo no Spectrum - Ikimono Gakari",
            "Uploader",
            ANIME,
            "The Seven Deadly Sins",
        ),
        (
            "Hōseki no Kuni OST - Main Theme",
            "Uploader",
            ANIME,
            "Land of the Lustrous",
        ),
    ]);
}

#[test]
fn a_translation_by_somebody_else_is_marked() {
    for (title, channel, translated) in [
        (
            "Gurenge 🔥 | Demon Slayer | Hindi Version | Full Song",
            "Uploader",
            true,
        ),
        (
            "Demon Slayer - Gurenge (Version en Español)",
            "Uploader",
            true,
        ),
        ("Ed Sheeran - Perfect (Hindi Version)", "Uploader", true),
        ("Ed Sheeran - Perfect (Hindi Version)", "Ed Sheeran", false),
        ("YOASOBI - Idol (English Ver.)", "YOASOBI", false),
        ("One Piece Opening 1 (English Version)", "Uploader", false),
        (
            "Demon Slayer - \"Gurenge\" (FULL Opening) | ENGLISH Ver",
            "Uploader",
            true,
        ),
        ("Arijit Singh - Tum Hi Ho (Hindi Song)", "Uploader", false),
        ("Demon Slayer OP - Gurenge (Hindi Sub)", "Uploader", false),
    ] {
        let evidence = read(&song(title, channel));
        assert_eq!(
            evidence.translated,
            translated,
            "{title}: {}",
            describe(&evidence)
        );
    }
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
