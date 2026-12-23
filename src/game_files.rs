//! Bardwidth v0.23.0 | Recognize a game nobody listed by the files it runs with.
//!
//! Old and new games are built with a small number of engines and helper libraries, and those
//! leave names beside the program. Only names of files and folders are read. Nothing is opened,
//! kept or sent, so a game that came out today works like one from 1995.

use crate::music_reference::{self, Source};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

const MAX_NAMES: usize = 4_096;
const MAX_PARENTS: usize = 5;
const MAX_CACHED: usize = 64;

/// Folders in which people and systems keep their games.
const GAME_FOLDERS: &[&str] = &[
    "games",
    "game",
    "my games",
    "pc games",
    "old games",
    "retro games",
    "xboxgames",
    "juegos",
    "jeux",
    "spiele",
    "giochi",
    "jogos",
    "spellen",
    "spel",
    "gry",
    "hry",
    "oyunlar",
    "игры",
    "игри",
    "ігри",
    "ゲーム",
    "游戏",
    "遊戲",
    "게임",
];

/// Programs that live beside games or use the same libraries.
const NOT_GAMES: &[&str] = &[
    "aseprite",
    "bardwidth",
    "bigbox",
    "blender",
    "borderlessgaming",
    "cheatengine",
    "ds4windows",
    "ffplay",
    "flowblade",
    "godot",
    "joytokey",
    "kdenlive",
    "kodi",
    "krita",
    "launchbox",
    "losslessscaling",
    "lutris",
    "melt",
    "milkytracker",
    "modorganizer",
    "msiafterburner",
    "nexusmods",
    "obs",
    "openshot",
    "playnite",
    "qemu",
    "retool",
    "rtss",
    "scrcpy",
    "shotcut",
    "skif",
    "soundpad",
    "ue4editor",
    "unity",
    "unrealeditor",
    "voicemod",
    "vortex",
    "vrcompositor",
    "vrmonitor",
    "wallpaper",
    "xpadder",
];

/// Classic games that came with Windows and sit among its own programs.
#[cfg(windows)]
const WINDOWS_GAMES: &[&str] = &[
    "chess",
    "freecell",
    "hearts",
    "mahjong",
    "minesweeper",
    "mshearts",
    "pinball",
    "purbleplace",
    "sol",
    "solitaire",
    "spider",
    "spidersolitaire",
    "winmine",
];

/// Files that only games carry: engines, store services, and sound and video for games.
const GAME_FILES: &[&str] = &[
    "acsetup.cfg",
    "aksoundengine.dll",
    "binkw32.dll",
    "binkw64.dll",
    "bink2w32.dll",
    "bink2w64.dll",
    "crysystem.dll",
    "data.win",
    "dgvoodoo.conf",
    "easyanticheat_eos_setup.exe",
    "eossdk-win32-shipping.dll",
    "eossdk-win64-shipping.dll",
    "fna.dll",
    "galaxy.dll",
    "galaxy64.dll",
    "game.unx",
    "gameassembly.dll",
    "gameassembly.so",
    "gameinfo.gi",
    "gameinfo.txt",
    "gamelaunchhelper.exe",
    "gdx.dll",
    "gdx64.dll",
    "glide2x.dll",
    "glide3x.dll",
    "libeossdk-linux-shipping.so",
    "libgdx64.so",
    "libsteam_api.so",
    "lime.ndll",
    "love.dll",
    "lwjgl.dll",
    "lwjgl64.dll",
    "microsoft.xna.framework.dll",
    "microsoftgame.config",
    "monogame.framework.dll",
    "mss32.dll",
    "mss64.dll",
    "nvngx_dlss.dll",
    "physxloader.dll",
    "rpg_rt.ldb",
    "smackw32.dll",
    "start_protected_game.exe",
    "steam_api.dll",
    "steam_api64.dll",
    "steam_appid.txt",
    "unityplayer.dll",
    "unityplayer.so",
];

