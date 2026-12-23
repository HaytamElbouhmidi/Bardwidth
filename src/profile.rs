//! Bardwidth v0.23.0 | Game moments in plain words, and the music that fits them.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameGenre {
    #[default]
    Auto,
    ActionRpg,
    ActionAdventure,
    Fighting,
    Simulation,
    Moba,
    Shooter,
    Racing,
    Platformer,
    TurnBased,
    Strategy,
    Survival,
    Sports,
    Sandbox,
}

impl GameGenre {
    pub const ALL: [Self; 14] = [
        Self::Auto,
        Self::ActionRpg,
        Self::ActionAdventure,
        Self::Fighting,
        Self::Simulation,
        Self::Moba,
        Self::Shooter,
        Self::Racing,
        Self::Platformer,
        Self::TurnBased,
        Self::Strategy,
        Self::Survival,
        Self::Sports,
        Self::Sandbox,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automatic",
            Self::ActionRpg => "Action RPG",
            Self::ActionAdventure => "Action adventure",
            Self::Fighting => "Fighting",
            Self::Simulation => "Simulation",
            Self::Moba => "MOBA",
            Self::Shooter => "Shooter",
            Self::Racing => "Racing",
            Self::Platformer => "Platformer",
            Self::TurnBased => "Turn-based",
            Self::Strategy => "Strategy",
            Self::Survival => "Survival",
            Self::Sports => "Sports",
            Self::Sandbox => "Sandbox",
        }
    }

    /// Infer presets from known game processes. A generic launcher can run many games.
    pub fn infer(executable: &str) -> Self {
        let file = executable
            .trim()
            .trim_matches('"')
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let stem = file.strip_suffix(".exe").unwrap_or(&file);
        match stem {
            "league of legends"
            | "dota2"
            | "deadlock"
            | "heroesofthestorm_x64"
            | "smite"
            | "smite2" => Self::Moba,
            "tesv" | "skyrimse" | "skyrimvr" | "witcher3" | "eldenring" | "darksoulsiii"
            | "cyberpunk2077" | "monsterhunterworld" | "monsterhunterwilds" => Self::ActionRpg,
            "gta5" | "gta5_enhanced" | "rdr2" => Self::ActionAdventure,
            "streetfighter6" | "tekken 8" | "tekken8-win64-shipping" => Self::Fighting,
            "eurotrucks2" | "amtrucks" | "bongocat" => Self::Simulation,
            "cs2"
            | "rainbowsix"
            | "rainbowsix_vulkan"
            | "tf_win64"
            | "tf_linux64"
            | "tslgame"
            | "valorant-win64-shipping"
            | "overwatch"
            | "r5apex"
            | "r5apex_dx12"
            | "bf2042"
            | "fortniteclient-win64-shipping"
            | "cod" => Self::Shooter,
            "forzahorizon5"
            | "forzahorizon4"
            | "forza_motorsport"
            | "iracingsim64dx11"
            | "f1_24"
            | "f1_25"
            | "acc"
            | "sonicracingcrossworlds"
            | "sonicracingcrossworldssteam"
            | "sonicracingcrossworldsdemo"
            | "supertuxkart" => Self::Racing,
            "sonicfrontiers"
            | "sonicmania"
            | "sonicgenerations"
            | "sonic_x_shadow_generations"
            | "sonic forces"
            | "sonicsuperstars"
            | "supertux2"
            | "hollow knight silksong" => Self::Platformer,
            "p5r" | "bg3" | "bg3_dx11" | "slaythespire2" => Self::TurnBased,
            "starcraft ii" | "sc2_x64" | "aoe2de_s" | "civilizationvi" | "civilizationvii" => {
                Self::Strategy
            }
            "rustclient"
            | "dayz_x64"
            | "7daystodie"
            | "theforest"
            | "sonsoftheforest"
            | "palworld"
            | "palworld-win64-shipping" => Self::Survival,
            "rocketleague" => Self::Sports,
            "minecraft.windows"
            | "stardew valley"
            | "terraria"
            | "tmodloader"
            | "nms"
            | "factorio"
            | "factorygame-win64-shipping"
            | "starcitizen" => Self::Sandbox,
            _ => Self::Auto,
        }
    }

    /// Use an explicit game title when a host process can run several games.
    pub fn infer_title(title: &str) -> Self {
        let title = normalize_title(title);
        TITLE_PRESETS
            .iter()
            .find_map(|(genre, names)| {
                names
                    .iter()
                    .any(|name| contains_words(&title, name))
                    .then_some(*genre)
            })
            .unwrap_or_default()
    }

    /// Pick a conservative default while no game event or visual cue has matched.
    pub fn fallback(self, motion: u8) -> Situation {
        match (self, motion.min(2)) {
            (Self::Moba | Self::Shooter | Self::Survival, 2) => Situation::Combat,
            (
                Self::Auto
                | Self::Moba
                | Self::Shooter
                | Self::Strategy
                | Self::Racing
                | Self::Platformer
                | Self::TurnBased
                | Self::Survival
                | Self::Sports
                | Self::Fighting
                | Self::Simulation,
                _,
            ) => Situation::Traversal,
            (_, 0) => Situation::Exploration,
            (_, 1) => Situation::Traversal,
            (_, _) => Situation::Combat,
        }
    }
}

