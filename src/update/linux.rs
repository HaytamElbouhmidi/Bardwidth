//! Bardwidth v0.18.0 | Verified portable Linux updates with startup recovery.

#[path = "linux_package.rs"]
mod package;
#[path = "linux_transaction.rs"]
mod transaction;

use super::release;
use package::{BINARY, MARKER, invalid};
use std::{
    env,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use transaction::{Phase, RECOVERY, Transaction};

const WORKER: &str = "--bardwidth-linux-update-worker";
const VERIFY: &str = "--bardwidth-linux-update-verify";
const RESTORED: &str = "--bardwidth-linux-update-restored";
const SIGNAL: &[u8] = b"Bardwidth portable update v1\n";
const RECOVERED: &str = "The Linux update could not finish starting. The previous version has been restored. You can check for updates and try again.";
static STARTUP: Mutex<Option<PathBuf>> = Mutex::new(None);
static NOTICE: Mutex<Option<String>> = Mutex::new(None);

pub(super) struct Prepared {
    stage: TempDir,
}

/// Match the desktop file used by the package, portable installer or package migration.
pub(crate) fn desktop_id() -> &'static str {
    let Some(home) = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    else {
        return "bardwidth";
    };
    let root = home.join(".local/opt/Bardwidth");
    if transaction::uid() == 0 || env::current_exe().ok() != Some(root.join(BINARY)) {
        return "bardwidth";
    }
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.starts_with(&home))
        .unwrap_or_else(|| home.join(".local/share"));
    let applications = data.join("applications");
    let id = if applications.join("bardwidth-portable.desktop").is_file() {
        "bardwidth-portable"
    } else {
        "bardwidth"
    };
    // Older portable updaters replace only the files inside the app directory.
    // Refresh only the exact launcher previously created by our installer.
    let _ = refresh_launcher(&root, &applications.join(format!("{id}.desktop")));
    id
}

fn refresh_launcher(root: &Path, desktop: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let icon = root.join("docs/bardwidth.png");
    transaction::safe_parent(&icon)?;
    transaction::regular(&icon, 8 * 1024 * 1024)?;
    transaction::safe_parent(desktop)?;
    let directory = desktop
        .parent()
        .ok_or_else(|| invalid("Missing launcher directory."))?;
    transaction::directory(directory)?;
    transaction::regular(desktop, 16 * 1024)?;
    let Some(path) = root.to_str() else {
        return Ok(());
    };
    if path
        .chars()
        .any(|c| c.is_ascii_control() || matches!(c, '=' | '%'))
    {
        return Ok(());
    }
    let mut quoted = String::new();
    for c in path.chars() {
        if matches!(c, '\\' | '"' | '$' | '\u{60}') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    let old = include_str!("../../linux/bardwidth.desktop")
        .replace("Icon=bardwidth\n", "Icon=audio-x-generic\n")
        .replace(
            "Exec=bardwidth\n",
            &format!("Exec=\"{}/Bardwidth\"\n", quoted.replace('\\', "\\\\")),
        );
    if fs::read(desktop)? != old.as_bytes() {
        return Ok(());
    }
    let updated = old.replace(
        "Icon=audio-x-generic\n",
        &format!("Icon={}/docs/bardwidth.png\n", path.replace('\\', "\\\\")),
    );
    let mut staged = tempfile::NamedTempFile::new_in(directory)?;
    staged.write_all(updated.as_bytes())?;
    staged
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o644))?;
    staged.as_file().sync_all()?;
    if fs::read(desktop)? == old.as_bytes() {
        staged.persist(desktop).map_err(|e| e.error)?;
    }
    Ok(())
}

pub(super) fn preference_path() -> Option<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|path| path.join(".local/state"))
        })
        .map(|path| path.join("Bardwidth/update-checks.enabled"))
}

pub(super) fn packaged_installation() -> Result<bool, String> {
    let executable = env::current_exe()
        .map_err(|_| "The Linux installation directory could not be identified.".to_owned())?;
    if managed_path(&executable) {
        return Ok(true);
    }
    if !cfg!(all(target_arch = "x86_64", target_env = "gnu")) {
        return Err("Portable updates are available for Linux x86-64 GNU builds.".into());
    }
    if transaction::uid() == 0 {
        return Err(
            "Run the portable Linux application as your normal user to enable updates.".into(),
        );
    }
    portable_root(&executable, env!("CARGO_PKG_VERSION"))
        .map(|_| false)
        .map_err(|error| format!("Portable Linux updates are unavailable here. Install the current portable release in a writable folder owned by your user. {error}"))
}

