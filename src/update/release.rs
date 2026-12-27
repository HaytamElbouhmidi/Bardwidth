//! Bardwidth v0.18.0 | Verify official Windows and Linux release assets.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    time::{Duration, Instant},
};
use ureq::{
    Agent,
    config::Config,
    http::Response,
    tls::{RootCerts, TlsConfig, TlsProvider},
};
use url::Url;

const RELEASE_API: &str = "https://api.github.com/repos/HaytamElbouhmidi/Bardwidth/releases/latest";
const RELEASE_ROOT: &str = "https://github.com/HaytamElbouhmidi/Bardwidth/releases/download";
#[cfg(any(windows, test))]
const ASSET_NAME: &str = "Bardwidth-Windows-x64-full.zip";
#[cfg(any(windows, test))]
const LEGACY_ASSET_NAME: &str = "Bardwidth-Windows-x64.zip";
#[cfg(target_os = "linux")]
const LINUX_ASSET_NAME: &str = "Bardwidth-Linux-x64.tar.gz";
const USER_AGENT: &str = concat!("Bardwidth/", env!("CARGO_PKG_VERSION"));
const METADATA_BYTES: u64 = 1024 * 1024;
const MAX_ZIP_BYTES: u64 = 256 * 1024 * 1024;
#[cfg(any(windows, test))]
const MAX_LEGACY_ZIP_BYTES: u64 = 96 * 1024 * 1024;
const CHECK_TIMEOUT: Duration = Duration::from_secs(18);
const ZIP_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_REDIRECTS: usize = 3;

#[derive(Clone, Debug)]
pub(crate) struct Release {
    pub(crate) version: String,
    #[cfg(any(windows, test))]
    pub(super) includes_runtime: bool,
    url: Url,
    size: u64,
    sha256: String,
}

impl Release {
    pub(crate) fn display_version(&self) -> String {
        format!("{}.0", self.version)
    }
}

#[derive(Deserialize)]
struct ReleaseMetadata {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<AssetMetadata>,
}

#[derive(Deserialize)]
struct AssetMetadata {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

pub(super) fn check() -> Result<Option<Release>, String> {
    #[cfg(target_os = "linux")]
    let platform = Platform::Linux;
    #[cfg(not(target_os = "linux"))]
    let platform = Platform::Windows;
    fetch_for(env!("CARGO_PKG_VERSION"), platform)
}

#[cfg(test)]
fn check_for(installed: &str) -> Result<Option<Release>, String> {
    fetch_for(installed, Platform::Windows)
}

#[derive(Clone, Copy)]
enum Platform {
    #[cfg(any(windows, test))]
    Windows,
    #[cfg(target_os = "linux")]
    Linux,
}

fn fetch_for(installed: &str, platform: Platform) -> Result<Option<Release>, String> {
    let response = agent(CHECK_TIMEOUT)
        .get(RELEASE_API)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(|_| "Could not connect to GitHub to check for a Bardwidth update.")?;
    if response.status() != 200 {
        return Err("GitHub did not return the latest Bardwidth release.".into());
    }
    let bytes = response
        .into_body()
        .into_with_config()
        .limit(METADATA_BYTES)
        .read_to_vec()
        .map_err(|_| "Could not read the Bardwidth release details.")?;
    select_platform(&bytes, installed, platform).map_err(str::to_owned)
}

#[cfg(test)]
fn select_release(bytes: &[u8], installed: &str) -> Result<Option<Release>, &'static str> {
    select_platform(bytes, installed, Platform::Windows)
}

