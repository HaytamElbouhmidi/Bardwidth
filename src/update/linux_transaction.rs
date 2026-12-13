//! Bardwidth v0.18.0 | Durable Linux update replacement and rollback.

use super::package::{self, BINARY, MAX_FILES, MAX_TOTAL, invalid};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Component, Path},
};

pub(super) const PREFIX: &str = ".bardwidth-update-";
pub(super) const RECOVERY: &str = "bardwidth-recovery";
pub(super) const JOURNAL: &str = "transaction.json";
const JOURNAL_LIMIT: u64 = 128 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub(super) enum Phase {
    Prepared,
    Applying,
    AwaitingStartup,
    Confirmed,
    RollingBack,
    RolledBack,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stamp {
    bytes: u64,
    hash: String,
    mode: u32,
}

impl Stamp {
    fn read(path: &Path, limit: u64) -> io::Result<Self> {
        regular(path, limit)?;
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        let metadata = file.metadata()?;
        let mut hasher = blake3::Hasher::new();
        let read = io::copy(&mut (&mut file).take(limit + 1), &mut hasher)?;
        if read == 0 || read != metadata.len() || read > limit {
            return Err(invalid(
                "An update file changed or exceeded its size limit.",
            ));
        }
        Ok(Self {
            bytes: read,
            hash: hasher.finalize().to_hex().to_string(),
            mode: metadata.mode() & 0o777,
        })
    }

    fn matches(&self, path: &Path, limit: u64) -> bool {
        Self::read(path, limit).is_ok_and(|stamp| stamp == *self)
    }

    fn valid(&self, limit: u64) -> bool {
        self.bytes > 0
            && self.bytes <= limit
            && self.hash.len() == 64
            && self.hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            && self.mode & !0o755 == 0
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    replacement: Stamp,
    original: Option<Stamp>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Transaction {
    format: u8,
    pub(super) phase: Phase,
    files: Vec<Entry>,
}

impl Transaction {
    pub(super) fn create(stage: &Path, names: &[String]) -> io::Result<Self> {
        let root = stage_root(stage)?;
        let mut files = Vec::new();
        for name in names {
            let limit = package::file_limit(name)
                .ok_or_else(|| invalid("An update file is unsupported."))?;
            safe_parent(&root.join(name))?;
            let original = match fs::symlink_metadata(root.join(name)) {
                Ok(_) => Some(Stamp::read(&root.join(name), limit)?),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            files.push(Entry {
                name: name.clone(),
                replacement: Stamp::read(&stage.join("new").join(name), limit)?,
                original,
            });
        }
        let transaction = Self {
            format: 1,
            phase: Phase::Prepared,
            files,
        };
        transaction.validate()?;
        transaction.save(stage)?;
        Ok(transaction)
    }

    pub(super) fn read(stage: &Path) -> io::Result<Self> {
        stage_root(stage)?;
        regular(&stage.join(JOURNAL), JOURNAL_LIMIT)?;
        let bytes = fs::read(stage.join(JOURNAL))?;
        let transaction: Self = serde_json::from_slice(&bytes)
            .map_err(|_| invalid("The Linux update recovery record is invalid."))?;
        transaction.validate()?;
        Ok(transaction)
    }

    fn validate(&self) -> io::Result<()> {
        if self.format != 1 || self.files.is_empty() || self.files.len() > MAX_FILES {
            return Err(invalid(
                "The Linux update recovery record has an unsupported format.",
            ));
        }
        let mut names = BTreeSet::new();
        let mut total = 0;
        for entry in &self.files {
            let limit = package::file_limit(&entry.name)
                .ok_or_else(|| invalid("The recovery record contains an unsupported path."))?;
            if !names.insert(&entry.name)
                || !entry.replacement.valid(limit)
                || entry
                    .original
                    .as_ref()
                    .is_some_and(|stamp| !stamp.valid(limit))
                || entry.replacement.mode
                    != if package::executable(&entry.name) {
                        0o755
                    } else {
                        0o644
                    }
            {
                return Err(invalid(
                    "The recovery record contains invalid file details.",
                ));
            }
            total += entry.replacement.bytes;
        }
        if total > MAX_TOTAL
            || self
                .files
                .last()
                .is_none_or(|entry| entry.name != BINARY || entry.original.is_none())
        {
            return Err(invalid(
                "The recovery record has no original Linux executable.",
            ));
        }
        Ok(())
    }

    pub(super) fn save(&self, stage: &Path) -> io::Result<()> {
        stage_root(stage)?;
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        let mut temporary = tempfile::NamedTempFile::new_in(stage)?;
        temporary.write_all(&bytes)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(stage.join(JOURNAL))
            .map_err(io::Error::other)?;
        sync_directory(stage)
    }

    pub(super) fn verify_originals(&self, stage: &Path) -> io::Result<()> {
        let root = stage_root(stage)?;
        for entry in &self.files {
            let path = root.join(&entry.name);
            safe_parent(&path)?;
            let valid = match &entry.original {
                Some(stamp) => stamp.matches(&path, package::file_limit(&entry.name).unwrap()),
                None => missing(&path),
            };
            if !valid {
                return Err(invalid(
                    "The installed files changed while the update was being prepared. Check again.",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn verify_replacements(&self, stage: &Path) -> io::Result<()> {
        let root = stage_root(stage)?;
        for entry in &self.files {
            let path = root.join(&entry.name);
            safe_parent(&path)?;
            if !entry
                .replacement
                .matches(&path, package::file_limit(&entry.name).unwrap())
            {
                return Err(invalid(
                    "An installed update file did not match the verified replacement.",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn verify_helper(&self, root: &Path) -> io::Result<()> {
        if self
            .files
            .last()
            .and_then(|entry| entry.original.as_ref())
            .is_some_and(|original| {
                original.matches(&root.join(RECOVERY), package::file_limit(BINARY).unwrap())
            })
        {
            Ok(())
        } else {
            Err(invalid(
                "The retained Linux recovery executable does not match the previous version.",
            ))
        }
    }

    pub(super) fn install_helper(&self, stage: &Path) -> io::Result<()> {
        self.install_helper_by(stage, io::copy)
    }

    fn install_helper_by(
        &self,
        stage: &Path,
        copy: impl FnOnce(&mut File, &mut File) -> io::Result<u64>,
    ) -> io::Result<()> {
        let root = stage_root(stage)?;
        if !missing(&root.join(RECOVERY)) {
            return self.verify_helper(root);
        }
        let original = self.files.last().unwrap().original.as_ref().unwrap();
        let mut source = File::open(root.join(BINARY))?;
        let mut target = tempfile::Builder::new()
            .prefix(".bardwidth-recovery-")
            .tempfile_in(root)?;
        copy(&mut source, target.as_file_mut())?;
        target
            .as_file()
            .set_permissions(fs::Permissions::from_mode(original.mode))?;
        target.as_file().sync_all()?;
        if !original.matches(target.path(), package::file_limit(BINARY).unwrap()) {
            return Err(invalid(
                "The recovery executable could not be copied completely.",
            ));
        }
        target
            .persist_noclobber(root.join(RECOVERY))
            .map_err(io::Error::other)?;
        sync_directory(root)?;
        self.verify_helper(root)
    }

    pub(super) fn apply(&mut self, stage: &Path) -> io::Result<()> {
        if self.phase != Phase::Prepared {
            return Err(invalid("The Linux update is not ready to apply."));
        }
        self.verify_originals(stage)?;
        self.verify_helper(stage_root(stage)?)?;
        self.phase = Phase::Applying;
        self.save(stage)?;
        for index in 0..self.files.len() {
            self.apply_entry(stage, index)?;
        }
        self.phase = Phase::AwaitingStartup;
        self.save(stage)
    }

    fn apply_entry(&self, stage: &Path, index: usize) -> io::Result<()> {
        let root = stage_root(stage)?;
        let entry = &self.files[index];
        let next = stage.join("new").join(&entry.name);
        let target = root.join(&entry.name);
        let backup = stage.join("old").join(&entry.name);
        let limit = package::file_limit(&entry.name).unwrap();
        safe_parent(&next)?;
        if !entry.replacement.matches(&next, limit) {
            return Err(invalid(
                "A staged Linux update file changed before installation.",
            ));
        }
        ensure_parent(&target)?;
        ensure_parent(&backup)?;
        if let Some(original) = &entry.original {
            if !original.matches(&target, limit) || !missing(&backup) {
                return Err(invalid(
                    "An original Linux file could not be retained safely.",
                ));
            }
            durable_rename(&target, &backup)?;
        } else if !missing(&target) {
            return Err(invalid("A new Linux file would replace an unrelated file."));
        }
        durable_rename(&next, &target)
    }

    pub(super) fn confirm(&mut self, stage: &Path) -> io::Result<()> {
        if self.phase != Phase::AwaitingStartup {
            return Err(invalid(
                "The Linux update is not awaiting startup confirmation.",
            ));
        }
        self.verify_replacements(stage)?;
        self.phase = Phase::Confirmed;
        self.save(stage)
    }

    pub(super) fn rollback(&mut self, stage: &Path) -> io::Result<()> {
        if matches!(self.phase, Phase::Confirmed | Phase::RolledBack) {
            return Err(invalid("The Linux update no longer requires rollback."));
        }
        let root = stage_root(stage)?.to_owned();
        self.phase = Phase::RollingBack;
        self.save(stage)?;
        for entry in self.files.iter().rev() {
            let target = root.join(&entry.name);
            let backup = stage.join("old").join(&entry.name);
            let limit = package::file_limit(&entry.name).unwrap();
            safe_parent(&target)?;
            safe_parent(&backup)?;
            if let Some(original) = &entry.original {
                if original.matches(&backup, limit) {
                    if !missing(&target) {
                        if !entry.replacement.matches(&target, limit) {
                            return Err(invalid(
                                "A Linux update target changed during recovery. Previous files have been retained.",
                            ));
                        }
                        fs::remove_file(&target)?;
                        sync_directory(target.parent().unwrap())?;
                    }
                    durable_rename(&backup, &target)?;
                } else if !missing(&backup) || !original.matches(&target, limit) {
                    return Err(invalid(
                        "An original Linux file could not be verified for recovery. Previous files have been retained.",
                    ));
                }
            } else if !missing(&target) {
                if !missing(&stage.join("new").join(&entry.name))
                    || !entry.replacement.matches(&target, limit)
                {
                    return Err(invalid(
                        "An unrelated Linux file was found during recovery.",
                    ));
                }
                fs::remove_file(&target)?;
                sync_directory(target.parent().unwrap())?;
            }
        }
        self.phase = Phase::RolledBack;
        self.save(stage)
    }

    pub(super) fn cleanup(&self, stage: &Path) -> io::Result<()> {
        let root = stage_root(stage)?.to_owned();
        match self.phase {
            Phase::Prepared => {}
            Phase::RolledBack => self.verify_originals(stage)?,
            Phase::Confirmed => self.verify_replacements(stage)?,
            _ => {
                return Err(invalid(
                    "An unconfirmed Linux update cannot discard its recovery files.",
                ));
            }
        }
        if !missing(&root.join(RECOVERY)) {
            self.verify_helper(&root)?;
            fs::remove_file(root.join(RECOVERY))?;
            sync_directory(&root)?;
        }
        fs::remove_dir_all(stage)?;
        sync_directory(&root)
    }
}

pub(super) fn stage_name(name: &str) -> bool {
    name.strip_prefix(PREFIX).is_some_and(|suffix| {
        suffix.len() == 16 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

pub(super) fn stage_root(stage: &Path) -> io::Result<&Path> {
    if !stage
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(stage_name)
    {
        return Err(invalid("The Linux recovery directory name is invalid."));
    }
    directory(stage)?;
    let root = stage
        .parent()
        .ok_or_else(|| invalid("The Linux recovery directory has no parent."))?;
    directory(root)?;
    Ok(root)
}

pub(super) fn directory(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.uid() != uid() || metadata.mode() & 0o022 != 0 {
        return Err(invalid(
            "Linux portable updates require a private user-owned installation directory.",
        ));
    }
    Ok(())
}

pub(super) fn regular(path: &Path, limit: u64) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file()
        || metadata.uid() != uid()
        || metadata.nlink() != 1
        || metadata.mode() & 0o6022 != 0
        || metadata.len() == 0
        || metadata.len() > limit
    {
        return Err(invalid(
            "A Linux update file is linked, privileged, shared, or outside its size limit.",
        ));
    }
    Ok(())
}

pub(super) fn uid() -> u32 {
    // SAFETY: geteuid reads the calling process identity and takes no arguments.
    unsafe { libc::geteuid() }
}

pub(super) fn safe_parent(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| invalid("A Linux update path has no parent."))?;
    let mut current = std::path::PathBuf::new();
    for component in parent.components() {
        if !matches!(component, Component::RootDir | Component::Normal(_)) {
            return Err(invalid(
                "The Linux update path contains an unsafe component.",
            ));
        }
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(metadata)
                if metadata.is_dir()
                    && (metadata.mode() & 0o022 == 0 || metadata.mode() & 0o1000 != 0) => {}
            Ok(_) => {
                return Err(invalid(
                    "A Linux update parent is linked or writable by other users.",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn ensure_parent(path: &Path) -> io::Result<()> {
    safe_parent(path)?;
    let parent = path.parent().unwrap();
    if missing(parent) {
        ensure_parent(parent)?;
        fs::create_dir(parent)?;
        sync_directory(parent.parent().unwrap())?;
    }
    directory(parent)?;
    sync_directory(parent)
}

pub(super) fn missing(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

pub(super) fn lock(root: &Path) -> io::Result<File> {
    directory(root)?;
    let path = root.join(".bardwidth-update.lock");
    if !missing(&path) {
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file()
            || metadata.uid() != uid()
            || metadata.nlink() != 1
            || metadata.mode() & 0o077 != 0
        {
            return Err(invalid(
                "The Linux update lock is not a private regular file.",
            ));
        }
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.try_lock().map_err(io::Error::other)?;
    Ok(file)
}

pub(super) fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

fn durable_rename(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)?;
    sync_directory(from.parent().unwrap())?;
    sync_directory(to.parent().unwrap())
}

#[cfg(test)]
pub(super) fn interrupt_after_first_file(transaction: &mut Transaction, stage: &Path) {
    transaction.phase = Phase::Applying;
    transaction.save(stage).unwrap();
    transaction.apply_entry(stage, 0).unwrap();
}

#[cfg(test)]
pub(super) fn fail_helper_copy(transaction: &Transaction, stage: &Path) -> io::Result<()> {
    transaction.install_helper_by(stage, |_, target| {
        target.write_all(b"Partial recovery executable")?;
        Err(io::Error::other("Injected recovery copy failure"))
    })
}
