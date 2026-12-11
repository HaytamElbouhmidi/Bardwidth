//! Bardwidth 0.12.0 | Local Steam game and tag identification.

use crate::steam_appinfo;
#[cfg(any(windows, target_os = "linux"))]
use std::env;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const REFRESH_INTERVAL: Duration = Duration::from_secs(300);
const MAX_LIBRARIES: usize = 64;
const MAX_DIRECTORY_ENTRIES: usize = 16_384;
const MAX_LIBRARY_FILE: usize = 4 * 1024 * 1024;
const MAX_MANIFEST_FILE: usize = 512 * 1024;
const MAX_VDF_DEPTH: usize = 24;
const MAX_TAG_CACHE: usize = 128;

type AppId = u32;

#[derive(Default)]
struct Index {
    directories: HashMap<PathBuf, Option<AppId>>,
    titles: HashMap<String, Option<AppId>>,
    appinfo: Vec<PathBuf>,
}

enum Update {
    Libraries(Index),
    Tags(AppId, Vec<u32>),
}

#[derive(Default)]
pub(crate) struct SteamLibrary {
    index: Index,
    tags: HashMap<AppId, Vec<u32>>,
    worker: Option<Receiver<Update>>,
    next_refresh: Option<Instant>,
}

impl SteamLibrary {
    /// Apply completed work and start a background scan when it is due.
    pub(crate) fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok(update) => {
                    self.worker = None;
                    match update {
                        Update::Libraries(index) => {
                            if index.appinfo != self.index.appinfo {
                                self.tags.clear();
                            } else {
                                // Steam can populate previously absent tags after the app starts.
                                self.tags.retain(|_, tags| !tags.is_empty());
                            }
                            self.index = index;
                        }
                        Update::Tags(id, tags) => {
                            if self.tags.len() >= MAX_TAG_CACHE {
                                self.tags.clear();
                            }
                            self.tags.insert(id, tags);
                        }
                    }
                    changed = true;
                }
                Err(TryRecvError::Disconnected) => self.worker = None,
                Err(TryRecvError::Empty) => return false,
            }
        }
        let now = Instant::now();
        if self.next_refresh.is_none_or(|next| now >= next) {
            self.next_refresh = Some(now + REFRESH_INTERVAL);
            self.worker = run(|| Update::Libraries(Index::scan(&steam_roots())));
        }
        changed
    }

    /// Title matching is optional and only appropriate for a game candidate.
    pub(crate) fn app_id(
        &self,
        executable: Option<&Path>,
        launch_directory: Option<&Path>,
        trusted_app_id: Option<AppId>,
        exact_title: Option<&str>,
    ) -> Option<AppId> {
        if let Some(id) = trusted_app_id.filter(|&id| playable_id(id)) {
            return Some(id);
        }
        let path = executable
            .map(|path| (path, true))
            .or_else(|| launch_directory.map(|path| (path, false)));
        if let Some((path, is_executable)) = path.filter(|(path, _)| path.is_absolute()) {
            let key = comparison_path(path);
            // Only a real directory hint can match an install root by equality.
            for directory in key.ancestors().skip(usize::from(is_executable)) {
                if let Some(id) = self.index.directories.get(directory) {
                    return *id;
                }
            }
        }
        let title = title_key(exact_title?);
        self.index.titles.get(&title).copied().flatten()
    }

    /// Queue one lookup when a foreground game needs tags for the first time.
    pub(crate) fn tags_for(&mut self, id: AppId) -> Option<&[u32]> {
        if self.worker.is_none() && !self.tags.contains_key(&id) && !self.index.appinfo.is_empty() {
            let paths = self.index.appinfo.clone();
            self.worker = run(move || {
                let tags = paths
                    .iter()
                    .filter_map(|path| steam_appinfo::store_tags(path, id).ok().flatten())
                    .find(|tags| !tags.is_empty())
                    .unwrap_or_default();
                Update::Tags(id, tags)
            });
        }
        self.tags
            .get(&id)
            .filter(|tags| !tags.is_empty())
            .map(Vec::as_slice)
    }

    #[cfg(test)]
    pub(crate) fn with_test_title(title: &str, id: AppId) -> Self {
        let mut library = Self {
            next_refresh: Some(Instant::now() + REFRESH_INTERVAL),
            ..Self::default()
        };
        library.index.titles.insert(title_key(title), Some(id));
        library
    }
}

