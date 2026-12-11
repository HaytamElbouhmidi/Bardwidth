//! Bardwidth 0.11.0 | Installed game identification from local store manifests.

use std::{
    collections::HashMap,
    env, fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

const CACHE_LIMIT: usize = 64;
const CACHE_AGE: Duration = Duration::from_secs(300);
const MAX_MANIFEST_SIZE: u64 = 512 * 1024;
const MAX_LIST_SIZE: u64 = 4 * 1024 * 1024;
const MAX_EPIC_ENTRIES: usize = 2048;
const MAX_GOG_ENTRIES: usize = 256;
const MAX_ANCESTORS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreSource {
    Epic,
    Gog,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InstalledGame {
    pub(crate) title: String,
    pub(crate) source: StoreSource,
}

struct Cached {
    game: Option<InstalledGame>,
    expires: Instant,
}

#[derive(Default)]
pub(crate) struct StoreLookup {
    games: HashMap<PathBuf, Cached>,
    scan: Option<(PathBuf, Receiver<Option<InstalledGame>>)>,
}

impl StoreLookup {
    /// Reuse hits and misses and keep at most one filesystem lookup in flight.
    pub(crate) fn lookup(&mut self, executable: Option<&Path>) -> Option<&InstalledGame> {
        let now = Instant::now();
        if let Some((path, receiver)) = &self.scan {
            let result = match receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(None),
            };
            if let Some(game) = result {
                if self.games.len() >= CACHE_LIMIT {
                    self.games.clear();
                }
                self.games.insert(
                    path.clone(),
                    Cached {
                        game,
                        expires: now + CACHE_AGE,
                    },
                );
                self.scan = None;
            }
        }

        let path = executable.filter(|path| path.is_absolute() && !store_tool(path))?;
        if self.scan.is_none() && self.games.get(path).is_none_or(|item| item.expires <= now) {
            let (sender, receiver) = mpsc::channel();
            let requested = path.to_path_buf();
            if thread::Builder::new()
                .name("bardwidth-installed-games".into())
                .spawn(move || {
                    let _ = sender.send(find_game(&requested, &Sources::discover()));
                })
                .is_ok()
            {
                self.scan = Some((path.to_path_buf(), receiver));
            } else {
                self.games.entry(path.to_path_buf()).or_insert(Cached {
                    game: None,
                    expires: now + CACHE_AGE,
                });
            }
        }
        self.games.get(path)?.game.as_ref()
    }
}

#[derive(Default)]
struct Sources {
    epic: Vec<PathBuf>,
    legendary: Vec<PathBuf>,
    heroic: Vec<PathBuf>,
}

impl Sources {
    fn discover() -> Self {
        let mut result = Self::default();
        if let Some(config) = absolute_env("LEGENDARY_CONFIG_PATH") {
            result.legendary.push(config.join("installed.json"));
        }
        #[cfg(windows)]
        {
            if let Some(data) = absolute_env("ProgramData") {
                result
                    .epic
                    .push(data.join("Epic/EpicGamesLauncher/Data/Manifests"));
            }
            if let Some(config) = absolute_env("APPDATA") {
                result.heroic.push(config.join("heroic"));
            }
            if let Some(home) = absolute_env("USERPROFILE") {
                result
                    .legendary
                    .push(home.join(".config/legendary/installed.json"));
            }
        }
        #[cfg(target_os = "linux")]
        {
            let home = absolute_env("HOME");
            let config = absolute_env("XDG_CONFIG_HOME")
                .or_else(|| home.as_ref().map(|home| home.join(".config")));
            if let Some(config) = config {
                result.heroic.push(config.join("heroic"));
                result
                    .legendary
                    .push(config.join("legendary/installed.json"));
            }
            if let Some(home) = home {
                let sandbox = home.join(".var/app/com.heroicgameslauncher.hgl/config");
                result.heroic.push(sandbox.join("heroic"));
                result
                    .legendary
                    .push(sandbox.join("legendary/installed.json"));
            }
        }
        result
    }
}

fn absolute_env(key: &str) -> Option<PathBuf> {
    let value = PathBuf::from(env::var_os(key)?);
    value.is_absolute().then_some(value)
}

fn comparable(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let lower = path.to_string_lossy().replace('/', "\\").to_lowercase();
        if let Some(unc) = lower.strip_prefix(r"\\?\unc\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        PathBuf::from(lower.strip_prefix(r"\\?\").unwrap_or(&lower))
    }
    #[cfg(not(windows))]
    path.to_path_buf()
}

fn store_tool(path: &Path) -> bool {
    path.file_stem().is_some_and(|name| {
        let name = name.to_string_lossy();
        let name = name.to_ascii_lowercase();
        matches!(
            name.as_str(),
            "epicgameslauncher"
                | "epicwebhelper"
                | "galaxyclient"
                | "galaxyclient service"
                | "galaxyclientservice"
                | "gog galaxy"
                | "heroic"
                | "heroicgameslauncher"
                | "legendary"
                | "gogdl"
        ) || name.starts_with("unins00")
    })
}

fn bounded_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    let mut contents = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut contents)
        .ok()?;
    (contents.len() as u64 <= limit).then_some(contents)
}

