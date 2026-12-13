//! Bardwidth v0.16.0 | Stage Windows updates and confirm a rendered UI before committing.

#[cfg(windows)]
use super::transaction;
use super::{
    package, release,
    transaction::{Phase, Transaction},
};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

pub(super) const PREFIX: &str = ".bardwidth-update-";
pub(super) const PREVIOUS: &str = "previous.exe";
const RESTART: &str = "--bardwidth-restart";
#[cfg(windows)]
const WORKER: &str = "--bardwidth-update-worker";
#[cfg(windows)]
const VERIFY: &str = "--bardwidth-verify-update";
#[cfg(windows)]
const RESTORED: &str = "--bardwidth-restored-update";
const UNWRITABLE: &str = "Bardwidth needs a writable folder. Extract the Windows ZIP into a folder you own, then try again.";

/// Staging inside the installation directory keeps every rename on the same volume.
pub(super) struct Prepared {
    temp: TempDir,
    files: Vec<PathBuf>,
}

pub(super) fn prepare(release: &release::Release) -> Result<Prepared, String> {
    if super::packaged_installation()? {
        return Err(
            "Update this packaged installation through Microsoft Store or its package provider."
                .into(),
        );
    }
    let executable = env::current_exe().map_err(|_| UNWRITABLE)?;
    if !executable
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("Bardwidth.exe"))
    {
        return Err("Keep the name Bardwidth.exe to update in place.".into());
    }
    let root = executable.parent().ok_or(UNWRITABLE)?;
    let temp = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(16)
        .tempdir_in(root)
        .map_err(|_| UNWRITABLE)?;
    let archive = temp.path().join("update.zip");
    release::download(release, &archive)?;
    let new = temp.path().join("new");
    fs::create_dir(&new).map_err(|_| UNWRITABLE)?;
    let files = package::unpack(&archive, &new)?;
    if release.includes_runtime {
        package::require_runtime(&files)?;
    }
    fs::remove_file(archive).map_err(|_| UNWRITABLE)?;
    Ok(Prepared { temp, files })
}

fn redirected(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

pub(super) fn validate_path(path: &Path, directory: bool) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta)
            if !redirected(&meta)
                && (if directory {
                    meta.is_dir()
                } else {
                    meta.is_file()
                }) =>
        {
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
    }
}

impl Prepared {
    pub(super) fn restart(self) -> Result<(), String> {
        #[cfg(windows)]
        {
            self.start_worker()
        }
        #[cfg(not(windows))]
        {
            self.apply(|exe, stage| {
                Command::new(exe)
                    .arg(RESTART)
                    .arg(std::process::id().to_string())
                    .arg(stage.file_name().ok_or(io::ErrorKind::InvalidInput)?)
                    .spawn()
                    .map(drop)
            })
        }
    }