fn run(task: impl FnOnce() -> Update + Send + 'static) -> Option<Receiver<Update>> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("bardwidth-steam-library".into())
        .spawn(move || {
            let _ = sender.send(task());
        })
        .ok()
        .map(|_| receiver)
}

impl Index {
    fn scan(candidates: &[PathBuf]) -> Self {
        let mut index = Self::default();
        let mut seen_libraries = HashSet::new();
        let mut seen_roots = HashSet::new();
        for root in candidates {
            if !root.is_absolute() || !root.join("steamapps").is_dir() {
                continue;
            }
            let root_key = root.canonicalize().unwrap_or_else(|_| root.clone());
            if !seen_roots.insert(comparison_path(&root_key)) {
                continue;
            }
            let appcache = root.join("appcache");
            if let Ok(cache) = appcache.canonicalize() {
                let appinfo = cache.join("appinfo.vdf");
                if (appinfo.is_file() || cache.join("appinfo").is_dir())
                    && !index.appinfo.contains(&appinfo)
                {
                    index.appinfo.push(appinfo);
                }
            }
            let listed = bounded_text(&root.join("steamapps/libraryfolders.vdf"), MAX_LIBRARY_FILE)
                .map(|file| library_folders(&file))
                .unwrap_or_default();
            for library in std::iter::once(root.clone()).chain(listed) {
                if !library.is_absolute() || seen_libraries.len() >= MAX_LIBRARIES {
                    continue;
                }
                let key =
                    comparison_path(&library.canonicalize().unwrap_or_else(|_| library.clone()));
                if seen_libraries.insert(key) {
                    index.scan_library(&library);
                }
            }
        }
        index
    }

    fn scan_library(&mut self, library: &Path) {
        let steamapps = library.join("steamapps");
        let Ok(files) = fs::read_dir(&steamapps) else {
            return;
        };
        for file in files.take(MAX_DIRECTORY_ENTRIES).flatten() {
            let name = file.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|name| name.strip_prefix("appmanifest_"))
                .and_then(|name| name.strip_suffix(".acf"))
                .and_then(|id| id.parse::<AppId>().ok())
                .filter(|&id| playable_id(id))
            else {
                continue;
            };
            let Some(text) = bounded_text(&file.path(), MAX_MANIFEST_FILE) else {
                continue;
            };
            let Some(manifest) = Manifest::parse(&text, id) else {
                continue;
            };
            let install = steamapps.join("common").join(manifest.install_dir);
            if !install.is_dir() {
                continue;
            }
            insert_unambiguous(&mut self.directories, comparison_path(&install), id);
            if let Ok(canonical) = install.canonicalize() {
                insert_unambiguous(&mut self.directories, comparison_path(&canonical), id);
            }
            let wine = steamapps
                .join("compatdata")
                .join(id.to_string())
                .join("pfx");
            if wine.is_dir() {
                insert_unambiguous(&mut self.directories, comparison_path(&wine), id);
                if let Ok(canonical) = wine.canonicalize() {
                    insert_unambiguous(&mut self.directories, comparison_path(&canonical), id);
                }
            }
            insert_unambiguous(&mut self.titles, title_key(&manifest.title), id);
        }
    }
}

fn insert_unambiguous<K: std::hash::Hash + Eq>(
    map: &mut HashMap<K, Option<AppId>>,
    key: K,
    id: AppId,
) {
    map.entry(key)
        .and_modify(|previous| {
            if *previous != Some(id) {
                *previous = None;
            }
        })
        .or_insert(Some(id));
}

fn playable_id(id: AppId) -> bool {
    // Exclude the Steam UI, common utilities, SDK sample, and compatibility tools.
    id != 0
        && !matches!(
            id,
            480 | 769
                | 228_980
                | 250_820
                | 431_960
                | 1_070_560
                | 1_325_860
                | 1_366_800
                | 1_391_110
                | 1_628_350
                | 1_826_330
                | 1_905_180
        )
}

fn title_key(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn comparison_path(path: &Path) -> PathBuf {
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

fn bounded_text(path: &Path, limit: usize) -> Option<String> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(limit as u64 + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() <= limit).then_some(text)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn steam_roots() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(any(windows, target_os = "linux"))]
fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        if let Some(root) = windows_steam_root() {
            roots.push(root);
        }
        for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(root) = env::var_os(variable) {
                roots.push(PathBuf::from(root).join("Steam"));
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(root) = env::var_os("XDG_DATA_HOME") {
            roots.push(PathBuf::from(root).join("Steam"));
        }
        if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
            for relative in [
                ".local/share/Steam",
                ".steam/root",
                ".steam/steam",
                ".var/app/com.valvesoftware.Steam/data/Steam",
                "snap/steam/common/.local/share/Steam",
            ] {
                roots.push(home.join(relative));
            }
        }
    }
    roots
}

