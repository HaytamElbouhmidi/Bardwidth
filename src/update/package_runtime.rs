//! Bardwidth v0.14.0 | Verify helper payloads inside an authenticated release ZIP.

use super::{MIB, invalid, io_error, validate_executable};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::Read,
    path::Path,
};

pub(super) const MANIFEST: &str = "runtime/components.json";
const LICENSES: [&str; 3] = [
    "licenses/Node-LICENSE.txt",
    "licenses/yt-dlp-LICENSE.txt",
    "licenses/yt-dlp-THIRD-PARTY-LICENSES.txt",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    components: Vec<Component>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Component {
    name: String,
    file: String,
    bytes: u64,
    sha256: String,
}

pub(super) fn file_limit(name: &str) -> Option<u64> {
    match name {
        "runtime/" | "licenses/" => Some(0),
        MANIFEST => Some(16 * 1024),
        name if LICENSES.contains(&name) => Some(MIB),
        name if name.strip_prefix("runtime/").is_some_and(is_helper) => Some(64 * MIB),
        name if name.strip_prefix("runtime/").is_some_and(is_node) => Some(128 * MIB),
        _ => None,
    }
}

fn parts<'a>(name: &'a str, prefix: &str) -> Option<Vec<&'a str>> {
    let version = name.strip_prefix(prefix)?.strip_suffix(".exe")?;
    let parts: Vec<_> = version.split('.').collect();
    (parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 5 && part.bytes().all(|byte| byte.is_ascii_digit())
        }))
    .then_some(parts)
}

fn is_helper(name: &str) -> bool {
    let Some(parts) = parts(name, "yt-dlp-") else {
        return false;
    };
    parts[0].len() == 4
        && parts[0].parse::<u32>().is_ok_and(|year| year >= 2020)
        && parts[1].len() == 2
        && parts[1]
            .parse::<u32>()
            .is_ok_and(|month| (1..=12).contains(&month))
        && parts[2].len() == 2
        && parts[2]
            .parse::<u32>()
            .is_ok_and(|day| (1..=31).contains(&day))
}

fn is_node(name: &str) -> bool {
    parts(name, "node-").is_some_and(|parts| {
        parts
            .iter()
            .all(|part| part.len() == 1 || !part.starts_with('0'))
    })
}

pub(super) fn verify<'a>(
    destination: &Path,
    files: impl Iterator<Item = &'a Path>,
) -> Result<(), String> {
    let names: HashSet<_> = files
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect();
    if !names
        .iter()
        .any(|name| name.starts_with("runtime/") || name.starts_with("licenses/"))
    {
        return Ok(());
    }
    if !names.contains(MANIFEST) || LICENSES.iter().any(|name| !names.contains(*name)) {
        return Err(invalid(
            "The bundled helper manifest or upstream licenses are missing.",
        ));
    }
    let data = fs::read(destination.join(MANIFEST)).map_err(io_error)?;
    let manifest: Manifest = serde_json::from_slice(&data)
        .map_err(|_| invalid("The bundled helper manifest is invalid."))?;
    if manifest.schema_version != 1 || manifest.components.len() != 2 {
        return Err(invalid(
            "The bundled helper manifest has an unsupported schema.",
        ));
    }
    let mut roles = HashSet::new();
    let mut expected = HashSet::from([MANIFEST.to_owned()]);
    for component in manifest.components {
        let valid_name = match component.name.as_str() {
            "yt-dlp" => is_helper(&component.file),
            "node" => is_node(&component.file),
            _ => false,
        };
        let relative = format!("runtime/{}", component.file);
        if !valid_name
            || !roles.insert(component.name)
            || !names.contains(&relative)
            || !expected.insert(relative.clone())
            || component.bytes == 0
            || component.bytes > file_limit(&relative).unwrap_or(0)
            || component.sha256.len() != 64
            || !component
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(invalid(
                "A bundled helper has invalid or conflicting metadata.",
            ));
        }
        let path = destination.join(relative);
        let mut file = File::open(&path).map_err(io_error)?;
        if file.metadata().map_err(io_error)?.len() != component.bytes {
            return Err(invalid(
                "A bundled helper does not match its declared size.",
            ));
        }
        let mut digest = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        loop {
            let count = file.read(&mut buffer).map_err(io_error)?;
            if count == 0 {
                break;
            }
            digest.update(&buffer[..count]);
        }
        if !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(&component.sha256) {
            return Err(invalid("A bundled helper failed SHA-256 verification."));
        }
        validate_executable(&path)?;
    }
    let actual: HashSet<_> = names
        .into_iter()
        .filter(|name| name.starts_with("runtime/"))
        .collect();
    if actual != expected || roles.len() != 2 {
        return Err(invalid(
            "The bundled helper payload differs from its manifest.",
        ));
    }
    Ok(())
}