fn select_platform(
    bytes: &[u8],
    installed: &str,
    platform: Platform,
) -> Result<Option<Release>, &'static str> {
    let metadata: ReleaseMetadata =
        serde_json::from_slice(bytes).map_err(|_| "GitHub returned invalid release details.")?;
    if metadata.draft || metadata.prerelease {
        return Ok(None);
    }
    let version = metadata
        .tag_name
        .strip_prefix('v')
        .ok_or("The latest release has an invalid version.")?;
    let latest_version =
        version_parts(version).ok_or("The latest release has an invalid version.")?;
    let installed_version =
        version_parts(installed).ok_or("This Bardwidth build has an invalid version.")?;
    if latest_version <= installed_version {
        return Ok(None);
    }

    let (asset_name, maximum) = match platform {
        #[cfg(any(windows, test))]
        Platform::Windows => {
            if metadata.assets.iter().any(|asset| asset.name == ASSET_NAME) {
                (ASSET_NAME, MAX_ZIP_BYTES)
            } else {
                (LEGACY_ASSET_NAME, MAX_LEGACY_ZIP_BYTES)
            }
        }
        #[cfg(target_os = "linux")]
        Platform::Linux => (LINUX_ASSET_NAME, MAX_ZIP_BYTES),
    };
    let mut matching = metadata
        .assets
        .into_iter()
        .filter(|asset| asset.name == asset_name);
    let asset = matching
        .next()
        .ok_or("The latest release has no update archive.")?;
    if matching.next().is_some() {
        return Err("The latest release has multiple update archives.");
    }
    let exact_url = format!("{RELEASE_ROOT}/{}/{asset_name}", metadata.tag_name);
    if asset.browser_download_url != exact_url {
        return Err("The update archive does not belong to the expected Bardwidth release.");
    }
    if asset.size == 0 || asset.size > maximum {
        return Err("The update archive has an unsupported size.");
    }
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or("The update archive is missing a valid SHA-256 checksum.")?
        .to_ascii_lowercase();
    let url = Url::parse(&exact_url).map_err(|_| "The update archive link is invalid.")?;
    Ok(Some(Release {
        version: version.to_owned(),
        #[cfg(any(windows, test))]
        includes_runtime: asset_name == ASSET_NAME,
        url,
        size: asset.size,
        sha256,
    }))
}

pub(super) fn version_parts(version: &str) -> Option<[u32; 3]> {
    let mut components = version.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = components.next()?;
        if part.is_empty()
            || !part.bytes().all(|byte| byte.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return None;
        }
        *number = part.parse().ok()?;
    }
    components.next().is_none().then_some(numbers)
}

fn agent(timeout: Duration) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = Config::builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .timeout_global(Some(timeout));
    #[cfg(target_os = "linux")]
    let config = config.proxy(crate::http::linux_https_proxy());
    Agent::new_with_config(config.build())
}

pub(super) fn download(release: &Release, path: &Path) -> Result<(), String> {
    write_new(path, |file| {
        let client = agent(ZIP_TIMEOUT);
        let deadline = Instant::now() + ZIP_TIMEOUT;
        let response = follow_asset(&release.url, |url| {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("Downloading the update timed out.");
            }
            client
                .get(url.as_str())
                .config()
                .timeout_global(Some(remaining))
                .build()
                .header("User-Agent", USER_AGENT)
                .header("Accept", "application/octet-stream")
                .header("Accept-Encoding", "identity")
                .call()
                .map_err(|_| "Could not download the update archive from GitHub.")
        })?;
        verify_content_length(&response, release.size)?;
        let reader = response
            .into_body()
            .into_with_config()
            .limit(release.size + 1)
            .reader();
        copy_verified(reader, file, release)
    })
    .map_err(str::to_owned)
}

fn follow_asset<B>(
    initial: &Url,
    mut get: impl FnMut(&Url) -> Result<Response<B>, &'static str>,
) -> Result<Response<B>, &'static str> {
    let mut current = initial.clone();
    for hop in 0..=MAX_REDIRECTS {
        let response = get(&current)?;
        match response.status().as_u16() {
            200 => return Ok(response),
            301 | 302 | 303 | 307 | 308 if hop < MAX_REDIRECTS => {
                let location = response
                    .headers()
                    .get("Location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or("GitHub returned an invalid update redirect.")?;
                current = asset_redirect(&current, location)
                    .ok_or("The update redirected outside GitHub’s release storage.")?;
            }
            301 | 302 | 303 | 307 | 308 => {
                return Err("The update redirected too many times.");
            }
            _ => return Err("GitHub did not return the update archive."),
        }
    }
    Err("The update redirected too many times.")
}

fn asset_redirect(from: &Url, location: &str) -> Option<Url> {
    let url = from.join(location).ok()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
        && matches!(
            url.host_str(),
            Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
        ))
    .then_some(url)
}