#[cfg(windows)]
fn windows_steam_root() -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::{
        Win32::System::Registry::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY,
            RegGetValueW,
        },
        w,
    };
    let mut path = vec![0_u16; 32_768];
    for (key, value, view) in [
        (HKEY_CURRENT_USER, w!("SteamPath"), 0),
        (HKEY_LOCAL_MACHINE, w!("InstallPath"), RRF_SUBKEY_WOW6432KEY),
    ] {
        let mut bytes = (path.len() * size_of::<u16>()) as u32;
        // SAFETY: The buffer and length are valid for RegGetValueW. The strings
        // are static UTF-16 and the system key handle does not need closing.
        let result = unsafe {
            RegGetValueW(
                key,
                w!("Software\\Valve\\Steam"),
                value,
                RRF_RT_REG_SZ | view,
                ptr::null_mut(),
                path.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        let chars = bytes as usize / size_of::<u16>();
        if result == 0
            && let Some(value) = path.get(..chars)
            && let Some(end) = value.iter().position(|&character| character == 0)
        {
            let root = PathBuf::from(OsString::from_wide(&value[..end]));
            if root.is_absolute() {
                return Some(root);
            }
        }
    }
    None
}

fn library_folders(text: &str) -> Vec<PathBuf> {
    let Some(entries) = parse_vdf(text) else {
        return Vec::new();
    };
    let Some(folders) = group(&entries, "libraryfolders") else {
        return Vec::new();
    };
    folders
        .iter()
        .filter(|(key, _)| key.parse::<usize>().is_ok())
        .filter_map(|(_, value)| match value {
            Value::Text(path) => Some(path.as_str()),
            Value::Group(properties) => field(properties, "path"),
        })
        .map(PathBuf::from)
        .take(MAX_LIBRARIES)
        .collect()
}

struct Manifest {
    title: String,
    install_dir: String,
}

impl Manifest {
    fn parse(text: &str, expected: AppId) -> Option<Self> {
        let entries = parse_vdf(text)?;
        let fields = group(&entries, "AppState")?;
        let app_id = field(fields, "appid")?.parse::<AppId>().ok()?;
        let title = field(fields, "name")?.trim();
        let install_dir = field(fields, "installdir")?;
        let mut parts = Path::new(install_dir).components();
        let title_lower = title.to_lowercase();
        if app_id != expected
            || title.is_empty()
            || title_lower.starts_with("steam linux runtime")
            || title_lower == "steamworks common redistributables"
            || title_lower.starts_with("proton experimental")
            || title_lower.starts_with("proton hotfix")
            || title_lower
                .strip_prefix("proton ")
                .is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()))
            || install_dir.contains(['/', '\\', ':'])
            || !matches!(
                (parts.next(), parts.next()),
                (Some(Component::Normal(_)), None)
            )
        {
            return None;
        }
        Some(Self {
            title: title.to_owned(),
            install_dir: install_dir.to_owned(),
        })
    }
}

type Entries = Vec<(String, Value)>;

enum Value {
    Text(String),
    Group(Entries),
}

fn key<'a>(values: &'a Entries, name: &str) -> Option<&'a Value> {
    values
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value)
}

fn group<'a>(entries: &'a Entries, name: &str) -> Option<&'a Entries> {
    match key(entries, name)? {
        Value::Group(values) => Some(values),
        Value::Text(_) => None,
    }
}

fn field<'a>(entries: &'a Entries, name: &str) -> Option<&'a str> {
    match key(entries, name)? {
        Value::Group(_) => None,
        Value::Text(value) => Some(value),
    }
}

/// Read the text KeyValues format used for Steam library and install metadata.
fn parse_vdf(text: &str) -> Option<Entries> {
    let mut parser = Parser {
        remaining: text
            .trim_start_matches('\u{feff}')
            .trim_end_matches('\0')
            .as_bytes(),
    };
    parser.entries(0)
}

struct Parser<'a> {
    remaining: &'a [u8],
}