const GAME_FILE_STARTS: &[&str] = &[
    "amd_fidelityfx_",
    "goggame-",
    "cocos2d",
    "cri_",
    "cryengine",
    "fmod",
    "libfmod",
    "liblwjgl",
    "nvngx_",
    "oo2core_",
    "physx",
    "rgss",
    "scummvm-",
    "ogre",
];

/// Data archives of game engines, from the first shooters to today.
const GAME_ARCHIVES: &[&str] = &[
    "ba2", "bik", "bk2", "bsa", "bsp", "cpk", "forge", "fsb", "gcf", "gob", "grp", "hog", "love",
    "mpq", "pck", "pk3", "pk4", "psarc", "rgss2a", "rgss3a", "rgssad", "rpa", "rpf", "scs", "smk",
    "unity3d", "upk", "usm", "vpk", "wad", "wem", "xnb",
];

const GAME_SUBFOLDERS: &[&str] = &[
    "_commonredist",
    ".egstore",
    "__installer",
    "easyanticheat",
    "battleye",
    "renpy",
    "baseq2",
    "baseq3",
    "cookedpc",
    "cookedpcconsole",
];

/// Common in games, but not only there. They count together with a known name.
const LIKELY_NAMES: &[&str] = &[
    "allegro",
    "bass.dll",
    "campaigns",
    "characters",
    "cutscenes",
    "d3dx9_",
    "dinput8.dll",
    "gfx",
    "glfw3.dll",
    "levels",
    "libsdl",
    "maps",
    "missions",
    "models",
    "movies",
    "music",
    "openal32.dll",
    "raylib",
    "savegames",
    "saves",
    "scenarios",
    "sdl.dll",
    "sdl2",
    "sdl3",
    "sfml-",
    "sfx",
    "sound",
    "sprites",
    "textures",
    "tracks",
    "xinput",
];

/// A game that no launcher and no list knew about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FoundGame {
    pub(crate) name: String,
}

struct Pending {
    program: PathBuf,
    result: Receiver<Option<FoundGame>>,
}

/// Looks at one program at a time, away from the playback thread, and remembers the answer.
#[derive(Default)]
pub(crate) struct Finder {
    known: VecDeque<(PathBuf, Option<FoundGame>)>,
    pending: Option<Pending>,
}

impl Finder {
    /// Whether a title is needed, because this program was not looked at yet or runs many others.
    pub(crate) fn needs_title(&self, program: &Path) -> bool {
        interpreter(&stem(program))
            || !self.known.iter().any(|(path, _)| path == program)
                && self
                    .pending
                    .as_ref()
                    .is_none_or(|pending| pending.program != program)
    }

    /// The answer for this program once it is known. The first call starts looking.
    pub(crate) fn find(
        &mut self,
        program: &Path,
        process: u32,
        title: Option<String>,
    ) -> Option<&FoundGame> {
        // One interpreter runs many programs. Their window titles tell them apart.
        let key = match &title {
            Some(title) if interpreter(&stem(program)) => program.join(title),
            _ => program.to_path_buf(),
        };
        if let Some(pending) = &self.pending {
            let result = match pending.result.try_recv() {
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(None),
                Ok(result) => Some(result),
            };
            if let Some(result) = result {
                let pending = self.pending.take().expect("a lookup is pending");
                self.known.push_back((pending.program, result));
                if self.known.len() > MAX_CACHED {
                    self.known.pop_front();
                }
            }
        }
        if let Some(index) = self.known.iter().position(|(path, _)| *path == key) {
            return self.known[index].1.as_ref();
        }
        if self.pending.is_none() {
            let (sender, result) = mpsc::sync_channel(1);
            let path = program.to_path_buf();
            let started = std::thread::Builder::new()
                .name("game-files".into())
                .spawn(move || {
                    let _ = sender.send(examine(&path, process, title.as_deref()));
                });
            if started.is_ok() {
                self.pending = Some(Pending {
                    program: key,
                    result,
                });
            } else {
                self.known.push_back((key, None));
            }
        }
        None
    }
}