    #[cfg(windows)]
    fn start_worker(self) -> Result<(), String> {
        use std::{
            thread,
            time::{Duration, Instant},
        };
        let stage = self.temp.path().to_path_buf();
        let root = stage.parent().ok_or(UNWRITABLE)?;
        let lock = transaction::lock(root).map_err(
            |_| "Another update is already running. Wait for it to finish before trying again.",
        )?;
        if !transaction::pending(root)
            .map_err(|error| error.to_string())?
            .is_empty()
        {
            return Err(
                "A previous update needs recovery. Restart Bardwidth before trying again.".into(),
            );
        }
        let transaction =
            Transaction::create(&stage, &self.files).map_err(|error| error.to_string())?;
        let executable = transaction
            .copy_recovery(&stage)
            .map_err(|error| error.to_string())?;
        let mut child = Command::new(executable)
            .arg(WORKER)
            .arg(std::process::id().to_string())
            .arg(stage.file_name().ok_or(UNWRITABLE)?)
            .spawn()
            .map_err(
                |_| "The update recovery process could not start. The current app has been kept.",
            )?;
        let stage = self.temp.keep();
        drop(lock);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if matches!(validate_path(&stage.join("worker-ready"), false), Ok(true)) {
                return Ok(());
            }
            if child
                .try_wait()
                .map_err(|error| error.to_string())?
                .is_some()
            {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
        let _ = child.wait();
        if let Ok(_lock) = transaction::lock(root)
            && let Ok(mut transaction) = Transaction::read(&stage)
            && transaction.phase == Phase::Prepared
            && transaction.rollback(&stage).is_ok()
        {
            let _ = transaction.cleanup(&stage);
        }
        Err("The update recovery process did not become ready. The current app has been kept. Restart Bardwidth before trying again.".into())
    }

    #[cfg(any(test, not(windows)))]
    fn apply(self, launch: impl FnOnce(&Path, &Path) -> io::Result<()>) -> Result<(), String> {
        let stage = self.temp.path();
        let root = stage.parent().ok_or(UNWRITABLE)?;
        let mut transaction =
            Transaction::create(stage, &self.files).map_err(|error| error.to_string())?;
        if transaction
            .apply(stage)
            .and_then(|()| launch(&root.join("Bardwidth.exe"), stage))
            .is_err()
        {
            if transaction.rollback(stage).is_err() {
                let saved = self.temp.keep();
                return Err(format!(
                    "The update stopped. Recovery files are in {}. Run Bardwidth-recovery.exe or extract the official Windows ZIP again.",
                    saved.display()
                ));
            }
            return Err("Could not replace the app. Close other copies, check folder permissions and try again.".into());
        }
        let _ = self.temp.keep();
        Ok(())
    }
}

#[cfg(windows)]
#[derive(Clone)]
struct Startup {
    stage: PathBuf,
    worker: Option<u32>,
}

#[cfg(windows)]
static STARTUP: std::sync::Mutex<Option<Startup>> = std::sync::Mutex::new(None);
#[cfg(windows)]
static NOTICE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg(windows)]
fn notice(message: impl Into<String>) {
    if let Ok(mut notice) = NOTICE.lock() {
        *notice = Some(message.into());
    }
}

#[cfg(windows)]
pub(crate) fn take_startup_notice() -> Option<String> {
    NOTICE.lock().ok()?.take()
}

#[cfg(windows)]
fn wait_parent(pid: u32) -> io::Result<()> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    if pid == 0 || pid == std::process::id() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // The old engine flushes its library and releases the single-writer lock on exit.
    // SAFETY: A valid process handle is only waited on and then closed exactly once.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            let error = io::Error::last_os_error();
            // ERROR_INVALID_PARAMETER means the previous process has already exited.
            return if error.raw_os_error() == Some(87) {
                Ok(())
            } else {
                Err(error)
            };
        }
        let wait = WaitForSingleObject(handle, 30_000);
        CloseHandle(handle);
        if wait == WAIT_OBJECT_0 {
            Ok(())
        } else {
            Err(io::ErrorKind::TimedOut.into())
        }
    }
}

#[cfg(windows)]
fn marker(stage: &Path, name: &str) -> io::Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(stage.join(name))?;
    file.write_all(b"Bardwidth v0.16.0\n")?;
    file.sync_all()
}

#[cfg(windows)]
fn launch_restored(root: &Path, stage: &Path) -> io::Result<()> {
    Command::new(root.join("Bardwidth.exe"))
        .arg(RESTORED)
        .arg(std::process::id().to_string())
        .arg(stage.file_name().ok_or(io::ErrorKind::InvalidInput)?)
        .spawn()
        .map(drop)
}

