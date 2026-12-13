//! Bardwidth v0.14.0 | Validate and stage legacy and bundled Windows releases.

#[path = "package_runtime.rs"]
mod runtime;

use std::{
    collections::{BTreeSet, HashSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    str,
};
use zip::{CompressionMethod, ZipArchive, extra_fields::ExtraField, read::ZipFile};

const MIB: u64 = 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 256 * MIB;
const MAX_UNPACKED_BYTES: u64 = 384 * MIB;
const MAX_ENTRIES: usize = 128;
const MAX_CENTRAL_BYTES: u64 = 512 * 1024;
const EXECUTABLE: &str = "Bardwidth.exe";
const REQUIRED: [&str; 6] = [
    EXECUTABLE,
    "LICENSE",
    "README.md",
    "THIRD-PARTY-NOTICES.md",
    "vision/text-detection.onnx",
    "vision/text-recognition.onnx",
];

pub(super) fn unpack(archive: &Path, destination: &Path) -> Result<Vec<PathBuf>, String> {
    ensure_empty_directory(destination)?;
    let metadata = fs::symlink_metadata(archive).map_err(io_error)?;
    if !metadata.is_file() || is_reparse_point(&metadata) {
        return Err(invalid("The download is not a regular file."));
    }

    let mut file = File::open(archive).map_err(io_error)?;
    let (expected_count, central_start) = zip_footer(&mut file)?;
    let mut zip = ZipArchive::new(file).map_err(zip_error)?;
    if zip.len() != expected_count
        || zip.offset() != 0
        || zip.central_directory_start() != central_start
    {
        return Err(invalid("The archive directory is inconsistent."));
    }
    zip.validate_header_consistency().map_err(zip_error)?;
    let files = validate_entries(&mut zip)?;

    // An existing directory is an error in the empty staging area.
    let directories: BTreeSet<_> = files
        .iter()
        .filter_map(|(_, path, _)| path.parent())
        .filter(|path| !path.as_os_str().is_empty())
        .collect();
    for directory in directories {
        fs::create_dir(destination.join(directory)).map_err(io_error)?;
    }
    for (index, path, expected_size) in &files {
        let data = zip.by_index(*index).map_err(zip_error)?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination.join(path))
            .map_err(io_error)?;
        // Leave room for one extra byte to detect understated sizes and reach the CRC check.
        let bytes = io::copy(&mut data.take(expected_size + 1), &mut output).map_err(io_error)?;
        if bytes != *expected_size {
            return Err(invalid("An unpacked file has the wrong size."));
        }
    }
    validate_executable(&destination.join(EXECUTABLE))?;
    runtime::verify(destination, files.iter().map(|(_, path, _)| path.as_path()))?;

    Ok(files.into_iter().map(|(_, path, _)| path).collect())
}

pub(super) fn require_runtime(files: &[PathBuf]) -> Result<(), String> {
    if files
        .iter()
        .any(|path| path == Path::new(runtime::MANIFEST))
    {
        Ok(())
    } else {
        Err(invalid(
            "The full Windows download is missing its bundled music helpers.",
        ))
    }
}

fn validate_entries(zip: &mut ZipArchive<File>) -> Result<Vec<(usize, PathBuf, u64)>, String> {
    let mut names = HashSet::with_capacity(zip.len());
    let mut files = Vec::with_capacity(zip.len());
    let mut total = 0;
    let mut png_count = 0;

    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(zip_error)?;
        let name = str::from_utf8(entry.name_raw())
            .map_err(|_| invalid("It contains an invalid file name."))?;
        let limit = file_limit(name)?;
        if !names.insert(name.trim_end_matches('/').to_ascii_lowercase()) {
            return Err(invalid("It contains duplicate or conflicting paths."));
        }
        let is_directory = limit == 0;
        validate_entry_type(&entry, is_directory)?;

        let bytes = entry.size();
        if is_directory {
            if bytes != 0 || entry.crc32() != 0 || entry.read(&mut [0]).map_err(io_error)? != 0 {
                return Err(invalid("A directory entry contains file data."));
            }
            continue;
        }
        if bytes == 0 || bytes > limit || total + bytes > MAX_UNPACKED_BYTES {
            return Err(invalid(
                "An unpacked file is empty or exceeds the size limit.",
            ));
        }
        total += bytes;
        png_count += usize::from(name.starts_with("docs/"));
        files.push((index, PathBuf::from(name), bytes));
    }

    if png_count == 0
        || REQUIRED
            .iter()
            .any(|path| !names.contains(&path.to_ascii_lowercase()))
    {
        return Err(invalid("One or more required release files are missing."));
    }
    Ok(files)
}

