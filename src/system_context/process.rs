//! Bardwidth v0.23.0 | Bounded process identity checks for game audio and pinned windows.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_PROCESSES: usize = 4096;
const MAX_FAMILY: usize = 128;
const MAX_DEPTH: usize = 16;
const FAMILY_REFRESH: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProcessIdentity {
    pub(crate) pid: u32,
    pub(crate) parent: u32,
    pub(crate) started: u64,
    pub(crate) executable: PathBuf,
}

impl ProcessIdentity {
    pub(crate) fn read(pid: u32) -> Option<Self> {
        (pid != 0).then(|| platform_read(pid)).flatten()
    }

    pub(crate) fn same_process(&self, other: &Self) -> bool {
        self.pid == other.pid
            && self.started == other.started
            && same_path(&self.executable, &other.executable)
    }
}

#[derive(Default)]
pub(super) struct GameFamily {
    requested: Option<u32>,
    roots: Vec<PathBuf>,
    root: Option<ProcessIdentity>,
    members: HashMap<u32, ProcessIdentity>,
    observed_processes: HashSet<u32>,
    verified_roots: Vec<PathBuf>,
    last_refresh: Option<Instant>,
    valid: bool,
}

impl GameFamily {
    pub(super) fn set_target(&mut self, process: Option<u32>, roots: &[PathBuf]) {
        let roots: Vec<_> = roots.iter().take(16).cloned().collect();
        if self.requested != process || self.roots != roots {
            *self = Self {
                requested: process,
                roots,
                ..Self::default()
            };
        }
    }

    pub(super) fn refresh(&mut self, now: Instant) {
        let Some(pid) = self.requested else {
            self.valid = true;
            return;
        };
        let Some(current) = ProcessIdentity::read(pid) else {
            self.valid = false;
            self.members.clear();
            self.last_refresh = None;
            return;
        };
        if self
            .root
            .as_ref()
            .is_some_and(|root| !root.same_process(&current))
        {
            // A recycled PID must not silently inherit a game's audio ownership.
            self.valid = false;
            self.members.clear();
            return;
        }
        self.valid = true;
        if self.root.is_none() {
            self.root = Some(current.clone());
        }
        if shared_media_host(&current.executable) {
            self.members.clear();
            return;
        }
        if self
            .last_refresh
            .is_some_and(|last| now.saturating_duration_since(last) < FAMILY_REFRESH)
        {
            return;
        }
        self.last_refresh = Some(now);
        let mut roots: Vec<_> = self
            .roots
            .iter()
            .filter(|path| safe_root(path))
            .cloned()
            .collect();
        if roots.is_empty()
            && let Some(parent) = current.executable.parent().filter(|path| safe_root(path))
        {
            roots.push(parent.to_path_buf());
        }
        let tree = process_tree();
        self.observed_processes = tree.iter().map(|(pid, _)| *pid).collect();
        self.verified_roots = roots.clone();
        let previous = std::mem::take(&mut self.members);
        self.members = family_members(current, &roots, tree, ProcessIdentity::read);
        #[cfg(windows)]
        {
            // The second census verifies ancestry after reading creation time and image path.
            let parents: HashMap<_, _> = process_tree().into_iter().collect();
            self.members.retain(|candidate, identity| {
                *candidate == pid || parents.get(candidate) == Some(&identity.parent)
            });
            for _ in 0..MAX_DEPTH {
                let present: HashSet<_> = self.members.keys().copied().collect();
                let before = self.members.len();
                self.members.retain(|candidate, identity| {
                    *candidate == pid || present.contains(&identity.parent)
                });
                if self.members.len() == before {
                    break;
                }
            }
        }
        if !ProcessIdentity::read(pid)
            .zip(self.root.as_ref())
            .is_some_and(|(current, root)| root.same_process(&current))
        {
            self.valid = false;
            self.members.clear();
            self.last_refresh = None;
        } else {
            retain_verified_members(&mut self.members, previous, &roots, ProcessIdentity::read);
        }
    }

    /// The followed process itself, or one that verifiably belongs to it. The window already
    /// proves the first, even when a protected game hides its other details.
    pub(super) fn plays(&self, pid: u32) -> bool {
        self.requested == Some(pid) || self.ownership(pid) == Some(true)
    }

    pub(super) fn ownership(&self, pid: u32) -> Option<bool> {
        if !self.available() {
            return None;
        }
        if let Some(expected) = self.members.get(&pid) {
            return ProcessIdentity::read(pid).map(|current| expected.same_process(&current));
        }
        if self.requested.is_none() || pid == 0 || self.observed_processes.contains(&pid) {
            return Some(false);
        }
        self.unlisted_ownership(ProcessIdentity::read(pid))
    }

