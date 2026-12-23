//! Bardwidth v0.16.0 | Read-only game discovery with per-launcher scan reports.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

const MAX_MANIFEST_BYTES: u64 = 512 * 1024;
const MAX_LIST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_STORE_ENTRIES: usize = 4_096;
const MAX_LIBRARIES: usize = 64;
const MAX_GAME_ENTRIES: usize = 8_192;
const MAX_SCAN_ENTRIES: usize = 200_000;
const MAX_DEPTH: usize = 6;
const MAX_EXECUTABLES: usize = 24;

#[path = "installed_launchers.rs"]
mod launchers;
#[path = "installed_scan_report.rs"]
mod report;
#[cfg(all(test, target_os = "linux"))]
pub use report::LauncherReport;
pub use report::{SavedGameStatus, ScanReport};

/// Shared hosts need an instance path or game title before they are a game target.
pub(crate) fn is_shared_runtime(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(lower.as_str(), "java" | "java.exe" | "javaw" | "javaw.exe")
}

pub(crate) fn is_helper(stem: &str) -> bool {
    helper_name(stem)
}

/// A folder shared by many programs says nothing about one of them.
pub(crate) fn is_broad_folder(path: &Path) -> bool {
    safe_install(path).is_none()
        || path.file_name().is_some_and(|name| {
            matches!(
                &*name.to_string_lossy().to_lowercase(),
                "apps"
                    | "applications"
                    | "desktop"
                    | "documents"
                    | "downloads"
                    | "home"
                    | "onedrive"
                    | "portable"
                    | "program files"
                    | "program files (x86)"
                    | "programs"
                    | "temp"
                    | "tmp"
                    | "users"
            )
        })
}

/// Programs that Windows itself lists as games for Game Mode and Game Bar.
#[cfg(windows)]
pub(crate) fn windows_game_programs() -> Vec<String> {
    launchers::windows_game_programs()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedGame {
    pub id: String,
    pub name: String,
    pub executables: Vec<String>,
    #[serde(default)]
    pub install_paths: Vec<PathBuf>,
}

#[derive(Default)]
struct Sources {
    steam: Vec<PathBuf>,
    epic: Vec<PathBuf>,
    legendary: Vec<PathBuf>,
    heroic: Vec<PathBuf>,
    gog: Vec<PathBuf>,
    launchers: launchers::Sources,
}

impl Sources {
    fn discover() -> Self {
        let mut sources = Self {
            launchers: launchers::Sources::discover(),
            ..Self::default()
        };
        if let Some(path) = absolute_env("LEGENDARY_CONFIG_PATH") {
            sources.legendary.push(path.join("installed.json"));
        }
        #[cfg(windows)]
        {
            if let Some(path) = steam_registry_path() {
                sources.steam.push(path);
            }
            for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(path) = absolute_env(variable) {
                    sources.steam.push(path.join("Steam"));
                    sources.gog.push(path.join("GOG Galaxy/Games"));
                    sources.gog.push(path.join("GOG.com"));
                }
            }
            if let Some(mut drive) = env::var_os("SystemDrive") {
                drive.push(r"\GOG Games");
                let folder = PathBuf::from(drive);
                if folder.is_absolute() {
                    sources.gog.push(folder);
                }
            }
            if let Some(path) = absolute_env("ProgramData") {
                sources
                    .epic
                    .push(path.join("Epic/EpicGamesLauncher/Data/Manifests"));
            }
            if let Some(path) = absolute_env("APPDATA") {
                sources.heroic.push(path.join("heroic"));
            }
            if let Some(path) = absolute_env("USERPROFILE") {
                sources
                    .legendary
                    .push(path.join(".config/legendary/installed.json"));
            }
            sources.gog.extend(gog_registry_paths());
        }
        #[cfg(target_os = "linux")]
        {
            if let Some(path) = absolute_env("XDG_DATA_HOME") {
                sources.steam.push(path.join("Steam"));
            }
            let home = absolute_env("HOME");
            let config = absolute_env("XDG_CONFIG_HOME")
                .or_else(|| home.as_ref().map(|path| path.join(".config")));
            if let Some(path) = config {
                sources.heroic.push(path.join("heroic"));
                sources
                    .legendary
                    .push(path.join("legendary/installed.json"));
            }
            if let Some(path) = home {
                for relative in [
                    ".local/share/Steam",
                    ".steam/root",
                    ".steam/steam",
                    ".var/app/com.valvesoftware.Steam/data/Steam",
                    "snap/steam/common/.local/share/Steam",
                ] {
                    sources.steam.push(path.join(relative));
                }
                let sandbox = path.join(".var/app/com.heroicgameslauncher.hgl/config");
                sources.heroic.push(sandbox.join("heroic"));
                sources
                    .legendary
                    .push(sandbox.join("legendary/installed.json"));
                sources.gog.push(path.join("GOG Games"));
                sources.gog.push(path.join("Games/gog"));
            }
        }
        sources
    }
}

/// Run on a background worker. Nothing is executed and no installation is changed.
/// Merge results with saved games because unavailable libraries can be omitted.
pub fn scan() -> Result<ScanReport, String> {
    Ok(scan_report(&Sources::discover()))
}

