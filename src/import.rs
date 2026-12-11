//! Bardwidth v0.1.0 | Local track metadata and library import.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::prelude::{Accessor, ItemKey};
use lofty::probe::Probe;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub genre: String,
    pub duration_secs: f32,
    pub energy: u8,
}

#[derive(Default)]
pub struct ScanResult {
    pub tracks: Vec<Track>,
    pub skipped: usize,
}

/// Run on the import worker. A bad file or inaccessible folder only skips that entry.
pub fn scan(mut paths: Vec<PathBuf>) -> ScanResult {
    let mut result = ScanResult::default();
    let mut directories = HashSet::new();
    let mut track_ids = HashSet::new();

    while let Some(path) = paths.pop() {
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            result.skipped += 1;
            continue;
        };
        if metadata.is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            // Avoid loops through Windows junctions and overlapping folder selections.
            let Ok(folder) = fs::canonicalize(&path) else {
                result.skipped += 1;
                continue;
            };
            if !directories.insert(folder) {
                continue;
            }
            let Ok(entries) = fs::read_dir(path) else {
                result.skipped += 1;
                continue;
            };
            for entry in entries {
                match entry {
                    Ok(file) => paths.push(file.path()),
                    Err(_) => result.skipped += 1,
                }
            }
        } else if metadata.is_file() && supported(&path) {
            match read_track(path) {
                Some(track) if track_ids.insert(track.id.clone()) => result.tracks.push(track),
                Some(_) => {}
                None => result.skipped += 1,
            }
        }
    }
    result
        .tracks
        .sort_by_cached_key(|track| track.title.to_lowercase());
    result
}

fn supported(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "mp3" | "flac" | "ogg" | "oga" | "wav" | "m4a" | "aac"
    )
}

fn read_track(path: PathBuf) -> Option<Track> {
    let probe = Probe::open(&path)
        .ok()?
        .options(ParseOptions::new().read_cover_art(false))
        .guess_file_type()
        .ok()?;
    // Ogg containers can also carry codecs the playback engine cannot decode.
    if !matches!(
        probe.file_type()?,
        FileType::Mpeg
            | FileType::Flac
            | FileType::Vorbis
            | FileType::Wav
            | FileType::Mp4
            | FileType::Aac
    ) {
        return None;
    }
    let audio = probe.read().ok()?;
    let tag = audio.primary_tag().or_else(|| audio.first_tag());
    let title = tag
        .and_then(|t| t.title())
        .unwrap_or_default()
        .trim()
        .to_owned();
    let artist = tag
        .and_then(|t| t.artist())
        .unwrap_or_default()
        .trim()
        .to_owned();
    let genre = tag
        .map(|t| genres(t.get_strings(&ItemKey::Genre)))
        .unwrap_or_default();
    let bpm = tag
        .and_then(|t| {
            t.get_string(&ItemKey::Bpm)
                .or_else(|| t.get_string(&ItemKey::IntegerBpm))
        })
        .and_then(|text| text.trim().parse::<f32>().ok());
    let id = match tagged_id(&artist, &title) {
        Some(id) => id,
        None => content_id(File::open(&path).ok()?).ok()?,
    };
    let title = if title.is_empty() {
        path.file_stem()?.to_string_lossy().into_owned()
    } else {
        title
    };
    Some(Track {
        id,
        path,
        title,
        artist,
        energy: estimate_energy(bpm, &genre),
        genre,
        duration_secs: audio.properties().duration().as_secs_f32(),
    })
}

fn genres<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let mut seen = HashSet::new();
    values
        .flat_map(|value| value.split([',', ';', '\0']))
        .map(str::trim)
        .filter(|s| !s.is_empty() && seen.insert(s.to_lowercase()))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn tagged_id(artist: &str, title: &str) -> Option<String> {
    let normalize = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let artist = normalize(artist);
    let title = normalize(title);
    if artist.is_empty() || title.is_empty() {
        return None;
    }
    let mut digest = blake3::Hasher::new();
    digest.update(b"song\0");
    digest.update(artist.as_bytes());
    digest.update(b"\0");
    digest.update(title.as_bytes());
    Some(digest.finalize().to_hex().to_string())
}