fn validate_entry_type(entry: &ZipFile<'_, File>, is_directory: bool) -> Result<(), String> {
    let expected_mode = if is_directory { 0o040000 } else { 0o100000 };
    // Reject links, special files, volume labels and Windows reparse attributes.
    if entry.is_symlink()
        || entry.is_dir() != is_directory
        || entry.external_attributes() & 0x408 != 0
        || entry.unix_mode().is_some_and(|mode| {
            let kind = mode & 0o170000;
            kind != 0 && kind != expected_mode
        })
        || entry.extra_data_fields().any(|field| {
            matches!(field, ExtraField::UnicodePath(_))
                || matches!(field, ExtraField::Custom(data) if matches!(data.header_id, 0x000d | 0x756e))
        })
    {
        return Err(invalid("It contains a link or an unsupported file type."));
    }
    if entry.encrypted()
        || !matches!(
            entry.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        )
    {
        return Err(invalid("It contains an unsupported ZIP entry."));
    }
    Ok(())
}

fn file_limit(name: &str) -> Result<u64, String> {
    match name {
        "docs/" | "vision/" => Ok(0),
        EXECUTABLE => Ok(64 * MIB),
        "LICENSE" | "README.md" | "THIRD-PARTY-NOTICES.md" => Ok(MIB),
        "vision/text-recognition.onnx" | "vision/text-detection.onnx" => Ok(24 * MIB),
        _ if name.strip_prefix("docs/").is_some_and(is_safe_png_name) => Ok(8 * MIB),
        _ => runtime::file_limit(name)
            .ok_or_else(|| invalid("It contains an unexpected or unsafe path.")),
    }
}

pub(super) fn recovery_file_limit(name: &str) -> Option<u64> {
    file_limit(name).ok().filter(|limit| *limit > 0)
}

fn is_safe_png_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".png") else {
        return false;
    };
    if stem.len() > 120
        || !stem
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
        || stem.contains("..")
        || stem.ends_with('.')
    {
        return false;
    }
    // Windows reserves these device names even with an extension.
    let base = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return false;
    }
    !(base.len() == 4
        && base.as_bytes()[3].is_ascii_digit()
        && (base.starts_with("COM") || base.starts_with("LPT")))
}

fn zip_footer(file: &mut File) -> Result<(usize, u64), String> {
    // The portable releases are single-part ZIPs with a standard 22-byte end record.
    let length = file.metadata().map_err(io_error)?.len();
    let mut footer = [0; 22];
    if !(22..=MAX_ARCHIVE_BYTES).contains(&length) {
        return Err(invalid(
            "The ZIP exceeds the download limit or is incomplete.",
        ));
    }
    file.seek(SeekFrom::End(-22)).map_err(io_error)?;
    file.read_exact(&mut footer).map_err(io_error)?;
    let count = usize::from(le_u16(&footer[10..12]));
    let central_size = u64::from(le_u32(&footer[12..16]));
    let central_start = u64::from(le_u32(&footer[16..20]));
    if &footer[..8] != b"PK\x05\x06\0\0\0\0"
        || footer[8..10] != footer[10..12]
        || footer[20..22] != [0, 0]
        || !(1..=MAX_ENTRIES).contains(&count)
        || !(count as u64 * 46..=MAX_CENTRAL_BYTES).contains(&central_size)
        || central_start + central_size != length - 22
    {
        return Err(invalid(
            "The ZIP has an unsupported or incomplete directory.",
        ));
    }
    Ok((count, central_start))
}