fn supervise_startup(
    stage: &Path,
    replacement: &mut std::process::Child,
    timeout: std::time::Duration,
) -> io::Result<bool> {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let confirmed =
        || Transaction::read(stage).is_ok_and(|journal| journal.phase == Phase::Confirmed);
    let deadline = Instant::now() + timeout;
    loop {
        if confirmed() {
            return Ok(true);
        }
        if replacement.try_wait()?.is_some() {
            return Ok(confirmed());
        }
        if Instant::now() >= deadline
            || matches!(
                validate_path(&stage.join("startup-failed"), false),
                Ok(true)
            )
        {
            if confirmed() {
                return Ok(true);
            }
            replacement.kill()?;
            replacement.wait()?;
            return Ok(confirmed());
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(windows)]
fn run_worker(root: &Path, stage: &Path, parent: u32) -> io::Result<()> {
    let lock = transaction::lock(root)?;
    let mut transaction = Transaction::read(stage)?;
    if transaction.phase != Phase::Prepared {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    transaction.copy_recovery(stage)?;
    marker(stage, "worker-ready")?;
    wait_parent(parent)?;
    let start = transaction.apply(stage).and_then(|()| {
        Command::new(root.join("Bardwidth.exe"))
            .arg(VERIFY)
            .arg(std::process::id().to_string())
            .arg(stage.file_name().ok_or(io::ErrorKind::InvalidInput)?)
            .spawn()
    });
    if let Ok(mut replacement) = start
        && supervise_startup(stage, &mut replacement, std::time::Duration::from_secs(120))?
    {
        return Ok(());
    }
    transaction = Transaction::read(stage)?;
    if transaction.phase == Phase::Confirmed {
        return Ok(());
    }
    transaction.rollback(stage)?;
    drop(lock);
    launch_restored(root, stage)
}

#[cfg(windows)]
fn recovery_error(error: &io::Error, root: &Path) {
    let message = format!(
        "Update recovery could not finish: {error}. The previous files are retained in {}. Run Bardwidth-recovery.exe again or extract the official Windows ZIP into this folder.",
        root.display()
    );
    notice(message.clone());
    rfd::MessageDialog::new()
        .set_title("Bardwidth update recovery")
        .set_description(message)
        .set_level(rfd::MessageLevel::Error)
        .show();
}

#[cfg(windows)]
fn recover_interrupted(root: &Path, recovery_executable: bool) {
    let lock = match transaction::lock(root) {
        Ok(lock) => lock,
        Err(error) => {
            if recovery_executable {
                recovery_error(&error, root);
                std::process::exit(1);
            }
            if error.kind() == io::ErrorKind::WouldBlock {
                // Only the worker's verified replacement may start while files are changing.
                std::process::exit(0);
            }
            return;
        }
    };
    let result = (|| -> io::Result<bool> {
        let stages = transaction::pending(root)?;
        if stages.len() > 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "More than one update recovery record was found",
            ));
        }
        for stage in stages {
            let mut transaction = Transaction::read(&stage)?;
            match transaction.phase {
                Phase::Confirmed | Phase::RolledBack => {
                    if transaction.phase == Phase::RolledBack {
                        notice(
                            "The previous version was restored because the update did not finish starting. Your library has been kept.",
                        );
                    }
                    if recovery_executable {
                        drop(lock);
                        launch_restored(root, &stage)?;
                        return Ok(true);
                    }
                    let _ = transaction.cleanup(&stage);
                }
                _ => {
                    transaction.rollback(&stage)?;
                    drop(lock);
                    launch_restored(root, &stage)?;
                    return Ok(true);
                }
            }
        }
        if recovery_executable {
            drop(lock);
            Command::new(root.join("Bardwidth.exe")).spawn()?;
            return Ok(true);
        }
        Ok(false)
    })();
    match result {
        Ok(true) => std::process::exit(0),
        Err(error) => {
            recovery_error(&error, root);
            if recovery_executable {
                std::process::exit(1);
            }
        }
        Ok(false) => {}
    }
}

#[cfg(windows)]
pub(crate) fn finish_restart() {
    finish_restart_args(env::args_os().skip(1));
}

