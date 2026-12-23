//! Bardwidth v0.24.0 | Compatible 32-bit lyric themes and source metadata.

use crate::music_match::lyric_themes;
use crate::profile::Mood;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use lofty::config::ParseOptions;
use lofty::error::{ErrorKind, LoftyError};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::prelude::{Accessor, ItemKey};
use lofty::probe::Probe;
use lofty::tag::Tag;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    pub genre: String,
    #[serde(default)]
    pub tagged_mood: Mood,
    #[serde(default)]
    pub mood_override: Option<Mood>,
    #[serde(default, skip_serializing_if = "no_lyric_themes")]
    pub lyric_themes: u32,
    pub duration_secs: f32,
    pub energy: u8,
    #[serde(default)]
    pub bpm: Option<f32>,
    #[serde(default)]
    pub bpm_override: bool,
    #[serde(default)]
    pub edited: bool,
    /// The energy comes from listening to the song and not from its tags.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub measured: bool,
    #[serde(default)]
    pub music_provenance: crate::music_policy::MusicProvenance,
}

#[derive(Default)]
pub struct ScanResult {
    pub tracks: Vec<Track>,
    pub skipped: usize,
}

#[derive(Debug, Default)]
pub struct LibraryScan {
    pub tracks: Vec<Track>,
    pub skipped: usize,
    /// Retain existing tracks below any location that could not be read this time.
    pub unavailable: Vec<PathBuf>,
}

const MAX_LYRIC_BYTES: usize = 32 * 1024;

fn no_lyric_themes(themes: &u32) -> bool {
    *themes == 0
}

/// Compare saved paths even when a removable drive is currently disconnected.
pub(crate) fn path_key(path: &Path) -> PathBuf {
    let mut text = path.to_string_lossy().replace('\\', "/").to_lowercase();
    if text.starts_with("//?/unc/") {
        text.replace_range(..8, "//");
    } else if text.starts_with("//?/") {
        text.replace_range(..4, "");
    }
    let mut key = PathBuf::new();
    for component in Path::new(&text).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if key.file_name().is_some() => {
                key.pop();
            }
            _ => key.push(component),
        }
    }
    key
}

/// A file is also considered to be under its own explicitly selected path.
pub fn under(path: &Path, root: &Path) -> bool {
    let root = path_key(root);
    !root.as_os_str().is_empty() && path_key(path).starts_with(root)
}

/// Keep the first spelling and order of each selection, including nested folders.
pub fn unique_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter(|path| !path.as_os_str().is_empty() && seen.insert(path_key(path)))
        .collect()
}

#[cfg(test)]
pub fn scan(paths: Vec<PathBuf>) -> ScanResult {
    let result = scan_paths(paths);
    ScanResult {
        tracks: result.tracks,
        skipped: result.skipped,
    }
}

/// Prefer explicitly linked files, then the first available copy in folder order.
pub fn scan_library(folders: &[PathBuf], singles: &[PathBuf]) -> LibraryScan {
    scan_paths(singles.iter().chain(folders).cloned().collect())
}