fn validate_executable(path: &Path) -> Result<(), String> {
    let mut file = File::open(path).map_err(io_error)?;
    let length = file.metadata().map_err(io_error)?.len();
    let invalid_pe = || invalid("The program is not a Windows x64 executable.");
    let mut dos = [0; 64];
    file.read_exact(&mut dos).map_err(|_| invalid_pe())?;
    let pe_offset = u64::from(le_u32(&dos[60..64]));
    if &dos[..2] != b"MZ" || pe_offset < 64 || pe_offset + 26 > length {
        return Err(invalid_pe());
    }

    let mut pe = [0; 26];
    file.seek(SeekFrom::Start(pe_offset)).map_err(io_error)?;
    file.read_exact(&mut pe).map_err(|_| invalid_pe())?;
    let sections = u64::from(le_u16(&pe[6..8]));
    let optional_size = u64::from(le_u16(&pe[20..22]));
    let characteristics = le_u16(&pe[22..24]);
    // Require AMD64, PE32+, an executable image, and a complete section table.
    if &pe[..4] != b"PE\0\0"
        || le_u16(&pe[4..6]) != 0x8664
        || le_u16(&pe[24..26]) != 0x20b
        || characteristics & 0x2002 != 0x0002
        || !(1..=96).contains(&sections)
        || optional_size < 112
        || pe_offset + 24 + optional_size + 40 * sections > length
    {
        return Err(invalid_pe());
    }
    Ok(())
}

fn le_u16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn le_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn ensure_empty_directory(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(io_error)?;
    if !metadata.is_dir()
        || is_reparse_point(&metadata)
        || fs::read_dir(path).map_err(io_error)?.next().is_some()
    {
        return Err(invalid(
            "The update staging directory is not empty and safe.",
        ));
    }
    Ok(())
}