    fn unlisted_ownership(&self, identity: Option<ProcessIdentity>) -> Option<bool> {
        let identity = identity?;
        if !shared_media_host(&identity.executable)
            && self
                .verified_roots
                .iter()
                .any(|root| contained(&identity.executable, root))
        {
            // Wait for the next bounded ancestry census before calling a new game helper external audio.
            None
        } else {
            Some(false)
        }
    }

    pub(super) fn available(&self) -> bool {
        self.requested.is_none() || self.valid
    }
}

fn retain_verified_members(
    current: &mut HashMap<u32, ProcessIdentity>,
    previous: HashMap<u32, ProcessIdentity>,
    roots: &[PathBuf],
    mut read: impl FnMut(u32) -> Option<ProcessIdentity>,
) {
    for (pid, expected) in previous {
        if current.len() >= MAX_FAMILY {
            break;
        }
        if current.contains_key(&pid)
            || shared_media_host(&expected.executable)
            || !roots
                .iter()
                .any(|root| contained(&expected.executable, root))
        {
            continue;
        }
        if read(pid).is_some_and(|identity| expected.same_process(&identity)) {
            // Verified descendants remain owned after a helper exits or the OS reparents them.
            current.insert(pid, expected);
        }
    }
}

fn family_members(
    root: ProcessIdentity,
    roots: &[PathBuf],
    tree: Vec<(u32, u32)>,
    mut read: impl FnMut(u32) -> Option<ProcessIdentity>,
) -> HashMap<u32, ProcessIdentity> {
    let mut members = HashMap::from([(root.pid, root)]);
    let mut checked = HashSet::new();
    for _ in 0..MAX_DEPTH {
        let candidates: Vec<_> = tree
            .iter()
            .copied()
            .filter(|(pid, parent)| {
                !members.contains_key(pid) && !checked.contains(pid) && members.contains_key(parent)
            })
            .take(MAX_FAMILY.saturating_sub(members.len()))
            .collect();
        if candidates.is_empty() {
            break;
        }
        for (pid, parent) in candidates {
            checked.insert(pid);
            let Some(mut child) = read(pid) else { continue };
            let Some(ancestor) = members.get(&parent) else {
                continue;
            };
            if child.started < ancestor.started
                || (child.parent != 0 && child.parent != parent)
                || shared_media_host(&child.executable)
                || !roots.iter().any(|root| contained(&child.executable, root))
            {
                continue;
            }
            child.parent = parent;
            members.insert(pid, child);
        }
    }
    members
}

