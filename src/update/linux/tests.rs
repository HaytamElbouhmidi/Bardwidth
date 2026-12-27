//! Bardwidth v0.18.0 | Portable Linux archive, recovery, and startup tests.

use super::*;
use flate2::{Compression, write::GzEncoder};
use std::{fs::File, os::unix::fs::PermissionsExt};

fn marker(version: &str) -> Vec<u8> {
    serde_json::to_vec(&package::Marker {
        format: 1,
        product: "Bardwidth".into(),
        distribution: "portable-linux-x64".into(),
        version: version.into(),
    })
    .unwrap()
}

#[test]
fn only_an_unmodified_portable_launcher_receives_the_new_icon() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("Music and games");
    let icon = root.join("docs/bardwidth.png");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::write(&icon, b"fixture").unwrap();
    let desktop = temporary.path().join("bardwidth-portable.desktop");
    let previous = format!(
        "[Desktop Entry]\nType=Application\nName=Bardwidth\nComment=Play music that follows your game\nExec=\"{}/Bardwidth\"\nIcon=audio-x-generic\nCategories=AudioVideo;Audio;Player;\nStartupNotify=true\nTerminal=false\n",
        root.display()
    );
    fs::write(&desktop, &previous).unwrap();
    refresh_launcher(&root, &desktop).unwrap();
    assert_eq!(
        fs::read_to_string(&desktop).unwrap(),
        previous.replace("audio-x-generic", &icon.display().to_string())
    );
    let custom = previous.replace("Name=Bardwidth", "Name=My player");
    fs::write(&desktop, &custom).unwrap();
    refresh_launcher(&root, &desktop).unwrap();
    assert_eq!(fs::read_to_string(&desktop).unwrap(), custom);
    let link = temporary.path().join("bardwidth.desktop");
    std::os::unix::fs::symlink(&desktop, &link).unwrap();
    assert!(refresh_launcher(&root, &link).is_err());
}

fn contents(version: &str) -> Vec<(String, Vec<u8>)> {
    let mut elf = vec![0; 64];
    elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    elf[16] = 3;
    elf[18] = 62;
    vec![
        (BINARY.into(), elf),
        (
            "Bardwidth".into(),
            b"#!/bin/sh\nexec ./bardwidth-bin\n".to_vec(),
        ),
        ("README.md".into(), b"Read me\n".to_vec()),
        ("LICENSE".into(), b"License\n".to_vec()),
        ("THIRD-PARTY-NOTICES.md".into(), b"Notices\n".to_vec()),
        ("version.txt".into(), format!("{version}\n").into_bytes()),
        (MARKER.into(), marker(version)),
        (
            "vision/text-detection.onnx".into(),
            b"Detection fixture\n".to_vec(),
        ),
        (
            "vision/text-recognition.onnx".into(),
            b"Recognition fixture\n".to_vec(),
        ),
    ]
}

fn archive(path: &Path, files: &[(String, Vec<u8>)], extra: Option<(&str, tar::EntryType)>) {
    let writer = GzEncoder::new(File::create(path).unwrap(), Compression::fast());
    let mut archive = tar::Builder::new(writer);
    for (name, bytes) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o7777);
        header.set_cksum();
        archive
            .append_data(
                &mut header,
                format!("Bardwidth-Linux-x64/{name}"),
                bytes.as_slice(),
            )
            .unwrap();
    }
    if let Some((name, kind)) = extra {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_size(0);
        if kind.is_symlink() || kind.is_hard_link() {
            header.set_link_name("/etc/passwd").unwrap();
        }
        header.set_cksum();
        archive.append_data(&mut header, name, io::empty()).unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap();
}

fn unpack_fixture(
    files: &[(String, Vec<u8>)],
    extra: Option<(&str, tar::EntryType)>,
) -> io::Result<Vec<String>> {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("update.tar.gz");
    archive(&path, files, extra);
    let target = directory.path().join("unpacked");
    fs::create_dir(&target).unwrap();
    package::unpack(&path, &target, "0.18.0")
}

#[test]
fn validates_archive_identity_layout_and_required_files() {
    let valid = contents("0.18.0");
    assert_eq!(
        unpack_fixture(&valid, None).unwrap().last().unwrap(),
        BINARY
    );
    assert!(unpack_fixture(&contents("0.18.1"), None).is_err());
    for index in 0..valid.len() {
        let mut missing = valid.clone();
        missing.remove(index);
        assert!(unpack_fixture(&missing, None).is_err());
    }
    for name in [
        "../escape",
        "/escape",
        "vision/extra.onnx",
        "docs/.hidden.md",
        "docs/nested/file.md",
        "docs/file.exe",
    ] {
        assert!(package::file_limit(name).is_none());
    }
    for kind in [
        tar::EntryType::Symlink,
        tar::EntryType::Link,
        tar::EntryType::Fifo,
        tar::EntryType::Char,
        tar::EntryType::Block,
    ] {
        assert!(unpack_fixture(&valid, Some(("Bardwidth-Linux-x64/docs/link.md", kind))).is_err());
    }
    assert!(
        unpack_fixture(
            &valid,
            Some(("Bardwidth-Linux-x64/extra", tar::EntryType::Directory))
        )
        .is_err()
    );
    let mut duplicated = valid.clone();
    duplicated.push(valid[0].clone());
    assert!(unpack_fixture(&duplicated, None).is_err());
    let mut wrong_elf = valid.clone();
    wrong_elf[0].1[18] = 3;
    assert!(unpack_fixture(&wrong_elf, None).is_err());
}

