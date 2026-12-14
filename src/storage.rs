//! Bardwidth v0.20.1 | Bounded library files and persisted diagnostic preferences.

use crate::catalog::Catalog;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_LIBRARY_BYTES: u64 = 64 * 1024 * 1024;
static SERIAL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupInfo {
    pub bytes: u64,
    pub modified_unix_seconds: Option<u64>,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn regular_file(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let redirected = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let redirected = metadata.is_symlink();
    if !metadata.is_file() || redirected {
        return Err(invalid("The library must be a regular file."));
    }
    Ok(metadata)
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    if regular_file(path)?.len() > MAX_LIBRARY_BYTES {
        return Err(invalid("The library exceeds the 64 MiB safety limit."));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_LIBRARY_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_LIBRARY_BYTES {
        return Err(invalid("The library exceeds the 64 MiB safety limit."));
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> io::Result<Catalog> {
    serde_json::from_slice(bytes)
        .map_err(|_| invalid("The library JSON is incomplete or has an unsupported value."))
}

fn encode(db: &Catalog) -> io::Result<Vec<u8>> {
    let bytes = serde_json::to_vec(db.snapshot_for_storage().as_ref()).map_err(io::Error::other)?;
    if bytes.len() as u64 > MAX_LIBRARY_BYTES {
        return Err(invalid("The library exceeds the 64 MiB safety limit."));
    }
    Ok(bytes)
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("backup.json")
}

fn backup_present(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(backup_path(path)) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn unique_file(path: &Path, purpose: &str) -> io::Result<(PathBuf, File)> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    for _ in 0..16 {
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let mut file_name = name.to_os_string();
        file_name.push(format!(
            ".{purpose}-{}-{timestamp}-{serial}",
            std::process::id()
        ));
        let destination = parent.join(file_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
        {
            Ok(file) => return Ok((destination, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn destination(path: &Path) -> io::Result<()> {
    match regular_file(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn sync_parent(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        File::open(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    destination(path)?;
    let (staging, mut file) = unique_file(path, "writing")?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        destination(path)?;
        fs::rename(&staging, path)?;
        sync_parent(path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(staging);
    }
    result
}

/// Loading never creates a backup or replaces a damaged primary file.
pub fn load(path: &Path) -> io::Result<Catalog> {
    match read(path) {
        Ok(bytes) => decode(&bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound && backup_present(path)? => {
            Err(invalid(
                "The library is missing but a backup exists. Restore or import a library before saving.",
            ))
        }
        Err(error) => Err(error),
    }
}

/// The caller must own the library writer lock before saving or restoring.
pub fn save(db: &Catalog, path: &Path) -> io::Result<()> {
    let bytes = encode(db)?;
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let previous = match read(path) {
        Ok(previous) => {
            decode(&previous)?;
            Some(previous)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if backup_present(path)? {
                return Err(invalid(
                    "The library is missing but a backup exists. Restore or import a library before saving.",
                ));
            }
            None
        }
        Err(error) => return Err(error),
    };
    replace(&backup_path(path), previous.as_deref().unwrap_or(&bytes))?;
    replace(path, &bytes)
}

pub fn backup_info(path: &Path) -> io::Result<Option<BackupInfo>> {
    let backup = backup_path(path);
    match read(&backup) {
        Ok(bytes) => {
            decode(&bytes)?;
            let metadata = regular_file(&backup)?;
            Ok(Some(BackupInfo {
                bytes: bytes.len() as u64,
                modified_unix_seconds: metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|time| time.as_secs()),
            }))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
fn backup_available(path: &Path) -> bool {
    backup_info(path).is_ok_and(|info| info.is_some())
}

fn restore(source: &Path, path: &Path) -> io::Result<Catalog> {
    let bytes = read(source)?;
    let db = decode(&bytes)?;
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    match regular_file(path) {
        Ok(_) => {
            let mut original = File::open(path)?;
            let (saved_path, mut saved) = unique_file(path, "before-restore")?;
            let preserved = (|| {
                io::copy(&mut original, &mut saved)?;
                saved.sync_all()?;
                drop(saved);
                sync_parent(&saved_path)
            })();
            if let Err(error) = preserved {
                let _ = fs::remove_file(saved_path);
                return Err(error);
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    replace(path, &bytes)?;
    Ok(db)
}

/// Restore requires an explicit action and keeps the pre-restore file beside the library.
pub fn restore_backup(path: &Path) -> io::Result<Catalog> {
    restore(&backup_path(path), path)
}

/// Import only the file the user selected. Validation completes before changing the library.
pub fn import_backup(source: &Path, path: &Path) -> io::Result<Catalog> {
    restore(source, path)
}

pub fn export(db: &Catalog, destination: &Path) -> io::Result<()> {
    replace(destination, &encode(db)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog(volume: f32) -> Catalog {
        let mut db = Catalog::default();
        db.volume = volume;
        db
    }

    #[test]
    fn verbose_logging_defaults_off_and_only_the_preference_survives_storage() {
        assert!(!Catalog::default().verbose_logging);
        assert!(!decode(br#"{"volume":0.5}"#).unwrap().verbose_logging);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.json");
        let mut db = Catalog::default();
        db.verbose_logging = true;
        save(&db, &path).unwrap();
        assert!(load(&path).unwrap().verbose_logging);
        let persisted: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(persisted["verbose_logging"], true);
        assert!(persisted.get("verbose_diagnostics").is_none());
        assert!(persisted.get("diagnostic_detail").is_none());
        assert!(persisted.get("diagnostic_events").is_none());
        db.verbose_logging = false;
        save(&db, &path).unwrap();
        assert!(!load(&path).unwrap().verbose_logging);
        assert!(load(&backup_path(&path)).unwrap().verbose_logging);
    }

    #[test]
    fn backup_keeps_last_valid_disk_state_and_restores_a_corrupt_primary() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.json");
        save(&catalog(0.3), &path).unwrap();
        save(&catalog(0.7), &path).unwrap();
        assert_eq!(load(&path).unwrap().volume, 0.7);
        assert_eq!(load(&backup_path(&path)).unwrap().volume, 0.3);
        fs::write(&path, b"{truncated").unwrap();
        assert!(load(&path).is_err());
        assert!(save(&catalog(0.9), &path).is_err());
        assert_eq!(load(&backup_path(&path)).unwrap().volume, 0.3);
        assert!(backup_available(&path));
        let restored = restore_backup(&path).unwrap();
        assert_eq!(restored.volume, 0.3);
        let original = directory
            .path()
            .read_dir()
            .unwrap()
            .flatten()
            .find(|file| {
                file.file_name()
                    .to_string_lossy()
                    .contains("before-restore")
            })
            .unwrap();
        assert_eq!(fs::read(original.path()).unwrap(), b"{truncated");
        assert_eq!(load(&path).unwrap().volume, 0.3);
    }

    #[test]
    fn invalid_or_oversized_import_never_changes_the_primary_or_backup() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.json");
        save(&catalog(0.6), &path).unwrap();
        let before = fs::read(&path).unwrap();
        let backup = fs::read(backup_path(&path)).unwrap();
        let source = directory.path().join("chosen.json");
        fs::write(&source, b"not JSON").unwrap();
        assert!(import_backup(&source, &path).is_err());
        File::create(&source)
            .unwrap()
            .set_len(MAX_LIBRARY_BYTES + 1)
            .unwrap();
        assert!(import_backup(&source, &path).is_err());
        assert_eq!(fs::read(path).unwrap(), before);
        assert_eq!(
            fs::read(backup_path(&directory.path().join("library.json"))).unwrap(),
            backup
        );
    }

    #[test]
    fn failed_backup_write_leaves_the_primary_unchanged() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.json");
        fs::write(&path, encode(&catalog(0.4)).unwrap()).unwrap();
        fs::create_dir(backup_path(&path)).unwrap();
        assert!(save(&catalog(0.9), &path).is_err());
        assert_eq!(load(&path).unwrap().volume, 0.4);
    }

    #[test]
    fn missing_primary_does_not_reset_a_saved_backup() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.json");
        save(&catalog(0.4), &path).unwrap();
        fs::remove_file(&path).unwrap();
        let expected = fs::read(backup_path(&path)).unwrap();
        assert!(load(&path).is_err());
        assert!(save(&Catalog::default(), &path).is_err());
        assert_eq!(fs::read(backup_path(&path)).unwrap(), expected);
        assert_eq!(restore_backup(&path).unwrap().volume, 0.4);
        assert_eq!(load(&path).unwrap().volume, 0.4);
    }

    #[test]
    fn exporting_and_importing_preserves_a_previously_valid_primary() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.json");
        let source = directory.path().join("chosen.json");
        save(&catalog(0.5), &path).unwrap();
        export(&catalog(0.8), &source).unwrap();
        assert_eq!(import_backup(&source, &path).unwrap().volume, 0.8);
        assert_eq!(load(&backup_path(&path)).unwrap().volume, 0.5);
        assert_eq!(load(&path).unwrap().volume, 0.8);
    }

    #[cfg(unix)]
    #[test]
    fn redirected_files_cannot_be_imported_or_overwritten() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("target.json");
        let link = directory.path().join("linked.json");
        export(&catalog(0.2), &target).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(load(&link).is_err());
        assert!(export(&catalog(0.9), &link).is_err());
        assert_eq!(load(&target).unwrap().volume, 0.2);
    }
}
