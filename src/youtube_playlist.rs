//! Bardwidth v0.13.0 | Read public YouTube playlist and search metadata.

use crate::{import::Track, profile::Mood, youtube_runtime};
use serde::{
    Deserialize, Deserializer,
    de::{IgnoredAny, SeqAccess, Visitor},
};
use std::{
    collections::HashSet,
    io::{self, Read},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};
use url::Url;

const MAX_ENTRIES: usize = 1_000;
const SEARCH_ENTRIES: usize = 6;
const CANCEL_POLL: Duration = Duration::from_millis(30);

#[derive(Clone, Copy)]
struct Lookup {
    budget: Duration,
    max_bytes: usize,
    canceled: &'static str,
    unavailable: &'static str,
    timeout: &'static str,
    too_large: &'static str,
}

const PLAYLIST: Lookup = Lookup {
    budget: Duration::from_secs(60),
    max_bytes: 32 * 1024 * 1024,
    canceled: "Playlist import was canceled.",
    unavailable: "Bardwidth could not read this playlist. Check that the link can be opened without signing in.",
    timeout: "The playlist took too long to load. Try again or use a smaller playlist.",
    too_large: "Playlist metadata exceeds Bardwidth's 32 MiB limit.",
};

const SEARCH: Lookup = Lookup {
    budget: Duration::from_secs(20),
    max_bytes: 512 * 1024,
    canceled: "Music search was canceled.",
    unavailable: "Bardwidth could not read the YouTube Music search results.",
    timeout: "Music search took too long.",
    too_large: "Music search returned too much metadata.",
};

pub struct Playlist {
    pub title: String,
    pub tracks: Vec<Track>,
    pub skipped: usize,
}