fn managed_path(executable: &Path) -> bool {
    [
        "/usr", "/opt", "/app", "/snap", "/nix", "/var/lib", "/bin", "/sbin",
    ]
    .iter()
    .any(|root| executable.starts_with(root))
}

fn portable_root<'a>(executable: &'a Path, version: &str) -> io::Result<&'a Path> {
    if !executable.is_absolute()
        || executable.file_name().is_none_or(|name| name != BINARY)
        || managed_path(executable)
    {
        return Err(invalid(
            "This executable is not in a supported portable installation.",
        ));
    }
    transaction::safe_parent(executable)?;
    let root = executable
        .parent()
        .ok_or_else(|| invalid("The portable installation has no parent directory."))?;
    transaction::directory(root)?;
    transaction::regular(executable, package::file_limit(BINARY).unwrap())?;
    transaction::regular(&root.join(MARKER), 1024)?;
    if !package::marker_matches(&fs::read(root.join(MARKER))?, version) {
        return Err(invalid(
            "The portable installation marker does not match this version.",
        ));
    }
    let probe = tempfile::NamedTempFile::new_in(root)?;
    probe.as_file().sync_all()?;
    Ok(root)
}

pub(super) fn prepare(release: &release::Release) -> Result<Prepared, String> {
    if packaged_installation()? {
        return Err("This installation is managed by the Linux package manager.".into());
    }
    let prepare = || -> io::Result<Prepared> {
        let executable = env::current_exe()?;
        let root = portable_root(&executable, env!("CARGO_PKG_VERSION"))?;
        let _lock = transaction::lock(root)?;
        if !pending_stages(root)?.is_empty() {
            return Err(invalid(
                "A previous Linux update needs recovery. Close Bardwidth and run bardwidth-recovery from this folder.",
            ));
        }
        let stage = tempfile::Builder::new()
            .prefix(transaction::PREFIX)
            .rand_bytes(16)
            .tempdir_in(root)?;
        let archive = stage.path().join("update.tar.gz");
        release::download(release, &archive).map_err(io::Error::other)?;
        fs::create_dir(stage.path().join("new"))?;
        let files = package::unpack(&archive, &stage.path().join("new"), &release.version)?;
        fs::remove_file(archive)?;
        Transaction::create(stage.path(), &files)?;
        Ok(Prepared { stage })
    };
    prepare().map_err(|error| format!("The Linux update could not be prepared. {error}"))
}

impl Prepared {
    pub(super) fn restart(self) -> Result<(), String> {
        let restart = || -> io::Result<()> {
            let stage = self.stage.path();
            let root = transaction::stage_root(stage)?;
            let lock = transaction::lock(root)?;
            let transaction = Transaction::read(stage)?;
            if transaction.phase != Phase::Prepared {
                return Err(invalid("This Linux update is no longer ready to start."));
            }
            transaction.verify_originals(stage)?;
            transaction.install_helper(stage)?;
            let parent = Process::current()?;
            let root = root.to_owned();
            let stage = self.stage.keep();
            drop(lock);
            let spawn = Command::new(root.join(RECOVERY))
                .arg(WORKER)
                .arg(stage.file_name().unwrap())
                .arg(parent.pid.to_string())
                .arg(parent.started.to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            let mut worker = match spawn {
                Ok(child) => child,
                Err(error) => {
                    let _lock = transaction::lock(&root)?;
                    transaction.cleanup(&stage)?;
                    return Err(error);
                }
            };
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if signaled(&stage, "worker-ready") {
                    return Ok(());
                }
                if worker.try_wait()?.is_some() || Instant::now() >= deadline {
                    let _ = worker.kill();
                    let _ = worker.wait();
                    if let Ok(_lock) = transaction::lock(&root) {
                        let _ = transaction.cleanup(&stage);
                    }
                    return Err(invalid(
                        "The Linux recovery worker could not start. The current version is unchanged.",
                    ));
                }
                thread::sleep(Duration::from_millis(25));
            }
        };
        restart().map_err(|error| format!("The Linux update could not restart. {error}"))
    }
}

#[derive(Clone, Copy)]
struct Process {
    pid: u32,
    started: u64,
}

impl Process {
    fn current() -> io::Result<Self> {
        Self::read(std::process::id())?
            .ok_or_else(|| invalid("The Linux process identity is unavailable."))
    }