// Match games with specific genres before broader franchise names.
const TITLE_PRESETS: &[(GameGenre, &[&str])] = &[
    (
        GameGenre::Racing,
        &[
            "assetto corsa",
            "supertuxkart",
            "forza",
            "gran turismo",
            "iracing",
            "mario kart",
            "need for speed",
            "sonic racing",
            "sonic riders",
            "f1 23",
            "f1 24",
            "f1 25",
            "f1 26",
        ],
    ),
    (
        GameGenre::Simulation,
        &[
            "euro truck simulator",
            "american truck simulator",
            "flight simulator",
        ],
    ),
    (
        GameGenre::Fighting,
        &["street fighter", "tekken", "mortal kombat", "guilty gear"],
    ),
    (
        GameGenre::ActionAdventure,
        &[
            "grand theft auto v",
            "red dead redemption 2",
            "phantom blade zero",
        ],
    ),
    (
        GameGenre::Sports,
        &[
            "mario tennis",
            "mario golf",
            "rocket league",
            "ea sports fc",
            "nba 2k",
        ],
    ),
    (
        GameGenre::Moba,
        &[
            "league of legends",
            "dota 2",
            "dota2",
            "valve deadlock",
            "pokemon unite",
            "heroes of the storm",
            "smite",
        ],
    ),
    (
        GameGenre::Shooter,
        &[
            "counter strike 2",
            "cs2",
            "fortnite",
            "apex legends",
            "call of duty",
            "overwatch",
            "valorant",
            "rainbow six siege",
            "team fortress 2",
            "pubg battlegrounds",
            "arc raiders",
            "escape from tarkov",
        ],
    ),
    (
        GameGenre::ActionRpg,
        &[
            "pokemon legends z a",
            "the legend of zelda",
            "zelda",
            "elden ring",
            "dark souls",
            "skyrim",
            "the witcher",
            "monster hunter",
            "cyberpunk 2077",
            "diablo",
        ],
    ),
    (
        GameGenre::TurnBased,
        &[
            "pokemon",
            "super mario rpg",
            "paper mario",
            "mario luigi",
            "persona 5",
            "baldur s gate 3",
            "slay the spire",
            "limbus company",
        ],
    ),
    (
        GameGenre::Platformer,
        &[
            "sonic",
            "supertux",
            "super mario",
            "hollow knight",
            "celeste",
            "cuphead",
            "mega man",
        ],
    ),
    (
        GameGenre::Strategy,
        &[
            "age of empires",
            "starcraft",
            "civilization",
            "teamfight tactics",
        ],
    ),
    (
        GameGenre::Survival,
        &[
            "dayz",
            "7 days to die",
            "sons of the forest",
            "palworld",
            "subnautica",
            "the long dark",
        ],
    ),
    (
        GameGenre::Sandbox,
        &[
            "minecraft",
            "terraria",
            "stardew valley",
            "factorio",
            "no man s sky",
            "satisfactory",
        ],
    ),
];

