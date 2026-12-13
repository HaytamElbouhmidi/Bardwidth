//! Bardwidth v0.14.0 | Stage, replace and restart the portable Windows build.

use super::{package, release};
use std::{
    collections::BTreeSet,
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

const PREFIX: &str = ".bardwidth-update-";
const PREVIOUS: &str = "previous.exe";
const RESTART: &str = "--bardwidth-restart";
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
        const REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

fn validate_path(path: &Path, directory: bool) -> io::Result<bool> {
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
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
    }
}

impl Prepared {
    pub(super) fn restart(self) -> Result<(), String> {
        self.apply(|exe, stage| {
            Command::new(exe)
                .arg(RESTART)
                .arg(std::process::id().to_string())
                .arg(stage.file_name().ok_or(io::ErrorKind::InvalidInput)?)
                .spawn()
                .map(drop)
        })
    }

    fn apply(mut self, launch: impl FnOnce(&Path, &Path) -> io::Result<()>) -> Result<(), String> {
        let stage = self.temp.path();
        let root = stage.parent().ok_or(UNWRITABLE)?;
        let backup = stage.join("backup");
        let ready = stage.join("new");
        let exe = root.join("Bardwidth.exe");
        let mut changed = Vec::new();
        // Update individual package files only. Keep unrelated user files and directories intact.
        self.files
            .sort_by_key(|name| name == Path::new("Bardwidth.exe"));
        let result = (|| -> io::Result<()> {
            if !validate_path(&exe, false)? {
                return Err(io::ErrorKind::NotFound.into());
            }
            fs::create_dir(&backup)?;
            let directories: BTreeSet<_> = self
                .files
                .iter()
                .filter_map(|path| path.parent())
                .filter(|path| !path.as_os_str().is_empty())
                .chain([Path::new("docs"), Path::new("vision")])
                .collect();
            for dir in directories {
                let destination = root.join(dir);
                if !validate_path(&destination, true)? {
                    fs::create_dir(&destination)?;
                }
                fs::create_dir(backup.join(dir))?;
            }
            for name in self.files {
                let target = root.join(&name);
                let source = ready.join(&name);
                if !validate_path(&source, false)? {
                    return Err(io::ErrorKind::NotFound.into());
                }
                let original = if validate_path(&target, false)? {
                    let old = if target == exe {
                        stage.join(PREVIOUS)
                    } else {
                        backup.join(&name)
                    };
                    fs::rename(&target, &old)?;
                    Some(old)
                } else {
                    None
                };
                changed.push((target.clone(), original));
                fs::rename(source, target)?;
            }
            launch(&exe, stage)
        })();
        if result.is_err() {
            let mut restored = true;
            for (target, original) in changed.into_iter().rev() {
                restored &= match original {
                    Some(old) => fs::rename(old, target).is_ok(),
                    None => match fs::remove_file(target) {
                        Ok(()) => true,
                        Err(error) => error.kind() == io::ErrorKind::NotFound,
                    },
                };
            }
            if !restored {
                let saved = self.temp.keep();
                return Err(format!(
                    "The update stopped. Backup files are in {}. Extract the Windows ZIP again if needed.",
                    saved.display()
                ));
            }
            return Err("Could not replace the app. Close other copies, check folder permissions and try again.".into());
        }
        // Windows keeps the previous executable mapped until this instance exits.
        // The new process removes that one remaining file after waiting for us.
        let _ = fs::remove_dir_all(backup);
        let _ = fs::remove_dir_all(ready);
        Ok(())
    }
}

#[cfg(windows)]
pub(crate) fn finish_restart() {
    finish_restart_args(env::args_os().skip(1));
}

#[cfg(windows)]
fn finish_restart_args(mut args: impl Iterator<Item = std::ffi::OsString>) {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    if args.next().as_deref() != Some(std::ffi::OsStr::new(RESTART)) {
        return;
    }
    let Some(pid) = args.next().and_then(|v| v.to_str()?.parse::<u32>().ok()) else {
        return;
    };
    let Some(name) = args.next().and_then(|s| s.into_string().ok()) else {
        return;
    };
    if !name
        .strip_prefix(PREFIX)
        .is_some_and(|v| v.len() == 16 && v.bytes().all(|b| b.is_ascii_alphanumeric()))
        || pid == std::process::id()
        || args.next().is_some()
    {
        return;
    }
    // The old engine flushes its library and releases the single-writer lock on exit.
    // SAFETY: A valid process handle is only waited on and then closed exactly once.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !handle.is_null() {
            let wait = WaitForSingleObject(handle, 30_000);
            CloseHandle(handle);
            if wait != WAIT_OBJECT_0 {
                return;
            }
        }
    }
    if let Ok(exe) = env::current_exe()
        && let Some(root) = exe.parent()
    {
        let stage = root.join(name);
        if matches!(validate_path(&stage, true), Ok(true)) {
            let previous = stage.join(PREVIOUS);
            if matches!(validate_path(&previous, false), Ok(true)) {
                let _ = fs::remove_file(previous);
            }
            let _ = fs::remove_dir(stage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        const TEST: &str =
            "update::install::tests::swaps_a_running_executable_and_starts_its_replacement";
        const STAGE: &str = "BARDWIDTH_TEST_INSTALL_DIR";
        const REPLACED: &str = "BARDWIDTH_TEST_RESTARTED";
        let exe = env::current_exe().unwrap();
        let Some(dir) = env::var_os(STAGE) else {
            let root = tempfile::tempdir().unwrap();
            let copy = root.path().join("Bardwidth.exe");
            fs::copy(exe, &copy).unwrap();
            let status = Command::new(copy)
                .args(["--exact", TEST])
                .env(STAGE, root.path())
                .env_remove(REPLACED)
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(fs::read(root.path().join("restarted")).unwrap(), b"Updated");
            return;
        };
        let root = Path::new(&dir);
        assert_eq!(
            exe.canonicalize().unwrap(),
            root.join("Bardwidth.exe").canonicalize().unwrap()
        );
        if env::var_os(REPLACED).is_some() {
            fs::copy(root.join("README.md"), root.join("restarted")).unwrap();
            return;
        }
        let prepared = fixture(root);
        fs::copy(&exe, prepared.temp.path().join("new/Bardwidth.exe")).unwrap();
        prepared
            .apply(|binary, _| {
                let status = Command::new(binary)
                    .args(["--exact", TEST])
                    .env(REPLACED, "1")
                    .status()?;
                assert!(status.success());
                Ok(())
            })
            .unwrap();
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