fn json_file(path: &Path, limit: u64) -> Option<Value> {
    let contents = bounded_file(path, limit)?;
    serde_json::from_slice(
        contents
            .strip_prefix(&[0xef, 0xbb, 0xbf])
            .unwrap_or(&contents),
    )
    .ok()
}

fn field<'a>(item: &'a Value, name: &str) -> Option<&'a str> {
    let value = item.get(name)?.as_str()?.trim();
    (!value.is_empty()).then_some(value)
}

fn flag(item: &Value, name: &str) -> bool {
    item.get(name).and_then(Value::as_bool).unwrap_or(false)
}

fn title(name: &str, source: StoreSource) -> Option<InstalledGame> {
    let name = name.trim();
    (!name.is_empty() && name.len() <= 240 && !name.chars().any(char::is_control)).then(|| {
        InstalledGame {
            title: name.to_owned(),
            source,
        }
    })
}

struct Match {
    depth: usize,
    game: Option<InstalledGame>,
}

#[derive(Default)]
struct Matches(Option<Match>);

impl Matches {
    fn consider(&mut self, game: InstalledGame, install: &Path) {
        let depth = install.components().count();
        match &mut self.0 {
            Some(best) if best.depth > depth => {}
            Some(best) if best.depth == depth => {
                if best.game.as_ref() != Some(&game) {
                    best.game = None;
                }
            }
            _ => {
                self.0 = Some(Match {
                    depth,
                    game: Some(game),
                })
            }
        }
    }

    fn take(self) -> Option<InstalledGame> {
        self.0?.game
    }
}

struct FocusPath {
    raw: PathBuf,
    resolved: Option<PathBuf>,
}

impl FocusPath {
    fn new(path: &Path) -> Self {
        Self {
            raw: comparable(path),
            resolved: path.canonicalize().ok().map(|path| comparable(&path)),
        }
    }

    fn matches(&self, folder: &Path) -> bool {
        if !folder.is_absolute()
            || folder.parent().is_none()
            || folder
                .components()
                .any(|part| matches!(part, Component::ParentDir))
        {
            return false;
        }
        let key = comparable(folder);
        self.raw.starts_with(&key)
            || self
                .resolved
                .as_ref()
                .is_some_and(|path| path.starts_with(&key))
            || self.resolved.as_ref().is_some_and(|path| {
                folder
                    .canonicalize()
                    .is_ok_and(|folder| path.starts_with(comparable(&folder)))
            })
    }
}

fn find_game(executable: &Path, sources: &Sources) -> Option<InstalledGame> {
    let path = FocusPath::new(executable);
    let mut matches = Matches::default();
    for folder in &sources.epic {
        let Ok(data) = folder.read_dir() else {
            continue;
        };
        for manifest in data.take(MAX_EPIC_ENTRIES).flatten() {
            let manifest = manifest.path();
            if !manifest
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
            {
                continue;
            }
            let Some(item) = json_file(&manifest, MAX_MANIFEST_SIZE) else {
                continue;
            };
            if flag(&item, "bIsIncompleteInstall")
                || field(&item, "MainGameAppName")
                    .is_some_and(|main| Some(main) != field(&item, "AppName"))
                || field(&item, "LaunchExecutable").is_none()
            {
                continue;
            }
            if let Some(folder) = field(&item, "InstallLocation").map(Path::new)
                && path.matches(folder)
                && let Some(game) =
                    field(&item, "DisplayName").and_then(|name| title(name, StoreSource::Epic))
            {
                matches.consider(game, folder);
            }
        }
    }
    for file in &sources.legendary {
        legendary(file, &path, &mut matches);
    }
    for config in &sources.heroic {
        legendary(
            &config.join("legendaryConfig/legendary/installed.json"),
            &path,
            &mut matches,
        );
        heroic_gog(
            &config.join("gog_store/installed.json"),
            &path,
            &mut matches,
        );
    }
    if let Some((game, folder)) = gog_ancestor(executable) {
        matches.consider(game, folder);
    }
    matches.take()
}