fn absolute_env(key: &str) -> Option<PathBuf> {
    let path = PathBuf::from(env::var_os(key)?);
    path.is_absolute().then_some(path)
}

fn bounded_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let metadata = fs::metadata(path).inspect_err(report::io_error).ok()?;
    report::record();
    if !metadata.is_file() {
        report::issue(report::Issue::Unrecognized);
        return None;
    }
    if metadata.len() > limit {
        report::issue(report::Issue::Limit);
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .inspect_err(report::io_error)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .inspect_err(report::io_error)
        .ok()?;
    if bytes.len() as u64 > limit {
        report::issue(report::Issue::Limit);
    }
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn json_file(path: &Path, limit: u64) -> Option<Value> {
    let bytes = bounded_file(path, limit)?;
    serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
        .inspect_err(|_| report::issue(report::Issue::Unrecognized))
        .ok()
}

fn text_file(path: &Path, limit: u64) -> Option<String> {
    String::from_utf8(bounded_file(path, limit)?)
        .inspect_err(|_| report::issue(report::Issue::Unrecognized))
        .ok()
}

fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn valid_name(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 240 && !value.chars().any(char::is_control)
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

fn safe_install(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || path.components().count() < 3 {
        return None;
    }
    let path = path.canonicalize().inspect_err(report::io_error).ok()?;
    if !path.is_dir() || path.components().count() < 3 {
        return None;
    }
    let key = comparable(&path);
    if [
        "HOME",
        "USERPROFILE",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "SystemRoot",
        "ProgramData",
        "APPDATA",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
    ]
    .iter()
    .filter_map(|key| absolute_env(key))
    .any(|broad| comparable(&broad) == key)
    {
        return None;
    }
    #[cfg(target_os = "linux")]
    if [
        "/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/proc", "/sys", "/dev",
    ]
    .iter()
    .any(|broad| key.starts_with(broad))
    {
        return None;
    }
    Some(path)
}

#[derive(Default)]
struct Scanner {
    games: BTreeMap<String, DetectedGame>,
    visited: BTreeMap<PathBuf, Vec<String>>,
    entries: usize,
    reports: BTreeMap<String, report::Audit>,
}

impl Scanner {
    fn add(&mut self, source: &str, key: &str, name: &str, install: &Path, hint: Option<&str>) {
        if !valid_name(name)
            || key.is_empty()
            || key.len() > 256
            || key.chars().any(char::is_control)
        {
            return;
        }
        let declared_install = install.to_path_buf();
        let Some(install) = safe_install(install) else {
            report::issue(report::Issue::UnavailableInstall);
            return;
        };
        let mut install_paths = vec![install.clone()];
        if comparable(&declared_install) != comparable(&install) {
            install_paths.push(declared_install);
        }
        let install_key = comparable(&install);
        let mut executables = if let Some(previous) = self.visited.get(&install_key) {
            previous.clone()
        } else {
            let found = executable_names(&install, &mut self.entries);
            self.visited.insert(install_key, found.clone());
            found
        };
        let preferred = if let Some(relative) = hint.and_then(relative_program)
            && let Ok(path) = install.join(relative).canonicalize()
            && path.starts_with(&install)
            && let Some(name) = executable_name(&path)
        {
            Some(name)
        } else {
            None
        };
        executables.sort();
        executables.dedup();
        if let Some(name) = preferred {
            executables.retain(|value| value != &name);
            executables.insert(0, name);
        }
        report::limit(executables.len(), MAX_EXECUTABLES);
        executables.truncate(MAX_EXECUTABLES);
        if executables.is_empty() {
            report::issue(report::Issue::Unrecognized);
            return;
        }
        self.record(source, key, name, install_paths, executables);
    }

    fn add_programs(
        &mut self,
        source: &str,
        key: &str,
        name: &str,
        install: &Path,
        programs: &[PathBuf],
    ) {
        if !valid_name(name)
            || key.is_empty()
            || key.len() > 256
            || key.chars().any(char::is_control)
        {
            return;
        }
        let Some(canonical) = safe_install(install) else {
            report::issue(report::Issue::UnavailableInstall);
            return;
        };
        let mut paths = vec![canonical.clone()];
        if comparable(&canonical) != comparable(install) {
            paths.push(install.to_path_buf());
        }
        let mut executables: Vec<_> = programs
            .iter()
            .filter_map(|path| executable_name(path))
            .collect();
        executables.sort();
        executables.dedup();
        report::limit(executables.len(), MAX_EXECUTABLES);
        executables.truncate(MAX_EXECUTABLES);
        if !executables.is_empty() {
            self.record(source, key, name, paths, executables);
        } else {
            report::issue(report::Issue::Unrecognized);
        }
    }

    fn record(
        &mut self,
        source: &str,
        key: &str,
        name: &str,
        install_paths: Vec<PathBuf>,
        executables: Vec<String>,
    ) {
        let id = format!("{source}:{key}");
        report::game(&id);
        if let Some(game) = self.games.get_mut(&id) {
            game.executables.extend(executables);
            game.executables.sort();
            game.executables.dedup();
            game.executables.truncate(MAX_EXECUTABLES);
            for install_path in install_paths {
                if !game
                    .install_paths
                    .iter()
                    .any(|path| comparable(path) == comparable(&install_path))
                {
                    game.install_paths.push(install_path);
                }
            }
            game.install_paths.sort();
        } else {
            self.games.insert(
                id.clone(),
                DetectedGame {
                    id,
                    name: name.trim().to_owned(),
                    executables,
                    install_paths,
                },
            );
        }
    }
}

fn run_source(
    scanner: &mut Scanner,
    id: &str,
    name: &str,
    paths: impl IntoIterator<Item = PathBuf>,
    operation: impl FnOnce(&mut Scanner),
) {
    let scope = report::Scope::new(id, name, paths);
    operation(scanner);
    let audit = scope.finish();
    match scanner.reports.entry(id.to_owned()) {
        std::collections::btree_map::Entry::Occupied(mut entry) => entry.get_mut().merge(audit),
        std::collections::btree_map::Entry::Vacant(entry) => {
            entry.insert(audit);
        }
    }
}

#[cfg(test)]
fn scan_sources(sources: &Sources) -> Vec<DetectedGame> {
    scan_report(sources).games
}

fn scan_report(sources: &Sources) -> ScanReport {
    let mut scan = Scanner::default();
    run_source(&mut scan, "steam", "Steam", sources.steam.clone(), |scan| {
        let mut libraries = BTreeSet::new();
        for root in &sources.steam {
            if let Ok(root) = root.canonicalize() {
                libraries.insert(root.clone());
                if let Some(text) =
                    text_file(&root.join("steamapps/libraryfolders.vdf"), MAX_LIST_BYTES)
                {
                    libraries.extend(steam_libraries(&text));
                }
            }
        }
        let mut canonical_libraries = BTreeSet::new();
        report::limit(libraries.len(), MAX_LIBRARIES);
        for library in libraries.into_iter().take(MAX_LIBRARIES) {
            report::location(&library);
            if let Ok(path) = library.canonicalize()
                && canonical_libraries.insert(comparable(&path))
            {
                scan_steam(&path, scan);
            }
        }
    });
    run_source(
        &mut scan,
        "epic",
        "Epic Games",
        sources.epic.clone(),
        |scan| {
            for manifests in &sources.epic {
                scan_epic(manifests, scan);
            }
        },
    );
    run_source(
        &mut scan,
        "legendary",
        "Legendary",
        sources.legendary.clone(),
        |scan| {
            for file in &sources.legendary {
                scan_legendary(file, scan);
            }
        },
    );
    run_source(
        &mut scan,
        "heroic",
        "Heroic",
        sources.heroic.clone(),
        |scan| {
            for config in &sources.heroic {
                scan_legendary(
                    &config.join("legendaryConfig/legendary/installed.json"),
                    scan,
                );
                scan_heroic_gog(&config.join("gog_store/installed.json"), scan);
            }
        },
    );
    run_source(&mut scan, "gog", "GOG", sources.gog.clone(), |scan| {
        for root in &sources.gog {
            if !root.is_absolute() {
                continue;
            }
            scan_gog_folder(root, scan);
            for entry in report::entries(root, MAX_STORE_ENTRIES) {
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    scan_gog_folder(&entry.path(), scan);
                }
            }
        }
    });
    launchers::scan(&sources.launchers, &mut scan);
    let mut games: Vec<_> = scan.games.into_values().collect();
    games.sort_by_cached_key(|game| (game.name.to_lowercase(), game.id.clone()));
    ScanReport {
        availability: Default::default(),
        games,
        launchers: scan
            .reports
            .into_values()
            .map(|audit| audit.report)
            .collect(),
    }
}

fn scan_steam(library: &Path, scanner: &mut Scanner) {
    let steamapps = library.join("steamapps");
    for entry in report::entries(&steamapps, MAX_STORE_ENTRIES) {
        let file = entry.file_name();
        let Some(id) = file
            .to_str()
            .and_then(|name| name.strip_prefix("appmanifest_")?.strip_suffix(".acf"))
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|id| steam_game(*id))
        else {
            continue;
        };
        let Some(text) = text_file(&entry.path(), MAX_MANIFEST_BYTES) else {
            continue;
        };
        let Some(properties) = parse_vdf(&text) else {
            report::issue(report::Issue::Unrecognized);
            continue;
        };
        let Some(app) = vdf_group(&properties, "AppState") else {
            report::issue(report::Issue::Unrecognized);
            continue;
        };
        if vdf_text(app, "appid").and_then(|value| value.parse::<u32>().ok()) != Some(id) {
            report::issue(report::Issue::Unrecognized);
            continue;
        }
        let (Some(name), Some(folder)) = (vdf_text(app, "name"), vdf_text(app, "installdir"))
        else {
            report::issue(report::Issue::Unrecognized);
            continue;
        };
        if !single_component(folder) || steam_tool_title(name) {
            continue;
        }
        scanner.add(
            "steam",
            &id.to_string(),
            name,
            &steamapps.join("common").join(folder),
            None,
        );
    }
}

