//! Bardwidth v0.16.0 | Launcher metadata with bounded reads and scan diagnostics.

use super::{
    MAX_LIBRARIES, MAX_LIST_BYTES, MAX_MANIFEST_BYTES, MAX_STORE_ENTRIES, Scanner, absolute_env,
    bounded_file, comparable, executable_name, flag, is_shared_runtime, json_file,
    relative_program, report, run_source, safe_install, scan_epic, single_component, string,
    text_file, valid_name,
};
use rusqlite::{Connection, OpenFlags, config::DbConfig, limits::Limit};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_DATABASE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_RUNTIME_ENTRIES: usize = 4_096;

#[derive(Default)]
pub(super) struct Sources {
    riot: Vec<PathBuf>,
    riot_roots: Vec<PathBuf>,
    minecraft: Vec<PathBuf>,
    java: Vec<PathBuf>,
    bedrock: Vec<PathBuf>,
    curseforge: Vec<PathBuf>,
    curseforge_config: Vec<PathBuf>,
    prism: Vec<PathBuf>,
    modrinth: Vec<PathBuf>,
    battle_net: Vec<PathBuf>,
    battle_roots: Vec<PathBuf>,
    epic_data: Vec<PathBuf>,
    epic_lists: Vec<PathBuf>,
    ea: Vec<PathBuf>,
    amazon: Vec<PathBuf>,
    itch: Vec<PathBuf>,
    registered: Vec<RegisteredGame>,
}

#[derive(Clone)]
struct RegisteredGame {
    source: &'static str,
    id: String,
    name: String,
    path: PathBuf,
}

impl Sources {
    pub(super) fn discover() -> Self {
        let mut result = Self::default();
        if let Some(java) = absolute_env("JAVA_HOME") {
            result.java.push(java);
        }
        if let Some(config) = absolute_env("THESEUS_CONFIG_DIR") {
            result.modrinth.push(config);
        }
        #[cfg(windows)]
        {
            if let Some(data) = absolute_env("ProgramData") {
                result.riot.push(data.join("Riot Games"));
                result
                    .battle_net
                    .push(data.join("Battle.net/Agent/product.db"));
                result
                    .epic_data
                    .push(data.join("Epic/EpicGamesLauncher/Data"));
                result
                    .epic_lists
                    .push(data.join("Epic/UnrealEngineLauncher/LauncherInstalled.dat"));
                result.ea.push(data.join("Origin/LocalContent"));
                result.ea.push(data.join("EA Desktop/InstallData"));
            }
            for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(path) = absolute_env(variable) {
                    result.riot_roots.push(path.join("Riot Games"));
                    result.battle_roots.push(path.clone());
                    result.java.extend([
                        path.join("Minecraft Launcher/runtime"),
                        path.join("Java"),
                        path.join("Eclipse Adoptium"),
                    ]);
                    result.bedrock.push(path.join("WindowsApps"));
                    result.ea.push(path.join("EA Games"));
                    result.ea.push(path.join("Origin Games"));
                }
            }
            if let Some(home) = absolute_env("USERPROFILE") {
                result.curseforge.extend([
                    home.join("curseforge/minecraft"),
                    home.join("Documents/Curse/Minecraft"),
                    home.join("Documents/CurseForge/Minecraft"),
                ]);
            }
            if let Some(data) = absolute_env("APPDATA") {
                result.minecraft.push(data.join(".minecraft"));
                result.prism.extend([
                    data.join("PrismLauncher"),
                    data.join("PolyMC"),
                    data.join("MultiMC"),
                ]);
                result
                    .modrinth
                    .extend([data.join("ModrinthApp"), data.join("com.modrinth.theseus")]);
                result.itch.push(data.join("itch"));
                for file in [
                    "settings.json",
                    "clientSettings.json",
                    "electron/user-settings.json",
                    "storage/config.json",
                ] {
                    result
                        .curseforge_config
                        .push(data.join("CurseForge").join(file));
                }
                result
                    .epic_data
                    .push(data.join("Epic/EpicGamesLauncher/Data"));
            }
            if let Some(data) = absolute_env("LOCALAPPDATA") {
                result.prism.push(data.join("PrismLauncher"));
                result
                    .modrinth
                    .extend([data.join("ModrinthApp"), data.join("com.modrinth.theseus")]);
                result
                    .amazon
                    .push(data.join("Amazon Games/Data/Games/Sql/GameInstallInfo.sqlite"));
                result
                    .epic_data
                    .push(data.join("EpicGamesLauncher/Saved/Data"));
                result.java.extend([
                    data.join("Packages/Microsoft.4297127D64EC6_8wekyb3d8bbwe/LocalCache/Local/runtime"),
                    data.join("Packages/Microsoft.4297127D64EC6_8wekyb3d8bbwe/LocalCache/Local/MinecraftLauncher/runtime"),
                ]);
            }
            if let Some(drive) = std::env::var_os("SystemDrive") {
                let root = PathBuf::from(format!("{}\\", drive.to_string_lossy()));
                if root.is_absolute() {
                    result.riot_roots.push(root.join("Riot Games"));
                    result
                        .bedrock
                        .push(root.join("XboxGames/Minecraft for Windows/Content"));
                    result
                        .bedrock
                        .push(root.join("XboxGames/Minecraft Preview/Content"));
                }
            }
            windows_sources(&mut result);
        }
        #[cfg(target_os = "linux")]
        if let Some(home) = absolute_env("HOME") {
            let data = absolute_env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
            let config = absolute_env("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
            result.minecraft.extend([
                home.join(".minecraft"),
                home.join(".var/app/com.mojang.Minecraft/.minecraft"),
            ]);
            result.curseforge.extend([
                home.join("curseforge/minecraft"),
                home.join("Documents/CurseForge/Minecraft"),
            ]);
            result.prism.extend([
                data.join("PrismLauncher"),
                data.join("PolyMC"),
                data.join("multimc"),
                home.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher"),
            ]);
            result.modrinth.extend([
                config.join("ModrinthApp"),
                config.join("com.modrinth.theseus"),
                data.join("ModrinthApp"),
                data.join("com.modrinth.theseus"),
                home.join(".var/app/com.modrinth.ModrinthApp/config/ModrinthApp"),
                home.join(".var/app/com.modrinth.ModrinthApp/data/ModrinthApp"),
                home.join(".var/app/com.modrinth.ModrinthApp/data/com.modrinth.theseus"),
            ]);
            result.itch.push(config.join("itch"));
        }
        result
    }
}

