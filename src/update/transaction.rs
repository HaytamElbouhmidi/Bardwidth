//! Bardwidth v0.16.0 | Recoverable Windows replacements with retained, verified originals.

use super::{
    install::{PREFIX, PREVIOUS, validate_path},
    package,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub(super) const RECOVERY: &str = "Bardwidth-recovery.exe";
pub(super) const JOURNAL: &str = "transaction.json";
const MAX_JOURNAL_BYTES: u64 = 128 * 1024;
const MAX_FILES: usize = 128;
const MAX_TOTAL_BYTES: u64 = 384 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Phase {
    Prepared,
    Applying,
    AwaitingStartup,
    Confirmed,
    RollingBack,
    RolledBack,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stamp {
    bytes: u64,
    hash: String,
}

impl Stamp {
    fn read(path: &Path, limit: u64) -> io::Result<Self> {
        if !validate_path(path, false)? {
            return Err(io::ErrorKind::NotFound.into());
        }
        let mut file = File::open(path)?;
        let bytes = file.metadata()?.len();
        if bytes == 0 || bytes > limit {
            return Err(invalid("An update file exceeds its permitted size."));
        }
        let mut hasher = blake3::Hasher::new();
        let copied = io::copy(&mut (&mut file).take(limit + 1), &mut hasher)?;
        if copied != bytes {
            return Err(invalid(
                "An update file changed while it was being checked.",
            ));
        }
        Ok(Self {
            bytes,
            hash: hasher.finalize().to_hex().to_string(),
        })
    }

    fn matches(&self, path: &Path, limit: u64) -> io::Result<bool> {
        match Self::read(path, limit) {
            Ok(stamp) => Ok(stamp == *self),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn valid(&self, limit: u64) -> bool {
        self.bytes > 0
            && self.bytes <= limit
            && self.hash.len() == 64
            && self.hash.bytes().all(|byte| byte.is_ascii_hexdigit())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    replacement: Stamp,
    original: Option<Stamp>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Transaction {
    format: u32,
    pub phase: Phase,
    files: Vec<Entry>,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(super) fn stage_name(name: &str) -> bool {
    name.strip_prefix(PREFIX).is_some_and(|suffix| {
        suffix.len() == 16 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

fn root(stage: &Path) -> io::Result<&Path> {
    if !stage
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(stage_name)
        || !validate_path(stage, true)?
    {
        return Err(invalid("The update staging folder is invalid."));
    }
    let root = stage.parent().ok_or(io::ErrorKind::InvalidInput)?;
    if !validate_path(root, true)? {
        return Err(invalid("The installation folder is invalid."));
    }
    Ok(root)
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    if !validate_path(path, true)? {
        fs::create_dir(path)?;
    }
    Ok(())
}

fn checked_file(parent: &Path, name: &str) -> io::Result<PathBuf> {
    if package::recovery_file_limit(name).is_none() {
        return Err(invalid("The update contains an unexpected file path."));
    }
    if !validate_path(parent, true)? {
        return Err(io::ErrorKind::NotFound.into());
    }
    let path = Path::new(name);
    if let Some(directory) = path.parent().filter(|path| !path.as_os_str().is_empty()) {
        ensure_directory(&parent.join(directory))?;
    }
    Ok(parent.join(path))
}

fn original_path(stage: &Path, name: &str) -> io::Result<PathBuf> {
    if name == "Bardwidth.exe" {
        Ok(stage.join(PREVIOUS))
    } else {
        let backup = stage.join("backup");
        ensure_directory(&backup)?;
        checked_file(&backup, name)
    }
}

pub(super) fn durable_rename(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
        };
        let from: Vec<u16> = from.as_os_str().encode_wide().chain([0]).collect();
        let to: Vec<u16> = to.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: Both paths are terminated UTF-16 buffers valid for this synchronous call.
        if unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        fs::rename(from, to)?;
        if let Some(parent) = to.parent() {
            File::open(parent)?.sync_all()?;
        }
        if from.parent() != to.parent()
            && let Some(parent) = from.parent()
        {
            File::open(parent)?.sync_all()?;
        }
        Ok(())
    }
}

pub(super) fn lock(root: &Path) -> io::Result<File> {
    let path = root.join(".bardwidth-update.lock");
    validate_path(&path, false)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock()?;
    Ok(file)
}

impl Transaction {
    pub fn create(stage: &Path, files: &[PathBuf]) -> io::Result<Self> {
        let root = root(stage)?;
        let ready = stage.join("new");
        if !validate_path(&ready, true)? || files.is_empty() || files.len() > MAX_FILES {
            return Err(invalid("The staged update is incomplete."));
        }
        // Preserve the original destination-directory checks, even for small test packages.
        for name in ["docs", "vision"] {
            ensure_directory(&root.join(name))?;
        }
        let mut entries = Vec::with_capacity(files.len());
        let mut unique = BTreeSet::new();
        for file in files {
            let name = file
                .to_str()
                .ok_or(io::ErrorKind::InvalidInput)?
                .replace('\\', "/");
            let limit = package::recovery_file_limit(&name).ok_or(io::ErrorKind::InvalidInput)?;
            if !unique.insert(name.to_ascii_lowercase()) {
                return Err(invalid("The update contains duplicate paths."));
            }
            let source = checked_file(&ready, &name)?;
            let replacement = Stamp::read(&source, limit)?;
            OpenOptions::new().write(true).open(&source)?.sync_all()?;
            let target = checked_file(root, &name)?;
            let original = if validate_path(&target, false)? {
                Some(Stamp::read(&target, limit)?)
            } else {
                None
            };
            entries.push(Entry {
                name,
                replacement,
                original,
            });
        }
        entries.sort_by_key(|entry| entry.name == "Bardwidth.exe");
        let transaction = Self {
            format: 1,
            phase: Phase::Prepared,
            files: entries,
        };
        transaction.validate()?;
        transaction.write(stage)?;
        Ok(transaction)
    }

    fn validate(&self) -> io::Result<()> {
        if self.format != 1 || self.files.is_empty() || self.files.len() > MAX_FILES {
            return Err(invalid(
                "The update recovery record has an unsupported format.",
            ));
        }
        let mut names = BTreeSet::new();
        let mut total = 0;
        let mut executable = false;
        for entry in &self.files {
            let limit =
                package::recovery_file_limit(&entry.name).ok_or(io::ErrorKind::InvalidInput)?;
            if !names.insert(entry.name.to_ascii_lowercase())
                || !entry.replacement.valid(limit)
                || entry
                    .original
                    .as_ref()
                    .is_some_and(|stamp| !stamp.valid(limit))
            {
                return Err(invalid(
                    "The update recovery record contains invalid files.",
                ));
            }
            total += entry.replacement.bytes;
            executable |= entry.name == "Bardwidth.exe" && entry.original.is_some();
        }
        if !executable || total > MAX_TOTAL_BYTES {
            return Err(invalid(
                "The update recovery record is incomplete or too large.",
            ));
        }
        Ok(())
    }

    pub fn read(stage: &Path) -> io::Result<Self> {
        root(stage)?;
        let path = stage.join(JOURNAL);
        if !validate_path(&path, false)? {
            return Err(io::ErrorKind::NotFound.into());
        }
        let file = File::open(path)?;
        if file.metadata()?.len() > MAX_JOURNAL_BYTES {
            return Err(invalid(
                "The update recovery record exceeds its size limit.",
            ));
        }
        let mut bytes = Vec::new();
        file.take(MAX_JOURNAL_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_JOURNAL_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let transaction: Self = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        transaction.validate()?;
        Ok(transaction)
    }

    fn write(&self, stage: &Path) -> io::Result<()> {
        root(stage)?;
        let target = stage.join(JOURNAL);
        validate_path(&target, false)?;
        let mut temporary = tempfile::NamedTempFile::new_in(stage)?;
        serde_json::to_writer(temporary.as_file_mut(), self).map_err(io::Error::other)?;
        temporary.as_file_mut().flush()?;
        temporary.as_file().sync_all()?;
        durable_rename(temporary.path(), &target)
    }

    pub fn set_phase(&mut self, stage: &Path, phase: Phase) -> io::Result<()> {
        self.phase = phase;
        self.write(stage)
    }

    pub fn copy_recovery(&self, stage: &Path) -> io::Result<PathBuf> {
        let root = root(stage)?;
        let source = root.join("Bardwidth.exe");
        let expected = self
            .files
            .iter()
            .find(|entry| entry.name == "Bardwidth.exe")
            .and_then(|entry| entry.original.as_ref())
            .ok_or(io::ErrorKind::InvalidData)?;
        let limit = package::recovery_file_limit("Bardwidth.exe").unwrap();
        if !expected.matches(&source, limit)? {
            return Err(invalid(
                "The installed executable changed before the update.",
            ));
        }
        let recovery = root.join(RECOVERY);
        if validate_path(&recovery, false)? {
            if !expected.matches(&recovery, limit)? {
                return Err(invalid(
                    "The recovery filename is already used by another file.",
                ));
            }
        } else {
            let mut input = File::open(&source)?;
            let mut output = tempfile::NamedTempFile::new_in(root)?;
            io::copy(&mut input, output.as_file_mut())?;
            output.as_file().sync_all()?;
            if !expected.matches(output.path(), limit)? {
                return Err(invalid("The recovery executable could not be verified."));
            }
            if validate_path(&recovery, false)? {
                return Err(invalid(
                    "The recovery filename appeared while the update was being prepared.",
                ));
            }
            durable_rename(output.path(), &recovery)?;
        }
        Ok(recovery)
    }

    pub fn apply(&mut self, stage: &Path) -> io::Result<()> {
        self.apply_with(stage, |_, _| Ok(()))
    }

    fn apply_with(
        &mut self,
        stage: &Path,
        mut checkpoint: impl FnMut(usize, bool) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.phase != Phase::Prepared {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let root = root(stage)?;
        self.set_phase(stage, Phase::Applying)?;
        for (index, entry) in self.files.iter().enumerate() {
            let limit = package::recovery_file_limit(&entry.name).unwrap();
            let target = checked_file(root, &entry.name)?;
            let source = checked_file(&stage.join("new"), &entry.name)?;
            if !entry.replacement.matches(&source, limit)? {
                return Err(invalid("A staged update file changed before installation."));
            }
            let backup = original_path(stage, &entry.name)?;
            if validate_path(&backup, false)? {
                return Err(invalid("An update backup already exists."));
            }
            if let Some(original) = &entry.original {
                if !original.matches(&target, limit)? {
                    return Err(invalid(
                        "An installed file changed before it could be backed up.",
                    ));
                }
                durable_rename(&target, &backup)?;
            } else if validate_path(&target, false)? {
                return Err(invalid("A new file appeared at an update destination."));
            }
            checkpoint(index, false)?;
            durable_rename(&source, &target)?;
            checkpoint(index, true)?;
        }
        self.set_phase(stage, Phase::AwaitingStartup)
    }

    fn quarantine(&self, stage: &Path, entry: &Entry, target: &Path) -> io::Result<()> {
        let failed = stage.join("failed");
        ensure_directory(&failed)?;
        let destination = checked_file(&failed, &entry.name)?;
        let limit = package::recovery_file_limit(&entry.name).unwrap();
        if validate_path(&destination, false)? && !entry.replacement.matches(&destination, limit)? {
            return Err(invalid(
                "The failed-update backup contains an unexpected file.",
            ));
        }
        durable_rename(target, &destination)
    }

    pub fn rollback(&mut self, stage: &Path) -> io::Result<()> {
        if self.phase == Phase::Confirmed {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let root = root(stage)?;
        // An existing Applying record also permits recovery if a full disk blocks this write.
        let _ = self.set_phase(stage, Phase::RollingBack);
        for entry in self.files.iter().rev() {
            let target = checked_file(root, &entry.name)?;
            let backup = original_path(stage, &entry.name)?;
            let limit = package::recovery_file_limit(&entry.name).unwrap();
            if let Some(original) = &entry.original {
                if original.matches(&target, limit)? {
                    continue;
                }
                if !original.matches(&backup, limit)? {
                    return Err(invalid(
                        "An original update file is missing or changed. Recovery files have been retained.",
                    ));
                }
                if validate_path(&target, false)? {
                    if !entry.replacement.matches(&target, limit)? {
                        return Err(invalid(
                            "An installed file changed after the update. Recovery files have been retained.",
                        ));
                    }
                    self.quarantine(stage, entry, &target)?;
                }
                durable_rename(&backup, &target)?;
            } else if validate_path(&target, false)? {
                if !entry.replacement.matches(&target, limit)? {
                    return Err(invalid(
                        "A new installation file changed after the update. Recovery files have been retained.",
                    ));
                }
                self.quarantine(stage, entry, &target)?;
            }
        }
        self.set_phase(stage, Phase::RolledBack)
    }

    pub fn confirm(&mut self, stage: &Path) -> io::Result<()> {
        if self.phase != Phase::AwaitingStartup {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let root = root(stage)?;
        let executable = self
            .files
            .iter()
            .find(|entry| entry.name == "Bardwidth.exe")
            .unwrap();
        if !executable.replacement.matches(
            &root.join("Bardwidth.exe"),
            package::recovery_file_limit("Bardwidth.exe").unwrap(),
        )? {
            return Err(invalid(
                "The running update no longer matches the installed executable.",
            ));
        }
        self.set_phase(stage, Phase::Confirmed)
    }

    pub fn cleanup(&self, stage: &Path) -> io::Result<()> {
        if !matches!(self.phase, Phase::Confirmed | Phase::RolledBack) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let root = root(stage)?;
        let mut directories = BTreeSet::new();
        for entry in &self.files {
            let limit = package::recovery_file_limit(&entry.name).unwrap();
            for (folder, expected) in [
                ("new", Some(&entry.replacement)),
                ("failed", Some(&entry.replacement)),
                ("backup", entry.original.as_ref()),
            ] {
                let folder = stage.join(folder);
                if !validate_path(&folder, true)? {
                    continue;
                }
                directories.insert(folder.clone());
                let path = checked_file(&folder, &entry.name)?;
                if let Some(parent) = path.parent() {
                    directories.insert(parent.to_owned());
                }
                if validate_path(&path, false)? {
                    if !expected.is_some_and(|stamp| stamp.matches(&path, limit).unwrap_or(false)) {
                        return Err(invalid("An update backup changed and was retained."));
                    }
                    fs::remove_file(path)?;
                }
            }
        }
        let executable = self
            .files
            .iter()
            .find(|entry| entry.name == "Bardwidth.exe")
            .unwrap();
        for path in [stage.join(PREVIOUS), root.join(RECOVERY)] {
            if validate_path(&path, false)? {
                if !executable.original.as_ref().unwrap().matches(
                    &path,
                    package::recovery_file_limit("Bardwidth.exe").unwrap(),
                )? {
                    return Err(invalid("The recovery executable changed and was retained."));
                }
                fs::remove_file(path)?;
            }
        }
        for directory in directories.into_iter().rev() {
            fs::remove_dir(directory)?;
        }
        for name in ["worker-ready", "startup-failed"] {
            let marker = stage.join(name);
            if validate_path(&marker, false)? {
                fs::remove_file(marker)?;
            }
        }
        fs::remove_file(stage.join(JOURNAL))?;
        fs::remove_dir(stage)
    }
}

pub(super) fn pending(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for (index, entry) in root.read_dir()?.enumerate() {
        if index >= 4096 {
            return Err(invalid(
                "The installation folder contains too many entries to check for update recovery.",
            ));
        }
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(stage_name) {
            let stage = entry.path();
            if validate_path(&stage, true)? && validate_path(&stage.join(JOURNAL), false)? {
                found.push(stage);
                if found.len() > 16 {
                    return Err(invalid(
                        "Too many unfinished update folders were found. Recovery files have been retained.",
                    ));
                }
            }
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installation_lock_and_pending_journal_prevent_concurrent_replacements() {
        let directory = tempfile::tempdir().unwrap();
        let first = lock(directory.path()).unwrap();
        assert!(lock(directory.path()).is_err());
        drop(first);
        assert!(lock(directory.path()).is_ok());
        assert!(pending(directory.path()).unwrap().is_empty());
        let (stage, files) = fixture(directory.path());
        Transaction::create(stage.path(), &files).unwrap();
        assert_eq!(pending(directory.path()).unwrap(), vec![stage.path()]);
    }

    fn fixture(root: &Path) -> (tempfile::TempDir, Vec<PathBuf>) {
        let stage = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(16)
            .tempdir_in(root)
            .unwrap();
        fs::create_dir_all(stage.path().join("new/docs")).unwrap();
        fs::write(root.join("Bardwidth.exe"), b"Original executable").unwrap();
        fs::write(root.join("README.md"), b"Original notes").unwrap();
        for name in ["Bardwidth.exe", "README.md", "docs/player.png"] {
            fs::write(stage.path().join("new").join(name), b"Replacement").unwrap();
        }
        (
            stage,
            ["Bardwidth.exe", "README.md", "docs/player.png"]
                .map(PathBuf::from)
                .to_vec(),
        )
    }

    #[test]
    fn every_interrupted_rename_can_be_recovered_from_the_saved_journal() {
        for stop_index in 0..3 {
            for stop_after in [false, true] {
                let directory = tempfile::tempdir().unwrap();
                let (stage, files) = fixture(directory.path());
                let mut transaction = Transaction::create(stage.path(), &files).unwrap();
                let recovery = transaction.copy_recovery(stage.path()).unwrap();
                assert!(
                    transaction
                        .apply_with(stage.path(), |index, after| {
                            if index == stop_index && after == stop_after {
                                Err(io::ErrorKind::Interrupted.into())
                            } else {
                                Ok(())
                            }
                        })
                        .is_err()
                );
                drop(transaction);
                let mut restarted = Transaction::read(stage.path()).unwrap();
                assert_eq!(restarted.phase, Phase::Applying);
                restarted.rollback(stage.path()).unwrap();
                restarted.rollback(stage.path()).unwrap();
                assert_eq!(
                    fs::read(directory.path().join("Bardwidth.exe")).unwrap(),
                    b"Original executable"
                );
                assert_eq!(
                    fs::read(directory.path().join("README.md")).unwrap(),
                    b"Original notes"
                );
                assert!(!directory.path().join("docs/player.png").exists());
                assert!(recovery.is_file());
                restarted.cleanup(stage.path()).unwrap();
                assert!(!stage.path().exists());
                assert!(!recovery.exists());
            }
        }
    }

    #[test]
    fn backups_are_retained_until_successful_ui_startup_is_confirmed() {
        let directory = tempfile::tempdir().unwrap();
        let (stage, files) = fixture(directory.path());
        let mut transaction = Transaction::create(stage.path(), &files).unwrap();
        transaction.copy_recovery(stage.path()).unwrap();
        transaction.apply(stage.path()).unwrap();
        assert_eq!(transaction.phase, Phase::AwaitingStartup);
        assert!(stage.path().join(PREVIOUS).is_file());
        assert!(stage.path().join("backup/README.md").is_file());
        assert!(transaction.cleanup(stage.path()).is_err());
        transaction.confirm(stage.path()).unwrap();
        let confirmed = Transaction::read(stage.path()).unwrap();
        assert_eq!(confirmed.phase, Phase::Confirmed);
        confirmed.cleanup(stage.path()).unwrap();
        assert_eq!(
            fs::read(directory.path().join("Bardwidth.exe")).unwrap(),
            b"Replacement"
        );
    }

    #[test]
    fn changed_files_and_unsafe_journals_are_never_overwritten_by_recovery() {
        let directory = tempfile::tempdir().unwrap();
        let (stage, files) = fixture(directory.path());
        let mut transaction = Transaction::create(stage.path(), &files).unwrap();
        transaction.apply(stage.path()).unwrap();
        fs::write(directory.path().join("README.md"), b"New user edits").unwrap();
        assert!(transaction.rollback(stage.path()).is_err());
        assert_eq!(
            fs::read(directory.path().join("README.md")).unwrap(),
            b"New user edits"
        );
        assert!(stage.path().join("backup/README.md").is_file());
        let mut journal: serde_json::Value =
            serde_json::from_slice(&fs::read(stage.path().join(JOURNAL)).unwrap()).unwrap();
        journal["files"][0]["name"] = "../outside.txt".into();
        fs::write(
            stage.path().join(JOURNAL),
            serde_json::to_vec(&journal).unwrap(),
        )
        .unwrap();
        assert!(Transaction::read(stage.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn redirected_backup_directories_are_rejected_before_recovery() {
        let directory = tempfile::tempdir().unwrap();
        let (stage, files) = fixture(directory.path());
        let mut transaction = Transaction::create(stage.path(), &files).unwrap();
        transaction.apply(stage.path()).unwrap();
        fs::rename(
            stage.path().join("backup"),
            stage.path().join("saved-backup"),
        )
        .unwrap();
        std::os::unix::fs::symlink(
            stage.path().join("saved-backup"),
            stage.path().join("backup"),
        )
        .unwrap();
        assert!(transaction.rollback(stage.path()).is_err());
        assert_eq!(
            fs::read(stage.path().join("saved-backup/README.md")).unwrap(),
            b"Original notes"
        );
    }
}