fn safe_root(path: &Path) -> bool {
    if !path.is_absolute() || path.components().count() < 3 {
        return false;
    }
    let lower = path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    let broad_environment = [
        "HOME",
        "USERPROFILE",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "SystemRoot",
        "ProgramData",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .map(PathBuf::from)
    .any(|root| same_path(path, &root));
    !broad_environment
        && !matches!(
            lower.as_str(),
            "/usr/bin" | "/usr/lib" | "/usr/local" | "/opt" | "/home" | "/var/lib"
        )
        && !lower.ends_with("/program files")
        && !lower.ends_with("/program files (x86)")
        && !lower.ends_with("/windows")
        && !lower.ends_with("/windows/system32")
        && !lower.ends_with("/users")
        && ![
            "/games",
            "/steam",
            "/steamapps",
            "/steamapps/common",
            "/epic games",
            "/epicgames",
            "/riot games",
            "/battle.net",
            "/gog games",
            "/ea games",
            "/electronic arts",
            "/xboxgames",
            "/windowsapps",
        ]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

fn shared_media_host(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return true;
    };
    if crate::game_media::shares_audio_with_media_or_calls(name) {
        return true;
    }
    let name = name.to_ascii_lowercase();
    matches!(
        name.strip_suffix(".exe").unwrap_or(&name),
        "steam"
            | "steamwebhelper"
            | "epicgameslauncher"
            | "epicwebhelper"
            | "galaxyclient"
            | "galaxyclienthelper"
            | "riotclientservices"
            | "riotclientux"
            | "riotclientuxrender"
            | "battle.net"
            | "battle.net helper"
            | "ubisoftconnect"
            | "upc"
            | "eadesktop"
            | "ealauncher"
            | "eaanticheat.gameservice"
            | "overwolf"
            | "curseforge"
            | "zoom"
            | "slack"
            | "element"
            | "telegram"
            | "mumble"
            | "ts3client_win64"
            | "ts3client_linux_amd64"
    )
}

#[cfg(windows)]
fn normalized_windows_path(path: &Path) -> String {
    let lower = path
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    if let Some(unc) = lower.strip_prefix(r"\\?\unc\") {
        format!(r"\\{unc}")
    } else {
        lower.strip_prefix(r"\\?\").unwrap_or(&lower).to_owned()
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    {
        normalized_windows_path(left) == normalized_windows_path(right)
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn contained(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let path = normalized_windows_path(path);
        let root = normalized_windows_path(root);
        path.strip_prefix(root.trim_end_matches('\\'))
            .is_some_and(|rest| rest.starts_with('\\'))
    }
    #[cfg(not(windows))]
    {
        path.starts_with(root) && path != root
    }
}

#[cfg(target_os = "linux")]
fn linux_stat(pid: u32) -> Option<(u32, u64)> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(4097);
    std::fs::File::open(format!("/proc/{pid}/stat"))
        .ok()?
        .take(4097)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 4096 {
        return None;
    }
    let text = std::str::from_utf8(&bytes).ok()?;
    let fields: Vec<_> = text
        .rsplit_once(')')?
        .1
        .split_ascii_whitespace()
        .take(20)
        .collect();
    Some((fields.get(1)?.parse().ok()?, fields.get(19)?.parse().ok()?))
}

#[cfg(target_os = "linux")]
fn platform_read(pid: u32) -> Option<ProcessIdentity> {
    let (_, started) = linux_stat(pid)?;
    let executable = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let (after_parent, after_started) = linux_stat(pid)?;
    (started == after_started).then_some(ProcessIdentity {
        pid,
        parent: after_parent,
        started,
        executable,
    })
}

#[cfg(target_os = "linux")]
fn process_tree() -> Vec<(u32, u32)> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .take(MAX_PROCESSES)
        .filter_map(|pid| linux_stat(pid).map(|(parent, _)| (pid, parent)))
        .collect()
}

#[cfg(windows)]
fn platform_read(pid: u32) -> Option<ProcessIdentity> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut created: FILETIME = std::mem::zeroed();
        let mut exited: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        let times = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user);
        let mut path = vec![0_u16; 32_768];
        let mut length = path.len() as u32;
        let image = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length);
        CloseHandle(handle);
        if times == 0 || image == 0 || length == 0 || length as usize >= path.len() {
            return None;
        }
        Some(ProcessIdentity {
            pid,
            // Tree enumeration supplies ancestry separately from the stable process handle.
            parent: 0,
            started: (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime),
            executable: String::from_utf16(&path[..length as usize]).ok()?.into(),
        })
    }
}

