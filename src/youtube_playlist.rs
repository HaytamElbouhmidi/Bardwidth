//! Bardwidth v0.25.0 | Read public YouTube metadata and select bounded music candidates.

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
const SEARCH_ENTRIES: usize = 24;
const SEARCH_SCAN: usize = 72;
const REQUESTED_SCAN: usize = 30;
// YouTube's December 2026 search menu combines Videos and Under 3 minutes here.
const MAX_AUTOMATIC_SECONDS: f64 = 15.0 * 60.0;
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
    unavailable: "Bardwidth could not read the YouTube music search results.",
    timeout: "Music search took too long.",
    too_large: "Music search returned too much metadata.",
};

#[derive(Default)]
pub struct Playlist {
    pub title: String,
    pub tracks: Vec<Track>,
    /// Private, deleted and live videos.
    pub skipped: usize,
    /// Entries of a very long playlist that are not read.
    pub beyond: usize,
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

/// Read what a listener pasted, or say what to paste instead.
pub fn playlist_link(raw: &str) -> Result<String, &'static str> {
    let raw = raw.trim();
    let link = match raw.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => format!("https://{rest}"),
        Some(_) => raw.to_owned(),
        None => format!("https://{raw}"),
    };
    let id = playlist_id(&link).or_else(|| {
        // The number of a playlist without the rest of its link.
        (raw.len() >= 13 && raw.starts_with("PL") && valid_playlist_id(raw)).then(|| raw.to_owned())
    });
    match id {
        Some(id) if id.starts_with("RD") => Err(
            "This is a YouTube mix. It is different for everyone, so it cannot be loaded. Use a playlist that someone saved.",
        ),
        Some(id) if matches!(id.as_str(), "WL" | "LL" | "LM") => Err(
            "Watch later and liked videos are private. Put the songs in a playlist that can be opened with a link.",
        ),
        Some(id) => Ok(id),
        None => Err(
            "Paste the link of a YouTube playlist, for example youtube.com/playlist?list=PL1234.",
        ),
    }
}

pub fn load(id: &str, cancel: &AtomicBool) -> Result<Playlist, String> {
    if !valid_playlist_id(id) {
        return Err("This YouTube playlist ID is invalid.".into());
    }
    let url = format!("https://www.youtube.com/playlist?list={id}");
    let bytes = fetch_metadata(
        &url,
        "youtube:tab,youtube:playlist,youtube",
        Request::List(MAX_ENTRIES),
        PLAYLIST,
        cancel,
    )?;
    parse(&bytes).ok_or_else(|| PLAYLIST.unavailable.into())
}

#[cfg(test)]
pub fn search_for_music(query: &str, cancel: &AtomicBool) -> Result<Vec<Track>, String> {
    search_for_music_matching(query, SongLength::Full, cancel, |_| true)
}

pub fn search_for_music_matching(
    query: &str,
    length: SongLength,
    cancel: &AtomicBool,
    eligible: impl Fn(&Track) -> bool,
) -> Result<Vec<Track>, String> {
    let url = music_search_url(query, length).ok_or("The music search query is invalid.")?;
    let bytes = fetch_metadata(
        url.as_str(),
        "youtube:search_url",
        Request::List(SEARCH_SCAN),
        SEARCH,
        cancel,
    )?;
    parse_search_matching(&bytes, eligible).ok_or_else(|| SEARCH.unavailable.into())
}

/// Read the title and performer of one video the listener linked to.
pub fn look_up(id: &str, cancel: &AtomicBool) -> Result<Track, String> {
    if !valid_video_id(id) {
        return Err("This YouTube link is not complete.".into());
    }
    let bytes = fetch_metadata(
        &format!("https://www.youtube.com/watch?v={id}"),
        "youtube",
        Request::Video,
        SEARCH,
        cancel,
    )?;
    parse_video(&bytes, id).ok_or_else(|| {
        "This video cannot be played in Bardwidth. It may be private or live.".into()
    })
}

fn parse_video(bytes: &[u8], id: &str) -> Option<Track> {
    let track = serde_json::from_slice::<Entry>(bytes).ok()?.into_track()?;
    (track.video_id() == Some(id)).then_some(track)
}