pub(super) fn scan(sources: &Sources, scanner: &mut Scanner) {
    run_source(
        scanner,
        "riot",
        "Riot Games",
        sources.riot.iter().chain(&sources.riot_roots).cloned(),
        |scanner| {
            report::limit(sources.riot.len(), MAX_LIBRARIES);
            report::limit(sources.riot_roots.len(), MAX_LIBRARIES);
            for root in sources.riot.iter().take(MAX_LIBRARIES) {
                scan_riot_metadata(root, scanner);
            }
            for root in sources.riot_roots.iter().take(MAX_LIBRARIES) {
                scan_riot_root(root, scanner);
            }
        },
    );
    run_source(
        scanner,
        "battlenet",
        "Battle.net",
        sources
            .battle_net
            .iter()
            .chain(&sources.battle_roots)
            .cloned(),
        |scanner| {
            report::limit(sources.battle_net.len(), MAX_LIBRARIES);
            report::limit(sources.battle_roots.len(), MAX_LIBRARIES);
            for file in sources.battle_net.iter().take(MAX_LIBRARIES) {
                scan_battle_database(file, scanner);
            }
            for root in sources.battle_roots.iter().take(MAX_LIBRARIES) {
                scan_battle_folder(root, None, scanner);
                for child in children(root, MAX_STORE_ENTRIES) {
                    scan_battle_folder(&child, None, scanner);
                }
            }
        },
    );
    run_source(
        scanner,
        "epic",
        "Epic Games",
        sources.epic_data.iter().chain(&sources.epic_lists).cloned(),
        |scanner| {
            report::limit(sources.epic_data.len(), MAX_LIBRARIES);
            report::limit(sources.epic_lists.len(), MAX_LIBRARIES);
            scan_epic_locations(sources, scanner);
        },
    );
    let runtimes = java_programs(&sources.java);
    run_source(
        scanner,
        "minecraft",
        "Minecraft",
        sources.minecraft.iter().chain(&sources.bedrock).cloned(),
        |scanner| {
            report::limit(sources.minecraft.len(), MAX_LIBRARIES);
            report::limit(sources.bedrock.len(), MAX_LIBRARIES);
            for root in sources.minecraft.iter().take(MAX_LIBRARIES) {
                scan_minecraft(root, &runtimes, scanner);
            }
            for root in sources.bedrock.iter().take(MAX_LIBRARIES) {
                scan_bedrock(root, scanner);
            }
        },
    );
    run_source(
        scanner,
        "curseforge",
        "CurseForge",
        sources
            .curseforge
            .iter()
            .chain(&sources.curseforge_config)
            .cloned(),
        |scanner| {
            report::limit(sources.curseforge_config.len(), MAX_LIBRARIES);
            let mut curseforge = sources.curseforge.clone();
            for config in sources.curseforge_config.iter().take(MAX_LIBRARIES) {
                if let Some(value) = json_file(config, MAX_LIST_BYTES) {
                    json_paths(
                        &value,
                        &[
                            "minecraftRootPath",
                            "minecraftModdingFolder",
                            "minecraftDirectory",
                            "minecraftInstancesDirectory",
                        ],
                        &mut curseforge,
                        0,
                    );
                }
            }
            for root in unique_paths(curseforge) {
                report::location(&root);
                scan_curseforge(&root, &runtimes, scanner);
            }
        },
    );
    run_source(
        scanner,
        "prism",
        "Prism, PolyMC and MultiMC",
        sources.prism.clone(),
        |scanner| {
            report::limit(sources.prism.len(), MAX_LIBRARIES);
            for root in sources.prism.iter().take(MAX_LIBRARIES) {
                scan_prism(root, &runtimes, scanner);
            }
        },
    );
    run_source(
        scanner,
        "modrinth",
        "Modrinth",
        sources.modrinth.clone(),
        |scanner| {
            report::limit(sources.modrinth.len(), MAX_LIBRARIES);
            for root in sources.modrinth.iter().take(MAX_LIBRARIES) {
                scan_modrinth(root, &runtimes, scanner);
            }
        },
    );
    run_source(scanner, "ea", "EA", sources.ea.clone(), |scanner| {
        report::limit(sources.ea.len(), MAX_LIBRARIES);
        for root in sources.ea.iter().take(MAX_LIBRARIES) {
            scan_ea_root(root, scanner);
        }
    });
    run_source(
        scanner,
        "amazon",
        "Amazon Games",
        sources.amazon.clone(),
        |scanner| {
            report::limit(sources.amazon.len(), MAX_LIBRARIES);
            for file in sources.amazon.iter().take(MAX_LIBRARIES) {
                scan_amazon(file, scanner);
            }
        },
    );
    run_source(
        scanner,
        "itch",
        "itch.io",
        sources.itch.clone(),
        |scanner| {
            report::limit(sources.itch.len(), MAX_LIBRARIES);
            for root in sources.itch.iter().take(MAX_LIBRARIES) {
                scan_itch(root, scanner);
            }
        },
    );
    for game in sources.registered.iter().take(MAX_STORE_ENTRIES) {
        let name = match game.source {
            "riot" => "Riot Games",
            "battlenet" => "Battle.net",
            "minecraft" => "Minecraft",
            "ea" => "EA",
            "ubisoft" => "Ubisoft Connect",
            "amazon" => "Amazon Games",
            _ => "Registered games",
        };
        run_source(scanner, game.source, name, [game.path.clone()], |scanner| {
            report::limit(sources.registered.len(), MAX_STORE_ENTRIES);
            match game.source {
                "riot" => scan_riot_root(&game.path, scanner),
                "battlenet" => scan_battle_folder(&game.path, Some(&game.id), scanner),
                "minecraft" => scan_bedrock(&game.path, scanner),
                _ => scanner.add(game.source, &game.id, &game.name, &game.path, None),
            }
        });
    }
}

fn children(path: &Path, limit: usize) -> Vec<PathBuf> {
    let mut result: Vec<_> = report::entries(path, limit)
        .into_iter()
        .filter(|entry| {
            entry
                .file_type()
                .inspect_err(report::io_error)
                .is_ok_and(|kind| kind.is_dir() || kind.is_file())
        })
        .map(|entry| entry.path())
        .collect();
    result.sort();
    result
}

fn unique_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    report::limit(paths.len(), MAX_LIBRARIES);
    paths
        .into_iter()
        .filter(|path| {
            path.is_absolute()
                && seen.insert(comparable(
                    &path.canonicalize().unwrap_or_else(|_| path.clone()),
                ))
        })
        .take(MAX_LIBRARIES)
        .collect()
}

fn path_id(path: &Path) -> String {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    blake3::hash(comparable(&path).to_string_lossy().as_bytes()).to_hex()[..24].to_owned()
}

fn metadata_path(text: &str) -> Option<PathBuf> {
    let value = text.trim().trim_matches('"').trim_matches('\'');
    let path = PathBuf::from(value);
    (value.len() <= 32_768 && !value.chars().any(char::is_control) && path.is_absolute())
        .then_some(path)
}

fn config_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        if line.starts_with(['#', ';']) {
            return None;
        }
        let delimiter = line.find(['=', ':'])?;
        let (name, value) = (&line[..delimiter], &line[delimiter + 1..]);
        if !name.trim().eq_ignore_ascii_case(key) {
            return None;
        }
        let value = value.trim();
        if value.starts_with('"') {
            serde_json::from_str::<String>(value)
                .ok()
                .or_else(|| Some(value.trim_matches('"').to_owned()))
        } else {
            Some(value.trim_matches('\'').trim().to_owned())
        }
    })
}

fn json_paths(value: &Value, keys: &[&str], paths: &mut Vec<PathBuf>, depth: usize) {
    if depth >= 8 || paths.len() >= MAX_LIBRARIES {
        return;
    }
    match value {
        Value::Object(object) => {
            for (key, value) in object.iter().take(512) {
                if keys
                    .iter()
                    .any(|expected| key.eq_ignore_ascii_case(expected))
                    && let Some(path) = value.as_str().and_then(metadata_path)
                {
                    paths.push(path);
                }
                json_paths(value, keys, paths, depth + 1);
            }
        }
        Value::Array(items) => {
            for item in items.iter().take(512) {
                json_paths(item, keys, paths, depth + 1);
            }
        }
        _ => {}
    }
}