/// The names in one folder, in lower case.
#[derive(Default)]
struct Folder {
    files: Vec<String>,
    folders: Vec<String>,
}

impl Folder {
    fn read(path: &Path) -> Self {
        let mut folder = Self::default();
        let Ok(entries) = std::fs::read_dir(path) else {
            return folder;
        };
        for entry in entries.take(MAX_NAMES).flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folder.folders.push(name),
                Ok(_) => folder.files.push(name),
                Err(_) => {}
            }
        }
        folder
    }

    /// Something in this folder belongs to a game engine or a game store.
    fn is_game(&self, stem: &str) -> bool {
        let chromium = self.files.iter().any(|name| name == "resources.pak");
        self.files.iter().any(|name| {
            let library = name.ends_with(".dll") || name.contains(".so") || name.ends_with(".info");
            GAME_FILES.contains(&name.as_str())
                || library && GAME_FILE_STARTS.iter().any(|start| name.starts_with(start))
                || name.rsplit_once('.').is_some_and(|(_, extension)| {
                    GAME_ARCHIVES.contains(&extension) || extension == "pak" && !chromium
                })
        }) || self.folders.iter().any(|name| {
            GAME_SUBFOLDERS.contains(&name.as_str())
                || name.strip_suffix("_data").is_some_and(|game| game == stem)
        }) || self.has_all(&["js", "img", "audio"])
            || self.has_all(&["www"]) && self.files.iter().any(|name| name == "nw.dll")
    }

    fn has_all(&self, folders: &[&str]) -> bool {
        folders
            .iter()
            .all(|wanted| self.folders.iter().any(|name| name == wanted))
    }

    fn looks_like_one(&self) -> bool {
        self.files
            .iter()
            .chain(&self.folders)
            .filter(|name| LIKELY_NAMES.iter().any(|start| name.starts_with(start)))
            .take(2)
            .count()
            == 2
    }
}

fn stem(program: &Path) -> String {
    let name = program
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    [".exe", ".x86_64", ".x86", ".bin", ".real", ".appimage"]
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(&name)
        .to_owned()
}

/// A browser, an office program, a launcher or an emulator is judged by other rules.
fn other_program(stem: &str) -> bool {
    use crate::desktop_context::{ContextKind, classify};
    crate::installed_games::is_helper(stem)
        || ["setup", "install"]
            .iter()
            .any(|start| stem.starts_with(start))
        || crate::installed_games::is_shared_runtime(stem)
        || crate::game_emulators::is_emulator(stem)
        || crate::game_media::is_browser(stem)
        || classify(Some(stem), None, false, None).kind == ContextKind::Desktop
        || NOT_GAMES.iter().any(|name| {
            stem.strip_prefix(name)
                .is_some_and(|rest| !rest.starts_with(char::is_alphabetic))
        })
}

/// Programs that run other programs, such as a game written in Perl.
fn interpreter(stem: &str) -> bool {
    let name = stem.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    matches!(
        name,
        "java"
            | "javaw"
            | "love"
            | "lua"
            | "luajit"
            | "mono"
            | "perl"
            | "python"
            | "pythonw"
            | "ruby"
    )
}

fn component(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_str()?.to_lowercase())
}

/// Unreal games run from Game/Binaries/Platform. Its own tools run from Engine/Binaries.
fn unreal_root(program: &Path) -> Option<&Path> {
    let project = program.parent()?.parent()?;
    let name = component(project)?;
    let project = if name == "binaries" {
        project.parent()?
    } else {
        return None;
    };
    (component(project)? != "engine").then_some(project)
}