/// What to ask the helper for. A single video would otherwise return every stream it offers.
#[derive(Clone, Copy)]
enum Request {
    List(usize),
    Video,
}

const VIDEO_FIELDS: &str = "%(.{id,title,track,artist,creator,channel,channel_id,uploader,description,album,genre,genres,availability,live_status,is_live,duration})j";

/// A search the listener typed. It keeps YouTube's order and any length they may want.
pub fn search_on_request(query: &str, cancel: &AtomicBool) -> Result<Vec<Track>, String> {
    let url = music_search_url(query, SongLength::Any)
        .ok_or("Use a shorter search without special characters.")?;
    let bytes = fetch_metadata(
        url.as_str(),
        "youtube:search_url",
        Request::List(REQUESTED_SCAN),
        SEARCH,
        cancel,
    )?;
    parse_requested(&bytes).ok_or_else(|| SEARCH.unavailable.into())
}

fn parse_requested(bytes: &[u8]) -> Option<Vec<Track>> {
    let raw: RawPlaylist = serde_json::from_slice(bytes).ok()?;
    let mut seen = HashSet::new();
    Some(
        raw.entries
            .rows
            .into_iter()
            .flatten()
            .filter_map(Entry::into_track)
            .filter(|track| seen.insert(track.id.clone()))
            .take(REQUESTED_SCAN)
            .collect(),
    )
}

/// YouTube's own duration groups. Most songs run longer than three minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongLength {
    Any,
    Full,
    Short,
}

impl SongLength {
    fn filter(self) -> &'static str {
        match self {
            Self::Any => "EgIQAQ==",
            Self::Full => "EgQQARgF",
            Self::Short => "EgQQARgE",
        }
    }
}

fn music_search_url(query: &str, length: SongLength) -> Option<Url> {
    let query = query.trim();
    if query.is_empty() || query.len() > 160 || query.chars().any(char::is_control) {
        return None;
    }
    // Flat Music song rows omit artist and duration in the pinned helper.
    // A duration group retains metadata and avoids pages dominated by long mixes.
    let mut url = Url::parse("https://www.youtube.com/results").ok()?;
    url.query_pairs_mut()
        .append_pair("search_query", query)
        .append_pair("sp", length.filter());
    Some(url)
}