fn known_programs(root: &Path, candidates: &[&str]) -> Vec<PathBuf> {
    let Some(canonical) = safe_install(root) else {
        return Vec::new();
    };
    candidates
        .iter()
        .filter_map(|relative| {
            let path = root.join(relative).canonicalize().ok()?;
            (comparable(&path).starts_with(comparable(&canonical))
                && executable_name(&path).is_some())
            .then_some(path)
        })
        .collect()
}

const RIOT_GAMES: &[(&str, &str, &[&str])] = &[
    (
        "league_of_legends",
        "League of Legends",
        &["Game/League of Legends.exe"],
    ),
    (
        "valorant",
        "VALORANT",
        &[
            "live/ShooterGame/Binaries/Win64/VALORANT-Win64-Shipping.exe",
            "ShooterGame/Binaries/Win64/VALORANT-Win64-Shipping.exe",
        ],
    ),
    (
        "bacon",
        "Legends of Runeterra",
        &["live/Game/LoR.exe", "Game/LoR.exe", "LoR.exe"],
    ),
    (
        "lion",
        "2XKO",
        &[
            "live/Lion/Binaries/Win64/Lion-Win64-Shipping.exe",
            "Lion/Binaries/Win64/Lion-Win64-Shipping.exe",
            "Lion.exe",
        ],
    ),
];

fn scan_riot_root(root: &Path, scanner: &mut Scanner) {
    let mut roots = vec![root.to_path_buf()];
    roots.extend(
        [
            "League of Legends",
            "VALORANT",
            "Legends of Runeterra",
            "2XKO",
        ]
        .map(|name| root.join(name)),
    );
    for root in roots {
        for &(id, name, programs) in RIOT_GAMES {
            let programs = known_programs(&root, programs);
            if !programs.is_empty() {
                scanner.add_programs("riot", id, name, &root, &programs);
            }
        }
    }
}

fn scan_riot_metadata(root: &Path, scanner: &mut Scanner) {
    if let Some(value) = json_file(&root.join("RiotClientInstalls.json"), MAX_LIST_BYTES) {
        if let Some(clients) = value.get("associated_client").and_then(Value::as_object) {
            report::limit(clients.len(), MAX_STORE_ENTRIES);
            for program in clients.keys().take(MAX_STORE_ENTRIES) {
                if let Some(path) = metadata_path(program)
                    && let Some(parent) = path.parent()
                {
                    scan_riot_root(parent, scanner);
                } else {
                    report::issue(report::Issue::Unrecognized);
                }
            }
        } else {
            report::issue(report::Issue::Unrecognized);
        }
    }
    for product in children(&root.join("Metadata"), 128) {
        for file in children(&product, 32) {
            if !file
                .file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(".product_settings.yaml"))
            {
                continue;
            }
            let Some(text) = text_file(&file, MAX_MANIFEST_BYTES) else {
                continue;
            };
            let mut recognized = false;
            for key in ["product_install_full_path", "product_install_root"] {
                if let Some(path) = config_value(&text, key).as_deref().and_then(metadata_path) {
                    recognized = true;
                    if !path.is_dir() {
                        report::issue(report::Issue::UnavailableInstall);
                    }
                    scan_riot_root(&path, scanner);
                }
            }
            if !recognized {
                report::issue(report::Issue::Unrecognized);
            }
        }
    }
}

struct BattleGame {
    code: &'static str,
    aliases: &'static [&'static str],
    name: &'static str,
    programs: &'static [&'static str],
}

const BATTLE_GAMES: &[BattleGame] = &[
    BattleGame {
        code: "wow",
        aliases: &["wow"],
        name: "World of Warcraft",
        programs: &["_retail_/Wow.exe", "Wow.exe", "Wow-64.exe"],
    },
    BattleGame {
        code: "wow_classic",
        aliases: &["wow_classic", "wow_classic_era"],
        name: "World of Warcraft Classic",
        programs: &[
            "_classic_/WowClassic.exe",
            "_classic_era_/WowClassic.exe",
            "WowClassic.exe",
        ],
    },
    BattleGame {
        code: "diablo3",
        aliases: &["diablo3", "d3"],
        name: "Diablo III",
        programs: &["x64/Diablo III64.exe", "Diablo III.exe"],
    },
    BattleGame {
        code: "fenris",
        aliases: &["fen", "fenris"],
        name: "Diablo IV",
        programs: &["Diablo IV.exe"],
    },
    BattleGame {
        code: "osi",
        aliases: &["osi"],
        name: "Diablo II: Resurrected",
        programs: &["D2R.exe"],
    },
    BattleGame {
        code: "s1",
        aliases: &["s1"],
        name: "StarCraft",
        programs: &["x86_64/StarCraft.exe", "x86/StarCraft.exe", "StarCraft.exe"],
    },
    BattleGame {
        code: "s2",
        aliases: &["s2", "sc2"],
        name: "StarCraft II",
        programs: &["SC2_x64.exe", "SC2.exe"],
    },
    BattleGame {
        code: "hs_beta",
        aliases: &["hs_beta", "hsb"],
        name: "Hearthstone",
        programs: &["Hearthstone.exe"],
    },
    BattleGame {
        code: "heroes",
        aliases: &["heroes"],
        name: "Heroes of the Storm",
        programs: &["HeroesOfTheStorm_x64.exe", "HeroesOfTheStorm.exe"],
    },
    BattleGame {
        code: "prometheus",
        aliases: &["prometheus", "pro"],
        name: "Overwatch 2",
        programs: &["_retail_/Overwatch.exe", "Overwatch.exe"],
    },
    BattleGame {
        code: "w3",
        aliases: &["w3", "w3t"],
        name: "Warcraft III",
        programs: &[
            "_retail_/x86_64/Warcraft III.exe",
            "x86_64/Warcraft III.exe",
            "Warcraft III.exe",
            "war3.exe",
        ],
    },
    BattleGame {
        code: "anbs",
        aliases: &["anbs"],
        name: "Diablo Immortal",
        programs: &[
            "Engine/Binaries/Win64/DiabloImmortal.exe",
            "DiabloImmortal.exe",
        ],
    },
    BattleGame {
        code: "cod",
        aliases: &["auks", "cod", "sp22", "spot", "sp24", "sp25"],
        name: "Call of Duty",
        programs: &["_retail_/cod.exe", "cod.exe"],
    },
    BattleGame {
        code: "odin",
        aliases: &["odin"],
        name: "Call of Duty: Modern Warfare",
        programs: &["ModernWarfare.exe"],
    },
    BattleGame {
        code: "zeus",
        aliases: &["zeus"],
        name: "Call of Duty: Black Ops Cold War",
        programs: &["BlackOpsColdWar.exe"],
    },
    BattleGame {
        code: "fore",
        aliases: &["fore"],
        name: "Call of Duty: Vanguard",
        programs: &["Vanguard.exe"],
    },
    BattleGame {
        code: "viper",
        aliases: &["viper"],
        name: "Call of Duty: Black Ops 4",
        programs: &["BlackOps4.exe"],
    },
];

fn scan_battle_folder(root: &Path, expected: Option<&str>, scanner: &mut Scanner) {
    let build = text_file(&root.join(".build.info"), MAX_MANIFEST_BYTES);
    if build.is_none() && expected.is_none() {
        return;
    }
    let products = build.as_deref().map(build_products).unwrap_or_default();
    if build.is_some() && products.is_empty() {
        return;
    }
    for game in BATTLE_GAMES {
        let matches_code = |code: &str| {
            game.aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(code))
        };
        if expected.is_some_and(|code| !matches_code(code))
            && !products.iter().any(|code| matches_code(code))
        {
            continue;
        }
        if expected.is_none()
            && !products.is_empty()
            && !products.iter().any(|code| matches_code(code))
            && !matches!(game.code, "wow_classic")
        {
            continue;
        }
        let mut programs = known_programs(root, game.programs);
        if matches!(game.code, "s2" | "heroes") {
            for version in children(&root.join("Versions"), 256) {
                if version
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("Base"))
                {
                    programs.extend(known_programs(&version, game.programs));
                }
            }
        }
        if !programs.is_empty() {
            scanner.add_programs("battlenet", game.code, game.name, root, &programs);
        }
    }
}