fn steam_game(id: u32) -> bool {
    id != 0 && !crate::steam_catalog::is_known_non_game(id)
}

fn steam_tool_title(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("steam linux runtime")
        || name.starts_with("proton ")
        || name == "steamworks common redistributables"
        || name.ends_with(" dedicated server")
        || name.ends_with(" sdk")
        || name.ends_with(" development kit")
}

fn single_component(name: &str) -> bool {
    !name.contains(['/', '\\', ':'])
        && matches!(
            (
                Path::new(name).components().next(),
                Path::new(name).components().nth(1)
            ),
            (Some(Component::Normal(_)), None)
        )
}

fn scan_epic(directory: &Path, scanner: &mut Scanner) {
    for entry in report::entries(directory, MAX_STORE_ENTRIES) {
        if !entry
            .path()
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case("item"))
        {
            continue;
        }
        let Some(item) = json_file(&entry.path(), MAX_MANIFEST_BYTES) else {
            continue;
        };
        if launchers::epic_non_game(&item) {
            continue;
        }
        if let (Some(id), Some(name), Some(path)) = (
            string(&item, "AppName"),
            string(&item, "DisplayName"),
            string(&item, "InstallLocation"),
        ) {
            scanner.add(
                "epic",
                id,
                name,
                Path::new(path),
                string(&item, "LaunchExecutable"),
            );
        } else {
            report::issue(report::Issue::Unrecognized);
        }
    }
}