#[test]
#[ignore = "validates the Linux archive built by the release workflow"]
fn published_linux_archive_is_validated() {
    let archive = env::var_os("BARDWIDTH_TEST_LINUX_ARCHIVE")
        .expect("Set BARDWIDTH_TEST_LINUX_ARCHIVE to the built archive");
    let destination = tempfile::tempdir().unwrap();
    let files = package::unpack(
        Path::new(&archive),
        destination.path(),
        env!("CARGO_PKG_VERSION"),
    )
    .unwrap();
    println!(
        "Verified {} portable Linux files for v{}",
        files.len(),
        env!("CARGO_PKG_VERSION")
    );
}

fn installation(root: &Path) {
    for (name, bytes) in contents("0.18.0") {
        let path = root.join(&name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(
            &path,
            fs::Permissions::from_mode(if package::executable(&name) {
                0o755
            } else {
                0o644
            }),
        )
        .unwrap();
    }
}

fn fixture(root: &Path) -> (TempDir, Transaction) {
    installation(root);
    let stage = tempfile::Builder::new()
        .prefix(transaction::PREFIX)
        .rand_bytes(16)
        .tempdir_in(root)
        .unwrap();
    let next = stage.path().join("new");
    fs::create_dir(&next).unwrap();
    let mut names = Vec::new();
    for (name, bytes) in contents("0.18.1") {
        let target = next.join(&name);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, bytes).unwrap();
        fs::set_permissions(
            &target,
            fs::Permissions::from_mode(if package::executable(&name) {
                0o755
            } else {
                0o644
            }),
        )
        .unwrap();
        names.push(name);
    }
    names.sort_by_key(|name| (name == BINARY, name.clone()));
    let transaction = Transaction::create(stage.path(), &names).unwrap();
    transaction.install_helper(stage.path()).unwrap();
    (stage, transaction)
}

#[test]
fn package_guard_requires_a_matching_private_portable_installation() {
    for path in [
        "/usr/bin/bardwidth-bin",
        "/opt/bardwidth/bardwidth-bin",
        "/app/bardwidth-bin",
        "/var/lib/flatpak/bardwidth-bin",
    ] {
        assert!(managed_path(Path::new(path)));
    }
    let root = tempfile::tempdir().unwrap();
    installation(root.path());
    let binary = root.path().join(BINARY);
    assert!(portable_root(&binary, "0.18.0").is_ok());
    assert!(portable_root(&binary, "0.18.1").is_err());
    fs::remove_file(root.path().join(MARKER)).unwrap();
    assert!(portable_root(&binary, "0.18.0").is_err());
    fs::write(root.path().join(MARKER), marker("0.18.0")).unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o777)).unwrap();
    assert!(portable_root(&binary, "0.18.0").is_err());
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let link = root.path().join("linked");
    std::os::unix::fs::symlink(root.path(), &link).unwrap();
    assert!(portable_root(&link.join(BINARY), "0.18.0").is_err());
}

#[test]
fn interrupted_replacement_rolls_back_and_preserves_unrelated_files() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("my-notes.txt"), b"Keep me").unwrap();
    let (stage, mut transaction) = fixture(root.path());
    transaction::interrupt_after_first_file(&mut transaction, stage.path());
    assert!(recover(root.path()).unwrap());
    assert_eq!(
        fs::read(root.path().join("version.txt")).unwrap(),
        b"0.18.0\n"
    );
    assert_eq!(
        fs::read(root.path().join("my-notes.txt")).unwrap(),
        b"Keep me"
    );
    assert!(!stage.path().exists());
    assert!(!root.path().join(RECOVERY).exists());
}

#[test]
fn applied_update_retains_originals_until_confirmation_and_recovers_without_it() {
    for confirmed in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let (stage, mut transaction) = fixture(root.path());
        transaction.apply(stage.path()).unwrap();
        assert!(stage.path().join("old").join(BINARY).exists());
        assert!(transaction.cleanup(stage.path()).is_err());
        if confirmed {
            signal(stage.path(), "startup-confirmed").unwrap();
        }
        assert_eq!(recover(root.path()).unwrap(), !confirmed);
        let expected = if confirmed { b"0.18.1\n" } else { b"0.18.0\n" };
        assert_eq!(fs::read(root.path().join("version.txt")).unwrap(), expected);
        assert!(!root.path().join(RECOVERY).exists());
    }
}