fn build_products(text: &str) -> Vec<String> {
    let mut lines = text.lines();
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let columns: Vec<_> = header.split('|').collect();
    let product = columns
        .iter()
        .position(|value| value.split('!').next() == Some("Product"));
    let active = columns
        .iter()
        .position(|value| value.split('!').next() == Some("Active"));
    lines
        .take(128)
        .filter_map(|line| {
            let values: Vec<_> = line.split('|').collect();
            if active
                .is_some_and(|index| values.get(index).is_some_and(|value| value.trim() != "1"))
            {
                return None;
            }
            values.get(product?).map(|value| value.trim().to_owned())
        })
        .collect()
}

fn protobuf_fields(mut bytes: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    fn integer(bytes: &mut &[u8]) -> Option<u64> {
        let mut result = 0_u64;
        for shift in (0..70).step_by(7) {
            let (&byte, rest) = bytes.split_first()?;
            *bytes = rest;
            if shift == 63 && byte > 1 {
                return None;
            }
            result |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(result);
            }
        }
        None
    }
    let mut fields = Vec::new();
    while !bytes.is_empty() && fields.len() < MAX_STORE_ENTRIES * 16 {
        let tag = integer(&mut bytes)?;
        if tag >> 3 == 0 {
            return None;
        }
        match tag & 7 {
            0 => {
                integer(&mut bytes)?;
            }
            1 => {
                bytes = bytes.get(8..)?;
            }
            5 => {
                bytes = bytes.get(4..)?;
            }
            2 => {
                let length = usize::try_from(integer(&mut bytes)?).ok()?;
                let value = bytes.get(..length)?;
                fields.push((tag >> 3, value));
                bytes = bytes.get(length..)?;
            }
            _ => return None,
        }
    }
    if !bytes.is_empty() {
        report::issue(report::Issue::Limit);
    }
    bytes.is_empty().then_some(fields)
}

fn scan_battle_database(file: &Path, scanner: &mut Scanner) {
    let Some(bytes) = bounded_file(file, MAX_LIST_BYTES) else {
        return;
    };
    let Some(products) = protobuf_fields(&bytes) else {
        report::issue(report::Issue::Unrecognized);
        return;
    };
    report::limit(
        products.iter().filter(|(field, _)| *field == 1).count(),
        MAX_STORE_ENTRIES,
    );
    for (_, product) in products
        .into_iter()
        .filter(|(field, _)| *field == 1)
        .take(MAX_STORE_ENTRIES)
    {
        let Some(fields) = protobuf_fields(product) else {
            report::issue(report::Issue::Unrecognized);
            continue;
        };
        let code = fields
            .iter()
            .find(|(field, _)| *field == 1)
            .and_then(|(_, value)| std::str::from_utf8(value).ok());
        let settings = fields
            .iter()
            .find(|(field, _)| *field == 3)
            .and_then(|(_, bytes)| protobuf_fields(bytes));
        let path = settings
            .as_ref()
            .and_then(|values| values.iter().find(|(field, _)| *field == 1))
            .and_then(|(_, bytes)| std::str::from_utf8(bytes).ok())
            .and_then(metadata_path);
        if let (Some(code), Some(path)) = (code, path) {
            if !path.is_dir() {
                report::issue(report::Issue::UnavailableInstall);
            }
            scan_battle_folder(&path, Some(code), scanner);
        } else {
            report::issue(report::Issue::Unrecognized);
        }
    }
}

fn scan_epic_locations(sources: &Sources, scanner: &mut Scanner) {
    let mut installs = BTreeMap::new();
    for list in sources.epic_lists.iter().take(MAX_LIBRARIES) {
        if let Some(value) = json_file(list, MAX_LIST_BYTES) {
            if let Some(items) = value.get("InstallationList").and_then(Value::as_array) {
                report::limit(items.len(), MAX_STORE_ENTRIES);
                for item in items.iter().take(MAX_STORE_ENTRIES) {
                    if let (Some(id), Some(path)) = (
                        string(item, "AppName"),
                        string(item, "InstallLocation").and_then(metadata_path),
                    ) {
                        installs.insert(id.to_owned(), path);
                    } else {
                        report::issue(report::Issue::Unrecognized);
                    }
                }
            } else {
                report::issue(report::Issue::Unrecognized);
            }
        }
    }
    for root in sources.epic_data.iter().take(MAX_LIBRARIES) {
        for directory in [
            root.clone(),
            root.join("Manifests"),
            root.join("Data/Manifests"),
        ] {
            scan_epic(&directory, scanner);
            for file in children(&directory, MAX_STORE_ENTRIES) {
                if !file
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("item"))
                {
                    continue;
                }
                let Some(item) = json_file(&file, MAX_MANIFEST_BYTES) else {
                    continue;
                };
                if epic_non_game(&item) {
                    continue;
                }
                if let (Some(id), Some(name)) =
                    (string(&item, "AppName"), string(&item, "DisplayName"))
                    && let Some(path) = installs.get(id)
                {
                    scanner.add("epic", id, name, path, string(&item, "LaunchExecutable"));
                }
            }
        }
    }
    for (id, path) in installs {
        if id.starts_with("UE_") {
            continue;
        }
        if !path.is_dir() {
            report::issue(report::Issue::UnavailableInstall);
        }
        for file in children(&path.join(".egstore"), 128) {
            if !file
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("item"))
            {
                continue;
            }
            if let Some(item) = json_file(&file, MAX_MANIFEST_BYTES)
                && !epic_non_game(&item)
                && string(&item, "AppName") == Some(id.as_str())
                && let Some(name) = string(&item, "DisplayName")
            {
                scanner.add("epic", &id, name, &path, string(&item, "LaunchExecutable"));
            }
        }
    }
}

pub(super) fn epic_non_game(item: &Value) -> bool {
    flag(item, "bIsIncompleteInstall")
        || string(item, "AppName").is_some_and(|name| name.starts_with("UE_"))
        || string(item, "MainGameAppName").is_some_and(|main| Some(main) != string(item, "AppName"))
        || item
            .get("AppCategories")
            .and_then(Value::as_array)
            .is_some_and(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|value| matches!(value, "plugins" | "plugins/engine" | "software"))
            })
}

fn java_programs(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut queue: VecDeque<_> = roots
        .iter()
        .take(MAX_LIBRARIES)
        .cloned()
        .map(|path| (path, 0))
        .collect();
    let mut visited = BTreeSet::new();
    let mut found = BTreeSet::new();
    let mut count = 0;
    while let Some((path, depth)) = queue.pop_front() {
        if count >= MAX_RUNTIME_ENTRIES || found.len() >= 32 {
            break;
        }
        let Ok(canonical) = path.canonicalize() else {
            continue;
        };
        if !visited.insert(comparable(&canonical)) {
            continue;
        }
        if canonical.is_file() {
            if canonical
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_shared_runtime)
                && executable_name(&canonical).is_some()
            {
                found.insert(canonical);
            }
            continue;
        }
        for entry in children(&canonical, MAX_RUNTIME_ENTRIES - count) {
            count += 1;
            if entry.is_file() {
                if entry
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(is_shared_runtime)
                    && executable_name(&entry).is_some()
                {
                    found.insert(entry);
                }
            } else if depth < 7 {
                queue.push_back((entry, depth + 1));
            }
        }
    }
    found.into_iter().collect()
}

