//! Bardwidth v0.18.0 | Strict extraction of portable Linux update archives.

use flate2::read::MultiGzDecoder;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

pub(super) const BINARY: &str = "bardwidth-bin";
pub(super) const MARKER: &str = "portable-update.json";
pub(super) const MAX_FILES: usize = 256;
pub(super) const MAX_TOTAL: u64 = 384 * 1024 * 1024;
const ARCHIVE_ROOT: &str = "Bardwidth-Linux-x64";
const REQUIRED: [&str; 9] = [
    BINARY,
    "Bardwidth",
    "README.md",
    "LICENSE",
    "THIRD-PARTY-NOTICES.md",
    "vision/text-detection.onnx",
    "vision/text-recognition.onnx",
    "version.txt",
    MARKER,
];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Marker {
    pub(super) format: u8,
    pub(super) product: String,
    pub(super) distribution: String,
    pub(super) version: String,
}

pub(super) fn marker_matches(bytes: &[u8], version: &str) -> bool {
    serde_json::from_slice::<Marker>(bytes).is_ok_and(|marker| {
        marker.format == 1
            && marker.product == "Bardwidth"
            && marker.distribution == "portable-linux-x64"
            && marker.version == version
    })
}

pub(super) fn file_limit(name: &str) -> Option<u64> {
    match name {
        BINARY => Some(128 * 1024 * 1024),
        "Bardwidth" => Some(16 * 1024),
        "README.md" | "LICENSE" | "THIRD-PARTY-NOTICES.md" => Some(1024 * 1024),
        "version.txt" | MARKER => Some(1024),
        "vision/text-detection.onnx" | "vision/text-recognition.onnx" => Some(96 * 1024 * 1024),
        _ => {
            let file = name.strip_prefix("docs/")?;
            if file.is_empty()
                || file.starts_with('.')
                || !file
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
            {
                return None;
            }
            if file.ends_with(".md") {
                Some(1024 * 1024)
            } else if file.ends_with(".png") {
                Some(8 * 1024 * 1024)
            } else {
                None
            }
        }
    }
}

pub(super) fn executable(name: &str) -> bool {
    matches!(name, BINARY | "Bardwidth")
}

pub(super) fn unpack(archive: &Path, destination: &Path, version: &str) -> io::Result<Vec<String>> {
    let source = File::open(archive)?;
    if source.metadata()?.len() > 256 * 1024 * 1024 {
        return Err(invalid("The Linux update archive is too large."));
    }
    let reader = MultiGzDecoder::new(source).take(MAX_TOTAL + 1024 * 1024);
    let mut archive = tar::Archive::new(reader);
    let mut seen = BTreeSet::new();
    let mut files = Vec::new();
    let mut total = 0u64;
    for (index, entry) in archive.entries()?.raw(true).enumerate() {
        if index >= MAX_FILES + 3 {
            return Err(invalid("The Linux archive has too many entries."));
        }
        let mut entry = entry?;
        let bytes = entry.path_bytes().into_owned();
        let path = std::str::from_utf8(&bytes)
            .map_err(|_| invalid("The Linux archive contains an invalid path."))?;
        let kind = entry.header().entry_type();
        let path = if kind.is_dir() {
            path.strip_suffix('/').unwrap_or(path)
        } else {
            path
        };
        if !seen.insert(path.to_owned()) {
            return Err(invalid("The Linux archive repeats an entry."));
        }
        if kind.is_dir() {
            if entry.size() != 0
                || !matches!(
                    path,
                    ARCHIVE_ROOT | "Bardwidth-Linux-x64/docs" | "Bardwidth-Linux-x64/vision"
                )
            {
                return Err(invalid(
                    "The Linux archive contains an unexpected directory.",
                ));
            }
            continue;
        }
        if !kind.is_file() {
            return Err(invalid(
                "The Linux archive contains a link or special file.",
            ));
        }
        let name = path
            .strip_prefix("Bardwidth-Linux-x64/")
            .ok_or_else(|| invalid("The Linux archive has an unexpected root directory."))?;
        let limit = file_limit(name)
            .ok_or_else(|| invalid("The Linux archive contains an unsupported file."))?;
        let size = entry.size();
        total = total
            .checked_add(size)
            .ok_or_else(|| invalid("The Linux archive size overflowed."))?;
        if size == 0 || size > limit || total > MAX_TOTAL || files.len() >= MAX_FILES {
            return Err(invalid(
                "The Linux archive exceeds the supported file sizes.",
            ));
        }
        let target = destination.join(name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = File::options().write(true).create_new(true).open(&target)?;
        if io::copy(&mut entry, &mut output)? != size {
            return Err(invalid("The Linux archive contains a truncated file."));
        }
        output.flush()?;
        output.set_permissions(fs::Permissions::from_mode(if executable(name) {
            0o755
        } else {
            0o644
        }))?;
        output.sync_all()?;
        File::open(target.parent().unwrap())?.sync_all()?;
        files.push(name.to_owned());
    }
    let mut reader = archive.into_inner();
    let mut remainder = Vec::new();
    reader
        .by_ref()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut remainder)?;
    if remainder.len() > 1024 * 1024
        || remainder.iter().any(|byte| *byte != 0)
        || reader.limit() == 0
    {
        return Err(invalid(
            "The Linux archive contains trailing data or excessive padding.",
        ));
    }
    if REQUIRED
        .iter()
        .any(|name| !files.iter().any(|file| file == name))
    {
        return Err(invalid(
            "The Linux archive is missing a required portable file.",
        ));
    }
    if fs::read(destination.join("version.txt"))? != format!("{version}\n").as_bytes()
        || !marker_matches(&fs::read(destination.join(MARKER))?, version)
    {
        return Err(invalid(
            "The Linux archive does not match the selected release version.",
        ));
    }
    validate_elf(&destination.join(BINARY))?;
    let launcher = fs::read(destination.join("Bardwidth"))?;
    if !launcher.starts_with(b"#!/bin/sh\n")
        || !launcher
            .windows(BINARY.len())
            .any(|part| part == BINARY.as_bytes())
    {
        return Err(invalid(
            "The Linux launcher does not match the portable layout.",
        ));
    }
    files.sort_by_key(|name| (name == BINARY, name.clone()));
    Ok(files)
}

fn validate_elf(path: &Path) -> io::Result<()> {
    let mut header = [0; 64];
    File::open(path)?.read_exact(&mut header)?;
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        || u16::from_le_bytes([header[18], header[19]]) != 62
    {
        return Err(invalid(
            "The Linux update does not contain an x86-64 ELF executable.",
        ));
    }
    Ok(())
}

pub(super) fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