fn scan_legendary(file: &Path, scanner: &mut Scanner) {
    let Some(data) = json_file(file, MAX_LIST_BYTES) else {
        return;
    };
    let Some(items) = data.as_object() else {
        report::issue(report::Issue::Unrecognized);
        return;
    };
    report::limit(items.len(), MAX_STORE_ENTRIES);
    for (key, item) in items.iter().take(MAX_STORE_ENTRIES) {
        if flag(item, "is_dlc") {
            continue;
        }
        if let (Some(name), Some(path)) = (string(item, "title"), string(item, "install_path")) {
            scanner.add(
                "epic",
                string(item, "app_name").unwrap_or(key),
                name,
                Path::new(path),
                string(item, "executable"),
            );
        } else {
            report::issue(report::Issue::Unrecognized);
        }
    }
}

fn scan_heroic_gog(file: &Path, scanner: &mut Scanner) {
    let Some(data) = json_file(file, MAX_LIST_BYTES) else {
        return;
    };
    let Some(items) = data.get("installed").and_then(Value::as_array) else {
        report::issue(report::Issue::Unrecognized);
        return;
    };
    report::limit(items.len(), MAX_STORE_ENTRIES);
    for item in items.iter().take(MAX_STORE_ENTRIES) {
        if flag(item, "is_dlc") {
            continue;
        }
        let (Some(id), Some(path)) = (string(item, "appName"), string(item, "install_path")) else {
            report::issue(report::Issue::Unrecognized);
            continue;
        };
        if !numeric_id(id) {
            continue;
        }
        let install = Path::new(path);
        scan_gog_folder(install, scanner);
        let name = string(item, "title").or_else(|| install.file_name()?.to_str());
        if let Some(name) = name
            && !scanner.games.contains_key(&format!("gog:{id}"))
        {
            scanner.add("gog", id, name, install, string(item, "executable"));
        }
    }
}

fn numeric_id(value: &str) -> bool {
    value.bytes().all(|b| b.is_ascii_digit()) && value.parse::<u64>().is_ok_and(|id| id > 0)
}

fn scan_gog_folder(folder: &Path, scanner: &mut Scanner) {
    #[cfg(target_os = "linux")]
    let mut matched_manifest = false;
    for entry in report::entries(folder, 256) {
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|name| name.strip_prefix("goggame-")?.strip_suffix(".info"))
            .filter(|id| numeric_id(id))
        else {
            continue;
        };
        let Some(item) = json_file(&entry.path(), MAX_MANIFEST_BYTES) else {
            continue;
        };
        let numeric = |value: &Value| value.as_u64().or_else(|| value.as_str()?.parse().ok());
        let expected = id.parse::<u64>().ok();
        if item.get("gameId").and_then(numeric) != expected
            || item
                .get("rootGameId")
                .and_then(numeric)
                .is_some_and(|root| Some(root) != expected)
            || flag(&item, "isDlc")
        {
            continue;
        }
        let Some(name) = string(&item, "name") else {
            report::issue(report::Issue::Unrecognized);
            continue;
        };
        #[cfg(target_os = "linux")]
        {
            matched_manifest = true;
        }
        let hint = item
            .get("playTasks")
            .and_then(Value::as_array)
            .and_then(|tasks| {
                tasks.iter().find_map(|task| {
                    (string(task, "type") == Some("FileTask") && !flag(task, "isHidden"))
                        .then(|| string(task, "path"))
                        .flatten()
                })
            });
        scanner.add("gog", id, name, folder, hint);
    }
    #[cfg(target_os = "linux")]
    if !matched_manifest
        && let Some(start) = bounded_file(&folder.join("start.sh"), 64 * 1024)
        && start
            .windows(7)
            .any(|part| part.eq_ignore_ascii_case(b"gog.com"))
        && let Some(info) = text_file(&folder.join("gameinfo"), 4_096)
        && let Some(name) = info.lines().next()
    {
        let key = blake3::hash(folder.to_string_lossy().as_bytes()).to_hex();
        scanner.add("gog-local", key.as_str(), name, folder, None);
    }
}