fn examine(program: &Path, process: u32, title: Option<&str>) -> Option<FoundGame> {
    let stem = stem(program);
    if !program.is_absolute() || stem.is_empty() {
        return None;
    }
    let title = title.filter(|title| !title.contains(['/', '\\']));
    let named = |root: Option<&Path>| {
        Some(FoundGame {
            name: name(program, &stem, root, title),
        })
    };
    if interpreter(&stem) {
        return title
            .and_then(titled_entry)
            .map(|name| FoundGame { name })
            .or_else(|| uses_game_libraries(process).then(|| named(None)).flatten());
    }
    if other_program(&stem) {
        return None;
    }
    if let Some(name) = system_entry(program, &stem, title) {
        // The Windows folder says nothing about a game that came with the system.
        let folder = program
            .parent()
            .filter(|_| !(cfg!(windows) && belongs_to_system(program)))
            .unwrap_or(program);
        return name
            .map(|name| FoundGame { name })
            .or_else(|| named(Some(folder)));
    }
    if uses_game_libraries(process) {
        return named(program.parent());
    }
    if belongs_to_system(program) {
        return None;
    }
    let parents: Vec<&Path> = program.ancestors().skip(1).collect();
    // C:\Games\Title\game.exe and /home/me/Games/Title/game both name the title after the folder.
    let kept = parents
        .iter()
        .position(|path| component(path).is_some_and(|name| GAME_FOLDERS.contains(&&*name)));
    if let Some(kept) = kept {
        return named(kept.checked_sub(1).map(|title| parents[title]));
    }
    if stem.ends_with("-shipping") {
        return named(unreal_root(program));
    }
    let own = Folder::read(parents.first()?);
    if crate::installed_games::is_broad_folder(parents[0]) {
        // Downloads and the desktop hold files of many programs. Only a matching name counts.
        let paired = own.folders.contains(&format!("{stem}_data"))
            || own.files.contains(&format!("{stem}.pck"));
        return paired.then(|| named(None)).flatten();
    }
    if own.is_game(&stem) {
        return named(Some(parents[0]));
    }
    if own.looks_like_one() && known_name(program, &stem, parents[0], title).is_some() {
        return named(Some(parents[0]));
    }
    for parent in parents.iter().skip(1).take(MAX_PARENTS) {
        if crate::installed_games::is_broad_folder(parent) {
            break;
        }
        let folder = Folder::read(parent);
        if folder.is_game(&stem) || folder.has_all(&["engine", "binaries"]) {
            return named(Some(parent));
        }
    }
    None
}

/// Folder names that say nothing about the game inside.
fn plain_folder(name: &str) -> bool {
    matches!(
        name,
        "app"
            | "bin"
            | "bin32"
            | "bin64"
            | "binaries"
            | "build"
            | "client"
            | "content"
            | "dist"
            | "game"
            | "linux"
            | "linux64"
            | "live"
            | "release"
            | "retail"
            | "system"
            | "win"
            | "win32"
            | "win64"
            | "wingdk"
            | "windows"
            | "windowsnoeditor"
            | "x64"
            | "x86"
            | "x86_64"
    )
}

/// `HollowKnight` and `hollow_knight` are both Hollow Knight.
fn spaced(name: &str) -> String {
    let mut result = String::with_capacity(name.len() + 4);
    let mut previous = ' ';
    for character in name.chars() {
        let character = if matches!(character, '_' | '.') {
            ' '
        } else {
            character
        };
        if character.is_uppercase() && previous.is_lowercase()
            || character.is_ascii_digit() && previous.is_alphabetic()
        {
            result.push(' ');
        }
        result.push(character);
        previous = character;
    }
    result
}

/// Strength keeps window titles such as Menu from naming a game that is called that.
fn known(name: &str, least_strength: u8) -> Option<String> {
    let find = |name: &str| {
        let key = music_reference::key(name);
        (key.chars().count() >= 3)
            .then(|| music_reference::title(Source::Game, &key))
            .flatten()
            .filter(|title| title.strength >= least_strength)
            .map(|title| title.name(&key))
    };
    find(name).or_else(|| find(&spaced(name)))
}

fn folder_names<'a>(program: &'a Path, root: &'a Path) -> impl Iterator<Item = &'a str> {
    program
        .ancestors()
        .skip(1)
        .take_while(move |path| path.starts_with(root))
        .filter_map(|path| path.file_name()?.to_str())
        .filter(|name| {
            let name = name.to_lowercase();
            !plain_folder(&name) && !GAME_FOLDERS.contains(&&*name)
        })
}