fn valid_key(key: &str) -> bool {
    key.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn valid_playlist_id(id: &str) -> bool {
    (2..=128).contains(&id.len()) && valid_key(id)
}

fn valid_video_id(id: &str) -> bool {
    id.len() == 11 && valid_key(id)
}

pub fn playlist_id(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.len() > 4_096 {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    match (url.host_str()?, url.path()) {
        (
            "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com",
            "/watch" | "/playlist",
        ) => {}
        ("youtu.be", path) if valid_video_id(path.strip_prefix('/')?) => {}
        _ => return None,
    }

    let mut lists = url
        .query_pairs()
        .filter_map(|(name, value)| (name == "list").then_some(value));
    let list = lists.next()?;
    (valid_playlist_id(&list) && lists.next().is_none()).then(|| list.into_owned())
}

pub fn load(id: &str, cancel: &AtomicBool) -> Result<Playlist, String> {
    if !valid_playlist_id(id) {
        return Err("This YouTube playlist ID is invalid.".into());
    }
    let url = format!("https://www.youtube.com/playlist?list={id}");
    let bytes = fetch_metadata(
        &url,
        "youtube:tab,youtube:playlist,youtube",
        MAX_ENTRIES,
        PLAYLIST,
        cancel,
    )?;
    parse(&bytes).ok_or_else(|| PLAYLIST.unavailable.into())
}

pub fn search_for_music(query: &str, cancel: &AtomicBool) -> Result<Vec<Track>, String> {
    let url = music_search_url(query).ok_or("The music search query is invalid.")?;
    let bytes = fetch_metadata(
        url.as_str(),
        "youtube:music:search_url",
        SEARCH_ENTRIES,
        SEARCH,
        cancel,
    )?;
    parse_search(&bytes).ok_or_else(|| SEARCH.unavailable.into())
}

fn music_search_url(query: &str) -> Option<Url> {
    let query = query.trim();
    if query.is_empty() || query.len() > 160 || query.chars().any(char::is_control) {
        return None;
    }
    let mut url = Url::parse("https://music.youtube.com/search#songs").ok()?;
    url.query_pairs_mut().append_pair("q", query);
    Some(url)
}

fn fetch_metadata(
    url: &str,
    extractors: &str,
    max_entries: usize,
    limits: Lookup,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err(limits.canceled.into());
    }
    let runtime = youtube_runtime::prepare(cancel)?;
    let mut command = Command::new(runtime.helper);
    if let Some(node) = runtime.node {
        let mut argument = std::ffi::OsString::from("node:");
        argument.push(node);
        command
            .args(["--no-js-runtimes", "--js-runtimes"])
            .arg(argument);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .args([
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-remote-components",
            "--no-cache-dir",
            "--compat-options",
            "no-certifi",
            "--no-cookies",
            "--no-cookies-from-browser",
            "--use-extractors",
            extractors,
            "--socket-timeout",
            "6",
            "--extractor-retries",
            "1",
            "--yes-playlist",
            "--flat-playlist",
            "--ignore-errors",
            "--no-progress",
            "--no-mark-watched",
            "--simulate",
            "--skip-download",
            "--encoding",
            "utf-8",
            "--dump-single-json",
            "--playlist-items",
        ])
        .arg(format!(":{max_entries}"))
        .arg("--")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let bytes = capture_metadata(command, limits, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(limits.canceled.into());
    }
    Ok(bytes)
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn capture_metadata(
    mut command: Command,
    limits: Lookup,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, &'static str> {
    if cancel.load(Ordering::Relaxed) {
        return Err(limits.canceled);
    }
    let deadline = Instant::now() + limits.budget;
    let mut child = Running(
        command
            .spawn()
            .map_err(|_| "Bardwidth could not start the YouTube helper.")?,
    );
    let pipe = child.0.stdout.take().ok_or(limits.unavailable)?;
    let (send, result) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("bardwidth-youtube-metadata".into())
        .spawn(move || {
            let _ = send.send(read_bounded(pipe, limits));
        })
        .map_err(|_| "Bardwidth could not read output from the YouTube helper.")?;

    let mut data = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(limits.canceled);
        }
        if Instant::now() >= deadline {
            return Err(limits.timeout);
        }
        if data.is_none() {
            match result.recv_timeout(CANCEL_POLL) {
                Ok(bytes) => data = Some(bytes?),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(limits.unavailable),
            }
        } else {
            thread::sleep(CANCEL_POLL);
        }
        if child
            .0
            .try_wait()
            .map_err(|_| limits.unavailable)?
            .is_some()
        {
            // yt-dlp can return a nonzero status for unavailable entries. Its complete
            // JSON is still useful if there were other tracks. The parser verifies it.
            if let Some(bytes) = data {
                return Ok(bytes);
            }
        }
    }
}

fn read_bounded(mut source: impl Read, limits: Lookup) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let max = buffer.len().min(limits.max_bytes - bytes.len() + 1);
        let read = match source.read(&mut buffer[..max]) {
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(limits.unavailable),
        };
        if read == 0 {
            return Ok(bytes);
        }
        let needed = bytes.len() + read;
        if needed > limits.max_bytes {
            return Err(limits.too_large);
        }
        if needed > bytes.capacity() {
            let capacity = needed
                .max(bytes.capacity().saturating_mul(2))
                .min(limits.max_bytes);
            bytes
                .try_reserve_exact(capacity - bytes.len())
                .map_err(|_| "Not enough memory to read this YouTube metadata.")?;
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
}

#[derive(Deserialize)]
struct RawPlaylist {
    title: Option<String>,
    playlist_count: Option<usize>,
    #[serde(deserialize_with = "read_entries")]
    entries: Entries,
}

struct Entries {
    rows: Vec<Option<Entry>>,
    more: usize,
}

fn read_entries<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Entries, D::Error> {
    struct ReadEntries;
    impl<'de> Visitor<'de> for ReadEntries {
        type Value = Entries;

        fn expecting(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            output.write_str("an array of playlist entries")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Entries, A::Error> {
            let mut rows = Vec::new();
            while rows.len() < MAX_ENTRIES {
                let Some(entry) = sequence.next_element()? else {
                    return Ok(Entries { rows, more: 0 });
                };
                rows.push(entry);
            }
            let mut more = 0;
            while sequence.next_element::<IgnoredAny>()?.is_some() {
                more += 1;
            }
            Ok(Entries { rows, more })
        }
    }
    deserializer.deserialize_seq(ReadEntries)
}

#[derive(Deserialize)]
struct Entry {
    id: Option<String>,
    title: Option<String>,
    track: Option<String>,
    artist: Option<String>,
    creator: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    album: Option<String>,
    genre: Option<String>,
    genres: Option<Vec<String>>,
    availability: Option<String>,
    live_status: Option<String>,
    is_live: Option<bool>,
    duration: Option<f64>,
}

fn parse(bytes: &[u8]) -> Option<Playlist> {
    let raw: RawPlaylist = serde_json::from_slice(bytes).ok()?;
    let scanned = raw.entries.rows.len();
    let observed = scanned + raw.entries.more;
    let mut skipped = raw
        .playlist_count
        .unwrap_or(observed)
        .max(observed)
        .saturating_sub(scanned);
    let mut seen = HashSet::with_capacity(scanned);
    let mut tracks = Vec::with_capacity(scanned);
    for entry in raw.entries.rows {
        if let Some(track) = entry.and_then(Entry::into_track)
            && seen.insert(track.id.clone())
        {
            tracks.push(track);
            continue;
        }
        skipped += 1;
    }
    Some(Playlist {
        title: clean(raw.title.as_deref()).unwrap_or_else(|| "YouTube playlist".into()),
        tracks,
        skipped,
    })
}

fn parse_search(bytes: &[u8]) -> Option<Vec<Track>> {
    let raw: RawPlaylist = serde_json::from_slice(bytes).ok()?;
    let mut seen = HashSet::with_capacity(SEARCH_ENTRIES);
    Some(
        raw.entries
            .rows
            .into_iter()
            .take(SEARCH_ENTRIES)
            .flatten()
            .filter_map(Entry::into_track)
            .filter(|track| seen.insert(track.id.clone()))
            .collect(),
    )
}

impl Entry {
    fn into_track(self) -> Option<Track> {
        let id = self.id.as_deref().filter(|id| valid_video_id(id))?;
        let raw_title = clean(self.title.as_deref())?;
        let placeholder = raw_title.trim_matches(['[', ']', ' ']).to_ascii_lowercase();
        if matches!(
            placeholder.as_str(),
            "private video"
                | "deleted video"
                | "removed video"
                | "unavailable video"
                | "video unavailable"
                | "this video is unavailable"
        ) || matches!(
            self.availability.as_deref(),
            Some("private" | "needs_auth" | "subscriber_only" | "premium_only")
        ) || self.is_live == Some(true)
            || matches!(
                self.live_status.as_deref(),
                Some("is_live" | "is_upcoming" | "post_live" | "was_live")
            )
        {
            return None;
        }
        let title = clean(self.track.as_deref()).unwrap_or(raw_title);
        let artist = [self.artist, self.creator, self.channel, self.uploader]
            .iter()
            .find_map(|value| clean(value.as_deref()))
            .unwrap_or_default();
        let genre = clean(self.genre.as_deref()).unwrap_or_else(|| {
            self.genres
                .unwrap_or_default()
                .iter()
                .take(4)
                .filter_map(|name| clean(Some(name)))
                .collect::<Vec<_>>()
                .join(", ")
        });
        let (mood, energy) = estimate(&title, &genre);
        let mut track = Track::from_link(
            &format!("https://youtu.be/{id}"),
            &title,
            &artist,
            &genre,
            energy,
        )?;
        track.tagged_mood = mood;
        track.album = clean(self.album.as_deref()).unwrap_or_default();
        track.duration_secs = self
            .duration
            .filter(|time| (0.0..=86_400.0).contains(time))
            .unwrap_or(0.0) as f32;
        Some(track)
    }
}

fn clean(value: Option<&str>) -> Option<String> {
    let mut output = String::new();
    let mut characters = 0;
    for part in value?.split_whitespace() {
        if characters == 300 {
            break;
        }
        if !output.is_empty() {
            output.push(' ');
            characters += 1;
        }
        for c in part
            .chars()
            .filter(|c| !c.is_control())
            .take(300 - characters)
        {
            output.push(c);
            characters += 1;
        }
    }
    let trimmed = output.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn estimate(title: &str, genre: &str) -> (Mood, u8) {
    let tagged = Mood::infer("", genre);
    let mood = if tagged == Mood::Any {
        let words: Vec<_> = title
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect();
        let phrase = format!(" {} ", words.join(" "));
        let contains = |terms: &[&str]| terms.iter().any(|term| phrase.contains(term));
        if contains(&[
            " boss fight ",
            " boss battle ",
            " final boss ",
            " battle theme ",
            " epic ",
        ]) {
            Mood::Epic
        } else if contains(&[" final lap ", " speed metal ", " high energy ", " workout "]) {
            Mood::Energetic
        } else if contains(&[
            " dark ambient ",
            " stealth ",
            " suspense ",
            " tension ",
            " horror ",
        ]) {
            Mood::Tense
        } else if contains(&[" somber ", " sombre ", " melancholy ", " mournful "]) {
            Mood::Somber
        } else if contains(&[
            " ambient ",
            " chill ",
            " lo fi ",
            " lofi ",
            " relaxing ",
            " calm ",
        ]) {
            Mood::Ambient
        } else {
            Mood::Any
        }
    } else {
        tagged
    };
    let energy = match mood {
        Mood::Ambient | Mood::Somber => 0,
        Mood::Any | Mood::Tense => 1,
        Mood::Energetic | Mood::Epic => 2,
    };
    (mood, energy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_known_playlist_hosts_and_paths() {
        for link in [
            "https://www.youtube.com/playlist?list=PL_Test-123",
            "https://music.youtube.com/watch?v=12345678901&list=PL_Test-123",
            "https://youtu.be/abcdefghijk?list=PL_Test-123",
        ] {
            assert_eq!(playlist_id(link).as_deref(), Some("PL_Test-123"));
        }
    }

    #[test]
    fn denies_foreign_urls_and_ambiguous_identifiers() {
        for link in [
            "PL_Test-123",
            "http://www.youtube.com/playlist?list=PL_Test-123",
            "https://youtube.com.evil.invalid/playlist?list=PL_Test-123",
            "https://user@youtube.com/playlist?list=PL_Test-123",
            "https://youtube.com:1234/playlist?list=PL_Test-123",
            "https://youtube.com/channel/abc?list=PL_Test-123",
            "https://youtube.com/playlist?list=PL_Test-123&list=PL_Different",
            "https://youtube.com/playlist?list=PL_Test%26v%3dother",
            "https://youtube.com/watch?v=12345678901",
        ] {
            assert!(playlist_id(link).is_none(), "{link}");
        }
    }

    #[test]
    fn preserves_order_and_filters_unavailable_entries() {
        let list = parse(br#"{
            "title":"Example playlist",
            "playlist_count":8,
            "entries":[
                {"id":"12345678903","title":"Final Boss Fight","artist":"Composer","duration":125.5},
                {"id":"12345678901","title":"Chill Meadow"},
                {"id":"12345678903","title":"Duplicate"},
                {"id":"12345678904","title":"[Deleted video]"},
                {"id":"12345678905","title":"Unavailable as guest","availability":"private"},
                {"id":"12345678906","title":"Concert","live_status":"is_live"},
                null
            ]
        }"#).unwrap();
        assert_eq!(list.title, "Example playlist");
        assert_eq!(list.tracks.len(), 2);
        assert_eq!(list.skipped, 6);
        assert_eq!(list.tracks[0].title, "Final Boss Fight");
        assert_eq!(list.tracks[0].tagged_mood, Mood::Epic);
        assert_eq!(list.tracks[0].energy, 2);
        assert_eq!(list.tracks[0].duration_secs, 125.5);
        assert_eq!(list.tracks[1].title, "Chill Meadow");
        assert_eq!(list.tracks[1].tagged_mood, Mood::Ambient);
        assert_eq!(list.tracks[1].energy, 0);
    }

    #[test]
    fn missing_flat_playlist_metadata_uses_steady_and_no_genre() {
        let list = parse(br#"{"entries":[{"id":"12345678903","title":"Unnamed Track"}]}"#).unwrap();
        assert_eq!(list.tracks[0].energy, 1);
        assert_eq!(list.tracks[0].tagged_mood, Mood::Any);
        assert!(list.tracks[0].genre.is_empty());
        assert!(list.tracks[0].bpm.is_none());
    }

    #[test]
    fn metadata_over_the_track_limit_is_counted_and_ignored() {
        let mut entries = (0..MAX_ENTRIES)
            .map(|index| serde_json::json!({ "id": format!("{index:011}"), "title": "Track" }))
            .collect::<Vec<_>>();
        entries.push(serde_json::json!({ "id": "abcdefghijk", "title": "Beyond limit" }));
        let metadata = serde_json::to_vec(&serde_json::json!({"entries": entries})).unwrap();
        let list = parse(&metadata).unwrap();
        assert_eq!(list.tracks.len(), MAX_ENTRIES);
        assert_eq!(list.skipped, 1);
        assert_eq!(list.tracks.last().unwrap().title, "Track");
    }

    #[test]
    fn music_search_targets_songs_and_encodes_the_query() {
        let url = music_search_url("  calm & reflective #music  ").unwrap();
        assert_eq!(url.host_str(), Some("music.youtube.com"));
        assert_eq!(url.path(), "/search");
        assert_eq!(url.fragment(), Some("songs"));
        assert_eq!(url.query_pairs().count(), 1);
        assert_eq!(
            url.query_pairs().next().unwrap().1,
            "calm & reflective #music"
        );
        assert!(music_search_url(" ").is_none());
        assert!(music_search_url("a\0b").is_none());
        assert!(music_search_url(&"a".repeat(161)).is_none());
    }

    #[test]
    fn music_search_filters_and_caps_candidates() {
        let rows = br#"{"entries":[
            {"id":"00000000001","title":"Stealth Instrumental","artist":"Composer","duration":180},
            {"id":"00000000001","title":"Duplicate"},
            {"id":"00000000002","title":"Live","is_live":true},
            {"id":"00000000003","title":"Members only","availability":"subscriber_only"},
            {"id":"invalid.com","title":"Invalid video ID"},
            {"id":"00000000004","title":"Battle Theme","duration":250},
            {"id":"00000000005","title":"Outside requested results"}
        ]}"#;
        let tracks = parse_search(rows).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].artist, "Composer");
        assert_eq!(tracks[0].tagged_mood, Mood::Tense);
        assert_eq!(tracks[1].tagged_mood, Mood::Epic);
        assert!(parse_search(b"{\"entries\":[]}").unwrap().is_empty());
    }

    #[test]
    #[ignore = "Requires public YouTube Music access and playback component downloads"]
    fn public_music_search_can_start_an_empty_library() {
        let tracks = search_for_music("calm instrumental music", &AtomicBool::new(false)).unwrap();
        assert!(!tracks.is_empty());
        assert!(tracks.iter().all(|track| track.video_id().is_some()));
    }

    #[test]
    fn search_limit_and_cancellation_prevent_work() {
        let cancel = AtomicBool::new(true);
        assert_eq!(
            search_for_music("calm instrumental songs", &cancel).unwrap_err(),
            SEARCH.canceled
        );
        assert_eq!(
            read_bounded(&vec![0_u8; SEARCH.max_bytes + 1][..], SEARCH).unwrap_err(),
            SEARCH.too_large
        );
    }
}