fn installed_jar(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let Ok(metadata) = file.metadata() else {
        return false;
    };
    if !metadata.is_file() || metadata.len() < 26 || metadata.len() > 1024 * 1024 * 1024 {
        return false;
    }
    let mut signature = [0; 4];
    if file.read_exact(&mut signature).is_err() || signature != *b"PK\x03\x04" {
        return false;
    }
    let length = metadata.len().min(65_557) as usize;
    if file.seek(SeekFrom::End(-(length as i64))).is_err() {
        return false;
    }
    let mut tail = vec![0; length];
    if file.read_exact(&mut tail).is_err() {
        return false;
    }
    tail.windows(4).enumerate().rev().any(|(index, signature)| {
        if signature != b"PK\x05\x06" || index + 22 > tail.len() {
            return false;
        }
        let entries = u16::from_le_bytes([tail[index + 10], tail[index + 11]]);
        let comment = u16::from_le_bytes([tail[index + 20], tail[index + 21]]) as usize;
        entries > 0 && index + 22 + comment == tail.len()
    })
}

fn minecraft_version(root: &Path, version: &str, depth: usize) -> bool {
    if depth >= 8 || !single_component(version) {
        return false;
    }
    let directory = root.join("versions").join(version);
    let Some(info) = json_file(
        &directory.join(format!("{version}.json")),
        MAX_MANIFEST_BYTES,
    ) else {
        return false;
    };
    if string(&info, "id") != Some(version) {
        return false;
    }
    if installed_jar(&directory.join(format!("{version}.jar"))) {
        return true;
    }
    string(&info, "inheritsFrom").is_some_and(|parent| minecraft_version(root, parent, depth + 1))
}

fn any_minecraft_version(root: &Path) -> bool {
    children(&root.join("versions"), 256)
        .into_iter()
        .any(|directory| {
            directory
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|id| minecraft_version(root, id, 0))
        })
}

fn add_minecraft(scanner: &mut Scanner, name: &str, game: &Path, programs: &[PathBuf]) {
    // Shared Java installations do not become an instance's exclusion path.
    scanner.add_programs(
        "minecraft",
        &format!("java:{}", path_id(game)),
        name,
        game,
        programs,
    );
}

fn scan_minecraft(root: &Path, common_java: &[PathBuf], scanner: &mut Scanner) {
    let mut runtimes = common_java.to_vec();
    runtimes.extend(java_programs(&[root.join("runtime")]));
    let installed = any_minecraft_version(root);
    for filename in [
        "launcher_profiles.json",
        "launcher_profiles_microsoft_store.json",
    ] {
        let Some(value) = json_file(&root.join(filename), MAX_LIST_BYTES) else {
            continue;
        };
        let Some(profiles) = value.get("profiles").and_then(Value::as_object) else {
            continue;
        };
        for profile in profiles.values().take(MAX_STORE_ENTRIES) {
            let ready = string(profile, "lastVersionId").map_or(installed, |version| {
                if matches!(version, "latest-release" | "latest-snapshot") {
                    installed
                } else {
                    minecraft_version(root, version, 0)
                }
            });
            if !ready {
                continue;
            }
            let mut java = runtimes.clone();
            if let Some(path) = string(profile, "javaDir").and_then(metadata_path) {
                java.extend(java_programs(&[path]));
            }
            let game = string(profile, "gameDir")
                .and_then(metadata_path)
                .unwrap_or_else(|| root.to_path_buf());
            let name = if comparable(&game) == comparable(root) {
                "Minecraft: Java Edition".to_owned()
            } else {
                format!(
                    "Minecraft: {}",
                    string(profile, "name").unwrap_or("Java profile")
                )
            };
            add_minecraft(scanner, &name, &game, &java);
        }
    }
    if installed {
        add_minecraft(scanner, "Minecraft: Java Edition", root, &runtimes);
    }
}

fn scan_bedrock(root: &Path, scanner: &mut Scanner) {
    let mut roots = vec![root.to_path_buf()];
    if root
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("WindowsApps"))
    {
        roots.extend(
            children(root, MAX_STORE_ENTRIES)
                .into_iter()
                .filter(|path| {
                    path.file_name().is_some_and(|name| {
                        let name = name.to_string_lossy().to_ascii_lowercase();
                        name.starts_with("microsoft.minecraftuwp_")
                            || name.starts_with("microsoft.minecraftwindowsbeta_")
                    })
                }),
        );
    }
    for directory in roots {
        let programs = known_programs(&directory, &["Minecraft.Windows.exe"]);
        if programs.is_empty() {
            continue;
        }
        let label = directory.to_string_lossy().to_ascii_lowercase();
        let preview = label.contains("minecraftwindowsbeta") || label.contains("minecraft preview");
        scanner.add_programs(
            "minecraft",
            if preview {
                "bedrock-preview"
            } else {
                "bedrock"
            },
            if preview {
                "Minecraft Preview"
            } else {
                "Minecraft for Windows"
            },
            &directory,
            &programs,
        );
    }
}

fn scan_curseforge(root: &Path, common_java: &[PathBuf], scanner: &mut Scanner) {
    let (base, instances) = if root
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("Instances"))
    {
        (
            root.parent().unwrap_or(root).to_path_buf(),
            root.to_path_buf(),
        )
    } else {
        (root.to_path_buf(), root.join("Instances"))
    };
    let mut runtimes = common_java.to_vec();
    runtimes.extend(java_programs(&[
        base.join("Install/runtime"),
        base.join("Install/java"),
        base.join("java"),
    ]));
    for instance in children(&instances, MAX_STORE_ENTRIES) {
        let Some(info) = json_file(&instance.join("minecraftinstance.json"), MAX_LIST_BYTES) else {
            continue;
        };
        if info.get("isInstalled").and_then(Value::as_bool) == Some(false)
            || flag(&info, "isInstalling")
            || flag(&info, "isDownloading")
        {
            continue;
        }
        let version = string(&info, "gameVersion")
            .or_else(|| string(&info, "minecraftVersion"))
            .or_else(|| {
                info.get("baseModLoader")
                    .and_then(|loader| string(loader, "minecraftVersion"))
            });
        let Some(version) = version else { continue };
        if !minecraft_version(&base.join("Install"), version, 0)
            && !minecraft_version(&instance, version, 0)
        {
            continue;
        }
        let mut java = runtimes.clone();
        for key in ["javaPath", "javaPathOverride", "javaDir"] {
            if let Some(path) = string(&info, key).and_then(metadata_path) {
                java.extend(java_programs(&[path]));
            }
        }
        let name = string(&info, "name")
            .or_else(|| instance.file_name()?.to_str())
            .unwrap_or("Modpack");
        add_minecraft(
            scanner,
            &format!("Minecraft: {name} (CurseForge)"),
            &instance,
            &java,
        );
    }
}

fn prism_version(root: &Path, version: &str) -> bool {
    single_component(version)
        && (installed_jar(&root.join(format!(
            "libraries/com/mojang/minecraft/{version}/minecraft-{version}-client.jar"
        ))) || minecraft_version(root, version, 0))
}

