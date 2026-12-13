//! Bardwidth v0.14.0 | Background lookup of a Java game's own directory.

#[cfg(target_os = "linux")]
use std::path::Path;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

const MAX_COMMAND_BYTES: usize = 64 * 1024;
const MAX_ARGUMENTS: usize = 2_048;
const MAX_CACHED_PROCESSES: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
struct ProcessKey {
    pid: u32,
    started: u64,
}

struct Pending {
    key: ProcessKey,
    cancel: Arc<AtomicBool>,
    receiver: Receiver<Option<PathBuf>>,
}

/// Only resolved directories are retained. Process command lines are never logged or saved.
#[derive(Default)]
pub(crate) struct JavaDirectory {
    cache: VecDeque<(ProcessKey, Option<PathBuf>)>,
    pending: Option<Pending>,
}

impl JavaDirectory {
    /// Schedule one lookup and return a cached result without waiting for the worker.
    pub(crate) fn poll(&mut self, pid: u32) -> Option<PathBuf> {
        self.collect();
        let Some(key) = process_key(pid) else {
            self.cancel_pending();
            return None;
        };
        if let Some(pending) = &self.pending
            && pending.key != key
        {
            pending.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(index) = self.cache.iter().position(|(cached, _)| *cached == key) {
            let entry = self.cache.remove(index)?;
            let result = entry.1.clone();
            self.cache.push_back(entry);
            return result;
        }
        if self.pending.is_some() {
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("java-game-directory".into())
            .spawn(move || {
                let directory = resolve(key, &worker_cancel);
                let _ = sender.send(directory);
            }) {
            Ok(_) => {
                self.pending = Some(Pending {
                    key,
                    cancel,
                    receiver,
                });
            }
            Err(_) => self.remember(key, None),
        }
        None
    }

    /// Cancel an outstanding lookup while preserving completed process identities.
    pub(crate) fn clear(&mut self) {
        self.cancel_pending();
        // Keep the receiver until its worker finishes so only one lookup can run.
        self.collect();
    }

    fn cancel_pending(&self) {
        if let Some(pending) = &self.pending {
            pending.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn collect(&mut self) {
        let Some(pending) = &self.pending else {
            return;
        };
        let directory = match pending.receiver.try_recv() {
            Ok(value) => value,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
        };
        let pending = self.pending.take().expect("pending lookup exists");
        if !pending.cancel.load(Ordering::Relaxed) {
            self.remember(pending.key, directory);
        }
    }

    fn remember(&mut self, key: ProcessKey, directory: Option<PathBuf>) {
        self.cache.retain(|(cached, _)| cached.pid != key.pid);
        self.cache.push_back((key, directory));
        while self.cache.len() > MAX_CACHED_PROCESSES {
            self.cache.pop_front();
        }
    }
}

impl Drop for JavaDirectory {
    fn drop(&mut self) {
        self.cancel_pending();
    }
}

fn resolve(key: ProcessKey, cancel: &AtomicBool) -> Option<PathBuf> {
    if cancel.load(Ordering::Relaxed) || process_key(key.pid) != Some(key) {
        return None;
    }
    let path = platform_directory(key.pid, cancel)?;
    if cancel.load(Ordering::Relaxed) || process_key(key.pid) != Some(key) {
        return None;
    }
    if !path.is_absolute() || path.components().count() < 3 {
        return None;
    }
    let directory = path.canonicalize().ok()?;
    directory.is_dir().then_some(directory)
}

#[cfg(windows)]
fn process_key(pid: u32) -> Option<ProcessKey> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    if pid == 0 {
        return None;
    }
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut created: FILETIME = std::mem::zeroed();
        let mut exited: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        let found = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        CloseHandle(process);
        (found != 0).then_some(ProcessKey {
            pid,
            started: (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime),
        })
    }
}

#[cfg(target_os = "linux")]
fn process_key(pid: u32) -> Option<ProcessKey> {
    if pid == 0 {
        return None;
    }
    let bytes = read_bounded(Path::new(&format!("/proc/{pid}/stat")), 4_096)?;
    let stat = std::str::from_utf8(&bytes).ok()?;
    let fields = stat.rsplit_once(')')?.1;
    Some(ProcessKey {
        pid,
        started: fields.split_ascii_whitespace().nth(19)?.parse().ok()?,
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn process_key(_: u32) -> Option<ProcessKey> {
    None
}

#[cfg(windows)]
fn platform_directory(pid: u32, cancel: &AtomicBool) -> Option<PathBuf> {
    use std::{
        io::Read,
        os::windows::{io::AsRawHandle, process::CommandExt},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_BROKEN_PIPE, GetLastError, HANDLE},
        System::{Pipes::PeekNamedPipe, Threading::CREATE_NO_WINDOW},
    };

    let system_root = PathBuf::from(std::env::var_os("SystemRoot")?);
    if !system_root.is_absolute() {
        return None;
    }
    let powershell = system_root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
try {{
    $process = Get-CimInstance -ClassName Win32_Process -Filter 'ProcessId = {pid}' -Property Name,CommandLine -OperationTimeoutSec 1 -ErrorAction Stop
    if ($null -ne $process -and ($process.Name -ieq 'java.exe' -or $process.Name -ieq 'javaw.exe')) {{
        [Console]::Out.Write([string]$process.CommandLine)
    }}
}} catch {{}}
"#
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut child = Command::new(powershell)
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let result = (|| {
        let mut stdout = child.stdout.take()?;
        let handle = stdout.as_raw_handle() as HANDLE;
        let mut output = CommandBytes(Vec::with_capacity(MAX_COMMAND_BYTES + 1));
        loop {
            if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
                return None;
            }
            let status = child.try_wait().ok()?;
            let mut available = 0;
            let readable = unsafe {
                PeekNamedPipe(
                    handle,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut available,
                    std::ptr::null_mut(),
                )
            };
            if readable == 0 {
                if unsafe { GetLastError() } != ERROR_BROKEN_PIPE {
                    return None;
                }
                if status.is_some_and(|value| value.success()) {
                    break;
                }
                if status.is_some() {
                    return None;
                }
            } else if available > 0 {
                let mut chunk = [0_u8; 4_096];
                let limit = (available as usize).min(chunk.len());
                let read = stdout.read(&mut chunk[..limit]).ok()?;
                if output.0.len() + read > MAX_COMMAND_BYTES {
                    chunk.fill(0);
                    return None;
                }
                output.0.extend_from_slice(&chunk[..read]);
                chunk.fill(0);
                continue;
            } else if let Some(status) = status {
                if !status.success() {
                    return None;
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        windows_game_directory(std::str::from_utf8(&output.0).ok()?)
    })();
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
    }
    let _ = child.wait();
    result
}

#[cfg(target_os = "linux")]
fn platform_directory(pid: u32, cancel: &AtomicBool) -> Option<PathBuf> {
    let root = PathBuf::from(format!("/proc/{pid}"));
    let image = std::fs::read_link(root.join("exe")).ok()?;
    let name = image.file_name()?.to_str()?;
    if !crate::installed_games::is_shared_runtime(name) || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let bytes = CommandBytes(read_bounded(&root.join("cmdline"), MAX_COMMAND_BYTES)?);
    if bytes.0.is_empty() || bytes.0.last() != Some(&0) {
        return None;
    }
    let mut argument = GameArgument::default();
    for (index, value) in bytes.0.split(|byte| *byte == 0).enumerate() {
        if index >= MAX_ARGUMENTS {
            return None;
        }
        argument.push(value).ok()?;
    }
    let directory = argument.finish().ok()?;
    let cwd = || std::fs::read_link(root.join("cwd")).ok();
    match directory {
        Some(path) if path.is_absolute() => Some(path),
        Some(path) => Some(cwd()?.join(path)),
        None => cwd(),
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn platform_directory(_: u32, _: &AtomicBool) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "linux")]
fn read_bounded(path: &Path, limit: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(limit + 1);
    std::fs::File::open(path)
        .ok()?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

struct CommandBytes(Vec<u8>);

impl Drop for CommandBytes {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

#[derive(Default)]
struct GameArgument {
    value: Option<Vec<u8>>,
    seen: bool,
    waiting: bool,
}

impl GameArgument {
    fn push(&mut self, token: &[u8]) -> Result<(), ()> {
        const FLAG: &[u8] = b"--gameDir";
        if self.waiting {
            if token.is_empty() || token.starts_with(b"--") || token.contains(&0) {
                return Err(());
            }
            self.value = Some(token.to_vec());
            self.waiting = false;
        } else if token.eq_ignore_ascii_case(FLAG) {
            if self.seen {
                return Err(());
            }
            self.seen = true;
            self.waiting = true;
        } else if token.len() > FLAG.len()
            && token[..FLAG.len()].eq_ignore_ascii_case(FLAG)
            && token[FLAG.len()] == b'='
        {
            if self.seen || token.len() == FLAG.len() + 1 || token.contains(&0) {
                return Err(());
            }
            self.seen = true;
            self.value = Some(token[FLAG.len() + 1..].to_vec());
        }
        Ok(())
    }

    fn finish(self) -> Result<Option<PathBuf>, ()> {
        if self.waiting {
            return Err(());
        }
        self.value
            .map(|bytes| {
                #[cfg(unix)]
                {
                    use std::os::unix::ffi::OsStringExt;
                    Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
                }
                #[cfg(not(unix))]
                {
                    String::from_utf8(bytes).map(PathBuf::from).map_err(|_| ())
                }
            })
            .transpose()
    }
}

#[cfg(any(windows, test))]
fn windows_game_directory(command: &str) -> Option<PathBuf> {
    if command.len() > MAX_COMMAND_BYTES || command.as_bytes().contains(&0) {
        return None;
    }
    let bytes = command.as_bytes();
    let mut cursor = 0;
    let mut count = 0;
    let mut token = CommandBytes(Vec::with_capacity(bytes.len()));
    let mut argument = GameArgument::default();
    while cursor < bytes.len() {
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor == bytes.len() {
            break;
        }
        count += 1;
        if count > MAX_ARGUMENTS {
            return None;
        }
        token.0.fill(0);
        token.0.clear();
        let mut quoted = false;
        while cursor < bytes.len() {
            if bytes[cursor].is_ascii_whitespace() && !quoted {
                break;
            }
            let mut slashes = 0;
            while cursor < bytes.len() && bytes[cursor] == b'\\' {
                slashes += 1;
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'"' {
                token.0.extend(std::iter::repeat_n(b'\\', slashes / 2));
                if slashes % 2 == 1 {
                    token.0.push(b'"');
                    cursor += 1;
                } else if quoted && bytes.get(cursor + 1) == Some(&b'"') {
                    token.0.push(b'"');
                    cursor += 2;
                } else {
                    quoted = !quoted;
                    cursor += 1;
                }
            } else {
                token.0.extend(std::iter::repeat_n(b'\\', slashes));
                if cursor == bytes.len() || (bytes[cursor].is_ascii_whitespace() && !quoted) {
                    break;
                }
                token.0.push(bytes[cursor]);
                cursor += 1;
            }
        }
        if quoted {
            return None;
        }
        argument.push(&token.0).ok()?;
    }
    argument.finish().ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_game_directory_parses_spaces_equals_and_unicode() {
        for (command, expected) in [
            (
                r#""C:\Java Runtime\bin\javaw.exe" --gameDir "C:\Games\Mod Pack" --username Test"#,
                r"C:\Games\Mod Pack",
            ),
            (r"javaw.exe --gameDir=C:\Games\Pack", r"C:\Games\Pack"),
            (
                r#"javaw.exe --gameDir="D:\Minecraft\Haytam's pack""#,
                r"D:\Minecraft\Haytam's pack",
            ),
            (
                r#"javaw.exe --gameDir "C:\Users\Haytam\Jeux été""#,
                r"C:\Users\Haytam\Jeux été",
            ),
            (
                r#"javaw.exe --gameDir "C:\Games\Pack\\""#,
                "C:\\Games\\Pack\\",
            ),
        ] {
            assert_eq!(
                windows_game_directory(command),
                Some(PathBuf::from(expected))
            );
        }
    }

    #[test]
    fn windows_game_directory_rejects_ambiguous_or_missing_values() {
        for command in [
            r"javaw.exe --gameDir",
            r"javaw.exe --gameDir --username Haytam",
            r#"javaw.exe --gameDir """#,
            r"javaw.exe --gameDir=",
            r#"javaw.exe --gameDir "C:\Games\Pack" --gameDir=C:\Other"#,
            r"javaw.exe --gameDir=C:\Games --GAMEDIR=C:\Other",
            r#"javaw.exe --gameDir "C:\Games\Unclosed"#,
            r"javaw.exe -DgameDir=C:\Games --gameDirectory C:\Other",
        ] {
            assert_eq!(windows_game_directory(command), None);
        }
    }

    #[test]
    fn parser_bounds_input_and_does_not_treat_escaped_quotes_as_flags() {
        assert!(windows_game_directory(&"x".repeat(MAX_COMMAND_BYTES + 1)).is_none());
        assert!(windows_game_directory(&"x ".repeat(MAX_ARGUMENTS + 1)).is_none());
        assert!(windows_game_directory("javaw.exe --gameDir C:\\Games\0junk").is_none());
        assert_eq!(
            windows_game_directory(
                r#"javaw.exe --description "quoted \"--gameDir\" text" --gameDir C:\Games\Pack"#
            ),
            Some(PathBuf::from(r"C:\Games\Pack"))
        );
    }

    #[test]
    fn separate_arguments_preserve_spaces_and_reject_duplicate_flags() {
        let mut argument = GameArgument::default();
        argument.push(b"java").unwrap();
        argument.push(b"--gameDir").unwrap();
        argument.push(b"/home/player/Mod Packs/Pack").unwrap();
        assert_eq!(
            argument.finish().unwrap(),
            Some(PathBuf::from("/home/player/Mod Packs/Pack"))
        );
        let mut duplicate = GameArgument::default();
        duplicate.push(b"--gameDir=/games/one").unwrap();
        assert!(duplicate.push(b"--gameDir").is_err());
    }

    #[test]
    fn cache_remembers_misses_bounds_entries_and_replaces_reused_pids() {
        let mut directory = JavaDirectory::default();
        for pid in 1..=40 {
            directory.remember(ProcessKey { pid, started: 1 }, None);
        }
        assert_eq!(directory.cache.len(), MAX_CACHED_PROCESSES);
        assert_eq!(directory.cache.front().unwrap().0.pid, 9);
        directory.remember(
            ProcessKey {
                pid: 40,
                started: 2,
            },
            Some(PathBuf::from("/games/new")),
        );
        assert_eq!(directory.cache.len(), MAX_CACHED_PROCESSES);
        assert_eq!(directory.cache.back().unwrap().0.started, 2);
        assert_eq!(
            directory
                .cache
                .iter()
                .filter(|(key, _)| key.pid == 40)
                .count(),
            1
        );
    }

    #[test]
    fn clearing_keeps_one_pending_worker_and_discards_its_late_result() {
        let mut directory = JavaDirectory::default();
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::sync_channel(1);
        directory.pending = Some(Pending {
            key: ProcessKey { pid: 7, started: 3 },
            cancel: cancel.clone(),
            receiver,
        });
        directory.clear();
        assert!(cancel.load(Ordering::Relaxed));
        assert!(directory.pending.is_some());
        sender.send(Some(PathBuf::from("/games/stale"))).unwrap();
        directory.collect();
        assert!(directory.pending.is_none());
        assert!(directory.cache.is_empty());
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn returning_to_a_cached_process_does_not_repeat_a_lookup() {
        let mut directory = JavaDirectory::default();
        let pid = std::process::id();
        let key = process_key(pid).unwrap();
        let path = std::env::temp_dir().join("bardwidth-cached-game");
        directory.remember(key, Some(path.clone()));
        directory.clear();
        assert_eq!(directory.poll(pid), Some(path));
        assert!(directory.pending.is_none());
        directory.remember(key, None);
        directory.clear();
        assert!(directory.poll(pid).is_none());
        assert!(directory.pending.is_none());
        assert_eq!(directory.cache.len(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_process_identity_is_stable_and_non_java_process_is_rejected() {
        let pid = std::process::id();
        let key = process_key(pid).unwrap();
        assert!(key.started > 0);
        assert!(process_key(pid) == Some(key));
        assert!(platform_directory(pid, &AtomicBool::new(false)).is_none());
        assert!(process_key(0).is_none());
    }
}
