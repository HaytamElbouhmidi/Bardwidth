//! Bardwidth v0.14.0 | Verified bundled helpers and portable first-use provisioning.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone)]
pub struct Runtime {
    pub helper: PathBuf,
    pub node: Option<PathBuf>,
}

const CANCELLED: &str = "YouTube setup was canceled.";

fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err(CANCELLED.into())
    } else {
        Ok(())
    }
}

#[cfg(not(any(
    windows,
    all(target_os = "linux", target_arch = "x86_64", target_env = "gnu")
)))]
pub fn prepare(cancel: &AtomicBool) -> Result<Runtime, String> {
    check_cancel(cancel)?;
    let paths = std::env::var_os("PATH").ok_or("Install yt-dlp to play YouTube audio.")?;
    let lookup = |name| {
        std::env::split_paths(&paths)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(name))
            .find(|path| path.is_file())
    };
    Ok(Runtime {
        helper: lookup("yt-dlp").ok_or("Install yt-dlp to play YouTube audio.")?,
        node: lookup("node"),
    })
}

#[cfg(not(any(
    windows,
    all(target_os = "linux", target_arch = "x86_64", target_env = "gnu")
)))]
pub fn setup_needed() -> bool {
    false
}

#[cfg(any(
    windows,
    all(target_os = "linux", target_arch = "x86_64", target_env = "gnu")
))]
pub use managed::{prepare, setup_needed};

#[cfg(any(
    windows,
    all(target_os = "linux", target_arch = "x86_64", target_env = "gnu")
))]
mod managed {
    use super::{Runtime, check_cancel};
    use sha2::{Digest, Sha256};
    use std::{
        env,
        fs::{self, File, OpenOptions},
        io::{self, Read, Write},
        path::{Path, PathBuf},
        sync::{
            Mutex, OnceLock, TryLockError,
            atomic::{AtomicBool, AtomicU64, Ordering},
        },
        thread,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };
    use ureq::{
        Agent,
        config::Config,
        tls::{RootCerts, TlsConfig, TlsProvider},
    };

    struct Asset {
        label: &'static str,
        file: &'static str,
        url: &'static str,
        bytes: u64,
        sha256: &'static str,
    }

    // SHA-256 and size are pinned to official release assets.
    #[cfg(windows)]
    const HELPER: Asset = Asset {
        label: "yt-dlp",
        file: "yt-dlp-2026.12.12.exe",
        url: "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp.exe",
        bytes: 23_676_803,
        sha256: "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6",
    };
    #[cfg(windows)]
    const NODE: Asset = Asset {
        label: "Node.js",
        file: "node-24.24.0.exe",
        url: "https://nodejs.org/dist/v24.24.0/win-x64/node.exe",
        bytes: 91_081_032,
        sha256: "48d1892809ac34d21aed7b21b3fbf6d6a4273b34a6637215e02f2d8fcefcb38e",
    };

    #[cfg(target_os = "linux")]
    const HELPER: Asset = Asset {
        label: "yt-dlp",
        file: "yt-dlp-linux-2026.12.12",
        url: "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp_linux",
        bytes: 41_443_808,
        sha256: "57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a",
    };
    #[cfg(target_os = "linux")]
    const NODE_ARCHIVE: Asset = Asset {
        label: "Node.js",
        file: "node-v24.24.0-linux-x64.tar.xz",
        url: "https://nodejs.org/dist/v24.24.0/node-v24.24.0-linux-x64.tar.xz",
        bytes: 32_331_820,
        sha256: "e18f625c59096773a08eabc889e41a9b44a265478ca3ad36441b66f8216dde17",
    };
    #[cfg(target_os = "linux")]
    const NODE: Asset = Asset {
        label: "Node.js",
        file: "node-linux-24.24.0",
        url: NODE_ARCHIVE.url,
        bytes: 126_954_960,
        sha256: "33a44002e9325102d5c6b62ded489d780fa5de598991538bc3c83187718ce48f",
    };

    const BUFFER_BYTES: usize = 32 * 1024;
    static READY: OnceLock<Runtime> = OnceLock::new();
    static PREPARING: Mutex<()> = Mutex::new(());
    static STAGE_ID: AtomicU64 = AtomicU64::new(0);

    #[cfg(windows)]
    fn directory() -> Option<PathBuf> {
        let base = PathBuf::from(env::var_os("LOCALAPPDATA")?);
        base.is_absolute()
            .then(|| base.join("Bardwidth").join("runtime"))
    }