fn scan_prism(root: &Path, common_java: &[PathBuf], scanner: &mut Scanner) {
    let settings = ["prismlauncher.cfg", "polymc.cfg", "multimc.cfg"]
        .into_iter()
        .find_map(|name| text_file(&root.join(name), MAX_MANIFEST_BYTES))
        .unwrap_or_default();
    let mut instance_roots = vec![root.join("instances")];
    if let Some(path) = config_value(&settings, "InstanceDir") {
        let path = PathBuf::from(path);
        if path.is_absolute() {
            instance_roots.push(path);
        } else if let Some(relative) = path.to_str().and_then(relative_program) {
            instance_roots.push(root.join(relative));
        }
    }
    if let Some(value) = config_value(&settings, "AdditionalInstanceDirs")
        .and_then(|value| serde_json::from_str::<Value>(&value).ok())
        && let Some(values) = value.as_array()
    {
        instance_roots.extend(
            values
                .iter()
                .take(MAX_LIBRARIES)
                .filter_map(|value| value.as_str().and_then(metadata_path)),
        );
    }
    let mut runtimes = common_java.to_vec();
    runtimes.extend(java_programs(&[root.join("java")]));
    if let Some(path) = config_value(&settings, "JavaPath")
        .as_deref()
        .and_then(metadata_path)
    {
        runtimes.extend(java_programs(&[path]));
    }
    for folder in unique_paths(instance_roots) {
        for instance in children(&folder, MAX_STORE_ENTRIES) {
            let Some(config) = text_file(&instance.join("instance.cfg"), MAX_MANIFEST_BYTES) else {
                continue;
            };
            let Some(pack) = json_file(&instance.join("mmc-pack.json"), MAX_MANIFEST_BYTES) else {
                continue;
            };
            let Some(version) =
                pack.get("components")
                    .and_then(Value::as_array)
                    .and_then(|components| {
                        components.iter().find_map(|component| {
                            (string(component, "uid") == Some("net.minecraft"))
                                .then(|| string(component, "version"))
                                .flatten()
                        })
                    })
            else {
                continue;
            };
            if !prism_version(root, version) {
                continue;
            }
            let game = if instance.join(".minecraft").is_dir() {
                instance.join(".minecraft")
            } else {
                instance.join("minecraft")
            };
            let mut java = runtimes.clone();
            if let Some(path) = config_value(&config, "JavaPath")
                .as_deref()
                .and_then(metadata_path)
            {
                java.extend(java_programs(&[path]));
            }
            let name = config_value(&config, "name").unwrap_or_else(|| "Prism instance".into());
            add_minecraft(scanner, &format!("Minecraft: {name} (Prism)"), &game, &java);
        }
    }
}

fn database_error(error: &rusqlite::Error) {
    use rusqlite::ErrorCode;
    let issue = match error.sqlite_error_code() {
        Some(ErrorCode::OperationInterrupted | ErrorCode::TooBig) => report::Issue::Limit,
        Some(
            ErrorCode::PermissionDenied
            | ErrorCode::DatabaseBusy
            | ErrorCode::DatabaseLocked
            | ErrorCode::SystemIoFailure
            | ErrorCode::CannotOpen
            | ErrorCode::ReadOnly
            | ErrorCode::FileLockingProtocolFailed,
        ) => report::Issue::Unreadable,
        _ => report::Issue::Unrecognized,
    };
    report::issue(issue);
}

fn readonly_database(path: &Path) -> Option<Connection> {
    let metadata = fs::metadata(path).inspect_err(report::io_error).ok()?;
    report::record();
    if !metadata.is_file() {
        report::issue(report::Issue::Unrecognized);
        return None;
    }
    if metadata.len() > MAX_DATABASE_BYTES {
        report::issue(report::Issue::Limit);
        return None;
    }
    let mut database = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .inspect_err(database_error)
    .ok()?;
    database
        .busy_timeout(Duration::from_millis(100))
        .inspect_err(database_error)
        .ok()?;
    database
        .set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)
        .inspect_err(database_error)
        .ok()?;
    database
        .set_limit(Limit::SQLITE_LIMIT_LENGTH, MAX_LIST_BYTES as i32)
        .inspect_err(database_error)
        .ok()?;
    database
        .set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, 16_384)
        .inspect_err(database_error)
        .ok()?;
    database
        .set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)
        .inspect_err(database_error)
        .ok()?;
    let started = Instant::now();
    database
        .progress_handler(
            1_000,
            Some(move || started.elapsed() > Duration::from_secs(2)),
        )
        .inspect_err(database_error)
        .ok()?;
    database
        .query_row("PRAGMA schema_version", [], |row| row.get::<_, i64>(0))
        .inspect_err(database_error)
        .ok()?;
    Some(database)
}

fn database_strings(database: &Connection, query: &str, columns: usize) -> Vec<Vec<String>> {
    let Ok(mut statement) = database.prepare(query).inspect_err(database_error) else {
        return Vec::new();
    };
    let Ok(mut rows) = statement.query([]).inspect_err(database_error) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let mut total_bytes = 0_usize;
    for index in 0..=MAX_STORE_ENTRIES {
        let row = match rows.next() {
            Ok(Some(row)) => row,
            Ok(None) => break,
            Err(error) => {
                database_error(&error);
                break;
            }
        };
        if index == MAX_STORE_ENTRIES {
            report::issue(report::Issue::Limit);
            break;
        }
        let values: Result<Vec<String>, _> = (0..columns).map(|index| row.get(index)).collect();
        let Ok(values) = values.inspect_err(database_error) else {
            continue;
        };
        if values.iter().any(|value| value.len() > 32_768) {
            report::issue(report::Issue::Limit);
            continue;
        }
        if values.iter().any(|value| value.contains('\0')) {
            report::issue(report::Issue::Unrecognized);
            continue;
        }
        total_bytes += values.iter().map(String::len).sum::<usize>();
        if total_bytes > MAX_LIST_BYTES as usize {
            report::issue(report::Issue::Limit);
            break;
        }
        result.push(values);
    }
    result
}

fn modrinth_version(root: &Path, version: &str) -> bool {
    if !single_component(version) {
        return false;
    }
    minecraft_version(&root.join("meta"), version, 0)
        || installed_jar(&root.join(format!("meta/versions/{version}/{version}.jar")))
}