fn legendary(file: &Path, path: &FocusPath, matches: &mut Matches) {
    if let Some(data) = json_file(file, MAX_LIST_SIZE)
        && let Some(entries) = data.as_object()
    {
        for item in entries.values() {
            if !flag(item, "is_dlc")
                && let Some(folder) = field(item, "install_path").map(Path::new)
                && path.matches(folder)
                && let Some(game) =
                    field(item, "title").and_then(|name| title(name, StoreSource::Epic))
            {
                matches.consider(game, folder);
            }
        }
    }
}

fn heroic_gog(file: &Path, path: &FocusPath, matches: &mut Matches) {
    let Some(data) = json_file(file, MAX_LIST_SIZE) else {
        return;
    };
    let Some(entries) = data.get("installed").and_then(Value::as_array) else {
        return;
    };
    for item in entries {
        if flag(item, "is_dlc") {
            continue;
        }
        let Some(folder) = field(item, "install_path").map(Path::new) else {
            continue;
        };
        if !path.matches(folder) {
            continue;
        }
        let Some(id) = field(item, "appName").filter(|name| gog_id(name)) else {
            continue;
        };
        let manifest = folder.join(format!("goggame-{id}.info"));
        let found = gog_from_manifest(&manifest, id)
            .or_else(|| gog_from_directory(folder))
            .or_else(|| field(item, "title").and_then(|name| title(name, StoreSource::Gog)))
            .or_else(|| {
                folder
                    .file_name()?
                    .to_str()
                    .and_then(|name| title(name, StoreSource::Gog))
            });
        if let Some(game) = found {
            matches.consider(game, folder);
        }
    }
}