#[test]
fn recovery_rejects_changed_files_unsafe_records_and_concurrent_updates() {
    let root = tempfile::tempdir().unwrap();
    let (stage, mut transaction) = fixture(root.path());
    let lock = transaction::lock(root.path()).unwrap();
    assert!(transaction::lock(root.path()).is_err());
    drop(lock);
    assert!(transaction::lock(root.path()).is_ok());
    transaction.apply(stage.path()).unwrap();
    fs::write(root.path().join("README.md"), b"Changed outside updater").unwrap();
    assert!(transaction.confirm(stage.path()).is_err());
    assert!(transaction.rollback(stage.path()).is_err());
    assert!(stage.path().join("old/README.md").exists());
    let mut record: serde_json::Value =
        serde_json::from_slice(&fs::read(stage.path().join(transaction::JOURNAL)).unwrap())
            .unwrap();
    record["files"][0]["name"] = "../../outside".into();
    fs::write(
        stage.path().join(transaction::JOURNAL),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    assert!(Transaction::read(stage.path()).is_err());
}

#[test]
fn replacement_process_must_confirm_startup_and_failed_or_hung_children_roll_back() {
    const TEST: &str = "update::linux::tests::replacement_process_must_confirm_startup_and_failed_or_hung_children_roll_back";
    const ROLE: &str = "BARDWIDTH_TEST_LINUX_STARTUP_ROLE";
    const STAGE: &str = "BARDWIDTH_TEST_LINUX_STARTUP_STAGE";
    if let Ok(role) = env::var(ROLE) {
        match role.as_str() {
            "confirmed" => {
                let stage = PathBuf::from(env::var_os(STAGE).unwrap());
                signal(&stage, "startup-confirmed").unwrap();
                thread::sleep(Duration::from_secs(3));
            }
            "failed" => std::process::exit(31),
            "hung" => thread::sleep(Duration::from_secs(20)),
            _ => panic!("Unknown Linux startup fixture"),
        }
        return;
    }
    for role in ["confirmed", "failed", "hung"] {
        let root = tempfile::tempdir().unwrap();
        let (stage, mut transaction) = fixture(root.path());
        transaction.apply(stage.path()).unwrap();
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", TEST])
            .env(ROLE, role)
            .env(STAGE, stage.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let result = monitor_startup(&mut child, stage.path(), Duration::from_millis(750)).unwrap();
        let _ = child.kill();
        child.wait().unwrap();
        assert_eq!(result, role == "confirmed");
        if result {
            transaction.confirm(stage.path()).unwrap();
        } else {
            transaction.rollback(stage.path()).unwrap();
        }
        transaction.cleanup(stage.path()).unwrap();
        let expected = if result { b"0.18.1\n" } else { b"0.18.0\n" };
        assert_eq!(fs::read(root.path().join("version.txt")).unwrap(), expected);
    }
}

#[test]
fn process_identity_waits_for_exit_and_does_not_confuse_reused_process_ids() {
    let current = Process::current().unwrap();
    assert!(current.running().unwrap());
    assert!(
        !Process {
            pid: current.pid,
            started: current.started + 1
        }
        .running()
        .unwrap()
    );
    assert!(current.wait(Duration::ZERO).is_err());
}

#[test]
fn recovery_helper_is_published_atomically_after_a_complete_verified_copy() {
    let root = tempfile::tempdir().unwrap();
    let (stage, transaction) = fixture(root.path());
    fs::remove_file(root.path().join(RECOVERY)).unwrap();
    assert!(transaction::fail_helper_copy(&transaction, stage.path()).is_err());
    assert!(!root.path().join(RECOVERY).exists());
    assert!(!recover(root.path()).unwrap());
    assert!(!stage.path().exists());
    assert_eq!(
        fs::read(root.path().join("version.txt")).unwrap(),
        b"0.18.0\n"
    );
    let (stage, transaction) = fixture(root.path());
    transaction.verify_helper(root.path()).unwrap();
    transaction.cleanup(stage.path()).unwrap();
}

#[test]
fn abandoned_preparation_does_not_own_changes_to_installed_files() {
    let root = tempfile::tempdir().unwrap();
    let (stage, _) = fixture(root.path());
    let edited = b"User notes added after preparing the update\n";
    fs::write(root.path().join("README.md"), edited).unwrap();
    assert!(!recover(root.path()).unwrap());
    assert_eq!(fs::read(root.path().join("README.md")).unwrap(), edited);
    assert!(!stage.path().exists());
    assert!(!root.path().join(RECOVERY).exists());
}