    fn read(pid: u32) -> io::Result<Option<Self>> {
        let data = match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(data) => data,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let (_, rest) = data
            .rsplit_once(") ")
            .ok_or_else(|| invalid("The Linux process identity is invalid."))?;
        let fields: Vec<_> = rest.split_ascii_whitespace().collect();
        if matches!(fields.first(), Some(&"Z" | &"X")) {
            return Ok(None);
        }
        let started = fields
            .get(19)
            .and_then(|value| value.parse().ok())
            .ok_or_else(|| invalid("The Linux process start time is invalid."))?;
        Ok(Some(Self { pid, started }))
    }

    fn running(self) -> io::Result<bool> {
        Ok(Self::read(self.pid)?.is_some_and(|current| current.started == self.started))
    }

    fn wait(self, timeout: Duration) -> io::Result<()> {
        let deadline = Instant::now() + timeout;
        while self.running()? {
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "The previous Linux process did not close.",
                ));
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

fn signal(stage: &Path, name: &str) -> io::Result<()> {
    transaction::stage_root(stage)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(stage.join(name))?;
    file.write_all(SIGNAL)?;
    file.sync_all()?;
    transaction::sync_directory(stage)
}

fn signaled(stage: &Path, name: &str) -> bool {
    let path = stage.join(name);
    transaction::regular(&path, SIGNAL.len() as u64).is_ok()
        && fs::read(path).is_ok_and(|bytes| bytes == SIGNAL)
}

fn monitor_startup(child: &mut Child, stage: &Path, timeout: Duration) -> io::Result<bool> {
    let deadline = Instant::now() + timeout;
    loop {
        if child.try_wait()?.is_some() || signaled(stage, "startup-failed") {
            return Ok(false);
        }
        if signaled(stage, "startup-confirmed") {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn worker(stage: &Path, parent: Process) -> io::Result<()> {
    let root = transaction::stage_root(stage)?.to_owned();
    transaction::safe_parent(&root.join(BINARY))?;
    let _lock = transaction::lock(&root)?;
    let mut transaction = Transaction::read(stage)?;
    if transaction.phase != Phase::Prepared {
        return Err(invalid(
            "The Linux worker found an update that was already started.",
        ));
    }
    transaction.verify_originals(stage)?;
    transaction.verify_helper(&root)?;
    signal(stage, "worker-ready")?;
    parent.wait(Duration::from_secs(30))?;
    if let Err(error) = transaction.apply(stage) {
        transaction.rollback(stage)?;
        launch_restored(&root)?;
        transaction.cleanup(stage)?;
        return Err(error);
    }
    let identity = Process::current()?;
    let replacement = Command::new(root.join(BINARY))
        .arg(VERIFY)
        .arg(stage.file_name().unwrap())
        .arg(identity.pid.to_string())
        .arg(identity.started.to_string())
        .stdin(Stdio::null())
        .spawn();
    if let Ok(mut replacement) = replacement {
        let confirmed = monitor_startup(&mut replacement, stage, Duration::from_secs(60));
        if matches!(confirmed, Ok(true)) {
            transaction.confirm(stage)?;
            transaction.cleanup(stage)?;
            return Ok(());
        }
        let _ = replacement.kill();
        replacement.wait()?;
    }
    transaction.rollback(stage)?;
    launch_restored(&root)?;
    transaction.cleanup(stage)
}

fn launch_restored(root: &Path) -> io::Result<()> {
    Command::new(root.join(BINARY))
        .arg(RESTORED)
        .stdin(Stdio::null())
        .spawn()?;
    Ok(())
}

fn pending_stages(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut stages = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(transaction::stage_name)
            && !transaction::missing(&entry.path().join(transaction::JOURNAL))
        {
            stages.push(entry.path());
            if stages.len() > 1 {
                return Err(invalid(
                    "Multiple Linux recovery records were found. Keep the portable folder intact and restore it from a known release.",
                ));
            }
        }
    }
    Ok(stages)
}

fn recover(root: &Path) -> io::Result<bool> {
    let stages = pending_stages(root)?;
    let Some(stage) = stages.first() else {
        return Ok(false);
    };
    let mut transaction = Transaction::read(stage)?;
    match transaction.phase {
        Phase::Prepared | Phase::Confirmed | Phase::RolledBack => {
            let restored = transaction.phase == Phase::RolledBack;
            transaction.cleanup(stage)?;
            Ok(restored)
        }
        Phase::AwaitingStartup if signaled(stage, "startup-confirmed") => {
            transaction.confirm(stage)?;
            transaction.cleanup(stage)?;
            Ok(false)
        }
        _ => {
            transaction.rollback(stage)?;
            transaction.cleanup(stage)?;
            Ok(true)
        }
    }
}

pub(crate) fn finish_restart() {
    let executable = match env::current_exe() {
        Ok(executable) => executable,
        Err(_) => return,
    };
    let Some(root) = executable.parent() else {
        return;
    };
    let helper = executable.file_name().is_some_and(|name| name == RECOVERY);
    let mut args = env::args_os().skip(1);
    let action = args.next();
    if action
        .as_deref()
        .is_some_and(|action| action == WORKER || action == VERIFY)
    {
        let result = parse_internal(root, &mut args).and_then(|(stage, parent)| {
            if action.as_deref() == Some(std::ffi::OsStr::new(WORKER)) {
                if !helper {
                    return Err(invalid(
                        "The Linux update worker must use its retained recovery executable.",
                    ));
                }
                worker(&stage, parent)?;
                std::process::exit(0);
            }
            if helper
                || executable.file_name().is_none_or(|name| name != BINARY)
                || !parent.running()?
            {
                return Err(invalid("The Linux update worker is no longer available."));
            }
            let transaction = Transaction::read(&stage)?;
            if transaction.phase != Phase::AwaitingStartup {
                return Err(invalid("The Linux update is not awaiting startup."));
            }
            transaction.verify_replacements(&stage)?;
            *STARTUP
                .lock()
                .map_err(|_| invalid("The Linux startup lock is unavailable."))? = Some(stage);
            Ok(())
        });
        if let Err(error) = result {
            eprintln!("Linux update recovery stopped. {error}");
            std::process::exit(1);
        }
        return;
    }
    if action.as_deref() == Some(std::ffi::OsStr::new(RESTORED)) {
        notice(RECOVERED);
        return;
    }
    if !helper && executable.file_name().is_none_or(|name| name != BINARY) {
        return;
    }
    if managed_path(&executable) {
        return;
    }
    if pending_stages(root).is_ok_and(|stages| stages.is_empty()) && !helper {
        return;
    }
    let result = transaction::safe_parent(&executable)
        .and_then(|()| transaction::lock(root))
        .and_then(|lock| {
            let restored = recover(root)?;
            if restored || helper {
                launch_restored(root)?;
                drop(lock);
                std::process::exit(0);
            }
            Ok(())
        });
    if let Err(error) = result {
        eprintln!("Linux update recovery stopped. {error}");
        std::process::exit(1);
    }
}

fn parse_internal(
    root: &Path,
    args: &mut impl Iterator<Item = OsString>,
) -> io::Result<(PathBuf, Process)> {
    let name = args
        .next()
        .and_then(|value| value.into_string().ok())
        .filter(|name| transaction::stage_name(name))
        .ok_or_else(|| invalid("The Linux recovery directory argument is invalid."))?;
    let pid = args
        .next()
        .and_then(|value| value.to_str()?.parse::<u32>().ok())
        .filter(|pid| *pid > 0 && *pid != std::process::id())
        .ok_or_else(|| invalid("The Linux parent process argument is invalid."))?;
    let started = args
        .next()
        .and_then(|value| value.to_str()?.parse::<u64>().ok())
        .filter(|started| *started > 0)
        .ok_or_else(|| invalid("The Linux process start argument is invalid."))?;
    if args.next().is_some() {
        return Err(invalid("The Linux recovery arguments are invalid."));
    }
    let stage = root.join(name);
    transaction::stage_root(&stage)?;
    Ok((stage, Process { pid, started }))
}

pub(crate) fn confirm_startup() -> Result<(), String> {
    let mut startup = STARTUP
        .lock()
        .map_err(|_| "The Linux startup confirmation lock is unavailable.".to_owned())?;
    let Some(stage) = startup.as_ref() else {
        return Ok(());
    };
    let transaction = Transaction::read(stage).map_err(|error| error.to_string())?;
    if transaction.phase != Phase::AwaitingStartup {
        return Err("The Linux update is no longer waiting for startup confirmation.".into());
    }
    transaction
        .verify_replacements(stage)
        .map_err(|error| error.to_string())?;
    signal(stage, "startup-confirmed").map_err(|error| error.to_string())?;
    *startup = None;
    Ok(())
}

pub(crate) fn recover_startup_failure() {
    if let Ok(startup) = STARTUP.lock()
        && let Some(stage) = startup.as_ref()
    {
        let _ = signal(stage, "startup-failed");
    }
}

fn notice(message: impl Into<String>) {
    if let Ok(mut notice) = NOTICE.lock() {
        *notice = Some(message.into());
    }
}

pub(super) fn take_startup_notice() -> Option<String> {
    NOTICE.lock().ok()?.take()
}

#[cfg(test)]
mod tests;