/// Bound reads for untagged tracks to 64 KiB, independent of recording length.
fn content_id(mut file: impl Read + Seek) -> io::Result<String> {
    const BLOCK: usize = 16 * 1024;
    let length = file.seek(SeekFrom::End(0))?;
    let mut digest = blake3::Hasher::new();
    digest.update(b"file\0");
    digest.update(&length.to_le_bytes());
    let mut buffer = [0_u8; BLOCK];
    let count = length.div_ceil(BLOCK as u64).min(4);
    for i in 0..count {
        let offset = if count == 1 {
            0
        } else {
            (length - BLOCK as u64) * i / (count - 1)
        };
        file.seek(SeekFrom::Start(offset))?;
        let bytes = &mut buffer[..length.min(BLOCK as u64) as usize];
        file.read_exact(bytes)?;
        digest.update(bytes);
    }
    Ok(digest.finalize().to_hex().to_string())
}

fn estimate_energy(bpm: Option<f32>, genre: &str) -> u8 {
    if let Some(tempo) = bpm.filter(|tempo| (30.0..=300.0).contains(tempo)) {
        return if tempo < 90.0 {
            0
        } else if tempo >= 130.0 {
            2
        } else {
            1
        };
    }
    let genre = genre.to_lowercase();
    for label in genre.split(',').map(str::trim) {
        match label {
            "ambient" | "chill" | "chillout" | "downtempo" | "lo-fi" | "lofi" | "meditation" => {
                return 0;
            }
            "edm" | "hardstyle" | "drum and bass" | "drum & bass" | "punk" | "techno" => return 2,
            _ if label.ends_with("metal") => return 2,
            _ => {}
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn folder_scan_handles_duplicates_invalid_files_and_renames() {
        let root = std::env::temp_dir().join(format!("bardwidth-import-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let folder = root.join("nested");
        fs::create_dir(&folder).unwrap();
        // One second of 8 kHz, 16-bit mono silence.
        let mut wav = b"RIFF\xa4\x3e\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x80\x3e\0\0".to_vec();
        wav.resize(44 + 16_000, 0);
        let path = folder.join("sample.WAV");
        fs::write(&path, wav).unwrap();
        fs::write(root.join("bad.wav"), b"invalid").unwrap();
        fs::write(root.join("notes.txt"), b"ignored").unwrap();
        let first = scan(vec![root.clone(), folder.clone(), path.clone()]);
        let renamed = folder.join("renamed.wav");
        fs::rename(path, &renamed).unwrap();
        let second = scan(vec![renamed]);
        fs::remove_dir_all(root).unwrap();
        assert_eq!(first.skipped, 1);
        assert_eq!(first.tracks.len(), 1);
        assert_eq!(first.tracks[0].title, "sample");
        assert_eq!(first.tracks[0].duration_secs, 1.0);
        assert_eq!(first.tracks[0].id, second.tracks[0].id);
    }

    #[test]
    fn tagged_identity_ignores_case_whitespace_and_filename() {
        let song = tagged_id("A Band", "One Song").unwrap();
        assert_eq!(tagged_id(" a  BAND", "One SONG "), Some(song.clone()));
        assert_ne!(tagged_id("Other Artist", "One Song"), Some(song));
        assert_eq!(tagged_id("", "One Song"), None);
    }

    #[test]
    fn untagged_identity_uses_bytes_across_the_file() {
        let mut bytes = vec![0u8; 500_000];
        let id = content_id(Cursor::new(&bytes)).unwrap();
        assert_eq!(content_id(Cursor::new(bytes.clone())).unwrap(), id);
        bytes[165_000] = 1;
        assert_ne!(content_id(Cursor::new(bytes)).unwrap(), id);
    }

    #[test]
    fn multi_value_tags_keep_each_genre_once() {
        assert_eq!(
            genres(["Rock; Ambient", "rock, EDM"].into_iter()),
            "Rock, Ambient, EDM"
        );
    }

    #[test]
    fn tempo_takes_priority_and_unknowns_start_balanced() {
        assert_eq!(estimate_energy(Some(135.0), "Ambient"), 2);
        assert_eq!(estimate_energy(Some(82.0), "Metal"), 0);
        assert_eq!(estimate_energy(Some(0.0), "Rock, Ambient"), 0);
        assert_eq!(estimate_energy(None, ""), 1);
    }
}