#[cfg(windows)]
fn finish_restart_args(mut args: impl Iterator<Item = std::ffi::OsString>) {
    let Ok(exe) = env::current_exe() else {
        return;
    };
    let Some(root) = exe.parent() else {
        return;
    };
    let recovery_executable = exe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(transaction::RECOVERY));
    let Some(action) = args.next() else {
        recover_interrupted(root, recovery_executable);
        return;
    };
    let action = action.to_str().unwrap_or_default();
    if !matches!(action, RESTART | WORKER | VERIFY | RESTORED) {
        return;
    }
    let Some(pid) = args
        .next()
        .and_then(|value| value.to_str()?.parse::<u32>().ok())
        .filter(|pid| *pid > 0 && *pid != std::process::id())
    else {
        return;
    };
    let Some(name) = args
        .next()
        .and_then(|name| name.into_string().ok())
        .filter(|name| transaction::stage_name(name))
    else {
        return;
    };
    if args.next().is_some() {
        return;
    }
    let stage = root.join(name);
    if !matches!(validate_path(&stage, true), Ok(true)) {
        return;
    }
    match action {
        WORKER if recovery_executable => {
            if let Err(error) = run_worker(root, &stage, pid) {
                recovery_error(&error, root);
                std::process::exit(1);
            }
            std::process::exit(0);
        }
        VERIFY if !recovery_executable => {
            if Transaction::read(&stage)
                .is_ok_and(|journal| journal.phase == Phase::AwaitingStartup)
                && let Ok(mut startup) = STARTUP.lock()
            {
                *startup = Some(Startup {
                    stage,
                    worker: Some(pid),
                });
            }
        }
        RESTART | RESTORED if !recovery_executable => {
            if wait_parent(pid).is_err() {
                return;
            }
            if let Ok(transaction) = Transaction::read(&stage) {
                match transaction.phase {
                    Phase::Confirmed | Phase::RolledBack => {
                        if transaction.phase == Phase::RolledBack {
                            notice(
                                "The previous version was restored because the update did not finish starting. Your library has been kept.",
                            );
                        }
                        let _ = transaction.cleanup(&stage);
                    }
                    _ => recover_interrupted(root, false),
                }
            } else if action == RESTART
                && matches!(
                    validate_path(&stage.join(transaction::JOURNAL), false),
                    Ok(false)
                )
                && let Ok(mut startup) = STARTUP.lock()
            {
                // Older versions cannot retain a full transaction. Keep their previous exe until the UI renders.
                *startup = Some(Startup {
                    stage,
                    worker: None,
                });
            }
        }
        _ => {}
    }
}

/// Call after at least one completed UI frame, after constructing the engine and app.
#[cfg(windows)]
pub(crate) fn confirm_startup() -> Result<(), String> {
    let mut startup = STARTUP
        .lock()
        .map_err(|_| "The update confirmation lock is unavailable.")?;
    let Some(pending) = startup.as_ref() else {
        return Ok(());
    };
    if !matches!(validate_path(&pending.stage, true), Ok(true)) {
        return Err("The update recovery folder changed before confirmation. Previous files have been retained.".into());
    }
    if let Some(worker) = pending.worker {
        let mut transaction =
            Transaction::read(&pending.stage).map_err(|error| error.to_string())?;
        transaction
            .confirm(&pending.stage)
            .map_err(|error| error.to_string())?;
        let stage = pending.stage.clone();
        std::thread::spawn(move || {
            if wait_parent(worker).is_ok()
                && let Ok(transaction) = Transaction::read(&stage)
            {
                let _ = transaction.cleanup(&stage);
            }
        });
    } else {
        let previous = pending.stage.join(PREVIOUS);
        if matches!(validate_path(&previous, false), Ok(true)) {
            let _ = fs::remove_file(previous);
        }
        let _ = fs::remove_dir(&pending.stage);
    }
    *startup = None;
    Ok(())
}