fn verify_content_length<B>(response: &Response<B>, expected: u64) -> Result<(), &'static str> {
    if let Some(length) = response.headers().get("Content-Length")
        && length.to_str().ok().and_then(|value| value.parse().ok()) != Some(expected)
    {
        return Err("The update archive does not match the published size.");
    }
    Ok(())
}

fn write_new(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| "Could not create a new file for the update.")?;
    let result = write(&mut file).and_then(|()| {
        file.sync_all()
            .map_err(|_| "Could not save the update archive.")
    });
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

fn copy_verified(
    mut reader: impl Read,
    mut destination: impl Write,
    release: &Release,
) -> Result<(), &'static str> {
    let mut digest = Sha256::new();
    let mut total = 0;
    let mut buffer = [0; 32 * 1024];
    loop {
        let max = (release.size - total + 1).min(buffer.len() as u64) as usize;
        let read = reader
            .read(&mut buffer[..max])
            .map_err(|_| "Could not read the update archive.")?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > release.size {
            return Err("The update archive does not match the published size.");
        }
        digest.update(&buffer[..read]);
        destination
            .write_all(&buffer[..read])
            .map_err(|_| "Could not save the update archive.")?;
    }
    if total != release.size {
        return Err("The update archive does not match the published size.");
    }
    if format!("{:x}", digest.finalize()) != release.sha256 {
        return Err("The update archive did not pass SHA-256 verification.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::time::{SystemTime, UNIX_EPOCH};

    const GOOD_DIGEST: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn metadata(tag: &str) -> Value {
        json!({
            "tag_name": tag,
            "draft": false,
            "prerelease": false,
            "assets": [{
                "name": ASSET_NAME,
                "browser_download_url": format!("{RELEASE_ROOT}/{tag}/{ASSET_NAME}"),
                "size": 3,
                "digest": format!("sha256:{GOOD_DIGEST}"),
            }]
        })
    }

    fn select(data: &Value) -> Result<Option<Release>, &'static str> {
        select_release(&serde_json::to_vec(data).unwrap(), "0.9.0")
    }

    #[test]
    #[ignore = "checks the published Windows ZIP without launching the download"]
    fn published_windows_zip_can_be_staged() {
        let latest = check_for("0.0.0").unwrap().unwrap();
        let stage = tempfile::tempdir().unwrap();
        let archive = stage.path().join("test.zip");
        download(&latest, &archive).unwrap();
        let out = stage.path().join("ready");
        fs::create_dir(&out).unwrap();
        let files = crate::update::package::unpack(&archive, &out).unwrap();
        if latest.includes_runtime {
            crate::update::package::require_runtime(&files).unwrap();
        }
        assert!(files.iter().any(|file| file == Path::new("Bardwidth.exe")));
        println!("Verified the Windows ZIP for v{}", latest.version);
    }

    #[test]
    fn finding_a_new_version_waits_for_an_install_click() {
        use crate::update::{Outcome, Status, Updates, mpsc};
        let release = select(&metadata("v0.10.0")).unwrap();
        let mut updates = Updates::load(None);
        let (tx, rx) = mpsc::channel();
        updates.pending = Some(rx);
        updates.status = Status::Checking;
        tx.send(Ok(Outcome::Checked(release))).unwrap();
        let ctx = eframe::egui::Context::default();
        updates.poll(&ctx);
        updates.poll(&ctx);
        assert!(matches!(updates.status, Status::Available(_)));
        assert!(!updates.busy() && updates.pending.is_none());
    }

    #[test]
    fn user_visible_version_matches_the_package_and_preserves_the_tag() {
        let release = select(&metadata("v2.0.2")).unwrap().unwrap();
        assert_eq!(release.display_version(), "2.0.2.0");
        assert_eq!(release.version, "2.0.2");
        assert_eq!(
            crate::DISPLAY_VERSION,
            concat!(env!("CARGO_PKG_VERSION"), ".0")
        );
    }

    #[test]
    fn compares_stable_versions_numerically_without_downgrades() {
        let release = select(&metadata("v0.10.0")).unwrap().unwrap();
        assert_eq!(release.version, "0.10.0");
        assert_eq!(release.size, 3);
        assert_eq!(release.sha256, GOOD_DIGEST);
        assert!(select(&metadata("v0.9.0")).unwrap().is_none());
        assert!(select(&metadata("v0.8.10")).unwrap().is_none());
        for tag in [
            "v0.09.1",
            "0.9.1",
            "v0.9.1-beta",
            "v0.9.1+build",
            "v+1.0.0",
            "v1.0",
            "v1.0.0.0",
            "v4294967296.0.0",
        ] {
            assert!(select(&metadata(tag)).is_err(), "unexpected tag {tag}");
        }
    }

    #[test]
    fn prefers_the_full_asset_and_retains_bounded_legacy_compatibility() {
        let full = metadata("v1.0.0")["assets"][0].clone();
        let mut legacy = full.clone();
        legacy["name"] = json!(LEGACY_ASSET_NAME);
        legacy["browser_download_url"] =
            json!(format!("{RELEASE_ROOT}/v1.0.0/{LEGACY_ASSET_NAME}"));
        let mut data = metadata("v1.0.0");
        data["assets"] = json!([legacy.clone(), full]);
        let selected = select(&data).unwrap().unwrap();
        assert!(selected.includes_runtime);
        assert!(selected.url.path().ends_with(ASSET_NAME));
        data["assets"] = json!([legacy.clone()]);
        let selected = select(&data).unwrap().unwrap();
        assert!(!selected.includes_runtime);
        assert!(selected.url.path().ends_with(LEGACY_ASSET_NAME));
        data["assets"][0]["size"] = json!(MAX_LEGACY_ZIP_BYTES + 1);
        assert!(select(&data).is_err());
        data["assets"] = json!([legacy, metadata("v1.0.0")["assets"][0]]);
        data["assets"][1]["digest"] = Value::Null;
        assert!(
            select(&data).is_err(),
            "invalid full assets cannot downgrade to a legacy asset"
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn linux_requires_its_exact_unique_asset_without_windows_fallback() {
        let mut data = metadata("v1.0.0");
        let select_linux = |data: &Value| {
            select_platform(
                &serde_json::to_vec(data).unwrap(),
                "0.18.0",
                Platform::Linux,
            )
        };
        assert!(select_linux(&data).is_err());
        let mut asset = data["assets"][0].clone();
        asset["name"] = json!(LINUX_ASSET_NAME);
        asset["browser_download_url"] = json!(format!("{RELEASE_ROOT}/v1.0.0/{LINUX_ASSET_NAME}"));
        data["assets"].as_array_mut().unwrap().push(asset.clone());
        let selected = select_linux(&data).unwrap().unwrap();
        assert!(selected.url.path().ends_with(LINUX_ASSET_NAME));
        assert!(!selected.includes_runtime);
        data["assets"].as_array_mut().unwrap().push(asset.clone());
        assert!(select_linux(&data).is_err());
        data["assets"] = json!([asset]);
        data["assets"][0]["digest"] = Value::Null;
        assert!(select_linux(&data).is_err());
        data["assets"][0]["digest"] = json!(format!("sha256:{GOOD_DIGEST}"));
        data["assets"][0]["browser_download_url"] =
            json!(format!("{RELEASE_ROOT}/v0.18.1/{LINUX_ASSET_NAME}"));
        assert!(select_linux(&data).is_err());
    }

    #[test]
    fn ignores_draft_and_prerelease_entries() {
        let mut data = metadata("v1.0.0");
        data["draft"] = json!(true);
        assert!(select(&data).unwrap().is_none());
        data["draft"] = json!(false);
        data["prerelease"] = json!(true);
        assert!(select(&data).unwrap().is_none());
    }

    #[test]
    fn requires_the_exact_unique_archive_and_release_url() {
        let asset = &metadata("v1.0.0")["assets"][0];
        let mut data = metadata("v1.0.0");
        data["assets"] = json!([asset, asset]);
        assert!(select(&data).is_err());
        let known_url = asset["browser_download_url"].as_str().unwrap();
        let mut data = metadata("v1.0.0");
        for wrong in [
            format!("{known_url}?token=value"),
            known_url.replace("v1.0.0", "v2.0.0"),
            known_url.replace("/Bardwidth/", "/Other/"),
            known_url.replace("https", "http"),
            known_url.replace("github.com", "github.com.example.org"),
            known_url.replace("github.com", "user@github.com"),
        ] {
            data["assets"][0]["browser_download_url"] = json!(wrong);
            assert!(select(&data).is_err());
        }
        data["assets"][0]["browser_download_url"] = json!(known_url);
        data["assets"][0]["name"] = json!("Bardwidth-Linux-x64.tar.gz");
        assert!(select(&data).is_err());
    }

    #[test]
    fn requires_a_bounded_size_and_valid_digest() {
        let mut data = metadata("v1.0.0");
        for size in [0, MAX_ZIP_BYTES + 1] {
            data["assets"][0]["size"] = json!(size);
            assert!(select(&data).is_err());
        }
        data["assets"][0]["size"] = json!(MAX_ZIP_BYTES);
        assert!(select(&data).unwrap().is_some());
        for digest in [
            Value::Null,
            json!("md5:abcd"),
            json!("sha256:bad"),
            json!("sha256:".to_owned() + &"g".repeat(64)),
        ] {
            data["assets"][0]["digest"] = digest;
            assert!(select(&data).is_err());
        }
    }

    #[test]
    fn verifies_https_cdn_redirects_before_fetching_them() {
        let release = select(&metadata("v1.0.0")).unwrap().unwrap();
        let allowed = "https://release-assets.githubusercontent.com/github-production-release-asset/asset?sig=placeholder";
        let mut visited = Vec::new();
        let response = follow_asset(&release.url, |url| {
            visited.push(url.to_string());
            if visited.len() == 1 {
                Ok(Response::builder()
                    .status(302)
                    .header("Location", allowed)
                    .body(())
                    .unwrap())
            } else {
                Ok(Response::builder().status(200).body(()).unwrap())
            }
        })
        .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(visited, [release.url.as_str(), allowed]);

        for location in [
            "http://release-assets.githubusercontent.com/asset",
            "https://release-assets.githubusercontent.com.attacker.invalid/asset",
            "https://name@release-assets.githubusercontent.com/asset",
            "https://release-assets.githubusercontent.com:8443/asset",
            "https://release-assets.githubusercontent.com/asset#hidden",
            "/HaytamElbouhmidi/Bardwidth/archive.zip",
            "https://api.github.com/asset",
        ] {
            let mut requests = 0;
            let result = follow_asset(&release.url, |_| {
                requests += 1;
                Ok(Response::builder()
                    .status(302)
                    .header("Location", location)
                    .body(())
                    .unwrap())
            });
            assert!(result.is_err(), "unexpected redirect to {location}");
            assert_eq!(requests, 1);
        }
    }

    #[test]
    fn bounds_redirects_and_checks_response_size() {
        let release = select(&metadata("v1.0.0")).unwrap().unwrap();
        let mut requests = 0;
        assert!(
            follow_asset(&release.url, |_| {
                requests += 1;
                Ok(Response::builder()
                    .status(302)
                    .header("Location", "https://objects.githubusercontent.com/asset")
                    .body(())
                    .unwrap())
            })
            .is_err()
        );
        assert_eq!(requests, MAX_REDIRECTS + 1);
        let empty = Response::builder().body(()).unwrap();
        assert!(verify_content_length(&empty, release.size).is_ok());
        for length in ["0", "4", "99999999", "invalid"] {
            let response = Response::builder()
                .header("Content-Length", length)
                .body(())
                .unwrap();
            assert!(verify_content_length(&response, release.size).is_err());
        }
    }

    #[test]
    fn checks_streamed_size_and_hash_and_keeps_only_verified_downloads() {
        let release = select(&metadata("v1.0.0")).unwrap().unwrap();
        let directory = std::env::temp_dir().join(format!(
            "bardwidth-update-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join(ASSET_NAME);

        for bad_zip in [b"ab".as_slice(), b"abcd".as_slice(), b"xyz".as_slice()] {
            assert!(write_new(&path, |file| copy_verified(bad_zip, file, &release)).is_err());
            assert!(!path.exists());
        }
        write_new(&path, |file| {
            copy_verified(b"abc".as_slice(), file, &release)
        })
        .unwrap();
        assert!(write_new(&path, |_| panic!("existing file should be untouched")).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    #[ignore = "queries public GitHub release metadata"]
    fn public_metadata_is_available() {
        assert!(check().is_ok());
    }
}