    #[cfg(target_os = "linux")]
    fn directory() -> Option<PathBuf> {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .map(|path| path.join(".local").join("share"))
            })?;
        Some(base.join("Bardwidth").join("runtime"))
    }

    pub fn setup_needed() -> bool {
        #[cfg(windows)]
        {
            if crate::update::packaged_installation() != Ok(false) {
                return false;
            }
            if env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(Path::to_path_buf))
                .is_some_and(|root| {
                    let runtime = root.join("runtime");
                    runtime.join(HELPER.file).is_file() && runtime.join(NODE.file).is_file()
                })
            {
                return false;
            }
        }
        READY.get().is_none()
            && directory().is_none_or(|dir| {
                !dir.join(HELPER.file).is_file() || !dir.join(NODE.file).is_file()
            })
    }

    pub fn prepare(cancel: &AtomicBool) -> Result<Runtime, String> {
        check_cancel(cancel)?;
        if let Some(runtime) = READY.get() {
            return Ok(runtime.clone());
        }

        // Overlapping requests share the result and can cancel while waiting.
        let _guard = loop {
            check_cancel(cancel)?;
            match PREPARING.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(25)),
                Err(TryLockError::Poisoned(_)) => {
                    return Err("YouTube setup stopped unexpectedly. Restart Bardwidth.".into());
                }
            }
        };
        if let Some(runtime) = READY.get() {
            return Ok(runtime.clone());
        }
        #[cfg(windows)]
        {
            let packaged = crate::update::packaged_installation()?;
            let executable = env::current_exe()
                .map_err(|_| "Bardwidth could not find its installed components.")?;
            let bundled = executable
                .parent()
                .ok_or("Bardwidth could not find its installation folder.")?
                .join("runtime");
            if let Some(runtime) = bundled_runtime(&bundled, &HELPER, &NODE, cancel)? {
                let _ = READY.set(runtime.clone());
                return Ok(runtime);
            }
            if packaged {
                return Err("The packaged YouTube components are missing or damaged. Repair or update Bardwidth through Microsoft Store or its package provider.".into());
            }
        }
        let path = directory().ok_or("Bardwidth could not find a local app data folder.")?;
        let runtime = prepare_in(&path, cancel)?;
        let _ = READY.set(runtime.clone());
        Ok(runtime)
    }

    #[cfg(any(windows, test))]
    fn bundled_runtime(
        directory: &Path,
        helper: &Asset,
        node: &Asset,
        cancel: &AtomicBool,
    ) -> Result<Option<Runtime>, String> {
        check_cancel(cancel)?;
        let helper_path = directory.join(helper.file);
        let node_path = directory.join(node.file);
        if !matches_asset(&helper_path, helper, cancel)?
            || !matches_asset(&node_path, node, cancel)?
        {
            return Ok(None);
        }
        Ok(Some(Runtime {
            helper: helper_path,
            node: Some(node_path),
        }))
    }

    fn prepare_in(directory: &Path, cancel: &AtomicBool) -> Result<Runtime, String> {
        check_cancel(cancel)?;
        #[cfg(windows)]
        let create = fs::create_dir_all(directory);
        #[cfg(target_os = "linux")]
        let create = {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(directory)
        };
        create.map_err(|_| "Bardwidth could not create the YouTube component folder.")?;
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Config::builder()
            .https_only(true)
            .tls_config(tls)
            .max_redirects(5)
            .timeout_resolve(Some(Duration::from_secs(8)))
            .timeout_connect(Some(Duration::from_secs(12)))
            .timeout_per_read(Some(Duration::from_secs(8)))
            .timeout_per_write(Some(Duration::from_secs(8)))
            .timeout_recv_response(Some(Duration::from_secs(18)))
            .timeout_global(Some(Duration::from_secs(180)));
        #[cfg(target_os = "linux")]
        let config = config.proxy(crate::http::linux_https_proxy());
        let agent = Agent::new_with_config(config.build());
        let helper = install(&agent, directory, &HELPER, cancel)?;
        #[cfg(windows)]
        let node = install(&agent, directory, &NODE, cancel)?;
        #[cfg(target_os = "linux")]
        let node = install_node(&agent, directory, cancel)?;
        check_cancel(cancel)?;
        Ok(Runtime {
            helper,
            node: Some(node),
        })
    }

    fn install(
        agent: &Agent,
        directory: &Path,
        asset: &Asset,
        cancel: &AtomicBool,
    ) -> Result<PathBuf, String> {
        check_cancel(cancel)?;
        let destination = directory.join(asset.file);
        if matches_asset(&destination, asset, cancel)? {
            return Ok(destination);
        }
        let mut stage = fetch_verified(agent, directory, asset, cancel)?;
        publish_verified(&mut stage, &destination, asset, cancel)?;
        Ok(destination)
    }

    fn fetch_verified(
        agent: &Agent,
        directory: &Path,
        asset: &Asset,
        cancel: &AtomicBool,
    ) -> Result<Staging, String> {
        check_cancel(cancel)?;
        let response = agent
            .get(asset.url)
            .header("Accept-Encoding", "identity")
            .call()
            .map_err(|_| format!("Could not download {} for YouTube. Try again.", asset.label))?;
        check_cancel(cancel)?;
        if response.status() != 200
            || response
                .headers()
                .get("Content-Length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .is_some_and(|size| size != asset.bytes)
        {
            return Err(format!(
                "The {} download has an unexpected size.",
                asset.label
            ));
        }
        let reader = response
            .into_body()
            .into_with_config()
            .limit(asset.bytes + 1)
            .reader();
        let mut stage = Staging::new(directory, asset.file)
            .map_err(|_| format!("Could not save the {} download.", asset.label))?;
        let valid = copy_verified(
            reader,
            stage.file.as_mut().expect("staging file is open"),
            asset,
            cancel,
        )?;
        if !valid {
            return Err(format!(
                "The {} download did not pass verification.",
                asset.label
            ));
        }
        Ok(stage)
    }

    fn publish_verified(
        stage: &mut Staging,
        destination: &Path,
        asset: &Asset,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        check_cancel(cancel)?;
        if stage.publish(destination).is_err() && !matches_asset(destination, asset, cancel)? {
            return Err(format!(
                "Could not install the verified {} component.",
                asset.label
            ));
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn install_node(
        agent: &Agent,
        directory: &Path,
        cancel: &AtomicBool,
    ) -> Result<PathBuf, String> {
        let destination = directory.join(NODE.file);
        if matches_asset(&destination, &NODE, cancel)? {
            return Ok(destination);
        }
        let mut archive = fetch_verified(agent, directory, &NODE_ARCHIVE, cancel)?;
        let mut stage =
            Staging::new(directory, NODE.file).map_err(|_| "Bardwidth could not save Node.js.")?;
        unpack_node(
            archive.file.as_mut().expect("staging file is open"),
            stage.file.as_mut().expect("staging file is open"),
            cancel,
        )?;
        publish_verified(&mut stage, &destination, &NODE, cancel)?;
        Ok(destination)
    }

    #[cfg(target_os = "linux")]
    fn unpack_node(
        archive: &mut File,
        writer: impl Write,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        use std::io::{Seek, SeekFrom};
        use xz2::{read::XzDecoder, stream::Stream};

        const NODE_ENTRY: &[u8] = b"node-v24.24.0-linux-x64/bin/node";
        // This release uses a 64 MiB LZMA2 dictionary plus decoder overhead.
        const XZ_MEMORY_LIMIT: u64 = 72 * 1024 * 1024;
        const TAR_LIMIT: u64 = 208 * 1024 * 1024;
        const ARCHIVE_ERROR: &str = "Bardwidth could not read the verified Node.js package.";

        check_cancel(cancel)?;
        archive
            .seek(SeekFrom::Start(0))
            .map_err(|_| ARCHIVE_ERROR)?;
        let stream = Stream::new_stream_decoder(XZ_MEMORY_LIMIT, 0).map_err(|_| ARCHIVE_ERROR)?;
        let decoder = XzDecoder::new_stream(archive, stream);
        let mut tar = tar::Archive::new(decoder.take(TAR_LIMIT));
        let entries = tar.entries().map_err(|_| ARCHIVE_ERROR)?;
        for entry in entries {
            check_cancel(cancel)?;
            let entry = entry.map_err(|_| ARCHIVE_ERROR)?;
            if entry.path_bytes().as_ref() != NODE_ENTRY {
                continue;
            }
            if !entry.header().entry_type().is_file() || entry.size() != NODE.bytes {
                return Err("The Node.js package contains an unexpected executable.".into());
            }
            return if copy_verified(entry, writer, &NODE, cancel)? {
                Ok(())
            } else {
                Err("The unpacked Node.js executable did not pass verification.".into())
            };
        }
        Err("The verified Node.js package is missing its executable.".into())
    }

    fn matches_asset(path: &Path, asset: &Asset, cancel: &AtomicBool) -> Result<bool, String> {
        let Ok(metadata) = path.symlink_metadata() else {
            return Ok(false);
        };
        if !metadata.is_file() || metadata.len() != asset.bytes {
            return Ok(false);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Ok(false);
            }
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o100 == 0 {
                return Ok(false);
            }
        }
        let file = File::open(path)
            .map_err(|_| format!("Could not read the installed {}.", asset.label))?;
        copy_verified(file, io::sink(), asset, cancel)
    }

    fn copy_verified(
        mut reader: impl Read,
        mut writer: impl Write,
        asset: &Asset,
        cancel: &AtomicBool,
    ) -> Result<bool, String> {
        let mut digest = Sha256::new();
        let mut buffer = [0_u8; BUFFER_BYTES];
        let mut total = 0;
        loop {
            check_cancel(cancel)?;
            let count = reader
                .read(&mut buffer)
                .map_err(|_| format!("Could not read the {} component.", asset.label))?;
            if count == 0 {
                break;
            }
            total += count as u64;
            if total > asset.bytes {
                return Ok(false);
            }
            let bytes = &buffer[..count];
            digest.update(bytes);
            writer
                .write_all(bytes)
                .map_err(|_| format!("Could not write the {} component.", asset.label))?;
        }
        check_cancel(cancel)?;
        Ok(total == asset.bytes && format!("{:x}", digest.finalize()) == asset.sha256)
    }

    struct Staging {
        path: PathBuf,
        file: Option<File>,
    }

    impl Staging {
        fn new(directory: &Path, name: &str) -> io::Result<Self> {
            let id = STAGE_ID.fetch_add(1, Ordering::Relaxed);
            let clock = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let process = std::process::id();
            let path = directory.join(format!("{name}.{process}.{clock}.{id}.part"));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(target_os = "linux")]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.read(true).mode(0o600);
            }
            let file = options.open(&path)?;
            Ok(Self {
                path,
                file: Some(file),
            })
        }

        fn publish(&mut self, destination: &Path) -> io::Result<()> {
            if let Some(file) = self.file.take() {
                #[cfg(target_os = "linux")]
                {
                    use std::os::unix::fs::PermissionsExt;
                    file.set_permissions(fs::Permissions::from_mode(0o700))?;
                }
                file.sync_all()?;
            }
            fs::rename(&self.path, destination)
        }
    }

    impl Drop for Staging {
        fn drop(&mut self) {
            drop(self.file.take());
            let _ = fs::remove_file(&self.path);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn bundled_helpers_require_both_pinned_files_without_network_setup() {
            let root = tempfile::tempdir().unwrap();
            let helper = Asset {
                label: "test helper",
                file: "helper.bin",
                url: "https://invalid.example/unused",
                bytes: 3,
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            };
            let node = Asset {
                file: "node.bin",
                ..helper
            };
            let cancel = AtomicBool::new(false);
            assert!(
                bundled_runtime(root.path(), &helper, &node, &cancel)
                    .unwrap()
                    .is_none()
            );
            for file in [helper.file, node.file] {
                let path = root.path().join(file);
                fs::write(&path, b"abc").unwrap();
                #[cfg(target_os = "linux")]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
                }
            }
            let runtime = bundled_runtime(root.path(), &helper, &node, &cancel)
                .unwrap()
                .unwrap();
            assert_eq!(runtime.helper, root.path().join(helper.file));
            assert_eq!(runtime.node, Some(root.path().join(node.file)));
            fs::write(root.path().join(node.file), b"bad").unwrap();
            assert!(
                bundled_runtime(root.path(), &helper, &node, &cancel)
                    .unwrap()
                    .is_none()
            );
            cancel.store(true, Ordering::Relaxed);
            assert!(bundled_runtime(root.path(), &helper, &node, &cancel).is_err());
        }

        #[test]
        fn verifier_rejects_corruption_and_size_mismatch() {
            let bytes = b"abc";
            let asset = Asset {
                label: "fixture",
                file: "fixture.exe",
                url: "https://example.invalid",
                bytes: 3,
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            };
            let cancel = AtomicBool::new(false);
            let copy = |source: &[u8]| copy_verified(source, io::sink(), &asset, &cancel).unwrap();
            assert!(copy(bytes));
            assert!(!copy(b"ab"));
            assert!(!copy(b"abcd"));
            assert!(!copy(b"abd"));
            cancel.store(true, Ordering::Relaxed);
            assert!(copy_verified(bytes.as_slice(), io::sink(), &asset, &cancel).is_err());
        }

        #[cfg(windows)]
        #[test]
        #[ignore = "downloads the official Windows runtime components"]
        fn windows_can_prepare_youtube_runtime() {
            prepare_official_runtime();
        }

        #[cfg(target_os = "linux")]
        #[test]
        #[ignore = "downloads the official Linux x64 runtime components"]
        fn linux_can_prepare_youtube_runtime() {
            prepare_official_runtime();
        }

        fn prepare_official_runtime() {
            struct Directory(PathBuf);
            impl Drop for Directory {
                fn drop(&mut self) {
                    let _ = fs::remove_dir_all(&self.0);
                }
            }
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path =
                env::temp_dir().join(format!("bardwidth-runtime-{}-{unique}", std::process::id()));
            fs::create_dir(&path).unwrap();
            let directory = Directory(path);
            let cancel = AtomicBool::new(false);
            let runtime = prepare_in(&directory.0, &cancel).unwrap();
            assert!(matches_asset(&runtime.helper, &HELPER, &cancel).unwrap());
            assert!(matches_asset(&runtime.node.unwrap(), &NODE, &cancel).unwrap());
            assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 2);
        }
    }
}