/// The name of a game in the bundled list, found in its title, folder or program name.
fn known_name(program: &Path, stem: &str, root: &Path, title: Option<&str>) -> Option<String> {
    title
        .and_then(|title| known(title, 1))
        .or_else(|| folder_names(program, root).find_map(|name| known(name, 0)))
        .or_else(|| {
            // Jam.exe with the title Jam 2 is not the older game Jam.
            let longer = title.is_some_and(|title| {
                let (title, stem) = (music_reference::key(title), music_reference::key(stem));
                title.len() > stem.len() && title.starts_with(&stem)
            });
            let name = program.file_stem()?.to_str()?;
            (!longer)
                .then(|| known(name, 0).or_else(|| known(stem, 0)))
                .flatten()
        })
}

fn name(program: &Path, stem: &str, root: Option<&Path>, title: Option<&str>) -> String {
    let root = root.or_else(|| program.parent()).unwrap_or(program);
    known_name(program, stem, root, title)
        .or_else(|| {
            title
                .map(str::trim)
                .filter(|title| (2..=60).contains(&title.chars().count()))
                .map(str::to_owned)
        })
        .or_else(|| folder_names(program, root).next().map(str::to_owned))
        .unwrap_or_else(|| spaced(stem))
}

/// Libraries for pictures, sound and controllers that games load on Linux. Two that other
/// programs use as well count only together. Only the names of loaded files are read.
#[cfg(target_os = "linux")]
fn game_libraries(loaded: &str) -> bool {
    const GAMES: &[&str] = &[
        "libSDL-1",
        "libSDL2",
        "libSDL3",
        "liballegro",
        "libfmod",
        "libglut",
        "libirrlicht",
        "libOgreMain",
        "libraylib",
        "libsfml",
        "libsteam_api",
        "UnityPlayer",
    ];
    const SHARED: &[&str] = &["libglfw", "libopenal"];
    let has = |name: &&str| loaded.contains(&format!("/{name}"));
    GAMES.iter().any(&has) || SHARED.iter().all(has)
}

/// Other systems protect games from programs that look inside them, so nothing is read there.
fn uses_game_libraries(process: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::io::Read;
        let mut loaded = Vec::new();
        process != 0
            && std::fs::File::open(format!("/proc/{process}/maps"))
                .and_then(|file| file.take(4 * 1024 * 1024).read_to_end(&mut loaded))
                .is_ok()
            && game_libraries(&String::from_utf8_lossy(&loaded))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = process;
        false
    }
}

/// Programs of the operating system itself are not games, whatever lies beside them.
fn belongs_to_system(program: &Path) -> bool {
    #[cfg(windows)]
    {
        std::env::var_os("SystemRoot").is_some_and(|root| {
            let program = program.to_string_lossy().to_lowercase();
            program.starts_with(&*PathBuf::from(root).to_string_lossy().to_lowercase())
        })
    }
    #[cfg(not(windows))]
    {
        [
            "/usr/bin",
            "/usr/sbin",
            "/usr/lib",
            "/usr/libexec",
            "/bin",
            "/sbin",
            "/lib",
        ]
        .iter()
        .any(|system| program.starts_with(system))
    }
}

/// Windows keeps its own list of games for Game Mode and Game Bar.
#[cfg(windows)]
fn system_entry(program: &Path, stem: &str, _: Option<&str>) -> Option<Option<String>> {
    if WINDOWS_GAMES.contains(&stem) {
        return Some(known(stem, 0));
    }
    let program = program.to_string_lossy().to_lowercase();
    crate::installed_games::windows_game_programs()
        .iter()
        .any(|listed| listed.to_lowercase() == program)
        .then_some(None)
}