fn is_reparse_point(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn invalid(detail: &str) -> String {
    format!("Invalid Bardwidth update package. {detail}")
}

fn io_error(error: io::Error) -> String {
    format!("Could not stage the Bardwidth update. {error}")
}

fn zip_error(error: zip::result::ZipError) -> String {
    format!("Could not read the Bardwidth update ZIP. {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use tempfile::tempdir;
    use zip::{ZipWriter, write::SimpleFileOptions};

    const PNG: &str = "docs/menu-v0.9.0.png";
    const DOC_CONTENT: &[u8] = b"Bardwidth release document";
    const LICENSE_CONTENT: &[u8] = b"Bardwidth release license";

    fn make_pe() -> Vec<u8> {
        let mut image = vec![0; 256];
        image[..2].copy_from_slice(b"MZ");
        image[60..64].copy_from_slice(&64_u32.to_le_bytes());
        image[64..68].copy_from_slice(b"PE\0\0");
        image[68..70].copy_from_slice(&0x8664_u16.to_le_bytes());
        image[70..72].copy_from_slice(&1_u16.to_le_bytes());
        image[84..86].copy_from_slice(&112_u16.to_le_bytes());
        image[86..88].copy_from_slice(&0x0002_u16.to_le_bytes());
        image[88..90].copy_from_slice(&0x020b_u16.to_le_bytes());
        image
    }

    fn write_entry(zip: &mut ZipWriter<File>, name: &str, bytes: &[u8], method: CompressionMethod) {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        zip.write_all(bytes).unwrap();
    }

    fn build_zip(
        path: &Path,
        executable: &[u8],
        directories: bool,
        omit: Option<&str>,
    ) -> ZipWriter<File> {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        if directories {
            for directory in ["docs/", "vision/"] {
                zip.add_directory(directory, SimpleFileOptions::default())
                    .unwrap();
            }
        }
        for name in REQUIRED.into_iter().chain([PNG]) {
            if Some(name) == omit {
                continue;
            }
            let bytes = match name {
                EXECUTABLE => executable,
                "LICENSE" => LICENSE_CONTENT,
                _ => DOC_CONTENT,
            };
            let method = if name == EXECUTABLE {
                CompressionMethod::Deflated
            } else {
                CompressionMethod::Stored
            };
            write_entry(&mut zip, name, bytes, method);
        }
        zip
    }

    #[test]
    fn stages_only_relative_files_with_or_without_explicit_directories() {
        let root = tempdir().unwrap();
        let archive = root.path().join("update.zip");
        let executable = make_pe();

        for directories in [false, true] {
            build_zip(&archive, &executable, directories, None)
                .finish()
                .unwrap();
            let stage = tempdir().unwrap();
            let paths = unpack(&archive, stage.path()).unwrap();
            assert_eq!(
                paths,
                REQUIRED
                    .into_iter()
                    .chain([PNG])
                    .map(PathBuf::from)
                    .collect::<Vec<_>>()
            );
            assert_eq!(fs::read(stage.path().join(EXECUTABLE)).unwrap(), executable);
            assert_eq!(fs::read(stage.path().join(PNG)).unwrap(), DOC_CONTENT);
            assert!(require_runtime(&paths).is_err());
        }
    }

    fn runtime_manifest() -> Value {
        let image = make_pe();
        let checksum = format!("{:x}", Sha256::digest(&image));
        json!({
            "schema_version": 1,
            "components": [
                {"name": "yt-dlp", "file": "yt-dlp-2027.01.01.exe", "bytes": image.len(), "sha256": checksum},
                {"name": "node", "file": "node-25.0.0.exe", "bytes": image.len(), "sha256": checksum}
            ]
        })
    }

    fn add_runtime(zip: &mut ZipWriter<File>, manifest: &Value, omit: Option<&str>) {
        let data = serde_json::to_vec(manifest).unwrap();
        let image = make_pe();
        for (name, bytes) in [
            (runtime::MANIFEST, data.as_slice()),
            ("runtime/yt-dlp-2027.01.01.exe", image.as_slice()),
            ("runtime/node-25.0.0.exe", image.as_slice()),
            ("licenses/Node-LICENSE.txt", LICENSE_CONTENT),
            ("licenses/yt-dlp-LICENSE.txt", LICENSE_CONTENT),
            ("licenses/yt-dlp-THIRD-PARTY-LICENSES.txt", LICENSE_CONTENT),
        ] {
            if Some(name) != omit {
                write_entry(zip, name, bytes, CompressionMethod::Deflated);
            }
        }
    }

    #[test]
    fn full_release_verifies_runtime_manifest_sizes_hashes_and_architecture() {
        let root = tempdir().unwrap();
        let archive = root.path().join("update.zip");
        let manifest = runtime_manifest();
        let mut zip = build_zip(&archive, &make_pe(), true, None);
        add_runtime(&mut zip, &manifest, None);
        zip.finish().unwrap();
        let stage = tempdir().unwrap();
        let files = unpack(&archive, stage.path()).unwrap();
        require_runtime(&files).unwrap();
        assert_eq!(
            fs::read(stage.path().join("runtime/node-25.0.0.exe")).unwrap(),
            make_pe()
        );

        for mutation in ["hash", "size", "role", "schema", "extra_field", "path"] {
            let mut bad = manifest.clone();
            match mutation {
                "hash" => bad["components"][0]["sha256"] = json!("0".repeat(64)),
                "size" => bad["components"][0]["bytes"] = json!(255),
                "role" => bad["components"][0]["name"] = json!("node"),
                "schema" => bad["schema_version"] = json!(2),
                "extra_field" => bad["components"][0]["command"] = json!("untrusted"),
                "path" => bad["components"][0]["file"] = json!("../Bardwidth.exe"),
                _ => unreachable!(),
            }
            let mut zip = build_zip(&archive, &make_pe(), false, None);
            add_runtime(&mut zip, &bad, None);
            zip.finish().unwrap();
            let stage = tempdir().unwrap();
            assert!(
                unpack(&archive, stage.path()).is_err(),
                "accepted {mutation}"
            );
        }

        let mut image = make_pe();
        image[68..70].copy_from_slice(&0x014c_u16.to_le_bytes());
        let mut bad = manifest;
        bad["components"][1]["sha256"] = json!(format!("{:x}", Sha256::digest(&image)));
        let mut zip = build_zip(&archive, &make_pe(), false, None);
        add_runtime(&mut zip, &bad, Some("runtime/node-25.0.0.exe"));
        write_entry(
            &mut zip,
            "runtime/node-25.0.0.exe",
            &image,
            CompressionMethod::Stored,
        );
        zip.finish().unwrap();
        let stage = tempdir().unwrap();
        assert!(unpack(&archive, stage.path()).is_err());
    }

    #[test]
    fn runtime_bundle_rejects_missing_files_and_unexpected_binaries() {
        let root = tempdir().unwrap();
        let archive = root.path().join("update.zip");
        for omitted in [
            runtime::MANIFEST,
            "runtime/node-25.0.0.exe",
            "runtime/yt-dlp-2027.01.01.exe",
            "licenses/yt-dlp-THIRD-PARTY-LICENSES.txt",
        ] {
            let mut zip = build_zip(&archive, &make_pe(), false, None);
            add_runtime(&mut zip, &runtime_manifest(), Some(omitted));
            zip.finish().unwrap();
            let stage = tempdir().unwrap();
            assert!(
                unpack(&archive, stage.path()).is_err(),
                "accepted without {omitted}"
            );
        }
        for extra in [
            "runtime/extra.exe",
            "runtime/node-25.0.1.exe",
            "runtime/yt-dlp-2027.01.02.exe",
            "runtime/node-25.0.0.exe:other",
            "runtime/node-25.0.0.dll",
            "runtime/sub/node-25.0.0.exe",
            "licenses/start.exe",
        ] {
            let mut zip = build_zip(&archive, &make_pe(), false, None);
            add_runtime(&mut zip, &runtime_manifest(), None);
            write_entry(&mut zip, extra, &make_pe(), CompressionMethod::Stored);
            zip.finish().unwrap();
            let stage = tempdir().unwrap();
            assert!(unpack(&archive, stage.path()).is_err(), "accepted {extra}");
        }
    }

    #[test]
    #[ignore = "stages a locally built Windows release ZIP without executing its files"]
    fn provided_windows_package_can_be_staged() {
        let archive = std::env::var_os("BARDWIDTH_TEST_UPDATE_ZIP")
            .expect("Set BARDWIDTH_TEST_UPDATE_ZIP to the package under test");
        let stage = tempdir().unwrap();
        let files = unpack(Path::new(&archive), stage.path()).unwrap();
        if std::env::var("BARDWIDTH_TEST_REQUIRE_RUNTIME").as_deref() == Ok("1") {
            require_runtime(&files).unwrap();
        }
        println!("Verified {} staged package files", files.len());
    }

    #[test]
    fn rejects_traversal_device_names_stream_names_and_unexpected_paths() {
        let root = tempdir().unwrap();
        let archive = root.path().join("update.zip");

        for name in [
            "../Bardwidth.exe",
            "/Bardwidth.exe",
            "C:/Bardwidth.exe",
            "docs/../escape.png",
            "docs/sub/escape.png",
            "docs/escape\\file.png",
            "docs/escape.png:payload.png",
            "docs/CON.png",
            "docs/com1.example.png",
            "docs/LPT9.png",
            "docs/prefix..png",
            "docs/ disguise.png",
            "docs/écran.png",
            "docs/escape.png ",
            "vision/extra.onnx",
            "config.json",
        ] {
            let mut zip = build_zip(&archive, &make_pe(), true, None);
            write_entry(&mut zip, name, DOC_CONTENT, CompressionMethod::Stored);
            zip.finish().unwrap();
            let stage = tempdir().unwrap();
            assert!(unpack(&archive, stage.path()).is_err(), "accepted {name}");
            assert!(fs::read_dir(stage.path()).unwrap().next().is_none());
        }
    }

    #[test]
    fn rejects_case_collisions_and_exact_duplicate_entries() {
        let root = tempdir().unwrap();
        let archive = root.path().join("update.zip");
        let stage = tempdir().unwrap();
        let mut zip = build_zip(&archive, &make_pe(), true, None);
        write_entry(
            &mut zip,
            "docs/MENU-v0.9.0.png",
            b"other",
            CompressionMethod::Stored,
        );
        zip.finish().unwrap();
        assert!(unpack(&archive, stage.path()).is_err());

        // Rename one entry in both headers after creation because the writer prevents duplicates.
        let mut data = fs::read(&archive).unwrap();
        let uppercase = b"docs/MENU-v0.9.0.png";
        let positions: Vec<_> = data
            .windows(uppercase.len())
            .enumerate()
            .filter_map(|(index, name)| (name == uppercase).then_some(index))
            .collect();
        assert_eq!(positions.len(), 2);
        for index in positions {
            data[index..index + uppercase.len()].copy_from_slice(PNG.as_bytes());
        }
        fs::write(&archive, data).unwrap();
        assert!(unpack(&archive, stage.path()).is_err());
    }

    #[test]
    fn rejects_links_and_nonempty_staging() {
        let root = tempdir().unwrap();
        let archive = root.path().join("update.zip");
        let stage = tempdir().unwrap();
        let mut zip = build_zip(&archive, &make_pe(), true, Some(PNG));
        zip.add_symlink(PNG, "../README.md", SimpleFileOptions::default())
            .unwrap();
        zip.finish().unwrap();
        assert!(unpack(&archive, stage.path()).is_err());

        build_zip(&archive, &make_pe(), false, None)
            .finish()
            .unwrap();
        let sentinel = stage.path().join(EXECUTABLE);
        fs::write(&sentinel, b"original").unwrap();
        assert!(unpack(&archive, stage.path()).is_err());
        assert_eq!(fs::read(sentinel).unwrap(), b"original");

        #[cfg(unix)]
        {
            let target = tempdir().unwrap();
            let alias = root.path().join("alias");
            std::os::unix::fs::symlink(target.path(), &alias).unwrap();
            assert!(unpack(&archive, &alias).is_err());
            assert!(fs::read_dir(target.path()).unwrap().next().is_none());

            let archive_alias = root.path().join("alias.zip");
            std::os::unix::fs::symlink(&archive, &archive_alias).unwrap();
            assert!(unpack(&archive_alias, target.path()).is_err());
        }
    }

    #[test]
    fn rejects_missing_files_invalid_architecture_oversized_entries_and_bad_crc() {
        let root = tempdir().unwrap();
        let archive = root.path().join("update.zip");
        let pe = make_pe();
        for name in REQUIRED.into_iter().chain([PNG]) {
            build_zip(&archive, &pe, true, Some(name)).finish().unwrap();
            let stage = tempdir().unwrap();
            assert!(
                unpack(&archive, stage.path()).is_err(),
                "accepted without {name}"
            );
        }

        let mut other_arch = pe.clone();
        other_arch[68..70].copy_from_slice(&0x014c_u16.to_le_bytes());
        for bad_pe in [&other_arch, &pe[..100]] {
            build_zip(&archive, bad_pe, true, None).finish().unwrap();
            let stage = tempdir().unwrap();
            assert!(unpack(&archive, stage.path()).is_err());
        }

        let mut zip = build_zip(&archive, &pe, false, Some("README.md"));
        write_entry(
            &mut zip,
            "README.md",
            &vec![0; MIB as usize + 1],
            CompressionMethod::Deflated,
        );
        zip.finish().unwrap();
        let stage = tempdir().unwrap();
        assert!(unpack(&archive, stage.path()).is_err());
        assert!(fs::read_dir(stage.path()).unwrap().next().is_none());

        build_zip(&archive, &pe, false, None).finish().unwrap();
        let mut data = fs::read(&archive).unwrap();
        let payload = data
            .windows(LICENSE_CONTENT.len())
            .position(|part| part == LICENSE_CONTENT)
            .unwrap();
        data[payload] ^= 0xff;
        fs::write(&archive, data).unwrap();
        assert!(unpack(&archive, stage.path()).is_err());
    }
}