#[cfg(windows)]
fn process_tree() -> Vec<(u32, u32)> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    };
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(handle, &mut entry);
        let mut tree = Vec::new();
        while more != 0 && tree.len() < MAX_PROCESSES {
            tree.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(handle, &mut entry);
        }
        CloseHandle(handle);
        tree
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn platform_read(_: u32) -> Option<ProcessIdentity> {
    None
}
#[cfg(not(any(windows, target_os = "linux")))]
fn process_tree() -> Vec<(u32, u32)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(pid: u32, parent: u32, started: u64, path: &str) -> ProcessIdentity {
        ProcessIdentity {
            pid,
            parent,
            started,
            executable: path.into(),
        }
    }

    #[test]
    fn family_excludes_launchers_siblings_and_unrelated_child_executables() {
        let root = identity(20, 10, 200, "/games/title/game");
        let processes = [
            identity(10, 1, 100, "/games/launcher/client"),
            root.clone(),
            identity(21, 20, 210, "/games/title/audio/worker"),
            identity(22, 21, 220, "/games/title/audio/codec"),
            identity(23, 10, 215, "/games/title/game"),
            identity(24, 20, 230, "/usr/bin/browser"),
            identity(25, 20, 240, "/games/title-other/worker"),
            identity(26, 20, 240, "/games/title/browser/chrome.exe"),
            identity(27, 20, 240, "/games/title/steamwebhelper.exe"),
        ];
        let tree = processes.iter().map(|p| (p.pid, p.parent)).collect();
        let family = family_members(root, &[PathBuf::from("/games/title")], tree, |pid| {
            processes.iter().find(|p| p.pid == pid).cloned()
        });
        assert_eq!(family.len(), 3);
        for pid in [20, 21, 22] {
            assert!(family.contains_key(&pid));
        }
    }

    #[test]
    fn reused_parent_pids_and_birth_changes_cannot_claim_audio() {
        let original = identity(20, 10, 200, "/games/title/game");
        let reused = identity(20, 10, 400, "/games/title/game");
        assert!(!original.same_process(&reused));
        let reparented = identity(20, 1, 200, "/games/title/game");
        assert!(original.same_process(&reparented));
        let child = identity(21, 20, 100, "/games/title/worker");
        let family = family_members(
            original,
            &[PathBuf::from("/games/title")],
            vec![(21, 20)],
            |_| Some(child.clone()),
        );
        assert_eq!(family.len(), 1);
    }

    #[test]
    fn verified_audio_survives_parent_exit_but_not_pid_reuse_or_image_change() {
        let root = identity(20, 10, 200, "/games/title/game");
        let helper = identity(22, 21, 220, "/games/title/audio/worker");
        let old_pid = identity(23, 21, 230, "/games/title/audio/old");
        let old_image = identity(24, 21, 240, "/games/title/audio/other");
        let previous = HashMap::from([(22, helper.clone()), (23, old_pid), (24, old_image)]);
        let live = [
            identity(22, 1, 220, "/games/title/audio/worker"),
            identity(23, 1, 300, "/games/title/audio/old"),
            identity(24, 1, 240, "/games/title/browser/chrome.exe"),
        ];
        let mut current = HashMap::from([(20, root)]);
        retain_verified_members(
            &mut current,
            previous,
            &[PathBuf::from("/games/title")],
            |pid| live.iter().find(|identity| identity.pid == pid).cloned(),
        );
        assert_eq!(current.len(), 2);
        assert_eq!(current.get(&22), Some(&helper));
    }

    #[test]
    fn a_new_helper_is_unknown_until_ancestry_is_checked_but_browsers_remain_external() {
        let family = GameFamily {
            verified_roots: vec![PathBuf::from("/games/title")],
            ..GameFamily::default()
        };
        assert_eq!(
            family.unlisted_ownership(Some(identity(30, 20, 300, "/games/title/audio/worker"))),
            None
        );
        assert_eq!(
            family.unlisted_ownership(Some(identity(
                31,
                20,
                300,
                "/games/title/browser/firefox.exe"
            ))),
            Some(false)
        );
        assert_eq!(
            family.unlisted_ownership(Some(identity(32, 20, 300, "/other/player"))),
            Some(false)
        );
        assert_eq!(family.unlisted_ownership(None), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn broad_shared_directories_are_not_safe_game_roots() {
        for root in [
            "/",
            "/usr/bin",
            "/usr/lib",
            "/usr/local",
            "/var/lib",
            "/home",
            "/home/player/Steam/steamapps/common",
            "/home/player/Games",
        ] {
            assert!(!safe_root(Path::new(root)), "{root}");
        }
        assert!(safe_root(Path::new("/games/title")));
        assert!(contained(
            Path::new("/games/title/bin/game"),
            Path::new("/games/title")
        ));
        assert!(!contained(
            Path::new("/games/title2/game"),
            Path::new("/games/title")
        ));
    }

    #[cfg(windows)]
    #[test]
    fn broad_windows_directories_are_not_safe_game_roots() {
        for root in [
            r"C:\",
            r"C:\Program Files",
            r"C:\Program Files (x86)",
            r"C:\Users",
            r"C:\Windows\System32",
            r"C:\Riot Games",
            r"C:\Program Files (x86)\Steam\steamapps\common",
        ] {
            assert!(!safe_root(Path::new(root)), "{root}");
        }
        assert!(safe_root(Path::new(r"C:\Games\Title")));
        assert!(contained(
            Path::new(r"C:\games\TITLE\bin\game.exe"),
            Path::new(r"C:\Games\Title")
        ));
        assert!(!contained(
            Path::new(r"C:\Games\Title2\game.exe"),
            Path::new(r"C:\Games\Title")
        ));
        assert!(contained(
            Path::new(r"C:\Games\Title\bin\game.exe"),
            Path::new(r"\\?\C:\Games\Title")
        ));
        assert!(same_path(
            Path::new(r"\\?\C:\Games\Title"),
            Path::new(r"C:\Games\Title")
        ));
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn current_process_identity_is_stable_and_zero_is_invalid() {
        let one = ProcessIdentity::read(std::process::id()).unwrap();
        let two = ProcessIdentity::read(std::process::id()).unwrap();
        assert!(one.same_process(&two));
        assert!(one.started > 0);
        assert!(one.executable.is_absolute());
        assert!(ProcessIdentity::read(0).is_none());
    }
}