fn relative_program(value: &str) -> Option<PathBuf> {
    let path = PathBuf::from(value.replace('\\', "/"));
    (path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
        && !value.contains(':')
        && !value.is_empty())
    .then_some(path)
}

fn helper_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    [
        "launcher",
        "unins",
        "uninstall",
        "crashreport",
        "crashhandler",
        "crashpad",
        "reportclient",
        "redist",
        "updater",
        "installer",
        "easyanticheat",
        "battleye",
        "cefsubprocess",
        "webhelper",
        "helper",
        "benchmark",
        "dedicatedserver",
        "unitycrash",
        "dxsetup",
        "vcredist",
        "dotnet",
    ]
    .iter()
    .any(|part| stem.contains(part))
        || matches!(
            stem,
            "steam"
                | "steamservice"
                | "galaxyclient"
                | "heroic"
                | "legendary"
                | "gogdl"
                | "python"
                | "python3"
                | "node"
                | "wine"
                | "wine64"
                | "wineserver"
                | "mono"
                | "ffmpeg"
                | "cmd"
                | "powershell"
                | "conhost"
                | "regedit"
                | "server"
                | "editor"
                | "dotnet"
                | "unityplayer"
                | "setup"
                | "repair"
                | "leagueclient"
                | "leagueclientux"
                | "leagueclientuxrender"
                | "riotclientservices"
                | "riotclientux"
                | "riotclientuxrender"
                | "battle.net"
                | "agent"
                | "eadesktop"
                | "eabackgroundservice"
                | "eaanticheat.gameservice"
                | "origin"
                | "ubisoftconnect"
                | "uplay"
                | "upc"
                | "amazongames"
        )
}

fn helper_directory(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with('.')
        || matches!(
            name.as_str(),
            "_commonredist"
                | "redist"
                | "redistributables"
                | "directx"
                | "vcredist"
                | "installers"
                | "support"
                | "tools"
                | "sdk"
                | "thirdparty"
                | "third_party"
                | "plugins"
                | "mods"
                | "modding"
                | "saves"
                | "screenshots"
                | "locales"
                | "node_modules"
                | "cef"
                | "webview"
                | "resources"
                | "data"
                | "easyanticheat"
                | "battleye"
                | "crashreporter"
                | "__installer"
        )
}

fn executable_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.to_lowercase();
    if helper_name(&name)
        || name.len() > 240
        || name.chars().any(char::is_control)
        || name.contains([',', ';', '<', '>', ':', '"', '|', '?', '*'])
    {
        return None;
    }
    let metadata = fs::metadata(path).inspect_err(report::io_error).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let windows_program = name.ends_with(".exe");
    #[cfg(target_os = "linux")]
    let native_program = {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(target_os = "linux"))]
    let native_program = false;
    if !windows_program && !native_program {
        return None;
    }
    let mut magic = [0_u8; 4];
    fs::File::open(path)
        .inspect_err(report::io_error)
        .ok()?
        .read_exact(&mut magic)
        .inspect_err(|error| {
            if error.kind() == std::io::ErrorKind::UnexpectedEof {
                report::issue(report::Issue::Unrecognized);
            } else {
                report::io_error(error);
            }
        })
        .ok()?;
    if windows_program && &magic[..2] == b"MZ" {
        return Some(name);
    }
    if native_program && magic == *b"\x7fELF" {
        return Some(name);
    }
    None
}

fn executable_names(install: &Path, scan_entries: &mut usize) -> Vec<String> {
    let mut queue = VecDeque::from([(install.to_path_buf(), 0_usize)]);
    let mut names = BTreeSet::new();
    let mut local_entries = 0;
    while let Some((folder, depth)) = queue.pop_front() {
        if local_entries >= MAX_GAME_ENTRIES || *scan_entries >= MAX_SCAN_ENTRIES {
            report::issue(report::Issue::Limit);
            break;
        }
        let remaining = (MAX_GAME_ENTRIES - local_entries).min(MAX_SCAN_ENTRIES - *scan_entries);
        for entry in report::entries(&folder, remaining) {
            if local_entries >= MAX_GAME_ENTRIES || *scan_entries >= MAX_SCAN_ENTRIES {
                report::issue(report::Issue::Limit);
                return names.into_iter().take(MAX_EXECUTABLES).collect();
            }
            local_entries += 1;
            *scan_entries += 1;
            let Ok(kind) = entry.file_type().inspect_err(report::io_error) else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if !helper_directory(&entry.file_name().to_string_lossy()) {
                    if depth < MAX_DEPTH {
                        queue.push_back((entry.path(), depth + 1));
                    } else {
                        report::issue(report::Issue::Limit);
                    }
                }
            } else if kind.is_file()
                && let Some(name) = executable_name(&entry.path())
            {
                names.insert(name);
            }
        }
    }
    report::limit(names.len(), MAX_EXECUTABLES);
    names.into_iter().take(MAX_EXECUTABLES).collect()
}

type VdfEntries = Vec<(String, VdfValue)>;

enum VdfValue {
    Text(String),
    Group(VdfEntries),
}