fn scan_paths(paths: Vec<PathBuf>) -> LibraryScan {
    let mut result = LibraryScan::default();
    let mut paths = unique_paths(paths);
    let explicit: HashSet<_> = paths.iter().map(|path| path_key(path)).collect();
    paths.reverse();
    let mut directories = HashSet::new();
    let mut track_ids = HashSet::new();

    while let Some(path) = paths.pop() {
        let Ok(metadata) = fs::metadata(&path) else {
            result.skipped += 1;
            result.unavailable.push(path);
            continue;
        };
        if metadata.is_dir() {
            // Avoid loops through Windows junctions and overlapping folder selections.
            let Ok(folder) = fs::canonicalize(&path) else {
                result.skipped += 1;
                result.unavailable.push(path);
                continue;
            };
            if !directories.insert(folder) {
                continue;
            }
            let Ok(entries) = fs::read_dir(&path) else {
                result.skipped += 1;
                result.unavailable.push(path);
                continue;
            };
            let mut partial = false;
            let mut children = Vec::new();
            for entry in entries {
                let Ok(entry) = entry else {
                    partial = true;
                    result.skipped += 1;
                    continue;
                };
                let child = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_symlink())
                    || explicit.contains(&path_key(&child))
                {
                    continue;
                }
                children.push(child);
            }
            if partial {
                result.unavailable.push(path);
            }
            children.sort_unstable();
            paths.extend(children.into_iter().rev());
        } else if metadata.is_file() && supported(&path) {
            match read_track(&path) {
                Ok(Some(track)) if track_ids.insert(track.id.clone()) => result.tracks.push(track),
                Ok(Some(_)) => {}
                Ok(None) => result.skipped += 1,
                Err(error) => {
                    result.skipped += 1;
                    if let ErrorKind::Io(cause) = error.kind()
                        && !matches!(
                            cause.kind(),
                            io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData
                        )
                    {
                        result.unavailable.push(path);
                    }
                }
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

fn read_track(path: &Path) -> Result<Option<Track>, LoftyError> {
    let probe = Probe::open(path)?
        .options(ParseOptions::new().read_cover_art(false))
        .guess_file_type()?;
    // Ogg containers can also carry codecs the playback engine cannot decode.
    if !matches!(
        probe.file_type(),
        Some(
            FileType::Mpeg
                | FileType::Flac
                | FileType::Vorbis
                | FileType::Wav
                | FileType::Mp4
                | FileType::Aac
        )
    ) {
        return Ok(None);
    }
    let audio = probe.read()?;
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
    let album = tag
        .and_then(|t| t.album())
        .unwrap_or_default()
        .trim()
        .to_owned();
    let genre = tag
        .map(|t| genres(t.get_strings(&ItemKey::Genre)))
        .unwrap_or_default();
    let (bpm, energy) = tagged_features(tag, &genre);
    let tagged_mood = tag
        .into_iter()
        .flat_map(|tag| tag.get_strings(&ItemKey::Mood))
        .map(|value| Mood::infer(value, ""))
        .find(|mood| *mood != Mood::Any)
        .unwrap_or_default();
    let lyric_themes = track_lyric_themes(path, tag);
    let id = match tagged_id(&artist, &title) {
        Some(id) => id,
        None => content_id(File::open(path)?)?,
    };
    let title = if title.is_empty() {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        title
    };
    Ok(Some(Track {
        id,
        path: path.to_owned(),
        title,
        artist,
        album,
        energy,
        bpm,
        bpm_override: false,
        tagged_mood,
        mood_override: None,
        lyric_themes,
        edited: false,
        measured: false,
        music_provenance: crate::music_policy::MusicProvenance::default(),
        genre,
        duration_secs: audio.properties().duration().as_secs_f32(),
    }))
}

fn track_lyric_themes(path: &Path, tag: Option<&Tag>) -> u32 {
    if let Some(lyrics) = tag
        .and_then(|tag| tag.get_string(&ItemKey::Lyrics))
        .filter(|lyrics| !lyrics.trim().is_empty())
    {
        // Limit the text we analyze and keep only the resulting theme mask.
        let end = lyrics.floor_char_boundary(MAX_LYRIC_BYTES.min(lyrics.len()));
        return lyric_themes(&lyrics[..end]);
    }
    lyric_sidecar(path).map_or(0, |lyrics| lyric_themes(&lyrics))
}

fn lyric_sidecar(path: &Path) -> Option<String> {
    let sidecar = path.with_extension("lrc");
    let metadata = fs::symlink_metadata(&sidecar).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_LYRIC_BYTES as u64 {
        return None;
    }
    let mut data = String::new();
    File::open(sidecar)
        .ok()?
        .take(MAX_LYRIC_BYTES as u64 + 1)
        .read_to_string(&mut data)
        .ok()?;
    if data.len() > MAX_LYRIC_BYTES {
        return None;
    }

    let mut lyrics = String::with_capacity(data.len());
    for line in data.trim_start_matches('\u{feff}').lines() {
        let mut verse = line.trim_start();
        while let Some((_, rest)) = verse
            .strip_prefix('[')
            .and_then(|text| text.split_once(']'))
        {
            verse = rest.trim_start();
        }
        lyrics.push_str(verse);
        lyrics.push('\n');
    }
    Some(lyrics)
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

fn tagged_features(tag: Option<&Tag>, genre: &str) -> (Option<f32>, u8) {
    let bpm = tag.and_then(|tag| {
        [ItemKey::Bpm, ItemKey::IntegerBpm].iter().find_map(|key| {
            let value = tag.get_string(key)?.trim().parse::<f32>().ok()?;
            (value.is_finite() && value > 0.0).then_some(value)
        })
    });
    let energy = tag
        .and_then(tagged_mood)
        .unwrap_or_else(|| estimate_energy(bpm, genre));
    (bpm, energy)
}

fn tagged_mood(tag: &Tag) -> Option<u8> {
    for mood in tag
        .get_strings(&ItemKey::Mood)
        .flat_map(|m| m.split([',', ';', '|', '/', '\0']))
    {
        match mood.trim().to_lowercase().as_str() {
            "calm" | "peaceful" | "relaxing" | "relaxed" | "serene" | "soothing" | "mellow"
            | "low energy" => return Some(0),
            "balanced" | "steady" | "moderate" | "medium energy" => return Some(1),
            "energetic" | "intense" | "aggressive" | "powerful" | "high energy" | "excited" => {
                return Some(2);
            }
            _ => {}
        }
    }
    None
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
    use lofty::tag::TagType;
    use std::io::Cursor;

    fn silence() -> Vec<u8> {
        // One second of 8 kHz, 16-bit mono silence.
        let mut wav = b"RIFF\xa4\x3e\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x80\x3e\0\0".to_vec();
        wav.resize(44 + 16_000, 0);
        wav
    }

    #[test]
    fn folder_scan_handles_duplicates_invalid_files_and_renames() {
        let root = std::env::temp_dir().join(format!("bardwidth-import-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let folder = root.join("nested");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("sample.WAV");
        fs::write(&path, silence()).unwrap();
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
    fn linked_roots_prefer_explicit_files_and_report_offline_locations() {
        let root = std::env::temp_dir().join(format!("bardwidth-linked-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let first = root.join("A");
        let second = root.join("B");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        let original = first.join("calm 150 bpm.wav");
        let explicit = second.join("energetic.wav");
        fs::write(&original, silence()).unwrap();
        fs::copy(&original, &explicit).unwrap();
        let offline = root.join("offline");
        let missing = root.join("missing.wav");
        let folders = [first.clone(), second, first, offline.clone()];
        let selected = scan_library(&folders, &[explicit.clone(), missing.clone()]);
        let refreshed = scan_library(&folders, &[]);
        fs::remove_dir_all(root).unwrap();
        assert_eq!(selected.unavailable, vec![missing, offline]);
        assert_eq!(selected.skipped, 2);
        assert_eq!(selected.tracks.len(), 1);
        assert_eq!(selected.tracks[0].path, explicit);
        assert_eq!(selected.tracks[0].energy, 1);
        assert_eq!(refreshed.tracks.len(), 1);
        assert_eq!(refreshed.tracks[0].path, original);
        assert_eq!(refreshed.tracks[0].energy, 1);
        assert!(refreshed.tracks[0].album.is_empty());
        assert_eq!(refreshed.tracks[0].bpm, None);
        assert!(!refreshed.tracks[0].bpm_override);
        assert!(!refreshed.tracks[0].edited);
        assert_eq!(refreshed.tracks[0].id, selected.tracks[0].id);
    }

    #[test]
    fn windows_paths_preserve_nested_choices_and_compare_whole_components() {
        let root = Path::new(r"C:\Music");
        let child = Path::new("c:/music/Subfolder");
        assert!(under(root, root));
        assert!(under(child, root));
        assert!(under(Path::new(r"\\?\C:\MUSIC\track.wav"), root));
        assert!(under(
            Path::new(r"\\?\UNC\server\Share\song"),
            Path::new(r"\\SERVER\share")
        ));
        assert!(!under(Path::new(r"C:\Music Mix\song.wav"), root));
        assert!(!under(Path::new(r"C:\Music\..\Elsewhere\song.wav"), root));
        assert!(!under(Path::new(r"D:\Music\song.wav"), root));
        assert!(!under(root, Path::new("")));
        assert_eq!(
            unique_paths(vec![root.to_owned(), "c:/MUSIC/".into(), child.to_owned()]),
            [root.to_owned(), child.to_owned()]
        );
    }

    #[test]
    fn recognized_mood_tags_override_tempo_and_unknown_moods_fall_back() {
        let mut tag = Tag::new(TagType::Id3v2);
        tag.insert_text(ItemKey::IntegerBpm, "136".into());
        tag.insert_text(ItemKey::Mood, "Calm".into());
        assert_eq!(tagged_features(Some(&tag), "Metal"), (Some(136.0), 0));
        tag.insert_text(ItemKey::Mood, "Unclassified".into());
        assert_eq!(tagged_features(Some(&tag), "Ambient"), (Some(136.0), 2));
        tag.insert_text(ItemKey::IntegerBpm, "86".into());
        tag.insert_text(ItemKey::Mood, "Unclassified; High Energy".into());
        assert_eq!(tagged_features(Some(&tag), ""), (Some(86.0), 2));
    }

    #[test]
    fn tempo_is_optional_and_preserves_fractional_bpm() {
        let mut tag = Tag::new(TagType::VorbisComments);
        assert_eq!(tagged_features(None, "Ambient"), (None, 0));
        assert_eq!(tagged_features(Some(&tag), ""), (None, 1));
        tag.insert_text(ItemKey::Bpm, " 129.75 ".into());
        assert_eq!(tagged_features(Some(&tag), ""), (Some(129.75), 1));
        for invalid in ["0", "-5", "NaN", "inf", "unknown"] {
            tag.insert_text(ItemKey::Bpm, invalid.into());
            assert_eq!(tagged_features(Some(&tag), ""), (None, 1));
        }
    }

    #[test]
    fn lyrics_import_keeps_themes_and_ignores_lrc_headers() {
        let root = std::env::temp_dir().join(format!("bardwidth-lyrics-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let song = root.join("sample.wav");
        let sidecar = song.with_extension("lrc");
        let verse = "Under the quiet stars we breathe and rest\n";
        fs::write(&song, silence()).unwrap();
        fs::write(
            &sidecar,
            format!("\u{feff}[ar:Battle and victory]\n[00:06.00][00:35.00]{verse}"),
        )
        .unwrap();
        assert_eq!(
            lyric_sidecar(&song).as_deref(),
            Some(format!("\n{verse}").as_str())
        );
        let track = read_track(&song).unwrap().unwrap();
        assert_eq!(track.lyric_themes, lyric_themes(verse));
        assert_ne!(track.lyric_themes, 0);
        let stored = serde_json::to_string(&track).unwrap();
        assert!(!stored.contains("quiet stars"));
        assert!(!stored.contains("Battle and victory"));

        let mut tag = Tag::new(TagType::Id3v2);
        let embedded = "We fight every battle without fear";
        tag.insert_text(ItemKey::Lyrics, embedded.into());
        assert_ne!(lyric_themes(embedded), 0);
        assert_ne!(lyric_themes(embedded), track.lyric_themes);
        assert_eq!(
            track_lyric_themes(&song, Some(&tag)),
            lyric_themes(embedded)
        );

        fs::write(&sidecar, vec![b' '; MAX_LYRIC_BYTES + 1]).unwrap();
        assert_eq!(lyric_sidecar(&song), None);
        #[cfg(unix)]
        {
            let other = root.join("different.lrc");
            fs::rename(&sidecar, &other).unwrap();
            fs::write(&other, verse).unwrap();
            std::os::unix::fs::symlink(other, &sidecar).unwrap();
            assert_eq!(lyric_sidecar(&song), None);
        }
        fs::remove_dir_all(root).unwrap();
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