fn scan_modrinth(root: &Path, common_java: &[PathBuf], scanner: &mut Scanner) {
    let mut data = root.to_path_buf();
    let mut runtimes = common_java.to_vec();
    let mut profiles = Vec::new();
    if let Some(database) = readonly_database(&root.join("app.db")) {
        if let Some(path) = database_strings(
            &database,
            "SELECT coalesce(custom_dir, '') FROM settings WHERE id = 0 LIMIT 1",
            1,
        )
        .first()
        .and_then(|row| metadata_path(&row[0]))
        {
            data = path;
        }
        for row in database_strings(&database, "SELECT path FROM java_versions LIMIT 64", 1) {
            if let Some(path) = metadata_path(&row[0]) {
                runtimes.extend(java_programs(&[path]));
            }
        }
        let tables = database_strings(
            &database,
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name IN ('instances', 'profiles') LIMIT 2",
            1,
        );
        if tables.iter().any(|row| row[0] == "instances") {
            profiles = database_strings(
                &database,
                "SELECT i.path, i.name, c.game_version FROM instances i JOIN instance_content_sets c ON c.id = i.applied_content_set_id WHERE lower(i.install_stage) = 'installed' LIMIT 4097",
                3,
            );
        } else if tables.iter().any(|row| row[0] == "profiles") {
            profiles = database_strings(
                &database,
                "SELECT path, name, game_version FROM profiles WHERE lower(install_stage) = 'installed' LIMIT 4097",
                3,
            );
        } else {
            report::issue(report::Issue::Unrecognized);
        }
    }
    runtimes.extend(java_programs(&[data.join("meta/java_versions")]));
    for profile in profiles {
        let [path, name, version] = profile.as_slice() else {
            continue;
        };
        if !single_component(path) || !modrinth_version(&data, version) {
            continue;
        }
        add_minecraft(
            scanner,
            &format!("Minecraft: {name} (Modrinth)"),
            &data.join("profiles").join(path),
            &runtimes,
        );
    }
    for instance in children(&data.join("profiles"), MAX_STORE_ENTRIES) {
        let Some(info) = json_file(&instance.join("profile.json"), MAX_MANIFEST_BYTES) else {
            continue;
        };
        if string(&info, "install_stage")
            .is_some_and(|stage| !stage.eq_ignore_ascii_case("installed"))
        {
            continue;
        }
        let metadata = info.get("metadata").unwrap_or(&info);
        let Some(version) = string(metadata, "game_version") else {
            continue;
        };
        if !modrinth_version(&data, version) {
            continue;
        }
        let name = string(metadata, "name").unwrap_or("Modrinth instance");
        add_minecraft(
            scanner,
            &format!("Minecraft: {name} (Modrinth)"),
            &instance,
            &runtimes,
        );
    }
}

fn scan_amazon(file: &Path, scanner: &mut Scanner) {
    let Some(database) = readonly_database(file) else {
        return;
    };
    for row in database_strings(
        &database,
        "SELECT Id, ProductTitle, InstallDirectory FROM DbSet WHERE Installed = 1 LIMIT 4097",
        3,
    ) {
        if let Some(path) = metadata_path(&row[2]) {
            scanner.add("amazon", &row[0], &row[1], &path, None);
        }
    }
}

fn scan_ea_root(root: &Path, scanner: &mut Scanner) {
    let mut folders = vec![root.to_path_buf()];
    folders.extend(children(root, MAX_STORE_ENTRIES));
    for folder in folders {
        let Some(manifest) = text_file(
            &folder.join("__Installer/installerdata.xml"),
            MAX_LIST_BYTES,
        ) else {
            continue;
        };
        let name = xml_value(&manifest, "gameTitle")
            .or_else(|| xml_value(&manifest, "title"))
            .or_else(|| {
                folder
                    .file_name()
                    .and_then(|value| value.to_str())
                    .map(str::to_owned)
            });
        let key = xml_value(&manifest, "contentID").or_else(|| xml_value(&manifest, "offerId"));
        if let Some(name) = name {
            scanner.add(
                "ea",
                &key.unwrap_or_else(|| path_id(&folder)),
                &name,
                &folder,
                None,
            );
        }
    }
}

fn xml_value(text: &str, name: &str) -> Option<String> {
    let start = text.find(&format!("<{name}>"))? + name.len() + 2;
    let end = text[start..].find(&format!("</{name}>"))? + start;
    let value = text[start..end].trim();
    (valid_name(value) && !value.contains('<'))
        .then(|| value.replace("&amp;", "&").replace("&quot;", "\""))
}

fn scan_itch(root: &Path, scanner: &mut Scanner) {
    let Some(database) = readonly_database(&root.join("db/butler.db")) else {
        return;
    };
    for row in database_strings(
        &database,
        "SELECT CAST(c.game_id AS TEXT), g.title, coalesce(c.custom_install_folder, ''), coalesce(l.path, ''), coalesce(c.install_folder_name, '') FROM caves c JOIN games g ON g.id = c.game_id LEFT JOIN install_locations l ON l.id = c.install_location_id WHERE c.installed_at IS NOT NULL AND c.morphing = 0 AND g.classification = 'game' LIMIT 4097",
        5,
    ) {
        let path = metadata_path(&row[2]).or_else(|| {
            if !single_component(&row[4]) {
                return None;
            }
            Some(metadata_path(&row[3])?.join(&row[4]))
        });
        if let Some(path) = path {
            scanner.add("itch", &row[0], &row[1], &path, None);
        }
    }
}

#[cfg(windows)]
fn windows_sources(sources: &mut Sources) {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };
    sources.bedrock.extend(bedrock_packages());
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let epic = r"Software\Epic Games\EpicGamesLauncher";
            if let Some(path) = reg_text(hive, epic, "AppDataPath", view)
                .as_deref()
                .and_then(metadata_path)
            {
                sources.epic_data.push(path.clone());
                for parent in path.ancestors().skip(1).take(2) {
                    sources
                        .epic_lists
                        .push(parent.join("UnrealEngineLauncher/LauncherInstalled.dat"));
                }
            }
            let ubisoft = r"Software\Ubisoft\Launcher\Installs";
            for id in reg_children(hive, ubisoft, view) {
                if !id.bytes().all(|value| value.is_ascii_digit()) {
                    continue;
                }
                if let Some(path) = reg_text(hive, &format!(r"{ubisoft}\{id}"), "InstallDir", view)
                    .as_deref()
                    .and_then(metadata_path)
                    && let Some(name) = path.file_name().and_then(|value| value.to_str())
                {
                    sources.registered.push(RegisteredGame {
                        source: "ubisoft",
                        id,
                        name: name.to_owned(),
                        path,
                    });
                }
            }
            for parent in [
                r"Software\EA Games",
                r"Software\Electronic Arts\EA Games",
                r"Software\Origin Games",
            ] {
                for id in reg_children(hive, parent, view) {
                    let key = format!(r"{parent}\{id}");
                    let path = ["Install Dir", "InstallDir", "InstallLocation"]
                        .into_iter()
                        .find_map(|name| {
                            reg_text(hive, &key, name, view)
                                .as_deref()
                                .and_then(metadata_path)
                        });
                    if let Some(path) = path {
                        let name =
                            reg_text(hive, &key, "DisplayName", view).unwrap_or_else(|| id.clone());
                        if registered_game_name(&name) {
                            sources.registered.push(RegisteredGame {
                                source: "ea",
                                id,
                                name,
                                path,
                            });
                        }
                    }
                }
            }
            let parent = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
            for id in reg_children(hive, parent, view) {
                let key = format!(r"{parent}\{id}");
                let Some(name) = reg_text(hive, &key, "DisplayName", view) else {
                    continue;
                };
                let Some(path) = reg_text(hive, &key, "InstallLocation", view)
                    .as_deref()
                    .and_then(metadata_path)
                else {
                    continue;
                };
                let lower = name.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "prism launcher" | "prismlauncher" | "polymc" | "multimc"
                ) {
                    sources.prism.push(path);
                    continue;
                }
                let publisher = reg_text(hive, &key, "Publisher", view)
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let uninstall = reg_text(hive, &key, "UninstallString", view).unwrap_or_default();
                if let Some(game) = registered_game(&id, &name, &publisher, &uninstall, &path) {
                    sources.registered.push(game);
                }
            }
            for parent in [
                r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages",
                r"Software\Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore\Applications",
            ] {
                for package in reg_children(hive, parent, view) {
                    let lower = package.to_ascii_lowercase();
                    if !lower.starts_with("microsoft.minecraftuwp_")
                        && !lower.starts_with("microsoft.minecraftwindowsbeta_")
                    {
                        continue;
                    }
                    for field in ["PackageRootFolder", "Path", "InstallLocation"] {
                        if let Some(path) =
                            reg_text(hive, &format!(r"{parent}\{package}"), field, view)
                                .as_deref()
                                .and_then(metadata_path)
                        {
                            sources.bedrock.push(path);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(any(windows, test))]
fn registered_game_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    valid_name(name)
        && ![
            "launcher",
            "anti-cheat",
            "anticheat",
            "redistributable",
            " sdk",
            "editor",
            "ubisoft connect",
            "ea app",
            "social club",
            "battle.net",
            "riot client",
        ]
        .iter()
        .any(|word| lower.contains(word))
}

#[cfg(any(windows, test))]
fn argument_value<'a>(command: &'a str, argument: &str) -> Option<&'a str> {
    let value = command
        .split_once(argument)?
        .1
        .trim_start_matches(['"', '\'']);
    value
        .split([' ', '\t', '"', '\''])
        .next()
        .filter(|value| !value.is_empty())
}