impl Parser<'_> {
    fn entries(&mut self, depth: usize) -> Option<Entries> {
        if depth > MAX_VDF_DEPTH {
            return None;
        }
        let mut values = Vec::new();
        loop {
            self.skip_space();
            match self.remaining.first() {
                None => return (depth == 0).then_some(values),
                Some(b'}') => {
                    self.remaining = self.remaining.get(1..)?;
                    return (depth > 0).then_some(values);
                }
                _ => {}
            }
            let key = self.token()?;
            self.skip_space();
            let value = if let Some(rest) = self.remaining.strip_prefix(b"{") {
                self.remaining = rest;
                Value::Group(self.entries(depth + 1)?)
            } else {
                Value::Text(self.token()?)
            };
            values.push((key, value));
        }
    }

    fn skip_space(&mut self) {
        loop {
            let count = self
                .remaining
                .iter()
                .take_while(|byte| byte.is_ascii_whitespace())
                .count();
            self.remaining = &self.remaining[count..];
            if !self.remaining.starts_with(b"//") {
                break;
            }
            let eol = self
                .remaining
                .iter()
                .position(|&byte| byte == b'\n')
                .unwrap_or(self.remaining.len());
            self.remaining = &self.remaining[eol..];
        }
    }

    fn token(&mut self) -> Option<String> {
        if let Some(mut rest) = self.remaining.strip_prefix(b"\"") {
            let mut token = Vec::new();
            while let Some((&byte, tail)) = rest.split_first() {
                rest = tail;
                match byte {
                    b'"' => {
                        self.remaining = rest;
                        return String::from_utf8(token).ok();
                    }
                    b'\\' if matches!(rest.first(), Some(b'"' | b'\\')) => {
                        let (&escaped, tail) = rest.split_first()?;
                        token.push(escaped);
                        rest = tail;
                    }
                    _ => token.push(byte),
                }
            }
            return None;
        }

        let count = self
            .remaining
            .iter()
            .take_while(|&&byte| !byte.is_ascii_whitespace() && !matches!(byte, b'{' | b'}' | b'"'))
            .count();
        if count == 0 {
            return None;
        }
        let (token, rest) = self.remaining.split_at(count);
        self.remaining = rest;
        Some(std::str::from_utf8(token).ok()?.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_game(steam_root: &Path, id: u32, name: &str, directory: &str) -> PathBuf {
        let steamapps = steam_root.join("steamapps");
        let game = steamapps.join("common").join(directory);
        fs::create_dir_all(&game).unwrap();
        fs::write(
            steamapps.join(format!("appmanifest_{id}.acf")),
            format!(
                r#""AppState" {{ "appid" "{id}" "name" "{name}" "installdir" "{directory}" "StateFlags" "4" }}"#
            ),
        )
        .unwrap();
        game
    }

    #[test]
    fn parses_modern_and_legacy_library_lists() {
        let text = r#"
            "libraryfolders"
            {
                // Current Steam library record
                "0" { "path" "C:\\Program Files (x86)\\Steam" "apps" { "440" "123" } }
                // Older Steam used plain numeric paths
                "1" "E:\\Shared Games"
                "TimeNextStatsReport" "0"
            }
        "#;
        assert_eq!(
            library_folders(text),
            [
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"E:\Shared Games")
            ]
        );
        assert!(library_folders(r#""libraryfolders" { "1" {"#).is_empty());
    }

    #[test]
    fn matches_installed_games_in_external_libraries_and_proton_prefixes() {
        let directory = tempfile::tempdir().unwrap();
        let steam = directory.path().join("Steam");
        let external = directory.path().join("Other Drive");
        let native = add_game(&steam, 440, "Team Fortress 2", "Team Fortress 2");
        let proton = add_game(&external, 570, "Dota 2", "dota 2 beta");
        let wine = external.join("steamapps/compatdata/570/pfx");
        fs::create_dir_all(&wine).unwrap();
        fs::create_dir_all(steam.join("appcache/appinfo")).unwrap();
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!(
                r#""libraryfolders" {{ "1" {{ "path" "{}" "apps" {{ "570" "123" }} }} }}"#,
                external.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .unwrap();

        let library = SteamLibrary {
            index: Index::scan(std::slice::from_ref(&steam)),
            ..Default::default()
        };
        assert_eq!(
            library.index.appinfo,
            [steam
                .join("appcache")
                .canonicalize()
                .unwrap()
                .join("appinfo.vdf")]
        );
        for (id, executable) in [
            (440, native.join("tf_linux64")),
            (570, proton.join("game/bin/win64/dota2.exe")),
            (570, wine.join("drive_c/Program Files/Game/game.exe")),
        ] {
            assert_eq!(
                library.app_id(Some(&executable), None, None, None),
                Some(id)
            );
        }
        assert_eq!(library.app_id(None, Some(&proton), None, None), Some(570));
        assert_eq!(library.app_id(Some(&proton), None, None, None), None);
        assert_eq!(library.app_id(None, Some(&wine), None, None), Some(570));
        assert_eq!(library.app_id(None, None, Some(123), None), Some(123));
        assert_eq!(library.app_id(None, None, Some(0), None), None);
        assert_eq!(library.app_id(None, None, Some(1628350), None), None);
        assert_eq!(
            library.app_id(None, None, None, Some("  DOTA 2 ")),
            Some(570)
        );
        assert_eq!(library.app_id(None, None, None, Some("Dota 2 Wiki")), None);
        assert_eq!(
            library.app_id(
                Some(&external.join("steamapps/common/dota 2 beta wiki/game.exe")),
                None,
                None,
                None
            ),
            None
        );
    }

    #[test]
    fn abstains_on_ambiguous_names_and_rejects_runtime_or_invalid_manifests() {
        let directory = tempfile::tempdir().unwrap();
        let a = add_game(directory.path(), 111, "Puzzle Game", "puzzle-a");
        let b = add_game(directory.path(), 222, "Puzzle Game", "puzzle-b");
        let runtime = add_game(directory.path(), 333, "Proton 12.0", "Proton 12.0");
        add_game(directory.path(), 444, "Bad Id", "unexpected");
        let path = directory.path().join("steamapps/appmanifest_444.acf");
        let wrong_id = r#"AppState { appid 666 name "Bad Id" installdir "unexpected" }"#;
        fs::write(path, wrong_id).unwrap();
        let library = SteamLibrary {
            index: Index::scan(&[directory.path().to_path_buf()]),
            ..Default::default()
        };
        assert_eq!(library.app_id(None, None, None, Some("Puzzle Game")), None);
        assert_eq!(
            library.app_id(Some(&a.join("game.exe")), None, None, None),
            Some(111)
        );
        assert_eq!(
            library.app_id(Some(&b.join("game.exe")), None, None, None),
            Some(222)
        );
        assert_eq!(
            library.app_id(Some(&runtime.join("wine")), None, None, None),
            None
        );
        assert!(Manifest::parse(wrong_id, 444).is_none());
        for invalid in [
            "../x",
            "sub/directory",
            r"sub\directory",
            "..",
            ".",
            "C:weird",
        ] {
            let text = format!(r#"AppState {{ appid 111 name "Game" installdir "{invalid}" }}"#);
            assert!(Manifest::parse(&text, 111).is_none());
        }
    }

    #[test]
    fn known_steam_tools_do_not_match_installed_paths_or_markers() {
        let directory = tempfile::tempdir().unwrap();
        let installs = [
            (480, "Spacewar"),
            (769, "Steam"),
            (431960, "Wallpaper Engine"),
            (1325860, "VTube Studio"),
            (1366800, "Crosshair X"),
            (1905180, "OBS Studio"),
        ]
        .map(|(id, name)| (id, name, add_game(directory.path(), id, name, name)));
        let game = add_game(directory.path(), 1281930, "tModLoader", "tModLoader");
        let library = SteamLibrary {
            index: Index::scan(&[directory.path().to_path_buf()]),
            ..Default::default()
        };
        for (id, title, path) in installs {
            assert_eq!(
                library.app_id(Some(&path.join("app")), None, Some(id), Some(title)),
                None
            );
        }
        assert_eq!(
            library.app_id(Some(&game.join("app")), None, Some(1281930), None),
            Some(1281930)
        );
    }

    #[cfg(windows)]
    #[test]
    fn steam_path_matching_normalizes_case_and_extended_prefixes() {
        assert_eq!(
            comparison_path(Path::new(r"\\?\D:\SteamLibrary\steamapps\Common\Game")),
            comparison_path(Path::new(r"d:/steamlibrary/steamapps/common/game"))
        );
        assert_eq!(
            comparison_path(Path::new(r"\\?\UNC\Server\Share\Steam")),
            comparison_path(Path::new(r"\\server\share\steam"))
        );
    }
}