fn vdf_group<'a>(entries: &'a VdfEntries, name: &str) -> Option<&'a VdfEntries> {
    entries.iter().find_map(|(key, value)| match value {
        VdfValue::Group(group) if key.eq_ignore_ascii_case(name) => Some(group),
        _ => None,
    })
}

fn vdf_text<'a>(entries: &'a VdfEntries, name: &str) -> Option<&'a str> {
    entries.iter().find_map(|(key, value)| match value {
        VdfValue::Text(text) if key.eq_ignore_ascii_case(name) => Some(text.as_str()),
        _ => None,
    })
}

fn steam_libraries(text: &str) -> Vec<PathBuf> {
    let Some(entries) = parse_vdf(text) else {
        report::issue(report::Issue::Unrecognized);
        return Vec::new();
    };
    let Some(libraries) = vdf_group(&entries, "libraryfolders") else {
        report::issue(report::Issue::Unrecognized);
        return Vec::new();
    };
    report::limit(
        libraries
            .iter()
            .filter(|(key, _)| key.parse::<u32>().is_ok())
            .count(),
        MAX_LIBRARIES,
    );
    libraries
        .iter()
        .filter(|(key, _)| key.parse::<u32>().is_ok())
        .filter_map(|(_, item)| {
            let path = match item {
                VdfValue::Text(value) => value.as_str(),
                VdfValue::Group(values) => vdf_text(values, "path")?,
            };
            Path::new(path).is_absolute().then(|| PathBuf::from(path))
        })
        .take(MAX_LIBRARIES)
        .collect()
}

fn parse_vdf(text: &str) -> Option<VdfEntries> {
    VdfParser {
        rest: text
            .trim_start_matches('\u{feff}')
            .trim_end_matches('\0')
            .as_bytes(),
    }
    .entries(0)
}

struct VdfParser<'a> {
    rest: &'a [u8],
}

impl VdfParser<'_> {
    fn space(&mut self) {
        loop {
            let count = self
                .rest
                .iter()
                .take_while(|b| b.is_ascii_whitespace())
                .count();
            self.rest = &self.rest[count..];
            if !self.rest.starts_with(b"//") {
                break;
            }
            let end = self
                .rest
                .iter()
                .position(|&b| b == b'\n')
                .unwrap_or(self.rest.len());
            self.rest = &self.rest[end..];
        }
    }

    fn token(&mut self) -> Option<String> {
        if let Some(mut rest) = self.rest.strip_prefix(b"\"") {
            let mut bytes = Vec::new();
            while let Some((&byte, tail)) = rest.split_first() {
                rest = tail;
                match byte {
                    b'"' => {
                        self.rest = rest;
                        return String::from_utf8(bytes).ok();
                    }
                    b'\\' if matches!(rest.first(), Some(b'"' | b'\\')) => {
                        let (&escaped, tail) = rest.split_first()?;
                        bytes.push(escaped);
                        rest = tail;
                    }
                    _ => bytes.push(byte),
                }
            }
            return None;
        }
        let count = self
            .rest
            .iter()
            .take_while(|&&b| !b.is_ascii_whitespace() && !matches!(b, b'{' | b'}' | b'"'))
            .count();
        if count == 0 {
            return None;
        }
        let (token, rest) = self.rest.split_at(count);
        self.rest = rest;
        std::str::from_utf8(token).ok().map(str::to_owned)
    }

    fn entries(&mut self, depth: usize) -> Option<VdfEntries> {
        if depth > 24 {
            return None;
        }
        let mut entries = Vec::new();
        loop {
            self.space();
            match self.rest.first() {
                None => return (depth == 0).then_some(entries),
                Some(b'}') => {
                    self.rest = &self.rest[1..];
                    return (depth > 0).then_some(entries);
                }
                _ => {}
            }
            let key = self.token()?;
            self.space();
            let value = if let Some(rest) = self.rest.strip_prefix(b"{") {
                self.rest = rest;
                VdfValue::Group(self.entries(depth + 1)?)
            } else {
                VdfValue::Text(self.token()?)
            };
            entries.push((key, value));
        }
    }
}

#[cfg(windows)]
fn registry_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    key: &[u16],
    name: &[u16],
    view: u32,
) -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let mut buffer = vec![0_u16; 32_768];
    let mut bytes = (buffer.len() * size_of::<u16>()) as u32;
    // SAFETY: The registry strings are terminated and the output length matches its buffer.
    let result = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ | view,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if result != 0 {
        return None;
    }
    let value = buffer.get(..bytes as usize / size_of::<u16>())?;
    let end = value.iter().position(|&ch| ch == 0)?;
    let path = PathBuf::from(OsString::from_wide(&value[..end]));
    path.is_absolute().then_some(path)
}

#[cfg(windows)]
fn steam_registry_path() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_SUBKEY_WOW6432KEY,
    };
    let wide = |value: &str| value.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let key = wide(r"Software\Valve\Steam");
    registry_string(HKEY_CURRENT_USER, &key, &wide("SteamPath"), 0).or_else(|| {
        registry_string(
            HKEY_LOCAL_MACHINE,
            &key,
            &wide("InstallPath"),
            RRF_SUBKEY_WOW6432KEY,
        )
    })
}