#[cfg(target_os = "linux")]
fn menu_folders() -> Vec<PathBuf> {
    let mut folders = vec![
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/snapd/desktop/applications"),
    ];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        folders.insert(0, home.join(".local/share/applications"));
        folders.push(home.join(".local/share/flatpak/exports/share/applications"));
    }
    folders
}

/// A game in the application menu whose name is exactly the title of the window.
fn titled_entry(title: &str) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        menu_entry(&menu_folders(), "", Some(title))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = title;
        None
    }
}

/// Linux programs name their place in the application menu, and games have one of their own.
#[cfg(target_os = "linux")]
fn system_entry(program: &Path, stem: &str, title: Option<&str>) -> Option<Option<String>> {
    menu_entry(&menu_folders(), stem, title)
        .map(Some)
        .or_else(|| {
            ["/usr/games", "/usr/local/games"]
                .iter()
                .any(|games| program.starts_with(games))
                .then_some(None)
        })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn system_entry(_: &Path, _: &str, _: Option<&str>) -> Option<Option<String>> {
    None
}

#[cfg(target_os = "linux")]
fn menu_entry(folders: &[PathBuf], stem: &str, title: Option<&str>) -> Option<String> {
    use std::io::Read;
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.take(MAX_NAMES).flatten() {
            if entry
                .path()
                .extension()
                .is_none_or(|kind| kind != "desktop")
            {
                continue;
            }
            let mut text = String::new();
            let read = std::fs::File::open(entry.path())
                .and_then(|file| file.take(64 * 1024).read_to_string(&mut text));
            if read.is_ok()
                && let Some(name) = menu_game(&text, stem, title)
            {
                return Some(name);
            }
        }
    }
    None
}

