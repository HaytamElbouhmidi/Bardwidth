//! Bardwidth v0.5.0 | First-use provisioning of verified YouTube helpers.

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

#[cfg(not(windows))]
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

#[cfg(not(windows))]
pub fn setup_needed() -> bool {
    false
}

#[cfg(windows)]
pub use windows::{prepare, setup_needed};

#[cfg(windows)]
mod windows {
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

    // SHA-256 and size are pinned to the official Windows x64 release assets.
    const HELPER: Asset = Asset {
        label: "yt-dlp",
        file: "yt-dlp-2026.12.06.exe",
        url: "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.06/yt-dlp.exe",
        bytes: 23_634_477,
        sha256: "ac8abef21e2c2a6a341cff7969b05497aad40390b22beb5ab1bd1cdcf8792df5",
    };
    const NODE: Asset = Asset {
        label: "Node.js",
        file: "node-24.24.0.exe",
        url: "https://nodejs.org/dist/v24.24.0/win-x64/node.exe",
        bytes: 91_081_032,
        sha256: "48d1892809ac34d21aed7b21b3fbf6d6a4273b34a6637215e02f2d8fcefcb38e",
    };

    const BUFFER_BYTES: usize = 32 * 1024;
    static READY: OnceLock<Runtime> = OnceLock::new();
    static PREPARING: Mutex<()> = Mutex::new(());
    static STAGE_ID: AtomicU64 = AtomicU64::new(0);

    fn directory() -> Option<PathBuf> {
        let base = PathBuf::from(env::var_os("LOCALAPPDATA")?);
        base.is_absolute()
            .then(|| base.join("Bardwidth").join("runtime"))
    }

    pub fn setup_needed() -> bool {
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
        let path =
            directory().ok_or("Bardwidth could not find the Windows local app data folder.")?;
        let runtime = prepare_in(&path, cancel)?;
        let _ = READY.set(runtime.clone());
        Ok(runtime)
    }

    fn prepare_in(directory: &Path, cancel: &AtomicBool) -> Result<Runtime, String> {
        check_cancel(cancel)?;
        fs::create_dir_all(directory)
            .map_err(|_| "Bardwidth could not create the YouTube component folder.")?;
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
            .timeout_global(Some(Duration::from_secs(180)))
            .build();
        let agent = Agent::new_with_config(config);
        let helper = install(&agent, directory, &HELPER, cancel)?;
        let node = install(&agent, directory, &NODE, cancel)?;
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
        if stage.publish(&destination).is_err() && !matches_asset(&destination, asset, cancel)? {
            return Err(format!(
                "Could not install the verified {} component.",
                asset.label
            ));
        }
        Ok(destination)
    }

    fn matches_asset(path: &Path, asset: &Asset, cancel: &AtomicBool) -> Result<bool, String> {
        let Ok(metadata) = path.symlink_metadata() else {
            return Ok(false);
        };
        if !metadata.is_file() || metadata.len() != asset.bytes {
            return Ok(false);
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
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?;
            Ok(Self {
                path,
                file: Some(file),
            })
        }

        fn publish(&mut self, destination: &Path) -> io::Result<()> {
            if let Some(file) = self.file.take() {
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

        #[test]
        #[ignore = "downloads the official Windows runtime components"]
        fn windows_can_prepare_youtube_runtime() {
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