#[cfg(windows)]
fn gog_registry_paths() -> Vec<PathBuf> {
    use std::ptr;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, RegCloseKey,
        RegEnumKeyExW, RegOpenKeyExW,
    };
    let wide = |value: &str| value.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let parent = wide(r"Software\GOG.com\Games");
    let mut paths = Vec::new();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut key = ptr::null_mut();
        // SAFETY: The parent string is terminated and the output handle points to valid memory.
        let opened = unsafe {
            RegOpenKeyExW(
                root,
                parent.as_ptr(),
                0,
                KEY_READ | KEY_WOW64_32KEY,
                &mut key,
            )
        };
        if opened != 0 {
            continue;
        }
        for index in 0..MAX_STORE_ENTRIES as u32 {
            let mut child = [0_u16; 256];
            let mut length = child.len() as u32;
            // SAFETY: The key is open and the writable name buffer matches its declared length.
            let result = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    child.as_mut_ptr(),
                    &mut length,
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            if result != 0 {
                break;
            }
            let Some(name) = child.get(..length as usize) else {
                continue;
            };
            let name: Vec<_> = name.iter().copied().chain(Some(0)).collect();
            if let Some(path) = registry_string(key, &name, &wide("path"), 0) {
                paths.push(path);
            }
        }
        // SAFETY: This handle was created by RegOpenKeyExW and is closed exactly once.
        unsafe { RegCloseKey(key) };
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"MZ\0\0game fixture").unwrap();
    }

    fn steam_game_fixture(root: &Path, id: u32, name: &str, directory: &str) -> PathBuf {
        let apps = root.join("steamapps");
        fs::create_dir_all(&apps).unwrap();
        fs::write(
            apps.join(format!("appmanifest_{id}.acf")),
            format!(
                r#""AppState" {{ "appid" "{id}" "name" "{name}" "installdir" "{directory}" }}"#
            ),
        )
        .unwrap();
        let folder = apps.join("common").join(directory);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn scans_external_steam_libraries_and_ignores_helpers_tools_and_missing_programs() {
        let dir = tempfile::tempdir().unwrap();
        let steam = dir.path().join("Steam");
        let external = dir.path().join("Other Library");
        let game = steam_game_fixture(&steam, 440, "Team Fortress 2", "Team Fortress 2");
        program(&game.join("tf.exe"));
        program(&game.join("bin/CrashReportClient.exe"));
        program(&game.join("_CommonRedist/DirectX/DXSETUP.exe"));
        program(&game.join("tools/mapeditor.exe"));
        let second = steam_game_fixture(&external, 570, "Dota 2", "dota 2 beta");
        program(&second.join("game/bin/win64/dota2.exe"));
        let tool = steam_game_fixture(&steam, 431_960, "Wallpaper Engine", "wallpaper_engine");
        program(&tool.join("wallpaper.exe"));
        steam_game_fixture(&steam, 222, "Not Downloaded", "empty");
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!(
                r#""libraryfolders" {{ "0" {{ "path" "{}" }} "1" {{ "path" "{}" }} }}"#,
                steam.to_string_lossy().replace('\\', "\\\\"),
                external.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        let games = scan_sources(&Sources {
            steam: vec![steam.clone(), steam],
            ..Default::default()
        });
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].id, "steam:570");
        assert_eq!(games[0].executables, ["dota2.exe"]);
        assert_eq!(games[1].executables, ["tf.exe"]);
        assert_eq!(games[0].install_paths, [second.canonicalize().unwrap()]);
        assert_eq!(games[1].install_paths, [game.canonicalize().unwrap()]);
    }

    #[test]
    fn epic_legendary_and_gog_share_stable_store_ids_and_skip_dlc() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("EpicGame");
        program(&game.join("Binaries/Win64/Adventure-Win64-Shipping.exe"));
        let manifests = dir.path().join("Manifests");
        fs::create_dir_all(&manifests).unwrap();
        fs::write(
            manifests.join("game.item"),
            serde_json::to_vec(&serde_json::json!({
                "AppName": "adventure", "DisplayName": "Adventure", "InstallLocation": game,
                "LaunchExecutable": "Binaries\\Win64\\Adventure-Win64-Shipping.exe"
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(manifests.join("dlc.item"), serde_json::to_vec(&serde_json::json!({
            "AppName": "dlc", "MainGameAppName": "adventure", "DisplayName": "Adventure DLC",
            "InstallLocation": game, "LaunchExecutable": "Binaries/Win64/Adventure-Win64-Shipping.exe"
        })).unwrap()).unwrap();
        let legendary = dir.path().join("installed.json");
        fs::write(
            &legendary,
            serde_json::to_vec(&serde_json::json!({"adventure": {
                "app_name": "adventure", "title": "Adventure", "install_path": game,
                "executable": "Binaries/Win64/Adventure-Win64-Shipping.exe"
            }}))
            .unwrap(),
        )
        .unwrap();
        let gog = dir.path().join("GOG Games");
        let gog_game = gog.join("A GOG Game");
        program(&gog_game.join("goggame.exe"));
        fs::write(
            gog_game.join("goggame-1234.info"),
            serde_json::to_vec(&serde_json::json!({
                "gameId": "1234", "rootGameId": "1234", "name": "A GOG Game",
                "playTasks": [{"type": "FileTask", "path": "goggame.exe"}]
            }))
            .unwrap(),
        )
        .unwrap();
        #[cfg(target_os = "linux")]
        {
            fs::write(gog_game.join("start.sh"), "# GOG.com launcher\n").unwrap();
            fs::write(gog_game.join("gameinfo"), "A GOG Game\n").unwrap();
        }
        let heroic = dir.path().join("heroic");
        fs::create_dir_all(heroic.join("gog_store")).unwrap();
        fs::write(
            heroic.join("gog_store/installed.json"),
            serde_json::to_vec(&serde_json::json!({
                "installed": [{"appName": "1234", "install_path": gog_game}]
            }))
            .unwrap(),
        )
        .unwrap();
        let sources = Sources {
            epic: vec![manifests],
            legendary: vec![legendary],
            heroic: vec![heroic],
            gog: vec![gog],
            ..Default::default()
        };
        let games = scan_sources(&sources);
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].id, "gog:1234");
        assert_eq!(games[1].id, "epic:adventure");
        assert_eq!(games[1].executables, ["adventure-win64-shipping.exe"]);
        let roots: BTreeSet<_> = games[1]
            .install_paths
            .iter()
            .map(|path| path.canonicalize().unwrap())
            .collect();
        assert_eq!(roots, BTreeSet::from([game.canonicalize().unwrap()]));
        assert_eq!(scan_sources(&sources), games);
    }

    #[test]
    fn rejects_escape_paths_and_bogus_manifests() {
        let dir = tempfile::tempdir().unwrap();
        let steam = dir.path().join("Steam");
        let game = steam_game_fixture(&steam, 999, "Bad Game", "../outside");
        program(&game.join("bad.exe"));
        let malformed = steam.join("steamapps/appmanifest_111.acf");
        fs::write(
            malformed,
            r#"AppState { appid 222 name "Wrong ID" installdir "wrong" }"#,
        )
        .unwrap();
        assert!(
            scan_sources(&Sources {
                steam: vec![steam],
                ..Default::default()
            })
            .is_empty()
        );
        assert!(relative_program("../outside.exe").is_none());
        assert!(relative_program("C:\\other\\game.exe").is_none());
        assert!(relative_program("/bin/game").is_none());
        assert_eq!(
            relative_program("bin\\game.exe"),
            Some(PathBuf::from("bin/game.exe"))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn includes_native_executables_without_following_symlinks() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("Game");
        fs::create_dir_all(&game).unwrap();
        let binary = game.join("game.x86_64");
        fs::write(&binary, b"\x7fELFgame fixture").unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(game.join("not-runnable"), b"\x7fELFgame fixture").unwrap();
        let elsewhere = dir.path().join("Elsewhere");
        program(&elsewhere.join("unrelated.exe"));
        symlink(&elsewhere, game.join("linked-folder")).unwrap();
        symlink(elsewhere.join("unrelated.exe"), game.join("linked.exe")).unwrap();
        let mut count = 0;
        assert_eq!(executable_names(&game, &mut count), ["game.x86_64"]);
    }

    #[test]
    fn scan_budget_stops_additional_directory_reads() {
        let dir = tempfile::tempdir().unwrap();
        program(&dir.path().join("game.exe"));
        let mut budget = MAX_SCAN_ENTRIES;
        assert!(executable_names(dir.path(), &mut budget).is_empty());
        assert_eq!(budget, MAX_SCAN_ENTRIES);
    }

    #[test]
    fn game_titles_are_not_mistaken_for_crash_handlers() {
        let dir = tempfile::tempdir().unwrap();
        program(&dir.path().join("CrashBandicoot.exe"));
        program(&dir.path().join("CrashReportClient.exe"));
        program(&dir.path().join("crashpad_handler.exe"));
        let mut count = 0;
        assert_eq!(
            executable_names(dir.path(), &mut count),
            ["crashbandicoot.exe"]
        );
    }

    #[test]
    fn stable_game_identity_keeps_distinct_install_roots_and_reads_older_saved_rows() {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("first-install");
        let second = directory.path().join("second-install");
        program(&first.join("game.exe"));
        program(&second.join("game.exe"));
        let mut scanner = Scanner::default();
        scanner.add("steam", "111", "Game", &first, None);
        scanner.add("steam", "111", "Game", &second, None);
        let game = scanner.games.get("steam:111").unwrap();
        assert_eq!(scanner.games.len(), 1);
        assert_eq!(game.executables, ["game.exe"]);
        let roots: BTreeSet<_> = game
            .install_paths
            .iter()
            .map(|path| path.canonicalize().unwrap())
            .collect();
        assert_eq!(
            roots,
            BTreeSet::from([
                first.canonicalize().unwrap(),
                second.canonicalize().unwrap()
            ])
        );
        let older: DetectedGame = serde_json::from_value(serde_json::json!({
            "id": "steam:111", "name": "Game", "executables": ["game.exe"]
        }))
        .unwrap();
        assert!(older.install_paths.is_empty());
    }
}