#[cfg(windows)]
pub(crate) fn recover_startup_failure() {
    if let Ok(startup) = STARTUP.lock()
        && let Some(pending) = startup.as_ref()
        && pending.worker.is_some()
    {
        let _ = marker(&pending.stage, "startup-failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_startup_requires_confirmation_and_recovers_exit_or_hang() {
        const TEST: &str = "update::install::tests::replacement_startup_requires_confirmation_and_recovers_exit_or_hang";
        const ROLE: &str = "BARDWIDTH_TEST_STARTUP_ROLE";
        const STAGE: &str = "BARDWIDTH_TEST_STARTUP_STAGE";
        if let Ok(role) = env::var(ROLE) {
            match role.as_str() {
                "confirmed" => {
                    let stage = PathBuf::from(env::var_os(STAGE).unwrap());
                    Transaction::read(&stage).unwrap().confirm(&stage).unwrap();
                }
                "failed" => std::process::exit(31),
                "hung" => std::thread::sleep(std::time::Duration::from_secs(20)),
                _ => panic!("Unexpected startup fixture role"),
            }
            return;
        }
        for role in ["failed", "hung", "confirmed"] {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path();
            fs::write(root.join("Bardwidth.exe"), b"Original").unwrap();
            let prepared = fixture(root);
            let stage = prepared.temp.path();
            let mut transaction = Transaction::create(stage, &prepared.files).unwrap();
            transaction.apply(stage).unwrap();
            let mut replacement = Command::new(env::current_exe().unwrap())
                .args(["--exact", TEST])
                .env(ROLE, role)
                .env(STAGE, stage)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let timeout = if role == "hung" { 200 } else { 10_000 };
            let confirmed = supervise_startup(
                stage,
                &mut replacement,
                std::time::Duration::from_millis(timeout),
            )
            .unwrap();
            assert_eq!(confirmed, role == "confirmed");
            replacement.wait().unwrap();
            if confirmed {
                assert!(stage.join(PREVIOUS).is_file());
            } else {
                Transaction::read(stage).unwrap().rollback(stage).unwrap();
                assert_eq!(fs::read(root.join("Bardwidth.exe")).unwrap(), b"Original");
                assert_eq!(fs::read(root.join("README.md")).unwrap(), b"Original");
            }
        }
    }

    fn fixture(root: &Path) -> Prepared {
        let temp = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(16)
            .tempdir_in(root)
            .unwrap();
        fs::create_dir_all(temp.path().join("new/docs")).unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(root.join("docs/mine.txt"), b"User file").unwrap();
        fs::write(root.join("README.md"), b"Original").unwrap();
        let files = ["Bardwidth.exe", "README.md", "docs/menu.png"].map(PathBuf::from);
        for name in &files {
            fs::write(temp.path().join("new").join(name), b"Updated").unwrap();
        }
        Prepared {
            temp,
            files: files.to_vec(),
        }
    }

    #[test]
    fn install_preserves_unrelated_files_and_restores_on_launch_failure() {
        for fail in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            fs::write(root.join("Bardwidth.exe"), b"Original").unwrap();
            let result = fixture(root).apply(|exe, _| {
                assert_eq!(fs::read(exe)?, b"Updated");
                if fail {
                    Err(io::ErrorKind::PermissionDenied.into())
                } else {
                    Ok(())
                }
            });
            assert_eq!(result.is_err(), fail);
            let expected: &[u8] = if fail { b"Original" } else { b"Updated" };
            for name in ["README.md", "Bardwidth.exe"] {
                assert_eq!(fs::read(root.join(name)).unwrap(), expected);
            }
            assert_eq!(root.join("docs/menu.png").exists(), !fail);
            assert_eq!(fs::read(root.join("docs/mine.txt")).unwrap(), b"User file");
        }
    }

    #[test]
    fn full_install_rolls_back_runtime_and_licenses_with_the_application() {
        for fail in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            fs::write(root.join("Bardwidth.exe"), b"Original").unwrap();
            fs::create_dir(root.join("runtime")).unwrap();
            fs::write(root.join("runtime/components.json"), b"Original manifest").unwrap();
            fs::write(root.join("runtime/node-24.0.0.exe"), b"Old helper").unwrap();
            let mut prepared = fixture(root);
            for directory in ["runtime", "licenses"] {
                fs::create_dir(prepared.temp.path().join("new").join(directory)).unwrap();
            }
            for file in [
                "runtime/components.json",
                "runtime/node-25.0.0.exe",
                "licenses/Node-LICENSE.txt",
            ] {
                fs::write(prepared.temp.path().join("new").join(file), b"Updated").unwrap();
                prepared.files.push(PathBuf::from(file));
            }
            let result = prepared.apply(|exe, _| {
                assert_eq!(fs::read(exe)?, b"Updated");
                assert_eq!(fs::read(root.join("runtime/node-25.0.0.exe"))?, b"Updated");
                if fail {
                    Err(io::ErrorKind::PermissionDenied.into())
                } else {
                    Ok(())
                }
            });
            assert_eq!(result.is_err(), fail);
            assert_eq!(
                fs::read(root.join("runtime/node-24.0.0.exe")).unwrap(),
                b"Old helper"
            );
            assert_eq!(root.join("runtime/node-25.0.0.exe").exists(), !fail);
            assert_eq!(root.join("licenses/Node-LICENSE.txt").exists(), !fail);
            let expected: &[u8] = if fail {
                b"Original manifest"
            } else {
                b"Updated"
            };
            assert_eq!(
                fs::read(root.join("runtime/components.json")).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn swaps_a_running_executable_and_starts_its_replacement() {
        use std::{
            thread,
            time::{Duration, Instant},
        };

        struct Running(std::process::Child);
        impl Drop for Running {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let source = root.join("replacement_fixture.rs");
        fs::write(
            &source,
            r#"// Bardwidth v0.16.0 | Small mapped-executable update fixture.
fn main() {
    let root = std::path::PathBuf::from(std::env::args_os().nth(1).unwrap());
    if std::env::args_os().nth(2).unwrap() == "original" {
        std::fs::write(root.join("ready"), b"Ready").unwrap();
        while !root.join("exit").exists() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    } else {
        std::fs::copy(root.join("README.md"), root.join("restarted")).unwrap();
    }
}
"#,
        )
        .unwrap();
        let executable = root.join("Bardwidth.exe");
        // The full debug test harness can exceed the production package limit.
        // Compile a bounded fixture without weakening that limit for tests.
        let compiler = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let compiled = Command::new(compiler)
            .args(["--edition=2024", "-C", "opt-level=2", "-C", "debuginfo=0"])
            .arg(&source)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "Could not build the update fixture: {}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let mut original = Running(
            Command::new(&executable)
                .arg(root)
                .arg("original")
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while !root.join("ready").exists() {
            assert!(original.0.try_wait().unwrap().is_none());
            assert!(
                Instant::now() < deadline,
                "The update fixture did not start"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let prepared = fixture(root);
        fs::copy(&executable, prepared.temp.path().join("new/Bardwidth.exe")).unwrap();
        prepared
            .apply(|binary, _| {
                assert!(original.0.try_wait()?.is_none());
                let status = Command::new(binary).arg(root).arg("replacement").status()?;
                assert!(status.success());
                Ok(())
            })
            .unwrap();
        assert_eq!(fs::read(root.join("restarted")).unwrap(), b"Updated");
        fs::write(root.join("exit"), b"Exit").unwrap();
        assert!(original.0.wait().unwrap().success());
    }

    #[cfg(windows)]
    #[test]
    fn restart_handoff_waits_for_saved_state_and_cleans_previous_executable() {
        use std::{
            ffi::OsString,
            process::Child,
            thread,
            time::{Duration, Instant},
        };

        const TEST: &str = "update::install::tests::restart_handoff_waits_for_saved_state_and_cleans_previous_executable";
        const ROOT: &str = "BARDWIDTH_TEST_HANDOFF_ROOT";
        const ROLE: &str = "BARDWIDTH_TEST_HANDOFF_ROLE";
        const PARENT: &str = "BARDWIDTH_TEST_HANDOFF_PARENT";
        const STAGE: &str = "BARDWIDTH_TEST_HANDOFF_STAGE";

        fn wait_file(path: &Path) {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !path.is_file() {
                assert!(Instant::now() < deadline, "Timed out waiting for {path:?}");
                thread::sleep(Duration::from_millis(10));
            }
        }

        fn wait_child(mut child: Child) {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(status) = child.try_wait().unwrap() {
                    assert!(status.success());
                    return;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("The update handoff process did not finish");
                }
                thread::sleep(Duration::from_millis(10));
            }
        }

        if let Some(root) = env::var_os(ROOT).map(PathBuf::from) {
            if env::var(ROLE).as_deref() == Ok("previous") {
                let lock = fs::File::create(root.join("library.lock")).unwrap();
                lock.try_lock().unwrap();
                fs::write(root.join("previous-ready"), b"Ready").unwrap();
                wait_file(&root.join("exit-previous"));
                fs::write(root.join("library.json"), b"Saved session").unwrap();
                return;
            }

            let stage = env::var_os(STAGE).unwrap();
            fs::write(root.join("restart-ready"), b"Ready").unwrap();
            finish_restart_args(
                [
                    OsString::from(RESTART),
                    env::var_os(PARENT).unwrap(),
                    stage.clone(),
                ]
                .into_iter(),
            );
            let lock = fs::File::options()
                .write(true)
                .open(root.join("library.lock"))
                .unwrap();
            lock.try_lock().unwrap();
            assert_eq!(
                fs::read(root.join("library.json")).unwrap(),
                b"Saved session"
            );
            assert!(root.join(&stage).exists());
            confirm_startup().unwrap();
            assert!(!root.join(stage).exists());
            fs::write(root.join("restarted"), b"Complete").unwrap();
            return;
        }

        let root = tempfile::tempdir().unwrap();
        let stage = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(16)
            .tempdir_in(root.path())
            .unwrap();
        let stage = stage.keep();
        let current = env::current_exe().unwrap();
        let previous = stage.join(PREVIOUS);
        let replacement = root.path().join("Bardwidth.exe");
        fs::copy(&current, &previous).unwrap();
        fs::copy(current, &replacement).unwrap();
        let previous = Command::new(previous)
            .args(["--exact", TEST])
            .env(ROOT, root.path())
            .env(ROLE, "previous")
            .spawn()
            .unwrap();
        wait_file(&root.path().join("previous-ready"));
        let mut replacement = Command::new(replacement)
            .args(["--exact", TEST])
            .env(ROOT, root.path())
            .env(ROLE, "replacement")
            .env(PARENT, previous.id().to_string())
            .env(STAGE, stage.file_name().unwrap())
            .spawn()
            .unwrap();
        wait_file(&root.path().join("restart-ready"));
        thread::sleep(Duration::from_millis(100));
        assert!(replacement.try_wait().unwrap().is_none());
        assert!(!root.path().join("restarted").exists());
        fs::write(root.path().join("exit-previous"), b"Exit").unwrap();
        wait_child(previous);
        wait_child(replacement);
        assert_eq!(
            fs::read(root.path().join("restarted")).unwrap(),
            b"Complete"
        );
    }

    #[test]
    fn partial_install_is_rolled_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("Bardwidth.exe"), b"Original").unwrap();
        let prepared = fixture(root);
        fs::remove_file(prepared.temp.path().join("new/docs/menu.png")).unwrap();
        assert!(
            prepared
                .apply(|_, _| panic!("bad package must never launch"))
                .is_err()
        );
        assert_eq!(fs::read(root.join("README.md")).unwrap(), b"Original");
    }

    #[cfg(unix)]
    #[test]
    fn linked_destination_directory_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("Bardwidth.exe"), b"Original").unwrap();
        let prepared = fixture(root);
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(other.path(), root.join("vision")).unwrap();
        assert!(
            prepared
                .apply(|_, _| panic!("linked directory must not launch"))
                .is_err()
        );
    }
}