/// The name of a menu entry in the Game category that starts this program. Some games run in a
/// shared engine, so a window with exactly the name of the entry belongs to it as well.
#[cfg(target_os = "linux")]
fn menu_game(text: &str, stem: &str, title: Option<&str>) -> Option<String> {
    let main = text
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['));
    let (mut name, mut game, mut starts) = (None, false, false);
    for line in main {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Name" => name = Some(value.trim()),
            "Categories" => {
                let has = |wanted| value.split(';').any(|part| part.trim() == wanted);
                game = has("Game") && !has("Emulator");
            }
            "Exec" | "TryExec" => {
                starts |= value.split_whitespace().any(|word| {
                    let word = word.trim_matches('"');
                    let word = word.strip_prefix("--command=").unwrap_or(word);
                    !stem.is_empty() && word.rsplit('/').next() == Some(stem)
                });
            }
            _ => {}
        }
    }
    let titled = name
        .zip(title)
        .is_some_and(|(name, title)| name.eq_ignore_ascii_case(title.trim()));
    name.filter(|name| game && (starts || titled) && !name.is_empty() && name.len() <= 120)
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Disk(tempfile::TempDir);

    impl Disk {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        /// Create empty files. A trailing slash makes a folder.
        fn with(self, names: &[&str]) -> Self {
            for name in names {
                let path = self.0.path().join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                if name.ends_with('/') {
                    fs::create_dir_all(path).unwrap();
                } else {
                    fs::write(path, "").unwrap();
                }
            }
            self
        }

        fn name(&self, program: &str, title: Option<&str>) -> Option<String> {
            examine(&self.0.path().join(program), 0, title).map(|game| game.name)
        }
    }

    #[test]
    fn games_from_every_era_are_recognized_by_their_engine() {
        for (files, program, title, expected) in [
            (
                &[
                    "Hollow Knight/hollow_knight.exe",
                    "Hollow Knight/UnityPlayer.dll",
                ][..],
                "Hollow Knight/hollow_knight.exe",
                None,
                "Hollow Knight",
            ),
            (
                &[
                    "Oddity/Oddity.exe",
                    "Oddity/Oddity_Data/",
                    "Oddity/readme.txt",
                ],
                "Oddity/Oddity.exe",
                None,
                "Oddity",
            ),
            (
                &[
                    "Brand New Thing/Engine/x",
                    "Brand New Thing/Fab/Binaries/Win64/Fab-Win64-Shipping.exe",
                ],
                "Brand New Thing/Fab/Binaries/Win64/Fab-Win64-Shipping.exe",
                Some("Brand New Thing"),
                "Brand New Thing",
            ),
            (
                &["quake3/quake3.exe", "quake3/baseq3/pak0.pk3"],
                "quake3/quake3.exe",
                Some("Quake III Arena"),
                "Quake III Arena",
            ),
            (
                &["Homemade/play.exe", "Homemade/data.win"],
                "Homemade/play.exe",
                Some("My Very Own Adventure"),
                "My Very Own Adventure",
            ),
            (
                &["VN/thing.exe", "VN/renpy/", "VN/game/"],
                "VN/thing.exe",
                None,
                "VN",
            ),
            (
                &["Old One/bin/start.exe", "Old One/SMACKW32.DLL"],
                "Old One/bin/start.exe",
                None,
                "Old One",
            ),
        ] {
            let disk = Disk::new().with(files);
            let name = disk.name(program, title).unwrap_or_default();
            assert_eq!(
                music_reference::key(&name),
                music_reference::key(expected),
                "{program}"
            );
        }
    }

    #[test]
    fn a_folder_for_games_is_enough() {
        let disk = Disk::new().with(&["Games/Chess From 1998/chess98.exe"]);
        assert_eq!(
            disk.name("Games/Chess From 1998/chess98.exe", None),
            Some("Chess From 1998".into())
        );
        // A launcher kept in the same place is still a launcher.
        let disk = Disk::new().with(&["Games/Some Store/StoreLauncher.exe"]);
        assert_eq!(disk.name("Games/Some Store/StoreLauncher.exe", None), None);
    }

    #[test]
    fn ordinary_programs_are_not_games() {
        for (files, program) in [
            (
                &[
                    "Notes/Notes.exe",
                    "Notes/resources.pak",
                    "Notes/locales/en.pak",
                ][..],
                "Notes/Notes.exe",
            ),
            (
                &["Paint/paint.exe", "Paint/SDL2.dll", "Paint/brushes/"],
                "Paint/paint.exe",
            ),
            (&["OBS/obs64.exe", "OBS/steam_api64.dll"], "OBS/obs64.exe"),
            (
                &["Godot/Godot_v4.3-stable_win64.exe", "Godot/project.pck"],
                "Godot/Godot_v4.3-stable_win64.exe",
            ),
            (
                &[
                    "UE/Engine/Binaries/Win64/UnrealEditor.exe",
                    "UE/Engine/Content/a.upk",
                ],
                "UE/Engine/Binaries/Win64/UnrealEditor.exe",
            ),
            (&["Tool/tool.exe", "Tool/readme.txt"], "Tool/tool.exe"),
            (&["App/chrome.exe", "App/x.pak"], "App/chrome.exe"),
        ] {
            let disk = Disk::new().with(files);
            assert_eq!(disk.name(program, Some("Untitled")), None, "{program}");
        }
    }

    #[test]
    fn files_of_other_programs_in_the_downloads_folder_say_nothing() {
        let files = [
            "Downloads/viewer.exe",
            "Downloads/steam_api.dll",
            "Downloads/Jam.exe",
            "Downloads/Jam_Data/",
        ];
        let disk = Disk::new().with(&files);
        assert_eq!(disk.name("Downloads/viewer.exe", None), None);
        assert_eq!(
            disk.name("Downloads/Jam.exe", Some("Jam 2")),
            Some("Jam 2".into())
        );
    }

    #[test]
    fn weak_signs_need_a_known_name() {
        let files = [
            "thing/SDL2.dll",
            "thing/levels/",
            "thing/Celeste.exe",
            "thing/thing.exe",
        ];
        let disk = Disk::new().with(&files);
        assert_eq!(disk.name("thing/Celeste.exe", None), Some("Celeste".into()));
        assert_eq!(disk.name("thing/thing.exe", None), None);
    }

    #[test]
    #[ignore = "Needs BARDWIDTH_PROGRAMS with one installed program on each line"]
    fn show_installed_programs() {
        for program in std::env::var("BARDWIDTH_PROGRAMS").unwrap().lines() {
            let start = std::time::Instant::now();
            let game = examine(Path::new(program), 0, None).map(|game| game.name);
            println!("{program}: {game:?} in {:?}", start.elapsed());
        }
    }

    #[test]
    fn the_answer_arrives_later_and_is_kept() {
        let disk = Disk::new().with(&["New Game/new.exe", "New Game/UnityPlayer.dll"]);
        let program = disk.0.path().join("New Game/new.exe");
        let mut finder = Finder::default();
        let start = std::time::Instant::now();
        let name = loop {
            if let Some(game) = finder.find(&program, 0, Some("New Game, Again".into())) {
                break game.name.clone();
            }
            assert!(start.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(name, "New Game, Again");
        assert!(!finder.needs_title(&program) && finder.needs_title(disk.0.path()));
        assert!(finder.needs_title(Path::new("/usr/bin/perl5.38")));
        let again = finder.find(&program, 0, None);
        assert_eq!(
            again.map(|game| game.name.as_str()),
            Some("New Game, Again")
        );
        assert!(finder.pending.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn windows_list_and_its_own_games_are_read_without_errors() {
        // The list can be empty on a computer that never ran a game.
        let _ = crate::installed_games::windows_game_programs();
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let mine = examine(&system.join("winmine.exe"), 0, Some("Minesweeper"));
        assert!(mine.is_some_and(|game| game.name.to_lowercase().contains("mine")));
        assert_eq!(examine(&system.join("notepad.exe"), 0, None), None);
        assert_eq!(examine(&system.join("mspaint.exe"), 0, None), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn loaded_libraries_tell_a_game_from_other_linux_programs() {
        let maps = |names: &[&str]| {
            names
                .iter()
                .map(|name| format!("7f00-7f01 r-xp 00000000 08:01 1  /usr/lib/{name}\n"))
                .collect::<String>()
        };
        assert!(game_libraries(&maps(&[
            "libc.so.6",
            "libSDL2-2.0.so.0.3000.0"
        ])));
        assert!(game_libraries(&maps(&["libglut.so.3.12.0"])));
        assert!(game_libraries(&maps(&["libglfw.so.3", "libopenal.so.1"])));
        assert!(!game_libraries(&maps(&[
            "libopenal.so.1",
            "libGL.so.1",
            "libQt6Core.so.6"
        ])));
        assert!(!game_libraries(&maps(&["libnotSDL2.so"])));
        assert!(!uses_game_libraries(0) && !uses_game_libraries(std::process::id()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_application_menu_tells_which_linux_programs_are_games() {
        let entry = |categories: &str, exec: &str| {
            format!(
                "# comment\n[Desktop Entry]\nType=Application\nName=Falling Bricks\nName[de]=Steine\n\
                 Exec={exec}\nCategories={categories}\n[Desktop Action x]\nExec=other\n"
            )
        };
        let game = entry("Game;Simulation;", "/usr/lib/bricks/bricks --play %u");
        assert_eq!(
            menu_game(&game, "bricks", None).as_deref(),
            Some("Falling Bricks")
        );
        assert_eq!(menu_game(&game, "other", Some("Other")), None);
        assert_eq!(
            menu_game(&game, "engine", Some("falling bricks")).as_deref(),
            Some("Falling Bricks")
        );
        assert_eq!(menu_game(&entry("Office;", "bricks"), "bricks", None), None);
        assert_eq!(
            menu_game(&entry("Game;Emulator;", "bricks"), "bricks", None),
            None
        );
        let packaged = entry(
            "Game;",
            "/usr/bin/flatpak run --command=bricks org.example.Bricks",
        );
        assert_eq!(
            menu_game(&packaged, "bricks", None).as_deref(),
            Some("Falling Bricks")
        );
    }
}