fn fetch_metadata(
    url: &str,
    extractors: &str,
    request: Request,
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
    command.args([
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
        "--flat-playlist",
        "--ignore-errors",
        "--no-progress",
        "--no-mark-watched",
        "--simulate",
        "--skip-download",
        "--encoding",
        "utf-8",
    ]);
    match request {
        Request::List(entries) => command
            .args(["--yes-playlist", "--dump-single-json", "--playlist-items"])
            .arg(format!(":{entries}")),
        Request::Video => command.args(["--no-playlist", "--print", VIDEO_FIELDS]),
    };
    command
        .arg("--")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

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
    let (diagnostic_sender, diagnostic) = mpsc::sync_channel(1);
    if let Some(stderr) = child.0.stderr.take() {
        thread::Builder::new()
            .name("bardwidth-search-status".into())
            .spawn(move || {
                let _ = diagnostic_sender.send(crate::youtube::read_diagnostic(stderr));
            })
            .map_err(|_| limits.unavailable)?;
    }
    let mut diagnostic_result = None;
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
        if diagnostic_result.is_none() {
            match diagnostic.try_recv() {
                Ok(value) => diagnostic_result = Some(value),
                Err(mpsc::TryRecvError::Disconnected) => {
                    diagnostic_result = Some(crate::youtube::Diagnostic::Unknown)
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if child
            .0
            .try_wait()
            .map_err(|_| limits.unavailable)?
            .is_some()
        {
            if diagnostic_result.is_none() {
                continue;
            }
            if data.as_ref().is_some_and(|bytes| bytes.is_empty()) {
                let reason = diagnostic_result.unwrap();
                return Err(if reason == crate::youtube::Diagnostic::Unknown {
                    limits.unavailable
                } else {
                    reason.message()
                });
            }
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
    channel_id: Option<String>,
    uploader: Option<String>,
    description: Option<String>,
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
    let missing = raw
        .playlist_count
        .unwrap_or(observed)
        .max(observed)
        .saturating_sub(scanned);
    // YouTube counts hidden videos as well, unless the list is longer than what was asked for.
    let (mut skipped, beyond) = if scanned < MAX_ENTRIES {
        (missing, 0)
    } else {
        (0, missing)
    };
    let mut seen = HashSet::with_capacity(scanned);
    let mut tracks = Vec::with_capacity(scanned);
    for entry in raw.entries.rows {
        match entry.and_then(Entry::into_track) {
            // A song that is in the list twice appears once.
            Some(track) if !seen.insert(track.id.clone()) => {}
            Some(track) => tracks.push(track),
            None => skipped += 1,
        }
    }
    Some(Playlist {
        title: clean(raw.title.as_deref()).unwrap_or_else(|| "YouTube playlist".into()),
        tracks,
        skipped,
        beyond,
    })
}

#[cfg(test)]
fn parse_search(bytes: &[u8]) -> Option<Vec<Track>> {
    parse_search_matching(bytes, |_| true)
}

fn parse_search_matching(bytes: &[u8], eligible: impl Fn(&Track) -> bool) -> Option<Vec<Track>> {
    let raw: RawPlaylist = serde_json::from_slice(bytes).ok()?;
    let mut seen = HashSet::with_capacity(SEARCH_ENTRIES);
    Some(
        raw.entries
            .rows
            .into_iter()
            .take(SEARCH_SCAN)
            .flatten()
            .filter(Entry::automatic_candidate)
            .filter_map(Entry::into_track)
            .filter(|track| eligible(track))
            .filter(|track| seen.insert(track.id.clone()))
            .take(SEARCH_ENTRIES)
            .collect(),
    )
}

impl Entry {
    fn automatic_candidate(&self) -> bool {
        eligible_automatic_audio(self.duration, self.title.as_deref())
    }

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
        crate::music_policy::record_source(&mut track, self.channel_id.as_deref());
        track.music_provenance.youtube_description = self
            .description
            .as_deref()
            .unwrap_or_default()
            .chars()
            .filter_map(|character| {
                if character.is_control() {
                    character.is_whitespace().then_some(' ')
                } else {
                    Some(character)
                }
            })
            .take(1_024)
            .collect();
        Some(track)
    }
}

/// Apply the same limits to online songs discovered in an earlier session.
pub(crate) fn automatic_candidate(track: &Track) -> bool {
    track.video_id().is_none()
        || eligible_automatic_audio(Some(f64::from(track.duration_secs)), Some(&track.title))
}

fn eligible_automatic_audio(duration: Option<f64>, title: Option<&str>) -> bool {
    if let Some(duration) = duration.filter(|duration| *duration > 0.0 && duration.is_finite()) {
        return duration <= MAX_AUTOMATIC_SECONDS;
    }
    // Flat song results often omit duration. Keep normal songs unless their title
    // clearly advertises a long loop or continuous stream.
    !title.is_some_and(long_mix_title)
}

fn long_mix_title(title: &str) -> bool {
    let normalized: String = title
        .to_lowercase()
        .chars()
        .take(300)
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ':' | '/') {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<_> = normalized.split_whitespace().collect();
    if !words.iter().any(|word| {
        matches!(
            *word,
            "mix"
                | "loop"
                | "loops"
                | "extended"
                | "music"
                | "focus"
                | "study"
                | "studying"
                | "sleep"
                | "sleeping"
                | "adhd"
                | "ambience"
                | "ambient"
                | "relaxing"
                | "meditation"
                | "soundtrack"
                | "playlist"
                | "compilation"
                | "nonstop"
                | "radio"
                | "lofi"
        )
    }) {
        return false;
    }
    if words.contains(&"24/7") {
        return true;
    }
    for (index, word) in words.iter().enumerate() {
        let digits = word.chars().take_while(char::is_ascii_digit).count();
        let (number, suffix) = word.split_at(digits);
        if word.split(':').count() == 3 {
            let times: Vec<_> = word
                .split(':')
                .filter_map(|part| part.parse::<u32>().ok())
                .collect();
            if times.len() == 3 && times[0] >= 1 && times[1] < 60 && times[2] < 60 {
                return true;
            }
        }
        let amount = number.parse::<u32>().ok().or(match *word {
            "one" => Some(1),
            "two" => Some(2),
            "three" => Some(3),
            "four" => Some(4),
            "five" => Some(5),
            "six" => Some(6),
            "eight" => Some(8),
            "ten" => Some(10),
            _ => None,
        });
        let Some(amount) = amount else { continue };
        let unit = if suffix.is_empty() || digits == 0 {
            words.get(index + 1).copied().unwrap_or("")
        } else {
            suffix
        };
        if (amount >= 1 && matches!(unit, "h" | "hr" | "hrs" | "hour" | "hours"))
            || (amount > 15 && matches!(unit, "min" | "mins" | "minute" | "minutes"))
        {
            return true;
        }
    }
    false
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
    fn pasted_playlist_links_are_read_or_explained() {
        for link in [
            "https://www.youtube.com/playlist?list=PL_Test-123",
            "  http://youtube.com/playlist?list=PL_Test-123 ",
            "youtube.com/playlist?list=PL_Test-123&si=abc",
            "music.youtube.com/playlist?list=PL_Test-123",
            "https://youtu.be/abcdefghijk?list=PL_Test-123",
        ] {
            assert_eq!(playlist_link(link).as_deref(), Ok("PL_Test-123"), "{link}");
        }
        assert_eq!(
            playlist_link("PLabcdefghijk").as_deref(),
            Ok("PLabcdefghijk")
        );
        let refused = |link: &str| playlist_link(link).unwrap_err();
        assert!(refused("youtube.com/watch?v=abcdefghijk&list=RDabcdefghijk").contains("mix"));
        assert!(refused("https://www.youtube.com/playlist?list=WL").contains("private"));
        for link in [
            "",
            "lofi music",
            "PLease play this",
            "https://youtu.be/abcdefghijk",
            "https://example.com/playlist?list=PL_Test-123",
            "ftp://youtube.com/playlist?list=PL_Test-123",
        ] {
            assert!(refused(link).starts_with("Paste the link"), "{link}");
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
        assert_eq!((list.skipped, list.beyond), (5, 0));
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
    fn source_metadata_preserves_channel_identity_without_trusting_channel_names() {
        let list = parse(br#"{"entries":[
            {"id":"qLV8PAZmdWk","title":"Underworld","channel_id":"UC1234567890123456789012"},
            {"id":"abcdefghijk","title":"Copyright Free Zelda Music","channel":"GameChops","channel_id":"GameChops"},
            {"id":"M2cckDmNLMI","title":"KICK BACK","channel":"Kenshi Yonezu"}
        ]}"#).unwrap();
        assert_eq!(list.tracks.len(), 3);
        let reviewed = &list.tracks[0];
        assert_eq!(
            reviewed.music_provenance.youtube_channel_id,
            "UC1234567890123456789012"
        );
        assert!(reviewed.music_provenance.official_release.is_some());
        assert!(crate::music_policy::streaming_allowed(reviewed));
        let unknown = &list.tracks[1];
        assert!(unknown.music_provenance.youtube_channel_id.is_empty());
        assert!(unknown.music_provenance.official_release.is_none());
        assert!(!crate::music_policy::streaming_allowed(unknown));
        let anime = &list.tracks[2];
        assert_eq!(
            crate::music_policy::reviewed_category(anime),
            Some(crate::music_match::MusicCategory::Anime)
        );
        assert!(!crate::music_policy::streaming_allowed(anime));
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
        assert_eq!((list.skipped, list.beyond), (0, 1));
        assert_eq!(list.tracks.last().unwrap().title, "Track");
    }

    #[test]
    fn music_search_preserves_query_and_requests_one_duration_group() {
        let url = music_search_url("  calm & reflective #music  ", SongLength::Full).unwrap();
        assert_eq!(url.host_str(), Some("www.youtube.com"));
        assert_eq!(url.path(), "/results");
        assert_eq!(url.fragment(), None);
        assert_eq!(url.query_pairs().count(), 2);
        assert_eq!(
            url.query_pairs()
                .find(|(key, _)| key == "search_query")
                .unwrap()
                .1,
            "calm & reflective #music"
        );
        assert!(
            url.query_pairs()
                .any(|(key, value)| key == "sp" && value == "EgQQARgF")
        );
        assert!(
            music_search_url("theme", SongLength::Short)
                .unwrap()
                .query_pairs()
                .any(|(key, value)| key == "sp" && value == "EgQQARgE")
        );
        assert!(music_search_url(" ", SongLength::Full).is_none());
        assert!(music_search_url("a\0b", SongLength::Full).is_none());
        assert!(music_search_url(&"a".repeat(161), SongLength::Full).is_none());
    }

    #[test]
    fn short_search_keeps_existing_song_and_manual_playlist_duration_rules() {
        let rows = br#"{"entries":[
            {"id":"00000000001","title":"An extended score","duration":600},
            {"id":"00000000002","title":"A manually chosen performance","duration":1200}
        ]}"#;
        let automatic = parse_search(rows).unwrap();
        assert_eq!(automatic.len(), 1);
        assert_eq!(automatic[0].duration_secs, 600.);
        let manual = parse(rows).unwrap();
        assert_eq!(manual.tracks.len(), 2);
        assert_eq!(manual.tracks[1].duration_secs, 1200.);
    }

    #[test]
    fn flat_video_metadata_keeps_real_category_evidence_and_duration() {
        use crate::music_match::{MusicCategory, MusicMatch};
        let rows = br#"{"entries":[
            {"id":"00000000001","title":"Quiet Passage","channel":"Composer - Topic","channel_id":"UC1234567890123456789012","duration":145,"description":"Provided to YouTube by Example Label Quiet Passage Violet Evergarden (Original Soundtrack)"},
            {"id":"00000000002","title":"Soft Light","uploader":"Another Composer","duration":183,"description":"From the Hollow Knight original soundtrack."},
            {"id":"00000000003","title":"Unclassified song","channel":"Official Music","duration":200,"description":"A new single from the artist."},
            {"id":"00000000004","title":"Midnight drive","channel":"Uploads","duration":190,"description":"Anime soundtrack from Example Series."}
        ]}"#;
        let tracks = parse_search(rows).unwrap();
        assert_eq!(tracks.len(), 4);
        // The word alone proves nothing. Anyone can write it below any video.
        assert!(!MusicMatch::classify(&tracks[3]).includes(MusicCategory::Anime));
        assert_eq!(tracks[0].duration_secs, 145.);
        assert_eq!(tracks[0].artist, "Composer - Topic");
        assert_eq!(
            tracks[0].music_provenance.youtube_channel_id,
            "UC1234567890123456789012"
        );
        assert!(MusicMatch::classify(&tracks[0]).includes(MusicCategory::Anime));
        assert!(MusicMatch::classify(&tracks[1]).includes(MusicCategory::GameSoundtracks));
        assert!(!MusicMatch::classify(&tracks[2]).includes(MusicCategory::Anime));
        assert!(!MusicMatch::classify(&tracks[2]).includes(MusicCategory::GameSoundtracks));
        assert!(
            tracks
                .iter()
                .all(|track| !crate::music_policy::streaming_allowed(track))
        );
    }

    #[test]
    fn selected_category_is_applied_before_the_candidate_limit() {
        use crate::music_match::{MusicCategory, MusicMatch};
        let entries: Vec<_> = (0..SEARCH_SCAN)
            .map(|index| {
                serde_json::json!({
                    "id": format!("{index:011}"),
                    "title": if index < SEARCH_ENTRIES {
                        format!("Track {index}")
                    } else {
                        format!("Attack on Titan OST - Track {index}")
                    },
                    "duration": 150,
                })
            })
            .collect();
        let rows = serde_json::to_vec(&serde_json::json!({"entries": entries})).unwrap();
        let tracks = parse_search_matching(&rows, |track| {
            MusicMatch::classify(track).includes(MusicCategory::Anime)
        })
        .unwrap();
        assert_eq!(tracks.len(), SEARCH_ENTRIES);
        assert_eq!(tracks.first().unwrap().video_id(), Some("00000000024"));
        assert_eq!(tracks.last().unwrap().video_id(), Some("00000000047"));
        assert!(
            tracks
                .iter()
                .all(|track| MusicMatch::classify(track).includes(MusicCategory::Anime))
        );

        let entries: Vec<_> = (0..=SEARCH_SCAN)
            .map(|index| {
                serde_json::json!({
                    "id": format!("{index:011}"), "duration":150,
                    "title": if index == SEARCH_SCAN { "Attack on Titan OST" } else { "A track" }
                })
            })
            .collect();
        let rows = serde_json::to_vec(&serde_json::json!({"entries": entries})).unwrap();
        assert!(
            parse_search_matching(&rows, |track| {
                MusicMatch::classify(track).includes(MusicCategory::Anime)
            })
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn search_description_is_bounded_text_without_control_characters() {
        let description = format!("anime\n\tsoundtrack\0{}", "é".repeat(1_200));
        let rows = serde_json::json!({"entries":[{
            "id":"00000000001", "title":"A title", "description":description
        }]});
        let tracks = parse_search(&serde_json::to_vec(&rows).unwrap()).unwrap();
        let description = &tracks[0].music_provenance.youtube_description;
        assert_eq!(description.chars().count(), 1_024);
        assert!(!description.chars().any(char::is_control));
        assert!(description.starts_with("anime  soundtrack"));
        assert_eq!(tracks[0].title, "A title");
        assert!(tracks[0].album.is_empty());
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
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0].artist, "Composer");
        assert_eq!(tracks[0].tagged_mood, Mood::Tense);
        assert_eq!(tracks[1].tagged_mood, Mood::Epic);
        assert!(parse_search(b"{\"entries\":[]}").unwrap().is_empty());
    }

    #[test]
    fn automatic_search_skips_long_mixes_and_keeps_unknown_length_songs() {
        let rows = br#"{"entries":[
            {"id":"00000000001","title":"ADHD Focus Music (1 Hour)"},
            {"id":"00000000002","title":"Ambient loop","duration":3600},
            {"id":"00000000003","title":"10 Hours","duration":190},
            {"id":"00000000004","title":"The Last Hour"},
            {"id":"00000000005","title":"10000 Hours"},
            {"id":"00000000006","title":"Battle Theme","duration":250},
            {"id":"00000000007","title":"24/7"},
            {"id":"00000000008","title":"Lofi radio 24/7"},
            {"id":"00000000009","title":"Focus music 1:00:00"},
            {"id":"00000000010","title":"40min Study Mix"}
        ]}"#;
        let tracks = parse_search(rows).unwrap();
        assert_eq!(
            tracks
                .iter()
                .map(|track| track.title.as_str())
                .collect::<Vec<_>>(),
            [
                "10 Hours",
                "The Last Hour",
                "10000 Hours",
                "Battle Theme",
                "24/7"
            ]
        );
        // An explicit playlist keeps the user's long tracks so its import stays predictable.
        let imported = parse(rows).unwrap().tracks;
        assert_eq!(imported.len(), 10);
        assert_eq!(
            imported
                .iter()
                .filter(|track| automatic_candidate(track))
                .count(),
            5
        );
        let local = Track {
            title: "One hour ambient loop".into(),
            duration_secs: 3_600.0,
            path: "my-long-recording.flac".into(),
            ..Track::default()
        };
        assert!(automatic_candidate(&local));
    }

    #[test]
    fn automatic_search_looks_past_rejected_rows_and_returns_a_bounded_fresh_pool() {
        let entries = (0..100)
            .map(|index| {
                serde_json::json!({
                    "id": format!("{index:011}"),
                    "title": if index < 12 { "One hour ambient loop" } else { "Original song" },
                })
            })
            .collect::<Vec<_>>();
        let tracks =
            parse_search(&serde_json::to_vec(&serde_json::json!({"entries": entries})).unwrap())
                .unwrap();
        assert_eq!(tracks.len(), SEARCH_ENTRIES);
        assert_eq!(tracks[0].video_id(), Some("00000000012"));
        assert_eq!(tracks.last().unwrap().video_id(), Some("00000000035"));
        for title in [
            "2-hour focus music",
            "three hours ambient",
            "60 minutes of study music",
            "8hr sleep mix",
        ] {
            assert!(long_mix_title(title), "{title}");
        }
        for title in [
            "Hourglass",
            "One More Hour",
            "After Hours",
            "Midnight Remix",
            "3 min music",
            "24/7",
        ] {
            assert!(!long_mix_title(title), "{title}");
        }
    }

    #[test]
    #[ignore = "Requires public YouTube search access and playback component downloads"]
    fn public_music_search_can_start_an_empty_library() {
        let tracks = search_for_music("calm instrumental music", &AtomicBool::new(false)).unwrap();
        assert!(!tracks.is_empty());
        assert!(tracks.iter().all(|track| track.video_id().is_some()));
    }

    #[test]
    fn a_pasted_link_returns_that_video_or_nothing() {
        let video = serde_json::json!({
            "id": "abcdefghijk", "title": "Example \"quoted\" song 紅蓮華", "channel": "Example Channel",
            "channel_id": "UC1234567890123456789012", "duration": 200, "live_status": "not_live",
            "is_live": false, "availability": "public", "description": "Line one\nLine two"
        });
        let bytes = video.to_string().into_bytes();
        let song = parse_video(&bytes, "abcdefghijk").unwrap();
        assert_eq!(song.title, "Example \"quoted\" song 紅蓮華");
        assert_eq!(song.artist, "Example Channel");
        assert_eq!(song.duration_secs, 200.0);
        assert!(parse_video(&bytes, "zyxwvutsrqp").is_none());
        assert!(parse_video(b"", "abcdefghijk").is_none());
        let mut live = video;
        live["live_status"] = "is_live".into();
        assert!(parse_video(live.to_string().as_bytes(), "abcdefghijk").is_none());
        assert!(look_up("not an id", &AtomicBool::new(false)).is_err());
    }

    #[test]
    fn a_requested_search_keeps_the_order_and_long_songs() {
        let rows: Vec<_> = [600.0, 5_400.0, 45.0]
            .iter()
            .enumerate()
            .map(|(index, seconds)| {
                serde_json::json!({"id": format!("sample0000{index}"), "title": format!("Song {index}"), "channel": "Example", "duration": seconds})
            })
            .collect();
        let bytes = serde_json::json!({"entries": rows})
            .to_string()
            .into_bytes();
        let found = parse_requested(&bytes).unwrap();
        let titles: Vec<_> = found.iter().map(|song| song.title.as_str()).collect();
        assert_eq!(titles, ["Song 0", "Song 1", "Song 2"]);
        assert!(
            music_search_url("example", SongLength::Any)
                .unwrap()
                .as_str()
                .ends_with("sp=EgIQAQ%3D%3D")
        );
    }

    #[test]
    #[ignore = "Contacts YouTube"]
    fn a_public_link_is_read_on_request() {
        let song = look_up("jNQXAC9IVRw", &AtomicBool::new(false)).unwrap();
        println!(
            "{} · {} · {} s",
            song.title, song.artist, song.duration_secs
        );
        assert_eq!(song.id, "yt:jNQXAC9IVRw");
        assert!(!song.title.is_empty() && song.duration_secs > 0.0);
    }

    /// The uploads of NoCopyrightSounds, which every channel has as a playlist.
    #[test]
    #[ignore = "Contacts YouTube"]
    fn a_public_playlist_loads_with_its_songs() {
        let link = "youtube.com/playlist?list=UU_aEa8K-EOJ3D6gOs7HcyNg";
        let list = load(&playlist_link(link).unwrap(), &AtomicBool::new(false)).unwrap();
        println!(
            "{} · {} songs · {} cannot be played · {} are not read",
            list.title,
            list.tracks.len(),
            list.skipped,
            list.beyond
        );
        for song in list.tracks.iter().take(5) {
            println!(
                "{} · {} · {} s",
                song.title, song.artist, song.duration_secs
            );
        }
        assert!(list.tracks.len() >= 100 && !list.title.is_empty());
        let timed = list.tracks.iter().filter(|song| song.duration_secs > 0.0);
        assert!(timed.count() * 10 >= list.tracks.len() * 9);
    }

    #[test]
    #[ignore = "Contacts YouTube"]
    fn a_public_search_works_on_request() {
        let found = search_on_request("undertale megalovania", &AtomicBool::new(false)).unwrap();
        for song in found.iter().take(5) {
            println!(
                "{} · {} · {} s",
                song.title, song.artist, song.duration_secs
            );
        }
        assert!(found.len() >= 5);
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