fn gog_id(value: &str) -> bool {
    value.parse::<u64>().is_ok_and(|id| id > 0) && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn gog_from_manifest(manifest: &Path, id: &str) -> Option<InstalledGame> {
    let item = json_file(manifest, MAX_MANIFEST_SIZE)?;
    let declared = item.get("gameId")?;
    let expected = id.parse::<u64>().ok()?;
    let numeric = |value: &Value| value.as_u64().or_else(|| value.as_str()?.parse().ok());
    if numeric(declared) != Some(expected)
        || item
            .get("rootGameId")
            .and_then(numeric)
            .is_some_and(|root| root != expected)
        || flag(&item, "isDlc")
    {
        return None;
    }
    title(field(&item, "name")?, StoreSource::Gog)
}

fn gog_ancestor(executable: &Path) -> Option<(InstalledGame, &Path)> {
    let base = if executable.is_dir() {
        executable
    } else {
        executable.parent()?
    };
    for folder in base.ancestors().take(MAX_ANCESTORS) {
        if folder.parent().and_then(Path::parent).is_none() || broad_system_directory(folder) {
            break;
        }
        if let Some(game) = gog_from_directory(folder) {
            return Some((game, folder));
        }
    }
    None
}

fn broad_system_directory(path: &Path) -> bool {
    let normalized = comparable(path);
    #[cfg(target_os = "linux")]
    if [
        "/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/proc", "/sys", "/dev",
    ]
    .iter()
    .any(|folder| normalized.starts_with(folder))
    {
        return true;
    }
    [
        "HOME",
        "USERPROFILE",
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "APPDATA",
        "XDG_CONFIG_HOME",
    ]
    .iter()
    .any(|key| absolute_env(key).is_some_and(|folder| comparable(&folder) == normalized))
}

fn gog_from_directory(folder: &Path) -> Option<InstalledGame> {
    #[cfg(target_os = "linux")]
    if let Some(contents) = bounded_file(&folder.join("start.sh"), 64 * 1024)
        && contents
            .windows(7)
            .any(|part| part.eq_ignore_ascii_case(b"gog.com"))
        && let Some(info) = bounded_file(&folder.join("gameinfo"), 4096)
        && let Some(name) = std::str::from_utf8(&info)
            .ok()
            .and_then(|text| text.lines().next())
        && let Some(game) = title(name, StoreSource::Gog)
    {
        return Some(game);
    }

    let mut found = None;
    for entry in folder.read_dir().ok()?.take(MAX_GOG_ENTRIES).flatten() {
        let filename = entry.file_name();
        let Some(id) = filename
            .to_str()
            .and_then(|filename| filename.strip_prefix("goggame-")?.strip_suffix(".info"))
            .filter(|id| gog_id(id))
        else {
            continue;
        };
        if let Some(game) = gog_from_manifest(&entry.path(), id) {
            if found.as_ref().is_some_and(|previous| previous != &game) {
                return None;
            }
            found = Some(game);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write(path: &Path, data: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    fn item(path: &Path, data: Value) {
        write(path, &serde_json::to_vec(&data).unwrap());
    }

    #[test]
    fn epic_requires_installed_manifest_and_component_ancestry() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("library/Racing");
        let launcher = temp.path().join("manifests");
        let executable = folder.join("Game/Binaries/Win64/Play.exe");
        write(&executable, b"");
        item(
            &launcher.join("download.item"),
            json!({
                "DisplayName": "Unfinished",
                "InstallLocation": folder,
                "LaunchExecutable": "Launch.exe",
                "bIsIncompleteInstall": true
            }),
        );
        item(
            &launcher.join("dlc.item"),
            json!({
                "DisplayName": "Extra Track",
                "AppName": "extra",
                "MainGameAppName": "base",
                "InstallLocation": folder,
                "LaunchExecutable": "Launch.exe"
            }),
        );
        let sources = Sources {
            epic: vec![launcher.clone()],
            ..Sources::default()
        };
        assert_eq!(find_game(&executable, &sources), None);
        item(
            &launcher.join("game.item"),
            json!({
                "DisplayName": "Night Racing",
                "AppName": "base",
                "MainGameAppName": "",
                "InstallLocation": folder,
                "LaunchExecutable": "Launch.exe"
            }),
        );
        assert_eq!(
            find_game(&executable, &sources),
            title("Night Racing", StoreSource::Epic)
        );
        let sibling = temp.path().join("library/RacingTools/Play.exe");
        write(&sibling, b"");
        assert_eq!(find_game(&sibling, &sources), None);
        let helper = folder.join("EpicWebHelper.exe");
        write(&helper, b"");
        assert!(store_tool(&helper));
    }

    #[test]
    fn gog_detects_offline_nested_executable_and_ignores_dlc() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("library/space");
        let executable = folder.join("Game/bin/play.exe");
        write(&executable, b"");
        item(
            &folder.join("goggame-42.info"),
            json!({
                "gameId": "42", "rootGameId": "42", "name": "Space Voyage"
            }),
        );
        item(
            &folder.join("goggame-53.info"),
            json!({
                "gameId": "53", "rootGameId": "42", "name": "Soundtrack"
            }),
        );
        assert_eq!(
            find_game(&executable, &Sources::default()),
            title("Space Voyage", StoreSource::Gog)
        );
    }

    #[test]
    fn heroic_loads_gog_and_epic_titles_without_launching_either_store() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join("heroic");
        let gog = temp.path().join("games/Forest Walk");
        let epic = temp.path().join("games/Arena");
        write(&gog.join("game"), b"");
        write(&epic.join("game"), b"");
        item(
            &config.join("legendaryConfig/legendary/installed.json"),
            json!({
                "a": { "title": "Arena Quest", "install_path": epic, "is_dlc": false },
                "b": { "title": "Pack", "install_path": epic, "is_dlc": true }
            }),
        );
        item(
            &config.join("gog_store/installed.json"),
            json!({
                "installed": [{ "appName": "71", "install_path": gog, "is_dlc": false }]
            }),
        );
        let sources = Sources {
            heroic: vec![config],
            ..Sources::default()
        };
        assert_eq!(
            find_game(&epic.join("game"), &sources),
            title("Arena Quest", StoreSource::Epic)
        );
        // Wine may expose the working directory when native process metadata lacks the game path.
        assert_eq!(
            find_game(&gog, &sources),
            title("Forest Walk", StoreSource::Gog)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn native_gog_requires_the_installer_marker() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("library/older-platformer");
        let executable = folder.join("game/bin/play");
        write(&executable, b"");
        write(&folder.join("gameinfo"), b"Older Platformer\n1.0\n");
        assert_eq!(find_game(&executable, &Sources::default()), None);
        write(&folder.join("start.sh"), b"#!/bin/bash\n# GOG.com\n");
        assert_eq!(
            find_game(&executable, &Sources::default()),
            title("Older Platformer", StoreSource::Gog)
        );
    }

    #[test]
    fn focus_change_discards_old_lookup_results_for_the_new_process() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("previous.exe");
        let new = temp.path().join("active.exe");
        let mut lookup = StoreLookup::default();
        let (send, receive) = mpsc::channel();
        send.send(title("Previous Game", StoreSource::Gog)).unwrap();
        lookup.scan = Some((old.clone(), receive));
        lookup.games.insert(
            new.clone(),
            Cached {
                game: None,
                expires: Instant::now() + CACHE_AGE,
            },
        );
        assert!(lookup.lookup(Some(&new)).is_none());
        assert_eq!(
            lookup.lookup(Some(&old)),
            title("Previous Game", StoreSource::Gog).as_ref()
        );
    }
}