fn normalize_title(title: &str) -> String {
    let mut normalized = String::with_capacity(title.len());
    for value in title.chars().flat_map(char::to_lowercase) {
        match value {
            'é' => normalized.push('e'),
            '\u{0300}'..='\u{036f}' => {}
            word if word.is_alphanumeric() => normalized.push(word),
            _ if !normalized.is_empty() && !normalized.ends_with(' ') => normalized.push(' '),
            _ => {}
        }
    }
    normalized
}

fn contains_words(title: &str, needle: &str) -> bool {
    let bytes = title.as_bytes();
    title.match_indices(needle).any(|(start, matched)| {
        let end = start + matched.len();
        (start == 0 || bytes[start - 1] == b' ') && (end == bytes.len() || bytes[end] == b' ')
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Situation {
    Waiting,
    Exploration,
    Traversal,
    Stealth,
    Combat,
    Boss,
    LowHealth,
    ObjectiveDefense,
    RacePressure,
    Victory,
    Recovery,
    ReadyCheck,
    Selection,
    Preparation,
    Loading,
    Menu,
    Dialogue,
    Cinematic,
    Downed,
    Death,
    Respawning,
    Spectating,
    Defeat,
    Results,
    Reconnecting,
    Planning,
    Crafting,
    Idle,
}

impl Situation {
    pub const ALL: [Self; 28] = [
        Self::Waiting,
        Self::ReadyCheck,
        Self::Selection,
        Self::Preparation,
        Self::Loading,
        Self::Menu,
        Self::Exploration,
        Self::Traversal,
        Self::Stealth,
        Self::Planning,
        Self::Crafting,
        Self::Dialogue,
        Self::Cinematic,
        Self::Combat,
        Self::Boss,
        Self::LowHealth,
        Self::ObjectiveDefense,
        Self::RacePressure,
        Self::Victory,
        Self::Defeat,
        Self::Results,
        Self::Downed,
        Self::Death,
        Self::Respawning,
        Self::Spectating,
        Self::Recovery,
        Self::Reconnecting,
        Self::Idle,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting for a match",
            Self::Exploration => "Quiet moment",
            Self::Traversal => "On the move",
            Self::Stealth => "Sneaking",
            Self::Combat => "Lots of action",
            Self::Boss => "Boss fight",
            Self::LowHealth => "Almost defeated",
            Self::ObjectiveDefense => "Base under attack",
            Self::RacePressure => "Close race",
            Self::Victory => "You won",
            Self::Recovery => "Catching your breath",
            Self::ReadyCheck => "Match found",
            Self::Selection => "Choosing a character",
            Self::Preparation => "Before the match",
            Self::Loading => "Loading",
            Self::Menu => "Menu",
            Self::Dialogue => "Conversation",
            Self::Cinematic => "Story scene",
            Self::Downed => "Knocked down",
            Self::Death => "You died",
            Self::Respawning => "Coming back soon",
            Self::Spectating => "Watching others",
            Self::Defeat => "You lost",
            Self::Results => "Results",
            Self::Reconnecting => "Reconnecting",
            Self::Planning => "Planning a turn",
            Self::Crafting => "Crafting and inventory",
            Self::Idle => "Away from the game",
        }
    }

    /// One plain sentence for the explanation box.
    pub fn help(self) -> &'static str {
        match self {
            Self::Waiting => "Searching for a match or waiting for other players.",
            Self::Exploration => {
                "Little is happening. Looking around, building, reading or planning."
            }
            Self::Traversal => {
                "Something keeps happening, but it is not a fight. Travelling, platforming or ordinary play."
            }
            Self::Stealth => "Staying unseen near enemies.",
            Self::Combat => "Fights, chases, explosions and everything else that is loud and fast.",
            Self::Boss => "A strong enemy with its own health bar.",
            Self::LowHealth => "Your health is nearly gone.",
            Self::ObjectiveDefense => "Something you have to protect is being attacked.",
            Self::RacePressure => "The last lap or a tight finish.",
            Self::Victory => "The game shows that you won.",
            Self::Recovery => "The moment after danger, while you heal or regroup.",
            Self::ReadyCheck => "A match is ready and waits for you to accept.",
            Self::Selection => "Picking a character, team, map or equipment.",
            Self::Preparation => "The time between joining a match and the start.",
            Self::Loading => "A loading screen.",
            Self::Menu => "The main menu, settings or a pause screen.",
            Self::Dialogue => "Characters are talking and you read or choose answers.",
            Self::Cinematic => "A film scene that tells the story.",
            Self::Downed => "You are down and a teammate can still help.",
            Self::Death => "Your character died or left the round.",
            Self::Respawning => "The countdown until you play again.",
            Self::Spectating => "You are out and watch the others play.",
            Self::Defeat => "The game shows that you lost.",
            Self::Results => "Scores and rewards after a match.",
            Self::Reconnecting => "The game is connecting to its server again.",
            Self::Planning => "Thinking about the next move in a turn-based game.",
            Self::Crafting => "Making things or sorting what you carry.",
            Self::Idle => "Nothing has moved for a while.",
        }
    }

    pub fn is_queue_phase(self) -> bool {
        matches!(self, Self::Waiting | Self::ReadyCheck | Self::Selection)
    }

    pub fn is_preparation(self) -> bool {
        matches!(
            self,
            Self::ReadyCheck
                | Self::Selection
                | Self::Preparation
                | Self::Planning
                | Self::Crafting
        )
    }

    pub fn is_narrative(self) -> bool {
        matches!(self, Self::Dialogue | Self::Cinematic)
    }

    pub fn is_outcome(self) -> bool {
        matches!(self, Self::Victory | Self::Defeat | Self::Results)
    }

    /// A visible phase that interrupts ordinary player combat, rather than a motion estimate.
    pub fn is_interruption(self) -> bool {
        matches!(
            self,
            Self::Waiting
                | Self::ReadyCheck
                | Self::Selection
                | Self::Preparation
                | Self::Loading
                | Self::Menu
                | Self::Dialogue
                | Self::Cinematic
                | Self::Death
                | Self::Respawning
                | Self::Spectating
                | Self::Reconnecting
                | Self::Planning
                | Self::Crafting
                | Self::Idle
        )
    }

    /// These corroborated phases replace previous combat, health and motion observations.
    pub fn is_lifecycle(self) -> bool {
        self.is_interruption() || self.is_outcome() || self == Self::Downed
    }

    pub fn default_rule(self, genre: GameGenre) -> SituationRule {
        use Mood::*;
        let (energy, mood) = match (self, genre) {
            (
                Self::Waiting
                | Self::ReadyCheck
                | Self::Selection
                | Self::Preparation
                | Self::Loading
                | Self::Menu
                | Self::Dialogue
                | Self::Cinematic
                | Self::Respawning
                | Self::Results
                | Self::Reconnecting
                | Self::Planning
                | Self::Crafting
                | Self::Idle,
                _,
            ) => (0, Ambient),
            (Self::Downed, _) => (2, Tense),
            (Self::Death | Self::Defeat, _) => (0, Somber),
            (Self::Spectating, _) => (1, Any),
            (
                Self::Exploration,
                GameGenre::Racing | GameGenre::Platformer | GameGenre::Sports | GameGenre::Fighting,
            ) => (1, Energetic),
            (Self::Exploration, _) => (0, Ambient),
            (Self::Traversal, GameGenre::Simulation) => (0, Ambient),
            (
                Self::Traversal,
                GameGenre::ActionRpg
                | GameGenre::ActionAdventure
                | GameGenre::Sandbox
                | GameGenre::Strategy,
            ) => (1, Ambient),
            (
                Self::Traversal,
                GameGenre::Racing | GameGenre::Platformer | GameGenre::Sports | GameGenre::Fighting,
            ) => (1, Energetic),
            (Self::Traversal, GameGenre::TurnBased | GameGenre::Survival) => (1, Tense),
            (Self::Traversal, _) => (1, Any),
            (Self::Stealth, _) => (1, Tense),
            (Self::Combat, GameGenre::ActionRpg | GameGenre::ActionAdventure) => (2, Epic),
            (Self::Combat, GameGenre::Strategy | GameGenre::Moba) => (2, Tense),
            (Self::Combat, GameGenre::TurnBased) => (1, Energetic),
            (Self::Combat, _) => (2, Energetic),
            (Self::Boss, _) => (2, Epic),
            (Self::LowHealth | Self::ObjectiveDefense, _) => (2, Tense),
            (Self::RacePressure, _) => (2, Energetic),
            (
                Self::Victory,
                GameGenre::Racing | GameGenre::Platformer | GameGenre::Sports | GameGenre::Fighting,
            ) => (1, Energetic),
            (Self::Victory, _) => (1, Epic),
            (Self::Recovery, GameGenre::Moba | GameGenre::Shooter) => (0, Somber),
            (Self::Recovery, _) => (0, Ambient),
        };
        SituationRule { energy, mood }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mood {
    #[default]
    Any,
    Ambient,
    Tense,
    Energetic,
    Epic,
    Somber,
}

impl Mood {
    pub const ALL: [Self; 6] = [
        Self::Any,
        Self::Ambient,
        Self::Tense,
        Self::Energetic,
        Self::Epic,
        Self::Somber,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any mood",
            Self::Ambient => "Ambient",
            Self::Tense => "Tense",
            Self::Energetic => "Energetic",
            Self::Epic => "Epic",
            Self::Somber => "Somber",
        }
    }

    /// One plain sentence for the explanation box.
    pub fn help(self) -> &'static str {
        match self {
            Self::Any => "Only the energy decides.",
            Self::Ambient => "Airy music for the background.",
            Self::Tense => "Dark and uneasy, as if something is about to happen.",
            Self::Energetic => "Lively and driving.",
            Self::Epic => "Big and heroic, often with an orchestra.",
            Self::Somber => "Sad and slow.",
        }
    }

    /// Keep exact known mood tags ahead of loose genre hints.
    pub fn infer(mood_tags: &str, genre_tags: &str) -> Self {
        fn first_match(tags: &str) -> Option<Mood> {
            tags.split([',', ';', '/', '|']).find_map(|tag| {
                match tag.trim().to_ascii_lowercase().as_str() {
                    "ambient" | "calm" | "chill" | "relaxed" | "relaxing" | "peaceful"
                    | "meditative" | "downtempo" | "lo-fi" | "lofi" | "chillout" => {
                        Some(Mood::Ambient)
                    }
                    "tense" | "suspense" | "suspenseful" | "dark" | "ominous" | "stealth"
                    | "dark ambient" | "horror" => Some(Mood::Tense),
                    "energetic" | "upbeat" | "exciting" | "intense" | "action" | "metal"
                    | "punk" | "drum and bass" | "techno" | "house" | "edm" => {
                        Some(Mood::Energetic)
                    }
                    "epic" | "heroic" | "cinematic epic" | "battle" | "boss" | "boss fight"
                    | "trailer music" | "epic orchestral" => Some(Mood::Epic),
                    "somber" | "sombre" | "sad" | "melancholy" | "melancholic" | "reflective"
                    | "mournful" | "elegiac" => Some(Mood::Somber),
                    _ => None,
                }
            })
        }
        first_match(mood_tags)
            .or_else(|| first_match(genre_tags))
            .unwrap_or_default()
    }

    pub fn distance(self, actual: Self) -> u8 {
        if self == Self::Any || self == actual {
            0
        } else if actual == Self::Any {
            1
        } else {
            2
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SituationRule {
    pub energy: u8,
    pub mood: Mood,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameProfile {
    pub genre: GameGenre,
    pub rules: BTreeMap<Situation, SituationRule>,
}

impl GameProfile {
    pub fn effective_genre(&self, executable: &str) -> GameGenre {
        if self.genre == GameGenre::Auto {
            GameGenre::infer(executable)
        } else {
            self.genre
        }
    }

    pub fn rule(&self, executable: &str, situation: Situation) -> SituationRule {
        let mut rule = self
            .rules
            .get(&situation)
            .copied()
            .unwrap_or_else(|| situation.default_rule(self.effective_genre(executable)));
        rule.energy = rule.energy.min(2);
        rule
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_rules_preserve_existing_saved_names_and_never_infer_afk_from_stillness() {
        for (saved, scene) in [
            ("Waiting", Situation::Waiting),
            ("Recovery", Situation::Recovery),
            ("Victory", Situation::Victory),
            ("Boss", Situation::Boss),
        ] {
            assert_eq!(
                serde_json::from_str::<Situation>(&format!("\"{saved}\"")).unwrap(),
                scene
            );
            assert_eq!(
                serde_json::to_string(&scene).unwrap(),
                format!("\"{saved}\"")
            );
        }
        let all: std::collections::BTreeSet<_> = Situation::ALL.into_iter().collect();
        assert_eq!(all.len(), 28);
        for genre in GameGenre::ALL {
            assert!(!matches!(
                genre.fallback(0),
                Situation::Idle | Situation::Death | Situation::Dialogue | Situation::Cinematic
            ));
        }
        assert_eq!(
            Situation::Defeat.default_rule(GameGenre::Moba).mood,
            Mood::Somber
        );
        assert_eq!(Situation::Downed.default_rule(GameGenre::Shooter).energy, 2);
        assert!(Situation::Dialogue.is_narrative());
        assert!(Situation::Victory.is_outcome());
        assert!(Situation::Preparation.is_preparation());
    }

    #[test]
    fn title_inference_recognizes_games_in_emulators() {
        for (title, expected) in [
            ("POKÉMON Black Version – melonDS", GameGenre::TurnBased),
            ("Citra | Poke\u{301}mon X", GameGenre::TurnBased),
            ("RPCS3 0.0.41 | Gran Turismo 6", GameGenre::Racing),
            ("Mario Kart 8 Deluxe — Game", GameGenre::Racing),
            ("Dolphin | Super Mario Galaxy", GameGenre::Platformer),
            (
                "Dolphin | The Legend of Zelda: The Wind Waker",
                GameGenre::ActionRpg,
            ),
            ("Elden Ring", GameGenre::ActionRpg),
            ("Forza Horizon 5", GameGenre::Racing),
            ("SuperTuxKart", GameGenre::Racing),
            ("Sonic Racing: CrossWorlds", GameGenre::Racing),
            ("Sonic Mania", GameGenre::Platformer),
            ("Counter–Strike 2", GameGenre::Shooter),
            ("Fortnite", GameGenre::Shooter),
            ("League of Legends", GameGenre::Moba),
        ] {
            assert_eq!(GameGenre::infer_title(title), expected, "{title}");
        }
    }

    #[test]
    fn title_inference_prefers_specific_games_and_complete_words() {
        assert_eq!(GameGenre::infer_title("Pokémon UNITE"), GameGenre::Moba);
        assert_eq!(
            GameGenre::infer_title("Super Mario RPG"),
            GameGenre::TurnBased
        );
        assert_eq!(
            GameGenre::infer_title("Pokémon Legends: Z-A"),
            GameGenre::ActionRpg
        );
        for title in [
            "Supersonic",
            "Pokémonology",
            "forza23",
            "XCS2",
            "Dolphin",
            "未知",
        ] {
            assert_eq!(GameGenre::infer_title(title), GameGenre::Auto, "{title}");
        }
    }

    #[test]
    fn league_idles_at_steady_with_genre_specific_training_defaults() {
        let profile = GameProfile::default();
        let league = "League of Legends.exe";
        let genre = profile.effective_genre(league);
        assert_eq!(genre, GameGenre::Moba);
        assert_eq!(genre.fallback(0), Situation::Traversal);
        assert_eq!(profile.rule(league, genre.fallback(0)).energy, 1);
        for situation in [
            Situation::Boss,
            Situation::LowHealth,
            Situation::ObjectiveDefense,
        ] {
            assert_eq!(profile.rule(league, situation).energy, 2);
        }
        assert_eq!(
            profile.rule(league, Situation::ObjectiveDefense).mood,
            Mood::Tense
        );
    }

    #[test]
    fn fast_platforming_and_racing_keep_an_ordinary_pace() {
        let profile = GameProfile::default();
        for (exe, genre) in [
            ("ForzaHorizon5.exe", GameGenre::Racing),
            ("supertuxkart", GameGenre::Racing),
            ("supertux2", GameGenre::Platformer),
            ("SonicRacingCrossWorldsSteam.exe", GameGenre::Racing),
            ("Sonic Mania.exe", GameGenre::Auto),
            ("SonicMania.exe", GameGenre::Platformer),
            ("SonicFrontiers.exe", GameGenre::Platformer),
            ("SONIC_X_SHADOW_GENERATIONS.exe", GameGenre::Platformer),
        ] {
            assert_eq!(profile.effective_genre(exe), genre);
        }
        for exe in ["ForzaHorizon5.exe", "SonicMania.exe"] {
            let genre = profile.effective_genre(exe);
            assert_eq!(genre.fallback(0), genre.fallback(2));
            assert_eq!(profile.rule(exe, genre.fallback(2)).energy, 1);
        }
        assert_eq!(
            profile
                .rule("ForzaHorizon5.exe", Situation::RacePressure)
                .energy,
            2
        );
    }

    #[test]
    fn shooter_presets_and_manual_turn_based_profiles_are_distinct() {
        assert_eq!(GameGenre::infer("CS2.exe"), GameGenre::Shooter);
        assert_eq!(
            GameGenre::infer("FortniteClient-Win64-Shipping.exe"),
            GameGenre::Shooter
        );
        assert_eq!(GameGenre::infer("Citra.exe"), GameGenre::Auto);
        let profile = GameProfile {
            genre: GameGenre::TurnBased,
            ..GameProfile::default()
        };
        let genre = profile.effective_genre("Citra.exe");
        assert_eq!(
            profile.rule("Citra.exe", genre.fallback(0)),
            SituationRule {
                energy: 1,
                mood: Mood::Tense
            }
        );
        assert_eq!(
            profile.rule("Citra.exe", Situation::Combat).mood,
            Mood::Energetic
        );
        assert_eq!(profile.rule("Citra.exe", Situation::Boss).energy, 2);
    }

    #[test]
    fn genre_overrides_keep_saved_situation_choices() {
        let profile = GameProfile {
            genre: GameGenre::Strategy,
            rules: BTreeMap::from([(
                Situation::Boss,
                SituationRule {
                    energy: 1,
                    mood: Mood::Tense,
                },
            )]),
        };
        let loaded: GameProfile =
            serde_json::from_str(&serde_json::to_string(&profile).unwrap()).unwrap();
        assert_eq!(loaded, profile);
        assert_eq!(loaded.effective_genre("SkyrimSE.exe"), GameGenre::Strategy);
        assert_eq!(loaded.rule("SkyrimSE.exe", Situation::Boss).energy, 1);
        assert_eq!(
            loaded.rule("SkyrimSE.exe", Situation::Boss).mood,
            Mood::Tense
        );
        assert_eq!(
            GameGenre::infer(r#""C:\Games\SkyrimSE.EXE""#),
            GameGenre::ActionRpg
        );
        assert_eq!(GameGenre::infer("Javaw.exe"), GameGenre::Auto);
    }

    #[test]
    fn known_moods_rank_ahead_of_genre_and_unknown_music_stays_eligible() {
        assert_eq!(Mood::infer("sad", "metal"), Mood::Somber);
        assert_eq!(Mood::infer("unrecognized", "dark ambient"), Mood::Tense);
        assert_eq!(Mood::infer("", "soundtrack"), Mood::Any);
        assert!(
            Mood::Epic.distance(Mood::Epic) < Mood::Epic.distance(Mood::Any)
                && Mood::Epic.distance(Mood::Any) < Mood::Epic.distance(Mood::Tense)
        );
    }
}