#[cfg(any(windows, test))]
fn registered_game(
    id: &str,
    name: &str,
    publisher: &str,
    uninstall: &str,
    path: &Path,
) -> Option<RegisteredGame> {
    if !registered_game_name(name) {
        return None;
    }
    let mut game_id = id.to_owned();
    let source = if let Some(product) = id
        .strip_prefix("Riot Game ")
        .and_then(|id| id.strip_suffix(".live"))
    {
        if !RIOT_GAMES.iter().any(|(id, _, _)| *id == product) {
            return None;
        }
        game_id = product.to_owned();
        "riot"
    } else if uninstall.to_ascii_lowercase().contains("battle.net") {
        game_id = argument_value(uninstall, "--uid=")?.to_ascii_lowercase();
        "battlenet"
    } else if publisher.contains("rockstar games") {
        game_id = argument_value(uninstall, "uninstall=")
            .unwrap_or(id)
            .to_owned();
        "rockstar"
    } else if publisher.contains("electronic arts")
        || publisher == "ea swiss sàrl"
        || publisher == "ea swiss sarl"
    {
        "ea"
    } else {
        return None;
    };
    Some(RegisteredGame {
        source,
        id: game_id,
        name: name.to_owned(),
        path: path.to_path_buf(),
    })
}

#[cfg(windows)]
fn bedrock_packages() -> Vec<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::Win32::{
        Foundation::ERROR_INSUFFICIENT_BUFFER,
        Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily},
    };
    let mut result = Vec::new();
    for family in [
        "Microsoft.MinecraftUWP_8wekyb3d8bbwe",
        "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe",
    ] {
        let family: Vec<_> = family.encode_utf16().chain(Some(0)).collect();
        let (mut count, mut length) = (0, 0);
        // The first query requests bounded storage sizes for the current user's packages.
        let code = unsafe {
            GetPackagesByPackageFamily(
                family.as_ptr(),
                &mut count,
                ptr::null_mut(),
                &mut length,
                ptr::null_mut(),
            )
        };
        if code != ERROR_INSUFFICIENT_BUFFER || count == 0 || count > 64 || length > 65_536 {
            continue;
        }
        let mut names = vec![ptr::null_mut(); count as usize];
        let mut buffer = vec![0_u16; length as usize];
        // Both writable arrays have the capacities returned by the first call.
        if unsafe {
            GetPackagesByPackageFamily(
                family.as_ptr(),
                &mut count,
                names.as_mut_ptr(),
                &mut length,
                buffer.as_mut_ptr(),
            )
        } != 0
        {
            continue;
        }
        for name in names.into_iter().take(count as usize) {
            if name.is_null() {
                continue;
            }
            let mut path_length = 0;
            // Package-name pointers refer to the live buffer above.
            if unsafe { GetPackagePathByFullName(name, &mut path_length, ptr::null_mut()) }
                != ERROR_INSUFFICIENT_BUFFER
                || path_length == 0
                || path_length > 32_768
            {
                continue;
            }
            let mut path = vec![0_u16; path_length as usize];
            // The path buffer stays allocated for the complete read-only package query.
            if unsafe { GetPackagePathByFullName(name, &mut path_length, path.as_mut_ptr()) } != 0 {
                continue;
            }
            if let Some(end) = path.iter().position(|&value| value == 0) {
                let path = PathBuf::from(OsString::from_wide(&path[..end]));
                if path.is_absolute() {
                    result.push(path);
                }
            }
        }
    }
    result
}

#[cfg(windows)]
fn reg_text(
    root: windows_sys::Win32::System::Registry::HKEY,
    path: &str,
    name: &str,
    view: u32,
) -> Option<String> {
    use std::ptr;
    use windows_sys::Win32::System::Registry::{
        KEY_WOW64_32KEY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY,
        RRF_SUBKEY_WOW6464KEY, RegGetValueW,
    };
    let wide = |value: &str| value.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let mut buffer = vec![0_u16; 32_768];
    let mut bytes = (buffer.len() * 2) as u32;
    let flags = RRF_RT_REG_SZ
        | RRF_RT_REG_EXPAND_SZ
        | if view == KEY_WOW64_32KEY {
            RRF_SUBKEY_WOW6432KEY
        } else {
            RRF_SUBKEY_WOW6464KEY
        };
    // The terminated names and writable output buffer remain valid for the registry call.
    let code = unsafe {
        RegGetValueW(
            root,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            flags,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if code != 0 {
        return None;
    }
    let value = buffer.get(..bytes as usize / 2)?;
    let end = value.iter().position(|&ch| ch == 0)?;
    String::from_utf16(&value[..end]).ok()
}

#[cfg(windows)]
pub(super) fn windows_game_programs() -> Vec<String> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, KEY_WOW64_64KEY};
    const LIST: &str = r"System\GameConfigStore\Children";
    reg_children(HKEY_CURRENT_USER, LIST, KEY_WOW64_64KEY)
        .into_iter()
        .filter_map(|entry| {
            let entry = format!(r"{LIST}\{entry}");
            reg_text(
                HKEY_CURRENT_USER,
                &entry,
                "MatchedExeFullPath",
                KEY_WOW64_64KEY,
            )
        })
        .collect()
}

#[cfg(windows)]
fn reg_children(
    root: windows_sys::Win32::System::Registry::HKEY,
    path: &str,
    view: u32,
) -> Vec<String> {
    use std::ptr;
    use windows_sys::Win32::System::Registry::{
        KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW,
    };
    let path: Vec<_> = path.encode_utf16().chain(Some(0)).collect();
    let mut key = ptr::null_mut();
    // The name is terminated and the output handle points to valid local storage.
    if unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ | view, &mut key) } != 0 {
        return Vec::new();
    }
    let mut result = Vec::new();
    for index in 0..MAX_STORE_ENTRIES as u32 {
        let mut name = [0_u16; 512];
        let mut length = name.len() as u32;
        // The handle stays open for enumeration and the buffer has the declared capacity.
        let code = unsafe {
            RegEnumKeyExW(
                key,
                index,
                name.as_mut_ptr(),
                &mut length,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if code != 0 {
            break;
        }
        if let Some(value) = name
            .get(..length as usize)
            .and_then(|name| String::from_utf16(name).ok())
        {
            result.push(value);
        }
    }
    // The key was opened above and is closed once after bounded enumeration.
    unsafe { RegCloseKey(key) };
    result
}

#[cfg(test)]
#[path = "installed_launchers_tests.rs"]
mod tests;
